//! `klatt-wasm` — WebAssembly bindings for `klatt-lf-synth`.
//!
//! Provides zero-dependency synchronous JavaScript/TypeScript APIs compatible with
//! `klatt-lf-synth`, returning native `Float32Array` PCM buffers, `Uint8Array` RIFF WAVE
//! bytes, and pure JSON-compatible camelCase metadata objects.

use js_sys::{Array, Float32Array, Float64Array, Object, RangeError, Reflect, Uint8Array};
use klatt_core::{
    clear_japanese_dict as core_clear_japanese_dict,
    clear_japanese_lexicon as core_clear_japanese_lexicon,
    compile_ipa_utterance as core_compile_ipa_utterance,
    compile_multilingual_utterance as core_compile_multilingual_utterance,
    compile_singing as core_compile_singing,
    detect_language as core_detect_language,
    encode_wav as core_encode_wav,
    extract_preset_display_sub as core_extract_preset_display_sub,
    extract_preset_input as core_extract_preset_input,
    extract_voice_print as core_extract_voice_print,
    get_language_presets as core_get_language_presets,
    get_singing_preset_by_id as core_get_singing_preset_by_id,
    get_singing_presets as core_get_singing_presets,
    get_studio_voice_print_ref,
    ground_truth_to_textgrid as core_ground_truth_to_textgrid,
    ground_truth_to_tsv as core_ground_truth_to_tsv,
    hanzi_to_pinyin as core_hanzi_to_pinyin,
    has_japanese_dict as core_has_japanese_dict,
    has_japanese_lexicon as core_has_japanese_lexicon,
    is_jpreprocess_enabled as core_is_jpreprocess_enabled,
    is_universal_ipa_string as core_is_universal_ipa_string,
    load_japanese_dict_bytes as core_load_japanese_dict_bytes,
    normalize_language_code as core_normalize_language_code,
    parse_singing_dsl as core_parse_singing_dsl,
    register_japanese_lexicon_map as core_register_japanese_lexicon_map,
    resolve_voice_profile as core_resolve_voice_profile,
    segment_code_switched_utterance as core_segment_code_switched_utterance,
    sing as core_sing,
    sing_to_wav as core_sing_to_wav,
    singing_presets as core_singing_presets,
    studio_voice_prints as core_studio_voice_prints,
    synthesize as core_synthesize,
    synthesize_from_plan as core_synthesize_from_plan,
    synthesize_ipa as core_synthesize_ipa,
    synthesize_ipa_to_wav as core_synthesize_ipa_to_wav,
    synthesize_to_wav as core_synthesize_to_wav,
    xsampa_to_ipa as core_xsampa_to_ipa,
    ExtractVoicePrintOptions, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, IpaCompileOverrides, IpaInputFormat, JapaneseLexiconResult,
    MultilingualCompileOverrides,
    PhoneticsLanguage, PhoneticsVoice, PresetLikeObject, SingOptions, SingToWavOptions,
    SingingScoreInput, SynthesisCurves, SynthesisPlan, SynthesizeIpaOptions,
    SynthesizeIpaToWavOptions, SynthesizeOptions, SynthesizePlanOptions, SynthesizeToWavOptions,
    TargetGuide, TextGridExportOptions, TsvExportOptions, VocalScore, VoicePrint,
    VoicePrintSetting, VoiceSliceInput, WavEncodeOptions, SUPPORTED_VOICES, VOICE_PROFILES,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const JSON_SER: serde_wasm_bindgen::Serializer = serde_wasm_bindgen::Serializer::json_compatible();

#[inline]
fn js_err(msg: impl AsRef<str>) -> JsValue {
    js_sys::Error::new(msg.as_ref()).into()
}

#[inline]
fn js_range_err(msg: impl AsRef<str>) -> JsValue {
    RangeError::new(msg.as_ref()).into()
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

/// Fast zero-overhead conversion from JS `Float32Array`, `Float64Array`, or `ArrayLike<number>` to `Vec<f32>`.
fn js_value_to_f32_vec(val: &JsValue) -> Result<Vec<f32>, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(Vec::new());
    }
    if val.is_instance_of::<Float32Array>() {
        return Ok(Float32Array::from(val.clone()).to_vec());
    }
    if val.is_instance_of::<Float64Array>() {
        let f64_vec = Float64Array::from(val.clone()).to_vec();
        return Ok(f64_vec.into_iter().map(|v| v as f32).collect());
    }
    if Array::is_array(val) {
        let arr = Array::from(val);
        let len = arr.length() as usize;
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            out.push(arr.get(i as u32).as_f64().unwrap_or(0.0) as f32);
        }
        return Ok(out);
    }
    if val.is_object() {
        let len_val = get_prop(val, "length");
        if let Some(len_f) = len_val.as_f64() {
            if len_f.is_finite() && len_f >= 0.0 {
                let len = len_f as usize;
                let mut out = Vec::with_capacity(len);
                for i in 0..len {
                    let elem = Reflect::get_u32(val, i as u32).unwrap_or(JsValue::UNDEFINED);
                    out.push(elem.as_f64().unwrap_or(0.0) as f32);
                }
                return Ok(out);
            }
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
    set_prop(&obj, "sampleRate", &JsValue::from_f64(vp.sample_rate as f64));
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
    if val.is_object() {
        let id = get_prop(val, "id")
            .as_string()
            .unwrap_or_else(|| "custom".to_string());
        let sample_rate = get_prop(val, "sampleRate")
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.round() as u32)
            .unwrap_or(24000);
        let f0_median_hz = get_prop(val, "f0MedianHz")
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(220.0);
        let glottal_residual256 = js_value_to_f32_vec(&get_prop(val, "glottalResidual256"))?;
        let cavity_fir64 = js_value_to_f32_vec(&get_prop(val, "cavityFir64"))?;
        let residual_mix = get_prop(val, "residualMix")
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.15);
        let cavity_mix = get_prop(val, "cavityMix")
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(1.0);
        let flutter_cents = get_prop(val, "flutterCents")
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(3.8);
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
    Err(js_err("Invalid voicePrint option: expected VoicePrint object, false, or null"))
}

