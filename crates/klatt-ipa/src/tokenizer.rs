use crate::tokenizer_tables::{
    CONSONANT_INVENTORY, HIGH_MEDIAL_VOWELS, HOMOGLYPH_CHAR_MAP, HOMORGANIC_AFFRICATES,
    VOWEL_OPENNESS, XSAMPA_RULES,
};
use crate::types::{
    ConcaveCircumflexMode, IpaBoundaryKind, IpaInputFormat, IpaParseOptions, IpaSegmentCategory,
    IpaSegmentModifiers, IpaToneKind, NormalizedToneSpec, ParsedIpaPauseToken, ParsedIpaSegment,
    ParsedIpaSyllableToken, ParsedIpaToken, ToneDiacriticMode, ToneNumberMode,
    DEFAULT_IPA_MODIFIERS,
};
use crate::unicode_tables::{is_combining_mark, to_nfd, to_selective_nfd_restore_cedilla};

#[inline]
fn lookup_vowel_openness(base: &str) -> Option<f64> {
    for &(k, v) in VOWEL_OPENNESS {
        if k == base {
            return Some(v);
        }
    }
    None
}

#[inline]
fn is_vowel_base(base: &str) -> bool {
    lookup_vowel_openness(base).is_some()
}

#[inline]
fn is_high_medial_vowel(base: &str) -> bool {
    HIGH_MEDIAL_VOWELS.contains(&base)
}

#[inline]
fn lookup_consonant_info(base: &str) -> Option<(IpaSegmentCategory, bool)> {
    for &(k, cat, voiced) in CONSONANT_INVENTORY {
        if k == base {
            return Some((cat, voiced));
        }
    }
    None
}

#[inline]
fn is_consonant_base(base: &str) -> bool {
    lookup_consonant_info(base).is_some()
}

#[inline]
fn is_homorganic_affricate(base: &str) -> bool {
    HOMORGANIC_AFFRICATES.contains(&base)
}

#[inline]
fn is_medial_glide_base(base: &str) -> bool {
    matches!(base, "j" | "w" | "ɥ" | "ɰ")
}

