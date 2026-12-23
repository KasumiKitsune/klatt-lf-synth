use klatt_english::{CompileEnglishResult, EnglishCompileOverrides, ParsedEnglishToken};
use klatt_ipa::{
    CompileIpaMeta, CompileIpaResult, ConcaveCircumflexMode, IpaCompileOverrides, IpaInputFormat,
    IpaSandhiMode, ParsedIpaToken, ToneDiacriticMode, ToneNumberMode,
};
use klatt_japanese::{CompileJapaneseResult, JapaneseCompileOverrides, ParsedJapaneseToken};
use klatt_korean::{CompileKoreanResult, KoreanCompileOverrides, ParsedKoreanToken};
use klatt_mandarin::{
    CompileMandarinResult, MandarinCompileOverrides, ParsedPinyinToken, PinyinTokenKind,
};
use klatt_types::{
    GroundTruth, PhoneticsPrinciplesPatch, PhoneticsVoice, SpanProsodyContext, SynthesisCurves,
    SynthesisPlan, SynthesizePlanOptions, TextGridExportOptions, TsvExportOptions,
    VoicePrintSetting, VoiceSliceInput, VowelFormantShift, WavEncodeOptions,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use std::str::FromStr;

/// Default maximum speech synthesis duration in seconds (`600.0`).
pub const MAX_SPEECH_DURATION_SEC: f64 = 600.0;

/// Supported canonical frontend / language identifiers (`"zh"`, `"ja"`, `"en"`, `"ipa"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PhoneticsLanguage {
    #[default]
    #[serde(rename = "zh")]
    Zh,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "ko")]
    Ko,
    #[serde(rename = "ipa")]
    Ipa,
}

impl PhoneticsLanguage {
    #[inline]
    pub fn as_str(self) -> &'static str {
        match self {
            PhoneticsLanguage::Zh => "zh",
            PhoneticsLanguage::Ja => "ja",
            PhoneticsLanguage::En => "en",
            PhoneticsLanguage::Ko => "ko",
            PhoneticsLanguage::Ipa => "ipa",
        }
    }

    #[inline]
    pub fn name_zh(self) -> &'static str {
        match self {
            PhoneticsLanguage::Zh => "普通话",
            PhoneticsLanguage::Ja => "日语",
            PhoneticsLanguage::En => "英语",
            PhoneticsLanguage::Ko => "韩语",
            PhoneticsLanguage::Ipa => "国际音标",
        }
    }

    #[inline]
    pub fn short_label(self) -> &'static str {
        match self {
            PhoneticsLanguage::Zh => "普通话",
            PhoneticsLanguage::Ja => "日语",
            PhoneticsLanguage::En => "英语",
            PhoneticsLanguage::Ko => "韩语",
            PhoneticsLanguage::Ipa => "IPA",
        }
    }
}

impl fmt::Display for PhoneticsLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PhoneticsLanguage {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        crate::detect::normalize_language_code(s)
            .ok_or_else(|| format!("Unsupported PhoneticsLanguage: {s:?}"))
    }
}

/// Primary natural-language frontends matching `SUPPORTED_LANGUAGES` in `frontends.ts`.
pub const SUPPORTED_LANGUAGES: [PhoneticsLanguage; 4] = [
    PhoneticsLanguage::Zh,
    PhoneticsLanguage::Ja,
    PhoneticsLanguage::En,
    PhoneticsLanguage::Ko,
];

/// All 4 frontend identifiers including universal tonal IPA.
pub const ALL_PHONETICS_LANGUAGES: [PhoneticsLanguage; 5] = [
    PhoneticsLanguage::Zh,
    PhoneticsLanguage::Ja,
    PhoneticsLanguage::En,
    PhoneticsLanguage::Ko,
    PhoneticsLanguage::Ipa,
];

/// Language-tagged span emitted by [`crate::segment_code_switched_utterance`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeSwitchSpan {
    pub lang: PhoneticsLanguage,
    pub text: String,
    pub pause_after_sec: f64,
}

