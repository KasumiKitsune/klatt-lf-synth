# `klatt-lf-synth` Offline Acoustic Fitting & Evaluation Toolkit (`tools/acoustic_fit`)

Zero-Rust-dependency offline **Analysis-by-Synthesis (AbS)** calibration, acoustic feature extraction, and A/B regression scorecard pipeline for `klatt-lf-synth`.

> **Design invariant**: None of these Python/SciPy dependencies enter the Rust crates, PyPI runtime wheel, or WASM bundle. All calibrated targets are exported as static JSON / Rust `acoustic_tables.rs` patches.

---

## 1. Quick Start

```bash
pip install -r tools/acoustic_fit/requirements.txt
# Optional high-precision Praat Burg formant & F0 backend:
pip install praat-parselmouth
```

### A. Extract acoustic features from any WAV (+ optional Praat `.TextGrid` or JSON intervals)
```bash
python tools/acoustic_fit/extract_features.py target/demo_audio/04_zh_sandhi_polyphone_erhua.wav \
  --gender female --out features.json
```

### B. Diagnostic scorecard on a single WAV or directory (e.g. `target/demo_audio/`)
```bash
python tools/acoustic_fit/evaluate_synth.py --diag target/demo_audio/ --out scorecard.json
```

### C. Paired reference vs candidate loss, or before/after A/B regression report
```bash
# Paired comparison against a human recording:
python tools/acoustic_fit/evaluate_synth.py --ref human_ja.wav --cand synth_ja.wav --gender female

# Before vs After A/B comparison across demo renders:
python tools/acoustic_fit/evaluate_synth.py --ab target/demo_audio_p1/ target/demo_audio_p2/
```

### D. Closed-loop Analysis-by-Synthesis (AbS) parameter fitting
```bash
python tools/acoustic_fit/fit_abs.py \
  --ref target/demo_audio/11_ipa_phonation_vowels_nasals.wav \
  --phone a --gender female --method powell --max-iter 40 \
  --out-json fit_result.json --out-rust-patch fit_patch.rs
```

### E. Curated reference corpus manifest & audio normalizer
```bash
# Inspect curated open-licensed datasets (Wikimedia IPA, UCLA, JSUT, AISHELL, CMU Arctic):
python tools/acoustic_fit/fetch_references.py --list

# Normalize user human recordings or neural teacher clips to 24 kHz mono + VTLN scale report:
python tools/acoustic_fit/fetch_references.py --normalize-dir ./raw_recordings --out-dir ./refs_24k --gender female
```

---

## 2. Human Recording Protocol (真人录音采集规范)

When supplying real human reference audio for fitting `klatt-lf-synth` targets:

| Parameter | Recommended Spec | Rationale |
|---|---|---|
| **Sample rate / Format** | 24 kHz or 48 kHz, mono, 16/24-bit uncompressed PCM `.wav` | Avoids MP3/AAC HF smearing above 4 kHz needed for `/s, ʃ, ɕ, θ, ǀ/` centroids |
| **Acoustic environment** | Dry room (`RT60 < 0.25 s`), SNR `>= 35 dB`, no AGC / noise-gate / compressor | Reverb blurs stop closures, VOT, and formant bandwidths (`B1–B4`) |
| **Microphone & distance** | Cardioid condenser/dynamic with pop filter, 15–20 cm off-axis (`~15°`) | Prevents plosive DC thumps while preserving sub-300 Hz nasal murmur (`FNP`) |
| **Speaker consistency** | Single adult native speaker per language/gender; neutral reading pitch (`190–240 Hz` F, `105–145 Hz` M) | Keeps VTLN normalization factor (`vt_scale`) close to `1.0` |
| **Carrier phrases** | Embed target phonemes in consistent carrier frames (`"Say /hVd/ again"`, `"这是 /CV/ 字"`, `"これは /CV/ です"`) + 3–5 s sustained `/a, i, u/` for VTLN & `Rd` baseline | Isolates coarticulation while giving stable steady-state vowel/nasal nuclei |
| **Alignment** | Export `klatt_lf_synth.ground_truth_to_textgrid(...)` or MFA `.TextGrid` | Enables per-phone `BarkFormantErr`, `DurRMSE`, and `NasalVelarCheck` |

---

## 3. Metrics & Diagnostic Checks

- **`MultiResLogMel`**: Multi-resolution STFT (`256/512/1024/2048`) log-mel L1 + spectral convergence loss.
- **`BarkFormantErr(F1..F4)`**: Traunmüller Bark-scale weighted distance between VTLN-normalized F1–F4.
- **`F0SemitoneRMSE`**: Voiced F0 contour RMSE in semitones (length-aligned via resampling/DTW).
- **`DurRMSE`**: Phone/active-duration RMSE in milliseconds.
- **`FricCentroidErr`**: High-frequency unvoiced spectral centroid discrepancy (Hz).
- **`NasalVelarCheck`**: Detects `[w]`-like low-F2 ramps & insufficient mid-band nasal antiformant attenuation on `/m, n, ŋ, ɴ/` segments.
- **`CreakHNRCheck`**: Measures HNR, CPP, H1–H2, and subharmonic creak index to flag synthetic square-wave buzz artifacts.
