//! Universal Cross-Language IPA Lyric Decomposition & Singing Spec Adapter (`ipa_lyrics`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/ipaLyrics.ts`.

use klatt_ipa::{
    is_universal_ipa_string, lookup_ipa_consonant_female, lookup_ipa_vowel_female,
    parse_ipa_sequence, resolve_ipa_consonant_spec_for_voice, resolve_ipa_vowel_target_for_voice,
    IpaConsonantAcousticSpec, IpaSegmentCategory, IpaSegmentModifiers, IpaVowelAcousticTarget,
    ParsedIpaSegment, ParsedIpaSyllableToken, ParsedIpaToken, DEFAULT_IPA_MODIFIERS,
};
use klatt_mandarin::is_hanzi_char;
use klatt_types::PhoneticsVoice;
use serde::{Deserialize, Serialize};

use crate::pitch_model::OnsetPitchCategory;
use crate::types::{SingingLanguage, SingingNote};

#[inline]
fn is_melisma(s: &str) -> bool {
    matches!(s, "-" | "~" | "ー" | "_slur_")
}

#[inline]
fn is_cont_plus(s: &str) -> bool {
    s == "+"
}

#[inline]
fn has_kana(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{3040}'..='\u{309F}').contains(&c)
            || ('\u{30A0}'..='\u{30FF}').contains(&c)
            || c == 'ー'
    })
}

#[inline]
fn has_pinyin_diacritic(s: &str) -> bool {
    s.chars().any(|c| "āáǎàōóǒòēéěèīíǐìūúǔùǖǘǚǜüÜ".contains(c))
}

fn is_modifier_base(s: &str) -> bool {
    matches!(
        s,
        "ʰ" | "ʱ"
            | "ʷ"
            | "ʲ"
            | "ˠ"
            | "ˤ"
            | "ⁿ"
            | "ˡ"
            | "ː"
            | "ˑ"
            | "̆"
            | "\u{0303}"
            | "\u{031A}"
            | "\u{0325}"
            | "\u{030A}"
            | "\u{0324}"
            | "\u{0330}"
            | "\u{0329}"
            | "\u{030D}"
            | "\u{032F}"
            | "\u{0361}"
            | "\u{035C}"
            | "\u{031D}"
            | "\u{031E}"
            | "\u{032C}"
            | "˞"
            | "ʼ"
    )
}

fn affricate_pair(a: &str, b: &str) -> Option<&'static str> {
    match (a, b) {
        ("t", "s") => Some("ts"),
        ("d", "z") => Some("dz"),
        ("t", "ʃ") => Some("tʃ"),
        ("d", "ʒ") => Some("dʒ"),
        ("ʈ", "ʂ") => Some("ʈʂ"),
        ("ɖ", "ʐ") => Some("ɖʐ"),
        ("t", "ɕ") => Some("tɕ"),
        ("d", "ʑ") => Some("dʑ"),
        ("p", "f") => Some("pf"),
        ("b", "v") => Some("bv"),
        ("t", "ɬ") => Some("tɬ"),
        ("d", "ɮ") => Some("dɮ"),
        ("c", "ç") => Some("cç"),
        ("ɟ", "ʝ") => Some("ɟʝ"),
        ("k", "x") => Some("kx"),
        ("ɡ", "ɣ") | ("g", "ɣ") => Some("ɡɣ"),
        ("t", "θ") => Some("tθ"),
        ("d", "ð") => Some("dð"),
        ("q", "χ") => Some("qχ"),
        _ => None,
    }
}

fn classify_base_category(base: &str) -> IpaSegmentCategory {
    if lookup_ipa_vowel_female(base).is_some() {
        return IpaSegmentCategory::Vowel;
    }
    if let Some(entry) = lookup_ipa_consonant_female(base) {
        return entry.category;
    }
    if matches!(
        base,
        "ts" | "dz"
            | "tʃ"
            | "dʒ"
            | "ʈʂ"
            | "ɖʐ"
            | "tɕ"
            | "dʑ"
            | "pf"
            | "bv"
            | "tɬ"
            | "dɮ"
            | "cç"
            | "ɟʝ"
            | "kx"
            | "ɡɣ"
            | "tθ"
            | "dð"
            | "qχ"
    ) {
        return IpaSegmentCategory::Affricate;
    }
    IpaSegmentCategory::Stop
}

fn is_voiced_consonant_base(base: &str) -> bool {
    if let Some(entry) = lookup_ipa_consonant_female(base) {
        return entry.voiced;
    }
    matches!(base, "g" | "ɡb" | "gb" | "ŋm")
}

