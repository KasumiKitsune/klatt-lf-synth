//! Japanese built-in Tokyo pitch-accent lexicon, Kanji normalizer, Bunsetsu splitter,
//! and pluggable runtime custom lexicon extension.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, RwLock};

pub use crate::lexicon_tables::{
    lookup_extended_kana_digraph, lookup_extended_kana_monograph, lookup_fallback_stem_accent,
    lookup_kana_digraph, lookup_kana_monograph, lookup_tokyo_accent_lexicon, EncliticParticleSpec,
    KanaTuple, RomajiTuple, TokyoAccentLexiconEntry, BOUNDARY_PARTICLES_AFTER_KANJI,
    BUILTIN_HIGH_FREQ_KANJI_FALLBACK, COMBINED_KANJI_FALLBACK_SORTED, ENCLITIC_PARTICLES_SORTED,
    EXTENDED_ROMAJI_CV_TABLE, FALLBACK_STEM_ACCENT_ENTRIES, KANJI_PHRASE_REPLACEMENTS,
    KANJI_PHRASE_REPLACEMENTS_SORTED, ROMAJI_CV_TABLE, TOKYO_ACCENT_LEXICON_ENTRIES,
};
use crate::types::JapaneseLexiconResult;

pub type JapaneseLexiconResolver = Arc<dyn Fn(&str) -> Option<JapaneseLexiconResult> + Send + Sync>;

#[derive(Default)]
struct CustomLexiconState {
    resolver: Option<JapaneseLexiconResolver>,
    entries: HashMap<String, JapaneseLexiconResult>,
}

fn lexicon_state() -> &'static RwLock<CustomLexiconState> {
    static STATE: OnceLock<RwLock<CustomLexiconState>> = OnceLock::new();
    STATE.get_or_init(|| RwLock::new(CustomLexiconState::default()))
}

/// Register a pluggable external Japanese lexicon / pitch-accent resolver.
pub fn register_japanese_lexicon<F>(resolver: F)
where
    F: Fn(&str) -> Option<JapaneseLexiconResult> + Send + Sync + 'static,
{
    if let Ok(mut guard) = lexicon_state().write() {
        guard.resolver = Some(Arc::new(resolver));
    }
}

/// Insert or update a single runtime custom lexicon word (`surface -> kana + optional accent`).
pub fn register_japanese_lexicon_entry(
    surface: impl Into<String>,
    result: impl Into<JapaneseLexiconResult>,
) {
    if let Ok(mut guard) = lexicon_state().write() {
        guard.entries.insert(surface.into(), result.into());
    }
}

/// Register multiple runtime custom lexicon entries at once.
pub fn register_japanese_lexicon_map<I, K, V>(entries: I)
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<JapaneseLexiconResult>,
{
    if let Ok(mut guard) = lexicon_state().write() {
        for (k, v) in entries {
            guard.entries.insert(k.into(), v.into());
        }
    }
}

/// Clear any registered external Japanese lexicon resolver and runtime custom entries.
pub fn clear_japanese_lexicon() {
    if let Ok(mut guard) = lexicon_state().write() {
        guard.resolver = None;
        guard.entries.clear();
    }
}

/// Retrieve the currently registered external Japanese lexicon resolver, if any.
pub fn get_japanese_lexicon() -> Option<JapaneseLexiconResolver> {
    lexicon_state().read().ok().and_then(|g| g.resolver.clone())
}

/// Returns `true` if either an external resolver callback or custom runtime entries are active.
pub fn has_japanese_lexicon() -> bool {
    lexicon_state()
        .read()
        .map(|g| g.resolver.is_some() || !g.entries.is_empty())
        .unwrap_or(false)
}

fn query_custom_lexicon(surface: &str) -> Option<JapaneseLexiconResult> {
    let (entry_hit, resolver) = {
        let guard = lexicon_state().read().ok()?;
        (guard.entries.get(surface).cloned(), guard.resolver.clone())
    };
    if entry_hit.is_some() {
        return entry_hit;
    }
    resolver.and_then(|f| f(surface))
}

/// Convert Katakana (`ァ..ヶ`, `ヴ`) to Hiragana while preserving `ー` (Chōonpu).
pub fn katakana_to_hiragana_preserve_choon(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == 'ヴ' {
            out.push('ゔ');
        } else {
            let code = ch as u32;
            if (0x30A1..=0x30F6).contains(&code) {
                if let Some(h) = char::from_u32(code - 0x60) {
                    out.push(h);
                } else {
                    out.push(ch);
                }
            } else {
                out.push(ch);
            }
        }
    }
    out
}

