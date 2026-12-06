use crate::lexicon_data::{
    ARPABET_CONSONANTS, ARPABET_VOWELS, CLAUSE_FINAL_ENCLITIC_PRONOUNS,
    CONNECTED_LEXICAL_REDUCTIONS, DIGRAPHS, ENGLISH_LETTER_NAMES, ENGLISH_LEXICON, EN_NUM_ONES,
    EN_NUM_TENS, FUNCTION_WEAK_FORMS, KNOWN_ACRONYMS, MONOMORPHEMIC_ED, MONOMORPHEMIC_ING,
    MONOMORPHEMIC_S, MONOSYLLABLE_OW_LONG,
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
    g2p_slot()
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false)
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
pub(crate) fn map_lookup<'a>(
    table: &'a [(&'static str, &'static str)],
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

/// Public lookup in `ENGLISH_LEXICON` (case-insensitive, trimmed).
pub fn lookup_english_lexicon(word: &str) -> Option<&'static str> {
    let trimmed = word.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
        return lookup_english_lexicon_exact(trimmed);
    }
    let lower = trimmed.to_ascii_lowercase();
    lookup_english_lexicon_exact(&lower)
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

pub fn english_number_to_arpabet(num_str: &str) -> String {
    let digits: String = num_str.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return String::new();
    }
    if digits.len() > 4 || (digits.len() > 1 && digits.starts_with('0')) {
        return digits
            .bytes()
            .map(|b| EN_NUM_ONES[(b - b'0') as usize])
            .collect::<Vec<_>>()
            .join(" ");
    }
    let Ok(n) = digits.parse::<usize>() else {
        return String::new();
    };
    if n < 20 {
        return EN_NUM_ONES[n].to_string();
    }
    if n < 100 {
        let t = n / 10;
        let o = n % 10;
        return if o == 0 {
            EN_NUM_TENS[t].to_string()
        } else {
            format!("{} {}", EN_NUM_TENS[t], EN_NUM_ONES[o])
        };
    }
    if n < 1000 {
        let h = n / 100;
        let rem = n % 100;
        let head = format!("{} HH AH1 N D R AX0 D", EN_NUM_ONES[h]);
        return if rem == 0 {
            head
        } else {
            format!("{} {}", head, english_number_to_arpabet(&rem.to_string()))
        };
    }
    let th = n / 1000;
    let rem = n % 1000;
    let head = format!("{} TH AW1 Z AX0 N D", EN_NUM_ONES[th]);
    if rem == 0 {
        head
    } else {
        format!("{} {}", head, english_number_to_arpabet(&rem.to_string()))
    }
}