fn apply_char_to_modifiers(mut mods: IpaSegmentModifiers, ch: &str) -> IpaSegmentModifiers {
    match ch {
        "ʰ" => mods.aspirated = true,
        "ʱ" | "\u{0324}" => mods.breathy = true,
        "\u{0330}" => mods.creaky = true,
        "\u{0325}" | "\u{030A}" => mods.voiceless = true,
        "\u{032C}" => mods.voiced_override = true,
        "\u{0303}" => mods.nasalized = true,
        "ʷ" => mods.labialized = true,
        "ʲ" => mods.palatalized = true,
        "ˠ" => mods.velarized = true,
        "ˤ" => mods.pharyngealized = true,
        "ⁿ" => mods.nasal_release = true,
        "ˡ" => mods.lateral_release = true,
        "ʼ" => mods.ejective = true,
        "\u{031D}" => mods.raised = true,
        "\u{031E}" => mods.lowered = true,
        "˞" => mods.rhotic = true,
        "\u{031A}" => mods.unreleased = true,
        "\u{0329}" | "\u{030D}" => mods.syllabic = true,
        "\u{032F}" => mods.non_syllabic = true,
        "ː" => mods.length_mul = mods.length_mul.max(1.65),
        "ˑ" => mods.length_mul = mods.length_mul.max(1.28),
        "̆" => mods.length_mul = 0.58,
        _ => {}
    }
    mods
}

