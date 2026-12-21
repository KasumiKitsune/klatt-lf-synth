use crate::lexicon_data::{
    ARPABET_CONSONANTS, ARPABET_VOWELS, CLAUSE_FINAL_ENCLITIC_PRONOUNS,
    CONNECTED_LEXICAL_REDUCTIONS, DIGRAPHS, ENGLISH_LETTER_NAMES, ENGLISH_LEXICON, EN_NUM_ONES,
    EN_NUM_ORDINAL_ONES, EN_NUM_ORDINAL_TENS, EN_NUM_TENS, FUNCTION_WEAK_FORMS,
    IRREGULAR_CONTRACTIONS, KNOWN_ACRONYMS, MONOMORPHEMIC_ED, MONOMORPHEMIC_ING, MONOMORPHEMIC_S,
    MONOSYLLABLE_OW_LONG, PRONOUNCEABLE_ACRONYMS,
};
use crate::types::EnglishG2PResult;
use std::sync::{Arc, OnceLock, RwLock};

pub type EnglishG2PResolver = dyn Fn(&str) -> Option<EnglishG2PResult> + Send + Sync + 'static;

fn g2p_slot() -> &'static RwLock<Option<Arc<EnglishG2PResolver>>> {
    static SLOT: OnceLock<RwLock<Option<Arc<EnglishG2PResolver>>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

pub fn register_english_g2p<F>(resolver: F)
where
    F: Fn(&str) -> Option<EnglishG2PResult> + Send + Sync + 'static,
{
    if let Ok(mut guard) = g2p_slot().write() {
        *guard = Some(Arc::new(resolver));
    }
}

pub fn clear_english_g2p() {
    if let Ok(mut guard) = g2p_slot().write() {
        *guard = None;
    }
}

pub fn has_english_g2p() -> bool {
    g2p_slot().read().map(|g| g.is_some()).unwrap_or(false)
}

fn is_non_empty_g2p_result(res: &Option<EnglishG2PResult>) -> bool {
    match res {
        Some(EnglishG2PResult::Text(s)) => !s.trim().is_empty(),
        Some(EnglishG2PResult::Tokens(arr)) => arr.iter().any(|t| !t.trim().is_empty()),
        None => false,
    }
}

pub fn resolve_external_english_g2p(raw_word: &str) -> Option<EnglishG2PResult> {
    let resolver = {
        let guard = g2p_slot().read().ok()?;
        guard.clone()?
    };
    let clean_word = trim_non_alnum_apostrophe(raw_word);
    if clean_word.is_empty() {
        return None;
    }

    let mut res = resolver(clean_word);
    if !is_non_empty_g2p_result(&res) {
        let lower = clean_word.to_ascii_lowercase();
        if lower != clean_word {
            res = resolver(&lower);
        }
    }
    if is_non_empty_g2p_result(&res) {
        res
    } else {
        None
    }
}

#[inline]
pub(crate) fn map_lookup(
    table: &[(&'static str, &'static str)],
    key: &str,
) -> Option<&'static str> {
    table
        .binary_search_by_key(&key, |&(k, _)| k)
        .ok()
        .map(|idx| table[idx].1)
}

#[inline]
pub(crate) fn set_contains(set: &[&'static str], key: &str) -> bool {
    set.binary_search(&key).is_ok()
}

/// Exact lowercase lookup in `ENGLISH_LEXICON`.
#[inline]
pub(crate) fn lookup_english_lexicon_exact(word: &str) -> Option<&'static str> {
    map_lookup(ENGLISH_LEXICON, word)
}

/// Public lookup across core `ENGLISH_LEXICON` and embedded compact CMUdict layers (case-insensitive, trimmed).
pub fn lookup_english_lexicon(word: &str) -> Option<&'static str> {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('\u{2019}') && trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
        return lookup_english_lexicon_exact(trimmed)
            .or_else(|| crate::compact_dict::lookup_compact_static(trimmed));
    }
    let lower = trimmed.replace('\u{2019}', "'").to_ascii_lowercase();
    lookup_english_lexicon_exact(&lower)
        .or_else(|| crate::compact_dict::lookup_compact_static(&lower))
}

#[inline]
pub fn is_arpabet_vowel(sym: &str) -> bool {
    set_contains(ARPABET_VOWELS, sym)
}

#[inline]
pub fn is_arpabet_consonant(sym: &str) -> bool {
    set_contains(ARPABET_CONSONANTS, sym)
}

#[inline]
pub(crate) fn lookup_weak_form(word: &str) -> Option<&'static str> {
    map_lookup(FUNCTION_WEAK_FORMS, word)
}

#[inline]
pub(crate) fn lookup_connected_reduction(word: &str) -> Option<&'static str> {
    map_lookup(CONNECTED_LEXICAL_REDUCTIONS, word)
}

#[inline]
pub(crate) fn lookup_clause_final_enclitic(word: &str) -> Option<&'static str> {
    map_lookup(CLAUSE_FINAL_ENCLITIC_PRONOUNS, word)
}

#[inline]
pub(crate) fn lookup_letter_name(ch: &str) -> Option<&'static str> {
    map_lookup(ENGLISH_LETTER_NAMES, ch)
}

#[inline]
pub(crate) fn is_known_acronym(word: &str) -> bool {
    set_contains(KNOWN_ACRONYMS, word)
}

#[inline]
pub(crate) fn lookup_pronounceable_acronym(word: &str) -> Option<&'static str> {
    map_lookup(PRONOUNCEABLE_ACRONYMS, word)
}

#[inline]
pub(crate) fn lookup_irregular_contraction(word: &str) -> Option<&'static str> {
    map_lookup(IRREGULAR_CONTRACTIONS, word)
}

#[inline]
pub(crate) fn trim_non_alnum_apostrophe(s: &str) -> &str {
    s.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
}

