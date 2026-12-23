use crate::detect::{
    contains_hangul, contains_kana, contains_script_han, contains_strictly_japanese_kanji,
    contains_strictly_simplified_zh, detect_language, is_all_explicit_mandarin_pinyin_chunk,
    is_hangul_char, is_inline_phonetic_span_candidate, is_kana_char, is_script_han,
    is_strictly_japanese_kanji, is_strictly_simplified_zh_char, is_universal_ipa_text_candidate,
    normalize_language_code,
};
use crate::types::{
    CodeSwitchSpan, CompileMultilingualMeta, CompileMultilingualResult,
    MultilingualCompileOverrides, MultilingualToken, PhoneticsLanguage,
};
use klatt_english::try_compile_english_utterance;
use klatt_ipa::{try_compile_ipa_utterance, IpaInputFormat};
use klatt_japanese::{try_compile_japanese_utterance, try_parse_japanese_sequence};
use klatt_korean::try_compile_korean_utterance;
use klatt_mandarin::try_compile_mandarin_utterance;
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, SpanProsodyContext, StopClosureInterval, SynthesisKnot,
    SynthesisPlan, TargetGuide, TargetGuideSegment, VoiceGender,
};
use std::collections::HashSet;

#[inline]
pub(crate) fn clamp_num(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if !v.is_finite() {
        return fallback;
    }
    v.clamp(lo, hi)
}

/// Normalize fullwidth Latin letters (`Ａ-Ｚ`, `ａ-ｚ`), fullwidth digits (`０-９`),
/// and fullwidth minus (`－`) to their standard ASCII equivalents.
fn normalize_fullwidth_for_code_switch(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            '０'..='９' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            'Ａ'..='Ｚ' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            'ａ'..='ｚ' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            '－' => '-',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Match ASCII and Unicode Latin letters with diacritics (Latin-1 Supplement letters,
/// Latin Extended-A/B, Latin Extended Additional) without matching CJK or IPA Extensions.
#[inline]
fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(
            c,
            '\u{00C0}'..='\u{00D6}'
                | '\u{00D8}'..='\u{00F6}'
                | '\u{00F8}'..='\u{00FF}'
                | '\u{0100}'..='\u{024F}'
                | '\u{1E00}'..='\u{1EFF}'
        )
}

#[inline]
fn is_combining_diacritic(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}')
}

#[inline]
fn is_currency_symbol(c: char) -> bool {
    matches!(c, '$' | '€' | '£' | '¥' | '￥')
}

#[inline]
fn is_minus_char(c: char) -> bool {
    matches!(c, '-' | '−')
}

#[inline]
fn is_unsigned_number(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && s.bytes().any(|b| b.is_ascii_digit())
}

fn parse_currency_token(tok: &str) -> Option<char> {
    let rest = tok
        .strip_prefix('-')
        .or_else(|| tok.strip_prefix('−'))
        .unwrap_or(tok);
    let mut chars = rest.chars();
    let sym = chars.next()?;
    if is_currency_symbol(sym) && is_unsigned_number(chars.as_str()) {
        Some(sym)
    } else {
        None
    }
}

fn is_signed_or_unsigned_number(tok: &str) -> bool {
    let rest = tok
        .strip_prefix('-')
        .or_else(|| tok.strip_prefix('−'))
        .unwrap_or(tok);
    is_unsigned_number(rest)
}

