use klatt_types::{
    GroundTruth, PhoneticsVoice, SpanProsodyContext, SynthesisPlan, VowelFormantShift,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

pub type IpaFormantQuad = [f64; 4];
pub type IpaGroundTruth = GroundTruth;

pub const DEFAULT_IPA_MODIFIERS: IpaSegmentModifiers = IpaSegmentModifiers {
    aspirated: false,
    breathy: false,
    creaky: false,
    voiceless: false,
    nasalized: false,
    labialized: false,
    palatalized: false,
    velarized: false,
    pharyngealized: false,
    rhotic: false,
    unreleased: false,
    syllabic: false,
    non_syllabic: false,
    centralized: false,
    dental: false,
    advanced: false,
    retracted: false,
    length_mul: 1.0,
    ejective: false,
    nasal_release: false,
    lateral_release: false,
    raised: false,
    lowered: false,
    more_rounded: false,
    less_rounded: false,
    mid_centralized: false,
    atr: false,
    rtr: false,
    apical: false,
    laminal: false,
    linguolabial: false,
    voiced_override: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaInputFormat {
    #[default]
    Auto,
    Ipa,
    Xsampa,
}

impl IpaInputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaInputFormat::Auto => "auto",
            IpaInputFormat::Ipa => "ipa",
            IpaInputFormat::Xsampa => "xsampa",
        }
    }
}

impl fmt::Display for IpaInputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IpaInputFormat {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(IpaInputFormat::Auto),
            "ipa" => Ok(IpaInputFormat::Ipa),
            "xsampa" | "x-sampa" => Ok(IpaInputFormat::Xsampa),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToneDiacriticMode {
    #[default]
    Ipa,
    Pinyin,
}

impl ToneDiacriticMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ToneDiacriticMode::Ipa => "ipa",
            ToneDiacriticMode::Pinyin => "pinyin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToneNumberMode {
    #[default]
    Chao,
    Mandarin,
}

impl ToneNumberMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ToneNumberMode::Chao => "chao",
            ToneNumberMode::Mandarin => "mandarin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ConcaveCircumflexMode {
    #[default]
    #[serde(rename = "sinological")]
    Sinological,
    #[serde(rename = "strict-ipa", alias = "strict_ipa")]
    StrictIpa,
}

impl ConcaveCircumflexMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ConcaveCircumflexMode::Sinological => "sinological",
            ConcaveCircumflexMode::StrictIpa => "strict-ipa",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaSandhiMode {
    #[default]
    None,
    Auto,
}

impl IpaSandhiMode {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaSandhiMode::None => "none",
            IpaSandhiMode::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaSegmentCategory {
    Vowel,
    Glide,
    Liquid,
    Nasal,
    Fricative,
    Affricate,
    Stop,
    Trill,
    Tap,
}

impl IpaSegmentCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaSegmentCategory::Vowel => "vowel",
            IpaSegmentCategory::Glide => "glide",
            IpaSegmentCategory::Liquid => "liquid",
            IpaSegmentCategory::Nasal => "nasal",
            IpaSegmentCategory::Fricative => "fricative",
            IpaSegmentCategory::Affricate => "affricate",
            IpaSegmentCategory::Stop => "stop",
            IpaSegmentCategory::Trill => "trill",
            IpaSegmentCategory::Tap => "tap",
        }
    }
}

impl fmt::Display for IpaSegmentCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaPhonationMode {
    Modal,
    Aspirated,
    Voiced,
    Breathy,
    Creaky,
    Voiceless,
}

impl IpaPhonationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaPhonationMode::Modal => "modal",
            IpaPhonationMode::Aspirated => "aspirated",
            IpaPhonationMode::Voiced => "voiced",
            IpaPhonationMode::Breathy => "breathy",
            IpaPhonationMode::Creaky => "creaky",
            IpaPhonationMode::Voiceless => "voiceless",
        }
    }
}

impl fmt::Display for IpaPhonationMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaToneKind {
    Level,
    Contour,
    Checked,
    Neutral,
    Accent,
    #[default]
    Unmarked,
}

impl IpaToneKind {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaToneKind::Level => "level",
            IpaToneKind::Contour => "contour",
            IpaToneKind::Checked => "checked",
            IpaToneKind::Neutral => "neutral",
            IpaToneKind::Accent => "accent",
            IpaToneKind::Unmarked => "unmarked",
        }
    }
}

impl fmt::Display for IpaToneKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaBoundaryKind {
    Minor,
    Major,
    Question,
    Exclamation,
}

impl IpaBoundaryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            IpaBoundaryKind::Minor => "minor",
            IpaBoundaryKind::Major => "major",
            IpaBoundaryKind::Question => "question",
            IpaBoundaryKind::Exclamation => "exclamation",
        }
    }
}

impl fmt::Display for IpaBoundaryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedToneSpec {
    pub kind: IpaToneKind,
    pub targets: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandhi_targets: Option<Vec<f64>>,
    pub is_checked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downstep_after: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstep_before: Option<bool>,
}