/// Unified parsed token wrapper spanning Mandarin, Japanese, English, and universal IPA frontends.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum MultilingualToken {
    Mandarin(ParsedPinyinToken),
    Japanese(ParsedJapaneseToken),
    English(ParsedEnglishToken),
    Korean(ParsedKoreanToken),
    Ipa(ParsedIpaToken),
}

impl MultilingualToken {
    pub fn is_syllable(&self) -> bool {
        match self {
            MultilingualToken::Mandarin(t) => t.kind == PinyinTokenKind::Syllable,
            MultilingualToken::Japanese(t) => !t.is_pause(),
            MultilingualToken::English(t) => !t.is_pause(),
            MultilingualToken::Korean(t) => t.is_syllable(),
            MultilingualToken::Ipa(t) => !t.is_pause(),
        }
    }

    pub fn is_pause(&self) -> bool {
        !self.is_syllable()
    }
}

impl<'de> Deserialize<'de> for MultilingualToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let val = serde_json::Value::deserialize(deserializer)?;
        if let Some(obj) = val.as_object() {
            if obj.get("nucleus").is_some_and(|v| v.is_object()) || obj.contains_key("boundary") {
                if let Ok(tk) = serde_json::from_value::<ParsedIpaToken>(val.clone()) {
                    return Ok(MultilingualToken::Ipa(tk));
                }
            }
            if obj.contains_key("kana")
                || obj.contains_key("unitType")
                || obj.contains_key("moraPitches")
                || obj.contains_key("isMajor")
            {
                if let Ok(tk) = serde_json::from_value::<ParsedJapaneseToken>(val.clone()) {
                    return Ok(MultilingualToken::Japanese(tk));
                }
            }
            if obj.contains_key("choseong")
                || obj.contains_key("jungseong")
                || obj.contains_key("jongseong")
                || obj.contains_key("apIndex")
            {
                if let Ok(tk) = serde_json::from_value::<ParsedKoreanToken>(val.clone()) {
                    return Ok(MultilingualToken::Korean(tk));
                }
            }
            if obj.contains_key("arpabet") || obj.contains_key("word") || obj.contains_key("onset")
            {
                if let Ok(tk) = serde_json::from_value::<ParsedEnglishToken>(val.clone()) {
                    return Ok(MultilingualToken::English(tk));
                }
            }
            if let Ok(tk) = serde_json::from_value::<ParsedPinyinToken>(val.clone()) {
                return Ok(MultilingualToken::Mandarin(tk));
            }
        }
        serde_json::from_value::<ParsedPinyinToken>(val.clone())
            .map(MultilingualToken::Mandarin)
            .or_else(|_| {
                serde_json::from_value::<ParsedEnglishToken>(val.clone())
                    .map(MultilingualToken::English)
            })
            .or_else(|_| {
                serde_json::from_value::<ParsedJapaneseToken>(val.clone())
                    .map(MultilingualToken::Japanese)
            })
            .or_else(|_| {
                serde_json::from_value::<ParsedKoreanToken>(val.clone())
                    .map(MultilingualToken::Korean)
            })
            .or_else(|_| serde_json::from_value::<ParsedIpaToken>(val).map(MultilingualToken::Ipa))
            .map_err(serde::de::Error::custom)
    }
}

/// Unified compile overrides across Mandarin, Japanese, English, universal IPA, and mixed utterances.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MultilingualCompileOverrides {
    pub lang: Option<String>,
    pub voice: Option<PhoneticsVoice>,
    pub f0: Option<f64>,
    pub f0_scale: Option<f64>,
    pub f0_span: Option<f64>,
    pub rd_bias: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub vot_bias_ms: Option<f64>,
    pub nasal_bias: Option<f64>,
    pub vowel_formant_shift: Option<VowelFormantShift>,
    pub formant_shift: Option<VowelFormantShift>,
    pub tone_sandhi: Option<bool>,
    pub lexical_neutral_tone: Option<bool>,
    pub devoicing: Option<bool>,
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    pub noise_floor_db: Option<f64>,
    pub seed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

