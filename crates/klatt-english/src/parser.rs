use crate::acoustic_tables::{english_consonant_spec, english_vowel_def};
use crate::lexicon::{
    english_number_to_word_arpabets, fallback_english_word_to_arpabet, is_arpabet_consonant,
    is_arpabet_vowel, is_known_acronym, is_numeric_literal_str, lookup_clause_final_enclitic,
    lookup_connected_reduction, lookup_english_lexicon_owned, lookup_letter_name,
    lookup_pronounceable_acronym, lookup_weak_form, resolve_external_english_g2p,
    spell_acronym_to_word_arpabets,
};
use crate::types::{EnglishG2PResult, EnglishStructuredInput, ParsedEnglishToken};

#[derive(Debug, Clone)]
pub struct PhoneItem {
    pub is_vowel: bool,
    pub sym: String,
    pub stress: Option<u8>,
    pub default_stress: Option<u8>,
    pub force_asp: bool,
    pub syl_break_before: bool,
    pub syl_break_before_only: bool,
}

#[derive(Debug, Clone, Copy)]
enum IpaTokenInfo {
    Cons {
        sym: &'static str,
        force_asp: bool,
    },
    ConsCluster(&'static [&'static str]),
    Vowel {
        sym: &'static str,
        default_stress: Option<u8>,
    },
}

const IPA_TOKEN_LIST: &[(&str, IpaTokenInfo)] = &[
    (
        "t\u{0361}ʃ",
        IpaTokenInfo::Cons {
            sym: "CH",
            force_asp: false,
        },
    ),
    (
        "t\u{035C}ʃ",
        IpaTokenInfo::Cons {
            sym: "CH",
            force_asp: false,
        },
    ),
    (
        "d\u{0361}ʒ",
        IpaTokenInfo::Cons {
            sym: "JH",
            force_asp: false,
        },
    ),
    (
        "d\u{035C}ʒ",
        IpaTokenInfo::Cons {
            sym: "JH",
            force_asp: false,
        },
    ),
    (
        "tʃ",
        IpaTokenInfo::Cons {
            sym: "CH",
            force_asp: false,
        },
    ),
    (
        "dʒ",
        IpaTokenInfo::Cons {
            sym: "JH",
            force_asp: false,
        },
    ),
    (
        "pʰ",
        IpaTokenInfo::Cons {
            sym: "P",
            force_asp: true,
        },
    ),
    (
        "tʰ",
        IpaTokenInfo::Cons {
            sym: "T",
            force_asp: true,
        },
    ),
    (
        "kʰ",
        IpaTokenInfo::Cons {
            sym: "K",
            force_asp: true,
        },
    ),
    ("hw", IpaTokenInfo::ConsCluster(&["HH", "W"])),
    (
        "eɪ",
        IpaTokenInfo::Vowel {
            sym: "EY",
            default_stress: None,
        },
    ),
    (
        "aɪ",
        IpaTokenInfo::Vowel {
            sym: "AY",
            default_stress: None,
        },
    ),
    (
        "ɑɪ",
        IpaTokenInfo::Vowel {
            sym: "AY",
            default_stress: None,
        },
    ),
    (
        "ɔɪ",
        IpaTokenInfo::Vowel {
            sym: "OY",
            default_stress: None,
        },
    ),
    (
        "oɪ",
        IpaTokenInfo::Vowel {
            sym: "OY",
            default_stress: None,
        },
    ),
    (
        "aʊ",
        IpaTokenInfo::Vowel {
            sym: "AW",
            default_stress: None,
        },
    ),
    (
        "ɑʊ",
        IpaTokenInfo::Vowel {
            sym: "AW",
            default_stress: None,
        },
    ),
    (
        "oʊ",
        IpaTokenInfo::Vowel {
            sym: "OW",
            default_stress: None,
        },
    ),
    (
        "əʊ",
        IpaTokenInfo::Vowel {
            sym: "OW",
            default_stress: None,
        },
    ),
    (
        "ɜ˞ː",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "ɝː",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "ɜ˞",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "ɜː",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "ə˞",
        IpaTokenInfo::Vowel {
            sym: "AXR",
            default_stress: None,
        },
    ),
    (
        "ɚ",
        IpaTokenInfo::Vowel {
            sym: "AXR",
            default_stress: Some(0),
        },
    ),
    (
        "ɝ",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "iː",
        IpaTokenInfo::Vowel {
            sym: "IY",
            default_stress: None,
        },
    ),
    (
        "uː",
        IpaTokenInfo::Vowel {
            sym: "UW",
            default_stress: None,
        },
    ),
    (
        "ɑː",
        IpaTokenInfo::Vowel {
            sym: "AA",
            default_stress: None,
        },
    ),
    (
        "ɔː",
        IpaTokenInfo::Vowel {
            sym: "AO",
            default_stress: None,
        },
    ),
    (
        "æː",
        IpaTokenInfo::Vowel {
            sym: "AE",
            default_stress: None,
        },
    ),
    (
        "ɪ",
        IpaTokenInfo::Vowel {
            sym: "IH",
            default_stress: None,
        },
    ),
    (
        "i",
        IpaTokenInfo::Vowel {
            sym: "IY",
            default_stress: None,
        },
    ),
    (
        "ɛ",
        IpaTokenInfo::Vowel {
            sym: "EH",
            default_stress: None,
        },
    ),
    (
        "e",
        IpaTokenInfo::Vowel {
            sym: "EH",
            default_stress: None,
        },
    ),
    (
        "æ",
        IpaTokenInfo::Vowel {
            sym: "AE",
            default_stress: None,
        },
    ),
    (
        "ɑ",
        IpaTokenInfo::Vowel {
            sym: "AA",
            default_stress: None,
        },
    ),
    (
        "ɒ",
        IpaTokenInfo::Vowel {
            sym: "AA",
            default_stress: None,
        },
    ),
    (
        "a",
        IpaTokenInfo::Vowel {
            sym: "AE",
            default_stress: None,
        },
    ),
    (
        "ɔ",
        IpaTokenInfo::Vowel {
            sym: "AO",
            default_stress: None,
        },
    ),
    (
        "ʌ",
        IpaTokenInfo::Vowel {
            sym: "AH",
            default_stress: None,
        },
    ),
    (
        "ɐ",
        IpaTokenInfo::Vowel {
            sym: "AH",
            default_stress: None,
        },
    ),
    (
        "ə",
        IpaTokenInfo::Vowel {
            sym: "AX",
            default_stress: Some(0),
        },
    ),
    (
        "ɜ",
        IpaTokenInfo::Vowel {
            sym: "ER",
            default_stress: None,
        },
    ),
    (
        "ʊ",
        IpaTokenInfo::Vowel {
            sym: "UH",
            default_stress: None,
        },
    ),
    (
        "u",
        IpaTokenInfo::Vowel {
            sym: "UW",
            default_stress: None,
        },
    ),
    (
        "o",
        IpaTokenInfo::Vowel {
            sym: "OW",
            default_stress: None,
        },
    ),
    (
        "ɨ",
        IpaTokenInfo::Vowel {
            sym: "IX",
            default_stress: Some(0),
        },
    ),
    (
        "ʃ",
        IpaTokenInfo::Cons {
            sym: "SH",
            force_asp: false,
        },
    ),
    (
        "ʒ",
        IpaTokenInfo::Cons {
            sym: "ZH",
            force_asp: false,
        },
    ),
    (
        "θ",
        IpaTokenInfo::Cons {
            sym: "TH",
            force_asp: false,
        },
    ),
    (
        "ð",
        IpaTokenInfo::Cons {
            sym: "DH",
            force_asp: false,
        },
    ),
    (
        "ŋ",
        IpaTokenInfo::Cons {
            sym: "NG",
            force_asp: false,
        },
    ),
    (
        "ɹ",
        IpaTokenInfo::Cons {
            sym: "R",
            force_asp: false,
        },
    ),
    (
        "ɻ",
        IpaTokenInfo::Cons {
            sym: "R",
            force_asp: false,
        },
    ),
    (
        "r",
        IpaTokenInfo::Cons {
            sym: "R",
            force_asp: false,
        },
    ),
    (
        "ɫ",
        IpaTokenInfo::Cons {
            sym: "L_DARK",
            force_asp: false,
        },
    ),
    (
        "l",
        IpaTokenInfo::Cons {
            sym: "L",
            force_asp: false,
        },
    ),
    (
        "ɡ",
        IpaTokenInfo::Cons {
            sym: "G",
            force_asp: false,
        },
    ),
    (
        "g",
        IpaTokenInfo::Cons {
            sym: "G",
            force_asp: false,
        },
    ),
    (
        "ɾ",
        IpaTokenInfo::Cons {
            sym: "DX",
            force_asp: false,
        },
    ),
    (
        "ʍ",
        IpaTokenInfo::Cons {
            sym: "W",
            force_asp: false,
        },
    ),
    (
        "p",
        IpaTokenInfo::Cons {
            sym: "P",
            force_asp: false,
        },
    ),
    (
        "b",
        IpaTokenInfo::Cons {
            sym: "B",
            force_asp: false,
        },
    ),
    (
        "t",
        IpaTokenInfo::Cons {
            sym: "T",
            force_asp: false,
        },
    ),
    (
        "d",
        IpaTokenInfo::Cons {
            sym: "D",
            force_asp: false,
        },
    ),
    (
        "k",
        IpaTokenInfo::Cons {
            sym: "K",
            force_asp: false,
        },
    ),
    (
        "f",
        IpaTokenInfo::Cons {
            sym: "F",
            force_asp: false,
        },
    ),
    (
        "v",
        IpaTokenInfo::Cons {
            sym: "V",
            force_asp: false,
        },
    ),
    (
        "s",
        IpaTokenInfo::Cons {
            sym: "S",
            force_asp: false,
        },
    ),
    (
        "z",
        IpaTokenInfo::Cons {
            sym: "Z",
            force_asp: false,
        },
    ),
    (
        "h",
        IpaTokenInfo::Cons {
            sym: "HH",
            force_asp: false,
        },
    ),
    (
        "ɦ",
        IpaTokenInfo::Cons {
            sym: "HH",
            force_asp: false,
        },
    ),
    (
        "m",
        IpaTokenInfo::Cons {
            sym: "M",
            force_asp: false,
        },
    ),
    (
        "n",
        IpaTokenInfo::Cons {
            sym: "N",
            force_asp: false,
        },
    ),
    (
        "w",
        IpaTokenInfo::Cons {
            sym: "W",
            force_asp: false,
        },
    ),
    (
        "j",
        IpaTokenInfo::Cons {
            sym: "Y",
            force_asp: false,
        },
    ),
];

#[inline]
pub const fn is_ipa_special_char(c: char) -> bool {
    matches!(
        c,
        'ʃ' | 'ʒ'
            | 'θ'
            | 'ð'
            | 'ŋ'
            | 'ɹ'
            | 'ɻ'
            | 'ɫ'
            | 'ɪ'
            | 'ɛ'
            | 'æ'
            | 'ɑ'
            | 'ɒ'
            | 'ɔ'
            | 'ʊ'
            | 'ʌ'
            | 'ɐ'
            | 'ə'
            | 'ɜ'
            | 'ɚ'
            | 'ɝ'
            | 'ɨ'
            | 'ˈ'
            | 'ˌ'
            | 'ː'
            | 'ʰ'
            | 'ɡ'
            | 'ɾ'
            | 'ʍ'
            | 'ɦ'
            | '\u{0361}'
            | '\u{035C}'
    )
}

#[inline]
pub fn has_ipa_special(s: &str) -> bool {
    s.chars().any(is_ipa_special_char)
}