fn contains_western_currency_amount(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len().saturating_sub(1) {
        if matches!(chars[i], '$' | '€' | '£') && chars[i + 1].is_ascii_digit() {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
struct SavedInlineSpan {
    lang: PhoneticsLanguage,
    text: String,
}

/// Pure-Rust scanner matching `INLINE_PHONETIC_SPAN_RE` in `frontends.ts`:
/// `/(?<![A-Za-z0-9])\/(?![\s/])(?:[^/\r\n]*[^\s/]|[^\s/\r\n])\/(?![A-Za-z0-9])|\[(?![\s\]])(?:[^\]\r\n]*[^\s\]]|[^\s\]\r\n])\]/gu`
fn strip_or_protect_inline_phonetic_spans(s: &str) -> (String, String, Vec<SavedInlineSpan>) {
    let mut stripped = String::with_capacity(s.len());
    let mut protected = String::with_capacity(s.len() + 32);
    let mut saved = Vec::new();

    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let n = chars.len();
    let byte_end = |idx: usize| -> usize {
        if idx < n {
            chars[idx].0
        } else {
            s.len()
        }
    };

    let mut i = 0;
    while i < n {
        let ch = chars[i].1;
        if ch == '/' {
            let prev_alnum = i > 0 && chars[i - 1].1.is_ascii_alphanumeric();
            if !prev_alnum && i + 2 <= n {
                let first_inner = chars[i + 1].1;
                if !first_inner.is_whitespace()
                    && first_inner != '/'
                    && first_inner != '\r'
                    && first_inner != '\n'
                {
                    let mut close_idx = None;
                    let mut j = i + 1;
                    while j < n {
                        let cj = chars[j].1;
                        if cj == '\r' || cj == '\n' {
                            break;
                        }
                        if cj == '/' {
                            let prev_inner = chars[j - 1].1;
                            let next_alnum = j + 1 < n && chars[j + 1].1.is_ascii_alphanumeric();
                            if !prev_inner.is_whitespace() && prev_inner != '/' && !next_alnum {
                                close_idx = Some(j);
                            }
                            break;
                        }
                        j += 1;
                    }
                    if let Some(end_j) = close_idx {
                        let span_str = &s[chars[i].0..byte_end(end_j + 1)];
                        if is_inline_phonetic_span_candidate(span_str) {
                            let span_lang = if is_universal_ipa_text_candidate(span_str) {
                                PhoneticsLanguage::Ipa
                            } else {
                                PhoneticsLanguage::En
                            };
                            let idx = saved.len();
                            saved.push(SavedInlineSpan {
                                lang: span_lang,
                                text: span_str.to_string(),
                            });
                            stripped.push(' ');
                            protected.push_str(&format!(" \u{E000}PHON{idx}\u{E001} "));
                            i = end_j + 1;
                            continue;
                        }
                    }
                }
            }
        } else if ch == '[' && i + 2 <= n {
            let first_inner = chars[i + 1].1;
            if !first_inner.is_whitespace()
                && first_inner != ']'
                && first_inner != '\r'
                && first_inner != '\n'
            {
                let mut close_idx = None;
                let mut j = i + 1;
                while j < n {
                    let cj = chars[j].1;
                    if cj == '\r' || cj == '\n' {
                        break;
                    }
                    if cj == ']' {
                        let prev_inner = chars[j - 1].1;
                        if !prev_inner.is_whitespace() && prev_inner != ']' {
                            close_idx = Some(j);
                        }
                        break;
                    }
                    j += 1;
                }
                if let Some(end_j) = close_idx {
                    let span_str = &s[chars[i].0..byte_end(end_j + 1)];
                    if is_inline_phonetic_span_candidate(span_str) {
                        let span_lang = if is_universal_ipa_text_candidate(span_str) {
                            PhoneticsLanguage::Ipa
                        } else {
                            PhoneticsLanguage::En
                        };
                        let idx = saved.len();
                        saved.push(SavedInlineSpan {
                            lang: span_lang,
                            text: span_str.to_string(),
                        });
                        stripped.push(' ');
                        protected.push_str(&format!(" \u{E000}PHON{idx}\u{E001} "));
                        i = end_j + 1;
                        continue;
                    }
                }
            }
        }

        stripped.push(ch);
        protected.push(ch);
        i += 1;
    }

    (stripped, protected, saved)
}

#[inline]
fn is_clause_delim_char(ch: char) -> bool {
    matches!(
        ch,
        ',' | '，' | '、' | ';' | '；' | '|' | '。' | '?' | '!' | '？' | '！' | '\n'
    )
}

/// Split text into `(body, punct)` clauses matching `split(/([,，、;；|。?!？！\n]+|\.(?=\s|$))/)`.
fn split_into_clauses(protected_text: &str) -> Vec<(String, String)> {
    let chars: Vec<(usize, char)> = protected_text.char_indices().collect();
    let n = chars.len();
    let byte_end = |idx: usize| -> usize {
        if idx < n {
            chars[idx].0
        } else {
            protected_text.len()
        }
    };

    let mut clauses: Vec<(String, String)> = Vec::new();
    let mut seg_start = 0usize;
    let mut i = 0usize;

    while i < n {
        let ch = chars[i].1;
        if is_clause_delim_char(ch) {
            let body_slice = protected_text[byte_end(seg_start)..byte_end(i)].trim();
            if !body_slice.is_empty() {
                clauses.push((body_slice.to_string(), String::new()));
            }
            let d_start = i;
            while i < n && is_clause_delim_char(chars[i].1) {
                i += 1;
            }
            let punct_slice = protected_text[byte_end(d_start)..byte_end(i)].trim();
            if let Some(last) = clauses.last_mut() {
                last.1.push_str(punct_slice);
            }
            seg_start = i;
            continue;
        }
        if ch == '.'
            && (i + 1 == n
                || chars[i + 1].1.is_whitespace()
                || is_script_han(chars[i + 1].1)
                || is_kana_char(chars[i + 1].1))
        {
            let body_slice = protected_text[byte_end(seg_start)..byte_end(i)].trim();
            if !body_slice.is_empty() {
                clauses.push((body_slice.to_string(), String::new()));
            }
            if let Some(last) = clauses.last_mut() {
                last.1.push('.');
            }
            i += 1;
            seg_start = i;
            continue;
        }
        i += 1;
    }

    let tail = protected_text[byte_end(seg_start)..].trim();
    if !tail.is_empty() {
        clauses.push((tail.to_string(), String::new()));
    }

    clauses
}

/// Extract Latin word chunks (including Unicode Latin letters with diacritics).
fn extract_latin_chunks(text: &str) -> Vec<&str> {
    let is_word_tail = |c: char| {
        is_latin_letter(c)
            || is_combining_diacritic(c)
            || c.is_ascii_digit()
            || matches!(c, '\'' | '+' | '#' | '.' | '-' | ':')
    };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let byte_end = |idx: usize| -> usize {
        if idx < n {
            chars[idx].0
        } else {
            text.len()
        }
    };

    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !is_latin_letter(chars[i].1) {
            i += 1;
            continue;
        }
        let chunk_start = i;
        i += 1;
        while i < n && is_word_tail(chars[i].1) {
            i += 1;
        }
        loop {
            let ws_start = i;
            while i < n && chars[i].1.is_whitespace() {
                i += 1;
            }
            if i > ws_start && i < n && is_latin_letter(chars[i].1) {
                i += 1;
                while i < n && is_word_tail(chars[i].1) {
                    i += 1;
                }
            } else {
                i = ws_start;
                break;
            }
        }
        out.push(&text[byte_end(chunk_start)..byte_end(i)]);
    }
    out
}

/// High-confidence Mandarin Chinese contextual cues used to distinguish genuine ZH+JA
/// code-switching (e.g. `"今天去東京タワー"`, `"你好さくら"`) from pure Japanese sentences
/// that contain pure-Kanji clauses (e.g. `"東京、大阪へ行きます"`).
const HIGH_CONFIDENCE_ZH_PREFIXES: &[&str] = &[
    "今天去",
    "明天去",
    "昨天去",
    "今天用",
    "今天在",
    "今天是",
    "我们去",
    "我想去",
    "我要去",
    "我去",
    "我们",
    "你们",
    "他们",
    "你好",
    "谢谢",
    "喜欢",
    "就是",
    "不是",
    "这是",
    "那是",
    "可以",
    "但是",
    "因为",
    "所以",
    "如果",
    "然后",
    "而且",
    "或者",
    "什么",
    "怎么",
    "为什么",
    "一下",
    "一个",
    "一起",
    "一些",
    "已经",
    "正在",
    "不要",
    "不能",
    "没有",
    "觉得",
    "知道",
    "看到",
    "听到",
    "想要",
    "还有",
    "以及",
    "今天",
];

fn has_high_confidence_zh_context(s: &str) -> bool {
    if contains_strictly_simplified_zh(s) {
        return true;
    }
    HIGH_CONFIDENCE_ZH_PREFIXES.iter().any(|p| s.contains(p))
}

fn starts_with_high_confidence_zh_prefix(tok: &str) -> Option<usize> {
    // Longest prefix match first (slice is ordered with 3-char prefixes before 2-char prefixes).
    for &p in HIGH_CONFIDENCE_ZH_PREFIXES {
        if let Some(rest) = tok.strip_prefix(p) {
            if !rest.is_empty() && (contains_kana(rest) || contains_strictly_japanese_kanji(rest)) {
                return Some(p.len());
            }
        }
    }
    // Check leading Simplified-Chinese-exclusive Hanzi run before a Japanese suffix.
    if tok
        .chars()
        .next()
        .is_some_and(is_strictly_simplified_zh_char)
    {
        let char_indices: Vec<(usize, char)> = tok.char_indices().collect();
        for k in 1..char_indices.len() {
            let byte_pos = char_indices[k].0;
            let suffix = &tok[byte_pos..];
            if is_kana_char(char_indices[k].1)
                || is_strictly_japanese_kanji(char_indices[k].1)
                || try_parse_japanese_sequence(suffix).is_ok()
            {
                return Some(byte_pos);
            }
        }
    }
    None
}

fn is_cjk_number_unit_token(tok: &str) -> bool {
    let Some(first) = tok.chars().next() else {
        return false;
    };
    matches!(
        first,
        '年' | '月'
            | '日'
            | '号'
            | '点'
            | '分'
            | '秒'
            | '元'
            | '块'
            | '万'
            | '亿'
            | '个'
            | '倍'
            | '度'
            | '米'
            | '岁'
            | '次'
            | '天'
            | '人'
            | '本'
            | '時'
            | '円'
    )
}

pub fn should_segment_as_mixed_string(raw_text: &str) -> bool {
    let s = raw_text.trim();
    if s.is_empty() {
        return false;
    }

    let (text_without_spans, _protected, inline_spans) = strip_or_protect_inline_phonetic_spans(s);
    let text_without_spans = normalize_fullwidth_for_code_switch(&text_without_spans);
    let outside_has_content = text_without_spans
        .chars()
        .any(|c| is_script_han(c) || is_kana_char(c) || is_latin_letter(c));

    if !inline_spans.is_empty() && outside_has_content {
        return true;
    }
    if (s.starts_with('/') || s.starts_with('['))
        && (s.ends_with('/') || s.ends_with(']'))
        && !outside_has_content
    {
        return false;
    }

    let has_hangul = contains_hangul(&text_without_spans);
    let has_kana = contains_kana(&text_without_spans);
    let has_han = contains_script_han(&text_without_spans);
    let has_latin = text_without_spans.chars().any(is_latin_letter);

    if has_hangul && (has_han || has_kana || has_latin) {
        return true;
    }

    if has_kana && has_latin {
        return true;
    }

    if (has_han || has_kana) && contains_western_currency_amount(&text_without_spans) {
        return true;
    }

    if has_han && has_kana {
        // Utterance-level Japanese dominance: if the text has Kana and NO high-confidence
        // Mandarin Chinese markers, keep pure-Kanji clauses (e.g. "東京、大阪へ行きます")
        // in Japanese rather than splitting them to Mandarin.
        if has_high_confidence_zh_context(&text_without_spans) {
            return true;
        }
        return false;
    }

    if has_han && !has_kana && has_latin {
        for lc in extract_latin_chunks(&text_without_spans) {
            if !is_all_explicit_mandarin_pinyin_chunk(lc) {
                return true;
            }
        }
    }

    false
}

#[inline]
fn get_mixed_punct_pause_sec(punct: &str) -> f64 {
    if punct
        .chars()
        .any(|c| matches!(c, '.' | '。' | '!' | '！' | '?' | '？' | '\n'))
    {
        0.340
    } else if punct.chars().any(|c| matches!(c, ';' | '；')) {
        0.275
    } else if punct.chars().any(|c| matches!(c, '，' | '、')) {
        0.250
    } else {
        0.230
    }
}

/// Token scanner matching `tokenRegex` in `frontends.ts`:
/// `/\uE000PHON\d+\uE001|(?:[\u3040-\u309F\u30A0-\u30FFー]+|\p{Script=Han}+(?=[\u3040-\u309F\u30A0-\u30FFー]))+(?:\p{Script=Han}+)?|\d+(?:\.\d+)?\s*[%％]|\p{Script=Han}+|[A-Za-z][A-Za-z0-9'+#.-]*(?:\s+[A-Za-z][A-Za-z0-9'+#.-]*)*|\d+(?:\.\d+)?/gu`
fn scan_clause_tokens(body: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = body.char_indices().collect();
    let n = chars.len();
    let byte_end = |idx: usize| -> usize {
        if idx < n {
            chars[idx].0
        } else {
            body.len()
        }
    };

    let is_word_tail = |c: char| {
        is_latin_letter(c)
            || is_combining_diacritic(c)
            || c.is_ascii_digit()
            || matches!(c, '\'' | '+' | '#' | '.' | '-')
    };

    let mut out = Vec::new();
    let mut i = 0usize;

    while i < n {
        let ch = chars[i].1;

        // 1. `\uE000PHON\d+\uE001`
        if ch == '\u{E000}' {
            let rest = &body[chars[i].0..];
            if let Some(after_prefix) = rest.strip_prefix("\u{E000}PHON") {
                let d_len = after_prefix
                    .bytes()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                if d_len > 0 && after_prefix[d_len..].starts_with('\u{E001}') {
                    let tok_bytes = "\u{E000}PHON".len() + d_len + '\u{E001}'.len_utf8();
                    let end_byte = chars[i].0 + tok_bytes;
                    out.push(&body[chars[i].0..end_byte]);
                    while i < n && chars[i].0 < end_byte {
                        i += 1;
                    }
                    continue;
                }
            }
        }

        // 1b. Contiguous Hangul run
        if is_hangul_char(ch) {
            let start = i;
            let mut k_end = i + 1;
            while k_end < n && is_hangul_char(chars[k_end].1) {
                k_end += 1;
            }
            let tok = body[byte_end(start)..byte_end(k_end)].trim();
            if !tok.is_empty() {
                out.push(tok);
            }
            i = k_end;
            continue;
        }

        // 2. `(?:Kana+ | Han+(?=Kana))+(?:Han+)?`
        if is_kana_char(ch) || is_script_han(ch) {
            let start = i;
            let mut j = i;
            let mut matched_ja_compound = false;

            loop {
                if j < n && is_kana_char(chars[j].1) {
                    while j < n && is_kana_char(chars[j].1) {
                        j += 1;
                    }
                    matched_ja_compound = true;
                } else if j < n && is_script_han(chars[j].1) {
                    let h_start = j;
                    while j < n && is_script_han(chars[j].1) {
                        j += 1;
                    }
                    if j < n && is_kana_char(chars[j].1) {
                        matched_ja_compound = true;
                    } else {
                        j = h_start;
                        break;
                    }
                } else {
                    break;
                }
            }

            if matched_ja_compound {
                while j < n && is_script_han(chars[j].1) {
                    j += 1;
                }
                let tok = body[byte_end(start)..byte_end(j)].trim();
                if !tok.is_empty() {
                    out.push(tok);
                }
                i = j;
                continue;
            }

            // 4. `\p{Script=Han}+`
            if is_script_han(ch) {
                let mut h_end = i + 1;
                while h_end < n && is_script_han(chars[h_end].1) {
                    h_end += 1;
                }
                let tok = body[byte_end(start)..byte_end(h_end)].trim();
                if !tok.is_empty() {
                    out.push(tok);
                }
                i = h_end;
                continue;
            }
        }

        // 3 & 6. Optional leading minus (`-`, `−`) and/or currency prefix (`$`, `€`, `£`, `¥`, `￥`)
        // attached to `\d+(?:\.\d+)?` (with optional `\s*[%％]` when no currency prefix is present).
        let can_start_signed = i == 0 || !chars[i - 1].1.is_ascii_alphanumeric();
        let mut num_digit_start = None;
        let mut has_currency_prefix = false;
        if ch.is_ascii_digit() {
            num_digit_start = Some(i);
        } else if is_currency_symbol(ch) && i + 1 < n && chars[i + 1].1.is_ascii_digit() {
            num_digit_start = Some(i + 1);
            has_currency_prefix = true;
        } else if can_start_signed && is_minus_char(ch) {
            if i + 1 < n && chars[i + 1].1.is_ascii_digit() {
                num_digit_start = Some(i + 1);
            } else if i + 2 < n
                && is_currency_symbol(chars[i + 1].1)
                && chars[i + 2].1.is_ascii_digit()
            {
                num_digit_start = Some(i + 2);
                has_currency_prefix = true;
            }
        }

        if let Some(d_start) = num_digit_start {
            let start = i;
            let mut j = d_start + 1;
            while j < n && chars[j].1.is_ascii_digit() {
                j += 1;
            }
            if j + 1 < n && chars[j].1 == '.' && chars[j + 1].1.is_ascii_digit() {
                j += 2;
                while j < n && chars[j].1.is_ascii_digit() {
                    j += 1;
                }
            }
            let num_end = j;
            if !has_currency_prefix {
                let mut k = j;
                while k < n && chars[k].1.is_whitespace() {
                    k += 1;
                }
                if k < n && matches!(chars[k].1, '%' | '％') {
                    k += 1;
                    out.push(body[byte_end(start)..byte_end(k)].trim());
                    i = k;
                    continue;
                }
            }
            out.push(body[byte_end(start)..byte_end(num_end)].trim());
            i = num_end;
            continue;
        }

        // 5. Latin word runs (including Unicode Latin letters with diacritics)
        if is_latin_letter(ch) {
            let start = i;
            let mut j = i + 1;
            while j < n && is_word_tail(chars[j].1) {
                j += 1;
            }
            loop {
                let ws_start = j;
                while j < n && chars[j].1.is_whitespace() {
                    j += 1;
                }
                if j > ws_start && j < n && is_latin_letter(chars[j].1) {
                    j += 1;
                    while j < n && is_word_tail(chars[j].1) {
                        j += 1;
                    }
                } else {
                    j = ws_start;
                    break;
                }
            }
            let tok = body[byte_end(start)..byte_end(j)].trim();
            if !tok.is_empty() {
                out.push(tok);
            }
            i = j;
            continue;
        }

        i += 1;
    }

    out
}

/// When an unspaced `Han+Kana` compound appears after Chinese context (e.g. `"和さくら"` in
/// `"今天用 Klatt 模型合成 hello world 和さくら"`) or begins with a high-confidence Mandarin prefix
/// (e.g. `"今天去東京タワー"`), peel off the leading Mandarin Hanzi prefix before the Japanese run.
fn peel_leading_zh_prefix_if_needed(tok: &str, has_prior_zh: bool) -> Option<(String, String)> {
    let first_ch = tok.chars().next()?;
    if !is_script_han(first_ch) {
        return None;
    }
    if let Some(byte_pos) = starts_with_high_confidence_zh_prefix(tok) {
        return Some((tok[..byte_pos].to_string(), tok[byte_pos..].to_string()));
    }
    if !has_prior_zh {
        return None;
    }
    if try_parse_japanese_sequence(tok).is_ok() {
        return None;
    }
    let char_indices: Vec<(usize, char)> = tok.char_indices().collect();
    for k in 1..char_indices.len() {
        let byte_pos = char_indices[k].0;
        let suffix = &tok[byte_pos..];
        if is_kana_char(char_indices[k].1) || try_parse_japanese_sequence(suffix).is_ok() {
            return Some((tok[..byte_pos].to_string(), suffix.to_string()));
        }
    }
    None
}

/// Segment an inline code-switched utterance into language-tagged [`CodeSwitchSpan`]s
/// faithfully mirroring `segmentCodeSwitchedUtterance` in `frontends.ts`.
pub fn segment_code_switched_utterance(raw_text: &str) -> Vec<CodeSwitchSpan> {
    let s = raw_text.trim();
    if s.is_empty() {
        return Vec::new();
    }

    let (stripped, protected_text, saved_phonetic_spans) =
        strip_or_protect_inline_phonetic_spans(s);
    let stripped = normalize_fullwidth_for_code_switch(&stripped);
    let protected_text = normalize_fullwidth_for_code_switch(&protected_text);
    let utterance_ja_dominant = (contains_kana(&stripped)
        || contains_strictly_japanese_kanji(&stripped))
        && !has_high_confidence_zh_context(&stripped);
    let clauses = split_into_clauses(&protected_text);
    let mut spans: Vec<CodeSwitchSpan> = Vec::new();

    for (c_idx, (body, punct)) in clauses.iter().enumerate() {
        let matches = scan_clause_tokens(body);
        if matches.is_empty() {
            continue;
        }

        let mut clause_chunks: Vec<(PhoneticsLanguage, String)> = Vec::new();

        for (m_idx, &tok) in matches.iter().enumerate() {
            if let Some(rest) = tok
                .strip_prefix("\u{E000}PHON")
                .and_then(|r| r.strip_suffix('\u{E001}'))
            {
                if let Ok(idx) = rest.parse::<usize>() {
                    if let Some(saved) = saved_phonetic_spans.get(idx) {
                        clause_chunks.push((saved.lang, saved.text.clone()));
                    }
                }
                continue;
            }

            let prev_lang: Option<PhoneticsLanguage> = clause_chunks
                .last()
                .map(|c| c.0)
                .or_else(|| spans.last().map(|sp| sp.lang));

            let has_prior_zh = clause_chunks.iter().any(|c| c.0 == PhoneticsLanguage::Zh)
                || spans.iter().any(|sp| sp.lang == PhoneticsLanguage::Zh);

            if contains_hangul(tok) {
                clause_chunks.push((PhoneticsLanguage::Ko, tok.to_string()));
                continue;
            }
            if contains_kana(tok) {
                if let Some((zh_prefix, ja_rest)) =
                    peel_leading_zh_prefix_if_needed(tok, has_prior_zh)
                {
                    clause_chunks.push((PhoneticsLanguage::Zh, zh_prefix));
                    clause_chunks.push((PhoneticsLanguage::Ja, ja_rest));
                    continue;
                }

                let mut ja_text = tok.to_string();
                if clause_chunks
                    .last()
                    .is_some_and(|c| c.0 == PhoneticsLanguage::En)
                {
                    if let Some(after_hewa) = ja_text.strip_prefix("へは") {
                        ja_text = format!("えわ{after_hewa}");
                    } else if let Some(after_ha) = ja_text.strip_prefix('は') {
                        // After an English noun/topic (e.g. "Klatt は最高です", "Python はすごい"),
                        // leading `は` is the topic particle `wa` (guarding interjection `はい`).
                        let is_interj_hai = after_ha == "い" || after_ha.starts_with("い、");
                        if !is_interj_hai {
                            ja_text = format!("わ{after_ha}");
                        }
                    } else if let Some(after_he) = ja_text.strip_prefix('へ') {
                        // After an English noun/place (e.g. "Tokyo へ行く"), leading `へ` is particle `e`.
                        let is_interj_hee = matches!(after_he, "え" | "ー" | "ぇ");
                        if !is_interj_hee {
                            ja_text = format!("え{after_he}");
                        }
                    }
                }
                clause_chunks.push((PhoneticsLanguage::Ja, ja_text));
                continue;
            }

            if tok.ends_with('%') || tok.ends_with('％') {
                let num_val =
                    tok.trim_end_matches(|c: char| c == '%' || c == '％' || c.is_whitespace());
                if is_signed_or_unsigned_number(num_val) {
                    let mut num_lang = match prev_lang {
                        Some(l) if l != PhoneticsLanguage::Ipa => l,
                        _ => PhoneticsLanguage::En,
                    };
                    if (prev_lang.is_none() || prev_lang == Some(PhoneticsLanguage::Ipa))
                        && m_idx + 1 < matches.len()
                    {
                        let next_tok = matches[m_idx + 1];
                        if contains_kana(next_tok)
                            || (contains_script_han(next_tok)
                                && (contains_strictly_japanese_kanji(next_tok)
                                    || (utterance_ja_dominant
                                        && !contains_strictly_simplified_zh(next_tok))))
                        {
                            num_lang = PhoneticsLanguage::Ja;
                        } else if contains_script_han(next_tok) {
                            num_lang = PhoneticsLanguage::Zh;
                        }
                    }
                    if num_lang == PhoneticsLanguage::Zh {
                        let (is_neg, unsigned) = if let Some(u) = num_val
                            .strip_prefix('-')
                            .or_else(|| num_val.strip_prefix('−'))
                        {
                            (true, u)
                        } else {
                            (false, num_val)
                        };
                        let prefix = if is_neg { "负" } else { "" };
                        let zh_pct = if unsigned == "100" {
                            format!("{prefix}百分之百")
                        } else {
                            format!("{prefix}百分之{unsigned}")
                        };
                        clause_chunks.push((PhoneticsLanguage::Zh, zh_pct));
                    } else {
                        clause_chunks.push((num_lang, format!("{num_val}%")));
                    }
                    continue;
                }
            }

            if let Some(cur_sym) = parse_currency_token(tok) {
                let cur_lang = match cur_sym {
                    '$' | '€' | '£' => PhoneticsLanguage::En,
                    '¥' | '￥' => {
                        let mut lang = match prev_lang {
                            Some(l) if l != PhoneticsLanguage::Ipa => Some(l),
                            _ => None,
                        };
                        if lang.is_none() && m_idx + 1 < matches.len() {
                            let next_tok = matches[m_idx + 1];
                            if contains_kana(next_tok)
                                || (contains_script_han(next_tok)
                                    && (contains_strictly_japanese_kanji(next_tok)
                                        || (utterance_ja_dominant
                                            && !contains_strictly_simplified_zh(next_tok))))
                            {
                                lang = Some(PhoneticsLanguage::Ja);
                            } else if contains_script_han(next_tok) {
                                lang = Some(PhoneticsLanguage::Zh);
                            } else if next_tok.chars().any(is_latin_letter) {
                                lang = Some(PhoneticsLanguage::En);
                            }
                        }
                        lang.unwrap_or_else(|| {
                            if utterance_ja_dominant {
                                PhoneticsLanguage::Ja
                            } else if contains_script_han(&stripped) {
                                PhoneticsLanguage::Zh
                            } else {
                                PhoneticsLanguage::En
                            }
                        })
                    }
                    _ => PhoneticsLanguage::En,
                };
                clause_chunks.push((cur_lang, tok.to_string()));
                continue;
            }

            if is_signed_or_unsigned_number(tok) {
                let mut num_lang = match prev_lang {
                    Some(l) if l != PhoneticsLanguage::Ipa => l,
                    _ => {
                        if utterance_ja_dominant {
                            PhoneticsLanguage::Ja
                        } else {
                            PhoneticsLanguage::Zh
                        }
                    }
                };
                if m_idx + 1 < matches.len() {
                    let next_tok = matches[m_idx + 1];
                    if contains_kana(next_tok) {
                        num_lang = PhoneticsLanguage::Ja;
                    } else if contains_script_han(next_tok) {
                        // Keep version/decimal numbers attached to a preceding English word
                        // (e.g. "Python 3.12 版本") unless followed by a CJK counter/date unit ("2026年").
                        if prev_lang == Some(PhoneticsLanguage::En)
                            && tok.contains('.')
                            && !is_cjk_number_unit_token(next_tok)
                        {
                            num_lang = PhoneticsLanguage::En;
                        } else if contains_strictly_japanese_kanji(next_tok)
                            || (utterance_ja_dominant && !contains_strictly_simplified_zh(next_tok))
                        {
                            num_lang = PhoneticsLanguage::Ja;
                        } else {
                            num_lang = PhoneticsLanguage::Zh;
                        }
                    } else if next_tok.chars().any(is_latin_letter) {
                        num_lang = PhoneticsLanguage::En;
                    }
                }
                clause_chunks.push((num_lang, tok.to_string()));
                continue;
            }

            if contains_script_han(tok) {
                if contains_strictly_japanese_kanji(tok) && !contains_strictly_simplified_zh(tok) {
                    clause_chunks.push((PhoneticsLanguage::Ja, tok.to_string()));
                    continue;
                }
                if utterance_ja_dominant && !contains_strictly_simplified_zh(tok) {
                    clause_chunks.push((PhoneticsLanguage::Ja, tok.to_string()));
                    continue;
                }
                let clause_has_ja_cue = contains_kana(body)
                    || (contains_strictly_japanese_kanji(body)
                        && !has_high_confidence_zh_context(body));
                let next_is_ja_cue = m_idx + 1 < matches.len()
                    && (contains_kana(matches[m_idx + 1])
                        || (contains_strictly_japanese_kanji(matches[m_idx + 1])
                            && !contains_strictly_simplified_zh(matches[m_idx + 1])));
                if clause_has_ja_cue
                    && !contains_strictly_simplified_zh(tok)
                    && !has_high_confidence_zh_context(tok)
                    && (prev_lang == Some(PhoneticsLanguage::Ja) || next_is_ja_cue)
                {
                    if has_prior_zh
                        && !contains_strictly_japanese_kanji(tok)
                        && try_parse_japanese_sequence(tok).is_err()
                    {
                        clause_chunks.push((PhoneticsLanguage::Zh, tok.to_string()));
                    } else {
                        clause_chunks.push((PhoneticsLanguage::Ja, tok.to_string()));
                    }
                } else {
                    clause_chunks.push((PhoneticsLanguage::Zh, tok.to_string()));
                }
                continue;
            }

            if is_all_explicit_mandarin_pinyin_chunk(tok) {
                clause_chunks.push((PhoneticsLanguage::Zh, tok.to_string()));
            } else {
                clause_chunks.push((PhoneticsLanguage::En, tok.to_string()));
            }
        }

        let mut merged_clause: Vec<(PhoneticsLanguage, String)> = Vec::new();
        for (ch_lang, ch_text) in clause_chunks {
            if let Some(prev) = merged_clause.last_mut() {
                if prev.0 == ch_lang {
                    if ch_lang == PhoneticsLanguage::Ipa {
                        let clean_prev = prev
                            .1
                            .trim_matches(|c: char| matches!(c, '/' | '[' | ']'))
                            .trim();
                        let clean_next = ch_text
                            .trim_matches(|c: char| matches!(c, '/' | '[' | ']'))
                            .trim();
                        prev.1 = format!("/{clean_prev} | {clean_next}/");
                    } else {
                        let prev_ends_alnum_pct = prev.1.chars().last().is_some_and(|c| {
                            is_latin_letter(c) || c.is_ascii_digit() || matches!(c, '%' | '％')
                        });
                        let prev_ends_digit_pct = prev
                            .1
                            .chars()
                            .last()
                            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '%' | '％'));
                        let next_starts_alnum = ch_text
                            .chars()
                            .next()
                            .is_some_and(|c| is_latin_letter(c) || c.is_ascii_digit());
                        let next_starts_cjk = ch_text
                            .chars()
                            .next()
                            .is_some_and(|c| is_script_han(c) || is_kana_char(c));
                        // Do NOT insert a space between digits and CJK units/years ("2026年") in ZH/JA!
                        let sep =
                            if matches!(ch_lang, PhoneticsLanguage::En | PhoneticsLanguage::Ko) {
                                " "
                            } else if prev_ends_digit_pct && next_starts_cjk {
                                ""
                            } else if prev_ends_alnum_pct || next_starts_alnum {
                                " "
                            } else {
                                ""
                            };
                        prev.1 = format!("{}{sep}{ch_text}", prev.1);
                    }
                    continue;
                }
            }
            merged_clause.push((ch_lang, ch_text));
        }

        if merged_clause.is_empty() {
            continue;
        }

        let has_question = punct.chars().any(|c| matches!(c, '?' | '？'));
        let has_exclamation = punct.chars().any(|c| matches!(c, '!' | '！'));
        if has_question || has_exclamation {
            if let Some(last_chunk) = merged_clause.last_mut() {
                if last_chunk.0 == PhoneticsLanguage::Ipa {
                    let clean_ipa = last_chunk
                        .1
                        .trim_matches(|c: char| matches!(c, '/' | '[' | ']'))
                        .trim();
                    let mark = match (has_question, has_exclamation) {
                        (true, true) => "?!",
                        (true, false) => "?",
                        (false, true) => "!",
                        (false, false) => unreachable!(),
                    };
                    last_chunk.1 = format!("/{clean_ipa} {mark}/");
                } else if matches!(last_chunk.0, PhoneticsLanguage::En | PhoneticsLanguage::Ko) {
                    if has_question {
                        last_chunk.1.push('?');
                    }
                    if has_exclamation {
                        last_chunk.1.push('!');
                    }
                } else {
                    if has_question {
                        last_chunk.1.push('？');
                    }
                    if has_exclamation {
                        last_chunk.1.push('！');
                    }
                }
            }
        }

        let is_last_clause = c_idx + 1 == clauses.len();
        let clause_len = merged_clause.len();
        for (k, (lang, text)) in merged_clause.into_iter().enumerate() {
            let is_clause_end = k + 1 == clause_len;
            spans.push(CodeSwitchSpan {
                lang,
                text,
                pause_after_sec: if is_clause_end && !is_last_clause {
                    get_mixed_punct_pause_sec(punct)
                } else {
                    0.022
                },
            });
        }
    }

    spans
}