impl MultilingualCompileOverrides {
    pub fn to_mandarin_overrides(&self) -> MandarinCompileOverrides {
        MandarinCompileOverrides {
            voice: self.voice,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            vowel_formant_shift: self.vowel_formant_shift.or(self.formant_shift),
            tone_sandhi: self.tone_sandhi,
            lexical_neutral_tone: self.lexical_neutral_tone,
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            lang: Some("zh".to_string()),
            prosody_context: self.prosody_context,
        }
    }

    pub fn to_korean_overrides(&self) -> KoreanCompileOverrides {
        KoreanCompileOverrides {
            lang: Some("ko".to_string()),
            voice: self.voice,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            vowel_formant_shift: self.vowel_formant_shift,
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            prosody_context: self.prosody_context,
        }
    }

    pub fn to_japanese_overrides(&self) -> JapaneseCompileOverrides {
        JapaneseCompileOverrides {
            voice: self.voice,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            devoicing: self.devoicing,
            vowel_formant_shift: self.vowel_formant_shift.or(self.formant_shift),
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            lang: Some("ja".to_string()),
            prosody_context: self.prosody_context,
        }
    }

    pub fn to_english_overrides(&self) -> EnglishCompileOverrides {
        EnglishCompileOverrides {
            voice: self.voice,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            vowel_formant_shift: self.vowel_formant_shift.or(self.formant_shift),
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            lang: Some("en".to_string()),
            prosody_context: self.prosody_context,
        }
    }

    pub fn to_ipa_overrides(&self) -> IpaCompileOverrides {
        IpaCompileOverrides {
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
            voice: self.voice,
            f0: self.f0,
            vt_scale: self.vt_scale,
            speed: self.speed,
            rd_bias: self.rd_bias,
            seed: self.seed,
            noise_floor_db: self.noise_floor_db,
            tone_range_st: self.tone_range_st,
            declination: self.declination,
            sandhi_mode: self.sandhi_mode,
            formant_shift: self.formant_shift.or(self.vowel_formant_shift),
            prosody_context: self.prosody_context,
        }
    }
}

/// Metadata returned by [`crate::compile_multilingual_utterance`] and [`crate::synthesize`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileMultilingualMeta {
    pub lang: PhoneticsLanguage,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub syllable_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_sandhi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lexical_neutral_tone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devoicing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mora_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_lexical_tone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<IpaInputFormat>,
}

/// Result of [`crate::compile_multilingual_utterance`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileMultilingualResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<MultilingualToken>,
    pub meta: CompileMultilingualMeta,
}

impl From<CompileMandarinResult> for CompileMultilingualResult {
    fn from(r: CompileMandarinResult) -> Self {
        Self {
            plan: r.plan,
            ground_truth: r.ground_truth,
            tokens: r
                .tokens
                .into_iter()
                .map(MultilingualToken::Mandarin)
                .collect(),
            meta: CompileMultilingualMeta {
                lang: PhoneticsLanguage::Zh,
                voice: r.meta.voice,
                f0_ref: r.meta.f0_ref,
                vt_scale: r.meta.vt_scale,
                speed: r.meta.speed,
                syllable_count: r.meta.syllable_count,
                tone_sandhi: Some(r.meta.tone_sandhi),
                lexical_neutral_tone: Some(r.meta.lexical_neutral_tone),
                devoicing: None,
                mora_count: None,
                has_lexical_tone: None,
                format: None,
            },
        }
    }
}

impl From<CompileKoreanResult> for CompileMultilingualResult {
    fn from(r: CompileKoreanResult) -> Self {
        Self {
            plan: r.plan,
            ground_truth: r.ground_truth,
            tokens: r
                .tokens
                .into_iter()
                .map(MultilingualToken::Korean)
                .collect(),
            meta: CompileMultilingualMeta {
                lang: PhoneticsLanguage::Ko,
                voice: r.meta.voice,
                f0_ref: r.meta.f0_ref,
                vt_scale: r.meta.vt_scale,
                speed: r.meta.speed,
                syllable_count: r.meta.syllable_count,
                mora_count: None,
                tone_sandhi: None,
                lexical_neutral_tone: None,
                devoicing: None,
                has_lexical_tone: Some(false),
                format: None,
            },
        }
    }
}