pub fn is_valid_english_onset_strs(cons_list: &[&str]) -> bool {
    match cons_list.len() {
        0 => true,
        1 => cons_list[0] != "NG" && cons_list[0] != "L_DARK",
        2 => matches!(
            (cons_list[0], cons_list[1]),
            ("P", "L")
                | ("P", "R")
                | ("B", "L")
                | ("B", "R")
                | ("T", "R")
                | ("D", "R")
                | ("K", "L")
                | ("K", "R")
                | ("G", "L")
                | ("G", "R")
                | ("F", "L")
                | ("F", "R")
                | ("TH", "R")
                | ("SH", "R")
                | ("T", "W")
                | ("D", "W")
                | ("K", "W")
                | ("G", "W")
                | ("S", "W")
                | ("TH", "W")
                | ("S", "P")
                | ("S", "T")
                | ("S", "K")
                | ("S", "M")
                | ("S", "N")
                | ("S", "L")
                | ("S", "F")
                | ("P", "Y")
                | ("B", "Y")
                | ("T", "Y")
                | ("D", "Y")
                | ("K", "Y")
                | ("G", "Y")
                | ("F", "Y")
                | ("V", "Y")
                | ("M", "Y")
                | ("N", "Y")
                | ("HH", "Y")
                | ("HH", "W")
        ),
        3 => matches!(
            (cons_list[0], cons_list[1], cons_list[2]),
            ("S", "P", "R")
                | ("S", "P", "L")
                | ("S", "T", "R")
                | ("S", "K", "R")
                | ("S", "K", "W")
                | ("S", "K", "Y")
                | ("S", "P", "Y")
                | ("S", "T", "Y")
        ),
        _ => false,
    }
}

pub fn is_valid_english_onset(cons_list: &[String]) -> bool {
    let refs: Vec<&str> = cons_list.iter().map(String::as_str).collect();
    is_valid_english_onset_strs(&refs)
}

pub fn is_aspirated_onset_stop_ext(
    sym: &str,
    idx_in_onset: usize,
    onset_arr: &[String],
    stress: u8,
    force_asp: bool,
    word_initial: bool,
) -> bool {
    if sym == "P_ASP" || sym == "T_ASP" || sym == "K_ASP" {
        return true;
    }
    if sym != "P" && sym != "T" && sym != "K" {
        return false;
    }
    let after_s = idx_in_onset > 0 && onset_arr[idx_in_onset - 1] == "S";
    if after_s {
        return false;
    }
    if force_asp {
        return true;
    }
    if stress > 0 {
        return true;
    }
    if word_initial && idx_in_onset == 0 {
        return true;
    }
    false
}

pub fn is_aspirated_onset_stop(onset: &[String], idx: usize, stress: u8) -> bool {
    let Some(sym) = onset.get(idx).map(String::as_str) else {
        return false;
    };
    is_aspirated_onset_stop_ext(sym, idx, onset, stress, false, false)
}

pub fn format_phone_ipa_positional(
    sym: &str,
    position: &str,
    after_s: bool,
    stressed: bool,
    word_initial: bool,
    force_asp: bool,
) -> String {
    if let Some(vdef) = english_vowel_def(sym) {
        return vdef.ipa.to_string();
    }
    if sym == "P" || sym == "T" || sym == "K" {
        let asp = position == "onset" && !after_s && (force_asp || stressed || word_initial);
        let base = sym.to_ascii_lowercase();
        return if asp { format!("{base}ʰ") } else { base };
    }
    if sym == "L" {
        return if position == "coda" {
            "ɫ".to_string()
        } else {
            "l".to_string()
        };
    }
    if sym == "L_DARK" {
        return "ɫ".to_string();
    }
    if sym == "L_CLEAR" {
        return "l".to_string();
    }
    if let Some(cspec) = english_consonant_spec(sym) {
        return cspec.ipa.to_string();
    }
    sym.to_ascii_lowercase()
}

pub fn format_phone_ipa(phone: &str, role: Option<&str>) -> String {
    let sym = phone.trim().trim_end_matches(['0', '1', '2']);
    if let Some(vdef) = english_vowel_def(sym) {
        return vdef.ipa.to_string();
    }

    let r = role.unwrap_or("onset");
    let is_unreleased = r == "coda_stop_unreleased" || r == "unreleased";
    let is_coda = is_unreleased || r == "coda" || r.starts_with("coda_");
    let is_unasp_onset =
        r == "stop_release" || r == "onset_unasp" || r == "post_s" || r == "liaison";

    if r == "tap" && (sym == "T" || sym == "D" || sym == "DX" || sym == "T_UNASP") {
        return "ɾ".to_string();
    }

    let base_ipa = if sym == "P" || sym == "T" || sym == "K" {
        let lower = sym.to_ascii_lowercase();
        if !is_coda && !is_unasp_onset {
            format!("{lower}ʰ")
        } else {
            lower
        }
    } else if sym == "P_UNASP" || sym == "T_UNASP" || sym == "K_UNASP" {
        sym[..1].to_ascii_lowercase()
    } else if sym == "P_ASP" || sym == "T_ASP" || sym == "K_ASP" {
        if is_coda || is_unasp_onset {
            sym[..1].to_ascii_lowercase()
        } else {
            format!("{}ʰ", sym[..1].to_ascii_lowercase())
        }
    } else if sym == "L" {
        if is_coda {
            "ɫ".to_string()
        } else {
            "l".to_string()
        }
    } else if sym == "L_DARK" {
        "ɫ".to_string()
    } else if sym == "L_CLEAR" {
        "l".to_string()
    } else if let Some(cspec) = english_consonant_spec(sym) {
        cspec.ipa.to_string()
    } else {
        sym.to_ascii_lowercase()
    };

    if is_unreleased && !base_ipa.ends_with('\u{031A}') {
        let clean = base_ipa.trim_end_matches('ʰ');
        format!("{clean}\u{031A}")
    } else {
        base_ipa
    }
}

pub fn syllabify_word_phones(
    raw_items: &[PhoneItem],
    display_word: &str,
) -> Vec<ParsedEnglishToken> {
    let mut items: Vec<PhoneItem> = raw_items.to_vec();
    let mut v_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| if it.is_vowel { Some(i) } else { None })
        .collect();

    if v_indices.is_empty() {
        items.push(PhoneItem {
            is_vowel: true,
            sym: "AX".to_string(),
            stress: Some(0),
            default_stress: None,
            force_asp: false,
            syl_break_before: false,
            syl_break_before_only: false,
        });
        v_indices.push(items.len() - 1);
    }

    let has_any_explicit_stress = v_indices.iter().any(|&idx| items[idx].stress.is_some());
    if !has_any_explicit_stress {
        if v_indices.len() == 1 {
            let idx = v_indices[0];
            items[idx].stress = Some(items[idx].default_stress.unwrap_or(1));
        } else {
            let mut assigned = false;
            for &idx in &v_indices {
                if !assigned
                    && items[idx].sym != "AX"
                    && items[idx].sym != "AXR"
                    && items[idx].default_stress != Some(0)
                {
                    items[idx].stress = Some(1);
                    assigned = true;
                } else {
                    items[idx].stress = Some(0);
                }
            }
            if !assigned {
                items[v_indices[0]].stress = Some(1);
            }
        }
    } else {
        for &idx in &v_indices {
            if items[idx].stress.is_none() {
                items[idx].stress = Some(items[idx].default_stress.unwrap_or(0));
            }
        }
    }

    let num_syl = v_indices.len();
    let mut syllables: Vec<ParsedEnglishToken> = (0..num_syl)
        .map(|k| {
            let v_item = &items[v_indices[k]];
            let stress = v_item.stress.unwrap_or(0);
            let mut v_sym = v_item.sym.as_str();
            if v_sym == "AH" && stress == 0 {
                v_sym = "AX";
            } else if v_sym == "ER" && stress == 0 {
                v_sym = "AXR";
            } else if v_sym == "AX" && stress > 0 {
                v_sym = "AH";
            } else if v_sym == "AXR" && stress > 0 {
                v_sym = "ER";
            }
            ParsedEnglishToken {
                kind: "syllable".to_string(),
                word: display_word.to_string(),
                syllable_index: k,
                word_syl_count: num_syl,
                word_initial: k == 0,
                word_final: k + 1 == num_syl,
                stress,
                onset: Vec::new(),
                onset_force_asp: Vec::new(),
                nucleus: v_sym.to_string(),
                coda: Vec::new(),
                ..ParsedEnglishToken::default()
            }
        })
        .collect();

    for it in &items[..v_indices[0]] {
        syllables[0].onset.push(it.sym.clone());
        syllables[0].onset_force_asp.push(it.force_asp);
    }

    for k in 0..(num_syl - 1) {
        let c_start = v_indices[k] + 1;
        let c_end = v_indices[k + 1];
        let cluster = &items[c_start..c_end];
        if cluster.is_empty() {
            continue;
        }

        let mut explicit_split: Option<usize> = None;
        for (m, c) in cluster.iter().enumerate() {
            if c.syl_break_before {
                explicit_split = Some(m);
                break;
            }
        }
        if explicit_split.is_none() && items[c_end].syl_break_before_only {
            explicit_split = Some(cluster.len());
        }

        let split_idx = if let Some(exp) = explicit_split {
            let cand: Vec<&str> = cluster[exp..].iter().map(|c| c.sym.as_str()).collect();
            if is_valid_english_onset_strs(&cand) {
                exp
            } else {
                find_maximal_onset_split(cluster)
            }
        } else {
            find_maximal_onset_split(cluster)
        };

        for c in &cluster[..split_idx] {
            syllables[k].coda.push(c.sym.clone());
        }
        for c in &cluster[split_idx..] {
            syllables[k + 1].onset.push(c.sym.clone());
            syllables[k + 1].onset_force_asp.push(c.force_asp);
        }
    }

    for it in &items[(v_indices[num_syl - 1] + 1)..] {
        syllables[num_syl - 1].coda.push(it.sym.clone());
    }

    for (k, s) in syllables.iter_mut().enumerate() {
        for c in &mut s.coda {
            if c == "L" {
                *c = "L_DARK".to_string();
            }
        }
        let stress_mark = match s.stress {
            1 => "ˈ",
            2 => "ˌ",
            _ => "",
        };
        let mut onset_ipa = String::new();
        for (idx, sym) in s.onset.iter().enumerate() {
            let after_s = idx > 0 && s.onset[idx - 1] == "S";
            let force_asp = s.onset_force_asp.get(idx).copied().unwrap_or(false);
            onset_ipa.push_str(&format_phone_ipa_positional(
                sym,
                "onset",
                after_s,
                s.stress > 0,
                s.word_initial && idx == 0,
                force_asp,
            ));
        }
        let nuc_ipa =
            format_phone_ipa_positional(&s.nucleus, "nucleus", false, s.stress > 0, false, false);
        let mut coda_ipa = String::new();
        for sym in &s.coda {
            coda_ipa.push_str(&format_phone_ipa_positional(
                sym,
                "coda",
                false,
                s.stress > 0,
                false,
                false,
            ));
        }
        s.ipa = format!("{stress_mark}{onset_ipa}{nuc_ipa}{coda_ipa}");

        let mut arpa_parts: Vec<String> = s.onset.clone();
        arpa_parts.push(format!("{}{}", s.nucleus, s.stress));
        for c in &s.coda {
            arpa_parts.push(if c == "L_DARK" {
                "L".to_string()
            } else {
                c.clone()
            });
        }
        s.arpabet = arpa_parts.join(" ");

        s.syllable_text = if num_syl == 1 {
            if !display_word.is_empty() {
                display_word.to_string()
            } else {
                s.ipa.clone()
            }
        } else if !display_word.is_empty() {
            if k == 0 {
                display_word.to_string()
            } else {
                format!("{display_word}({})", k + 1)
            }
        } else {
            s.ipa.clone()
        };
    }

    syllables
}