struct CompiledSpanItem {
    span: CodeSwitchSpan,
    res: CompileMultilingualResult,
    trim_start: f64,
    trim_end: f64,
}

fn compile_single_frontend(
    lang: PhoneticsLanguage,
    input: &str,
    overrides: &MultilingualCompileOverrides,
) -> Result<CompileMultilingualResult, String> {
    match lang {
        PhoneticsLanguage::Zh => {
            let ov = overrides.to_mandarin_overrides();
            try_compile_mandarin_utterance(input, Some(&ov)).map(Into::into)
        }
        PhoneticsLanguage::Ja => {
            let ov = overrides.to_japanese_overrides();
            try_compile_japanese_utterance(input, Some(&ov)).map(Into::into)
        }
        PhoneticsLanguage::En => {
            let ov = overrides.to_english_overrides();
            try_compile_english_utterance(input, Some(&ov)).map(Into::into)
        }
        PhoneticsLanguage::Ko => {
            let ov = overrides.to_korean_overrides();
            try_compile_korean_utterance(input, Some(&ov)).map(Into::into)
        }
        PhoneticsLanguage::Ipa => {
            let ov = overrides.to_ipa_overrides();
            try_compile_ipa_utterance(input, Some(&ov)).map(Into::into)
        }
    }
}