/// Exact ECMAScript `/\p{Script=Han}/u` character check (zero external regex dependency).
#[inline]
pub const fn is_japanese_kanji(c: char) -> bool {
    matches!(
        c as u32,
        0x2E80..=0x2E99
            | 0x2E9B..=0x2EF3
            | 0x2F00..=0x2FD5
            | 0x3005
            | 0x3007
            | 0x3021..=0x3029
            | 0x3038..=0x303B
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFA6D
            | 0xFA70..=0xFAD9
            | 0x16FE2..=0x16FE3
            | 0x16FF0..=0x16FF1
            | 0x20000..=0x2A6DF
            | 0x2A700..=0x2B739
            | 0x2B740..=0x2B81D
            | 0x2B820..=0x2CEA1
            | 0x2CEB0..=0x2EBE0
            | 0x2F800..=0x2FA1D
            | 0x30000..=0x3134A
            | 0x31350..=0x323AF
    )
}

#[inline]
pub fn contains_japanese_kanji(s: &str) -> bool {
    s.chars().any(is_japanese_kanji)
}

/// Explicit pitch-accent downstep / kernel markers (`'`, `’`, `↓`, `ꜜ`, `＼`, `˥`, `*`).
#[inline]
pub const fn is_accent_char(c: char) -> bool {
    matches!(c, '\'' | '’' | '↓' | 'ꜜ' | '＼' | '˥' | '*')
}

/// Explicit pitch-accent marker including Heiban `=`.
#[inline]
pub const fn is_explicit_accent_marker(c: char) -> bool {
    is_accent_char(c) || c == '='
}

#[inline]
pub fn contains_explicit_accent_marker(s: &str) -> bool {
    s.chars().any(is_explicit_accent_marker)
}

#[inline]
pub fn strip_explicit_accent_markers(s: &str) -> String {
    s.chars()
        .filter(|&c| !is_explicit_accent_marker(c))
        .collect()
}

#[inline]
pub const fn macron_to_vowel(c: char) -> Option<char> {
    match c {
        'ā' | 'â' | 'Ā' | 'Â' => Some('a'),
        'ī' | 'î' | 'Ī' | 'Î' => Some('i'),
        'ū' | 'û' | 'Ū' | 'Û' => Some('u'),
        'ē' | 'ê' | 'Ē' | 'Ê' => Some('e'),
        'ō' | 'ô' | 'Ō' | 'Ô' => Some('o'),
        _ => None,
    }
}

pub fn count_kana_moras(hira: &str) -> usize {
    let chars: Vec<char> = hira.chars().collect();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if i + 1 < chars.len() {
            let mut two = String::with_capacity(8);
            two.push(ch);
            two.push(chars[i + 1]);
            if lookup_extended_kana_digraph(&two).is_some() {
                count += 1;
                i += 2;
                continue;
            }
        }
        let mut one = [0u8; 4];
        let one_s = ch.encode_utf8(&mut one);
        if ch == 'っ' || ch == 'ん' || ch == 'ー' || lookup_extended_kana_monograph(one_s).is_some()
        {
            count += 1;
        }
        i += 1;
    }
    count
}

#[derive(Debug, Clone, Copy)]
pub struct BunsetsuResolution<'a> {
    pub stem_entry: Option<&'static TokyoAccentLexiconEntry>,
    pub stem_kana: &'a str,
    pub particle: Option<&'static EncliticParticleSpec>,
}

pub fn resolve_bunsetsu_stem_and_particle<'a>(clean_kana_key: &'a str) -> BunsetsuResolution<'a> {
    if let Some(direct) = lookup_tokyo_accent_lexicon(clean_kana_key) {
        return BunsetsuResolution {
            stem_entry: Some(direct),
            stem_kana: clean_kana_key,
            particle: None,
        };
    }
    let key_chars = clean_kana_key.chars().count();
    for p in ENCLITIC_PARTICLES_SORTED {
        let p_chars = p.kana.chars().count();
        if key_chars > p_chars && clean_kana_key.ends_with(p.kana) {
            let stem = &clean_kana_key[..clean_kana_key.len() - p.kana.len()];
            if let Some(stem_entry) = lookup_tokyo_accent_lexicon(stem) {
                if stem_entry.split.is_none() && !stem_entry.is_copula {
                    return BunsetsuResolution {
                        stem_entry: Some(stem_entry),
                        stem_kana: stem,
                        particle: Some(p),
                    };
                }
            }
        }
    }
    BunsetsuResolution {
        stem_entry: None,
        stem_kana: clean_kana_key,
        particle: None,
    }
}

