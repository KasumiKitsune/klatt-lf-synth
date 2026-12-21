"""Static type-check fixtures for `klatt_lf_synth.pyi` (verified with `pyright`)."""

from __future__ import annotations

import klatt_lf_synth as klatt


def check_ipa_format_id() -> None:
    fmt_auto: klatt.IpaFormatId = "auto"
    fmt_ipa: klatt.IpaFormatId = "ipa"
    fmt_xsampa: klatt.IpaFormatId = "xsampa"

    # Negative check: invalid literal must be rejected by pyright
    _fmt_bad: klatt.IpaFormatId = "invalid"  # pyright: ignore[reportAssignmentType]

    _ = klatt.synthesize_ipa("/sɪk5 fɐn55/", format=fmt_auto, sample_rate=24000)
    _ = klatt.synthesize_ipa("/sɪk5 fɐn55/", format=fmt_ipa, sample_rate=24000)
    _ = klatt.synthesize_ipa("p_h a_55", format=fmt_xsampa, sample_rate=24000)
    _ = klatt.synthesize_ipa_to_wav("/sɪk5 fɐn55/", format="auto", sample_rate=24000)
    _ = klatt.compile_ipa_utterance("/sɪk5 fɐn55/", format="auto")
    _ = _fmt_bad


def check_voice_print_dict_keys() -> None:
    zeros_256 = [0.0] * 256
    zeros_64 = [0.0] * 64

    vp_camel: klatt.VoicePrintDict = {
        "id": "camel_vp",
        "sampleRate": 24000,
        "f0MedianHz": 180.0,
        "glottalResidual256": zeros_256,
        "cavityFir64": zeros_64,
        "residualMix": 0.15,
        "cavityMix": 1.0,
        "flutterCents": 3.5,
    }

    vp_snake_compact: klatt.VoicePrintDict = {
        "id": "snake_compact_vp",
        "sample_rate": 24000,
        "f0_median_hz": 180.0,
        "glottal_residual256": zeros_256,
        "cavity_fir64": zeros_64,
        "residual_mix": 0.15,
        "cavity_mix": 1.0,
        "flutter_cents": 3.5,
    }

    vp_snake_full: klatt.VoicePrintDict = {
        "id": "snake_full_vp",
        "sample_rate": 24000,
        "f0_median_hz": 180.0,
        "glottal_residual_256": zeros_256,
        "cavity_fir_64": zeros_64,
        "residual_mix": 0.15,
        "cavity_mix": 1.0,
        "flutter_cents": 3.5,
    }

    # Negative check: unknown key must be rejected by pyright
    _vp_bad: klatt.VoicePrintDict = {
        "sample_rate": 24000,
        "unknown_field": 123,  # pyright: ignore[reportAssignmentType]
    }

    _ = klatt.speak("你好世界", voice_print=vp_camel, sample_rate=24000)
    _ = klatt.speak("你好世界", voice_print=vp_snake_compact, sample_rate=24000)
    _ = klatt.speak("你好世界", voice_print=vp_snake_full, sample_rate=24000)
    _ = _vp_bad


def check_v080_binding_defaults_types() -> None:
    res = klatt.speak("hello")
    _w1: bytes = klatt.encode_wav(res.pcm)
    _w2: bytes = klatt.encode_wav(res.pcm, sample_rate=None)
    _w3: bytes = klatt.encode_wav(res.pcm, sample_rate=24000)
    _ = (_w1, _w2, _w3)

    _ = klatt.sing("@bpm 96 @lang en\nC4/1 la", noise_floor_db=None)
    _ = klatt.sing_auto_double_track("@bpm 96 @lang en\nC4/1 la", noise_floor_db=None, clear_noise_floor=False)
    _ = klatt.presets()
    _ = klatt.presets(None)
    _ = klatt.presets("all")
