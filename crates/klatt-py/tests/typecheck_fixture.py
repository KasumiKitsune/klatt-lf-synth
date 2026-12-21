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


def check_shared_constants_and_helpers() -> None:
    voices: tuple[klatt.VoiceId, ...] = klatt.SUPPORTED_VOICES
    langs: tuple[str, ...] = klatt.SUPPORTED_LANGUAGES
    all_langs: tuple[str, ...] = klatt.ALL_PHONETICS_LANGUAGES
    max_speech: float = klatt.MAX_SPEECH_DURATION_SEC
    max_sing: float = klatt.MAX_SING_DURATION_SEC
    max_synth: float = klatt.MAX_SYNTH_DURATION_SEC
    vp_sr: int = klatt.VOICE_PRINT_BASE_SR
    vp_res: int = klatt.VOICE_PRINT_RESIDUAL_LEN
    vp_fir: int = klatt.VOICE_PRINT_FIR_TAPS
    vp_gci: float = klatt.VOICE_PRINT_GCI_PHASE

    norm = klatt.normalize_language_code("zh-CN")
    norm_none = klatt.normalize_language_code(None)
    norm_default = klatt.normalize_language_code()
    spans: list[klatt.CodeSwitchSpanDict] = klatt.segment_code_switched_utterance("你好 world")
    is_ipa: bool = klatt.is_universal_ipa_string("/sɪk5 fɐn55/")

    preset_item: klatt.PresetLikeDict = {"text": "你好", "pinyin": "ni3 hao3", "lang": "zh"}
    inp_dict: str = klatt.extract_preset_input(preset_item, "zh")
    inp_str: str = klatt.extract_preset_input("  hello  ")
    inp_none: str = klatt.extract_preset_input(None)
    sub_dict: str = klatt.extract_preset_display_sub(preset_item)
    sub_none: str = klatt.extract_preset_display_sub(None)

    _ = (
        voices,
        langs,
        all_langs,
        max_speech,
        max_sing,
        max_synth,
        vp_sr,
        vp_res,
        vp_fir,
        vp_gci,
        norm,
        norm_none,
        norm_default,
        spans,
        is_ipa,
        inp_dict,
        inp_str,
        inp_none,
        sub_dict,
        sub_none,
    )