pub fn resolve_extended_bunsetsu<'a>(clean_kana_key: &'a str) -> BunsetsuResolution<'a> {
    let base = resolve_bunsetsu_stem_and_particle(clean_kana_key);
    if base.stem_entry.is_some() {
        return base;
    }
    if let Some(direct_fb) = lookup_fallback_stem_accent(clean_kana_key) {
        return BunsetsuResolution {
            stem_entry: Some(direct_fb),
            stem_kana: clean_kana_key,
            particle: None,
        };
    }
    let key_chars = clean_kana_key.chars().count();
    for p in ENCLITIC_PARTICLES_SORTED {
        let p_chars = p.kana.chars().count();
        if key_chars > p_chars && clean_kana_key.ends_with(p.kana) {
            let stem = &clean_kana_key[..clean_kana_key.len() - p.kana.len()];
            let stem_entry =
                lookup_tokyo_accent_lexicon(stem).or_else(|| lookup_fallback_stem_accent(stem));
            if let Some(ent) = stem_entry {
                if ent.split.is_none() && !ent.is_copula {
                    return BunsetsuResolution {
                        stem_entry: Some(ent),
                        stem_kana: stem,
                        particle: Some(p),
                    };
                }
            }
        }
    }
    base
}

fn match_boundary_particle(rest: &str) -> Option<&'static str> {
    let hira = katakana_to_hiragana_preserve_choon(rest);
    BOUNDARY_PARTICLES_AFTER_KANJI
        .iter()
        .find(|&&p| hira.starts_with(p))
        .copied()
        .map(|v| v as _)
}

fn starts_with_content_word(s: &str, include_fallback: bool) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if is_japanese_kanji(first) {
        return true;
    }
    let rest_hira = strip_explicit_accent_markers(&katakana_to_hiragana_preserve_choon(s));
    let hira_chars: Vec<char> = rest_hira.chars().collect();
    if hira_chars.len() < 2 {
        return false;
    }
    for len in (2..=hira_chars.len().min(8)).rev() {
        let sub: String = hira_chars[..len].iter().collect();
        let ent = lookup_tokyo_accent_lexicon(&sub).or_else(|| {
            if include_fallback {
                lookup_fallback_stem_accent(&sub)
            } else {
                None
            }
        });
        if let Some(e) = ent {
            if !e.is_copula {
                return true;
            }
        }
    }
    false
}

fn is_romaji_clean_word(clean: &str) -> bool {
    !clean.is_empty()
        && clean
            .chars()
            .all(|c| c.is_ascii_alphabetic() || macron_to_vowel(c).is_some() || c == '-')
}