fn find_maximal_onset_split(cluster: &[PhoneItem]) -> usize {
    for m in 0..cluster.len() {
        let cand: Vec<&str> = cluster[m..].iter().map(|c| c.sym.as_str()).collect();
        if is_valid_english_onset_strs(&cand) {
            return m;
        }
    }
    cluster.len()
}

pub fn parse_ipa_word(raw_ipa: &str, display_word: &str) -> Vec<ParsedEnglishToken> {
    let stripped = raw_ipa.trim_matches(|c: char| matches!(c, '/' | '[' | ']'));
    let s = stripped.trim();
    if s.is_empty() {
        return Vec::new();
    }

    let mut items: Vec<PhoneItem> = Vec::new();
    let mut pending_stress: Option<u8> = None;
    let mut pending_break = false;
    let mut i = 0usize;

    while i < s.len() {
        let rem = &s[i..];
        let ch = rem.chars().next().unwrap();

        if ch == 'ˈ' || ch == '\'' {
            pending_stress = Some(1);
            pending_break = items.iter().any(|it| it.is_vowel);
            i += ch.len_utf8();
            continue;
        }
        if ch == 'ˌ' {
            pending_stress = Some(2);
            pending_break = items.iter().any(|it| it.is_vowel);
            i += ch.len_utf8();
            continue;
        }
        if ch == '.' || ch == '-' || ch.is_whitespace() {
            pending_break = items.iter().any(|it| it.is_vowel);
            i += ch.len_utf8();
            continue;
        }
        if ch == 'ː' || ch == ':' {
            if let Some(prev) = items.last_mut() {
                if prev.is_vowel {
                    if prev.sym == "IH" {
                        prev.sym = "IY".to_string();
                    } else if prev.sym == "UH" {
                        prev.sym = "UW".to_string();
                    }
                }
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '˞' {
            if let Some(prev) = items.last_mut() {
                if prev.is_vowel {
                    prev.sym = if prev.sym == "AX" {
                        "AXR".to_string()
                    } else {
                        "ER".to_string()
                    };
                }
            }
            i += ch.len_utf8();
            continue;
        }

        let mut matched = false;
        for &(pat, info) in IPA_TOKEN_LIST {
            if rem.starts_with(pat) {
                match info {
                    IpaTokenInfo::ConsCluster(syms) => {
                        for (idx, &sym) in syms.iter().enumerate() {
                            items.push(PhoneItem {
                                is_vowel: false,
                                sym: sym.to_string(),
                                stress: None,
                                default_stress: None,
                                force_asp: false,
                                syl_break_before: if idx == 0 { pending_break } else { false },
                                syl_break_before_only: false,
                            });
                        }
                        pending_break = false;
                    }
                    IpaTokenInfo::Cons { sym, force_asp } => {
                        items.push(PhoneItem {
                            is_vowel: false,
                            sym: sym.to_string(),
                            stress: None,
                            default_stress: None,
                            force_asp,
                            syl_break_before: pending_break,
                            syl_break_before_only: false,
                        });
                        pending_break = false;
                    }
                    IpaTokenInfo::Vowel {
                        sym,
                        default_stress,
                    } => {
                        items.push(PhoneItem {
                            is_vowel: true,
                            sym: sym.to_string(),
                            stress: pending_stress,
                            default_stress,
                            force_asp: false,
                            syl_break_before: false,
                            syl_break_before_only: pending_break,
                        });
                        pending_stress = None;
                        pending_break = false;
                    }
                }
                i += pat.len();
                matched = true;
                break;
            }
        }
        if !matched {
            i += ch.len_utf8();
        }
    }

    if items.is_empty() {
        return Vec::new();
    }
    let disp = if !display_word.is_empty() {
        display_word
    } else {
        stripped
    };
    syllabify_word_phones(&items, disp)
}

fn split_arpabet_phone_stress(token: &str) -> Option<(&str, Option<u8>)> {
    if token.is_empty() {
        return None;
    }
    let bytes = token.as_bytes();
    let (base, stress) = if matches!(bytes[bytes.len() - 1], b'0' | b'1' | b'2') {
        (
            &token[..token.len() - 1],
            Some(bytes[bytes.len() - 1] - b'0'),
        )
    } else {
        (token, None)
    };
    if base.is_empty() || !base.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_') {
        return None;
    }
    Some((base, stress))
}

pub fn parse_arpabet_tokens(
    arpa_tokens: &[&str],
    display_words: &[&str],
) -> Vec<ParsedEnglishToken> {
    let mut items: Vec<PhoneItem> = Vec::new();
    for &raw in arpa_tokens {
        let clean: String = raw
            .chars()
            .filter_map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    Some(c.to_ascii_uppercase())
                } else {
                    None
                }
            })
            .collect();
        if clean.is_empty() {
            continue;
        }
        let Some((base, stress_digit)) = split_arpabet_phone_stress(&clean) else {
            continue;
        };
        if is_arpabet_vowel(base) {
            let stress = stress_digit.unwrap_or(if base == "AX" || base == "AXR" { 0 } else { 1 });
            items.push(PhoneItem {
                is_vowel: true,
                sym: base.to_string(),
                stress: Some(stress),
                default_stress: None,
                force_asp: false,
                syl_break_before: false,
                syl_break_before_only: false,
            });
        } else if is_arpabet_consonant(base) {
            items.push(PhoneItem {
                is_vowel: false,
                sym: base.to_string(),
                stress: None,
                default_stress: None,
                force_asp: false,
                syl_break_before: false,
                syl_break_before_only: false,
            });
        }
    }
    if items.is_empty() {
        return Vec::new();
    }
    let label = if display_words.len() == 1 {
        display_words[0]
    } else {
        ""
    };
    syllabify_word_phones(&items, label)
}

pub fn parse_arpabet_string(arpabet: &str, word: Option<&str>) -> Vec<ParsedEnglishToken> {
    let toks: Vec<&str> = arpabet.split_whitespace().collect();
    let disp_buf = [word.unwrap_or("")];
    let disp_slice: &[&str] = if !disp_buf[0].is_empty() {
        &disp_buf
    } else {
        &[]
    };
    parse_arpabet_tokens(&toks, disp_slice)
}

fn is_valid_arpabet_phone_list(tokens: &[&str]) -> bool {
    if tokens.is_empty() {
        return false;
    }
    let mut has_stress_digit = false;
    let mut all_upper = true;
    let mut has_vowel = false;

    for &tok in tokens {
        if tok.chars().any(|c| c.is_ascii_lowercase()) {
            all_upper = false;
        }
        let Some((base_raw, stress)) = split_arpabet_phone_stress(tok) else {
            return false;
        };
        let base_upper = base_raw.to_ascii_uppercase();
        let is_v = is_arpabet_vowel(&base_upper);
        let is_c = is_arpabet_consonant(&base_upper);
        if !is_v && !is_c {
            return false;
        }
        if is_v {
            has_vowel = true;
        }
        if stress.is_some() {
            has_stress_digit = true;
        }
    }

    if has_stress_digit {
        return true;
    }
    if all_upper && tokens.len() >= 2 {
        return true;
    }
    if all_upper && tokens.len() == 1 && has_vowel {
        return true;
    }
    false
}

fn parse_external_g2p_result(
    g2p_res: &EnglishG2PResult,
    display_word: &str,
) -> Vec<ParsedEnglishToken> {
    match g2p_res {
        EnglishG2PResult::Tokens(arr) => {
            let trimmed_arr: Vec<&str> = arr
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if trimmed_arr.is_empty() {
                return Vec::new();
            }
            if is_valid_arpabet_phone_list(&trimmed_arr) {
                let disp = if display_word.is_empty() {
                    Vec::new()
                } else {
                    vec![display_word]
                };
                return parse_arpabet_tokens(&trimmed_arr, &disp);
            }
            parse_ipa_word(&trimmed_arr.join(""), display_word)
        }
        EnglishG2PResult::Text(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Vec::new();
            }
            if trimmed.starts_with('/') || trimmed.starts_with('[') || has_ipa_special(trimmed) {
                return parse_ipa_word(trimmed, display_word);
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if is_valid_arpabet_phone_list(&parts) {
                let disp = if display_word.is_empty() {
                    Vec::new()
                } else {
                    vec![display_word]
                };
                return parse_arpabet_tokens(&parts, &disp);
            }
            parse_ipa_word(trimmed, display_word)
        }
    }
}

fn is_arpabet_span(words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let mut has_stressed_vowel = false;
    let mut has_distinctive = false;

    for &w in words {
        let Some((base, stress)) = split_arpabet_phone_stress(w) else {
            return false;
        };
        if !base.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
            return false;
        }
        let is_vowel = is_arpabet_vowel(base);
        let is_consonant = is_arpabet_consonant(base);
        if !is_vowel && !is_consonant {
            return false;
        }
        if stress.is_some() {
            if !is_vowel {
                return false;
            }
            has_stressed_vowel = true;
        }
        if matches!(
            base,
            "SH" | "ZH"
                | "TH"
                | "DH"
                | "HH"
                | "NG"
                | "IY"
                | "IH"
                | "IX"
                | "EY"
                | "EH"
                | "AE"
                | "AA"
                | "AO"
                | "OW"
                | "OY"
                | "AW"
                | "AY"
                | "UH"
                | "UW"
                | "ER"
                | "AX"
                | "AXR"
                | "CH"
                | "JH"
                | "DX"
        ) {
            has_distinctive = true;
        }
    }

    if has_stressed_vowel {
        return true;
    }
    words.len() >= 2 && has_distinctive
}

fn is_wh_question_word(w: &str) -> bool {
    matches!(
        w,
        "what"
            | "where"
            | "who"
            | "whom"
            | "whose"
            | "when"
            | "why"
            | "which"
            | "how"
            | "what's"
            | "where's"
            | "who's"
            | "when's"
            | "why's"
            | "how's"
            | "whats"
            | "wheres"
            | "whos"
            | "whens"
            | "whys"
            | "hows"
    )
}

fn is_clear_copula_preceder(w: &str) -> bool {
    matches!(
        w,
        "you"
            | "we"
            | "they"
            | "these"
            | "those"
            | "there"
            | "here"
            | "where"
            | "how"
            | "who"
            | "whom"
            | "whose"
            | "what"
            | "when"
            | "why"
            | "which"
    )
}

fn lookup_verb_heteronym(w: &str) -> Option<&'static str> {
    match w {
        "record" => Some("R IH0 K AO1 R D"),
        "present" => Some("P R IH0 Z EH1 N T"),
        "produce" => Some("P R AX0 D UW1 S"),
        "project" => Some("P R AX0 JH EH1 K T"),
        "object" => Some("AX0 B JH EH1 K T"),
        "subject" => Some("S AX0 B JH EH1 K T"),
        "conduct" => Some("K AX0 N D AH1 K T"),
        "conflict" => Some("K AX0 N F L IH1 K T"),
        "contrast" => Some("K AX0 N T R AE1 S T"),
        "permit" => Some("P AXR0 M IH1 T"),
        "suspect" => Some("S AX0 S P EH1 K T"),
        "increase" => Some("IH0 N K R IY1 S"),
        "decrease" => Some("D IH0 K R IY1 S"),
        "export" => Some("EH0 K S P AO1 R T"),
        "import" => Some("IH0 M P AO1 R T"),
        "protest" => Some("P R AX0 T EH1 S T"),
        "rebel" => Some("R IH0 B EH1 L"),
        "refuse" => Some("R IH0 F Y UW1 Z"),
        "insult" => Some("IH0 N S AH1 L T"),
        "progress" => Some("P R AX0 G R EH1 S"),
        "refund" => Some("R IH0 F AH1 N D"),
        "reject" => Some("R IH0 JH EH1 K T"),
        "convert" => Some("K AX0 N V ER1 T"),
        "desert" => Some("D IH0 Z ER1 T"),
        "digest" => Some("D AY0 JH EH1 S T"),
        "separate" => Some("S EH1 P AXR0 EY2 T"),
        "estimate" => Some("EH1 S T AX0 M EY2 T"),
        "graduate" => Some("G R AE1 JH UW0 EY2 T"),
        "close" => Some("K L OW1 Z"),
        "house" => Some("HH AW1 Z"),
        "excuse" => Some("IH0 K S K Y UW1 Z"),
        "wind" => Some("W AY1 N D"),
        "tear" => Some("T EH1 R"),
        _ => None,
    }
}

