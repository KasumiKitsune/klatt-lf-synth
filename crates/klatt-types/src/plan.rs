use crate::voices::PhoneticsVoice;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePrint {
    pub id: String,
    pub sample_rate: u32,
    pub f0_median_hz: f64,
    pub glottal_residual256: Vec<f32>,
    pub cavity_fir64: Vec<f32>,
    pub residual_mix: f64,
    pub cavity_mix: f64,
    pub flutter_cents: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceSliceInput {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractVoicePrintOptions {
    pub id: Option<String>,
    pub target_sample_rate: Option<u32>,
    pub f0_min_hz: Option<f64>,
    pub f0_max_hz: Option<f64>,
    pub residual_mix: Option<f64>,
    pub cavity_mix: Option<f64>,
    pub flutter_cents: Option<f64>,
    pub air_shelf_db: Option<f64>,
    pub use_cache: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneticsPrinciples {
    pub open_phase_breath: bool,
    pub fast_landmarks: bool,
    pub piriform_notch: bool,
    pub unvoiced_post_mix: bool,
    pub eddy_flutter: bool,
    pub all_pass_phase: bool,
    pub studio_voice_print: bool,
}

impl Default for PhoneticsPrinciples {
    fn default() -> Self {
        Self {
            open_phase_breath: true,
            fast_landmarks: true,
            piriform_notch: true,
            unvoiced_post_mix: true,
            eddy_flutter: true,
            all_pass_phase: true,
            studio_voice_print: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneticsPrinciplesPatch {
    pub open_phase_breath: Option<bool>,
    pub fast_landmarks: Option<bool>,
    pub piriform_notch: Option<bool>,
    pub unvoiced_post_mix: Option<bool>,
    pub eddy_flutter: Option<bool>,
    pub all_pass_phase: Option<bool>,
    pub studio_voice_print: Option<bool>,
}

impl PhoneticsPrinciples {
    pub fn apply_patch(mut self, patch: Option<&PhoneticsPrinciplesPatch>) -> Self {
        if let Some(p) = patch {
            if let Some(v) = p.open_phase_breath {
                self.open_phase_breath = v;
            }
            if let Some(v) = p.fast_landmarks {
                self.fast_landmarks = v;
            }
            if let Some(v) = p.piriform_notch {
                self.piriform_notch = v;
            }
            if let Some(v) = p.unvoiced_post_mix {
                self.unvoiced_post_mix = v;
            }
            if let Some(v) = p.eddy_flutter {
                self.eddy_flutter = v;
            }
            if let Some(v) = p.all_pass_phase {
                self.all_pass_phase = v;
            }
            if let Some(v) = p.studio_voice_print {
                self.studio_voice_print = v;
            }
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpanProsodyContext {
    pub is_clause_initial: bool,
    pub is_clause_final: bool,
    pub declination_offset_st: f64,
    pub in_question: bool,
    pub is_wh_question: bool,
}

impl Default for SpanProsodyContext {
    fn default() -> Self {
        Self::standalone()
    }
}

impl SpanProsodyContext {
    #[inline]
    pub const fn standalone() -> Self {
        Self {
            is_clause_initial: true,
            is_clause_final: true,
            declination_offset_st: 0.0,
            in_question: false,
            is_wh_question: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisKnot {
    pub t: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f0: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub av: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ah: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_nas: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nas_zero_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w_lat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voiced_stop: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f3: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f4: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw3: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw4: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breathy_ah: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_pole_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_zero_bw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_pole2_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_zero2_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nas_zero_direct: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat_zero_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat_pole_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f5: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bw5: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oq_override: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creak_irregularity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subharmonic_mix: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopClosureInterval {
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_in_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_out_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atten_db: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsonantDescriptor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manner: Option<String>,
    pub start: f64,
    pub end: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decay_frac: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_peak_mul: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_jet_model: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bp_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bp_high: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp_stages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lp_stages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_depth_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_q: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_bw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak1_end: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak2_end: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bw2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glide_start: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_high: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_db_per_oct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_shelf_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w1: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jet_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak2_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ear_dip_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ear_dip_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub soft_lp_hz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_frac: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_floor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crest_frac: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amp_rel: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_mod: Option<f64>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VoicePrintSetting {
    /// Boolean voiceprint toggle from JSON/JS/Python:
    /// - `Disabled(false)` explicitly disables voiceprint coloration.
    /// - `Disabled(true)` requests the default built-in studio voiceprint (NOT disabled).
    Disabled(bool),
    Custom(VoicePrint),
}

impl VoicePrintSetting {
    /// Returns `true` only when voiceprint coloration is explicitly disabled (`false`).
    #[inline]
    pub const fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled(false))
    }

    /// Returns `true` when JSON `voicePrint: true` explicitly requested the default voiceprint.
    #[inline]
    pub const fn is_default_enabled(&self) -> bool {
        matches!(self, Self::Disabled(true))
    }

    /// Returns the custom `VoicePrint` when `Self::Custom`, or `None` for boolean toggles.
    #[inline]
    pub const fn custom_voice_print(&self) -> Option<&VoicePrint> {
        match self {
            Self::Custom(vp) => Some(vp),
            Self::Disabled(_) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisPlan {
    pub duration: f64,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub seed: u32,
    pub noise_floor_db: Option<f64>,
    pub knots: Vec<SynthesisKnot>,
    pub landmarks: Vec<f64>,
    pub stop_closures: Vec<StopClosureInterval>,
    pub consonants: Vec<ConsonantDescriptor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_smooth_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_larynx_coupling: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_print: Option<VoicePrintSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_slice: Option<VoiceSliceInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_singing: Option<bool>,
}

impl Default for SynthesisPlan {
    fn default() -> Self {
        Self {
            duration: 0.0,
            voice: PhoneticsVoice::Female,
            f0_ref: 225.0,
            vt_scale: 1.0,
            seed: 1337,
            noise_floor_db: None,
            knots: Vec::new(),
            landmarks: Vec::new(),
            stop_closures: Vec::new(),
            consonants: Vec::new(),
            pitch_smooth_sec: None,
            disable_larynx_coupling: None,
            voice_print: None,
            voice_slice: None,
            is_singing: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisCurves {
    pub times: Vec<f64>,
    pub f0: Vec<f64>,
    pub f1: Vec<f64>,
    pub f2: Vec<f64>,
    pub f3: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisOutput {
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
    pub duration: f64,
    pub curves: SynthesisCurves,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesizePlanOptions {
    pub sample_rate: Option<u32>,
    pub oversample: Option<u32>,
    pub principles: Option<PhoneticsPrinciplesPatch>,
    pub max_duration_sec: Option<f64>,
    pub voice_print: Option<VoicePrintSetting>,
    pub voice_slice: Option<VoiceSliceInput>,
    pub is_singing: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VowelFormantShift {
    pub f1_scale: Option<f64>,
    pub f2_scale: Option<f64>,
    pub f3_scale: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voice_print_setting_bool_semantics() {
        let vp_true = VoicePrintSetting::Disabled(true);
        assert!(!vp_true.is_disabled());
        assert!(vp_true.is_default_enabled());
        assert!(vp_true.custom_voice_print().is_none());

        let vp_false = VoicePrintSetting::Disabled(false);
        assert!(vp_false.is_disabled());
        assert!(!vp_false.is_default_enabled());
        assert!(vp_false.custom_voice_print().is_none());

        let vp_custom = VoicePrintSetting::Custom(VoicePrint {
            id: "test".to_string(),
            sample_rate: 24000,
            f0_median_hz: 220.0,
            glottal_residual256: vec![0.0; 256],
            cavity_fir64: vec![0.0; 64],
            residual_mix: 0.15,
            cavity_mix: 1.0,
            flutter_cents: 3.8,
        });
        assert!(!vp_custom.is_disabled());
        assert!(!vp_custom.is_default_enabled());
        assert_eq!(
            vp_custom.custom_voice_print().map(|v| v.id.as_str()),
            Some("test")
        );
    }
}
