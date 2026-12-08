#!/usr/bin/env python3
"""
Closed-loop Analysis-by-Synthesis (AbS) acoustic parameter fitter for `klatt-lf-synth`.

Optimizes Klatt acoustic targets (F1..F4, B1..B4, tilt_db, nasal pole/zero, or speaker
vt_scale/f0_scale) against a human reference WAV or target formant specification using
SciPy (`Powell`, `Nelder-Mead`, or `differential_evolution`).

Backends (auto-selected in priority order):
  1. `klatt-py-plan`     : Uses `klatt_lf_synth.compile_multilingual_utterance` + `synthesize_from_plan`
                           (available after rebuilding `crates/klatt-py` with P1 bindings).
  2. `klatt-py-utterance`: Uses `klatt_lf_synth.speak` / `synthesize_ipa` for utterance-level
                           `vt_scale` / `f0_scale` speaker fitting.
  3. `klatt-proxy`       : Built-in pure-NumPy/SciPy 4-formant Klatt cascade + nasal pole-zero +
                           glottal-tilt steady-state synthesizer for fast isolated phoneme/vowel
                           AbS calibration without requiring a Rust rebuild.

Outputs:
  - Calibrated JSON report (`--out-json`)
  - Suggested Rust `acoustic_tables.rs` patch snippet (`--out-rust-patch`)
"""

from __future__ import annotations

import argparse
import copy
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

import numpy as np
from scipy import optimize, signal

THIS_DIR = Path(__file__).resolve().parent
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

from evaluate_synth import bark_formant_error, multi_res_log_mel_loss  # noqa: E402
from extract_features import (  # noqa: E402
    KLATT_BASELINES,
    extract_all_features,
    extract_formants,
    load_wav_mono,
)

try:
    import klatt_lf_synth as kls  # type: ignore

    HAS_KLATT_PY = True
    HAS_KLATT_PY_PLAN = hasattr(kls, "synthesize_from_plan") and hasattr(kls, "compile_multilingual_utterance")
except ImportError:
    kls = None
    HAS_KLATT_PY = False
    HAS_KLATT_PY_PLAN = False


def _biquad_resonator(x: np.ndarray, sr: int, freq: float, bw: float) -> np.ndarray:
    """Normal-form Klatt digital resonator H(z) = (1 - r_b - r_c) / (1 - r_b z^-1 - r_c z^-2)."""
    f = float(np.clip(freq, 80.0, 0.46 * sr))
    b = float(np.clip(bw, 25.0, 1200.0))
    c = -math.exp(-2.0 * math.pi * b / sr)
    b_coef = 2.0 * math.exp(-math.pi * b / sr) * math.cos(2.0 * math.pi * f / sr)
    a_gain = 1.0 - b_coef - c
    return signal.lfilter([a_gain], [1.0, -b_coef, -c], x)


def _biquad_antiresonator(x: np.ndarray, sr: int, freq: float, bw: float) -> np.ndarray:
    """Klatt digital antiresonator (zero pair) for nasal/lateral notches."""
    f = float(np.clip(freq, 150.0, 0.46 * sr))
    b = float(np.clip(bw, 40.0, 1200.0))
    c = -math.exp(-2.0 * math.pi * b / sr)
    b_coef = 2.0 * math.exp(-math.pi * b / sr) * math.cos(2.0 * math.pi * f / sr)
    a_inv = 1.0 / max(abs(1.0 - b_coef - c), 1e-6)
    return signal.lfilter([a_inv, -b_coef * a_inv, -c * a_inv], [1.0], x)