fn is_infinitive_to_preceder(w: &str) -> bool {
    matches!(
        w,
        "want"
            | "wants"
            | "wanted"
            | "need"
            | "needs"
            | "needed"
            | "try"
            | "tries"
            | "tried"
            | "like"
            | "likes"
            | "liked"
            | "love"
            | "loves"
            | "loved"
            | "hate"
            | "hates"
            | "hope"
            | "hopes"
            | "hoped"
            | "plan"
            | "plans"
            | "planned"
            | "have"
            | "has"
            | "had"
            | "going"
            | "able"
            | "ready"
            | "easy"
            | "hard"
            | "time"
            | "how"
            | "where"
            | "what"
            | "used"
            | "ought"
            | "seem"
            | "seems"
            | "seemed"
            | "decide"
            | "decided"
            | "begin"
            | "began"
            | "start"
            | "started"
            | "learn"
            | "learned"
            | "help"
            | "helped"
            | "ask"
            | "asked"
            | "tell"
            | "told"
            | "expect"
            | "wish"
            | "prefer"
            | "choose"
            | "chose"
            | "fail"
            | "failed"
            | "manage"
            | "managed"
            | "continue"
            | "order"
            | "in"
            | "enough"
            | "too"
            | "willing"
            | "eager"
            | "supposed"
    )
}

fn is_subject_pronoun(w: &str) -> bool {
    matches!(w, "i" | "you" | "we" | "they")
}

fn is_nn_compound_head(w: &str) -> bool {
    matches!(
        w,
        "shop"
            | "store"
            | "room"
            | "house"
            | "station"
            | "stop"
            | "card"
            | "number"
            | "book"
            | "bag"
            | "box"
            | "cup"
            | "cake"
            | "pie"
            | "juice"
            | "tea"
            | "park"
            | "lot"
            | "pool"
            | "bus"
            | "car"
            | "truck"
            | "train"
            | "plane"
            | "boat"
            | "ship"
            | "lamp"
            | "table"
            | "chair"
            | "desk"
            | "door"
            | "wall"
            | "board"
            | "screen"
            | "phone"
            | "code"
            | "file"
            | "list"
            | "map"
            | "model"
            | "engine"
            | "system"
            | "server"
            | "client"
            | "tool"
            | "app"
            | "page"
            | "site"
            | "bar"
            | "club"
            | "team"
            | "game"
            | "show"
            | "zone"
            | "rate"
            | "plan"
            | "test"
            | "check"
            | "point"
            | "place"
            | "bridge"
            | "tower"
            | "center"
            | "office"
            | "school"
            | "class"
            | "band"
            | "paper"
            | "report"
            | "letter"
            | "note"
            | "print"
            | "wave"
            | "learning"
            | "engineer"
            | "anchor"
            | "driver"
            | "maker"
            | "keeper"
            | "holder"
            | "owner"
            | "manager"
            | "leader"
            | "player"
            | "worker"
            | "teacher"
            | "student"
            | "doctor"
            | "nurse"
            | "guard"
            | "agent"
            | "cream"
            | "dog"
    )
}

fn is_non_noun_modifier(w: &str) -> bool {
    matches!(
        w,
        "hot"
            | "cold"
            | "big"
            | "small"
            | "good"
            | "bad"
            | "new"
            | "old"
            | "red"
            | "blue"
            | "green"
            | "white"
            | "black"
            | "dark"
            | "bright"
            | "clear"
            | "warm"
            | "cool"
            | "nice"
            | "great"
            | "fine"
            | "sweet"
            | "fresh"
            | "fast"
            | "slow"
            | "hard"
            | "soft"
            | "long"
            | "short"
            | "high"
            | "low"
            | "full"
            | "empty"
            | "open"
            | "close"
            | "real"
            | "true"
            | "free"
            | "safe"
            | "clean"
            | "dry"
            | "wet"
            | "rich"
            | "poor"
            | "young"
            | "strong"
            | "weak"
            | "heavy"
            | "light"
            | "deep"
            | "wide"
            | "tall"
            | "loud"
            | "quiet"
            | "quick"
            | "smart"
            | "brave"
            | "calm"
            | "tiny"
            | "huge"
            | "rural"
            | "noisy"
            | "complex"
            | "strange"
            | "sixth"
            | "first"
            | "second"
            | "third"
            | "fourth"
            | "fifth"
            | "every"
            | "each"
            | "many"
            | "much"
            | "more"
            | "most"
            | "some"
            | "any"
            | "all"
            | "no"
            | "this"
            | "that"
            | "these"
            | "those"
            | "my"
            | "your"
            | "our"
            | "their"
            | "his"
            | "her"
            | "its"
            | "very"
            | "really"
            | "truly"
            | "strictly"
            | "just"
            | "only"
            | "even"
            | "still"
            | "never"
            | "always"
            | "not"
            | "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "can"
            | "could"
            | "will"
            | "would"
            | "should"
            | "may"
            | "might"
            | "must"
            | "do"
            | "does"
            | "did"
            | "have"
            | "has"
            | "had"
            | "make"
            | "take"
            | "give"
            | "get"
            | "got"
            | "see"
            | "saw"
            | "know"
            | "find"
            | "keep"
            | "let"
            | "put"
            | "run"
            | "set"
            | "play"
            | "read"
            | "write"
            | "buy"
            | "sell"
            | "use"
            | "need"
            | "want"
            | "like"
            | "love"
            | "watch"
            | "hold"
            | "check"
            | "meet"
            | "call"
            | "visit"
            | "enter"
            | "leave"
            | "start"
            | "stop"
            | "build"
            | "send"
            | "bring"
            | "carry"
            | "pass"
            | "show"
            | "tell"
            | "ask"
            | "help"
            | "feel"
            | "seem"
            | "look"
            | "hear"
            | "wait"
            | "work"
            | "live"
            | "go"
            | "come"
            | "stay"
            | "walk"
            | "drive"
            | "move"
            | "turn"
            | "pick"
            | "pull"
            | "push"
            | "drop"
            | "cut"
            | "hit"
            | "beat"
            | "eat"
            | "drink"
    )
}

fn is_lexicalized_adj_noun_compound(w1: &str, w2: &str) -> bool {
    matches!(
        (w1, w2),
        ("high", "school")
            | ("white", "house")
            | ("green", "house")
            | ("hot", "dog")
            | ("black", "board")
            | ("ice", "cream")
            | ("dark", "room")
            | ("hard", "drive")
            | ("soft", "drink")
    )
}

fn apply_nn_compound_stress(clause_tokens: &mut [ParsedEnglishToken]) {
    // Group token indices by word within the clause (excluding pauses)
    let mut word_spans: Vec<(String, Vec<usize>)> = Vec::new();
    for (idx, tok) in clause_tokens.iter().enumerate() {
        if !tok.is_syllable() {
            continue;
        }
        let cw = tok
            .word
            .to_ascii_lowercase()
            .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
            .to_string();
        if tok.word_initial || word_spans.is_empty() {
            word_spans.push((cw, vec![idx]));
        } else {
            word_spans.last_mut().unwrap().1.push(idx);
        }
    }
    if word_spans.len() < 2 {
        return;
    }
    for i in 0..(word_spans.len() - 1) {
        let (ref w1, ref idxs1) = word_spans[i];
        let (ref w2, ref idxs2) = word_spans[i + 1];
        if w1.len() < 3 || w2.len() < 3 {
            continue;
        }
        let w1_has_primary = idxs1.iter().any(|&k| clause_tokens[k].stress == 1);
        let w2_has_primary = idxs2.iter().any(|&k| clause_tokens[k].stress == 1);
        if !w1_has_primary || !w2_has_primary {
            continue;
        }
        let is_compound = is_lexicalized_adj_noun_compound(w1, w2)
            || (!is_non_noun_modifier(w1) && is_nn_compound_head(w2));
        if is_compound {
            for &k in idxs2 {
                if clause_tokens[k].stress == 1 {
                    clause_tokens[k].stress = 2;
                    clause_tokens[k].ipa = clause_tokens[k].ipa.replacen('ˈ', "ˌ", 1);
                    clause_tokens[k].arpabet = clause_tokens[k].arpabet.replace('1', "2");
                }
            }
        }
    }
}

fn is_tag_question_aux(w: &str) -> bool {
    matches!(
        w,
        "isn't"
            | "aren't"
            | "wasn't"
            | "weren't"
            | "don't"
            | "doesn't"
            | "didn't"
            | "can't"
            | "couldn't"
            | "won't"
            | "wouldn't"
            | "shouldn't"
            | "haven't"
            | "hasn't"
            | "hadn't"
            | "is"
            | "are"
            | "was"
            | "were"
            | "do"
            | "does"
            | "did"
            | "can"
            | "could"
            | "will"
            | "would"
            | "should"
            | "have"
            | "has"
            | "had"
    )
}

fn is_tag_question_pronoun(w: &str) -> bool {
    matches!(
        w,
        "it" | "you" | "we" | "they" | "he" | "she" | "i" | "there"
    )
}

fn is_wh_leading_filler(w: &str) -> bool {
    matches!(
        w,
        "and"
            | "but"
            | "so"
            | "or"
            | "well"
            | "now"
            | "then"
            | "wait"
            | "hey"
            | "oh"
            | "um"
            | "uh"
            | "okay"
            | "ok"
            | "actually"
            | "basically"
            | "honestly"
            | "please"
            | "sorry"
            | "in"
            | "on"
            | "at"
            | "to"
            | "for"
            | "from"
            | "with"
            | "by"
            | "about"
            | "of"
            | "into"
            | "over"
            | "under"
    )
}

