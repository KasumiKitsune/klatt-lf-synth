use crate::types::PhoneticsLanguage;
use klatt_english::is_known_english_word;
use klatt_ipa::is_universal_ipa_string;

const PINYIN_INITIALS: &[&str] = &[
    "zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "r",
    "z", "c", "s", "y", "w",
];

const PINYIN_VALID_FINALS: &[&str] = &[
    "a", "o", "e", "i", "u", "v", "er", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng", "ong",
    "ia", "ie", "io", "iao", "iu", "iou", "ian", "in", "iang", "ing", "iong", "ua", "uo", "uai",
    "ui", "uei", "uan", "un", "uen", "uang", "ueng", "ve", "van", "vn",
];

const PINYIN_ZERO_INITIAL_FINALS: &[&str] = &[
    "a", "o", "e", "er", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng",
];

const COMMON_ENGLISH_WORDS: &[&str] = &[
    "the",
    "be",
    "to",
    "of",
    "and",
    "a",
    "in",
    "that",
    "have",
    "it",
    "for",
    "not",
    "on",
    "with",
    "he",
    "as",
    "you",
    "do",
    "at",
    "this",
    "but",
    "his",
    "by",
    "from",
    "they",
    "we",
    "say",
    "her",
    "she",
    "or",
    "an",
    "will",
    "my",
    "one",
    "all",
    "would",
    "there",
    "their",
    "what",
    "so",
    "up",
    "out",
    "if",
    "about",
    "who",
    "get",
    "which",
    "go",
    "me",
    "when",
    "make",
    "can",
    "like",
    "time",
    "no",
    "just",
    "him",
    "know",
    "take",
    "people",
    "into",
    "year",
    "your",
    "good",
    "some",
    "could",
    "them",
    "see",
    "other",
    "than",
    "then",
    "now",
    "look",
    "only",
    "come",
    "its",
    "over",
    "think",
    "also",
    "back",
    "after",
    "use",
    "two",
    "how",
    "our",
    "work",
    "first",
    "well",
    "way",
    "even",
    "new",
    "want",
    "because",
    "any",
    "these",
    "give",
    "day",
    "most",
    "us",
    "hello",
    "hi",
    "world",
    "quick",
    "brown",
    "fox",
    "is",
    "are",
    "was",
    "were",
    "where",
    "why",
    "nice",
    "meet",
    "please",
    "thank",
    "thanks",
    "yes",
    "apple",
    "water",
    "constructor",
    "sheep",
    "ship",
    "light",
    "right",
    "feel",
    "milk",
    "pat",
    "bat",
    "ready",
    "love",
    "done",
    "move",
    "walk",
    "talk",
    "table",
    "orange",
    "mother",
    "father",
    "brother",
    "should",
    "though",
    "through",
    "tough",
    "cough",
    "enough",
    "thought",
    "nation",
    "education",
    "information",
    "doubt",
    "debt",
    "island",
    "listen",
    "often",
    "friend",
    "word",
    "cat",
    "dog",
    "book",
    "house",
    "school",
    "red",
    "car",
    "man",
    "sun",
    "run",
    "fun",
    "gun",
    "fan",
    "pan",
    "ban",
    "pin",
    "bin",
    "sin",
    "men",
    "pen",
    "ten",
    "song",
    "long",
    "ring",
    "sing",
    "king",
    "wing",
    "tie",
    "pie",
    "lie",
    "die",
];

const ARPABET_VOWELS_AND_DIGRAPHS: &[&str] = &[
    "IY", "IH", "EY", "EH", "AE", "AA", "AO", "OW", "UH", "UW", "AH", "AX", "AXR", "ER", "AY",
    "AW", "OY", "TH", "DH", "SH", "ZH", "CH", "JH", "DX",
];

