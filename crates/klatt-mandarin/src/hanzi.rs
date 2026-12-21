use crate::builtin_hanzi::{
    apply_contextual_polyphone_rules, get_builtin_hanzi_map, get_builtin_singing_hanzi_map,
    get_builtin_singing_phrase_buckets, get_builtin_singing_polyphone_phrases,
    get_builtin_speech_phrases, get_polyphone_candidates, lookup_builtin_hanzi_char,
    lookup_neutral_tone_word, trad_to_simp_char,
};
use crate::parser::{
    diacritic_lookup, fold_nfd_pinyin, format_marked_pinyin, parse_pinyin_sequence,
    INITIALS_ORDERED, NON_ERHUA_DISYLLABLES, RESULTATIVE_VERBS_BEFORE_GUO,
};
use crate::segmenter::{has_jieba_segmenter, segment_hanzi_with_pos};
use crate::types::{
    MandarinNumberSyllable, PinyinTokenKind, PolyphoneCandidateOption, ResolveUtteranceOptions,
    UtteranceItemKind, UtteranceResolution, UtteranceResolvedItem,
};
use std::collections::{HashMap, HashSet};

#[inline]
pub fn is_hanzi_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{3007}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2EBEF}'
    )
}

#[inline]
pub fn contains_hanzi(input: &str) -> bool {
    input.chars().any(is_hanzi_char)
}

#[inline]
fn is_pause_char(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。'
            | '、'
            | '；'
            | '：'
            | '！'
            | '？'
            | ','
            | '.'
            | ';'
            | '!'
            | '?'
            | '/'
            | '|'
            | '\n'
    )
}

#[inline]
fn has_pinyin_diacritic(s: &str) -> bool {
    s.chars().any(|c| {
        let lc = c.to_lowercase().next().unwrap_or(c);
        matches!(
            lc,
            'ā' | 'á'
                | 'ǎ'
                | 'à'
                | 'ō'
                | 'ó'
                | 'ǒ'
                | 'ò'
                | 'ē'
                | 'é'
                | 'ě'
                | 'è'
                | 'ī'
                | 'í'
                | 'ǐ'
                | 'ì'
                | 'ū'
                | 'ú'
                | 'ǔ'
                | 'ù'
                | 'ǖ'
                | 'ǘ'
                | 'ǚ'
                | 'ǜ'
                | 'ń'
                | 'ň'
                | 'ǹ'
                | 'ḿ'
        )
    })
}

const VALID_FINALS: &[&str] = &[
    "a", "o", "e", "i", "u", "v", "er", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng", "ong",
    "ia", "ie", "io", "iao", "iu", "iou", "ian", "in", "iang", "ing", "iong", "ua", "uo", "uai",
    "ui", "uei", "uan", "un", "uen", "uang", "ueng", "ve", "van", "vn",
];

const ZERO_INITIAL_FINALS: &[&str] = &[
    "a", "o", "e", "er", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng",
];

const UNSYNTHESIZABLE_BASES: &[&str] = &["r", "ng", "m", "n", "hm", "hng", "ê"];

fn interjection_fallback(base: &str) -> Option<&'static str> {
    match base {
        "ng" | "n" | "m" => Some("en"),
        "hm" => Some("hen"),
        "hng" => Some("heng"),
        "ê" => Some("ei"),
        _ => None,
    }
}

pub(crate) fn decompose_mandarin_base(ascii: &str) -> Option<(&'static str, String)> {
    if ascii.is_empty() || UNSYNTHESIZABLE_BASES.contains(&ascii) {
        return None;
    }

    let mut initial: &'static str = "";
    let mut fin = ascii.to_string();
    for &ini in INITIALS_ORDERED {
        if ascii.starts_with(ini) && ascii.len() > ini.len() {
            initial = ini;
            fin = ascii[ini.len()..].to_string();
            break;
        }
    }

    if initial == "y" {
        if let Some(rest) = fin.strip_prefix('u') {
            fin = format!("v{rest}");
        } else if fin != "i" && fin != "in" && fin != "ing" && !fin.starts_with('i') {
            fin = format!("i{fin}");
        }
    } else if initial == "w" {
        if fin != "u" && !fin.starts_with('u') {
            fin = format!("u{fin}");
        }
    } else if initial == "j" || initial == "q" || initial == "x" {
        if let Some(rest) = fin.strip_prefix('u') {
            fin = format!("v{rest}");
        }
    }

    if !VALID_FINALS.contains(&fin.as_str()) {
        return None;
    }
    if initial.is_empty() && !ZERO_INITIAL_FINALS.contains(&fin.as_str()) {
        return None;
    }
    if !initial.is_empty()
        && fin.starts_with('v')
        && !matches!(initial, "n" | "l" | "j" | "q" | "x" | "y")
    {
        return None;
    }
    if fin == "o" && !matches!(initial, "" | "b" | "p" | "m" | "f" | "l" | "y") {
        return None;
    }
    if fin == "e" && initial == "w" {
        return None;
    }
    if fin == "i" && matches!(initial, "g" | "k" | "h" | "f" | "w") {
        return None;
    }

    Some((initial, fin))
}

#[derive(Debug, Clone)]
pub(crate) struct NormalizedSyllable {
    pub num: String,
    pub marked: String,
}

pub(crate) fn normalize_syllable(
    raw_token: &str,
    allow_interjection_fallback: bool,
) -> Option<NormalizedSyllable> {
    let raw_str = raw_token.trim();
    if raw_str.is_empty() {
        return None;
    }

    let s = fold_nfd_pinyin(raw_str).to_lowercase().replace("u:", "v");
    let chars: Vec<char> = s.chars().collect();
    let mut tone = 0;
    let mut has_explicit_tone = false;
    let mut ascii = String::new();
    let mut seen_digit = false;

    for (idx, &ch) in chars.iter().enumerate() {
        if let Some((base_ch, t)) = diacritic_lookup(ch) {
            if seen_digit {
                return None;
            }
            ascii.push(base_ch);
            if t > 0 {
                tone = t;
                has_explicit_tone = true;
            }
        } else if ch.is_ascii_lowercase() {
            if seen_digit {
                if ch == 'r' && idx + 1 == chars.len() && !ascii.is_empty() {
                    ascii.push('r');
                } else {
                    return None;
                }
            } else {
                ascii.push(ch);
            }
        } else if ('0'..='5').contains(&ch) {
            if seen_digit || ascii.is_empty() {
                return None;
            }
            tone = if ch == '0' {
                5
            } else {
                (ch as i32) - ('0' as i32)
            };
            has_explicit_tone = true;
            seen_digit = true;
        } else if ch == 'ê' && allow_interjection_fallback {
            if seen_digit {
                return None;
            }
            ascii.push(ch);
        } else {
            return None;
        }
    }

    if ascii.is_empty() {
        return None;
    }
    if tone == 0 {
        tone = 5;
    }

    if ascii.len() >= 2 {
        let first = ascii.as_bytes()[0] as char;
        let second = ascii.as_bytes()[1] as char;
        if matches!(first, 'j' | 'q' | 'x' | 'y') && second == 'v' {
            ascii = format!("{first}u{}", &ascii[2..]);
        } else if ascii == "nue" || ascii == "lue" {
            ascii = format!("{first}ve");
        }
    }

    if UNSYNTHESIZABLE_BASES.contains(&ascii.as_str()) {
        if allow_interjection_fallback {
            {
                let fb = interjection_fallback(&ascii)?;
                ascii = fb.to_string();
            }
        } else {
            return None;
        }
    }

    if decompose_mandarin_base(&ascii).is_none() {
        if has_explicit_tone && ascii.len() > 2 && ascii != "er" && ascii.ends_with('r') {
            let mut stem = ascii[..ascii.len() - 1].to_string();
            if stem.len() >= 2 {
                let first = stem.as_bytes()[0] as char;
                let second = stem.as_bytes()[1] as char;
                if matches!(first, 'j' | 'q' | 'x' | 'y') && second == 'v' {
                    stem = format!("{first}u{}", &stem[2..]);
                } else if stem == "nue" || stem == "lue" {
                    stem = format!("{first}ve");
                }
            }
            if decompose_mandarin_base(&stem).is_some() {
                let stem_marked = format_marked_pinyin(&stem, tone);
                return Some(NormalizedSyllable {
                    num: format!("{stem}{tone} er5"),
                    marked: format!("{stem_marked}r"),
                });
            }
        }
        return None;
    }

    let marked = format_marked_pinyin(&ascii, tone);
    Some(NormalizedSyllable {
        num: format!("{ascii}{tone}"),
        marked,
    })
}

