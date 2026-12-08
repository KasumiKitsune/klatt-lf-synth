//! Public and internal data structures for the Japanese phonetics frontend.

use klatt_types::{
    GroundTruth, PhoneticsVoice, SpanProsodyContext, SynthesisPlan, VowelFormantShift,
};
use serde::{Deserialize, Serialize};
use std::fmt;

pub type FormantQuad = [f64; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JapanesePitchLabel {
    #[serde(rename = "L")]
    L,
    #[serde(rename = "H")]
    H,
    #[serde(rename = "H*")]
    HStar,
}

impl JapanesePitchLabel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::L => "L",
            Self::H => "H",
            Self::HStar => "H*",
        }
    }

    pub const fn is_high(self) -> bool {
        matches!(self, Self::H | Self::HStar)
    }

    pub const fn is_star(self) -> bool {
        matches!(self, Self::HStar)
    }
}

impl fmt::Display for JapanesePitchLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for JapanesePitchLabel {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for JapanesePitchLabel {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum JapaneseUnitType {
    #[default]
    #[serde(rename = "cv")]
    Cv,
    #[serde(rename = "N")]
    N,
}

impl JapaneseUnitType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cv => "cv",
            Self::N => "N",
        }
    }
}

impl fmt::Display for JapaneseUnitType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for JapaneseUnitType {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for JapaneseUnitType {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseSyllableToken {
    pub unit_type: JapaneseUnitType,
    pub cons: String,
    pub vowel: String,
    pub kana: String,
    pub romaji: String,
    pub geminate: bool,
    pub long: bool,
    #[serde(default)]
    pub glottal_cut: bool,
    pub mora_count: usize,
    pub word_moras: usize,
    pub word_accent: usize,
    pub mora_pitches: Vec<JapanesePitchLabel>,
    pub accented_mora_offset: i32,
    pub is_ap_initial: bool,
    pub is_ap_final: bool,
    #[serde(default)]
    pub is_phrase_initial: bool,
    #[serde(default)]
    pub is_phrase_final: bool,
    #[serde(default)]
    pub phrase_pos: f64,
    #[serde(default)]
    pub phrase_moras: usize,
    #[serde(default)]
    pub downstep_level: f64,
    #[serde(default)]
    pub devoiced: bool,
    #[serde(default)]
    pub is_question_final: bool,
    #[serde(default)]
    pub is_wh_question: bool,
    #[serde(default)]
    pub is_continuation_final: bool,
    #[serde(default)]
    pub is_major_phrase_final: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct JapanesePauseToken {
    pub duration_sec: f64,
    pub is_major: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ParsedJapaneseToken {
    #[serde(rename = "syllable")]
    Syllable(JapaneseSyllableToken),
    #[serde(rename = "pause")]
    Pause(JapanesePauseToken),
}

impl ParsedJapaneseToken {
    pub const fn is_syllable(&self) -> bool {
        matches!(self, Self::Syllable(_))
    }

    pub const fn is_pause(&self) -> bool {
        matches!(self, Self::Pause(_))
    }

    pub const fn as_syllable(&self) -> Option<&JapaneseSyllableToken> {
        match self {
            Self::Syllable(s) => Some(s),
            Self::Pause(_) => None,
        }
    }

    pub fn as_syllable_mut(&mut self) -> Option<&mut JapaneseSyllableToken> {
        match self {
            Self::Syllable(s) => Some(s),
            Self::Pause(_) => None,
        }
    }

    pub const fn as_pause(&self) -> Option<&JapanesePauseToken> {
        match self {
            Self::Pause(p) => Some(p),
            Self::Syllable(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoraicNasalAllophone {
    pub phone_label: &'static str,
    pub vowel_key: &'static str,
    pub w_nas: f64,
    pub nas_zero_female: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JapaneseConsonantType {
    StopVoiceless,
    StopVoiced,
    AffricateVoiceless,
    AffricateVoiced,
    FricativeSib,
    FricativePalatal,
    FricativeBilabial,
    FricativeVoiced,
    FricativeGlottal,
    Nasal,
    Tap,
    Glide,
    Zero,
}

impl JapaneseConsonantType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StopVoiceless => "stop_voiceless",
            Self::StopVoiced => "stop_voiced",
            Self::AffricateVoiceless => "affricate_voiceless",
            Self::AffricateVoiced => "affricate_voiced",
            Self::FricativeSib => "fricative_sib",
            Self::FricativePalatal => "fricative_palatal",
            Self::FricativeBilabial => "fricative_bilabial",
            Self::FricativeVoiced => "fricative_voiced",
            Self::FricativeGlottal => "fricative_glottal",
            Self::Nasal => "nasal",
            Self::Tap => "tap",
            Self::Glide => "glide",
            Self::Zero => "zero",
        }
    }
}

impl PartialEq<&str> for JapaneseConsonantType {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for JapaneseConsonantType {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseConsonantSpec {
    #[serde(rename = "type")]
    pub kind: JapaneseConsonantType,
    pub phone_label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closure_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vot_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fric_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asp_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voiced_stop: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_bar_av: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_mod: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_av: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_nas: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nas_zero_hz: Option<f64>,
    pub locus: Option<FormantQuad>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bp: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peaks: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_shelf_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ear_dip_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp_stages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lp_stages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub soft_lp_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pop_bp: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pop_amp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_peak_mul: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_amp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fric_amp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fric_tail_amp: Option<f64>,
    pub onset_rd: f64,
    pub locus_weight: f64,
    pub trans_sec: f64,
    pub palatal_glide: bool,
    pub medial_lenition: bool,
}

impl JapaneseConsonantSpec {
    pub const fn cons_type(&self) -> JapaneseConsonantType {
        self.kind
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseCompileOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<PhoneticsVoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f0_scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f0_span: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rd_bias: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vt_scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vot_bias_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nasal_bias: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devoicing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vowel_formant_shift: Option<VowelFormantShift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_floor_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileJapaneseMeta {
    pub lang: String,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub devoicing: bool,
    pub syllable_count: usize,
    pub mora_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileJapaneseResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedJapaneseToken>,
    pub meta: CompileJapaneseMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JapanesePresetItem {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub kana: &'static str,
    pub romaji: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JapanesePresetGroup {
    pub group: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'static str>,
    pub items: &'static [JapanesePresetItem],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseLexiconEntry {
    pub kana: String,
    pub accent: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JapaneseLexiconResult {
    Kana(String),
    Entry(JapaneseLexiconEntry),
}

impl From<&str> for JapaneseLexiconResult {
    fn from(s: &str) -> Self {
        Self::Kana(s.to_string())
    }
}

impl From<String> for JapaneseLexiconResult {
    fn from(s: String) -> Self {
        Self::Kana(s)
    }
}

impl From<(&str, i32)> for JapaneseLexiconResult {
    fn from((kana, accent): (&str, i32)) -> Self {
        Self::Entry(JapaneseLexiconEntry {
            kana: kana.to_string(),
            accent: Some(accent),
        })
    }
}

impl From<(String, i32)> for JapaneseLexiconResult {
    fn from((kana, accent): (String, i32)) -> Self {
        Self::Entry(JapaneseLexiconEntry {
            kana,
            accent: Some(accent),
        })
    }
}

impl From<JapaneseLexiconEntry> for JapaneseLexiconResult {
    fn from(entry: JapaneseLexiconEntry) -> Self {
        Self::Entry(entry)
    }
}