fn resolve_contextual_heteronym(
    lower: &str,
    words: &[String],
    w_idx: usize,
) -> Option<&'static str> {
    let prev = clean_lower_word_at(words, (w_idx as isize) - 1);
    let next = clean_lower_word_at(words, (w_idx as isize) + 1);
    let is_verb_ctx = is_verb_heteronym_context(words, w_idx);

    match lower {
        "read" => {
            let perf_or_passive = matches!(
                prev.as_str(),
                "have"
                    | "has"
                    | "had"
                    | "was"
                    | "were"
                    | "been"
                    | "already"
                    | "just"
                    | "never"
                    | "ever"
                    | "recently"
                    | "once"
                    | "twice"
                    | "being"
            );
            let third_sg_past = matches!(prev.as_str(), "he" | "she" | "it" | "who");
            let has_past_marker = !matches!(
                prev.as_str(),
                "will"
                    | "would"
                    | "can"
                    | "could"
                    | "shall"
                    | "should"
                    | "may"
                    | "might"
                    | "must"
                    | "to"
                    | "don't"
                    | "doesn't"
                    | "didn't"
                    | "won't"
                    | "can't"
            ) && words.iter().any(|tok| {
                let cw = tok
                    .to_ascii_lowercase()
                    .trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
                    .to_string();
                matches!(
                    cw.as_str(),
                    "yesterday" | "ago" | "last" | "earlier" | "already" | "previously"
                )
            });
            if perf_or_passive || third_sg_past || has_past_marker {
                Some("R EH1 D")
            } else {
                Some("R IY1 D")
            }
        }
        "live" => {
            let adj_prev = matches!(
                prev.as_str(),
                "a" | "the"
                    | "this"
                    | "that"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "be"
                    | "been"
                    | "go"
                    | "goes"
                    | "went"
                    | "going"
                    | "stay"
                    | "watch"
                    | "watching"
                    | "play"
                    | "playing"
                    | "stream"
                    | "streaming"
                    | "broadcast"
                    | "perform"
                    | "performing"
                    | "on"
                    | "very"
                    | "real"
                    | "our"
                    | "my"
                    | "your"
                    | "their"
                    | "its"
            );
            let adj_next = matches!(
                next.as_str(),
                "music"
                    | "show"
                    | "shows"
                    | "concert"
                    | "concerts"
                    | "stream"
                    | "streaming"
                    | "broadcast"
                    | "tv"
                    | "television"
                    | "event"
                    | "events"
                    | "performance"
                    | "audience"
                    | "action"
                    | "wire"
                    | "ammo"
                    | "demo"
                    | "feed"
                    | "video"
                    | "audio"
                    | "radio"
                    | "stage"
                    | "band"
                    | "chat"
                    | "session"
                    | "coverage"
                    | "data"
                    | "update"
                    | "updates"
                    | "coding"
                    | "recording"
                    | "version"
            );
            if !is_verb_ctx && (adj_prev || adj_next) {
                Some("L AY1 V")
            } else {
                Some("L IH1 V")
            }
        }
        "lead" => {
            let metal_ctx = |w: &str| {
                matches!(
                    w,
                    "heavy"
                        | "toxic"
                        | "poison"
                        | "poisoning"
                        | "pipe"
                        | "pipes"
                        | "paint"
                        | "pencil"
                        | "pencils"
                        | "bullet"
                        | "bullets"
                        | "weight"
                        | "weights"
                        | "shield"
                        | "shielding"
                        | "acid"
                        | "battery"
                        | "batteries"
                        | "solder"
                        | "metal"
                        | "iron"
                        | "copper"
                        | "zinc"
                        | "gold"
                        | "silver"
                        | "tin"
                        | "free"
                        | "based"
                        | "lined"
                        | "made"
                        | "of"
                        | "like"
                )
            };
            if !is_verb_ctx && (metal_ctx(&prev) || metal_ctx(&next)) {
                Some("L EH1 D")
            } else {
                Some("L IY1 D")
            }
        }
        "wind" => {
            if is_verb_ctx || matches!(next.as_str(), "up" | "down" | "around" | "through" | "back")
            {
                Some("W AY1 N D")
            } else {
                Some("W IH1 N D")
            }
        }
        "close" => {
            let imperative_verb = w_idx == 0 && is_object_np_starter(&next);
            if is_verb_ctx || imperative_verb {
                Some("K L OW1 Z")
            } else {
                Some("K L OW1 S")
            }
        }
        "use" => {
            let noun_prev = matches!(
                prev.as_str(),
                "a" | "the"
                    | "this"
                    | "that"
                    | "no"
                    | "any"
                    | "some"
                    | "good"
                    | "great"
                    | "best"
                    | "full"
                    | "wide"
                    | "daily"
                    | "common"
                    | "heavy"
                    | "fair"
                    | "free"
                    | "safe"
                    | "proper"
                    | "public"
                    | "personal"
                    | "commercial"
                    | "internal"
                    | "external"
                    | "practical"
                    | "regular"
                    | "single"
                    | "multi"
                    | "in"
                    | "of"
                    | "for"
                    | "out"
                    | "make"
                    | "makes"
                    | "made"
                    | "making"
                    | "put"
                    | "its"
                    | "my"
                    | "your"
                    | "his"
                    | "her"
                    | "our"
                    | "their"
                    | "what"
            );
            if !is_verb_ctx && noun_prev {
                Some("Y UW1 S")
            } else {
                Some("Y UW1 Z")
            }
        }
        "tear" => {
            if is_verb_ctx
                || (w_idx == 0 && is_object_np_starter(&next))
                || matches!(
                    next.as_str(),
                    "up" | "down"
                        | "apart"
                        | "off"
                        | "out"
                        | "open"
                        | "through"
                        | "away"
                        | "it"
                        | "them"
                )
            {
                Some("T EH1 R")
            } else {
                Some("T IH1 R")
            }
        }
        "bow" => {
            let bow_ow_ctx = |w: &str| {
                matches!(
                    w,
                    "arrow"
                        | "arrows"
                        | "tie"
                        | "ties"
                        | "ribbon"
                        | "violin"
                        | "cello"
                        | "string"
                        | "strings"
                        | "rain"
                        | "hair"
                        | "red"
                        | "blue"
                        | "pretty"
                        | "nice"
                )
            };
            let next2 = clean_lower_word_at(words, (w_idx as isize) + 2);
            if bow_ow_ctx(&prev)
                || bow_ow_ctx(&next)
                || (next == "and" && matches!(next2.as_str(), "arrow" | "arrows"))
            {
                Some("B OW1")
            } else {
                Some("B AW1")
            }
        }
        "minute" => {
            let tiny_prev = matches!(
                prev.as_str(),
                "very" | "so" | "too" | "extremely" | "tiny" | "most" | "in"
            );
            let tiny_next = matches!(
                next.as_str(),
                "detail"
                    | "details"
                    | "amount"
                    | "amounts"
                    | "difference"
                    | "differences"
                    | "change"
                    | "changes"
                    | "fraction"
                    | "trace"
                    | "traces"
                    | "particle"
                    | "particles"
                    | "quantity"
                    | "quantities"
                    | "scale"
                    | "error"
                    | "errors"
            );
            if tiny_prev || tiny_next {
                Some("M AY0 N UW1 T")
            } else {
                Some("M IH1 N AX0 T")
            }
        }
        "house" => {
            if is_verb_ctx {
                Some("HH AW1 Z")
            } else {
                Some("HH AW1 S")
            }
        }
        "excuse" => {
            let imperative_verb = matches!(
                next.as_str(),
                "me" | "us" | "him" | "her" | "them" | "my" | "our"
            );
            if is_verb_ctx || imperative_verb {
                Some("IH0 K S K Y UW1 Z")
            } else {
                Some("IH0 K S K Y UW1 S")
            }
        }
        "content" => {
            let adj_prev = matches!(
                prev.as_str(),
                "am" | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "be"
                    | "been"
                    | "being"
                    | "feel"
                    | "feels"
                    | "felt"
                    | "seem"
                    | "seems"
                    | "seemed"
                    | "look"
                    | "looks"
                    | "looked"
                    | "remain"
                    | "stay"
                    | "very"
                    | "quite"
                    | "perfectly"
                    | "completely"
                    | "truly"
                    | "so"
                    | "not"
                    | "i'm"
                    | "he's"
                    | "she's"
                    | "we're"
                    | "they're"
                    | "you're"
            );
            if adj_prev || matches!(next.as_str(), "with" | "to") {
                Some("K AX0 N T EH1 N T")
            } else {
                Some("K AA1 N T EH2 N T")
            }
        }
        "separate" => {
            let imperative_verb = w_idx == 0 && is_object_np_starter(&next);
            if is_verb_ctx || imperative_verb {
                Some("S EH1 P AXR0 EY2 T")
            } else {
                Some("S EH1 P AXR0 AX0 T")
            }
        }
        "estimate" => {
            if is_verb_ctx {
                Some("EH1 S T AX0 M EY2 T")
            } else {
                Some("EH1 S T AX0 M AX0 T")
            }
        }
        "graduate" => {
            if is_verb_ctx || matches!(next.as_str(), "from" | "in" | "with") {
                Some("G R AE1 JH UW0 EY2 T")
            } else {
                Some("G R AE1 JH UW0 AX0 T")
            }
        }
        _ => {
            if let Some(vh) = lookup_verb_heteronym(lower) {
                if is_verb_ctx {
                    return Some(vh);
                }
            }
            None
        }
    }
}

fn is_that_demonstrative(
    words: &[String],
    w_idx: usize,
    prev_clean: &str,
    next_clean: &str,
) -> bool {
    if w_idx == 0 {
        return true;
    }
    if matches!(
        prev_clean,
        "in" | "on"
            | "at"
            | "for"
            | "with"
            | "about"
            | "from"
            | "of"
            | "by"
            | "to"
            | "like"
            | "after"
            | "before"
            | "during"
            | "without"
            | "beyond"
            | "than"
            | "as"
    ) {
        return true;
    }
    if matches!(
        next_clean,
        "one"
            | "is"
            | "was"
            | "will"
            | "would"
            | "can"
            | "could"
            | "should"
            | "way"
            | "kind"
            | "time"
            | "day"
            | "thing"
            | "place"
            | "person"
            | "man"
            | "woman"
            | "book"
            | "car"
            | "house"
            | "idea"
            | "case"
            | "point"
            | "part"
            | "word"
            | "much"
            | "many"
            | "long"
            | "far"
            | "fast"
            | "good"
            | "bad"
            | "big"
            | "small"
            | "great"
            | "easy"
            | "hard"
    ) && !matches!(
        prev_clean,
        "know"
            | "knows"
            | "knew"
            | "think"
            | "thinks"
            | "thought"
            | "say"
            | "says"
            | "said"
            | "believe"
            | "believes"
            | "hope"
            | "hopes"
            | "feel"
            | "feels"
            | "felt"
            | "see"
            | "saw"
            | "hear"
            | "heard"
            | "tell"
            | "told"
            | "sure"
            | "glad"
            | "true"
            | "so"
            | "fact"
            | "reason"
            | "claim"
            | "means"
            | "mean"
            | "meant"
            | "show"
            | "shows"
            | "showed"
            | "prove"
            | "proves"
            | "note"
            | "found"
            | "find"
            | "notice"
            | "noticed"
    ) {
        return true;
    }
    let _ = words;
    false
}

fn is_modal_or_aux_trigger(w: &str) -> bool {
    matches!(
        w,
        "can"
            | "could"
            | "will"
            | "would"
            | "shall"
            | "should"
            | "may"
            | "might"
            | "must"
            | "do"
            | "does"
            | "did"
            | "don't"
            | "doesn't"
            | "didn't"
            | "won't"
            | "wouldn't"
            | "can't"
            | "couldn't"
            | "shouldn't"
            | "mustn't"
            | "dont"
            | "doesnt"
            | "didnt"
            | "wont"
            | "cant"
            | "couldnt"
            | "shouldnt"
            | "let's"
            | "lets"
            | "please"
    )
}

fn is_prepositional_to_preceder(w: &str) -> bool {
    matches!(
        w,
        "go" | "goes"
            | "went"
            | "gone"
            | "going"
            | "listen"
            | "listens"
            | "listened"
            | "listening"
            | "according"
            | "due"
            | "prior"
            | "next"
            | "close"
            | "lead"
            | "leads"
            | "led"
            | "refer"
            | "refers"
    )
}

fn is_object_np_starter(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "a"
            | "an"
            | "every"
            | "each"
            | "all"
            | "any"
            | "some"
            | "no"
            | "this"
            | "that"
            | "these"
            | "those"
            | "my"
            | "your"
            | "our"
            | "their"
            | "his"
            | "her"
            | "its"
            | "it"
            | "them"
            | "us"
            | "me"
            | "you"
    )
}