fn insert_accent_marker_into_kana(clean: &str, accent: i32) -> String {
    if accent == 0 {
        return format!("{clean}=");
    }
    if accent < 0 {
        return clean.to_string();
    }
    let accent_usize = accent as usize;

    if is_romaji_clean_word(clean) {
        let orig_chars: Vec<char> = clean.chars().collect();
        let lower_chars: Vec<char> = clean
            .chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect();
        let mut mora_end_offsets: Vec<usize> = Vec::new();
        let mut i = 0usize;
        while i < lower_chars.len() {
            let ch = lower_chars[i];
            if ch == '-' {
                mora_end_offsets.push(i + 1);
                i += 1;
                continue;
            }
            let mut norm_rest = String::with_capacity(8);
            let mut macron_at_pos = HashSet::new();
            for (offset, &c) in lower_chars[i..lower_chars.len().min(i + 6)]
                .iter()
                .enumerate()
            {
                if let Some(mac) = macron_to_vowel(c) {
                    macron_at_pos.insert(offset);
                    norm_rest.push(mac);
                } else {
                    norm_rest.push(c);
                }
            }
            let norm_bytes = norm_rest.as_bytes();
            let is_gem = norm_rest.starts_with("tch")
                || norm_rest.starts_with("cch")
                || (norm_bytes.len() >= 2
                    && norm_bytes[0] == norm_bytes[1]
                    && b"kstpzdgbcfhjv".contains(&norm_bytes[0]));
            if is_gem {
                mora_end_offsets.push(i + 1);
                i += 1;
                continue;
            }
            if ch == 'm'
                && i + 1 < lower_chars.len()
                && matches!(lower_chars[i + 1], 'b' | 'p' | 'm')
            {
                mora_end_offsets.push(i + 1);
                i += 1;
                continue;
            }
            if ch == 'n' {
                let next_ch = lower_chars.get(i + 1).copied();
                let next_norm = next_ch.and_then(|nc| macron_to_vowel(nc).or(Some(nc)));
                let before_vowel_or_y =
                    matches!(next_norm, Some('a' | 'i' | 'u' | 'e' | 'o' | 'y'));
                if !before_vowel_or_y {
                    mora_end_offsets.push(i + 1);
                    i += 1;
                    continue;
                }
            }
            let mut matched: Option<&RomajiTuple> = None;
            for entry in EXTENDED_ROMAJI_CV_TABLE {
                if norm_rest.starts_with(entry.0) {
                    matched = Some(entry);
                    break;
                }
            }
            if let Some(entry) = matched {
                let pat_len = entry.0.chars().count();
                let had_macron = macron_at_pos.contains(&(pat_len - 1));
                let end_pos = i + pat_len;
                mora_end_offsets.push(end_pos);
                if had_macron {
                    mora_end_offsets.push(end_pos);
                }
                i = end_pos;
            } else {
                i += 1;
            }
        }
        if mora_end_offsets.is_empty() {
            return clean.to_string();
        }
        let idx = accent_usize.min(mora_end_offsets.len()) - 1;
        let split_pos = mora_end_offsets[idx];
        let left: String = orig_chars[..split_pos].iter().collect();
        let right: String = orig_chars[split_pos..].iter().collect();
        return format!("{left}'{right}");
    }

    let orig_chars: Vec<char> = clean.chars().collect();
    let hira_chars: Vec<char> = katakana_to_hiragana_preserve_choon(clean).chars().collect();
    let mut mora_end_indices: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < hira_chars.len() {
        let ch = hira_chars[i];
        if i + 1 < hira_chars.len() {
            let mut two = String::with_capacity(8);
            two.push(ch);
            two.push(hira_chars[i + 1]);
            if lookup_extended_kana_digraph(&two).is_some() {
                mora_end_indices.push(i + 2);
                i += 2;
                continue;
            }
        }
        let mut one = [0u8; 4];
        let one_s = ch.encode_utf8(&mut one);
        if ch == 'っ' || ch == 'ん' || ch == 'ー' || lookup_extended_kana_monograph(one_s).is_some()
        {
            mora_end_indices.push(i + 1);
            i += 1;
            continue;
        }
        i += 1;
    }
    if mora_end_indices.is_empty() {
        return clean.to_string();
    }
    let target_idx = accent_usize.min(mora_end_indices.len()) - 1;
    let split_idx = mora_end_indices[target_idx];
    let left: String = orig_chars[..split_idx].iter().collect();
    let right: String = orig_chars[split_idx..].iter().collect();
    format!("{left}'{right}")
}

pub fn format_japanese_lexicon_result(result: &JapaneseLexiconResult) -> Option<String> {
    match result {
        JapaneseLexiconResult::Kana(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        JapaneseLexiconResult::Entry(entry) => {
            let raw_kana = entry.kana.trim();
            if raw_kana.is_empty() {
                return None;
            }
            match entry.accent {
                None => Some(raw_kana.to_string()),
                Some(acc) => {
                    let clean = strip_explicit_accent_markers(raw_kana);
                    if clean.is_empty() {
                        None
                    } else {
                        Some(insert_accent_marker_into_kana(&clean, acc))
                    }
                }
            }
        }
    }
}

fn tile_kanji_run_with_table(run_chars: &[char], table_sorted: &[(&str, &str)]) -> Option<String> {
    let n = run_chars.len();
    if n < 2 {
        return None;
    }
    let mut memo: HashMap<usize, Option<Vec<&str>>> = HashMap::new();
    fn dfs<'a>(
        idx: usize,
        run_chars: &[char],
        table_sorted: &[(&'a str, &'a str)],
        memo: &mut HashMap<usize, Option<Vec<&'a str>>>,
    ) -> Option<Vec<&'a str>> {
        if idx == run_chars.len() {
            return Some(Vec::new());
        }
        if let Some(cached) = memo.get(&idx) {
            return cached.clone();
        }
        for &(k, v) in table_sorted {
            let k_chars: Vec<char> = k.chars().collect();
            if k_chars.is_empty() || idx + k_chars.len() > run_chars.len() {
                continue;
            }
            if !k_chars.iter().all(|&c| is_japanese_kanji(c)) {
                continue;
            }
            if run_chars[idx..idx + k_chars.len()] != k_chars[..] {
                continue;
            }
            if let Some(rest) = dfs(idx + k_chars.len(), run_chars, table_sorted, memo) {
                let mut res = Vec::with_capacity(1 + rest.len());
                res.push(v);
                res.extend(rest);
                memo.insert(idx, Some(res.clone()));
                return Some(res);
            }
        }
        memo.insert(idx, None);
        None
    }
    let parts = dfs(0, run_chars, table_sorted, &mut memo)?;
    Some(parts.join(" "))
}

