//! Korean vowel formants, glide trajectories, consonant acoustic specifications, and loci.

use crate::types::{Choseong, FormantQuad, Jongseong, Jungseong};
use klatt_types::VoiceGender;

/// Monophthong vowel key used for table lookup and singing integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoreanMonophthong {
    A,  // ㅏ [a]
    Eo, // ㅓ [ʌ]
    O,  // ㅗ [o]
    U,  // ㅜ [u]
    Eu, // ㅡ [ɯ]
    I,  // ㅣ [i]
    Ae, // ㅐ [ɛ]
    E,  // ㅔ [e]
}

impl KoreanMonophthong {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::Eo => "eo",
            Self::O => "o",
            Self::U => "u",
            Self::Eu => "eu",
            Self::I => "i",
            Self::Ae => "ae",
            Self::E => "e",
        }
    }

    pub fn ipa(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::Eo => "ʌ",
            Self::O => "o",
            Self::U => "u",
            Self::Eu => "ɯ",
            Self::I => "i",
            Self::Ae => "ɛ",
            Self::E => "e",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoreanGlideKind {
    None,
    Y,  // palatal [j]
    W,  // labiovelar [w]
    Eu, // [ɰ] for ㅢ
}

#[derive(Debug, Clone, Copy)]
pub struct KoreanVowelDecomposition {
    pub glide: KoreanGlideKind,
    pub nucleus: KoreanMonophthong,
    pub ipa: &'static str,
}

/// Decompose any of the 21 Hangul Jungseong into optional on-glide + monophthong nucleus.
pub fn decompose_jungseong(jung: Jungseong, is_word_initial: bool) -> KoreanVowelDecomposition {
    match jung {
        Jungseong::A => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::A,
            ipa: "a",
        },
        Jungseong::Eo => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::Eo,
            ipa: "ʌ",
        },
        Jungseong::O => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::O,
            ipa: "o",
        },
        Jungseong::U => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::U,
            ipa: "u",
        },
        Jungseong::Eu => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::Eu,
            ipa: "ɯ",
        },
        Jungseong::I => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::I,
            ipa: "i",
        },
        Jungseong::Ae => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::Ae,
            ipa: "ɛ",
        },
        Jungseong::E => KoreanVowelDecomposition {
            glide: KoreanGlideKind::None,
            nucleus: KoreanMonophthong::E,
            ipa: "e",
        },
        // y-glides
        Jungseong::Ya => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::A,
            ipa: "ja",
        },
        Jungseong::Yeo => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::Eo,
            ipa: "jʌ",
        },
        Jungseong::Yo => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::O,
            ipa: "jo",
        },
        Jungseong::Yu => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::U,
            ipa: "ju",
        },
        Jungseong::Yae => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::Ae,
            ipa: "jɛ",
        },
        Jungseong::Ye => KoreanVowelDecomposition {
            glide: KoreanGlideKind::Y,
            nucleus: KoreanMonophthong::E,
            ipa: "je",
        },
        // w-glides (modern Seoul: ㅚ -> [we], ㅟ -> [wi])
        Jungseong::Wa => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::A,
            ipa: "wa",
        },
        Jungseong::Wae => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::Ae,
            ipa: "wɛ",
        },
        Jungseong::Wo => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::Eo,
            ipa: "wʌ",
        },
        Jungseong::We => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::E,
            ipa: "we",
        },
        Jungseong::Oe => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::E,
            ipa: "we",
        },
        Jungseong::Wi => KoreanVowelDecomposition {
            glide: KoreanGlideKind::W,
            nucleus: KoreanMonophthong::I,
            ipa: "wi",
        },
        // ㅢ: [ɰi] word-initially, simplifies to [i] non-initially
        Jungseong::Ui => {
            if is_word_initial {
                KoreanVowelDecomposition {
                    glide: KoreanGlideKind::Eu,
                    nucleus: KoreanMonophthong::I,
                    ipa: "ɰi",
                }
            } else {
                KoreanVowelDecomposition {
                    glide: KoreanGlideKind::None,
                    nucleus: KoreanMonophthong::I,
                    ipa: "i",
                }
            }
        }
    }
}