fn is_intervening_adverb(w: &str) -> bool {
    matches!(
        w,
        "also"
            | "even"
            | "still"
            | "never"
            | "always"
            | "often"
            | "just"
            | "only"
            | "not"
            | "easily"
            | "quickly"
            | "truly"
            | "strictly"
            | "clearly"
            | "accurately"
            | "fully"
            | "safely"
    )
}

fn is_long_clause_strong_break(w: &str) -> bool {
    matches!(
        w,
        "how"
            | "without"
            | "because"
            | "although"
            | "though"
            | "whether"
            | "while"
            | "whereas"
            | "unless"
            | "until"
            | "before"
            | "after"
            | "whenever"
            | "wherever"
    )
}

fn is_long_clause_predicate_break(w: &str) -> bool {
    matches!(
        w,
        "can" | "could" | "will" | "would" | "shall" | "should" | "must" | "may" | "might"
    )
}

fn is_non_verbal_preceding_word(w: &str) -> bool {
    matches!(
        w,
        "to" | "for"
            | "with"
            | "from"
            | "of"
            | "in"
            | "on"
            | "at"
            | "by"
            | "as"
            | "into"
            | "onto"
            | "about"
            | "without"
            | "within"
            | "between"
            | "among"
            | "before"
            | "after"
            | "under"
            | "over"
            | "against"
            | "through"
            | "around"
            | "across"
            | "behind"
            | "beyond"
            | "below"
            | "above"
            | "upon"
            | "and"
            | "or"
            | "but"
            | "than"
            | "if"
            | "not"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
    )
}

fn preprocess_inline_english_symbols(piece: &str) -> String {
    // Normalize curly apostrophe first
    let piece_norm = piece.replace('\u{2019}', "'");
    let chars1: Vec<char> = piece_norm.chars().collect();
    let mut s1 = String::with_capacity(piece_norm.len() + 16);
    let mut i = 0;
    while i < chars1.len() {
        if chars1[i].is_ascii_alphabetic()
            && i + 2 < chars1.len()
            && chars1[i + 1] == '+'
            && chars1[i + 2] == '+'
            && (i == 0 || !chars1[i - 1].is_ascii_alphanumeric())
            && (i + 3 == chars1.len()
                || (!chars1[i + 3].is_ascii_alphanumeric() && chars1[i + 3] != '+'))
        {
            s1.push_str(&format!("__LETTER_{}__ plus plus", chars1[i]));
            i += 3;
        } else {
            s1.push(chars1[i]);
            i += 1;
        }
    }

    let chars2: Vec<char> = s1.chars().collect();
    let mut s2 = String::with_capacity(s1.len() + 8);
    i = 0;
    while i < chars2.len() {
        if chars2[i].is_ascii_alphabetic()
            && i + 1 < chars2.len()
            && chars2[i + 1] == '+'
            && (i == 0 || (!chars2[i - 1].is_ascii_alphanumeric() && chars2[i - 1] != '+'))
            && (i + 2 == chars2.len()
                || (!chars2[i + 2].is_ascii_alphanumeric() && chars2[i + 2] != '+'))
        {
            s2.push_str(&format!("__LETTER_{}__ plus", chars2[i]));
            i += 2;
        } else {
            s2.push(chars2[i]);
            i += 1;
        }
    }

    let chars3: Vec<char> = s2.chars().collect();
    let mut s3 = String::with_capacity(s2.len() + 8);
    i = 0;
    while i < chars3.len() {
        if chars3[i].is_ascii_alphabetic()
            && i + 1 < chars3.len()
            && chars3[i + 1] == '#'
            && (i == 0 || !chars3[i - 1].is_ascii_alphanumeric())
            && (i + 2 == chars3.len() || !chars3[i + 2].is_ascii_alphanumeric())
        {
            s3.push_str(&format!("__LETTER_{}__ sharp", chars3[i]));
            i += 2;
        } else {
            s3.push(chars3[i]);
            i += 1;
        }
    }

    // Pass 4: Currency ($50, $12.50, -$50, €50, £20, ¥500), Time (3:30, 3:05, 3:00),
    // Negative numbers (-5, -3.14), and Percent (100%, 98.6%)
    let chars4: Vec<char> = s3.chars().collect();
    let mut s4 = String::with_capacity(s3.len() + 24);
    i = 0;
    while i < chars4.len() {
        let at_token_start = i == 0
            || chars4[i - 1].is_whitespace()
            || matches!(chars4[i - 1], '(' | '[' | '"' | '\'' | '/');

        // Optional leading minus before currency or number
        let has_leading_minus = at_token_start
            && matches!(chars4[i], '-' | '\u{2212}')
            && i + 1 < chars4.len()
            && (chars4[i + 1].is_ascii_digit() || matches!(chars4[i + 1], '$' | '€' | '£' | '¥'));
        if has_leading_minus {
            s4.push_str("minus ");
            i += 1;
            continue;
        }

        // Currency symbols: $, €, £, ¥ followed by digits (optional commas & decimal)
        if matches!(chars4[i], '$' | '€' | '£' | '¥')
            && i + 1 < chars4.len()
            && chars4[i + 1].is_ascii_digit()
        {
            let cur_sym = chars4[i];
            let mut j = i + 1;
            while j < chars4.len() && (chars4[j].is_ascii_digit() || chars4[j] == ',') {
                j += 1;
            }
            let int_str: String = chars4[i + 1..j]
                .iter()
                .filter(|c| c.is_ascii_digit())
                .collect();
            let mut frac_str = String::new();
            if j + 1 < chars4.len() && chars4[j] == '.' && chars4[j + 1].is_ascii_digit() {
                let f_start = j + 1;
                j += 1;
                while j < chars4.len() && chars4[j].is_ascii_digit() {
                    j += 1;
                }
                frac_str = chars4[f_start..j].iter().collect();
            }
            let (sg, pl, sub_sg, sub_pl) = match cur_sym {
                '$' => ("dollar", "dollars", Some("cent"), Some("cents")),
                '€' => ("euro", "euros", Some("cent"), Some("cents")),
                '£' => ("pound", "pounds", Some("penny"), Some("pence")),
                _ => ("yen", "yen", None, None),
            };
            let int_val = int_str.parse::<u64>().unwrap_or(0);
            // Insert comma for 4-digit currency so 1999 reads as cardinal, not year
            let fmt_int = if int_str.len() == 4 {
                format!("{},{}", &int_str[..1], &int_str[1..])
            } else {
                int_str.clone()
            };
            if frac_str.is_empty() {
                let unit = if int_val == 1 { sg } else { pl };
                s4.push_str(&format!("{fmt_int} {unit}"));
            } else if frac_str.len() == 2 && sub_sg.is_some() {
                let cents_val = frac_str.parse::<u64>().unwrap_or(0);
                let c_unit = if cents_val == 1 {
                    sub_sg.unwrap()
                } else {
                    sub_pl.unwrap()
                };
                if int_val == 0 && cents_val > 0 {
                    s4.push_str(&format!("{cents_val} {c_unit}"));
                } else if cents_val == 0 {
                    let unit = if int_val == 1 { sg } else { pl };
                    s4.push_str(&format!("{fmt_int} {unit}"));
                } else {
                    let unit = if int_val == 1 { sg } else { pl };
                    s4.push_str(&format!("{fmt_int} {unit} and {cents_val} {c_unit}"));
                }
            } else {
                let unit = if int_val == 1 && frac_str.is_empty() {
                    sg
                } else {
                    pl
                };
                s4.push_str(&format!("{int_str}.{frac_str} {unit}"));
            }
            i = j;
            continue;
        }

        // Time literals: H:MM or HH:MM (e.g. 3:30, 3:05, 3:00, 12:45)
        if chars4[i].is_ascii_digit() && at_token_start {
            let mut j = i;
            while j < chars4.len() && chars4[j].is_ascii_digit() {
                j += 1;
            }
            let h_len = j - i;
            if (1..=2).contains(&h_len)
                && j + 2 < chars4.len()
                && chars4[j] == ':'
                && chars4[j + 1].is_ascii_digit()
                && chars4[j + 2].is_ascii_digit()
                && (j + 3 == chars4.len() || !chars4[j + 3].is_ascii_digit())
            {
                let h_str: String = chars4[i..j].iter().collect();
                let m_str: String = chars4[j + 1..j + 3].iter().collect();
                if let (Ok(hh), Ok(mm)) = (h_str.parse::<u32>(), m_str.parse::<u32>()) {
                    if hh <= 23 && mm <= 59 {
                        if mm == 0 {
                            s4.push_str(&format!("{hh} o'clock"));
                        } else if mm < 10 {
                            s4.push_str(&format!("{hh} oh {mm}"));
                        } else {
                            s4.push_str(&format!("{hh} {mm}"));
                        }
                        i = j + 3;
                        // Separate attached am/pm (e.g. 3:30pm -> 3 30 pm)
                        if i < chars4.len() && chars4[i].is_ascii_alphabetic() {
                            s4.push(' ');
                        }
                        continue;
                    }
                }
            }
        }

        // Numbers followed by % or ％ (including decimals like 98.6% and commas like 1,000%)
        if chars4[i].is_ascii_digit() {
            let start = i;
            let mut j = i + 1;
            while j < chars4.len() && (chars4[j].is_ascii_digit() || chars4[j] == ',') {
                j += 1;
            }
            if j + 1 < chars4.len() && chars4[j] == '.' && chars4[j + 1].is_ascii_digit() {
                j += 2;
                while j < chars4.len() && chars4[j].is_ascii_digit() {
                    j += 1;
                }
            }
            let num_end = j;
            while j < chars4.len() && chars4[j].is_whitespace() {
                j += 1;
            }
            if j < chars4.len() && (chars4[j] == '%' || chars4[j] == '％') {
                for &c in &chars4[start..num_end] {
                    s4.push(c);
                }
                s4.push_str(" percent");
                i = j + 1;
                continue;
            }
        }
        s4.push(chars4[i]);
        i += 1;
    }

    s4
}

fn is_hyphenated_alnum_word(w: &str) -> bool {
    let segs: Vec<&str> = w.split(['-', '_']).collect();
    if segs.len() < 2 || segs.iter().any(|s| s.is_empty()) {
        return false;
    }
    segs.iter()
        .all(|seg| seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'\''))
}

fn expand_hyphenated_words(raw_words: &[&str]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw_words.len());
    for &w in raw_words {
        let is_bracketed_ipa = (w.starts_with('/') || w.starts_with('['))
            && (w.ends_with('/') || w.ends_with(']'))
            && w.len() >= 2;
        if is_bracketed_ipa || has_ipa_special(w) || w.starts_with("__LETTER_") {
            out.push(w.to_string());
            continue;
        }
        if is_hyphenated_alnum_word(w) && !is_arpabet_consonant(&w.to_ascii_uppercase()) {
            let parts: Vec<&str> = w.split(['-', '_']).filter(|s| !s.is_empty()).collect();
            let has_hyphen = w.contains('-');
            for (idx, &p) in parts.iter().enumerate() {
                if parts.len() >= 2
                    && p.len() == 1
                    && p.as_bytes()[0].is_ascii_alphabetic()
                    && (idx > 0 || p.as_bytes()[0].is_ascii_uppercase())
                    && has_hyphen
                {
                    out.push(format!("__LETTER_{}__", p.to_ascii_uppercase()));
                } else {
                    out.push(p.to_string());
                }
            }
        } else {
            out.push(w.to_string());
        }
    }
    out
}

fn clean_lower_word_at(words: &[String], idx: isize) -> String {
    if idx < 0 || (idx as usize) >= words.len() {
        return String::new();
    }
    words[idx as usize]
        .to_ascii_lowercase()
        .trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
        .to_string()
}