fn replace_kanji_with_table(
    src: &str,
    table_sorted: &[(&str, &str)],
    neutralize_odaka_before_no: bool,
    include_fallback_content_check: bool,
) -> String {
    if !contains_japanese_kanji(src) {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len() * 2);
    let mut pos = 0usize;

    while pos < chars.len() {
        let mut matched_rep: Option<String> = None;
        let mut matched_end = pos;

        for &(k, v) in table_sorted {
            let k_chars: Vec<char> = k.chars().collect();
            if pos + k_chars.len() > chars.len() {
                continue;
            }
            if chars[pos..pos + k_chars.len()] != k_chars[..] {
                continue;
            }
            let starts_with_kanji = k_chars
                .first()
                .copied()
                .map(is_japanese_kanji)
                .unwrap_or(false);
            let ends_with_kanji = k_chars
                .last()
                .copied()
                .map(is_japanese_kanji)
                .unwrap_or(false);
            let left_blocked = starts_with_kanji && pos > 0 && is_japanese_kanji(chars[pos - 1]);
            let right_blocked = ends_with_kanji
                && pos + k_chars.len() < chars.len()
                && is_japanese_kanji(chars[pos + k_chars.len()]);
            if !left_blocked && !right_blocked {
                matched_rep = Some(v.to_string());
                matched_end = pos + k_chars.len();
                break;
            }
        }

        if matched_rep.is_none()
            && is_japanese_kanji(chars[pos])
            && (pos == 0 || !is_japanese_kanji(chars[pos - 1]))
        {
            let mut run_end = pos + 1;
            while run_end < chars.len() && is_japanese_kanji(chars[run_end]) {
                run_end += 1;
            }
            if run_end - pos >= 2 {
                if let Some(tiled) = tile_kanji_run_with_table(&chars[pos..run_end], table_sorted) {
                    matched_rep = Some(tiled);
                    matched_end = run_end;
                }
            }
        }

        if let Some(mut rep) = matched_rep {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            let rest_str: String = chars[matched_end..].iter().collect();
            let part = match_boundary_particle(&rest_str);

            if neutralize_odaka_before_no
                && part == Some("の")
                && rep.chars().last().map(is_accent_char).unwrap_or(false)
            {
                let clean_stem =
                    strip_explicit_accent_markers(&katakana_to_hiragana_preserve_choon(&rep));
                if count_kana_moras(&clean_stem) >= 2 {
                    let mut rep_chars: Vec<char> = rep.chars().collect();
                    rep_chars.pop();
                    rep = rep_chars.into_iter().collect();
                    rep.push('=');
                }
            }

            out.push_str(&rep);
            pos = matched_end;

            if let Some(p) = part {
                let part_len = p.chars().count();
                let part_orig: String = chars[pos..pos + part_len].iter().collect();
                out.push_str(&part_orig);
                pos += part_len;
                let after_part_str: String = chars[pos..].iter().collect();
                if !after_part_str.is_empty()
                    && starts_with_content_word(&after_part_str, include_fallback_content_check)
                {
                    out.push(' ');
                }
            } else if pos < chars.len()
                && starts_with_content_word(&rest_str, include_fallback_content_check)
            {
                out.push(' ');
            }
        } else {
            out.push(chars[pos]);
            pos += 1;
        }
    }

    out
}

pub fn preprocess_kanji_and_splits(raw: &str) -> String {
    replace_kanji_with_table(raw, KANJI_PHRASE_REPLACEMENTS_SORTED, false, false)
}