fn strip_stress_digit(phone: &str) -> &str {
    phone.trim_end_matches(|c: char| matches!(c, '0' | '1' | '2'))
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

fn spell_letters_to_arpabet(letters: &str) -> String {
    let mut out = Vec::new();
    for ch in letters.chars() {
        let mut buf = [0u8; 4];
        let s = ch.to_ascii_lowercase().encode_utf8(&mut buf);
        if let Some(arpa) = lookup_letter_name(s) {
            out.push(arpa);
        }
    }
    out.join(" ")
}

const MONOMORPHEMIC_ER: &[&str] = &[
    "anger", "beer", "career", "cheer", "deer", "engineer", "finger", "flower", "here", "hunger",
    "mere", "peer", "pioneer", "power", "sheer", "shower", "steer", "there", "tower", "volunteer",
    "wander", "were", "where", "wonder",
];

const MONOMORPHEMIC_EST: &[&str] = &[
    "arrest", "contest", "digest", "earnest", "forest", "harvest", "honest", "interest", "invest",
    "manifest", "modest", "protest", "request", "tempest",
];

pub fn fallback_english_word_to_arpabet(raw_word: &str) -> String {
    fallback_english_word_to_arpabet_inner(raw_word, 0)
}

fn fallback_english_word_to_arpabet_inner(raw_word: &str, depth: usize) -> String {
    let trimmed_raw = raw_word.trim();
    if !trimmed_raw.is_empty() && trimmed_raw.bytes().all(|b| b.is_ascii_digit()) {
        return english_number_to_arpabet(trimmed_raw);
    }

    let alpha_raw = trim_non_alnum_apostrophe(trimmed_raw);
    if alpha_raw.is_empty() {
        return String::new();
    }

    let lower_alpha = alpha_raw.to_ascii_lowercase();
    let is_upper_2_5 =
        (2..=5).contains(&alpha_raw.len()) && alpha_raw.bytes().all(|b| b.is_ascii_uppercase());
    let has_upper_vowel = alpha_raw
        .bytes()
        .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'));

    if is_known_acronym(&lower_alpha)
        || (is_upper_2_5
            && lookup_english_lexicon_exact(&lower_alpha).is_none()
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
    if let Some(hit) = lookup_english_lexicon_exact(&w) {
        return hit.to_string();
    }

    // Possessive 's
    if depth < 3 && w.len() > 2 && w.ends_with("'s") {
        let poss_stem: String = w[..w.len() - 2].chars().filter(|&c| c != '\'').collect();
        if !poss_stem.is_empty() {
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_exact(&poss_stem) {
                hit.to_string()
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
    if let Some(hit) = lookup_english_lexicon_exact(&clean_w) {
        return hit.to_string();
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
        if clean_w.len() >= 4
            && clean_w.ends_with("ies")
            && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_exact(&stem_y) {
                hit.to_string()
            } else {
                fallback_english_word_to_arpabet_inner(&stem_y, depth + 1)
            };
            if !stem_arpa.is_empty() {
                return format!("{stem_arpa} Z");
            }
        }

        // 2. -ied past (`studied -> study + D`, `tried -> try + D`)
        if clean_w.len() >= 4
            && clean_w.ends_with("ied")
            && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            let stem_arpa = if let Some(hit) = lookup_english_lexicon_exact(&stem_y) {
                hit.to_string()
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
            let base_arpa = if let Some(hit) = lookup_english_lexicon_exact(stem) {
                hit.to_string()
            } else if let Some(hit) = lookup_english_lexicon_exact(stem_e) {
                hit.to_string()
            } else if !stem_single.is_empty()
                && lookup_english_lexicon_exact(stem_single).is_some()
            {
                lookup_english_lexicon_exact(stem_single).unwrap().to_string()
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
            let base_arpa = if let Some(hit) = lookup_english_lexicon_exact(stem) {
                hit.to_string()
            } else if let Some(hit) = lookup_english_lexicon_exact(&stem_e) {
                hit.to_string()
            } else if !stem_single.is_empty()
                && lookup_english_lexicon_exact(stem_single).is_some()
            {
                lookup_english_lexicon_exact(stem_single).unwrap().to_string()
            } else if sb.iter().any(|&b| is_aeiouy(b)) {
                let ends_special = ["yz", "dg", "ng", "lv", "rv", "zv", "cg"]
                    .iter()
                    .any(|s| stem.ends_with(s));
                let ends_cvc = sb.len() >= 3
                    && !is_aeiou(sb[sb.len() - 3])
                    && is_aeiou(sb[sb.len() - 2])
                    && is_stem_single_cons(sb[sb.len() - 1])
                    && !["er", "or", "ar", "ur", "ir", "en", "el", "on", "in", "it", "et"]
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
        if clean_w.len() >= 4
            && clean_w.ends_with("es")
            && !set_contains(MONOMORPHEMIC_S, &clean_w)
        {
            let stem1 = &clean_w[..clean_w.len() - 2];
            let stem2 = &clean_w[..clean_w.len() - 1];
            if let Some(arpa1) = lookup_english_lexicon_exact(stem1) {
                let ends_sib = ["SH", "CH", "ZH", "JH", "S", "Z"]
                    .iter()
                    .any(|suf| arpa1.ends_with(suf));
                if ends_sib {
                    return format!("{arpa1} IH0 Z");
                }
            }
            if let Some(arpa2) = lookup_english_lexicon_exact(stem2) {
                return append_plural_or_possessive_allomorph(arpa2);
            }
            if ["sh", "ch", "x", "z", "ss"].iter().any(|s| stem1.ends_with(s)) {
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
            let base_arpa = if let Some(hit) = lookup_english_lexicon_exact(stem) {
                hit.to_string()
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
            let base_arpa = if let Some(hit) = lookup_english_lexicon_exact(stem) {
                hit.to_string()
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
            let base_arpa = lookup_english_lexicon_exact(stem)
                .map(str::to_string)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} N AX0 S");
            }
        }
        if clean_w.len() > 5 && clean_w.ends_with("ment") {
            let stem = &clean_w[..clean_w.len() - 4];
            let base_arpa = lookup_english_lexicon_exact(stem)
                .map(str::to_string)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} M AX0 N T");
            }
        }
        if clean_w.len() > 4 && clean_w.ends_with("ful") {
            let stem = &clean_w[..clean_w.len() - 3];
            let base_arpa = lookup_english_lexicon_exact(stem)
                .map(str::to_string)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} F AH0 L");
            }
        }
        if clean_w.len() > 5 && clean_w.ends_with("less") {
            let stem = &clean_w[..clean_w.len() - 4];
            let base_arpa = lookup_english_lexicon_exact(stem)
                .map(str::to_string)
                .unwrap_or_else(|| fallback_english_word_to_arpabet_inner(stem, depth + 1));
            if !base_arpa.is_empty() {
                return format!("{base_arpa} L AX0 S");
            }
        }

        // 9. Lexicon-backed comparative & superlative suffixes (-ier, -iest, -er, -est)
        if clean_w.len() >= 5
            && clean_w.ends_with("ier")
            && !is_aeiou(cw_bytes[clean_w.len() - 4])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 3]);
            if let Some(stem_arpa) = lookup_english_lexicon_exact(&stem_y) {
                return format!("{stem_arpa} AXR0");
            }
        }
        if clean_w.len() >= 6
            && clean_w.ends_with("iest")
            && !is_aeiou(cw_bytes[clean_w.len() - 5])
        {
            let stem_y = format!("{}y", &clean_w[..clean_w.len() - 4]);
            if let Some(stem_arpa) = lookup_english_lexicon_exact(&stem_y) {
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
            if let Some(hit) = lookup_english_lexicon_exact(stem) {
                return format!("{hit} AXR0");
            }
            if let Some(hit) = lookup_english_lexicon_exact(stem_e) {
                if let Some(pre) = hit.strip_suffix(" AX0 L") {
                    return format!("{pre} L AXR0");
                }
                return format!("{hit} AXR0");
            }
            if !stem_single.is_empty() && stem_single.bytes().any(is_aeiouy) {
                let hit = lookup_english_lexicon_exact(stem_single)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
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
            if let Some(hit) = lookup_english_lexicon_exact(stem) {
                return format!("{hit} AX0 S T");
            }
            if let Some(hit) = lookup_english_lexicon_exact(&stem_e) {
                if let Some(pre) = hit.strip_suffix(" AX0 L") {
                    return format!("{pre} L AX0 S T");
                }
                return format!("{hit} AX0 S T");
            }
            if !stem_single.is_empty() && stem_single.bytes().any(is_aeiouy) {
                let hit = lookup_english_lexicon_exact(stem_single)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        fallback_english_word_to_arpabet_inner(stem_single, depth + 1)
                    });
                if !hit.is_empty() {
                    return format!("{hit} AX0 S T");
                }
            }
        }
    }

    // Compound-word decomposition for 2 known roots (e.g., sidewalk, sunlight, notebook, raincoat)
    if (6..=14).contains(&clean_w.len()) {
        for split in 3..=(clean_w.len() - 3) {
            let left = &clean_w[..split];
            let right = &clean_w[split..];
            if let (Some(left_arpa), Some(right_arpa_raw)) = (
                lookup_english_lexicon_exact(left),
                lookup_english_lexicon_exact(right),
            ) {
                let right_arpa = right_arpa_raw
                    .split_whitespace()
                    .map(|tok| {
                        if let Some(base) = tok.strip_suffix('1') {
                            format!("{base}2")
                        } else {
                            tok.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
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

    let has_syllabic_le = len >= 4
        && clean_w.ends_with("le")
        && matches!(
            b[len - 3],
            b'b' | b'p' | b't' | b'd' | b'g' | b'k' | b'f' | b'v' | b'z' | b'c'
        );
    let has_ange_ending = len >= 5 && clean_w.ends_with("ange") && !clean_w.ends_with("flange");
    let has_nge_ending = !has_ange_ending && len >= 4 && clean_w.ends_with("nge");
    let has_gine_ending = len >= 5 && clean_w.ends_with("gine");
    let has_gic_ending = len >= 5 && clean_w.ends_with("gic");
    let has_gy_ending = len >= 5 && clean_w.ends_with("gy");
    let has_lyze_ending = len >= 5 && clean_w.ends_with("yze");
    let has_ey_ending = len >= 5
        && clean_w.ends_with("ey")
        && !is_aeiou(b[len - 3])
        && !clean_w.ends_with("obey")
        && !clean_w.ends_with("survey")
        && !clean_w.ends_with("convey");
    let has_final_mb = len >= 4 && clean_w.ends_with("mb");

    let ue_is_silent = len >= 4
        && clean_w.ends_with("ue")
        && is_aeiouy(b[len - 4])
        && matches!(b[len - 3], b'g' | b'q');

    let has_cons_silent_e = !has_syllabic_le
        && !has_ange_ending
        && !has_nge_ending
        && !has_gine_ending
        && !has_lyze_ending
        && len >= 4
        && clean_w.ends_with('e')
        && !clean_w.ends_with("ee")
        && !clean_w.ends_with("ie")
        && !clean_w.ends_with("ye")
        && !(clean_w.ends_with("ue") && !ue_is_silent)
        && !clean_w.ends_with("oe")
        && b[..len - 1].iter().any(|&ch| is_aeiouy(ch));

    let has_magic_e = !has_syllabic_le
        && !has_ange_ending
        && !has_nge_ending
        && !has_gine_ending
        && !has_lyze_ending
        && len >= 4
        && clean_w.ends_with('e')
        && !clean_w.ends_with("ee")
        && is_aeiouy(b[len - 3])
        && !is_aeiouy(b[len - 2]);

    let mut scan_len = len;
    let mut trailing_suffix_phones: Option<&'static [&'static str]> = None;
    if has_syllabic_le {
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
    } else if has_magic_e || has_cons_silent_e {
        scan_len = len - 1;
    }

    let mut penult_trigger_phone_idx: isize = if has_gic_ending { -2 } else { -1 };
    let mut i: usize = 0;

    if has_unstressed_a_prefix {
        phones.push("AX0".to_string());
        i = 1;
    }

    while i < scan_len {
        let rem = &clean_w[i..];

        // 'sc' before front vowel -> /s/
        if b[i] == b's'
            && i + 2 < len
            && b[i + 1] == b'c'
            && matches!(b[i + 2], b'e' | b'i' | b'y')
        {
            phones.push("S".to_string());
            i += 2;
            continue;
        }

        // Word-initial silent 'gn' -> /n/
        if i == 0 && clean_w.starts_with("gn") {
            phones.push("N".to_string());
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
            && !(i > 0
                && matches!(b[i - 1], b't' | b'c' | b's' | b'x')
                && rem.starts_with("ious"))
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
        let is_open_igy_or_iny = ch == b'i'
            && i + 3 == len
            && !is_aeiouy(b[i + 1])
            && b[len - 1] == b'y'
            && len <= 5;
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
                phones.push(if !is_geminate_g && next_front { "JH" } else { "G" }.to_string());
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
                phones.push(if prev_is_v && next_is_final_y { "Z" } else { "S" }.to_string());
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
    if penult_trigger_phone_idx > 0 {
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
            let is_open_penult =
                pv_idx + 1 == trig && !clean_w.contains("ssion") && !has_gic_ending;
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