pub const FEMALE_VOWEL_FORMANTS: &[(&str, FormantQuad)] = &[
    ("a", [830.0, 1420.0, 2960.0, 4100.0]),
    ("eo", [620.0, 1090.0, 2880.0, 4050.0]),
    ("o", [420.0, 840.0, 2790.0, 4000.0]),
    ("u", [345.0, 870.0, 2740.0, 3980.0]),
    ("eu", [365.0, 1580.0, 2830.0, 4030.0]),
    ("i", [305.0, 2790.0, 3460.0, 4210.0]),
    ("ae", [615.0, 2180.0, 3040.0, 4120.0]),
    ("e", [535.0, 2280.0, 3090.0, 4135.0]),
];

pub const MALE_VOWEL_FORMANTS: &[(&str, FormantQuad)] = &[
    ("a", [720.0, 1240.0, 2630.0, 3680.0]),
    ("eo", [540.0, 950.0, 2560.0, 3650.0]),
    ("o", [370.0, 740.0, 2520.0, 3620.0]),
    ("u", [305.0, 760.0, 2470.0, 3600.0]),
    ("eu", [320.0, 1360.0, 2540.0, 3640.0]),
    ("i", [275.0, 2310.0, 3140.0, 3810.0]),
    ("ae", [535.0, 1860.0, 2710.0, 3705.0]),
    ("e", [465.0, 1945.0, 2755.0, 3720.0]),
];

pub fn korean_vowel_formant_female(key: &str) -> Option<FormantQuad> {
    FEMALE_VOWEL_FORMANTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, f)| *f)
}

pub fn korean_vowel_formant_male(key: &str) -> Option<FormantQuad> {
    MALE_VOWEL_FORMANTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, f)| *f)
}

pub fn korean_vowel_formant_by_gender(gender: VoiceGender, key: &str) -> Option<FormantQuad> {
    match gender {
        VoiceGender::Female => korean_vowel_formant_female(key),
        VoiceGender::Male => korean_vowel_formant_male(key),
    }
}

pub fn korean_vowel_bandwidths(gender: VoiceGender, v: KoreanMonophthong) -> FormantQuad {
    match gender {
        VoiceGender::Female => match v {
            KoreanMonophthong::A | KoreanMonophthong::Eo => [76.0, 104.0, 150.0, 222.0],
            KoreanMonophthong::O => [72.0, 98.0, 148.0, 220.0],
            KoreanMonophthong::U => [68.0, 96.0, 146.0, 218.0],
            KoreanMonophthong::Eu => [72.0, 102.0, 150.0, 222.0],
            KoreanMonophthong::I => [68.0, 108.0, 155.0, 225.0],
            KoreanMonophthong::Ae => [76.0, 106.0, 150.0, 222.0],
            KoreanMonophthong::E => [74.0, 106.0, 152.0, 222.0],
        },
        VoiceGender::Male => match v {
            KoreanMonophthong::A | KoreanMonophthong::Eo => [74.0, 96.0, 122.0, 178.0],
            KoreanMonophthong::O => [70.0, 92.0, 120.0, 176.0],
            KoreanMonophthong::U => [66.0, 90.0, 118.0, 174.0],
            KoreanMonophthong::Eu => [70.0, 94.0, 122.0, 178.0],
            KoreanMonophthong::I => [66.0, 98.0, 126.0, 180.0],
            KoreanMonophthong::Ae => [74.0, 98.0, 122.0, 178.0],
            KoreanMonophthong::E => [72.0, 98.0, 124.0, 178.0],
        },
    }
}