pub fn apply_zero_dep_high_freq_kanji_fallback(chunk: &str) -> String {
    replace_kanji_with_table(chunk, COMBINED_KANJI_FALLBACK_SORTED, true, true)
}

fn segment_connected_kana_bunsetsu(clean_hira: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = clean_hira.chars().collect();
    let n = chars.len();
    if n < 5 {
        return None;
    }

    let mut memo: HashMap<usize, Option<Vec<String>>> = HashMap::new();

    fn solve(
        idx: usize,
        chars: &[char],
        memo: &mut HashMap<usize, Option<Vec<String>>>,
    ) -> Option<Vec<String>> {
        let n = chars.len();
        if idx == n {
            return Some(Vec::new());
        }
        if let Some(cached) = memo.get(&idx) {
            return cached.clone();
        }

        let max_stem_end = n.min(idx + 9);
        if max_stem_end >= idx + 2 {
            for stem_end in (idx + 2..=max_stem_end).rev() {
                let stem: String = chars[idx..stem_end].iter().collect();
                let Some(stem_ent) = lookup_tokyo_accent_lexicon(&stem) else {
                    continue;
                };
                if stem_ent.is_copula {
                    continue;
                }

                for p in ENCLITIC_PARTICLES_SORTED {
                    let p_len = p.kana.chars().count();
                    let p_end = stem_end + p_len;
                    if p_end <= n {
                        let tail_sub: String = chars[stem_end..p_end].iter().collect();
                        if tail_sub == p.kana {
                            if let Some(rest) = solve(p_end, chars, memo) {
                                let head: String = chars[idx..p_end].iter().collect();
                                let mut res = Vec::with_capacity(1 + rest.len());
                                res.push(head);
                                res.extend(rest);
                                memo.insert(idx, Some(res.clone()));
                                return Some(res);
                            }
                        }
                    }
                }

                if let Some(rest) = solve(stem_end, chars, memo) {
                    let mut res = Vec::with_capacity(1 + rest.len());
                    res.push(stem);
                    res.extend(rest);
                    memo.insert(idx, Some(res.clone()));
                    return Some(res);
                }
            }
        }

        memo.insert(idx, None);
        None
    }

    let parts = solve(0, &chars, &mut memo)?;
    if parts.len() >= 2 {
        Some(parts)
    } else {
        None
    }
}

pub fn expand_known_connected_phrases(word: &str) -> Vec<String> {
    let clean_hira = strip_explicit_accent_markers(&katakana_to_hiragana_preserve_choon(word));
    let entry = lookup_tokyo_accent_lexicon(&clean_hira);
    let has_explicit = contains_explicit_accent_marker(word);
    if let Some(ent) = entry {
        if let Some(split) = ent.split {
            if !has_explicit {
                return split.iter().map(|s| (*s).to_string()).collect();
            }
        }
    }
    if !has_explicit && entry.is_none() {
        let single_bunsetsu = resolve_bunsetsu_stem_and_particle(&clean_hira);
        if single_bunsetsu.stem_entry.is_some() {
            return vec![word.to_string()];
        }
        let is_pure_hira_choon = !clean_hira.is_empty()
            && clean_hira
                .chars()
                .all(|c| ('\u{3041}'..='\u{3093}').contains(&c) || c == 'ー');
        if is_pure_hira_choon {
            if let Some(segmented) = segment_connected_kana_bunsetsu(&clean_hira) {
                return segmented;
            }
        }
    }
    vec![word.to_string()]
}

pub fn check_no_unsupported_kanji(text: &str) -> Result<(), String> {
    let mut seen = Vec::new();
    for ch in text.chars() {
        if is_japanese_kanji(ch) && !seen.contains(&ch) {
            seen.push(ch);
            if seen.len() >= 4 {
                break;
            }
        }
    }
    if !seen.is_empty() {
        let joined = seen
            .into_iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("”“");
        return Err(format!(
            "暂不支持该日语汉字（如“{joined}”），请改用平假名、片假名或罗马音输入。"
        ));
    }
    Ok(())
}

