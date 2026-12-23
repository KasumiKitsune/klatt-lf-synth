//! `klatt-wasm` — WebAssembly bindings for `klatt-lf-synth`.
//!
//! Provides zero-dependency synchronous JavaScript/TypeScript APIs compatible with
//! `klatt-lf-synth`, returning native `Float32Array` PCM buffers, `Uint8Array` RIFF WAVE
//! bytes, and pure JSON-compatible camelCase metadata objects.

use js_sys::{Array, Float32Array, Float64Array, Object, RangeError, Reflect, Uint8Array};
use klatt_core::{
    clear_japanese_dict as core_clear_japanese_dict,
    clear_japanese_lexicon as core_clear_japanese_lexicon,
    compile_multilingual_utterance as core_compile_multilingual_utterance,
    compile_singing as core_compile_singing, detect_language as core_detect_language,
    detect_singing_language as core_detect_singing_language, encode_wav as core_encode_wav,
    encode_wav_stereo as core_encode_wav_stereo,
    extract_preset_display_sub as core_extract_preset_display_sub,
    extract_preset_input as core_extract_preset_input,
    extract_voice_print as core_extract_voice_print,
    get_language_presets as core_get_language_presets,
    get_singing_preset_by_id as core_get_singing_preset_by_id,
    get_singing_presets as core_get_singing_presets, get_studio_voice_print_ref,
    ground_truth_to_textgrid as core_ground_truth_to_textgrid,
    ground_truth_to_tsv as core_ground_truth_to_tsv, hanzi_to_pinyin as core_hanzi_to_pinyin,
    has_japanese_dict as core_has_japanese_dict, has_japanese_lexicon as core_has_japanese_lexicon,
    hz_to_midi as core_hz_to_midi, import_midi_vocal as core_import_midi_vocal,
    is_jpreprocess_enabled as core_is_jpreprocess_enabled,
    is_universal_ipa_string as core_is_universal_ipa_string,
    load_japanese_dict_bytes as core_load_japanese_dict_bytes, midi_to_hz as core_midi_to_hz,
    normalize_language_code as core_normalize_language_code,
    parse_pitch_str_to_midi as core_parse_pitch_str_to_midi,
    parse_singing_dsl as core_parse_singing_dsl,
    register_japanese_lexicon_map as core_register_japanese_lexicon_map,
    resolve_voice_profile as core_resolve_voice_profile,
    segment_code_switched_utterance as core_segment_code_switched_utterance, sing as core_sing,
    sing_auto_double_track as core_sing_auto_double_track, sing_ensemble as core_sing_ensemble,
    sing_to_wav as core_sing_to_wav,
    singing_ground_truth_to_ass as core_singing_ground_truth_to_ass,
    singing_ground_truth_to_lrc as core_singing_ground_truth_to_lrc,
    singing_presets as core_singing_presets, studio_voice_prints as core_studio_voice_prints,
    synthesize as core_synthesize, synthesize_from_plan as core_synthesize_from_plan,
    synthesize_ipa as core_synthesize_ipa, synthesize_ipa_to_wav as core_synthesize_ipa_to_wav,
    synthesize_to_wav as core_synthesize_to_wav,
    try_compile_ipa_utterance as core_try_compile_ipa_utterance,
    xsampa_to_ipa as core_xsampa_to_ipa, AssExportOptions, AutoDoubleTrackOptions, ChoirPart,
    EnsembleOptions, ExtractVoicePrintOptions, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, IpaCompileOverrides, IpaInputFormat, JapaneseLexiconResult,
    LrcExportOptions, MidiImportOptions, MultilingualCompileOverrides, PhoneticsLanguage,
    PhoneticsVoice, PresetLikeObject, SingOptions, SingToWavOptions, SingingGroundTruth,
    SingingNote, SingingScoreInput, SynthesisCurves, SynthesisPlan, SynthesizeIpaOptions,
    SynthesizeIpaToWavOptions, SynthesizeOptions, SynthesizePlanOptions, SynthesizeToWavOptions,
    TargetGuide, TextGridExportOptions, TsvExportOptions, VocalScore, VoicePrint,
    VoicePrintSetting, VoiceSliceInput, WavEncodeOptions, SUPPORTED_VOICES, VOICE_PROFILES,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const JSON_SER: serde_wasm_bindgen::Serializer = serde_wasm_bindgen::Serializer::json_compatible();

/// Maximum PCM sample count accepted across the JS/WASM boundary (~699s at 48 kHz, ~128 MiB as f32).
const MAX_PCM_SAMPLES: usize = 32 * 1024 * 1024;
/// Maximum number of choir/ensemble parts accepted by `singEnsemble`.
const MAX_ENSEMBLE_PARTS: usize = 256;
/// Required length of `VoicePrint.glottalResidual256` (matches `klatt_dsp::VOICE_PRINT_RESIDUAL_LEN`).
const VOICE_PRINT_RESIDUAL_LEN: usize = 256;
/// Required length of `VoicePrint.cavityFir64` (matches `klatt_dsp::VOICE_PRINT_FIR_TAPS`).
const VOICE_PRINT_FIR_TAPS: usize = 64;

#[inline]
fn js_err(msg: impl AsRef<str>) -> JsValue {
    js_sys::Error::new(msg.as_ref()).into()
}

#[inline]
fn js_range_err(msg: impl AsRef<str>) -> JsValue {
    RangeError::new(msg.as_ref()).into()
}

fn validate_sample_rate_f64(sr_num: f64, label: &str) -> Result<u32, String> {
    let rounded = sr_num.round();
    if !sr_num.is_finite() || sr_num <= 0.0 || rounded <= 0.0 || rounded > u32::MAX as f64 {
        return Err(format!("Invalid {label}: {sr_num}"));
    }
    Ok(rounded as u32)
}

fn validate_length_f64(len_f: f64, max_len: usize, label: &str) -> Result<usize, String> {
    if !len_f.is_finite() || len_f < 0.0 || len_f.fract() != 0.0 {
        return Err(format!("Invalid {label} length: {len_f}"));
    }
    if len_f > max_len as f64 {
        return Err(format!(
            "{label} length {len_f} exceeds maximum supported {max_len}"
        ));
    }
    Ok(len_f as usize)
}

fn validate_length_u32(len_u32: u32, max_len: usize, label: &str) -> Result<usize, String> {
    let len = usize::try_from(len_u32)
        .map_err(|_| format!("{label} length {len_u32} exceeds addressable range"))?;
    if len > max_len {
        return Err(format!(
            "{label} length {len} exceeds maximum supported {max_len}"
        ));
    }
    Ok(len)
}

fn parse_js_sample_rate(val: &JsValue, label: &str) -> Result<u32, JsValue> {
    let Some(sr_num) = val.as_f64() else {
        return Err(js_range_err(format!(
            "Invalid {label}: expected a finite positive number"
        )));
    };
    validate_sample_rate_f64(sr_num, label).map_err(js_range_err)
}

fn parse_optional_js_sample_rate(
    val: &JsValue,
    default_sr: u32,
    label: &str,
) -> Result<u32, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(default_sr);
    }
    parse_js_sample_rate(val, label)
}

fn parse_optional_finite_f64(val: &JsValue, default_val: f64, label: &str) -> Result<f64, JsValue> {
    if val.is_undefined() {
        return Ok(default_val);
    }
    let Some(num) = val.as_f64() else {
        return Err(js_range_err(format!(
            "Invalid {label}: expected a finite number"
        )));
    };
    if !num.is_finite() {
        return Err(js_range_err(format!("Invalid {label}: {num}")));
    }
    Ok(num)
}

#[inline]
fn to_js<T: Serialize + ?Sized>(val: &T) -> Result<JsValue, JsValue> {
    val.serialize(&JSON_SER)
        .map_err(|e| js_err(format!("Serialization error: {e}")))
}

#[inline]
fn from_js<T: DeserializeOwned>(val: JsValue) -> Result<T, JsValue> {
    serde_wasm_bindgen::from_value(val).map_err(|e| js_err(format!("Invalid argument: {e}")))
}

#[inline]
fn set_prop(obj: &Object, key: &str, val: &JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), val);
}

#[inline]
fn get_prop(obj: &JsValue, key: &str) -> JsValue {
    if obj.is_object() && !obj.is_null() {
        Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    }
}

#[inline]
fn has_explicit_null_prop(obj: &JsValue, key: &str) -> bool {
    if obj.is_object() && !obj.is_null() {
        let js_key = JsValue::from_str(key);
        Reflect::has(obj, &js_key).unwrap_or(false)
            && Reflect::get(obj, &js_key).is_ok_and(|v| v.is_null())
    } else {
        false
    }
}