impl From<CompileJapaneseResult> for CompileMultilingualResult {
    fn from(r: CompileJapaneseResult) -> Self {
        Self {
            plan: r.plan,
            ground_truth: r.ground_truth,
            tokens: r
                .tokens
                .into_iter()
                .map(MultilingualToken::Japanese)
                .collect(),
            meta: CompileMultilingualMeta {
                lang: PhoneticsLanguage::Ja,
                voice: r.meta.voice,
                f0_ref: r.meta.f0_ref,
                vt_scale: r.meta.vt_scale,
                speed: r.meta.speed,
                syllable_count: r.meta.syllable_count,
                tone_sandhi: None,
                lexical_neutral_tone: None,
                devoicing: Some(r.meta.devoicing),
                mora_count: Some(r.meta.mora_count),
                has_lexical_tone: None,
                format: None,
            },
        }
    }
}

impl From<CompileEnglishResult> for CompileMultilingualResult {
    fn from(r: CompileEnglishResult) -> Self {
        Self {
            plan: r.plan,
            ground_truth: r.ground_truth,
            tokens: r
                .tokens
                .into_iter()
                .map(MultilingualToken::English)
                .collect(),
            meta: CompileMultilingualMeta {
                lang: PhoneticsLanguage::En,
                voice: r.meta.voice,
                f0_ref: r.meta.f0_ref,
                vt_scale: r.meta.vt_scale,
                speed: r.meta.speed,
                syllable_count: r.meta.syllable_count,
                tone_sandhi: None,
                lexical_neutral_tone: None,
                devoicing: None,
                mora_count: None,
                has_lexical_tone: None,
                format: None,
            },
        }
    }
}

impl From<CompileIpaResult> for CompileMultilingualResult {
    fn from(r: CompileIpaResult) -> Self {
        Self {
            plan: r.plan,
            ground_truth: r.ground_truth,
            tokens: r.tokens.into_iter().map(MultilingualToken::Ipa).collect(),
            meta: CompileMultilingualMeta {
                lang: PhoneticsLanguage::Ipa,
                voice: r.meta.voice,
                f0_ref: r.meta.f0_ref,
                vt_scale: r.meta.vt_scale,
                speed: r.meta.speed,
                syllable_count: r.meta.syllable_count,
                tone_sandhi: None,
                lexical_neutral_tone: None,
                devoicing: None,
                mora_count: None,
                has_lexical_tone: Some(r.meta.has_lexical_tone),
                format: Some(r.meta.format),
            },
        }
    }
}

/// Options for one-call [`crate::synthesize`] / [`crate::speak`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SynthesizeOptions {
    pub lang: Option<String>,
    pub voice: Option<PhoneticsVoice>,
    pub f0: Option<f64>,
    pub f0_scale: Option<f64>,
    pub f0_span: Option<f64>,
    pub rd_bias: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub vot_bias_ms: Option<f64>,
    pub nasal_bias: Option<f64>,
    pub vowel_formant_shift: Option<VowelFormantShift>,
    pub formant_shift: Option<VowelFormantShift>,
    pub tone_sandhi: Option<bool>,
    pub lexical_neutral_tone: Option<bool>,
    pub devoicing: Option<bool>,
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    pub noise_floor_db: Option<f64>,
    pub seed: Option<u32>,
    pub sample_rate: Option<u32>,
    pub oversample: Option<u32>,
    pub principles: Option<PhoneticsPrinciplesPatch>,
    pub max_duration_sec: Option<f64>,
    pub voice_print: Option<VoicePrintSetting>,
    pub voice_slice: Option<VoiceSliceInput>,
    pub is_singing: Option<bool>,
}

impl SynthesizeOptions {
    pub fn to_compile_overrides(&self) -> MultilingualCompileOverrides {
        MultilingualCompileOverrides {
            lang: self.lang.clone(),
            voice: self.voice,
            f0: self.f0,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            vowel_formant_shift: self.vowel_formant_shift,
            formant_shift: self.formant_shift,
            tone_sandhi: self.tone_sandhi,
            lexical_neutral_tone: self.lexical_neutral_tone,
            devoicing: self.devoicing,
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
            tone_range_st: self.tone_range_st,
            declination: self.declination,
            sandhi_mode: self.sandhi_mode,
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            prosody_context: None,
        }
    }