/// Normalize BCP-47 / human language aliases to [`PhoneticsLanguage`], or `None` if unknown.
pub fn normalize_language_code(lang: &str) -> Option<PhoneticsLanguage> {
    let key = lang.trim().to_ascii_lowercase();
    match key.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "zh-hant" | "cmn" | "chinese" | "mandarin" => {
            Some(PhoneticsLanguage::Zh)
        }
        "ja" | "ja-jp" | "jp" | "jpn" | "japanese" => Some(PhoneticsLanguage::Ja),
        "en" | "en-us" | "en-gb" | "eng" | "english" => Some(PhoneticsLanguage::En),
        "ipa" | "xsampa" | "x-sampa" | "phonetic" => Some(PhoneticsLanguage::Ipa),
        _ => None,
    }
}

/// Optional wrapper around [`normalize_language_code`] accepting `Option<&str>`.
#[inline]
pub fn normalize_language_code_opt(lang: Option<&str>) -> Option<PhoneticsLanguage> {
    lang.and_then(normalize_language_code)
}

#[inline]
pub(crate) fn is_kana_char(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}')
}

#[inline]
pub(crate) fn contains_kana(s: &str) -> bool {
    s.chars().any(is_kana_char)
}

/// Full Unicode `Script=Han` check matching `/\p{Script=Han}/u` in `frontends.ts`
/// (including `々` U+3005, `〇` U+3007, CJK Unified Ideographs + Extensions A–H + Compatibility).
#[inline]
pub(crate) fn is_script_han(ch: char) -> bool {
    matches!(
        ch,
        '\u{3005}'
            | '\u{3007}'
            | '\u{3021}'..='\u{3029}'
            | '\u{3038}'..='\u{303B}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FA6D}'
            | '\u{FA70}'..='\u{FAD9}'
            | '\u{20000}'..='\u{2EBEF}'
            | '\u{2F800}'..='\u{2FA1D}'
            | '\u{30000}'..='\u{323AF}'
    )
}

#[inline]
pub(crate) fn contains_script_han(s: &str) -> bool {
    s.chars().any(is_script_han)
}

/// Strictly Japan-exclusive Kokuji and Shinjitai characters:
/// `Kokuji ∪ (JA_Shinjitai \ (Simplified_ZH ∪ Traditional_ZH))`.
/// Deliberately excludes characters shared with Simplified Chinese (e.g. `静/麦/随`)
/// or Traditional Chinese (e.g. `響/類/飲/髪/鎮`).
#[inline]
pub(crate) fn is_strictly_japanese_kanji(ch: char) -> bool {
    matches!(
        ch,
        // Kokuji (Japan-coined)
        '働' | '畑' | '辻' | '込' | '枠' | '峠' | '匂' | '笹' | '榊' | '樫'
            | '鰯' | '鱈' | '畠' | '凪' | '凧' | '躾' | '栃' | '塀' | '噺'
            // Strictly Japan-exclusive Shinjitai (distinct Unicode scalar from both Simp & Trad ZH)
            | '駅' | '桜' | '広' | '転' | '鉄' | '気' | '仏' | '択' | '拠' | '拡'
            | '摂' | '撃' | '発' | '県' | '砕' | '穏' | '継' | '続' | '繊' | '聴'
            | '臓' | '蛍' | '覚' | '覧' | '観' | '訳' | '証' | '譲' | '銭' | '鋳'
            | '錬' | '録' | '関' | '陥' | '険' | '隠' | '駆' | '験' | '齢' | '払'
            | '黒' | '黙' | '雑' | '霊' | '鶏' | '麺' | '読' | '売' | '図' | '円'
            | '価' | '経' | '絵' | '楽' | '薬' | '焼' | '沢' | '渋' | '満' | '両'
            | '営' | '栄' | '労' | '帰' | '様' | '権' | '歳' | '浄' | '済' | '滝'
            | '瀬' | '獣' | '畳' | '稲' | '粋' | '総' | '縁' | '縄' | '軽' | '辺'
            | '遅' | '釈' | '鉱' | '歯' | '竜'
    )
}