/// Fast zero-overhead conversion from JS `Float32Array`, `Float64Array`, or `ArrayLike<number>` to `Vec<f32>`.
fn js_value_to_f32_vec(val: &JsValue) -> Result<Vec<f32>, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(Vec::new());
    }
    if val.is_instance_of::<Float32Array>() {
        let arr = val.unchecked_ref::<Float32Array>();
        let len = validate_length_u32(arr.length(), MAX_PCM_SAMPLES, "PCM audio buffer")
            .map_err(js_range_err)?;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| {
            js_range_err(format!(
                "Failed to allocate PCM audio buffer for {len} samples"
            ))
        })?;
        out.resize(len, 0.0);
        arr.copy_to(&mut out);
        return Ok(out);
    }
    if val.is_instance_of::<Float64Array>() {
        let arr = val.unchecked_ref::<Float64Array>();
        let len = validate_length_u32(arr.length(), MAX_PCM_SAMPLES, "PCM audio buffer")
            .map_err(js_range_err)?;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| {
            js_range_err(format!(
                "Failed to allocate PCM audio buffer for {len} samples"
            ))
        })?;
        const CHUNK: usize = 4096;
        let mut buf = [0.0_f64; CHUNK];
        let mut offset = 0usize;
        while offset < len {
            let n = (len - offset).min(CHUNK);
            arr.subarray(offset as u32, (offset + n) as u32)
                .copy_to(&mut buf[..n]);
            out.extend(buf[..n].iter().map(|&v| v as f32));
            offset += n;
        }
        return Ok(out);
    }
    if Array::is_array(val) {
        let arr = val.unchecked_ref::<Array>();
        let len = validate_length_u32(arr.length(), MAX_PCM_SAMPLES, "PCM audio buffer")
            .map_err(js_range_err)?;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| {
            js_range_err(format!(
                "Failed to allocate PCM audio buffer for {len} samples"
            ))
        })?;
        for i in 0..len {
            out.push(arr.get(i as u32).as_f64().unwrap_or(0.0) as f32);
        }
        return Ok(out);
    }
    if val.is_object() {
        let len_val = get_prop(val, "length");
        if let Some(len_f) = len_val.as_f64() {
            let len = validate_length_f64(len_f, MAX_PCM_SAMPLES, "PCM audio buffer")
                .map_err(js_range_err)?;
            let mut out = Vec::new();
            out.try_reserve_exact(len).map_err(|_| {
                js_range_err(format!(
                    "Failed to allocate PCM audio buffer for {len} samples"
                ))
            })?;
            for i in 0..len {
                let elem = Reflect::get_u32(val, i as u32).unwrap_or(JsValue::UNDEFINED);
                out.push(elem.as_f64().unwrap_or(0.0) as f32);
            }
            return Ok(out);
        }
    }
    Err(js_err(
        "Expected Float32Array, Float64Array, or ArrayLike<number> for PCM audio buffer",
    ))
}

/// Convert a Rust `VoicePrint` into a JS `VoicePrint` object with native `Float32Array` fields.
fn voice_print_to_js(vp: &VoicePrint) -> JsValue {
    let obj = Object::new();
    set_prop(&obj, "id", &JsValue::from_str(&vp.id));
    set_prop(
        &obj,
        "sampleRate",
        &JsValue::from_f64(vp.sample_rate as f64),
    );
    set_prop(&obj, "f0MedianHz", &JsValue::from_f64(vp.f0_median_hz));
    let res256 = Float32Array::from(vp.glottal_residual256.as_slice());
    let fir64 = Float32Array::from(vp.cavity_fir64.as_slice());
    set_prop(&obj, "glottalResidual256", &res256.into());
    set_prop(&obj, "cavityFir64", &fir64.into());
    set_prop(&obj, "residualMix", &JsValue::from_f64(vp.residual_mix));
    set_prop(&obj, "cavityMix", &JsValue::from_f64(vp.cavity_mix));
    set_prop(&obj, "flutterCents", &JsValue::from_f64(vp.flutter_cents));
    obj.into()
}

fn parse_js_voice_print_setting(val: &JsValue) -> Result<Option<VoicePrintSetting>, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if let Some(b) = val.as_bool() {
        return if b {
            Ok(None)
        } else {
            Ok(Some(VoicePrintSetting::Disabled(false)))
        };
    }
    if val.is_object() && !Array::is_array(val) {
        let id_raw = get_prop(val, "id");
        let id = if id_raw.is_undefined() {
            "custom".to_string()
        } else if let Some(s) = id_raw.as_string() {
            s
        } else {
            return Err(js_err("Invalid voicePrint.id: expected a string"));
        };
        let sr_raw = get_prop(val, "sampleRate");
        let sample_rate = if sr_raw.is_undefined() {
            24000
        } else {
            parse_js_sample_rate(&sr_raw, "voicePrint.sampleRate")?
        };
        let f0_median_hz = parse_optional_finite_f64(
            &get_prop(val, "f0MedianHz"),
            220.0,
            "voicePrint.f0MedianHz",
        )?;
        let res_raw = get_prop(val, "glottalResidual256");
        if res_raw.is_undefined() || res_raw.is_null() {
            return Err(js_range_err(format!(
                "Invalid voicePrint.glottalResidual256: expected Float32Array or ArrayLike<number> of length {VOICE_PRINT_RESIDUAL_LEN}"
            )));
        }
        let glottal_residual256 = js_value_to_f32_vec(&res_raw)?;
        if glottal_residual256.len() != VOICE_PRINT_RESIDUAL_LEN {
            return Err(js_range_err(format!(
                "Invalid voicePrint.glottalResidual256 length: expected {VOICE_PRINT_RESIDUAL_LEN}, got {}",
                glottal_residual256.len()
            )));
        }
        let fir_raw = get_prop(val, "cavityFir64");
        if fir_raw.is_undefined() || fir_raw.is_null() {
            return Err(js_range_err(format!(
                "Invalid voicePrint.cavityFir64: expected Float32Array or ArrayLike<number> of length {VOICE_PRINT_FIR_TAPS}"
            )));
        }
        let cavity_fir64 = js_value_to_f32_vec(&fir_raw)?;
        if cavity_fir64.len() != VOICE_PRINT_FIR_TAPS {
            return Err(js_range_err(format!(
                "Invalid voicePrint.cavityFir64 length: expected {VOICE_PRINT_FIR_TAPS}, got {}",
                cavity_fir64.len()
            )));
        }
        let residual_mix = parse_optional_finite_f64(
            &get_prop(val, "residualMix"),
            0.15,
            "voicePrint.residualMix",
        )?;
        let cavity_mix =
            parse_optional_finite_f64(&get_prop(val, "cavityMix"), 1.0, "voicePrint.cavityMix")?;
        let flutter_cents = parse_optional_finite_f64(
            &get_prop(val, "flutterCents"),
            3.8,
            "voicePrint.flutterCents",
        )?;
        return Ok(Some(VoicePrintSetting::Custom(VoicePrint {
            id,
            sample_rate,
            f0_median_hz,
            glottal_residual256,
            cavity_fir64,
            residual_mix,
            cavity_mix,
            flutter_cents,
        })));
    }
    Err(js_err(
        "Invalid voicePrint option: expected VoicePrint object, false, or null",
    ))
}

fn parse_js_voice_slice(val: &JsValue) -> Result<Option<VoiceSliceInput>, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if val.is_object() {
        let pcm = js_value_to_f32_vec(&get_prop(val, "pcm"))?;
        let sr_raw = get_prop(val, "sampleRate");
        let sample_rate = parse_optional_js_sample_rate(&sr_raw, 24000, "voiceSlice.sampleRate")?;
        return Ok(Some(VoiceSliceInput { pcm, sample_rate }));
    }
    Err(js_err(
        "Invalid voiceSlice option: expected { pcm, sampleRate }",
    ))
}

/// Extract `voicePrint` and `voiceSlice` via direct TypedArray copies (without mutating the caller's JS object)
/// and deserialize the remaining scalar/struct options cleanly.
fn parse_options_with_vp<T: DeserializeOwned + Default>(
    options: JsValue,
) -> Result<(T, Option<VoicePrintSetting>, Option<VoiceSliceInput>), JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok((T::default(), None, None));
    }
    if !options.is_object() {
        return Err(js_err("Expected options to be an object"));
    }

    let vp_raw = get_prop(&options, "voicePrint");
    let vs_raw = get_prop(&options, "voiceSlice");

    if vp_raw.is_undefined() && vs_raw.is_undefined() {
        let parsed: T = from_js(options)?;
        return Ok((parsed, None, None));
    }

    let vp = parse_js_voice_print_setting(&vp_raw)?;
    let vs = parse_js_voice_slice(&vs_raw)?;

    let shallow = Object::assign(&Object::new(), options.unchecked_ref::<Object>());
    let _ = Reflect::delete_property(&shallow, &JsValue::from_str("voicePrint"));
    let _ = Reflect::delete_property(&shallow, &JsValue::from_str("voiceSlice"));

    let parsed: T = from_js(shallow.into())?;
    Ok((parsed, vp, vs))
}

