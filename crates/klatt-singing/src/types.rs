//! Public & internal data structures for physical singing voice synthesis (`klatt-singing`).

use std::fmt;
use std::str::FromStr;

use klatt_types::{
    PhoneticsPrinciplesPatch, PhoneticsVoice, SingingGroundTruth, SingingNoteGroundTruth,
    SynthesisCurves, SynthesisOutput, SynthesisPlan, SynthesizePlanOptions, TextGridExportOptions,
    TsvExportOptions, VoicePrintSetting, VoiceSliceInput, WavEncodeOptions,
};
use serde::{Deserialize, Serialize};

pub use klatt_types::{
    SingingGroundTruth as SingingGroundTruthExport,
    SingingNoteGroundTruth as SingingNoteGroundTruthExport,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SingingLanguage {
    #[default]
    Zh,
    Ja,
    En,
    Ko,
    Ipa,
}

impl SingingLanguage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::Ja => "ja",
            Self::En => "en",
            Self::Ko => "ko",
            Self::Ipa => "ipa",
        }
    }

    pub fn parse_alias(raw: &str) -> Option<Self> {
        let s = raw.trim().to_ascii_lowercase();
        match s.as_str() {
            "zh" | "cmn" | "chinese" | "mandarin" => Some(Self::Zh),
            "ja" | "jp" | "jpn" | "japanese" => Some(Self::Ja),
            "en" | "eng" | "english" => Some(Self::En),
            "ko" | "ko-kr" | "kor" | "korean" | "kr" | "한국어" | "韩语" | "朝鲜语" => {
                Some(Self::Ko)
            }
            "ipa" | "xsampa" | "x-sampa" | "phonetic" => Some(Self::Ipa),
            _ if s.starts_with("zh-") => Some(Self::Zh),
            _ if s.starts_with("ja-") => Some(Self::Ja),
            _ if s.starts_with("en-") => Some(Self::En),
            _ if s.starts_with("ko-") => Some(Self::Ko),
            _ => None,
        }
    }
}

impl fmt::Display for SingingLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SingingLanguage {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_alias(s).ok_or_else(|| format!("Unsupported SingingLanguage: \"{s}\""))
    }
}

impl From<SingingLanguage> for String {
    fn from(lang: SingingLanguage) -> Self {
        lang.as_str().to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SingingStyle {
    #[default]
    Pop,
    Ballad,
    Classical,
    Anime,
    Opera,
    #[serde(alias = "breathyBallad", alias = "breathy-ballad", alias = "breathy")]
    BreathyBallad,
    #[serde(
        alias = "rockBelt",
        alias = "rock-belt",
        alias = "rock",
        alias = "belt"
    )]
    RockBelt,
    Choir,
}

impl SingingStyle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pop => "pop",
            Self::Ballad => "ballad",
            Self::Classical => "classical",
            Self::Anime => "anime",
            Self::Opera => "opera",
            Self::BreathyBallad => "breathy_ballad",
            Self::RockBelt => "rock_belt",
            Self::Choir => "choir",
        }
    }
}

impl fmt::Display for SingingStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SingingStyle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pop" => Ok(Self::Pop),
            "ballad" => Ok(Self::Ballad),
            "classical" => Ok(Self::Classical),
            "anime" => Ok(Self::Anime),
            "opera" => Ok(Self::Opera),
            "breathy_ballad" | "breathy-ballad" | "breathyballad" | "breathy" => {
                Ok(Self::BreathyBallad)
            }
            "rock_belt" | "rock-belt" | "rockbelt" | "rock" | "belt" => Ok(Self::RockBelt),
            "choir" => Ok(Self::Choir),
            _ => Err(format!("Unsupported SingingStyle: \"{s}\"")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MandarinSingingToneMode {
    #[default]
    Neutral,
    Ornamental,
}

impl MandarinSingingToneMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Ornamental => "ornamental",
        }
    }
}

impl fmt::Display for MandarinSingingToneMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MandarinSingingToneMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "neutral" => Ok(Self::Neutral),
            "ornamental" => Ok(Self::Ornamental),
            _ => Err(format!("Unsupported MandarinSingingToneMode: \"{s}\"")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VibratoConfig {
    pub enabled: bool,
    /// Vibrato oscillation rate in Hz (typical pop: 5.2–6.0 Hz, classical: 5.6–6.5 Hz).
    pub rate_hz: f64,
    /// Zero-to-peak vibrato extent in cents (typical pop: 26–42 cents, classical: 42–58 cents).
    pub depth_cents: f64,
    /// Delay from note beat onset before vibrato begins to emerge (seconds).
    pub delay_sec: f64,
    /// Raised-cosine fade-in duration after `delay_sec` (seconds).
    pub fade_in_sec: f64,
    /// Raised-cosine fade-out duration before note pitch change or release (seconds).
    pub fade_out_sec: f64,
}

impl Default for VibratoConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            rate_hz: 5.6,
            depth_cents: 30.0,
            delay_sec: 0.23,
            fade_in_sec: 0.17,
            fade_out_sec: 0.09,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VibratoConfigPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_cents: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_out_sec: Option<f64>,
}

