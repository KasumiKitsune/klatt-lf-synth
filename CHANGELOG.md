# Changelog

All notable changes to `klatt-lf-synth` are documented in this file.

## [0.7.4]

### Added
- **Korean speech synthesis (`crates/klatt-korean`)**: New zero-dependency Korean frontend with Hangul Jamo decomposition, standard Korean phonological rules, acoustic formant/duration tables, prosody compilation, and built-in Korean speech presets.
- **Korean singing synthesis (`crates/klatt-singing`)**: Added `SingingLanguage::Ko`, Hangul lyric resolution (`korean_lyrics.rs`) with cross-note liaison and resonant batchim handling, and the `ko_arirang` (*Arirang*) preset.
- **Multilingual & binding integration**: Integrated `ko` across `klatt-core` (auto-detection, code-switching, presets, `SUPPORTED_LANGUAGES` = `["zh", "ja", "en", "ko"]`, `ALL_PHONETICS_LANGUAGES` = `["zh", "ja", "en", "ko", "ipa"]`), `canonical-exports.json`, `klatt-py`, and `klatt-wasm` (including Korean preset/test parity).

## [0.7.3]

### Breaking / Behavioral Alignment Changes
Aligned Python (`klatt-py`) and WebAssembly (`klatt-wasm`) bindings directly to `klatt-core` defaults so all three targets share one consistent behavioral contract:

1. **Python `encode_wav` default sample rate (`44100 Hz`)**: `klatt_lf_synth.encode_wav(pcm, sample_rate=None, ...)` now accepts `sample_rate: int | None = None` and delegates omitted `sample_rate` to `klatt-core` (`44100 Hz`), matching default speech synthesis (`speak()` / `synthesize()`) and WASM `encodeWav()`. Previously, Python `encode_wav` hardcoded `24000 Hz`. `encode_wav_stereo` remains `24000 Hz` across both Python and WASM bindings.
2. **Python explicit `None` for singing `noise_floor_db`**: Passing explicit `noise_floor_db=None`, `options={"noise_floor_db": None}`, `options={"noiseFloorDb": None}`, or `**{"noiseFloorDb": None}` to Python singing entry points (`sing`, `sing_to_wav`, `compile_singing`, `compile_singing_score`, `sing_auto_double_track`, and per-part `sing_ensemble` options) now clears style/score noise floors (`clear_noise_floor=True`), matching `{ noiseFloorDb: null }` in WASM. Omitting `noise_floor_db` preserves the style/score default, and explicit `clear_noise_floor=False` retains precedence.
3. **Python `presets(None)` alignment**: Calling `presets()` or `presets(None)` in Python now returns the default `"zh"` `LanguagePresetPack` dict, matching `klatt_core::get_language_presets(None)` and WASM `getPresets()`. Pass `presets("all")` or `presets("*")` to retrieve the 4-language map (`{"zh", "ja", "en", "ipa"}`) in both Python and WASM.
4. **WASM `compileIpaUtterance` fallibility**: `compileIpaUtterance()` in `klatt-wasm` now calls fallible `klatt_core::try_compile_ipa_utterance` and throws a JavaScript `Error` on empty or non-syllabic IPA input, matching `ValueError` in Python `compile_ipa_utterance()`.