const ZH_DIGIT_TABLE: &[(&str, &str)] = &[
    ("零", "ling2"),
    ("一", "yi1"),
    ("二", "er4"),
    ("三", "san1"),
    ("四", "si4"),
    ("五", "wu3"),
    ("六", "liu4"),
    ("七", "qi1"),
    ("八", "ba1"),
    ("九", "jiu3"),
];

fn make_mandarin_num_syllable(ch: &str, pinyin_num: &str) -> MandarinNumberSyllable {
    let bytes = pinyin_num.as_bytes();
    let marked = if bytes.len() >= 2
        && bytes[..bytes.len() - 1]
            .iter()
            .all(|b| b.is_ascii_lowercase())
        && (b'1'..=b'5').contains(&bytes[bytes.len() - 1])
    {
        let base = &pinyin_num[..pinyin_num.len() - 1];
        let tone = (bytes[bytes.len() - 1] - b'0') as i32;
        format_marked_pinyin(base, tone)
    } else {
        pinyin_num.to_string()
    };
    MandarinNumberSyllable {
        char_str: ch.to_string(),
        pinyin_num: pinyin_num.to_string(),
        pinyin_marked: marked,
    }
}

fn int_under_10000_to_mandarin(
    n: u64,
    force_leading_one_for_ten: bool,
    prefer_liang_for_qian: bool,
) -> Vec<MandarinNumberSyllable> {
    let mut out = Vec::new();
    let qian = ((n / 1000) % 10) as usize;
    let bai = ((n % 1000) / 100) as usize;
    let shi = ((n % 100) / 10) as usize;
    let ge = (n % 10) as usize;
    let mut need_zero = false;

    if qian > 0 {
        if qian == 2 && prefer_liang_for_qian {
            out.push(make_mandarin_num_syllable("两", "liang3"));
        } else {
            out.push(make_mandarin_num_syllable(
                ZH_DIGIT_TABLE[qian].0,
                ZH_DIGIT_TABLE[qian].1,
            ));
        }
        out.push(make_mandarin_num_syllable("千", "qian1"));
    }
    if bai > 0 {
        out.push(make_mandarin_num_syllable(
            ZH_DIGIT_TABLE[bai].0,
            ZH_DIGIT_TABLE[bai].1,
        ));
        out.push(make_mandarin_num_syllable("百", "bai3"));
    } else if qian > 0 && (shi > 0 || ge > 0) {
        need_zero = true;
    }
    if shi > 0 {
        if need_zero {
            out.push(make_mandarin_num_syllable("零", "ling2"));
            need_zero = false;
        }
        if shi > 1 || qian > 0 || bai > 0 || force_leading_one_for_ten {
            out.push(make_mandarin_num_syllable(
                ZH_DIGIT_TABLE[shi].0,
                ZH_DIGIT_TABLE[shi].1,
            ));
        }
        out.push(make_mandarin_num_syllable("十", "shi2"));
    } else if (qian > 0 || bai > 0) && ge > 0 {
        need_zero = true;
    }
    if ge > 0 {
        if need_zero {
            out.push(make_mandarin_num_syllable("零", "ling2"));
        }
        out.push(make_mandarin_num_syllable(
            ZH_DIGIT_TABLE[ge].0,
            ZH_DIGIT_TABLE[ge].1,
        ));
    }
    out
}

#[inline]
pub(crate) fn is_liang_measure_char(ch: char) -> bool {
    let sc = trad_to_simp_char(ch);
    "个只条本张件次遍天年周岁点块元毛角分斤克米位名人家里台辆架艘座栋间层句段篇首支把双对套批盒箱瓶杯碗盘袋包颗粒朵棵片页门科项类种样步趟回顿场阵番倍成千百".contains(sc)
}