struct ResolvedTextInput {
    text: String,
    inferred_lang: Option<String>,
    inferred_format: Option<IpaInputFormat>,
}

fn resolve_js_utterance_input(
    input: JsValue,
    explicit_lang: Option<&str>,
) -> Result<ResolvedTextInput, JsValue> {
    if let Some(s) = input.as_string() {
        return Ok(ResolvedTextInput {
            text: s,
            inferred_lang: None,
            inferred_format: None,
        });
    }
    if input.is_undefined() || input.is_null() {
        return Ok(ResolvedTextInput {
            text: String::new(),
            inferred_lang: None,
            inferred_format: None,
        });
    }
    if input.is_object() {
        let preset_like: PresetLikeObject = from_js(input)?;
        let inferred_format = if preset_like
            .xsampa
            .as_ref()
            .is_some_and(|x| !x.trim().is_empty())
            && preset_like.ipa.as_ref().is_none_or(|i| i.trim().is_empty())
        {
            Some(IpaInputFormat::Xsampa)
        } else {
            None
        };
        let inferred_lang = preset_like.lang.clone().or_else(|| {
            if inferred_format.is_some() {
                Some("ipa".to_string())
            } else {
                None
            }
        });
        let text =
            core_extract_preset_input(&preset_like, explicit_lang.or(inferred_lang.as_deref()));
        return Ok(ResolvedTextInput {
            text,
            inferred_lang,
            inferred_format,
        });
    }
    Err(js_err(
        "Expected utterance input to be a string or structured input object",
    ))
}

