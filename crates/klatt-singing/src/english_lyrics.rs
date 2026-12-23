//! English Singing Lyric Parser, Multi-Syllable `+` Continuation, Cross-Beat Liaison & Locus Helpers (`english_lyrics`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/englishLyrics.ts`.

use klatt_english::{
    english_consonant_spec, english_vowel_def, english_vowel_formant_for_gender,
    format_phone_ipa_positional, is_aspirated_onset_stop_ext, is_known_english_word,
    lookup_english_lexicon, parse_arpabet_string, parse_english_sequence, EnglishConsonantKind,
    EnglishConsonantSpec, ParsedEnglishToken, FUNCTION_WEAK_FORMS,
};
use klatt_mandarin::is_hanzi_char;
use klatt_types::VoiceGender;
use serde::{Deserialize, Serialize};

use crate::ipa_lyrics::is_universal_ipa_singing_lyric;
use crate::pitch_model::OnsetPitchCategory;
use crate::types::{SingingLanguage, SingingNote};

#[inline]
pub fn is_melisma_lyric_token(s: &str) -> bool {
    matches!(s, "-" | "~" | "ー" | "_slur_")
}

#[inline]
pub fn is_syllable_cont_token(s: &str) -> bool {
    s == "+"
}

#[inline]
pub fn is_english_closed_consonant_spec(key: &str) -> bool {
    matches!(
        key,
        "M" | "N"
            | "NG"
            | "L_CLEAR"
            | "L_DARK"
            | "R"
            | "B"
            | "D"
            | "G"
            | "V"
            | "Z"
            | "ZH"
            | "DH"
            | "JH"
            | "DX"
            | "W"
            | "Y"
    )
}

pub fn english_singing_extra_vowel(gender: VoiceGender, key: &str) -> Option<[f64; 4]> {
    match gender {
        VoiceGender::Female => match key {
            "ER_OPEN" => Some([545.0, 1455.0, 2420.0, 3860.0]),
            "AXR_OPEN" => Some([525.0, 1495.0, 2460.0, 3890.0]),
            "AX_OPEN" => Some([582.0, 1510.0, 2790.0, 3995.0]),
            "AX_LAT" => Some([472.0, 1165.0, 2830.0, 4010.0]),
            _ => None,
        },
        VoiceGender::Male => match key {
            "ER_OPEN" => Some([475.0, 1265.0, 2105.0, 3380.0]),
            "AXR_OPEN" => Some([462.0, 1310.0, 2145.0, 3405.0]),
            "AX_OPEN" => Some([508.0, 1325.0, 2465.0, 3480.0]),
            "AX_LAT" => Some([412.0, 1015.0, 2495.0, 3485.0]),
            _ => None,
        },
    }
}

fn is_bound_second_syllable(lower: &str) -> bool {
    matches!(
        lower,
        "kle"
            | "tle"
            | "ble"
            | "ple"
            | "gle"
            | "dle"
            | "fle"
            | "zle"
            | "bove"
            | "der"
            | "ter"
            | "ver"
            | "mer"
            | "ner"
            | "ber"
            | "per"
            | "mond"
            | "ning"
            | "sic"
            | "py"
            | "ty"
            | "vy"
            | "dy"
            | "ny"
            | "ly"
            | "ry"
            | "ven"
            | "gel"
    )
}

fn standalone_syllable_arpabet(lower: &str) -> Option<&'static str> {
    match lower {
        "twin" => Some("T W IH1 N"),
        "kle" => Some("K AX0 L"),
        "lit" => Some("L IH1 T"),
        "tle" => Some("DX AX0 L"),
        "ble" => Some("B AX0 L"),
        "ple" => Some("P AX0 L"),
        "gle" => Some("G AX0 L"),
        "dle" => Some("D AX0 L"),
        "fle" => Some("F AX0 L"),
        "zle" => Some("Z AX0 L"),
        "won" => Some("W AH1 N"),
        "der" => Some("D AXR0"),
        "ter" => Some("T AXR0"),
        "ver" => Some("V AXR0"),
        "mer" => Some("M AXR0"),
        "ner" => Some("N AXR0"),
        "ber" => Some("B AXR0"),
        "per" => Some("P AXR0"),
        "bove" => Some("B AH1 V"),
        "dia" => Some("D AY1"),
        "mond" => Some("M AX0 N D"),
        "ning" => Some("N IH0 NG"),
        "sic" => Some("S IH0 K"),
        "ven" => Some("V AX0 N"),
        "gel" => Some("JH AX0 L"),
        _ => None,
    }
}

fn singing_word_syllables_override(lower: &str) -> Option<&'static [&'static str]> {
    match lower {
        "twinkle" => Some(&["T W IH1 NG", "K AX0 L"]),
        "little" => Some(&["L IH1", "DX AX0 L"]),
        "wonder" => Some(&["W AH1 N", "D AXR0"]),
        "above" => Some(&["AX0", "B AH1 V"]),
        "diamond" => Some(&["D AY1", "AX0", "M AX0 N D"]),
        "beauty" => Some(&["B Y UW1", "T IY0"]),
        "heaven" => Some(&["HH EH1", "V AX0 N"]),
        "angel" => Some(&["EY1 N", "JH AX0 L"]),
        "gentle" => Some(&["JH EH1 N", "T AX0 L"]),
        "sparkle" => Some(&["S P AA1 R", "K AX0 L"]),
        "cradle" => Some(&["K R EY1", "D AX0 L"]),
        "candle" => Some(&["K AE1 N", "D AX0 L"]),
        _ => None,
    }
}

fn is_unambiguous_english_word(lower: &str) -> bool {
    matches!(
        lower,
        "the"
            | "and"
            | "are"
            | "for"
            | "not"
            | "with"
            | "what"
            | "how"
            | "who"
            | "why"
            | "when"
            | "where"
            | "all"
            | "out"
            | "up"
            | "in"
            | "on"
            | "at"
            | "by"
            | "my"
            | "sky"
            | "fly"
            | "try"
            | "cry"
            | "high"
            | "sigh"
            | "night"
            | "light"
            | "right"
            | "bright"
            | "star"
            | "stars"
            | "far"
            | "heart"
            | "world"
            | "word"
            | "bird"
            | "girl"
            | "love"
            | "above"
            | "give"
            | "live"
            | "like"
            | "time"
            | "life"
            | "shine"
            | "fine"
            | "mine"
            | "diamond"
            | "twinkle"
            | "little"
            | "wonder"
            | "dream"
            | "dreams"
            | "sweet"
            | "sing"
            | "ring"
            | "king"
            | "wing"
            | "spring"
            | "summer"
            | "morning"
            | "forever"
            | "rainbow"
            | "heaven"
            | "angel"
            | "flower"
            | "river"
            | "happy"
            | "music"
            | "beauty"
            | "clear"
            | "near"
            | "dear"
            | "hear"
            | "fear"
            | "your"
            | "our"
            | "their"
            | "this"
            | "that"
            | "from"
            | "into"
            | "over"
            | "under"
            | "never"
            | "ever"
            | "away"
            | "today"
            | "tonight"
            | "blue"
            | "true"
            | "new"
            | "now"
            | "down"
            | "town"
    )
}

fn is_weak_english_overlap_word(lower: &str) -> bool {
    matches!(
        lower,
        "i" | "a"
            | "you"
            | "me"
            | "he"
            | "she"
            | "we"
            | "so"
            | "to"
            | "do"
            | "no"
            | "go"
            | "be"
            | "song"
            | "long"
    )
}