#[inline]
pub(crate) fn contains_strictly_japanese_kanji(s: &str) -> bool {
    s.chars().any(is_strictly_japanese_kanji)
}

/// High-frequency Simplified-Chinese-exclusive Hanzi (never used in Japanese Joyo/Shinjitai).
#[inline]
pub(crate) fn is_strictly_simplified_zh_char(ch: char) -> bool {
    matches!(
        ch,
        '这' | '们' | '为' | '说' | '吗' | '个' | '还' | '让' | '给'
            | '样' | '经' | '过' | '现' | '进' | '种' | '问' | '题' | '请'
            | '谢' | '欢' | '觉' | '从' | '对' | '时'
            | '么' | '怎' | '哪' | '谁' | '听' | '读' | '语' | '汉' | '简'
            | '发' | '关' | '开' | '车' | '电' | '网' | '页' | '码'
            | '风' | '飞' | '龙' | '马' | '鸟' | '鱼' | '鸡' | '买' | '卖' | '钱'
            | '铁' | '银' | '钟' | '长' | '门' | '间' | '阳' | '阴' | '陆' | '际'
            | '难' | '虽' | '离' | '边' | '远' | '运' | '连' | '选'
            | '适' | '递' | '逻' | '错' | '录' | '键' | '显' | '频' | '颗'
    )
}

#[inline]
pub(crate) fn contains_strictly_simplified_zh(s: &str) -> bool {
    s.chars().any(is_strictly_simplified_zh_char)
}

#[inline]
pub(crate) fn is_pinyin_diacritic_char(ch: char) -> bool {
    matches!(
        ch.to_lowercase().next().unwrap_or(ch),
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
            | 'ü'
            | 'ń'
            | 'ň'
            | 'ǹ'
            | 'ḿ'
    )
}

#[inline]
pub(crate) fn contains_pinyin_diacritic(s: &str) -> bool {
    s.chars().any(is_pinyin_diacritic_char)
}

#[inline]
pub(crate) fn is_english_broad_ipa_char(ch: char) -> bool {
    matches!(
        ch,
        'θ' | 'ð' | 'ɹ' | 'ɪ' | 'ʊ' | 'æ' | 'ʌ' | 'ɜ' | 'ɚ' | 'ɝ' | 'ˈ' | 'ˌ' | 'ɫ' | 'ʃ' | 'ʒ'
    )
}

#[inline]
pub(crate) fn is_inline_english_ipa_char(ch: char) -> bool {
    is_english_broad_ipa_char(ch) || matches!(ch, 'ː' | 'ɡ' | 'ɾ')
}

pub(crate) fn is_valid_mandarin_pinyin_base(raw_base: &str) -> bool {
    let mut ascii = raw_base
        .to_lowercase()
        .replace("u:", "v")
        .replace('ü', "v");
    if ascii.is_empty() || !ascii.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }

    let check_stem = |stem: &str| -> bool {
        if stem.is_empty() {
            return false;
        }
        let mut initial = "";
        let mut final_part = stem.to_string();
        for &ini in PINYIN_INITIALS {
            if stem.starts_with(ini) && stem.len() > ini.len() {
                initial = ini;
                final_part = stem[ini.len()..].to_string();
                break;
            }
        }

        if initial == "y" {
            if let Some(rest) = final_part.strip_prefix('u') {
                final_part = format!("v{rest}");
            } else if final_part != "i"
                && final_part != "in"
                && final_part != "ing"
                && !final_part.starts_with('i')
            {
                final_part = format!("i{final_part}");
            }
        } else if initial == "w" {
            if final_part != "u" && !final_part.starts_with('u') {
                final_part = format!("u{final_part}");
            }
        } else if matches!(initial, "j" | "q" | "x") {
            if let Some(rest) = final_part.strip_prefix('u') {
                final_part = format!("v{rest}");
            }
        }

        if !PINYIN_VALID_FINALS.contains(&final_part.as_str()) {
            return false;
        }
        if initial.is_empty() && !PINYIN_ZERO_INITIAL_FINALS.contains(&final_part.as_str()) {
            return false;
        }
        true
    };

    if check_stem(&ascii) {
        return true;
    }
    if ascii.len() >= 3 && ascii.ends_with('r') && ascii != "er" {
        ascii.pop();
        return check_stem(&ascii);
    }
    false
}