#[inline]
fn is_uvular_rhotic_pre_base(base: &str) -> bool {
    matches!(base, "p" | "b" | "t" | "d" | "k" | "ɡ" | "f" | "v")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XsampaBaseKind {
    Consonant,
    Vowel,
    Boundary,
}

/// Converts X-SAMPA ASCII phonetic strings into canonical Unicode IPA.
pub fn xsampa_to_ipa(xsampa: &str) -> String {
    if xsampa.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(xsampa.len() + 8);
    let mut i = 0usize;
    let mut last_base_kind = XsampaBaseKind::Boundary;

    while i < xsampa.len() {
        let rem = &xsampa[i..];
        let ch = rem.chars().next().unwrap();
        let ch_len = ch.len_utf8();

        // Context-sensitive X-SAMPA apostrophe: palatalization after consonant, primary stress at syllable onset
        if ch == '\'' {
            if last_base_kind == XsampaBaseKind::Consonant {
                out.push('ʲ');
            } else {
                out.push('ˈ');
                last_base_kind = XsampaBaseKind::Boundary;
            }
            i += 1;
            continue;
        }

        // Inter-consonantal tie-bar shorthand (e.g. t_s, d_z, t_S, d_Z, k_p) when not a modifier prefix
        if ch == '_'
            && last_base_kind == XsampaBaseKind::Consonant
            && rem.len() > 1
            && !XSAMPA_RULES
                .iter()
                .any(|&(pat, _)| pat.starts_with('_') && rem.starts_with(pat))
        {
            out.push('\u{0361}');
            i += 1;
            continue;
        }

        let mut matched = false;
        for &(pat, rep) in XSAMPA_RULES {
            if rem.starts_with(pat) {
                out.push_str(rep);
                i += pat.len();
                matched = true;
                if let Some(last_rep) = rep.chars().last() {
                    let mut tmp = [0u8; 4];
                    let last_str = last_rep.encode_utf8(&mut tmp);
                    if matches!(last_rep, 'ˈ' | 'ˌ' | '‖') {
                        last_base_kind = XsampaBaseKind::Boundary;
                    } else if is_vowel_base(last_str) || matches!(last_rep, 'ɚ' | 'ɝ') {
                        last_base_kind = XsampaBaseKind::Vowel;
                    } else if is_consonant_base(last_str) || last_rep == 'ɫ' {
                        last_base_kind = XsampaBaseKind::Consonant;
                    }
                }
                break;
            }
        }
        if matched {
            continue;
        }

        out.push(ch);
        let mut tmp = [0u8; 4];
        let ch_str = ch.encode_utf8(&mut tmp);
        if ch.is_whitespace() || matches!(ch, '.' | '|' | '‖' | ',' | ';' | '/' | '[' | ']' | '-')
        {
            last_base_kind = XsampaBaseKind::Boundary;
        } else if is_vowel_base(ch_str) {
            last_base_kind = XsampaBaseKind::Vowel;
        } else if is_consonant_base(ch_str) {
            last_base_kind = XsampaBaseKind::Consonant;
        }
        i += ch_len;
    }

    out
}

#[inline]
fn is_strong_universal_ipa_marker(c: char) -> bool {
    ('\u{02E5}'..='\u{02E9}').contains(&c)
        || ('\u{A708}'..='\u{A71C}').contains(&c)
        || ('\u{1DC4}'..='\u{1DC9}').contains(&c)
        || matches!(
            c,
            '↓' | '↑'
                | '↗'
                | '↘'
                | '\u{2016}'
                | '⁰'
                | '¹'
                | '²'
                | '³'
                | '⁴'
                | '⁵'
                | '\u{030B}'
                | '\u{030F}'
                | '\u{0325}'
                | '\u{030A}'
                | '\u{0324}'
                | '\u{0330}'
                | '\u{0329}'
                | '\u{030D}'
                | '\u{032F}'
                | '\u{031A}'
                | '\u{0361}'
                | '\u{035C}'
                | '\u{032A}'
                | '\u{031F}'
                | '\u{0320}'
                | '\u{0334}'
                | 'ʰ'
                | 'ʱ'
                | 'ʷ'
                | 'ʲ'
                | 'ˠ'
                | 'ˤ'
                | 'ˀ'
                | 'ᵝ'
                | 'ᵐ'
                | 'ⁿ'
                | 'ᵑ'
                | 'ʼ'
                | 'ˡ'
                | '\u{031D}'
                | '\u{031E}'
                | '\u{0339}'
                | '\u{031C}'
                | '\u{033D}'
                | '\u{0318}'
                | '\u{0319}'
                | '\u{033A}'
                | '\u{033B}'
                | '\u{033C}'
                | '\u{032C}'
        )
}

#[inline]
fn is_nasalizable_vowel_for_detect(c: char) -> bool {
    matches!(
        c,
        'a' | 'e'
            | 'i'
            | 'o'
            | 'u'
            | 'y'
            | 'A'
            | 'E'
            | 'I'
            | 'O'
            | 'U'
            | 'Y'
            | 'ɑ'
            | 'ɔ'
            | 'ɛ'
            | 'ə'
            | 'ɐ'
            | 'ɯ'
            | 'ɤ'
            | 'œ'
            | 'ø'
            | 'ɶ'
            | 'ɨ'
            | 'ʉ'
            | 'ɪ'
            | 'ʏ'
            | 'ʊ'
            | 'ᴀ'
            | 'ᴇ'
    )
}

#[inline]
fn is_non_en_universal_ipa_glyph(c: char) -> bool {
    matches!(
        c,
        'ɕ' | 'ʑ'
            | 'ʂ'
            | 'ʐ'
            | 'ʈ'
            | 'ɖ'
            | 'ɟ'
            | 'ɢ'
            | 'χ'
            | 'ʁ'
            | 'ħ'
            | 'ʕ'
            | 'ɸ'
            | 'β'
            | 'ç'
            | 'ʝ'
            | 'ɬ'
            | 'ɮ'
            | 'ɲ'
            | 'ɳ'
            | 'ɴ'
            | 'ɾ'
            | 'ɽ'
            | 'ʀ'
            | 'ʙ'
            | 'ⱱ'
            | 'ɺ'
            | 'ɯ'
            | 'ɤ'
            | 'ʏ'
            | 'ø'
            | 'œ'
            | 'ɶ'
            | 'ɨ'
            | 'ʉ'
            | 'ɘ'
            | 'ɵ'
            | 'ɞ'
            | 'ɐ'
            | 'ɒ'
            | 'ɿ'
            | 'ʅ'
            | 'ʮ'
            | 'ʯ'
            | 'ᴀ'
            | 'ᴇ'
            | 'ȶ'
            | 'ȡ'
            | 'ȵ'
            | 'ȴ'
            | 'ʔ'
            | 'ɦ'
            | 'ɥ'
            | 'ɰ'
            | 'ʋ'
            | 'ʍ'
            | 'ʦ'
            | 'ʣ'
            | 'ʧ'
            | 'ʤ'
            | 'ʨ'
            | 'ʥ'
            | 'ꭧ'
            | 'ꭦ'
            | 'ɓ'
            | 'ɗ'
            | 'ʄ'
            | 'ɠ'
            | 'ʛ'
            | 'ʡ'
            | 'ʜ'
            | 'ʢ'
            | 'ʘ'
            | 'ǀ'
            | 'ǃ'
            | 'ǂ'
            | 'ǁ'
            | 'ɧ'
            | 'ᶑ'
    )
}

#[inline]
fn is_ipa_en_core_glyph(c: char) -> bool {
    matches!(
        c,
        'ɪ' | 'ʊ' | 'æ' | 'ʌ' | 'ə' | 'ɚ' | 'ɑ' | 'ɔ' | 'ʃ' | 'ʒ' | 'θ' | 'ð' | 'ŋ' | 'ɡ'
    )
}

#[inline]
fn is_ipa_vowel_char(c: char) -> bool {
    let mut tmp = [0u8; 4];
    let s = c.encode_utf8(&mut tmp);
    is_vowel_base(s)
}

#[inline]
fn is_valid_bracketed_ipa_char(c: char) -> bool {
    if c.is_whitespace() || matches!(c, '|' | '\u{2016}' | ',' | '.' | 'ˈ' | 'ˌ' | 'ː' | 'ˑ' | 'g')
    {
        return true;
    }
    if ('0'..='5').contains(&c) {
        return true;
    }
    if is_combining_mark(c)
        || is_strong_universal_ipa_marker(c)
        || is_non_en_universal_ipa_glyph(c)
        || is_ipa_en_core_glyph(c)
    {
        return true;
    }
    let mut tmp = [0u8; 4];
    let s = c.encode_utf8(&mut tmp);
    is_vowel_base(s) || is_consonant_base(s)
}

// Sorted list of common English words containing `y` that are not caught by
// orthographic digraph (`th`/`sh`/`ch`/`wh`/`ph`/`ck`/`gh`) or vowel-adjacent `y` rules.
const COMMON_ENGLISH_Y_WORDS: &[&str] = &[
    "activity",
    "already",
    "angry",
    "any",
    "apply",
    "army",
    "baby",
    "battery",
    "belly",
    "berry",
    "body",
    "busy",
    "by",
    "byte",
    "capacity",
    "carry",
    "category",
    "century",
    "city",
    "clearly",
    "company",
    "copy",
    "country",
    "cry",
    "curry",
    "cycle",
    "daily",
    "dairy",
    "delivery",
    "directly",
    "dirty",
    "dry",
    "duty",
    "early",
    "easy",
    "empty",
    "entry",
    "every",
    "exactly",
    "factory",
    "family",
    "ferry",
    "fifty",
    "finally",
    "fly",
    "forty",
    "fry",
    "funny",
    "gallery",
    "glory",
    "gym",
    "happy",
    "heavy",
    "history",
    "hobby",
    "holy",
    "hurry",
    "ivory",
    "jelly",
    "jolly",
    "july",
    "lady",
    "lazy",
    "library",
    "lily",
    "lobby",
    "lucky",
    "many",
    "marry",
    "memory",
    "merry",
    "money",
    "my",
    "myself",
    "mystery",
    "navy",
    "nearly",
    "only",
    "party",
    "penny",
    "pony",
    "pretty",
    "primary",
    "priority",
    "property",
    "puppy",
    "rally",
    "ready",
    "really",
    "reply",
    "retry",
    "ruby",
    "salty",
    "sandy",
    "scary",
    "security",
    "silly",
    "simply",
    "sixty",
    "sky",
    "sly",
    "sorry",
    "spicy",
    "spy",
    "story",
    "study",
    "style",
    "summary",
    "sunny",
    "symbol",
    "sync",
    "syntax",
    "system",
    "tasty",
    "tidy",
    "tiny",
    "truly",
    "try",
    "type",
    "ugly",
    "usually",
    "velocity",
    "very",
    "victory",
    "windy",
    "witty",
    "worry",
];

fn is_valid_ascii_ipa_qy_token(stem: &str) -> bool {
    let b = stem.as_bytes();
    if b.is_empty() {
        return false;
    }
    // Require at least one IPA vowel (note `y` itself is the close front rounded vowel [y])
    if !b
        .iter()
        .any(|&ch| matches!(ch, b'a' | b'e' | b'i' | b'o' | b'u' | b'y'))
    {
        return false;
    }
    // Reject English orthographic digraphs (IPA uses θ, ʃ, tʃ, ʍ, f, k)
    if stem.contains("th")
        || stem.contains("sh")
        || stem.contains("ch")
        || stem.contains("wh")
        || stem.contains("ph")
        || stem.contains("ck")
        || stem.contains("gh")
    {
        return false;
    }
    // Reject English/Latin `qu` + vowel spelling anywhere in the token (e.g. `query`, `request`, `equal`)
    if b.windows(3)
        .any(|w| w[0] == b'q' && w[1] == b'u' && matches!(w[2], b'a' | b'e' | b'i' | b'o' | b'y'))
    {
        return false;
    }
    // In IPA, `y` is the close front rounded vowel [y], not the palatal glide [j].
    // Reject English glide spellings like `yes`, `yet`, `you`, `day`, `key`, `boy`, `buy`.
    for i in 0..b.len() {
        if b[i] == b'y' {
            if i + 1 < b.len() && matches!(b[i + 1], b'a' | b'e' | b'i' | b'o' | b'u') {
                return false;
            }
            if i > 0 && matches!(b[i - 1], b'a' | b'e' | b'o' | b'u') {
                return false;
            }
        }
    }
    // Reject common English `y` words (e.g. `system`, `happy`, `very`, `only`, `copy`)
    // without capping length or syllable count so multi-syllable IPA (`/qamar/`, `/lyly/`, `/qala/`) passes.
    if COMMON_ENGLISH_Y_WORDS.binary_search(&stem).is_ok() {
        return false;
    }
    true
}

fn is_valid_bracketed_ipa_inner(inner: &str) -> bool {
    if inner.is_empty() || inner.contains('/') || inner.contains('\\') {
        return false;
    }
    // Reject dots used in version tags/dates (leading/trailing dot, `..`, or dot followed by a digit
    // like `[v1.2]` / `[2026.05.01]`), while allowing syllable-dot tonal IPA like `/ma55.pa35/`.
    let raw_chars: Vec<char> = inner.chars().collect();
    for (idx, &ch) in raw_chars.iter().enumerate() {
        if ch == '.' {
            if idx == 0 || idx + 1 == raw_chars.len() {
                return false;
            }
            let prev = raw_chars[idx - 1];
            let next = raw_chars[idx + 1];
            if prev == '.' || next == '.' || next.is_ascii_digit() {
                return false;
            }
        }
    }

    let inner_nfd = to_nfd(inner).replace("c\u{0327}", "ç");
    if !inner_nfd.chars().all(is_valid_bracketed_ipa_char) {
        return false;
    }

    let mut has_token = false;
    let mut has_valid_tone_digit = false;
    let mut has_combining_tone_diacritic = false;
    let mut has_valid_qy_syllable = false;

    for tok in inner_nfd.split(|c: char| c.is_whitespace() || matches!(c, '|' | '\u{2016}' | ',' | '.'))
    {
        if tok.is_empty() {
            continue;
        }
        has_token = true;

        if tok.chars().any(|c| {
            ('\u{0300}'..='\u{0304}').contains(&c)
                || matches!(c, '\u{030B}' | '\u{030C}' | '\u{030F}')
                || ('\u{1DC4}'..='\u{1DC9}').contains(&c)
        }) {
            has_combining_tone_diacritic = true;
        }

        // Parse alternating (non-digit-chunk, tone-digit-run) segments so unspaced multi-syllable
        // tonal IPA (e.g. `/ma55pa35/`, `[ma5pa3]`) is accepted, while bare numbers (`[01]`),
        // 4+ digit runs, and consonant-only tags (`[v2]`, `/v1/`, `[v1a]`) are rejected.
        let mut cursor = 0usize;
        while cursor < tok.len() {
            let rest = &tok[cursor..];
            let first = rest.chars().next().unwrap();
            if ('0'..='5').contains(&first) {
                return false;
            }
            let chunk_len = rest
                .find(|c: char| ('0'..='5').contains(&c))
                .unwrap_or(rest.len());
            let chunk = &rest[..chunk_len];
            cursor += chunk_len;

            if chunk.contains('q') || chunk.contains('y') {
                if chunk.is_ascii() {
                    if is_valid_ascii_ipa_qy_token(chunk) {
                        has_valid_qy_syllable = true;
                    }
                } else {
                    has_valid_qy_syllable = true;
                }
            }

            if cursor < tok.len() {
                let digit_rest = &tok[cursor..];
                let digit_len = digit_rest
                    .find(|c: char| !('0'..='5').contains(&c))
                    .unwrap_or(digit_rest.len());
                if digit_len > 3 || !chunk.chars().any(is_ipa_vowel_char) {
                    return false;
                }
                has_valid_tone_digit = true;
                cursor += digit_len;
            }
        }
    }

    has_token && (has_valid_tone_digit || has_combining_tone_diacritic || has_valid_qy_syllable)
}

/// Heuristic detector distinguishing universal tonal/cross-linguistic IPA strings from plain English/Pinyin/Japanese text.
pub fn is_universal_ipa_string(input: &str) -> bool {
    let s = input.trim();
    if s.is_empty() {
        return false;
    }
    let nfd = to_nfd(s).replace("c\u{0327}", "ç");

    // 1. Strong tonal / prosodic / non-English modifier & tie-bar markers
    if nfd.chars().any(is_strong_universal_ipa_marker) {
        return true;
    }

    // 2. Nasalization tilde on vowels/sonorants (excluding Spanish ñ/Ñ in plain words)
    if nfd == "\u{0303}" {
        return true;
    }
    {
        let mut prev: Option<char> = None;
        for c in nfd.chars() {
            if c == '\u{0303}' {
                if let Some(p) = prev {
                    if is_nasalizable_vowel_for_detect(p) {
                        return true;
                    }
                }
            }
            prev = Some(c);
        }
    }

    // 3. Non-American-English cross-linguistic & sinological segmental symbols
    if nfd.chars().any(is_non_en_universal_ipa_glyph) {
        return true;
    }

    // 4. Bracketed `/.../` or `[...]` checks
    let first_ch = s.chars().next().unwrap();
    let last_ch = s.chars().last().unwrap();
    let is_bracketed = ((first_ch == '/' && last_ch == '/')
        || (first_ch == '[' && last_ch == ']'))
        && s.chars().count() >= 3;
    if is_bracketed {
        let inner = s[first_ch.len_utf8()..s.len() - last_ch.len_utf8()].trim();
        if is_valid_bracketed_ipa_inner(inner) {
            return true;
        }
    }

    // 5. Unbracketed string combining dedicated IPA vowel/consonant glyphs with tone digits (e.g. "sɪk5")
    let nfd_chars: Vec<char> = nfd.chars().collect();
    for start in 0..nfd_chars.len() {
        if is_ipa_en_core_glyph(nfd_chars[start]) {
            let mut j = start + 1;
            while j < nfd_chars.len() {
                let cj = nfd_chars[j];
                if ('0'..='5').contains(&cj) {
                    return true;
                }
                if cj.is_ascii_lowercase()
                    || is_ipa_en_core_glyph(cj)
                    || cj == 'ː'
                    || cj == '?'
                {
                    j += 1;
                } else {
                    break;
                }
            }
        }
    }

    false
}

#[inline]
fn map_homoglyph(ch: char) -> Option<&'static str> {
    for &(k, rep) in HOMOGLYPH_CHAR_MAP {
        if k == ch {
            return Some(rep);
        }
    }
    None
}

#[inline]
fn is_turned_comma_asp_prev(ch: char) -> bool {
    matches!(
        ch,
        'p' | 't' | 'k' | 'ʈ' | 'c' | 'ȶ' | 'q' | 's' | 'ʂ' | 'ɕ' | 'ʃ' | '\u{0361}' | '\u{035C}'
    )
}

#[inline]
fn is_colon_non_segment_prev(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '|' | '‖'
                | ','
                | '.'
                | ';'
                | '!'
                | '?'
                | '↗'
                | '↘'
                | 'ˈ'
                | 'ˌ'
                | 'ꜛ'
                | 'ꜜ'
                | '↑'
                | '↓'
                | '/'
                | '['
                | ']'
        )
}

