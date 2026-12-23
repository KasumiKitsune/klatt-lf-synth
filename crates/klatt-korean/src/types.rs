//! Core types for `klatt-korean`.

use klatt_types::{
    GroundTruth, PhoneticsVoice, SpanProsodyContext, SynthesisPlan, VowelFormantShift,
};
use serde::{Deserialize, Serialize};

pub type FormantQuad = [f64; 4];

/// 19 modern Hangul initial consonants (초성, choseong), in Unicode U+1100..=U+1112 order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choseong {
    Giyeok,      // ㄱ
    SsangGiyeok, // ㄲ
    Nieun,       // ㄴ
    Digeut,      // ㄷ
    SsangDigeut, // ㄸ
    Rieul,       // ㄹ
    Mieum,       // ㅁ
    Bieup,       // ㅂ
    SsangBieup,  // ㅃ
    Siot,        // ㅅ
    SsangSiot,   // ㅆ
    Ieung,       // ㅇ (null onset)
    Jieut,       // ㅈ
    SsangJieut,  // ㅉ
    Chieut,      // ㅊ
    Kieuk,       // ㅋ
    Tieut,       // ㅌ
    Pieup,       // ㅍ
    Hieut,       // ㅎ
}

impl Choseong {
    pub const ALL: [Self; 19] = [
        Self::Giyeok,
        Self::SsangGiyeok,
        Self::Nieun,
        Self::Digeut,
        Self::SsangDigeut,
        Self::Rieul,
        Self::Mieum,
        Self::Bieup,
        Self::SsangBieup,
        Self::Siot,
        Self::SsangSiot,
        Self::Ieung,
        Self::Jieut,
        Self::SsangJieut,
        Self::Chieut,
        Self::Kieuk,
        Self::Tieut,
        Self::Pieup,
        Self::Hieut,
    ];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn jamo_char(self) -> char {
        match self {
            Self::Giyeok => 'ㄱ',
            Self::SsangGiyeok => 'ㄲ',
            Self::Nieun => 'ㄴ',
            Self::Digeut => 'ㄷ',
            Self::SsangDigeut => 'ㄸ',
            Self::Rieul => 'ㄹ',
            Self::Mieum => 'ㅁ',
            Self::Bieup => 'ㅂ',
            Self::SsangBieup => 'ㅃ',
            Self::Siot => 'ㅅ',
            Self::SsangSiot => 'ㅆ',
            Self::Ieung => 'ㅇ',
            Self::Jieut => 'ㅈ',
            Self::SsangJieut => 'ㅉ',
            Self::Chieut => 'ㅊ',
            Self::Kieuk => 'ㅋ',
            Self::Tieut => 'ㅌ',
            Self::Pieup => 'ㅍ',
            Self::Hieut => 'ㅎ',
        }
    }

    pub fn from_compat_jamo(ch: char) -> Option<Self> {
        match ch {
            'ㄱ' => Some(Self::Giyeok),
            'ㄲ' => Some(Self::SsangGiyeok),
            'ㄴ' => Some(Self::Nieun),
            'ㄷ' => Some(Self::Digeut),
            'ㄸ' => Some(Self::SsangDigeut),
            'ㄹ' => Some(Self::Rieul),
            'ㅁ' => Some(Self::Mieum),
            'ㅂ' => Some(Self::Bieup),
            'ㅃ' => Some(Self::SsangBieup),
            'ㅅ' => Some(Self::Siot),
            'ㅆ' => Some(Self::SsangSiot),
            'ㅇ' => Some(Self::Ieung),
            'ㅈ' => Some(Self::Jieut),
            'ㅉ' => Some(Self::SsangJieut),
            'ㅊ' => Some(Self::Chieut),
            'ㅋ' => Some(Self::Kieuk),
            'ㅌ' => Some(Self::Tieut),
            'ㅍ' => Some(Self::Pieup),
            'ㅎ' => Some(Self::Hieut),
            _ => None,
        }
    }

    /// True if this onset triggers a High (H-H-L-H) initial Accentual Phrase tone in Seoul Korean.
    pub fn triggers_high_ap_tone(self) -> bool {
        matches!(
            self,
            Self::Kieuk
                | Self::Tieut
                | Self::Pieup
                | Self::Chieut
                | Self::SsangGiyeok
                | Self::SsangDigeut
                | Self::SsangBieup
                | Self::SsangSiot
                | Self::SsangJieut
                | Self::Siot
                | Self::Hieut
        )
    }

