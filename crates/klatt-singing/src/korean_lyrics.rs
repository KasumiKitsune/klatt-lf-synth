//! Korean Hangul Lyric Decomposition, Cross-Note Phonology/Liaison & Singing Spec Adapter.

use klatt_korean::{
    apply_korean_phonology, compose_hangul, decompose_hangul, decompose_jungseong,
    korean_vowel_formant_by_gender, normalize_korean_text, Choseong, Jongseong, KoreanGlideKind,
    RawHangulSyl,
};
use klatt_types::{resolve_voice_profile, PhoneticsVoice};

use crate::english_lyrics::{is_melisma_lyric_token, is_syllable_cont_token};
use crate::ipa_lyrics::{parse_single_ipa_singing_lyric, IpaSingingSyllableSpec};
use crate::types::SingingNote;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoreanNoteKind {
    Rest,
    Lyric,
    Melisma,
}

#[derive(Debug, Clone)]
pub struct ResolvedKoreanNoteItem {
    pub kind: KoreanNoteKind,
    pub display_text: String,
    pub phonetic_text: String,
    pub surface_hangul: String,
    pub liaison_label: Option<String>,
    pub syllable: Option<IpaSingingSyllableSpec>,
}

/// Convert a surface Korean syllable (after phonology) into an IPA string for `klatt-singing`.
pub fn korean_syllable_to_singing_ipa(
    cho: Choseong,
    jung: klatt_korean::Jungseong,
    jong: Jongseong,
    intervocalic: bool,
    after_rieul_coda: bool,
    is_word_initial: bool,
) -> String {
    let mut ipa = String::new();

    // 1. Onset (초성)
    let pal_siot = jung.palatalizes_siot();
    let onset_str = match cho {
        Choseong::Ieung => "",
        Choseong::Giyeok => {
            if intervocalic {
                "ɡ"
            } else {
                "k"
            }
        }
        Choseong::Digeut => {
            if intervocalic {
                "d"
            } else {
                "t"
            }
        }
        Choseong::Bieup => {
            if intervocalic {
                "b"
            } else {
                "p"
            }
        }
        Choseong::Jieut => {
            if intervocalic {
                "dʑ"
            } else {
                "tɕ"
            }
        }
        Choseong::Kieuk => "kʰ",
        Choseong::Tieut => "tʰ",
        Choseong::Pieup => "pʰ",
        Choseong::Chieut => "tɕʰ",
        Choseong::SsangGiyeok => "k",
        Choseong::SsangDigeut => "t",
        Choseong::SsangBieup => "p",
        Choseong::SsangJieut => "tɕ",
        Choseong::Siot => {
            if pal_siot {
                "ɕ"
            } else {
                "s"
            }
        }
        Choseong::SsangSiot => {
            if pal_siot {
                "ɕ"
            } else {
                "s"
            }
        }
        Choseong::Hieut => "h",
        Choseong::Nieun => "n",
        Choseong::Mieum => "m",
        Choseong::Rieul => {
            if after_rieul_coda {
                "l"
            } else {
                "ɾ"
            }
        }
    };
    ipa.push_str(onset_str);

    // 2. Medial glide + main vowel (중성)
    let vdec = decompose_jungseong(jung, is_word_initial);
    match vdec.glide {
        KoreanGlideKind::None => {}
        KoreanGlideKind::Y => ipa.push('j'),
        KoreanGlideKind::W => ipa.push('w'),
        KoreanGlideKind::Eu => ipa.push('ɯ'),
    }
    ipa.push_str(vdec.nucleus.ipa());

    // 3. Coda (종성, neutralized to 7 codas)
    let coda_str = match jong.neutralize() {
        Jongseong::None => "",
        Jongseong::Giyeok => "k̚",
        Jongseong::Digeut => "t̚",
        Jongseong::Bieup => "p̚",
        Jongseong::Nieun => "n",
        Jongseong::Mieum => "m",
        Jongseong::Ieung => "ŋ",
        Jongseong::Rieul => "l",
        _ => "",
    };
    ipa.push_str(coda_str);

    ipa
}

