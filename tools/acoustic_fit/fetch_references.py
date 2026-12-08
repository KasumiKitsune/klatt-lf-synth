#!/usr/bin/env python3
"""
Curated open-licensed reference corpus manifest, downloader, and audio normalizer
for `klatt-lf-synth` offline acoustic calibration (`tools/acoustic_fit`).

Supports:
  - Listing curated open-licensed datasets (Wikimedia Commons IPA, UCLA Phonetics Lab,
    JSUT, Baker/BZNSYP, AISHELL-1, CMU ARCTIC) with exact licenses and target uses
  - Downloading Wikimedia Commons IPA reference clips cleanly (with proper User-Agent)
  - Normalizing any local folder of human recordings or neural-TTS teacher clips
    to 24 kHz or 48 kHz mono PCM WAV with DC removal, gentle silence trim, RMS/peak
    normalization, and per-speaker VTLN scale calibration report
  - Local neural TTS teacher adapter (`--teacher-cmd`) for rapid multilingual reference sweeps
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import sys
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional

import numpy as np
from scipy import signal

try:
    import soundfile as sf
except ImportError:  # pragma: no cover
    sf = None
    from scipy.io import wavfile as scipy_wavfile

THIS_DIR = Path(__file__).resolve().parent
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

from extract_features import extract_all_features, load_wav_mono  # noqa: E402


CURATED_CORPORA: List[Dict[str, Any]] = [
    {
        "id": "wikimedia-ipa",
        "name": "Wikimedia Commons IPA Sound Files",
        "languages": ["ipa"],
        "license": "CC-BY-SA / Public Domain",
        "url": "https://commons.wikimedia.org/wiki/Category:General_phonetics_audio",
        "recommended_for": "Non-pulmonics (clicks/ejectives/implosives), pharyngeals, epiglottals, trills, laterals, cardinal & nasal vowels",
        "sample_files": [
            {"phone": "i", "filename": "Close_front_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_front_unrounded_vowel.ogg"},
            {"phone": "y", "filename": "Close_front_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_front_rounded_vowel.ogg"},
            {"phone": "ɨ", "filename": "Close_central_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_central_unrounded_vowel.ogg"},
            {"phone": "ʉ", "filename": "Close_central_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_central_rounded_vowel.ogg"},
            {"phone": "ɯ", "filename": "Close_back_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_back_unrounded_vowel.ogg"},
            {"phone": "u", "filename": "Close_back_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close_back_rounded_vowel.ogg"},
            {"phone": "e", "filename": "Close-mid_front_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close-mid_front_unrounded_vowel.ogg"},
            {"phone": "ø", "filename": "Close-mid_front_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close-mid_front_rounded_vowel.ogg"},
            {"phone": "ɤ", "filename": "Close-mid_back_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close-mid_back_unrounded_vowel.ogg"},
            {"phone": "o", "filename": "Close-mid_back_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Close-mid_back_rounded_vowel.ogg"},
            {"phone": "ɛ", "filename": "Open-mid_front_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Open-mid_front_unrounded_vowel.ogg"},
            {"phone": "œ", "filename": "Open-mid_front_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Open-mid_front_rounded_vowel.ogg"},
            {"phone": "ɔ", "filename": "Open-mid_back_rounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Open-mid_back_rounded_vowel.ogg"},
            {"phone": "ɑ", "filename": "Open_back_unrounded_vowel.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Open_back_unrounded_vowel.ogg"},
            {"phone": "ɑ̃", "filename": "Fr-an.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Fr-an.ogg"},
            {"phone": "ɔ̃", "filename": "Fr-on.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Fr-on.ogg"},
            {"phone": "s", "filename": "Voiceless_alveolar_sibilant.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_alveolar_sibilant.ogg"},
            {"phone": "ʃ", "filename": "Voiceless_palato-alveolar_sibilant.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_palato-alveolar_sibilant.ogg"},
            {"phone": "ɕ", "filename": "Voiceless_alveolo-palatal_sibilant.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_alveolo-palatal_sibilant.ogg"},
            {"phone": "ʂ", "filename": "Voiceless_retroflex_sibilant.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_retroflex_sibilant.ogg"},
            {"phone": "χ", "filename": "Voiceless_uvular_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_uvular_fricative.ogg"},
            {"phone": "ħ", "filename": "Voiceless_pharyngeal_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_pharyngeal_fricative.ogg"},
            {"phone": "ʕ", "filename": "Voiced_pharyngeal_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiced_pharyngeal_fricative.ogg"},
            {"phone": "ɬ", "filename": "Voiceless_alveolar_lateral_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_alveolar_lateral_fricative.ogg"},
            {"phone": "ɮ", "filename": "Voiced_alveolar_lateral_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiced_alveolar_lateral_fricative.ogg"},
            {"phone": "θ", "filename": "Voiceless_dental_fricative.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiceless_dental_fricative.ogg"},
            {"phone": "ʙ", "filename": "Bilabial_trill.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Bilabial_trill.ogg"},
            {"phone": "ʘ", "filename": "Bilabial_click.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Bilabial_click.ogg"},
            {"phone": "ǀ", "filename": "Dental_click.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Dental_click.ogg"},
            {"phone": "ǃ", "filename": "Postalveolar_click.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Postalveolar_click.ogg"},
            {"phone": "ǂ", "filename": "Palatoalveolar_click.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Palatoalveolar_click.ogg"},
            {"phone": "ǁ", "filename": "Alveolar_lateral_click.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Alveolar_lateral_click.ogg"},
            {"phone": "pʼ", "filename": "Bilabial_ejective_plosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Bilabial_ejective_plosive.ogg"},
            {"phone": "tʼ", "filename": "Alveolar_ejective_plosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Alveolar_ejective_plosive.ogg"},
            {"phone": "kʼ", "filename": "Velar_ejective_plosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Velar_ejective_plosive.ogg"},
            {"phone": "ɓ", "filename": "Voiced_bilabial_implosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiced_bilabial_implosive.ogg"},
            {"phone": "ɗ", "filename": "Voiced_alveolar_implosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiced_alveolar_implosive.ogg"},
            {"phone": "ɠ", "filename": "Voiced_velar_implosive.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Voiced_velar_implosive.ogg"},
            {"phone": "ŋ", "filename": "Velar_nasal.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Velar_nasal.ogg"},
            {"phone": "ɴ", "filename": "Uvular_nasal.ogg", "url": "https://commons.wikimedia.org/wiki/Special:FilePath/Uvular_nasal.ogg"},
        ],
    },
    {
        "id": "ucla-phonetics",
        "name": "UCLA Phonetics Lab Archive",
        "languages": ["ipa", "en", "zh", "ja"],
        "license": "Open Academic / CC-BY-NC",
        "url": "http://archive.phonetics.ucla.edu/",
        "recommended_for": "Cross-linguistic clicks (Xhosa/Nama), ejectives (Hausa/Georgian), implosives (Sindhi), retroflexes, breathy/creaky vowels",
    },
    {
        "id": "jsut",
        "name": "JSUT (Japanese Speech Corpus of Saruwatari-lab, Univ. of Tokyo)",
        "languages": ["ja"],
        "license": "CC-BY-SA 4.0",
        "url": "https://sites.google.com/site/shinnosuketakamichi/publication/jsut",
        "recommended_for": "Tokyo Japanese female pitch accent, high-vowel devoicing, soft medial /g/, tap /ɾ/, moraic /N/",
    },
    {
        "id": "baker-aishell",
        "name": "BZNSYP (Baker) & AISHELL-1",
        "languages": ["zh"],
        "license": "Open Academic / Apache-2.0 (AISHELL-1)",
        "url": "https://www.openslr.org/33/",
        "recommended_for": "Mandarin tones (T1-T4 + T3 half/full), -n/-ng codas, apical vowels, retroflex /ɻ/, erhua",
    },
    {
        "id": "cmu-arctic",
        "name": "CMU ARCTIC Speech Databases (SLT female, BDL male)",
        "languages": ["en"],
        "license": "BSD-style Open License",
        "url": "http://www.festvox.org/cmu_arctic/",
        "recommended_for": "General American English vowels, rhotacization, flapping, dark/clear /l/, voiced stops /b, d, g/, /θ, ð/",
    },
]


def save_wav_pcm16(path: Path, audio: np.ndarray, sr: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    clipped = np.clip(audio, -0.999, 0.999)
    if sf is not None:
        sf.write(str(path), clipped, sr, subtype="PCM_16")
    else:
        scipy_wavfile.write(str(path), sr, (clipped * 32767.0).astype(np.int16))


def normalize_audio_file(
    src_path: Path,
    dst_path: Path,
    target_sr: int = 24000,
    target_rms_dbfs: float = -18.0,
    trim_silence: bool = True,
) -> Dict[str, Any]:
    """Convert any audio file to clean mono PCM16 WAV (DC removed, optional trim, RMS normalized)."""
    audio, sr = load_wav_mono(src_path, target_sr=target_sr)
    if len(audio) == 0:
        raise ValueError(f"Empty audio file: {src_path}")

    # Remove DC offset & gentle 35 Hz high-pass against handling rumble
    audio = audio - float(np.mean(audio))
    if len(audio) > 64:
        sos = signal.butter(2, 35.0 / (0.5 * sr), btype="highpass", output="sos")
        audio = signal.sosfiltfilt(sos, audio)

    if trim_silence and len(audio) > int(0.08 * sr):
        peak = float(np.max(np.abs(audio))) + 1e-12
        active = np.where(np.abs(audio) > 0.012 * peak)[0]
        if len(active) > 0:
            pad = int(0.040 * sr)
            s0 = max(0, int(active[0]) - pad)
            s1 = min(len(audio), int(active[-1]) + pad)
            audio = audio[s0:s1]

    rms = float(np.sqrt(np.mean(audio * audio))) + 1e-12
    target_rms = 10.0 ** (target_rms_dbfs / 20.0)
    gain = target_rms / rms
    audio = audio * gain
    peak_after = float(np.max(np.abs(audio)))
    if peak_after > 0.92:
        audio = audio * (0.92 / peak_after)

    save_wav_pcm16(dst_path, audio, sr)
    return {
        "src": str(src_path),
        "dst": str(dst_path),
        "sample_rate": sr,
        "duration_sec": round(len(audio) / float(sr), 4),
        "rms_dbfs": round(20.0 * math.log10(max(float(np.sqrt(np.mean(audio * audio))), 1e-12)), 2),
        "peak_dbfs": round(20.0 * math.log10(max(float(np.max(np.abs(audio))), 1e-12)), 2),
    }


def normalize_directory(
    src_dir: Path,
    out_dir: Path,
    target_sr: int = 24000,
    gender: str = "auto",
) -> Dict[str, Any]:
    """Batch-normalize a directory of reference WAV/FLAC/OGG files + compute VTLN summary."""
    exts = {".wav", ".flac", ".ogg", ".aiff", ".aif"}
    files = sorted(p for p in src_dir.iterdir() if p.is_file() and p.suffix.lower() in exts)
    out_dir.mkdir(parents=True, exist_ok=True)
    records: List[Dict[str, Any]] = []
    vt_scales: List[float] = []

    for f in files:
        dst = out_dir / f"{f.stem}.wav"
        info = normalize_audio_file(f, dst, target_sr=target_sr)
        feat = extract_all_features(dst, gender=gender)
        info["gender"] = feat["gender"]
        info["f0_median_hz"] = feat["f0"]["median_hz"]
        info["vtln_scale_vs_klatt"] = feat["vtln_scale_vs_klatt"]
        info["recommended_klatt_vt_scale"] = feat["recommended_klatt_vt_scale"]
        vt_scales.append(float(feat["vtln_scale_vs_klatt"]))
        records.append(info)

    summary = {
        "src_dir": str(src_dir),
        "out_dir": str(out_dir),
        "target_sr": target_sr,
        "count": len(records),
        "speaker_median_vtln_scale": round(float(np.median(vt_scales)), 4) if vt_scales else 1.0,
        "files": records,
    }
    (out_dir / "manifest_normalized.json").write_text(
        json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    return summary


def download_wikimedia_samples(out_dir: Path, target_sr: int = 24000) -> List[Dict[str, Any]]:
    """Download curated CC/PD Wikimedia IPA reference audio clips and convert to 24 kHz WAV."""
    ipa_entry = next(c for c in CURATED_CORPORA if c["id"] == "wikimedia-ipa")
    raw_dir = out_dir / "raw"
    wav_dir = out_dir / "wav_24k"
    raw_dir.mkdir(parents=True, exist_ok=True)
    wav_dir.mkdir(parents=True, exist_ok=True)
    results: List[Dict[str, Any]] = []
    headers = {"User-Agent": "klatt-lf-synth-acoustic-fit/0.6 (+https://github.com/klatt-lf-synth)"}

    for item in ipa_entry["sample_files"]:
        raw_path = raw_dir / item["filename"]
        req = urllib.request.Request(item["url"], headers=headers)
        with urllib.request.urlopen(req, timeout=20) as resp:
            raw_path.write_bytes(resp.read())
        wav_path = wav_dir / f"{Path(item['filename']).stem}.wav"
        info = normalize_audio_file(raw_path, wav_path, target_sr=target_sr)
        info["phone"] = item["phone"]
        results.append(info)
    return results


def run_teacher_adapter(
    cmd_template: str, text: str, out_wav: Path, target_sr: int = 24000
) -> Dict[str, Any]:
    """
    Invoke any local neural TTS teacher CLI (e.g. Piper, Kokoro, Edge-TTS) using
    `{text}` and `{out}` placeholders, then normalize the resulting audio.
    Example:
      --teacher-cmd "edge-tts --voice ja-JP-NanamiNeural --text \"{text}\" --write-media \"{out}\""
    """
    raw_tmp = out_wav.with_suffix(".raw.wav")
    cmd = cmd_template.format(text=text, out=str(raw_tmp))
    subprocess.run(cmd, shell=True, check=True)
    info = normalize_audio_file(raw_tmp, out_wav, target_sr=target_sr)
    raw_tmp.unlink(missing_ok=True)
    return info


def main() -> None:
    ap = argparse.ArgumentParser(description="Curated phonetic reference manifest & WAV normalizer.")
    ap.add_argument("--list", action="store_true", help="Print curated open-licensed dataset manifest as JSON")
    ap.add_argument("--download-wikimedia-ipa", type=Path, default=None, help="Download sample Wikimedia IPA clips into DIR")
    ap.add_argument("--normalize-dir", type=Path, default=None, help="Normalize all WAV/FLAC/OGG files in DIR")
    ap.add_argument("--out-dir", type=Path, default=None, help="Output directory for --normalize-dir")
    ap.add_argument("--sr", type=int, default=24000, choices=[24000, 48000], help="Target WAV sample rate")
    ap.add_argument("--gender", default="auto", choices=["auto", "female", "male"])
    ap.add_argument("--teacher-cmd", type=str, default=None, help="Local neural TTS teacher CLI template with {text} and {out}")
    ap.add_argument("--teacher-text", type=str, default=None, help="Text to render with --teacher-cmd")
    ap.add_argument("--teacher-out", type=Path, default=None, help="Output WAV path for --teacher-cmd")
    args = ap.parse_args()

    if args.list:
        print(json.dumps(CURATED_CORPORA, indent=2, ensure_ascii=False))
        return

    if args.download_wikimedia_ipa is not None:
        res = download_wikimedia_samples(args.download_wikimedia_ipa, target_sr=args.sr)
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return

    if args.normalize_dir is not None:
        if args.out_dir is None:
            ap.error("--normalize-dir requires --out-dir")
        res = normalize_directory(args.normalize_dir, args.out_dir, target_sr=args.sr, gender=args.gender)
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return

    if args.teacher_cmd is not None:
        if not args.teacher_text or args.teacher_out is None:
            ap.error("--teacher-cmd requires --teacher-text and --teacher-out")
        res = run_teacher_adapter(args.teacher_cmd, args.teacher_text, args.teacher_out, target_sr=args.sr)
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return

    ap.print_help()


if __name__ == "__main__":
    main()
