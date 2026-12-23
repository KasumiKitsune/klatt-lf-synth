use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceGender {
    Female,
    Male,
}

impl VoiceGender {
    pub fn as_str(self) -> &'static str {
        match self {
            VoiceGender::Female => "female",
            VoiceGender::Male => "male",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PhoneticsVoice {
    #[default]
    #[serde(rename = "female")]
    Female,
    #[serde(rename = "female_warm")]
    FemaleWarm,
    #[serde(rename = "female_bright")]
    FemaleBright,
    #[serde(rename = "male")]
    Male,
    #[serde(rename = "male_bright")]
    MaleBright,
    #[serde(rename = "male_deep")]
    MaleDeep,
}

impl PhoneticsVoice {
    pub const ALL: [PhoneticsVoice; 6] = [
        PhoneticsVoice::Female,
        PhoneticsVoice::FemaleWarm,
        PhoneticsVoice::FemaleBright,
        PhoneticsVoice::Male,
        PhoneticsVoice::MaleBright,
        PhoneticsVoice::MaleDeep,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PhoneticsVoice::Female => "female",
            PhoneticsVoice::FemaleWarm => "female_warm",
            PhoneticsVoice::FemaleBright => "female_bright",
            PhoneticsVoice::Male => "male",
            PhoneticsVoice::MaleBright => "male_bright",
            PhoneticsVoice::MaleDeep => "male_deep",
        }
    }

    pub fn parse_opt(s: Option<&str>) -> PhoneticsVoice {
        match s {
            Some(v) => v.parse().unwrap_or(PhoneticsVoice::Female),
            None => PhoneticsVoice::Female,
        }
    }

    pub fn gender(self) -> VoiceGender {
        resolve_voice_profile(self).gender
    }
}

impl fmt::Display for PhoneticsVoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PhoneticsVoice {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "female" => Ok(PhoneticsVoice::Female),
            "female_warm" | "female-warm" => Ok(PhoneticsVoice::FemaleWarm),
            "female_bright" | "female-bright" => Ok(PhoneticsVoice::FemaleBright),
            "male" => Ok(PhoneticsVoice::Male),
            "male_bright" | "male-bright" => Ok(PhoneticsVoice::MaleBright),
            "male_deep" | "male-deep" => Ok(PhoneticsVoice::MaleDeep),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProfile {
    pub id: PhoneticsVoice,
    pub gender: VoiceGender,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub f0_scale: f64,
    pub f0_span_mul: f64,
    pub formant_scale: [f64; 4],
    pub high_formant_scale: f64,
    pub bw_scale: [f64; 4],
    pub rd_offset: f64,
    pub chest_body_mul: f64,
    pub presence_db_offset: f64,
    pub larynx_coupling: f64,
}

pub const SUPPORTED_VOICES: [PhoneticsVoice; 6] = PhoneticsVoice::ALL;

pub const VOICE_PROFILES: [VoiceProfile; 6] = [
    VoiceProfile {
        id: PhoneticsVoice::Female,
        gender: VoiceGender::Female,
        label_zh: "标准女声",
        label_en: "Female Reference",
        f0_scale: 1.0,
        f0_span_mul: 1.0,
        formant_scale: [1.0, 1.0, 1.0, 1.0],
        high_formant_scale: 1.0,
        bw_scale: [1.0, 1.0, 1.0, 1.0],
        rd_offset: 0.0,
        chest_body_mul: 1.0,
        presence_db_offset: 0.0,
        larynx_coupling: 0.019,
    },
    VoiceProfile {
        id: PhoneticsVoice::FemaleWarm,
        gender: VoiceGender::Female,
        label_zh: "低共振女声（女中音）",
        label_en: "Female Mezzo (Longer Tract)",
        f0_scale: 0.885,
        f0_span_mul: 0.94,
        formant_scale: [0.952, 0.93, 0.952, 0.948],
        high_formant_scale: 0.942,
        bw_scale: [1.07, 1.1, 1.08, 1.06],
        rd_offset: 0.065,
        chest_body_mul: 1.13,
        presence_db_offset: -0.95,
        larynx_coupling: 0.017,
    },
    VoiceProfile {
        id: PhoneticsVoice::FemaleBright,
        gender: VoiceGender::Female,
        label_zh: "高共振女声（女高音）",
        label_en: "Female Soprano (Shorter Tract)",
        f0_scale: 1.13,
        f0_span_mul: 1.08,
        formant_scale: [1.06, 1.072, 1.055, 1.058],
        high_formant_scale: 1.065,
        bw_scale: [0.95, 0.94, 0.95, 0.96],
        rd_offset: -0.032,
        chest_body_mul: 0.89,
        presence_db_offset: 1.15,
        larynx_coupling: 0.023,
    },
    VoiceProfile {
        id: PhoneticsVoice::Male,
        gender: VoiceGender::Male,
        label_zh: "标准男声",
        label_en: "Male Reference (Baritone)",
        f0_scale: 1.0,
        f0_span_mul: 1.0,
        formant_scale: [1.0, 1.0, 1.0, 1.0],
        high_formant_scale: 1.0,
        bw_scale: [1.0, 1.0, 1.0, 1.0],
        rd_offset: 0.0,
        chest_body_mul: 1.0,
        presence_db_offset: 0.0,
        larynx_coupling: 0.017,
    },
    VoiceProfile {
        id: PhoneticsVoice::MaleBright,
        gender: VoiceGender::Male,
        label_zh: "高音域男声（男高音）",
        label_en: "Male Tenor (Shorter Tract)",
        f0_scale: 1.17,
        f0_span_mul: 1.07,
        formant_scale: [1.062, 1.058, 1.048, 1.045],
        high_formant_scale: 1.05,
        bw_scale: [0.95, 0.95, 0.96, 0.97],
        rd_offset: -0.028,
        chest_body_mul: 0.88,
        presence_db_offset: 1.15,
        larynx_coupling: 0.021,
    },
    VoiceProfile {
        id: PhoneticsVoice::MaleDeep,
        gender: VoiceGender::Male,
        label_zh: "低音域男声（男低音）",
        label_en: "Male Bass-Baritone (Longer Tract)",
        f0_scale: 0.83,
        f0_span_mul: 0.95,
        formant_scale: [0.928, 0.946, 0.93, 0.936],
        high_formant_scale: 0.932,
        bw_scale: [1.06, 1.07, 1.03, 1.02],
        rd_offset: -0.055,
        chest_body_mul: 1.15,
        presence_db_offset: 0.45,
        larynx_coupling: 0.015,
    },
];

pub fn is_supported_voice(s: &str) -> bool {
    s.parse::<PhoneticsVoice>().is_ok()
}

pub fn resolve_voice_profile(voice: PhoneticsVoice) -> &'static VoiceProfile {
    match voice {
        PhoneticsVoice::Female => &VOICE_PROFILES[0],
        PhoneticsVoice::FemaleWarm => &VOICE_PROFILES[1],
        PhoneticsVoice::FemaleBright => &VOICE_PROFILES[2],
        PhoneticsVoice::Male => &VOICE_PROFILES[3],
        PhoneticsVoice::MaleBright => &VOICE_PROFILES[4],
        PhoneticsVoice::MaleDeep => &VOICE_PROFILES[5],
    }
}

pub fn resolve_voice_profile_str(voice: Option<&str>) -> &'static VoiceProfile {
    resolve_voice_profile(PhoneticsVoice::parse_opt(voice))
}

pub fn resolve_voice_gender(voice: PhoneticsVoice) -> VoiceGender {
    resolve_voice_profile(voice).gender
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_phonetics_voice_case_insensitive_from_str() {
        assert_eq!(
            "Female".parse::<PhoneticsVoice>(),
            Ok(PhoneticsVoice::Female)
        );
        assert_eq!(
            "MALE_BRIGHT".parse::<PhoneticsVoice>(),
            Ok(PhoneticsVoice::MaleBright)
        );
        assert_eq!(
            "female-warm".parse::<PhoneticsVoice>(),
            Ok(PhoneticsVoice::FemaleWarm)
        );
        assert_eq!(
            "  Male_Deep ".parse::<PhoneticsVoice>(),
            Ok(PhoneticsVoice::MaleDeep)
        );
        assert!("unknown".parse::<PhoneticsVoice>().is_err());
    }
}