#[inline]
fn is_qmark_excluded_prev(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '|' | '‖'
                | ','
                | '.'
                | ';'
                | '!'
                | '?'
                | '↗'
                | '↘'
                | '/'
                | '['
                | ']'
                | '0'..='5'
                | '⁰'
                | '¹'
                | '²'
                | '³'
                | '⁴'
                | '⁵'
                | '˥'
                | '˦'
                | '˧'
                | '˨'
                | '˩'
                | '꜒'
                | '꜓'
                | '꜔'
                | '꜕'
                | '꜖'
        )
}

#[inline]
fn is_qmark_boundary_next(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '|' | '‖' | ',' | '.' | ';' | '!' | '?' | '↗' | '↘' | '/' | '[' | ']'
        )
}

#[inline]
fn is_qmark_word_onset_prev(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '|' | '‖' | ',' | '.' | ';' | '/' | '[' | ']' | 'ˈ' | 'ˌ'
        )
}

#[inline]
fn is_qmark_word_onset_next(ch: char) -> bool {
    ch.is_ascii_alphabetic()
        || ('\u{00C0}'..='\u{02AF}').contains(&ch)
        || ('\u{1D00}'..='\u{1DBF}').contains(&ch)
}

/// Selective NFD + homoglyph / legacy ligature / sinological aspiration & colon normalization.
pub fn normalize_ipa_string(raw: &str, tone_diacritic_mode: ToneDiacriticMode) -> String {
    let mut s = if tone_diacritic_mode == ToneDiacriticMode::Pinyin {
        raw.replace('ǖ', "y\u{0304}")
            .replace('ǘ', "y\u{0301}")
            .replace('ǚ', "y\u{030C}")
            .replace('ǜ', "y\u{0300}")
            .replace('ü', "y")
    } else {
        raw.to_string()
    };

    // Selective NFD + restore ç (U+00E7)
    s = to_selective_nfd_restore_cedilla(&s);

    // Character-level homoglyphs & legacy single-codepoint affricate ligatures
    let mut mapped = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if let Some(rep) = map_homoglyph(ch) {
            mapped.push_str(rep);
        } else {
            mapped.push(ch);
        }
    }

    let mut chars: Vec<char> = mapped.chars().collect();

    // Sinological turned-comma aspiration: [ptktsʈc...]+ʻ (U+02BB) -> ʰ (U+02B0)
    for idx in 1..chars.len() {
        if chars[idx] == '\u{02BB}' && is_turned_comma_asp_prev(chars[idx - 1]) {
            chars[idx] = 'ʰ';
        }
    }

    // Segment-following ASCII ':' or fullwidth '：' -> IPA length mark 'ː'
    for idx in 1..chars.len() {
        if (chars[idx] == ':' || chars[idx] == '：') && !is_colon_non_segment_prev(chars[idx - 1])
        {
            chars[idx] = 'ː';
        }
    }

    // Disambiguate '?' between glottal stop 'ʔ' vs phrase-final question boundary '?'
    for idx in 0..chars.len() {
        if chars[idx] == '?' {
            if idx > 0 && !is_qmark_excluded_prev(chars[idx - 1]) {
                if let Some(&nxt) = chars.get(idx + 1) {
                    let nxt_is_tone_or_unrel = matches!(
                        nxt,
                        '0'..='5'
                            | '⁰'
                            | '¹'
                            | '²'
                            | '³'
                            | '⁴'
                            | '⁵'
                            | '˥'
                            | '˦'
                            | '˧'
                            | '˨'
                            | '˩'
                            | '꜒'
                            | '꜓'
                            | '꜔'
                            | '꜕'
                            | '꜖'
                            | '\u{031A}'
                    );
                    if nxt_is_tone_or_unrel || !is_qmark_boundary_next(nxt) {
                        chars[idx] = 'ʔ';
                        continue;
                    }
                }
            }
            let prev_ok = idx == 0 || is_qmark_word_onset_prev(chars[idx - 1]);
            if prev_ok {
                if let Some(&nxt) = chars.get(idx + 1) {
                    if is_qmark_word_onset_next(nxt) {
                        chars[idx] = 'ʔ';
                    }
                }
            }
        }
    }

    chars.into_iter().collect()
}

#[inline]
fn right_chao_level(ch: char) -> Option<u8> {
    match ch {
        '˥' => Some(5),
        '˦' => Some(4),
        '˧' => Some(3),
        '˨' => Some(2),
        '˩' => Some(1),
        _ => None,
    }
}

#[inline]
fn left_chao_level(ch: char) -> Option<u8> {
    match ch {
        '꜒' => Some(5),
        '꜓' => Some(4),
        '꜔' => Some(3),
        '꜕' => Some(2),
        '꜖' => Some(1),
        _ => None,
    }
}