#[inline]
fn is_delimited_phonetic_text(s: &str) -> bool {
    (s.starts_with('/') && s.ends_with('/') && s.len() >= 2)
        || (s.starts_with('[') && s.ends_with(']') && s.len() >= 2)
}

#[inline]
fn is_xsampa_backslash_base(b: u8) -> bool {
    matches!(
        b,
        b'p' | b'B'
            | b's'
            | b'z'
            | b'j'
            | b'G'
            | b'X'
            | b'?'
            | b'h'
            | b'r'
            | b'K'
            | b'J'
            | b'N'
            | b'R'
            | b'L'
            | b'v'
            | b'M'
            | b'H'
            | b'<'
            | b'>'
            | b'@'
            | b'3'
            | b':'
            | b'O'
            | b'|'
            | b'!'
            | b'='
            | b'x'
    )
}

#[inline]
fn is_xsampa_affricate_cluster(pair: &[u8]) -> bool {
    matches!(
        pair,
        b"ts" | b"dz" | b"tS" | b"dZ" | b"kp" | b"gb" | b"pf" | b"bv"
    )
}

#[inline]
fn is_windows_path_token(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
        return true;
    }
    if b.len() >= 2 && b[0] == b'\\' && b[1] == b'\\' {
        return true;
    }
    false
}