    pub fn is_lenis_stop_or_affricate(self) -> bool {
        matches!(
            self,
            Self::Giyeok | Self::Digeut | Self::Bieup | Self::Jieut
        )
    }

    pub fn is_aspirated(self) -> bool {
        matches!(self, Self::Kieuk | Self::Tieut | Self::Pieup | Self::Chieut)
    }

    pub fn is_tense(self) -> bool {
        matches!(
            self,
            Self::SsangGiyeok
                | Self::SsangDigeut
                | Self::SsangBieup
                | Self::SsangSiot
                | Self::SsangJieut
        )
    }

    pub fn tensify(self) -> Self {
        match self {
            Self::Giyeok => Self::SsangGiyeok,
            Self::Digeut => Self::SsangDigeut,
            Self::Bieup => Self::SsangBieup,
            Self::Siot => Self::SsangSiot,
            Self::Jieut => Self::SsangJieut,
            other => other,
        }
    }

    pub fn aspirate(self) -> Option<Self> {
        match self {
            Self::Giyeok => Some(Self::Kieuk),
            Self::Digeut => Some(Self::Tieut),
            Self::Bieup => Some(Self::Pieup),
            Self::Jieut => Some(Self::Chieut),
            _ => None,
        }
    }

    pub fn romanize(self, intervocalic: bool) -> &'static str {
        match self {
            Self::Giyeok => "g",
            Self::SsangGiyeok => "kk",
            Self::Nieun => "n",
            Self::Digeut => "d",
            Self::SsangDigeut => "tt",
            Self::Rieul => {
                if intervocalic {
                    "r"
                } else {
                    "r"
                }
            }
            Self::Mieum => "m",
            Self::Bieup => "b",
            Self::SsangBieup => "pp",
            Self::Siot => "s",
            Self::SsangSiot => "ss",
            Self::Ieung => "",
            Self::Jieut => "j",
            Self::SsangJieut => "jj",
            Self::Chieut => "ch",
            Self::Kieuk => "k",
            Self::Tieut => "t",
            Self::Pieup => "p",
            Self::Hieut => "h",
        }
    }
}

/// 21 modern Hangul medial vowels/diphthongs (중성, jungseong), in Unicode U+1161..=U+1175 order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Jungseong {
    A,   // ㅏ
    Ae,  // ㅐ
    Ya,  // ㅑ
    Yae, // ㅒ
    Eo,  // ㅓ
    E,   // ㅔ
    Yeo, // ㅕ
    Ye,  // ㅖ
    O,   // ㅗ
    Wa,  // ㅘ
    Wae, // ㅙ
    Oe,  // ㅚ
    Yo,  // ㅛ
    U,   // ㅜ
    Wo,  // ㅝ
    We,  // ㅞ
    Wi,  // ㅟ
    Yu,  // ㅠ
    Eu,  // ㅡ
    Ui,  // ㅢ
    I,   // ㅣ
}

impl Jungseong {
    pub const ALL: [Self; 21] = [
        Self::A,
        Self::Ae,
        Self::Ya,
        Self::Yae,
        Self::Eo,
        Self::E,
        Self::Yeo,
        Self::Ye,
        Self::O,
        Self::Wa,
        Self::Wae,
        Self::Oe,
        Self::Yo,
        Self::U,
        Self::Wo,
        Self::We,
        Self::Wi,
        Self::Yu,
        Self::Eu,
        Self::Ui,
        Self::I,
    ];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn jamo_char(self) -> char {
        match self {
            Self::A => 'ㅏ',
            Self::Ae => 'ㅐ',
            Self::Ya => 'ㅑ',
            Self::Yae => 'ㅒ',
            Self::Eo => 'ㅓ',
            Self::E => 'ㅔ',
            Self::Yeo => 'ㅕ',
            Self::Ye => 'ㅖ',
            Self::O => 'ㅗ',
            Self::Wa => 'ㅘ',
            Self::Wae => 'ㅙ',
            Self::Oe => 'ㅚ',
            Self::Yo => 'ㅛ',
            Self::U => 'ㅜ',
            Self::Wo => 'ㅝ',
            Self::We => 'ㅞ',
            Self::Wi => 'ㅟ',
            Self::Yu => 'ㅠ',
            Self::Eu => 'ㅡ',
            Self::Ui => 'ㅢ',
            Self::I => 'ㅣ',
        }
    }

