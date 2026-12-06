//! Hiragana, Katakana, Hepburn/Kunrei Romaji & Kanji Mora Parser,
//! 4-Way Moraic Nasal Allophony, Catathesis & High-Vowel Devoicing Annotator.

use std::collections::HashSet;

use crate::lexicon::{
    apply_zero_dep_high_freq_kanji_fallback, count_kana_moras, get_japanese_lexicon,
    has_japanese_lexicon, is_accent_char, is_explicit_accent_marker, is_japanese_kanji,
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

fn had_marker_before_trailing_char(raw_word: &str, trailing: char) -> bool {
    let trimmed = raw_word.trim_end();
    if !trimmed.ends_with(trailing) {
        return false;
    }
    let prefix = &trimmed[..trimmed.len() - trailing.len_utf8()];
    prefix.chars().any(is_explicit_accent_marker)
}

pub fn parse_word_to_moras(raw_word: &str) -> Vec<JapaneseSyllableToken> {
    let norm_raw = normalize_decomposed_vu(raw_word.trim());
    if norm_raw.is_empty() {
        return Vec::new();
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
    let had_marker_before_trailing_ha =
        !is_ascii_word && w_slice.ends_with('は') && had_marker_before_trailing_char(raw_word, 'は');
    let had_marker_before_trailing_he =
        !is_ascii_word && w_slice.ends_with('へ') && had_marker_before_trailing_char(raw_word, 'へ');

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
                        let is_disambiguator = matches!(
                            after_norm,
                            Some('a' | 'i' | 'u' | 'e' | 'o' | 'y')
                        );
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

    let should_read_final_wa = direct_lex_entry.map(|e| e.final_wa).unwrap_or(false)
        || bunsetsu.particle.map(|p| p.final_wa).unwrap_or(false)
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

    let should_read_final_e = direct_lex_entry.map(|e| e.final_e).unwrap_or(false)
        || bunsetsu.particle.map(|p| p.final_e).unwrap_or(false)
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

                if !pending_geminate && cons == "zero" {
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
    "ぜ'ろ", "い'ち", "に'", "さん=", "よ'ん", "ご'", "ろ'く", "な'な", "は'ち", "きゅ'う",
];

fn strip_quote_or_eq(s: &str) -> String {
    s.chars().filter(|&c| c != '\'' && c != '=').collect()
}

pub fn int_to_japanese_kana(n: u32) -> String {
    if n == 0 {
        return "ぜ'ろ".to_string();
    }
    if n == 100 {
        return "ひゃ'く".to_string();
    }
    if n == 1000 {
        return "せ'ん".to_string();
    }
    if n < 10 {
        return JP_DIGIT_KANA[n as usize].to_string();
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
            1 => "ひゃ'く".to_string(),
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
            "じゅ'う".to_string()
        } else if t < 10 {
            format!("{}じゅう", strip_quote_or_eq(JP_DIGIT_KANA[t as usize]))
        } else {
            String::new()
        };
        parts.push(part);
    }
    if rem > 0 && rem < 10 {
        parts.push(JP_DIGIT_KANA[rem as usize].to_string());
    }
    parts.join("")
}

#[inline]
fn is_js_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn normalize_japanese_inline_tokens(src: &str) -> String {
    let step0 = normalize_decomposed_vu(src);

    let chars1: Vec<char> = step0.chars().collect();
    let mut step1 = String::with_capacity(step0.len() + 16);
    let mut i = 0usize;
    while i < chars1.len() {
        if chars1[i].is_ascii_digit() {
            let mut end_d = i;
            while end_d < chars1.len() && chars1[end_d].is_ascii_digit() {
                end_d += 1;
            }
            let mut ws_end = end_d;
            while ws_end < chars1.len() && chars1[ws_end].is_whitespace() {
                ws_end += 1;
            }
            if ws_end < chars1.len() && (chars1[ws_end] == '%' || chars1[ws_end] == '％') {
                let d_str: String = chars1[i..end_d].iter().collect();
                if let Ok(num) = d_str.parse::<u32>() {
                    step1.push(' ');
                    step1.push_str(&int_to_japanese_kana(num));
                    step1.push_str(" パーセ'ント ");
                    i = ws_end + 1;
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

    let chars2: Vec<char> = step1.chars().collect();
    let mut step2 = String::with_capacity(step1.len() + 16);
    let mut j = 0usize;
    while j < chars2.len() {
        if chars2[j].is_ascii_digit() {
            let prev_is_word = j > 0 && is_js_word_char(chars2[j - 1]);
            let mut end_d = j;
            while end_d < chars2.len() && chars2[end_d].is_ascii_digit() {
                end_d += 1;
            }
            let next_is_word = end_d < chars2.len() && is_js_word_char(chars2[end_d]);
            let digit_len = end_d - j;
            if !prev_is_word && !next_is_word && (1..=4).contains(&digit_len) {
                let d_str: String = chars2[j..end_d].iter().collect();
                if let Ok(num) = d_str.parse::<u32>() {
                    step2.push(' ');
                    step2.push_str(&int_to_japanese_kana(num));
                    step2.push(' ');
                    j = end_d;
                    continue;
                }
            }
            for &c in &chars2[j..end_d] {
                step2.push(c);
            }
            j = end_d;
            continue;
        }
        step2.push(chars2[j]);
        j += 1;
    }

    let chars3: Vec<char> = step2.chars().collect();
    let mut out = String::with_capacity(step2.len() + 8);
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
                let is_kata_or_kanji = ('\u{30A1}'..='\u{30F4}').contains(&nx)
                    || nx == 'ー'
                    || is_japanese_kanji(nx);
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

pub fn try_parse_japanese_sequence(input: &str) -> Result<Vec<ParsedJapaneseToken>, String> {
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
                            matches!(
                                c,
                                '。' | '.' | '?' | '!' | '？' | '！' | '\n' | ';' | '；'
                            )
                        });
                        let is_minor_clause =
                            part.chars().any(|c| matches!(c, '/' | ',' | '，' | '、' | '|'));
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
            w_nas: 0.92,
            nas_zero_female: 790.0,
        };
    }
    if c == "v" {
        return MoraicNasalAllophone {
            phone_label: "m",
            vowel_key: "N_m",
            w_nas: 0.88,
            nas_zero_female: 820.0,
        };
    }
    if matches!(c, "tɕ" | "dʑ" | "ɲ") {
        return MoraicNasalAllophone {
            phone_label: "n",
            vowel_key: "N_np",
            w_nas: 0.90,
            nas_zero_female: 1640.0,
        };
    }
    if matches!(c, "t" | "d" | "n" | "ɾ" | "ɾj" | "ts" | "dz") {
        return MoraicNasalAllophone {
            phone_label: "n",
            vowel_key: "N_n",
            w_nas: 0.90,
            nas_zero_female: 1520.0,
        };
    }
    if matches!(c, "k" | "kj" | "g" | "gj") {
        let front_velar = next_vowel == Some("i") || c == "kj" || c == "gj";
        return MoraicNasalAllophone {
            phone_label: "ŋ",
            vowel_key: if front_velar { "N_ng_i" } else { "N_ng" },
            w_nas: 0.90,
            nas_zero_female: 2180.0,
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
    let mut phrases: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (idx, t) in tokens.iter().enumerate() {
        if t.is_pause() {
            if !cur.is_empty() {
                phrases.push(std::mem::take(&mut cur));
            }
        } else if t.is_syllable() {
            cur.push(idx);
        }
    }
    if !cur.is_empty() {
        phrases.push(cur);
    }

    for phr in phrases {
        let total_syls = phr.len();
        let total_moras_in_phrase: usize = phr
            .iter()
            .filter_map(|&idx| tokens[idx].as_syllable())
            .map(|s| s.mora_count)
            .sum();

        let mut catathesis_steps = 0.0_f64;
        let mut seen_accent_in_current_ap = false;
        for (i, &tok_idx) in phr.iter().enumerate() {
            let sy = tokens[tok_idx].as_syllable_mut().unwrap();
            if sy.is_ap_initial && i > 0 {
                catathesis_steps += if seen_accent_in_current_ap { 1.0 } else { 0.25 };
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
                        ns.is_phrase_final,
                        ns.romaji.clone(),
                    )
                });
            let prev_romaji = if i > 0 {
                tokens[phr[i - 1]]
                    .as_syllable()
                    .map(|ps| ps.romaji.clone())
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
                let is_low_mora = sy.mora_pitches.last() == Some(&JapanesePitchLabel::L);
                let before_voiceless = next_sy_snapshot
                    .as_ref()
                    .map(|(ut, gem, cons, _, _)| {
                        *ut == JapaneseUnitType::Cv && !*gem && is_voiceless_obstruent(cons)
                    })
                    .unwrap_or(false);
                let is_final_su = sy.is_phrase_final
                    && sy.cons == "s"
                    && sy.vowel == "u"
                    && i > 0
                    && !sy.is_question_final;
                let is_copula_before_particle = sy.cons == "s"
                    && sy.vowel == "u"
                    && matches!(prev_romaji.as_deref(), Some("de" | "ma"))
                    && next_sy_snapshot
                        .as_ref()
                        .map(|(_, _, _, pf, rom)| *pf && matches!(rom.as_str(), "ne" | "yo" | "ka"))
                        .unwrap_or(false);

                if is_low_mora && (before_voiceless || is_final_su || is_copula_before_particle) {
                    sy.devoiced = true;
                }
            }
            prev_devoiced = sy.devoiced;
        }
    }
}