#[inline]
fn superscript_digit(ch: char) -> Option<u8> {
    match ch {
        '⁰' => Some(0),
        '¹' => Some(1),
        '²' => Some(2),
        '³' => Some(3),
        '⁴' => Some(4),
        '⁵' => Some(5),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct MutableModifiers {
    aspirated: bool,
    breathy: bool,
    creaky: bool,
    voiceless: bool,
    voiced_override: bool,
    nasalized: bool,
    labialized: bool,
    palatalized: bool,
    velarized: bool,
    pharyngealized: bool,
    rhotic: bool,
    unreleased: bool,
    syllabic: bool,
    non_syllabic: bool,
    centralized: bool,
    dental: bool,
    advanced: bool,
    retracted: bool,
    length_mul: f64,
    ejective: bool,
    nasal_release: bool,
    lateral_release: bool,
    raised: bool,
    lowered: bool,
    more_rounded: bool,
    less_rounded: bool,
    mid_centralized: bool,
    atr: bool,
    rtr: bool,
    apical: bool,
    laminal: bool,
    linguolabial: bool,
}

impl Default for MutableModifiers {
    fn default() -> Self {
        Self {
            aspirated: false,
            breathy: false,
            creaky: false,
            voiceless: false,
            voiced_override: false,
            nasalized: false,
            labialized: false,
            palatalized: false,
            velarized: false,
            pharyngealized: false,
            rhotic: false,
            unreleased: false,
            syllabic: false,
            non_syllabic: false,
            centralized: false,
            dental: false,
            advanced: false,
            retracted: false,
            length_mul: 1.0,
            ejective: false,
            nasal_release: false,
            lateral_release: false,
            raised: false,
            lowered: false,
            more_rounded: false,
            less_rounded: false,
            mid_centralized: false,
            atr: false,
            rtr: false,
            apical: false,
            laminal: false,
            linguolabial: false,
        }
    }
}

impl MutableModifiers {
    fn to_frozen(&self) -> IpaSegmentModifiers {
        if !self.aspirated
            && !self.breathy
            && !self.creaky
            && !self.voiceless
            && !self.voiced_override
            && !self.nasalized
            && !self.labialized
            && !self.palatalized
            && !self.velarized
            && !self.pharyngealized
            && !self.rhotic
            && !self.unreleased
            && !self.syllabic
            && !self.non_syllabic
            && !self.centralized
            && !self.dental
            && !self.advanced
            && !self.retracted
            && !self.ejective
            && !self.nasal_release
            && !self.lateral_release
            && !self.raised
            && !self.lowered
            && !self.more_rounded
            && !self.less_rounded
            && !self.mid_centralized
            && !self.atr
            && !self.rtr
            && !self.apical
            && !self.laminal
            && !self.linguolabial
            && (self.length_mul - 1.0).abs() < 1e-12
        {
            return DEFAULT_IPA_MODIFIERS;
        }
        IpaSegmentModifiers {
            aspirated: self.aspirated,
            breathy: self.breathy,
            creaky: self.creaky,
            voiceless: self.voiceless,
            nasalized: self.nasalized,
            labialized: self.labialized,
            palatalized: self.palatalized,
            velarized: self.velarized,
            pharyngealized: self.pharyngealized,
            rhotic: self.rhotic,
            unreleased: self.unreleased,
            syllabic: self.syllabic,
            non_syllabic: self.non_syllabic,
            centralized: self.centralized,
            dental: self.dental,
            advanced: self.advanced,
            retracted: self.retracted,
            length_mul: self.length_mul,
            ejective: self.ejective,
            nasal_release: self.nasal_release,
            lateral_release: self.lateral_release,
            raised: self.raised,
            lowered: self.lowered,
            more_rounded: self.more_rounded,
            less_rounded: self.less_rounded,
            mid_centralized: self.mid_centralized,
            atr: self.atr,
            rtr: self.rtr,
            apical: self.apical,
            laminal: self.laminal,
            linguolabial: self.linguolabial,
            voiced_override: self.voiced_override,
        }
    }

    fn merge(a: &Self, b: &Self) -> Self {
        Self {
            aspirated: a.aspirated || b.aspirated,
            breathy: a.breathy || b.breathy,
            creaky: a.creaky || b.creaky,
            voiceless: a.voiceless || b.voiceless,
            voiced_override: a.voiced_override || b.voiced_override,
            nasalized: a.nasalized || b.nasalized,
            labialized: a.labialized || b.labialized,
            palatalized: a.palatalized || b.palatalized,
            velarized: a.velarized || b.velarized,
            pharyngealized: a.pharyngealized || b.pharyngealized,
            rhotic: a.rhotic || b.rhotic,
            unreleased: a.unreleased || b.unreleased,
            syllabic: a.syllabic || b.syllabic,
            non_syllabic: a.non_syllabic || b.non_syllabic,
            centralized: a.centralized || b.centralized,
            dental: a.dental || b.dental,
            advanced: a.advanced || b.advanced,
            retracted: a.retracted || b.retracted,
            length_mul: if (b.length_mul - 1.0).abs() > 1e-12 {
                b.length_mul
            } else {
                a.length_mul
            },
            ejective: a.ejective || b.ejective,
            nasal_release: a.nasal_release || b.nasal_release,
            lateral_release: a.lateral_release || b.lateral_release,
            raised: a.raised || b.raised,
            lowered: a.lowered || b.lowered,
            more_rounded: a.more_rounded || b.more_rounded,
            less_rounded: a.less_rounded || b.less_rounded,
            mid_centralized: a.mid_centralized || b.mid_centralized,
            atr: a.atr || b.atr,
            rtr: a.rtr || b.rtr,
            apical: a.apical || b.apical,
            laminal: a.laminal || b.laminal,
            linguolabial: a.linguolabial || b.linguolabial,
        }
    }
}

fn apply_modifier_char(ch: char, mods: &mut MutableModifiers) -> bool {
    match ch {
        'ʰ' => {
            mods.aspirated = true;
            true
        }
        'ʱ' | '\u{0324}' => {
            mods.breathy = true;
            true
        }
        '\u{0330}' | 'ˀ' => {
            mods.creaky = true;
            true
        }
        '\u{0325}' | '\u{030A}' => {
            mods.voiceless = true;
            true
        }
        '\u{032C}' => {
            mods.voiced_override = true;
            true
        }
        '\u{0303}' => {
            mods.nasalized = true;
            true
        }
        'ʷ' => {
            mods.labialized = true;
            true
        }
        'ʲ' | '\u{0321}' => {
            mods.palatalized = true;
            true
        }
        'ˠ' | '\u{0334}' => {
            mods.velarized = true;
            true
        }
        'ˤ' => {
            mods.pharyngealized = true;
            true
        }
        '˞' => {
            mods.rhotic = true;
            true
        }
        '\u{031A}' => {
            mods.unreleased = true;
            true
        }
        '\u{0329}' | '\u{030D}' => {
            mods.syllabic = true;
            true
        }
        '\u{032F}' | '\u{0311}' => {
            mods.non_syllabic = true;
            true
        }
        '\u{0308}' => {
            mods.centralized = true;
            true
        }
        '\u{032A}' => {
            mods.dental = true;
            true
        }
        '\u{031F}' => {
            mods.advanced = true;
            true
        }
        '\u{0320}' | '\u{0331}' => {
            mods.retracted = true;
            true
        }
        'ː' => {
            mods.length_mul = 1.65;
            true
        }
        'ˑ' => {
            mods.length_mul = 1.28;
            true
        }
        '\u{0306}' => {
            mods.length_mul = 0.58;
            true
        }
        'ʼ' => {
            mods.ejective = true;
            true
        }
        'ⁿ' => {
            mods.nasal_release = true;
            true
        }
        'ˡ' => {
            mods.lateral_release = true;
            true
        }
        '\u{031D}' => {
            mods.raised = true;
            true
        }
        '\u{031E}' => {
            mods.lowered = true;
            true
        }
        '\u{0339}' => {
            mods.more_rounded = true;
            true
        }
        '\u{031C}' => {
            mods.less_rounded = true;
            true
        }
        '\u{033D}' => {
            mods.mid_centralized = true;
            true
        }
        '\u{0318}' => {
            mods.atr = true;
            true
        }
        '\u{0319}' => {
            mods.rtr = true;
            true
        }
        '\u{033A}' => {
            mods.apical = true;
            true
        }
        '\u{033B}' => {
            mods.laminal = true;
            true
        }
        '\u{033C}' => {
            mods.linguolabial = true;
            true
        }
        _ => false,
    }
}

#[inline]
fn is_combining_tone_mark(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x030B | 0x0301 | 0x0304 | 0x0300 | 0x030F | 0x030C | 0x0302
    ) || (0x1DC4..=0x1DC9).contains(&cp)
}

#[derive(Debug, Clone)]
struct ScannedSegmentAtom {
    raw: String,
    base: String,
    category: IpaSegmentCategory,
    voiced: bool,
    mods: MutableModifiers,
    tied_to_next: bool,
    tone_diacritics: Vec<char>,
}

#[derive(Debug, Clone)]
struct ToneTrailAtom {
    raw: String,
    right_chao: Vec<u8>,
    left_chao: Vec<u8>,
    digits: Vec<u8>,
}

#[derive(Debug, Clone)]
enum WordAtom {
    Seg(ScannedSegmentAtom),
    Dot,
    Stress { raw: String, stress: u8 },
    ToneTrail(ToneTrailAtom),
    Downstep(String),
    Upstep(String),
}

fn resolve_base_info(
    raw_base: &str,
    mods: &mut MutableModifiers,
) -> (String, IpaSegmentCategory, bool) {
    let mut base = raw_base.to_string();
    if base == "ɫ" {
        base = "l".to_string();
        mods.velarized = true;
    } else if base == "ɚ" {
        mods.rhotic = true;
    } else if base == "ɝ" {
        mods.rhotic = true;
    }

    if mods.syllabic && (base == "z" || base == "ʐ") {
        if base == "z" {
            base = if mods.labialized {
                "ʮ".to_string()
            } else {
                "ɿ".to_string()
            };
        } else {
            base = if mods.labialized {
                "ʯ".to_string()
            } else {
                "ʅ".to_string()
            };
        }
        mods.syllabic = false;
        mods.labialized = false;
    }

    if is_vowel_base(&base) {
        let voiced = !mods.voiceless;
        return (base, IpaSegmentCategory::Vowel, voiced);
    }

    if let Some((cat, info_voiced)) = lookup_consonant_info(&base) {
        let voiced = if mods.voiceless {
            false
        } else if mods.voiced_override {
            true
        } else {
            info_voiced
        };
        return (base, cat, voiced);
    }

    (base, IpaSegmentCategory::Stop, false)
}

fn to_parsed_segment(atom: &ScannedSegmentAtom) -> ParsedIpaSegment {
    let voiced = if atom.mods.voiceless {
        false
    } else if atom.mods.voiced_override {
        true
    } else {
        atom.voiced
    };
    ParsedIpaSegment {
        raw: atom.raw.clone(),
        base: atom.base.clone(),
        category: atom.category,
        voiced,
        modifiers: atom.mods.to_frozen(),
    }
}

fn scan_word_atoms(word: &str) -> Vec<WordAtom> {
    let cps: Vec<char> = word.chars().collect();
    let mut raw_atoms: Vec<WordAtom> = Vec::new();
    let mut i = 0usize;
    let mut pending_pre_creaky = false;

    while i < cps.len() {
        let ch = cps[i];

        if ch == '.' || ch == '-' {
            raw_atoms.push(WordAtom::Dot);
            i += 1;
            continue;
        }

        if ch == 'ˈ' || ch == 'ˌ' {
            raw_atoms.push(WordAtom::Stress {
                raw: ch.to_string(),
                stress: if ch == 'ˈ' { 1 } else { 2 },
            });
            i += 1;
            continue;
        }

        if ch == 'ꜜ' || ch == '↓' {
            raw_atoms.push(WordAtom::Downstep(ch.to_string()));
            i += 1;
            continue;
        }

        if ch == 'ꜛ' || ch == '↑' {
            raw_atoms.push(WordAtom::Upstep(ch.to_string()));
            i += 1;
            continue;
        }

        if right_chao_level(ch).is_some()
            || left_chao_level(ch).is_some()
            || ('0'..='5').contains(&ch)
            || superscript_digit(ch).is_some()
        {
            let mut raw_tone = String::new();
            let mut right_chao: Vec<u8> = Vec::new();
            let mut left_chao: Vec<u8> = Vec::new();
            let mut digits: Vec<u8> = Vec::new();
            while i < cps.len() {
                let tc = cps[i];
                if let Some(lv) = right_chao_level(tc) {
                    right_chao.push(lv);
                    raw_tone.push(tc);
                    i += 1;
                } else if let Some(lv) = left_chao_level(tc) {
                    left_chao.push(lv);
                    raw_tone.push(tc);
                    i += 1;
                } else if ('0'..='5').contains(&tc) {
                    digits.push((tc as u8) - b'0');
                    raw_tone.push(tc);
                    i += 1;
                } else if let Some(d) = superscript_digit(tc) {
                    digits.push(d);
                    raw_tone.push(tc);
                    i += 1;
                } else {
                    break;
                }
            }
            raw_atoms.push(WordAtom::ToneTrail(ToneTrailAtom {
                raw: raw_tone,
                right_chao,
                left_chao,
                digits,
            }));
            continue;
        }

        if ch == 'ˀ' && raw_atoms.is_empty() {
            pending_pre_creaky = true;
            i += 1;
            continue;
        }

        let mut base_str = String::new();
        let mut raw_str = String::new();
        if pending_pre_creaky {
            raw_str.push('ˀ');
        }
        if let Some(&next_ch) = cps.get(i + 1) {
            if (ch == 'ᵐ' && next_ch == 'b')
                || (ch == 'ⁿ' && next_ch == 'd')
                || (ch == 'ᵑ' && next_ch == 'ɡ')
            {
                base_str.push(ch);
                base_str.push(next_ch);
                raw_str.push_str(&base_str);
                i += 2;
            } else {
                base_str.push(ch);
                raw_str.push(ch);
                i += 1;
            }
        } else {
            base_str.push(ch);
            raw_str.push(ch);
            i += 1;
        }

        let mut mods = MutableModifiers::default();
        if pending_pre_creaky {
            mods.creaky = true;
            pending_pre_creaky = false;
        }
        let mut tone_diacritics: Vec<char> = Vec::new();
        let mut tied_to_next = false;

        while i < cps.len() {
            let mc = cps[i];
            if mc == '\u{0361}' || mc == '\u{035C}' {
                tied_to_next = true;
                raw_str.push(mc);
                i += 1;
                continue;
            }
            if mc == 'ᵝ' && base_str == "ɯ" {
                base_str.push(mc);
                raw_str.push(mc);
                i += 1;
                continue;
            }
            if is_combining_tone_mark(mc) {
                tone_diacritics.push(mc);
                raw_str.push(mc);
                i += 1;
                continue;
            }
            // Do not treat 'ⁿ' as post-base nasal release when it prefixes 'd' (prenasalized ⁿd)
            if mc == 'ⁿ' && cps.get(i + 1) == Some(&'d') {
                break;
            }
            if apply_modifier_char(mc, &mut mods) {
                raw_str.push(mc);
                i += 1;
                continue;
            }
            if is_combining_mark(mc) {
                raw_str.push(mc);
                i += 1;
                continue;
            }
            break;
        }

        let tied_from_prev = matches!(
            raw_atoms.last(),
            Some(WordAtom::Seg(prev_seg)) if prev_seg.tied_to_next
        );

        if tied_from_prev && (base_str == "z" || base_str == "ʐ") && mods.syllabic {
            let (cat, v) = lookup_consonant_info(&base_str)
                .unwrap_or((IpaSegmentCategory::Fricative, true));
            raw_atoms.push(WordAtom::Seg(ScannedSegmentAtom {
                raw: raw_str,
                base: base_str,
                category: cat,
                voiced: v,
                mods,
                tied_to_next,
                tone_diacritics,
            }));
            continue;
        }

        let (res_base, res_cat, res_voiced) = resolve_base_info(&base_str, &mut mods);
        raw_atoms.push(WordAtom::Seg(ScannedSegmentAtom {
            raw: raw_str,
            base: res_base,
            category: res_cat,
            voiced: res_voiced,
            mods,
            tied_to_next,
            tone_diacritics,
        }));
    }

    // Pass 1: Fuse explicit tie-bar pairs (͡ U+0361 / ͜ U+035C)
    let mut tie_merged: Vec<WordAtom> = Vec::with_capacity(raw_atoms.len());
    let mut idx = 0usize;
    while idx < raw_atoms.len() {
        if let WordAtom::Seg(cur) = &raw_atoms[idx] {
            if cur.tied_to_next {
                if let Some(WordAtom::Seg(nxt)) = raw_atoms.get(idx + 1) {
                    let mut pair_base = String::with_capacity(cur.base.len() + nxt.base.len());
                    pair_base.push_str(&cur.base);
                    pair_base.push_str(&nxt.base);
                    let merged_mods = MutableModifiers::merge(&cur.mods, &nxt.mods);
                    let pair_info = lookup_consonant_info(&pair_base);
                    let category = if let Some((cat, _)) = pair_info {
                        cat
                    } else if cur.category == IpaSegmentCategory::Stop
                        && nxt.category == IpaSegmentCategory::Fricative
                    {
                        IpaSegmentCategory::Affricate
                    } else {
                        cur.category
                    };
                    let base_voiced = pair_info
                        .map(|(_, v)| v)
                        .unwrap_or(cur.voiced && nxt.voiced);
                    let voiced = if merged_mods.voiceless {
                        false
                    } else if merged_mods.voiced_override {
                        true
                    } else {
                        base_voiced
                    };
                    let mut raw_pair = String::with_capacity(cur.raw.len() + nxt.raw.len());
                    raw_pair.push_str(&cur.raw);
                    raw_pair.push_str(&nxt.raw);
                    let mut td = cur.tone_diacritics.clone();
                    td.extend_from_slice(&nxt.tone_diacritics);
                    tie_merged.push(WordAtom::Seg(ScannedSegmentAtom {
                        raw: raw_pair,
                        base: pair_base,
                        category,
                        voiced,
                        mods: merged_mods,
                        tied_to_next: nxt.tied_to_next,
                        tone_diacritics: td,
                    }));
                    idx += 2;
                    continue;
                }
            }
        }
        tie_merged.push(raw_atoms[idx].clone());
        idx += 1;
    }

    // Pass 2: Contextual homorganic affricate disambiguation without explicit tie-bar
    let is_syllabic_atom = |a: &ScannedSegmentAtom| -> bool {
        (a.category == IpaSegmentCategory::Vowel && !a.mods.non_syllabic) || a.mods.syllabic
    };

    let has_preceding_syllabic = |pos: usize, list: &[WordAtom]| -> bool {
        for k in (0..pos).rev() {
            if let WordAtom::Seg(a) = &list[k] {
                if is_syllabic_atom(a) {
                    return true;
                }
            }
        }
        false
    };

    let has_following_syllabic_in_span = |pos: usize, list: &[WordAtom]| -> bool {
        for a in &list[pos..] {
            match a {
                WordAtom::Dot | WordAtom::Stress { .. } => return false,
                WordAtom::Seg(s) if is_syllabic_atom(s) => return true,
                _ => {}
            }
        }
        false
    };

    let mut out: Vec<WordAtom> = Vec::with_capacity(tie_merged.len());
    let mut j = 0usize;
    while j < tie_merged.len() {
        if let WordAtom::Seg(cur) = &tie_merged[j] {
            if let Some(WordAtom::Seg(nxt)) = tie_merged.get(j + 1) {
                if !cur.mods.unreleased
                    && (cur.mods.length_mul - 1.0).abs() < 1e-12
                    && !cur.mods.syllabic
                    && !nxt.mods.syllabic
                {
                    let mut pair_base = String::with_capacity(cur.base.len() + nxt.base.len());
                    pair_base.push_str(&cur.base);
                    pair_base.push_str(&nxt.base);
                    let is_click_accomp = matches!(cur.base.as_str(), "k" | "ɡ" | "ŋ" | "q")
                        && matches!(nxt.base.as_str(), "ʘ" | "ǀ" | "ǃ" | "ǂ" | "ǁ");
                    if is_click_accomp {
                        let merged_mods = MutableModifiers::merge(&cur.mods, &nxt.mods);
                        let (_, info_voiced) = lookup_consonant_info(&pair_base)
                            .unwrap_or((IpaSegmentCategory::Stop, false));
                        let voiced = if merged_mods.voiceless {
                            false
                        } else if merged_mods.voiced_override {
                            true
                        } else {
                            info_voiced
                        };
                        let mut raw_pair = String::with_capacity(cur.raw.len() + nxt.raw.len());
                        raw_pair.push_str(&cur.raw);
                        raw_pair.push_str(&nxt.raw);
                        let mut td = cur.tone_diacritics.clone();
                        td.extend_from_slice(&nxt.tone_diacritics);
                        out.push(WordAtom::Seg(ScannedSegmentAtom {
                            raw: raw_pair,
                            base: pair_base,
                            category: IpaSegmentCategory::Stop,
                            voiced,
                            mods: merged_mods,
                            tied_to_next: false,
                            tone_diacritics: td,
                        }));
                        j += 2;
                        continue;
                    }
                    if is_homorganic_affricate(&pair_base) {
                        let has_aspiration =
                            cur.mods.aspirated || nxt.mods.aspirated || nxt.mods.breathy;
                        let at_word_onset = !has_preceding_syllabic(j, &tie_merged);
                        let before_syllabic =
                            j + 2 <= tie_merged.len() && has_following_syllabic_in_span(j + 2, &tie_merged);
                        if has_aspiration || at_word_onset || before_syllabic {
                            let merged_mods = MutableModifiers::merge(&cur.mods, &nxt.mods);
                            let (_, info_voiced) = lookup_consonant_info(&pair_base)
                                .unwrap_or((IpaSegmentCategory::Affricate, false));
                            let voiced = if merged_mods.voiceless {
                                false
                            } else if merged_mods.voiced_override {
                                true
                            } else {
                                info_voiced
                            };
                            let mut raw_pair = String::with_capacity(cur.raw.len() + nxt.raw.len());
                            raw_pair.push_str(&cur.raw);
                            raw_pair.push_str(&nxt.raw);
                            let mut td = cur.tone_diacritics.clone();
                            td.extend_from_slice(&nxt.tone_diacritics);
                            out.push(WordAtom::Seg(ScannedSegmentAtom {
                                raw: raw_pair,
                                base: pair_base,
                                category: IpaSegmentCategory::Affricate,
                                voiced,
                                mods: merged_mods,
                                tied_to_next: false,
                                tone_diacritics: td,
                            }));
                            j += 2;
                            continue;
                        }
                    }
                }
            }
        }
        out.push(tie_merged[j].clone());
        j += 1;
    }

    out
}

fn is_valid_complex_onset(cluster: &[ScannedSegmentAtom]) -> bool {
    let n = cluster.len();
    if n == 0 {
        return true;
    }
    if cluster.iter().any(|c| c.mods.unreleased) {
        return false;
    }
    if n == 1 {
        return true;
    }

    if n == 2 {
        let c0 = &cluster[0];
        let c1 = &cluster[1];
        let is_c0_obstruent = matches!(
            c0.category,
            IpaSegmentCategory::Stop
                | IpaSegmentCategory::Fricative
                | IpaSegmentCategory::Affricate
        ) && c0.base != "ʔ";
        let is_c1_approximant = matches!(
            c1.category,
            IpaSegmentCategory::Glide
                | IpaSegmentCategory::Liquid
                | IpaSegmentCategory::Tap
                | IpaSegmentCategory::Trill
        ) || (c1.base == "ʁ" && is_uvular_rhotic_pre_base(&c0.base));

        if is_c0_obstruent && is_c1_approximant {
            if (c0.base == "t" || c0.base == "d") && c1.base == "l" {
                return false;
            }
            return true;
        }

        if (matches!(
            c0.category,
            IpaSegmentCategory::Nasal | IpaSegmentCategory::Liquid
        ) || c0.base == "ʁ")
            && is_medial_glide_base(&c1.base)
        {
            return true;
        }

        if (c0.base == "s" || c0.base == "ʃ")
            && matches!(c1.base.as_str(), "p" | "t" | "k" | "m" | "n")
        {
            return true;
        }

        return false;
    }

    if n == 3 {
        let c0 = &cluster[0];
        let c1 = &cluster[1];
        let c2 = &cluster[2];
        let is_sibilant = c0.base == "s" || c0.base == "ʃ";
        let is_voiceless_stop = matches!(c1.base.as_str(), "p" | "t" | "k");
        let is_approximant = matches!(
            c2.category,
            IpaSegmentCategory::Glide
                | IpaSegmentCategory::Liquid
                | IpaSegmentCategory::Tap
                | IpaSegmentCategory::Trill
        ) || c2.base == "ʁ";
        if is_sibilant && is_voiceless_stop && is_approximant {
            return true;
        }

        let is_c0_obstruent = matches!(
            c0.category,
            IpaSegmentCategory::Stop | IpaSegmentCategory::Fricative
        ) && c0.base != "ʔ";
        let is_c1_liquid_or_rhotic = matches!(
            c1.category,
            IpaSegmentCategory::Liquid | IpaSegmentCategory::Tap | IpaSegmentCategory::Trill
        ) || (c1.base == "ʁ" && is_uvular_rhotic_pre_base(&c0.base));
        if is_c0_obstruent && is_c1_liquid_or_rhotic && is_medial_glide_base(&c2.base) {
            return true;
        }
        return false;
    }

    false
}

#[derive(Debug, Default)]
struct RawSyllableChunk {
    segs: Vec<ScannedSegmentAtom>,
    stress: u8,
    tone_trails: Vec<ToneTrailAtom>,
    downstep_after: bool,
    upstep_before: bool,
    raw_parts: Vec<String>,
}

fn split_hiatus_vowel_run(vowels: &[ScannedSegmentAtom]) -> Vec<Vec<ScannedSegmentAtom>> {
    if vowels.len() <= 1 {
        return vec![vowels.to_vec()];
    }

    if vowels.len() == 2
        && vowels[0].base == vowels[1].base
        && !vowels[0].mods.non_syllabic
        && !vowels[1].mods.non_syllabic
    {
        return vec![vowels.to_vec()];
    }

    let mut groups: Vec<Vec<ScannedSegmentAtom>> = Vec::new();
    let mut idx = 0usize;
    while idx < vowels.len() {
        let v0 = &vowels[idx];
        let Some(v1) = vowels.get(idx + 1) else {
            groups.push(vec![v0.clone()]);
            break;
        };

        if v0.base == v1.base && !v0.mods.non_syllabic && !v1.mods.non_syllabic {
            groups.push(vec![v0.clone(), v1.clone()]);
            idx += 2;
            continue;
        }

        let o0 = lookup_vowel_openness(&v0.base).unwrap_or(3.0)
            + if v0.mods.length_mul > 1.0 { 3.0 } else { 0.0 };
        let o1 = lookup_vowel_openness(&v1.base).unwrap_or(3.0)
            + if v1.mods.length_mul > 1.0 { 3.0 } else { 0.0 };
        let v2 = vowels.get(idx + 2);

        if (is_high_medial_vowel(&v0.base) || v0.mods.non_syllabic)
            && !v1.mods.non_syllabic
            && o1 >= o0
        {
            if let Some(v2_seg) = v2 {
                let o2 = lookup_vowel_openness(&v2_seg.base).unwrap_or(3.0);
                if (is_high_medial_vowel(&v2_seg.base)
                    || v2_seg.base == "ə"
                    || v2_seg.mods.non_syllabic)
                    && o2 < o1
                {
                    groups.push(vec![v0.clone(), v1.clone(), v2_seg.clone()]);
                    idx += 3;
                    continue;
                }
            }
            groups.push(vec![v0.clone(), v1.clone()]);
            idx += 2;
            continue;
        }

        if o0 > o1
            && (is_high_medial_vowel(&v1.base)
                || v1.base == "ə"
                || v1.base == "ɚ"
                || v1.mods.non_syllabic)
        {
            if let Some(v2_seg) = v2 {
                if !v2_seg.mods.non_syllabic
                    && lookup_vowel_openness(&v2_seg.base).unwrap_or(3.0) > o1
                {
                    groups.push(vec![v0.clone()]);
                    idx += 1;
                    continue;
                }
            }
            groups.push(vec![v0.clone(), v1.clone()]);
            idx += 2;
            continue;
        }

        groups.push(vec![v0.clone()]);
        idx += 1;
    }

    groups
}

fn syllabify_continuous_segments(segs: &[ScannedSegmentAtom]) -> Vec<Vec<ScannedSegmentAtom>> {
    if segs.is_empty() {
        return Vec::new();
    }

    let mut raw_blocks: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < segs.len() {
        if segs[i].category == IpaSegmentCategory::Vowel {
            let start = i;
            while i < segs.len() && segs[i].category == IpaSegmentCategory::Vowel {
                i += 1;
            }
            raw_blocks.push((start, i));
        } else if segs[i].mods.syllabic {
            raw_blocks.push((i, i + 1));
            i += 1;
        } else {
            i += 1;
        }
    }

    if raw_blocks.is_empty() {
        return vec![segs.to_vec()];
    }

    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for (rb_start, rb_end) in raw_blocks {
        let slice = &segs[rb_start..rb_end];
        if slice.len() > 1 && slice[0].category == IpaSegmentCategory::Vowel {
            let sub_runs = split_hiatus_vowel_run(slice);
            let mut cursor = rb_start;
            for run in sub_runs {
                let len = run.len();
                blocks.push((cursor, cursor + len));
                cursor += len;
            }
        } else {
            blocks.push((rb_start, rb_end));
        }
    }

    if blocks.len() == 1 {
        return vec![segs.to_vec()];
    }

    let mut split_points: Vec<usize> = Vec::with_capacity(blocks.len() + 1);
    split_points.push(0);
    for b in 0..(blocks.len() - 1) {
        let prev_end = blocks[b].1;
        let next_start = blocks[b + 1].0;
        let inter_consonants = &segs[prev_end..next_start];
        let m = inter_consonants.len();

        if m == 0 {
            split_points.push(next_start);
            continue;
        }

        let mut chosen_k = m;
        for k in 0..m {
            if is_valid_complex_onset(&inter_consonants[k..]) {
                chosen_k = k;
                break;
            }
        }
        split_points.push(prev_end + chosen_k);
    }
    split_points.push(segs.len());

    let mut result: Vec<Vec<ScannedSegmentAtom>> = Vec::new();
    for s_idx in 0..(split_points.len() - 1) {
        let chunk = &segs[split_points[s_idx]..split_points[s_idx + 1]];
        if !chunk.is_empty() {
            result.push(chunk.to_vec());
        }
    }
    result
}

fn syllabify_word_atoms(atoms: &[WordAtom]) -> Vec<RawSyllableChunk> {
    let mut hard_chunks: Vec<RawSyllableChunk> = Vec::new();
    let mut cur = RawSyllableChunk::default();

    let flush_current = |cur: &mut RawSyllableChunk, hard_chunks: &mut Vec<RawSyllableChunk>| {
        if !cur.segs.is_empty() || !cur.tone_trails.is_empty() {
            hard_chunks.push(std::mem::take(cur));
        }
    };

    for atom in atoms {
        match atom {
            WordAtom::Dot => {
                flush_current(&mut cur, &mut hard_chunks);
            }
            WordAtom::Stress { raw, stress } => {
                flush_current(&mut cur, &mut hard_chunks);
                cur.stress = *stress;
                cur.raw_parts.push(raw.clone());
            }
            WordAtom::Upstep(raw) => {
                if !cur.segs.is_empty() {
                    flush_current(&mut cur, &mut hard_chunks);
                }
                cur.upstep_before = true;
                cur.raw_parts.push(raw.clone());
            }
            WordAtom::Downstep(raw) => {
                if !cur.segs.is_empty() {
                    cur.downstep_after = true;
                    cur.raw_parts.push(raw.clone());
                    flush_current(&mut cur, &mut hard_chunks);
                } else if let Some(prev) = hard_chunks.last_mut() {
                    prev.downstep_after = true;
                    prev.raw_parts.push(raw.clone());
                } else {
                    cur.downstep_after = true;
                    cur.raw_parts.push(raw.clone());
                }
            }
            WordAtom::ToneTrail(tt) => {
                if !cur.segs.is_empty() {
                    cur.tone_trails.push(tt.clone());
                    cur.raw_parts.push(tt.raw.clone());
                    flush_current(&mut cur, &mut hard_chunks);
                } else if let Some(prev) = hard_chunks.last_mut() {
                    prev.tone_trails.push(tt.clone());
                    prev.raw_parts.push(tt.raw.clone());
                } else {
                    cur.tone_trails.push(tt.clone());
                    cur.raw_parts.push(tt.raw.clone());
                }
            }
            WordAtom::Seg(seg) => {
                cur.segs.push(seg.clone());
                cur.raw_parts.push(seg.raw.clone());
            }
        }
    }
    flush_current(&mut cur, &mut hard_chunks);

    let mut final_chunks: Vec<RawSyllableChunk> = Vec::new();
    for hc in hard_chunks {
        if hc.segs.is_empty() {
            continue;
        }
        let sub_seg_lists = syllabify_continuous_segments(&hc.segs);
        if sub_seg_lists.len() <= 1 {
            final_chunks.push(hc);
            continue;
        }
        let total_subs = sub_seg_lists.len();
        for (k, sub_segs) in sub_seg_lists.into_iter().enumerate() {
            let is_first = k == 0;
            let is_last = k + 1 == total_subs;
            let mut raw_parts: Vec<String> = Vec::new();
            if is_first && hc.upstep_before {
                raw_parts.push("ꜛ".to_string());
            }
            if is_first && hc.stress == 1 {
                raw_parts.push("ˈ".to_string());
            } else if is_first && hc.stress == 2 {
                raw_parts.push("ˌ".to_string());
            }
            for s in &sub_segs {
                raw_parts.push(s.raw.clone());
            }
            if is_last {
                for tt in &hc.tone_trails {
                    raw_parts.push(tt.raw.clone());
                }
                if hc.downstep_after {
                    raw_parts.push("ꜜ".to_string());
                }
            }
            final_chunks.push(RawSyllableChunk {
                segs: sub_segs,
                stress: if is_first { hc.stress } else { 0 },
                tone_trails: if is_last {
                    hc.tone_trails.clone()
                } else {
                    Vec::new()
                },
                downstep_after: is_last && hc.downstep_after,
                upstep_before: is_first && hc.upstep_before,
                raw_parts,
            });
        }
    }

    final_chunks
}

fn resolve_diacritic_targets(
    marks: &[char],
    diacritic_mode: ToneDiacriticMode,
    concave_mode: ConcaveCircumflexMode,
) -> Option<Vec<f64>> {
    if marks.is_empty() {
        return None;
    }

    if diacritic_mode == ToneDiacriticMode::Pinyin {
        match marks[0] {
            '\u{0304}' => return Some(vec![5.0, 5.0]),
            '\u{0301}' => return Some(vec![3.0, 5.0]),
            '\u{030C}' => return Some(vec![2.0, 1.0, 4.0]),
            '\u{0300}' => return Some(vec![5.0, 1.0]),
            _ => {}
        }
    }

    let mut single_levels: Vec<f64> = Vec::new();
    for &m in marks {
        match m {
            '\u{030B}' => single_levels.push(5.0),
            '\u{0301}' => single_levels.push(4.0),
            '\u{0304}' => single_levels.push(3.0),
            '\u{0300}' => single_levels.push(2.0),
            '\u{030F}' => single_levels.push(1.0),
            '\u{030C}' => return Some(vec![1.0, 5.0]),
            '\u{0302}' => return Some(vec![5.0, 1.0]),
            '\u{1DC4}' => return Some(vec![3.0, 5.0]),
            '\u{1DC5}' => return Some(vec![1.0, 3.0]),
            '\u{1DC6}' => return Some(vec![3.0, 1.0]),
            '\u{1DC7}' => return Some(vec![5.0, 3.0]),
            '\u{1DC8}' => {
                return Some(if concave_mode == ConcaveCircumflexMode::StrictIpa {
                    vec![3.0, 5.0, 3.0]
                } else {
                    vec![2.0, 1.0, 4.0]
                });
            }
            '\u{1DC9}' => return Some(vec![2.0, 1.0, 4.0]),
            _ => {}
        }
    }

    if single_levels.is_empty() {
        return None;
    }
    if single_levels.len() == 1 {
        let lv = single_levels[0];
        return Some(vec![lv, lv]);
    }
    single_levels.truncate(3);
    Some(single_levels)
}

#[inline]
fn clamp_targets_to_three(seq: &[f64]) -> Vec<f64> {
    if seq.len() <= 3 {
        return seq.to_vec();
    }
    vec![seq[0], seq[seq.len() / 2], seq[seq.len() - 1]]
}

fn normalize_tone_spec_for_syllable(
    chunk: &RawSyllableChunk,
    coda: &[ParsedIpaSegment],
    options: &IpaParseOptions,
) -> NormalizedToneSpec {
    let diacritic_mode = options.tone_diacritic_mode.unwrap_or_default();
    let number_mode = options.tone_number_mode.unwrap_or_default();
    let concave_mode = options.concave_circumflex_mode.unwrap_or_default();

    let mut right_chao: Vec<f64> = Vec::new();
    let mut left_chao: Vec<f64> = Vec::new();
    let mut digits: Vec<u8> = Vec::new();
    for tt in &chunk.tone_trails {
        right_chao.extend(tt.right_chao.iter().map(|&x| x as f64));
        left_chao.extend(tt.left_chao.iter().map(|&x| x as f64));
        digits.extend_from_slice(&tt.digits);
    }

    let mut all_marks: Vec<char> = Vec::new();
    for s in &chunk.segs {
        all_marks.extend_from_slice(&s.tone_diacritics);
    }
    let diacritic_targets = resolve_diacritic_targets(&all_marks, diacritic_mode, concave_mode);

    let has_explicit_tone_input = !right_chao.is_empty()
        || !left_chao.is_empty()
        || !digits.is_empty()
        || diacritic_targets.is_some();

    let last_coda = coda.last();
    let has_glottal_stop_coda = matches!(last_coda, Some(c) if c.base == "ʔ");
    let has_unreleased_oral_stop_coda = coda
        .iter()
        .any(|c| c.category == IpaSegmentCategory::Stop && c.modifiers.unreleased);
    let has_tonal_oral_stop_coda = has_explicit_tone_input
        && matches!(
            last_coda,
            Some(c)
                if c.category == IpaSegmentCategory::Stop
                    && matches!(c.base.as_str(), "p" | "t" | "k" | "ʈ" | "c" | "q")
        );

    let is_checked =
        has_glottal_stop_coda || has_unreleased_oral_stop_coda || has_tonal_oral_stop_coda;

    let attach_flags = |kind: IpaToneKind,
                        targets: Vec<f64>,
                        sandhi_targets: Option<Vec<f64>>|
     -> NormalizedToneSpec {
        NormalizedToneSpec {
            kind,
            targets,
            sandhi_targets,
            is_checked,
            downstep_after: if chunk.downstep_after {
                Some(true)
            } else {
                None
            },
            upstep_before: if chunk.upstep_before {
                Some(true)
            } else {
                None
            },
        }
    };

    let expand_citation_targets = |pts: &[f64]| -> Vec<f64> {
        let clamped = clamp_targets_to_three(pts);
        if clamped.len() == 1 {
            if is_checked {
                vec![clamped[0]]
            } else {
                vec![clamped[0], clamped[0]]
            }
        } else {
            clamped
        }
    };

    let classify_targets = |pts: &[f64]| -> IpaToneKind {
        if pts.is_empty() {
            return IpaToneKind::Neutral;
        }
        if is_checked {
            return IpaToneKind::Checked;
        }
        let all_same = pts.iter().all(|&v| (v - pts[0]).abs() < 1e-9);
        if all_same {
            IpaToneKind::Level
        } else {
            IpaToneKind::Contour
        }
    };

    // Priority 1: Chao tone letters
    if !right_chao.is_empty() || !left_chao.is_empty() {
        if !right_chao.is_empty() && !left_chao.is_empty() {
            let targets = expand_citation_targets(&right_chao);
            let sandhi = expand_citation_targets(&left_chao);
            let kind = classify_targets(&sandhi);
            return attach_flags(kind, targets, Some(sandhi));
        }
        let sole = expand_citation_targets(if !right_chao.is_empty() {
            &right_chao
        } else {
            &left_chao
        });
        let kind = classify_targets(&sole);
        return attach_flags(kind, sole, None);
    }

    // Priority 2: Numeric / superscript tone digits
    if !digits.is_empty() {
        if digits.len() == 1 {
            let d = digits[0];
            if d == 0 {
                return attach_flags(IpaToneKind::Neutral, Vec::new(), None);
            }
            if number_mode == ToneNumberMode::Mandarin && !is_checked {
                match d {
                    1 => return attach_flags(IpaToneKind::Level, vec![5.0, 5.0], None),
                    2 => return attach_flags(IpaToneKind::Contour, vec![3.0, 5.0], None),
                    3 => return attach_flags(IpaToneKind::Contour, vec![2.0, 1.0, 4.0], None),
                    4 => return attach_flags(IpaToneKind::Contour, vec![5.0, 1.0], None),
                    5 => return attach_flags(IpaToneKind::Neutral, Vec::new(), None),
                    _ => {}
                }
            }
            if is_checked {
                return attach_flags(IpaToneKind::Checked, vec![d as f64], None);
            }
            return attach_flags(IpaToneKind::Level, vec![d as f64, d as f64], None);
        }

        let non_zero: Vec<f64> = digits
            .iter()
            .copied()
            .filter(|&d| (1..=5).contains(&d))
            .map(|d| d as f64)
            .collect();
        if non_zero.is_empty() {
            return attach_flags(IpaToneKind::Neutral, Vec::new(), None);
        }
        let targets = clamp_targets_to_three(&non_zero);
        let kind = classify_targets(&targets);
        return attach_flags(kind, targets, None);
    }

    // Priority 3: Combining tone diacritics
    if let Some(dt) = diacritic_targets {
        let targets = if is_checked && dt.len() == 2 && (dt[0] - dt[1]).abs() < 1e-9 {
            vec![dt[0]]
        } else {
            dt
        };
        let kind = classify_targets(&targets);
        return attach_flags(kind, targets, None);
    }

    let kind = if is_checked {
        IpaToneKind::Checked
    } else if chunk.stress > 0 || chunk.downstep_after || chunk.upstep_before {
        IpaToneKind::Accent
    } else {
        IpaToneKind::Unmarked
    };

    attach_flags(kind, Vec::new(), None)
}

fn format_canonical_segment(seg: &ParsedIpaSegment) -> String {
    let mut s = seg.base.clone();
    let m = &seg.modifiers;
    if m.dental {
        s.push('\u{032A}');
    }
    if m.advanced {
        s.push('\u{031F}');
    }
    if m.retracted {
        s.push('\u{0320}');
    }
    if m.voiceless {
        s.push('\u{0325}');
    }
    if m.voiced_override {
        s.push('\u{032C}');
    }
    if m.breathy && seg.category == IpaSegmentCategory::Vowel {
        s.push('\u{0324}');
    }
    if m.creaky {
        s.push('\u{0330}');
    }
    if m.syllabic {
        s.push('\u{0329}');
    }
    if m.non_syllabic {
        s.push('\u{032F}');
    }
    if m.centralized {
        s.push('\u{0308}');
    }
    if m.mid_centralized {
        s.push('\u{033D}');
    }
    if m.raised {
        s.push('\u{031D}');
    }
    if m.lowered {
        s.push('\u{031E}');
    }
    if m.more_rounded {
        s.push('\u{0339}');
    }
    if m.less_rounded {
        s.push('\u{031C}');
    }
    if m.atr {
        s.push('\u{0318}');
    }
    if m.rtr {
        s.push('\u{0319}');
    }
    if m.apical {
        s.push('\u{033A}');
    }
    if m.laminal {
        s.push('\u{033B}');
    }
    if m.linguolabial {
        s.push('\u{033C}');
    }
    if m.nasalized {
        s.push('\u{0303}');
    }
    if m.rhotic && seg.base != "ɚ" && seg.base != "ɝ" {
        s.push('˞');
    }
    if m.aspirated {
        s.push('ʰ');
    }
    if m.breathy && seg.category != IpaSegmentCategory::Vowel {
        s.push('ʱ');
    }
    if m.ejective {
        s.push('ʼ');
    }
    if m.nasal_release {
        s.push('ⁿ');
    }
    if m.lateral_release {
        s.push('ˡ');
    }
    if m.labialized {
        s.push('ʷ');
    }
    if m.palatalized {
        s.push('ʲ');
    }
    if m.velarized {
        s.push('ˠ');
    }
    if m.pharyngealized {
        s.push('ˤ');
    }
    if m.unreleased {
        s.push('\u{031A}');
    }
    if m.length_mul > 1.5 {
        s.push('ː');
    } else if m.length_mul > 1.1 {
        s.push('ˑ');
    } else if m.length_mul < 0.8 {
        s.push('\u{0306}');
    }
    s
}

#[inline]
fn level_to_chao_bar(lv: i32) -> Option<char> {
    match lv {
        5 => Some('˥'),
        4 => Some('˦'),
        3 => Some('˧'),
        2 => Some('˨'),
        1 => Some('˩'),
        _ => None,
    }
}

fn build_syllable_token(
    chunk: &mut RawSyllableChunk,
    word_initial: bool,
    word_final: bool,
    options: &IpaParseOptions,
) -> ParsedIpaSyllableToken {
    let mut nuc_start: Option<usize> = None;
    let mut nuc_end = 0usize;

    for (i, seg) in chunk.segs.iter().enumerate() {
        if seg.category == IpaSegmentCategory::Vowel {
            if nuc_start.is_none() {
                nuc_start = Some(i);
            }
            nuc_end = i + 1;
        } else if nuc_start.is_some() {
            break;
        }
    }

    if nuc_start.is_none() {
        for (i, seg) in chunk.segs.iter().enumerate() {
            if seg.mods.syllabic {
                nuc_start = Some(i);
                nuc_end = i + 1;
                break;
            }
        }
    }

    if nuc_start.is_none() {
        for (i, seg) in chunk.segs.iter_mut().enumerate() {
            if matches!(
                seg.category,
                IpaSegmentCategory::Nasal
                    | IpaSegmentCategory::Liquid
                    | IpaSegmentCategory::Glide
                    | IpaSegmentCategory::Trill
            ) {
                seg.mods.syllabic = true;
                nuc_start = Some(i);
                nuc_end = i + 1;
                break;
            }
        }
    }

    let mut onset_atoms: Vec<ScannedSegmentAtom>;
    let mut medial_atoms: Vec<ScannedSegmentAtom> = Vec::new();
    let nucleus_seg: ParsedIpaSegment;
    let mut offglide_atoms: Vec<ScannedSegmentAtom> = Vec::new();
    let mut coda_atoms: Vec<ScannedSegmentAtom>;

    if let Some(ns) = nuc_start {
        onset_atoms = chunk.segs[..ns].to_vec();
        let vocalic_atoms = &chunk.segs[ns..nuc_end];
        coda_atoms = chunk.segs[nuc_end..].to_vec();

        while onset_atoms.len() >= 2 && is_medial_glide_base(&onset_atoms.last().unwrap().base) {
            let g = onset_atoms.pop().unwrap();
            medial_atoms.insert(0, g);
        }

        while !coda_atoms.is_empty()
            && is_medial_glide_base(&coda_atoms[0].base)
            && vocalic_atoms[0].category == IpaSegmentCategory::Vowel
        {
            let g = coda_atoms.remove(0);
            offglide_atoms.push(g);
        }

        if vocalic_atoms.len() == 1 {
            nucleus_seg = to_parsed_segment(&vocalic_atoms[0]);
        } else if vocalic_atoms.len() == 2
            && vocalic_atoms[0].base == vocalic_atoms[1].base
            && !vocalic_atoms[0].mods.non_syllabic
            && !vocalic_atoms[1].mods.non_syllabic
        {
            let mut merged_mods =
                MutableModifiers::merge(&vocalic_atoms[0].mods, &vocalic_atoms[1].mods);
            merged_mods.length_mul = merged_mods.length_mul.max(1.65);
            let mut raw =
                String::with_capacity(vocalic_atoms[0].raw.len() + vocalic_atoms[1].raw.len());
            raw.push_str(&vocalic_atoms[0].raw);
            raw.push_str(&vocalic_atoms[1].raw);
            nucleus_seg = ParsedIpaSegment {
                raw,
                base: vocalic_atoms[0].base.clone(),
                category: IpaSegmentCategory::Vowel,
                voiced: !merged_mods.voiceless,
                modifiers: merged_mods.to_frozen(),
            };
        } else {
            let mut best_idx = 0usize;
            let mut best_score = f64::NEG_INFINITY;
            for (k, va) in vocalic_atoms.iter().enumerate() {
                let mut score = lookup_vowel_openness(&va.base).unwrap_or(3.0);
                if va.mods.non_syllabic {
                    score -= 10.0;
                }
                if va.mods.length_mul > 1.0 {
                    score += 3.0;
                }
                if va.mods.length_mul < 1.0 {
                    score -= 1.5;
                }
                if score > best_score
                    || ((score - best_score).abs() < 1e-9
                        && is_high_medial_vowel(&vocalic_atoms[best_idx].base))
                {
                    best_score = score;
                    best_idx = k;
                }
            }
            medial_atoms.extend_from_slice(&vocalic_atoms[..best_idx]);
            nucleus_seg = to_parsed_segment(&vocalic_atoms[best_idx]);
            let mut combined_off = vocalic_atoms[(best_idx + 1)..].to_vec();
            combined_off.extend(offglide_atoms);
            offglide_atoms = combined_off;
        }
    } else {
        onset_atoms = chunk.segs.clone();
        coda_atoms = Vec::new();
        nucleus_seg = ParsedIpaSegment {
            raw: "ə".to_string(),
            base: "ə".to_string(),
            category: IpaSegmentCategory::Vowel,
            voiced: true,
            modifiers: DEFAULT_IPA_MODIFIERS,
        };
    }

    let onset: Vec<ParsedIpaSegment> = onset_atoms.iter().map(to_parsed_segment).collect();
    let medial: Vec<ParsedIpaSegment> = medial_atoms.iter().map(to_parsed_segment).collect();
    let offglide: Vec<ParsedIpaSegment> = offglide_atoms.iter().map(to_parsed_segment).collect();
    let coda: Vec<ParsedIpaSegment> = coda_atoms.iter().map(to_parsed_segment).collect();

    let tone = normalize_tone_spec_for_syllable(chunk, &coda, options);

    let mut ipa = String::new();
    if tone.has_upstep_before() {
        ipa.push('ꜛ');
    }
    if chunk.stress == 1 {
        ipa.push('ˈ');
    } else if chunk.stress == 2 {
        ipa.push('ˌ');
    }
    for s in &onset {
        ipa.push_str(&format_canonical_segment(s));
    }
    for s in &medial {
        ipa.push_str(&format_canonical_segment(s));
    }
    ipa.push_str(&format_canonical_segment(&nucleus_seg));
    for s in &offglide {
        ipa.push_str(&format_canonical_segment(s));
    }
    for s in &coda {
        ipa.push_str(&format_canonical_segment(s));
    }
    let surface_targets = tone.surface_targets();
    if !surface_targets.is_empty() {
        for &lv in surface_targets {
            if let Some(bar) = level_to_chao_bar(lv.round() as i32) {
                ipa.push(bar);
            }
        }
    }
    if tone.has_downstep_after() {
        ipa.push('ꜜ');
    }

    let raw = chunk.raw_parts.concat();

    ParsedIpaSyllableToken {
        raw,
        ipa,
        onset,
        medial,
        nucleus: nucleus_seg,
        offglide,
        coda,
        stress: chunk.stress,
        tone,
        word_initial,
        word_final,
    }
}

enum TopPiece {
    Word(String),
    Pause {
        raw: String,
        boundary: IpaBoundaryKind,
        duration_sec: f64,
    },
}

fn split_top_level_pieces(normalized: &str) -> Vec<TopPiece> {
    let mut pieces: Vec<TopPiece> = Vec::new();
    let mut buf = String::new();
    let cps: Vec<char> = normalized.chars().collect();
    let mut i = 0usize;

    let flush_word = |buf: &mut String, pieces: &mut Vec<TopPiece>| {
        let trimmed = buf
            .trim_matches(|c| matches!(c, '/' | '[' | ']'))
            .trim();
        if !trimmed.is_empty() {
            pieces.push(TopPiece::Word(trimmed.to_string()));
        }
        buf.clear();
    };

    while i < cps.len() {
        let ch = cps[i];

        if ch.is_whitespace() {
            flush_word(&mut buf, &mut pieces);
            i += 1;
            continue;
        }

        if ch == '[' || ch == ']' {
            flush_word(&mut buf, &mut pieces);
            i += 1;
            continue;
        }

        if ch == '/' {
            let prev_space = i == 0 || cps[i - 1].is_whitespace();
            let next_space = i + 1 >= cps.len() || cps[i + 1].is_whitespace();
            flush_word(&mut buf, &mut pieces);
            if prev_space && next_space && !pieces.is_empty() && i + 1 < cps.len() {
                pieces.push(TopPiece::Pause {
                    raw: "/".to_string(),
                    boundary: IpaBoundaryKind::Minor,
                    duration_sec: 0.18,
                });
            }
            i += 1;
            continue;
        }

        if ch == '‖' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: "‖".to_string(),
                boundary: IpaBoundaryKind::Major,
                duration_sec: 0.30,
            });
            i += 1;
            continue;
        }

        if ch == '|' {
            flush_word(&mut buf, &mut pieces);
            if cps.get(i + 1) == Some(&'|') {
                pieces.push(TopPiece::Pause {
                    raw: "||".to_string(),
                    boundary: IpaBoundaryKind::Major,
                    duration_sec: 0.30,
                });
                i += 2;
            } else {
                pieces.push(TopPiece::Pause {
                    raw: "|".to_string(),
                    boundary: IpaBoundaryKind::Minor,
                    duration_sec: 0.18,
                });
                i += 1;
            }
            continue;
        }

        if ch == '↗' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: "↗".to_string(),
                boundary: IpaBoundaryKind::Question,
                duration_sec: 0.26,
            });
            i += 1;
            continue;
        }

        if ch == '↘' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: "↘".to_string(),
                boundary: IpaBoundaryKind::Major,
                duration_sec: 0.30,
            });
            i += 1;
            continue;
        }

        if matches!(ch, ',' | '，' | '、' | ';' | '；') {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: ch.to_string(),
                boundary: IpaBoundaryKind::Minor,
                duration_sec: 0.18,
            });
            i += 1;
            continue;
        }

        if ch == '?' || ch == '？' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: ch.to_string(),
                boundary: IpaBoundaryKind::Question,
                duration_sec: 0.26,
            });
            i += 1;
            continue;
        }

        if ch == '!' || ch == '！' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: ch.to_string(),
                boundary: IpaBoundaryKind::Exclamation,
                duration_sec: 0.26,
            });
            i += 1;
            continue;
        }

        if ch == '。' {
            flush_word(&mut buf, &mut pieces);
            pieces.push(TopPiece::Pause {
                raw: ch.to_string(),
                boundary: IpaBoundaryKind::Major,
                duration_sec: 0.30,
            });
            i += 1;
            continue;
        }

        if ch == '.' {
            let prev_space = i == 0 || cps[i - 1].is_whitespace();
            let next_end_or_space = i + 1 >= cps.len() || cps[i + 1].is_whitespace();
            if prev_space && next_end_or_space {
                flush_word(&mut buf, &mut pieces);
                pieces.push(TopPiece::Pause {
                    raw: ".".to_string(),
                    boundary: IpaBoundaryKind::Major,
                    duration_sec: 0.30,
                });
                i += 1;
                continue;
            }
        }

        buf.push(ch);
        i += 1;
    }
    flush_word(&mut buf, &mut pieces);

    pieces
}