fn format_normalized_segment_ipa(seg: &ParsedIpaSegment) -> String {
    let mut s = seg.base.clone();
    if seg.modifiers.nasalized {
        s.push('\u{0303}');
    }
    if seg.modifiers.labialized {
        s.push('ʷ');
    }
    if seg.modifiers.palatalized {
        s.push('ʲ');
    }
    if seg.modifiers.velarized {
        s.push('ˠ');
    }
    if seg.modifiers.pharyngealized {
        s.push('ˤ');
    }
    if seg.modifiers.aspirated {
        s.push('ʰ');
    }
    if seg.modifiers.breathy {
        s.push('ʱ');
    }
    if seg.modifiers.ejective {
        s.push('ʼ');
    }
    if seg.modifiers.nasal_release {
        s.push('ⁿ');
    }
    if seg.modifiers.lateral_release {
        s.push('ˡ');
    }
    if seg.modifiers.rhotic {
        s.push('˞');
    }
    if seg.modifiers.unreleased {
        s.push('\u{031A}');
    }
    if seg.modifiers.length_mul >= 1.5 {
        s.push('ː');
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpaNoteKind {
    Lyric,
    Melisma,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaSingingConsonantItem {
    pub seg: ParsedIpaSegment,
    pub spec: IpaConsonantAcousticSpec,
    pub ipa: String,
    pub unreleased: bool,
    pub sonorant: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaSingingSyllableSpec {
    pub display_text: String,
    pub phonetic_text: String,
    pub stress: u8,
    pub word_initial: bool,
    pub word_final: bool,
    pub onset: Vec<IpaSingingConsonantItem>,
    pub medial_seg: Option<ParsedIpaSegment>,
    pub medial_vowel_target: Option<IpaVowelAcousticTarget>,
    pub nucleus_seg: ParsedIpaSegment,
    pub primary_vowel_target: IpaVowelAcousticTarget,
    pub offglide_seg: Option<ParsedIpaSegment>,
    pub offglide_vowel_target: Option<IpaVowelAcousticTarget>,
    pub coda: Vec<IpaSingingConsonantItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedIpaSingingNoteItem {
    pub kind: IpaNoteKind,
    pub display_text: String,
    pub phonetic_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syllable: Option<IpaSingingSyllableSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_continuation_plus: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaClusterSegmentPlan {
    pub item: IpaSingingConsonantItem,
    pub raw_dur_sec: f64,
    pub closure_frac: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpaOnsetClusterPlan {
    pub segments: Vec<IpaClusterSegmentPlan>,
    pub raw_pre_sec: f64,
    pub category: OnsetPitchCategory,
    pub starts_voiceless: bool,
}

pub fn is_delimited_ipa_lyric(raw: &str) -> bool {
    let s = raw.trim();
    (s.starts_with('/') && s.ends_with('/') && s.chars().count() >= 3)
        || (s.starts_with('[') && s.ends_with(']') && s.chars().count() >= 3)
}

pub fn is_universal_ipa_singing_lyric(raw_lyric: &str) -> bool {
    let s = raw_lyric.trim();
    if s.is_empty() || is_melisma(s) || is_cont_plus(s) {
        return false;
    }
    if has_kana(s) || s.chars().any(is_hanzi_char) {
        return false;
    }
    if !is_delimited_ipa_lyric(s) && has_pinyin_diacritic(s) {
        return false;
    }
    if is_delimited_ipa_lyric(s) {
        is_universal_ipa_string(s)
    } else if !s.is_ascii() {
        // Contains non-ASCII IPA characters or diacritics (e.g. `yː`, `ỹ`, `qʼ`, `qʰ`):
        // preserve `y` and `q` directly so French `[y]` / Arabic `[q]` are not stripped.
        is_universal_ipa_string(s)
    } else {
        let probe: String = s
            .chars()
            .filter(|&c| !matches!(c, 'q' | 'y' | 'Q' | 'Y'))
            .collect();
        !probe.is_empty() && is_universal_ipa_string(&probe)
    }
}

pub fn is_cross_language_ipa_note_lyric(raw_lyric: &str, host_lang: SingingLanguage) -> bool {
    let s = raw_lyric.trim();
    if s.is_empty() || is_melisma(s) || is_cont_plus(s) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(lower.as_str(), "r" | "rest" | "sil" | "br" | "breath") {
        return false;
    }
    match host_lang {
        SingingLanguage::Ipa => true,
        SingingLanguage::En => is_universal_ipa_singing_lyric(s),
        SingingLanguage::Zh | SingingLanguage::Ja | SingingLanguage::Ko => {
            is_delimited_ipa_lyric(s) || is_universal_ipa_singing_lyric(s)
        }
    }
}

fn normalize_parsed_syllable_token(tok: &ParsedIpaSyllableToken) -> ParsedIpaSyllableToken {
    let mut all_raw_segs: Vec<ParsedIpaSegment> = Vec::new();
    all_raw_segs.extend(tok.onset.iter().cloned());
    all_raw_segs.extend(tok.medial.iter().cloned());
    all_raw_segs.push(tok.nucleus.clone());
    all_raw_segs.extend(tok.offglide.iter().cloned());
    all_raw_segs.extend(tok.coda.iter().cloned());

    let has_untied_affricate = |segs: &[ParsedIpaSegment]| -> bool {
        segs.windows(2)
            .any(|w| affricate_pair(&w[0].base, &w[1].base).is_some())
    };
    let needs_cleanup = all_raw_segs.iter().any(|s| {
        is_modifier_base(&s.base)
            || (s.category == IpaSegmentCategory::Stop
                && lookup_ipa_consonant_female(&s.base).is_none()
                && !matches!(s.base.as_str(), "g" | "gb" | "k͡p" | "ɡ͡b"))
    }) || has_untied_affricate(&tok.onset)
        || has_untied_affricate(&tok.coda);

    if !needs_cleanup {
        return tok.clone();
    }

    let mut cleaned_seq: Vec<ParsedIpaSegment> = Vec::new();
    for cur in all_raw_segs {
        if cur.base == "\u{0361}" || cur.base == "\u{035C}" {
            continue;
        }
        if is_modifier_base(&cur.base) {
            if let Some(prev) = cleaned_seq.last_mut() {
                let next_mods = apply_char_to_modifiers(prev.modifiers, &cur.base);
                prev.raw.push_str(&cur.raw);
                prev.voiced = if next_mods.voiceless {
                    false
                } else if next_mods.breathy {
                    true
                } else {
                    prev.voiced
                };
                prev.modifiers = next_mods;
            }
            continue;
        }

        let base_norm = if cur.base == "g" {
            "ɡ".to_string()
        } else {
            cur.base.clone()
        };

        if let Some(prev) = cleaned_seq.last_mut() {
            if let Some(aff_base) = affricate_pair(&prev.base, &base_norm) {
                if !prev.modifiers.aspirated
                    && !prev.modifiers.breathy
                    && !prev.modifiers.labialized
                {
                    let mut merged_mods = prev.modifiers;
                    merged_mods.aspirated |= cur.modifiers.aspirated;
                    merged_mods.breathy |= cur.modifiers.breathy;
                    merged_mods.labialized |= cur.modifiers.labialized;
                    merged_mods.palatalized |= cur.modifiers.palatalized;
                    prev.raw.push_str(&cur.raw);
                    prev.base = aff_base.to_string();
                    prev.category = IpaSegmentCategory::Affricate;
                    prev.voiced = is_voiced_consonant_base(aff_base) || merged_mods.breathy;
                    prev.modifiers = merged_mods;
                    continue;
                }
            }
        }

        let cat = classify_base_category(&base_norm);
        let voiced = if cat == IpaSegmentCategory::Vowel {
            !cur.modifiers.voiceless
        } else {
            (is_voiced_consonant_base(&base_norm) || cur.modifiers.breathy)
                && !cur.modifiers.voiceless
        };
        cleaned_seq.push(ParsedIpaSegment {
            raw: cur.raw,
            base: base_norm,
            category: cat,
            voiced,
            modifiers: cur.modifiers,
        });
    }

    let nuc_idx = cleaned_seq
        .iter()
        .position(|s| s.category == IpaSegmentCategory::Vowel && !s.modifiers.non_syllabic)
        .or_else(|| {
            cleaned_seq.iter().position(|s| {
                s.modifiers.syllabic
                    || s.category == IpaSegmentCategory::Nasal
                    || s.category == IpaSegmentCategory::Liquid
            })
        });

    let Some(nuc_idx) = nuc_idx else {
        let fallback_nuc = ParsedIpaSegment {
            raw: "a".to_string(),
            base: "a".to_string(),
            category: IpaSegmentCategory::Vowel,
            voiced: true,
            modifiers: DEFAULT_IPA_MODIFIERS,
        };
        let mut out = tok.clone();
        out.onset = cleaned_seq;
        out.medial.clear();
        out.nucleus = fallback_nuc;
        out.offglide.clear();
        out.coda.clear();
        return out;
    };

    let pre_nuc = &cleaned_seq[..nuc_idx];
    let nuc_seg = cleaned_seq[nuc_idx].clone();
    let post_nuc = &cleaned_seq[nuc_idx + 1..];

    let mut onset = Vec::new();
    let mut medial = Vec::new();
    for (idx, s) in pre_nuc.iter().enumerate() {
        if idx > 0 && idx + 1 == pre_nuc.len() && s.category == IpaSegmentCategory::Glide {
            medial.push(s.clone());
        } else {
            onset.push(s.clone());
        }
    }

    let mut offglide = Vec::new();
    let mut coda = Vec::new();
    for s in post_nuc {
        if coda.is_empty()
            && (s.category == IpaSegmentCategory::Vowel
                || (s.category == IpaSegmentCategory::Glide && offglide.is_empty()))
        {
            let as_vowel = if s.category == IpaSegmentCategory::Glide {
                let b = match s.base.as_str() {
                    "j" => "ɪ",
                    "w" => "ʊ",
                    "ɥ" => "ʏ",
                    _ => "ə",
                };
                ParsedIpaSegment {
                    raw: s.raw.clone(),
                    base: b.to_string(),
                    category: IpaSegmentCategory::Vowel,
                    voiced: true,
                    modifiers: s.modifiers,
                }
            } else {
                s.clone()
            };
            offglide.push(as_vowel);
        } else {
            coda.push(s.clone());
        }
    }

    let mut out = tok.clone();
    out.onset = onset;
    out.medial = medial;
    out.nucleus = nuc_seg;
    out.offglide = offglide;
    out.coda = coda;
    out
}

fn resolve_singing_vowel_target(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> IpaVowelAcousticTarget {
    resolve_ipa_vowel_target_for_voice(seg, voice, vt_scale)
}

fn resolve_singing_consonant_spec(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
    following_formants: [f64; 4],
    is_coda: bool,
) -> IpaConsonantAcousticSpec {
    let mut base_spec =
        resolve_ipa_consonant_spec_for_voice(seg, voice, vt_scale, Some(following_formants));
    if lookup_ipa_consonant_female(&seg.base).is_some() {
        return base_spec;
    }
    if seg.base == "ʔ" {
        base_spec.locus = following_formants;
        base_spec.closure_sec = if is_coda { 0.036 } else { 0.024 };
        base_spec.burst_sec = 0.0;
        base_spec.burst_amp = 0.0;
    }
    base_spec
}

fn build_ipa_singing_syllable_spec(
    raw_tok: &ParsedIpaSyllableToken,
    display_text: &str,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> IpaSingingSyllableSpec {
    let tok = normalize_parsed_syllable_token(raw_tok);
    let primary_vowel_target = resolve_singing_vowel_target(&tok.nucleus, voice, vt_scale);

    let (onset_segs, medial_seg) = if tok.onset.is_empty() && !tok.medial.is_empty() {
        (tok.medial.clone(), None)
    } else {
        (tok.onset.clone(), tok.medial.first().cloned())
    };

    let medial_vowel_target = medial_seg.as_ref().map(|ms| {
        let mapped_base = match ms.base.as_str() {
            "j" => "i",
            "ɥ" => "y",
            "w" => "u",
            other => other,
        };
        let as_vowel = ParsedIpaSegment {
            raw: ms.raw.clone(),
            base: mapped_base.to_string(),
            category: IpaSegmentCategory::Vowel,
            voiced: true,
            modifiers: ms.modifiers,
        };
        resolve_singing_vowel_target(&as_vowel, voice, vt_scale)
    });

    let offglide_seg = tok.offglide.first().cloned();
    let offglide_vowel_target = offglide_seg
        .as_ref()
        .map(|os| resolve_singing_vowel_target(os, voice, vt_scale));

    let ref_onset_formants = medial_vowel_target
        .as_ref()
        .map(|t| t.formants)
        .unwrap_or(primary_vowel_target.formants);

    let onset: Vec<IpaSingingConsonantItem> = onset_segs
        .into_iter()
        .map(|seg| {
            let spec =
                resolve_singing_consonant_spec(&seg, voice, vt_scale, ref_onset_formants, false);
            let sonorant = matches!(
                seg.category,
                IpaSegmentCategory::Nasal
                    | IpaSegmentCategory::Liquid
                    | IpaSegmentCategory::Glide
                    | IpaSegmentCategory::Trill
                    | IpaSegmentCategory::Tap
            );
            let ipa = format_normalized_segment_ipa(&seg);
            let unreleased = seg.modifiers.unreleased;
            IpaSingingConsonantItem {
                seg,
                spec,
                ipa,
                unreleased,
                sonorant,
            }
        })
        .collect();

    let ref_coda_formants = offglide_vowel_target
        .as_ref()
        .map(|t| t.formants)
        .unwrap_or(primary_vowel_target.formants);
    let is_checked_syllable = tok.tone.is_checked;
    let coda_len = tok.coda.len();

    let coda: Vec<IpaSingingConsonantItem> = tok
        .coda
        .into_iter()
        .enumerate()
        .map(|(idx, seg)| {
            let is_last_coda = idx + 1 == coda_len;
            let is_oral_or_glottal_stop = seg.category == IpaSegmentCategory::Stop;
            let unreleased = seg.modifiers.unreleased
                || seg.base == "ʔ"
                || (is_checked_syllable && is_last_coda && is_oral_or_glottal_stop);
            let mut patched_seg = seg;
            if unreleased && !patched_seg.modifiers.unreleased && patched_seg.base != "ʔ" {
                patched_seg.modifiers.unreleased = true;
            }
            let spec = resolve_singing_consonant_spec(
                &patched_seg,
                voice,
                vt_scale,
                ref_coda_formants,
                true,
            );
            let sonorant = matches!(
                patched_seg.category,
                IpaSegmentCategory::Nasal
                    | IpaSegmentCategory::Liquid
                    | IpaSegmentCategory::Glide
                    | IpaSegmentCategory::Trill
                    | IpaSegmentCategory::Tap
            );
            let ipa = if patched_seg.base == "ʔ" {
                "ʔ".to_string()
            } else {
                format_normalized_segment_ipa(&patched_seg)
            };
            IpaSingingConsonantItem {
                seg: patched_seg,
                spec,
                ipa,
                unreleased,
                sonorant,
            }
        })
        .collect();

    let med_ipa = medial_seg
        .as_ref()
        .map(format_normalized_segment_ipa)
        .unwrap_or_default();
    let nuc_ipa = format_normalized_segment_ipa(&tok.nucleus);
    let off_ipa = offglide_seg
        .as_ref()
        .map(format_normalized_segment_ipa)
        .unwrap_or_default();
    let onset_ipa: String = onset.iter().map(|c| c.ipa.as_str()).collect();
    let coda_ipa: String = coda.iter().map(|c| c.ipa.as_str()).collect();
    let phonetic_text = format!("{onset_ipa}{med_ipa}{nuc_ipa}{off_ipa}{coda_ipa}");

    IpaSingingSyllableSpec {
        display_text: display_text.to_string(),
        phonetic_text: if phonetic_text.is_empty() {
            nuc_ipa
        } else {
            phonetic_text
        },
        stress: tok.stress.min(2),
        word_initial: tok.word_initial,
        word_final: tok.word_final,
        onset,
        medial_seg,
        medial_vowel_target,
        nucleus_seg: tok.nucleus,
        primary_vowel_target,
        offglide_seg,
        offglide_vowel_target,
        coda,
    }
}

fn strip_ipa_tones(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let is_tone_sym = ('\u{02E5}'..='\u{02E9}').contains(&ch)
            || ('\u{A708}'..='\u{A71C}').contains(&ch)
            || ('\u{1DC4}'..='\u{1DC9}').contains(&ch)
            || matches!(
                ch,
                '⁰' | '¹'
                    | '²'
                    | '³'
                    | '⁴'
                    | '⁵'
                    | 'ꜜ'
                    | 'ꜛ'
                    | '↓'
                    | '↑'
                    | '↗'
                    | '↘'
                    | '\u{030B}'
                    | '\u{030F}'
            );
        if is_tone_sym {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() && j - i < 3 {
                j += 1;
            }
            let at_boundary = j == chars.len()
                || chars[j].is_whitespace()
                || matches!(chars[j], '/' | ']' | '|' | '.');
            if at_boundary {
                i = j;
                continue;
            }
        }
        if ch == '.' {
            out.push(' ');
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out.trim().to_string()
}

fn parse_raw_ipa_lyric_to_syllable_tokens(raw_lyric: &str) -> Vec<ParsedIpaSyllableToken> {
    let trimmed = raw_lyric.trim();
    let stripped_outer = trimmed
        .trim_start_matches(['/', '['])
        .trim_end_matches(['/', ']'])
        .trim();
    let tone_stripped = strip_ipa_tones(stripped_outer);
    let safe_input = if !tone_stripped.is_empty() {
        tone_stripped.as_str()
    } else if !stripped_outer.is_empty() {
        stripped_outer
    } else {
        "a"
    };

    let parsed = parse_ipa_sequence(safe_input, None);
    let syls: Vec<ParsedIpaSyllableToken> = parsed
        .into_iter()
        .filter_map(|tok| match tok {
            ParsedIpaToken::Syllable(s) => Some(s),
            ParsedIpaToken::Pause(_) => None,
        })
        .collect();
    if !syls.is_empty() {
        return syls;
    }

    parse_ipa_sequence("a", None)
        .into_iter()
        .filter_map(|tok| match tok {
            ParsedIpaToken::Syllable(s) => Some(s),
            ParsedIpaToken::Pause(_) => None,
        })
        .collect()
}

/// Parse a potentially multi-syllable IPA lyric (e.g. `/sa.ku.ra/`, `[a.mo.re]`) into
/// individual `IpaSingingSyllableSpec` items without dropping interior syllables.
pub fn parse_ipa_singing_syllables(
    raw_lyric: &str,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> Vec<IpaSingingSyllableSpec> {
    let syls = parse_raw_ipa_lyric_to_syllable_tokens(raw_lyric);
    let trimmed = raw_lyric.trim();
    let disp_head = if trimmed.is_empty() { "a" } else { trimmed };
    let total = syls.len();
    syls.iter()
        .enumerate()
        .map(|(idx, tok)| {
            let disp = if idx == 0 {
                disp_head.to_string()
            } else {
                format!("{disp_head}({})", idx + 1)
            };
            let mut spec = build_ipa_singing_syllable_spec(tok, &disp, voice, vt_scale);
            spec.word_initial = idx == 0;
            spec.word_final = idx + 1 == total;
            spec
        })
        .collect()
}

/// Resolve an inline cross-language IPA lyric at `start_idx` together with any immediately
/// following `+` continuation slots (e.g. `[sa.ku.ra]` `+` `+` inside a `Zh`/`Ja`/`En` score).
/// Returns `(note_idx, ResolvedIpaSingingNoteItem)` pairs for every consumed note.
pub fn resolve_inline_ipa_with_continuations(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
    start_idx: usize,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> Vec<(usize, ResolvedIpaSingingNoteItem)> {
    let n = notes.len();
    if start_idx >= n {
        return Vec::new();
    }
    let raw_head = notes[start_idx].lyric.as_deref().unwrap_or("").trim();
    let disp_head = if raw_head.is_empty() { "a" } else { raw_head };

    let mut slot_indices = vec![start_idx];
    let mut melisma_indices: Vec<usize> = Vec::new();
    let mut scan = start_idx + 1;
    while scan < n && parsed_midis.get(scan).copied().flatten().is_some() {
        let scan_lyr = notes[scan].lyric.as_deref().unwrap_or("").trim();
        let low = scan_lyr.to_ascii_lowercase();
        if matches!(low.as_str(), "rest" | "sil") {
            break;
        }
        if is_cont_plus(scan_lyr) {
            slot_indices.push(scan);
            scan += 1;
        } else if is_melisma(scan_lyr) {
            melisma_indices.push(scan);
            scan += 1;
        } else {
            break;
        }
    }

    let mut pairs: Vec<(usize, ResolvedIpaSingingNoteItem)> = Vec::new();
    if slot_indices.len() == 1 {
        let spec = parse_single_ipa_singing_lyric(disp_head, voice, vt_scale);
        let phon = spec.phonetic_text.clone();
        pairs.push((
            start_idx,
            ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Lyric,
                display_text: disp_head.to_string(),
                phonetic_text: phon,
                syllable: Some(spec),
                is_continuation_plus: None,
            },
        ));
    } else {
        let syl_specs = parse_ipa_singing_syllables(disp_head, voice, vt_scale);
        for (s_idx, &n_idx) in slot_indices.iter().enumerate() {
            if s_idx < syl_specs.len() {
                let spec = syl_specs[s_idx].clone();
                let disp = spec.display_text.clone();
                let phon = spec.phonetic_text.clone();
                pairs.push((
                    n_idx,
                    ResolvedIpaSingingNoteItem {
                        kind: IpaNoteKind::Lyric,
                        display_text: disp,
                        phonetic_text: phon,
                        syllable: Some(spec),
                        is_continuation_plus: Some(s_idx > 0),
                    },
                ));
            } else {
                pairs.push((
                    n_idx,
                    ResolvedIpaSingingNoteItem {
                        kind: IpaNoteKind::Melisma,
                        display_text: "-".to_string(),
                        phonetic_text: "-".to_string(),
                        syllable: None,
                        is_continuation_plus: Some(true),
                    },
                ));
            }
        }
        for m_idx in melisma_indices {
            pairs.push((
                m_idx,
                ResolvedIpaSingingNoteItem {
                    kind: IpaNoteKind::Melisma,
                    display_text: "-".to_string(),
                    phonetic_text: "-".to_string(),
                    syllable: None,
                    is_continuation_plus: None,
                },
            ));
        }
    }
    pairs
}

pub fn parse_single_ipa_singing_lyric(
    raw_lyric: &str,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> IpaSingingSyllableSpec {
    let syls = parse_raw_ipa_lyric_to_syllable_tokens(raw_lyric);
    let trimmed = raw_lyric.trim();
    let disp = if trimmed.is_empty() { "a" } else { trimmed };
    if syls.len() == 1 {
        return build_ipa_singing_syllable_spec(&syls[0], disp, voice, vt_scale);
    }
    let first = normalize_parsed_syllable_token(&syls[0]);
    let last = normalize_parsed_syllable_token(&syls[syls.len() - 1]);
    let mut merged = first.clone();
    merged.offglide = if !first.offglide.is_empty() {
        first.offglide
    } else if last.nucleus != first.nucleus && first.coda.is_empty() {
        vec![last.nucleus]
    } else {
        Vec::new()
    };
    merged.coda.extend(last.coda);
    merged.word_initial = true;
    merged.word_final = true;
    build_ipa_singing_syllable_spec(&merged, disp, voice, vt_scale)
}

pub fn resolve_ipa_note_lyrics(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> Vec<ResolvedIpaSingingNoteItem> {
    let n = notes.len();
    let mut out: Vec<Option<ResolvedIpaSingingNoteItem>> = vec![None; n];

    let is_rest = |idx: usize| -> bool {
        if parsed_midis.get(idx).copied().flatten().is_none() {
            return true;
        }
        let l = notes[idx]
            .lyric
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        // Do not misclassify bare pitched `r` (alveolar trill [r]) as a rest
        matches!(l.as_str(), "rest" | "sil")
    };

    let mut i = 0usize;
    while i < n {
        let note = &notes[i];
        let raw_lyric = note.lyric.as_deref().unwrap_or("").trim();

        if is_rest(i) {
            out[i] = Some(ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Rest,
                display_text: if note.breath.unwrap_or(false) {
                    "breath".to_string()
                } else {
                    String::new()
                },
                phonetic_text: String::new(),
                syllable: None,
                is_continuation_plus: None,
            });
            i += 1;
            continue;
        }

        if is_melisma(raw_lyric) {
            out[i] = Some(ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Melisma,
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                syllable: None,
                is_continuation_plus: None,
            });
            i += 1;
            continue;
        }

        if is_cont_plus(raw_lyric) {
            out[i] = Some(ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Melisma,
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                syllable: None,
                is_continuation_plus: Some(true),
            });
            i += 1;
            continue;
        }

        let mut slot_indices = vec![i];
        let mut scan = i + 1;
        while scan < n && !is_rest(scan) {
            let scan_lyr = notes[scan].lyric.as_deref().unwrap_or("").trim();
            if is_cont_plus(scan_lyr) {
                slot_indices.push(scan);
                scan += 1;
            } else if is_melisma(scan_lyr) {
                out[scan] = Some(ResolvedIpaSingingNoteItem {
                    kind: IpaNoteKind::Melisma,
                    display_text: "-".to_string(),
                    phonetic_text: "-".to_string(),
                    syllable: None,
                    is_continuation_plus: None,
                });
                scan += 1;
            } else {
                break;
            }
        }

        let disp_head = if raw_lyric.is_empty() { "a" } else { raw_lyric };
        let syl_tokens = parse_raw_ipa_lyric_to_syllable_tokens(disp_head);

        if slot_indices.len() == 1 {
            let spec = parse_single_ipa_singing_lyric(disp_head, voice, vt_scale);
            let phon = spec.phonetic_text.clone();
            out[i] = Some(ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Lyric,
                display_text: disp_head.to_string(),
                phonetic_text: phon,
                syllable: Some(spec),
                is_continuation_plus: None,
            });
        } else {
            for (s_idx, &n_idx) in slot_indices.iter().enumerate() {
                if s_idx < syl_tokens.len() {
                    let disp = if s_idx == 0 {
                        disp_head.to_string()
                    } else {
                        format!("{disp_head}({})", s_idx + 1)
                    };
                    let spec =
                        build_ipa_singing_syllable_spec(&syl_tokens[s_idx], &disp, voice, vt_scale);
                    let phon = spec.phonetic_text.clone();
                    out[n_idx] = Some(ResolvedIpaSingingNoteItem {
                        kind: IpaNoteKind::Lyric,
                        display_text: disp,
                        phonetic_text: phon,
                        syllable: Some(spec),
                        is_continuation_plus: Some(s_idx > 0),
                    });
                } else {
                    out[n_idx] = Some(ResolvedIpaSingingNoteItem {
                        kind: IpaNoteKind::Melisma,
                        display_text: "-".to_string(),
                        phonetic_text: "-".to_string(),
                        syllable: None,
                        is_continuation_plus: Some(true),
                    });
                }
            }
        }

        i = scan;
    }

    out.into_iter()
        .map(|opt| {
            opt.unwrap_or(ResolvedIpaSingingNoteItem {
                kind: IpaNoteKind::Rest,
                display_text: String::new(),
                phonetic_text: String::new(),
                syllable: None,
                is_continuation_plus: None,
            })
        })
        .collect()
}

pub fn build_ipa_onset_cluster_plan(
    syl: Option<&IpaSingingSyllableSpec>,
    consonant_velocity: f64,
) -> IpaOnsetClusterPlan {
    let Some(syl) = syl else {
        return IpaOnsetClusterPlan {
            segments: Vec::new(),
            raw_pre_sec: 0.0,
            category: OnsetPitchCategory::Zero,
            starts_voiceless: false,
        };
    };
    if syl.onset.is_empty() {
        return IpaOnsetClusterPlan {
            segments: Vec::new(),
            raw_pre_sec: 0.0,
            category: OnsetPitchCategory::Zero,
            starts_voiceless: false,
        };
    }

    let vel_scale = (1.0 / consonant_velocity.clamp(0.5, 2.4)).clamp(0.52, 1.65);
    let len = syl.onset.len();
    let cluster_mul = if len >= 3 {
        0.66
    } else if len == 2 {
        0.78
    } else {
        1.0
    };

    let mut segments = Vec::with_capacity(len);
    let mut total_sec = 0.0_f64;

    for (idx, item) in syl.onset.iter().enumerate() {
        let seg = &item.seg;
        let spec = &item.spec;
        let raw_dur: f64;
        let mut closure_frac = 0.0_f64;

        if seg.base == "ʔ" {
            raw_dur = 0.024 * vel_scale;
            closure_frac = 1.0;
        } else {
            match seg.category {
                IpaSegmentCategory::Stop => {
                    if seg.modifiers.breathy {
                        let cl = 0.036 * cluster_mul;
                        let vot = 0.028 * cluster_mul;
                        raw_dur = (cl + vot) * vel_scale;
                        closure_frac = cl / (cl + vot);
                    } else if seg.modifiers.aspirated {
                        let cl = 0.038 * cluster_mul;
                        let vot = 0.042_f64.max(spec.vot_sec * 0.85) * cluster_mul;
                        raw_dur = (cl + vot) * vel_scale;
                        closure_frac = cl / (cl + vot);
                    } else if spec.voiced {
                        let cl = 0.036 * cluster_mul;
                        let vot = 0.010;
                        raw_dur = (cl + vot) * vel_scale;
                        closure_frac = cl / (cl + vot);
                    } else {
                        let cl = 0.032 * cluster_mul;
                        let vot = 0.013;
                        raw_dur = (cl + vot) * vel_scale;
                        closure_frac = cl / (cl + vot);
                    }
                }
                IpaSegmentCategory::Affricate => {
                    let cl = 0.032 * cluster_mul;
                    let fr = (if seg.modifiers.aspirated {
                        0.060
                    } else {
                        0.044
                    }) * cluster_mul;
                    raw_dur = (cl + fr) * vel_scale;
                    closure_frac = cl / (cl + fr);
                }
                IpaSegmentCategory::Fricative => {
                    let base_fric = if spec.voiced { 0.054 } else { 0.072 };
                    raw_dur = base_fric * cluster_mul * vel_scale;
                }
                IpaSegmentCategory::Nasal | IpaSegmentCategory::Liquid => {
                    raw_dur = 0.054 * cluster_mul * vel_scale;
                }
                IpaSegmentCategory::Trill => {
                    raw_dur = 0.068 * vel_scale;
                }
                IpaSegmentCategory::Tap => {
                    raw_dur = 0.024 * vel_scale;
                }
                IpaSegmentCategory::Glide | IpaSegmentCategory::Vowel => {
                    raw_dur = (if idx > 0 { 0.030 } else { 0.042 }) * vel_scale;
                }
            }
        }

        segments.push(IpaClusterSegmentPlan {
            item: item.clone(),
            raw_dur_sec: raw_dur,
            closure_frac,
        });
        total_sec += raw_dur;
    }

    let starts_voiceless = !segments[0].item.spec.voiced;
    let last = &segments[segments.len() - 1].item;
    let category = if !last.spec.voiced {
        OnsetPitchCategory::Voiceless
    } else if last.seg.category == IpaSegmentCategory::Glide && len == 1 {
        OnsetPitchCategory::Zero
    } else {
        OnsetPitchCategory::Voiced
    };

    IpaOnsetClusterPlan {
        segments,
        raw_pre_sec: total_sec,
        category,
        starts_voiceless,
    }
}