fn is_strict_mandarin_pinyin(lower: &str) -> bool {
    if matches!(
        lower,
        "a" | "o"
            | "e"
            | "er"
            | "ai"
            | "ei"
            | "ao"
            | "ou"
            | "an"
            | "en"
            | "ang"
            | "eng"
            | "yi"
            | "ya"
            | "ye"
            | "yao"
            | "you"
            | "yan"
            | "yin"
            | "yang"
            | "ying"
            | "yong"
            | "wu"
            | "wa"
            | "wo"
            | "wai"
            | "wei"
            | "wan"
            | "wen"
            | "wang"
            | "weng"
            | "yu"
            | "yue"
            | "yuan"
            | "yun"
    ) {
        return true;
    }

    let (ini, rest) =
        if lower.starts_with("zh") || lower.starts_with("ch") || lower.starts_with("sh") {
            (&lower[..2], &lower[2..])
        } else if let Some(c0) = lower.chars().next() {
            if "bpmfdtnlgkhjqxrzcs".contains(c0) {
                (&lower[..1], &lower[1..])
            } else {
                return false;
            }
        } else {
            return false;
        };

    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_lowercase() || c == 'ü') {
        return false;
    }
    let fin = rest.replace('ü', "v");
    let f = fin.as_str();

    if "bpmf".contains(ini) {
        if ini == "f" {
            return matches!(
                f,
                "a" | "o" | "ei" | "ou" | "an" | "en" | "ang" | "eng" | "u"
            );
        }
        return matches!(
            f,
            "a" | "o"
                | "ai"
                | "ei"
                | "ao"
                | "ou"
                | "an"
                | "en"
                | "ang"
                | "eng"
                | "i"
                | "ie"
                | "iao"
                | "iu"
                | "ian"
                | "in"
                | "ing"
                | "u"
        );
    }
    if "dtnl".contains(ini) {
        return matches!(
            f,
            "a" | "e"
                | "ai"
                | "ei"
                | "ao"
                | "ou"
                | "an"
                | "en"
                | "ang"
                | "eng"
                | "ong"
                | "i"
                | "ia"
                | "ie"
                | "iao"
                | "iu"
                | "ian"
                | "in"
                | "iang"
                | "ing"
                | "u"
                | "uo"
                | "ui"
                | "uan"
                | "un"
                | "v"
                | "ve"
                | "ue"
        );
    }
    if "gkh".contains(ini) {
        return matches!(
            f,
            "a" | "e"
                | "ai"
                | "ei"
                | "ao"
                | "ou"
                | "an"
                | "en"
                | "ang"
                | "eng"
                | "ong"
                | "u"
                | "ua"
                | "uo"
                | "uai"
                | "ui"
                | "uan"
                | "un"
                | "uang"
        );
    }
    if "jqx".contains(ini) {
        return matches!(
            f,
            "i" | "ia"
                | "ie"
                | "iao"
                | "iu"
                | "ian"
                | "in"
                | "iang"
                | "ing"
                | "iong"
                | "u"
                | "ue"
                | "uan"
                | "un"
                | "v"
                | "ve"
        );
    }
    if ini == "r" {
        return matches!(
            f,
            "e" | "i"
                | "ao"
                | "ou"
                | "an"
                | "en"
                | "ang"
                | "eng"
                | "ong"
                | "u"
                | "ua"
                | "uo"
                | "ui"
                | "uan"
                | "un"
        );
    }
    matches!(
        f,
        "a" | "e"
            | "i"
            | "ai"
            | "ei"
            | "ao"
            | "ou"
            | "an"
            | "en"
            | "ang"
            | "eng"
            | "ong"
            | "u"
            | "ua"
            | "uo"
            | "uai"
            | "ui"
            | "uan"
            | "un"
            | "uang"
    )
}

fn is_strict_japanese_romaji(lower: &str) -> bool {
    if lower.is_empty() || !lower.is_ascii() {
        return false;
    }
    let bytes = lower.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let rem = &lower[pos..];
        if matches!(bytes[pos], b'a' | b'i' | b'u' | b'e' | b'o') {
            pos += 1;
            continue;
        }
        if bytes[pos] == b'n' {
            let next_is_vy = pos + 1 < bytes.len()
                && matches!(bytes[pos + 1], b'a' | b'i' | b'u' | b'e' | b'o' | b'y');
            if !next_is_vy {
                pos += 1;
                continue;
            }
        }
        let cons_len = if rem.starts_with("sh")
            || rem.starts_with("ch")
            || rem.starts_with("ts")
            || (bytes.len() >= pos + 2
                && matches!(
                    bytes[pos],
                    b'k' | b'g' | b'n' | b'h' | b'b' | b'p' | b'm' | b'r'
                )
                && bytes[pos + 1] == b'y')
        {
            2
        } else if matches!(
            bytes[pos],
            b'k' | b's'
                | b't'
                | b'n'
                | b'h'
                | b'm'
                | b'y'
                | b'r'
                | b'w'
                | b'g'
                | b'z'
                | b'd'
                | b'b'
                | b'p'
                | b'j'
                | b'f'
        ) {
            1
        } else {
            return false;
        };
        if pos + cons_len >= bytes.len()
            || !matches!(bytes[pos + cons_len], b'a' | b'i' | b'u' | b'e' | b'o')
        {
            return false;
        }
        pos += cons_len + 1;
    }
    true
}

fn has_distinctive_english_orthography(lower: &str) -> bool {
    if is_unambiguous_english_word(lower) || is_bound_second_syllable(lower) {
        return true;
    }
    const ONSET_PREFIXES: &[&str] = &[
        "str", "spr", "spl", "skr", "skw", "thr", "shr", "st", "sk", "sp", "tw", "dw", "kw", "pl",
        "pr", "bl", "br", "tr", "dr", "kl", "kr", "gl", "gr", "fl", "fr", "sw", "sl", "sm", "sn",
        "cl", "cr", "wh", "th", "kn", "wr", "ph",
    ];
    if ONSET_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    if ["gh", "ck", "dg", "th", "wh", "ph"]
        .iter()
        .any(|sub| lower.contains(sub))
    {
        return true;
    }
    if [
        "le", "ve", "ce", "se", "ze", "ge", "re", "ke", "te", "pe", "be",
    ]
    .iter()
    .any(|suf| lower.ends_with(suf))
        && !matches!(lower, "re" | "se" | "te" | "ke" | "ge" | "be")
    {
        return true;
    }
    if let Some(last_ch) = lower.chars().last() {
        if "bcdfklmpstvwxz".contains(last_ch) {
            return true;
        }
    }
    lower.ends_with('r') && lower != "er"
}

fn is_arpabet_lyric_string(raw: &str) -> bool {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    let has_stressed_vowel = parts.iter().any(|p| {
        let b = p.as_bytes();
        (3..=4).contains(&b.len())
            && matches!(b[b.len() - 1], b'0' | b'1' | b'2')
            && b[..b.len() - 1].iter().all(|c| c.is_ascii_uppercase())
    });
    if has_stressed_vowel {
        return true;
    }
    if parts.len() >= 2
        && parts.iter().all(|p| {
            let b = p.as_bytes();
            !b.is_empty()
                && b.iter().enumerate().all(|(idx, &c)| {
                    c.is_ascii_uppercase()
                        || c == b'_'
                        || (idx + 1 == b.len() && matches!(c, b'0' | b'1' | b'2'))
                })
        })
    {
        return true;
    }
    false
}

#[inline]
fn has_kana_char(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{3040}'..='\u{309F}').contains(&c)
            || ('\u{30A0}'..='\u{30FF}').contains(&c)
            || c == 'ー'
    })
}

#[inline]
fn has_en_ipa_char(s: &str) -> bool {
    s.chars()
        .any(|c| "ʃʒθðŋɹɻɫɪɛæɑɒɔʊʌɐəɜɚɝɨˈˌːʰɡɾ".contains(c))
}

fn strip_outer_non_word_chars(raw: &str) -> String {
    let keep = |c: char| c.is_ascii_alphanumeric() || c == 'ü' || c == 'Ü' || c == '\'';
    raw.trim_matches(|c: char| !keep(c)).to_string()
}