fn is_verb_heteronym_context(words: &[String], w_idx: usize) -> bool {
    if w_idx == 0 {
        return false;
    }
    let mut prev_idx = (w_idx as isize) - 1;
    let mut prev = clean_lower_word_at(words, prev_idx);
    if (is_intervening_adverb(&prev) || (prev.len() > 4 && prev.ends_with("ly"))) && prev_idx >= 1 {
        prev_idx -= 1;
        prev = clean_lower_word_at(words, prev_idx);
    }
    if is_modal_or_aux_trigger(&prev) || is_subject_pronoun(&prev) {
        return true;
    }
    if prev == "to" {
        let before_to = clean_lower_word_at(words, prev_idx - 1);
        let next_w = clean_lower_word_at(words, (w_idx as isize) + 1);
        if !is_prepositional_to_preceder(&before_to)
            && (is_object_np_starter(&next_w)
                || is_infinitive_to_preceder(&before_to)
                || next_w.is_empty()
                || matches!(
                    next_w.as_str(),
                    "in" | "on"
                        | "at"
                        | "up"
                        | "down"
                        | "out"
                        | "off"
                        | "with"
                        | "from"
                        | "here"
                        | "there"
                        | "now"
                        | "well"
                        | "better"
                        | "together"
                        | "alone"
                ))
        {
            return true;
        }
    }
    false
}

fn word_starts_with_vowel_sound(raw_next_word: &str) -> bool {
    let stripped = raw_next_word.trim_matches(|c: char| matches!(c, '/' | '[' | ']'));
    if stripped.is_empty() {
        return false;
    }
    if let Some(ext) = resolve_external_english_g2p(stripped) {
        let ext_syls = parse_external_g2p_result(&ext, stripped);
        if let Some(first) = ext_syls.first() {
            return first.onset.is_empty();
        }
    }
    let lower = stripped
        .to_ascii_lowercase()
        .trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
        .to_string();
    if lower.is_empty() {
        return false;
    }
    let arpa = lookup_english_lexicon_owned(&lower)
        .unwrap_or_else(|| fallback_english_word_to_arpabet(&lower));
    if arpa.is_empty() {
        return matches!(lower.as_bytes()[0], b'a' | b'e' | b'i' | b'o' | b'u');
    }
    let first_phone = arpa
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches(['0', '1', '2']);
    is_arpabet_vowel(first_phone)
}

fn get_boundary_pause_sec(punct_piece: &str) -> f64 {
    if punct_piece.contains(['?', '？', '\n']) {
        0.360
    } else if punct_piece.contains(['.', '。', '!', '！']) {
        0.350
    } else if punct_piece.contains([';', '；']) {
        0.285
    } else if punct_piece.contains('/') {
        0.255
    } else {
        0.245
    }
}

#[inline]
fn is_clause_punct(c: char) -> bool {
    matches!(
        c,
        ',' | '，' | '、' | ';' | '；' | '|' | '。' | '?' | '!' | '？' | '！' | '\n'
    )
}

fn split_clauses_preserving_delims(s: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut last = 0usize;
    let mut i = 0usize;

    while i < s.len() {
        let rem = &s[i..];
        let ch = rem.chars().next().unwrap();

        let mut matched_end: Option<usize> = None;

        if ch.is_whitespace() {
            let mut p1 = i + ch.len_utf8();
            while p1 < s.len() {
                let c1 = s[p1..].chars().next().unwrap();
                if c1.is_whitespace() {
                    p1 += c1.len_utf8();
                } else {
                    break;
                }
            }
            if p1 < s.len() && s.as_bytes()[p1] == b'/' {
                let p2 = p1 + 1;
                if p2 < s.len() {
                    let c2 = s[p2..].chars().next().unwrap();
                    if c2.is_whitespace() {
                        let mut p3 = p2 + c2.len_utf8();
                        while p3 < s.len() {
                            let c3 = s[p3..].chars().next().unwrap();
                            if c3.is_whitespace() {
                                p3 += c3.len_utf8();
                            } else {
                                break;
                            }
                        }
                        matched_end = Some(p3);
                    }
                }
            }
        }

        if matched_end.is_none() && is_clause_punct(ch) {
            // Preserve commas inside numeric literals like 10,000 or 1,234,567
            let is_numeric_comma = ch == ','
                && i > 0
                && s.as_bytes()[i - 1].is_ascii_digit()
                && i + 1 < s.len()
                && s.as_bytes()[i + 1].is_ascii_digit();
            if !is_numeric_comma {
                let mut p1 = i + ch.len_utf8();
                while p1 < s.len() {
                    let c1 = s[p1..].chars().next().unwrap();
                    if is_clause_punct(c1) {
                        p1 += c1.len_utf8();
                    } else {
                        break;
                    }
                }
                matched_end = Some(p1);
            }
        }

        if matched_end.is_none() && ch == '.' {
            let p1 = i + 1;
            let followed_by_ws_or_eof = if p1 == s.len() {
                true
            } else {
                s[p1..].chars().next().unwrap().is_whitespace()
            };
            if followed_by_ws_or_eof {
                matched_end = Some(p1);
            }
        }

        if let Some(m_end) = matched_end {
            if i > last {
                out.push((&s[last..i], false));
            }
            out.push((&s[i..m_end], true));
            last = m_end;
            i = m_end;
        } else {
            i += ch.len_utf8();
        }
    }

    if last < s.len() {
        out.push((&s[last..], false));
    }
    out
}

pub fn parse_english_sequence(input: &str) -> Vec<ParsedEnglishToken> {
    parse_english_internal(input, &[], false, false)
}

pub fn parse_english_structured(input: &EnglishStructuredInput) -> Vec<ParsedEnglishToken> {
    let has_ipa = input.ipa.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let has_arpa = !has_ipa
        && input
            .arpabet
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);

    let raw_str = input
        .ipa
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| input.arpabet.as_deref().filter(|s| !s.is_empty()))
        .or_else(|| input.phonetic.as_deref().filter(|s| !s.is_empty()))
        .or_else(|| input.pinyin.as_deref().filter(|s| !s.is_empty()))
        .or_else(|| input.text.as_deref().filter(|s| !s.is_empty()))
        .or_else(|| input.input.as_deref().filter(|s| !s.is_empty()))
        .unwrap_or("");

    let mut display_words_hint: Vec<&str> = Vec::new();
    if let Some(txt) = input.text.as_deref() {
        if raw_str != txt {
            display_words_hint = txt
                .split(|c: char| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            '/' | ','
                                | ';'
                                | '|'
                                | '.'
                                | '?'
                                | '!'
                                | '，'
                                | '。'
                                | '？'
                                | '！'
                                | '；'
                                | '、'
                        )
                })
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .collect();
        }
    }

    parse_english_internal(raw_str, &display_words_hint, has_ipa, has_arpa)
}

