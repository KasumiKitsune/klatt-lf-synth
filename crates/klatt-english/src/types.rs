use klatt_types::{
    GroundTruth, PhoneticsVoice, SpanProsodyContext, SynthesisPlan, VowelFormantShift,
};
use serde::{Deserialize, Serialize};

pub type FormantQuad = [f64; 4];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishCompileOverrides {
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
    pub vowel_formant_shift: Option<VowelFormantShift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_floor_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishStructuredInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipa: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arpabet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phonetic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinyin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnglishG2PResult {
    Text(String),
    Tokens(Vec<String>),
}

impl From<&str> for EnglishG2PResult {
    fn from(s: &str) -> Self {
        Self::Text(s.to_string())
    }
}

impl From<String> for EnglishG2PResult {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<Vec<String>> for EnglishG2PResult {
    fn from(v: Vec<String>) -> Self {
        Self::Tokens(v)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedEnglishToken {
    /// `"syllable"` or `"pause"`
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub word: String,
    #[serde(default)]
    pub syllable_index: usize,
    #[serde(default)]
    pub word_syl_count: usize,
    #[serde(default)]
    pub word_initial: bool,
    #[serde(default)]
    pub word_final: bool,
    #[serde(default)]
    pub stress: u8,
    #[serde(default)]
    pub onset: Vec<String>,
    #[serde(default)]
    pub onset_force_asp: Vec<bool>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nucleus: String,
    #[serde(default)]
    pub coda: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ipa: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arpabet: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub syllable_text: String,
    #[serde(default)]
    pub in_question_phrase: bool,
    #[serde(default)]
    pub is_wh_question: bool,
    #[serde(default)]
    pub is_phrase_initial: bool,
    #[serde(default)]
    pub is_phrase_final: bool,
    #[serde(default)]
    pub phrase_len: usize,
    #[serde(default)]
    pub phrase_pos: f64,
    #[serde(default)]
    pub is_nuclear: bool,
    #[serde(default)]
    pub is_post_nuclear: bool,
    #[serde(default)]
    pub is_final_phrase: bool,
    #[serde(default)]
    pub accent_rank: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,

    // Prosodic annotation cache populated by `annotate_english_prosody`
    #[serde(skip)]
    pub has_prosody_meta: bool,
    #[serde(skip)]
    pub is_major_boundary: bool,
    #[serde(skip)]
    pub clause_is_yes_no: bool,
    #[serde(skip)]
    pub clause_is_wh: bool,
    #[serde(skip)]
    pub has_post_nuclear_tail: bool,
    #[serde(skip)]
    pub post_nuclear_count: usize,
    #[serde(skip)]
    pub post_nuclear_idx: usize,
    #[serde(skip)]
    pub anacrusis_count: usize,
    #[serde(skip)]
    pub anacrusis_idx: usize,
    #[serde(skip)]
    pub valley_count: usize,
    #[serde(skip)]
    pub valley_idx: usize,
    #[serde(skip)]
    pub phrase_word_count: usize,
    #[serde(skip)]
    pub syl_idx_in_phrase: usize,
    #[serde(skip)]
    pub phrase_syl_count: usize,
    #[serde(skip)]
    pub is_medial_weak_prep: bool,
    #[serde(skip)]
    pub is_medial_func_word: bool,
    #[serde(skip)]
    pub span_declination_offset_st: f64,
    #[serde(skip)]
    pub suppress_final_boundary: bool,
    #[serde(skip)]
    pub is_span_non_initial: bool,
    #[serde(skip)]
    pub is_alt_choice_rise: bool,
}

impl ParsedEnglishToken {
    #[inline]
    pub fn is_syllable(&self) -> bool {
        self.kind == "syllable"
    }

    #[inline]
    pub fn is_pause(&self) -> bool {
        self.kind == "pause"
    }

    pub fn new_pause(duration_sec: f64) -> Self {
        Self {
            kind: "pause".to_string(),
            duration_sec: Some(duration_sec),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileEnglishMeta {
    pub lang: String,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub syllable_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileEnglishResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedEnglishToken>,
    pub meta: CompileEnglishMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishVowelSegmentWeight {
    pub k: &'static str,
    pub w: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishVowelDef {
    pub ipa: &'static str,
    pub base_sec: f64,
    pub tense: bool,
    pub reduced: bool,
    pub rhotic: bool,
    pub diphthong: bool,
    pub segs: &'static [EnglishVowelSegmentWeight],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnglishConsonantKind {
    StopAsp,
    StopUnasp,
    StopVoiced,
    AffricateVoiceless,
    AffricateVoiced,
    Fricative,
    GlottalFric,
    Nasal,
    LateralClear,
    LateralDark,
    ApproximantR,
    Glide,
    Tap,
}

impl EnglishConsonantKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StopAsp => "stop_asp",
            Self::StopUnasp => "stop_unasp",
            Self::StopVoiced => "stop_voiced",
            Self::AffricateVoiceless => "affricate_voiceless",
            Self::AffricateVoiced => "affricate_voiced",
            Self::Fricative => "fricative",
            Self::GlottalFric => "glottal_fric",
            Self::Nasal => "nasal",
            Self::LateralClear => "lateral_clear",
            Self::LateralDark => "lateral_dark",
            Self::ApproximantR => "approximant_r",
            Self::Glide => "glide",
            Self::Tap => "tap",
        }
    }

    #[inline]
    pub const fn is_affricate(self) -> bool {
        matches!(self, Self::AffricateVoiceless | Self::AffricateVoiced)
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishConsonantSpec {
    pub kind: EnglishConsonantKind,
    pub ipa: &'static str,
    pub voiced: bool,
    pub obstruent: bool,
    pub sonorant: bool,
    pub sibilant: bool,
    pub velar: bool,
    pub velar_nasal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closure_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fric_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asp_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vot_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_av: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah_release: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_nas: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nas_zero_f: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nas_zero_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_lat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locus_f: Option<FormantQuad>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locus_m: Option<FormantQuad>,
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
    pub step_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_mod: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_amp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fric_amp: Option<f64>,
    pub onset_rd: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locus_weight: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trans_sec: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishPitchSample {
    pub st: f64,
    pub rd_mod: f64,
    pub creak: f64,
    pub tilt_db: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishSubglottalSample {
    pub gain_mul: f64,
    pub dur_mul: f64,
    pub tilt_delta_db: f64,
    pub rd_delta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishPresetItem {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipa: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishPresetGroup {
    pub group: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'static str>,
    pub items: &'static [EnglishPresetItem],
}
