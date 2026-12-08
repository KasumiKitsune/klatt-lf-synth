#!/usr/bin/env python3
"""
Acoustic feature extractor for `klatt-lf-synth` offline calibration & QA.

Supports:
  - WAV audio loading (24/48 kHz mono auto-converted) + optional Praat `.TextGrid` or JSON intervals
  - F0 tracking (Praat-Parselmouth AC when available, pure NumPy/SciPy YIN fallback)
  - F1..F4 & B1..B4 extraction (Praat Burg when available, pure NumPy/SciPy pre-emphasized LPC root fallback)
  - Fricative/burst spectral moments (centroid, spread, skewness, kurtosis)
  - Nasal murmur low-band vs mid-band dip & velar F2 diagnostics
  - Stop closure & VOT landmark estimation
  - Phonation / creakiness metrics (H1-H2, CPP, HNR, subharmonic creak index)
  - VTLN speaker normalization to `klatt-types` Female/Male baselines
"""

from __future__ import annotations

import argparse
import json
import math
import re
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

import numpy as np
from scipy import signal

try:
    import soundfile as sf
except ImportError:  # pragma: no cover
    sf = None
    from scipy.io import wavfile as scipy_wavfile

try:
    import parselmouth  # type: ignore

    HAS_PARSELMOUTH = True
except ImportError:
    parselmouth = None
    HAS_PARSELMOUTH = False

try:
    import pyworld as pw  # type: ignore

    HAS_PYWORLD = True
except ImportError:
    pw = None
    HAS_PYWORLD = False


# `klatt-types` / `klatt-core` neutral vocal tract baselines (Hz)
KLATT_BASELINES: Dict[str, Dict[str, Any]] = {
    "female": {
        "f0": 222.0,
        "formants": [500.0, 1520.0, 2720.0, 3920.0],
        "bws": [84.0, 105.0, 144.0, 212.0],
        "formant_ceiling": 5500.0,
        "f0_min": 95.0,
        "f0_max": 480.0,
    },
    "male": {
        "f0": 128.0,
        "formants": [440.0, 1320.0, 2380.0, 3420.0],
        "bws": [76.0, 95.0, 130.0, 190.0],
        "formant_ceiling": 5000.0,
        "f0_min": 55.0,
        "f0_max": 280.0,
    },
}


def load_wav_mono(path: Path, target_sr: Optional[int] = None) -> Tuple[np.ndarray, int]:
    """Load WAV as float64 mono in [-1, 1], optionally resampling to `target_sr`."""
    if sf is not None:
        audio, sr = sf.read(str(path), dtype="float64", always_2d=False)
    else:
        sr, raw = scipy_wavfile.read(str(path))
        if np.issubdtype(raw.dtype, np.integer):
            max_val = float(np.iinfo(raw.dtype).max)
            audio = raw.astype(np.float64) / max_val
        else:
            audio = raw.astype(np.float64)
    if audio.ndim == 2:
        audio = np.mean(audio, axis=1)
    audio = np.nan_to_num(audio, nan=0.0, posinf=0.0, neginf=0.0)
    if target_sr is not None and sr != target_sr and len(audio) > 0:
        g = math.gcd(int(sr), int(target_sr))
        audio = signal.resample_poly(audio, target_sr // g, sr // g)
        sr = target_sr
    return audio.astype(np.float64), int(sr)


def parse_textgrid_phones(path: Path, tier_hint: str = "phone") -> List[Dict[str, Any]]:
    """Parse standard Praat ooTextFile TextGrid interval tier into [{xmin, xmax, text}]."""
    text = path.read_text(encoding="utf-8", errors="replace")
    tier_blocks = re.split(r"item\s*\[\d+\]\s*:", text)[1:]
    chosen_intervals: List[Dict[str, Any]] = []
    fallback_intervals: List[Dict[str, Any]] = []

    interval_re = re.compile(
        r"xmin\s*=\s*([0-9.eE+-]+)\s*xmax\s*=\s*([0-9.eE+-]+)\s*text\s*=\s*\"([^\"]*)\"",
        re.MULTILINE,
    )
    name_re = re.compile(r"name\s*=\s*\"([^\"]*)\"")

    for block in tier_blocks:
        if "IntervalTier" not in block:
            continue
        m_name = name_re.search(block)
        tname = m_name.group(1).lower() if m_name else ""
        # Skip tier header xmin/xmax by searching after `intervals [`
        body_idx = block.find("intervals [")
        if body_idx < 0:
            continue
        items = [
            {"xmin": float(a), "xmax": float(b), "text": lab.strip()}
            for a, b, lab in interval_re.findall(block[body_idx:])
        ]
        if not fallback_intervals:
            fallback_intervals = items
        if tier_hint.lower() in tname:
            chosen_intervals = items
            break

    return chosen_intervals if chosen_intervals else fallback_intervals


def load_intervals(path: Optional[Path]) -> List[Dict[str, Any]]:
    """Load phone intervals from a `.TextGrid` or `.json` file."""
    if path is None:
        return []
    suffix = path.suffix.lower()
    if suffix == ".textgrid":
        return parse_textgrid_phones(path)
    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, dict):
        if "phones" in data and isinstance(data["phones"], list):
            return data["phones"]
        if "ground_truth" in data and isinstance(data["ground_truth"], dict):
            return data["ground_truth"].get("phones", [])
    if isinstance(data, list):
        return data
    return []