/// Auto-detect `'zh' | 'ja' | 'en' | 'ipa'` from score note lyrics.
pub fn detect_singing_language(notes: &[SingingNote]) -> SingingLanguage {
    if notes.iter().any(|n| {
        n.lyric
            .as_deref()
            .unwrap_or("")
            .chars()
            .any(klatt_korean::is_korean_char)
    }) {
        return SingingLanguage::Ko;
    }
    let mut saw_kana = false;
    let mut saw_hanzi = false;
    let mut saw_universal_ipa = false;
    let mut saw_english_phonetic = false;
    let mut saw_non_phonetic_word = false;

    // Scan ALL notes first so Kanji-initial Japanese scores (`桜 の 花`) still detect `Ja`.
    for nt in notes {
        let lyr = nt.lyric.as_deref().unwrap_or("").trim();
        if lyr.is_empty() || is_melisma_lyric_token(lyr) {
            continue;
        }
        let low = lyr.to_ascii_lowercase();
        if matches!(low.as_str(), "r" | "rest" | "sil" | "br" | "breath") {
            continue;
        }
        if has_kana_char(lyr) {
            saw_kana = true;
            continue;
        }
        if lyr.chars().any(is_hanzi_char) {
            saw_hanzi = true;
            continue;
        }
        if is_syllable_cont_token(lyr) {
            continue;
        }
        if is_universal_ipa_singing_lyric(lyr) {
            saw_universal_ipa = true;
            continue;
        }
        if (lyr.starts_with('/') && lyr.ends_with('/') && lyr.len() > 2)
            || (lyr.starts_with('[') && lyr.ends_with(']') && lyr.len() > 2)
            || has_en_ipa_char(lyr)
            || is_arpabet_lyric_string(lyr)
        {
            saw_english_phonetic = true;
            continue;
        }
        saw_non_phonetic_word = true;
    }

    if saw_kana {
        return SingingLanguage::Ja;
    }
    if saw_hanzi {
        return SingingLanguage::Zh;
    }
    if saw_universal_ipa && !saw_non_phonetic_word {
        return SingingLanguage::Ipa;
    }
    if saw_english_phonetic && !saw_non_phonetic_word {
        return SingingLanguage::En;
    }
    if notes
        .iter()
        .any(|nt| is_syllable_cont_token(nt.lyric.as_deref().unwrap_or("").trim()))
    {
        return if saw_universal_ipa && !saw_non_phonetic_word {
            SingingLanguage::Ipa
        } else {
            SingingLanguage::En
        };
    }
    if saw_english_phonetic {
        return SingingLanguage::En;
    }

    let mut en_strong = 0i32;
    let mut en_weak = 0i32;
    let mut zh_strong = 0i32;
    let mut ja_strong = 0i32;
    let mut has_uppercase_pronoun_i = false;

    for nt in notes {
        let raw = nt.lyric.as_deref().unwrap_or("").trim();
        if raw.is_empty()
            || is_melisma_lyric_token(raw)
            || is_syllable_cont_token(raw)
            || is_universal_ipa_singing_lyric(raw)
        {
            continue;
        }
        let stripped = strip_outer_non_word_chars(raw);
        if stripped.is_empty() {
            continue;
        }
        let lower = stripped.to_lowercase();
        if matches!(lower.as_str(), "r" | "rest" | "sil" | "br" | "breath") {
            continue;
        }

        // Numbered Pinyin like "chun1", "guang1"
        if lower.len() >= 2 {
            let mut chs = lower.chars();
            let last = chs.next_back().unwrap_or(' ');
            if ('1'..='5').contains(&last) && chs.all(|c| c.is_ascii_lowercase() || c == 'ü') {
                return SingingLanguage::Zh;
            }
        }

        if stripped == "I" {
            has_uppercase_pronoun_i = true;
            en_weak += 2;
        }

        let is_zh_py = is_strict_mandarin_pinyin(&lower);
        let is_ja_rom = is_strict_japanese_romaji(&lower);
        let is_known_en = is_known_english_word(&lower);
        let is_en_distinct = has_distinctive_english_orthography(&lower)
            || (is_known_en && !is_weak_english_overlap_word(&lower) && !is_zh_py && !is_ja_rom);

        if is_en_distinct && !is_zh_py && !is_ja_rom {
            en_strong += 3;
        } else if is_en_distinct {
            en_strong += 2;
        } else if is_weak_english_overlap_word(&lower) || (is_known_en && lower.len() >= 3) {
            en_weak += 1;
        }

        if is_zh_py && !is_ja_rom && !is_unambiguous_english_word(&lower) {
            zh_strong += 3;
        } else if is_zh_py && is_ja_rom {
            zh_strong += 1;
            ja_strong += 1;
        }

        if is_ja_rom && !is_zh_py && !is_unambiguous_english_word(&lower) {
            ja_strong += 3;
        }
    }

    if en_strong > 0 && en_strong >= zh_strong && en_strong >= ja_strong {
        return SingingLanguage::En;
    }
    if en_strong == 0
        && zh_strong == 0
        && ja_strong == 0
        && (has_uppercase_pronoun_i || en_weak >= 2)
    {
        return SingingLanguage::En;
    }
    if ja_strong > zh_strong {
        return SingingLanguage::Ja;
    }
    if zh_strong > 0 {
        return SingingLanguage::Zh;
    }
    if en_weak > 0 && has_uppercase_pronoun_i {
        return SingingLanguage::En;
    }
    if saw_universal_ipa {
        return SingingLanguage::Ipa;
    }
    if ja_strong > 0 {
        SingingLanguage::Ja
    } else {
        SingingLanguage::Zh
    }
}