pub(crate) fn convert_arabic_number_to_syllables_with_next(
    num_str: &str,
    is_year: bool,
    next_hanzi: Option<char>,
) -> Vec<MandarinNumberSyllable> {
    let raw = num_str.trim();
    if raw.is_empty() {
        return Vec::new();
    }

    // Percentage: e.g. "50%", "98.6%", "-3.5%", "100%"
    if let Some(num_val) = raw.strip_suffix('%').or_else(|| raw.strip_suffix('％')) {
        let inner = num_val.trim();
        let tail = convert_arabic_number_to_syllables_with_next(inner, false, None);
        if !tail.is_empty() {
            let mut out = vec![
                make_mandarin_num_syllable("百", "bai3"),
                make_mandarin_num_syllable("分", "fen1"),
                make_mandarin_num_syllable("之", "zhi1"),
            ];
            out.extend(tail);
            return out;
        }
    }

    // Time: HH:MM (e.g. "3:30", "14:05", "8:00", "2:30")
    if let Some((hh_s, mm_s)) = raw.split_once(':') {
        if !hh_s.is_empty()
            && hh_s.len() <= 2
            && mm_s.len() == 2
            && hh_s.bytes().all(|b| b.is_ascii_digit())
            && mm_s.bytes().all(|b| b.is_ascii_digit())
        {
            if let (Ok(hh), Ok(mm)) = (hh_s.parse::<u64>(), mm_s.parse::<u64>()) {
                if hh <= 24 && mm <= 59 {
                    let mut out = Vec::new();
                    if hh == 2 {
                        out.push(make_mandarin_num_syllable("两", "liang3"));
                    } else {
                        out.extend(convert_arabic_number_to_syllables_with_next(
                            &hh.to_string(),
                            false,
                            None,
                        ));
                    }
                    out.push(make_mandarin_num_syllable("点", "dian3"));
                    if mm == 0 {
                        out.push(make_mandarin_num_syllable("整", "zheng3"));
                    } else {
                        if mm < 10 {
                            out.push(make_mandarin_num_syllable("零", "ling2"));
                        }
                        out.extend(convert_arabic_number_to_syllables_with_next(
                            &mm.to_string(),
                            false,
                            None,
                        ));
                        out.push(make_mandarin_num_syllable("分", "fen1"));
                    }
                    return out;
                }
            }
        }
    }

    // Ratio / fraction: A/B (e.g. "1/3" -> "三分之一", "2/5" -> "五分之二")
    if let Some((num_s, den_s)) = raw.split_once('/') {
        if !num_s.is_empty()
            && !den_s.is_empty()
            && den_s.bytes().all(|b| b.is_ascii_digit())
            && (num_s.bytes().all(|b| b.is_ascii_digit())
                || (num_s.starts_with('-')
                    && num_s.len() > 1
                    && num_s[1..].bytes().all(|b| b.is_ascii_digit())))
        {
            let mut out = Vec::new();
            let (is_neg, clean_num) = match num_s.strip_prefix('-') {
                Some(r) => (true, r),
                None => (false, num_s),
            };
            if is_neg {
                out.push(make_mandarin_num_syllable("负", "fu4"));
            }
            out.extend(convert_arabic_number_to_syllables_with_next(
                den_s, false, None,
            ));
            out.push(make_mandarin_num_syllable("分", "fen1"));
            out.push(make_mandarin_num_syllable("之", "zhi1"));
            out.extend(convert_arabic_number_to_syllables_with_next(
                clean_num, false, None,
            ));
            return out;
        }
    }

    if is_year && raw.len() == 4 && raw.bytes().all(|b| b.is_ascii_digit()) {
        return raw
            .bytes()
            .map(|b| {
                let d = (b - b'0') as usize;
                make_mandarin_num_syllable(ZH_DIGIT_TABLE[d].0, ZH_DIGIT_TABLE[d].1)
            })
            .collect();
    }

    // Standalone "2" before a Mandarin measure word -> "两" (liang3)
    if raw == "2" && next_hanzi.is_some_and(is_liang_measure_char) {
        return vec![make_mandarin_num_syllable("两", "liang3")];
    }

    let mut out = Vec::new();
    let mut body = raw;
    if let Some(rest) = body.strip_prefix('-').or_else(|| body.strip_prefix('−')) {
        out.push(make_mandarin_num_syllable("负", "fu4"));
        body = rest;
    } else if let Some(rest) = body.strip_prefix('+') {
        body = rest;
    }

    let (int_part, frac_part) = match body.split_once('.') {
        Some((i, f)) => (i, f),
        None => (body, ""),
    };

    if !int_part.is_empty() && int_part.bytes().all(|b| b.is_ascii_digit()) {
        if int_part.len() > 12 || (int_part.len() > 1 && int_part.starts_with('0')) {
            for b in int_part.bytes() {
                let d = (b - b'0') as usize;
                out.push(make_mandarin_num_syllable(
                    ZH_DIGIT_TABLE[d].0,
                    ZH_DIGIT_TABLE[d].1,
                ));
            }
        } else if let Ok(val) = int_part.parse::<u64>() {
            if val == 0 {
                out.push(make_mandarin_num_syllable("零", "ling2"));
            } else if val < 10_000 {
                out.extend(int_under_10000_to_mandarin(
                    val,
                    false,
                    (2000..3000).contains(&val),
                ));
            } else if val < 100_000_000 {
                let wan = val / 10_000;
                let rem = val % 10_000;
                if wan == 2 {
                    out.push(make_mandarin_num_syllable("两", "liang3"));
                } else {
                    out.extend(int_under_10000_to_mandarin(
                        wan,
                        false,
                        (2000..3000).contains(&wan),
                    ));
                }
                out.push(make_mandarin_num_syllable("万", "wan4"));
                if rem > 0 {
                    if rem < 1000 {
                        out.push(make_mandarin_num_syllable("零", "ling2"));
                    }
                    out.extend(int_under_10000_to_mandarin(rem, true, false));
                }
            } else {
                let yi = val / 100_000_000;
                let rem_yi = val % 100_000_000;
                let wan = rem_yi / 10_000;
                let rem = rem_yi % 10_000;
                if yi == 2 {
                    out.push(make_mandarin_num_syllable("两", "liang3"));
                } else {
                    out.extend(int_under_10000_to_mandarin(
                        yi,
                        false,
                        (2000..3000).contains(&yi),
                    ));
                }
                out.push(make_mandarin_num_syllable("亿", "yi4"));
                if wan > 0 {
                    if wan < 1000 {
                        out.push(make_mandarin_num_syllable("零", "ling2"));
                    }
                    out.extend(int_under_10000_to_mandarin(wan, true, false));
                    out.push(make_mandarin_num_syllable("万", "wan4"));
                }
                if rem > 0 {
                    if wan == 0 || rem < 1000 {
                        out.push(make_mandarin_num_syllable("零", "ling2"));
                    }
                    out.extend(int_under_10000_to_mandarin(rem, true, false));
                }
            }
        }
    }

    if !frac_part.is_empty() && frac_part.bytes().all(|b| b.is_ascii_digit()) {
        out.push(make_mandarin_num_syllable("点", "dian3"));
        for b in frac_part.bytes() {
            let d = (b - b'0') as usize;
            out.push(make_mandarin_num_syllable(
                ZH_DIGIT_TABLE[d].0,
                ZH_DIGIT_TABLE[d].1,
            ));
        }
    }

    out
}

pub fn convert_arabic_number_to_syllables(
    num_str: &str,
    is_year: bool,
) -> Vec<MandarinNumberSyllable> {
    convert_arabic_number_to_syllables_with_next(num_str, is_year, None)
}

pub fn convert_arabic_number_to_hanzi(num_str: &str, is_year: bool) -> String {
    convert_arabic_number_to_syllables(num_str, is_year)
        .into_iter()
        .map(|s| s.char_str)
        .collect()
}