impl NormalizedToneSpec {
    #[inline]
    pub fn surface_targets(&self) -> &[f64] {
        self.sandhi_targets.as_deref().unwrap_or(&self.targets)
    }

    #[inline]
    pub fn has_downstep_after(&self) -> bool {
        self.downstep_after.unwrap_or(false)
    }

    #[inline]
    pub fn has_upstep_before(&self) -> bool {
        self.upstep_before.unwrap_or(false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaSegmentModifiers {
    pub aspirated: bool,
    pub breathy: bool,
    pub creaky: bool,
    pub voiceless: bool,
    pub nasalized: bool,
    pub labialized: bool,
    pub palatalized: bool,
    pub velarized: bool,
    pub pharyngealized: bool,
    pub rhotic: bool,
    pub unreleased: bool,
    pub syllabic: bool,
    pub non_syllabic: bool,
    pub centralized: bool,
    pub dental: bool,
    pub advanced: bool,
    pub retracted: bool,
    pub length_mul: f64,
    #[serde(default)]
    pub ejective: bool,
    #[serde(default)]
    pub nasal_release: bool,
    #[serde(default)]
    pub lateral_release: bool,
    #[serde(default)]
    pub raised: bool,
    #[serde(default)]
    pub lowered: bool,
    #[serde(default)]
    pub more_rounded: bool,
    #[serde(default)]
    pub less_rounded: bool,
    #[serde(default)]
    pub mid_centralized: bool,
    #[serde(default)]
    pub atr: bool,
    #[serde(default)]
    pub rtr: bool,
    #[serde(default)]
    pub apical: bool,
    #[serde(default)]
    pub laminal: bool,
    #[serde(default)]
    pub linguolabial: bool,
    #[serde(default)]
    pub voiced_override: bool,
}

impl Default for IpaSegmentModifiers {
    fn default() -> Self {
        DEFAULT_IPA_MODIFIERS
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedIpaSegment {
    pub raw: String,
    pub base: String,
    pub category: IpaSegmentCategory,
    pub voiced: bool,
    pub modifiers: IpaSegmentModifiers,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedIpaSyllableToken {
    pub raw: String,
    pub ipa: String,
    pub onset: Vec<ParsedIpaSegment>,
    pub medial: Vec<ParsedIpaSegment>,
    pub nucleus: ParsedIpaSegment,
    pub offglide: Vec<ParsedIpaSegment>,
    pub coda: Vec<ParsedIpaSegment>,
    pub stress: u8,
    pub tone: NormalizedToneSpec,
    pub word_initial: bool,
    pub word_final: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedIpaPauseToken {
    pub raw: String,
    pub boundary: IpaBoundaryKind,
    pub duration_sec: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ParsedIpaToken {
    Syllable(ParsedIpaSyllableToken),
    Pause(ParsedIpaPauseToken),
}

impl ParsedIpaToken {
    #[inline]
    pub fn as_syllable(&self) -> Option<&ParsedIpaSyllableToken> {
        match self {
            ParsedIpaToken::Syllable(s) => Some(s),
            ParsedIpaToken::Pause(_) => None,
        }
    }

    #[inline]
    pub fn as_pause(&self) -> Option<&ParsedIpaPauseToken> {
        match self {
            ParsedIpaToken::Pause(p) => Some(p),
            ParsedIpaToken::Syllable(_) => None,
        }
    }

    #[inline]
    pub fn is_syllable(&self) -> bool {
        matches!(self, ParsedIpaToken::Syllable(_))
    }

    #[inline]
    pub fn is_pause(&self) -> bool {
        matches!(self, ParsedIpaToken::Pause(_))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaParseOptions {
    pub format: Option<IpaInputFormat>,
    pub tone_diacritic_mode: Option<ToneDiacriticMode>,
    pub tone_number_mode: Option<ToneNumberMode>,
    pub concave_circumflex_mode: Option<ConcaveCircumflexMode>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaCompileOverrides {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

impl IpaCompileOverrides {
    #[inline]
    pub fn to_parse_options(&self) -> IpaParseOptions {
        IpaParseOptions {
            format: self.format,
            tone_diacritic_mode: self.tone_diacritic_mode,
            tone_number_mode: self.tone_number_mode,
            concave_circumflex_mode: self.concave_circumflex_mode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaProsodySample {
    pub t: f64,
    pub f0_hz: f64,
    pub semitones: f64,
    pub rd_delta: f64,
    pub tilt_db: f64,
    pub creak: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaSyllableProsodySpan {
    pub syllable_index: usize,
    pub token_index: usize,
    pub t_start: f64,
    pub t_end: f64,
    pub onset_f0_hz: f64,
    pub mean_f0_hz: f64,
    pub end_f0_hz: f64,
    pub amplitude_mul: f64,
    pub samples: Vec<IpaProsodySample>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaProsodyPlan {
    pub spans: Vec<IpaSyllableProsodySpan>,
    pub f0_ref: f64,
    pub flat_samples: Vec<IpaProsodySample>,
}

impl IpaProsodyPlan {
    pub fn sample_at(&self, t: f64) -> IpaProsodySample {
        let flat = &self.flat_samples;
        if flat.is_empty() {
            return IpaProsodySample {
                t,
                f0_hz: self.f0_ref,
                semitones: 0.0,
                rd_delta: 0.0,
                tilt_db: 0.0,
                creak: 0.0,
            };
        }
        let first = flat[0];
        if t <= first.t {
            return IpaProsodySample { t, ..first };
        }
        let last = flat[flat.len() - 1];
        if t >= last.t {
            return IpaProsodySample { t, ..last };
        }

        let mut lo = 0usize;
        let mut hi = flat.len() - 1;
        while lo + 1 < hi {
            let mid = (lo + hi) >> 1;
            if flat[mid].t <= t {
                lo = mid;
            } else {
                hi = mid;
            }
        }

        let a = flat[lo];
        let b = flat[hi];
        let dt = b.t - a.t;
        if dt <= 1e-9 {
            return IpaProsodySample { t, ..b };
        }
        let alpha = ((t - a.t) / dt).clamp(0.0, 1.0);
        let semitones = a.semitones + alpha * (b.semitones - a.semitones);
        let f0_hz = self.f0_ref * 2.0_f64.powf(semitones / 12.0);
        let rd_delta = a.rd_delta + alpha * (b.rd_delta - a.rd_delta);
        let tilt_db = a.tilt_db + alpha * (b.tilt_db - a.tilt_db);
        let creak = a.creak + alpha * (b.creak - a.creak);
        IpaProsodySample {
            t,
            f0_hz,
            semitones,
            rd_delta,
            tilt_db,
            creak,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaProsodyOptions {
    pub f0_ref: f64,
    pub tone_range_st: Option<f64>,
    pub declination: Option<bool>,
    pub sandhi_mode: Option<IpaSandhiMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_context: Option<SpanProsodyContext>,
}

impl Default for IpaProsodyOptions {
    fn default() -> Self {
        Self {
            f0_ref: 225.0,
            tone_range_st: None,
            declination: None,
            sandhi_mode: None,
            prosody_context: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaScheduledItem {
    pub token_index: usize,
    pub token: ParsedIpaToken,
    pub t_start: f64,
    pub t_end: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t_nucleus_start: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaVowelAcousticTarget {
    pub formants: IpaFormantQuad,
    pub bandwidths: IpaFormantQuad,
    pub w_nas: f64,
    pub nas_zero_hz: f64,
    pub rd_delta: f64,
    pub ah_min: f64,
    pub creak_min: f64,
    pub duration_mul: f64,
    #[serde(default)]
    pub breathy_ah: f64,
    #[serde(default)]
    pub nas_zero_direct: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_pole2_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_zero2_hz: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaConsonantAcousticSpec {
    pub base: String,
    pub category: IpaSegmentCategory,
    pub voiced: bool,
    pub phonation: IpaPhonationMode,
    pub closure_sec: f64,
    pub burst_sec: f64,
    pub fric_sec: f64,
    pub vot_sec: f64,
    pub hold_sec: f64,
    pub trans_sec: f64,
    pub locus: IpaFormantQuad,
    pub locus_weight: f64,
    pub voiced_stop: f64,
    pub voice_bar_av: f64,
    pub hold_av: f64,
    pub ah_level: f64,
    pub onset_rd_delta: f64,
    pub f0_perturb_st: f64,
    pub w_nas: f64,
    pub nas_zero_hz: f64,
    pub w_lat: f64,
    pub trill_rate_hz: f64,
    pub burst_amp: f64,
    pub fric_amp: f64,
    pub voice_mod: f64,
    pub use_jet_model: bool,
    pub bp_low: f64,
    pub bp_high: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_hz: Option<f64>,
    pub peak1: f64,
    pub peak2: f64,
    pub bw1: f64,
    pub bw2: f64,
    pub w1: f64,
    pub w2: f64,
    pub jet_mix: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_shelf_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ear_dip_db: Option<f64>,
    pub hp_stages: u32,
    pub lp_stages: u32,
    pub soft_lp_hz: f64,
    pub step_mix: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat_zero_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat_pole_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transient_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bw3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trill_mod_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trill_mod_depth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implosive_crescendo_db: Option<f64>,
    #[serde(default)]
    pub breathy_ah: f64,
    #[serde(default)]
    pub ejective: bool,
    #[serde(default)]
    pub nasal_release: bool,
    #[serde(default)]
    pub lateral_release: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileIpaMeta {
    pub lang: String,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub syllable_count: usize,
    pub has_lexical_tone: bool,
    pub format: IpaInputFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileIpaResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedIpaToken>,
    pub meta: CompileIpaMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaPresetItem {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub ipa: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaPresetGroup {
    pub group: &'static str,
    pub description: &'static str,
    pub items: &'static [IpaPresetItem],
}
