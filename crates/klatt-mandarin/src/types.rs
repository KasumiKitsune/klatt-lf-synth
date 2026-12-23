use klatt_types::{
    GroundTruth, PhoneticsVoice, SpanProsodyContext, SynthesisPlan, VowelFormantShift,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub type FormantTuple = [f64; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsonantMannerType {
    StopUnasp,
    StopAsp,
    AffricateUnasp,
    AffricateAsp,
    Fricative,
    GlottalFric,
    Nasal,
    Lateral,
    Approximant,
    Glide,
    GlottalStop,
}

impl ConsonantMannerType {
    pub const fn as_str(self) -> &'static str {
        match self {
            ConsonantMannerType::StopUnasp => "stop_unasp",
            ConsonantMannerType::StopAsp => "stop_asp",
            ConsonantMannerType::AffricateUnasp => "affricate_unasp",
            ConsonantMannerType::AffricateAsp => "affricate_asp",
            ConsonantMannerType::Fricative => "fricative",
            ConsonantMannerType::GlottalFric => "glottal_fric",
            ConsonantMannerType::Nasal => "nasal",
            ConsonantMannerType::Lateral => "lateral",
            ConsonantMannerType::Approximant => "approximant",
            ConsonantMannerType::Glide => "glide",
            ConsonantMannerType::GlottalStop => "glottal_stop",
        }
    }

    pub const fn is_voiceless_onset(self) -> bool {
        matches!(
            self,
            ConsonantMannerType::StopUnasp
                | ConsonantMannerType::StopAsp
                | ConsonantMannerType::AffricateUnasp
                | ConsonantMannerType::AffricateAsp
                | ConsonantMannerType::Fricative
                | ConsonantMannerType::GlottalFric
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsonantSpec {
    #[serde(rename = "type")]
    pub manner: ConsonantMannerType,
    pub label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_label: Option<&'static str>,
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
    pub hold_av: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah_release: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_nas: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nas_zero_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_lat: Option<f64>,
    pub locus: Option<[f64; 4]>,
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
    pub locus_weight: f64,
    pub trans_sec: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinyinTokenKind {
    Syllable,
    Pause,
}

impl PinyinTokenKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            PinyinTokenKind::Syllable => "syllable",
            PinyinTokenKind::Pause => "pause",
        }
    }

    pub const fn is_syllable(self) -> bool {
        matches!(self, PinyinTokenKind::Syllable)
    }

    pub const fn is_pause(self) -> bool {
        matches!(self, PinyinTokenKind::Pause)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPinyinToken {
    pub kind: PinyinTokenKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hanzi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinyin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marked: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    #[serde(rename = "final", skip_serializing_if = "Option::is_none")]
    pub final_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface_tone: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_phrase_initial: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_phrase_final: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase_len: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase_pos: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downstep_level: Option<i32>,
    #[serde(default, skip_serializing)]
    pub overridden: bool,
    #[serde(default, skip_serializing)]
    pub word_final: bool,
    #[serde(default, skip_serializing)]
    pub hanzi_simplified: Option<String>,
}

impl ParsedPinyinToken {
    pub fn new_pause(punct: impl Into<String>, duration_sec: f64) -> Self {
        Self {
            kind: PinyinTokenKind::Pause,
            raw: None,
            hanzi: None,
            pinyin: None,
            marked: None,
            initial: None,
            final_str: None,
            tone: None,
            surface_tone: None,
            foot_role: None,
            text: Some(punct.into()),
            duration_sec: Some(duration_sec),
            is_phrase_initial: None,
            is_phrase_final: None,
            phrase_len: None,
            phrase_pos: None,
            downstep_level: None,
            overridden: false,
            word_final: false,
            hanzi_simplified: None,
        }
    }

    pub fn set_hanzi(&mut self, hanzi: impl Into<String>) {
        let raw = hanzi.into();
        let simp = crate::builtin_hanzi::trad_to_simp_str(&raw);
        self.hanzi = Some(raw);
        self.hanzi_simplified = Some(simp);
    }

    pub fn simplified_hanzi(&self) -> Cow<'_, str> {
        if let Some(simp) = self.hanzi_simplified.as_deref() {
            Cow::Borrowed(simp)
        } else if let Some(raw) = self.hanzi.as_deref() {
            if raw.is_empty() {
                Cow::Borrowed("")
            } else {
                Cow::Owned(crate::builtin_hanzi::trad_to_simp_str(raw))
            }
        } else {
            Cow::Borrowed("")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinNumberSyllable {
    pub char_str: String,
    pub pinyin_num: String,
    pub pinyin_marked: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalSegmentSpec {
    pub v: &'static str,
    pub w: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_sec: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecomposedFinal {
    pub segments: Vec<FinalSegmentSpec>,
    pub coda: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToneContourSample {
    pub st: f64,
    pub rd_mod: f64,
    pub creak: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinCompileOverrides {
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
    pub tone_sandhi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lexical_neutral_tone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_floor_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileMandarinMeta {
    pub lang: String,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub tone_sandhi: bool,
    pub lexical_neutral_tone: bool,
    pub syllable_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileMandarinResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedPinyinToken>,
    pub meta: CompileMandarinMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinPresetItem {
    pub id: &'static str,
    pub text: &'static str,
    pub pinyin: &'static str,
    pub title: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinPresetGroup {
    pub group: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'static str>,
    pub items: &'static [MandarinPresetItem],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinProsodicSyntaxInfo {
    pub syl_idx_in_phrase: usize,
    pub phrase_syl_count: usize,
    pub sense_boundary_strength: u8,
    pub is_verb_bridge_before_boundary: bool,
    pub is_light_bridge_func: bool,
    pub is_final_modal_particle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolyphoneCandidateOption {
    pub num: String,
    pub marked: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UtteranceItemKind {
    Hanzi,
    Pause,
    Pinyin,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UtteranceResolvedItem {
    pub index: isize,
    pub kind: UtteranceItemKind,
    #[serde(rename = "char")]
    pub char_str: String,
    pub pinyin_num: String,
    pub pinyin_marked: String,
    pub default_num: String,
    pub candidates: Vec<PolyphoneCandidateOption>,
    pub is_polyphone: bool,
    pub overridden: bool,
    #[serde(default)]
    pub word_final: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UtteranceResolution {
    pub raw: String,
    pub has_hanzi: bool,
    pub display_text: String,
    pub pinyin: String,
    pub marked_pinyin: String,
    pub hanzi_count: usize,
    pub polyphone_count: usize,
    pub items: Vec<UtteranceResolvedItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveUtteranceOptions {
    pub lexical_neutral_tone: bool,
}

impl Default for ResolveUtteranceOptions {
    fn default() -> Self {
        Self {
            lexical_neutral_tone: true,
        }
    }
}