pub fn convert_arabic_number_to_mandarin(num_str: &str) -> String {
    let trimmed = num_str.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(prefix) = trimmed.strip_suffix('年') {
        if prefix.len() == 4 && prefix.bytes().all(|b| b.is_ascii_digit()) {
            let mut parts: Vec<String> = convert_arabic_number_to_syllables(prefix, true)
                .into_iter()
                .map(|s| s.pinyin_num)
                .collect();
            parts.push("nian2".to_string());
            return parts.join(" ");
        }
    }
    if let Some(num_val) = trimmed
        .strip_suffix('%')
        .or_else(|| trimmed.strip_suffix('％'))
    {
        let num_val = num_val.trim();
        let tail = convert_arabic_number_to_syllables(num_val, false);
        if !tail.is_empty() {
            if num_val == "100" {
                return "bai3 fen1 zhi1 bai3".to_string();
            }
            let mut parts = vec!["bai3".to_string(), "fen1".to_string(), "zhi1".to_string()];
            parts.extend(tail.into_iter().map(|s| s.pinyin_num));
            return parts.join(" ");
        }
    }
    convert_arabic_number_to_syllables(trimmed, false)
        .into_iter()
        .map(|s| s.pinyin_num)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn is_potential_bu_complement(prev_ch: char, next_ch: char) -> bool {
    let pv = trad_to_simp_char(prev_ch);
    let nx = trad_to_simp_char(next_ch);
    if pv == nx {
        return true;
    }
    // Exclude pronouns, adverbs, conjunctions, and nouns as the left slot
    if "我你他她它这那谁哪怎什都也还就却而但可并绝决从永再仍总太很真更最极才只若如果无非何人事物心手口目天地时日月年大小多少高低好坏新旧长短快慢远近早晚先后左右上下前后内外".contains(pv)
    {
        return false;
    }
    // Directional 去/来 potential complements only pair with motion/directional verbs (进不去/出不来/回不去/过不去/下不去/上不去),
    // NOT arbitrary transitive verbs like 看 + 不去 across a boundary.
    if matches!(nx, '去' | '来') {
        return "进出回过上下起开拿搬送带走跑飞爬游".contains(pv);
    }
    // Productive potential-complement right heads (e.g. 吃不完/打不开/听不懂/做不到/看不到/听不清/买不起/走不动/睡不着/受不了/放不下/记不住/逃不掉/来不及/说不定/差不多/对不起)
    "完开懂到见清起动着了下住掉出进上过好成及定多回透通光尽服稳紧死坏错赢输".contains(nx)
}

pub(crate) fn is_non_erhua_context(simp_chars: &[char], er_idx: usize) -> bool {
    if er_idx == 0 {
        return true;
    }
    let prev = simp_chars[er_idx - 1];
    if prev == '儿' {
        return true;
    }
    let pair = format!("{prev}儿");
    if NON_ERHUA_DISYLLABLES.contains(&pair.as_str()) {
        return true;
    }
    // 3-char & 4-char lexical exclusions: 小儿科, 一儿一女, 儿科, 儿童, 儿歌, 儿子, 儿媳, 儿女, 儿孙
    if let Some(&nxt) = simp_chars.get(er_idx + 1) {
        if matches!(
            nxt,
            '科' | '童' | '歌' | '子' | '媳' | '女' | '孙' | '戏' | '郎'
        ) {
            return true;
        }
        // X儿X女 (e.g. 一儿一女)
        if nxt == prev && simp_chars.get(er_idx + 2).copied() == Some('女') {
            return true;
        }
    }
    false
}

const AA_NEUTRAL_VERBS: &str =
    "看想走说听尝试笑坐等问找写读洗擦摸闻转逛玩歇聊谈帮管改查数点理拍抱拉推摇摆跳跑躺喘";
const DIRECTIONAL_VERB_HEADS: &str =
    "站坐拿走跑看想笑哭唱跳说写记留停静慢热亮响大好飞爬搬抬举放落掉滚滑流飘升掉冲进出回过上下起";
const LIANG4_NOUN_FIRST_CHARS: &[char] = &[
    '轻', '重', '容', '能', '音', '流', '质', '数', '力', '产', '销', '热', '电', '雨', '分', '定',
    '变', '微', '批', '海', '大', '高', '低', '小',
];

/// Unified post-lookup fixups for a contiguous Hanzi run (used by both `resolve_utterance_input`
/// and `parse_pinyin_sequence` so the two paths never diverge).
pub(crate) fn apply_hanzi_run_post_fixups(
    simp_chars: &[char],
    pinyins: &mut [String],
    user_locked: &[bool],
    lexical_neutral_tone: bool,
) {
    let len = simp_chars.len();
    for i in 0..len.saturating_sub(1) {
        if simp_chars[i + 1] == '量'
            && !user_locked[i + 1]
            && LIANG4_NOUN_FIRST_CHARS.contains(&simp_chars[i])
        {
            pinyins[i + 1] = "liang4".to_string();
        }
    }

    if !lexical_neutral_tone {
        return;
    }

    for i in 0..len {
        if i + 1 < len && !user_locked[i + 1] {
            let pair = format!("{}{}", simp_chars[i], simp_chars[i + 1]);
            if let Some((_, target_py)) = lookup_neutral_tone_word(&pair) {
                // Preserve 3-char citation phrases like 纸老虎
                let is_zhi_lao_hu = pair == "老虎" && i > 0 && simp_chars[i - 1] == '纸';
                if !is_zhi_lao_hu {
                    pinyins[i + 1] = target_py.to_string();
                }
            } else if simp_chars[i] == simp_chars[i + 1] && AA_NEUTRAL_VERBS.contains(simp_chars[i])
            {
                let stem = pinyins[i]
                    .trim_end_matches(|c: char| ('0'..='5').contains(&c))
                    .to_string();
                if !stem.is_empty() {
                    pinyins[i + 1] = format!("{stem}5");
                }
            }
        }

        // Productive directional complements after verb: 起来/下来/上来/出来/进来/回来/过来/下去/上去/出去/进去/回去
        if i >= 1 && i + 1 < len && !user_locked[i] && !user_locked[i + 1] {
            let dir = (simp_chars[i], simp_chars[i + 1]);
            let is_dir = matches!(
                dir,
                ('起', '来')
                    | ('下', '来')
                    | ('上', '来')
                    | ('出', '来')
                    | ('进', '来')
                    | ('回', '来')
                    | ('过', '来')
                    | ('下', '去')
                    | ('上', '去')
                    | ('出', '去')
                    | ('进', '去')
                    | ('回', '去')
            );
            if is_dir && DIRECTIONAL_VERB_HEADS.contains(simp_chars[i - 1]) {
                let s1 = pinyins[i]
                    .trim_end_matches(|c: char| ('0'..='5').contains(&c))
                    .to_string();
                let s2 = pinyins[i + 1]
                    .trim_end_matches(|c: char| ('0'..='5').contains(&c))
                    .to_string();
                if !s1.is_empty() {
                    pinyins[i] = format!("{s1}5");
                }
                if !s2.is_empty() {
                    pinyins[i + 1] = format!("{s2}5");
                }
            }
        }

        // Erhua suffix marking
        if i + 1 < len
            && simp_chars[i + 1] == '儿'
            && !user_locked[i + 1]
            && !is_non_erhua_context(simp_chars, i + 1)
        {
            pinyins[i + 1] = "er5".to_string();
        }

        // Productive V不C potential complements & V不V
        if i + 2 < len && simp_chars[i + 1] == '不' && !user_locked[i + 1] {
            let tri = format!(
                "{}{}{}",
                simp_chars[i],
                simp_chars[i + 1],
                simp_chars[i + 2]
            );
            if matches!(
                tri.as_str(),
                "看不见"
                    | "听不见"
                    | "对不起"
                    | "来不及"
                    | "差不多"
                    | "了不起"
                    | "说不定"
                    | "买不起"
                    | "舍不得"
            ) || is_potential_bu_complement(simp_chars[i], simp_chars[i + 2])
            {
                pinyins[i + 1] = "bu5".to_string();
            }
        }
    }

    // Clause-final modal particles
    if len >= 2 && !user_locked[len - 1] {
        let last_ch = simp_chars[len - 1];
        if matches!(
            last_ch,
            '呀' | '啊' | '吧' | '呢' | '吗' | '啦' | '嘛' | '呐' | '咯' | '喽' | '呗'
        ) && !pinyins[len - 1].ends_with('5')
        {
            let stem = pinyins[len - 1]
                .trim_end_matches(|c: char| ('0'..='5').contains(&c))
                .to_string();
            if !stem.is_empty() {
                pinyins[len - 1] = format!("{stem}5");
            }
        }
    }
}

fn apply_jieba_pos_polyphone_hint(ch: char, pos: &str, cur_py: &mut String) {
    match ch {
        '的' if pos.starts_with('u') => *cur_py = "de5".to_string(),
        '地' if pos == "uv" || pos == "u" => *cur_py = "de5".to_string(),
        '地' if pos.starts_with('n') => *cur_py = "di4".to_string(),
        '得' if pos == "ud" || pos == "u" => *cur_py = "de5".to_string(),
        '得' if pos.starts_with('v') => *cur_py = "de2".to_string(),
        '着' if pos == "uz" || pos == "u" => *cur_py = "zhe5".to_string(),
        '了' if pos == "ul" || pos == "u" || pos == "y" => *cur_py = "le5".to_string(),
        '为' if pos == "p" => *cur_py = "wei4".to_string(),
        '为' if pos.starts_with('v') => *cur_py = "wei2".to_string(),
        '长' if pos.starts_with('a') => *cur_py = "chang2".to_string(),
        '长' if pos.starts_with('v') => *cur_py = "zhang3".to_string(),
        '重' if pos.starts_with('a') => *cur_py = "zhong4".to_string(),
        '重' if pos == "d" => *cur_py = "chong2".to_string(),
        '还' if pos == "d" => *cur_py = "hai2".to_string(),
        '还' if pos.starts_with('v') => *cur_py = "huan2".to_string(),
        '数' if pos.starts_with('v') => *cur_py = "shu3".to_string(),
        '数' if pos.starts_with('n') || pos == "m" => *cur_py = "shu4".to_string(),
        '干' if pos.starts_with('v') => *cur_py = "gan4".to_string(),
        '干' if pos.starts_with('a') => *cur_py = "gan1".to_string(),
        '种' if pos.starts_with('v') => *cur_py = "zhong4".to_string(),
        '种' if pos == "q" || pos.starts_with('n') => *cur_py = "zhong3".to_string(),
        '只' if pos == "d" => *cur_py = "zhi3".to_string(),
        '只' if pos == "q" => *cur_py = "zhi1".to_string(),
        '都' if pos == "d" => *cur_py = "dou1".to_string(),
        _ => {}
    }
}

pub(crate) fn resolve_contiguous_hanzi_run_with_boundaries(
    run_chars: &[char],
    lexical_neutral_tone: bool,
) -> (Vec<String>, Vec<bool>) {
    let run_len = run_chars.len();
    if run_len == 0 {
        return (Vec::new(), Vec::new());
    }
    let phrase_dict = get_builtin_speech_phrases(lexical_neutral_tone);
    let char_map = get_builtin_hanzi_map(lexical_neutral_tone);

    let simp_chars: Vec<char> = run_chars.iter().map(|&c| trad_to_simp_char(c)).collect();
    let mut pinyins = vec![String::new(); run_len];
    let mut locked = vec![false; run_len];
    let mut word_finals = vec![false; run_len];

    let mut simp_str = String::with_capacity(run_len * 3);
    let mut byte_offsets = Vec::with_capacity(run_len + 1);
    for &ch in &simp_chars {
        byte_offsets.push(simp_str.len());
        simp_str.push(ch);
    }
    byte_offsets.push(simp_str.len());

    // Optional jieba-rs segmentation + POS tags when `zh-jieba` feature is enabled
    let mut pos_tags: Vec<String> = Vec::new();
    if has_jieba_segmenter() {
        let segs = segment_hanzi_with_pos(&simp_str);
        if !segs.is_empty() {
            pos_tags = vec![String::new(); run_len];
            let mut cursor = 0usize;
            for (word, pos) in segs {
                let wlen = word.chars().count();
                if wlen == 0 || cursor + wlen > run_len {
                    break;
                }
                word_finals[cursor + wlen - 1] = true;
                for k in 0..wlen {
                    pos_tags[cursor + k] = pos.clone();
                }
                // Word-aligned phrase lookup first so word boundaries guide polyphone selection
                if (2..=4).contains(&wlen) {
                    if let Some(py_arr) = phrase_dict.get(word.as_str()) {
                        if py_arr.len() == wlen {
                            for k in 0..wlen {
                                pinyins[cursor + k] = py_arr[k].clone();
                                locked[cursor + k] = true;
                            }
                        }
                    }
                }
                cursor += wlen;
            }
        }
    }

    // O(1) longest-match phrase dictionary pass (4 -> 3 -> 2 chars) over unlocked positions
    let mut pos = 0;
    while pos < run_len {
        if locked[pos] {
            pos += 1;
            continue;
        }
        let mut matched_len = 0usize;
        for cand_len in [4usize, 3, 2] {
            if pos + cand_len > run_len {
                continue;
            }
            if locked[pos..pos + cand_len].iter().any(|&lk| lk) {
                continue;
            }
            let slice = &simp_str[byte_offsets[pos]..byte_offsets[pos + cand_len]];
            if let Some(py_arr) = phrase_dict.get(slice) {
                if py_arr.len() == cand_len {
                    for k in 0..cand_len {
                        pinyins[pos + k] = py_arr[k].clone();
                        locked[pos + k] = true;
                    }
                    if !has_jieba_segmenter() {
                        word_finals[pos + cand_len - 1] = true;
                    }
                    matched_len = cand_len;
                    break;
                }
            }
        }
        if matched_len > 0 {
            pos += matched_len;
            continue;
        }

        let orig_c = run_chars[pos];
        let simp_c = simp_chars[pos];
        if simp_c == '〇' {
            pinyins[pos] = "ling2".to_string();
            locked[pos] = true;
        } else if lexical_neutral_tone
            && simp_c == '过'
            && pos > 0
            && RESULTATIVE_VERBS_BEFORE_GUO.contains(&simp_chars[pos - 1])
        {
            pinyins[pos] = "guo4".to_string();
            locked[pos] = true;
        } else if let Some(py) = lookup_builtin_hanzi_char(char_map, orig_c) {
            pinyins[pos] = py.to_string();
            if !pos_tags.is_empty() && !pos_tags[pos].is_empty() {
                apply_jieba_pos_polyphone_hint(simp_c, &pos_tags[pos], &mut pinyins[pos]);
            }
        } else {
            locked[pos] = true;
        }
        pos += 1;
    }

    apply_contextual_polyphone_rules(&simp_chars, &mut pinyins, &locked);
    let no_user_locks = vec![false; run_len];
    apply_hanzi_run_post_fixups(
        &simp_chars,
        &mut pinyins,
        &no_user_locks,
        lexical_neutral_tone,
    );
    (pinyins, word_finals)
}

fn get_dictionary_candidates(
    ch: char,
    lexical_neutral_tone: bool,
) -> Vec<PolyphoneCandidateOption> {
    let simp_ch = trad_to_simp_char(ch);
    let mut raw_list: Vec<&str> = Vec::new();
    if let Some(poly) = get_polyphone_candidates(simp_ch) {
        raw_list.extend_from_slice(poly);
    }
    if let Some(base_py) =
        lookup_builtin_hanzi_char(get_builtin_hanzi_map(lexical_neutral_tone), ch)
    {
        if !raw_list.contains(&base_py) {
            raw_list.insert(0, base_py);
        }
    } else if simp_ch == '〇' {
        raw_list.push("ling2");
    }

    let mut deduped = Vec::new();
    let mut seen = HashSet::new();
    for item in &raw_list {
        if let Some(norm) = normalize_syllable(item, false) {
            if seen.insert(norm.num.clone()) {
                deduped.push(PolyphoneCandidateOption {
                    num: norm.num,
                    marked: norm.marked,
                });
            }
        }
    }
    if deduped.is_empty() {
        for item in &raw_list {
            if let Some(norm) = normalize_syllable(item, true) {
                if seen.insert(norm.num.clone()) {
                    deduped.push(PolyphoneCandidateOption {
                        num: norm.num,
                        marked: norm.marked,
                    });
                }
            }
        }
    }
    deduped
}

fn resolve_hanzi_candidates(
    ch: char,
    context_raw: &str,
    lexical_neutral_tone: bool,
) -> (String, String, Vec<PolyphoneCandidateOption>) {
    let dict_candidates = get_dictionary_candidates(ch, lexical_neutral_tone);
    let mut default_cand: Option<PolyphoneCandidateOption> = normalize_syllable(context_raw, false)
        .map(|n| PolyphoneCandidateOption {
            num: n.num,
            marked: n.marked,
        });

    if default_cand.is_none() {
        if !dict_candidates.is_empty() {
            let fallback = normalize_syllable(context_raw, true);
            let matches_dict = fallback
                .as_ref()
                .is_some_and(|fb| dict_candidates.iter().any(|c| c.num == fb.num));
            if let (true, Some(fb)) = (matches_dict, fallback) {
                default_cand = Some(PolyphoneCandidateOption {
                    num: fb.num,
                    marked: fb.marked,
                });
            } else {
                default_cand = Some(dict_candidates[0].clone());
            }
        } else if let Some(fb) = normalize_syllable(context_raw, true) {
            default_cand = Some(PolyphoneCandidateOption {
                num: fb.num,
                marked: fb.marked,
            });
        }
    }

    let Some(mut def) = default_cand else {
        return (String::new(), String::new(), Vec::new());
    };

    if !lexical_neutral_tone
        && def.num.ends_with('5')
        && !dict_candidates.is_empty()
        && matches!(dict_candidates[0].num.as_bytes().last(), Some(b'1'..=b'4'))
    {
        let stem = &def.num[..def.num.len() - 1];
        if let Some(cit) = dict_candidates.iter().find(|c| {
            c.num.len() > 1
                && &c.num[..c.num.len() - 1] == stem
                && matches!(c.num.as_bytes().last(), Some(b'1'..=b'4'))
        }) {
            def = cit.clone();
        }
    }

    let mut candidates = vec![def.clone()];
    let mut seen = HashSet::new();
    seen.insert(def.num.clone());
    for cand in dict_candidates {
        if seen.insert(cand.num.clone()) {
            candidates.push(cand);
        }
    }

    (def.num, def.marked, candidates)
}

fn make_pause_item(ch: char) -> UtteranceResolvedItem {
    UtteranceResolvedItem {
        index: -1,
        kind: UtteranceItemKind::Pause,
        char_str: ch.to_string(),
        pinyin_num: "/".to_string(),
        pinyin_marked: "/".to_string(),
        default_num: "/".to_string(),
        candidates: Vec::new(),
        is_polyphone: false,
        overridden: false,
        word_final: false,
    }
}

fn is_arabic_decimal_or_int(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if let Some((i, f)) = s.split_once('.') {
        !i.is_empty()
            && !f.is_empty()
            && i.bytes().all(|b| b.is_ascii_digit())
            && f.bytes().all(|b| b.is_ascii_digit())
    } else {
        s.bytes().all(|b| b.is_ascii_digit())
    }
}

fn trim_non_alnum_pinyin_edges(s: &str) -> String {
    let folded = fold_nfd_pinyin(s);
    let chars: Vec<char> = folded.chars().collect();
    let mut start = 0;
    while start < chars.len() && !chars[start].is_alphanumeric() {
        start += 1;
    }
    let mut end = chars.len();
    while end > start && !chars[end - 1].is_alphanumeric() && chars[end - 1] != ':' {
        end -= 1;
    }
    let mut cleaned: String = chars[start..end].iter().collect();
    if cleaned.ends_with(':') && !cleaned.ends_with("u:") && !cleaned.ends_with("U:") {
        cleaned = cleaned.trim_end_matches(':').to_string();
    }
    cleaned
}

pub(crate) fn is_mandarin_numeric_token(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    let body = trimmed
        .strip_suffix('%')
        .or_else(|| trimmed.strip_suffix('％'))
        .unwrap_or(trimmed);
    let body = body
        .strip_prefix('-')
        .or_else(|| body.strip_prefix('−'))
        .or_else(|| body.strip_prefix('+'))
        .unwrap_or(body);
    if is_arabic_decimal_or_int(body) {
        return true;
    }
    // Time HH:MM
    if let Some((hh, mm)) = body.split_once(':') {
        if !hh.is_empty()
            && hh.len() <= 2
            && mm.len() == 2
            && hh.bytes().all(|b| b.is_ascii_digit())
            && mm.bytes().all(|b| b.is_ascii_digit())
        {
            if let (Ok(h), Ok(m)) = (hh.parse::<u64>(), mm.parse::<u64>()) {
                return h <= 24 && m <= 59;
            }
        }
    }
    // Fraction A/B
    if let Some((num_s, den_s)) = body.split_once('/') {
        return !num_s.is_empty()
            && !den_s.is_empty()
            && num_s.bytes().all(|b| b.is_ascii_digit())
            && den_s.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn parse_non_hanzi_segment(
    segment: &str,
    out_items: &mut Vec<UtteranceResolvedItem>,
    next_hanzi: Option<char>,
) {
    let normalized = segment.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut token_buf = String::new();

    let flush_token = |buf: &mut String,
                       is_at_segment_end: bool,
                       out: &mut Vec<UtteranceResolvedItem>| {
        if buf.is_empty() {
            return;
        }
        let raw_tok = std::mem::take(buf);

        if is_mandarin_numeric_token(&raw_tok) {
            let is_year = is_at_segment_end
                && next_hanzi == Some('年')
                && raw_tok.len() == 4
                && raw_tok.bytes().all(|b| b.is_ascii_digit());
            let next_hz = if is_at_segment_end { next_hanzi } else { None };
            let num_syls = convert_arabic_number_to_syllables_with_next(&raw_tok, is_year, next_hz);
            for ns in num_syls {
                out.push(UtteranceResolvedItem {
                    index: -1,
                    kind: UtteranceItemKind::Number,
                    char_str: ns.char_str,
                    pinyin_num: ns.pinyin_num.clone(),
                    pinyin_marked: ns.pinyin_marked.clone(),
                    default_num: ns.pinyin_num.clone(),
                    candidates: vec![PolyphoneCandidateOption {
                        num: ns.pinyin_num,
                        marked: ns.pinyin_marked,
                    }],
                    is_polyphone: false,
                    overridden: false,
                    word_final: false,
                });
            }
            return;
        }

        let sub_parts: Vec<&str> = raw_tok.split('-').filter(|p| !p.is_empty()).collect();
        for (s_idx, part) in sub_parts.iter().enumerate() {
            let cleaned = trim_non_alnum_pinyin_edges(part);
            if cleaned.is_empty() {
                continue;
            }

            if cleaned.bytes().all(|b| b.is_ascii_digit()) {
                let is_year = is_at_segment_end
                    && s_idx + 1 == sub_parts.len()
                    && next_hanzi == Some('年')
                    && cleaned.len() == 4;
                let next_hz = if is_at_segment_end && s_idx + 1 == sub_parts.len() {
                    next_hanzi
                } else {
                    None
                };
                let num_syls =
                    convert_arabic_number_to_syllables_with_next(&cleaned, is_year, next_hz);
                for ns in num_syls {
                    out.push(UtteranceResolvedItem {
                        index: -1,
                        kind: UtteranceItemKind::Number,
                        char_str: ns.char_str,
                        pinyin_num: ns.pinyin_num.clone(),
                        pinyin_marked: ns.pinyin_marked.clone(),
                        default_num: ns.pinyin_num.clone(),
                        candidates: vec![PolyphoneCandidateOption {
                            num: ns.pinyin_num,
                            marked: ns.pinyin_marked,
                        }],
                        is_polyphone: false,
                        overridden: false,
                        word_final: false,
                    });
                }
                continue;
            }

            if cleaned.bytes().all(|b| b.is_ascii_uppercase()) {
                continue;
            }
            let ends_with_tone_digit = cleaned
                .as_bytes()
                .last()
                .is_some_and(|b| (b'0'..=b'5').contains(b))
                || (cleaned.ends_with('r')
                    && cleaned.len() >= 3
                    && (b'0'..=b'5').contains(&cleaned.as_bytes()[cleaned.len() - 2]));
            let has_explicit_tone = ends_with_tone_digit || has_pinyin_diacritic(&cleaned);
            if !has_explicit_tone {
                continue;
            }

            if let Some(norm) = normalize_syllable(&cleaned, false) {
                out.push(UtteranceResolvedItem {
                    index: -1,
                    kind: UtteranceItemKind::Pinyin,
                    char_str: cleaned,
                    pinyin_num: norm.num.clone(),
                    pinyin_marked: norm.marked.clone(),
                    default_num: norm.num.clone(),
                    candidates: vec![PolyphoneCandidateOption {
                        num: norm.num,
                        marked: norm.marked,
                    }],
                    is_polyphone: false,
                    overridden: false,
                    word_final: false,
                });
            }
        }
    };

    for i in 0..chars.len() {
        let ch = chars[i];
        // Decimal point inside number
        if ch == '.'
            && !token_buf.is_empty()
            && token_buf
                .strip_prefix('-')
                .or_else(|| token_buf.strip_prefix('−'))
                .unwrap_or(&token_buf)
                .bytes()
                .all(|b| b.is_ascii_digit())
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_digit()
        {
            token_buf.push(ch);
            continue;
        }
        // Fraction slash inside number (e.g. 1/3, 2/5)
        if ch == '/'
            && !token_buf.is_empty()
            && token_buf
                .strip_prefix('-')
                .or_else(|| token_buf.strip_prefix('−'))
                .unwrap_or(&token_buf)
                .bytes()
                .all(|b| b.is_ascii_digit())
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_digit()
        {
            token_buf.push(ch);
            continue;
        }
        // Time colon inside number (e.g. 3:30, 14:05)
        if ch == ':'
            && !token_buf.is_empty()
            && token_buf.len() <= 2
            && token_buf.bytes().all(|b| b.is_ascii_digit())
            && i + 2 < chars.len()
            && chars[i + 1].is_ascii_digit()
            && chars[i + 2].is_ascii_digit()
            && !chars.get(i + 3).is_some_and(|c| c.is_ascii_digit())
        {
            token_buf.push(ch);
            continue;
        }
        if is_pause_char(ch) {
            flush_token(&mut token_buf, false, out_items);
            out_items.push(make_pause_item(ch));
            continue;
        }
        if ch == ':' {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            if !matches!(prev, Some('u' | 'U' | 'ü' | 'Ü')) {
                flush_token(&mut token_buf, false, out_items);
                out_items.push(make_pause_item(ch));
                continue;
            }
        }
        if ch.is_whitespace() {
            let rest_is_space = chars[i + 1..].iter().all(|c| c.is_whitespace());
            flush_token(&mut token_buf, rest_is_space, out_items);
            continue;
        }
        token_buf.push(ch);
    }
    flush_token(&mut token_buf, true, out_items);
}

fn apply_compound_polyphone_fixups(_items: &mut [UtteranceResolvedItem]) {
    // Unified inside `apply_hanzi_run_post_fixups` (called in `resolve_contiguous_hanzi_run_with_boundaries`).
}

fn apply_lexical_neutral_tones_to_items(items: &mut [UtteranceResolvedItem]) {
    // Re-sync clause-final modal particles across multi-run pauses / user overrides
    let len = items.len();
    let mut grp_start = 0;
    for idx in 0..=len {
        let is_end = idx == len || items[idx].kind == UtteranceItemKind::Pause;
        if is_end {
            let span_len = idx - grp_start;
            if span_len >= 2 {
                let last = &mut items[idx - 1];
                if last.kind == UtteranceItemKind::Hanzi
                    && !last.overridden
                    && matches!(
                        last.char_str.as_str(),
                        "呀" | "啊" | "吧" | "呢" | "吗" | "啦" | "嘛" | "呐" | "咯" | "喽" | "呗"
                    )
                    && !last.pinyin_num.ends_with('5')
                {
                    let stem = last
                        .pinyin_num
                        .trim_end_matches(|c: char| ('0'..='5').contains(&c));
                    if !stem.is_empty() {
                        let marked = format_marked_pinyin(stem, 5);
                        let num = format!("{stem}5");
                        last.pinyin_num = num.clone();
                        last.pinyin_marked = marked;
                        last.default_num = num;
                    }
                }
            }
            grp_start = idx + 1;
        }
    }
}

pub fn resolve_utterance_input(
    raw_input: &str,
    polyphone_overrides: Option<&HashMap<usize, String>>,
    options: Option<&ResolveUtteranceOptions>,
) -> UtteranceResolution {
    let lexical_neutral_tone = options.is_none_or(|o| o.lexical_neutral_tone);
    let has_hz = contains_hanzi(raw_input);

    if !has_hz {
        let trimmed = raw_input.trim().to_string();
        let mut marked_pinyin = String::new();
        if !trimmed.is_empty() {
            let parsed = parse_pinyin_sequence(&trimmed, lexical_neutral_tone);
            if !parsed.is_empty() {
                marked_pinyin = parsed
                    .iter()
                    .filter_map(|tok| {
                        if tok.kind == PinyinTokenKind::Pause {
                            Some("/".to_string())
                        } else {
                            tok.marked.clone().or_else(|| tok.pinyin.clone())
                        }
                    })
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        return UtteranceResolution {
            raw: raw_input.to_string(),
            has_hanzi: false,
            display_text: String::new(),
            pinyin: trimmed,
            marked_pinyin,
            hanzi_count: 0,
            polyphone_count: 0,
            items: Vec::new(),
        };
    }

    let chars: Vec<char> = raw_input.chars().collect();
    let mut raw_items: Vec<UtteranceResolvedItem> = Vec::new();
    let mut pending_non_zh = String::new();
    let mut hanzi_index: usize = 0;

    let mut pos = 0;
    while pos < chars.len() {
        let ch = chars[pos];
        if !is_hanzi_char(ch) {
            pending_non_zh.push(ch);
            pos += 1;
            continue;
        }

        if !pending_non_zh.is_empty() {
            parse_non_hanzi_segment(&pending_non_zh, &mut raw_items, Some(ch));
            pending_non_zh.clear();
        }

        let run_start = pos;
        while pos < chars.len() && is_hanzi_char(chars[pos]) {
            pos += 1;
        }
        let run_chars = &chars[run_start..pos];
        let (run_pinyins, word_finals) =
            resolve_contiguous_hanzi_run_with_boundaries(run_chars, lexical_neutral_tone);

        for (k, &hz_ch) in run_chars.iter().enumerate() {
            let idx = hanzi_index;
            hanzi_index += 1;

            let ctx_py = &run_pinyins[k];
            let (default_num, default_marked, candidates) =
                resolve_hanzi_candidates(hz_ch, ctx_py, lexical_neutral_tone);

            let override_norm = polyphone_overrides
                .and_then(|m| m.get(&idx))
                .and_then(|ov| normalize_syllable(ov, false));
            let has_active_override = override_norm
                .as_ref()
                .is_some_and(|on| !default_num.is_empty() && on.num != default_num);

            let (pinyin_num, pinyin_marked) =
                if let (true, Some(on)) = (has_active_override, override_norm) {
                    (on.num, on.marked)
                } else {
                    (default_num.clone(), default_marked)
                };

            let is_poly = candidates.len() > 1;
            raw_items.push(UtteranceResolvedItem {
                index: idx as isize,
                kind: UtteranceItemKind::Hanzi,
                char_str: hz_ch.to_string(),
                pinyin_num,
                pinyin_marked,
                default_num,
                candidates,
                is_polyphone: is_poly,
                overridden: has_active_override,
                word_final: word_finals[k],
            });
        }
    }

    if !pending_non_zh.is_empty() {
        parse_non_hanzi_segment(&pending_non_zh, &mut raw_items, None);
    }

    let mut items: Vec<UtteranceResolvedItem> = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        if item.kind == UtteranceItemKind::Pause
            && (items.is_empty()
                || items
                    .last()
                    .is_some_and(|l| l.kind == UtteranceItemKind::Pause))
        {
            continue;
        }
        items.push(item);
    }
    while items
        .last()
        .is_some_and(|l| l.kind == UtteranceItemKind::Pause)
    {
        items.pop();
    }

    apply_compound_polyphone_fixups(&mut items);
    if lexical_neutral_tone {
        apply_lexical_neutral_tones_to_items(&mut items);
    }

    let hanzi_count = items
        .iter()
        .filter(|it| it.kind == UtteranceItemKind::Hanzi)
        .count();
    let polyphone_count = items
        .iter()
        .filter(|it| it.kind == UtteranceItemKind::Hanzi && it.is_polyphone)
        .count();
    let display_text: String = items
        .iter()
        .filter(|it| {
            matches!(
                it.kind,
                UtteranceItemKind::Hanzi | UtteranceItemKind::Number
            )
        })
        .map(|it| it.char_str.as_str())
        .collect();
    let pinyin: String = items
        .iter()
        .map(|it| it.pinyin_num.as_str())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let marked_pinyin: String = items
        .iter()
        .map(|it| it.pinyin_marked.as_str())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    UtteranceResolution {
        raw: raw_input.to_string(),
        has_hanzi: true,
        display_text,
        pinyin,
        marked_pinyin,
        hanzi_count,
        polyphone_count,
        items,
    }
}

pub fn hanzi_to_pinyin(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if contains_hanzi(trimmed) {
        return resolve_utterance_input(trimmed, None, None).pinyin;
    }
    if is_mandarin_numeric_token(trimmed) {
        return convert_arabic_number_to_mandarin(trimmed);
    }
    let parsed = parse_pinyin_sequence(trimmed, true);
    if parsed.is_empty() {
        return trimmed.to_string();
    }
    parsed
        .into_iter()
        .filter_map(|tok| match tok.kind {
            PinyinTokenKind::Pause => Some("/".to_string()),
            PinyinTokenKind::Syllable => tok.pinyin,
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[inline]
fn is_singing_melisma_token(s: &str) -> bool {
    matches!(s, "-" | "~" | "ー" | "_slur_")
}

#[inline]
fn is_singing_rest_token(lower: &str) -> bool {
    matches!(
        lower,
        "" | "r" | "rest" | "sil" | "_" | "0" | "breath" | "br" | "inhale" | "换气" | "吸气" | "^"
    )
}

fn split_annotated_lyric(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim();
    let (head, rest, close) = if let Some((h, r)) = trimmed.split_once('(') {
        (h, r, ')')
    } else if let Some((h, r)) = trimmed.split_once('[') {
        (h, r, ']')
    } else {
        return None;
    };
    let py = rest.strip_suffix(close)?;
    if head.is_empty() || head.is_ascii() || py.is_empty() {
        return None;
    }
    Some((head, py))
}

struct SingingClauseSlot {
    ch: char,
    out_idx: Option<usize>,
    explicit_py: Option<String>,
    erhua: bool,
}

pub fn resolve_singing_hanzi_sequence(chars: &[String]) -> Vec<Option<String>> {
    let count = chars.len();
    let mut out: Vec<Option<String>> = vec![None; count];
    let mut clause_slots: Vec<SingingClauseSlot> = Vec::new();
    let mut seen_any_lyric = false;

    let singing_map = get_builtin_singing_hanzi_map();
    let singing_phrases = get_builtin_singing_polyphone_phrases();
    let phrase_buckets = get_builtin_singing_phrase_buckets();

    let flush_clause = |slots: &mut Vec<SingingClauseSlot>, out_vec: &mut [Option<String>]| {
        if slots.is_empty() {
            return;
        }
        let c_chars: Vec<char> = slots.iter().map(|s| trad_to_simp_char(s.ch)).collect();
        let n = c_chars.len();
        let mut pinyins: Vec<String> = Vec::with_capacity(n);
        let mut unknown_flags = vec![false; n];
        let mut locked = vec![false; n];

        for (k, slot) in slots.iter().enumerate() {
            if let Some(exp) = &slot.explicit_py {
                pinyins.push(exp.clone());
                locked[k] = true;
            } else if let Some(py) = lookup_builtin_hanzi_char(singing_map, slot.ch) {
                pinyins.push(py.to_string());
            } else if slot.ch == '〇' {
                pinyins.push("ling2".to_string());
                locked[k] = true;
            } else {
                pinyins.push(String::new());
                unknown_flags[k] = true;
                locked[k] = true;
            }
        }

        let mut pos = 0;
        while pos < n {
            if locked[pos] {
                pos += 1;
                continue;
            }
            let mut matched_len = 0;
            for (b_idx, bucket) in phrase_buckets.iter().enumerate() {
                if bucket.is_empty() {
                    continue;
                }
                let len = 4 - b_idx;
                if pos + len > n {
                    continue;
                }
                if locked[pos..pos + len].iter().any(|&lk| lk) {
                    continue;
                }
                let sub: String = c_chars[pos..pos + len].iter().collect();
                if let Some(py_seq) = singing_phrases.get(&sub) {
                    if py_seq.len() == len {
                        for m in 0..len {
                            pinyins[pos + m] = py_seq[m].clone();
                            locked[pos + m] = true;
                        }
                        matched_len = len;
                        break;
                    }
                }
            }
            pos += if matched_len > 0 { matched_len } else { 1 };
        }

        apply_contextual_polyphone_rules(&c_chars, &mut pinyins, &locked);

        for (k, slot) in slots.iter().enumerate() {
            let Some(ni) = slot.out_idx else {
                continue;
            };
            if unknown_flags[k] || pinyins[k].is_empty() {
                out_vec[ni] = None;
                continue;
            }
            let mut py = pinyins[k].clone();
            if slot.erhua && !py.ends_with('r') {
                let bytes = py.as_bytes();
                if bytes.len() >= 2 && (b'0'..=b'5').contains(&bytes[bytes.len() - 1]) {
                    let base = &py[..py.len() - 1];
                    let td = bytes[bytes.len() - 1] as char;
                    if !base.ends_with('r') {
                        py = format!("{base}{td}r");
                    }
                } else {
                    py.push('r');
                }
            }
            out_vec[ni] = Some(py);
        }

        slots.clear();
    };

    for (i, raw_orig) in chars.iter().enumerate() {
        let raw = raw_orig.trim();
        let lower = raw.to_lowercase();

        if is_singing_rest_token(&lower) {
            flush_clause(&mut clause_slots, &mut out);
            continue;
        }

        if is_singing_melisma_token(raw) && seen_any_lyric {
            continue;
        }

        seen_any_lyric = true;

        if let Some((hz_part, exp_py)) = split_annotated_lyric(raw) {
            let hz_chars: Vec<char> = hz_part.chars().filter(|&c| is_hanzi_char(c)).collect();
            let is_er = hz_chars.len() >= 2 && hz_chars[hz_chars.len() - 1] == '儿';
            let main_char = if is_er {
                hz_chars[hz_chars.len() - 2]
            } else {
                hz_chars.first().copied().unwrap_or('啊')
            };
            let exp_erhua = is_er
                || exp_py.to_ascii_lowercase().ends_with('r')
                || (exp_py.len() >= 2
                    && exp_py.as_bytes()[exp_py.len() - 1].is_ascii_digit()
                    && exp_py.as_bytes()[exp_py.len() - 2].eq_ignore_ascii_case(&b'r'));
            clause_slots.push(SingingClauseSlot {
                ch: main_char,
                out_idx: Some(i),
                explicit_py: Some(exp_py.to_string()),
                erhua: exp_erhua,
            });
            continue;
        }

        if contains_hanzi(raw) {
            let hz_chars: Vec<char> = raw.chars().filter(|&c| is_hanzi_char(c)).collect();
            if hz_chars.len() >= 2 && hz_chars[hz_chars.len() - 1] == '儿' {
                let pair = format!(
                    "{}{}",
                    hz_chars[hz_chars.len() - 2],
                    hz_chars[hz_chars.len() - 1]
                );
                if !NON_ERHUA_DISYLLABLES.contains(&pair.as_str()) {
                    for &p_ch in &hz_chars[..hz_chars.len() - 2] {
                        clause_slots.push(SingingClauseSlot {
                            ch: p_ch,
                            out_idx: None,
                            explicit_py: None,
                            erhua: false,
                        });
                    }
                    let stem_char = hz_chars[hz_chars.len() - 2];
                    clause_slots.push(SingingClauseSlot {
                        ch: stem_char,
                        out_idx: Some(i),
                        explicit_py: None,
                        erhua: true,
                    });
                    continue;
                }
            }
            if let Some(&ch) = hz_chars.first() {
                clause_slots.push(SingingClauseSlot {
                    ch,
                    out_idx: Some(i),
                    explicit_py: None,
                    erhua: false,
                });
                continue;
            }
        }

        flush_clause(&mut clause_slots, &mut out);
    }

    flush_clause(&mut clause_slots, &mut out);
    out
}