pub fn resolve_surface_chunk_to_sub_words(chunk: &str) -> Result<Vec<String>, String> {
    if !has_japanese_lexicon() {
        let prepped = preprocess_kanji_and_splits(chunk);
        check_no_unsupported_kanji(&prepped)?;
        let mut out = Vec::new();
        for piece in prepped.split_whitespace() {
            if !piece.is_empty() {
                out.extend(expand_known_connected_phrases(piece));
            }
        }
        return Ok(out);
    }

    if !contains_explicit_accent_marker(chunk) {
        if let Some(direct_res) = query_custom_lexicon(chunk) {
            if let Some(formatted) = format_japanese_lexicon_result(&direct_res) {
                let prepped = if contains_japanese_kanji(&formatted) {
                    preprocess_kanji_and_splits(&formatted)
                } else {
                    formatted
                };
                check_no_unsupported_kanji(&prepped)?;
                return Ok(prepped
                    .split_whitespace()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect());
            }
        }
    }

    if !contains_japanese_kanji(chunk) {
        let prepped = preprocess_kanji_and_splits(chunk);
        check_no_unsupported_kanji(&prepped)?;
        let mut out = Vec::new();
        for piece in prepped.split_whitespace() {
            if !piece.is_empty() {
                out.extend(expand_known_connected_phrases(piece));
            }
        }
        return Ok(out);
    }

    let has_callback = get_japanese_lexicon().is_some();
    let fallback_kanji_table = if has_callback {
        KANJI_PHRASE_REPLACEMENTS_SORTED
    } else {
        COMBINED_KANJI_FALLBACK_SORTED
    };

    let chars: Vec<char> = chunk.chars().collect();
    let chunk_has_explicit = contains_explicit_accent_marker(chunk);
    let mut assembled = String::with_capacity(chunk.len() * 2);
    let mut pos = 0usize;

    while pos < chars.len() {
        let mut matched_text: Option<String> = None;
        let mut matched_end = pos;

        for end in (pos + 1..=chars.len()).rev() {
            if pos == 0 && end == chars.len() && !chunk_has_explicit {
                continue;
            }
            let candidate: String = chars[pos..end].iter().collect();
            if !contains_japanese_kanji(&candidate) || contains_explicit_accent_marker(&candidate) {
                continue;
            }
            if let Some(ext_res) = query_custom_lexicon(&candidate) {
                if let Some(formatted) = format_japanese_lexicon_result(&ext_res) {
                    matched_text = Some(formatted);
                    matched_end = end;
                    break;
                }
            }
        }

        if matched_text.is_none() && is_japanese_kanji(chars[pos]) {
            for &(k, v) in fallback_kanji_table {
                let k_chars: Vec<char> = k.chars().collect();
                if pos + k_chars.len() > chars.len() {
                    continue;
                }
                if chars[pos..pos + k_chars.len()] != k_chars[..] {
                    continue;
                }
                let starts_with_kanji = k_chars
                    .first()
                    .copied()
                    .map(is_japanese_kanji)
                    .unwrap_or(false);
                let ends_with_kanji = k_chars
                    .last()
                    .copied()
                    .map(is_japanese_kanji)
                    .unwrap_or(false);
                let left_blocked =
                    starts_with_kanji && pos > 0 && is_japanese_kanji(chars[pos - 1]);
                let right_blocked = ends_with_kanji
                    && pos + k_chars.len() < chars.len()
                    && is_japanese_kanji(chars[pos + k_chars.len()]);
                if !left_blocked && !right_blocked {
                    matched_text = Some(v.to_string());
                    matched_end = pos + k_chars.len();
                    break;
                }
            }
        }

        if let Some(text) = matched_text {
            if !assembled.is_empty() && !assembled.ends_with(' ') {
                assembled.push(' ');
            }
            assembled.push_str(&text);
            pos = matched_end;

            let rest_str: String = chars[pos..].iter().collect();
            if let Some(part) = match_boundary_particle(&rest_str) {
                let part_len = part.chars().count();
                let part_orig: String = chars[pos..pos + part_len].iter().collect();
                assembled.push_str(&part_orig);
                pos += part_len;
                let after_part_str: String = chars[pos..].iter().collect();
                if !after_part_str.is_empty() && starts_with_content_word(&after_part_str, false) {
                    assembled.push(' ');
                }
            } else if pos < chars.len() && starts_with_content_word(&rest_str, false) {
                assembled.push(' ');
            }
        } else {
            assembled.push(chars[pos]);
            pos += 1;
        }
    }

    check_no_unsupported_kanji(&assembled)?;
    let mut out = Vec::new();
    for piece in assembled.split_whitespace() {
        if !piece.is_empty() {
            out.extend(expand_known_connected_phrases(piece));
        }
    }
    Ok(out)
}