fn parse_english_internal(
    raw_str: &str,
    display_words_hint: &[&str],
    force_ipa_mode: bool,
    force_arpabet_mode: bool,
) -> Vec<ParsedEnglishToken> {
    let raw_trimmed = raw_str.trim();
    if raw_trimmed.is_empty() {
        return Vec::new();
    }

    let s = if (raw_trimmed.starts_with('/') && raw_trimmed.ends_with('/') && raw_trimmed.len() > 2)
        || (raw_trimmed.starts_with('[') && raw_trimmed.ends_with(']') && raw_trimmed.len() > 2)
    {
        raw_trimmed[1..raw_trimmed.len() - 1].trim()
    } else {
        raw_trimmed
    };
    if s.is_empty() {
        return Vec::new();
    }

    let raw_clauses = split_clauses_preserving_delims(s);
    let mut tokens: Vec<ParsedEnglishToken> = Vec::new();
    let mut hint_word_cursor = 0usize;

    for (piece, is_delim) in raw_clauses {
        if piece.trim().is_empty() {
            continue;
        }

        if is_delim {
            let is_question = piece.contains(['?', '？']);
            if is_question && !tokens.is_empty() {
                let mut clause_start = tokens.len();
                for j in (0..tokens.len()).rev() {
                    if tokens[j].is_pause() {
                        break;
                    }
                    clause_start = j;
                }
                let mut is_wh = false;
                let mut words_checked = 0usize;
                for tok in &tokens[clause_start..] {
                    if !tok.is_syllable() || !tok.word_initial {
                        continue;
                    }
                    let cw = tok
                        .word
                        .to_ascii_lowercase()
                        .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
                        .to_string();
                    if cw.is_empty() {
                        continue;
                    }
                    if is_wh_question_word(&cw) {
                        is_wh = true;
                        break;
                    }
                    words_checked += 1;
                    if words_checked >= 3 || !is_wh_leading_filler(&cw) {
                        break;
                    }
                }
                // Alternative question detection ("Coffee or tea?", "Is it red or blue?")
                let mut or_tok_pos: Option<usize> = None;
                if !is_wh {
                    for (rel_i, tok) in tokens[clause_start..].iter().enumerate() {
                        if tok.is_syllable()
                            && tok.word_initial
                            && tok.word.eq_ignore_ascii_case("or")
                        {
                            let has_stress_before = tokens[clause_start..clause_start + rel_i]
                                .iter()
                                .any(|t| t.is_syllable() && t.stress == 1);
                            let has_stress_after = tokens[clause_start + rel_i + 1..]
                                .iter()
                                .any(|t| t.is_syllable() && t.stress == 1);
                            if has_stress_before && has_stress_after {
                                or_tok_pos = Some(clause_start + rel_i);
                                break;
                            }
                        }
                    }
                }
                // Tag question stress normalization (", isn't it?", ", don't you?", ", are you?")
                if !is_wh && or_tok_pos.is_none() {
                    let word_starts: Vec<usize> = (clause_start..tokens.len())
                        .filter(|&k| tokens[k].is_syllable() && tokens[k].word_initial)
                        .collect();
                    if word_starts.len() == 2 {
                        let w0 = tokens[word_starts[0]].word.to_ascii_lowercase();
                        let w1 = tokens[word_starts[1]].word.to_ascii_lowercase();
                        if is_tag_question_aux(&w0) && is_tag_question_pronoun(&w1) {
                            if tokens[word_starts[0]].stress == 0 {
                                tokens[word_starts[0]].stress = 1;
                            }
                            for k in word_starts[1]..tokens.len() {
                                if tokens[k].is_syllable() {
                                    tokens[k].stress = 0;
                                }
                            }
                        }
                    }
                }
                if let Some(or_idx) = or_tok_pos {
                    // First choice rises (H* H-), final choice after `or` falls (H* L-L%)
                    for tok in &mut tokens[clause_start..or_idx] {
                        if tok.is_syllable() {
                            tok.is_alt_choice_rise = true;
                            tok.in_question_phrase = false;
                            tok.is_wh_question = false;
                        }
                    }
                    for tok in &mut tokens[or_idx..] {
                        if tok.is_syllable() {
                            tok.in_question_phrase = false;
                            tok.is_wh_question = false;
                        }
                    }
                } else {
                    for tok in &mut tokens[clause_start..] {
                        if is_wh {
                            tok.is_wh_question = true;
                        } else {
                            tok.in_question_phrase = true;
                        }
                    }
                }
            }
            if let Some(last) = tokens.last() {
                if !last.is_pause() {
                    tokens.push(ParsedEnglishToken::new_pause(get_boundary_pause_sec(piece)));
                }
            }
            continue;
        }

        let raw_piece_words: Vec<&str> = piece.split_whitespace().collect();
        if raw_piece_words.is_empty() {
            continue;
        }

        let is_auto_arpabet =
            !force_arpabet_mode && !force_ipa_mode && is_arpabet_span(&raw_piece_words);
        if force_arpabet_mode || is_auto_arpabet {
            let hint: Vec<&str> = if hint_word_cursor < display_words_hint.len() {
                vec![display_words_hint[hint_word_cursor]]
            } else {
                Vec::new()
            };
            let syls = parse_arpabet_tokens(&raw_piece_words, &hint);
            if force_arpabet_mode || !syls.is_empty() {
                if !hint.is_empty() {
                    hint_word_cursor += 1;
                }
                tokens.extend(syls);
                continue;
            }
        }

        let is_ipa_clause = force_ipa_mode
            || has_ipa_special(piece)
            || raw_trimmed.starts_with('/')
            || raw_trimmed.starts_with('[');
        let words: Vec<String> = if is_ipa_clause {
            raw_piece_words.iter().map(|&w| w.to_string()).collect()
        } else {
            let normalized = preprocess_inline_english_symbols(piece);
            let split_norm: Vec<&str> = normalized.split_whitespace().collect();
            expand_hyphenated_words(&split_norm)
        };
        if words.is_empty() {
            continue;
        }

        let is_connected_clause = words.len() >= 2;
        let clause_has_lower = piece.bytes().any(|b| b.is_ascii_lowercase());
        let enable_long_clause_chunking = !is_ipa_clause && words.len() >= 12;
        let mut words_since_break = 0usize;
        let clause_token_start = tokens.len();

        for (w_idx, raw_w) in words.iter().enumerate() {
            let stripped = raw_w.trim_matches(|c: char| matches!(c, '/' | '[' | ']'));
            if stripped.is_empty() {
                continue;
            }

            let is_bracketed_word = (raw_w.starts_with('/') || raw_w.starts_with('['))
                && (raw_w.ends_with('/') || raw_w.ends_with(']'))
                && raw_w.len() >= 2;

            if is_ipa_clause || is_bracketed_word || has_ipa_special(stripped) {
                let disp = if hint_word_cursor < display_words_hint.len() {
                    let h = display_words_hint[hint_word_cursor];
                    hint_word_cursor += 1;
                    h
                } else {
                    stripped
                };
                tokens.extend(parse_ipa_word(stripped, disp));
                continue;
            }

            if stripped.starts_with("__LETTER_")
                && stripped.ends_with("__")
                && stripped.len() == "__LETTER_A__".len()
            {
                let ch_byte = stripped.as_bytes()["__LETTER_".len()];
                if ch_byte.is_ascii_alphabetic() {
                    let mut buf = [0u8; 4];
                    let lower_ch = (ch_byte.to_ascii_lowercase() as char).encode_utf8(&mut buf);
                    let letter_arpa = lookup_letter_name(lower_ch).unwrap_or("EY1");
                    let upper_disp = (ch_byte.to_ascii_uppercase() as char).to_string();
                    let disp = if hint_word_cursor < display_words_hint.len() {
                        let h = display_words_hint[hint_word_cursor];
                        hint_word_cursor += 1;
                        h
                    } else {
                        upper_disp.as_str()
                    };
                    tokens.extend(parse_arpabet_string(letter_arpa, Some(disp)));
                    words_since_break += 1;
                    continue;
                }
            }

            let clean_alpha =
                stripped.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '\''));
            let lower = clean_alpha.to_ascii_lowercase();
            if lower.is_empty() {
                continue;
            }

            if enable_long_clause_chunking
                && words_since_break >= 3
                && words.len() - w_idx >= 3
                && tokens.len() > clause_token_start
                && !tokens.last().unwrap().is_pause()
            {
                if is_long_clause_strong_break(&lower) {
                    tokens.push(ParsedEnglishToken::new_pause(0.084));
                    words_since_break = 0;
                } else if words_since_break >= 5 && is_long_clause_predicate_break(&lower) {
                    tokens.push(ParsedEnglishToken::new_pause(0.074));
                    words_since_break = 0;
                } else if words_since_break >= 6
                    && (lower == "and" || lower == "but" || lower == "or")
                {
                    tokens.push(ParsedEnglishToken::new_pause(0.076));
                    words_since_break = 0;
                }
            }

            let disp = if hint_word_cursor < display_words_hint.len() {
                let h = display_words_hint[hint_word_cursor];
                hint_word_cursor += 1;
                h
            } else {
                stripped
            };

            let is_upper_acronym_in_mixed = clean_alpha.len() >= 2
                && clean_alpha.bytes().all(|b| b.is_ascii_uppercase())
                && clause_has_lower;

            let mut arpa: Option<String> = None;
            let is_clause_final = w_idx + 1 == words.len();

            if is_connected_clause && !is_upper_acronym_in_mixed {
                if let Some(red) = lookup_connected_reduction(&lower) {
                    arpa = Some(red.to_string());
                } else if !is_clause_final {
                    if let Some(weak) = lookup_weak_form(&lower) {
                        let next_starts_with_vowel = if w_idx + 1 < words.len() {
                            word_starts_with_vowel_sound(&words[w_idx + 1])
                        } else {
                            false
                        };
                        let prev_clean = if w_idx > 0 {
                            clean_lower_word_at(&words, (w_idx as isize) - 1)
                        } else {
                            String::new()
                        };
                        let prev_ended_vowel_or_rhotic = if tokens.len() > clause_token_start {
                            if let Some(prev_syl) = tokens.last().filter(|t| t.is_syllable()) {
                                prev_syl.coda.is_empty()
                                    || prev_syl.coda.last().map(String::as_str) == Some("R")
                                    || prev_syl.nucleus == "ER"
                                    || prev_syl.nucleus == "AXR"
                            } else {
                                false
                            }
                        } else {
                            false
                        };

                        let next_clean = if w_idx + 1 < words.len() {
                            clean_lower_word_at(&words, (w_idx as isize) + 1)
                        } else {
                            String::new()
                        };
                        let is_wh_copula_before_final_pronoun = lower == "are"
                            && w_idx == 1
                            && words.len() == 3
                            && is_wh_question_word(&prev_clean)
                            && matches!(next_clean.as_str(), "you" | "we" | "they");

                        if lower == "that"
                            && is_that_demonstrative(&words, w_idx, &prev_clean, &next_clean)
                        {
                            arpa = Some("DH AE1 T".to_string());
                        } else {
                            let chosen = if is_wh_copula_before_final_pronoun {
                                "AA1 R"
                            } else if w_idx == 0 && lower == "are" {
                                "AA2 R"
                            } else if lower == "are"
                                && (is_clear_copula_preceder(&prev_clean)
                                    || prev_ended_vowel_or_rhotic)
                            {
                                "AA2 R"
                            } else if w_idx == 0 && lower == "can" {
                                "K AE0 N"
                            } else if w_idx == 0 && lower == "do" {
                                "D UW0"
                            } else if lower == "and" && !next_starts_with_vowel {
                                "AX0 N"
                            } else if lower == "the" && next_starts_with_vowel {
                                "DH IY0"
                            } else if lower == "to" && next_starts_with_vowel {
                                "T UW0"
                            } else if lower == "into" && next_starts_with_vowel {
                                "IH0 N T UW0"
                            } else if lower == "do" && next_starts_with_vowel {
                                "D UW0"
                            } else {
                                weak
                            };
                            arpa = Some(chosen.to_string());
                        }
                    }
                } else if is_clause_final
                    && w_idx >= 1
                    && (lookup_clause_final_enclitic(&lower).is_some()
                        || lower == "we"
                        || lower == "they")
                {
                    let prev_clean = words[w_idx - 1]
                        .to_ascii_lowercase()
                        .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
                        .to_string();
                    let first_clean = words[0]
                        .to_ascii_lowercase()
                        .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
                        .to_string();
                    let is_wh_copula_enclitic = w_idx == 2
                        && words.len() == 3
                        && prev_clean == "are"
                        && is_wh_question_word(&first_clean)
                        && matches!(lower.as_str(), "you" | "we" | "they");
                    let clause_has_primary_stress = tokens[clause_token_start..]
                        .iter()
                        .any(|t| t.is_syllable() && t.stress == 1);

                    if is_wh_copula_enclitic {
                        if let Some(weak) = lookup_weak_form(&lower) {
                            arpa = Some(weak.to_string());
                        }
                    } else if let Some(enc) = lookup_clause_final_enclitic(&lower) {
                        if clause_has_primary_stress
                            && !is_non_verbal_preceding_word(&prev_clean)
                            && !is_wh_question_word(&prev_clean)
                        {
                            arpa = Some(enc.to_string());
                        }
                    }
                }
            }

            if arpa.is_none() && !is_upper_acronym_in_mixed {
                if let Some(het) = resolve_contextual_heteronym(&lower, &words, w_idx) {
                    arpa = Some(het.to_string());
                }
            }

            // Custom/external G2P runs AFTER connected weak forms & heteronyms so registering
            // a general dictionary does not strip function-word reduction or heteronyms.
            if arpa.is_none() {
                if let Some(ext_res) = resolve_external_english_g2p(stripped) {
                    let ext_syls = parse_external_g2p_result(&ext_res, disp);
                    if !ext_syls.is_empty() {
                        tokens.extend(ext_syls);
                        words_since_break += 1;
                        continue;
                    }
                }
            }

            if arpa.is_none() {
                // Multi-word numbers (e.g. "3.14" -> "three", "point", "one", "four") and
                // spelled acronyms (e.g. "g2p" -> "G", "2", "P") MUST emit separate word tokens
                // so syllabification never resyllabifies `/t/ + /w/` across word boundaries ("poin-TWUN").
                if is_numeric_literal_str(clean_alpha) {
                    let word_pairs = english_number_to_word_arpabets(clean_alpha);
                    if !word_pairs.is_empty() {
                        for (w_disp, w_arpa) in word_pairs {
                            tokens.extend(parse_arpabet_string(&w_arpa, Some(&w_disp)));
                        }
                        words_since_break += 1;
                        continue;
                    }
                }

                let is_upper_2_5 = (2..=5).contains(&clean_alpha.len())
                    && clean_alpha.bytes().all(|b| b.is_ascii_uppercase());
                let has_upper_vowel = clean_alpha
                    .bytes()
                    .any(|b| matches!(b, b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'));

                if let Some(pron_acr) = lookup_pronounceable_acronym(&lower) {
                    arpa = Some(pron_acr.to_string());
                } else if let Some(acr_words) = spell_acronym_to_word_arpabets(clean_alpha) {
                    for (w_disp, w_arpa) in acr_words {
                        tokens.extend(parse_arpabet_string(&w_arpa, Some(&w_disp)));
                    }
                    words_since_break += 1;
                    continue;
                } else if is_upper_2_5
                    && (is_known_acronym(&lower) || !has_upper_vowel || clause_has_lower)
                    && lookup_english_lexicon_owned(&lower).is_none()
                {
                    arpa = Some(fallback_english_word_to_arpabet(clean_alpha));
                } else if let Some(hit) = lookup_english_lexicon_owned(&lower) {
                    arpa = Some(hit);
                } else {
                    let g2p_input = if clause_has_lower {
                        clean_alpha
                    } else {
                        lower.as_str()
                    };
                    arpa = Some(fallback_english_word_to_arpabet(g2p_input));
                }
            }

            if let Some(arpa_str) = arpa {
                if !arpa_str.is_empty() {
                    tokens.extend(parse_arpabet_string(&arpa_str, Some(disp)));
                    words_since_break += 1;
                }
            }
        }
        if !is_ipa_clause && tokens.len() > clause_token_start {
            apply_nn_compound_stress(&mut tokens[clause_token_start..]);
        }
    }

    while tokens.last().map(|t| t.is_pause()).unwrap_or(false) {
        tokens.pop();
    }
    tokens
}
