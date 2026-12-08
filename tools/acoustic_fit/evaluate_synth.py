#!/usr/bin/env python3
"""
Objective acoustic evaluation & diagnostic scorecard for `klatt-lf-synth`.

Metrics:
  - MultiResLogMel      : Multi-resolution STFT (256/512/1024/2048) log-mel L1 + spectral convergence
  - BarkFormantErr      : Traunmüller Bark-scale weighted distance across VTLN-normalized F1..F4
  - F0SemitoneRMSE      : Length-aligned voiced F0 RMSE in semitones
  - DurRMSE             : Phone interval (or active-duration) RMSE in ms
  - FricCentroidErr     : Unvoiced/fricative spectral centroid difference in Hz
  - NasalVelarCheck     : Detects `[w]`-like low-F2 dips / weak mid-band antiformants on nasals
  - CreakHNRCheck       : Flags harsh electronic buzz-creak (high subharmonic + low HNR/CPP)

Modes:
  1. Single-file / directory diagnostic scorecard:
       python evaluate_synth.py --diag target/demo_audio/
  2. Paired reference vs candidate loss (or in-process `klatt_lf_synth` render):
       python evaluate_synth.py --ref human.wav --cand synth.wav
       python evaluate_synth.py --ref human.wav --synth-text "母は花が好きです" --lang ja --voice female
  3. Before/After A/B regression report:
       python evaluate_synth.py --ab target/demo_audio_before/ target/demo_audio_after/
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

import numpy as np
from scipy import signal

THIS_DIR = Path(__file__).resolve().parent
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

from extract_features import (  # noqa: E402
    KLATT_BASELINES,
    extract_all_features,
    extract_f0,
    extract_formants,
    load_intervals,
    load_wav_mono,
)

NASAL_LABELS = {"m", "n", "ŋ", "ɴ", "ɲ", "ɳ", "ɱ", "N", "NG", "M", "ing", "ang", "eng", "ong", "an", "en", "in"}


def hz_to_bark(f_hz: float) -> float:
    """Traunmüller (1990) critical-band Bark conversion."""
    if f_hz <= 0.0 or not math.isfinite(f_hz):
        return 0.0
    b = (26.81 * f_hz) / (1960.0 + f_hz) - 0.53
    if b < 2.0:
        b += 0.15 * (2.0 - b)
    elif b > 20.1:
        b += 0.22 * (b - 20.1)
    return b


def _mel_filterbank(sr: int, n_fft: int, n_mels: int = 64, fmin: float = 60.0, fmax: Optional[float] = None) -> np.ndarray:
    """Pure-NumPy triangular Mel filterbank (slaney-normalized)."""
    fmax = fmax if fmax is not None else 0.48 * sr

    def hz_to_mel(hz: np.ndarray) -> np.ndarray:
        return 2595.0 * np.log10(1.0 + hz / 700.0)

    def mel_to_hz(mel: np.ndarray) -> np.ndarray:
        return 700.0 * (10.0 ** (mel / 2595.0) - 1.0)

    mels = np.linspace(hz_to_mel(np.array([fmin]))[0], hz_to_mel(np.array([fmax]))[0], n_mels + 2)
    hz_pts = mel_to_hz(mels)
    freqs = np.fft.rfftfreq(n_fft, d=1.0 / sr)
    fb = np.zeros((n_mels, len(freqs)), dtype=np.float64)
    for i in range(n_mels):
        f_l, f_c, f_r = hz_pts[i], hz_pts[i + 1], hz_pts[i + 2]
        up = (freqs - f_l) / max(f_c - f_l, 1e-9)
        down = (f_r - freqs) / max(f_r - f_c, 1e-9)
        fb[i] = np.maximum(0.0, np.minimum(up, down))
        norm = 2.0 / max(f_r - f_l, 1e-9)
        fb[i] *= norm
    return fb


def multi_res_log_mel_loss(
    ref: np.ndarray,
    cand: np.ndarray,
    sr: int,
    fft_sizes: Tuple[int, ...] = (256, 512, 1024, 2048),
) -> Dict[str, float]:
    """Compute MultiResLogMel L1 + spectral convergence across aligned signals."""
    if len(ref) == 0 or len(cand) == 0:
        return {"log_mel_l1": 10.0, "spectral_convergence": 1.0, "total": 11.0}

    # RMS-normalize both so pure gain offset doesn't dominate spectral shape
    r = ref / max(float(np.sqrt(np.mean(ref * ref))), 1e-8)
    c = cand / max(float(np.sqrt(np.mean(cand * cand))), 1e-8)

    # Time-align candidate length to reference via linear resampling if within reasonable mismatch
    if len(c) != len(r):
        x_old = np.linspace(0.0, 1.0, len(c))
        x_new = np.linspace(0.0, 1.0, len(r))
        c = np.interp(x_new, x_old, c)

    l1_list: List[float] = []
    sc_list: List[float] = []
    for n_fft in fft_sizes:
        if len(r) < n_fft:
            continue
        hop = n_fft // 4
        _, _, z_r = signal.stft(r, fs=sr, nperseg=n_fft, noverlap=n_fft - hop, window="hann")
        _, _, z_c = signal.stft(c, fs=sr, nperseg=n_fft, noverlap=n_fft - hop, window="hann")
        m_r = np.abs(z_r)
        m_c = np.abs(z_c)
        fb = _mel_filterbank(sr, n_fft, n_mels=min(64, n_fft // 4))
        mel_r = np.maximum(fb @ (m_r**2), 1e-9)
        mel_c = np.maximum(fb @ (m_c**2), 1e-9)
        l1 = float(np.mean(np.abs(np.log(mel_r) - np.log(mel_c))))
        sc = float(np.linalg.norm(m_r - m_c, ord="fro") / max(float(np.linalg.norm(m_r, ord="fro")), 1e-9))
        l1_list.append(l1)
        sc_list.append(sc)

    mean_l1 = float(np.mean(l1_list)) if l1_list else 0.0
    mean_sc = float(np.mean(sc_list)) if sc_list else 0.0
    return {
        "log_mel_l1": round(mean_l1, 4),
        "spectral_convergence": round(mean_sc, 4),
        "total": round(mean_l1 + 0.5 * mean_sc, 4),
    }


def bark_formant_error(f_ref: List[float], f_cand: List[float]) -> Dict[str, Any]:
    """Compute per-formant and weighted Bark-scale formant error for F1..F4."""
    weights = [0.35, 0.35, 0.20, 0.10]
    per_f: List[float] = []
    w_sum = 0.0
    err_sum = 0.0
    for idx in range(4):
        fr = f_ref[idx] if idx < len(f_ref) else 0.0
        fc = f_cand[idx] if idx < len(f_cand) else 0.0
        if fr > 0.0 and fc > 0.0:
            diff = abs(hz_to_bark(fr) - hz_to_bark(fc))
            per_f.append(round(diff, 4))
            err_sum += weights[idx] * diff
            w_sum += weights[idx]
        else:
            per_f.append(0.0)
    weighted = err_sum / w_sum if w_sum > 0.0 else 0.0
    return {"per_formant_bark": per_f, "weighted_bark": round(weighted, 4)}


def f0_semitone_rmse(f0_ref: np.ndarray, f0_cand: np.ndarray) -> float:
    """Compute voiced F0 RMSE in semitones on linearly length-aligned contours."""
    if len(f0_ref) == 0 or len(f0_cand) == 0:
        return 0.0
    n = max(len(f0_ref), len(f0_cand))
    xr = np.interp(np.linspace(0.0, 1.0, n), np.linspace(0.0, 1.0, len(f0_ref)), f0_ref)
    xc = np.interp(np.linspace(0.0, 1.0, n), np.linspace(0.0, 1.0, len(f0_cand)), f0_cand)
    mask = (xr > 45.0) & (xc > 45.0)
    if not np.any(mask):
        return 0.0
    st_diff = 12.0 * np.log2(xc[mask] / xr[mask])
    return round(float(np.sqrt(np.mean(st_diff**2))), 3)


def nasal_velar_check(feat: Dict[str, Any]) -> Dict[str, Any]:
    """
    Check for `[w]`-like nasal smearing or low-F2 velar collapse on nasal phones
    (or whole-utterance low-to-mid nasal spectral balance when intervals are absent).
    """
    phones = feat.get("phones", [])
    nasal_flags: List[str] = []
    nasal_count = 0
    for ph in phones:
        txt = str(ph.get("text", "")).strip()
        role = str(ph.get("role", "")).lower()
        is_nasal = role == "nasal" or txt in NASAL_LABELS or any(sym in txt for sym in ("ŋ", "ɴ", "ɲ"))
        if not is_nasal:
            continue
        nasal_count += 1
        f2 = float(ph.get("formants_vtln_hz", [0, 0, 0, 0])[1])
        low_to_mid = float(ph.get("nasal_ratio", {}).get("nasal_low_to_mid_db", 0.0))
        if ("ŋ" in txt or txt.endswith("ng") or txt == "NG") and 0.0 < f2 < 1250.0:
            nasal_flags.append(f"{txt}@{ph['xmin']}s: low velar F2={f2:.0f}Hz (risk of [u/w] diphthong)")
        if low_to_mid < 2.0:
            nasal_flags.append(f"{txt}@{ph['xmin']}s: weak nasal murmur ratio={low_to_mid:.1f}dB")

    global_ratio = float(feat.get("nasal_global", {}).get("nasal_low_to_mid_db", 0.0))
    status = "PASS" if not nasal_flags else "WARN"
    return {
        "status": status,
        "checked_nasal_phones": nasal_count,
        "global_low_to_mid_db": round(global_ratio, 2),
        "warnings": nasal_flags[:10],
    }


def creak_hnr_check(feat: Dict[str, Any]) -> Dict[str, Any]:
    """Evaluate phonation health and flag harsh synthetic square-wave buzz creak."""
    ph = feat.get("phonation", {})
    hnr = float(ph.get("hnr_db", 0.0))
    cpp = float(ph.get("cpp_db", 0.0))
    sub_p90 = float(ph.get("subharmonic_p90", 0.0))
    creak_idx = float(ph.get("creak_index", 0.0))

    warnings: List[str] = []
    if hnr < 9.5:
        warnings.append(f"low HNR={hnr:.1f}dB (noisy/rough voicing)")
    if sub_p90 > 0.72 and creak_idx > 0.52:
        warnings.append(f"strong subharmonic buzz (sub_p90={sub_p90:.2f}, creak_idx={creak_idx:.2f})")
    if cpp < 4.0:
        warnings.append(f"low CPP={cpp:.1f}dB")

    return {
        "status": "PASS" if not warnings else "WARN",
        "hnr_db": round(hnr, 2),
        "cpp_db": round(cpp, 2),
        "h1_h2_db": round(float(ph.get("h1_h2_db", 0.0)), 2),
        "creak_index": round(creak_idx, 3),
        "warnings": warnings,
    }


def diagnose_single_wav(
    wav_path: Path,
    gender: str = "auto",
    intervals_path: Optional[Path] = None,
    backend: str = "auto",
) -> Dict[str, Any]:
    feat = extract_all_features(wav_path, gender=gender, intervals_path=intervals_path, backend=backend)
    nasal_chk = nasal_velar_check(feat)
    creak_chk = creak_hnr_check(feat)
    return {
        "file": wav_path.name,
        "duration_sec": feat["duration_sec"],
        "gender": feat["gender"],
        "backends": feat["backends"],
        "peak_dbfs": feat["peak_dbfs"],
        "rms_dbfs": feat["rms_dbfs"],
        "f0_median_hz": feat["f0"]["median_hz"],
        "formants_vtln_hz": feat["formants_vtln_hz"],
        "vtln_scale_vs_klatt": feat["vtln_scale_vs_klatt"],
        "fric_centroid_hz": feat["fricative_moments"]["centroid_hz"],
        "stop_candidates_count": feat["stop_candidates_count"],
        "NasalVelarCheck": nasal_chk,
        "CreakHNRCheck": creak_chk,
    }


def evaluate_pair(
    ref_wav: Path,
    cand_wav: Path,
    gender: str = "auto",
    ref_intervals: Optional[Path] = None,
    cand_intervals: Optional[Path] = None,
    backend: str = "auto",
) -> Dict[str, Any]:
    """Compute full paired objective scorecard between reference WAV and candidate WAV."""
    ref_feat = extract_all_features(ref_wav, gender=gender, intervals_path=ref_intervals, backend=backend)
    resolved_gender = ref_feat["gender"]
    cand_feat = extract_all_features(cand_wav, gender=resolved_gender, intervals_path=cand_intervals, backend=backend)

    target_sr = min(ref_feat["sample_rate"], cand_feat["sample_rate"], 24000)
    ref_audio, _ = load_wav_mono(ref_wav, target_sr=target_sr)
    cand_audio, _ = load_wav_mono(cand_wav, target_sr=target_sr)

    mel = multi_res_log_mel_loss(ref_audio, cand_audio, target_sr)
    bark = bark_formant_error(ref_feat["formants_vtln_hz"], cand_feat["formants_vtln_hz"])

    base = KLATT_BASELINES[resolved_gender]
    _, f0_r, _ = extract_f0(ref_audio, target_sr, base["f0_min"], base["f0_max"], backend=backend)
    _, f0_c, _ = extract_f0(cand_audio, target_sr, base["f0_min"], base["f0_max"], backend=backend)
    f0_rmse = f0_semitone_rmse(f0_r, f0_c)

    # Duration RMSE: per-phone if both have intervals, else utterance duration delta (ms)
    ref_ivs = load_intervals(ref_intervals)
    cand_ivs = load_intervals(cand_intervals)
    if ref_ivs and cand_ivs:
        n_iv = min(len(ref_ivs), len(cand_ivs))
        diffs_ms = [
            ((float(cand_ivs[i]["xmax"]) - float(cand_ivs[i]["xmin"])) - (float(ref_ivs[i]["xmax"]) - float(ref_ivs[i]["xmin"]))) * 1000.0
            for i in range(n_iv)
        ]
        dur_rmse_ms = round(float(np.sqrt(np.mean(np.square(diffs_ms)))), 2)
    else:
        dur_rmse_ms = round(abs(cand_feat["duration_sec"] - ref_feat["duration_sec"]) * 1000.0, 2)

    fric_err_hz = round(
        abs(cand_feat["fricative_moments"]["centroid_hz"] - ref_feat["fricative_moments"]["centroid_hz"]),
        1,
    )

    # Composite AbS scalar loss (lower is better)
    composite_loss = (
        1.00 * mel["total"]
        + 1.60 * bark["weighted_bark"]
        + 0.15 * f0_rmse
        + 0.0005 * fric_err_hz
    )

    return {
        "ref": str(ref_wav),
        "cand": str(cand_wav),
        "gender": resolved_gender,
        "composite_loss": round(composite_loss, 4),
        "MultiResLogMel": mel,
        "BarkFormantErr": bark,
        "F0SemitoneRMSE": f0_rmse,
        "DurRMSE_ms": dur_rmse_ms,
        "FricCentroidErr_hz": fric_err_hz,
        "NasalVelarCheck": nasal_velar_check(cand_feat),
        "CreakHNRCheck": creak_hnr_check(cand_feat),
    }


def compare_ab_dirs(before: Path, after: Path, gender: str = "auto", backend: str = "auto") -> Dict[str, Any]:
    """Run paired A/B diagnostic delta across matching WAV filenames in two directories (or two files)."""
    if before.is_file() and after.is_file():
        pairs = [(before, after)]
    else:
        after_map = {p.name: p for p in sorted(after.glob("*.wav"))}
        pairs = [(p, after_map[p.name]) for p in sorted(before.glob("*.wav")) if p.name in after_map]

    rows: List[Dict[str, Any]] = []
    for p_before, p_after in pairs:
        d_b = diagnose_single_wav(p_before, gender=gender, backend=backend)
        d_a = diagnose_single_wav(p_after, gender=gender, backend=backend)
        pair_dist = evaluate_pair(p_before, p_after, gender=d_b["gender"], backend=backend)
        rows.append(
            {
                "file": p_before.name,
                "hnr_before_db": d_b["CreakHNRCheck"]["hnr_db"],
                "hnr_after_db": d_a["CreakHNRCheck"]["hnr_db"],
                "hnr_delta_db": round(d_a["CreakHNRCheck"]["hnr_db"] - d_b["CreakHNRCheck"]["hnr_db"], 2),
                "creak_before": d_b["CreakHNRCheck"]["creak_index"],
                "creak_after": d_a["CreakHNRCheck"]["creak_index"],
                "fric_centroid_before_hz": d_b["fric_centroid_hz"],
                "fric_centroid_after_hz": d_a["fric_centroid_hz"],
                "log_mel_change": pair_dist["MultiResLogMel"]["log_mel_l1"],
                "bark_formant_shift": pair_dist["BarkFormantErr"]["weighted_bark"],
                "creak_status_after": d_a["CreakHNRCheck"]["status"],
            }
        )
    return {"pairs_compared": len(rows), "results": rows}


def render_with_klatt_py(text: str, lang: str, voice: str, out_wav: Path) -> Path:
    """Render candidate audio in-process using installed `klatt_lf_synth`."""
    import klatt_lf_synth as kls  # type: ignore

    res = kls.speak_to_wav(text, lang=lang, voice=voice)
    wav_bytes = bytes(res.wav_bytes) if hasattr(res, "wav_bytes") else bytes(res)
    out_wav.write_bytes(wav_bytes)
    return out_wav


def main() -> None:
    ap = argparse.ArgumentParser(description="Evaluate klatt-lf-synth WAV outputs & compute acoustic scorecard.")
    ap.add_argument("--diag", type=Path, default=None, help="Run diagnostic scorecard on a WAV file or directory")
    ap.add_argument("--ref", type=Path, default=None, help="Reference WAV path for paired comparison")
    ap.add_argument("--cand", type=Path, default=None, help="Candidate WAV path for paired comparison")
    ap.add_argument("--ref-intervals", type=Path, default=None, help="Optional reference TextGrid/JSON intervals")
    ap.add_argument("--cand-intervals", type=Path, default=None, help="Optional candidate TextGrid/JSON intervals")
    ap.add_argument("--synth-text", type=str, default=None, help="Synthesize candidate via klatt_lf_synth instead of --cand")
    ap.add_argument("--lang", type=str, default="auto", help="Language for --synth-text (zh/ja/en/ipa/auto)")
    ap.add_argument("--voice", type=str, default="female", help="Voice for --synth-text")
    ap.add_argument("--ab", nargs=2, type=Path, default=None, metavar=("BEFORE", "AFTER"), help="A/B comparison on two WAVs or dirs")
    ap.add_argument("--gender", default="auto", choices=["auto", "female", "male"])
    ap.add_argument("--backend", default="auto", choices=["auto", "praat", "lpc", "world"])
    ap.add_argument("--out", type=Path, default=None, help="Write JSON scorecard to path")
    args = ap.parse_args()

    result: Any
    if args.diag is not None:
        if args.diag.is_dir():
            wavs = sorted(p for p in args.diag.glob("*.wav") if not p.name.startswith("00_"))
            rows = [diagnose_single_wav(w, gender=args.gender, backend=args.backend) for w in wavs]
            result = {"directory": str(args.diag), "count": len(rows), "clips": rows}
        else:
            result = diagnose_single_wav(args.diag, gender=args.gender, intervals_path=args.ref_intervals, backend=args.backend)
    elif args.ab is not None:
        result = compare_ab_dirs(args.ab[0], args.ab[1], gender=args.gender, backend=args.backend)
    elif args.ref is not None:
        cand_path = args.cand
        tmp_path: Optional[Path] = None
        if cand_path is None and args.synth_text is not None:
            tmp_path = THIS_DIR / "_tmp_eval_cand.wav"
            cand_path = render_with_klatt_py(args.synth_text, args.lang, args.voice, tmp_path)
        if cand_path is None:
            ap.error("Paired mode requires --cand or --synth-text.")
        try:
            result = evaluate_pair(
                args.ref,
                cand_path,
                gender=args.gender,
                ref_intervals=args.ref_intervals,
                cand_intervals=args.cand_intervals,
                backend=args.backend,
            )
        finally:
            if tmp_path is not None and tmp_path.exists():
                tmp_path.unlink(missing_ok=True)
    else:
        ap.error("Specify one of --diag, --ab, or --ref.")

    payload = json.dumps(result, indent=2, ensure_ascii=False)
    if args.out is not None:
        args.out.write_text(payload, encoding="utf-8")
        print(f"Wrote scorecard -> {args.out}")
    else:
        print(payload)


if __name__ == "__main__":
    main()