fn get_bws_from_knot(k: Option<&SynthesisKnot>, gender: VoiceGender) -> [f64; 4] {
    let def = if gender == VoiceGender::Male {
        [76.0, 95.0, 130.0, 190.0]
    } else {
        [84.0, 105.0, 144.0, 212.0]
    };
    [
        k.and_then(|x| x.bw1)
            .filter(|v| v.is_finite())
            .unwrap_or(def[0]),
        k.and_then(|x| x.bw2)
            .filter(|v| v.is_finite())
            .unwrap_or(def[1]),
        k.and_then(|x| x.bw3)
            .filter(|v| v.is_finite())
            .unwrap_or(def[2]),
        k.and_then(|x| x.bw4)
            .filter(|v| v.is_finite())
            .unwrap_or(def[3]),
    ]
}

fn get_tilt_from_knot(k: Option<&SynthesisKnot>) -> f64 {
    k.and_then(|x| x.tilt_db)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn is_voiced_boundary_role(role: &str) -> bool {
    matches!(
        role,
        "vowel"
            | "nasal"
            | "lateral"
            | "glide"
            | "approximant"
            | "liquid"
            | "tap"
            | "voiced_fric"
            | "voiced_fricative"
            | "sonorant"
            | "rhotic"
    )
}

fn span_starts_with_stop_or_affricate(item: &CompiledSpanItem) -> bool {
    let near_start = item.trim_start + 0.032;
    if item
        .res
        .plan
        .stop_closures
        .iter()
        .any(|sc| sc.start <= near_start)
    {
        return true;
    }
    let first_ph = item
        .res
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role != "silence" && !p.text.is_empty());
    if let Some(ph) = first_ph {
        if matches!(
            ph.role.as_str(),
            "stop" | "plosive" | "affricate" | "stop_closure" | "closure" | "burst"
        ) {
            return true;
        }
        let t = ph.text.trim();
        // Catch stop/affricate phone labels across ZH/JA/EN/IPA even when role is generic ("initial"/"onset").
        if matches!(
            t,
            "p" | "b"
                | "t"
                | "d"
                | "k"
                | "g"
                | "ɡ"
                | "q"
                | "c"
                | "z"
                | "zh"
                | "ch"
                | "j"
                | "ts"
                | "dz"
                | "tɕ"
                | "tɕʰ"
                | "dʑ"
                | "tʃ"
                | "dʒ"
                | "tʂ"
                | "tʂʰ"
                | "pʰ"
                | "tʰ"
                | "kʰ"
                | "P"
                | "B"
                | "T"
                | "D"
                | "K"
                | "G"
                | "CH"
                | "JH"
        ) {
            return true;
        }
    }
    false
}

fn span_has_wh_marker(lang: PhoneticsLanguage, text: &str) -> bool {
    match lang {
        PhoneticsLanguage::En => {
            let lower = text.to_ascii_lowercase();
            lower.split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
                matches!(
                    w,
                    "what" | "where" | "when" | "who" | "whom" | "whose" | "why" | "which" | "how"
                )
            })
        }
        PhoneticsLanguage::Zh => ["什么", "怎么", "为什么", "谁", "哪", "多少", "几"]
            .iter()
            .any(|kw| text.contains(kw)),
        PhoneticsLanguage::Ja => [
            "どこ",
            "だれ",
            "誰",
            "なに",
            "なん",
            "何",
            "いつ",
            "どう",
            "なぜ",
            "どうして",
            "どちら",
            "どれ",
        ]
        .iter()
        .any(|kw| text.contains(kw)),
        PhoneticsLanguage::Ko => [
            "무엇",
            "뭐",
            "어디",
            "언제",
            "누구",
            "왜",
            "어떻게",
            "어느",
            "얼마",
            "몇",
        ]
        .iter()
        .any(|kw| text.contains(kw)),
        PhoneticsLanguage::Ipa => false,
    }
}

/// Compute per-span [`SpanProsodyContext`] across code-switched clauses so medial spans
/// avoid fake sentence-final drops/lengthening and clause-level question/Wh state propagates
/// cleanly (e.g. `"Do you like 北京？"`).
#[allow(dead_code)]
pub(crate) fn compute_span_prosody_contexts(spans: &[CodeSwitchSpan]) -> Vec<SpanProsodyContext> {
    let n = spans.len();
    let mut out = vec![SpanProsodyContext::standalone(); n];
    if n == 0 {
        return out;
    }

    let mut clause_start = 0usize;
    while clause_start < n {
        let mut clause_end = clause_start;
        while clause_end + 1 < n && spans[clause_end].pause_after_sec < 0.12 {
            clause_end += 1;
        }
        let clause_slice = &spans[clause_start..=clause_end];
        let last_text = clause_slice.last().map(|s| s.text.as_str()).unwrap_or("");
        let in_question = last_text.contains('?')
            || last_text.contains('？')
            || last_text.ends_with('吗')
            || last_text.ends_with("ですか")
            || last_text.ends_with("ますか");
        let is_wh_question = in_question
            && clause_slice
                .iter()
                .any(|s| span_has_wh_marker(s.lang, &s.text));

        let clause_len = clause_end - clause_start + 1;
        for offset in 0..clause_len {
            let idx = clause_start + offset;
            let pos = if clause_len > 1 {
                (offset as f64) / ((clause_len - 1) as f64)
            } else {
                0.0
            };
            out[idx] = SpanProsodyContext {
                is_clause_initial: offset == 0,
                is_clause_final: offset + 1 == clause_len,
                declination_offset_st: if clause_len > 1 { -0.75 * pos } else { 0.0 },
                in_question,
                is_wh_question,
            };
        }

        clause_start = clause_end + 1;
    }

    out
}