    pub fn to_plan_options(&self) -> SynthesizePlanOptions {
        SynthesizePlanOptions {
            sample_rate: self.sample_rate,
            oversample: self.oversample,
            principles: self.principles.clone(),
            max_duration_sec: Some(self.max_duration_sec.unwrap_or(MAX_SPEECH_DURATION_SEC)),
            voice_print: self.voice_print.clone(),
            voice_slice: self.voice_slice.clone(),
            is_singing: self.is_singing,
        }
    }
}

/// Output of [`crate::synthesize`] / [`crate::speak`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesizeResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<MultilingualToken>,
    pub meta: CompileMultilingualMeta,
}

/// Options for [`crate::synthesize_to_wav`] / [`crate::speak_to_wav`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SynthesizeToWavOptions {
    pub lang: Option<String>,
    pub voice: Option<PhoneticsVoice>,
    pub f0: Option<f64>,
    pub f0_scale: Option<f64>,
    pub f0_span: Option<f64>,
    pub rd_bias: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub vot_bias_ms: Option<f64>,
    pub nasal_bias: Option<f64>,
    pub vowel_formant_shift: Option<VowelFormantShift>,
    pub formant_shift: Option<VowelFormantShift>,
    pub tone_sandhi: Option<bool>,
    pub lexical_neutral_tone: Option<bool>,
    pub devoicing: Option<bool>,
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    pub noise_floor_db: Option<f64>,
    pub seed: Option<u32>,
    pub sample_rate: Option<u32>,
    pub oversample: Option<u32>,
    pub principles: Option<PhoneticsPrinciplesPatch>,
    pub max_duration_sec: Option<f64>,
    pub voice_print: Option<VoicePrintSetting>,
    pub voice_slice: Option<VoiceSliceInput>,
    pub is_singing: Option<bool>,
    pub bit_depth: Option<u16>,
    pub dither: Option<bool>,
    pub text_grid_options: Option<TextGridExportOptions>,
    pub tsv_options: Option<TsvExportOptions>,
}

impl SynthesizeToWavOptions {
    pub fn to_synthesize_options(&self) -> SynthesizeOptions {
        SynthesizeOptions {
            lang: self.lang.clone(),
            voice: self.voice,
            f0: self.f0,
            f0_scale: self.f0_scale,
            f0_span: self.f0_span,
            rd_bias: self.rd_bias,
            vt_scale: self.vt_scale,
            speed: self.speed,
            vot_bias_ms: self.vot_bias_ms,
            nasal_bias: self.nasal_bias,
            vowel_formant_shift: self.vowel_formant_shift,
            formant_shift: self.formant_shift,
            tone_sandhi: self.tone_sandhi,
            lexical_neutral_tone: self.lexical_neutral_tone,
            devoicing: self.devoicing,
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
            tone_range_st: self.tone_range_st,
            declination: self.declination,
            sandhi_mode: self.sandhi_mode,
            noise_floor_db: self.noise_floor_db,
            seed: self.seed,
            sample_rate: self.sample_rate,
            oversample: self.oversample,
            principles: self.principles.clone(),
            max_duration_sec: self.max_duration_sec,
            voice_print: self.voice_print.clone(),
            voice_slice: self.voice_slice.clone(),
            is_singing: self.is_singing,
        }
    }

    pub fn to_wav_encode_options(&self, sample_rate: u32) -> WavEncodeOptions {
        WavEncodeOptions {
            sample_rate: Some(sample_rate),
            bit_depth: self.bit_depth,
            dither: self.dither,
        }
    }
}

/// Output of [`crate::synthesize_to_wav`] / [`crate::speak_to_wav`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesizeToWavResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<MultilingualToken>,
    pub meta: CompileMultilingualMeta,
    pub wav: Vec<u8>,
    pub text_grid: String,
    pub tsv: String,
}