/// Resolve all Korean notes in a singing score, supporting:
/// - Multi-syllable Hangul words split across `+` continuation notes
/// - Melisma sustain (`-`, `~`, `ー`, `_slur_`) holding the primary vowel
/// - Cross-note liaison and standard Korean phonology across legato syllable phrases
pub fn resolve_korean_note_lyrics(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> Vec<ResolvedKoreanNoteItem> {
    let n = notes.len();
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let inv_vt = 1.0 / vt_scale.clamp(0.7, 1.4);

    // Pass 1: Extract raw Hangul syllables aligned to note indices, handling `+` continuations
    #[derive(Clone)]
    enum RawNoteSlot {
        Rest,
        Melisma,
        Syl {
            raw_syl: RawHangulSyl,
            display: String,
            phrase_break_before: bool,
        },
    }

    let mut slots: Vec<RawNoteSlot> = Vec::with_capacity(n);
    let mut pending_queue: Vec<RawHangulSyl> = Vec::new();
    let mut phrase_break_pending = true;

    for (i, note) in notes.iter().enumerate() {
        let is_rest = parsed_midis.get(i).copied().flatten().is_none()
            || note.breath.unwrap_or(false)
            || matches!(
                note.lyric
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str(),
                "br" | "breath" | "r" | "rest"
            );
        if is_rest {
            pending_queue.clear();
            phrase_break_pending = true;
            slots.push(RawNoteSlot::Rest);
            continue;
        }

        let raw = note.lyric.as_deref().unwrap_or("").trim();
        if raw.is_empty() || is_melisma_lyric_token(raw) {
            slots.push(RawNoteSlot::Melisma);
            continue;
        }

        if is_syllable_cont_token(raw) {
            if !pending_queue.is_empty() {
                let s = pending_queue.remove(0);
                slots.push(RawNoteSlot::Syl {
                    raw_syl: s,
                    display: s.original.to_string(),
                    phrase_break_before: false,
                });
            } else {
                slots.push(RawNoteSlot::Melisma);
            }
            continue;
        }

        // Normalize Hangul / Jamo / numerals and collect syllables
        let norm = normalize_korean_text(raw);
        let hangul_syls: Vec<RawHangulSyl> = norm
            .chars()
            .filter_map(|ch| {
                decompose_hangul(ch).map(|(cho, jung, jong)| RawHangulSyl {
                    original: ch,
                    cho,
                    jung,
                    jong,
                })
            })
            .collect();

        if hangul_syls.is_empty() {
            // Fallback to default singable Korean vowel '아'
            let fallback = RawHangulSyl {
                original: '아',
                cho: Choseong::Ieung,
                jung: klatt_korean::Jungseong::A,
                jong: Jongseong::None,
            };
            slots.push(RawNoteSlot::Syl {
                raw_syl: fallback,
                display: raw.to_string(),
                phrase_break_before: phrase_break_pending,
            });
            phrase_break_pending = false;
            continue;
        }

        let first = hangul_syls[0];
        pending_queue = hangul_syls[1..].to_vec();
        slots.push(RawNoteSlot::Syl {
            raw_syl: first,
            display: first.original.to_string(),
            phrase_break_before: phrase_break_pending,
        });
        phrase_break_pending = false;
    }

    // Pass 2: Group consecutive syllable notes (ignoring intervening Melisma) into phrases
    // and apply standard Korean phonology + cross-note liaison across each phrase!
    let mut surface_syls: Vec<Option<RawHangulSyl>> = vec![None; n];
    let mut liaison_labels: Vec<Option<String>> = vec![None; n];
    let mut intervocalic_flags: Vec<bool> = vec![false; n];
    let mut after_rieul_flags: Vec<bool> = vec![false; n];
    let mut phrase_initial_flags: Vec<bool> = vec![false; n];

    let mut phrase_indices: Vec<usize> = Vec::new();
    let flush_phrase = |indices: &mut Vec<usize>,
                        slots: &[RawNoteSlot],
                        surface_syls: &mut [Option<RawHangulSyl>],
                        liaison_labels: &mut [Option<String>],
                        intervocalic_flags: &mut [bool],
                        after_rieul_flags: &mut [bool],
                        phrase_initial_flags: &mut [bool]| {
        if indices.is_empty() {
            return;
        }
        let mut raw_vec: Vec<RawHangulSyl> = indices
            .iter()
            .map(|&idx| match slots[idx] {
                RawNoteSlot::Syl { raw_syl, .. } => raw_syl,
                _ => unreachable!(),
            })
            .collect();
        let before_vec = raw_vec.clone();
        apply_korean_phonology(&mut raw_vec);

        for (pos, &note_idx) in indices.iter().enumerate() {
            let s = raw_vec[pos];
            surface_syls[note_idx] = Some(s);
            phrase_initial_flags[note_idx] = pos == 0;
            if pos > 0 {
                let prev = raw_vec[pos - 1];
                let prev_voiced_tail = prev.jong.is_none() || prev.jong.is_sonorant_coda();
                intervocalic_flags[note_idx] = prev_voiced_tail;
                after_rieul_flags[note_idx] = prev.jong == Jongseong::Rieul;

                // Record cross-note liaison label if previous coda moved into current onset
                if before_vec[pos].cho == Choseong::Ieung
                    && s.cho != Choseong::Ieung
                    && !before_vec[pos - 1].jong.is_none()
                {
                    liaison_labels[note_idx] = Some(format!(
                        "{}→{}",
                        before_vec[pos - 1].original,
                        compose_hangul(s.cho, s.jung, s.jong)
                    ));
                }
            }
        }
        indices.clear();
    };

    for i in 0..n {
        match &slots[i] {
            RawNoteSlot::Rest => {
                flush_phrase(
                    &mut phrase_indices,
                    &slots,
                    &mut surface_syls,
                    &mut liaison_labels,
                    &mut intervocalic_flags,
                    &mut after_rieul_flags,
                    &mut phrase_initial_flags,
                );
            }
            RawNoteSlot::Melisma => {}
            RawNoteSlot::Syl {
                phrase_break_before,
                ..
            } => {
                if *phrase_break_before {
                    flush_phrase(
                        &mut phrase_indices,
                        &slots,
                        &mut surface_syls,
                        &mut liaison_labels,
                        &mut intervocalic_flags,
                        &mut after_rieul_flags,
                        &mut phrase_initial_flags,
                    );
                }
                phrase_indices.push(i);
            }
        }
    }
    flush_phrase(
        &mut phrase_indices,
        &slots,
        &mut surface_syls,
        &mut liaison_labels,
        &mut intervocalic_flags,
        &mut after_rieul_flags,
        &mut phrase_initial_flags,
    );

    // Pass 3: Build ResolvedKoreanNoteItem with IPA singing specs calibrated to Korean vowel formants
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        match &slots[i] {
            RawNoteSlot::Rest => {
                out.push(ResolvedKoreanNoteItem {
                    kind: KoreanNoteKind::Rest,
                    display_text: String::new(),
                    phonetic_text: String::new(),
                    surface_hangul: String::new(),
                    liaison_label: None,
                    syllable: None,
                });
            }
            RawNoteSlot::Melisma => {
                out.push(ResolvedKoreanNoteItem {
                    kind: KoreanNoteKind::Melisma,
                    display_text: "-".to_string(),
                    phonetic_text: "-".to_string(),
                    surface_hangul: "-".to_string(),
                    liaison_label: None,
                    syllable: None,
                });
            }
            RawNoteSlot::Syl { display, .. } => {
                let s = surface_syls[i].unwrap();
                let surface_ch = compose_hangul(s.cho, s.jung, s.jong);
                let ipa = korean_syllable_to_singing_ipa(
                    s.cho,
                    s.jung,
                    s.jong,
                    intervocalic_flags[i],
                    after_rieul_flags[i],
                    phrase_initial_flags[i],
                );
                let mut ipa_spec = parse_single_ipa_singing_lyric(&ipa, voice, vt_scale);
                // Calibrate primary vowel formants directly from klatt-korean's acoustic table
                let vdec = decompose_jungseong(s.jung, phrase_initial_flags[i]);
                if let Some(raw_f) = korean_vowel_formant_by_gender(gender, vdec.nucleus.as_key()) {
                    let [pf1, pf2, pf3, pf4] = profile.formant_scale;
                    ipa_spec.primary_vowel_target.formants = [
                        raw_f[0] * inv_vt * pf1,
                        raw_f[1] * inv_vt * pf2,
                        raw_f[2] * inv_vt * pf3,
                        raw_f[3] * inv_vt * pf4,
                    ];
                }
                out.push(ResolvedKoreanNoteItem {
                    kind: KoreanNoteKind::Lyric,
                    display_text: display.clone(),
                    phonetic_text: ipa,
                    surface_hangul: surface_ch.to_string(),
                    liaison_label: liaison_labels[i].clone(),
                    syllable: Some(ipa_spec),
                });
            }
        }
    }

    out
}