fn parse_js_voice_slice(val: &JsValue) -> Result<Option<VoiceSliceInput>, JsValue> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if val.is_object() {
        let pcm = js_value_to_f32_vec(&get_prop(val, "pcm"))?;
        let sample_rate = get_prop(val, "sampleRate")
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.round() as u32)
            .unwrap_or(24000);
        return Ok(Some(VoiceSliceInput { pcm, sample_rate }));
    }
    Err(js_err("Invalid voiceSlice option: expected { pcm, sampleRate }"))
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
            && preset_like
                .ipa
                .as_ref()
                .map_or(true, |i| i.trim().is_empty())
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
        let text = core_extract_preset_input(
            &preset_like,
            explicit_lang.or(inferred_lang.as_deref()),
        );
        return Ok(ResolvedTextInput {
            text,
            inferred_lang,
            inferred_format,
        });
    }
    Err(js_err("Expected utterance input to be a string or structured input object"))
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

/// Return crate / package version (`"0.6.8"`).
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
            for code in ["zh", "ja", "en", "ipa"] {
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

/// Retrieve curated public-domain singing score presets (`'zh' | 'ja' | 'en' | 'all'`).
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

/// Retrieve grouped trilingual singing presets (`SINGING_PRESET_GROUPS`).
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
    set_prop(&obj, "sampleRate", &JsValue::from_f64(rendered.sample_rate as f64));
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

    let compiled = core_compile_multilingual_utterance(&resolved.text, Some(&ov)).map_err(js_err)?;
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
    let compiled = core_compile_ipa_utterance(&resolved.text, Some(&ov));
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
    Ok(core_detect_language(&resolved.text, resolved.inferred_lang.as_deref())
        .as_str()
        .to_string())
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
    let raw = dict_bytes.to_vec();
    core_load_japanese_dict_bytes(&raw).map_err(js_err)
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
    let (mut opts, vp, vs) = parse_options_with_vp::<SingOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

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
    let (sing_opts, wav_extra) = if options.is_undefined() || options.is_null() {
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
    let (mut opts, vp, vs) = parse_options_with_vp::<SingOptions>(options)?;
    opts.voice_print = vp;
    opts.voice_slice = vs;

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

    let (sample_rate, opts): (u32, Option<ExtractVoicePrintOptions>) =
        if let Some(sr_num) = sample_rate_or_options.as_f64() {
            let sr = if sr_num.is_finite() && sr_num > 0.0 {
                sr_num.round() as u32
            } else {
                24000
            };
            let parsed_opts = if maybe_options.is_undefined() || maybe_options.is_null() {
                None
            } else {
                Some(from_js::<ExtractVoicePrintOptions>(maybe_options)?)
            };
            (sr, parsed_opts)
        } else if sample_rate_or_options.is_object() && !sample_rate_or_options.is_null() {
            let parsed_opts: ExtractVoicePrintOptions = from_js(sample_rate_or_options)?;
            (24000, Some(parsed_opts))
        } else {
            let parsed_opts = if maybe_options.is_undefined() || maybe_options.is_null() {
                None
            } else {
                Some(from_js::<ExtractVoicePrintOptions>(maybe_options)?)
            };
            (24000, parsed_opts)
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
    if let Some(sr_num) = options_or_sample_rate.as_f64() {
        if !sr_num.is_finite() || sr_num <= 0.0 || sr_num.round() <= 0.0 {
            return Err(js_range_err(format!("Invalid WAV sampleRate: {sr_num}")));
        }
        if !maybe_options.is_undefined() && !maybe_options.is_null() {
            wav_opts = from_js(maybe_options)?;
        }
        wav_opts.sample_rate = Some(sr_num.round() as u32);
    } else if !options_or_sample_rate.is_undefined() && !options_or_sample_rate.is_null() {
        let sr_raw = get_prop(&options_or_sample_rate, "sampleRate");
        if let Some(sr_f) = sr_raw.as_f64() {
            if !sr_f.is_finite() || sr_f <= 0.0 || sr_f.round() <= 0.0 {
                return Err(js_range_err(format!("Invalid WAV sampleRate: {sr_f}")));
            }
        }
        wav_opts = from_js(options_or_sample_rate)?;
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
        let text = self
            .text
            .as_deref()
            .or(self.label.as_deref())
            .or(self.phonetic.as_deref())
            .or(self.pinyin.as_deref())
            .or(self.kana.as_deref())
            .or(self.romaji.as_deref())
            .or(self.word.as_deref())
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
        if let Some(ref s) = raw.syllables.as_ref().filter(|v| !v.is_empty()) {
            (s.as_slice(), "syllables")
        } else if let Some(ref m) = raw.moras.as_ref().filter(|v| !v.is_empty()) {
            (m.as_slice(), "moras")
        } else if let Some(ref w) = raw.words.as_ref().filter(|v| !v.is_empty()) {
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
            let label = ev
                .label
                .or(ev.mark)
                .or(ev.text)
                .or_else(|| ev.kind.clone())
                .unwrap_or_default();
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