/// Options for standalone universal tonal IPA [`crate::synthesize_ipa`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SynthesizeIpaOptions {
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
    pub voice: Option<PhoneticsVoice>,
    pub f0: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub rd_bias: Option<f64>,
    pub seed: Option<u32>,
    pub noise_floor_db: Option<f64>,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    pub formant_shift: Option<VowelFormantShift>,
    pub sample_rate: Option<u32>,
    pub oversample: Option<u32>,
    pub principles: Option<PhoneticsPrinciplesPatch>,
    pub max_duration_sec: Option<f64>,
    pub voice_print: Option<VoicePrintSetting>,
    pub voice_slice: Option<VoiceSliceInput>,
    pub is_singing: Option<bool>,
}

impl SynthesizeIpaOptions {
    pub fn to_ipa_overrides(&self) -> IpaCompileOverrides {
        IpaCompileOverrides {
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
            voice: self.voice,
            f0: self.f0,
            vt_scale: self.vt_scale,
            speed: self.speed,
            rd_bias: self.rd_bias,
            seed: self.seed,
            noise_floor_db: self.noise_floor_db,
            tone_range_st: self.tone_range_st,
            declination: self.declination,
            sandhi_mode: self.sandhi_mode,
            formant_shift: self.formant_shift,
            prosody_context: None,
        }
    }

    pub fn to_plan_options(&self) -> SynthesizePlanOptions {
        SynthesizePlanOptions {
            sample_rate: self.sample_rate,
            oversample: self.oversample,
            principles: self.principles.clone(),
            max_duration_sec: Some(self.max_duration_sec.unwrap_or(MAX_SPEECH_DURATION_SEC)),
            voice_print: self.voice_print.clone(),
            voice_slice: self.voice_slice.clone(),
            is_singing: self.is_singing,
        }
    }
}

/// Output of [`crate::synthesize_ipa`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesizeIpaResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedIpaToken>,
    pub meta: CompileIpaMeta,
}

/// Options for standalone universal tonal IPA [`crate::synthesize_ipa_to_wav`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SynthesizeIpaToWavOptions {
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
    pub voice: Option<PhoneticsVoice>,
    pub f0: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub rd_bias: Option<f64>,
    pub seed: Option<u32>,
    pub noise_floor_db: Option<f64>,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    pub formant_shift: Option<VowelFormantShift>,
    pub sample_rate: Option<u32>,
    pub oversample: Option<u32>,
    pub principles: Option<PhoneticsPrinciplesPatch>,
    pub max_duration_sec: Option<f64>,
    pub voice_print: Option<VoicePrintSetting>,
    pub voice_slice: Option<VoiceSliceInput>,
    pub is_singing: Option<bool>,
    pub bit_depth: Option<u16>,
    pub dither: Option<bool>,
    pub text_grid_options: Option<TextGridExportOptions>,
    pub tsv_options: Option<TsvExportOptions>,
}

impl SynthesizeIpaToWavOptions {
    pub fn to_synthesize_ipa_options(&self) -> SynthesizeIpaOptions {
        SynthesizeIpaOptions {
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
            voice: self.voice,
            f0: self.f0,
            vt_scale: self.vt_scale,
            speed: self.speed,
            rd_bias: self.rd_bias,
            seed: self.seed,
            noise_floor_db: self.noise_floor_db,
            tone_range_st: self.tone_range_st,
            declination: self.declination,
            sandhi_mode: self.sandhi_mode,
            formant_shift: self.formant_shift,
            sample_rate: self.sample_rate,
            oversample: self.oversample,
            principles: self.principles.clone(),
            max_duration_sec: self.max_duration_sec,
            voice_print: self.voice_print.clone(),
            voice_slice: self.voice_slice.clone(),
            is_singing: self.is_singing,
        }
    }

    pub fn to_wav_encode_options(&self, sample_rate: u32) -> WavEncodeOptions {
        WavEncodeOptions {
            sample_rate: Some(sample_rate),
            bit_depth: self.bit_depth,
            dither: self.dither,
        }
    }
}

/// Output of [`crate::synthesize_ipa_to_wav`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesizeIpaToWavResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedIpaToken>,
    pub meta: CompileIpaMeta,
    pub wav: Vec<u8>,
    pub text_grid: String,
    pub tsv: String,
}