/// Fallible IPA/X-SAMPA sequence parser returning `Err` on empty input.
pub fn try_parse_ipa_sequence(
    input: &str,
    options: Option<&IpaParseOptions>,
) -> Result<Vec<ParsedIpaToken>, String> {
    let default_opts = IpaParseOptions::default();
    let opts = options.unwrap_or(&default_opts);
    let explicit_xsampa = opts.format == Some(IpaInputFormat::Xsampa);

    let mut trimmed = input.trim();
    if (trimmed.starts_with('/') && trimmed.ends_with('/') && trimmed.len() >= 2)
        || (trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2)
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    if trimmed.is_empty() {
        return Err("Empty IPA input".to_string());
    }

    let ipa_source = if explicit_xsampa {
        xsampa_to_ipa(trimmed)
    } else {
        trimmed.to_string()
    };
    let normalized = normalize_ipa_string(&ipa_source, opts.tone_diacritic_mode.unwrap_or_default());
    let top_pieces = split_top_level_pieces(&normalized);

    let mut out: Vec<ParsedIpaToken> = Vec::new();
    for piece in top_pieces {
        match piece {
            TopPiece::Pause {
                raw,
                boundary,
                duration_sec,
            } => {
                out.push(ParsedIpaToken::Pause(ParsedIpaPauseToken {
                    raw,
                    boundary,
                    duration_sec,
                }));
            }
            TopPiece::Word(word_raw) => {
                let atoms = scan_word_atoms(&word_raw);
                let mut syl_chunks = syllabify_word_atoms(&atoms);

                // Cross-word leading downstep (e.g. "/ma˥ ꜜma˥/")
                if matches!(atoms.first(), Some(WordAtom::Downstep(_)))
                    && !syl_chunks.is_empty()
                    && !out.is_empty()
                {
                    if let Some(ParsedIpaToken::Syllable(prev_syl)) = out.last_mut() {
                        prev_syl.tone.downstep_after = Some(true);
                        syl_chunks[0].downstep_after = false;
                    }
                }

                let n_syls = syl_chunks.len();
                for (s_idx, chunk) in syl_chunks.iter_mut().enumerate() {
                    let syl = build_syllable_token(chunk, s_idx == 0, s_idx + 1 == n_syls, opts);
                    out.push(ParsedIpaToken::Syllable(syl));
                }
            }
        }
    }

    if out.is_empty() {
        return Err("Empty IPA input".to_string());
    }

    Ok(out)
}

/// Parses an IPA or X-SAMPA string into structured `ParsedIpaToken` syllables and pauses.
/// Safe under WASM `panic = "abort"`: returns an empty `Vec` on empty/whitespace input.
#[inline]
pub fn parse_ipa_sequence(input: &str, options: Option<&IpaParseOptions>) -> Vec<ParsedIpaToken> {
    try_parse_ipa_sequence(input, options).unwrap_or_default()
}