/// Returns `true` if a raw lyric token looks like an unambiguous English word
/// (useful for J-Pop / C-Pop per-note code-switching).
pub fn is_likely_english_code_switch_lyric(raw: &str, host_lang: SingingLanguage) -> bool {
    let s = raw.trim();
    if s.is_empty()
        || is_melisma_lyric_token(s)
        || is_syllable_cont_token(s)
        || is_universal_ipa_singing_lyric(s)
        || has_kana_char(s)
        || s.chars().any(is_hanzi_char)
    {
        return false;
    }
    if is_arpabet_lyric_string(s) {
        return true;
    }
    let stripped = strip_outer_non_word_chars(s);
    if stripped.is_empty() || !stripped.is_ascii() {
        return false;
    }
    let lower = stripped.to_ascii_lowercase();
    if matches!(lower.as_str(), "r" | "rest" | "sil" | "br" | "breath" | "q") {
        return false;
    }
    // Reject numbered Pinyin like `chun1` in Mandarin host
    if host_lang == SingingLanguage::Zh && lower.len() >= 2 {
        let last = lower.as_bytes()[lower.len() - 1];
        if (b'1'..=b'5').contains(&last)
            && lower[..lower.len() - 1]
                .chars()
                .all(|c| c.is_ascii_lowercase())
        {
            return false;
        }
    }
    let is_zh_py = is_strict_mandarin_pinyin(&lower);
    let is_ja_rom = is_strict_japanese_romaji(&lower);
    let known = is_known_english_word(&lower);
    match host_lang {
        SingingLanguage::Ja => {
            if is_unambiguous_english_word(&lower) {
                return true;
            }
            if known && !is_ja_rom && lower.len() >= 2 {
                return true;
            }
            has_distinctive_english_orthography(&lower) && !is_ja_rom && lower.len() >= 3
        }
        SingingLanguage::Zh => {
            if is_unambiguous_english_word(&lower) {
                return true;
            }
            if known && !is_zh_py && lower.len() >= 2 {
                return true;
            }
            has_distinctive_english_orthography(&lower) && !is_zh_py && lower.len() >= 3
        }
        SingingLanguage::En => true,
        SingingLanguage::Ko => true,
        SingingLanguage::Ipa => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnglishNoteKind {
    Lyric,
    Melisma,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishSingingConsonantItem {
    pub sym: String,
    pub spec_key: String,
    pub ipa: String,
    #[serde(default)]
    pub from_liaison: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnglishSingingSyllableSpec {
    pub word: String,
    pub display_text: String,
    pub phonetic_text: String,
    pub stress: u8,
    pub word_initial: bool,
    pub word_final: bool,
    pub onset: Vec<EnglishSingingConsonantItem>,
    pub nucleus: String,
    pub primary_vowel_key: String,
    pub offglide_vowel_key: Option<String>,
    pub is_diphthong: bool,
    pub is_syllabic_rhotic: bool,
    pub coda: Vec<EnglishSingingConsonantItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedEnglishNoteItem {
    pub kind: EnglishNoteKind,
    pub display_text: String,
    pub phonetic_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syllable: Option<EnglishSingingSyllableSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_continuation_plus: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liaison_event_label: Option<String>,
}

pub fn resolve_english_onset_spec_key(
    sym: &str,
    idx_in_onset: usize,
    onset_syms: &[String],
    stress: u8,
    force_asp: bool,
    word_initial: bool,
    from_liaison: bool,
) -> String {
    if matches!(sym, "P" | "T" | "K") {
        if from_liaison {
            return format!("{sym}_UNASP");
        }
        let asp = is_aspirated_onset_stop_ext(
            sym,
            idx_in_onset,
            onset_syms,
            stress,
            force_asp,
            word_initial,
        );
        return if asp {
            format!("{sym}_ASP")
        } else {
            format!("{sym}_UNASP")
        };
    }
    if sym == "L" || sym == "L_CLEAR" {
        return "L_CLEAR".to_string();
    }
    if sym == "L_DARK" {
        return if from_liaison {
            "L_CLEAR".to_string()
        } else {
            "L_DARK".to_string()
        };
    }
    if english_consonant_spec(sym).is_some() {
        sym.to_string()
    } else {
        "T_UNASP".to_string()
    }
}

pub fn resolve_english_coda_spec_key(sym: &str) -> String {
    match sym {
        "P" => "P_UNASP".to_string(),
        "T" => "T_UNASP".to_string(),
        "K" => "K_UNASP".to_string(),
        "L" | "L_DARK" | "L_CLEAR" => "L_DARK".to_string(),
        _ if english_consonant_spec(sym).is_some() => sym.to_string(),
        _ => "T_UNASP".to_string(),
    }
}

fn build_syllable_spec_from_token(
    tok: &ParsedEnglishToken,
    display_text: &str,
) -> EnglishSingingSyllableSpec {
    let onset_syms = &tok.onset;
    let force_asp_arr = &tok.onset_force_asp;
    let stress = tok.stress;
    let word_initial = tok.word_initial;
    let word_final = tok.word_final;
    let nucleus = if tok.nucleus.is_empty() {
        "AA".to_string()
    } else {
        tok.nucleus.clone()
    };

    let onset: Vec<EnglishSingingConsonantItem> = onset_syms
        .iter()
        .enumerate()
        .map(|(idx, sym)| {
            let force_asp = force_asp_arr.get(idx).copied().unwrap_or(false);
            let spec_key = resolve_english_onset_spec_key(
                sym,
                idx,
                onset_syms,
                stress,
                force_asp,
                word_initial && idx == 0,
                false,
            );
            let after_s = idx > 0 && onset_syms[idx - 1] == "S";
            let ipa = format_phone_ipa_positional(
                sym,
                "onset",
                after_s,
                stress > 0,
                word_initial && idx == 0,
                force_asp,
            );
            EnglishSingingConsonantItem {
                sym: sym.clone(),
                spec_key,
                ipa,
                from_liaison: false,
            }
        })
        .collect();

    let coda: Vec<EnglishSingingConsonantItem> = tok
        .coda
        .iter()
        .map(|raw_sym| {
            let sym = if raw_sym == "L" {
                "L_DARK".to_string()
            } else {
                raw_sym.clone()
            };
            let spec_key = resolve_english_coda_spec_key(&sym);
            let ipa = format_phone_ipa_positional(&sym, "coda", false, stress > 0, false, false);
            EnglishSingingConsonantItem {
                sym,
                spec_key,
                ipa,
                from_liaison: false,
            }
        })
        .collect();

    let v_def = english_vowel_def(&nucleus)
        .or_else(|| english_vowel_def("AA"))
        .unwrap();
    let is_diphthong = v_def.diphthong;
    let is_syllabic_rhotic = nucleus == "ER" || nucleus == "AXR";

    let (primary_vowel_key, offglide_vowel_key) = if is_diphthong {
        (format!("{nucleus}_1"), Some(format!("{nucleus}_2")))
    } else if nucleus == "ER" {
        ("ER_OPEN".to_string(), Some("ER".to_string()))
    } else if nucleus == "AXR" {
        ("AXR_OPEN".to_string(), Some("AXR".to_string()))
    } else if nucleus == "AX" {
        let before_dark_l = coda.first().is_some_and(|c| c.sym == "L_DARK");
        let pk = if before_dark_l {
            "AX_LAT"
        } else if coda.is_empty() {
            "AX_OPEN"
        } else {
            "AX"
        };
        (pk.to_string(), None)
    } else {
        (nucleus.clone(), None)
    };

    let stress_mark = match stress {
        1 => "ˈ",
        2 => "ˌ",
        _ => "",
    };
    let onset_ipa: String = onset.iter().map(|c| c.ipa.as_str()).collect();
    let coda_ipa: String = coda.iter().map(|c| c.ipa.as_str()).collect();
    let phonetic_text = format!("{stress_mark}{onset_ipa}{}{coda_ipa}", v_def.ipa);

    EnglishSingingSyllableSpec {
        word: if tok.word.is_empty() {
            display_text.to_string()
        } else {
            tok.word.clone()
        },
        display_text: display_text.to_string(),
        phonetic_text,
        stress,
        word_initial,
        word_final,
        onset,
        nucleus,
        primary_vowel_key,
        offglide_vowel_key,
        is_diphthong,
        is_syllabic_rhotic,
        coda,
    }
}

fn rebuild_syllable_phonetic_text(syl: &mut EnglishSingingSyllableSpec) {
    let v_def = english_vowel_def(&syl.nucleus)
        .or_else(|| english_vowel_def("AA"))
        .unwrap();
    let stress_mark = match syl.stress {
        1 => "ˈ",
        2 => "ˌ",
        _ => "",
    };
    let onset_ipa: String = syl.onset.iter().map(|c| c.ipa.as_str()).collect();
    let coda_ipa: String = syl.coda.iter().map(|c| c.ipa.as_str()).collect();
    syl.phonetic_text = format!("{stress_mark}{onset_ipa}{}{coda_ipa}", v_def.ipa);
}

fn fit_parsed_syllables_to_slots(
    raw_syls: &[ParsedEnglishToken],
    slot_count: usize,
) -> Vec<ParsedEnglishToken> {
    let mut syls = raw_syls.to_vec();
    if syls.len() <= slot_count || slot_count == 0 {
        return syls;
    }

    while syls.len() > slot_count {
        let mut removed = false;
        if syls.len() >= 3 {
            for k in 1..(syls.len() - 1) {
                let mid = &syls[k];
                if mid.stress == 0
                    && mid.onset.is_empty()
                    && mid.coda.is_empty()
                    && (mid.nucleus == "AX" || mid.nucleus == "IX")
                {
                    syls.remove(k);
                    removed = true;
                    break;
                }
            }
        }
        if !removed {
            break;
        }
    }

    while syls.len() > slot_count && syls.len() >= 2 {
        let can_fold = {
            let last = &syls[syls.len() - 1];
            last.onset.is_empty() && last.stress == 0
        };
        if can_fold {
            let last = syls.pop().unwrap();
            let prev = syls.last_mut().unwrap();
            if last.nucleus == "AXR" && !prev.coda.iter().any(|c| c == "R") {
                prev.coda.push("R".to_string());
            }
            prev.coda.extend(last.coda);
            prev.word_final = true;
        } else {
            break;
        }
    }

    while syls.len() > slot_count && syls.len() >= 2 {
        let last = syls.pop().unwrap();
        let prev = syls.last_mut().unwrap();
        prev.coda.extend(last.onset);
        prev.coda.extend(last.coda);
        prev.word_final = true;
    }

    syls
}

fn clean_word_surface(raw: &str) -> &str {
    raw.trim_matches(|c: char| {
        matches!(
            c,
            ',' | '.' | ';' | ':' | '!' | '?' | '\'' | '"' | '“' | '”' | '‘' | '’' | '(' | ')'
        )
    })
}

fn parse_word_into_tokens(
    raw_word: &str,
    next_word_raw: Option<&str>,
    is_bound_standalone: bool,
) -> Vec<ParsedEnglishToken> {
    let trimmed = raw_word.trim();
    if trimmed.is_empty() {
        return parse_arpabet_string("AA1", Some("ah"));
    }

    if (trimmed.starts_with('/') && trimmed.ends_with('/') && trimmed.len() > 2)
        || (trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() > 2)
        || has_en_ipa_char(trimmed)
        || is_arpabet_lyric_string(trimmed)
    {
        let direct: Vec<ParsedEnglishToken> = parse_english_sequence(trimmed)
            .into_iter()
            .filter(|t| t.kind == "syllable")
            .collect();
        if !direct.is_empty() {
            return direct;
        }
    }

    let clean = clean_word_surface(trimmed).trim_matches('-');
    let lower = clean.to_ascii_lowercase();
    if lower.is_empty() {
        let fb = if trimmed.is_empty() { "ah" } else { trimmed };
        return parse_arpabet_string("AA1", Some(fb));
    }

    if !is_bound_standalone {
        if lower == "a" {
            return parse_arpabet_string("AX0", Some(clean));
        }
        if lower == "an" {
            return parse_arpabet_string("AX0 N", Some(clean));
        }
        if lower == "the" {
            let mut next_starts_vowel = false;
            if let Some(nw) = next_word_raw {
                let nxt_clean = clean_word_surface(nw).trim_matches('-');
                if !nxt_clean.is_empty() {
                    let nxt_syls: Vec<ParsedEnglishToken> = parse_english_sequence(nxt_clean)
                        .into_iter()
                        .filter(|t| t.kind == "syllable")
                        .collect();
                    if let Some(first) = nxt_syls.first() {
                        if first.onset.is_empty() {
                            next_starts_vowel = true;
                        }
                    }
                }
            }
            return parse_arpabet_string(
                if next_starts_vowel {
                    "DH IY0"
                } else {
                    "DH AX0"
                },
                Some(clean),
            );
        }
    }

    if let Some(arpa_syls) = singing_word_syllables_override(&lower) {
        return arpa_syls
            .iter()
            .enumerate()
            .map(|(idx, arpa)| {
                let disp = if idx == 0 {
                    clean.to_string()
                } else {
                    format!("{clean}({})", idx + 1)
                };
                let mut parsed = parse_arpabet_string(arpa, Some(&disp))
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| parse_arpabet_string("AA1", Some(clean)).remove(0));
                parsed.word = clean.to_string();
                parsed.syllable_index = idx;
                parsed.word_syl_count = arpa_syls.len();
                parsed.word_initial = idx == 0;
                parsed.word_final = idx == arpa_syls.len() - 1;
                parsed
            })
            .collect();
    }

    if let Some(arpa) = standalone_syllable_arpabet(&lower) {
        return parse_arpabet_string(arpa, Some(clean));
    }

    let seq: Vec<ParsedEnglishToken> = parse_english_sequence(clean)
        .into_iter()
        .filter(|t| t.kind == "syllable")
        .collect();
    if !seq.is_empty() {
        return seq;
    }
    parse_arpabet_string("AA1", Some(clean))
}

fn is_rest_note(note: &SingingNote, parsed_midi: Option<f64>) -> bool {
    if parsed_midi.is_none() {
        return true;
    }
    let lyr = note
        .lyric
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(lyr.as_str(), "r" | "rest" | "sil")
}

fn find_next_lexical_word<'a>(
    notes: &'a [SingingNote],
    parsed_midis: &[Option<f64>],
    after_idx: usize,
) -> Option<&'a str> {
    for j in after_idx..notes.len() {
        if is_rest_note(&notes[j], parsed_midis.get(j).copied().flatten()) {
            return None;
        }
        let lyr = notes[j].lyric.as_deref().unwrap_or("").trim();
        if lyr.is_empty() || is_melisma_lyric_token(lyr) || is_syllable_cont_token(lyr) {
            continue;
        }
        return Some(lyr);
    }
    None
}

fn is_function_weak_form_word(lower: &str) -> bool {
    FUNCTION_WEAK_FORMS
        .binary_search_by_key(&lower, |&(k, _)| k)
        .is_ok()
}

fn note_effective_beats(note: &SingingNote) -> f64 {
    if let Some(b) = note.beats {
        if b.is_finite() && b > 0.0 {
            return b;
        }
    }
    if let Some(ds) = note.duration_sec {
        if ds.is_finite() && ds > 0.0 {
            return ds / 0.6;
        }
    }
    1.0
}

fn is_plain_orthographic_english_token(raw: &str) -> bool {
    !raw.is_empty()
        && !is_melisma_lyric_token(raw)
        && !is_syllable_cont_token(raw)
        && !raw.starts_with('/')
        && !raw.starts_with('[')
        && !has_en_ipa_char(raw)
        && !is_arpabet_lyric_string(raw)
}

fn group_parsed_tokens_by_word(tokens: Vec<ParsedEnglishToken>) -> Vec<Vec<ParsedEnglishToken>> {
    let mut groups: Vec<Vec<ParsedEnglishToken>> = Vec::new();
    for tok in tokens {
        if tok.kind != "syllable" {
            continue;
        }
        if tok.word_initial || groups.is_empty() {
            groups.push(vec![tok]);
        } else {
            groups.last_mut().unwrap().push(tok);
        }
    }
    groups
}

/// Build a phrase-level lookup map (`head_note_idx -> contextual ParsedEnglishToken list`)
/// across contiguous English lyric phrases so contextual heteronyms (`live/read/wind/tear/record`)
/// and duration-aware weak forms (`< 0.5` beat pickups vs sustained full vowels) work naturally in singing.
fn build_english_phrase_context_tokens(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
) -> std::collections::HashMap<usize, Vec<ParsedEnglishToken>> {
    let mut ctx_map: std::collections::HashMap<usize, Vec<ParsedEnglishToken>> =
        std::collections::HashMap::new();
    let n = notes.len();
    let mut phrase_words: Vec<(usize, String, f64)> = Vec::new();

    let flush_phrase =
        |phrase_words: &mut Vec<(usize, String, f64)>,
         ctx_map: &mut std::collections::HashMap<usize, Vec<ParsedEnglishToken>>| {
            if phrase_words.len() < 2 {
                phrase_words.clear();
                return;
            }
            let phrase_text = phrase_words
                .iter()
                .map(|(_, w, _)| w.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let parsed_groups = group_parsed_tokens_by_word(parse_english_sequence(&phrase_text));
            if parsed_groups.len() == phrase_words.len() {
                for ((head_idx, word, total_beats), syls) in phrase_words.iter().zip(parsed_groups)
                {
                    let lower = word.to_ascii_lowercase();
                    if singing_word_syllables_override(&lower).is_some()
                        || standalone_syllable_arpabet(&lower).is_some()
                    {
                        continue;
                    }
                    let is_weak_func = is_function_weak_form_word(&lower);
                    // Duration-aware weak forms:
                    // - Short pickup/function words (< 0.5 beats): keep connected weak form from clause parser.
                    // - Sustained melodic notes (>= 0.5 beats) on weak function words (other than `the`/`a`/`an`):
                    //   prefer full vowel citation pronunciation instead of reduced schwa.
                    if is_weak_func
                        && *total_beats >= 0.5
                        && !matches!(lower.as_str(), "the" | "a" | "an")
                    {
                        continue;
                    }
                    if matches!(lower.as_str(), "the" | "a" | "an") && *total_beats >= 1.5 {
                        continue;
                    }
                    if !syls.is_empty() {
                        ctx_map.insert(*head_idx, syls);
                    }
                }
            }
            phrase_words.clear();
        };

    let mut i = 0usize;
    while i < n {
        if is_rest_note(&notes[i], parsed_midis.get(i).copied().flatten()) {
            flush_phrase(&mut phrase_words, &mut ctx_map);
            i += 1;
            continue;
        }
        let raw = notes[i].lyric.as_deref().unwrap_or("").trim();
        if is_melisma_lyric_token(raw) || is_syllable_cont_token(raw) {
            i += 1;
            continue;
        }
        if !is_plain_orthographic_english_token(raw) {
            flush_phrase(&mut phrase_words, &mut ctx_map);
            i += 1;
            continue;
        }

        // Gather either `+` continuation slots OR N-note hyphenated / bound-syllable chain
        let mut total_beats = note_effective_beats(&notes[i]);
        let mut scan = i + 1;
        let mut has_plus = false;
        while scan < n && !is_rest_note(&notes[scan], parsed_midis.get(scan).copied().flatten()) {
            let sl = notes[scan].lyric.as_deref().unwrap_or("").trim();
            if is_syllable_cont_token(sl) {
                has_plus = true;
                total_beats += note_effective_beats(&notes[scan]);
                scan += 1;
            } else if is_melisma_lyric_token(sl) {
                total_beats += note_effective_beats(&notes[scan]);
                scan += 1;
            } else {
                break;
            }
        }

        let mut joined_clean = clean_word_surface(raw).trim_matches('-').to_string();
        if !has_plus {
            let mut prev_raw = raw;
            let mut chain_len = 1usize;
            while scan < n && !is_rest_note(&notes[scan], parsed_midis.get(scan).copied().flatten())
            {
                let next_raw = notes[scan].lyric.as_deref().unwrap_or("").trim();
                if !is_plain_orthographic_english_token(next_raw) {
                    break;
                }
                let has_hyphen = prev_raw.ends_with('-') || next_raw.starts_with('-');
                let c_next = clean_word_surface(next_raw).trim_matches('-');
                let candidate = format!(
                    "{}{}",
                    joined_clean.to_ascii_lowercase(),
                    c_next.to_ascii_lowercase()
                );
                let can_join = !joined_clean.is_empty()
                    && !c_next.is_empty()
                    && (has_hyphen
                        || (chain_len == 1
                            && is_bound_second_syllable(&c_next.to_ascii_lowercase())
                            && (singing_word_syllables_override(&candidate).is_some()
                                || lookup_english_lexicon(&candidate).is_some())));
                if !can_join {
                    break;
                }
                joined_clean.push_str(c_next);
                total_beats += note_effective_beats(&notes[scan]);
                prev_raw = next_raw;
                chain_len += 1;
                scan += 1;
                while scan < n
                    && !is_rest_note(&notes[scan], parsed_midis.get(scan).copied().flatten())
                    && is_melisma_lyric_token(notes[scan].lyric.as_deref().unwrap_or("").trim())
                {
                    total_beats += note_effective_beats(&notes[scan]);
                    scan += 1;
                }
            }
        }

        if !joined_clean.is_empty()
            && joined_clean
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == '\'')
        {
            phrase_words.push((i, joined_clean, total_beats));
        } else {
            flush_phrase(&mut phrase_words, &mut ctx_map);
        }
        i = scan;
    }
    flush_phrase(&mut phrase_words, &mut ctx_map);
    ctx_map
}

pub fn resolve_english_note_lyrics(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
) -> Vec<ResolvedEnglishNoteItem> {
    let n = notes.len();
    let mut out: Vec<Option<ResolvedEnglishNoteItem>> = vec![None; n];
    let phrase_ctx = build_english_phrase_context_tokens(notes, parsed_midis);

    let mut i = 0usize;
    while i < n {
        let note = &notes[i];
        let midi = parsed_midis.get(i).copied().flatten();
        let raw_lyric = note.lyric.as_deref().unwrap_or("").trim();

        if is_rest_note(note, midi) {
            out[i] = Some(ResolvedEnglishNoteItem {
                kind: EnglishNoteKind::Rest,
                display_text: if note.breath.unwrap_or(false) {
                    "breath".to_string()
                } else {
                    String::new()
                },
                phonetic_text: String::new(),
                syllable: None,
                is_continuation_plus: None,
                liaison_event_label: None,
            });
            i += 1;
            continue;
        }

        if is_melisma_lyric_token(raw_lyric) {
            out[i] = Some(ResolvedEnglishNoteItem {
                kind: EnglishNoteKind::Melisma,
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                syllable: None,
                is_continuation_plus: None,
                liaison_event_label: None,
            });
            i += 1;
            continue;
        }

        if is_syllable_cont_token(raw_lyric) {
            out[i] = Some(ResolvedEnglishNoteItem {
                kind: EnglishNoteKind::Melisma,
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                syllable: None,
                is_continuation_plus: Some(true),
                liaison_event_label: None,
            });
            i += 1;
            continue;
        }

        let mut slot_note_indices = vec![i];
        let mut scan = i + 1;
        while scan < n {
            if is_rest_note(&notes[scan], parsed_midis.get(scan).copied().flatten()) {
                break;
            }
            let scan_lyr = notes[scan].lyric.as_deref().unwrap_or("").trim();
            if is_syllable_cont_token(scan_lyr) {
                slot_note_indices.push(scan);
                scan += 1;
            } else if is_melisma_lyric_token(scan_lyr) {
                out[scan] = Some(ResolvedEnglishNoteItem {
                    kind: EnglishNoteKind::Melisma,
                    display_text: "-".to_string(),
                    phonetic_text: "-".to_string(),
                    syllable: None,
                    is_continuation_plus: None,
                    liaison_event_label: None,
                });
                scan += 1;
            } else {
                break;
            }
        }

        // Generalize N-note hyphenated chains (`beau-ti-ful`, `for-ev-er`, `di-a-mond`)
        // as well as 2-note bound-syllable joins (`twin` + `kle`)
        if slot_note_indices.len() == 1
            && scan < n
            && !is_rest_note(&notes[scan], parsed_midis.get(scan).copied().flatten())
            && is_plain_orthographic_english_token(raw_lyric)
        {
            let mut split_note_indices: Vec<usize> = vec![i];
            let mut disp_parts: Vec<&str> = vec![{
                let s = clean_word_surface(raw_lyric);
                if s.is_empty() {
                    raw_lyric
                } else {
                    s
                }
            }];
            let mut joined = clean_word_surface(raw_lyric)
                .trim_matches('-')
                .to_ascii_lowercase();
            let mut prev_raw = raw_lyric;
            let mut chain_scan = scan;
            let mut trailing_melismas: Vec<usize> = Vec::new();

            while chain_scan < n
                && !is_rest_note(
                    &notes[chain_scan],
                    parsed_midis.get(chain_scan).copied().flatten(),
                )
            {
                let next_raw = notes[chain_scan].lyric.as_deref().unwrap_or("").trim();
                if !is_plain_orthographic_english_token(next_raw) {
                    break;
                }
                let has_explicit_hyphen = prev_raw.ends_with('-') || next_raw.starts_with('-');
                let c_next = clean_word_surface(next_raw)
                    .trim_matches('-')
                    .to_ascii_lowercase();
                let candidate = format!("{joined}{c_next}");
                let is_known_split = !joined.is_empty()
                    && !c_next.is_empty()
                    && (has_explicit_hyphen
                        || (split_note_indices.len() == 1
                            && is_bound_second_syllable(&c_next)
                            && (singing_word_syllables_override(&candidate).is_some()
                                || lookup_english_lexicon(&candidate).is_some())));
                if !is_known_split {
                    break;
                }
                split_note_indices.push(chain_scan);
                let disp_s = clean_word_surface(next_raw);
                disp_parts.push(if disp_s.is_empty() { next_raw } else { disp_s });
                joined = candidate;
                prev_raw = next_raw;
                chain_scan += 1;

                // Absorb any melisma notes immediately following this syllable before checking next hyphenated piece
                while chain_scan < n
                    && !is_rest_note(
                        &notes[chain_scan],
                        parsed_midis.get(chain_scan).copied().flatten(),
                    )
                {
                    let l_after = notes[chain_scan].lyric.as_deref().unwrap_or("").trim();
                    if is_melisma_lyric_token(l_after) {
                        trailing_melismas.push(chain_scan);
                        chain_scan += 1;
                    } else {
                        break;
                    }
                }
            }

            if split_note_indices.len() >= 2 {
                for m_idx in trailing_melismas {
                    out[m_idx] = Some(ResolvedEnglishNoteItem {
                        kind: EnglishNoteKind::Melisma,
                        display_text: "-".to_string(),
                        phonetic_text: "-".to_string(),
                        syllable: None,
                        is_continuation_plus: None,
                        liaison_event_label: None,
                    });
                }
                let next_word_after_chain = find_next_lexical_word(notes, parsed_midis, chain_scan);
                let raw_tokens = if let Some(ctx_toks) = phrase_ctx.get(&i) {
                    ctx_toks.clone()
                } else {
                    parse_word_into_tokens(&joined, next_word_after_chain, false)
                };
                let fitted = fit_parsed_syllables_to_slots(&raw_tokens, split_note_indices.len());
                let last_real_idx = fitted.len().min(split_note_indices.len()).saturating_sub(1);

                for (s_idx, &n_idx) in split_note_indices.iter().enumerate() {
                    let p_tok = &fitted[s_idx.min(fitted.len() - 1)];
                    let disp = disp_parts[s_idx];
                    let mut syl_spec = build_syllable_spec_from_token(p_tok, disp);
                    syl_spec.word_initial = s_idx == 0;
                    syl_spec.word_final = s_idx == last_real_idx;
                    let phon = syl_spec.phonetic_text.clone();
                    out[n_idx] = Some(ResolvedEnglishNoteItem {
                        kind: EnglishNoteKind::Lyric,
                        display_text: disp.to_string(),
                        phonetic_text: phon,
                        syllable: Some(syl_spec),
                        is_continuation_plus: None,
                        liaison_event_label: None,
                    });
                }
                i = chain_scan;
                continue;
            }
        }

        let next_word_after = find_next_lexical_word(notes, parsed_midis, scan);
        let eff_lyric = if raw_lyric.is_empty() {
            "ah"
        } else {
            raw_lyric
        };
        let word_beats: f64 = slot_note_indices
            .iter()
            .map(|&idx| note_effective_beats(&notes[idx]))
            .sum();
        let raw_tokens = if let Some(ctx_toks) = phrase_ctx.get(&i) {
            ctx_toks.clone()
        } else {
            let clean_low = clean_word_surface(eff_lyric)
                .trim_matches('-')
                .to_ascii_lowercase();
            // On long sustained notes (>= 1.5 beats), keep full citation vowels for `a`/`an`/`the`
            // instead of overly weak unstressed schwa `AX0`.
            if word_beats >= 1.5 && matches!(clean_low.as_str(), "a" | "an" | "the") {
                let strong_arpa = match clean_low.as_str() {
                    "a" => "EY1",
                    "an" => "AE1 N",
                    _ => "DH IY1",
                };
                parse_arpabet_string(strong_arpa, Some(clean_word_surface(eff_lyric)))
            } else {
                parse_word_into_tokens(eff_lyric, next_word_after, false)
            }
        };
        let fitted = fit_parsed_syllables_to_slots(&raw_tokens, slot_note_indices.len());
        let clean_head_ref = clean_word_surface(raw_lyric);
        let clean_disp_head = if !clean_head_ref.is_empty() {
            clean_head_ref
        } else if !raw_lyric.is_empty() {
            raw_lyric
        } else {
            "ah"
        };
        let last_real_syl_idx = fitted.len().min(slot_note_indices.len()).saturating_sub(1);

        for (s_idx, &n_idx) in slot_note_indices.iter().enumerate() {
            if s_idx < fitted.len() {
                let p_tok = &fitted[s_idx];
                let disp = if s_idx == 0 {
                    clean_disp_head.to_string()
                } else {
                    format!("{clean_disp_head}({})", s_idx + 1)
                };
                let mut syl_spec = build_syllable_spec_from_token(p_tok, &disp);
                syl_spec.word_initial = s_idx == 0;
                syl_spec.word_final = s_idx == last_real_syl_idx;
                let phon = syl_spec.phonetic_text.clone();
                out[n_idx] = Some(ResolvedEnglishNoteItem {
                    kind: EnglishNoteKind::Lyric,
                    display_text: disp,
                    phonetic_text: phon,
                    syllable: Some(syl_spec),
                    is_continuation_plus: Some(s_idx > 0),
                    liaison_event_label: None,
                });
            } else {
                out[n_idx] = Some(ResolvedEnglishNoteItem {
                    kind: EnglishNoteKind::Melisma,
                    display_text: "-".to_string(),
                    phonetic_text: "-".to_string(),
                    syllable: None,
                    is_continuation_plus: Some(true),
                    liaison_event_label: None,
                });
            }
        }

        i = scan;
    }

    out.into_iter()
        .map(|opt| {
            opt.unwrap_or(ResolvedEnglishNoteItem {
                kind: EnglishNoteKind::Rest,
                display_text: String::new(),
                phonetic_text: String::new(),
                syllable: None,
                is_continuation_plus: None,
                liaison_event_label: None,
            })
        })
        .collect()
}

pub fn apply_english_cross_beat_liaison(
    resolved: &mut [ResolvedEnglishNoteItem],
    legato_flags: &[bool],
) {
    if resolved.len() < 2 {
        return;
    }
    let len = resolved.len();
    for i in 0..(len - 1) {
        if resolved[i].kind != EnglishNoteKind::Lyric || resolved[i].syllable.is_none() {
            continue;
        }
        let mut tail_note_idx = i;
        while tail_note_idx + 1 < len
            && resolved[tail_note_idx + 1].kind == EnglishNoteKind::Melisma
        {
            tail_note_idx += 1;
        }
        let next_idx = tail_note_idx + 1;
        if next_idx >= len {
            continue;
        }
        if resolved[next_idx].kind != EnglishNoteKind::Lyric
            || resolved[next_idx].syllable.is_none()
        {
            continue;
        }
        if !legato_flags.get(next_idx).copied().unwrap_or(false) {
            continue;
        }

        let can_liaise = {
            let cur_syl = resolved[i].syllable.as_ref().unwrap();
            let nxt_syl = resolved[next_idx].syllable.as_ref().unwrap();
            !cur_syl.coda.is_empty()
                && nxt_syl.onset.is_empty()
                && cur_syl.coda.last().unwrap().sym != "NG"
        };
        if !can_liaise {
            continue;
        }

        let moved = resolved[i].syllable.as_mut().unwrap().coda.pop().unwrap();
        let cur_disp = resolved[i].display_text.clone();
        let nxt_disp = resolved[next_idx].display_text.clone();
        let nxt_stress = resolved[next_idx].syllable.as_ref().unwrap().stress;

        let onset_sym = if moved.sym == "L_DARK" {
            "L_CLEAR".to_string()
        } else {
            moved.sym.clone()
        };
        let onset_spec_key = resolve_english_onset_spec_key(
            &onset_sym,
            0,
            std::slice::from_ref(&onset_sym),
            nxt_stress,
            false,
            false,
            true,
        );
        let onset_ipa = if onset_sym == "L_CLEAR" {
            "l".to_string()
        } else if matches!(onset_sym.as_str(), "P" | "T" | "K") {
            onset_sym.to_ascii_lowercase()
        } else {
            moved.ipa.clone()
        };

        let label = format!("{cur_disp} → {nxt_disp} [{onset_ipa}] 跨拍连诵");
        {
            let nxt_syl = resolved[next_idx].syllable.as_mut().unwrap();
            nxt_syl.onset.insert(
                0,
                EnglishSingingConsonantItem {
                    sym: onset_sym,
                    spec_key: onset_spec_key,
                    ipa: onset_ipa,
                    from_liaison: true,
                },
            );
            rebuild_syllable_phonetic_text(nxt_syl);
            resolved[next_idx].phonetic_text = nxt_syl.phonetic_text.clone();
            resolved[next_idx].liaison_event_label = Some(label);
        }
        {
            let cur_syl = resolved[i].syllable.as_mut().unwrap();
            rebuild_syllable_phonetic_text(cur_syl);
            resolved[i].phonetic_text = cur_syl.phonetic_text.clone();
        }
    }
}

#[derive(Debug, Clone)]
pub struct EnglishClusterSegmentPlan {
    pub item: EnglishSingingConsonantItem,
    pub spec: EnglishConsonantSpec,
    pub raw_dur_sec: f64,
    pub closure_frac: f64,
}

#[derive(Debug, Clone)]
pub struct EnglishOnsetClusterPlan {
    pub segments: Vec<EnglishClusterSegmentPlan>,
    pub raw_pre_sec: f64,
    pub category: OnsetPitchCategory,
    pub starts_voiceless: bool,
}

pub fn build_english_onset_cluster_plan(
    syl: Option<&EnglishSingingSyllableSpec>,
    consonant_velocity: f64,
) -> EnglishOnsetClusterPlan {
    let Some(syl) = syl else {
        return EnglishOnsetClusterPlan {
            segments: Vec::new(),
            raw_pre_sec: 0.0,
            category: OnsetPitchCategory::Zero,
            starts_voiceless: false,
        };
    };
    if syl.onset.is_empty() {
        return EnglishOnsetClusterPlan {
            segments: Vec::new(),
            raw_pre_sec: 0.0,
            category: OnsetPitchCategory::Zero,
            starts_voiceless: false,
        };
    }

    let vel_scale = (1.0 / consonant_velocity.clamp(0.5, 2.0)).clamp(0.55, 1.65);
    let len = syl.onset.len();
    let cluster_mul = if len >= 3 {
        0.66
    } else if len == 2 {
        0.78
    } else {
        1.0
    };

    let mut segments: Vec<EnglishClusterSegmentPlan> = Vec::with_capacity(len);
    let mut total_sec = 0.0_f64;
    let fallback_spec = *english_consonant_spec("T_UNASP").unwrap();

    for idx in 0..len {
        let item = &syl.onset[idx];
        let spec = english_consonant_spec(&item.spec_key)
            .copied()
            .unwrap_or(fallback_spec);
        let after_s = idx > 0 && syl.onset[idx - 1].sym == "S";
        let followed_by_sonorant = idx + 1 < len;

        let raw_dur: f64;
        let mut closure_frac = 0.0_f64;

        match spec.kind {
            EnglishConsonantKind::StopAsp => {
                let cl = if followed_by_sonorant { 0.032 } else { 0.038 };
                let vot = if followed_by_sonorant {
                    0.032
                } else if syl.stress == 0 {
                    0.030
                } else {
                    0.044
                };
                raw_dur = (cl + vot) * vel_scale;
                closure_frac = cl / (cl + vot);
            }
            EnglishConsonantKind::StopUnasp => {
                let cl = if after_s {
                    if followed_by_sonorant {
                        0.024
                    } else {
                        0.028
                    }
                } else if item.from_liaison {
                    0.022
                } else {
                    0.030
                };
                let vot = if after_s {
                    0.012
                } else if item.from_liaison {
                    0.014
                } else {
                    0.016
                };
                raw_dur = (cl + vot) * vel_scale;
                closure_frac = cl / (cl + vot);
            }
            EnglishConsonantKind::StopVoiced => {
                let base_cl = if followed_by_sonorant {
                    0.030
                } else if item.from_liaison {
                    0.028
                } else {
                    0.038
                };
                let cl = base_cl * if len >= 3 { 0.85 } else { 1.0 };
                let vot = 0.010;
                raw_dur = (cl + vot) * vel_scale;
                closure_frac = cl / (cl + vot);
            }
            EnglishConsonantKind::AffricateVoiceless => {
                let cl = 0.034 * cluster_mul;
                let fr = 0.048 * cluster_mul;
                raw_dur = (cl + fr) * vel_scale;
                closure_frac = cl / (cl + fr);
            }
            EnglishConsonantKind::AffricateVoiced => {
                let cl = 0.030 * cluster_mul;
                let fr = 0.042 * cluster_mul;
                raw_dur = (cl + fr) * vel_scale;
                closure_frac = cl / (cl + fr);
            }
            EnglishConsonantKind::Fricative => {
                let base_fric = if spec.voiced {
                    if spec.ipa == "ð" {
                        0.044
                    } else {
                        0.056
                    }
                } else if spec.sibilant {
                    if len >= 2 {
                        0.056
                    } else {
                        0.080
                    }
                } else {
                    0.072
                };
                let mul = if len >= 3 {
                    0.82
                } else if len == 2 && !spec.sibilant {
                    0.78
                } else {
                    1.0
                };
                raw_dur = base_fric * mul * vel_scale;
            }
            EnglishConsonantKind::GlottalFric => {
                raw_dur = 0.056 * cluster_mul * vel_scale;
            }
            EnglishConsonantKind::Nasal => {
                raw_dur = (if item.from_liaison { 0.048 } else { 0.058 }) * cluster_mul * vel_scale;
            }
            EnglishConsonantKind::LateralClear | EnglishConsonantKind::LateralDark => {
                let base_l = if followed_by_sonorant || idx > 0 {
                    0.040
                } else if item.from_liaison {
                    0.046
                } else {
                    0.056
                };
                raw_dur = base_l * vel_scale;
            }
            EnglishConsonantKind::ApproximantR => {
                let base_r = if idx > 0 {
                    0.038
                } else if item.from_liaison {
                    0.044
                } else {
                    0.058
                };
                raw_dur = base_r * vel_scale;
            }
            EnglishConsonantKind::Glide => {
                let prev_was_voiceless = idx > 0 && !segments[idx - 1].spec.voiced;
                let base_g = if prev_was_voiceless {
                    0.026
                } else if idx > 0 {
                    0.034
                } else {
                    0.046
                };
                raw_dur = base_g * vel_scale;
            }
            EnglishConsonantKind::Tap => {
                raw_dur = 0.024 * vel_scale;
            }
        }

        segments.push(EnglishClusterSegmentPlan {
            item: item.clone(),
            spec,
            raw_dur_sec: raw_dur,
            closure_frac,
        });
        total_sec += raw_dur;
    }

    let starts_voiceless = !segments[0].spec.voiced;
    let last_spec = &segments[segments.len() - 1].spec;
    let category = if !last_spec.voiced {
        OnsetPitchCategory::Voiceless
    } else if last_spec.kind == EnglishConsonantKind::Glide && len == 1 {
        OnsetPitchCategory::Zero
    } else {
        OnsetPitchCategory::Voiced
    };

    EnglishOnsetClusterPlan {
        segments,
        raw_pre_sec: total_sec,
        category,
        starts_voiceless,
    }
}

pub fn get_english_consonant_locus(
    spec: &EnglishConsonantSpec,
    ref_vowel_form: [f64; 4],
    gender: VoiceGender,
    inv_vt: f64,
    formant_scale: [f64; 4],
) -> [f64; 4] {
    if spec.kind == EnglishConsonantKind::GlottalFric {
        return ref_vowel_form;
    }
    if spec.velar_nasal {
        let f2_pivot = (if gender == VoiceGender::Male {
            1420.0
        } else {
            1680.0
        }) * inv_vt
            * formant_scale[1];
        let ng_key = if ref_vowel_form[1] >= f2_pivot {
            "NG_FRONT"
        } else {
            "NG_BACK"
        };
        let ng_raw = english_vowel_formant_for_gender(gender, ng_key)
            .unwrap_or([310.0, 1980.0, 2760.0, 3860.0]);
        let scaled = [
            ng_raw[0] * inv_vt * formant_scale[0],
            ng_raw[1] * inv_vt * formant_scale[1],
            ng_raw[2] * inv_vt * formant_scale[2],
            ng_raw[3] * inv_vt * formant_scale[3],
        ];
        return [
            scaled[0],
            0.65 * scaled[1] + 0.35 * ref_vowel_form[1],
            scaled[2],
            scaled[3],
        ];
    }

    let raw_opt = match gender {
        VoiceGender::Male => spec.locus_m,
        VoiceGender::Female => spec.locus_f,
    };
    let Some(raw) = raw_opt else {
        return ref_vowel_form;
    };
    let scaled = [
        raw[0] * inv_vt * formant_scale[0],
        raw[1] * inv_vt * formant_scale[1],
        raw[2] * inv_vt * formant_scale[2],
        raw[3] * inv_vt * formant_scale[3],
    ];

    if spec.velar {
        return [
            scaled[0],
            0.46 * scaled[1] + 0.54 * ref_vowel_form[1],
            0.72 * scaled[2] + 0.28 * ref_vowel_form[2],
            scaled[3],
        ];
    }
    if matches!(spec.ipa, "pʰ" | "p" | "b" | "m" | "f" | "v") {
        return [
            scaled[0],
            0.42 * scaled[1] + 0.58 * ref_vowel_form[1],
            0.54 * scaled[2] + 0.46 * ref_vowel_form[2],
            scaled[3],
        ];
    }
    if spec.kind == EnglishConsonantKind::ApproximantR {
        return [
            scaled[0],
            0.72 * scaled[1] + 0.28 * ref_vowel_form[1],
            scaled[2],
            scaled[3],
        ];
    }
    scaled
}