def infer_gender_from_f0(median_f0: float) -> str:
    if not math.isfinite(median_f0) or median_f0 <= 0.0:
        return "female"
    return "male" if median_f0 < 168.0 else "female"


def _yin_f0_frame(frame: np.ndarray, sr: int, f0_min: float, f0_max: float) -> Tuple[float, float]:
    """Single-frame YIN pitch estimator returning (f0_hz, aperiodicity)."""
    n = len(frame)
    tau_min = max(2, int(sr / max(f0_max, 50.0)))
    tau_max = min(n // 2, int(sr / max(f0_min, 40.0)))
    if tau_max <= tau_min + 2:
        return 0.0, 1.0

    x = frame - np.mean(frame)
    energy = float(np.dot(x, x))
    if energy < 1e-8:
        return 0.0, 1.0

    # FFT autocorrelation for speed
    fft_n = 1 << (2 * n - 1).bit_length()
    spec = np.fft.rfft(x, n=fft_n)
    ac = np.fft.irfft(spec * np.conj(spec), n=fft_n)[: tau_max + 1]
    sq = np.cumsum(x * x)
    # Difference function d(tau)
    taus = np.arange(1, tau_max + 1)
    # Approximate stationary-window difference function
    e0 = sq[n - 1]
    d = np.maximum(0.0, 2.0 * (e0 - ac[1 : tau_max + 1]))
    cmnd = np.ones(tau_max + 1, dtype=np.float64)
    running = np.cumsum(d)
    cmnd[1:] = d * taus / np.maximum(running, 1e-12)

    sub = cmnd[tau_min : tau_max + 1]
    thresh = 0.20
    below = np.where(sub < thresh)[0]
    if len(below) > 0:
        idx = int(below[0]) + tau_min
        while idx + 1 <= tau_max and cmnd[idx + 1] < cmnd[idx]:
            idx += 1
    else:
        idx = int(np.argmin(sub)) + tau_min
        if cmnd[idx] > 0.38:
            return 0.0, float(cmnd[idx])

    # Parabolic interpolation
    if 1 <= idx < tau_max:
        y0, y1, y2 = cmnd[idx - 1], cmnd[idx], cmnd[idx + 1]
        denom = y0 - 2.0 * y1 + y2
        shift = 0.5 * (y0 - y2) / denom if abs(denom) > 1e-12 else 0.0
        tau_ref = float(idx) + float(np.clip(shift, -0.5, 0.5))
    else:
        tau_ref = float(idx)

    f0 = sr / max(tau_ref, 1.0)
    if f0 < f0_min or f0 > f0_max:
        return 0.0, 1.0
    return float(f0), float(cmnd[idx])


def extract_f0(
    audio: np.ndarray,
    sr: int,
    f0_min: float,
    f0_max: float,
    hop_sec: float = 0.010,
    backend: str = "auto",
) -> Tuple[np.ndarray, np.ndarray, str]:
    """Extract F0 contour (times_sec, f0_hz_with_0_unvoiced, backend_used)."""
    if backend in ("auto", "praat") and HAS_PARSELMOUTH:
        snd = parselmouth.Sound(audio, sampling_frequency=float(sr))
        pitch = snd.to_pitch_ac(
            time_step=hop_sec,
            pitch_floor=f0_min,
            pitch_ceiling=f0_max,
        )
        times = np.asarray(pitch.xs(), dtype=np.float64)
        vals = np.asarray(pitch.selected_array["frequency"], dtype=np.float64)
        vals = np.where(np.isfinite(vals) & (vals > 0.0), vals, 0.0)
        return times, vals, "praat"

    if backend == "world" and HAS_PYWORLD:
        f0, times = pw.harvest(audio, sr, f0_floor=f0_min, f0_ceil=f0_max, frame_period=hop_sec * 1000.0)
        return times, f0, "world"

    win_len = max(256, int(round(0.040 * sr)))
    hop = max(64, int(round(hop_sec * sr)))
    n_frames = max(1, 1 + max(0, len(audio) - win_len) // hop)
    times = np.zeros(n_frames, dtype=np.float64)
    f0 = np.zeros(n_frames, dtype=np.float64)
    rms_all = float(np.sqrt(np.mean(audio * audio)) + 1e-12)
    for i in range(n_frames):
        s0 = i * hop
        frame = audio[s0 : s0 + win_len]
        if len(frame) < win_len:
            frame = np.pad(frame, (0, win_len - len(frame)))
        times[i] = (s0 + 0.5 * win_len) / sr
        if float(np.sqrt(np.mean(frame * frame))) < 0.04 * rms_all:
            continue
        f_val, _ = _yin_f0_frame(frame, sr, f0_min, f0_max)
        f0[i] = f_val
    return times, f0, "yin"


def _levinson_durbin(r: np.ndarray, order: int) -> np.ndarray:
    """Solve Yule-Walker equations for LPC polynomial a[0..order] with a[0]=1."""
    a = np.zeros(order + 1, dtype=np.float64)
    a[0] = 1.0
    if r[0] <= 1e-15:
        return a
    e = float(r[0])
    for i in range(1, order + 1):
        acc = float(r[i])
        for j in range(1, i):
            acc += a[j] * float(r[i - j])
        k = -acc / max(e, 1e-15)
        k = float(np.clip(k, -0.995, 0.995))
        a_prev = a.copy()
        a[i] = k
        for j in range(1, i):
            a[j] = a_prev[j] + k * a_prev[i - j]
        e *= max(1.0 - k * k, 1e-9)
    return a


def _lpc_formants_frame(
    frame: np.ndarray, sr: int, ceiling_hz: float, order: Optional[int] = None
) -> Tuple[List[float], List[float]]:
    """Extract F1..F4 and B1..B4 from one windowed frame via pre-emphasized LPC roots."""
    # Resample locally to 2 * ceiling_hz so LPC poles map cleanly onto vocal tract resonances
    lpc_sr = int(round(2.0 * ceiling_hz))
    if sr != lpc_sr:
        g = math.gcd(sr, lpc_sr)
        x = signal.resample_poly(frame, lpc_sr // g, sr // g)
    else:
        x = frame.copy()

    # Pre-emphasis + Hamming window
    if len(x) < 32:
        return [math.nan] * 4, [math.nan] * 4
    x = np.append(x[0], x[1:] - 0.97 * x[:-1])
    x = x * np.hamming(len(x))
    p = order if order is not None else int(round(lpc_sr / 1000.0)) + 2
    p = max(10, min(16, p))

    ac = np.correlate(x, x, mode="full")[len(x) - 1 : len(x) + p]
    if ac[0] <= 1e-14:
        return [math.nan] * 4, [math.nan] * 4

    a = _levinson_durbin(ac, p)
    roots = np.roots(a)
    roots = roots[np.imag(roots) >= 0.0]

    candidates: List[Tuple[float, float]] = []
    for z in roots:
        mag = abs(z)
        if mag <= 0.15 or mag >= 0.9995:
            continue
        ang = math.atan2(z.imag, z.real)
        freq = ang * (lpc_sr / (2.0 * math.pi))
        bw = -(lpc_sr / math.pi) * math.log(mag)
        if 140.0 <= freq <= (ceiling_hz - 150.0) and 25.0 <= bw <= 650.0:
            candidates.append((freq, bw))

    candidates.sort(key=lambda item: item[0])
    f_out = [candidates[i][0] if i < len(candidates) else math.nan for i in range(4)]
    b_out = [candidates[i][1] if i < len(candidates) else math.nan for i in range(4)]
    return f_out, b_out


def extract_formants(
    audio: np.ndarray,
    sr: int,
    ceiling_hz: float,
    hop_sec: float = 0.010,
    backend: str = "auto",
) -> Tuple[np.ndarray, np.ndarray, np.ndarray, str]:
    """Extract F1..F4 (T, 4) and B1..B4 (T, 4) contours."""
    if backend in ("auto", "praat") and HAS_PARSELMOUTH:
        snd = parselmouth.Sound(audio, sampling_frequency=float(sr))
        formant = snd.to_formant_burg(
            time_step=hop_sec,
            max_number_of_formants=5.0,
            maximum_formant=ceiling_hz,
            window_length=0.025,
            pre_emphasis_from=50.0,
        )
        times = np.asarray(formant.xs(), dtype=np.float64)
        f_mat = np.full((len(times), 4), np.nan, dtype=np.float64)
        b_mat = np.full((len(times), 4), np.nan, dtype=np.float64)
        for ti, t in enumerate(times):
            for fi in range(4):
                fv = formant.get_value_at_time(fi + 1, float(t))
                bv = formant.get_bandwidth_at_time(fi + 1, float(t))
                if fv is not None and math.isfinite(fv) and fv > 0.0:
                    f_mat[ti, fi] = fv
                if bv is not None and math.isfinite(bv) and bv > 0.0:
                    b_mat[ti, fi] = bv
        return times, f_mat, b_mat, "praat"

    win_len = max(256, int(round(0.025 * sr)))
    hop = max(64, int(round(hop_sec * sr)))
    n_frames = max(1, 1 + max(0, len(audio) - win_len) // hop)
    times = np.zeros(n_frames, dtype=np.float64)
    f_mat = np.full((n_frames, 4), np.nan, dtype=np.float64)
    b_mat = np.full((n_frames, 4), np.nan, dtype=np.float64)
    for i in range(n_frames):
        s0 = i * hop
        frame = audio[s0 : s0 + win_len]
        if len(frame) < win_len:
            frame = np.pad(frame, (0, win_len - len(frame)))
        times[i] = (s0 + 0.5 * win_len) / sr
        fs, bs = _lpc_formants_frame(frame, sr, ceiling_hz)
        f_mat[i, :] = fs
        b_mat[i, :] = bs
    return times, f_mat, b_mat, "lpc"


def compute_spectral_moments(audio: np.ndarray, sr: int, fmin: float = 200.0) -> Dict[str, float]:
    """Compute power-spectrum moments (centroid, spread, skewness, kurtosis)."""
    if len(audio) < 32:
        return {"centroid_hz": 0.0, "spread_hz": 0.0, "skewness": 0.0, "kurtosis": 0.0}
    win = np.hanning(len(audio))
    n_fft = max(512, 1 << (len(audio) - 1).bit_length())
    mag = np.abs(np.fft.rfft(audio * win, n=n_fft)) ** 2
    freqs = np.fft.rfftfreq(n_fft, d=1.0 / sr)
    mask = freqs >= fmin
    freqs = freqs[mask]
    p = mag[mask]
    total = float(np.sum(p))
    if total <= 1e-18:
        return {"centroid_hz": 0.0, "spread_hz": 0.0, "skewness": 0.0, "kurtosis": 0.0}
    p = p / total
    mu = float(np.sum(freqs * p))
    diff = freqs - mu
    var = float(np.sum((diff**2) * p))
    sd = math.sqrt(max(var, 1e-9))
    skew = float(np.sum((diff**3) * p) / (sd**3))
    kurt = float(np.sum((diff**4) * p) / (sd**4) - 3.0)
    return {
        "centroid_hz": round(mu, 2),
        "spread_hz": round(sd, 2),
        "skewness": round(skew, 3),
        "kurtosis": round(kurt, 3),
    }


def compute_phonation_metrics(
    audio: np.ndarray, sr: int, f0_times: np.ndarray, f0_vals: np.ndarray
) -> Dict[str, float]:
    """Compute H1-H2 (dB), CPP (dB), HNR (dB), and subharmonic/jitter creak index."""
    voiced_idx = np.where(f0_vals > 45.0)[0]
    if len(voiced_idx) == 0:
        return {
            "h1_h2_db": 0.0,
            "cpp_db": 0.0,
            "hnr_db": 0.0,
            "subharmonic_ratio": 0.0,
            "f0_jitter_pct": 0.0,
            "creak_index": 0.0,
        }

    win_len = max(512, int(round(0.040 * sr)))
    n_fft = 1 << (win_len - 1).bit_length()
    freqs = np.fft.rfftfreq(n_fft, d=1.0 / sr)
    win = np.hanning(win_len)
    # Boersma (1993) window autocorrelation normalization prevents low-F0 HNR underestimate
    ac_win = np.correlate(win, win, mode="full")[win_len - 1 :]
    ac_win = np.maximum(ac_win / max(float(ac_win[0]), 1e-12), 1e-6)

    h1_h2_list: List[float] = []
    cpp_list: List[float] = []
    sub_list: List[float] = []
    hnr_list: List[float] = []

    step = max(1, len(voiced_idx) // 80)
    for idx in voiced_idx[::step]:
        f0 = float(f0_vals[idx])
        c = int(round(f0_times[idx] * sr))
        s0 = max(0, c - win_len // 2)
        seg = audio[s0 : s0 + win_len]
        if len(seg) < win_len:
            seg = np.pad(seg, (0, win_len - len(seg)))
        seg = seg - np.mean(seg)
        if float(np.sqrt(np.mean(seg * seg))) < 1e-4:
            continue

        spec = np.abs(np.fft.rfft(seg * win, n=n_fft)) + 1e-12
        log_mag = 20.0 * np.log10(spec)

        def peak_near(target_hz: float, tol_hz: float) -> float:
            m = (freqs >= max(20.0, target_hz - tol_hz)) & (freqs <= target_hz + tol_hz)
            return float(np.max(log_mag[m])) if np.any(m) else -120.0

        tol = max(15.0, 0.12 * f0)
        h1 = peak_near(f0, tol)
        h2 = peak_near(2.0 * f0, tol)
        h_half = peak_near(0.5 * f0, max(10.0, 0.10 * f0))
        h1_h2_list.append(h1 - h2)
        # Subharmonic prominence (creak / diplophonia marker): energy at 0.5*F0 relative to H1
        sub_list.append(10.0 ** ((h_half - h1) / 20.0))

        # Cepstral Peak Prominence (CPP)
        cep = np.fft.irfft(np.log(spec)).real
        q_min = max(4, int(sr / 480.0))
        q_max = min(len(cep) // 2, int(sr / 55.0))
        if q_max > q_min + 4:
            q_axis = np.arange(q_min, q_max, dtype=np.float64)
            q_vals = cep[q_min:q_max]
            slope, intercept = np.polyfit(q_axis, q_vals, 1)
            trend = slope * q_axis + intercept
            peak_i = int(np.argmax(q_vals))
            cpp_list.append(float((q_vals[peak_i] - trend[peak_i]) * 20.0 / math.log(10.0)))

        # Boersma-normalized short-lag autocorrelation HNR
        ac = np.correlate(seg * win, seg * win, mode="full")[win_len - 1 :]
        if ac[0] > 1e-12:
            lag = int(round(sr / f0))
            lo = max(2, lag - 3)
            hi = min(len(ac) - 1, lag + 4)
            if hi > lo:
                r_norm = (ac[lo:hi] / ac[0]) / ac_win[lo:hi]
                r_max = float(np.clip(np.max(r_norm), 0.01, 0.999))
                hnr_list.append(10.0 * math.log10(r_max / max(1.0 - r_max, 1e-6)))

    # Local F0 jitter on contiguous voiced frames
    vf0 = f0_vals[voiced_idx]
    diffs = []
    for k in range(1, len(voiced_idx)):
        if voiced_idx[k] == voiced_idx[k - 1] + 1:
            diffs.append(abs(vf0[k] - vf0[k - 1]) / max(0.5 * (vf0[k] + vf0[k - 1]), 1.0))
    jitter_pct = 100.0 * float(np.median(diffs)) if diffs else 0.0

    sub_med = float(np.median(sub_list)) if sub_list else 0.0
    sub_p90 = float(np.percentile(sub_list, 90)) if sub_list else 0.0
    hnr_med = float(np.median(hnr_list)) if hnr_list else 0.0
    cpp_med = float(np.median(cpp_list)) if cpp_list else 0.0
    h1_h2_med = float(np.median(h1_h2_list)) if h1_h2_list else 0.0

    # Composite creak index in [0, 1] combining subharmonic ratio + jitter + low-HNR dips
    creak_index = float(np.clip(0.55 * sub_p90 + 0.04 * jitter_pct + max(0.0, (12.0 - hnr_med) / 30.0), 0.0, 1.0))

    return {
        "h1_h2_db": round(h1_h2_med, 2),
        "cpp_db": round(cpp_med, 2),
        "hnr_db": round(hnr_med, 2),
        "subharmonic_ratio": round(sub_med, 3),
        "subharmonic_p90": round(sub_p90, 3),
        "f0_jitter_pct": round(jitter_pct, 3),
        "creak_index": round(creak_index, 3),
    }


def compute_nasal_band_ratio(audio: np.ndarray, sr: int) -> Dict[str, float]:
    """Compute low-band nasal murmur (150-450 Hz) vs mid-band oral (800-2200 Hz) energy ratio (dB)."""
    if len(audio) < 64:
        return {"low_band_db": -120.0, "mid_band_db": -120.0, "nasal_low_to_mid_db": 0.0}
    n_fft = max(512, 1 << (len(audio) - 1).bit_length())
    p = np.abs(np.fft.rfft(audio * np.hanning(len(audio)), n=n_fft)) ** 2
    freqs = np.fft.rfftfreq(n_fft, d=1.0 / sr)
    low = float(np.sum(p[(freqs >= 150.0) & (freqs <= 450.0)])) + 1e-18
    mid = float(np.sum(p[(freqs >= 800.0) & (freqs <= 2200.0)])) + 1e-18
    low_db = 10.0 * math.log10(low)
    mid_db = 10.0 * math.log10(mid)
    return {
        "low_band_db": round(low_db, 2),
        "mid_band_db": round(mid_db, 2),
        "nasal_low_to_mid_db": round(low_db - mid_db, 2),
    }


def estimate_stop_landmarks(audio: np.ndarray, sr: int, f0_times: np.ndarray, f0_vals: np.ndarray) -> List[Dict[str, float]]:
    """Detect candidate stop closures & burst-to-voicing VOT intervals from envelope + F0."""
    hop = max(24, int(round(0.002 * sr)))
    win = max(48, int(round(0.006 * sr)))
    n_frames = max(1, (len(audio) - win) // hop)
    rms = np.zeros(n_frames, dtype=np.float64)
    hf_rms = np.zeros(n_frames, dtype=np.float64)
    # High-pass >= 1500 Hz for burst detection
    sos = signal.butter(4, min(1500.0, 0.45 * sr) / (0.5 * sr), btype="highpass", output="sos")
    hf = signal.sosfiltfilt(sos, audio) if len(audio) > 32 else audio

    for i in range(n_frames):
        s0 = i * hop
        rms[i] = math.sqrt(float(np.mean(audio[s0 : s0 + win] ** 2)) + 1e-18)
        hf_rms[i] = math.sqrt(float(np.mean(hf[s0 : s0 + win] ** 2)) + 1e-18)

    peak_rms = float(np.percentile(rms, 95)) + 1e-9
    low_mask = rms < (0.06 * peak_rms)
    stops: List[Dict[str, float]] = []
    i = 0
    while i < n_frames:
        if low_mask[i]:
            j = i
            while j < n_frames and low_mask[j]:
                j += 1
            dur_ms = (j - i) * hop * 1000.0 / sr
            # Candidate closure between 20 ms and 180 ms, not at very start/end silence
            if 20.0 <= dur_ms <= 180.0 and i > 10 and j + 10 < n_frames:
                burst_slice = hf_rms[j : min(n_frames, j + int(0.030 * sr / hop))]
                if len(burst_slice) > 0 and float(np.max(burst_slice)) > 0.08 * peak_rms:
                    t_rel = j * hop / sr
                    # Estimate VOT until next voiced F0 frame
                    v_after = f0_times[(f0_times >= t_rel) & (f0_vals > 45.0)]
                    vot_ms = float((v_after[0] - t_rel) * 1000.0) if len(v_after) > 0 else 0.0
                    stops.append(
                        {
                            "closure_start_sec": round(i * hop / sr, 4),
                            "release_sec": round(t_rel, 4),
                            "closure_dur_ms": round(dur_ms, 1),
                            "vot_ms": round(float(np.clip(vot_ms, 0.0, 140.0)), 1),
                        }
                    )
            i = j
        else:
            i += 1
    return stops[:40]


def extract_all_features(
    wav_path: Path,
    gender: str = "auto",
    intervals_path: Optional[Path] = None,
    backend: str = "auto",
) -> Dict[str, Any]:
    """Run complete acoustic feature extraction on a WAV file."""
    audio, sr = load_wav_mono(wav_path)
    duration_sec = len(audio) / float(sr) if sr > 0 else 0.0
    peak = float(np.max(np.abs(audio))) if len(audio) > 0 else 0.0
    rms = float(np.sqrt(np.mean(audio * audio))) if len(audio) > 0 else 0.0
    peak_dbfs = 20.0 * math.log10(max(peak, 1e-12))
    rms_dbfs = 20.0 * math.log10(max(rms, 1e-12))

    # First pass F0 with wide range if gender == auto
    if gender == "auto":
        f0_t, f0_v, f0_backend = extract_f0(audio, sr, 55.0, 480.0, backend=backend)
        voiced_v = f0_v[f0_v > 45.0]
        med_f0 = float(np.median(voiced_v)) if len(voiced_v) > 0 else 200.0
        resolved_gender = infer_gender_from_f0(med_f0)
    else:
        resolved_gender = "male" if gender.lower().startswith("m") else "female"
        base = KLATT_BASELINES[resolved_gender]
        f0_t, f0_v, f0_backend = extract_f0(audio, sr, base["f0_min"], base["f0_max"], backend=backend)

    base = KLATT_BASELINES[resolved_gender]
    if gender == "auto":
        # Re-refine F0 with gender-specific pitch floor/ceiling
        f0_t, f0_v, f0_backend = extract_f0(audio, sr, base["f0_min"], base["f0_max"], backend=backend)

    voiced_mask = f0_v > 45.0
    voiced_f0 = f0_v[voiced_mask]
    f0_stats = {
        "median_hz": round(float(np.median(voiced_f0)), 2) if len(voiced_f0) else 0.0,
        "mean_hz": round(float(np.mean(voiced_f0)), 2) if len(voiced_f0) else 0.0,
        "p10_hz": round(float(np.percentile(voiced_f0, 10)), 2) if len(voiced_f0) else 0.0,
        "p90_hz": round(float(np.percentile(voiced_f0, 90)), 2) if len(voiced_f0) else 0.0,
        "voiced_ratio": round(float(np.mean(voiced_mask)), 3) if len(f0_v) else 0.0,
        "f0_scale_vs_klatt": round(
            (float(np.median(voiced_f0)) / base["f0"]) if len(voiced_f0) else 1.0, 4
        ),
    }

    form_t, f_mat, b_mat, form_backend = extract_formants(
        audio, sr, ceiling_hz=base["formant_ceiling"], backend=backend
    )

    # Align voiced mask onto formant frame times
    f0_at_form = np.interp(form_t, f0_t, f0_v, left=0.0, right=0.0) if len(f0_t) else np.zeros(len(form_t))
    vf_mask = f0_at_form > 45.0

    med_f = []
    med_b = []
    for fi in range(4):
        vals_f = f_mat[vf_mask, fi]
        vals_f = vals_f[np.isfinite(vals_f)]
        vals_b = b_mat[vf_mask, fi]
        vals_b = vals_b[np.isfinite(vals_b)]
        med_f.append(round(float(np.median(vals_f)), 1) if len(vals_f) else 0.0)
        med_b.append(round(float(np.median(vals_b)), 1) if len(vals_b) else 0.0)

    # VTLN vocal-tract scale relative to Klatt baseline using F3 & F4 geometric mean
    ratios = []
    for idx in (2, 3):
        if med_f[idx] > 0.0:
            ratios.append(med_f[idx] / base["formants"][idx])
    vt_scale_speaker = float(np.exp(np.mean(np.log(ratios)))) if ratios else 1.0
    vt_scale_speaker = float(np.clip(vt_scale_speaker, 0.78, 1.28))
    norm_f = [round(v / vt_scale_speaker, 1) if v > 0.0 else 0.0 for v in med_f]

    # Unvoiced / fricative frames spectral moments
    hop = max(64, int(round(0.010 * sr)))
    win = max(256, int(round(0.025 * sr)))
    fric_chunks = []
    for ti, t in enumerate(f0_t):
        if f0_v[ti] <= 0.0:
            c = int(round(t * sr))
            seg = audio[max(0, c - win // 2) : min(len(audio), c + win // 2)]
            if len(seg) >= 64 and float(np.sqrt(np.mean(seg * seg))) > 0.08 * rms:
                fric_chunks.append(seg)
    if fric_chunks:
        fric_audio = np.concatenate(fric_chunks[:40])
        fric_moments = compute_spectral_moments(fric_audio, sr, fmin=1000.0)
    else:
        fric_moments = compute_spectral_moments(audio, sr, fmin=1000.0)

    phonation = compute_phonation_metrics(audio, sr, f0_t, f0_v)
    nasal_global = compute_nasal_band_ratio(audio, sr)
    stops = estimate_stop_landmarks(audio, sr, f0_t, f0_v)

    # Optional per-interval phone statistics
    intervals = load_intervals(intervals_path)
    phone_features: List[Dict[str, Any]] = []
    for iv in intervals:
        xmin = float(iv.get("xmin", 0.0))
        xmax = float(iv.get("xmax", 0.0))
        label = str(iv.get("text", "")).strip()
        if not label or xmax - xmin < 0.010:
            continue
        s0 = max(0, int(round(xmin * sr)))
        s1 = min(len(audio), int(round(xmax * sr)))
        seg = audio[s0:s1]
        m_f = (form_t >= xmin) & (form_t <= xmax)
        pf = []
        pb = []
        for fi in range(4):
            v = f_mat[m_f, fi]
            v = v[np.isfinite(v)]
            bv = b_mat[m_f, fi]
            bv = bv[np.isfinite(bv)]
            pf.append(round(float(np.median(v)), 1) if len(v) else 0.0)
            pb.append(round(float(np.median(bv)), 1) if len(bv) else 0.0)
        m_p = (f0_t >= xmin) & (f0_t <= xmax) & (f0_v > 45.0)
        pf0 = round(float(np.median(f0_v[m_p])), 2) if np.any(m_p) else 0.0
        phone_features.append(
            {
                "text": label,
                "role": iv.get("role", ""),
                "xmin": round(xmin, 4),
                "xmax": round(xmax, 4),
                "dur_ms": round((xmax - xmin) * 1000.0, 1),
                "f0_hz": pf0,
                "formants_hz": pf,
                "formants_vtln_hz": [round(x / vt_scale_speaker, 1) if x > 0 else 0.0 for x in pf],
                "bandwidths_hz": pb,
                "spectral_moments": compute_spectral_moments(seg, sr, fmin=200.0),
                "nasal_ratio": compute_nasal_band_ratio(seg, sr),
            }
        )

    return {
        "file": str(wav_path),
        "sample_rate": sr,
        "duration_sec": round(duration_sec, 4),
        "peak_dbfs": round(peak_dbfs, 2),
        "rms_dbfs": round(rms_dbfs, 2),
        "gender": resolved_gender,
        "backends": {"f0": f0_backend, "formants": form_backend},
        "f0": f0_stats,
        "formants_median_hz": med_f,
        "formants_vtln_hz": norm_f,
        "bandwidths_median_hz": med_b,
        "vtln_scale_vs_klatt": round(vt_scale_speaker, 4),
        "recommended_klatt_vt_scale": round(1.0 / vt_scale_speaker, 4),
        "fricative_moments": fric_moments,
        "phonation": phonation,
        "nasal_global": nasal_global,
        "stop_candidates_count": len(stops),
        "stop_candidates": stops[:12],
        "phones": phone_features,
    }


def main() -> None:
    ap = argparse.ArgumentParser(description="Extract acoustic features for klatt-lf-synth calibration.")
    ap.add_argument("wav", type=Path, help="Input WAV path")
    ap.add_argument("--gender", default="auto", choices=["auto", "female", "male"], help="Speaker gender")
    ap.add_argument("--intervals", type=Path, default=None, help="Optional Praat .TextGrid or JSON phone intervals")
    ap.add_argument("--backend", default="auto", choices=["auto", "praat", "lpc", "world"], help="Analysis backend")
    ap.add_argument("--out", type=Path, default=None, help="Write JSON output to file instead of stdout")
    args = ap.parse_args()

    res = extract_all_features(args.wav, gender=args.gender, intervals_path=args.intervals, backend=args.backend)
    payload = json.dumps(res, indent=2, ensure_ascii=False)
    if args.out is not None:
        args.out.write_text(payload, encoding="utf-8")
        print(f"Wrote features -> {args.out}")
    else:
        print(payload)


if __name__ == "__main__":
    main()