#[inline]
fn is_aeiou(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

#[inline]
fn is_aeiouy(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

#[inline]
fn is_stem_single_cons(b: u8) -> bool {
    matches!(
        b,
        b'b' | b'c'
            | b'd'
            | b'f'
            | b'g'
            | b'h'
            | b'j'
            | b'k'
            | b'l'
            | b'm'
            | b'n'
            | b'p'
            | b'r'
            | b's'
            | b't'
            | b'v'
            | b'z'
    )
}

pub(crate) fn english_cardinal_to_words(n: u64) -> Vec<(&'static str, &'static str)> {
    const ONES_WORDS: &[&str] = &[
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS_WORDS: &[&str] = &[
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    if n < 20 {
        let i = n as usize;
        return vec![(ONES_WORDS[i], EN_NUM_ONES[i])];
    }
    if n < 100 {
        let t = (n / 10) as usize;
        let o = (n % 10) as usize;
        return if o == 0 {
            vec![(TENS_WORDS[t], EN_NUM_TENS[t])]
        } else {
            vec![
                (TENS_WORDS[t], EN_NUM_TENS[t]),
                (ONES_WORDS[o], EN_NUM_ONES[o]),
            ]
        };
    }
    if n < 1000 {
        let h = (n / 100) as usize;
        let rem = n % 100;
        let mut out = vec![
            (ONES_WORDS[h], EN_NUM_ONES[h]),
            ("hundred", "HH AH1 N D R AX0 D"),
        ];
        if rem > 0 {
            out.extend(english_cardinal_to_words(rem));
        }
        return out;
    }
    const SCALES: &[(u64, &str, &str)] = &[
        (1_000_000_000_000, "trillion", "T R IH1 L Y AX0 N"),
        (1_000_000_000, "billion", "B IH1 L Y AX0 N"),
        (1_000_000, "million", "M IH1 L Y AX0 N"),
        (1_000, "thousand", "TH AW1 Z AX0 N D"),
    ];
    let mut out = Vec::new();
    let mut rem = n;
    for &(scale, w_lbl, a_lbl) in SCALES {
        if rem >= scale {
            let chunk = rem / scale;
            rem %= scale;
            out.extend(english_cardinal_to_words(chunk));
            out.push((w_lbl, a_lbl));
        }
    }
    if rem > 0 {
        out.extend(english_cardinal_to_words(rem));
    }
    out
}

pub(crate) fn english_number_to_word_arpabets(num_str: &str) -> Vec<(String, String)> {
    const DIGIT_WORDS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    let trimmed = num_str.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let (is_neg, body) = if let Some(rest) = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('\u{2212}'))
    {
        (true, rest.trim())
    } else {
        (false, trimmed)
    };
    let mut out: Vec<(String, String)> = Vec::new();
    if is_neg {
        out.push(("minus".to_string(), "M AY1 N AX0 S".to_string()));
    }
    let body_no_commas: String = body.chars().filter(|&c| c != ',').collect();

    if let Some((int_part, frac_part)) = body_no_commas.split_once('.') {
        if !frac_part.is_empty()
            && frac_part.bytes().all(|b| b.is_ascii_digit())
            && int_part.bytes().all(|b| b.is_ascii_digit())
        {
            if int_part.is_empty() {
                out.push(("zero".to_string(), EN_NUM_ONES[0].to_string()));
            } else if int_part.len() > 12 || (int_part.len() > 1 && int_part.starts_with('0')) {
                for b in int_part.bytes() {
                    let d = (b - b'0') as usize;
                    out.push((DIGIT_WORDS[d].to_string(), EN_NUM_ONES[d].to_string()));
                }
            } else if let Ok(n) = int_part.parse::<u64>() {
                for (w, a) in english_cardinal_to_words(n) {
                    out.push((w.to_string(), a.to_string()));
                }
            }
            out.push(("point".to_string(), "P OY1 N T".to_string()));
            for b in frac_part.bytes() {
                let d = (b - b'0') as usize;
                out.push((DIGIT_WORDS[d].to_string(), EN_NUM_ONES[d].to_string()));
            }
            return out;
        }
    }

    let digits: String = body_no_commas
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return Vec::new();
    }
    if digits.len() > 12 || (digits.len() > 1 && digits.starts_with('0')) {
        for b in digits.bytes() {
            let d = (b - b'0') as usize;
            out.push((DIGIT_WORDS[d].to_string(), EN_NUM_ONES[d].to_string()));
        }
    } else if let Ok(n) = digits.parse::<u64>() {
        let has_comma = body.contains(',');
        if !is_neg && !has_comma && (1900..=2099).contains(&n) {
            let hi = n / 100;
            let lo = n % 100;
            if n == 2000 {
                out.push(("two".to_string(), "T UW1".to_string()));
                out.push(("thousand".to_string(), "TH AW1 Z AX0 N D".to_string()));
            } else if (2001..=2009).contains(&n) {
                out.push(("two".to_string(), "T UW1".to_string()));
                out.push(("thousand".to_string(), "TH AW1 Z AX0 N D".to_string()));
                out.push((
                    DIGIT_WORDS[lo as usize].to_string(),
                    EN_NUM_ONES[lo as usize].to_string(),
                ));
            } else if lo == 0 {
                for (w, a) in english_cardinal_to_words(hi) {
                    out.push((w.to_string(), a.to_string()));
                }
                out.push(("hundred".to_string(), "HH AH1 N D R AX0 D".to_string()));
            } else if lo < 10 {
                for (w, a) in english_cardinal_to_words(hi) {
                    out.push((w.to_string(), a.to_string()));
                }
                out.push(("oh".to_string(), "OW1".to_string()));
                out.push((
                    DIGIT_WORDS[lo as usize].to_string(),
                    EN_NUM_ONES[lo as usize].to_string(),
                ));
            } else {
                for (w, a) in english_cardinal_to_words(hi) {
                    out.push((w.to_string(), a.to_string()));
                }
                for (w, a) in english_cardinal_to_words(lo) {
                    out.push((w.to_string(), a.to_string()));
                }
            }
        } else {
            for (w, a) in english_cardinal_to_words(n) {
                out.push((w.to_string(), a.to_string()));
            }
        }
    }
    out
}

pub(crate) fn is_numeric_literal_str(s: &str) -> bool {
    is_numeric_literal(s)
}

pub(crate) fn spell_acronym_to_word_arpabets(raw_word: &str) -> Option<Vec<(String, String)>> {
    let trimmed = raw_word.trim();
    let alpha_raw = trim_non_alnum_apostrophe(trimmed);
    if alpha_raw.is_empty() || is_numeric_literal(alpha_raw) {
        return None;
    }
    let lower_alpha = alpha_raw.to_ascii_lowercase();
    if parse_ordinal_number(&lower_alpha).is_some()
        || lookup_pronounceable_acronym(&lower_alpha).is_some()
    {
        return None;
    }
    let is_upper_2_5 =
        (2..=5).contains(&alpha_raw.len()) && alpha_raw.bytes().all(|b| b.is_ascii_uppercase());
    let has_upper_vowel = alpha_raw
        .bytes()
        .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'));
    if !(is_known_acronym(&lower_alpha)
        || is_short_alphanumeric_code(&lower_alpha)
        || (is_upper_2_5 && !is_known_english_word(&lower_alpha) && !has_upper_vowel))
    {
        return None;
    }
    let mut parts: Vec<(String, String)> = Vec::new();
    for ch in alpha_raw.chars() {
        if ch.is_ascii_digit() {
            let d = (ch as u8 - b'0') as usize;
            parts.push((ch.to_string(), EN_NUM_ONES[d].to_string()));
        } else if ch.is_ascii_alphabetic() {
            let mut buf = [0u8; 4];
            let s = ch.to_ascii_lowercase().encode_utf8(&mut buf);
            if let Some(arpa) = lookup_letter_name(s) {
                parts.push((ch.to_ascii_uppercase().to_string(), arpa.to_string()));
            }
        }
    }
    if parts.len() >= 2 {
        let last_idx = parts.len() - 1;
        for (_, arpa) in &mut parts[..last_idx] {
            *arpa = demote_primary_stress(arpa);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

pub(crate) fn english_cardinal_to_arpabet(n: u64) -> String {
    if n < 20 {
        return EN_NUM_ONES[n as usize].to_string();
    }
    if n < 100 {
        let t = (n / 10) as usize;
        let o = (n % 10) as usize;
        return if o == 0 {
            EN_NUM_TENS[t].to_string()
        } else {
            format!("{} {}", EN_NUM_TENS[t], EN_NUM_ONES[o])
        };
    }
    if n < 1000 {
        let h = (n / 100) as usize;
        let rem = n % 100;
        let head = format!("{} HH AH1 N D R AX0 D", EN_NUM_ONES[h]);
        return if rem == 0 {
            head
        } else {
            format!("{} {}", head, english_cardinal_to_arpabet(rem))
        };
    }
    const SCALES: &[(u64, &str)] = &[
        (1_000_000_000_000, "T R IH1 L Y AX0 N"),
        (1_000_000_000, "B IH1 L Y AX0 N"),
        (1_000_000, "M IH1 L Y AX0 N"),
        (1_000, "TH AW1 Z AX0 N D"),
    ];
    let mut parts: Vec<String> = Vec::new();
    let mut rem = n;
    for &(scale, label) in SCALES {
        if rem >= scale {
            let chunk = rem / scale;
            rem %= scale;
            parts.push(format!("{} {label}", english_cardinal_to_arpabet(chunk)));
        }
    }
    if rem > 0 {
        parts.push(english_cardinal_to_arpabet(rem));
    }
    parts.join(" ")
}

pub(crate) fn english_ordinal_to_arpabet(n: u64) -> String {
    if n < 20 {
        return EN_NUM_ORDINAL_ONES[n as usize].to_string();
    }
    if n < 100 {
        let t = (n / 10) as usize;
        let o = (n % 10) as usize;
        return if o == 0 {
            EN_NUM_ORDINAL_TENS[t].to_string()
        } else {
            format!("{} {}", EN_NUM_TENS[t], EN_NUM_ORDINAL_ONES[o])
        };
    }
    if n < 1000 {
        let h = (n / 100) as usize;
        let rem = n % 100;
        return if rem == 0 {
            format!("{} HH AH1 N D R AX0 D TH", EN_NUM_ONES[h])
        } else {
            format!(
                "{} HH AH1 N D R AX0 D {}",
                EN_NUM_ONES[h],
                english_ordinal_to_arpabet(rem)
            )
        };
    }
    if n.is_multiple_of(1000) {
        format!("{} TH", english_cardinal_to_arpabet(n))
    } else {
        let hi = (n / 1000) * 1000;
        let rem = n % 1000;
        format!(
            "{} {}",
            english_cardinal_to_arpabet(hi),
            english_ordinal_to_arpabet(rem)
        )
    }
}

fn spell_digits_to_arpabet(digits: &str) -> String {
    digits
        .bytes()
        .filter(|b| b.is_ascii_digit())
        .map(|b| EN_NUM_ONES[(b - b'0') as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_ordinal_number(lower: &str) -> Option<u64> {
    let suffix_len = if lower.ends_with("st")
        || lower.ends_with("nd")
        || lower.ends_with("rd")
        || lower.ends_with("th")
    {
        2
    } else {
        return None;
    };
    let num_part = &lower[..lower.len() - suffix_len];
    if num_part.is_empty() || !num_part.bytes().all(|b| b.is_ascii_digit() || b == b',') {
        return None;
    }
    let clean: String = num_part.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.is_empty() || clean.len() > 12 {
        return None;
    }
    let n = clean.parse::<u64>().ok()?;
    let suf = &lower[lower.len() - 2..];
    let mod100 = n % 100;
    let mod10 = n % 10;
    let expected = if (11..=13).contains(&mod100) {
        "th"
    } else {
        match mod10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    if suf == expected {
        Some(n)
    } else {
        None
    }
}

pub fn english_number_to_arpabet(num_str: &str) -> String {
    let trimmed = num_str.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (is_neg, body) = if let Some(rest) = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('\u{2212}'))
    {
        (true, rest.trim())
    } else {
        (false, trimmed)
    };
    let body_no_commas: String = body.chars().filter(|&c| c != ',').collect();

    // Decimal numbers: e.g. 3.14 -> three point one four
    if let Some((int_part, frac_part)) = body_no_commas.split_once('.') {
        if !frac_part.is_empty()
            && frac_part.bytes().all(|b| b.is_ascii_digit())
            && int_part.bytes().all(|b| b.is_ascii_digit())
        {
            let int_arpa = if int_part.is_empty() {
                EN_NUM_ONES[0].to_string()
            } else if int_part.len() > 12 || (int_part.len() > 1 && int_part.starts_with('0')) {
                spell_digits_to_arpabet(int_part)
            } else if let Ok(n) = int_part.parse::<u64>() {
                english_cardinal_to_arpabet(n)
            } else {
                spell_digits_to_arpabet(int_part)
            };
            let frac_arpa = spell_digits_to_arpabet(frac_part);
            let combined = format!("{int_arpa} P OY1 N T {frac_arpa}");
            return if is_neg {
                format!("M AY1 N AX0 S {combined}")
            } else {
                combined
            };
        }
    }

    let digits: String = body_no_commas
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return String::new();
    }
    let core = if digits.len() > 12 || (digits.len() > 1 && digits.starts_with('0')) {
        spell_digits_to_arpabet(&digits)
    } else if let Ok(n) = digits.parse::<u64>() {
        // Natural 4-digit year pronunciation for bare 1900..=2099 (unless formatted with comma like "2,000")
        let has_comma = body.contains(',');
        if !is_neg && !has_comma && (1900..=2099).contains(&n) {
            let hi = n / 100;
            let lo = n % 100;
            if n == 2000 {
                "T UW1 TH AW1 Z AX0 N D".to_string()
            } else if (2001..=2009).contains(&n) {
                format!("T UW1 TH AW1 Z AX0 N D {}", EN_NUM_ONES[lo as usize])
            } else if lo == 0 {
                format!("{} HH AH1 N D R AX0 D", english_cardinal_to_arpabet(hi))
            } else if lo < 10 {
                format!(
                    "{} OW1 {}",
                    english_cardinal_to_arpabet(hi),
                    EN_NUM_ONES[lo as usize]
                )
            } else {
                format!(
                    "{} {}",
                    english_cardinal_to_arpabet(hi),
                    english_cardinal_to_arpabet(lo)
                )
            }
        } else {
            english_cardinal_to_arpabet(n)
        }
    } else {
        spell_digits_to_arpabet(&digits)
    };

    if is_neg {
        format!("M AY1 N AX0 S {core}")
    } else {
        core
    }
}

fn strip_stress_digit(phone: &str) -> &str {
    phone.trim_end_matches(['0', '1', '2'])
}

fn append_plural_or_possessive_allomorph(stem_arpa: &str) -> String {
    let trimmed = stem_arpa.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let last_phone = trimmed
        .split_whitespace()
        .last()
        .map(strip_stress_digit)
        .unwrap_or("");
    if matches!(last_phone, "S" | "Z" | "SH" | "ZH" | "CH" | "JH") {
        format!("{trimmed} IH0 Z")
    } else if matches!(last_phone, "P" | "T" | "K" | "F" | "TH") {
        format!("{trimmed} S")
    } else {
        format!("{trimmed} Z")
    }
}

fn append_past_ed_allomorph(stem_arpa: &str) -> String {
    let trimmed = stem_arpa.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let last_phone = trimmed
        .split_whitespace()
        .last()
        .map(strip_stress_digit)
        .unwrap_or("");
    if matches!(last_phone, "T" | "D" | "DX") {
        format!("{trimmed} IH0 D")
    } else if matches!(last_phone, "P" | "K" | "F" | "TH" | "S" | "SH" | "CH") {
        format!("{trimmed} T")
    } else {
        format!("{trimmed} D")
    }
}

fn demote_primary_stress(arpa: &str) -> String {
    arpa.split_whitespace()
        .map(|tok| {
            if let Some(base) = tok.strip_suffix('1') {
                format!("{base}2")
            } else {
                tok.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn spell_letters_to_arpabet(letters: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for ch in letters.chars() {
        if ch.is_ascii_digit() {
            let d = (ch as u8 - b'0') as usize;
            parts.push(EN_NUM_ONES[d].to_string());
        } else if ch.is_ascii_alphabetic() {
            let mut buf = [0u8; 4];
            let s = ch.to_ascii_lowercase().encode_utf8(&mut buf);
            if let Some(arpa) = lookup_letter_name(s) {
                parts.push(arpa.to_string());
            }
        }
    }
    if parts.len() >= 2 {
        let last_idx = parts.len() - 1;
        for item in &mut parts[..last_idx] {
            *item = demote_primary_stress(item);
        }
    }
    parts.join(" ")
}

const MONOMORPHEMIC_ER: &[&str] = &[
    "anger",
    "beer",
    "career",
    "cheer",
    "deer",
    "engineer",
    "finger",
    "flower",
    "here",
    "hunger",
    "mere",
    "peer",
    "pioneer",
    "power",
    "sheer",
    "shower",
    "steer",
    "there",
    "tower",
    "volunteer",
    "wander",
    "were",
    "where",
    "wonder",
];

const MONOMORPHEMIC_EST: &[&str] = &[
    "arrest", "contest", "digest", "earnest", "forest", "harvest", "honest", "interest", "invest",
    "manifest", "modest", "protest", "request", "tempest",
];

pub fn fallback_english_word_to_arpabet(raw_word: &str) -> String {
    fallback_english_word_to_arpabet_inner(raw_word, 0)
}

fn is_numeric_literal(s: &str) -> bool {
    let body = s
        .strip_prefix('-')
        .or_else(|| s.strip_prefix('\u{2212}'))
        .unwrap_or(s);
    if body.is_empty() {
        return false;
    }
    let mut dot_count = 0usize;
    let mut digit_count = 0usize;
    for b in body.bytes() {
        if b.is_ascii_digit() {
            digit_count += 1;
        } else if b == b'.' {
            dot_count += 1;
            if dot_count > 1 {
                return false;
            }
        } else if b == b',' {
            // allow thousand separators
        } else {
            return false;
        }
    }
    digit_count > 0
}

fn is_short_alphanumeric_code(s: &str) -> bool {
    let len = s.len();
    if !(2..=6).contains(&len) {
        return false;
    }
    let has_alpha = s.bytes().any(|b| b.is_ascii_alphabetic());
    let has_digit = s.bytes().any(|b| b.is_ascii_digit());
    has_alpha && has_digit && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_bad_compound_left(w: &str) -> bool {
    w.len() < 3
        || lookup_weak_form(w).is_some()
        || matches!(
            w,
            "not"
                | "for"
                | "but"
                | "off"
                | "red"
                | "par"
                | "tar"
                | "dam"
                | "man"
                | "car"
                | "bar"
                | "far"
                | "war"
                | "mar"
                | "pan"
                | "ban"
                | "fan"
                | "van"
                | "tan"
                | "ran"
                | "can"
                | "cat"
                | "hat"
                | "mat"
                | "pat"
                | "rat"
                | "sat"
                | "bat"
                | "fat"
                | "bit"
                | "fit"
                | "hit"
                | "kit"
                | "lit"
                | "pit"
                | "sit"
                | "wit"
                | "dot"
                | "got"
                | "hot"
                | "lot"
                | "pot"
                | "rot"
                | "cut"
                | "gut"
                | "hut"
                | "nut"
                | "put"
                | "rut"
                | "bet"
                | "get"
                | "jet"
                | "let"
                | "met"
                | "net"
                | "pet"
                | "set"
                | "vet"
                | "wet"
                | "yet"
                | "per"
                | "pre"
                | "pro"
                | "sub"
                | "dis"
                | "mis"
                | "non"
                | "con"
                | "com"
                | "int"
                | "imp"
                | "inc"
                | "ind"
                | "inf"
                | "ins"
                | "inv"
                | "rec"
                | "ref"
                | "reg"
                | "rel"
                | "rem"
                | "rep"
                | "res"
                | "ret"
                | "rev"
                | "dec"
                | "def"
                | "del"
                | "dem"
                | "dep"
                | "der"
                | "des"
                | "det"
                | "dev"
                | "exp"
                | "ext"
                | "abs"
                | "acc"
                | "add"
                | "all"
                | "any"
                | "one"
                | "two"
                | "now"
                | "how"
                | "who"
                | "why"
                | "too"
                | "own"
                | "was"
                | "are"
                | "has"
                | "had"
                | "his"
                | "her"
                | "our"
                | "its"
                | "the"
                | "and"
                | "this"
                | "that"
                | "some"
                | "from"
                | "with"
                | "into"
                | "onto"
                | "upon"
                | "then"
                | "than"
                | "them"
                | "they"
                | "were"
                | "been"
                | "have"
                | "will"
                | "what"
                | "when"
                | "also"
                | "just"
                | "only"
                | "very"
                | "much"
                | "more"
                | "most"
                | "even"
                | "ever"
                | "here"
        )
}

fn is_bad_compound_right(w: &str) -> bool {
    w.len() < 3
        || lookup_weak_form(w).is_some()
        || matches!(
            w,
            "age"
                | "ice"
                | "ate"
                | "ite"
                | "ent"
                | "ant"
                | "ion"
                | "est"
                | "ern"
                | "ing"
                | "ure"
                | "uce"
                | "use"
                | "able"
                | "ible"
                | "ment"
                | "ness"
                | "less"
                | "ful"
                | "ous"
                | "ive"
                | "get"
                | "got"
                | "let"
                | "met"
                | "net"
                | "pet"
                | "set"
                | "vet"
                | "wet"
                | "yet"
                | "mat"
                | "pat"
                | "rat"
                | "sat"
                | "bat"
                | "cat"
                | "fat"
                | "hat"
                | "bit"
                | "fit"
                | "hit"
                | "kit"
                | "lit"
                | "pit"
                | "sit"
                | "wit"
                | "cut"
                | "gut"
                | "hut"
                | "nut"
                | "put"
                | "rut"
                | "son"
                | "ton"
                | "den"
                | "men"
                | "pen"
                | "ten"
                | "end"
                | "and"
                | "ear"
                | "eat"
                | "art"
                | "act"
                | "add"
                | "aid"
                | "aim"
                | "air"
                | "ale"
                | "all"
                | "amp"
                | "any"
                | "ape"
                | "apt"
                | "arc"
                | "are"
                | "arm"
                | "ash"
                | "ask"
                | "ore"
                | "our"
                | "out"
                | "own"
                | "red"
                | "one"
                | "two"
                | "not"
        )
}

fn resolve_contraction_to_arpabet(w: &str, depth: usize) -> Option<String> {
    if let Some(hit) = lookup_irregular_contraction(w) {
        return Some(hit.to_string());
    }
    if depth >= 3 || !w.contains('\'') {
        return None;
    }
    let last_phone_of = |arpa: &str| -> String {
        arpa.split_whitespace()
            .last()
            .map(strip_stress_digit)
            .unwrap_or("")
            .to_string()
    };
    let resolve_stem = |stem: &str| -> String {
        if let Some(hit) = lookup_english_lexicon_owned(stem) {
            hit
        } else {
            fallback_english_word_to_arpabet_inner(stem, depth + 1)
        }
    };
    if let Some(stem) = w.strip_suffix("n't") {
        if stem.len() >= 2 {
            let s_arpa = resolve_stem(stem);
            if !s_arpa.is_empty() {
                return Some(format!("{s_arpa} AX0 N T"));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("'ll") {
        if !stem.is_empty() {
            let s_arpa = resolve_stem(stem);
            if !s_arpa.is_empty() {
                let lp = last_phone_of(&s_arpa);
                return Some(if is_arpabet_vowel(&lp) {
                    format!("{s_arpa} L")
                } else {
                    format!("{s_arpa} AX0 L")
                });
            }
        }
    }
    if let Some(stem) = w.strip_suffix("'ve") {
        if !stem.is_empty() {
            let s_arpa = resolve_stem(stem);
            if !s_arpa.is_empty() {
                let lp = last_phone_of(&s_arpa);
                return Some(if is_arpabet_vowel(&lp) {
                    format!("{s_arpa} V")
                } else {
                    format!("{s_arpa} AX0 V")
                });
            }
        }
    }
    if let Some(stem) = w.strip_suffix("'re") {
        if !stem.is_empty() {
            let s_arpa = resolve_stem(stem);
            if !s_arpa.is_empty() {
                let lp = last_phone_of(&s_arpa);
                return Some(if is_arpabet_vowel(&lp) {
                    format!("{s_arpa} R")
                } else {
                    format!("{s_arpa} AXR0")
                });
            }
        }
    }
    if let Some(stem) = w.strip_suffix("'d") {
        if !stem.is_empty() {
            let s_arpa = resolve_stem(stem);
            if !s_arpa.is_empty() {
                let lp = last_phone_of(&s_arpa);
                return Some(if matches!(lp.as_str(), "T" | "D" | "DX") {
                    format!("{s_arpa} IH0 D")
                } else if is_arpabet_vowel(&lp) {
                    format!("{s_arpa} D")
                } else {
                    format!("{s_arpa} AX0 D")
                });
            }
        }
    }
    None
}

/// Owned lookup across all enabled English lexicon layers (core -> top-25k -> optional full).
pub fn lookup_english_lexicon_owned(word: &str) -> Option<String> {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized =
        if trimmed.contains('\u{2019}') || trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
            trimmed.replace('\u{2019}', "'").to_ascii_lowercase()
        } else {
            trimmed.to_string()
        };
    if let Some(hit) = lookup_english_lexicon_exact(&normalized) {
        return Some(hit.to_string());
    }
    crate::compact_dict::lookup_compact_owned(&normalized)
}

/// Fast zero-allocation membership check across all enabled English lexicon layers.
pub fn is_known_english_word(word: &str) -> bool {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return false;
    }
    if !trimmed.contains('\u{2019}') && trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
        return lookup_english_lexicon_exact(trimmed).is_some()
            || crate::compact_dict::contains_compact(trimmed);
    }
    let lower = trimmed.replace('\u{2019}', "'").to_ascii_lowercase();
    lookup_english_lexicon_exact(&lower).is_some() || crate::compact_dict::contains_compact(&lower)
}

fn fallback_english_word_to_arpabet_inner(raw_word: &str, depth: usize) -> String {
    let trimmed_raw_owned = raw_word.trim().replace('\u{2019}', "'");
    let trimmed_raw = trimmed_raw_owned.as_str();
    if trimmed_raw.is_empty() {
        return String::new();
    }
    if is_numeric_literal(trimmed_raw) {
        return english_number_to_arpabet(trimmed_raw);
    }

    let alpha_raw = trim_non_alnum_apostrophe(trimmed_raw);
    if alpha_raw.is_empty() {
        return String::new();
    }
    if is_numeric_literal(alpha_raw) {
        return english_number_to_arpabet(alpha_raw);
    }

    let lower_alpha = alpha_raw.to_ascii_lowercase();
    if let Some(ord_n) = parse_ordinal_number(&lower_alpha) {
        return english_ordinal_to_arpabet(ord_n);
    }

    if let Some(pron_acr) = lookup_pronounceable_acronym(&lower_alpha) {
        return pron_acr.to_string();
    }

    let is_upper_2_5 =
        (2..=5).contains(&alpha_raw.len()) && alpha_raw.bytes().all(|b| b.is_ascii_uppercase());
    let has_upper_vowel = alpha_raw
        .bytes()
        .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'));

    if is_known_acronym(&lower_alpha)
        || is_short_alphanumeric_code(&lower_alpha)
        || (is_upper_2_5
            && lookup_english_lexicon_owned(&lower_alpha).is_none()
            && !has_upper_vowel)
    {
        return spell_letters_to_arpabet(alpha_raw);
    }

    if alpha_raw.len() == 1 {
        let b = alpha_raw.as_bytes()[0].to_ascii_lowercase();
        if b.is_ascii_lowercase() && b != b'a' && b != b'i' {
            let mut buf = [0u8; 4];
            let s = (b as char).encode_utf8(&mut buf);
            return lookup_letter_name(s).unwrap_or("").to_string();
        }
    }

    let w: String = lower_alpha
        .chars()
        .filter(|&c| c.is_ascii_lowercase() || c == '\'')
        .collect();
    if w.is_empty() {
        return String::new();
    }
    if let Some(hit) = lookup_english_lexicon_owned(&w) {
        return hit;
    }

    // Productive & irregular contractions ('ll, 've, 're, 'd, n't) BEFORE stripping apostrophes
    if let Some(contr) = resolve_contraction_to_arpabet(&w, depth) {
        return contr;
    }

    // Possessive 's
    if depth < 3 && w.len() > 2 && w.ends_with("'s") {
        let poss_stem: String = w[..w.len() - 2].chars().filter(|&c| c != '\'').collect();
        if !poss_stem.is_empty() {
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_owned(&poss_stem) {
                hit
            } else {
                fallback_english_word_to_arpabet_inner(&poss_stem, depth + 1)
            };
            if !stem_arpa.is_empty() {
                return append_plural_or_possessive_allomorph(&stem_arpa);
            }
        }
    }

    let clean_w = {
        let tmp = if let Some(stripped) = w.strip_suffix("'s") {
            format!("{stripped}s")
        } else {
            w.clone()
        };
        tmp.chars().filter(|&c| c != '\'').collect::<String>()
    };
    if clean_w.is_empty() {
        return String::new();
    }
    if let Some(hit) = lookup_english_lexicon_owned(&clean_w) {
        return hit;
    }
    if clean_w.len() == 1 && clean_w != "a" && clean_w != "i" {
        if let Some(hit) = lookup_letter_name(&clean_w) {
            return hit.to_string();
        }
    }

    let cw_bytes = clean_w.as_bytes();

    // Recursive stem-first morphophonemic inflections & productive derivations
    if depth < 3 {
        // 1. -ies plural / 3sg (`lilies -> lily + Z`, `flies -> fly + Z`)
        if clean_w.len() >= 4 && clean_w.ends_with("ies") && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_owned(&stem_y) {
                hit
            } else {
                fallback_english_word_to_arpabet_inner(&stem_y, depth + 1)
            };
            if !stem_arpa.is_empty() {
                return format!("{stem_arpa} Z");
            }
        }

        // 2. -ied past (`studied -> study + D`, `tried -> try + D`)
        if clean_w.len() >= 4 && clean_w.ends_with("ied") && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_owned(&stem_y) {
                hit
            } else {
                fallback_english_word_to_arpabet_inner(&stem_y, depth + 1)
            };
            if !stem_arpa.is_empty() {
                return format!("{stem_arpa} D");
            }
        }

        // 3. -ed past/participle (`analyzed -> analyze + D`, `walked -> walk + T`, `wanted -> want + IH0 D`)
        if clean_w.len() >= 4
            && clean_w.ends_with("ed")
            && !clean_w.ends_with("eed")
            && !set_contains(MONOMORPHEMIC_ED, &clean_w)
        {
            let stem = &clean_w[..clean_w.len() - 2];
            let stem_e = &clean_w[..clean_w.len() - 1];
            let sb = stem.as_bytes();
            let stem_single = if stem.len() >= 3
                && sb[stem.len() - 1] == sb[stem.len() - 2]
                && !matches!(sb[stem.len() - 1], b's' | b'l' | b'z' | b'f' | b'v')
            {
                &stem[..stem.len() - 1]
            } else {
                ""
            };
            let base_arpa = if let Some(hit) = lookup_english_lexicon_owned(stem) {
                hit
            } else if let Some(hit) = lookup_english_lexicon_owned(stem_e) {
                hit
            } else if !stem_single.is_empty() && is_known_english_word(stem_single) {
                lookup_english_lexicon_owned(stem_single).unwrap()
            } else {
                let ends_special = ["yz", "dg", "ng", "lv", "rv", "zv", "cg"]
                    .iter()
                    .any(|s| stem.ends_with(s));
                let ends_vc = sb.len() >= 2
                    && is_aeiou(sb[sb.len() - 2])
                    && is_stem_single_cons(sb[sb.len() - 1])
                    && ![
                        "er", "or", "ar", "ur", "ir", "en", "el", "on", "in", "it", "at", "et",
                        "ut", "op", "up",
                    ]
                    .iter()
                    .any(|s| stem.ends_with(s));
                let prefer_stem_e = ends_special || ends_vc;
                let chosen_stem = if !stem_single.is_empty() {
                    stem_single
                } else if prefer_stem_e {
                    stem_e
                } else {
                    stem
                };
                fallback_english_word_to_arpabet_inner(chosen_stem, depth + 1)
            };
            if !base_arpa.is_empty() {
                return append_past_ed_allomorph(&base_arpa);
            }
        }

        // 4. -ing progressive (`amazing -> amaze + IH0 NG`, `watching -> watch + IH0 NG`)
        if clean_w.len() >= 5
            && clean_w.ends_with("ing")
            && !set_contains(MONOMORPHEMIC_ING, &clean_w)
        {
            let stem = &clean_w[..clean_w.len() - 3];
            let stem_e = format!("{stem}e");
            let sb = stem.as_bytes();
            let stem_single = if stem.len() >= 3
                && sb[stem.len() - 1] == sb[stem.len() - 2]
                && !matches!(sb[stem.len() - 1], b's' | b'l' | b'z' | b'f' | b'v')
            {
                &stem[..stem.len() - 1]
            } else {
                ""
            };
            let base_arpa = if let Some(hit) = lookup_english_lexicon_owned(stem) {
                hit
            } else if let Some(hit) = lookup_english_lexicon_owned(&stem_e) {
                hit
            } else if !stem_single.is_empty() && is_known_english_word(stem_single) {
                lookup_english_lexicon_owned(stem_single).unwrap()
            } else if sb.iter().any(|&b| is_aeiouy(b)) {
                let ends_special = ["yz", "dg", "ng", "lv", "rv", "zv", "cg"]
                    .iter()
                    .any(|s| stem.ends_with(s));
                let ends_cvc = sb.len() >= 3
                    && !is_aeiou(sb[sb.len() - 3])
                    && is_aeiou(sb[sb.len() - 2])
                    && is_stem_single_cons(sb[sb.len() - 1])
                    && ![
                        "er", "or", "ar", "ur", "ir", "en", "el", "on", "in", "it", "et",
                    ]
                    .iter()
                    .any(|s| stem.ends_with(s));
                let prefer_stem_e = ends_special || ends_cvc;
                let chosen_stem: &str = if !stem_single.is_empty() {
                    stem_single
                } else if prefer_stem_e {
                    &stem_e
                } else {
                    stem
                };
                fallback_english_word_to_arpabet_inner(chosen_stem, depth + 1)
            } else {
                String::new()
            };
            if !base_arpa.is_empty() {
                return format!("{base_arpa} IH0 NG");
            }
        }

        // 5. -es plural/3sg (`watches -> watch + IH0 Z`, `changes -> change + IH0 Z`)
        if clean_w.len() >= 4 && clean_w.ends_with("es") && !set_contains(MONOMORPHEMIC_S, &clean_w)
        {
            let stem1 = &clean_w[..clean_w.len() - 2];
            let stem2 = &clean_w[..clean_w.len() - 1];
            if let Some(arpa1) = lookup_english_lexicon_owned(stem1) {
                let ends_sib = ["SH", "CH", "ZH", "JH", "S", "Z"]
                    .iter()
                    .any(|suf| arpa1.ends_with(suf));
                if ends_sib {
                    return format!("{arpa1} IH0 Z");
                }
            }
            if let Some(arpa2) = lookup_english_lexicon_owned(stem2) {
                return append_plural_or_possessive_allomorph(&arpa2);
            }
            if ["sh", "ch", "x", "z", "ss"]
                .iter()
                .any(|s| stem1.ends_with(s))
            {
                let s_arpa = fallback_english_word_to_arpabet_inner(stem1, depth + 1);
                if !s_arpa.is_empty() {
                    return format!("{s_arpa} IH0 Z");
                }
            }
        }

        // 6. -s plural/3sg (`scientists -> scientist + S`, `texts -> text + S`, `engines -> engine + Z`)
        if clean_w.len() >= 4
            && clean_w.ends_with('s')
            && !clean_w.ends_with("ss")
            && !clean_w.ends_with("us")
            && !clean_w.ends_with("is")
            && !clean_w.ends_with("os")
            && !clean_w.ends_with("ous")
            && !set_contains(MONOMORPHEMIC_S, &clean_w)
        {
            let stem = &clean_w[..clean_w.len() - 1];
            let base_arpa = if let Some(hit) = lookup_english_lexicon_owned(stem) {
                hit
            } else {
                fallback_english_word_to_arpabet_inner(stem, depth + 1)
            };
            if !base_arpa.is_empty() {
                return append_plural_or_possessive_allomorph(&base_arpa);
            }
        }

        // 7. -ly adverbial suffix
        if clean_w.len() > 4 && clean_w.ends_with("ly") {
            let stem = &clean_w[..clean_w.len() - 2];
            let base_arpa = if let Some(hit) = lookup_english_lexicon_owned(stem) {
                hit
            } else if let Some(prefix) = stem.strip_suffix('i') {
                fallback_english_word_to_arpabet_inner(&format!("{prefix}y"), depth + 1)
            } else {
                fallback_english_word_to_arpabet_inner(stem, depth + 1)
            };
            if !base_arpa.is_empty() {
                return if base_arpa.ends_with(" L") {
                    format!("{base_arpa} IY0")
                } else {
                    format!("{base_arpa} L IY0")
                };
            }
        }

        // 8. -ness / -ment / -ful / -less suffixes
        if clean_w.len() > 5 && clean_w.ends_with("ness") {
            let stem = &clean_w[..clean_w.len() - 4];
            let base_arpa = lookup_english_lexicon_owned(stem)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} N AX0 S");
            }
        }
        if clean_w.len() > 5 && clean_w.ends_with("ment") {
            let stem = &clean_w[..clean_w.len() - 4];
            let base_arpa = lookup_english_lexicon_owned(stem)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} M AX0 N T");
            }
        }
        if clean_w.len() > 4 && clean_w.ends_with("ful") {
            let stem = &clean_w[..clean_w.len() - 3];
            let base_arpa = lookup_english_lexicon_owned(stem)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} F AH0 L");
            }
        }
        if clean_w.len() > 5 && clean_w.ends_with("less") {
            let stem = &clean_w[..clean_w.len() - 4];
            let base_arpa = lookup_english_lexicon_owned(stem)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} L AX0 S");
            }
        }

        // 9. Lexicon-backed comparative & superlative suffixes (-ier, -iest, -er, -est)
        if clean_w.len() >= 5 && clean_w.ends_with("ier") && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            if let Some(stem_arpa) = lookup_english_lexicon_owned(&stem_y) {
                return format!("{stem_arpa} AXR0");
            }
        }
        if clean_w.len() >= 6 && clean_w.ends_with("iest") && !is_aeiou(cw_bytes[clean_w.len() - 5])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 4]);
            if let Some(stem_arpa) = lookup_english_lexicon_owned(&stem_y) {
                return format!("{stem_arpa} AX0 S T");
            }
        }
        if clean_w.len() >= 5
            && clean_w.ends_with("er")
            && !clean_w.ends_with("eer")
            && !set_contains(MONOMORPHEMIC_ER, &clean_w)
        {
            let stem = &clean_w[..clean_w.len() - 2];
            let stem_e = &clean_w[..clean_w.len() - 1];
            let sb = stem.as_bytes();
            let stem_single = if stem.len() >= 3
                && sb[stem.len() - 1] == sb[stem.len() - 2]
                && !matches!(sb[stem.len() - 1], b's' | b'l' | b'z' | b'f' | b'v')
            {
                &stem[..stem.len() - 1]
            } else {
                ""
            };
            if let Some(hit) = lookup_english_lexicon_owned(stem) {
                return format!("{hit} AXR0");
            }
            if let Some(hit) = lookup_english_lexicon_owned(stem_e) {
                if let Some(pre) = hit.strip_suffix(" AX0 L") {
                    return format!("{pre} L AXR0");
                }
                return format!("{hit} AXR0");
            }
            if !stem_single.is_empty() && stem_single.bytes().any(is_aeiouy) {
                let hit = lookup_english_lexicon_owned(stem_single).unwrap_or_else(|| {
                    fallback_english_word_to_arpabet_inner(stem_single, depth + 1)
                });
                if !hit.is_empty() {
                    return format!("{hit} AXR0");
                }
            }
        }
        if clean_w.len() >= 6
            && clean_w.ends_with("est")
            && !clean_w.ends_with("eest")
            && !set_contains(MONOMORPHEMIC_EST, &clean_w)
        {
            let stem = &clean_w[..clean_w.len() - 3];
            let stem_e = format!("{stem}e");
            let sb = stem.as_bytes();
            let stem_single = if stem.len() >= 3
                && sb[stem.len() - 1] == sb[stem.len() - 2]
                && !matches!(sb[stem.len() - 1], b's' | b'l' | b'z' | b'f' | b'v')
            {
                &stem[..stem.len() - 1]
            } else {
                ""
            };
            if let Some(hit) = lookup_english_lexicon_owned(stem) {
                return format!("{hit} AX0 S T");
            }
            if let Some(hit) = lookup_english_lexicon_owned(&stem_e) {
                if let Some(pre) = hit.strip_suffix(" AX0 L") {
                    return format!("{pre} L AX0 S T");
                }
                return format!("{hit} AX0 S T");
            }
            if !stem_single.is_empty() && stem_single.bytes().any(is_aeiouy) {
                let hit = lookup_english_lexicon_owned(stem_single).unwrap_or_else(|| {
                    fallback_english_word_to_arpabet_inner(stem_single, depth + 1)
                });
                if !hit.is_empty() {
                    return format!("{hit} AX0 S T");
                }
            }
        }
    }

    // Compound-word decomposition for 2 known content roots (e.g., sidewalk, sunlight, notebook, raincoat)
    // Strictly guard against false splits like notice (not+ice), target (tar+get), manage (man+age), parent (par+ent).
    if (6..=16).contains(&clean_w.len()) {
        for split in 3..=(clean_w.len() - 3) {
            let left = &clean_w[..split];
            let right = &clean_w[split..];
            if (left.len() < 4 && right.len() < 4)
                || is_bad_compound_left(left)
                || is_bad_compound_right(right)
            {
                continue;
            }
            if let (Some(left_arpa), Some(right_arpa_raw)) = (
                lookup_english_lexicon_exact(left),
                lookup_english_lexicon_exact(right),
            ) {
                let right_arpa = demote_primary_stress(right_arpa_raw);
                return format!("{left_arpa} {right_arpa}");
            }
        }
    }

    // Orthographic rule-based G2P fallback
    let mut phones: Vec<String> = Vec::new();
    let len = clean_w.len();
    let b = cw_bytes;

    let has_unstressed_a_prefix = len >= 4
        && b[0] == b'a'
        && b[1].is_ascii_lowercase()
        && !is_aeiouy(b[1])
        && is_aeiouy(b[2])
        && ![
            "aer", "air", "aud", "aut", "ant", "arc", "art", "act", "add", "all", "app", "ask",
            "arm",
        ]
        .iter()
        .any(|p| clean_w.starts_with(p));
    let has_unstressed_be_de_re_prefix = len >= 6
        && (clean_w.starts_with("be") || clean_w.starts_with("de") || clean_w.starts_with("re"))
        && !is_aeiouy(b[2])
        && is_aeiouy(b[3])
        && !matches!(
            clean_w.as_str(),
            "better" | "benefit" | "decimal" | "definite" | "delicate" | "regular" | "relative"
        );

    let has_syllabic_le = len >= 4
        && clean_w.ends_with("le")
        && matches!(
            b[len - 3],
            b'b' | b'p' | b't' | b'd' | b'g' | b'k' | b'f' | b'v' | b'z' | b'c'
        );
    let has_stle_ending = len >= 5 && clean_w.ends_with("stle");
    let has_sten_ending = len >= 5 && clean_w.ends_with("sten");
    let has_ity_ending = len >= 5 && clean_w.ends_with("ity");
    let has_ify_ending = len >= 5 && clean_w.ends_with("ify");
    let has_ical_ending = len >= 6 && clean_w.ends_with("ical");
    let has_logy_ending = len >= 6 && clean_w.ends_with("logy");
    let has_able_ending = len >= 6 && (clean_w.ends_with("able") || clean_w.ends_with("ible"));
    let has_age_ending = len >= 5
        && clean_w.ends_with("age")
        && !clean_w.ends_with("stage")
        && !clean_w.ends_with("engage")
        && !clean_w.ends_with("enrage");
    let has_ous_ending = len >= 5
        && clean_w.ends_with("ous")
        && !clean_w.ends_with("cious")
        && !clean_w.ends_with("tious")
        && !clean_w.ends_with("xious");
    let has_ive_ending = len >= 5
        && clean_w.ends_with("ive")
        && !clean_w.ends_with("drive")
        && !clean_w.ends_with("alive")
        && !clean_w.ends_with("arrive")
        && !clean_w.ends_with("survive")
        && !clean_w.ends_with("revive")
        && !clean_w.ends_with("strive")
        && !clean_w.ends_with("thrive");
    let has_ee_ending = len >= 5
        && clean_w.ends_with("ee")
        && !matches!(
            clean_w.as_str(),
            "coffee" | "committee" | "yankee" | "toffee" | "bungee" | "frisbee" | "levee"
        );
    let has_ange_ending = len >= 5 && clean_w.ends_with("ange") && !clean_w.ends_with("flange");
    let has_nge_ending = !has_ange_ending && len >= 4 && clean_w.ends_with("nge");
    let has_gine_ending = len >= 5 && clean_w.ends_with("gine");
    let has_gic_ending = len >= 5 && clean_w.ends_with("gic");
    let has_ic_ending = !has_gic_ending && len >= 5 && clean_w.ends_with("ic");
    let has_gy_ending = !has_logy_ending && len >= 5 && clean_w.ends_with("gy");
    let has_lyze_ending = len >= 5 && clean_w.ends_with("yze");
    let has_ey_ending = len >= 5
        && clean_w.ends_with("ey")
        && !is_aeiou(b[len - 3])
        && !clean_w.ends_with("obey")
        && !clean_w.ends_with("survey")
        && !clean_w.ends_with("convey");
    let has_final_mb = len >= 4 && clean_w.ends_with("mb");
    let has_final_mn = len >= 4 && clean_w.ends_with("mn");

    let ue_is_silent = len >= 4
        && clean_w.ends_with("ue")
        && is_aeiouy(b[len - 4])
        && matches!(b[len - 3], b'g' | b'q');

    let has_special_ending = has_stle_ending
        || has_sten_ending
        || has_ity_ending
        || has_ify_ending
        || has_ical_ending
        || has_logy_ending
        || has_able_ending
        || has_age_ending
        || has_ous_ending
        || has_ive_ending
        || has_ee_ending
        || has_syllabic_le
        || has_ange_ending
        || has_nge_ending
        || has_gine_ending
        || has_gic_ending
        || has_ic_ending
        || has_gy_ending
        || has_lyze_ending
        || has_ey_ending
        || has_final_mb
        || has_final_mn;

    let has_cons_silent_e = !has_special_ending
        && len >= 4
        && clean_w.ends_with('e')
        && !clean_w.ends_with("ee")
        && !clean_w.ends_with("ie")
        && !clean_w.ends_with("ye")
        && !(clean_w.ends_with("ue") && !ue_is_silent)
        && !clean_w.ends_with("oe")
        && b[..len - 1].iter().any(|&ch| is_aeiouy(ch));

    let has_magic_e = !has_special_ending
        && len >= 4
        && clean_w.ends_with('e')
        && !clean_w.ends_with("ee")
        && is_aeiouy(b[len - 3])
        && !is_aeiouy(b[len - 2]);

    let mut scan_len = len;
    let mut trailing_suffix_phones: Option<&'static [&'static str]> = None;
    let mut force_final_stress = false;
    if has_stle_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["S", "AX0", "L"]);
    } else if has_sten_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["S", "AX0", "N"]);
    } else if has_ical_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["IH0", "K", "AX0", "L"]);
    } else if has_logy_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["L", "AX0", "JH", "IY0"]);
    } else if has_able_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["AX0", "B", "AX0", "L"]);
    } else if has_ity_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["IH0", "DX", "IY0"]);
    } else if has_ify_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["AX0", "F", "AY2"]);
    } else if has_age_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["IH0", "JH"]);
    } else if has_ous_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["AX0", "S"]);
    } else if has_ive_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["IH0", "V"]);
    } else if has_ee_ending {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["IY1"]);
        force_final_stress = true;
    } else if has_syllabic_le {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["AX0", "L"]);
    } else if has_ange_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["EY1", "N", "JH"]);
    } else if has_nge_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["N", "JH"]);
    } else if has_gine_ending {
        scan_len = len - 4;
        trailing_suffix_phones = Some(&["JH", "IH0", "N"]);
    } else if has_gic_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["JH", "IH0", "K"]);
    } else if has_ic_ending {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["IH0", "K"]);
    } else if has_gy_ending {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["JH", "IY0"]);
    } else if has_lyze_ending {
        scan_len = len - 3;
        trailing_suffix_phones = Some(&["AY2", "Z"]);
    } else if has_ey_ending {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["IY0"]);
    } else if has_final_mb {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["M"]);
    } else if has_final_mn {
        scan_len = len - 2;
        trailing_suffix_phones = Some(&["M"]);
    } else if has_magic_e || has_cons_silent_e {
        scan_len = len - 1;
    }

    let mut penult_trigger_phone_idx: isize = if has_gic_ending
        || has_ic_ending
        || has_ity_ending
        || has_ify_ending
        || has_ical_ending
        || has_logy_ending
    {
        -2
    } else {
        -1
    };
    let mut i: usize = 0;

    if has_unstressed_a_prefix {
        phones.push("AX0".to_string());
        i = 1;
    } else if has_unstressed_be_de_re_prefix {
        let p_cons = match b[0] {
            b'b' => "B",
            b'd' => "D",
            _ => "R",
        };
        phones.push(p_cons.to_string());
        phones.push("IH0".to_string());
        i = 2;
    }

    while i < scan_len {
        let rem = &clean_w[i..];

        // 'sc' before front vowel -> /s/
        if b[i] == b's' && i + 2 < len && b[i + 1] == b'c' && matches!(b[i + 2], b'e' | b'i' | b'y')
        {
            phones.push("S".to_string());
            i += 2;
            continue;
        }

        // Word-initial silent consonant pairs: gn->n, ps->s, pn->n, pt->t
        if i == 0 && clean_w.starts_with("gn") {
            phones.push("N".to_string());
            i += 2;
            continue;
        }
        if i == 0 && clean_w.starts_with("ps") {
            phones.push("S".to_string());
            i += 2;
            continue;
        }
        if i == 0 && clean_w.starts_with("pn") {
            phones.push("N".to_string());
            i += 2;
            continue;
        }
        if i == 0 && clean_w.starts_with("pt") {
            phones.push("T".to_string());
            i += 2;
            continue;
        }
        // Silent 'b' before 't' (debt, doubt, subtle)
        if b[i] == b'b' && i + 1 < scan_len && b[i + 1] == b't' && i + 2 == scan_len {
            phones.push("T".to_string());
            i += 2;
            continue;
        }

        // war- / quar- rounding rule (`warm, warn, ward`) -> AO1 R
        if rem.starts_with("ar")
            && i > 0
            && b[i - 1] == b'w'
            && (i + 2 >= len || !is_aeiouy(b[i + 2]))
        {
            phones.push("AO1".to_string());
            phones.push("R".to_string());
            i += 2;
            continue;
        }

        // wa- / qua- rounding rule before non-velars (`watch, wash, want, wand`) -> AA1
        if b[i] == b'a'
            && i > 0
            && b[i - 1] == b'w'
            && i + 1 < scan_len
            && !matches!(
                b[i + 1],
                b'a' | b'e' | b'i' | b'o' | b'u' | b'y' | b'g' | b'k' | b'x'
            )
            && !rem.starts_with("ang")
            && !rem.starts_with("ank")
            && !rem.starts_with("ax")
            && !(has_magic_e && i + 2 == scan_len)
        {
            phones.push("AA1".to_string());
            i += 1;
            continue;
        }

        // Prevocalic 'i' hiatus rule (`science, quiet, client, giant, trial, dial`) -> AY1
        if b[i] == b'i'
            && i + 1 < scan_len
            && matches!(b[i + 1], b'a' | b'e' | b'o')
            && !(i > 0 && matches!(b[i - 1], b't' | b'c' | b's') && rem.starts_with("ion"))
            && !(i > 0 && matches!(b[i - 1], b't' | b'c' | b's' | b'x') && rem.starts_with("ious"))
        {
            phones.push("AY1".to_string());
            i += 1;
            continue;
        }

        // -ow rule: monosyllabic glow/low/slow/show/know & polysyllabic final -ow -> OW
        if rem.starts_with("ow") {
            let is_word_end_ow = i + 2 == len;
            let has_earlier_v = b[..i].iter().any(|&ch| is_aeiouy(ch));
            if set_contains(MONOSYLLABLE_OW_LONG, &clean_w) || (is_word_end_ow && has_earlier_v) {
                phones.push(if has_earlier_v { "OW0" } else { "OW1" }.to_string());
                i += 2;
                continue;
            }
        }

        let mut hit = false;
        for rule in DIGRAPHS {
            let dg = rule.pat;
            let extra_allow = if rule.allow_silent_e_overlap { 1 } else { 0 };
            if rem.starts_with(dg) && i + dg.len() <= scan_len + extra_allow {
                if rule.penult_stress {
                    penult_trigger_phone_idx = phones.len() as isize;
                }
                if dg == "sion" {
                    let prev_voiced_or_vowel =
                        i > 0 && (is_aeiouy(b[i - 1]) || matches!(b[i - 1], b'r' | b'l'));
                    phones.push(if prev_voiced_or_vowel { "ZH" } else { "SH" }.to_string());
                    phones.push("AX0".to_string());
                    phones.push("N".to_string());
                } else if dg == "sure" {
                    let prev_vowel = i > 0 && is_aeiouy(b[i - 1]);
                    if prev_vowel {
                        penult_trigger_phone_idx = phones.len() as isize;
                    }
                    phones.push(if prev_vowel { "ZH" } else { "SH" }.to_string());
                    phones.push("AXR0".to_string());
                } else {
                    for &ph in rule.phones {
                        phones.push(ph.to_string());
                    }
                }
                i += dg.len();
                hit = true;
                break;
            }
        }
        if hit {
            continue;
        }

        let ch = b[i];
        if !is_aeiouy(ch) && i + 1 < scan_len && b[i + 1] == ch {
            i += 1;
            continue;
        }

        let is_open_before_syllabic_le = has_syllabic_le
            && i + 2 == scan_len
            && (i == 0 || !is_aeiouy(b[i - 1]))
            && !is_aeiouy(b[i + 1]);
        let is_open_before_ture_sure = i + 4 < len
            && (clean_w[i + 1..].starts_with("ture") || clean_w[i + 1..].starts_with("sure"))
            && (i == 0 || !is_aeiouy(b[i - 1]));
        let is_open_igy_or_iny =
            ch == b'i' && i + 3 == len && !is_aeiouy(b[i + 1]) && b[len - 1] == b'y' && len <= 5;
        let is_last_vowel_before_magic_e = (has_magic_e && i + 2 == scan_len)
            || is_open_before_syllabic_le
            || is_open_before_ture_sure
            || is_open_igy_or_iny;

        match ch {
            b'a' => phones.push(
                if is_last_vowel_before_magic_e {
                    "EY1"
                } else {
                    "AE1"
                }
                .to_string(),
            ),
            b'e' => phones.push(
                if is_last_vowel_before_magic_e {
                    "IY1"
                } else {
                    "EH1"
                }
                .to_string(),
            ),
            b'i' => phones.push(
                if is_last_vowel_before_magic_e {
                    "AY1"
                } else {
                    "IH1"
                }
                .to_string(),
            ),
            b'o' => phones.push(
                if is_last_vowel_before_magic_e {
                    "OW1"
                } else if i + 1 == len {
                    "OW0"
                } else {
                    "AA1"
                }
                .to_string(),
            ),
            b'u' => phones.push(
                if is_last_vowel_before_magic_e {
                    "UW1"
                } else {
                    "AH1"
                }
                .to_string(),
            ),
            b'y' => {
                if i == 0 {
                    phones.push("Y".to_string());
                } else if i + 1 == len {
                    let has_earlier_vowel = b[..len - 1].iter().any(|&c| is_aeiouy(c));
                    phones.push(
                        if len > 3 && has_earlier_vowel {
                            "IY0"
                        } else {
                            "AY1"
                        }
                        .to_string(),
                    );
                } else {
                    phones.push(
                        if is_last_vowel_before_magic_e {
                            "AY1"
                        } else {
                            "IH1"
                        }
                        .to_string(),
                    );
                }
            }
            b'b' => phones.push("B".to_string()),
            b'c' => phones.push(
                if i + 1 < len && matches!(b[i + 1], b'e' | b'i' | b'y') {
                    "S"
                } else {
                    "K"
                }
                .to_string(),
            ),
            b'd' => phones.push("D".to_string()),
            b'f' => phones.push("F".to_string()),
            b'g' => {
                let is_geminate_g = i > 0 && b[i - 1] == b'g';
                let next_front = i + 1 < len && matches!(b[i + 1], b'e' | b'i' | b'y');
                phones.push(
                    if !is_geminate_g && next_front {
                        "JH"
                    } else {
                        "G"
                    }
                    .to_string(),
                );
            }
            b'h' => phones.push("HH".to_string()),
            b'j' => phones.push("JH".to_string()),
            b'k' => phones.push("K".to_string()),
            b'l' => phones.push("L".to_string()),
            b'm' => phones.push("M".to_string()),
            b'n' => phones.push("N".to_string()),
            b'p' => phones.push("P".to_string()),
            b'r' => phones.push("R".to_string()),
            b's' => {
                let prev_is_v = i > 0 && is_aeiouy(b[i - 1]);
                let next_is_final_y = i + 2 == len && b[i + 1] == b'y';
                phones.push(
                    if prev_is_v && next_is_final_y {
                        "Z"
                    } else {
                        "S"
                    }
                    .to_string(),
                );
            }
            b't' => phones.push("T".to_string()),
            b'v' => phones.push("V".to_string()),
            b'w' => phones.push("W".to_string()),
            b'x' => {
                if i == 0 {
                    phones.push("Z".to_string());
                } else {
                    phones.push("K".to_string());
                    phones.push("S".to_string());
                }
            }
            b'z' => phones.push("Z".to_string()),
            _ => {}
        }
        i += 1;
    }

    if penult_trigger_phone_idx == -2 {
        penult_trigger_phone_idx = phones.len() as isize;
    }
    if let Some(suffix_phones) = trailing_suffix_phones {
        for &ph in suffix_phones {
            phones.push(ph.to_string());
        }
    }

    // Assign primary stress
    if force_final_stress && !phones.is_empty() {
        let last_v = phones.iter().rposition(|p| p.ends_with(['0', '1', '2']));
        if let Some(lv) = last_v {
            let mut seen_earlier = false;
            for k in 0..phones.len() {
                if k == lv {
                    let v_base = &phones[k][..phones[k].len() - 1];
                    phones[k] = format!("{v_base}1");
                } else if phones[k].ends_with(['1', '2']) {
                    let v_base = &phones[k][..phones[k].len() - 1];
                    if !seen_earlier {
                        phones[k] = format!("{v_base}2");
                        seen_earlier = true;
                    } else {
                        phones[k] = match v_base {
                            "ER" => "AXR0".to_string(),
                            "AE" | "AA" | "AH" => "AX0".to_string(),
                            _ => format!("{v_base}0"),
                        };
                    }
                }
            }
        }
    } else if penult_trigger_phone_idx > 0 {
        let trig = penult_trigger_phone_idx as usize;
        let mut penult_vowel_idx: Option<usize> = None;
        for k in (0..trig).rev() {
            if phones[k].ends_with(['0', '1', '2']) {
                penult_vowel_idx = Some(k);
                break;
            }
        }
        if let Some(pv_idx) = penult_vowel_idx {
            let p_base = phones[pv_idx][..phones[pv_idx].len() - 1].to_string();
            let is_open_penult = pv_idx + 1 == trig
                && !clean_w.contains("ssion")
                && !has_gic_ending
                && !has_ic_ending
                && !has_ity_ending
                && !has_ical_ending
                && !has_logy_ending;
            phones[pv_idx] = if is_open_penult && p_base == "AE" {
                "EY1".to_string()
            } else if is_open_penult && p_base == "AA" {
                "OW1".to_string()
            } else {
                format!("{p_base}1")
            };
            let mut seen_earlier = false;
            for k in 0..phones.len() {
                if k == pv_idx {
                    continue;
                }
                if phones[k].ends_with(['1', '2']) {
                    let v_base = &phones[k][..phones[k].len() - 1];
                    if !seen_earlier && k + 2 < trig && k + 1 < pv_idx {
                        phones[k] = format!("{v_base}2");
                        seen_earlier = true;
                    } else {
                        phones[k] = match v_base {
                            "ER" => "AXR0".to_string(),
                            "AE" | "AA" | "AH" => "AX0".to_string(),
                            _ => format!("{v_base}0"),
                        };
                    }
                }
            }
        }
    } else {
        let mut seen_primary = false;
        for ph in &mut phones {
            if ph.ends_with('1') {
                if !seen_primary {
                    seen_primary = true;
                } else {
                    let v_base = &ph[..ph.len() - 1];
                    if matches!(v_base, "EY" | "AY" | "OW" | "AW" | "OY") {
                        *ph = format!("{v_base}2");
                    } else {
                        *ph = match v_base {
                            "ER" => "AXR0".to_string(),
                            "AE" | "AA" | "AH" => "AX0".to_string(),
                            _ => format!("{v_base}0"),
                        };
                    }
                }
            }
        }
    }

    if phones.is_empty() {
        return String::new();
    }
    if phones.iter().all(|p| !p.ends_with(['0', '1', '2'])) {
        phones.push("AX0".to_string());
    }
    phones.join(" ")
}