pub fn glide_onset_formants(gender: VoiceGender, glide: KoreanGlideKind) -> Option<FormantQuad> {
    match (gender, glide) {
        (VoiceGender::Female, KoreanGlideKind::Y) => Some([300.0, 2650.0, 3380.0, 4180.0]),
        (VoiceGender::Male, KoreanGlideKind::Y) => Some([270.0, 2220.0, 3080.0, 3780.0]),
        (VoiceGender::Female, KoreanGlideKind::W) => Some([330.0, 810.0, 2710.0, 3960.0]),
        (VoiceGender::Male, KoreanGlideKind::W) => Some([295.0, 710.0, 2440.0, 3580.0]),
        (VoiceGender::Female, KoreanGlideKind::Eu) => Some([365.0, 1580.0, 2830.0, 4030.0]),
        (VoiceGender::Male, KoreanGlideKind::Eu) => Some([320.0, 1360.0, 2540.0, 3640.0]),
        (_, KoreanGlideKind::None) => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoreanConsonantManner {
    Null,
    StopLenis,
    StopAspirated,
    StopTense,
    AffricateLenis,
    AffricateAspirated,
    AffricateTense,
    FricativeLenis,
    FricativeTense,
    FricativeGlottal,
    Nasal,
    LiquidFlap,
    LiquidLateral,
}

#[derive(Debug, Clone, Copy)]
pub struct KoreanOnsetSpec {
    pub manner: KoreanConsonantManner,
    pub ipa: &'static str,
    pub closure_sec: f64,
    pub burst_sec: f64,
    pub vot_sec: f64,
    pub fric_sec: f64,
    pub hold_sec: f64,
    pub burst_amp: f64,
    pub fric_amp: f64,
    pub ah_level: f64,
    pub breathy_ah: f64,
    pub oq_override: Option<f64>,
    pub tilt_db_offset: f64,
    pub rd_offset: f64,
    pub f0_onset_st: f64,
    pub voiced_intervocalic: bool,
    pub locus_female: FormantQuad,
    pub bp: [f64; 2],
    pub peaks: [f64; 2],
    pub bw: [f64; 2],
    pub w_nas: f64,
    pub nas_zero_hz: f64,
    pub w_lat: f64,
    pub trans_sec: f64,
}

/// Resolve the acoustic specification for a Korean Choseong in context.
pub fn korean_onset_spec(
    cho: Choseong,
    jung: Jungseong,
    intervocalic: bool,
    after_rieul_coda: bool,
) -> KoreanOnsetSpec {
    let front = jung.is_front();
    let pal_siot = jung.palatalizes_siot();

    // Loci (female 1.0x reference)
    let velar_locus = if front {
        [295.0, 2120.0, 2720.0, 4000.0]
    } else {
        [295.0, 1680.0, 2260.0, 3960.0]
    };
    let alveolar_locus = [270.0, 1920.0, 2980.0, 4080.0];
    let bilabial_locus = [235.0, 760.0, 2450.0, 3860.0];
    let palatal_locus = [280.0, 2240.0, 3160.0, 4120.0];

    let velar_bp = if front {
        [1500.0, 4800.0]
    } else {
        [1100.0, 3600.0]
    };
    let velar_peaks = if front {
        [2500.0, 3800.0]
    } else {
        [1650.0, 2750.0]
    };
    let alveolar_bp = [1800.0, 6800.0];
    let alveolar_peaks = [3200.0, 4900.0];
    let bilabial_bp = [260.0, 2100.0];
    let bilabial_peaks = [580.0, 1280.0];
    let affr_bp = [2400.0, 7400.0];
    let affr_peaks = [3550.0, 5600.0];

    match cho {
        Choseong::Ieung => KoreanOnsetSpec {
            manner: KoreanConsonantManner::Null,
            ipa: "",
            closure_sec: 0.0,
            burst_sec: 0.0,
            vot_sec: 0.0,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.0,
            fric_amp: 0.0,
            ah_level: 0.0,
            breathy_ah: 0.0,
            oq_override: None,
            tilt_db_offset: 0.0,
            rd_offset: 0.0,
            f0_onset_st: 0.0,
            voiced_intervocalic: false,
            locus_female: [450.0, 1500.0, 2800.0, 4000.0],
            bp: [1000.0, 4000.0],
            peaks: [1800.0, 3200.0],
            bw: [400.0, 600.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.0,
        },
        // --- LENIS STOPS (평음: ㄱ, ㄷ, ㅂ) ---
        Choseong::Giyeok => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopLenis,
            ipa: if intervocalic { "ɡ" } else { "k" },
            closure_sec: if intervocalic { 0.036 } else { 0.046 },
            burst_sec: 0.008,
            vot_sec: if intervocalic { 0.012 } else { 0.052 },
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: if intervocalic { 0.16 } else { 0.28 },
            fric_amp: 0.0,
            ah_level: if intervocalic { 0.04 } else { 0.34 },
            breathy_ah: if intervocalic { 0.02 } else { 0.09 },
            oq_override: Some(0.62),
            tilt_db_offset: 1.6,
            rd_offset: 0.08,
            f0_onset_st: -2.2,
            voiced_intervocalic: intervocalic,
            locus_female: velar_locus,
            bp: velar_bp,
            peaks: velar_peaks,
            bw: [380.0, 620.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.036,
        },
        Choseong::Digeut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopLenis,
            ipa: if intervocalic { "d" } else { "t" },
            closure_sec: if intervocalic { 0.035 } else { 0.045 },
            burst_sec: 0.007,
            vot_sec: if intervocalic { 0.011 } else { 0.046 },
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: if intervocalic { 0.16 } else { 0.29 },
            fric_amp: 0.0,
            ah_level: if intervocalic { 0.04 } else { 0.32 },
            breathy_ah: if intervocalic { 0.02 } else { 0.09 },
            oq_override: Some(0.62),
            tilt_db_offset: 1.6,
            rd_offset: 0.08,
            f0_onset_st: -2.2,
            voiced_intervocalic: intervocalic,
            locus_female: alveolar_locus,
            bp: alveolar_bp,
            peaks: alveolar_peaks,
            bw: [420.0, 680.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.034,
        },
        Choseong::Bieup => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopLenis,
            ipa: if intervocalic { "b" } else { "p" },
            closure_sec: if intervocalic { 0.038 } else { 0.048 },
            burst_sec: 0.006,
            vot_sec: if intervocalic { 0.010 } else { 0.042 },
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: if intervocalic { 0.14 } else { 0.26 },
            fric_amp: 0.0,
            ah_level: if intervocalic { 0.04 } else { 0.30 },
            breathy_ah: if intervocalic { 0.02 } else { 0.09 },
            oq_override: Some(0.62),
            tilt_db_offset: 1.6,
            rd_offset: 0.08,
            f0_onset_st: -2.2,
            voiced_intervocalic: intervocalic,
            locus_female: bilabial_locus,
            bp: bilabial_bp,
            peaks: bilabial_peaks,
            bw: [340.0, 560.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.036,
        },
        // --- ASPIRATED STOPS (격음: ㅋ, ㅌ, ㅍ) ---
        Choseong::Kieuk => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopAspirated,
            ipa: "kʰ",
            closure_sec: 0.056,
            burst_sec: 0.010,
            vot_sec: 0.084,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.38,
            fric_amp: 0.0,
            ah_level: 0.62,
            breathy_ah: 0.14,
            oq_override: Some(0.68),
            tilt_db_offset: 2.5,
            rd_offset: 0.12,
            f0_onset_st: 3.4,
            voiced_intervocalic: false,
            locus_female: velar_locus,
            bp: velar_bp,
            peaks: velar_peaks,
            bw: [380.0, 620.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.036,
        },
        Choseong::Tieut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopAspirated,
            ipa: "tʰ",
            closure_sec: 0.056,
            burst_sec: 0.009,
            vot_sec: 0.078,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.40,
            fric_amp: 0.0,
            ah_level: 0.60,
            breathy_ah: 0.14,
            oq_override: Some(0.68),
            tilt_db_offset: 2.5,
            rd_offset: 0.12,
            f0_onset_st: 3.4,
            voiced_intervocalic: false,
            locus_female: alveolar_locus,
            bp: alveolar_bp,
            peaks: alveolar_peaks,
            bw: [420.0, 680.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.034,
        },
        Choseong::Pieup => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopAspirated,
            ipa: "pʰ",
            closure_sec: 0.058,
            burst_sec: 0.008,
            vot_sec: 0.072,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.36,
            fric_amp: 0.0,
            ah_level: 0.58,
            breathy_ah: 0.14,
            oq_override: Some(0.68),
            tilt_db_offset: 2.5,
            rd_offset: 0.12,
            f0_onset_st: 3.4,
            voiced_intervocalic: false,
            locus_female: bilabial_locus,
            bp: bilabial_bp,
            peaks: bilabial_peaks,
            bw: [340.0, 560.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.036,
        },
        // --- TENSE STOPS (경음: ㄲ, ㄸ, ㅃ) ---
        Choseong::SsangGiyeok => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopTense,
            ipa: "k͈",
            closure_sec: 0.084,
            burst_sec: 0.007,
            vot_sec: 0.014,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.36,
            fric_amp: 0.0,
            ah_level: 0.05,
            breathy_ah: 0.0,
            oq_override: Some(0.42),
            tilt_db_offset: -2.2,
            rd_offset: -0.14,
            f0_onset_st: 3.0,
            voiced_intervocalic: false,
            locus_female: velar_locus,
            bp: velar_bp,
            peaks: velar_peaks,
            bw: [340.0, 560.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.028,
        },
        Choseong::SsangDigeut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopTense,
            ipa: "t͈",
            closure_sec: 0.084,
            burst_sec: 0.006,
            vot_sec: 0.012,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.37,
            fric_amp: 0.0,
            ah_level: 0.05,
            breathy_ah: 0.0,
            oq_override: Some(0.42),
            tilt_db_offset: -2.2,
            rd_offset: -0.14,
            f0_onset_st: 3.0,
            voiced_intervocalic: false,
            locus_female: alveolar_locus,
            bp: alveolar_bp,
            peaks: alveolar_peaks,
            bw: [380.0, 620.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.026,
        },
        Choseong::SsangBieup => KoreanOnsetSpec {
            manner: KoreanConsonantManner::StopTense,
            ipa: "p͈",
            closure_sec: 0.088,
            burst_sec: 0.006,
            vot_sec: 0.010,
            fric_sec: 0.0,
            hold_sec: 0.0,
            burst_amp: 0.34,
            fric_amp: 0.0,
            ah_level: 0.05,
            breathy_ah: 0.0,
            oq_override: Some(0.42),
            tilt_db_offset: -2.2,
            rd_offset: -0.14,
            f0_onset_st: 3.0,
            voiced_intervocalic: false,
            locus_female: bilabial_locus,
            bp: bilabial_bp,
            peaks: bilabial_peaks,
            bw: [320.0, 520.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.028,
        },
        // --- AFFRICATES (ㅈ, ㅊ, ㅉ) ---
        Choseong::Jieut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::AffricateLenis,
            ipa: if intervocalic { "dʑ" } else { "tɕ" },
            closure_sec: if intervocalic { 0.032 } else { 0.044 },
            burst_sec: 0.006,
            vot_sec: if intervocalic { 0.008 } else { 0.028 },
            fric_sec: if intervocalic { 0.022 } else { 0.038 },
            hold_sec: 0.0,
            burst_amp: if intervocalic { 0.14 } else { 0.24 },
            fric_amp: if intervocalic { 0.14 } else { 0.22 },
            ah_level: if intervocalic { 0.04 } else { 0.30 },
            breathy_ah: if intervocalic { 0.02 } else { 0.08 },
            oq_override: Some(0.62),
            tilt_db_offset: 1.5,
            rd_offset: 0.08,
            f0_onset_st: -2.0,
            voiced_intervocalic: intervocalic,
            locus_female: palatal_locus,
            bp: affr_bp,
            peaks: affr_peaks,
            bw: [550.0, 820.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.034,
        },
        Choseong::Chieut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::AffricateAspirated,
            ipa: "tɕʰ",
            closure_sec: 0.052,
            burst_sec: 0.008,
            vot_sec: 0.044,
            fric_sec: 0.052,
            hold_sec: 0.0,
            burst_amp: 0.34,
            fric_amp: 0.28,
            ah_level: 0.58,
            breathy_ah: 0.13,
            oq_override: Some(0.68),
            tilt_db_offset: 2.4,
            rd_offset: 0.11,
            f0_onset_st: 3.4,
            voiced_intervocalic: false,
            locus_female: palatal_locus,
            bp: affr_bp,
            peaks: affr_peaks,
            bw: [550.0, 820.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.034,
        },
        Choseong::SsangJieut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::AffricateTense,
            ipa: "tɕ͈",
            closure_sec: 0.078,
            burst_sec: 0.006,
            vot_sec: 0.008,
            fric_sec: 0.042,
            hold_sec: 0.0,
            burst_amp: 0.32,
            fric_amp: 0.26,
            ah_level: 0.05,
            breathy_ah: 0.0,
            oq_override: Some(0.42),
            tilt_db_offset: -2.2,
            rd_offset: -0.14,
            f0_onset_st: 3.0,
            voiced_intervocalic: false,
            locus_female: palatal_locus,
            bp: affr_bp,
            peaks: affr_peaks,
            bw: [500.0, 760.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.028,
        },
        // --- FRICATIVES (ㅅ, ㅆ, ㅎ) ---
        Choseong::Siot => KoreanOnsetSpec {
            manner: KoreanConsonantManner::FricativeLenis,
            ipa: if pal_siot { "ɕ" } else { "s" },
            closure_sec: 0.0,
            burst_sec: 0.0,
            vot_sec: 0.018,
            fric_sec: 0.072,
            hold_sec: 0.0,
            burst_amp: 0.0,
            fric_amp: 0.22,
            ah_level: 0.32,
            breathy_ah: 0.10,
            oq_override: Some(0.66),
            tilt_db_offset: 1.5,
            rd_offset: 0.08,
            f0_onset_st: 2.2,
            voiced_intervocalic: false,
            locus_female: if pal_siot {
                palatal_locus
            } else {
                alveolar_locus
            },
            bp: if pal_siot {
                [2600.0, 7600.0]
            } else {
                [3600.0, 8800.0]
            },
            peaks: if pal_siot {
                [3500.0, 5600.0]
            } else {
                [5200.0, 7200.0]
            },
            bw: [700.0, 950.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.030,
        },
        Choseong::SsangSiot => KoreanOnsetSpec {
            manner: KoreanConsonantManner::FricativeTense,
            ipa: if pal_siot { "ɕ͈" } else { "s͈" },
            closure_sec: 0.018,
            burst_sec: 0.0,
            vot_sec: 0.004,
            fric_sec: 0.102,
            hold_sec: 0.0,
            burst_amp: 0.0,
            fric_amp: 0.28,
            ah_level: 0.05,
            breathy_ah: 0.0,
            oq_override: Some(0.44),
            tilt_db_offset: -2.0,
            rd_offset: -0.12,
            f0_onset_st: 3.0,
            voiced_intervocalic: false,
            locus_female: if pal_siot {
                palatal_locus
            } else {
                alveolar_locus
            },
            bp: if pal_siot {
                [2700.0, 7800.0]
            } else {
                [3800.0, 9000.0]
            },
            peaks: if pal_siot {
                [3650.0, 5800.0]
            } else {
                [5400.0, 7500.0]
            },
            bw: [650.0, 900.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.024,
        },
        Choseong::Hieut => KoreanOnsetSpec {
            manner: KoreanConsonantManner::FricativeGlottal,
            ipa: if intervocalic { "ɦ" } else { "h" },
            closure_sec: 0.0,
            burst_sec: 0.0,
            vot_sec: 0.010,
            fric_sec: if intervocalic { 0.036 } else { 0.062 },
            hold_sec: 0.0,
            burst_amp: 0.0,
            fric_amp: if intervocalic { 0.06 } else { 0.14 },
            ah_level: if intervocalic { 0.24 } else { 0.54 },
            breathy_ah: if intervocalic { 0.12 } else { 0.22 },
            oq_override: Some(0.70),
            tilt_db_offset: 2.2,
            rd_offset: 0.10,
            f0_onset_st: 2.5,
            voiced_intervocalic: intervocalic,
            locus_female: [500.0, 1500.0, 2850.0, 4050.0],
            bp: [700.0, 5200.0],
            peaks: [1500.0, 3200.0],
            bw: [900.0, 1200.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
            trans_sec: 0.028,
        },
        // --- NASALS (ㄴ, ㅁ) ---
        Choseong::Nieun => KoreanOnsetSpec {
            manner: KoreanConsonantManner::Nasal,
            ipa: "n",
            closure_sec: 0.0,
            burst_sec: 0.0,
            vot_sec: 0.0,
            fric_sec: 0.0,
            hold_sec: 0.056,
            burst_amp: 0.0,
            fric_amp: 0.0,
            ah_level: 0.0,
            breathy_ah: 0.0,
            oq_override: None,
            tilt_db_offset: 0.0,
            rd_offset: 0.0,
            f0_onset_st: -1.2,
            voiced_intervocalic: true,
            locus_female: [315.0, 1860.0, 2940.0, 4050.0],
            bp: [300.0, 2000.0],
            peaks: [300.0, 1800.0],
            bw: [200.0, 400.0],
            w_nas: 0.88,
            nas_zero_hz: 1650.0,
            w_lat: 0.0,
            trans_sec: 0.032,
        },
        Choseong::Mieum => KoreanOnsetSpec {
            manner: KoreanConsonantManner::Nasal,
            ipa: "m",
            closure_sec: 0.0,
            burst_sec: 0.0,
            vot_sec: 0.0,
            fric_sec: 0.0,
            hold_sec: 0.060,
            burst_amp: 0.0,
            fric_amp: 0.0,
            ah_level: 0.0,
            breathy_ah: 0.0,
            oq_override: None,
            tilt_db_offset: 0.0,
            rd_offset: 0.0,
            f0_onset_st: -1.2,
            voiced_intervocalic: true,
            locus_female: [290.0, 1120.0, 2560.0, 3920.0],
            bp: [300.0, 2000.0],
            peaks: [280.0, 1100.0],
            bw: [200.0, 400.0],
            w_nas: 0.90,
            nas_zero_hz: 1120.0,
            w_lat: 0.0,
            trans_sec: 0.034,
        },
        // --- LIQUID ㄹ (geminate lateral [l] after coda ㄹ, otherwise alveolar flap [ɾ]) ---
        Choseong::Rieul => {
            if after_rieul_coda {
                KoreanOnsetSpec {
                    manner: KoreanConsonantManner::LiquidLateral,
                    ipa: "l",
                    closure_sec: 0.0,
                    burst_sec: 0.0,
                    vot_sec: 0.0,
                    fric_sec: 0.0,
                    hold_sec: 0.056,
                    burst_amp: 0.0,
                    fric_amp: 0.0,
                    ah_level: 0.0,
                    breathy_ah: 0.0,
                    oq_override: None,
                    tilt_db_offset: 0.0,
                    rd_offset: 0.0,
                    f0_onset_st: -1.0,
                    voiced_intervocalic: true,
                    locus_female: [360.0, 1480.0, 2860.0, 4020.0],
                    bp: [300.0, 2500.0],
                    peaks: [360.0, 1480.0],
                    bw: [200.0, 400.0],
                    w_nas: 0.0,
                    nas_zero_hz: 0.0,
                    w_lat: 0.85,
                    trans_sec: 0.032,
                }
            } else {
                KoreanOnsetSpec {
                    manner: KoreanConsonantManner::LiquidFlap,
                    ipa: "ɾ",
                    closure_sec: 0.0,
                    burst_sec: 0.0,
                    vot_sec: 0.0,
                    fric_sec: 0.0,
                    hold_sec: 0.026,
                    burst_amp: 0.0,
                    fric_amp: 0.0,
                    ah_level: 0.0,
                    breathy_ah: 0.0,
                    oq_override: None,
                    tilt_db_offset: 0.0,
                    rd_offset: 0.0,
                    f0_onset_st: -1.0,
                    voiced_intervocalic: true,
                    locus_female: [360.0, 1680.0, 2760.0, 4020.0],
                    bp: [300.0, 2500.0],
                    peaks: [360.0, 1680.0],
                    bw: [200.0, 400.0],
                    w_nas: 0.0,
                    nas_zero_hz: 0.0,
                    w_lat: 0.0,
                    trans_sec: 0.024,
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KoreanCodaSpec {
    pub ipa: &'static str,
    pub is_unreleased_stop: bool,
    pub trans_sec: f64,
    pub hold_sec: f64,
    pub locus_female: FormantQuad,
    pub w_nas: f64,
    pub nas_zero_hz: f64,
    pub w_lat: f64,
}

/// Resolve acoustic specification for one of the 7 neutralized Korean codas (ㄱ, ㄴ, ㄷ, ㄹ, ㅁ, ㅂ, ㅇ).
pub fn korean_coda_spec(jong: Jongseong) -> Option<KoreanCodaSpec> {
    match jong.neutralize() {
        Jongseong::None => None,
        Jongseong::Giyeok => Some(KoreanCodaSpec {
            ipa: "k̚",
            is_unreleased_stop: true,
            trans_sec: 0.028,
            hold_sec: 0.048,
            locus_female: [285.0, 1720.0, 2260.0, 3960.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
        }),
        Jongseong::Digeut => Some(KoreanCodaSpec {
            ipa: "t̚",
            is_unreleased_stop: true,
            trans_sec: 0.028,
            hold_sec: 0.046,
            locus_female: [275.0, 1900.0, 2960.0, 4060.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
        }),
        Jongseong::Bieup => Some(KoreanCodaSpec {
            ipa: "p̚",
            is_unreleased_stop: true,
            trans_sec: 0.028,
            hold_sec: 0.050,
            locus_female: [250.0, 930.0, 2550.0, 3900.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.0,
        }),
        Jongseong::Nieun => Some(KoreanCodaSpec {
            ipa: "n",
            is_unreleased_stop: false,
            trans_sec: 0.024,
            hold_sec: 0.064,
            locus_female: [315.0, 1860.0, 2940.0, 4050.0],
            w_nas: 0.88,
            nas_zero_hz: 1650.0,
            w_lat: 0.0,
        }),
        Jongseong::Mieum => Some(KoreanCodaSpec {
            ipa: "m",
            is_unreleased_stop: false,
            trans_sec: 0.024,
            hold_sec: 0.068,
            locus_female: [290.0, 1120.0, 2560.0, 3920.0],
            w_nas: 0.90,
            nas_zero_hz: 1120.0,
            w_lat: 0.0,
        }),
        Jongseong::Ieung => Some(KoreanCodaSpec {
            ipa: "ŋ",
            is_unreleased_stop: false,
            trans_sec: 0.026,
            hold_sec: 0.070,
            locus_female: [340.0, 1560.0, 2540.0, 3960.0],
            w_nas: 0.90,
            nas_zero_hz: 2450.0,
            w_lat: 0.0,
        }),
        Jongseong::Rieul => Some(KoreanCodaSpec {
            ipa: "l",
            is_unreleased_stop: false,
            trans_sec: 0.026,
            hold_sec: 0.064,
            locus_female: [360.0, 1480.0, 2860.0, 4020.0],
            w_nas: 0.0,
            nas_zero_hz: 0.0,
            w_lat: 0.85,
        }),
        _ => None,
    }
}
