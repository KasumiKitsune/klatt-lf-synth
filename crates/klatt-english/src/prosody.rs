use crate::types::{EnglishPitchSample, EnglishSubglottalSample, ParsedEnglishToken};
use std::f64::consts::PI;

#[inline]
fn is_voiceless_coda(sym: &str) -> bool {
    matches!(sym, "P" | "T" | "K" | "CH" | "F" | "TH" | "S" | "SH")
}

#[inline]
fn is_initial_aux_word(w: &str) -> bool {
    matches!(
        w,
        "are"
            | "am"
            | "is"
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

#[inline]
fn is_weak_bridge_preposition(w: &str) -> bool {
    matches!(
        w,
        "across"
            | "over"
            | "under"
            | "into"
            | "onto"
            | "upon"
            | "around"
            | "between"
            | "through"
            | "without"
            | "within"
            | "along"
            | "among"
            | "behind"
            | "beyond"
    )
}

#[inline]
fn is_weak_function_word(w: &str) -> bool {
    matches!(
        w,
        "a" | "an"
            | "the"
            | "to"
            | "of"
            | "in"
            | "on"
            | "at"
            | "for"
            | "from"
            | "with"
            | "by"
            | "as"
            | "and"
            | "or"
            | "but"
            | "that"
            | "than"
    )
}

#[inline]
fn clean_word_lower(w: &str) -> String {
    w.to_ascii_lowercase()
        .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
        .to_string()
}

#[inline]
fn smooth_cosine_interp(y0: f64, y1: f64, frac: f64) -> f64 {
    let t = frac.clamp(0.0, 1.0);
    let w = 0.5 - 0.5 * (PI * t).cos();
    y0 + (y1 - y0) * w
}

#[inline]
fn eval_skewed_arch(u: f64, start_val: f64, peak_val: f64, end_val: f64, peak_u: f64) -> f64 {
    let cu = u.clamp(0.0, 1.0);
    if cu <= peak_u {
        smooth_cosine_interp(start_val, peak_val, cu / peak_u.max(1e-4))
    } else {
        smooth_cosine_interp(peak_val, end_val, (cu - peak_u) / (1.0 - peak_u).max(1e-4))
    }
}

pub fn annotate_english_prosody(tokens: &mut [ParsedEnglishToken]) {
    let mut phrases: Vec<(Vec<usize>, Option<f64>)> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();

    for (idx, tk) in tokens.iter().enumerate() {
        if tk.is_pause() {
            if !cur.is_empty() {
                phrases.push((
                    std::mem::take(&mut cur),
                    Some(tk.duration_sec.unwrap_or(0.25)),
                ));
            }
        } else {
            cur.push(idx);
        }
    }
    if !cur.is_empty() {
        phrases.push((cur, None));
    }

    let num_phrases = phrases.len();
    for (p_idx, (grp_indices, next_pause_sec)) in phrases.into_iter().enumerate() {
        let len = grp_indices.len();
        if len == 0 {
            continue;
        }
        let is_final_phrase = p_idx + 1 == num_phrases;
        let is_major_boundary =
            is_final_phrase || next_pause_sec.map(|p| p >= 0.30).unwrap_or(false);

        let clause_is_yes_no = grp_indices.iter().any(|&ti| tokens[ti].in_question_phrase);
        let clause_is_wh =
            !clause_is_yes_no && grp_indices.iter().any(|&ti| tokens[ti].is_wh_question);

        let mut phrase_word_count = 0usize;
        let mut word_idx_by_syl = vec![0usize; len];
        let mut clean_words: Vec<String> = Vec::with_capacity(len);
        for (i, &ti) in grp_indices.iter().enumerate() {
            if i == 0 || tokens[ti].word_initial {
                phrase_word_count += 1;
            }
            word_idx_by_syl[i] = phrase_word_count - 1;
            clean_words.push(clean_word_lower(&tokens[ti].word));
        }

        let mut nuclear_idx: Option<usize> = None;
        for i in (0..len).rev() {
            if tokens[grp_indices[i]].stress == 1 {
                nuclear_idx = Some(i);
                break;
            }
        }
        if nuclear_idx.is_none() {
            for i in (0..len).rev() {
                if tokens[grp_indices[i]].stress == 2 {
                    nuclear_idx = Some(i);
                    break;
                }
            }
        }
        let nuclear_idx = nuclear_idx.unwrap_or(len - 1);

        let mut accent_indices: Vec<usize> = Vec::new();
        for i in 0..=nuclear_idx {
            if tokens[grp_indices[i]].stress == 1 || i == nuclear_idx {
                accent_indices.push(i);
            }
        }
        let first_accent_idx = accent_indices.first().copied().unwrap_or(nuclear_idx);
        let has_post_nuclear_tail = nuclear_idx + 1 < len;
        let post_nuclear_count = (len - 1).saturating_sub(nuclear_idx);

        let mut accent_rank = 0usize;
        let mut cur_accent_cursor = 0usize;

        for i in 0..len {
            let ti = grp_indices[i];
            let stress_i = tokens[ti].stress;

            let assigned_rank = if (stress_i == 1 || i == nuclear_idx) && i <= nuclear_idx {
                let r = accent_rank;
                accent_rank += 1;
                if let Some(pos) = accent_indices.iter().position(|&x| x == i) {
                    cur_accent_cursor = pos;
                }
                r
            } else {
                accent_rank
            };

            let (valley_count, valley_idx) =
                if i > first_accent_idx && i < nuclear_idx && stress_i != 1 {
                    let prev_acc = accent_indices
                        .get(cur_accent_cursor)
                        .copied()
                        .unwrap_or(first_accent_idx);
                    let next_acc = accent_indices
                        .get((cur_accent_cursor + 1).min(accent_indices.len().saturating_sub(1)))
                        .copied()
                        .unwrap_or(nuclear_idx);
                    let vc = next_acc.saturating_sub(prev_acc + 1).max(1);
                    let vi = i.saturating_sub(prev_acc + 1);
                    (vc, vi)
                } else {
                    (0, 0)
                };

            let clean_w = &clean_words[i];
            let w_idx = word_idx_by_syl[i];
            let is_medial_word =
                phrase_word_count >= 4 && w_idx > 0 && w_idx + 1 < phrase_word_count;
            let has_content_stress_before = is_medial_word
                && (0..i).any(|prev| {
                    tokens[grp_indices[prev]].stress == 1
                        && !is_weak_bridge_preposition(&clean_words[prev])
                });
            let has_content_stress_after = is_medial_word && i < nuclear_idx;
            let is_nuclear = i == nuclear_idx;
            let is_phrase_final = i + 1 == len;

            let is_medial_weak_prep = is_medial_word
                && !is_nuclear
                && has_content_stress_before
                && has_content_stress_after
                && is_weak_bridge_preposition(clean_w);
            let is_medial_func_word = phrase_word_count >= 4
                && !is_nuclear
                && !is_phrase_final
                && stress_i == 0
                && (is_weak_function_word(clean_w) || is_weak_bridge_preposition(clean_w));

            let s = &mut tokens[ti];
            s.is_phrase_initial = i == 0;
            s.is_phrase_final = is_phrase_final;
            s.phrase_len = len;
            s.phrase_pos = if len > 1 {
                (i as f64) / ((len - 1) as f64)
            } else {
                0.0
            };
            s.is_nuclear = is_nuclear;
            s.is_post_nuclear = i > nuclear_idx;
            s.is_final_phrase = is_final_phrase;
            s.accent_rank = assigned_rank;

            s.has_prosody_meta = true;
            s.is_major_boundary = is_major_boundary;
            s.clause_is_yes_no = clause_is_yes_no;
            s.clause_is_wh = clause_is_wh;
            s.has_post_nuclear_tail = has_post_nuclear_tail;
            s.post_nuclear_count = post_nuclear_count;
            s.post_nuclear_idx = if i > nuclear_idx {
                i - nuclear_idx - 1
            } else {
                0
            };
            s.anacrusis_count = first_accent_idx;
            s.anacrusis_idx = if i < first_accent_idx { i } else { 0 };
            s.valley_count = valley_count;
            s.valley_idx = valley_idx;
            s.phrase_word_count = phrase_word_count;
            s.syl_idx_in_phrase = i;
            s.phrase_syl_count = len;
            s.is_medial_weak_prep = is_medial_weak_prep;
            s.is_medial_func_word = is_medial_func_word;
        }
    }
}

pub fn eval_english_pitch_contour(
    syl: &ParsedEnglishToken,
    u: f64,
    prev_end_st: Option<f64>,
) -> EnglishPitchSample {
    let cu = u.clamp(0.0, 1.0);
    let phrase_len = syl.phrase_len.max(1);
    let phrase_pos = syl.phrase_pos;
    let accent_rank = syl.accent_rank;
    let is_connected = phrase_len >= 3;
    let has_voiceless_coda = syl.coda.iter().any(|c| is_voiceless_coda(c));
    let is_reduced_vowel = matches!(syl.nucleus.as_str(), "AX" | "IX" | "AXR");
    let clean_word = clean_word_lower(&syl.word);

    let clause_is_yes_no = if syl.has_prosody_meta {
        syl.clause_is_yes_no
    } else {
        syl.in_question_phrase
    };
    let clause_is_wh = if syl.has_prosody_meta {
        syl.clause_is_wh
    } else {
        syl.is_wh_question
    };
    let is_major_boundary = if syl.has_prosody_meta {
        syl.is_major_boundary
    } else {
        true
    };
    let has_post_nuclear_tail = if syl.has_prosody_meta {
        syl.has_post_nuclear_tail
    } else {
        !syl.is_phrase_final
    };

    let decl = if clause_is_yes_no {
        0.0
    } else if is_major_boundary {
        (if is_connected { -0.36 } else { -0.18 }) * phrase_pos
    } else {
        (if is_connected { -0.16 } else { -0.08 }) * phrase_pos
    };

    let mut st: f64;
    let rd_mod: f64;
    let mut creak = 0.0;
    let tilt_db: f64;

    if clause_is_yes_no {
        if syl.is_nuclear {
            if syl.is_phrase_final || !has_post_nuclear_tail {
                let dip_u = if has_voiceless_coda { 0.14 } else { 0.18 };
                let end_span = if has_voiceless_coda { 0.74 } else { 0.84 };
                if cu <= dip_u {
                    st = smooth_cosine_interp(-0.45, -1.05, cu / dip_u);
                    tilt_db = smooth_cosine_interp(-1.45, -0.85, cu / dip_u);
                } else {
                    let rise_frac = ((cu - dip_u) / (end_span - dip_u)).min(1.0);
                    st = -1.05 + 5.25 * rise_frac.powf(0.90);
                    if cu > end_span {
                        st += 0.35 * ((cu - end_span) / (1.0 - end_span));
                    }
                    tilt_db = smooth_cosine_interp(-0.85, -2.35, rise_frac);
                }
                rd_mod = -0.02;
            } else {
                if cu <= 0.42 {
                    st = smooth_cosine_interp(-0.35, -1.10, cu / 0.42);
                    tilt_db = smooth_cosine_interp(-1.85, -1.20, cu / 0.42);
                } else {
                    st = smooth_cosine_interp(-1.10, 0.68, (cu - 0.42) / 0.58);
                    tilt_db = smooth_cosine_interp(-1.20, -2.15, (cu - 0.42) / 0.58);
                }
                rd_mod = 0.0;
            }
        } else if syl.is_post_nuclear {
            let p_count = syl.post_nuclear_count.max(1) as f64;
            let p_idx = syl.post_nuclear_idx as f64;
            let eff_cu = if syl.is_phrase_final && has_voiceless_coda {
                (cu / 0.78).min(1.0)
            } else {
                cu
            };
            let global_tail_u = (p_idx + eff_cu) / p_count;
            st = 0.58 + 4.10 * global_tail_u.powf(0.90);
            rd_mod = -0.02;
            tilt_db = smooth_cosine_interp(-0.80, -2.10, global_tail_u);
        } else if syl.stress == 1 {
            let head_base = (1.55 - 0.28 * (accent_rank as f64)).max(0.90);
            st = eval_skewed_arch(
                cu,
                head_base - 0.45,
                head_base + 0.45,
                head_base - 0.50,
                0.38,
            );
            rd_mod = -0.02;
            tilt_db = eval_skewed_arch(cu, -1.85, -2.28, -1.75, 0.38);
        } else if accent_rank == 0 {
            let a_count = syl.anacrusis_count.max(1) as f64;
            let a_idx = syl.anacrusis_idx as f64;
            let s0 = 0.32 - (0.62 * a_idx) / a_count;
            let s1 = 0.32 - (0.62 * (a_idx + 1.0)) / a_count;
            st = smooth_cosine_interp(s0, s1, cu);
            rd_mod = if syl.stress == 2 { 0.0 } else { 0.02 };
            tilt_db = if syl.stress == 2 {
                0.35
            } else if is_reduced_vowel {
                3.25
            } else {
                2.65
            };
        } else {
            st = -0.52 - 0.18 * (PI * cu).sin();
            rd_mod = 0.02;
            tilt_db = if is_reduced_vowel { 3.35 } else { 2.75 };
        }
    } else if syl.is_nuclear {
        let non_init_tame = if syl.is_span_non_initial && accent_rank == 0 {
            -0.35
        } else {
            0.0
        };
        let nuclear_base = if accent_rank == 0 {
            if clause_is_wh {
                2.45 + non_init_tame
            } else {
                2.10 + non_init_tame
            }
        } else if clause_is_wh {
            1.52
        } else {
            (2.08 - 0.16 * (accent_rank as f64)).max(1.58)
        };

        if syl.suppress_final_boundary {
            // Code-switched medial span end: smooth neutral H* arch without L-L% drop or fake comma H- rise
            st = eval_skewed_arch(cu, nuclear_base - 0.45, nuclear_base + 0.36, -0.18, 0.36);
            rd_mod = -0.02 + 0.02 * cu;
            tilt_db = eval_skewed_arch(cu, -1.85, -2.35, 0.35, 0.36);
            creak = 0.0;
        } else if !is_major_boundary {
            if syl.is_phrase_final || !has_post_nuclear_tail {
                let peak_u = if has_voiceless_coda { 0.18 } else { 0.24 };
                let dip_u = if has_voiceless_coda { 0.48 } else { 0.56 };
                let lift_end_u = if has_voiceless_coda { 0.78 } else { 0.92 };
                if cu <= peak_u {
                    st =
                        smooth_cosine_interp(nuclear_base - 0.42, nuclear_base + 0.38, cu / peak_u);
                    tilt_db = smooth_cosine_interp(-1.85, -2.35, cu / peak_u);
                } else if cu <= dip_u {
                    st = smooth_cosine_interp(
                        nuclear_base + 0.38,
                        -0.38,
                        (cu - peak_u) / (dip_u - peak_u),
                    );
                    tilt_db = smooth_cosine_interp(-2.35, 1.15, (cu - peak_u) / (dip_u - peak_u));
                } else {
                    let lift_frac = ((cu - dip_u) / (lift_end_u - dip_u)).min(1.0);
                    st = smooth_cosine_interp(-0.38, 0.98, lift_frac);
                    tilt_db = smooth_cosine_interp(1.15, -0.55, lift_frac);
                }
                rd_mod = -0.02 + 0.03 * cu;
            } else {
                st = eval_skewed_arch(cu, nuclear_base - 0.42, nuclear_base + 0.48, 0.20, 0.36);
                rd_mod = -0.02 + 0.03 * cu;
                tilt_db = eval_skewed_arch(cu, -1.85, -2.45, 0.45, 0.36);
            }
        } else if syl.is_phrase_final || !has_post_nuclear_tail {
            let peak_u = if has_voiceless_coda { 0.17 } else { 0.24 };
            let fall_end_u = if has_voiceless_coda { 0.72 } else { 0.84 };
            if cu <= peak_u {
                st = smooth_cosine_interp(nuclear_base - 0.45, nuclear_base + 0.45, cu / peak_u);
                tilt_db = smooth_cosine_interp(-1.90, -2.50, cu / peak_u);
            } else if cu <= fall_end_u {
                let f_frac = (cu - peak_u) / (fall_end_u - peak_u);
                st = smooth_cosine_interp(nuclear_base + 0.45, -2.65, f_frac);
                tilt_db = smooth_cosine_interp(-2.50, 3.65, f_frac);
            } else {
                let t_frac = (cu - fall_end_u) / (1.0 - fall_end_u);
                st = smooth_cosine_interp(-2.65, -3.05, t_frac);
                tilt_db = smooth_cosine_interp(3.65, 4.75, t_frac);
            }
            rd_mod = -0.02 + 0.05 * cu;
            // L-L% declarative phrase-final creak (engages smoothly on low falling tail)
            creak = if cu > 0.55 {
                let c_frac = ((cu - 0.55) / 0.45).clamp(0.0, 1.0);
                smooth_cosine_interp(0.0, 0.15, c_frac)
            } else {
                0.0
            };
        } else {
            st = eval_skewed_arch(cu, nuclear_base - 0.65, nuclear_base + 0.58, -0.35, 0.34);
            rd_mod = -0.03 + 0.04 * cu;
            tilt_db = eval_skewed_arch(cu, -1.92, -2.62, 0.75, 0.34);
        }
    } else if syl.is_post_nuclear {
        let p_count = syl.post_nuclear_count.max(1);
        let p_idx = syl.post_nuclear_idx;

        if syl.suppress_final_boundary {
            // Code-switched medial span post-nuclear syllables stay level/gently falling without L-L% plunge or creak
            let p_count_f = p_count as f64;
            let p_idx_f = p_idx as f64;
            let seg_start = -0.15 - (0.35 * p_idx_f) / p_count_f;
            let seg_end = -0.15 - (0.35 * (p_idx_f + 1.0)) / p_count_f;
            st = smooth_cosine_interp(seg_start, seg_end, cu);
            tilt_db = smooth_cosine_interp(1.65, 2.25, cu);
            rd_mod = 0.01 + 0.015 * cu;
            creak = 0.0;
        } else if !is_major_boundary {
            let lift_span = if has_voiceless_coda { 0.76 } else { 0.86 };
            if p_count == 1 {
                st = smooth_cosine_interp(-0.35, 0.92, (cu / lift_span).min(1.0));
                tilt_db = smooth_cosine_interp(2.55, 0.85, (cu / lift_span).min(1.0));
            } else if !syl.is_phrase_final {
                st = smooth_cosine_interp(-0.10, -0.58, cu);
                tilt_db = smooth_cosine_interp(2.65, 3.25, cu);
            } else {
                st = smooth_cosine_interp(-0.48, 0.92, (cu / lift_span).min(1.0));
                tilt_db = smooth_cosine_interp(3.15, 0.95, (cu / lift_span).min(1.0));
            }
            rd_mod = 0.01 + 0.02 * cu;
        } else {
            let p_count_f = p_count as f64;
            let p_idx_f = p_idx as f64;
            let tail_top = -0.78;
            let tail_bottom = -2.65;
            let seg_start = tail_top + ((tail_bottom - tail_top) * p_idx_f) / p_count_f;
            let seg_end = tail_top + ((tail_bottom - tail_top) * (p_idx_f + 1.0)) / p_count_f;
            let fall_span = if has_voiceless_coda { 0.74 } else { 0.84 };
            let eff_u = if syl.is_phrase_final {
                (cu / fall_span).min(1.0)
            } else {
                cu
            };
            st = smooth_cosine_interp(seg_start, seg_end, eff_u);
            if syl.is_phrase_final && cu > fall_span {
                st = seg_end - 0.25 * ((cu - fall_span) / (1.0 - fall_span));
            }
            let tilt_top = if is_reduced_vowel { 3.25 } else { 2.85 };
            let tilt_bottom = if is_reduced_vowel { 5.20 } else { 4.85 };
            let t_seg0 = tilt_top + ((tilt_bottom - tilt_top) * p_idx_f) / p_count_f;
            let t_seg1 = tilt_top + ((tilt_bottom - tilt_top) * (p_idx_f + 1.0)) / p_count_f;
            tilt_db = smooth_cosine_interp(t_seg0, t_seg1, cu);
            rd_mod = 0.02 + 0.03 * cu;
            // L-L% declarative phrase-final creak on post-nuclear tail
            creak = if syl.is_phrase_final && cu > 0.45 {
                let c_frac = ((cu - 0.45) / 0.55).clamp(0.0, 1.0);
                smooth_cosine_interp(0.0, 0.16, c_frac)
            } else {
                0.0
            };
        }
    } else if syl.is_alt_choice_rise && syl.stress == 1 {
        // Alternative-question first choice ("Coffee↑ or tea↓?"): clear H* H- rise
        st = smooth_cosine_interp(0.35, 3.15, cu.powf(0.85));
        rd_mod = -0.02;
        tilt_db = smooth_cosine_interp(-1.40, -2.35, cu);
    } else if syl.is_alt_choice_rise && syl.stress == 0 && accent_rank >= 1 {
        // Post-accent unstressed syllable of first choice ("Cof-fee↑ or tea?") continues rising
        st = smooth_cosine_interp(2.35, 3.65, cu);
        rd_mod = -0.01;
        tilt_db = smooth_cosine_interp(-1.20, -1.90, cu);
    } else if syl.stress == 1 && !syl.is_medial_weak_prep {
        let is_initial_wh_focus = clause_is_wh && accent_rank == 0;
        let non_init_tame = if syl.is_span_non_initial && accent_rank == 0 {
            -0.35
        } else {
            0.0
        };
        let head_base = if is_initial_wh_focus {
            2.72 + non_init_tame
        } else if accent_rank == 0 {
            2.06 + non_init_tame
        } else {
            1.36 + 0.68 * 0.74_f64.powi(accent_rank as i32)
        };
        st = eval_skewed_arch(
            cu,
            head_base - 0.58,
            head_base + 0.60,
            head_base - 0.48,
            0.38,
        );
        rd_mod = if is_initial_wh_focus { -0.04 } else { -0.02 };
        let peak_tilt = if is_initial_wh_focus {
            -2.68
        } else if accent_rank == 0 {
            -2.38
        } else {
            -2.08
        };
        tilt_db = eval_skewed_arch(cu, peak_tilt + 0.28, peak_tilt, peak_tilt + 0.34, 0.38);
    } else if syl.is_medial_weak_prep && syl.stress >= 1 {
        let bridge_base = (0.36 - 0.12 * (accent_rank as f64)).max(-0.18);
        st = eval_skewed_arch(
            cu,
            bridge_base - 0.16,
            bridge_base + 0.14,
            bridge_base - 0.22,
            0.36,
        );
        rd_mod = 0.015;
        tilt_db = smooth_cosine_interp(1.55, 2.15, cu);
    } else if syl.stress == 2 {
        if syl.is_phrase_initial && accent_rank == 0 && is_initial_aux_word(&clean_word) {
            st = eval_skewed_arch(cu, -0.28, 0.16, -0.10, 0.40);
            rd_mod = 0.0;
            tilt_db = 0.45;
        } else if clause_is_wh && accent_rank >= 1 && clean_word == "are" {
            st = smooth_cosine_interp(0.58, 0.02, cu);
            rd_mod = 0.0;
            tilt_db = smooth_cosine_interp(0.35, 1.15, cu);
        } else if accent_rank == 0 && clean_word == "are" {
            st = eval_skewed_arch(cu, -0.12, 0.36, 0.08, 0.40);
            rd_mod = 0.0;
            tilt_db = 0.35;
        } else {
            let sec_base = (0.95 - 0.14 * (accent_rank as f64)).max(0.55);
            st = eval_skewed_arch(cu, sec_base - 0.26, sec_base + 0.28, sec_base - 0.22, 0.38);
            rd_mod = 0.0;
            tilt_db = eval_skewed_arch(cu, 0.15, -0.55, 0.30, 0.38);
        }
    } else if accent_rank == 0 {
        let a_count = syl.anacrusis_count.max(1) as f64;
        let a_idx = syl.anacrusis_idx as f64;
        let start_anac = -1.02 + (0.70 * a_idx) / a_count;
        let end_anac = -1.02 + (0.70 * (a_idx + 1.0)) / a_count;
        st = smooth_cosine_interp(start_anac, end_anac, cu);
        rd_mod = 0.02;
        tilt_db = (if is_reduced_vowel { 3.45 } else { 2.80 }) + 0.35 * (1.0 - cu);
    } else {
        let v_count = syl.valley_count.max(1);
        let v_idx = syl.valley_idx;
        let global_u = ((v_idx as f64) + cu) / (v_count as f64);
        let valley_floor = if clause_is_wh {
            (-0.18 - 0.10 * (accent_rank as f64)).max(-0.55)
        } else {
            (-0.12 - 0.08 * (accent_rank as f64)).max(-0.58)
        };
        let sag_depth = if v_count >= 2 { 0.44 } else { 0.36 };
        st = valley_floor - sag_depth * (PI * global_u).sin();
        rd_mod = 0.02;
        tilt_db = (if is_reduced_vowel { 3.50 } else { 2.85 }) + 0.45 * (PI * global_u).sin();
    }

    let mut out_st = st + decl + syl.span_declination_offset_st;
    let carry_span = if is_connected { 0.20 } else { 0.16 };
    let carry_w = if is_connected { 0.22 } else { 0.18 };
    if let Some(prev_st) = prev_end_st {
        if cu < carry_span {
            let w_carry = carry_w * (1.0 - cu / carry_span).powf(1.85);
            out_st = out_st * (1.0 - w_carry) + prev_st * w_carry;
        }
    }

    let subg = eval_english_subglottal_arch(syl, cu);
    let out_tilt_db = (tilt_db + subg.tilt_delta_db).clamp(-2.8, 5.5);
    let out_rd_mod = (rd_mod + subg.rd_delta * 0.35).clamp(-0.05, 0.05);

    EnglishPitchSample {
        st: out_st,
        rd_mod: out_rd_mod,
        creak,
        tilt_db: out_tilt_db,
    }
}

pub fn eval_english_subglottal_arch(syl: &ParsedEnglishToken, u: f64) -> EnglishSubglottalSample {
    if !syl.has_prosody_meta || syl.phrase_word_count < 4 {
        return EnglishSubglottalSample {
            gain_mul: 1.0,
            dur_mul: 1.0,
            tilt_delta_db: 0.0,
            rd_delta: 0.0,
        };
    }

    let cu = u.clamp(0.0, 1.0);
    let u_phr = (((syl.syl_idx_in_phrase as f64) + cu) / (syl.phrase_syl_count.max(1) as f64))
        .clamp(0.0, 1.0);
    let end_target = if syl.clause_is_yes_no {
        0.99
    } else if syl.suppress_final_boundary {
        0.96
    } else if syl.is_major_boundary {
        0.84
    } else {
        0.90
    };
    let breath_arch = eval_skewed_arch(u_phr, 0.95, 1.06, end_target, 0.34);

    let mut role_gain = 1.0;
    let mut dur_mul = 1.0;
    let mut role_tilt_bias = 0.0;

    if syl.is_medial_weak_prep {
        role_gain = if syl.stress >= 1 { 0.79 } else { 0.90 };
        dur_mul = if syl.stress >= 1 { 0.76 } else { 0.88 };
        role_tilt_bias = if syl.stress >= 1 { 0.95 } else { 0.45 };
    } else if syl.is_medial_func_word {
        role_gain = 0.955;
        dur_mul = 0.91;
        role_tilt_bias = 0.38;
    } else if syl.stress == 1 || syl.is_nuclear {
        let focal_boost = if syl.is_nuclear && u_phr < 0.72 {
            1.045
        } else {
            1.032
        };
        role_gain = focal_boost;
        dur_mul = if syl.is_nuclear { 1.03 } else { 1.02 };
        role_tilt_bias = -0.32;
    }

    let gain_mul = (breath_arch * role_gain).clamp(0.74, 1.10);
    let effort_db = 20.0 * gain_mul.max(0.65).log10();
    let tail_exhale = if !syl.clause_is_yes_no
        && !syl.suppress_final_boundary
        && syl.is_major_boundary
        && u_phr > 0.70
    {
        smooth_cosine_interp(0.0, 1.0, (u_phr - 0.70) / 0.30)
    } else {
        0.0
    };

    let tilt_delta_db =
        (-0.48 * effort_db + 0.92 * tail_exhale + role_tilt_bias).clamp(-0.65, 1.75);
    let rd_delta = (-0.016 * effort_db
        + 0.045 * tail_exhale
        + if syl.is_medial_weak_prep { 0.02 } else { 0.0 })
    .clamp(-0.03, 0.06);

    EnglishSubglottalSample {
        gain_mul,
        dur_mul,
        tilt_delta_db,
        rd_delta,
    }
}
