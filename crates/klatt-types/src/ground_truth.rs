use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroundTruthSyllable {
    pub xmin: f64,
    pub xmax: f64,
    pub text: String,
    #[serde(default)]
    pub pinyin: String,
    #[serde(default)]
    pub tone: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface_tone: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_pinyin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phonetic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub romaji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accented: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mora_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devoiced: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stress: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_initial: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_final: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipa: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arpabet: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroundTruthPhone {
    pub xmin: f64,
    pub xmax: f64,
    pub text: String,
    pub role: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroundTruthEvent {
    pub t: f64,
    pub kind: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetGuideSegment {
    pub label: String,
    pub pinyin_part: String,
    pub role: String,
    pub hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetGuide {
    pub segments: Vec<TargetGuideSegment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment_count: Option<usize>,
    pub boundary_count: usize,
    pub summary: String,
    pub rule_summary: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroundTruth {
    pub duration: f64,
    pub syllables: Vec<GroundTruthSyllable>,
    pub phones: Vec<GroundTruthPhone>,
    pub events: Vec<GroundTruthEvent>,
    pub target_guide: TargetGuide,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SingingNoteGroundTruth {
    pub index: usize,
    pub xmin: f64,
    pub beat_time: f64,
    pub xmax: f64,
    pub text: String,
    pub phonetic: String,
    pub midi: Option<f64>,
    pub f0_hz: f64,
    pub pre_utterance_sec: f64,
    pub is_melisma: bool,
    pub is_rest: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SingingGroundTruth {
    pub duration: f64,
    pub syllables: Vec<SingingNoteGroundTruth>,
    pub phones: Vec<GroundTruthPhone>,
    pub events: Vec<GroundTruthEvent>,
}