def synth_klatt_proxy(
    params: Dict[str, float],
    duration_sec: float = 0.28,
    sr: int = 24000,
) -> np.ndarray:
    """Pure-NumPy/SciPy LF-inspired steady-state Klatt cascade + nasal pole-zero proxy."""
    n = max(512, int(round(duration_sec * sr)))
    t = np.arange(n, dtype=np.float64) / sr
    f0 = float(np.clip(params.get("f0", 210.0), 65.0, 420.0))
    # Smooth differentiated Rosenberg/LF-like pulse train
    phase = (t * f0) % 1.0
    oq = float(np.clip(params.get("oq", 0.55), 0.30, 0.85))
    pulse_phase = np.minimum(phase / oq, 1.0)
    src = np.where(phase < oq, np.maximum(0.0, np.sin(math.pi * pulse_phase)) ** 1.35, 0.0)
    # Differentiated glottal flow (radiation characteristic)
    src = np.diff(src, prepend=src[0])

    # Spectral tilt one-pole low-pass approximation (`tilt_db` in [0, 18] dB at 3 kHz)
    tilt_db = float(np.clip(params.get("tilt_db", 6.0), 0.0, 22.0))
    if tilt_db > 0.2:
        alpha = float(np.clip(0.15 + 0.032 * tilt_db, 0.05, 0.90))
        src = signal.lfilter([1.0 - alpha], [1.0, -alpha], src)

    y = src
    for idx in range(1, 5):
        y = _biquad_resonator(y, sr, params[f"f{idx}"], params[f"bw{idx}"])

    w_nas = float(np.clip(params.get("w_nas", 0.0), 0.0, 1.0))
    if w_nas > 0.01:
        fnp = float(params.get("fnp", 270.0))
        fnz = float(params.get("fnz", 1200.0))
        y_nas = _biquad_resonator(_biquad_antiresonator(y, sr, fnz, 140.0), sr, fnp, 95.0)
        y = (1.0 - w_nas) * y + w_nas * y_nas

    # Smooth 15 ms cosine fade-in/out
    fade = min(n // 5, int(0.015 * sr))
    if fade > 4:
        env = 0.5 * (1.0 - np.cos(math.pi * np.arange(fade) / fade))
        y[:fade] *= env
        y[-fade:] *= env[::-1]

    peak = float(np.max(np.abs(y))) + 1e-12
    return (0.75 * y / peak).astype(np.float64)


def extract_steady_slice(audio: np.ndarray, sr: int, start_sec: Optional[float], end_sec: Optional[float]) -> np.ndarray:
    """Slice a voiced analysis window (middle 50% of [start, end], or highest-energy 280 ms frame)."""
    if start_sec is not None and end_sec is not None and end_sec > start_sec + 0.03:
        dur = end_sec - start_sec
        s0 = int(round((start_sec + 0.2 * dur) * sr))
        s1 = int(round((end_sec - 0.2 * dur) * sr))
        return audio[max(0, s0) : min(len(audio), s1)]

    win = min(len(audio), int(round(0.28 * sr)))
    if len(audio) <= win:
        return audio
    hop = max(64, int(round(0.02 * sr)))
    best_e = -1.0
    best_s = 0
    for s0 in range(0, len(audio) - win + 1, hop):
        seg = audio[s0 : s0 + win]
        e = float(np.mean(seg * seg))
        if e > best_e:
            best_e = e
            best_s = s0
    return audio[best_s : best_s + win]


def fit_phoneme_proxy(
    ref_audio: np.ndarray,
    sr: int,
    gender: str,
    phone_label: str,
    method: str = "powell",
    max_iter: int = 40,
    nasal: bool = False,
    backend_analysis: str = "auto",
) -> Dict[str, Any]:
    """Closed-loop AbS optimization of F1..F4, B1..B4, tilt_db (+ optional nasal pole/zero)."""
    base = KLATT_BASELINES[gender]
    _, f_mat, b_mat, form_backend = extract_formants(ref_audio, sr, ceiling_hz=base["formant_ceiling"], backend=backend_analysis)
    ref_f = [
        float(np.nanmedian(f_mat[:, i])) if np.any(np.isfinite(f_mat[:, i])) else base["formants"][i]
        for i in range(4)
    ]
    ref_b = [
        float(np.nanmedian(b_mat[:, i])) if np.any(np.isfinite(b_mat[:, i])) else base["bws"][i]
        for i in range(4)
    ]

    # Starting point: neutral Klatt baseline (slightly perturbed away from ref to test real convergence)
    init_vec = [
        base["formants"][0],
        base["formants"][1],
        base["formants"][2],
        base["formants"][3],
        base["bws"][0],
        base["bws"][1],
        base["bws"][2],
        base["bws"][3],
        6.0,  # tilt_db
    ]
    bounds = [
        (220.0, 1050.0),
        (650.0, 2950.0),
        (1650.0, 3650.0),
        (2850.0, 4800.0),
        (40.0, 260.0),
        (50.0, 320.0),
        (70.0, 420.0),
        (100.0, 520.0),
        (0.0, 18.0),
    ]
    if nasal:
        init_vec.extend([0.55, 1300.0])  # w_nas, fnz
        bounds.extend([(0.10, 0.95), (650.0, 3400.0)])

    dur_sec = max(0.12, min(0.45, len(ref_audio) / float(sr)))
    ref_f0 = base["f0"]

    def unpack(x: np.ndarray) -> Dict[str, float]:
        # Enforce strictly ascending F1 < F2 < F3 < F4
        f1 = float(np.clip(x[0], bounds[0][0], bounds[0][1]))
        f2 = float(np.clip(max(x[1], f1 + 180.0), bounds[1][0], bounds[1][1]))
        f3 = float(np.clip(max(x[2], f2 + 250.0), bounds[2][0], bounds[2][1]))
        f4 = float(np.clip(max(x[3], f3 + 300.0), bounds[3][0], bounds[3][1]))
        d = {
            "f0": ref_f0,
            "f1": f1,
            "f2": f2,
            "f3": f3,
            "f4": f4,
            "bw1": float(np.clip(x[4], bounds[4][0], bounds[4][1])),
            "bw2": float(np.clip(x[5], bounds[5][0], bounds[5][1])),
            "bw3": float(np.clip(x[6], bounds[6][0], bounds[6][1])),
            "bw4": float(np.clip(x[7], bounds[7][0], bounds[7][1])),
            "tilt_db": float(np.clip(x[8], bounds[8][0], bounds[8][1])),
            "w_nas": float(np.clip(x[9], bounds[9][0], bounds[9][1])) if nasal else 0.0,
            "fnz": float(np.clip(x[10], bounds[10][0], bounds[10][1])) if nasal else 1200.0,
            "fnp": 270.0,
        }
        return d

    eval_count = 0

    def objective(x: np.ndarray) -> float:
        nonlocal eval_count
        eval_count += 1
        p = unpack(x)
        cand = synth_klatt_proxy(p, duration_sec=dur_sec, sr=sr)
        mel = multi_res_log_mel_loss(ref_audio, cand, sr, fft_sizes=(256, 512, 1024))
        bark = bark_formant_error(ref_f, [p["f1"], p["f2"], p["f3"], p["f4"]])
        bw_reg = 0.00025 * sum(abs(p[f"bw{i + 1}"] - ref_b[i]) for i in range(4))
        return float(mel["total"] + 1.8 * bark["weighted_bark"] + bw_reg)

    x0 = np.array(init_vec, dtype=np.float64)
    loss_before = objective(x0)

    if method == "de":
        res = optimize.differential_evolution(
            objective, bounds=bounds, maxiter=max(5, max_iter // 4), popsize=6, seed=42, tol=1e-3
        )
    elif method == "nelder-mead":
        res = optimize.minimize(
            objective, x0, method="Nelder-Mead", options={"maxiter": max_iter * 6, "xatol": 2.0, "fatol": 1e-3}
        )
    else:
        res = optimize.minimize(
            objective, x0, method="Powell", bounds=bounds, options={"maxiter": max_iter, "ftol": 1e-3}
        )

    best_p = unpack(res.x)
    loss_after = float(res.fun)
    bark_before = bark_formant_error(ref_f, init_vec[:4])
    bark_after = bark_formant_error(ref_f, [best_p["f1"], best_p["f2"], best_p["f3"], best_p["f4"]])

    return {
        "backend": "klatt-proxy",
        "analysis_backend": form_backend,
        "phone": phone_label,
        "gender": gender,
        "method": method,
        "evaluations": eval_count,
        "loss_before": round(loss_before, 4),
        "loss_after": round(loss_after, 4),
        "loss_reduction_pct": round(100.0 * (loss_before - loss_after) / max(loss_before, 1e-9), 2),
        "ref_formants_hz": [round(v, 1) for v in ref_f],
        "bark_err_before": bark_before["weighted_bark"],
        "bark_err_after": bark_after["weighted_bark"],
        "fitted_params": {k: round(v, 2) for k, v in best_p.items()},
    }


def fit_plan_klatt_py(
    ref_audio: np.ndarray,
    sr: int,
    text: str,
    lang: str,
    voice: str,
    phone_label: str,
    method: str = "powell",
    max_iter: int = 25,
) -> Dict[str, Any]:
    """Closed-loop AbS using `klatt_lf_synth.compile_multilingual_utterance` + `synthesize_from_plan`."""
    if not HAS_KLATT_PY_PLAN:
        raise RuntimeError("Installed klatt_lf_synth wheel does not expose synthesize_from_plan yet.")

    compiled = kls.compile_multilingual_utterance(text, lang=lang, voice=voice)
    base_plan = json.loads(compiled["plan_json"]) if isinstance(compiled, dict) and "plan_json" in compiled else compiled.plan
    if isinstance(base_plan, str):
        base_plan = json.loads(base_plan)

    # Optimize global formant scale delta (df1, df2, df3, tilt_delta) on knots inside utterance
    x0 = np.array([1.0, 1.0, 1.0, 0.0], dtype=np.float64)
    bounds = [(0.82, 1.18), (0.82, 1.18), (0.85, 1.15), (-6.0, 6.0)]
    eval_count = 0

    def render_plan(x: np.ndarray) -> np.ndarray:
        plan = copy.deepcopy(base_plan)
        for k in plan.get("knots", []):
            if k.get("f1") is not None:
                k["f1"] = float(k["f1"]) * float(x[0])
            if k.get("f2") is not None:
                k["f2"] = float(k["f2"]) * float(x[1])
            if k.get("f3") is not None:
                k["f3"] = float(k["f3"]) * float(x[2])
            if k.get("tilt_db") is not None:
                k["tilt_db"] = float(k["tilt_db"]) + float(x[3])
        out = kls.synthesize_from_plan(plan)
        pcm = np.asarray(out.pcm, dtype=np.float64)
        return pcm

    def objective(x: np.ndarray) -> float:
        nonlocal eval_count
        eval_count += 1
        cand = render_plan(x)
        mel = multi_res_log_mel_loss(ref_audio, cand, sr, fft_sizes=(256, 512, 1024))
        return float(mel["total"])

    loss_before = objective(x0)
    res = optimize.minimize(
        objective,
        x0,
        method="Powell" if method != "nelder-mead" else "Nelder-Mead",
        bounds=bounds if method != "nelder-mead" else None,
        options={"maxiter": max_iter, "ftol": 1e-3},
    )
    loss_after = float(res.fun)
    return {
        "backend": "klatt-py-plan",
        "phone": phone_label,
        "text": text,
        "lang": lang,
        "voice": voice,
        "evaluations": eval_count,
        "loss_before": round(loss_before, 4),
        "loss_after": round(loss_after, 4),
        "loss_reduction_pct": round(100.0 * (loss_before - loss_after) / max(loss_before, 1e-9), 2),
        "fitted_multipliers": {
            "f1_scale": round(float(res.x[0]), 4),
            "f2_scale": round(float(res.x[1]), 4),
            "f3_scale": round(float(res.x[2]), 4),
            "tilt_delta_db": round(float(res.x[3]), 2),
        },
    }


def fit_plan_bridge(
    ref_audio: np.ndarray,
    sr: int,
    text: str,
    lang: str,
    voice: str,
    phone_label: str,
    bridge_exe: Path,
    method: str = "powell",
    max_iter: int = 25,
) -> Dict[str, Any]:
    """Closed-loop AbS driving a persistent Rust `klatt_dsp::synthesize_from_plan` bridge binary."""
    with tempfile.TemporaryDirectory(prefix="klatt_abs_") as td:
        tmp_f32 = Path(td) / "pcm.f32"
        proc = subprocess.Popen(
            [str(bridge_exe)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        assert proc.stdin is not None and proc.stdout is not None

        def rpc(req: Dict[str, Any]) -> Dict[str, Any]:
            proc.stdin.write(json.dumps(req, ensure_ascii=False) + "\n")
            proc.stdin.flush()
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError("klatt-abs-bridge terminated unexpectedly")
            resp = json.loads(line)
            if not resp.get("ok"):
                raise RuntimeError(f"klatt-abs-bridge error: {resp.get('error')}")
            return resp

        try:
            comp = rpc({"cmd": "compile", "text": text, "lang": lang, "voice": voice})
            base_plan = comp["plan"]
            x0 = np.array([1.0, 1.0, 1.0, 0.0], dtype=np.float64)
            bounds = [(0.86, 1.14), (0.86, 1.14), (0.90, 1.10), (-4.0, 4.0)]
            eval_count = 0

            def render_plan(x: np.ndarray) -> np.ndarray:
                plan = copy.deepcopy(base_plan)
                for k in plan.get("knots", []):
                    if k.get("f1") is not None:
                        k["f1"] = float(k["f1"]) * float(x[0])
                    if k.get("f2") is not None:
                        k["f2"] = float(k["f2"]) * float(x[1])
                    if k.get("f3") is not None:
                        k["f3"] = float(k["f3"]) * float(x[2])
                    if k.get("tiltDb") is not None:
                        k["tiltDb"] = float(k["tiltDb"]) + float(x[3])
                rpc({"cmd": "synth_plan", "plan": plan, "sample_rate": sr, "out_f32": str(tmp_f32)})
                return np.fromfile(str(tmp_f32), dtype="<f4").astype(np.float64)

            def objective(x: np.ndarray) -> float:
                nonlocal eval_count
                eval_count += 1
                cand = render_plan(x)
                mel = multi_res_log_mel_loss(ref_audio, cand, sr, fft_sizes=(256, 512, 1024))
                reg = 0.5 * float(np.sum((x[:3] - 1.0) ** 2))
                return float(mel["total"] + reg)

            loss_before = objective(x0)
            res = optimize.minimize(
                objective,
                x0,
                method="Powell" if method != "nelder-mead" else "Nelder-Mead",
                bounds=bounds if method != "nelder-mead" else None,
                options={"maxiter": max_iter, "ftol": 1e-3},
            )
            loss_after = float(res.fun)
        finally:
            try:
                proc.stdin.close()
                proc.wait(timeout=3)
            except Exception:
                proc.kill()

    return {
        "backend": "klatt-dsp-bridge",
        "phone": phone_label,
        "text": text,
        "lang": lang,
        "voice": voice,
        "evaluations": eval_count,
        "loss_before": round(loss_before, 4),
        "loss_after": round(loss_after, 4),
        "loss_reduction_pct": round(100.0 * (loss_before - loss_after) / max(loss_before, 1e-9), 2),
        "fitted_multipliers": {
            "f1_scale": round(float(res.x[0]), 4),
            "f2_scale": round(float(res.x[1]), 4),
            "f3_scale": round(float(res.x[2]), 4),
            "tilt_delta_db": round(float(res.x[3]), 2),
        },
    }


def format_rust_patch_suggestion(report: Dict[str, Any]) -> str:
    """Generate a review-ready Rust `acoustic_tables.rs` snippet from fitted parameters."""
    phone = report.get("phone", "a")
    params = report.get("fitted_params", {})
    if not params:
        mult = report.get("fitted_multipliers", {})
        return (
            f"// Suggested plan-level calibration for `{phone}` ({report.get('backend')}):\n"
            f"// loss: {report['loss_before']} -> {report['loss_after']} ({report['loss_reduction_pct']}% reduction)\n"
            f"// f1_scale={mult.get('f1_scale')}, f2_scale={mult.get('f2_scale')}, "
            f"f3_scale={mult.get('f3_scale')}, tilt_delta_db={mult.get('tilt_delta_db')}\n"
        )
    return (
        f"// Auto-calibrated Klatt target suggestion for phone `{phone}` (gender={report.get('gender')})\n"
        f"// Objective loss: {report['loss_before']} -> {report['loss_after']} "
        f"({report['loss_reduction_pct']}% reduction; Bark F1..F4 err: "
        f"{report['bark_err_before']} -> {report['bark_err_after']})\n"
        f"// Paste/review in `acoustic_tables.rs`:\n"
        f"/*\n"
        f"\"{phone}\" => VowelTarget {{\n"
        f"    f1: {params['f1']:.1f},\n"
        f"    f2: {params['f2']:.1f},\n"
        f"    f3: {params['f3']:.1f},\n"
        f"    f4: {params['f4']:.1f},\n"
        f"    bw1: {params['bw1']:.1f},\n"
        f"    bw2: {params['bw2']:.1f},\n"
        f"    bw3: {params['bw3']:.1f},\n"
        f"    bw4: {params['bw4']:.1f},\n"
        f"    tilt_db: {params['tilt_db']:.2f},\n"
        f"    w_nas: {params.get('w_nas', 0.0):.2f},\n"
        f"    fnz: {params.get('fnz', 1200.0):.1f},\n"
        f"}},\n"
        f"*/\n"
    )


def main() -> None:
    ap = argparse.ArgumentParser(description="Analysis-by-Synthesis (AbS) acoustic target optimizer.")
    ap.add_argument("--ref", type=Path, required=True, help="Reference WAV path")
    ap.add_argument("--phone", type=str, default="a", help="Target phone/vowel label for patch output")
    ap.add_argument("--start-sec", type=float, default=None, help="Optional slice start time (sec)")
    ap.add_argument("--end-sec", type=float, default=None, help="Optional slice end time (sec)")
    ap.add_argument("--gender", default="auto", choices=["auto", "female", "male"])
    ap.add_argument("--method", default="powell", choices=["powell", "nelder-mead", "de"])
    ap.add_argument("--max-iter", type=int, default=30, help="Optimizer max iterations")
    ap.add_argument("--nasal", action="store_true", help="Also optimize nasal coupling (w_nas, fnz)")
    ap.add_argument("--backend", default="auto", choices=["auto", "klatt-dsp-bridge", "klatt-py-plan", "klatt-proxy"])
    ap.add_argument("--bridge-exe", type=Path, default=None, help="Path to standalone Rust klatt-abs-bridge executable")
    ap.add_argument("--analysis-backend", default="auto", choices=["auto", "praat", "lpc"])
    ap.add_argument("--text", type=str, default=None, help="Utterance text when using klatt-py-plan backend")
    ap.add_argument("--lang", type=str, default="ipa")
    ap.add_argument("--voice", type=str, default="female")
    ap.add_argument("--out-json", type=Path, default=None, help="Write JSON fit report")
    ap.add_argument("--out-rust-patch", type=Path, default=None, help="Write Rust acoustic_tables.rs suggestion")
    args = ap.parse_args()

    audio, sr = load_wav_mono(args.ref, target_sr=24000)
    if args.gender == "auto":
        feat = extract_all_features(args.ref, gender="auto", backend=args.analysis_backend)
        gender = feat["gender"]
    else:
        gender = args.gender

    chosen_backend = args.backend
    if chosen_backend == "auto":
        if args.bridge_exe is not None and args.bridge_exe.exists() and args.text:
            chosen_backend = "klatt-dsp-bridge"
        else:
            chosen_backend = "klatt-py-plan" if (HAS_KLATT_PY_PLAN and args.text) else "klatt-proxy"

    if chosen_backend == "klatt-dsp-bridge":
        if not args.text or args.bridge_exe is None:
            ap.error("--backend klatt-dsp-bridge requires --text and --bridge-exe")
        report = fit_plan_bridge(
            audio, sr, args.text, args.lang, args.voice, args.phone, args.bridge_exe, method=args.method, max_iter=args.max_iter
        )
    elif chosen_backend == "klatt-py-plan":
        if not args.text:
            ap.error("--backend klatt-py-plan requires --text")
        report = fit_plan_klatt_py(
            audio, sr, args.text, args.lang, args.voice, args.phone, method=args.method, max_iter=args.max_iter
        )
    else:
        seg = extract_steady_slice(audio, sr, args.start_sec, args.end_sec)
        report = fit_phoneme_proxy(
            seg,
            sr,
            gender=gender,
            phone_label=args.phone,
            method=args.method,
            max_iter=args.max_iter,
            nasal=args.nasal,
            backend_analysis=args.analysis_backend,
        )

    patch_text = format_rust_patch_suggestion(report)
    if args.out_json is not None:
        args.out_json.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"Wrote AbS report -> {args.out_json}")
    else:
        print(json.dumps(report, indent=2, ensure_ascii=False))

    if args.out_rust_patch is not None:
        args.out_rust_patch.write_text(patch_text, encoding="utf-8")
        print(f"Wrote Rust patch suggestion -> {args.out_rust_patch}")


if __name__ == "__main__":
    main()