    pub fn from_compat_jamo(ch: char) -> Option<Self> {
        match ch {
            'ㅏ' => Some(Self::A),
            'ㅐ' => Some(Self::Ae),
            'ㅑ' => Some(Self::Ya),
            'ㅒ' => Some(Self::Yae),
            'ㅓ' => Some(Self::Eo),
            'ㅔ' => Some(Self::E),
            'ㅕ' => Some(Self::Yeo),
            'ㅖ' => Some(Self::Ye),
            'ㅗ' => Some(Self::O),
            'ㅘ' => Some(Self::Wa),
            'ㅙ' => Some(Self::Wae),
            'ㅚ' => Some(Self::Oe),
            'ㅛ' => Some(Self::Yo),
            'ㅜ' => Some(Self::U),
            'ㅝ' => Some(Self::Wo),
            'ㅞ' => Some(Self::We),
            'ㅟ' => Some(Self::Wi),
            'ㅠ' => Some(Self::Yu),
            'ㅡ' => Some(Self::Eu),
            'ㅢ' => Some(Self::Ui),
            'ㅣ' => Some(Self::I),
            _ => None,
        }
    }

    /// True if this vowel triggers palatalization of preceding ㄷ/ㅌ (ㅣ or y-glides).
    pub fn is_palatal_trigger(self) -> bool {
        matches!(
            self,
            Self::I | Self::Ya | Self::Yae | Self::Yeo | Self::Ye | Self::Yo | Self::Yu
        )
    }

    /// True if this vowel palatalizes preceding ㅅ/ㅆ to alveolo-palatal [ɕ/ɕ͈].
    pub fn palatalizes_siot(self) -> bool {
        matches!(
            self,
            Self::I | Self::Ya | Self::Yae | Self::Yeo | Self::Ye | Self::Yo | Self::Yu | Self::Wi
        )
    }

    /// True if vowel is front (palatal/front coarticulation for velars).
    pub fn is_front(self) -> bool {
        matches!(
            self,
            Self::I
                | Self::E
                | Self::Ae
                | Self::Ya
                | Self::Yae
                | Self::Yeo
                | Self::Ye
                | Self::Yo
                | Self::Yu
                | Self::Wi
                | Self::Oe
        )
    }

    pub fn romanize(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::Ae => "ae",
            Self::Ya => "ya",
            Self::Yae => "yae",
            Self::Eo => "eo",
            Self::E => "e",
            Self::Yeo => "yeo",
            Self::Ye => "ye",
            Self::O => "o",
            Self::Wa => "wa",
            Self::Wae => "wae",
            Self::Oe => "oe",
            Self::Yo => "yo",
            Self::U => "u",
            Self::Wo => "wo",
            Self::We => "we",
            Self::Wi => "wi",
            Self::Yu => "yu",
            Self::Eu => "eu",
            Self::Ui => "ui",
            Self::I => "i",
        }
    }
}

/// 28 modern Hangul final consonants (종성, jongseong), including None (index 0) and 11 double codas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Jongseong {
    None,        // 0
    Giyeok,      // 1 ㄱ
    SsangGiyeok, // 2 ㄲ
    GiyeokSiot,  // 3 ㄳ
    Nieun,       // 4 ㄴ
    NieunJieut,  // 5 ㄵ
    NieunHieut,  // 6 ㄶ
    Digeut,      // 7 ㄷ
    Rieul,       // 8 ㄹ
    RieulGiyeok, // 9 ㄺ
    RieulMieum,  // 10 ㄻ
    RieulBieup,  // 11 ㄼ
    RieulSiot,   // 12 ㄽ
    RieulTieut,  // 13 ㄾ
    RieulPieup,  // 14 ㄿ
    RieulHieut,  // 15 ㅀ
    Mieum,       // 16 ㅁ
    Bieup,       // 17 ㅂ
    BieupSiot,   // 18 ㅄ
    Siot,        // 19 ㅅ
    SsangSiot,   // 20 ㅆ
    Ieung,       // 21 ㅇ
    Jieut,       // 22 ㅈ
    Chieut,      // 23 ㅊ
    Kieuk,       // 24 ㅋ
    Tieut,       // 25 ㅌ
    Pieup,       // 26 ㅍ
    Hieut,       // 27 ㅎ
}