fn parse_singing_score_input(score_input: JsValue) -> Result<SingingScoreInput, JsValue> {
    if let Some(dsl) = score_input.as_string() {
        return Ok(SingingScoreInput::Dsl(dsl));
    }
    if score_input.is_object() && !score_input.is_null() {
        let score: VocalScore = from_js(score_input)?;
        return Ok(SingingScoreInput::Score(score));
    }
    Err(js_err(
        "Expected singing scoreInput to be a DSL string or VocalScore object",
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsSpeechResultBody<'a, TTokens, TMeta> {
    sample_rate: u32,
    duration: f64,
    curves: &'a SynthesisCurves,
    plan: &'a SynthesisPlan,
    ground_truth: &'a GroundTruth,
    tokens: &'a TTokens,
    meta: &'a TMeta,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsSingResultBody<'a> {
    sample_rate: u32,
    duration: f64,
    curves: &'a SynthesisCurves,
    plan: &'a SynthesisPlan,
    ground_truth: &'a klatt_core::SingingGroundTruth,
    score: &'a VocalScore,
    meta: &'a klatt_core::CompileSingingMeta,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WasmWavExtraOptions {
    bit_depth: Option<u16>,
    dither: Option<bool>,
    text_grid_options: Option<TextGridExportOptions>,
    tsv_options: Option<TsvExportOptions>,
}

// ---------------------------------------------------------------------------
// Package Metadata & Voice / Preset Queries
// ---------------------------------------------------------------------------

/// Return crate / package version (`"0.7.4"`).
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Return the 6 supported physiological vocal-tract voice IDs.
#[wasm_bindgen(js_name = getSupportedVoices)]
pub fn get_supported_voices() -> Result<JsValue, JsValue> {
    let ids: Vec<&'static str> = SUPPORTED_VOICES.iter().map(|v| v.as_str()).collect();
    to_js(&ids)
}

/// Return all 6 physiological vocal-tract `VoiceProfile` descriptors.
#[wasm_bindgen(js_name = getVoiceProfiles)]
pub fn get_voice_profiles() -> Result<JsValue, JsValue> {
    to_js(&VOICE_PROFILES)
}

/// Resolve a `VoiceProfile` descriptor by voice ID (defaults to `'female'`).
#[wasm_bindgen(js_name = resolveVoiceProfile)]
pub fn resolve_voice_profile(voice: Option<String>) -> Result<JsValue, JsValue> {
    let v = PhoneticsVoice::parse_opt(voice.as_deref());
    to_js(core_resolve_voice_profile(v))
}

/// Retrieve pedagogical speech preset groups for `'zh'`, `'ja'`, `'en'`, `'ipa'`, or `'all'`.
#[wasm_bindgen(js_name = getPresets)]
pub fn get_presets(lang: Option<String>) -> Result<JsValue, JsValue> {
    if let Some(ref l) = lang {
        let trimmed = l.trim();
        if trimmed.eq_ignore_ascii_case("all") || trimmed == "*" {
            let obj = Object::new();
            for code in ["zh", "ja", "en", "ko", "ipa"] {
                let pack = core_get_language_presets(Some(code));
                set_prop(&obj, code, &to_js(&pack)?);
            }
            return Ok(obj.into());
        }
    }
    let pack = core_get_language_presets(lang.as_deref());
    to_js(&pack)
}

/// Alias of `getPresets(lang?)` matching `klatt-lf-synth/presets`.
#[wasm_bindgen(js_name = getLanguagePresets)]
pub fn get_language_presets(lang: Option<String>) -> Result<JsValue, JsValue> {
    get_presets(lang)
}

/// Extract canonical compilable text from a preset item or string.
#[wasm_bindgen(js_name = extractPresetInput)]
pub fn extract_preset_input(item: JsValue, lang: Option<String>) -> Result<String, JsValue> {
    if let Some(s) = item.as_string() {
        return Ok(s.trim().to_string());
    }
    if item.is_undefined() || item.is_null() {
        return Ok(String::new());
    }
    let obj: PresetLikeObject = from_js(item)?;
    Ok(core_extract_preset_input(&obj, lang.as_deref()))
}

/// Extract formatted phonetic subtitle (`nǐ hǎo`, Romaji, or `/IPA/`) from a preset item.
#[wasm_bindgen(js_name = extractPresetDisplaySub)]
pub fn extract_preset_display_sub(item: JsValue, lang: Option<String>) -> Result<String, JsValue> {
    if item.is_undefined() || item.is_null() {
        return Ok(String::new());
    }
    let obj: PresetLikeObject = from_js(item)?;
    Ok(core_extract_preset_display_sub(&obj, lang.as_deref()))
}

/// Retrieve curated public-domain singing score presets (`'zh' | 'ja' | 'en' | 'yue' | 'ipa' | 'all'`).
#[wasm_bindgen(js_name = getSingingPresets)]
pub fn get_singing_presets(lang: Option<String>) -> Result<JsValue, JsValue> {
    let items = core_get_singing_presets(lang.as_deref());
    to_js(items)
}

/// Retrieve a single curated singing score preset by ID (e.g. `'zh_molihua'`), or `null` if not found.
#[wasm_bindgen(js_name = getSingingPresetById)]
pub fn get_singing_preset_by_id(id: &str) -> Result<JsValue, JsValue> {
    match core_get_singing_preset_by_id(id) {
        Some(item) => to_js(item),
        None => Ok(JsValue::NULL),
    }
}

/// Retrieve grouped multilingual singing presets (`SINGING_PRESET_GROUPS`).
#[wasm_bindgen(js_name = getSingingPresetGroups)]
pub fn get_singing_preset_groups() -> Result<JsValue, JsValue> {
    to_js(core_singing_presets())
}

// ---------------------------------------------------------------------------
// Core Speech Synthesis & Multilingual Frontends
// ---------------------------------------------------------------------------

/// Compile and synthesize speech from Mandarin Hanzi/Pinyin, Japanese Kana/Romaji/Kanji,
/// American English text/ARPAbet, universal tonal IPA/X-SAMPA, or inline code-switched text.
#[wasm_bindgen]
pub fn synthesize(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let (mut opts, vp, vs) = parse_options_with_vp::<SynthesizeOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

    let resolved = resolve_js_utterance_input(input, opts.lang.as_deref())?;
    if opts.lang.is_none() {
        opts.lang = resolved.inferred_lang;
    }
    if opts.format.is_none() {
        opts.format = resolved.inferred_format;
    }

    let res = core_synthesize(&resolved.text, Some(&opts)).map_err(js_err)?;
    let body = JsSpeechResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        tokens: &res.tokens,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    Ok(js_obj.into())
}

/// Synonym alias for `synthesize(input, options?)`.
#[wasm_bindgen]
pub fn speak(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    synthesize(input, options)
}

/// Compile, synthesize, and serialize paired RIFF WAVE bytes (`Uint8Array`) + Praat `.TextGrid`
/// + `.tsv` alignment labels in a single synchronous call.
#[wasm_bindgen(js_name = synthesizeToWav)]
pub fn synthesize_to_wav(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let (mut opts, vp, vs) = parse_options_with_vp::<SynthesizeToWavOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

    let resolved = resolve_js_utterance_input(input, opts.lang.as_deref())?;
    if opts.lang.is_none() {
        opts.lang = resolved.inferred_lang;
    }
    if opts.format.is_none() {
        opts.format = resolved.inferred_format;
    }

    let res = core_synthesize_to_wav(&resolved.text, Some(&opts)).map_err(js_err)?;
    let body = JsSpeechResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        tokens: &res.tokens,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    let wav_arr = Uint8Array::from(res.wav.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    set_prop(&js_obj, "wav", &wav_arr.into());
    set_prop(&js_obj, "textGrid", &JsValue::from_str(&res.text_grid));
    set_prop(&js_obj, "tsv", &JsValue::from_str(&res.tsv));
    Ok(js_obj.into())
}

/// Synonym alias for `synthesizeToWav(input, options?)`.
#[wasm_bindgen(js_name = speakToWav)]
pub fn speak_to_wav(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    synthesize_to_wav(input, options)
}

/// Compile and synthesize speech directly from universal tonal IPA or X-SAMPA input.
#[wasm_bindgen(js_name = synthesizeIpa)]
pub fn synthesize_ipa(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let (mut opts, vp, vs) = parse_options_with_vp::<SynthesizeIpaOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

    let resolved = resolve_js_utterance_input(input, Some("ipa"))?;
    if opts.format.is_none() {
        opts.format = resolved.inferred_format;
    }

    let res = core_synthesize_ipa(&resolved.text, Some(&opts)).map_err(js_err)?;
    let body = JsSpeechResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        tokens: &res.tokens,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    Ok(js_obj.into())
}

/// Compile, synthesize, and serialize paired `.wav` + Praat `.TextGrid` + `.tsv` alignment labels
/// directly from universal tonal IPA or X-SAMPA input.
#[wasm_bindgen(js_name = synthesizeIpaToWav)]
pub fn synthesize_ipa_to_wav(input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let (mut opts, vp, vs) = parse_options_with_vp::<SynthesizeIpaToWavOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

    let resolved = resolve_js_utterance_input(input, Some("ipa"))?;
    if opts.format.is_none() {
        opts.format = resolved.inferred_format;
    }

    let res = core_synthesize_ipa_to_wav(&resolved.text, Some(&opts)).map_err(js_err)?;
    let body = JsSpeechResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        tokens: &res.tokens,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    let wav_arr = Uint8Array::from(res.wav.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    set_prop(&js_obj, "wav", &wav_arr.into());
    set_prop(&js_obj, "textGrid", &JsValue::from_str(&res.text_grid));
    set_prop(&js_obj, "tsv", &JsValue::from_str(&res.tsv));
    Ok(js_obj.into())
}

/// Synthesize mono floating-point waveform directly from a pre-compiled `SynthesisPlan`.
#[wasm_bindgen(js_name = synthesizeFromPlan)]
pub fn synthesize_from_plan(plan: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    if plan.is_undefined() || plan.is_null() || !plan.is_object() || Array::is_array(&plan) {
        return Err(js_err("Expected plan to be a SynthesisPlan object"));
    }
    let (mut plan_struct, plan_vp, plan_vs) = parse_options_with_vp::<SynthesisPlan>(plan)?;
    plan_struct.voice_print = plan_vp;
    plan_struct.voice_slice = plan_vs;

    let (mut opts, opt_vp, opt_vs) = parse_options_with_vp::<SynthesizePlanOptions>(options)?;
    opts.voice_print = opt_vp;
    opts.voice_slice = opt_vs;

    let rendered = core_synthesize_from_plan(&plan_struct, Some(&opts));
    let obj = Object::new();
    let pcm_arr = Float32Array::from(rendered.pcm.as_slice());
    set_prop(&obj, "pcm", &pcm_arr.into());
    set_prop(
        &obj,
        "sampleRate",
        &JsValue::from_f64(rendered.sample_rate as f64),
    );
    set_prop(&obj, "duration", &JsValue::from_f64(rendered.duration));
    set_prop(&obj, "curves", &to_js(&rendered.curves)?);
    Ok(obj.into())
}

/// Compile any Mandarin, Japanese, English, universal IPA/X-SAMPA, or inline code-switched utterance
/// into `{ plan, groundTruth, tokens, meta }` without rendering PCM audio.
#[wasm_bindgen(js_name = compileMultilingualUtterance)]
pub fn compile_multilingual_utterance(
    input: JsValue,
    overrides: JsValue,
) -> Result<JsValue, JsValue> {
    let mut ov: MultilingualCompileOverrides = if overrides.is_undefined() || overrides.is_null() {
        MultilingualCompileOverrides::default()
    } else {
        from_js(overrides)?
    };
    let resolved = resolve_js_utterance_input(input, ov.lang.as_deref())?;
    if ov.lang.is_none() {
        ov.lang = resolved.inferred_lang;
    }
    if ov.format.is_none() {
        ov.format = resolved.inferred_format;
    }

    let compiled =
        core_compile_multilingual_utterance(&resolved.text, Some(&ov)).map_err(js_err)?;
    to_js(&compiled)
}

/// Compile universal tonal IPA / X-SAMPA directly into `{ plan, groundTruth, tokens, meta }`.
#[wasm_bindgen(js_name = compileIpaUtterance)]
pub fn compile_ipa_utterance(input: JsValue, overrides: JsValue) -> Result<JsValue, JsValue> {
    let mut ov: IpaCompileOverrides = if overrides.is_undefined() || overrides.is_null() {
        IpaCompileOverrides::default()
    } else {
        from_js(overrides)?
    };
    let resolved = resolve_js_utterance_input(input, Some("ipa"))?;
    if ov.format.is_none() {
        ov.format = resolved.inferred_format;
    }
    let compiled = core_try_compile_ipa_utterance(&resolved.text, Some(&ov)).map_err(js_err)?;
    to_js(&compiled)
}

/// Normalize BCP-47 / human language aliases to `'zh' | 'ja' | 'en' | 'ipa'`, or `null` if unknown.
#[wasm_bindgen(js_name = normalizeLanguageCode)]
pub fn normalize_language_code(lang: Option<String>) -> JsValue {
    match lang.as_deref().and_then(core_normalize_language_code) {
        Some(code) => JsValue::from_str(code.as_str()),
        None => JsValue::NULL,
    }
}

/// Detect primary language / phonetic frontend (`'zh' | 'ja' | 'en' | 'ipa'`).
#[wasm_bindgen(js_name = detectLanguage)]
pub fn detect_language(input: JsValue, hint: Option<String>) -> Result<String, JsValue> {
    if let Some(norm) = hint.as_deref().and_then(core_normalize_language_code) {
        return Ok(norm.as_str().to_string());
    }
    if input.is_undefined() || input.is_null() {
        return Ok(PhoneticsLanguage::Zh.as_str().to_string());
    }
    if let Some(s) = input.as_string() {
        return Ok(core_detect_language(&s, None).as_str().to_string());
    }
    let resolved = resolve_js_utterance_input(input, None)?;
    Ok(
        core_detect_language(&resolved.text, resolved.inferred_lang.as_deref())
            .as_str()
            .to_string(),
    )
}

/// Segment an inline code-switched utterance into language-tagged spans.
#[wasm_bindgen(js_name = segmentCodeSwitchedUtterance)]
pub fn segment_code_switched_utterance(text: &str) -> Result<JsValue, JsValue> {
    let spans = core_segment_code_switched_utterance(text);
    to_js(&spans)
}

/// Convert Mandarin Hanzi, numbers, or diacritic Pinyin into tone-numbered Pinyin.
#[wasm_bindgen(js_name = hanziToPinyin)]
pub fn hanzi_to_pinyin(text: &str) -> String {
    core_hanzi_to_pinyin(text)
}

/// Convert ASCII X-SAMPA notation into canonical Unicode IPA.
#[wasm_bindgen(js_name = xsampaToIpa)]
pub fn xsampa_to_ipa(xsampa: &str) -> String {
    core_xsampa_to_ipa(xsampa)
}

/// Check whether a string contains unambiguous universal tonal/cross-linguistic IPA notation.
#[wasm_bindgen(js_name = isUniversalIpaString)]
pub fn is_universal_ipa_string(text: &str) -> bool {
    core_is_universal_ipa_string(text)
}

/// Register custom runtime Japanese lexicon overrides (`Record<string, string | { kana: string; accent?: number }>`).
#[wasm_bindgen(js_name = registerJapaneseLexicon)]
pub fn register_japanese_lexicon(entries: JsValue) -> Result<(), JsValue> {
    let map: std::collections::BTreeMap<String, JapaneseLexiconResult> = from_js(entries)?;
    core_register_japanese_lexicon_map(map);
    Ok(())
}

/// Clear all registered custom Japanese lexicon entries/resolvers.
#[wasm_bindgen(js_name = clearJapaneseLexicon)]
pub fn clear_japanese_lexicon() {
    core_clear_japanese_lexicon();
}

/// Return `true` if custom runtime Japanese lexicon entries or resolvers are active.
#[wasm_bindgen(js_name = hasJapaneseLexicon)]
pub fn has_japanese_lexicon() -> bool {
    core_has_japanese_lexicon()
}

/// Initialize the pure-Rust `jpreprocess` Japanese dictionary at runtime from a packed `KJPD` or POSIX `.tar` `Uint8Array`.
#[wasm_bindgen(js_name = initJapaneseDictionary)]
pub fn init_japanese_dictionary(dict_bytes: &Uint8Array) -> Result<(), JsValue> {
    if !core_is_jpreprocess_enabled() {
        return Err(js_err(
            "klatt-wasm was built with the `ja-jpreprocess` feature disabled; rebuild with `--features ja-jpreprocess` to load a Japanese dictionary at runtime",
        ));
    }
    let raw = dict_bytes.to_vec();
    core_load_japanese_dict_bytes(&raw).map_err(js_err)
}

/// Alias of `initJapaneseDictionary(dictBytes)` matching `klatt_core::load_japanese_dict_bytes`.
#[wasm_bindgen(js_name = loadJapaneseDictBytes)]
pub fn load_japanese_dict_bytes(dict_bytes: &Uint8Array) -> Result<(), JsValue> {
    init_japanese_dictionary(dict_bytes)
}

/// Clear any runtime-loaded `jpreprocess` Japanese dictionary.
#[wasm_bindgen(js_name = clearJapaneseDict)]
pub fn clear_japanese_dict() {
    core_clear_japanese_dict();
}

/// Return `true` if a `jpreprocess` Japanese dictionary is currently loaded.
#[wasm_bindgen(js_name = hasJapaneseDict)]
pub fn has_japanese_dict() -> bool {
    core_has_japanese_dict()
}

/// Return `true` if this WASM bundle includes the pure-Rust `jpreprocess` analyzer engine.
#[wasm_bindgen(js_name = isJpreprocessEnabled)]
pub fn is_jpreprocess_enabled() -> bool {
    core_is_jpreprocess_enabled()
}

// ---------------------------------------------------------------------------
// Physical Singing Voice Synthesis (SVS)
// ---------------------------------------------------------------------------

/// Synthesize a singing score (`VocalScore` object or Score/Jianpu/MML DSL string) into mono PCM (`Float32Array`).
#[wasm_bindgen]
pub fn sing(score_input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let parsed_input = parse_singing_score_input(score_input)?;
    let explicit_clear_nf = has_explicit_null_prop(&options, "noiseFloorDb");
    let (mut opts, vp, vs) = parse_options_with_vp::<SingOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;
    if explicit_clear_nf && opts.clear_noise_floor.is_none() {
        opts.clear_noise_floor = Some(true);
    }

    let res = core_sing(&parsed_input, Some(&opts)).map_err(js_err)?;
    let body = JsSingResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        score: &res.score,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    Ok(js_obj.into())
}

/// Synthesize a singing score or DSL string and export RIFF WAVE (`Uint8Array`), Praat `.TextGrid`,
/// and `.tsv` labels alongside full `SingResult` fields.
#[wasm_bindgen(js_name = singToWav)]
pub fn sing_to_wav(score_input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let parsed_input = parse_singing_score_input(score_input)?;
    let explicit_clear_nf = has_explicit_null_prop(&options, "noiseFloorDb");
    let (mut sing_opts, wav_extra) = if options.is_undefined() || options.is_null() {
        (SingOptions::default(), WasmWavExtraOptions::default())
    } else {
        if !options.is_object() {
            return Err(js_err("Expected SingToWavOptions to be an object"));
        }
        let vp_raw = get_prop(&options, "voicePrint");
        let vs_raw = get_prop(&options, "voiceSlice");
        let vp = parse_js_voice_print_setting(&vp_raw)?;
        let vs = parse_js_voice_slice(&vs_raw)?;

        let clean_js: JsValue = if vp_raw.is_undefined() && vs_raw.is_undefined() {
            options
        } else {
            let shallow = Object::assign(&Object::new(), options.unchecked_ref::<Object>());
            let _ = Reflect::delete_property(&shallow, &JsValue::from_str("voicePrint"));
            let _ = Reflect::delete_property(&shallow, &JsValue::from_str("voiceSlice"));
            shallow.into()
        };

        let mut s_opts: SingOptions = from_js(clean_js.clone())?;
        s_opts.voice_print = vp;
        s_opts.voice_slice = vs;
        let w_extra: WasmWavExtraOptions = from_js(clean_js)?;
        (s_opts, w_extra)
    };
    if explicit_clear_nf && sing_opts.clear_noise_floor.is_none() {
        sing_opts.clear_noise_floor = Some(true);
    }

    let full_opts = SingToWavOptions {
        sing: sing_opts,
        bit_depth: wav_extra.bit_depth,
        dither: wav_extra.dither,
        text_grid_options: wav_extra.text_grid_options,
        tsv_options: wav_extra.tsv_options,
    };

    let res = core_sing_to_wav(&parsed_input, Some(&full_opts)).map_err(js_err)?;
    let body = JsSingResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        score: &res.score,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    let wav_arr = Uint8Array::from(res.wav.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    set_prop(&js_obj, "wav", &wav_arr.into());
    set_prop(&js_obj, "textGrid", &JsValue::from_str(&res.text_grid));
    set_prop(&js_obj, "tsv", &JsValue::from_str(&res.tsv));
    Ok(js_obj.into())
}

/// Compile a singing score or DSL string into `{ plan, groundTruth, score, meta }` without rendering PCM.
#[wasm_bindgen(js_name = compileSinging)]
pub fn compile_singing(score_input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    let parsed_input = parse_singing_score_input(score_input)?;
    let explicit_clear_nf = has_explicit_null_prop(&options, "noiseFloorDb");
    let (mut opts, vp, vs) = parse_options_with_vp::<SingOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;
    if explicit_clear_nf && opts.clear_noise_floor.is_none() {
        opts.clear_noise_floor = Some(true);
    }

    let compiled = core_compile_singing(&parsed_input, Some(&opts)).map_err(js_err)?;
    to_js(&compiled)
}

/// Alias of `compileSinging` matching `klatt-lf-synth/singing` (`compileSingingScore`).
#[wasm_bindgen(js_name = compileSingingScore)]
pub fn compile_singing_score(score_input: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    compile_singing(score_input, options)
}

/// Parse a compact Slash-DSL, Jianpu (`@key`), or MML bar-score string into a structured `VocalScore`.
#[wasm_bindgen(js_name = parseSingingDsl)]
pub fn parse_singing_dsl(
    dsl: &str,
    default_bpm: Option<f64>,
    default_lang: Option<String>,
) -> Result<JsValue, JsValue> {
    let score =
        core_parse_singing_dsl(dsl, default_bpm, default_lang.as_deref()).map_err(js_err)?;
    to_js(&score)
}

/// Convert MIDI note number (e.g. `69`) to frequency in Hz (`440`).
#[wasm_bindgen(js_name = midiToHz)]
pub fn midi_to_hz(midi: f64) -> f64 {
    core_midi_to_hz(midi)
}

/// Convert frequency in Hz (`440`) to MIDI note number (`69`).
#[wasm_bindgen(js_name = hzToMidi)]
pub fn hz_to_midi(hz: f64) -> f64 {
    core_hz_to_midi(hz)
}

/// Parse a scientific pitch (`'C4'`, `'F#4'`), Jianpu degree (`"1'"`, `'5,'`), MIDI, Hz, or rest (`'R'`, `'0'`) into MIDI or `null`.
#[wasm_bindgen(js_name = parsePitchStrToMidi)]
pub fn parse_pitch_str_to_midi(
    pitch: &str,
    key_base_midi: Option<f64>,
) -> Result<JsValue, JsValue> {
    let base = key_base_midi.filter(|v| v.is_finite()).unwrap_or(60.0);
    match core_parse_pitch_str_to_midi(pitch, base).map_err(js_err)? {
        Some(m) => Ok(JsValue::from_f64(m)),
        None => Ok(JsValue::NULL),
    }
}

fn sing_result_to_js(res: &klatt_core::SingResult) -> Result<JsValue, JsValue> {
    let body = JsSingResultBody {
        sample_rate: res.sample_rate,
        duration: res.duration,
        curves: &res.curves,
        plan: &res.plan,
        ground_truth: &res.ground_truth,
        score: &res.score,
        meta: &res.meta,
    };
    let js_obj: Object = to_js(&body)?.unchecked_into();
    let pcm_arr = Float32Array::from(res.pcm.as_slice());
    set_prop(&js_obj, "pcm", &pcm_arr.into());
    Ok(js_obj.into())
}

fn stereo_sing_result_to_js(res: &klatt_core::StereoSingResult) -> Result<JsValue, JsValue> {
    let js_obj = Object::new();
    set_prop(
        &js_obj,
        "pcmLeft",
        &Float32Array::from(res.pcm_left.as_slice()).into(),
    );
    set_prop(
        &js_obj,
        "pcmRight",
        &Float32Array::from(res.pcm_right.as_slice()).into(),
    );
    set_prop(
        &js_obj,
        "interleavedStereo",
        &Float32Array::from(res.interleaved_stereo.as_slice()).into(),
    );
    set_prop(
        &js_obj,
        "sampleRate",
        &JsValue::from_f64(res.sample_rate as f64),
    );
    set_prop(&js_obj, "duration", &JsValue::from_f64(res.duration));
    if let Some(ref stems) = res.stems {
        let arr = Array::new_with_length(stems.len() as u32);
        for (i, s) in stems.iter().enumerate() {
            arr.set(i as u32, sing_result_to_js(s)?);
        }
        set_prop(&js_obj, "stems", &arr.into());
    } else {
        set_prop(&js_obj, "stems", &JsValue::NULL);
    }
    Ok(js_obj.into())
}

fn parse_js_vocal_score(score_input: JsValue) -> Result<VocalScore, JsValue> {
    if let Some(dsl) = score_input.as_string() {
        return core_parse_singing_dsl(&dsl, None, None).map_err(js_err);
    }
    if score_input.is_object() && !score_input.is_null() {
        return from_js(score_input);
    }
    Err(js_err(
        "Expected singing scoreInput to be a DSL string or VocalScore object",
    ))
}

/// Synthesize a multi-part stereo choir / harmony ensemble (`ChoirPart[]`) into `{ pcmLeft, pcmRight, interleavedStereo, sampleRate, duration, stems }`.
#[wasm_bindgen(js_name = singEnsemble)]
pub fn sing_ensemble(parts: JsValue, options: JsValue) -> Result<JsValue, JsValue> {
    if !Array::is_array(&parts) {
        return Err(js_err("Expected parts to be an array of ChoirPart objects"));
    }
    let arr = parts.unchecked_ref::<Array>();
    let len = validate_length_u32(arr.length(), MAX_ENSEMBLE_PARTS, "Ensemble parts")
        .map_err(js_range_err)?;
    let mut parsed_parts: Vec<ChoirPart> = Vec::new();
    parsed_parts.try_reserve_exact(len).map_err(|_| {
        js_range_err(format!(
            "Failed to allocate ensemble parts buffer for {len} entries"
        ))
    })?;
    for i in 0..len {
        let raw_part = arr.get(i as u32);
        if !raw_part.is_object() || raw_part.is_null() {
            return Err(js_err("Each ChoirPart entry must be an object"));
        }
        let raw_score = get_prop(&raw_part, "score");
        let score = parse_js_vocal_score(raw_score)?;
        let raw_opts = get_prop(&raw_part, "options");
        let part_opts = if raw_opts.is_undefined() || raw_opts.is_null() {
            None
        } else {
            let explicit_clear_nf = has_explicit_null_prop(&raw_opts, "noiseFloorDb");
            let (mut o, vp, vs) = parse_options_with_vp::<SingOptions>(raw_opts)?;
            o.voice_print = vp;
            o.voice_slice = vs;
            if explicit_clear_nf && o.clear_noise_floor.is_none() {
                o.clear_noise_floor = Some(true);
            }
            Some(o)
        };
        let shallow = Object::assign(&Object::new(), raw_part.unchecked_ref::<Object>());
        let _ = Reflect::delete_property(&shallow, &JsValue::from_str("score"));
        let _ = Reflect::delete_property(&shallow, &JsValue::from_str("options"));
        let mut part: ChoirPart = from_js(shallow.into())?;
        part.score = score;
        part.options = part_opts;
        parsed_parts.push(part);
    }

    let ens_opts: Option<EnsembleOptions> = if options.is_undefined() || options.is_null() {
        None
    } else {
        Some(from_js(options)?)
    };
    let res = core_sing_ensemble(&parsed_parts, ens_opts).map_err(js_err)?;
    stereo_sing_result_to_js(&res)
}

/// Synthesize a lead singing score with stereo Auto-Double-Tracking (ADT) layers.
#[wasm_bindgen(js_name = singAutoDoubleTrack)]
pub fn sing_auto_double_track(
    score_input: JsValue,
    base_options: JsValue,
    adt_options: JsValue,
) -> Result<JsValue, JsValue> {
    let score = parse_js_vocal_score(score_input)?;
    let base_opts = if base_options.is_undefined() || base_options.is_null() {
        None
    } else {
        let explicit_clear_nf = has_explicit_null_prop(&base_options, "noiseFloorDb");
        let (mut o, vp, vs) = parse_options_with_vp::<SingOptions>(base_options)?;
        o.voice_print = vp;
        o.voice_slice = vs;
        if explicit_clear_nf && o.clear_noise_floor.is_none() {
            o.clear_noise_floor = Some(true);
        }
        Some(o)
    };
    let adt: Option<AutoDoubleTrackOptions> = if adt_options.is_undefined() || adt_options.is_null()
    {
        None
    } else {
        Some(from_js(adt_options)?)
    };
    let res = core_sing_auto_double_track(&score, base_opts, adt).map_err(js_err)?;
    stereo_sing_result_to_js(&res)
}

/// Import a Standard MIDI File (SMF 0/1) vocal track (`Uint8Array`) into a structured `VocalScore`.
#[wasm_bindgen(js_name = importMidiVocal)]
pub fn import_midi_vocal(smf_bytes: &Uint8Array, options: JsValue) -> Result<JsValue, JsValue> {
    let raw = smf_bytes.to_vec();
    let opts: Option<MidiImportOptions> = if options.is_undefined() || options.is_null() {
        None
    } else {
        Some(from_js(options)?)
    };
    let score = core_import_midi_vocal(&raw, opts).map_err(js_err)?;
    to_js(&score)
}

/// Detect canonical singing language (`'zh' | 'ja' | 'en' | 'ipa'`) from a DSL string, `VocalScore`, or `SingingNote[]`.
#[wasm_bindgen(js_name = detectSingingLanguage)]
pub fn detect_singing_language(input: JsValue) -> Result<String, JsValue> {
    if let Some(dsl) = input.as_string() {
        let score = core_parse_singing_dsl(&dsl, None, None).map_err(js_err)?;
        return Ok(core_detect_singing_language(&score.notes)
            .as_str()
            .to_string());
    }
    if Array::is_array(&input) {
        let notes: Vec<SingingNote> = from_js(input)?;
        return Ok(core_detect_singing_language(&notes).as_str().to_string());
    }
    if input.is_object() && !input.is_null() {
        let score: VocalScore = from_js(input)?;
        return Ok(core_detect_singing_language(&score.notes)
            .as_str()
            .to_string());
    }
    Err(js_err(
        "Expected DSL string, VocalScore object, or SingingNote[] array",
    ))
}

// ---------------------------------------------------------------------------
// Realtime VoicePrint Inversion & Studio VoicePrints
// ---------------------------------------------------------------------------

/// Extract an acoustic `VoicePrint` directly from a mono speech waveform (`Float32Array`).
#[wasm_bindgen(js_name = extractVoicePrint)]
pub fn extract_voice_print(
    pcm: JsValue,
    sample_rate_or_options: JsValue,
    maybe_options: JsValue,
) -> Result<JsValue, JsValue> {
    let pcm_vec = js_value_to_f32_vec(&pcm)?;

    let (sample_rate, opts): (u32, Option<ExtractVoicePrintOptions>) = if sample_rate_or_options
        .as_f64()
        .is_some()
    {
        let sr = parse_js_sample_rate(&sample_rate_or_options, "sampleRate")?;
        let parsed_opts = if maybe_options.is_undefined() || maybe_options.is_null() {
            None
        } else {
            Some(from_js::<ExtractVoicePrintOptions>(maybe_options)?)
        };
        (sr, parsed_opts)
    } else if sample_rate_or_options.is_object() && !sample_rate_or_options.is_null() {
        let parsed_opts: ExtractVoicePrintOptions = from_js(sample_rate_or_options)?;
        (24000, Some(parsed_opts))
    } else if sample_rate_or_options.is_undefined() || sample_rate_or_options.is_null() {
        let parsed_opts = if maybe_options.is_undefined() || maybe_options.is_null() {
            None
        } else {
            Some(from_js::<ExtractVoicePrintOptions>(maybe_options)?)
        };
        (24000, parsed_opts)
    } else {
        return Err(js_range_err(
                "Invalid sampleRate: expected a finite positive number or ExtractVoicePrintOptions object",
            ));
    };

    let vp = core_extract_voice_print(&pcm_vec, sample_rate, opts.as_ref());
    Ok(voice_print_to_js(&vp))
}

/// Retrieve one of the 6 built-in studio `VoicePrint` profiles (`'female' | 'female_warm' | 'female_bright' | 'male' | 'male_bright' | 'male_deep'`).
#[wasm_bindgen(js_name = getStudioVoicePrint)]
pub fn get_studio_voice_print(voice: Option<String>) -> Result<JsValue, JsValue> {
    let resolved_voice = match voice {
        None => PhoneticsVoice::Female,
        Some(ref s) if s.trim().is_empty() => PhoneticsVoice::Female,
        Some(ref s) => s
            .parse::<PhoneticsVoice>()
            .map_err(|_| js_range_err(format!("Unsupported PhoneticsVoice: {s:?}")))?,
    };
    let vp = get_studio_voice_print_ref(resolved_voice);
    Ok(voice_print_to_js(vp))
}

/// Retrieve all 6 frozen built-in `STUDIO_VOICE_PRINTS` keyed by voice ID.
#[wasm_bindgen(js_name = getStudioVoicePrints)]
pub fn get_studio_voice_prints() -> JsValue {
    let map_obj = Object::new();
    for (voice, vp) in core_studio_voice_prints() {
        set_prop(&map_obj, voice.as_str(), &voice_print_to_js(vp));
    }
    map_obj.into()
}

// ---------------------------------------------------------------------------
// RIFF WAVE, Praat `.TextGrid` & `.tsv` Exporters
// ---------------------------------------------------------------------------

/// Encode mono PCM samples (`Float32Array`) into a standard 16-bit PCM or 32-bit IEEE Float RIFF WAVE `Uint8Array`.
#[wasm_bindgen(js_name = encodeWav)]
pub fn encode_wav(
    pcm: JsValue,
    options_or_sample_rate: JsValue,
    maybe_options: JsValue,
) -> Result<Uint8Array, JsValue> {
    let pcm_vec = js_value_to_f32_vec(&pcm)?;

    let mut wav_opts = WavEncodeOptions::default();
    if options_or_sample_rate.as_f64().is_some() {
        let sr = parse_js_sample_rate(&options_or_sample_rate, "WAV sampleRate")?;
        if !maybe_options.is_undefined() && !maybe_options.is_null() {
            wav_opts = from_js(maybe_options)?;
        }
        wav_opts.sample_rate = Some(sr);
    } else if !options_or_sample_rate.is_undefined() && !options_or_sample_rate.is_null() {
        if !options_or_sample_rate.is_object() || Array::is_array(&options_or_sample_rate) {
            return Err(js_range_err(
                "Invalid WAV sampleRate: expected a finite positive number or WavEncodeOptions object",
            ));
        }
        let sr_raw = get_prop(&options_or_sample_rate, "sampleRate");
        if sr_raw.is_undefined() || sr_raw.is_null() {
            wav_opts = from_js(options_or_sample_rate)?;
        } else {
            let sr = parse_js_sample_rate(&sr_raw, "WAV sampleRate")?;
            let shallow = Object::assign(
                &Object::new(),
                options_or_sample_rate.unchecked_ref::<Object>(),
            );
            let _ = Reflect::delete_property(&shallow, &JsValue::from_str("sampleRate"));
            wav_opts = from_js(shallow.into())?;
            wav_opts.sample_rate = Some(sr);
        }
    }

    let wav_bytes = core_encode_wav(&pcm_vec, wav_opts).map_err(js_range_err)?;
    Ok(Uint8Array::from(wav_bytes.as_slice()))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct JsGroundTruthIntervalLike {
    xmin: Option<f64>,
    xmax: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    text: Option<String>,
    label: Option<String>,
    phonetic: Option<String>,
    pinyin: Option<String>,
    kana: Option<String>,
    romaji: Option<String>,
    word: Option<String>,
    role: Option<String>,
}

impl JsGroundTruthIntervalLike {
    fn to_bounds_and_label(&self) -> Option<(f64, f64, String)> {
        let s = self.xmin.or(self.start)?;
        let e = self.xmax.or(self.end)?;
        if !s.is_finite() || !e.is_finite() {
            return None;
        }
        fn non_empty(o: &Option<String>) -> Option<&str> {
            o.as_deref().filter(|v| !v.is_empty())
        }
        let text = non_empty(&self.text)
            .or_else(|| non_empty(&self.label))
            .or_else(|| non_empty(&self.phonetic))
            .or_else(|| non_empty(&self.pinyin))
            .or_else(|| non_empty(&self.kana))
            .or_else(|| non_empty(&self.romaji))
            .or_else(|| non_empty(&self.word))
            .unwrap_or("")
            .to_string();
        Some((s, e, text))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct JsGroundTruthEventLike {
    t: Option<f64>,
    time: Option<f64>,
    number: Option<f64>,
    label: Option<String>,
    mark: Option<String>,
    text: Option<String>,
    kind: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct JsGroundTruthLike {
    duration: Option<f64>,
    xmin: Option<f64>,
    xmax: Option<f64>,
    syllables: Option<Vec<JsGroundTruthIntervalLike>>,
    moras: Option<Vec<JsGroundTruthIntervalLike>>,
    words: Option<Vec<JsGroundTruthIntervalLike>>,
    phones: Option<Vec<JsGroundTruthIntervalLike>>,
    events: Option<Vec<JsGroundTruthEventLike>>,
}

fn convert_js_ground_truth_like(
    gt_val: JsValue,
) -> Result<(GroundTruth, &'static str, Option<f64>, Option<f64>), JsValue> {
    if gt_val.is_undefined() || gt_val.is_null() {
        return Ok((GroundTruth::default(), "syllables", None, None));
    }
    let raw: JsGroundTruthLike = from_js(gt_val)?;

    let (unit_slice, default_tier_name): (&[JsGroundTruthIntervalLike], &'static str) =
        if let Some(s) = raw.syllables.as_ref().filter(|v| !v.is_empty()) {
            (s.as_slice(), "syllables")
        } else if let Some(m) = raw.moras.as_ref().filter(|v| !v.is_empty()) {
            (m.as_slice(), "moras")
        } else if let Some(w) = raw.words.as_ref().filter(|v| !v.is_empty()) {
            (w.as_slice(), "words")
        } else if let Some(ref s) = raw.syllables {
            (s.as_slice(), "syllables")
        } else if let Some(ref m) = raw.moras {
            (m.as_slice(), "moras")
        } else if let Some(ref w) = raw.words {
            (w.as_slice(), "words")
        } else {
            (&[], "syllables")
        };

    let syllables: Vec<GroundTruthSyllable> = unit_slice
        .iter()
        .filter_map(|iv| {
            let (xmin, xmax, text) = iv.to_bounds_and_label()?;
            Some(GroundTruthSyllable {
                xmin,
                xmax,
                text,
                ..GroundTruthSyllable::default()
            })
        })
        .collect();

    let phones: Vec<GroundTruthPhone> = raw
        .phones
        .unwrap_or_default()
        .into_iter()
        .filter_map(|iv| {
            let (xmin, xmax, text) = iv.to_bounds_and_label()?;
            Some(GroundTruthPhone {
                xmin,
                xmax,
                text,
                role: iv.role.unwrap_or_default(),
            })
        })
        .collect();

    let events: Vec<GroundTruthEvent> = raw
        .events
        .unwrap_or_default()
        .into_iter()
        .filter_map(|ev| {
            let t = ev.t.or(ev.time).or(ev.number)?;
            if !t.is_finite() {
                return None;
            }
            fn non_empty(o: &Option<String>) -> Option<&str> {
                o.as_deref().filter(|v| !v.is_empty())
            }
            let label = non_empty(&ev.label)
                .or_else(|| non_empty(&ev.mark))
                .or_else(|| non_empty(&ev.text))
                .or_else(|| non_empty(&ev.kind))
                .unwrap_or("")
                .to_string();
            Some(GroundTruthEvent {
                t,
                kind: ev.kind.unwrap_or_default(),
                label,
            })
        })
        .collect();

    let duration = raw.duration.filter(|d| d.is_finite()).unwrap_or(0.0);
    let gt = GroundTruth {
        duration,
        syllables,
        phones,
        events,
        target_guide: TargetGuide::default(),
    };
    Ok((gt, default_tier_name, raw.xmin, raw.xmax))
}

/// Serialize a speech or singing `groundTruth` object into a Praat UTF-8 Long Text `.TextGrid`.
#[wasm_bindgen(js_name = groundTruthToTextGrid)]
pub fn ground_truth_to_text_grid(gt: JsValue, options: JsValue) -> Result<String, JsValue> {
    let (core_gt, default_unit_name, gt_xmin, gt_xmax) = convert_js_ground_truth_like(gt)?;
    let mut tg_opts: TextGridExportOptions = if options.is_undefined() || options.is_null() {
        TextGridExportOptions::default()
    } else {
        from_js(options)?
    };
    if tg_opts.syllable_tier_name.is_none() {
        tg_opts.syllable_tier_name = Some(default_unit_name.to_string());
    }
    if tg_opts.xmin.is_none() {
        tg_opts.xmin = gt_xmin;
    }
    if tg_opts.xmax.is_none() {
        tg_opts.xmax = gt_xmax;
    }
    Ok(core_ground_truth_to_textgrid(&core_gt, tg_opts))
}

/// Export a speech or singing `groundTruth` timeline into `start\tend\tlabel` TSV format.
#[wasm_bindgen(js_name = groundTruthToTsv)]
pub fn ground_truth_to_tsv(gt: JsValue, options: JsValue) -> Result<String, JsValue> {
    let (core_gt, _, _, _) = convert_js_ground_truth_like(gt)?;
    let tsv_opts: TsvExportOptions = if options.is_undefined() || options.is_null() {
        TsvExportOptions::default()
    } else {
        from_js(options)?
    };
    Ok(core_ground_truth_to_tsv(&core_gt, tsv_opts))
}

/// Encode stereo left/right PCM channels (`Float32Array`) into a 16-bit 2-channel interleaved RIFF WAVE `Uint8Array`.
#[wasm_bindgen(js_name = encodeWavStereo)]
pub fn encode_wav_stereo(
    left: JsValue,
    right: JsValue,
    sample_rate: JsValue,
    dither: Option<bool>,
) -> Result<Uint8Array, JsValue> {
    let l_vec = js_value_to_f32_vec(&left)?;
    let r_vec = js_value_to_f32_vec(&right)?;
    let sr = parse_optional_js_sample_rate(&sample_rate, 24000, "WAV sampleRate")?;
    let wav_bytes = core_encode_wav_stereo(&l_vec, &r_vec, sr, dither.unwrap_or(false));
    Ok(Uint8Array::from(wav_bytes.as_slice()))
}

/// Export a `SingingGroundTruth` object into standard or enhanced karaoke `.lrc` format.
#[wasm_bindgen(js_name = singingGroundTruthToLrc)]
pub fn singing_ground_truth_to_lrc(gt: JsValue, options: JsValue) -> Result<String, JsValue> {
    let sgt: SingingGroundTruth = from_js(gt)?;
    let opts: Option<LrcExportOptions> = if options.is_undefined() || options.is_null() {
        None
    } else {
        Some(from_js(options)?)
    };
    Ok(core_singing_ground_truth_to_lrc(&sgt, opts.as_ref()))
}

/// Export a `SingingGroundTruth` object into Advanced SubStation Alpha (`.ass`) karaoke subtitles with `{\k<cs>}` tags.
#[wasm_bindgen(js_name = singingGroundTruthToAss)]
pub fn singing_ground_truth_to_ass(gt: JsValue, options: JsValue) -> Result<String, JsValue> {
    let sgt: SingingGroundTruth = from_js(gt)?;
    let opts: Option<AssExportOptions> = if options.is_undefined() || options.is_null() {
        None
    } else {
        Some(from_js(options)?)
    };
    Ok(core_singing_ground_truth_to_ass(&sgt, opts.as_ref()))
}

/// Decode a mono or stereo 16-bit PCM / 32-bit IEEE Float RIFF WAVE `Uint8Array` into `{ pcm: Float32Array, sampleRate }`.
#[wasm_bindgen(js_name = decodeWav)]
pub fn decode_wav(wav_bytes: &Uint8Array) -> Result<JsValue, JsValue> {
    let raw = wav_bytes.to_vec();
    let (pcm, sr) = klatt_core::decode_wav_mono_f32(&raw).map_err(js_err)?;
    let obj = Object::new();
    let pcm_arr = Float32Array::from(pcm.as_slice());
    set_prop(&obj, "pcm", &pcm_arr.into());
    set_prop(&obj, "sampleRate", &JsValue::from_f64(sr as f64));
    Ok(obj.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_sample_rate_accepts_valid_and_rejects_invalid() {
        assert_eq!(validate_sample_rate_f64(24000.0, "sampleRate"), Ok(24000));
        assert_eq!(validate_sample_rate_f64(44100.4, "sampleRate"), Ok(44100));
        assert_eq!(
            validate_sample_rate_f64(u32::MAX as f64, "sampleRate"),
            Ok(u32::MAX)
        );

        assert!(validate_sample_rate_f64(0.0, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(-1.0, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(-24000.0, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(0.4, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(f64::NAN, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(f64::INFINITY, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(f64::NEG_INFINITY, "sampleRate").is_err());
        assert!(validate_sample_rate_f64((u32::MAX as f64) + 1.0, "sampleRate").is_err());
        assert!(validate_sample_rate_f64(5e9, "sampleRate").is_err());
    }

    #[test]
    fn validate_length_enforces_integer_and_bounds() {
        assert_eq!(validate_length_f64(0.0, MAX_PCM_SAMPLES, "PCM"), Ok(0));
        assert_eq!(
            validate_length_f64(MAX_PCM_SAMPLES as f64, MAX_PCM_SAMPLES, "PCM"),
            Ok(MAX_PCM_SAMPLES)
        );
        // 600s at 48 kHz must fit within MAX_PCM_SAMPLES
        assert_eq!(
            validate_length_f64((600 * 48_000) as f64, MAX_PCM_SAMPLES, "PCM"),
            Ok(600 * 48_000)
        );

        assert!(validate_length_f64(-1.0, MAX_PCM_SAMPLES, "PCM").is_err());
        assert!(validate_length_f64(1.5, MAX_PCM_SAMPLES, "PCM").is_err());
        assert!(validate_length_f64(f64::NAN, MAX_PCM_SAMPLES, "PCM").is_err());
        assert!(validate_length_f64(f64::INFINITY, MAX_PCM_SAMPLES, "PCM").is_err());
        assert!(validate_length_f64((MAX_PCM_SAMPLES + 1) as f64, MAX_PCM_SAMPLES, "PCM").is_err());
        assert!(validate_length_f64(1e9, MAX_PCM_SAMPLES, "PCM").is_err());

        assert_eq!(validate_length_u32(0, MAX_ENSEMBLE_PARTS, "parts"), Ok(0));
        assert_eq!(
            validate_length_u32(MAX_ENSEMBLE_PARTS as u32, MAX_ENSEMBLE_PARTS, "parts"),
            Ok(MAX_ENSEMBLE_PARTS)
        );
        assert!(
            validate_length_u32((MAX_ENSEMBLE_PARTS + 1) as u32, MAX_ENSEMBLE_PARTS, "parts")
                .is_err()
        );
        assert!(validate_length_u32(u32::MAX, MAX_PCM_SAMPLES, "PCM").is_err());
    }

    #[test]
    fn try_compile_ipa_utterance_rejects_empty_and_non_syllabic_input() {
        assert!(core_try_compile_ipa_utterance("", None).is_err());
        assert!(core_try_compile_ipa_utterance("   ", None).is_err());
        assert!(core_try_compile_ipa_utterance("...", None).is_err());
        assert!(core_try_compile_ipa_utterance("//", None).is_err());

        let ok = core_try_compile_ipa_utterance("/tɕʰi˥˥/", None)
            .expect("valid syllabic IPA should compile");
        assert!(!ok.tokens.is_empty());
        assert!(ok.plan.duration > 0.0);
    }

    #[test]
    fn core_defaults_align_wav_presets_and_clear_noise_floor() {
        // Default encode_wav sample rate is 44100 Hz
        let wav = core_encode_wav(&[0.0_f32; 256], WavEncodeOptions::default())
            .expect("default encode_wav should succeed");
        let sr = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        assert_eq!(sr, 44_100);

        // Default get_language_presets(None) returns "zh" pack
        let default_pack = core_get_language_presets(None);
        assert_eq!(default_pack.lang, PhoneticsLanguage::Zh);
        assert!(!default_pack.presets.is_empty());

        // clear_noise_floor=Some(true) clears noise_floor_db; Some(false) preserves it
        let mut nf = Some(-48.0);
        let clear_opts = SingOptions {
            clear_noise_floor: Some(true),
            ..Default::default()
        };
        clear_opts.apply_noise_floor_override(&mut nf);
        assert_eq!(nf, None);

        let mut nf_preserved = Some(-48.0);
        let keep_opts = SingOptions {
            clear_noise_floor: Some(false),
            ..Default::default()
        };
        keep_opts.apply_noise_floor_override(&mut nf_preserved);
        assert_eq!(nf_preserved, Some(-48.0));
    }
}