fn get_formants_from_knot(k: Option<&SynthesisKnot>, gender: VoiceGender) -> [f64; 4] {
    let def = if gender == VoiceGender::Male {
        [440.0, 1320.0, 2380.0, 3420.0]
    } else {
        [500.0, 1520.0, 2720.0, 3920.0]
    };
    [
        k.and_then(|x| x.f1)
            .filter(|v| v.is_finite())
            .unwrap_or(def[0]),
        k.and_then(|x| x.f2)
            .filter(|v| v.is_finite())
            .unwrap_or(def[1]),
        k.and_then(|x| x.f3)
            .filter(|v| v.is_finite())
            .unwrap_or(def[2]),
        k.and_then(|x| x.f4)
            .filter(|v| v.is_finite())
            .unwrap_or(def[3]),
    ]
}

fn get_span_first_voiced_f0(item: &CompiledSpanItem, unified_f0_ref: f64) -> f64 {
    let active: Vec<&SynthesisKnot> = item
        .res
        .plan
        .knots
        .iter()
        .filter(|k| k.t >= item.trim_start - 0.003 && k.t <= item.trim_end + 0.004)
        .collect();
    let voiced = active
        .iter()
        .copied()
        .find(|k| k.av.unwrap_or(0.0) > 0.08 && k.f0.is_some_and(|v| v.is_finite()))
        .or_else(|| {
            item.res.plan.knots.iter().find(|k| {
                k.t >= item.trim_start
                    && k.av.unwrap_or(0.0) > 0.08
                    && k.f0.is_some_and(|v| v.is_finite())
            })
        })
        .or_else(|| active.first().copied());
    match voiced.and_then(|k| k.f0) {
        Some(f0_val) if f0_val.is_finite() && f0_val > 40.0 => f0_val,
        _ => unified_f0_ref,
    }
}

fn get_span_last_voiced_f0(span_knots: &[&SynthesisKnot], unified_f0_ref: f64) -> f64 {
    for k in span_knots.iter().rev() {
        if let Some(f0_val) = k.f0 {
            if k.av.unwrap_or(0.0) > 0.08 && f0_val.is_finite() && f0_val > 40.0 {
                return f0_val;
            }
        }
    }
    match span_knots.last().and_then(|k| k.f0) {
        Some(fb) if fb.is_finite() && fb > 40.0 => fb,
        _ => unified_f0_ref * 0.92,
    }
}