fn has_unambiguous_xsampa_marker(s: &str) -> bool {
    for raw_tok in s.split(|c: char| {
        c.is_whitespace() || matches!(c, '/' | '[' | ']' | '|' | ',' | ';' | '(' | ')')
    }) {
        if raw_tok.is_empty() || is_windows_path_token(raw_tok) {
            continue;
        }
        let bytes = raw_tok.as_bytes();
        let n = bytes.len();
        for i in 0..n {
            if bytes[i] == b'\\' && i > 0 {
                let prev = bytes[i - 1];
                if !is_xsampa_backslash_base(prev) {
                    continue;
                }
                // Count contiguous ASCII letters immediately preceding `\`
                let mut alpha_start = i;
                while alpha_start > 0 && bytes[alpha_start - 1].is_ascii_alphabetic() {
                    alpha_start -= 1;
                }
                let alpha_run = i - alpha_start;
                if alpha_run >= 3 {
                    continue;
                }
                // Reject TitleCase path segment immediately after `\` (e.g. `\Users`)
                if i + 3 < n
                    && bytes[i + 1].is_ascii_uppercase()
                    && bytes[i + 2].is_ascii_lowercase()
                    && bytes[i + 3].is_ascii_lowercase()
                {
                    continue;
                }
                return true;
            }
            if bytes[i] == b'_' && i > 0 && i + 1 < n {
                let prev = bytes[i - 1];
                if prev == b'_'
                    || (!prev.is_ascii_alphabetic()
                        && !matches!(prev, b':' | b'\\' | b'}' | b'`'))
                {
                    continue;
                }
                // Count contiguous ASCII letters immediately preceding `_`
                let mut alpha_start = i;
                while alpha_start > 0 && bytes[alpha_start - 1].is_ascii_alphabetic() {
                    alpha_start -= 1;
                }
                let alpha_run = i - alpha_start;
                // Multi-character words (>= 3 letters) before `_` are snake_case identifiers
                // (e.g. `stage_0`, `layer_12`, `width_w`), not X-SAMPA segments.
                if alpha_run >= 3 {
                    continue;
                }

                let c1 = bytes[i + 1];
                let next_after_c1 = if i + 2 < n { Some(bytes[i + 2]) } else { None };
                let boundary_after_1 = next_after_c1
                    .map_or(true, |b| !b.is_ascii_alphanumeric() && b != b'_');

                if boundary_after_1 {
                    let is_tone_letter =
                        matches!(c1, b'T' | b'H' | b'M' | b'L' | b'B' | b'R' | b'F');
                    let is_seg_diacritic = matches!(
                        c1,
                        b'h' | b'w' | b'j' | b'G' | b'}' | b'=' | b'~' | b'<' | b'0'
                    );
                    if is_tone_letter {
                        return true;
                    }
                    if is_seg_diacritic {
                        if alpha_run <= 1 {
                            return true;
                        }
                        if alpha_run == 2
                            && c1 != b'0'
                            && is_xsampa_affricate_cluster(&bytes[alpha_start..i])
                        {
                            return true;
                        }
                    }
                }
                if matches!(c1, b'1'..=b'5') && i + 2 < n && matches!(bytes[i + 2], b'1'..=b'5') {
                    let end = if i + 3 < n && matches!(bytes[i + 3], b'1'..=b'5') {
                        i + 4
                    } else {
                        i + 3
                    };
                    let boundary_ok =
                        end >= n || (!bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_');
                    if boundary_ok {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub(crate) fn is_universal_ipa_text_candidate(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    if has_unambiguous_xsampa_marker(trimmed) {
        return true;
    }
    let probe: String = if is_delimited_phonetic_text(trimmed) {
        trimmed.to_string()
    } else {
        trimmed
            .chars()
            .filter(|c| !matches!(c, 'q' | 'y' | 'Q' | 'Y'))
            .collect()
    };
    !probe.trim().is_empty() && is_universal_ipa_string(&probe)
}

pub(crate) fn is_inline_phonetic_span_candidate(span: &str) -> bool {
    if span.starts_with('/') && span.ends_with('/') && span.len() >= 2 {
        let inner = span[1..span.len() - 1].trim();
        if inner.is_empty() {
            return false;
        }
        if inner.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && inner.bytes().any(|b| b.is_ascii_digit())
        {
            return false;
        }
        return is_universal_ipa_string(span)
            || has_unambiguous_xsampa_marker(inner)
            || inner.chars().any(is_inline_english_ipa_char);
    }
    if span.starts_with('[') && span.ends_with(']') && span.len() >= 2 {
        let inner = span[1..span.len() - 1].trim();
        if inner.is_empty() {
            return false;
        }
        if inner
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '+' | '-' | '=' | ':' | '.' | ','))
        {
            return false;
        }
        if inner
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        {
            return false;
        }
        return is_universal_ipa_string(span)
            || has_unambiguous_xsampa_marker(inner)
            || inner.chars().any(is_inline_english_ipa_char);
    }
    false
}

fn contains_arpabet_token(text: &str) -> bool {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut arpabet_count = 0usize;
    let mut i = 0;
    while i < n {
        if !is_word(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && is_word(bytes[i]) {
            i += 1;
        }
        let word = &text[start..i];
        let has_stress_digit =
            word.len() >= 3 && matches!(word.as_bytes()[word.len() - 1], b'0' | b'1' | b'2');
        let base = if has_stress_digit {
            &word[..word.len() - 1]
        } else {
            word
        };
        if ARPABET_VOWELS_AND_DIGRAPHS.contains(&base) {
            if has_stress_digit {
                return true;
            }
            arpabet_count += 1;
            if arpabet_count >= 2 {
                return true;
            }
        }
    }
    false
}

fn extract_latin_pinyin_or_word_tokens(trimmed: &str) -> Vec<&str> {
    let bytes = trimmed.as_bytes();
    let n = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !bytes[i].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        if i < n && bytes[i] == b':' {
            i += 1;
        }
        if i < n && matches!(bytes[i], b'0'..=b'5') {
            i += 1;
        }
        out.push(&trimmed[start..i]);
    }
    out
}

pub(crate) fn is_all_explicit_mandarin_pinyin_chunk(chunk: &str) -> bool {
    let words: Vec<&str> = chunk.split_whitespace().filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return false;
    }
    let is_keep_edge = |c: char| {
        c.is_ascii_alphanumeric() || c == ':' || c == 'ü' || c == 'Ü' || is_pinyin_diacritic_char(c)
    };
    for raw_w in words {
        let cleaned = raw_w.trim_matches(|c: char| !is_keep_edge(c));
        if cleaned.is_empty() {
            return false;
        }
        if cleaned.len() >= 2 && cleaned.bytes().all(|b| b.is_ascii_uppercase()) {
            return false;
        }
        if contains_pinyin_diacritic(cleaned) {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        if bytes.len() < 2 {
            return false;
        }
        let last = bytes[bytes.len() - 1];
        if !matches!(last, b'0'..=b'5') {
            return false;
        }
        let base = &lower[..lower.len() - 1];
        if base.is_empty() || !base.bytes().all(|b| b.is_ascii_lowercase() || b == b':') {
            return false;
        }
        if !is_valid_mandarin_pinyin_base(base) {
            return false;
        }
    }
    true
}

/// Automatically detect the primary phonetics frontend (`Zh`, `Ja`, `En`, or `Ipa`)
/// faithfully mirroring `detectLanguage` in `frontends.ts`.
pub fn detect_language(input: &str, hint: Option<&str>) -> PhoneticsLanguage {
    if let Some(h) = hint.and_then(normalize_language_code) {
        return h;
    }

    if contains_kana(input) {
        return PhoneticsLanguage::Ja;
    }
    if contains_script_han(input) {
        if contains_strictly_japanese_kanji(input) && !contains_strictly_simplified_zh(input) {
            return PhoneticsLanguage::Ja;
        }
        return PhoneticsLanguage::Zh;
    }

    let trimmed = input.trim();
    if is_universal_ipa_text_candidate(trimmed) {
        return PhoneticsLanguage::Ipa;
    }

    if input.chars().any(is_english_broad_ipa_char)
        || (trimmed.starts_with('/')
            && trimmed.ends_with('/')
            && trimmed.len() >= 3
            && !trimmed.contains('\n')
            && (trimmed[1..trimmed.len() - 1].contains('/')
                || !trimmed.bytes().any(|b| matches!(b, b'1'..=b'5'))))
    {
        return PhoneticsLanguage::En;
    }

    if contains_arpabet_token(input) {
        return PhoneticsLanguage::En;
    }

    if contains_pinyin_diacritic(trimmed) {
        return PhoneticsLanguage::Zh;
    }

    let latin_words = extract_latin_pinyin_or_word_tokens(trimmed);
    if !latin_words.is_empty() {
        let mut tone_marked_pinyin_count = 0usize;
        let mut non_pinyin_count = 0usize;
        let mut non_pinyin_non_tag_count = 0usize;
        let mut short_tag_count = 0usize;
        let mut english_lexicon_count = 0usize;

        for tok in &latin_words {
            let lower = tok.to_ascii_lowercase();
            let bytes = lower.as_bytes();
            if bytes.len() >= 2
                && matches!(bytes[bytes.len() - 1], b'0'..=b'5')
                && bytes[..bytes.len() - 1]
                    .iter()
                    .all(|&b| b.is_ascii_lowercase() || b == b':')
            {
                let base = &lower[..lower.len() - 1];
                if is_valid_mandarin_pinyin_base(base) {
                    tone_marked_pinyin_count += 1;
                } else {
                    non_pinyin_count += 1;
                    non_pinyin_non_tag_count += 1;
                }
                continue;
            }
            let is_english_word =
                COMMON_ENGLISH_WORDS.contains(&lower.as_str()) || is_known_english_word(&lower);
            if is_english_word {
                english_lexicon_count += 1;
            }
            let is_all_caps = tok.len() >= 2 && tok.bytes().all(|b| b.is_ascii_uppercase());
            let is_common_2letter_en = COMMON_ENGLISH_WORDS.contains(&lower.as_str())
                || matches!(
                    lower.as_str(),
                    "ok" | "am" | "pm" | "id" | "ad" | "tv" | "oh" | "ah" | "uh" | "ox" | "ax" | "ex"
                );
            let is_short_zh_tag = is_all_caps && tok.len() == 2 && !is_common_2letter_en;
            if !is_valid_mandarin_pinyin_base(&lower) {
                non_pinyin_count += 1;
                if is_short_zh_tag {
                    short_tag_count += 1;
                } else {
                    non_pinyin_non_tag_count += 1;
                }
            } else if is_all_caps && is_english_word {
                // ALL-CAPS untoned English words that happen to overlap a Pinyin base
                // (e.g. `MAN`, `RUN`, `SUN`, `HE`, `ME`, `NO`) should route to En.
                non_pinyin_count += 1;
                non_pinyin_non_tag_count += 1;
            }
        }

        if tone_marked_pinyin_count > 0
            && (non_pinyin_count == 0
                || (non_pinyin_non_tag_count == 0 && short_tag_count == 1))
        {
            return PhoneticsLanguage::Zh;
        }
        if non_pinyin_count > 0 || english_lexicon_count > 0 {
            return PhoneticsLanguage::En;
        }
    }

    PhoneticsLanguage::Zh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_four_languages_and_edge_cases() {
        assert_eq!(detect_language("你好世界", None), PhoneticsLanguage::Zh);
        assert_eq!(detect_language("ni3 hao3 shi4 jie4", None), PhoneticsLanguage::Zh);
        assert_eq!(detect_language("nǐ hǎo", None), PhoneticsLanguage::Zh);
        assert_eq!(detect_language("さくらが咲く", None), PhoneticsLanguage::Ja);
        assert_eq!(detect_language("こんにちは", None), PhoneticsLanguage::Ja);
        assert_eq!(detect_language("he is in a red car", None), PhoneticsLanguage::En);
        assert_eq!(detect_language("The quick brown fox", None), PhoneticsLanguage::En);
        assert_eq!(detect_language("SH IY1 P", None), PhoneticsLanguage::En);
        assert_eq!(detect_language("/ˈʃiːp / ˈʃɪp/", None), PhoneticsLanguage::En);
        assert_eq!(detect_language("/kʷɔːŋ˧˥ tʊŋ˥/", None), PhoneticsLanguage::Ipa);
        assert_eq!(detect_language("[sakɯɾa]", None), PhoneticsLanguage::Ipa);
        assert_eq!(detect_language("zɑ̃˨˨ hɛ˥˥ ɦo˨˩", None), PhoneticsLanguage::Ipa);
        assert_eq!(detect_language("p_h a_55", None), PhoneticsLanguage::Ipa);
        assert_eq!(
            detect_language("hello", Some("zh-CN")),
            PhoneticsLanguage::Zh
        );
    }

    #[test]
    fn test_hardened_phonetic_heuristics_and_pinyin_precedence() {
        // Windows paths, snake_case identifiers, Unix paths, dates, version tags, and bracketed English words -> En
        for en_input in [
            r"C:\Users\name",
            r"Please check C:\Users\name, stage_0, layer_12, and /api/v1/users/",
            "Please check stage_0 and layer_12",
            "stage_0",
            "layer_12",
            "width_w",
            "/api/v1/users/",
            "/2026/05/01/",
            "[v1.2]",
            "[query]",
            "SH IY1 P",
            "/ˈʃiːp / ˈʃɪp/",
            // ALL-CAPS English + tone-marked pinyin must route to En
            "HELLO WORLD ni3 hao3",
            "PLEASE CHECK ni3 hao3",
            "STOP NOW ma3",
            "THE CAT ni3 hao3",
            "MAN ni3 hao3",
            "US ni3 hao3",
            "API ni3 hao3",
            "SH IY1 P nǐ hǎo",
            "SH DH ni3",
        ] {
            assert_eq!(
                detect_language(en_input, None),
                PhoneticsLanguage::En,
                "expected En for {en_input:?}"
            );
        }

        // Acronym-prefixed Pinyin -> Zh (Pinyin diacritics & tone digits ahead of bare ARPAbet)
        for zh_input in ["ZH ni3 hao3", "SH nǐ hǎo", "SH ni3 hao3", "ZH nǐ hǎo"] {
            assert_eq!(
                detect_language(zh_input, None),
                PhoneticsLanguage::Zh,
                "expected Zh for {zh_input:?}"
            );
        }

        // Valid X-SAMPA and universal IPA must remain Ipa
        for ipa_input in [
            "p_h a_55",
            "p_h a_55 t_h a_35",
            "k_wO:N_M_T",
            "t_s_h",
            "[sakɯɾa]",
            "/ly/",
            "[maʔ5]",
            "/kʷɔːŋ˧˥/",
        ] {
            assert_eq!(
                detect_language(ipa_input, None),
                PhoneticsLanguage::Ipa,
                "expected Ipa for {ipa_input:?}"
            );
        }

        // X-SAMPA marker guard unit checks
        assert!(!has_unambiguous_xsampa_marker(r"C:\Users\name"));
        assert!(!has_unambiguous_xsampa_marker(r"\\server\share"));
        assert!(!has_unambiguous_xsampa_marker("stage_0"));
        assert!(!has_unambiguous_xsampa_marker("layer_12"));
        assert!(!has_unambiguous_xsampa_marker("width_w"));
        assert!(has_unambiguous_xsampa_marker("p_h a_55"));
        assert!(has_unambiguous_xsampa_marker("k_wO:N_M_T"));
        assert!(has_unambiguous_xsampa_marker(r"s\i"));
        assert!(has_unambiguous_xsampa_marker(r"ts\in"));

        // Inline phonetic span candidate guard unit checks
        assert!(!is_inline_phonetic_span_candidate("/etc/"));
        assert!(!is_inline_phonetic_span_candidate("/usr/"));
        assert!(!is_inline_phonetic_span_candidate("/v1/"));
        assert!(!is_inline_phonetic_span_candidate("[query]"));
        assert!(!is_inline_phonetic_span_candidate("[v2]"));
        assert!(!is_inline_phonetic_span_candidate("[v1.2]"));
        assert!(is_inline_phonetic_span_candidate("/ly/"));
        assert!(is_inline_phonetic_span_candidate("/qa/"));
        assert!(is_inline_phonetic_span_candidate("/qamar/"));
        assert!(is_inline_phonetic_span_candidate("/ma55pa35/"));
        assert!(is_inline_phonetic_span_candidate("/kʷɔːŋ˧˥/"));
        assert!(is_inline_phonetic_span_candidate("/ˈʃiːp/"));
        assert!(is_inline_phonetic_span_candidate("/p_h a_55/"));
        assert!(is_inline_phonetic_span_candidate("[sakɯɾa]"));
        assert!(is_inline_phonetic_span_candidate("[maʔ5]"));

        // ARPAbet guard unit checks: single bare digraphs do not trigger; multi-token or stress digits do
        assert!(!contains_arpabet_token("ZH"));
        assert!(!contains_arpabet_token("SH"));
        assert!(!contains_arpabet_token("ZH ni3 hao3"));
        assert!(!contains_arpabet_token("SH nǐ hǎo"));
        assert!(contains_arpabet_token("SH IY1 P"));
        assert!(contains_arpabet_token("IY1"));
        assert!(contains_arpabet_token("DH AH"));
    }
}