impl From<VibratoConfig> for VibratoConfigPatch {
    fn from(c: VibratoConfig) -> Self {
        Self {
            enabled: Some(c.enabled),
            rate_hz: Some(c.rate_hz),
            depth_cents: Some(c.depth_cents),
            delay_sec: Some(c.delay_sec),
            fade_in_sec: Some(c.fade_in_sec),
            fade_out_sec: Some(c.fade_out_sec),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VibratoOverride {
    Enabled(bool),
    Config(VibratoConfigPatch),
}

impl From<bool> for VibratoOverride {
    fn from(v: bool) -> Self {
        Self::Enabled(v)
    }
}

impl From<VibratoConfig> for VibratoOverride {
    fn from(c: VibratoConfig) -> Self {
        Self::Config(c.into())
    }
}

impl From<VibratoConfigPatch> for VibratoOverride {
    fn from(p: VibratoConfigPatch) -> Self {
        Self::Config(p)
    }
}

/// Flexible note pitch input compatible with JSON `null`, MIDI/Hz numbers (`60`, `440.0`, `0`),
/// and scientific / Jianpu / rest strings (`"C4"`, `"F#4"`, `"1'"`, `"R"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(untagged)]
pub enum NotePitchInput {
    #[default]
    None,
    Number(f64),
    Text(String),
}

impl NotePitchInput {
    pub const fn rest() -> Self {
        Self::None
    }

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

impl From<&str> for NotePitchInput {
    fn from(s: &str) -> Self {
        Self::Text(s.to_string())
    }
}

impl From<String> for NotePitchInput {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<f64> for NotePitchInput {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}

impl From<f32> for NotePitchInput {
    fn from(n: f32) -> Self {
        Self::Number(n as f64)
    }
}

impl From<i32> for NotePitchInput {
    fn from(n: i32) -> Self {
        Self::Number(n as f64)
    }
}

impl From<u8> for NotePitchInput {
    fn from(n: u8) -> Self {
        Self::Number(n as f64)
    }
}

impl From<Option<f64>> for NotePitchInput {
    fn from(opt: Option<f64>) -> Self {
        match opt {
            Some(n) => Self::Number(n),
            None => Self::None,
        }
    }
}

impl From<Option<&str>> for NotePitchInput {
    fn from(opt: Option<&str>) -> Self {
        match opt {
            Some(s) => Self::Text(s.to_string()),
            None => Self::None,
        }
    }
}

impl From<Option<String>> for NotePitchInput {
    fn from(opt: Option<String>) -> Self {
        match opt {
            Some(s) => Self::Text(s),
            None => Self::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingNote {
    #[serde(default)]
    pub pitch: NotePitchInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beats: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyric: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legato: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portamento: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breath: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ornament: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sigh: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VibratoOverride>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consonant_velocity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<SingingLanguage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub register: Option<String>,
    /// Per-note breathiness `[0.0, 1.0]` (`0.0` modal/clean, `1.0` whispery/aspirated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breathiness: Option<f64>,
    /// Per-note vocal tension `[-1.0, 1.0]`: **`> 0` = pressed / belted** (lowers glottal `Rd`,
    /// brighter spectral tilt), **`< 0` = relaxed / soft / breathier** (raises `Rd`).
    ///
    /// Note: sign is intentionally **opposite** to `rd_bias` (`rd_bias < 0` is pressed,
    /// `rd_bias > 0` is relaxed/breathy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<f64>,
    /// Per-note musical vocal fry / rock growl grit `[0.0, 1.0]` (`0.15..0.35` musical edge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growl: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ornaments: Option<Vec<PitchOrnament>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_bend_cents: Option<f64>,
}

impl SingingNote {
    pub fn new(pitch: impl Into<NotePitchInput>, beats: f64, lyric: impl Into<String>) -> Self {
        Self {
            pitch: pitch.into(),
            beats: Some(beats),
            lyric: Some(lyric.into()),
            ..Self::default()
        }
    }

    pub fn rest(beats: f64) -> Self {
        Self {
            pitch: NotePitchInput::None,
            beats: Some(beats),
            lyric: Some("R".to_string()),
            ..Self::default()
        }
    }

    pub fn breath(beats: f64) -> Self {
        Self {
            pitch: NotePitchInput::None,
            beats: Some(beats),
            lyric: Some("br".to_string()),
            breath: Some(true),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocalScore {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    /// `'zh' | 'ja' | 'en' | 'ipa' | 'auto'` (defaults to `'auto'` script/lexicon detection).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<PhoneticsVoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<SingingStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_mode: Option<MandarinSingingToneMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f1_tracking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_dynamics: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transpose_semitones: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VibratoOverride>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vt_scale: Option<f64>,
    /// Global Fant LF glottal shape bias (`Rd` offset): **`< 0` = pressed / belted** (sharper
    /// glottal closure), **`> 0` = breathy / relaxed / soft**. Recommended safe range:
    /// `[-0.03, +0.05]`. Opposite sign from `tension` (`tension > 0` is pressed/belted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rd_bias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_floor_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_silence_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail_silence_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_sig: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo_map: Option<Vec<TempoEvent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub humanize: Option<HumanizeConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation: Option<VocalAutomation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_override: Option<ExternalPitchCurve>,
    pub notes: Vec<SingingNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SingingScoreInput {
    Dsl(String),
    Score(VocalScore),
}

impl From<&str> for SingingScoreInput {
    fn from(s: &str) -> Self {
        Self::Dsl(s.to_string())
    }
}

impl From<String> for SingingScoreInput {
    fn from(s: String) -> Self {
        Self::Dsl(s)
    }
}

impl From<VocalScore> for SingingScoreInput {
    fn from(score: VocalScore) -> Self {
        Self::Score(score)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileSingingMeta {
    pub lang: SingingLanguage,
    pub voice: PhoneticsVoice,
    pub style: SingingStyle,
    pub bpm: f64,
    pub f0_ref: f64,
    pub f1_tracking: bool,
    pub note_count: usize,
    pub pitched_note_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_mode: Option<MandarinSingingToneMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileSingingResult {
    pub plan: SynthesisPlan,
    pub ground_truth: SingingGroundTruth,
    pub score: VocalScore,
    pub meta: CompileSingingMeta,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingOptions {
    // DSP synthesis options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oversample: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub principles: Option<PhoneticsPrinciplesPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_print: Option<VoicePrintSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_slice: Option<VoiceSliceInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_singing: Option<bool>,
    // Score compile overrides
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<PhoneticsVoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<SingingStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f1_tracking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_dynamics: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transpose_semitones: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_mode: Option<MandarinSingingToneMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VibratoOverride>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vt_scale: Option<f64>,
    /// Global Fant LF glottal shape bias (`Rd` offset): **`< 0` = pressed / belted** (sharper
    /// glottal closure), **`> 0` = breathy / relaxed / soft**. Recommended safe range:
    /// `[-0.03, +0.05]`. Opposite sign from `tension` (`tension > 0` is pressed/belted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rd_bias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_floor_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_noise_floor: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_silence_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail_silence_sec: Option<f64>,
}

impl SingOptions {
    /// Apply `noise_floor_db` / `clear_noise_floor` override onto a `VocalScore`'s `noise_floor_db`.
    #[inline]
    pub fn apply_noise_floor_override(&self, target: &mut Option<f64>) {
        if self.clear_noise_floor == Some(true) {
            *target = None;
        } else if self.noise_floor_db.is_some() {
            *target = self.noise_floor_db;
        }
    }

    pub fn to_synthesize_plan_options(&self, default_max_dur_sec: f64) -> SynthesizePlanOptions {
        SynthesizePlanOptions {
            sample_rate: Some(self.sample_rate.unwrap_or(24000)),
            oversample: self.oversample,
            principles: self.principles.clone(),
            max_duration_sec: Some(self.max_duration_sec.unwrap_or(default_max_dur_sec)),
            voice_print: self.voice_print.clone(),
            voice_slice: self.voice_slice.clone(),
            is_singing: Some(self.is_singing.unwrap_or(true)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: SingingGroundTruth,
    pub score: VocalScore,
    pub meta: CompileSingingMeta,
}

impl SingResult {
    pub fn from_parts(compiled: CompileSingingResult, rendered: SynthesisOutput) -> Self {
        Self {
            pcm: rendered.pcm,
            sample_rate: rendered.sample_rate,
            duration: rendered.duration,
            curves: rendered.curves,
            plan: compiled.plan,
            ground_truth: compiled.ground_truth,
            score: compiled.score,
            meta: compiled.meta,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingToWavOptions {
    #[serde(flatten)]
    pub sing: SingOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dither: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_grid_options: Option<TextGridExportOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tsv_options: Option<TsvExportOptions>,
}

impl SingToWavOptions {
    pub fn to_wav_encode_options(&self, sample_rate: u32) -> WavEncodeOptions {
        WavEncodeOptions {
            sample_rate: Some(sample_rate),
            bit_depth: Some(self.bit_depth.unwrap_or(16)),
            dither: self.dither,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingToWavResult {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
    pub plan: SynthesisPlan,
    pub ground_truth: SingingGroundTruth,
    pub score: VocalScore,
    pub meta: CompileSingingMeta,
    pub wav: Vec<u8>,
    pub text_grid: String,
    pub tsv: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SingingPresetCategory {
    Folk,
    Classical,
    Ballad,
    Pop,
}

impl SingingPresetCategory {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Folk => "folk",
            Self::Classical => "classical",
            Self::Ballad => "ballad",
            Self::Pop => "pop",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingPresetItem {
    pub id: &'static str,
    pub lang: SingingLanguage,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub category: SingingPresetCategory,
    pub voice: PhoneticsVoice,
    pub style: SingingStyle,
    pub bpm: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone_mode: Option<MandarinSingingToneMode>,
    pub highlights: &'static [&'static str],
    pub description: &'static str,
    pub lyrics_preview: &'static str,
    pub dsl: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingPresetGroup {
    pub lang: SingingLanguage,
    pub group: &'static str,
    pub description: &'static str,
    pub items: &'static [SingingPresetItem],
}

/// Alias ensuring `SingingNoteGroundTruth` is directly accessible via `klatt_singing::types`.
pub type NoteGroundTruth = SingingNoteGroundTruth;

// ============================================================================
// P2 Singing Types: Continuous Automation, Ornaments, External F0,
// Tempo Map, Humanize, Stereo Ensemble / ADT & MIDI Import
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AutomationInterp {
    #[default]
    Linear,
    Cubic,
    Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutomationPoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sec: Option<f64>,
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interp: Option<AutomationInterp>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutomationLane {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<AutomationPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dt_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VocalAutomation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<AutomationLane>,
    /// Continuous breathiness lane `[0.0, 1.0]` (`0.0` modal, `1.0` airy/whispery).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breathiness: Option<AutomationLane>,
    /// Continuous vocal tension lane `[-1.0, 1.0]`: **`> 0` = pressed / belted** (e.g. `+0.18..+0.30`
    /// for `RockBelt`), **`< 0` = relaxed / soft** (e.g. `-0.18` for `BreathyBallad`).
    /// Opposite sign from `rd_bias` (`rd_bias < 0` is pressed, `rd_bias > 0` is relaxed/breathy).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tension: Option<AutomationLane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato_depth_cents: Option<AutomationLane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato_rate_hz: Option<AutomationLane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_bend_cents: Option<AutomationLane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vt_scale: Option<AutomationLane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growl: Option<AutomationLane>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PitchOrnament {
    #[serde(rename_all = "camelCase")]
    Shakuri {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_cents: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Scoop {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_cents: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Kobushi {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_cents: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cycles: Option<u8>,
    },
    #[serde(rename_all = "camelCase")]
    FallOff {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_cents: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Doit {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_cents: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    GraceNote {
        midi: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    BlueNoteBend {
        cents: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dur_ms: Option<f64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PitchOverrideMode {
    #[default]
    Replace,
    ResidualCents,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExternalPitchCurve {
    pub dt_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_sec: Option<f64>,
    pub f0_hz: Vec<f64>,
    pub mix_mode: PitchOverrideMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TempoCurve {
    #[default]
    Step,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TempoEvent {
    pub beat: f64,
    pub bpm: f64,
    pub curve: TempoCurve,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HumanizeConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swing_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swing_grid_beats: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing_jitter_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_drift_cents: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamics_jitter: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onset_breath_prob: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChoirPart {
    pub score: VocalScore,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<PhoneticsVoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<SingingStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing_jitter_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_detune_cents: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vt_scale_jitter: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed_offset: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<SingOptions>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoDoubleTrackOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copies: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread_pan: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_delay_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detune_cents: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formant_spread: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_center_lead: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_gain_db: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EnsembleOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_stems: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalize_peak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_seed: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StereoSingResult {
    pub pcm_left: Vec<f32>,
    pub pcm_right: Vec<f32>,
    pub interleaved_stereo: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stems: Option<Vec<SingResult>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MidiOverlapPolicy {
    Error,
    #[default]
    TruncatePrev,
    SplitVoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MidiImportOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_lang: Option<SingingLanguage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_bend_range_cents: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap_policy: Option<MidiOverlapPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_voice: Option<PhoneticsVoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_style: Option<SingingStyle>,
}