fn compile_mixed_language_utterance(
    spans: &[CodeSwitchSpan],
    overrides: &MultilingualCompileOverrides,
) -> Result<CompileMultilingualResult, String> {
    let voice = overrides.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let user_f0_scale = clamp_num(overrides.f0_scale.unwrap_or(1.0), 0.7, 1.4, 1.0);
    let vt_scale = clamp_num(overrides.vt_scale.unwrap_or(1.0), 0.82, 1.18, 1.0);
    let speed = clamp_num(overrides.speed.unwrap_or(1.0), 0.5, 2.5, 1.0);
    let base_seed = overrides.seed.unwrap_or(20260601);

    let unified_base_f0 = if gender == VoiceGender::Male {
        128.0
    } else {
        222.0
    };
    let unified_f0_ref = unified_base_f0 * profile.f0_scale * user_f0_scale;
    let unified_plan_vt_scale = if matches!(voice, PhoneticsVoice::Female | PhoneticsVoice::Male) {
        vt_scale
    } else {
        clamp_num(vt_scale / profile.high_formant_scale, 0.76, 1.28, vt_scale)
    };

    let lang_base_f0 = |l: PhoneticsLanguage| -> f64 {
        match (l, gender) {
            (PhoneticsLanguage::Zh, VoiceGender::Male) => 136.0,
            (PhoneticsLanguage::Zh, VoiceGender::Female) => 232.0,
            (PhoneticsLanguage::Ja, VoiceGender::Male) => 128.0,
            (PhoneticsLanguage::Ja, VoiceGender::Female) => 220.0,
            (PhoneticsLanguage::En, VoiceGender::Male) => 122.0,
            (PhoneticsLanguage::En, VoiceGender::Female) => 212.0,
            (PhoneticsLanguage::Ko, VoiceGender::Male) => 128.0,
            (PhoneticsLanguage::Ko, VoiceGender::Female) => 220.0,
            (PhoneticsLanguage::Ipa, VoiceGender::Male) => 132.0,
            (PhoneticsLanguage::Ipa, VoiceGender::Female) => 225.0,
        }
    };

    let span_contexts = compute_span_prosody_contexts(spans);
    let mut compiled_spans: Vec<CompiledSpanItem> = Vec::with_capacity(spans.len());

    for (i, sp) in spans.iter().enumerate() {
        let span_f0_scale = clamp_num(
            user_f0_scale * (unified_base_f0 / lang_base_f0(sp.lang)),
            0.7,
            1.4,
            user_f0_scale,
        );
        let mut span_overrides = overrides.clone();
        span_overrides.lang = Some(sp.lang.as_str().to_string());
        span_overrides.voice = Some(voice);
        span_overrides.f0_scale = Some(span_f0_scale);
        span_overrides.vt_scale = Some(vt_scale);
        span_overrides.speed = Some(speed);
        span_overrides.seed = Some(base_seed.wrapping_add((i as u32).wrapping_mul(7919)));
        span_overrides.prosody_context = Some(span_contexts[i]);
        if sp.lang == PhoneticsLanguage::Ipa && overrides.f0.is_none() {
            span_overrides.f0 = Some(unified_f0_ref);
        }

        let res = compile_single_frontend(sp.lang, &sp.text, &span_overrides)?;
        let active_phones: Vec<&GroundTruthPhone> = res
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role != "silence" && !p.text.is_empty())
            .collect();
        if active_phones.is_empty() {
            continue;
        }

        let first_phone_min = active_phones[0].xmin;
        let first_stop_min = res
            .plan
            .stop_closures
            .first()
            .map_or(f64::INFINITY, |s| s.start);
        let first_cons_min = res
            .plan
            .consonants
            .first()
            .map_or(f64::INFINITY, |c| c.start);
        let raw_active_start = 0.0_f64.max(first_phone_min.min(first_stop_min).min(first_cons_min));

        let last_phone_max = active_phones[active_phones.len() - 1].xmax;
        let last_stop_max = res.plan.stop_closures.last().map_or(0.0, |s| s.end);
        let last_cons_max = res.plan.consonants.last().map_or(0.0, |c| c.end);
        let last_active_knot_t = res
            .plan
            .knots
            .iter()
            .rev()
            .find(|k| {
                k.t <= last_phone_max + 0.045
                    && (k.av.unwrap_or(0.0) > 0.005 || k.ah.unwrap_or(0.0) > 0.005)
            })
            .map_or(0.0, |k| k.t);
        let base_active_end = last_phone_max
            .max(last_stop_max)
            .max(last_cons_max)
            .max(last_active_knot_t);
        // Preserve release/aspiration tails (e.g., final devoiced Japanese `ku[dev]` in `行く` or
        // clause-final stop bursts) before a clause pause or utterance end.
        let tail_release_pad = if i + 1 == spans.len() || sp.pause_after_sec >= 0.08 {
            0.016
        } else {
            0.004
        };
        let raw_active_end = res.plan.duration.min(base_active_end + tail_release_pad);

        compiled_spans.push(CompiledSpanItem {
            span: sp.clone(),
            res,
            trim_start: raw_active_start,
            trim_end: (raw_active_start + 0.010).max(raw_active_end),
        });
    }

    if compiled_spans.is_empty() {
        return compile_single_frontend(PhoneticsLanguage::Zh, "", overrides);
    }
    if compiled_spans.len() == 1 {
        return Ok(compiled_spans.into_iter().next().unwrap().res);
    }

    let lead_sil = 0.075 / speed;
    let tail_sil = 0.115 / speed;
    let mut out_cursor = lead_sil;

    let mut all_knots: Vec<SynthesisKnot> = Vec::new();
    let mut all_landmarks: Vec<f64> = Vec::new();
    let mut all_stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut all_consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut raw_phones: Vec<GroundTruthPhone> = vec![GroundTruthPhone {
        xmin: 0.0,
        xmax: lead_sil,
        text: String::new(),
        role: "silence".to_string(),
    }];
    let mut active_syllables: Vec<GroundTruthSyllable> = Vec::new();
    let mut all_events: Vec<GroundTruthEvent> = Vec::new();
    let mut all_guide_segments: Vec<TargetGuideSegment> = Vec::new();
    let mut all_tokens: Vec<MultilingualToken> = Vec::new();

    let first_entry_knot = compiled_spans[0]
        .res
        .plan
        .knots
        .iter()
        .find(|k| k.t >= compiled_spans[0].trim_start)
        .or_else(|| compiled_spans[0].res.plan.knots.first());
    let first_entry_f0 = get_span_first_voiced_f0(&compiled_spans[0], unified_f0_ref);
    let init_form = get_formants_from_knot(first_entry_knot, gender);

    all_knots.push(SynthesisKnot {
        t: 0.0,
        f0: Some(first_entry_f0),
        av: Some(0.0),
        ah: Some(0.0),
        rd: Some(1.24),
        w_nas: Some(0.0),
        w_lat: Some(0.0),
        voiced_stop: Some(0.0),
        f1: Some(init_form[0]),
        f2: Some(init_form[1]),
        f3: Some(init_form[2]),
        f4: Some(init_form[3]),
        ..Default::default()
    });

    let mut last_exit_form = init_form;
    let mut last_exit_bw = get_bws_from_knot(first_entry_knot, gender);
    let mut last_exit_tilt = get_tilt_from_knot(first_entry_knot);

    // Precompute voiced-boundary continuity flags for short intra-clause switches (`<= 25 ms`).
    // Never voice-bridge into a stop/affricate onset (`Python 3.12 调用`), and never smear
    // vowel-to-vowel hiatus across a cross-language boundary (`Tokyo へ行く` `oʊ -> e`).
    let mut voiced_bridge_after: Vec<bool> = vec![false; compiled_spans.len()];
    let mut boundary_gap_after: Vec<f64> = vec![0.0; compiled_spans.len()];
    for i in 0..compiled_spans.len().saturating_sub(1) {
        let cur_item = &compiled_spans[i];
        let next_item = &compiled_spans[i + 1];
        let next_starts_stop = span_starts_with_stop_or_affricate(next_item);
        let base_gap = cur_item.span.pause_after_sec / speed;
        let cross_lang = cur_item.span.lang != next_item.span.lang;

        let cur_last_ph = cur_item
            .res
            .ground_truth
            .phones
            .iter()
            .rev()
            .find(|p| p.role != "silence" && !p.text.is_empty());
        let next_first_ph = next_item
            .res
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role != "silence" && !p.text.is_empty());
        let cur_voiced_role = cur_last_ph.is_some_and(|p| is_voiced_boundary_role(&p.role));
        let next_voiced_role = next_first_ph.is_some_and(|p| is_voiced_boundary_role(&p.role));
        let cross_lang_vowel_hiatus = cross_lang
            && cur_last_ph.is_some_and(|p| p.role == "vowel")
            && next_first_ph.is_some_and(|p| p.role == "vowel");
        let cur_no_end_closure = !cur_item
            .res
            .plan
            .stop_closures
            .iter()
            .any(|sc| sc.end >= cur_item.trim_end - 0.012);
        let next_no_start_closure = !next_starts_stop
            && !next_item
                .res
                .plan
                .stop_closures
                .iter()
                .any(|sc| sc.start <= next_item.trim_start + 0.012);

        if cur_item.span.pause_after_sec <= 0.025
            && cur_voiced_role
            && next_voiced_role
            && !cross_lang_vowel_hiatus
            && cur_no_end_closure
            && next_no_start_closure
        {
            voiced_bridge_after[i] = true;
            boundary_gap_after[i] = base_gap;
        } else if cross_lang && cur_item.span.pause_after_sec < 0.08 {
            // Protect span-initial stop occlusions (`two -> diào`) and cross-script vowel hiatus
            // (`Tokyo -> e iku`) with a crisp acoustic boundary cushion.
            let min_cushion = if next_starts_stop {
                0.036 / speed
            } else {
                0.028 / speed
            };
            boundary_gap_after[i] = base_gap.max(min_cushion);
        } else {
            boundary_gap_after[i] = base_gap;
        }
    }

    for i in 0..compiled_spans.len() {
        let cur_item = &compiled_spans[i];
        let trim_start = cur_item.trim_start;
        let trim_end = cur_item.trim_end;
        let span_dur = trim_end - trim_start;
        let out_start = out_cursor;
        let out_end = out_start + span_dur;
        let shift = out_start - trim_start;

        all_tokens.extend(cur_item.res.tokens.iter().cloned());

        // Strict active range `[trim_start - 1e-5, trim_end + 1e-5]` avoids clamping post-span neutral schwa knots onto `out_end`.
        let span_knots: Vec<&SynthesisKnot> = cur_item
            .res
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= trim_start - 1e-5 && k.t <= trim_end + 1e-5)
            .collect();

        let entry_voiced_f0 = get_span_first_voiced_f0(cur_item, unified_f0_ref);
        let exit_voiced_f0 = get_span_last_voiced_f0(&span_knots, unified_f0_ref);
        let first_k = span_knots
            .first()
            .copied()
            .or_else(|| cur_item.res.plan.knots.first());
        let last_k = span_knots
            .last()
            .copied()
            .or_else(|| cur_item.res.plan.knots.last());
        let entry_form = get_formants_from_knot(first_k, gender);
        let exit_form = get_formants_from_knot(last_k, gender);
        let entry_bw = get_bws_from_knot(first_k, gender);
        let exit_bw = get_bws_from_knot(last_k, gender);
        let entry_tilt = get_tilt_from_knot(first_k);
        let exit_tilt = get_tilt_from_knot(last_k);

        let bridged_from_prev = i > 0 && voiced_bridge_after[i - 1];
        let bridge_to_next = voiced_bridge_after[i];

        if !bridged_from_prev {
            all_landmarks.push(out_start);
            all_knots.push(SynthesisKnot {
                t: 0.001_f64.max(out_start - 0.002),
                f0: Some(entry_voiced_f0),
                av: Some(0.0),
                ah: Some(0.0),
                rd: Some(1.22),
                tilt_db: Some(entry_tilt),
                w_nas: Some(0.0),
                w_lat: Some(0.0),
                voiced_stop: Some(0.0),
                f1: Some(entry_form[0]),
                f2: Some(entry_form[1]),
                f3: Some(entry_form[2]),
                f4: Some(entry_form[3]),
                bw1: Some(entry_bw[0]),
                bw2: Some(entry_bw[1]),
                bw3: Some(entry_bw[2]),
                bw4: Some(entry_bw[3]),
                ..Default::default()
            });
        }

        for k in &span_knots {
            let t_mapped = (k.t + shift).clamp(out_start, out_end);
            let patched_f0 = if k.t < trim_start && k.av.unwrap_or(0.0) == 0.0 {
                Some(entry_voiced_f0)
            } else {
                k.f0
            };
            let mut cloned_k = (*k).clone();
            cloned_k.t = t_mapped;
            cloned_k.f0 = patched_f0;
            all_knots.push(cloned_k);
        }

        if !bridge_to_next {
            all_knots.push(SynthesisKnot {
                t: out_end + 0.002,
                f0: Some(exit_voiced_f0 * 0.98),
                av: Some(0.0),
                ah: Some(0.0),
                rd: Some(1.32),
                tilt_db: Some(exit_tilt),
                w_nas: Some(0.0),
                w_lat: Some(0.0),
                voiced_stop: Some(0.0),
                f1: Some(exit_form[0]),
                f2: Some(exit_form[1]),
                f3: Some(exit_form[2]),
                f4: Some(exit_form[3]),
                bw1: Some(exit_bw[0]),
                bw2: Some(exit_bw[1]),
                bw3: Some(exit_bw[2]),
                bw4: Some(exit_bw[3]),
                ..Default::default()
            });
        }
        last_exit_form = exit_form;
        last_exit_bw = exit_bw;
        last_exit_tilt = exit_tilt;

        for &lm in &cur_item.res.plan.landmarks {
            if lm >= trim_start - 1e-4 && lm <= trim_end + 1e-4 {
                all_landmarks.push((lm + shift).clamp(out_start, out_end));
            }
        }

        for sc in &cur_item.res.plan.stop_closures {
            let s0 = trim_start.max(sc.start);
            let s1 = trim_end.min(sc.end);
            if s1 - s0 > 1e-4 {
                all_stop_closures.push(StopClosureInterval {
                    start: s0 + shift,
                    end: s1 + shift,
                    ..*sc
                });
            }
        }

        for c in &cur_item.res.plan.consonants {
            let s0 = trim_start.max(c.start);
            let max_c_end =
                if i + 1 == compiled_spans.len() || cur_item.span.pause_after_sec >= 0.08 {
                    trim_end + 0.020
                } else {
                    trim_end + 0.008
                };
            let s1 = max_c_end.min(c.end);
            if s1 - s0 > 1e-4 {
                let mut shifted_c = c.clone();
                shifted_c.start = s0 + shift;
                shifted_c.end = s1 + shift;
                all_consonants.push(shifted_c);
            }
        }

        let mut span_audible_phones: Vec<GroundTruthPhone> = Vec::new();
        for ph in &cur_item.res.ground_truth.phones {
            let p0 = trim_start.max(ph.xmin);
            let p1 = trim_end.min(ph.xmax);
            if p1 - p0 > 1e-5 {
                let shifted_ph = GroundTruthPhone {
                    xmin: p0 + shift,
                    xmax: p1 + shift,
                    text: ph.text.clone(),
                    role: ph.role.clone(),
                };
                if shifted_ph.role != "silence" && !shifted_ph.text.is_empty() {
                    span_audible_phones.push(shifted_ph.clone());
                }
                raw_phones.push(shifted_ph);
            }
        }

        for sy in &cur_item.res.ground_truth.syllables {
            let is_pause_syl = sy.text.is_empty()
                && sy.pinyin.is_empty()
                && sy.phonetic.as_deref().unwrap_or("").is_empty();
            if is_pause_syl {
                continue;
            }
            let s0 = trim_start.max(sy.xmin);
            let s1 = trim_end.min(sy.xmax);
            if s1 - s0 > 1e-4 {
                let mut shifted_sy = sy.clone();
                shifted_sy.xmin = s0 + shift;
                shifted_sy.xmax = s1 + shift;
                active_syllables.push(shifted_sy);
            }
        }

        for ev in &cur_item.res.ground_truth.events {
            if ev.t >= trim_start - 1e-4 && ev.t <= trim_end + 1e-4 {
                all_events.push(GroundTruthEvent {
                    t: (ev.t + shift).clamp(out_start, out_end),
                    kind: ev.kind.clone(),
                    label: ev.label.clone(),
                });
            }
        }

        if cur_item.res.ground_truth.target_guide.segments.len() == span_audible_phones.len()
            && !span_audible_phones.is_empty()
        {
            all_guide_segments.extend(
                cur_item
                    .res
                    .ground_truth
                    .target_guide
                    .segments
                    .iter()
                    .cloned(),
            );
        } else {
            let lang_upper = cur_item.span.lang.as_str().to_ascii_uppercase();
            for ph in &span_audible_phones {
                all_guide_segments.push(TargetGuideSegment {
                    label: ph.text.clone(),
                    pinyin_part: ph.text.clone(),
                    role: ph.role.clone(),
                    hint: format!("{lang_upper} 音段 [{}]", ph.text),
                });
            }
        }

        out_cursor = out_end;
        if i + 1 < compiled_spans.len() {
            let gap_dur = boundary_gap_after[i];
            let next_out = out_cursor + gap_dur;
            raw_phones.push(GroundTruthPhone {
                xmin: out_cursor,
                xmax: next_out,
                text: String::new(),
                role: "silence".to_string(),
            });

            let next_item = &compiled_spans[i + 1];
            let next_entry_voiced_f0 = get_span_first_voiced_f0(next_item, unified_f0_ref);
            let next_first_knot = next_item
                .res
                .plan
                .knots
                .iter()
                .find(|k| k.t >= next_item.trim_start)
                .or_else(|| next_item.res.plan.knots.first());
            let next_form = get_formants_from_knot(next_first_knot, gender);
            let next_bw = get_bws_from_knot(next_first_knot, gender);
            let next_tilt = get_tilt_from_knot(next_first_knot);

            if bridge_to_next {
                let exit_av = last_k.and_then(|k| k.av).unwrap_or(0.65).clamp(0.25, 0.95);
                let next_av = next_first_knot
                    .and_then(|k| k.av)
                    .unwrap_or(0.65)
                    .clamp(0.25, 0.95);
                let bridge_av = (0.62 * exit_av.min(next_av)).clamp(0.22, 0.72);
                let bridge_rd = 0.5
                    * (last_k.and_then(|k| k.rd).unwrap_or(1.02)
                        + next_first_knot.and_then(|k| k.rd).unwrap_or(1.02))
                    + 0.08;
                all_knots.push(SynthesisKnot {
                    t: out_cursor + gap_dur * 0.5,
                    f0: Some(0.5 * (exit_voiced_f0 + next_entry_voiced_f0)),
                    av: Some(bridge_av),
                    ah: Some(0.0),
                    rd: Some(bridge_rd.clamp(0.65, 1.85)),
                    tilt_db: Some(0.5 * (exit_tilt + next_tilt)),
                    w_nas: Some(0.0),
                    w_lat: Some(0.0),
                    voiced_stop: Some(0.0),
                    f1: Some(0.5 * (exit_form[0] + next_form[0])),
                    f2: Some(0.5 * (exit_form[1] + next_form[1])),
                    f3: Some(0.5 * (exit_form[2] + next_form[2])),
                    f4: Some(0.5 * (exit_form[3] + next_form[3])),
                    bw1: Some(0.5 * (exit_bw[0] + next_bw[0])),
                    bw2: Some(0.5 * (exit_bw[1] + next_bw[1])),
                    bw3: Some(0.5 * (exit_bw[2] + next_bw[2])),
                    bw4: Some(0.5 * (exit_bw[3] + next_bw[3])),
                    ..Default::default()
                });
            } else if gap_dur > 0.060 {
                let t_mid = out_cursor + gap_dur * 0.45;
                let t_pre = (t_mid + 0.008).max(next_out - 0.032_f64.min(gap_dur * 0.32));
                all_knots.push(SynthesisKnot {
                    t: t_mid,
                    f0: Some(next_entry_voiced_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(1.24),
                    tilt_db: Some(0.5 * (exit_tilt + next_tilt)),
                    w_nas: Some(0.0),
                    w_lat: Some(0.0),
                    voiced_stop: Some(0.0),
                    f1: Some(0.5 * (exit_form[0] + next_form[0])),
                    f2: Some(0.5 * (exit_form[1] + next_form[1])),
                    f3: Some(0.5 * (exit_form[2] + next_form[2])),
                    f4: Some(0.5 * (exit_form[3] + next_form[3])),
                    bw1: Some(0.5 * (exit_bw[0] + next_bw[0])),
                    bw2: Some(0.5 * (exit_bw[1] + next_bw[1])),
                    bw3: Some(0.5 * (exit_bw[2] + next_bw[2])),
                    bw4: Some(0.5 * (exit_bw[3] + next_bw[3])),
                    ..Default::default()
                });
                if t_pre < next_out - 0.004 {
                    all_knots.push(SynthesisKnot {
                        t: t_pre,
                        f0: Some(next_entry_voiced_f0),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(1.22),
                        tilt_db: Some(0.2 * exit_tilt + 0.8 * next_tilt),
                        w_nas: Some(0.0),
                        w_lat: Some(0.0),
                        voiced_stop: Some(0.0),
                        f1: Some(0.2 * exit_form[0] + 0.8 * next_form[0]),
                        f2: Some(0.2 * exit_form[1] + 0.8 * next_form[1]),
                        f3: Some(0.2 * exit_form[2] + 0.8 * next_form[2]),
                        f4: Some(0.2 * exit_form[3] + 0.8 * next_form[3]),
                        bw1: Some(0.2 * exit_bw[0] + 0.8 * next_bw[0]),
                        bw2: Some(0.2 * exit_bw[1] + 0.8 * next_bw[1]),
                        bw3: Some(0.2 * exit_bw[2] + 0.8 * next_bw[2]),
                        bw4: Some(0.2 * exit_bw[3] + 0.8 * next_bw[3]),
                        ..Default::default()
                    });
                }
            } else if gap_dur > 0.012 {
                all_knots.push(SynthesisKnot {
                    t: out_cursor + gap_dur * 0.55,
                    f0: Some(next_entry_voiced_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(1.22),
                    tilt_db: Some(0.35 * exit_tilt + 0.65 * next_tilt),
                    w_nas: Some(0.0),
                    w_lat: Some(0.0),
                    voiced_stop: Some(0.0),
                    f1: Some(0.35 * exit_form[0] + 0.65 * next_form[0]),
                    f2: Some(0.35 * exit_form[1] + 0.65 * next_form[1]),
                    f3: Some(0.35 * exit_form[2] + 0.65 * next_form[2]),
                    f4: Some(0.35 * exit_form[3] + 0.65 * next_form[3]),
                    bw1: Some(0.35 * exit_bw[0] + 0.65 * next_bw[0]),
                    bw2: Some(0.35 * exit_bw[1] + 0.65 * next_bw[1]),
                    bw3: Some(0.35 * exit_bw[2] + 0.65 * next_bw[2]),
                    bw4: Some(0.35 * exit_bw[3] + 0.65 * next_bw[3]),
                    ..Default::default()
                });
            }

            out_cursor = next_out;
        }
    }

    let total_duration = out_cursor + tail_sil;
    raw_phones.push(GroundTruthPhone {
        xmin: out_cursor,
        xmax: total_duration,
        text: String::new(),
        role: "silence".to_string(),
    });
    all_knots.push(SynthesisKnot {
        t: total_duration,
        f0: Some(unified_f0_ref * 0.88),
        av: Some(0.0),
        ah: Some(0.0),
        rd: Some(1.42),
        tilt_db: Some(last_exit_tilt),
        w_nas: Some(0.0),
        w_lat: Some(0.0),
        voiced_stop: Some(0.0),
        f1: Some(last_exit_form[0]),
        f2: Some(last_exit_form[1]),
        f3: Some(last_exit_form[2]),
        f4: Some(last_exit_form[3]),
        bw1: Some(last_exit_bw[0]),
        bw2: Some(last_exit_bw[1]),
        bw3: Some(last_exit_bw[2]),
        bw4: Some(last_exit_bw[3]),
        ..Default::default()
    });

    all_knots.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Deduplicate near-identical knot timestamps (< 1e-5s) so PCHIP slopes remain finite & smooth.
    let mut dedup_knots: Vec<SynthesisKnot> = Vec::with_capacity(all_knots.len());
    for k in all_knots {
        if let Some(last) = dedup_knots.last_mut() {
            if (k.t - last.t).abs() < 1e-5 {
                *last = k;
                continue;
            }
        }
        dedup_knots.push(k);
    }

    all_landmarks.sort_by(|a, b| a.total_cmp(b));
    all_events.sort_by(|a, b| a.t.total_cmp(&b.t));

    let mut merged_phones: Vec<GroundTruthPhone> = Vec::with_capacity(raw_phones.len());
    for ph in raw_phones {
        let is_sil = ph.role == "silence" || ph.text.is_empty();
        if merged_phones.is_empty() {
            let mut first = ph;
            first.xmin = 0.0;
            merged_phones.push(first);
            continue;
        }
        let prev = merged_phones.last_mut().unwrap();
        let prev_is_sil = prev.role == "silence" || prev.text.is_empty();
        if is_sil && prev_is_sil {
            prev.xmax = prev.xmax.max(ph.xmax);
        } else {
            let xmin = prev.xmax;
            if ph.xmax > xmin + 1e-5 {
                let mut next_ph = ph;
                next_ph.xmin = xmin;
                merged_phones.push(next_ph);
            }
        }
    }
    if let Some(last_ph) = merged_phones.last_mut() {
        last_ph.xmax = total_duration;
    }

    active_syllables.sort_by(|a, b| a.xmin.total_cmp(&b.xmin));
    let active_syllable_count = active_syllables.len();
    let mut full_syllables: Vec<GroundTruthSyllable> =
        Vec::with_capacity(active_syllables.len() * 2 + 1);
    let mut s_cur = 0.0_f64;
    for sy in active_syllables {
        if sy.xmin > s_cur + 1e-4 {
            full_syllables.push(GroundTruthSyllable {
                xmin: s_cur,
                xmax: sy.xmin,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                ..Default::default()
            });
        }
        let xmin = full_syllables.last().map_or(sy.xmin, |prev| prev.xmax);
        if sy.xmax > xmin + 1e-4 {
            let mut next_sy = sy;
            next_sy.xmin = xmin;
            s_cur = next_sy.xmax;
            full_syllables.push(next_sy);
        }
    }
    if total_duration > s_cur + 1e-4 {
        full_syllables.push(GroundTruthSyllable {
            xmin: s_cur,
            xmax: total_duration,
            text: String::new(),
            pinyin: String::new(),
            tone: 0,
            ..Default::default()
        });
    }
    if let Some(last_sy) = full_syllables.last_mut() {
        last_sy.xmax = total_duration;
    }

    let mut boundary_count = 0usize;
    let mut last_bnd = -1.0_f64;
    for i in 0..merged_phones.len().saturating_sub(1) {
        let t = merged_phones[i].xmax;
        if t <= 0.002 || t >= total_duration - 0.002 {
            continue;
        }
        if last_bnd >= 0.0 && t - last_bnd <= 0.001 {
            continue;
        }
        boundary_count += 1;
        last_bnd = t;
    }

    let seg_len = all_guide_segments.len();
    let target_guide = TargetGuide {
        segments: all_guide_segments,
        segment_count: Some(seg_len),
        boundary_count,
        summary: format!(
            "本题目标：切出 {seg_len} 个音段（共 {boundary_count} 条边界），静音与闭塞留空"
        ),
        rule_summary:
            "多语种混合句统一声道拼接：静音与清塞音闭塞留空，按音段顺序切出各语段辅音与元音边界"
                .to_string(),
    };

    let dominant_lang = compiled_spans[0].span.lang;

    Ok(CompileMultilingualResult {
        plan: SynthesisPlan {
            duration: total_duration,
            voice,
            f0_ref: unified_f0_ref,
            vt_scale: unified_plan_vt_scale,
            seed: base_seed,
            noise_floor_db: overrides.noise_floor_db.filter(|v| v.is_finite()),
            knots: dedup_knots,
            landmarks: all_landmarks,
            stop_closures: all_stop_closures,
            consonants: all_consonants,
            ..Default::default()
        },
        ground_truth: GroundTruth {
            duration: total_duration,
            syllables: full_syllables,
            phones: merged_phones,
            events: all_events,
            target_guide,
        },
        tokens: all_tokens,
        meta: CompileMultilingualMeta {
            lang: dominant_lang,
            voice,
            f0_ref: unified_f0_ref,
            vt_scale,
            speed,
            syllable_count: active_syllable_count,
            tone_sandhi: None,
            lexical_neutral_tone: None,
            devoicing: None,
            mora_count: None,
            has_lexical_tone: None,
            format: None,
        },
    })
}

