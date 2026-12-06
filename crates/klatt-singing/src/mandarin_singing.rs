//! Mandarin Lyric Polyphone Disambiguation & Erhua Singing Decomposition (`mandarin_singing`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/mandarinSinging.ts`.

use klatt_mandarin::{
    apply_contextual_polyphone_rules, decompose_final_with_context, format_marked_pinyin,
    get_builtin_singing_hanzi_map, get_builtin_singing_phrase_buckets,
    get_builtin_singing_polyphone_phrases, get_vowel_phone_ipa_for_syllable, is_hanzi_char,
    parse_pinyin_sequence, PinyinTokenKind,
};
use serde::{Deserialize, Serialize};

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MandarinNoteKind {
    Lyric,
    Melisma,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinSingingSyllableDecomp {
    pub initial: String,
    #[serde(rename = "final")]
    pub final_str: String,
    pub stem_final: String,
    pub lexical_tone: i32,
    pub pinyin: String,
    pub marked: String,
    pub ipa: String,
    pub medial_key: Option<String>,
    pub nucleus_key: String,
    pub offglide_key: Option<String>,
    pub coda: Option<String>,
    pub is_erhua: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMandarinSingingNote {
    pub index: usize,
    pub kind: MandarinNoteKind,
    pub raw_lyric: String,
    pub display_text: String,
    pub phonetic_text: String,
    pub pinyin: String,
    pub marked: String,
    pub initial: String,
    #[serde(rename = "final")]
    pub final_str: String,
    pub stem_final: String,
    pub lexical_tone: i32,
    pub medial_key: Option<String>,
    pub nucleus_key: String,
    pub offglide_key: Option<String>,
    pub coda: Option<String>,
    pub is_erhua: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErhuaSingingDurationSplit {
    pub main_vowel_dur_sec: f64,
    pub erhua_offglide_dur_sec: f64,
    pub non_retroflex_ratio: f64,
}

#[inline]
fn is_melisma_token(s: &str) -> bool {
    matches!(s, "-" | "~" | "ー" | "_slur_")
}

#[inline]
fn is_rest_token(lower: &str) -> bool {
    matches!(
        lower,
        "" | "r" | "rest" | "sil" | "_" | "0" | "breath" | "br" | "inhale" | "换气" | "吸气" | "^"
    )
}

#[inline]
fn is_breath_token(lower: &str) -> bool {
    matches!(lower, "换气" | "吸气" | "breath" | "br" | "inhale" | "^")
}

/// Compute the singing duration split for an erhua (`儿化韵`) note so that:
/// - The first 82%–88%+ of the note sustains a pure non-retroflex main vowel nucleus.
/// - Only the final 60–100 ms (on standard notes >= 360 ms) glides smoothly into `er_r` `[ɚ]`.
pub fn compute_erhua_singing_split(rime_dur_sec: f64) -> ErhuaSingingDurationSplit {
    let safe_dur = if rime_dur_sec.is_finite() && rime_dur_sec > 0.0 {
        rime_dur_sec.max(0.04)
    } else {
        0.5
    };
    let erhua_offglide_dur_sec = if safe_dur >= 0.36 {
        clamp(safe_dur * 0.15, 0.060, 0.100_f64.min(safe_dur * 0.178))
    } else {
        clamp(
            safe_dur * 0.15,
            0.024_f64.min(safe_dur * 0.18),
            safe_dur * 0.18,
        )
    };
    let main_vowel_dur_sec = (safe_dur - erhua_offglide_dur_sec).max(0.02);
    let non_retroflex_ratio = main_vowel_dur_sec / safe_dur;
    ErhuaSingingDurationSplit {
        main_vowel_dur_sec,
        erhua_offglide_dur_sec,
        non_retroflex_ratio,
    }
}

struct StemVowelKeys {
    medial_key: Option<String>,
    nucleus_key: String,
    offglide_key: Option<String>,
    coda: Option<String>,
}

fn resolve_stem_singing_vowel_keys(initial: &str, stem_final: &str) -> StemVowelKeys {
    let decomp = decompose_final_with_context(initial, stem_final, 1);
    let segs = &decomp.segments;
    let mut medial_key: Option<String> = None;
    let mut nucleus_key = "a_mid".to_string();
    let mut offglide_key: Option<String> = None;

    if segs.len() == 1 {
        nucleus_key = segs[0].v.to_string();
    } else if segs.len() == 2 {
        if segs[0].fixed_sec.is_some() {
            medial_key = Some(segs[0].v.to_string());
            nucleus_key = segs[1].v.to_string();
        } else if stem_final == "e" {
            nucleus_key = "e_mid".to_string();
            offglide_key = None;
        } else if stem_final == "er" {
            nucleus_key = "er_r".to_string();
            offglide_key = None;
        } else {
            nucleus_key = segs[0].v.to_string();
            offglide_key = Some(segs[1].v.to_string());
        }
    } else if segs.len() >= 3 {
        medial_key = Some(segs[0].v.to_string());
        nucleus_key = segs[1].v.to_string();
        offglide_key = Some(segs[segs.len() - 1].v.to_string());
    }

    StemVowelKeys {
        medial_key,
        nucleus_key,
        offglide_key,
        coda: decomp.coda.map(|s| s.to_string()),
    }
}

fn lookup_single_hanzi_pinyin(ch: char) -> String {
    let singing_map = get_builtin_singing_hanzi_map();
    if let Some(&py) = singing_map.get(&ch) {
        return py.to_string();
    }
    let s = ch.to_string();
    let parsed = parse_pinyin_sequence(&s, false);
    if let Some(syl) = parsed.iter().find(|t| t.kind == PinyinTokenKind::Syllable) {
        if let Some(ref py) = syl.pinyin {
            return py.clone();
        }
    }
    "a1".to_string()
}

fn is_valid_pinyin_annotation_char(c: char) -> bool {
    c.is_ascii_alphabetic()
        || ('0'..='5').contains(&c)
        || c == ':'
        || "üÜāáǎàōóǒòēéěèīíǐìūúǔùǖǘǚǜńňǹḿ".contains(c)
}

fn parse_annotated_hanzi_pinyin(s: &str) -> Option<(&str, &str)> {
    let (open_idx, close_ch) = if let Some(idx) = s.find('(') {
        (idx, ')')
    } else if let Some(idx) = s.find('[') {
        (idx, ']')
    } else {
        return None;
    };
    if open_idx == 0 || !s.ends_with(close_ch) {
        return None;
    }
    let head = &s[..open_idx];
    let inner = &s[open_idx + 1..s.len() - 1];
    if inner.is_empty() || head.chars().any(|c| c.is_ascii()) {
        return None;
    }
    if inner.chars().all(is_valid_pinyin_annotation_char) {
        Some((head, inner))
    } else {
        None
    }
}

pub fn decompose_mandarin_singing_syllable(lyric_or_pinyin: &str) -> MandarinSingingSyllableDecomp {
    let trimmed = lyric_or_pinyin.trim();
    let mut py_input = trimmed.to_string();

    if let Some((_, exp_py)) = parse_annotated_hanzi_pinyin(trimmed) {
        py_input = exp_py.to_string();
    } else if trimmed.chars().any(is_hanzi_char) {
        let hanzi_only: Vec<char> = trimmed.chars().filter(|&c| is_hanzi_char(c)).collect();
        if hanzi_only.len() >= 2 && hanzi_only[hanzi_only.len() - 1] == '儿' {
            let stem_char = hanzi_only[hanzi_only.len() - 2];
            let stem_py = lookup_single_hanzi_pinyin(stem_char);
            let tone_digit = stem_py
                .chars()
                .last()
                .filter(|c| ('1'..='5').contains(c))
                .unwrap_or('1');
            let stem_base = stem_py.trim_end_matches(|c: char| ('0'..='5').contains(&c));
            py_input = format!("{stem_base}r{tone_digit}");
        } else if let Some(&ch0) = hanzi_only.first() {
            py_input = lookup_single_hanzi_pinyin(ch0);
        }
    }

    let parsed = parse_pinyin_sequence(&py_input, false);
    let syl = parsed.iter().find(|t| t.kind == PinyinTokenKind::Syllable);
    let initial = syl
        .and_then(|t| t.initial.clone())
        .unwrap_or_default();
    let final_str = syl
        .and_then(|t| t.final_str.clone())
        .unwrap_or_else(|| "a".to_string());
    let lexical_tone = syl.and_then(|t| t.tone).unwrap_or(1);

    let is_erhua = final_str.len() >= 2 && final_str.ends_with('r') && final_str != "er";
    let stem_final = if is_erhua {
        final_str[..final_str.len() - 1].to_string()
    } else {
        final_str.clone()
    };
    let stem_keys = resolve_stem_singing_vowel_keys(&initial, &stem_final);

    let ortho_stem = if initial == "y" {
        if stem_final == "v" {
            "yu".to_string()
        } else if let Some(rest) = stem_final.strip_prefix('v') {
            format!("yu{rest}")
        } else if matches!(stem_final.as_str(), "i" | "in" | "ing") {
            format!("y{stem_final}")
        } else if let Some(rest) = stem_final.strip_prefix('i') {
            format!("y{rest}")
        } else {
            format!("y{stem_final}")
        }
    } else if initial == "w" {
        if stem_final == "u" {
            "wu".to_string()
        } else if let Some(rest) = stem_final.strip_prefix('u') {
            format!("w{rest}")
        } else {
            format!("w{stem_final}")
        }
    } else if matches!(initial.as_str(), "j" | "q" | "x") && stem_final.starts_with('v') {
        format!("{initial}u{}", &stem_final[1..])
    } else {
        format!("{initial}{stem_final}")
    };

    let marked_stem = format_marked_pinyin(&ortho_stem, lexical_tone);
    let pinyin = if is_erhua {
        format!("{ortho_stem}{lexical_tone}r")
    } else {
        format!("{ortho_stem}{lexical_tone}")
    };
    let marked = if is_erhua {
        format!("{marked_stem}r")
    } else {
        marked_stem
    };
    let ipa = get_vowel_phone_ipa_for_syllable(&initial, &final_str).to_string();

    if is_erhua {
        let erhua_nucleus = match stem_keys.nucleus_key.as_str() {
            "er_a" => "a_mid".to_string(),
            "er_e" | "er_onset" => "e_mid".to_string(),
            _ => stem_keys.nucleus_key,
        };
        return MandarinSingingSyllableDecomp {
            initial,
            final_str,
            stem_final,
            lexical_tone,
            pinyin,
            marked,
            ipa,
            medial_key: stem_keys.medial_key,
            nucleus_key: erhua_nucleus,
            offglide_key: Some("er_r".to_string()),
            coda: None,
            is_erhua: true,
        };
    }

    MandarinSingingSyllableDecomp {
        initial,
        final_str,
        stem_final,
        lexical_tone,
        pinyin,
        marked,
        ipa,
        medial_key: stem_keys.medial_key,
        nucleus_key: stem_keys.nucleus_key,
        offglide_key: stem_keys.offglide_key,
        coda: stem_keys.coda,
        is_erhua: false,
    }
}

struct ClauseCharSlot {
    ch: char,
    note_index: Option<usize>,
    explicit_pinyin: Option<String>,
}

pub fn resolve_mandarin_singing_lyrics<S>(raw_note_lyrics: &[S]) -> Vec<ResolvedMandarinSingingNote>
where
    S: AsRef<str>,
{
    let count = raw_note_lyrics.len();
    let mut results: Vec<Option<ResolvedMandarinSingingNote>> = vec![None; count];
    let mut clause_slots: Vec<ClauseCharSlot> = Vec::new();
    let mut note_erhua_flags = vec![false; count];
    let mut note_display_texts = vec![String::new(); count];
    let mut seen_any_lyric = false;

    let singing_phrases = get_builtin_singing_polyphone_phrases();
    let phrase_buckets = get_builtin_singing_phrase_buckets();

    let flush_clause = |clause_slots: &mut Vec<ClauseCharSlot>,
                        results: &mut [Option<ResolvedMandarinSingingNote>],
                        note_erhua_flags: &[bool],
                        note_display_texts: &[String]| {
        if clause_slots.is_empty() {
            return;
        }
        let chars: Vec<char> = clause_slots.iter().map(|s| s.ch).collect();
        let mut pinyins: Vec<String> = Vec::with_capacity(chars.len());
        let mut locked = vec![false; chars.len()];

        for (k, slot) in clause_slots.iter().enumerate() {
            if let Some(ref exp_py) = slot.explicit_pinyin {
                pinyins.push(exp_py.clone());
                locked[k] = true;
            } else {
                pinyins.push(lookup_single_hanzi_pinyin(chars[k]));
            }
        }

        // Longest-match singing polyphone phrase scan (4 -> 3 -> 2 chars)
        let mut pos = 0usize;
        while pos < chars.len() {
            if locked[pos] {
                pos += 1;
                continue;
            }
            let mut matched_len = 0usize;
            for bucket in phrase_buckets {
                if bucket.is_empty() {
                    continue;
                }
                let len = bucket[0].chars().count();
                if pos + len > chars.len() {
                    continue;
                }
                if (0..len).any(|m| locked[pos + m]) {
                    continue;
                }
                let sub: String = chars[pos..pos + len].iter().collect();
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

        apply_contextual_polyphone_rules(&chars, &mut pinyins, &locked);

        for (k, slot) in clause_slots.iter().enumerate() {
            let Some(ni) = slot.note_index else { continue };
            let mut py = pinyins[k].clone();
            if note_erhua_flags[ni] && !py.ends_with('r') {
                let last_ch = py.chars().last();
                if let Some(td) = last_ch.filter(|c| ('0'..='5').contains(c)) {
                    let stem = &py[..py.len() - 1];
                    py = format!("{stem}r{td}");
                } else {
                    py.push('r');
                }
            }
            let decomp = decompose_mandarin_singing_syllable(&py);
            let disp = if note_display_texts[ni].is_empty() {
                slot.ch.to_string()
            } else {
                note_display_texts[ni].clone()
            };
            results[ni] = Some(ResolvedMandarinSingingNote {
                index: ni,
                kind: MandarinNoteKind::Lyric,
                raw_lyric: raw_note_lyrics[ni].as_ref().to_string(),
                display_text: disp,
                phonetic_text: decomp.marked.clone(),
                pinyin: decomp.pinyin,
                marked: decomp.marked,
                initial: decomp.initial,
                final_str: decomp.final_str,
                stem_final: decomp.stem_final,
                lexical_tone: decomp.lexical_tone,
                medial_key: decomp.medial_key,
                nucleus_key: decomp.nucleus_key,
                offglide_key: decomp.offglide_key,
                coda: decomp.coda,
                is_erhua: decomp.is_erhua,
            });
        }

        clause_slots.clear();
    };

    for i in 0..count {
        let raw_orig = raw_note_lyrics[i].as_ref();
        let raw = raw_orig.trim();
        let lower = raw.to_ascii_lowercase();

        if is_rest_token(&lower) {
            flush_clause(&mut clause_slots, &mut results, &note_erhua_flags, &note_display_texts);
            let is_br = is_breath_token(&lower);
            results[i] = Some(ResolvedMandarinSingingNote {
                index: i,
                kind: MandarinNoteKind::Rest,
                raw_lyric: raw_orig.to_string(),
                display_text: if is_br {
                    "换气".to_string()
                } else {
                    String::new()
                },
                phonetic_text: String::new(),
                pinyin: String::new(),
                marked: String::new(),
                initial: String::new(),
                final_str: String::new(),
                stem_final: String::new(),
                lexical_tone: 0,
                medial_key: None,
                nucleus_key: "a_mid".to_string(),
                offglide_key: None,
                coda: None,
                is_erhua: false,
            });
            continue;
        }

        if is_melisma_token(raw) && seen_any_lyric {
            results[i] = Some(ResolvedMandarinSingingNote {
                index: i,
                kind: MandarinNoteKind::Melisma,
                raw_lyric: raw_orig.to_string(),
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                pinyin: String::new(),
                marked: "-".to_string(),
                initial: String::new(),
                final_str: String::new(),
                stem_final: String::new(),
                lexical_tone: 0,
                medial_key: None,
                nucleus_key: "a_mid".to_string(),
                offglide_key: None,
                coda: None,
                is_erhua: false,
            });
            continue;
        }

        seen_any_lyric = true;

        if let Some((hz_part, exp_py)) = parse_annotated_hanzi_pinyin(raw) {
            let hz_chars: Vec<char> = hz_part.chars().filter(|&c| is_hanzi_char(c)).collect();
            let is_er = hz_chars.len() >= 2 && hz_chars[hz_chars.len() - 1] == '儿';
            let main_char = if is_er {
                hz_chars[hz_chars.len() - 2]
            } else {
                hz_chars.first().copied().unwrap_or('啊')
            };
            note_display_texts[i] = if hz_chars.is_empty() {
                main_char.to_string()
            } else {
                hz_chars.iter().collect()
            };
            let py_trimmed_digits = exp_py.trim_end_matches(|c: char| ('0'..='5').contains(&c));
            note_erhua_flags[i] = is_er
                || (py_trimmed_digits.len() >= 2
                    && (py_trimmed_digits.ends_with('r') || py_trimmed_digits.ends_with('R'))
                    && !py_trimmed_digits.eq_ignore_ascii_case("er"));
            clause_slots.push(ClauseCharSlot {
                ch: main_char,
                note_index: Some(i),
                explicit_pinyin: Some(exp_py.to_string()),
            });
            continue;
        }

        if raw.chars().any(is_hanzi_char) {
            let hz_chars: Vec<char> = raw.chars().filter(|&c| is_hanzi_char(c)).collect();
            if hz_chars.len() >= 2 && hz_chars[hz_chars.len() - 1] == '儿' {
                for &prefix_ch in &hz_chars[..hz_chars.len() - 2] {
                    clause_slots.push(ClauseCharSlot {
                        ch: prefix_ch,
                        note_index: None,
                        explicit_pinyin: None,
                    });
                }
                let stem_char = hz_chars[hz_chars.len() - 2];
                note_display_texts[i] = hz_chars.iter().collect();
                note_erhua_flags[i] = true;
                clause_slots.push(ClauseCharSlot {
                    ch: stem_char,
                    note_index: Some(i),
                    explicit_pinyin: None,
                });
            } else {
                let ch = hz_chars.first().copied().unwrap_or('啊');
                note_display_texts[i] = ch.to_string();
                clause_slots.push(ClauseCharSlot {
                    ch,
                    note_index: Some(i),
                    explicit_pinyin: None,
                });
            }
            continue;
        }

        // Pure Pinyin or Latin note token
        flush_clause(&mut clause_slots, &mut results, &note_erhua_flags, &note_display_texts);
        let decomp = decompose_mandarin_singing_syllable(if raw.is_empty() { "a1" } else { raw });
        let disp = if !decomp.marked.is_empty() {
            decomp.marked.clone()
        } else if !raw.is_empty() {
            raw.to_string()
        } else {
            "a".to_string()
        };
        let phon = if !decomp.marked.is_empty() {
            decomp.marked.clone()
        } else {
            decomp.ipa.clone()
        };
        results[i] = Some(ResolvedMandarinSingingNote {
            index: i,
            kind: MandarinNoteKind::Lyric,
            raw_lyric: raw_orig.to_string(),
            display_text: disp,
            phonetic_text: phon,
            pinyin: decomp.pinyin,
            marked: decomp.marked,
            initial: decomp.initial,
            final_str: decomp.final_str,
            stem_final: decomp.stem_final,
            lexical_tone: decomp.lexical_tone,
            medial_key: decomp.medial_key,
            nucleus_key: decomp.nucleus_key,
            offglide_key: decomp.offglide_key,
            coda: decomp.coda,
            is_erhua: decomp.is_erhua,
        });
    }

    flush_clause(&mut clause_slots, &mut results, &note_erhua_flags, &note_display_texts);

    let fallback = decompose_mandarin_singing_syllable("a1");
    results
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.unwrap_or_else(|| ResolvedMandarinSingingNote {
                index: idx,
                kind: MandarinNoteKind::Lyric,
                raw_lyric: raw_note_lyrics[idx].as_ref().to_string(),
                display_text: "啊".to_string(),
                phonetic_text: fallback.marked.clone(),
                pinyin: fallback.pinyin.clone(),
                marked: fallback.marked.clone(),
                initial: fallback.initial.clone(),
                final_str: fallback.final_str.clone(),
                stem_final: fallback.stem_final.clone(),
                lexical_tone: fallback.lexical_tone,
                medial_key: fallback.medial_key.clone(),
                nucleus_key: fallback.nucleus_key.clone(),
                offglide_key: fallback.offglide_key.clone(),
                coda: fallback.coda.clone(),
                is_erhua: false,
            })
        })
        .collect()
}