impl Jongseong {
    pub const ALL: [Self; 28] = [
        Self::None,
        Self::Giyeok,
        Self::SsangGiyeok,
        Self::GiyeokSiot,
        Self::Nieun,
        Self::NieunJieut,
        Self::NieunHieut,
        Self::Digeut,
        Self::Rieul,
        Self::RieulGiyeok,
        Self::RieulMieum,
        Self::RieulBieup,
        Self::RieulSiot,
        Self::RieulTieut,
        Self::RieulPieup,
        Self::RieulHieut,
        Self::Mieum,
        Self::Bieup,
        Self::BieupSiot,
        Self::Siot,
        Self::SsangSiot,
        Self::Ieung,
        Self::Jieut,
        Self::Chieut,
        Self::Kieuk,
        Self::Tieut,
        Self::Pieup,
        Self::Hieut,
    ];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_none(self) -> bool {
        matches!(self, Self::None)
    }

    /// Neutralized 7-coda representative (음절의 끝소리 규칙).
    pub fn neutralize(self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Giyeok
            | Self::SsangGiyeok
            | Self::Kieuk
            | Self::GiyeokSiot
            | Self::RieulGiyeok => Self::Giyeok,
            Self::Nieun | Self::NieunJieut | Self::NieunHieut => Self::Nieun,
            Self::Digeut
            | Self::Siot
            | Self::SsangSiot
            | Self::Jieut
            | Self::Chieut
            | Self::Tieut
            | Self::Hieut => Self::Digeut,
            Self::Rieul
            | Self::RieulBieup
            | Self::RieulSiot
            | Self::RieulTieut
            | Self::RieulHieut => Self::Rieul,
            Self::Mieum | Self::RieulMieum => Self::Mieum,
            Self::Bieup | Self::Pieup | Self::BieupSiot | Self::RieulPieup => Self::Bieup,
            Self::Ieung => Self::Ieung,
        }
    }

    /// True if this neutralized coda is one of the three unreleased obstruents (ㄱ, ㄷ, ㅂ).
    pub fn is_neutralized_obstruent(self) -> bool {
        matches!(self, Self::Giyeok | Self::Digeut | Self::Bieup)
    }

    pub fn is_sonorant_coda(self) -> bool {
        matches!(self, Self::Nieun | Self::Rieul | Self::Mieum | Self::Ieung)
    }

    /// Convert a single coda to its corresponding Choseong for liaison (연음).
    pub fn to_liaison_choseong(self) -> Option<Choseong> {
        match self {
            Self::Giyeok => Some(Choseong::Giyeok),
            Self::SsangGiyeok => Some(Choseong::SsangGiyeok),
            Self::Nieun => Some(Choseong::Nieun),
            Self::Digeut => Some(Choseong::Digeut),
            Self::Rieul => Some(Choseong::Rieul),
            Self::Mieum => Some(Choseong::Mieum),
            Self::Bieup => Some(Choseong::Bieup),
            Self::Siot => Some(Choseong::Siot),
            Self::SsangSiot => Some(Choseong::SsangSiot),
            Self::Jieut => Some(Choseong::Jieut),
            Self::Chieut => Some(Choseong::Chieut),
            Self::Kieuk => Some(Choseong::Kieuk),
            Self::Tieut => Some(Choseong::Tieut),
            Self::Pieup => Some(Choseong::Pieup),
            Self::Ieung | Self::Hieut | Self::None => None,
            _ => None,
        }
    }

    /// For a 겹받침 (double coda), returns `(kept_coda, liaised_onset)` when followed by vowel onset ㅇ.
    /// Note: `ㅅ` in `ㄳ/ㄽ/ㅄ` liaises as tense `ㅆ` per 표준발음법 §14.
    pub fn split_double_for_liaison(self) -> Option<(Self, Choseong)> {
        match self {
            Self::GiyeokSiot => Some((Self::Giyeok, Choseong::SsangSiot)),
            Self::NieunJieut => Some((Self::Nieun, Choseong::Jieut)),
            Self::RieulGiyeok => Some((Self::Rieul, Choseong::Giyeok)),
            Self::RieulMieum => Some((Self::Rieul, Choseong::Mieum)),
            Self::RieulBieup => Some((Self::Rieul, Choseong::Bieup)),
            Self::RieulSiot => Some((Self::Rieul, Choseong::SsangSiot)),
            Self::RieulTieut => Some((Self::Rieul, Choseong::Tieut)),
            Self::RieulPieup => Some((Self::Rieul, Choseong::Pieup)),
            Self::BieupSiot => Some((Self::Bieup, Choseong::SsangSiot)),
            _ => None,
        }
    }

    pub fn romanize(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Giyeok | Self::SsangGiyeok | Self::Kieuk => "k",
            Self::Nieun => "n",
            Self::Digeut
            | Self::Siot
            | Self::SsangSiot
            | Self::Jieut
            | Self::Chieut
            | Self::Tieut => "t",
            Self::Rieul => "l",
            Self::Mieum => "m",
            Self::Bieup | Self::Pieup => "p",
            Self::Ieung => "ng",
            _ => self.neutralize().romanize(),
        }
    }
}