/// Compile Mandarin, Japanese, English, universal tonal IPA/X-SAMPA, or inline code-switched text
/// into a unified [`CompileMultilingualResult`].
pub fn compile_multilingual_utterance(
    input: &str,
    overrides: Option<&MultilingualCompileOverrides>,
) -> Result<CompileMultilingualResult, String> {
    let default_ov = MultilingualCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);
    let req_lang = ov
        .lang
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();

    let is_auto_or_mix =
        req_lang.is_empty() || matches!(req_lang.as_str(), "auto" | "mix" | "mixed");

    if is_auto_or_mix && should_segment_as_mixed_string(input) {
        let spans = segment_code_switched_utterance(input);
        let distinct_langs: HashSet<PhoneticsLanguage> = spans.iter().map(|s| s.lang).collect();
        if spans.len() >= 2 && distinct_langs.len() >= 2 {
            return compile_mixed_language_utterance(&spans, ov);
        }
    }

    let lang = if is_auto_or_mix {
        detect_language(input, None)
    } else {
        normalize_language_code(&req_lang).unwrap_or(PhoneticsLanguage::Zh)
    };

    let mut effective_ov = ov.clone();
    if lang == PhoneticsLanguage::Ipa {
        let is_explicit_xsampa = matches!(req_lang.as_str(), "xsampa" | "x-sampa");
        if is_explicit_xsampa && effective_ov.format.is_none() {
            effective_ov.format = Some(IpaInputFormat::Xsampa);
        }
        if effective_ov.f0.is_none() {
            if let Some(f0_scale_val) = ov.f0_scale.filter(|v| v.is_finite()) {
                let prof = resolve_voice_profile(ov.voice.unwrap_or(PhoneticsVoice::Female));
                let scale = clamp_num(f0_scale_val, 0.7, 1.4, 1.0);
                let base_hz = if prof.gender == VoiceGender::Male {
                    132.0
                } else {
                    225.0
                };
                effective_ov.f0 = Some(base_hz * prof.f0_scale * scale);
            }
        }
    }

    compile_single_frontend(lang, input, &effective_ov)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fullwidth_normalization_preserves_inline_phonetic_spans() {
        assert!(should_segment_as_mixed_string("你好 ＡＰＩ"));
        assert!(should_segment_as_mixed_string("東京で ＡＰＩ を使う"));

        let spans = segment_code_switched_utterance("你好 ＡＰＩ １２３ －５");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(spans[0].text, "你好");
        assert_eq!(spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(spans[1].text, "API 123 -5");

        // Protected inline phonetic spans must remain untouched by fullwidth normalization.
        let ipa_spans = segment_code_switched_utterance("ＡＰＩ /tɕin˥/ ［test］");
        assert_eq!(ipa_spans[0].lang, PhoneticsLanguage::En);
        assert_eq!(ipa_spans[0].text, "API");
        assert_eq!(ipa_spans[1].lang, PhoneticsLanguage::Ipa);
        assert_eq!(ipa_spans[1].text, "/tɕin˥/");

        let untouched_ipa = segment_code_switched_utterance("Hello [pʰa １２３] ＡＰＩ");
        assert_eq!(untouched_ipa.len(), 3);
        assert_eq!(untouched_ipa[0].lang, PhoneticsLanguage::En);
        assert_eq!(untouched_ipa[0].text, "Hello");
        assert_eq!(untouched_ipa[1].lang, PhoneticsLanguage::Ipa);
        assert_eq!(untouched_ipa[1].text, "[pʰa １２３]");
        assert_eq!(untouched_ipa[2].lang, PhoneticsLanguage::En);
        assert_eq!(untouched_ipa[2].text, "API");
    }

    #[test]
    fn test_accented_latin_and_diacritic_pinyin_routing() {
        let cafe_spans = segment_code_switched_utterance("東京の café は naïve です");
        assert_eq!(cafe_spans.len(), 5);
        assert_eq!(cafe_spans[0].lang, PhoneticsLanguage::Ja);
        assert_eq!(cafe_spans[0].text, "東京の");
        assert_eq!(cafe_spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(cafe_spans[1].text, "café");
        assert_eq!(cafe_spans[2].lang, PhoneticsLanguage::Ja);
        assert_eq!(cafe_spans[2].text, "わ");
        assert_eq!(cafe_spans[3].lang, PhoneticsLanguage::En);
        assert_eq!(cafe_spans[3].text, "naïve");
        assert_eq!(cafe_spans[4].lang, PhoneticsLanguage::Ja);
        assert_eq!(cafe_spans[4].text, "です");
    }

    #[test]
    fn test_accented_latin_vs_diacritic_pinyin_exact() {
        let cafe_spans = segment_code_switched_utterance("在 café 喝咖啡");
        assert_eq!(cafe_spans.len(), 3);
        assert_eq!(cafe_spans[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(cafe_spans[0].text, "在");
        assert_eq!(cafe_spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(cafe_spans[1].text, "café");
        assert_eq!(cafe_spans[2].lang, PhoneticsLanguage::Zh);
        assert_eq!(cafe_spans[2].text, "喝咖啡");

        let naive_spans = segment_code_switched_utterance("これは naïve です");
        assert_eq!(naive_spans.len(), 3);
        assert_eq!(naive_spans[0].lang, PhoneticsLanguage::Ja);
        assert_eq!(naive_spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(naive_spans[1].text, "naïve");
        assert_eq!(naive_spans[2].lang, PhoneticsLanguage::Ja);

        // Diacritic Pinyin stays Zh and does not trigger false EN split.
        assert!(!should_segment_as_mixed_string("你好 nǐ hǎo"));
        let py_spans = segment_code_switched_utterance("nǐ hǎo, Hello");
        assert_eq!(py_spans.len(), 2);
        assert_eq!(py_spans[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(py_spans[0].text, "nǐ hǎo");
        assert_eq!(py_spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(py_spans[1].text, "Hello");

        let ja_py_spans = segment_code_switched_utterance("さくら nǐ hǎo");
        assert_eq!(ja_py_spans.len(), 2);
        assert_eq!(ja_py_spans[0].lang, PhoneticsLanguage::Ja);
        assert_eq!(ja_py_spans[0].text, "さくら");
        assert_eq!(ja_py_spans[1].lang, PhoneticsLanguage::Zh);
        assert_eq!(ja_py_spans[1].text, "nǐ hǎo");
    }

    #[test]
    fn test_currency_signed_numbers_and_exclamation_marks() {
        let scenario = "今日 I paid $100 at a café, temperature -5, ＡＰＩ!";
        assert!(should_segment_as_mixed_string(scenario));
        let spans = segment_code_switched_utterance(scenario);
        let joined: String = spans
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(joined.contains("$100"), "missing $100 in {spans:?}");
        assert!(joined.contains("café"), "missing café in {spans:?}");
        assert!(joined.contains("-5"), "missing -5 in {spans:?}");
        assert!(joined.contains("API!"), "missing API! in {spans:?}");

        // End-to-end compilation of the mixed scenario must succeed cleanly.
        let compiled = compile_multilingual_utterance(scenario, None)
            .expect("mixed scenario with currency/accented/signed/fullwidth/! should compile");
        assert!(compiled.plan.duration > 0.5);

        // Western currency affinity -> En even in CJK context
        assert!(should_segment_as_mixed_string("我花了 $100"));
        let usd = segment_code_switched_utterance("我花了 $100");
        assert_eq!(usd.len(), 2);
        assert_eq!(usd[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(usd[1].lang, PhoneticsLanguage::En);
        assert_eq!(usd[1].text, "$100");

        let eur_gbp = segment_code_switched_utterance("价格 €25.50 和 -£20");
        assert!(eur_gbp
            .iter()
            .any(|s| s.lang == PhoneticsLanguage::En && s.text == "€25.50"));
        assert!(eur_gbp
            .iter()
            .any(|s| s.lang == PhoneticsLanguage::En && s.text == "-£20"));

        // Yen/Yuan follows surrounding context
        let ja_yen = segment_code_switched_utterance("東京で ¥500 払った");
        assert_eq!(ja_yen.len(), 1);
        assert_eq!(ja_yen[0].lang, PhoneticsLanguage::Ja);
        assert!(ja_yen[0].text.contains("¥500"));

        let zh_yuan = segment_code_switched_utterance("花了 ￥500");
        assert_eq!(zh_yuan.len(), 1);
        assert_eq!(zh_yuan[0].lang, PhoneticsLanguage::Zh);
        assert!(zh_yuan[0].text.contains("￥500"));

        let en_yen = segment_code_switched_utterance("I paid ¥500 in Tokyo");
        assert_eq!(en_yen.len(), 1);
        assert_eq!(en_yen[0].lang, PhoneticsLanguage::En);
        assert!(en_yen[0].text.contains("¥500"));

        // Unicode minus sign U+2212 and negative percentages
        let minus_zh = segment_code_switched_utterance("今天温度 −5度, 下降 -10% Hello");
        assert_eq!(minus_zh[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(minus_zh[0].text, "今天温度−5度");
        assert_eq!(minus_zh[1].lang, PhoneticsLanguage::Zh);
        assert_eq!(minus_zh[1].text, "下降负百分之10");
        assert_eq!(minus_zh[2].lang, PhoneticsLanguage::En);
        assert_eq!(minus_zh[2].text, "Hello");

        // Preserve exclamation marks alongside question marks
        let exclam_zh = segment_code_switched_utterance("Hello 世界！");
        assert_eq!(exclam_zh[0].lang, PhoneticsLanguage::En);
        assert_eq!(exclam_zh[0].text, "Hello");
        assert_eq!(exclam_zh[1].lang, PhoneticsLanguage::Zh);
        assert_eq!(exclam_zh[1].text, "世界！");

        let exclam_en = segment_code_switched_utterance("你好 world!");
        assert_eq!(exclam_en[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(exclam_en[1].lang, PhoneticsLanguage::En);
        assert_eq!(exclam_en[1].text, "world!");

        let q_and_exclam = segment_code_switched_utterance("你好 really?!");
        assert_eq!(q_and_exclam[1].lang, PhoneticsLanguage::En);
        assert_eq!(q_and_exclam[1].text, "really?!");
    }

    #[test]
    fn test_compile_multilingual_utterance_auto_detects_when_none_or_mix() {
        let cases: &[(&str, PhoneticsLanguage)] = &[
            ("Hello world", PhoneticsLanguage::En),
            ("さくら", PhoneticsLanguage::Ja),
            ("你好世界", PhoneticsLanguage::Zh),
            ("/kʷɔːŋ˧˥/", PhoneticsLanguage::Ipa),
        ];

        for &(text, expected) in cases {
            let res_none = compile_multilingual_utterance(text, None)
                .unwrap_or_else(|e| panic!("compile({text:?}, None) failed: {e}"));
            assert_eq!(res_none.meta.lang, expected, "None override for {text:?}");

            for lang_opt in ["", "auto", "mix", "mixed"] {
                let ov = MultilingualCompileOverrides {
                    lang: Some(lang_opt.to_string()),
                    ..Default::default()
                };
                let res = compile_multilingual_utterance(text, Some(&ov))
                    .unwrap_or_else(|e| panic!("compile({text:?}, {lang_opt:?}) failed: {e}"));
                assert_eq!(
                    res.meta.lang, expected,
                    "lang={lang_opt:?} override for {text:?}"
                );
            }
        }
    }

    #[test]
    fn test_strictly_japanese_kanji_dominance() {
        let spans = segment_code_switched_utterance("東京駅 新幹線 Hello");
        assert_eq!(spans.len(), 2, "expected [Ja, En], got {spans:?}");
        assert_eq!(spans[0].lang, PhoneticsLanguage::Ja);
        assert!(spans[0].text.contains("東京駅"));
        assert!(spans[0].text.contains("新幹線"));
        assert_eq!(spans[1].lang, PhoneticsLanguage::En);
        assert_eq!(spans[1].text, "Hello");

        // Across clauses as well
        let multi_clause = segment_code_switched_utterance("東京駅, 新幹線, Hello");
        assert_eq!(multi_clause.len(), 3);
        assert_eq!(multi_clause[0].lang, PhoneticsLanguage::Ja);
        assert_eq!(multi_clause[0].text, "東京駅");
        assert_eq!(multi_clause[1].lang, PhoneticsLanguage::Ja);
        assert_eq!(multi_clause[1].text, "新幹線");
        assert_eq!(multi_clause[2].lang, PhoneticsLanguage::En);
        assert_eq!(multi_clause[2].text, "Hello");

        // Existing Mandarin-Japanese disambiguation must remain intact
        let zh_ja = segment_code_switched_utterance("今天去東京タワー");
        assert_eq!(zh_ja.len(), 2);
        assert_eq!(zh_ja[0].lang, PhoneticsLanguage::Zh);
        assert_eq!(zh_ja[0].text, "今天去");
        assert_eq!(zh_ja[1].lang, PhoneticsLanguage::Ja);
        assert_eq!(zh_ja[1].text, "東京タワー");
    }
}
