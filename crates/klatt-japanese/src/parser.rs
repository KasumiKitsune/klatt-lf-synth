//! Hiragana, Katakana, Hepburn/Kunrei Romaji & Kanji Mora Parser,
//! 4-Way Moraic Nasal Allophony, Catathesis & High-Vowel Devoicing Annotator.

use std::collections::HashSet;

use crate::analyzer;
use crate::lexicon::{
    apply_zero_dep_high_freq_kanji_fallback, contains_explicit_accent_marker,
    contains_japanese_kanji, count_kana_moras, get_japanese_lexicon, has_japanese_lexicon,
    is_accent_char, is_explicit_accent_marker, is_japanese_kanji,
    katakana_to_hiragana_preserve_choon, lookup_extended_kana_digraph,
    lookup_extended_kana_monograph, lookup_fallback_stem_accent, lookup_tokyo_accent_lexicon,
    macron_to_vowel, resolve_extended_bunsetsu, resolve_surface_chunk_to_sub_words, RomajiTuple,
    EXTENDED_ROMAJI_CV_TABLE,
};
use crate::types::{
    JapanesePauseToken, JapanesePitchLabel, JapaneseSyllableToken, JapaneseUnitType,
    MoraicNasalAllophone, ParsedJapaneseToken,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawMoraKind {
    Cv,
    Q,
    N,
    R,
}

#[derive(Debug, Clone)]
struct RawMora {
    kind: RawMoraKind,
    cons: String,
    vowel: String,
    kana: String,
    romaji: String,
    accent_after: bool,
}

pub const VOICELESS_OBSTRUENTS: &[&str] = &[
    "p", "pj", "t", "k", "kj", "ts", "tɕ", "s", "ɕ", "ç", "ɸ", "h",
];

#[inline]
pub fn is_voiceless_obstruent(cons: &str) -> bool {
    matches!(
        cons,
        "p" | "pj" | "t" | "k" | "kj" | "ts" | "tɕ" | "s" | "ɕ" | "ç" | "ɸ" | "h"
    )
}

pub fn normalize_decomposed_vu(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if i + 1 < chars.len() && (chars[i + 1] == '\u{3099}' || chars[i + 1] == '゛') {
            if ch == 'ウ' {
                out.push('ヴ');
                i += 2;
                continue;
            } else if ch == 'う' {
                out.push('ゔ');
                i += 2;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

#[inline]
pub const fn is_japanese_syllable_token(tok: &ParsedJapaneseToken) -> bool {
    tok.is_syllable()
}

#[inline]
pub const fn is_japanese_pause_token(tok: &ParsedJapaneseToken) -> bool {
    tok.is_pause()
}

fn is_ascii_romaji_word(w: &str) -> bool {
    !w.is_empty()
        && w.chars().all(|c| {
            c.is_ascii_alphabetic()
                || macron_to_vowel(c).is_some()
                || is_accent_char(c)
                || c == '-'
                || c == '='
        })
}

fn had_marker_immediately_before_trailing_char(raw_word: &str, trailing: char) -> bool {
    let trimmed = raw_word.trim_end();
    if !trimmed.ends_with(trailing) {
        return false;
    }
    let prefix = &trimmed[..trimmed.len() - trailing.len_utf8()];
    prefix
        .chars()
        .last()
        .map(is_explicit_accent_marker)
        .unwrap_or(false)
}

fn is_katakana_char(c: char) -> bool {
    ('\u{30A1}'..='\u{30F6}').contains(&c) || c == 'ー' || c == 'ヴ'
}

fn has_katakana_stem_before_trailing_hiragana(w_slice: &str, trailing: char) -> bool {
    let Some(prefix) = w_slice.strip_suffix(trailing) else {
        return false;
    };
    let clean_prefix: String = prefix
        .chars()
        .filter(|&c| !is_explicit_accent_marker(c))
        .collect();
    !clean_prefix.is_empty() && clean_prefix.chars().all(is_katakana_char)
}

fn is_pure_katakana_word(w_slice: &str) -> bool {
    let mut has_kata = false;
    for c in w_slice.chars() {
        if is_explicit_accent_marker(c) {
            continue;
        }
        if is_katakana_char(c) {
            has_kata = true;
        } else {
            return false;
        }
    }
    has_kata
}

fn should_block_ortho_long_vowel_merge(clean_kana_key: &str, rm_kana: &str) -> bool {
    if rm_kana == "を" {
        return true;
    }
    matches!(
        clean_kana_key,
        "おもう"
            | "おう"
            | "とう"
            | "そう"
            | "ひろう"
            | "かよう"
            | "まよう"
            | "うたう"
            | "けいと"
            | "めいしゃ"
    ) || clean_kana_key.ends_with("おもう")
        || clean_kana_key.starts_with("けいと")
        || clean_kana_key.starts_with("めいしゃ")
}

pub fn parse_word_to_moras(raw_word: &str) -> Vec<JapaneseSyllableToken> {
    let norm_raw = normalize_decomposed_vu(raw_word.trim());
    if norm_raw.is_empty() {
        return Vec::new();
    }

    if contains_japanese_kanji(&norm_raw)
        && !contains_explicit_accent_marker(&norm_raw)
        && !has_japanese_lexicon()
        && analyzer::has_japanese_dict()
    {
        if let Some(Ok(toks)) = analyzer::analyze_sequence_with_jpreprocess(&norm_raw) {
            let syls: Vec<JapaneseSyllableToken> = toks
                .into_iter()
                .filter_map(|t| match t {
                    ParsedJapaneseToken::Syllable(s) => Some(s),
                    ParsedJapaneseToken::Pause(_) => None,
                })
                .collect();
            if !syls.is_empty() {
                return syls;
            }
        }
    }

    let mut force_heiban = false;
    let w_slice = if let Some(stripped) = norm_raw.strip_suffix('=') {
        force_heiban = true;
        stripped
    } else {
        norm_raw.as_str()
    };
    if w_slice.is_empty() {
        return Vec::new();
    }

    let is_ascii_word = is_ascii_romaji_word(w_slice);
    let had_heiban_eq_before_trailing_ha = !is_ascii_word && w_slice.ends_with("=は");
    let had_heiban_eq_before_trailing_he = !is_ascii_word && w_slice.ends_with("=へ");
    let had_marker_before_trailing_ha = !is_ascii_word
        && w_slice.ends_with('は')
        && had_marker_immediately_before_trailing_char(raw_word, 'は');
    let had_marker_before_trailing_he = !is_ascii_word
        && w_slice.ends_with('へ')
        && had_marker_immediately_before_trailing_char(raw_word, 'へ');
    let kata_plus_ha = !is_ascii_word && has_katakana_stem_before_trailing_hiragana(w_slice, 'は');
    let kata_plus_he = !is_ascii_word && has_katakana_stem_before_trailing_hiragana(w_slice, 'へ');
    let is_katakana_loanword = !is_ascii_word && is_pure_katakana_word(w_slice);

    let mut raw_moras: Vec<RawMora> = Vec::new();

    if is_ascii_word {
        let lower_chars: Vec<char> = w_slice
            .chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect();
        let mut i = 0usize;
        while i < lower_chars.len() {
            let ch = lower_chars[i];
            if ch == '=' {
                force_heiban = true;
                i += 1;
                continue;
            }
            if ch == '-' {
                if let Some(last) = raw_moras.last() {
                    if !last.vowel.is_empty() {
                        raw_moras.push(RawMora {
                            kind: RawMoraKind::R,
                            cons: String::new(),
                            vowel: String::new(),
                            kana: "ー".to_string(),
                            romaji: "ー".to_string(),
                            accent_after: false,
                        });
                    }
                }
                i += 1;
                continue;
            }
            if is_accent_char(ch) {
                if let Some(last) = raw_moras.last_mut() {
                    last.accent_after = true;
                }
                i += 1;
                continue;
            }

            let mut norm_rest = String::with_capacity(8);
            let mut macron_at_pos: HashSet<usize> = HashSet::new();
            for &c in &lower_chars[i..lower_chars.len().min(i + 6)] {
                if let Some(mac) = macron_to_vowel(c) {
                    macron_at_pos.insert(norm_rest.chars().count());
                    norm_rest.push(mac);
                } else {
                    norm_rest.push(c);
                }
            }

            let norm_chars: Vec<char> = norm_rest.chars().collect();
            let is_gem = norm_rest.starts_with("tch")
                || norm_rest.starts_with("cch")
                || (norm_chars.len() >= 2
                    && norm_chars[0] == norm_chars[1]
                    && "kstpzdgbcfhjv".contains(norm_chars[0]));
            if is_gem {
                raw_moras.push(RawMora {
                    kind: RawMoraKind::Q,
                    cons: String::new(),
                    vowel: String::new(),
                    kana: "っ".to_string(),
                    romaji: "Q".to_string(),
                    accent_after: false,
                });
                i += 1;
                continue;
            }

            if ch == 'm'
                && i + 1 < lower_chars.len()
                && matches!(lower_chars[i + 1], 'b' | 'p' | 'm')
            {
                raw_moras.push(RawMora {
                    kind: RawMoraKind::N,
                    cons: String::new(),
                    vowel: String::new(),
                    kana: "ん".to_string(),
                    romaji: "n".to_string(),
                    accent_after: false,
                });
                i += 1;
                continue;
            }

            if ch == 'n' {
                let next_ch = lower_chars.get(i + 1).copied();
                match next_ch {
                    None => {
                        raw_moras.push(RawMora {
                            kind: RawMoraKind::N,
                            cons: String::new(),
                            vowel: String::new(),
                            kana: "ん".to_string(),
                            romaji: "n".to_string(),
                            accent_after: false,
                        });
                        i += 1;
                        continue;
                    }
                    Some(nc) if is_accent_char(nc) => {
                        let after_tick = lower_chars.get(i + 2).copied();
                        let after_norm = after_tick.map(|c| macron_to_vowel(c).unwrap_or(c));
                        let is_disambiguator =
                            matches!(after_norm, Some('a' | 'i' | 'u' | 'e' | 'o' | 'y'));
                        raw_moras.push(RawMora {
                            kind: RawMoraKind::N,
                            cons: String::new(),
                            vowel: String::new(),
                            kana: "ん".to_string(),
                            romaji: "n".to_string(),
                            accent_after: !is_disambiguator,
                        });
                        i += 2;
                        continue;
                    }
                    Some(nc) => {
                        let next_norm = macron_to_vowel(nc).unwrap_or(nc);
                        if !matches!(next_norm, 'a' | 'i' | 'u' | 'e' | 'o' | 'y') {
                            raw_moras.push(RawMora {
                                kind: RawMoraKind::N,
                                cons: String::new(),
                                vowel: String::new(),
                                kana: "ん".to_string(),
                                romaji: "n".to_string(),
                                accent_after: false,
                            });
                            i += 1;
                            continue;
                        }
                    }
                }
            }

            let mut matched: Option<&RomajiTuple> = None;
            for entry in EXTENDED_ROMAJI_CV_TABLE {
                if norm_rest.starts_with(entry.0) {
                    matched = Some(entry);
                    break;
                }
            }
            if let Some(&(pat, cons, vowel, kana, rom)) = matched {
                let pat_len = pat.chars().count();
                let had_macron = macron_at_pos.contains(&(pat_len - 1));
                i += pat_len;
                let mut accent_on_first = false;
                while i < lower_chars.len() && is_accent_char(lower_chars[i]) {
                    accent_on_first = true;
                    i += 1;
                }
                raw_moras.push(RawMora {
                    kind: RawMoraKind::Cv,
                    cons: cons.to_string(),
                    vowel: vowel.to_string(),
                    kana: kana.to_string(),
                    romaji: if rom.is_empty() {
                        pat.to_string()
                    } else {
                        rom.to_string()
                    },
                    accent_after: accent_on_first,
                });
                if had_macron {
                    raw_moras.push(RawMora {
                        kind: RawMoraKind::R,
                        cons: String::new(),
                        vowel: String::new(),
                        kana: "ー".to_string(),
                        romaji: vowel.to_string(),
                        accent_after: false,
                    });
                }
            } else {
                i += 1;
            }
        }
    } else {
        let orig_chars: Vec<char> = w_slice.chars().collect();
        let hira_str = katakana_to_hiragana_preserve_choon(w_slice);
        let hira_chars: Vec<char> = hira_str.chars().collect();
        let mut i = 0usize;
        while i < hira_chars.len() {
            let ch = hira_chars[i];
            if ch == '=' {
                force_heiban = true;
                i += 1;
                continue;
            }
            if is_accent_char(ch) {
                if let Some(last) = raw_moras.last_mut() {
                    last.accent_after = true;
                }
                i += 1;
                continue;
            }
            if ch == 'っ' {
                let disp = orig_chars.get(i).copied().unwrap_or('っ').to_string();
                raw_moras.push(RawMora {
                    kind: RawMoraKind::Q,
                    cons: String::new(),
                    vowel: String::new(),
                    kana: disp,
                    romaji: "Q".to_string(),
                    accent_after: false,
                });
                i += 1;
                continue;
            }
            if ch == 'ん' {
                let disp = orig_chars.get(i).copied().unwrap_or('ん').to_string();
                i += 1;
                let mut acc = false;
                while i < hira_chars.len() && is_accent_char(hira_chars[i]) {
                    acc = true;
                    i += 1;
                }
                raw_moras.push(RawMora {
                    kind: RawMoraKind::N,
                    cons: String::new(),
                    vowel: String::new(),
                    kana: disp,
                    romaji: "n".to_string(),
                    accent_after: acc,
                });
                continue;
            }
            if ch == 'ー' {
                i += 1;
                let mut acc = false;
                while i < hira_chars.len() && is_accent_char(hira_chars[i]) {
                    acc = true;
                    i += 1;
                }
                raw_moras.push(RawMora {
                    kind: RawMoraKind::R,
                    cons: String::new(),
                    vowel: String::new(),
                    kana: "ー".to_string(),
                    romaji: "ー".to_string(),
                    accent_after: acc,
                });
                continue;
            }

            if i + 1 < hira_chars.len() {
                let mut two = String::with_capacity(8);
                two.push(ch);
                two.push(hira_chars[i + 1]);
                if let Some((cons, vowel, rom)) = lookup_extended_kana_digraph(&two) {
                    let mut disp = String::with_capacity(8);
                    if let Some(&c0) = orig_chars.get(i) {
                        disp.push(c0);
                    }
                    if let Some(&c1) = orig_chars.get(i + 1) {
                        disp.push(c1);
                    }
                    i += 2;
                    let mut acc = false;
                    while i < hira_chars.len() && is_accent_char(hira_chars[i]) {
                        acc = true;
                        i += 1;
                    }
                    raw_moras.push(RawMora {
                        kind: RawMoraKind::Cv,
                        cons: cons.to_string(),
                        vowel: vowel.to_string(),
                        kana: disp,
                        romaji: rom.to_string(),
                        accent_after: acc,
                    });
                    continue;
                }
            }

            let mut one = [0u8; 4];
            let one_s = ch.encode_utf8(&mut one);
            if let Some((cons, vowel, rom)) = lookup_extended_kana_monograph(one_s) {
                let disp = orig_chars.get(i).copied().unwrap_or(ch).to_string();
                i += 1;
                let mut acc = false;
                while i < hira_chars.len() && is_accent_char(hira_chars[i]) {
                    acc = true;
                    i += 1;
                }
                raw_moras.push(RawMora {
                    kind: RawMoraKind::Cv,
                    cons: cons.to_string(),
                    vowel: vowel.to_string(),
                    kana: disp,
                    romaji: rom.to_string(),
                    accent_after: acc,
                });
                continue;
            }

            i += 1;
        }
    }

    if raw_moras.is_empty() {
        return Vec::new();
    }

    let joined_kana: String = raw_moras.iter().map(|m| m.kana.as_str()).collect();
    let clean_kana_key = katakana_to_hiragana_preserve_choon(&joined_kana);
    let direct_lex_entry = lookup_tokyo_accent_lexicon(&clean_kana_key).or_else(|| {
        if get_japanese_lexicon().is_none() {
            lookup_fallback_stem_accent(&clean_kana_key)
        } else {
            None
        }
    });
    let bunsetsu = resolve_extended_bunsetsu(&clean_kana_key);

    let is_compound_he_wa = bunsetsu.particle.map(|p| p.kana == "へは").unwrap_or(false)
        || (direct_lex_entry.is_none() && raw_moras.len() >= 3 && clean_kana_key.ends_with("へは"));

    let should_read_final_wa = direct_lex_entry.map(|e| e.final_wa).unwrap_or(false)
        || bunsetsu.particle.map(|p| p.final_wa).unwrap_or(false)
        || is_compound_he_wa
        || kata_plus_ha
        || had_heiban_eq_before_trailing_ha
        || (direct_lex_entry.is_none() && had_marker_before_trailing_ha)
        || (direct_lex_entry.is_none()
            && raw_moras.len() >= 4
            && (clean_kana_key.ends_with("には")
                || clean_kana_key.ends_with("では")
                || clean_kana_key.ends_with("とは")
                || clean_kana_key.ends_with("からは")
                || clean_kana_key.ends_with("までは")));
    if should_read_final_wa {
        if let Some(last_m) = raw_moras.last_mut() {
            if last_m.kind == RawMoraKind::Cv && last_m.cons == "h" && last_m.vowel == "a" {
                last_m.cons = "w".to_string();
                last_m.romaji = "wa".to_string();
            }
        }
    }

    if is_compound_he_wa && raw_moras.len() >= 2 {
        let penult_idx = raw_moras.len() - 2;
        let penult = &mut raw_moras[penult_idx];
        if penult.kind == RawMoraKind::Cv && penult.cons == "h" && penult.vowel == "e" {
            penult.cons = "zero".to_string();
            penult.romaji = "e".to_string();
        }
    }

    let should_read_final_e = direct_lex_entry.map(|e| e.final_e).unwrap_or(false)
        || (bunsetsu.particle.map(|p| p.final_e).unwrap_or(false) && !is_compound_he_wa)
        || kata_plus_he
        || had_heiban_eq_before_trailing_he
        || (direct_lex_entry.is_none() && had_marker_before_trailing_he);
    if should_read_final_e {
        if let Some(last_m) = raw_moras.last_mut() {
            if last_m.kind == RawMoraKind::Cv && last_m.cons == "h" && last_m.vowel == "e" {
                last_m.cons = "zero".to_string();
                last_m.romaji = "e".to_string();
            }
        }
    }

    let explicit_accent = raw_moras
        .iter()
        .position(|m| m.accent_after)
        .map(|idx| idx + 1);

    let total_moras = raw_moras.len();
    let accent_kernel: usize = if force_heiban {
        if bunsetsu.particle.map(|p| p.copula).unwrap_or(false) {
            let stem_moras = count_kana_moras(bunsetsu.stem_kana);
            stem_moras + 1
        } else {
            0
        }
    } else if let Some(exp) = explicit_accent {
        exp
    } else if let Some(acc) = direct_lex_entry.and_then(|e| e.accent) {
        acc
    } else if let Some(stem_acc) = bunsetsu.stem_entry.and_then(|e| e.accent) {
        let stem_moras = count_kana_moras(bunsetsu.stem_kana);
        if bunsetsu.particle.map(|p| p.copula).unwrap_or(false) {
            if stem_acc == 0 {
                stem_moras + 1
            } else {
                stem_acc
            }
        } else if bunsetsu.particle.map(|p| p.flatten_odaka).unwrap_or(false)
            && stem_moras >= 2
            && stem_acc == stem_moras
        {
            0
        } else {
            stem_acc
        }
    } else if (is_katakana_loanword || kata_plus_ha || kata_plus_he) && total_moras >= 3 {
        // Standard Tokyo loanword antepenultimate (-3 mora) default accent rule,
        // shifting left when the target mora is a non-syllabic special mora (`ー/っ/ん`).
        let stem_moras = if kata_plus_ha || kata_plus_he {
            total_moras.saturating_sub(1)
        } else {
            total_moras
        };
        if stem_moras >= 3 {
            let mut pos_1 = stem_moras - 2;
            while pos_1 > 1 {
                let m = &raw_moras[pos_1 - 1];
                let is_special = !matches!(m.kind, RawMoraKind::Cv);
                let is_devoiceable_high = matches!(m.kind, RawMoraKind::Cv)
                    && (m.vowel == "i" || m.vowel == "u")
                    && is_voiceless_obstruent(&m.cons)
                    && raw_moras
                        .get(pos_1)
                        .map(|nm| {
                            matches!(nm.kind, RawMoraKind::Cv) && is_voiceless_obstruent(&nm.cons)
                        })
                        .unwrap_or(false);
                if is_special || is_devoiceable_high {
                    pos_1 -= 1;
                } else {
                    break;
                }
            }
            pos_1
        } else {
            1
        }
    } else {
        0
    };

    let mut mora_pitches = Vec::with_capacity(total_moras);
    for m_idx in 0..total_moras {
        let pos = m_idx + 1;
        let lbl = if total_moras == 1 {
            if accent_kernel == 1 {
                JapanesePitchLabel::HStar
            } else {
                JapanesePitchLabel::H
            }
        } else if accent_kernel == 1 {
            if pos == 1 {
                JapanesePitchLabel::HStar
            } else {
                JapanesePitchLabel::L
            }
        } else if accent_kernel == 0 {
            if pos == 1 {
                JapanesePitchLabel::L
            } else {
                JapanesePitchLabel::H
            }
        } else if pos == 1 {
            JapanesePitchLabel::L
        } else if pos < accent_kernel {
            JapanesePitchLabel::H
        } else if pos == accent_kernel {
            JapanesePitchLabel::HStar
        } else {
            JapanesePitchLabel::L
        };
        mora_pitches.push(lbl);
    }

    let mut syllables: Vec<JapaneseSyllableToken> = Vec::new();
    let mut pending_geminate = false;
    let mut pending_gem_pitch: Option<JapanesePitchLabel> = None;
    let mut pending_gem_kana = String::new();

    for (idx, rm) in raw_moras.into_iter().enumerate() {
        let m_pitch = mora_pitches[idx];

        match rm.kind {
            RawMoraKind::Q => {
                pending_geminate = true;
                pending_gem_pitch = Some(m_pitch);
                pending_gem_kana.push_str(&rm.kana);
            }
            RawMoraKind::R => {
                if let Some(prev) = syllables.last_mut() {
                    if prev.unit_type == JapaneseUnitType::Cv {
                        prev.long = true;
                        prev.mora_count += 1;
                        prev.mora_pitches.push(m_pitch);
                        prev.kana.push_str(&rm.kana);
                        prev.romaji.push_str(&prev.vowel.clone());
                        if m_pitch == JapanesePitchLabel::HStar {
                            prev.accented_mora_offset = (prev.mora_pitches.len() - 1) as i32;
                        }
                    }
                }
            }
            RawMoraKind::N => {
                syllables.push(JapaneseSyllableToken {
                    unit_type: JapaneseUnitType::N,
                    cons: "N".to_string(),
                    vowel: String::new(),
                    kana: rm.kana,
                    romaji: "n".to_string(),
                    geminate: false,
                    long: false,
                    glottal_cut: false,
                    mora_count: 1,
                    word_moras: total_moras,
                    word_accent: accent_kernel,
                    mora_pitches: vec![m_pitch],
                    accented_mora_offset: if m_pitch == JapanesePitchLabel::HStar {
                        0
                    } else {
                        -1
                    },
                    is_ap_initial: false,
                    is_ap_final: false,
                    ..Default::default()
                });
            }
            RawMoraKind::Cv => {
                let cons = if rm.cons.is_empty() {
                    "zero".to_string()
                } else {
                    rm.cons
                };
                let vowel = if rm.vowel.is_empty() {
                    "a".to_string()
                } else {
                    rm.vowel
                };

                if !pending_geminate
                    && cons == "zero"
                    && !should_block_ortho_long_vowel_merge(&clean_kana_key, &rm.kana)
                {
                    if let Some(prev) = syllables.last_mut() {
                        if prev.unit_type == JapaneseUnitType::Cv && !prev.long {
                            let same_vowel = prev.vowel == vowel;
                            let is_ou = prev.vowel == "o" && vowel == "u";
                            let is_ei = prev.vowel == "e" && vowel == "i";
                            if same_vowel || is_ou || is_ei {
                                prev.long = true;
                                prev.mora_count += 1;
                                prev.mora_pitches.push(m_pitch);
                                prev.kana.push_str(&rm.kana);
                                prev.romaji.push_str(&rm.romaji);
                                if m_pitch == JapanesePitchLabel::HStar {
                                    prev.accented_mora_offset =
                                        (prev.mora_pitches.len() - 1) as i32;
                                }
                                continue;
                            }
                        }
                    }
                }

                let gem_cons_rom = if pending_geminate {
                    if rm.romaji.starts_with("ch") {
                        format!("t{}", rm.romaji)
                    } else if let Some(first_c) = rm.romaji.chars().next() {
                        format!("{first_c}{}", rm.romaji)
                    } else {
                        rm.romaji
                    }
                } else {
                    rm.romaji
                };

                let pitches = if pending_geminate {
                    if let Some(gp) = pending_gem_pitch {
                        vec![gp, m_pitch]
                    } else {
                        vec![m_pitch]
                    }
                } else {
                    vec![m_pitch]
                };
                let acc_offset = pitches
                    .iter()
                    .position(|&p| p == JapanesePitchLabel::HStar)
                    .map(|p| p as i32)
                    .unwrap_or(-1);

                syllables.push(JapaneseSyllableToken {
                    unit_type: JapaneseUnitType::Cv,
                    cons,
                    vowel,
                    kana: format!("{pending_gem_kana}{}", rm.kana),
                    romaji: gem_cons_rom,
                    geminate: pending_geminate,
                    long: false,
                    glottal_cut: false,
                    mora_count: if pending_geminate { 2 } else { 1 },
                    word_moras: total_moras,
                    word_accent: accent_kernel,
                    mora_pitches: pitches,
                    accented_mora_offset: acc_offset,
                    is_ap_initial: false,
                    is_ap_final: false,
                    ..Default::default()
                });
                pending_geminate = false;
                pending_gem_pitch = None;
                pending_gem_kana.clear();
            }
        }
    }

    if pending_geminate {
        if let Some(last) = syllables.last_mut() {
            last.glottal_cut = true;
            last.kana.push_str(&pending_gem_kana);
        }
    }

    let syl_len = syllables.len();
    for (k, sy) in syllables.iter_mut().enumerate() {
        sy.is_ap_initial = k == 0;
        sy.is_ap_final = k + 1 == syl_len;
    }

    syllables
}

const JP_DIGIT_KANA: [&str; 10] = [
    "ぜ'ろ",
    "い'ち",
    "に'",
    "さん=",
    "よ'ん",
    "ご'",
    "ろ'く",
    "な'な",
    "は'ち",
    "きゅ'う",
];

fn strip_quote_or_eq(s: &str) -> String {
    s.chars().filter(|&c| c != '\'' && c != '=').collect()
}

fn int_below_10000_kana(n: u32, with_accent: bool) -> String {
    if n == 0 {
        return if with_accent {
            "ぜ'ろ".to_string()
        } else {
            "ぜろ".to_string()
        };
    }
    if n == 100 {
        return if with_accent {
            "ひゃ'く".to_string()
        } else {
            "ひゃく".to_string()
        };
    }
    if n == 1000 {
        return if with_accent {
            "せ'ん".to_string()
        } else {
            "せん".to_string()
        };
    }
    if n < 10 {
        return if with_accent {
            JP_DIGIT_KANA[n as usize].to_string()
        } else {
            strip_quote_or_eq(JP_DIGIT_KANA[n as usize])
        };
    }
    let mut parts: Vec<String> = Vec::new();
    let mut rem = n;
    if rem >= 1000 {
        let th = rem / 1000;
        rem %= 1000;
        let part = match th {
            1 => "せん".to_string(),
            3 => "さんぜん".to_string(),
            8 => "はっせん".to_string(),
            d if d < 10 => format!("{}せん", strip_quote_or_eq(JP_DIGIT_KANA[d as usize])),
            _ => String::new(),
        };
        parts.push(part);
    }
    if rem >= 100 {
        let h = rem / 100;
        rem %= 100;
        let part = match h {
            1 => "ひゃく".to_string(),
            3 => "さんびゃく".to_string(),
            6 => "ろっぴゃく".to_string(),
            8 => "はっぴゃく".to_string(),
            d if d < 10 => format!("{}ひゃく", strip_quote_or_eq(JP_DIGIT_KANA[d as usize])),
            _ => String::new(),
        };
        parts.push(part);
    }
    if rem >= 10 {
        let t = rem / 10;
        rem %= 10;
        let part = if t == 1 {
            "じゅう".to_string()
        } else if t < 10 {
            format!("{}じゅう", strip_quote_or_eq(JP_DIGIT_KANA[t as usize]))
        } else {
            String::new()
        };
        parts.push(part);
    }
    if rem > 0 && rem < 10 {
        let tail = if with_accent {
            JP_DIGIT_KANA[rem as usize].to_string()
        } else {
            strip_quote_or_eq(JP_DIGIT_KANA[rem as usize])
        };
        parts.push(tail);
    } else if with_accent {
        // Place a single natural accent on compound round numbers (e.g., 20 にじゅ'う, 200 にひゃ'く).
        if let Some(last) = parts.last_mut() {
            if last.ends_with("じゅう") {
                *last = format!("{}じゅ'う", &last[..last.len() - "じゅう".len()]);
            } else if last.ends_with("ひゃく") {
                *last = format!("{}ひゃ'く", &last[..last.len() - "ひゃく".len()]);
            } else if last.ends_with("びゃく") {
                *last = format!("{}びゃ'く", &last[..last.len() - "びゃく".len()]);
            } else if last.ends_with("ぴゃく") {
                *last = format!("{}ぴゃ'く", &last[..last.len() - "ぴゃく".len()]);
            } else if last.ends_with("せん") {
                *last = format!("{}せ'ん", &last[..last.len() - "せん".len()]);
            } else if last.ends_with("ぜん") {
                *last = format!("{}ぜ'ん", &last[..last.len() - "ぜん".len()]);
            }
        }
    }
    parts.join("")
}

pub fn int_to_japanese_kana(n: u32) -> String {
    if n < 10_000 {
        return int_below_10000_kana(n, true);
    }
    let mut parts: Vec<String> = Vec::new();
    let mut rem = n;
    if rem >= 100_000_000 {
        let oku = rem / 100_000_000;
        rem %= 100_000_000;
        let head = int_below_10000_kana(oku, false);
        parts.push(if rem == 0 {
            format!("{head}お'く")
        } else {
            format!("{head}おく")
        });
    }
    if rem >= 10_000 {
        let man = rem / 10_000;
        rem %= 10_000;
        let head = int_below_10000_kana(man, false);
        parts.push(if rem == 0 {
            format!("{head}ま'ん")
        } else {
            format!("{head}まん")
        });
    }
    if rem > 0 {
        parts.push(int_below_10000_kana(rem, true));
    }
    parts.join(" ")
}

fn format_number_with_counter_kana(n: u32, counter: char) -> Option<String> {
    let last_digit = n % 10;
    let prefix = if n >= 10 {
        let base = n - last_digit;
        if base > 0 {
            strip_quote_or_eq(&int_to_japanese_kana(base)).replace(' ', "")
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let s = match counter {
        '本' => match n {
            1 => "い'っぽん".to_string(),
            2 => "に'ほん".to_string(),
            3 => "さ'んぼん".to_string(),
            4 => "よ'んほん".to_string(),
            5 => "ご'ほん".to_string(),
            6 => "ろ'っぽん".to_string(),
            7 => "なな'ほん".to_string(),
            8 => "は'っぽん".to_string(),
            9 => "きゅ'うほん".to_string(),
            10 => "じゅ'っぽん".to_string(),
            _ => match last_digit {
                1 => format!("{prefix}い'っぽん"),
                3 => format!("{prefix}さ'んぼん"),
                6 => format!("{prefix}ろ'っぽん"),
                8 => format!("{prefix}は'っぽん"),
                0 => format!(
                    "{}ぽ'ん",
                    strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
                ),
                _ => format!(
                    "{}ほ'ん",
                    strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
                ),
            },
        },
        '時' => match n {
            1 => "いち'じ".to_string(),
            2 => "に'じ".to_string(),
            3 => "さ'んじ".to_string(),
            4 => "よ'じ".to_string(),
            5 => "ご'じ".to_string(),
            6 => "ろく'じ".to_string(),
            7 => "しち'じ".to_string(),
            8 => "はち'じ".to_string(),
            9 => "く'じ".to_string(),
            10 => "じゅ'うじ".to_string(),
            11 => "じゅういち'じ".to_string(),
            12 => "じゅうに'じ".to_string(),
            _ => match last_digit {
                4 => format!("{prefix}よ'じ"),
                7 => format!("{prefix}しち'じ"),
                9 => format!("{prefix}く'じ"),
                _ => format!(
                    "{}じ'",
                    strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
                ),
            },
        },
        '円' => match n {
            4 => "よ'えん".to_string(),
            _ => format!("{}えん", strip_quote_or_eq(&int_to_japanese_kana(n))),
        },
        '人' => match n {
            1 => "ひと'り".to_string(),
            2 => "ふた'り".to_string(),
            3 => "さんに'ん".to_string(),
            4 => "よに'ん".to_string(),
            _ => format!(
                "{}に'ん",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        'つ' => match n {
            1 => "ひと'つ".to_string(),
            2 => "ふた'つ".to_string(),
            3 => "みっつ'".to_string(),
            4 => "よっつ'".to_string(),
            5 => "いつ'つ".to_string(),
            6 => "むっつ'".to_string(),
            7 => "なな'つ".to_string(),
            8 => "やっつ'".to_string(),
            9 => "ここの'つ".to_string(),
            _ => return None,
        },
        '回' => match n {
            1 => "いっか'い".to_string(),
            6 => "ろっか'い".to_string(),
            8 => "はっか'い".to_string(),
            10 => "じゅっか'い".to_string(),
            _ => format!(
                "{}か'い",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        '階' => match n {
            1 => "いっか'い".to_string(),
            3 => "さんが'い".to_string(),
            6 => "ろっか'い".to_string(),
            8 => "はっか'い".to_string(),
            10 => "じゅっか'い".to_string(),
            _ => format!(
                "{}か'い",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        '匹' => match n {
            1 => "い'っぴき".to_string(),
            3 => "さ'んびき".to_string(),
            6 => "ろ'っぴき".to_string(),
            8 => "は'っぴき".to_string(),
            10 => "じゅ'っぴき".to_string(),
            _ => format!(
                "{}ひ'き",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        '冊' => match n {
            1 => "いっさ'つ".to_string(),
            8 => "はっさ'つ".to_string(),
            10 => "じゅっさ'つ".to_string(),
            _ => format!(
                "{}さ'つ",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        '分' => match n {
            1 => "い'っぷん".to_string(),
            3 => "さ'んぷん".to_string(),
            4 => "よ'んぷん".to_string(),
            6 => "ろ'っぷん".to_string(),
            8 => "は'っぷん".to_string(),
            10 => "じゅ'っぷん".to_string(),
            _ => format!(
                "{}ふ'ん",
                strip_quote_or_eq(&int_to_japanese_kana(n)).replace(' ', "")
            ),
        },
        _ => return None,
    };
    Some(s)
}

fn decimal_digits_to_kana(frac: &str) -> String {
    let mut out = String::new();
    for ch in frac.chars() {
        if let Some(d) = ch.to_digit(10) {
            out.push_str(&strip_quote_or_eq(JP_DIGIT_KANA[d as usize]));
        }
    }
    out
}

#[inline]
fn is_js_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn normalize_japanese_inline_tokens(src: &str) -> String {
    let step0 = normalize_decomposed_vu(src)
        .replace("ではありません", "で'わ ありませ'ん")
        .replace("ではない", "で'わ な'い")
        .replace("ではなく", "で'わ な'く")
        .replace("ではあり", "で'わ あり")
        .replace("としては", "としてわ ")
        .replace("によっては", "によってわ ")
        .replace("にはある", "にわ ある");

    let chars1: Vec<char> = step0.chars().collect();
    let mut step1 = String::with_capacity(step0.len() + 24);
    let mut i = 0usize;
    while i < chars1.len() {
        if chars1[i].is_ascii_digit() {
            let prev_is_word = i > 0 && is_js_word_char(chars1[i - 1]);
            let mut end_d = i;
            let mut clean_digits = String::new();
            while end_d < chars1.len() {
                if chars1[end_d].is_ascii_digit() {
                    clean_digits.push(chars1[end_d]);
                    end_d += 1;
                } else if chars1[end_d] == ','
                    && end_d + 3 < chars1.len()
                    && chars1[end_d + 1].is_ascii_digit()
                    && chars1[end_d + 2].is_ascii_digit()
                    && chars1[end_d + 3].is_ascii_digit()
                {
                    end_d += 1;
                } else {
                    break;
                }
            }

            // Decimal number (e.g. `3.14` or `98.6%`)
            let mut frac_part: Option<String> = None;
            let mut after_num = end_d;
            if after_num + 1 < chars1.len()
                && chars1[after_num] == '.'
                && chars1[after_num + 1].is_ascii_digit()
            {
                let mut f_end = after_num + 1;
                let mut f_str = String::new();
                while f_end < chars1.len() && chars1[f_end].is_ascii_digit() {
                    f_str.push(chars1[f_end]);
                    f_end += 1;
                }
                frac_part = Some(f_str);
                after_num = f_end;
            }

            let mut ws_end = after_num;
            while ws_end < chars1.len() && chars1[ws_end].is_whitespace() {
                ws_end += 1;
            }
            if ws_end < chars1.len() && (chars1[ws_end] == '%' || chars1[ws_end] == '％') {
                if let Ok(num) = clean_digits.parse::<u32>() {
                    step1.push(' ');
                    step1.push_str(&int_to_japanese_kana(num));
                    if let Some(ref frac) = frac_part {
                        step1.push_str(" て'ん ");
                        step1.push_str(&decimal_digits_to_kana(frac));
                    }
                    step1.push_str(" パーセ'ント ");
                    i = ws_end + 1;
                    continue;
                }
            }

            if !prev_is_word && frac_part.is_none() && after_num < chars1.len() {
                if let Ok(num) = clean_digits.parse::<u32>() {
                    if let Some(counter_kana) =
                        format_number_with_counter_kana(num, chars1[after_num])
                    {
                        step1.push(' ');
                        step1.push_str(&counter_kana);
                        step1.push(' ');
                        i = after_num + 1;
                        continue;
                    }
                }
            }

            let next_is_word = after_num < chars1.len() && is_js_word_char(chars1[after_num]);
            if !prev_is_word && !next_is_word {
                if let Ok(num) = clean_digits.parse::<u32>() {
                    step1.push(' ');
                    step1.push_str(&int_to_japanese_kana(num));
                    if let Some(ref frac) = frac_part {
                        step1.push_str(" て'ん ");
                        step1.push_str(&decimal_digits_to_kana(frac));
                    }
                    step1.push(' ');
                    i = after_num;
                    continue;
                }
            }
        }
        if chars1[i] == '%' || chars1[i] == '％' {
            step1.push_str(" パーセ'ント ");
            i += 1;
            continue;
        }
        step1.push(chars1[i]);
        i += 1;
    }

    let chars3: Vec<char> = step1.chars().collect();
    let mut out = String::with_capacity(step1.len() + 8);
    for idx in 0..chars3.len() {
        let ch = chars3[idx];
        if ch == 'は' {
            let prev_ok = if idx == 0 {
                true
            } else {
                let p = chars3[idx - 1];
                p.is_whitespace() || matches!(p, ',' | '，' | '、' | '/' | '|')
            };
            if prev_ok && idx + 1 < chars3.len() {
                let nx = chars3[idx + 1];
                let is_kata_or_kanji =
                    ('\u{30A1}'..='\u{30F4}').contains(&nx) || nx == 'ー' || is_japanese_kanji(nx);
                let tail: String = chars3[idx + 1..chars3.len().min(idx + 4)].iter().collect();
                let is_cop_tail = tail.starts_with("になり")
                    || tail.starts_with("です")
                    || tail.starts_with("でし");
                if is_kata_or_kanji || is_cop_tail {
                    out.push('わ');
                    out.push(' ');
                    continue;
                }
            }
        }
        out.push(ch);
    }

    out
}

#[inline]
fn is_pause_punct_char(c: char) -> bool {
    matches!(
        c,
        '/' | ',' | '，' | '、' | ';' | '；' | '|' | '。' | '.' | '?' | '!' | '？' | '！' | '\n'
    )
}

#[derive(Debug)]
enum SplitPiece {
    Punct(String),
    Whitespace,
    Chunk(String),
}

fn split_sequence_parts(s: &str) -> Vec<SplitPiece> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if is_pause_punct_char(chars[i]) {
            let start = i;
            while i < chars.len() && is_pause_punct_char(chars[i]) {
                i += 1;
            }
            out.push(SplitPiece::Punct(chars[start..i].iter().collect()));
        } else if chars[i].is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() && !is_pause_punct_char(chars[i]) {
                i += 1;
            }
            out.push(SplitPiece::Whitespace);
        } else {
            let start = i;
            while i < chars.len() && !is_pause_punct_char(chars[i]) && !chars[i].is_whitespace() {
                i += 1;
            }
            out.push(SplitPiece::Chunk(chars[start..i].iter().collect()));
        }
    }
    out
}

fn is_pure_romaji_input(s: &str) -> bool {
    let mut has_alpha = false;
    for c in s.chars() {
        if c.is_ascii_alphabetic() || macron_to_vowel(c).is_some() {
            has_alpha = true;
        } else if c.is_whitespace()
            || is_pause_punct_char(c)
            || is_explicit_accent_marker(c)
            || c == '-'
        {
            continue;
        } else {
            return false;
        }
    }
    has_alpha
}

fn mark_fallback_clause_boundaries(tokens: &mut [ParsedJapaneseToken]) {
    let n = tokens.len();
    let mut clause_start = 0usize;
    let mut idx = 0usize;
    while idx <= n {
        let at_pause = idx < n && tokens[idx].is_pause();
        if idx == n || at_pause {
            let is_major = if at_pause {
                tokens[idx].as_pause().map(|p| p.is_major).unwrap_or(true)
            } else {
                true
            };
            // Gather kana of current clause to detect `ですか`/`ますか`/`のか` & Wh-words.
            let mut clause_kana = String::new();
            let mut last_syl_idx: Option<usize> = None;
            let mut prev_syl_romaji = String::new();
            let mut last_syl_romaji = String::new();
            for (k, tok) in tokens[clause_start..idx].iter().enumerate() {
                if let Some(sy) = tok.as_syllable() {
                    clause_kana.push_str(&sy.kana);
                    prev_syl_romaji = last_syl_romaji;
                    last_syl_romaji = sy.romaji.clone();
                    last_syl_idx = Some(clause_start + k);
                }
            }
            if let Some(lsi) = last_syl_idx {
                let has_wh = clause_kana.contains("なに")
                    || clause_kana.contains("だれ")
                    || clause_kana.contains("どこ")
                    || clause_kana.contains("いつ")
                    || clause_kana.contains("どう")
                    || clause_kana.contains("なぜ")
                    || clause_kana.contains("どれ")
                    || clause_kana.contains("いくら")
                    || clause_kana.contains("いくつ");
                let ends_with_polite_ka = is_major
                    && last_syl_romaji == "ka"
                    && matches!(
                        prev_syl_romaji.as_str(),
                        "su" | "n" | "no" | "ta" | "ou" | "oo"
                    );
                if let Some(sy) = tokens[lsi].as_syllable_mut() {
                    if ends_with_polite_ka {
                        sy.is_question_final = true;
                    }
                    if sy.is_question_final && has_wh {
                        sy.is_wh_question = true;
                    }
                    if is_major {
                        sy.is_major_phrase_final = true;
                        sy.is_continuation_final = false;
                    } else {
                        sy.is_continuation_final = true;
                        sy.is_major_phrase_final = false;
                    }
                }
            }
            clause_start = idx + 1;
        }
        idx += 1;
    }
}

fn is_spaced_katakana_phonetic_drill(s: &str) -> bool {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 2 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().count() <= 2 && p.chars().all(is_katakana_char))
}

fn insert_auto_breath_pauses(tokens: &mut Vec<ParsedJapaneseToken>) {
    // On long unpunctuated utterances (>= 20 moras without any explicit pause),
    // insert a light breath pause (~160 ms, minor continuation) at the most natural
    // AP boundary near the midpoint (preferring topic/case/conjunctive particle boundaries).
    const BREATH_MORA_THRESHOLD: usize = 20;
    const MIN_SIDE_MORAS: usize = 6;

    let mut scan_start = 0usize;
    while scan_start < tokens.len() {
        let mut span_end = scan_start;
        while span_end < tokens.len() && !tokens[span_end].is_pause() {
            span_end += 1;
        }
        let span_moras: usize = tokens[scan_start..span_end]
            .iter()
            .filter_map(|t| t.as_syllable())
            .map(|s| s.mora_count)
            .sum();

        if span_moras >= BREATH_MORA_THRESHOLD {
            let target_mid = (span_moras as f64) * 0.5;
            let mut left_moras = 0usize;
            let mut best_split: Option<(usize, f64)> = None;

            for idx in scan_start..span_end {
                let Some(sy) = tokens[idx].as_syllable() else {
                    continue;
                };
                if idx > scan_start && sy.is_ap_initial {
                    let right_moras = span_moras.saturating_sub(left_moras);
                    if left_moras >= MIN_SIDE_MORAS && right_moras >= MIN_SIDE_MORAS {
                        let prev_is_particle = tokens[idx - 1]
                            .as_syllable()
                            .map(|ps| {
                                matches!(
                                    ps.romaji.as_str(),
                                    "wa" | "ga"
                                        | "de"
                                        | "ni"
                                        | "o"
                                        | "to"
                                        | "mo"
                                        | "e"
                                        | "te"
                                        | "do"
                                        | "ra"
                                        | "kara"
                                        | "no"
                                )
                            })
                            .unwrap_or(false);
                        let dist = ((left_moras as f64) - target_mid).abs();
                        let score = dist - if prev_is_particle { 3.5 } else { 0.0 };
                        if best_split.map(|(_, s)| score < s).unwrap_or(true) {
                            best_split = Some((idx, score));
                        }
                    }
                }
                left_moras += sy.mora_count;
            }

            if let Some((split_idx, _)) = best_split {
                if let Some(prev_sy) = tokens[split_idx - 1].as_syllable_mut() {
                    prev_sy.is_continuation_final = true;
                    prev_sy.is_major_phrase_final = false;
                }
                tokens.insert(
                    split_idx,
                    ParsedJapaneseToken::Pause(JapanesePauseToken {
                        duration_sec: 0.16,
                        is_major: false,
                    }),
                );
                // Continue scanning from right after the newly inserted breath pause.
                scan_start = split_idx + 1;
                continue;
            }
        }

        scan_start = span_end + 1;
    }
}

pub fn try_parse_japanese_sequence(input: &str) -> Result<Vec<ParsedJapaneseToken>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // Precedence: (1) explicit user accent marks & custom runtime lexicon ->
    // (2) pure-Rust `jpreprocess` NJD analyzer -> (3) upgraded built-in zero-dep fallback.
    let use_jpreprocess = !has_japanese_lexicon()
        && !contains_explicit_accent_marker(trimmed)
        && !is_pure_romaji_input(trimmed)
        && !is_spaced_katakana_phonetic_drill(trimmed)
        && analyzer::has_japanese_dict();
    if use_jpreprocess {
        if let Some(res) = analyzer::analyze_sequence_with_jpreprocess(trimmed) {
            if let Ok(mut toks) = res {
                if !toks.is_empty() {
                    insert_auto_breath_pauses(&mut toks);
                    return Ok(toks);
                }
            }
        }
    }

    let use_builtin_kanji_fallback = !has_japanese_lexicon();
    let normalized = normalize_japanese_inline_tokens(input);
    let pieces = split_sequence_parts(&normalized);

    let mut tokens: Vec<ParsedJapaneseToken> = Vec::new();
    for piece in pieces {
        match piece {
            SplitPiece::Punct(part) => {
                let is_question = part.chars().any(|c| c == '?' || c == '？');
                if is_question {
                    if let Some(ParsedJapaneseToken::Syllable(last_sy)) = tokens.last_mut() {
                        last_sy.is_question_final = true;
                    }
                }
                if let Some(last_tok) = tokens.last() {
                    if !last_tok.is_pause() {
                        let is_major = part.chars().any(|c| {
                            matches!(c, '。' | '.' | '?' | '!' | '？' | '！' | '\n' | ';' | '；')
                        });
                        let is_minor_clause = part
                            .chars()
                            .any(|c| matches!(c, '/' | ',' | '，' | '、' | '|'));
                        let duration_sec = if is_major {
                            0.34
                        } else if is_minor_clause {
                            0.24
                        } else {
                            0.16
                        };
                        tokens.push(ParsedJapaneseToken::Pause(JapanesePauseToken {
                            duration_sec,
                            is_major,
                        }));
                    }
                }
            }
            SplitPiece::Whitespace => {}
            SplitPiece::Chunk(part) => {
                let expanded = if use_builtin_kanji_fallback {
                    apply_zero_dep_high_freq_kanji_fallback(&part)
                } else {
                    part
                };
                for sc in expanded.split_whitespace() {
                    if sc.is_empty() {
                        continue;
                    }
                    let sub_words = resolve_surface_chunk_to_sub_words(sc)?;
                    for sw in sub_words {
                        for sy in parse_word_to_moras(&sw) {
                            tokens.push(ParsedJapaneseToken::Syllable(sy));
                        }
                    }
                }
            }
        }
    }

    while matches!(tokens.last(), Some(ParsedJapaneseToken::Pause(_))) {
        tokens.pop();
    }
    insert_auto_breath_pauses(&mut tokens);
    mark_fallback_clause_boundaries(&mut tokens);

    Ok(tokens)
}

pub fn parse_japanese_sequence(input: &str) -> Vec<ParsedJapaneseToken> {
    try_parse_japanese_sequence(input).unwrap_or_else(|e| panic!("{e}"))
}

pub fn resolve_moraic_nasal_allophone(
    next_cons: Option<&str>,
    next_vowel: Option<&str>,
) -> MoraicNasalAllophone {
    let Some(c) = next_cons else {
        return MoraicNasalAllophone {
            phone_label: "ɰ̃",
            vowel_key: "N_uvular",
            w_nas: 0.76,
            nas_zero_female: 1180.0,
        };
    };
    if matches!(c, "p" | "pj" | "b" | "bj" | "m" | "mj") {
        return MoraicNasalAllophone {
            phone_label: "m",
            vowel_key: "N_m",
            w_nas: 0.94,
            nas_zero_female: 980.0,
        };
    }
    if c == "v" {
        return MoraicNasalAllophone {
            phone_label: "m",
            vowel_key: "N_m",
            w_nas: 0.90,
            nas_zero_female: 980.0,
        };
    }
    if matches!(c, "tɕ" | "dʑ" | "ɲ") {
        return MoraicNasalAllophone {
            phone_label: "n",
            vowel_key: "N_np",
            w_nas: 0.93,
            nas_zero_female: 1980.0,
        };
    }
    if matches!(c, "t" | "d" | "n" | "ɾ" | "ɾj" | "ts" | "dz") {
        return MoraicNasalAllophone {
            phone_label: "n",
            vowel_key: "N_n",
            w_nas: 0.93,
            nas_zero_female: 1760.0,
        };
    }
    if matches!(c, "k" | "kj" | "g" | "gj") {
        let front_velar = next_vowel == Some("i") || c == "kj" || c == "gj";
        return MoraicNasalAllophone {
            phone_label: "ŋ",
            vowel_key: if front_velar { "N_ng_i" } else { "N_ng" },
            w_nas: 0.93,
            nas_zero_female: 2220.0,
        };
    }
    // Vowel-assimilated nasalized approximant before vowels, glides, and fricatives
    // (e.g. `ほんや`, `せんえん`, `かんさい`, `しんい`).
    if matches!(c, "zero" | "j" | "w" | "s" | "ɕ" | "h" | "ç" | "ɸ") {
        let (vkey, nz, w) = if matches!(c, "j" | "ɕ" | "ç") || next_vowel == Some("i") {
            ("N_i", 1620.0, 0.78)
        } else {
            match next_vowel {
                Some("e") => ("N_e", 1480.0, 0.76),
                Some("a") => ("N_a", 1220.0, 0.74),
                Some("o") => ("N_o", 1080.0, 0.76),
                Some("u") => ("N_u", 1280.0, 0.76),
                _ => ("N_uvular", 1180.0, 0.76),
            }
        };
        return MoraicNasalAllophone {
            phone_label: "ɰ̃",
            vowel_key: vkey,
            w_nas: w,
            nas_zero_female: nz,
        };
    }
    MoraicNasalAllophone {
        phone_label: "ɰ̃",
        vowel_key: "N_uvular",
        w_nas: 0.76,
        nas_zero_female: 1180.0,
    }
}

pub(crate) fn resolve_moraic_nasal_for_token(
    next_tok: Option<&ParsedJapaneseToken>,
) -> MoraicNasalAllophone {
    match next_tok {
        Some(ParsedJapaneseToken::Syllable(sy)) => {
            resolve_moraic_nasal_allophone(Some(sy.cons.as_str()), Some(sy.vowel.as_str()))
        }
        _ => resolve_moraic_nasal_allophone(None, None),
    }
}

pub fn annotate_phrase_prosody_and_devoicing(
    tokens: &mut [ParsedJapaneseToken],
    devoicing_enabled: bool,
) {
    let mut phrases: Vec<(Vec<usize>, bool)> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (idx, t) in tokens.iter().enumerate() {
        if let Some(p) = t.as_pause() {
            if !cur.is_empty() {
                phrases.push((std::mem::take(&mut cur), p.is_major));
            }
        } else if t.is_syllable() {
            cur.push(idx);
        }
    }
    if !cur.is_empty() {
        phrases.push((cur, true));
    }

    let mut carry_catathesis = 0.0_f64;
    for (phr, ends_with_major_pause) in phrases {
        let total_syls = phr.len();
        let total_moras_in_phrase: usize = phr
            .iter()
            .filter_map(|&idx| tokens[idx].as_syllable())
            .map(|s| s.mora_count)
            .sum();

        let mut catathesis_steps = carry_catathesis;
        let mut seen_accent_in_current_ap = false;
        for (i, &tok_idx) in phr.iter().enumerate() {
            let sy = tokens[tok_idx].as_syllable_mut().unwrap();
            if sy.is_ap_initial && i > 0 {
                // Pierrehumbert & Beckman (1988): catathesis (downstep) is triggered ONLY
                // by an accented AP (H*+L); unaccented Heiban APs do not trigger downstep.
                if seen_accent_in_current_ap {
                    catathesis_steps += 1.0;
                }
            }
            if sy.is_ap_initial {
                seen_accent_in_current_ap = false;
            }
            sy.is_phrase_initial = i == 0;
            sy.is_phrase_final = i + 1 == total_syls;
            sy.phrase_pos = if total_syls > 1 {
                (i as f64) / ((total_syls - 1) as f64)
            } else {
                0.0
            };
            sy.phrase_moras = total_moras_in_phrase;
            sy.downstep_level = catathesis_steps;
            sy.devoiced = false;
            if sy.mora_pitches.contains(&JapanesePitchLabel::HStar) {
                seen_accent_in_current_ap = true;
            }
        }
        if ends_with_major_pause {
            carry_catathesis = 0.0;
        } else {
            // Partial catathesis reset across minor comma pauses (`、`).
            let final_ds = catathesis_steps + if seen_accent_in_current_ap { 1.0 } else { 0.0 };
            carry_catathesis = (final_ds * 0.40).min(1.2);
        }

        let mut prev_devoiced = false;
        for i in 0..total_syls {
            let cur_idx = phr[i];
            let next_sy_snapshot = phr
                .get(i + 1)
                .and_then(|&nidx| tokens[nidx].as_syllable())
                .map(|ns| {
                    (
                        ns.unit_type,
                        ns.geminate,
                        ns.cons.clone(),
                        ns.vowel.clone(),
                        ns.is_phrase_final,
                        ns.romaji.clone(),
                    )
                });
            let prev_romaji = if i > 0 {
                tokens[phr[i - 1]].as_syllable().map(|ps| ps.romaji.clone())
            } else {
                None
            };

            let sy = tokens[cur_idx].as_syllable_mut().unwrap();
            if devoicing_enabled
                && !prev_devoiced
                && total_moras_in_phrase >= 2
                && sy.unit_type == JapaneseUnitType::Cv
                && !sy.long
                && (sy.vowel == "i" || sy.vowel == "u")
                && is_voiceless_obstruent(&sy.cons)
            {
                let last_pitch = sy.mora_pitches.last().copied();
                let is_low_mora = last_pitch == Some(JapanesePitchLabel::L);
                // Tokyo devoicing applies freely to unaccented H moras as well as L moras
                // (`あした`, `がくせい`, `タクシー`), and also to accented H* moras sandwiched
                // before a voiceless obstruent with a non-high vowel (`き'た`, `ふ'かい`, `き'しゃ`).
                let is_unaccented_mora = last_pitch != Some(JapanesePitchLabel::HStar);
                // Allow devoicing before voiceless geminates (`きって`, `きっぷ`, `しゅっぱつ`).
                let before_voiceless = next_sy_snapshot
                    .as_ref()
                    .map(|(ut, _gem, cons, _, _, _)| {
                        *ut == JapaneseUnitType::Cv && is_voiceless_obstruent(cons)
                    })
                    .unwrap_or(false);
                let next_is_non_high_vowel = next_sy_snapshot
                    .as_ref()
                    .map(|(_, _, _, nv, _, _)| matches!(nv.as_str(), "a" | "e" | "o"))
                    .unwrap_or(false);
                let is_final_copula_su = sy.is_phrase_final
                    && !sy.is_question_final
                    && sy.cons == "s"
                    && sy.vowel == "u"
                    && matches!(prev_romaji.as_deref(), Some("de" | "ma"));
                let is_final_low_high_vowel = is_final_copula_su
                    || (is_low_mora
                        && sy.is_phrase_final
                        && i > 0
                        && !sy.is_question_final
                        && matches!(
                            (sy.cons.as_str(), sy.vowel.as_str()),
                            ("s", "u") | ("ɕ", "i") | ("k", "u") | ("k", "i") | ("ts", "u")
                        ));
                let is_copula_before_particle = is_low_mora
                    && sy.cons == "s"
                    && sy.vowel == "u"
                    && matches!(prev_romaji.as_deref(), Some("de" | "ma"))
                    && next_sy_snapshot
                        .as_ref()
                        .map(|(_, _, _, _, pf, rom)| {
                            (*pf && matches!(rom.as_str(), "ne" | "yo" | "ka"))
                                || matches!(rom.as_str(), "ga" | "to" | "ke" | "tte")
                        })
                        .unwrap_or(false);

                if (before_voiceless
                    && (is_unaccented_mora || (sy.is_ap_initial && next_is_non_high_vowel)))
                    || is_final_low_high_vowel
                    || is_copula_before_particle
                {
                    sy.devoiced = true;
                }
            }
            prev_devoiced = sy.devoiced;
        }
    }
}