/// Compose a modern Hangul syllable character from `(cho, jung, jong)`.
pub fn compose_hangul(cho: Choseong, jung: Jungseong, jong: Jongseong) -> char {
    let code =
        0xAC00 + (cho.index() as u32) * 588 + (jung.index() as u32) * 28 + (jong.index() as u32);
    char::from_u32(code).unwrap_or(' ')
}

/// Decompose a modern Hangul syllable character (`U+AC00..=U+D7A3`) into `(cho, jung, jong)`.
pub fn decompose_hangul(ch: char) -> Option<(Choseong, Jungseong, Jongseong)> {
    let code = ch as u32;
    if !(0xAC00..=0xD7A3).contains(&code) {
        return None;
    }
    let idx = (code - 0xAC00) as usize;
    let cho = Choseong::from_index(idx / 588)?;
    let jung = Jungseong::from_index((idx % 588) / 28)?;
    let jong = Jongseong::from_index(idx % 28)?;
    Some((cho, jung, jong))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoundaryTone {
    None,
    DeclarativeL,
    InterrogativeH,
    ContinuationLH,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoreanSyllableToken {
    pub original: String,
    pub surface: String,
    pub choseong: Choseong,
    pub jungseong: Jungseong,
    pub jongseong: Jongseong,
    pub romanized: String,
    pub ap_index: usize,
    pub pos_in_ap: usize,
    pub ap_len: usize,
    pub is_ap_initial: bool,
    pub is_ap_final: bool,
    pub is_word_initial: bool,
    pub is_word_final: bool,
    /// True if the preceding syllable ended with a voiced sound (vowel or sonorant coda)
    /// within the same AP, enabling intervocalic voicing of lenis stops/affricates and flap ㄹ.
    pub preceded_by_sonorant: bool,
    /// True if followed immediately by another syllable in the same AP (no pause/space).
    pub followed_in_ap: bool,
    /// Boundary tone if this is the final syllable before a pause or utterance end.
    pub boundary_tone: BoundaryTone,
    /// AP tone label assigned by Seoul Korean intonation model ("L", "H", "L%", "H%", "LH%").
    pub pitch_label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoreanPauseToken {
    pub punctuation: String,
    pub duration_sec: f64,
    pub is_major: bool,
    pub boundary_tone: BoundaryTone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ParsedKoreanToken {
    Syllable(KoreanSyllableToken),
    Pause(KoreanPauseToken),
}

impl ParsedKoreanToken {
    pub fn is_pause(&self) -> bool {
        matches!(self, Self::Pause(_))
    }

    pub fn is_syllable(&self) -> bool {
        matches!(self, Self::Syllable(_))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoreanCompileOverrides {
    pub lang: Option<String>,
    pub voice: Option<PhoneticsVoice>,
    pub f0_scale: Option<f64>,
    pub f0_span: Option<f64>,
    pub rd_bias: Option<f64>,
    pub vt_scale: Option<f64>,
    pub speed: Option<f64>,
    pub vot_bias_ms: Option<f64>,
    pub nasal_bias: Option<f64>,
    pub vowel_formant_shift: Option<VowelFormantShift>,
    pub noise_floor_db: Option<f64>,
    pub seed: Option<u32>,
    pub prosody_context: Option<SpanProsodyContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileKoreanMeta {
    pub lang: String,
    pub voice: PhoneticsVoice,
    pub f0_ref: f64,
    pub vt_scale: f64,
    pub speed: f64,
    pub syllable_count: usize,
    pub ap_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileKoreanResult {
    pub plan: SynthesisPlan,
    pub ground_truth: GroundTruth,
    pub tokens: Vec<ParsedKoreanToken>,
    pub meta: CompileKoreanMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoreanPresetItem {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub hangul: &'static str,
    pub romanized: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KoreanPresetGroup {
    pub group: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'static str>,
    pub items: &'static [KoreanPresetItem],
}
