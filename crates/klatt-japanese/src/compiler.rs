//! Japanese utterance trajectory & millisecond ground-truth compiler.

use std::collections::HashMap;

use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, SpanProsodyContext, StopClosureInterval, SynthesisKnot,
    SynthesisPlan, TargetGuide, TargetGuideSegment, VoiceGender,
};

use crate::acoustic_tables::{
    japanese_consonant_spec_female, japanese_vowel_formant_by_gender, select_consonant_spec_key,
    select_vowel_key,
};
use crate::parser::{
    annotate_phrase_prosody_and_devoicing, is_voiceless_obstruent, resolve_moraic_nasal_for_token,
    try_parse_japanese_sequence,
};
use crate::types::{
    CompileJapaneseMeta, CompileJapaneseResult, FormantQuad, JapaneseCompileOverrides,
    JapaneseConsonantType, JapanesePitchLabel, JapaneseSyllableToken, JapaneseUnitType,
    ParsedJapaneseToken,
};

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if !v.is_finite() {
        return lo;
    }
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
fn clamp_opt(v: Option<f64>, lo: f64, hi: f64, default_val: f64) -> f64 {
    match v {
        Some(n) if n.is_finite() => clamp(n, lo, hi),
        _ => default_val,
    }
}

#[inline]
fn blend_formants(fa: FormantQuad, fb: FormantQuad, wb: f64) -> FormantQuad {
    let w = clamp(wb, 0.0, 1.0);
    let wa = 1.0 - w;
    [
        fa[0] * wa + fb[0] * w,
        fa[1] * wa + fb[1] * w,
        fa[2] * wa + fb[2] * w,
        fa[3] * wa + fb[3] * w,
    ]
}

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
fn cos_smooth(u: f64) -> f64 {
    0.5 - 0.5 * (std::f64::consts::PI * clamp(u, 0.0, 1.0)).cos()
}

fn slice_except_last_char(s: &str) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    if !chars.is_empty() {
        chars.pop();
    }
    chars.into_iter().collect()
}

fn first_char_or(s: &str, fallback: &str) -> String {
    s.chars()
        .next()
        .map(|c| c.to_string())
        .unwrap_or_else(|| fallback.to_string())
}

#[derive(Debug, Clone, Copy)]
struct FujisakiAccentCmd {
    m_on: f64,
    m_off: f64,
    amp_st: f64,
    post_drop_st: f64,
}

#[derive(Debug, Clone, Copy)]
struct JaApProsodyMeta {
    #[allow(dead_code)]
    ap_idx: usize,
    #[allow(dead_code)]
    ap_count: usize,
    ap_start_mora: usize,
    ap_moras: usize,
    has_star: bool,
    star_mora_in_ap: isize,
    #[allow(dead_code)]
    first_high_mora_in_ap: isize,
    ds_level: f64,
}

#[derive(Debug, Clone)]
struct FujisakiPhraseModel {
    total_moras: usize,
    is_sentence: bool,
    is_clause_final_phrase: bool,
    base_floor_st: f64,
    phrase_amp_st: f64,
    alpha_mora: f64,
    beta_mora: f64,
    commands: Vec<FujisakiAccentCmd>,
    syl_start_mora: HashMap<usize, usize>,
    ap_meta: HashMap<usize, JaApProsodyMeta>,
}

#[inline]
fn fujisaki_ga(dm: f64, beta: f64) -> f64 {
    if dm <= 0.0 {
        return 0.0;
    }
    let x = beta * dm;
    if x > 18.0 {
        return 1.0;
    }
    1.0 - (1.0 + x) * (-x).exp()
}

#[inline]
fn fujisaki_gp_norm(dm: f64, alpha: f64) -> f64 {
    if dm <= 0.0 {
        return 0.0;
    }
    let x = alpha * dm;
    if x > 20.0 {
        return 0.0;
    }
    x * (1.0 - x).exp()
}

fn build_fujisaki_phrase_models(
    tokens: &[ParsedJapaneseToken],
    prosody_ctx: SpanProsodyContext,
) -> (Vec<FujisakiPhraseModel>, HashMap<usize, usize>) {
    let mut models: Vec<FujisakiPhraseModel> = Vec::new();
    let mut tok_to_model: HashMap<usize, usize> = HashMap::new();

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
        phrases.push((cur, prosody_ctx.is_clause_final));
    }

    let num_phrases = phrases.len();
    for (p_idx, (phr, ends_major)) in phrases.into_iter().enumerate() {
        let is_last_phrase = p_idx + 1 == num_phrases;
        let is_clause_final_phrase = if is_last_phrase {
            prosody_ctx.is_clause_final
        } else {
            ends_major
        };
        let mut aps: Vec<Vec<usize>> = Vec::new();
        let mut cur_ap: Vec<usize> = Vec::new();
        for &tok_idx in &phr {
            let sy = tokens[tok_idx].as_syllable().unwrap();
            if sy.is_ap_initial && !cur_ap.is_empty() {
                aps.push(std::mem::take(&mut cur_ap));
            }
            cur_ap.push(tok_idx);
        }
        if !cur_ap.is_empty() {
            aps.push(cur_ap);
        }

        let mut syl_start_mora = HashMap::with_capacity(phr.len());
        let mut m_cursor = 0usize;
        for &tok_idx in &phr {
            let sy = tokens[tok_idx].as_syllable().unwrap();
            syl_start_mora.insert(tok_idx, m_cursor);
            m_cursor += sy.mora_count;
        }
        let total_moras = m_cursor.max(1);
        let is_multi_ap = aps.len() >= 2;
        let is_sentence = is_multi_ap || total_moras >= 6;

        let beta_mora = if is_sentence { 3.55 } else { 4.05 };
        let alpha_mora = if total_moras >= 8 { 0.22 } else { 0.34 };
        let decl_off = if prosody_ctx.declination_offset_st.is_finite() {
            clamp(prosody_ctx.declination_offset_st, -4.0, 4.0)
        } else {
            0.0
        };
        let base_floor_st = (if is_sentence { -3.45 } else { -3.15 }) + decl_off;
        // Partial phrase-command reset after a minor comma pause (`!ends_major` on prior phrase)
        let prior_was_minor = p_idx > 0
            && models
                .last()
                .map(|m| !m.is_clause_final_phrase)
                .unwrap_or(false);
        let phrase_amp_scale = if prior_was_minor { 0.78 } else { 1.0 };
        let phrase_amp_st = (if is_sentence {
            1.85
        } else if total_moras >= 4 {
            1.25
        } else {
            0.65
        }) * phrase_amp_scale;

        let mut commands = Vec::new();
        let mut ap_meta = HashMap::with_capacity(phr.len());
        let mut ap_mora_start = 0usize;

        for (ap_idx, ap) in aps.iter().enumerate() {
            let ap_moras: usize = ap
                .iter()
                .map(|&idx| tokens[idx].as_syllable().unwrap().mora_count)
                .sum();
            let first_sy = tokens[ap[0]].as_syllable().unwrap();
            let ds_level = first_sy.downstep_level;
            let catathesis = 0.74_f64.powf(ds_level);

            let mut flat_pitches: Vec<JapanesePitchLabel> = Vec::new();
            for &idx in ap {
                let sy = tokens[idx].as_syllable().unwrap();
                flat_pitches.extend_from_slice(&sy.mora_pitches);
            }

            let star_pos = flat_pitches
                .iter()
                .position(|&p| p == JapanesePitchLabel::HStar);
            let has_star = star_pos.is_some();
            let star_idx: isize = star_pos.map(|p| p as isize).unwrap_or(-1);
            let first_high_idx: isize = flat_pitches
                .iter()
                .position(|&p| p.is_high())
                .map(|p| p as isize)
                .unwrap_or(-1);

            let meta_item = JaApProsodyMeta {
                ap_idx,
                ap_count: aps.len(),
                ap_start_mora: ap_mora_start,
                ap_moras,
                has_star,
                star_mora_in_ap: star_idx,
                first_high_mora_in_ap: first_high_idx,
                ds_level,
            };
            for &idx in ap {
                ap_meta.insert(idx, meta_item);
            }

            if first_high_idx >= 0 {
                let fh = first_high_idx as f64;
                let m_on = if first_high_idx == 0 {
                    (ap_mora_start as f64) - 0.65
                } else {
                    (ap_mora_start as f64) + fh - 0.20
                };

                let (m_off, amp_st, post_drop_st) = if has_star {
                    let s_idx = star_idx as usize;
                    let is_final_odaka =
                        ap_idx + 1 == aps.len() && s_idx + 1 == ap_moras && ap_moras >= 2;
                    let off = if is_final_odaka {
                        (ap_mora_start + s_idx) as f64 + 0.54
                    } else if s_idx == 0 {
                        (ap_mora_start as f64) + 0.34
                    } else {
                        (ap_mora_start + s_idx) as f64 + 0.42
                    };
                    let amp = (if is_sentence { 6.15 } else { 6.95 }) * catathesis;
                    let p_drop = if is_final_odaka {
                        0.0
                    } else {
                        (if is_sentence { 1.15 } else { 1.35 }) * catathesis
                    };
                    (off, amp, p_drop)
                } else {
                    let is_last_ap = ap_idx + 1 == aps.len();
                    let off = if is_last_ap {
                        (ap_mora_start + ap_moras) as f64 + 0.60
                    } else {
                        (ap_mora_start + ap_moras) as f64 - 0.18
                    };
                    let amp = (if is_sentence { 4.25 } else { 4.95 }) * catathesis;
                    (off, amp, 0.0)
                };

                commands.push(FujisakiAccentCmd {
                    m_on,
                    m_off,
                    amp_st,
                    post_drop_st,
                });
            }

            ap_mora_start += ap_moras;
        }

        let model_idx = models.len();
        models.push(FujisakiPhraseModel {
            total_moras,
            is_sentence,
            is_clause_final_phrase,
            base_floor_st,
            phrase_amp_st,
            alpha_mora,
            beta_mora,
            commands,
            syl_start_mora,
            ap_meta,
        });
        for &tok_idx in &phr {
            tok_to_model.insert(tok_idx, model_idx);
        }
    }

    (models, tok_to_model)
}

#[derive(Debug, Clone, Copy)]
struct SubglottalEval {
    gain_mul: f64,
    tilt_add_db: f64,
    rd_add: f64,
    is_post_nuclear_tail: bool,
}

fn eval_japanese_subglottal_envelope(
    tok_idx: usize,
    sy: &JapaneseSyllableToken,
    u: f64,
    phrase_model: Option<&FujisakiPhraseModel>,
) -> SubglottalEval {
    let Some(pm) = phrase_model else {
        return SubglottalEval {
            gain_mul: 1.0,
            tilt_add_db: 0.0,
            rd_add: 0.0,
            is_post_nuclear_tail: false,
        };
    };
    if pm.total_moras < 3 {
        return SubglottalEval {
            gain_mul: 1.0,
            tilt_add_db: 0.0,
            rd_add: 0.0,
            is_post_nuclear_tail: false,
        };
    }
    let cu = clamp(u, 0.0, 1.0);
    let vowel_moras = if sy.long { 2.0 } else { 1.0 };
    let gem_offset = if sy.geminate { 1.0 } else { 0.0 };
    let local_mora = gem_offset + cu * vowel_moras;
    let m_start = pm.syl_start_mora.get(&tok_idx).copied().unwrap_or(0) as f64;
    let m = m_start + local_mora;
    let u_phr = clamp(m / (pm.total_moras.max(1) as f64), 0.0, 1.0);

    let mut phrase_arch = 1.0;
    if !sy.is_question_final {
        let peak_u = 0.34;
        let start_val = if pm.total_moras >= 5 { 0.965 } else { 0.985 };
        let peak_val = if pm.total_moras >= 5 { 1.045 } else { 1.025 };
        let end_val = if !pm.is_clause_final_phrase || sy.is_continuation_final {
            0.96
        } else if pm.is_sentence {
            0.90
        } else {
            0.945
        };
        phrase_arch = if u_phr <= peak_u {
            start_val + (peak_val - start_val) * cos_smooth(u_phr / peak_u)
        } else {
            peak_val + (end_val - peak_val) * cos_smooth((u_phr - peak_u) / (1.0 - peak_u))
        };
    }

    let vowel_pitches: &[JapanesePitchLabel] = if sy.geminate && sy.mora_pitches.len() > 1 {
        &sy.mora_pitches[1..]
    } else {
        &sy.mora_pitches[..]
    };
    let last_pitch = vowel_pitches
        .last()
        .copied()
        .unwrap_or(JapanesePitchLabel::L);
    let cur_vowel_mora_idx = if vowel_pitches.len() > 1 && cu >= 0.5 {
        1
    } else {
        0
    };
    let cur_pitch = vowel_pitches
        .get(cur_vowel_mora_idx)
        .copied()
        .unwrap_or(last_pitch);

    let mut ap_db = 0.0;
    let mut tilt_add_db = 0.0;
    let mut rd_add = 0.0;
    let mut is_post_nuclear_tail = false;

    if let Some(meta) = pm.ap_meta.get(&tok_idx) {
        let m_in_ap = m - (meta.ap_start_mora as f64);
        if meta.has_star && meta.star_mora_in_ap >= 0 {
            let star_m = meta.star_mora_in_ap as f64;
            if cur_pitch == JapanesePitchLabel::HStar || m_in_ap <= star_m + 0.48 {
                ap_db = match cur_pitch {
                    JapanesePitchLabel::HStar => 0.38,
                    JapanesePitchLabel::H => 0.24,
                    JapanesePitchLabel::L => -0.10,
                };
                tilt_add_db = match cur_pitch {
                    JapanesePitchLabel::HStar => -0.22,
                    JapanesePitchLabel::H => -0.14,
                    JapanesePitchLabel::L => 0.0,
                };
                rd_add = -0.008;
            } else if cur_pitch == JapanesePitchLabel::L {
                is_post_nuclear_tail = true;
                let post_frac = clamp((m_in_ap - star_m - 0.32) / 1.15, 0.35, 1.0);
                ap_db = -(1.25 + 0.38 * post_frac);
                tilt_add_db = 1.15 * (0.65 + 0.35 * post_frac);
                rd_add = 0.014 * post_frac;
            }
        } else {
            let ds_soft_db = if meta.ds_level >= 1.0 {
                -0.45 * meta.ds_level.min(2.0)
            } else {
                0.0
            };
            if cur_pitch == JapanesePitchLabel::L && m_in_ap < 0.95 {
                ap_db = -0.22 + ds_soft_db;
                tilt_add_db = 0.20;
            } else {
                let plateau_relax =
                    clamp((m_in_ap - 1.2) / (meta.ap_moras as f64).max(1.5), 0.0, 1.0);
                ap_db = 0.22 - 0.34 * plateau_relax + ds_soft_db;
                tilt_add_db = -0.12 + 0.28 * plateau_relax;
            }
        }
    }

    if !sy.is_question_final && pm.is_sentence && u_phr > 0.72 {
        let tail_u = cos_smooth((u_phr - 0.72) / 0.28);
        tilt_add_db += 0.55 * tail_u;
        rd_add += 0.010 * tail_u;
    }

    let gain_mul = clamp(phrase_arch * db_to_gain(ap_db), 0.78, 1.07);
    SubglottalEval {
        gain_mul,
        tilt_add_db,
        rd_add,
        is_post_nuclear_tail,
    }
}

#[derive(Debug, Clone, Copy)]
struct PitchEval {
    st: f64,
    rd_mod: f64,
    creak: f64,
    tilt_db: f64,
}

fn eval_japanese_pitch_st(
    tok_idx: usize,
    sy: &JapaneseSyllableToken,
    u: f64,
    prev_end_st: Option<f64>,
    phrase_model: Option<&FujisakiPhraseModel>,
) -> PitchEval {
    let cu = clamp(u, 0.0, 1.0);
    let vowel_moras = if sy.long { 2.0 } else { 1.0 };
    let gem_offset = if sy.geminate { 1.0 } else { 0.0 };
    let local_mora = gem_offset + cu * vowel_moras;

    let Some(pm) = phrase_model else {
        return PitchEval {
            st: 0.0,
            rd_mod: 0.0,
            creak: 0.0,
            tilt_db: 0.0,
        };
    };

    let m_start = pm.syl_start_mora.get(&tok_idx).copied().unwrap_or(0) as f64;
    let m = m_start + local_mora;

    let gp = pm.phrase_amp_st * fujisaki_gp_norm(m + 0.75, pm.alpha_mora);
    let global_decl = if pm.total_moras > 3 {
        -1.65 * clamp(m / (pm.total_moras as f64), 0.0, 1.0)
    } else {
        -0.35 * clamp(m / 3.0, 0.0, 1.0)
    };

    let mut ga_sum = 0.0;
    for cmd in &pm.commands {
        let on_resp = fujisaki_ga(m - cmd.m_on, pm.beta_mora);
        let off_resp = fujisaki_ga(m - cmd.m_off, pm.beta_mora);
        ga_sum += cmd.amp_st * (on_resp - off_resp).max(0.0);
        if cmd.post_drop_st > 0.0 && m > cmd.m_off {
            ga_sum -= cmd.post_drop_st * fujisaki_ga(m - cmd.m_off, pm.beta_mora * 0.65);
        }
    }

    let mut st = pm.base_floor_st + gp + global_decl + ga_sum;

    let vowel_pitches: &[JapanesePitchLabel] = if sy.geminate && sy.mora_pitches.len() > 1 {
        &sy.mora_pitches[1..]
    } else {
        &sy.mora_pitches[..]
    };
    let last_pitch = vowel_pitches
        .last()
        .copied()
        .unwrap_or(JapanesePitchLabel::L);
    let cur_vowel_mora_idx = if vowel_pitches.len() > 1 && cu >= 0.5 {
        1usize
    } else {
        0usize
    };
    let cur_pitch = vowel_pitches
        .get(cur_vowel_mora_idx)
        .copied()
        .unwrap_or(last_pitch);

    let mut rd_mod = match last_pitch {
        JapanesePitchLabel::HStar => -0.022,
        JapanesePitchLabel::H => -0.012,
        JapanesePitchLabel::L => 0.014,
    };
    let creak = 0.0;

    if sy.is_question_final {
        let q_lift = if sy.is_wh_question {
            if pm.is_sentence {
                1.9
            } else {
                2.3
            }
        } else if pm.is_sentence {
            4.4
        } else {
            5.0
        };
        st += q_lift * ((cu - 0.28).max(0.0) / 0.72).powf(1.30);
        rd_mod -= 0.012 * cu;
    } else if sy.is_phrase_final && sy.is_continuation_final {
        // Non-final clause boundary (`、` / mid-sentence code-switch): gentle continuation sustain/lift
        // instead of full declarative terminal plunge.
        st += 0.42 * cu.powf(1.15);
        rd_mod += 0.004 * cu;
    } else if sy.is_phrase_final && !pm.is_clause_final_phrase {
        // Medial code-switch span (`SpanProsodyContext.is_clause_final == false`): keep contour open.
        st -= 0.12 * cu.powf(1.2);
    } else if sy.is_phrase_final && sy.kana == "ね" && pm.total_moras >= 4 {
        st += 1.35 * (std::f64::consts::PI * cu.powf(0.80)).sin();
    } else if sy.is_phrase_final && sy.kana == "よ" && pm.total_moras >= 3 {
        st += 1.10 * ((cu - 0.18).max(0.0) / 0.82).powf(1.15);
        rd_mod -= 0.006 * cu;
    } else if sy.is_phrase_final && sy.kana == "な" && pm.total_moras >= 4 {
        // Reflective sentence-final `かな`/`な`: mild rise-fall arch
        st += 0.85 * (std::f64::consts::PI * cu.powf(0.90)).sin();
    } else if sy.is_phrase_final && last_pitch == JapanesePitchLabel::L {
        st -= (if pm.is_sentence { 1.15 } else { 0.65 }) * cu.powf(1.25);
        rd_mod += 0.018 * cu;
    } else if sy.is_phrase_final && last_pitch == JapanesePitchLabel::H && pm.is_sentence {
        st -= 0.45 * cu.powf(1.35);
        rd_mod += 0.012 * cu;
    }

    rd_mod = clamp(rd_mod, -0.04, 0.04);

    if let Some(prev_st) = prev_end_st {
        if cu < 0.22 {
            let w_carry = 0.22 * (1.0 - cu / 0.22).powf(1.85);
            st = st * (1.0 - w_carry) + prev_st * w_carry;
        }
    }

    let subg_env = eval_japanese_subglottal_envelope(tok_idx, sy, cu, phrase_model);
    rd_mod = clamp(rd_mod + subg_env.rd_add, -0.04, 0.04);

    let ds = sy.downstep_level;
    let cur_mora_offset_in_syl = if sy.geminate {
        (cur_vowel_mora_idx + 1) as i32
    } else {
        cur_vowel_mora_idx as i32
    };
    let is_post_nuclear_low_in_word = subg_env.is_post_nuclear_tail
        || (sy.word_accent > 0
            && cur_pitch == JapanesePitchLabel::L
            && (!sy.is_ap_initial
                || (sy.accented_mora_offset >= 0
                    && cur_mora_offset_in_syl > sy.accented_mora_offset)));

    let mut tilt_db = match cur_pitch {
        JapanesePitchLabel::HStar => {
            let arch = 0.82 + 0.18 * (std::f64::consts::PI * cu).sin();
            let base_peak = if ds >= 1.0 { -1.68 } else { -2.02 };
            base_peak * arch + subg_env.tilt_add_db
        }
        JapanesePitchLabel::H => {
            if ds >= 1.0 {
                2.65 + 0.55 * (ds - 1.0).min(2.0) + subg_env.tilt_add_db * 0.4
            } else {
                -0.68 + subg_env.tilt_add_db
            }
        }
        JapanesePitchLabel::L => {
            if ds >= 1.0 || is_post_nuclear_low_in_word {
                2.15 + 0.60 * ds.min(2.0)
                    + (if is_post_nuclear_low_in_word {
                        0.45
                    } else {
                        0.0
                    })
                    + subg_env.tilt_add_db * 0.65
            } else {
                0.75 * (1.0 - 0.50 * cu) + subg_env.tilt_add_db
            }
        }
    };

    if sy.is_question_final {
        tilt_db = tilt_db * (1.0 - 0.65 * cu) - 1.35 * cu.powf(1.2);
    } else if sy.is_phrase_final && (!pm.is_clause_final_phrase || sy.is_continuation_final) {
        // Keep glottal tilt open at continuation / medial code-switch boundaries.
        let end_tilt_target = if last_pitch == JapanesePitchLabel::L {
            2.25
        } else {
            1.65
        };
        let end_blend = cu.powf(1.15);
        tilt_db = tilt_db + (tilt_db.max(end_tilt_target) - tilt_db) * end_blend;
    } else if sy.is_phrase_final {
        let end_tilt_target = if last_pitch == JapanesePitchLabel::L {
            if pm.is_sentence {
                4.65
            } else {
                3.75
            }
        } else if pm.is_sentence {
            3.35
        } else {
            2.75
        };
        let end_blend = cu.powf(1.15);
        tilt_db = tilt_db + (tilt_db.max(end_tilt_target) - tilt_db) * end_blend;
    }

    tilt_db = clamp(tilt_db, -2.2, 5.0);

    PitchEval {
        st,
        rd_mod,
        creak,
        tilt_db,
    }
}

#[derive(Default)]
struct KnotProps {
    formants: FormantQuad,
    f0: Option<f64>,
    av: Option<f64>,
    rd: Option<f64>,
    ah: Option<f64>,
    tilt_db: Option<f64>,
    w_nas: Option<f64>,
    allow_nasal_bias: bool,
    nas_zero_hz: Option<f64>,
    nas_zero_direct: Option<bool>,
    w_lat: Option<f64>,
    voiced_stop: Option<f64>,
    creak: Option<f64>,
    bw1: Option<f64>,
    bw2: Option<f64>,
    bw3: Option<f64>,
    bw4: Option<f64>,
}

struct KnotBuilder {
    knots: Vec<SynthesisKnot>,
    f0_ref: f64,
    base_rd: f64,
    rd_bias: f64,
    nasal_bias: f64,
    default_nas_zero: f64,
    bw_base: [f64; 4],
    last_tilt_db: f64,
    male_tilt_offset: f64,
}

impl KnotBuilder {
    fn push(&mut self, t: f64, props: KnotProps) {
        let min_t = self.knots.last().map(|k| k.t + 1e-4).unwrap_or(0.0);
        let safe_t = t.max(min_t);
        let av_val = clamp(props.av.unwrap_or(0.0), 0.0, 1.15);
        let raw_rd = props.rd.unwrap_or(self.base_rd);
        let bounded_rd = if av_val > 0.05 {
            clamp(raw_rd, self.base_rd - 0.072, self.base_rd + 0.075)
        } else {
            raw_rd
        };
        let tilt_val = clamp(
            props.tilt_db.unwrap_or(self.last_tilt_db) + self.male_tilt_offset,
            -2.5,
            5.5,
        );
        self.last_tilt_db = props.tilt_db.unwrap_or(self.last_tilt_db);
        let f = props.formants;
        self.knots.push(SynthesisKnot {
            t: safe_t,
            f0: Some(props.f0.unwrap_or(self.f0_ref)),
            av: Some(av_val),
            rd: Some(clamp(bounded_rd + self.rd_bias, 0.55, 2.45)),
            ah: Some(clamp(props.ah.unwrap_or(0.0), 0.0, 1.1)),
            tilt_db: Some(tilt_val),
            w_nas: Some(clamp(
                props.w_nas.unwrap_or(0.0)
                    + if props.allow_nasal_bias {
                        self.nasal_bias
                    } else {
                        0.0
                    },
                0.0,
                1.0,
            )),
            nas_zero_hz: Some(props.nas_zero_hz.unwrap_or(self.default_nas_zero)),
            nas_zero_direct: props.nas_zero_direct,
            w_lat: Some(clamp(props.w_lat.unwrap_or(0.0), 0.0, 1.0)),
            voiced_stop: Some(clamp(props.voiced_stop.unwrap_or(0.0), 0.0, 1.0)),
            creak: Some(clamp(props.creak.unwrap_or(0.0), 0.0, 1.0)),
            f1: Some(f[0]),
            f2: Some(f[1]),
            f3: Some(f[2]),
            f4: Some(f[3]),
            bw1: Some(props.bw1.unwrap_or(self.bw_base[0])),
            bw2: Some(props.bw2.unwrap_or(self.bw_base[1])),
            bw3: Some(props.bw3.unwrap_or(self.bw_base[2])),
            bw4: Some(props.bw4.unwrap_or(self.bw_base[3])),
            ..Default::default()
        });
    }
}

fn add_phone(phones_gt: &mut Vec<GroundTruthPhone>, xmin: f64, xmax: f64, text: &str, role: &str) {
    if xmax - xmin < 1e-4 {
        return;
    }
    if let Some(last) = phones_gt.last_mut() {
        if xmin > last.xmax + 1e-4 {
            if last.role == "silence" && last.text.is_empty() {
                last.xmax = xmin;
            } else {
                let prev_end = last.xmax;
                phones_gt.push(GroundTruthPhone {
                    xmin: prev_end,
                    xmax: xmin,
                    text: String::new(),
                    role: "silence".to_string(),
                });
            }
        }
    } else if xmin > 1e-4 {
        phones_gt.push(GroundTruthPhone {
            xmin: 0.0,
            xmax: xmin,
            text: String::new(),
            role: "silence".to_string(),
        });
    }
    let start = phones_gt.last().map(|p| p.xmax).unwrap_or(xmin);
    if xmax > start + 1e-4 {
        if role == "silence" && text.is_empty() {
            if let Some(last) = phones_gt.last_mut() {
                if last.role == "silence" && last.text.is_empty() {
                    last.xmax = xmax;
                    return;
                }
            }
        }
        phones_gt.push(GroundTruthPhone {
            xmin: start,
            xmax,
            text: text.to_string(),
            role: role.to_string(),
        });
    }
}

pub fn try_compile_japanese_utterance(
    input: &str,
    overrides: Option<&JapaneseCompileOverrides>,
) -> Result<CompileJapaneseResult, String> {
    let default_ov = JapaneseCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);

    let voice: PhoneticsVoice = ov.voice.unwrap_or_default();
    let profile = resolve_voice_profile(voice);
    let is_male = profile.gender == VoiceGender::Male;
    let f0_scale = clamp_opt(ov.f0_scale, 0.7, 1.4, 1.0);
    let f0_span = clamp_opt(ov.f0_span, 0.5, 1.6, 1.0);
    let f0_span_eff = f0_span * profile.f0_span_mul;
    let rd_bias = clamp_opt(ov.rd_bias, -0.5, 0.7, 0.0);
    let vt_scale = clamp_opt(ov.vt_scale, 0.82, 1.18, 1.0);
    let speed = clamp_opt(ov.speed, 0.5, 2.5, 1.0);
    let vot_bias_sec = clamp_opt(ov.vot_bias_ms, -30.0, 40.0, 0.0) * 0.001;
    let nasal_bias = clamp_opt(ov.nasal_bias, -0.4, 0.4, 0.0);
    let devoicing = ov.devoicing.unwrap_or(true);

    let cons_speed_mul = if (speed - 1.0).abs() < 1e-12 {
        1.0
    } else if speed > 1.0 {
        speed.powf(-1.15).max(0.35)
    } else {
        speed.powf(-0.68)
    };
    let fast_ratio = if speed > 1.0 {
        clamp((speed - 1.0) / 1.5, 0.0, 1.0)
    } else {
        0.0
    };
    let high_speed_obstr_boost = 1.0 + 0.16 * fast_ratio;

    let noise_floor_db = ov
        .noise_floor_db
        .filter(|v| v.is_finite())
        .map(|v| clamp(v, -66.0, -48.0));

    let v_shift = ov.vowel_formant_shift.unwrap_or_default();
    let f1_mul = clamp_opt(v_shift.f1_scale, 0.7, 1.4, 1.0);
    let f2_mul = clamp_opt(v_shift.f2_scale, 0.7, 1.4, 1.0);
    let f3_mul = clamp_opt(v_shift.f3_scale, 0.75, 1.3, 1.0);

    let inv_vt = 1.0 / vt_scale;
    let profile_cons_mul = (profile.formant_scale[1] + profile.formant_scale[2]) * 0.5;
    let locus_freq_scale = (if is_male { 0.85 } else { 1.0 }) * inv_vt * profile_cons_mul;
    let cons_freq_scale = (if is_male { 0.90 } else { 1.0 }) * inv_vt * profile_cons_mul;
    let f0_ref_base = if is_male { 128.0 } else { 220.0 };
    let f0_ref = f0_ref_base * profile.f0_scale * f0_scale;
    let base_rd = (if is_male { 0.865 } else { 0.965 }) + profile.rd_offset;
    let bw_raw = if is_male {
        [74.0, 96.0, 122.0, 178.0]
    } else {
        [76.0, 104.0, 150.0, 222.0]
    };
    let bw_base = [
        bw_raw[0] * profile.bw_scale[0],
        bw_raw[1] * profile.bw_scale[1],
        bw_raw[2] * profile.bw_scale[2],
        bw_raw[3] * profile.bw_scale[3],
    ];
    let open_glot_bw1_full = (if is_male { 205.0 } else { 225.0 }) * profile.bw_scale[0];
    let open_glot_bw2_full = (if is_male { 152.0 } else { 170.0 }) * profile.bw_scale[1];
    let open_glot_bw1_mid = (if is_male { 154.0 } else { 172.0 }) * profile.bw_scale[0];
    let open_glot_bw2_mid = (if is_male { 124.0 } else { 140.0 }) * profile.bw_scale[1];
    let default_nas_zero = (if is_male { 1420.0 } else { 1660.0 }) * inv_vt * profile_cons_mul;

    let prosody_ctx = ov
        .prosody_context
        .unwrap_or_else(SpanProsodyContext::standalone);

    let mut tokens = try_parse_japanese_sequence(input)?;
    if tokens.is_empty() {
        return Err(
            "无法解析日语输入：未找到有效平假名、片假名或罗马音，请检查输入（如“こんにちは”或“sakura”）。"
                .to_string(),
        );
    }
    if let Some(ParsedJapaneseToken::Syllable(last_sy)) = tokens.last_mut() {
        if prosody_ctx.in_question {
            last_sy.is_question_final = true;
            if prosody_ctx.is_wh_question {
                last_sy.is_wh_question = true;
            }
        }
        if !prosody_ctx.is_clause_final {
            last_sy.is_major_phrase_final = false;
        }
    }
    annotate_phrase_prosody_and_devoicing(&mut tokens, devoicing);
    let (fujisaki_models, tok_to_model) = build_fujisaki_phrase_models(&tokens, prosody_ctx);

    let seed: u32 = match ov.seed {
        Some(s) => s,
        None => {
            let sig_str = tokens
                .iter()
                .map(|t| match t {
                    ParsedJapaneseToken::Syllable(sy) => {
                        let p: String = sy.mora_pitches.iter().map(|l| l.as_str()).collect();
                        format!("{}:{}", sy.romaji, p)
                    }
                    ParsedJapaneseToken::Pause(_) => "|".to_string(),
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut h: u32 = 2_166_136_261;
            for code in sig_str.encode_utf16() {
                h ^= code as u32;
                h = h.wrapping_mul(16_777_619);
            }
            h
        }
    };

    let mut kb = KnotBuilder {
        knots: Vec::new(),
        f0_ref,
        base_rd,
        rd_bias,
        nasal_bias,
        default_nas_zero,
        bw_base,
        last_tilt_db: 0.0,
        male_tilt_offset: if is_male { -0.55 } else { 0.0 },
    };
    let mut landmarks: Vec<f64> = Vec::new();
    let mut stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut syllables_gt: Vec<GroundTruthSyllable> = Vec::new();
    let mut phones_gt: Vec<GroundTruthPhone> = Vec::new();
    let mut events_gt: Vec<GroundTruthEvent> = Vec::new();
    let mut target_guide_segments: Vec<TargetGuideSegment> = Vec::new();

    let get_vowel_formants = |key: &str, apply_vowel_shift: bool| -> FormantQuad {
        let raw = japanese_vowel_formant_by_gender(profile.gender, key)
            .or_else(|| japanese_vowel_formant_by_gender(profile.gender, "a"))
            .unwrap();
        [
            raw[0]
                * inv_vt
                * profile.formant_scale[0]
                * if apply_vowel_shift { f1_mul } else { 1.0 },
            raw[1]
                * inv_vt
                * profile.formant_scale[1]
                * if apply_vowel_shift { f2_mul } else { 1.0 },
            raw[2]
                * inv_vt
                * profile.formant_scale[2]
                * if apply_vowel_shift { f3_mul } else { 1.0 },
            raw[3] * inv_vt * profile.formant_scale[3],
        ]
    };

    let get_syllable_initial_target_formants = |sy: Option<&JapaneseSyllableToken>| -> FormantQuad {
        let Some(sy) = sy else {
            return get_vowel_formants("a", true);
        };
        if sy.unit_type == JapaneseUnitType::N {
            return get_vowel_formants("N_uvular", false);
        }
        let sk = select_consonant_spec_key(&sy.cons, &sy.vowel);
        if let Some(sp) = japanese_consonant_spec_female(sk) {
            if let Some(loc) = sp.locus {
                return [
                    loc[0] * locus_freq_scale,
                    loc[1] * locus_freq_scale,
                    loc[2] * locus_freq_scale,
                    loc[3] * locus_freq_scale,
                ];
            }
        }
        get_vowel_formants(select_vowel_key(&sy.cons, &sy.vowel), true)
    };

    let f0_from_st = |st: f64| -> f64 {
        clamp(
            f0_ref * 2.0_f64.powf((st * f0_span_eff) / 12.0),
            58.0,
            560.0,
        )
    };

    let get_model = |t_idx: usize| -> Option<&FujisakiPhraseModel> {
        tok_to_model
            .get(&t_idx)
            .and_then(|&mid| fujisaki_models.get(mid))
    };

    let compute_post_silence_onset_target =
        |opt_idx_sy: Option<(usize, &JapaneseSyllableToken)>| -> (f64, f64) {
            let Some((s_idx, sy)) = opt_idx_sy else {
                return (f0_ref * 0.94, 2.5);
            };
            let p0 = eval_japanese_pitch_st(s_idx, sy, 0.0, None, get_model(s_idx));
            (f0_from_st(p0.st), p0.tilt_db)
        };

    let lead_sil = 0.068;
    let tail_sil = 0.095;
    let mut cursor = lead_sil;
    let mut prev_ended_voiced = false;
    let mut has_prev_in_phrase = false;
    let mut prev_ended_with_moraic_n = false;
    let mut prev_was_moraic_n = false;
    let mut prev_was_devoiced = false;
    let mut prev_end_st: Option<f64> = None;
    let mut prev_end_f0 = f0_ref;
    let mut prev_end_av = 0.0;

    let first_syl = tokens
        .iter()
        .enumerate()
        .find_map(|(i, t)| t.as_syllable().map(|s| (i, s)));
    let first_formants = get_syllable_initial_target_formants(first_syl.map(|(_, s)| s));
    let (first_onset_f0, first_onset_tilt) = compute_post_silence_onset_target(first_syl);
    let mut prev_formants: FormantQuad = first_formants;

    kb.push(
        0.0,
        KnotProps {
            f0: Some(first_onset_f0),
            av: Some(0.0),
            ah: Some(0.0),
            rd: Some(base_rd + 0.04),
            tilt_db: Some(first_onset_tilt),
            bw1: Some(open_glot_bw1_mid),
            bw2: Some(open_glot_bw2_mid),
            formants: first_formants,
            ..Default::default()
        },
    );
    kb.push(
        lead_sil - 0.030,
        KnotProps {
            f0: Some(first_onset_f0),
            av: Some(0.0),
            ah: Some(0.0),
            rd: Some(base_rd + 0.05),
            tilt_db: Some(first_onset_tilt),
            bw1: Some(open_glot_bw1_mid),
            bw2: Some(open_glot_bw2_mid),
            formants: first_formants,
            ..Default::default()
        },
    );

    let anchor_silence_before = |kb: &mut KnotBuilder,
                                 has_prev: bool,
                                 t_anchor: f64,
                                 f0_val: f64,
                                 formants: FormantQuad,
                                 tilt_val: Option<f64>| {
        if has_prev {
            return;
        }
        let last_t = kb.knots.last().map(|k| k.t).unwrap_or(-1.0);
        let t_pre = (t_anchor - 0.0042).max(0.002);
        if t_pre > last_t + 0.0015 {
            kb.push(
                t_pre,
                KnotProps {
                    f0: Some(f0_val),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(base_rd + 0.08),
                    tilt_db: tilt_val,
                    w_nas: Some(0.0),
                    voiced_stop: Some(0.0),
                    bw1: Some(open_glot_bw1_mid),
                    bw2: Some(open_glot_bw2_mid),
                    formants,
                    ..Default::default()
                },
            );
        }
    };

    let mut total_mora_count = 0usize;

    for tok_idx in 0..tokens.len() {
        match &tokens[tok_idx] {
            ParsedJapaneseToken::Pause(pause_tok) => {
                let pause_dur = (pause_tok.duration_sec / speed).max(0.045);
                let t_p0 = cursor;
                let t_p1 = cursor + pause_dur;
                let pause_start_f0 = prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.92);
                let pause_start_tilt = kb.last_tilt_db;

                let next_after_pause = tokens[tok_idx + 1..]
                    .iter()
                    .enumerate()
                    .find_map(|(off, cand)| cand.as_syllable().map(|s| (tok_idx + 1 + off, s)));
                let next_pause_form = match next_after_pause {
                    Some((_, s)) => get_syllable_initial_target_formants(Some(s)),
                    None => prev_formants,
                };
                let (next_target_f0, next_target_tilt) =
                    compute_post_silence_onset_target(next_after_pause);

                let t_hold_prev = t_p0 + (pause_dur * 0.20).min(0.020);
                kb.push(
                    t_hold_prev,
                    KnotProps {
                        f0: Some(pause_start_f0),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(base_rd + 0.06),
                        tilt_db: Some(pause_start_tilt),
                        bw1: Some(open_glot_bw1_mid),
                        bw2: Some(open_glot_bw2_mid),
                        formants: prev_formants,
                        ..Default::default()
                    },
                );

                let pre_lead_sec = (pause_dur * 0.48).clamp(0.028, 0.065);
                let t_pre_reach = (t_p0 + pause_dur * 0.52)
                    .min(t_p1 - pre_lead_sec)
                    .max(t_hold_prev + 0.006);
                if t_pre_reach < t_p1 - 0.006 {
                    kb.push(
                        t_pre_reach,
                        KnotProps {
                            f0: Some(next_target_f0),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(base_rd + 0.06),
                            tilt_db: Some(next_target_tilt),
                            bw1: Some(open_glot_bw1_mid),
                            bw2: Some(open_glot_bw2_mid),
                            formants: blend_formants(prev_formants, next_pause_form, 0.68),
                            ..Default::default()
                        },
                    );
                }
                if t_p1 - 0.026 > t_pre_reach + 0.004 {
                    kb.push(
                        t_p1 - 0.026,
                        KnotProps {
                            f0: Some(next_target_f0),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(base_rd + 0.06),
                            tilt_db: Some(next_target_tilt),
                            bw1: Some(open_glot_bw1_mid),
                            bw2: Some(open_glot_bw2_mid),
                            formants: next_pause_form,
                            ..Default::default()
                        },
                    );
                }
                kb.push(
                    t_p1 - 0.004,
                    KnotProps {
                        f0: Some(next_target_f0),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(base_rd + 0.06),
                        tilt_db: Some(next_target_tilt),
                        bw1: Some(open_glot_bw1_mid),
                        bw2: Some(open_glot_bw2_mid),
                        formants: next_pause_form,
                        ..Default::default()
                    },
                );

                add_phone(&mut phones_gt, t_p0, t_p1, "", "silence");
                cursor = t_p1;
                prev_ended_voiced = false;
                has_prev_in_phrase = false;
                prev_ended_with_moraic_n = false;
                prev_was_moraic_n = false;
                prev_was_devoiced = false;
                prev_end_st = None;
                prev_end_av = 0.0;
                prev_formants = next_pause_form;
            }
            ParsedJapaneseToken::Syllable(tok) => {
                total_mora_count += tok.mora_count;
                let phr_model = get_model(tok_idx);
                let raw_next_tok = tokens.get(tok_idx + 1);
                let next_tok = raw_next_tok.and_then(|t| t.as_syllable());
                let has_next_in_phrase = next_tok.is_some();
                let next_has_geminate = next_tok.map(|n| n.geminate).unwrap_or(false);
                let next_starts_voiceless = next_tok
                    .map(|n| {
                        n.unit_type == JapaneseUnitType::Cv
                            && (is_voiceless_obstruent(&n.cons) || n.geminate)
                    })
                    .unwrap_or(false);

                let phrase_moras = if tok.phrase_moras > 0 {
                    tok.phrase_moras
                } else {
                    2
                };
                let base_mora_raw = if phrase_moras >= 7 {
                    0.124
                } else if phrase_moras >= 4 {
                    0.132
                } else {
                    0.148
                };
                let base_mora = base_mora_raw / speed;
                let scale_dur = |sec: f64| -> f64 { (sec / speed).max(0.003) };
                let scale_cons_dur = |sec: f64| -> f64 { (sec * cons_speed_mul).max(0.003) };

                let p_str: String = tok.mora_pitches.iter().map(|p| p.as_str()).collect();
                let tone_code: i32 = if p_str.contains("H*") {
                    4
                } else if p_str.starts_with('L') && p_str.contains('H') {
                    2
                } else if p_str.contains('H') {
                    1
                } else {
                    3
                };

                if tok.unit_type == JapaneseUnitType::N {
                    let nas_info = resolve_moraic_nasal_for_token(raw_next_tok);
                    let nas_form = get_vowel_formants(nas_info.vowel_key, false);
                    let nas_z = nas_info.nas_zero_female * cons_freq_scale;
                    let is_occlusive_moraic_n = nas_info.phone_label != "ɰ̃";
                    let n_dur =
                        (base_mora * if tok.is_phrase_final { 0.92 } else { 0.94 }).max(0.038);
                    let t_start = cursor;
                    let t_end = t_start + n_dur;

                    let tc0 = eval_japanese_pitch_st(tok_idx, tok, 0.10, prev_end_st, phr_model);
                    let tc_mid = eval_japanese_pitch_st(tok_idx, tok, 0.52, prev_end_st, phr_model);
                    let tc_end = eval_japanese_pitch_st(tok_idx, tok, 0.94, prev_end_st, phr_model);
                    // Keep phrase-final `ん` above the low-F0 buzzy fry floor and cap end tilt.
                    let f0_n = |st: f64| -> f64 {
                        let f = f0_from_st(st);
                        if tok.is_phrase_final && !tok.is_question_final {
                            f.max(f0_ref * 0.78)
                        } else {
                            f
                        }
                    };
                    let tilt_cap = if tok.is_phrase_final { 3.4 } else { 4.8 };
                    let nas_tilt0 = clamp(tc0.tilt_db + 0.45, -2.2, tilt_cap);
                    let nas_tilt_mid = clamp(tc_mid.tilt_db + 0.45, -2.2, tilt_cap);
                    let nas_tilt_end = clamp(tc_end.tilt_db + 0.45, -2.2, tilt_cap);

                    if !prev_ended_voiced {
                        anchor_silence_before(
                            &mut kb,
                            has_prev_in_phrase,
                            t_start,
                            f0_n(tc0.st),
                            nas_form,
                            Some(nas_tilt0),
                        );
                        kb.push(
                            t_start - 0.002,
                            KnotProps {
                                f0: Some(f0_n(tc0.st)),
                                av: Some(0.68 * db_to_gain(-27.0)),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.08),
                                tilt_db: Some(nas_tilt0),
                                w_nas: Some(nas_info.w_nas * 0.75),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                bw1: Some(open_glot_bw1_mid * 0.88),
                                bw2: Some(open_glot_bw2_mid * 0.90),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, nas_form, 0.32)
                                } else {
                                    nas_form
                                },
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_start);
                    }

                    events_gt.push(GroundTruthEvent {
                        t: t_start,
                        kind: "鼻音起".to_string(),
                        label: format!("ん [{}] 拨音起", nas_info.phone_label),
                    });
                    if tok.mora_pitches.first() == Some(&JapanesePitchLabel::HStar) {
                        events_gt.push(GroundTruthEvent {
                            t: t_start + n_dur * 0.55,
                            kind: "音调降阶".to_string(),
                            label: format!("{} 音调核降阶", tok.kana),
                        });
                    }

                    let clean_end = !has_next_in_phrase || next_starts_voiceless;
                    let next_is_oral_voiced_obstr = next_tok
                        .map(|nt| {
                            nt.unit_type == JapaneseUnitType::Cv
                                && matches!(
                                    nt.cons.as_str(),
                                    "b" | "bj" | "v" | "d" | "g" | "gj" | "dz" | "dʑ"
                                )
                        })
                        .unwrap_or(false);
                    let next_after_n_form = match next_tok {
                        Some(nt) => get_syllable_initial_target_formants(Some(nt)),
                        None => nas_form,
                    };
                    let nas_subg = eval_japanese_subglottal_envelope(tok_idx, tok, 0.5, phr_model);
                    let core_nas_av =
                        (if is_occlusive_moraic_n { 0.78 } else { 0.76 }) * nas_subg.gain_mul;

                    if prev_ended_voiced {
                        let entry_av = if is_occlusive_moraic_n {
                            landmarks.push(t_start);
                            clamp(core_nas_av * 1.02, 0.72, 0.84)
                        } else {
                            clamp(
                                0.42 * (if prev_end_av > 0.2 { prev_end_av } else { 0.76 })
                                    + 0.58 * core_nas_av,
                                0.70,
                                0.84,
                            )
                        };
                        kb.push(
                            t_start
                                + (n_dur * 0.14).min(if is_occlusive_moraic_n {
                                    0.004
                                } else {
                                    0.008
                                }),
                            KnotProps {
                                f0: Some(0.55 * prev_end_f0 + 0.45 * f0_n(tc0.st)),
                                av: Some(entry_av),
                                rd: Some(base_rd + 0.025 + tc0.rd_mod * 0.4),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt0),
                                w_nas: Some(if is_occlusive_moraic_n {
                                    nas_info.w_nas
                                } else {
                                    nas_info.w_nas * 0.86
                                }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: true,
                                formants: if is_occlusive_moraic_n {
                                    blend_formants(prev_formants, nas_form, 0.88)
                                } else {
                                    blend_formants(prev_formants, nas_form, 0.66)
                                },
                                ..Default::default()
                            },
                        );
                    } else {
                        kb.push(
                            t_start + (n_dur * 0.11).min(0.004),
                            KnotProps {
                                f0: Some(f0_n(tc0.st)),
                                av: Some(core_nas_av * db_to_gain(-9.5)),
                                rd: Some(base_rd + 0.05),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt0),
                                w_nas: Some(nas_info.w_nas * 0.88),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: true,
                                formants: nas_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_start + (n_dur * 0.30).min(0.014),
                            KnotProps {
                                f0: Some(f0_n(tc0.st)),
                                av: Some(core_nas_av * db_to_gain(-1.8)),
                                rd: Some(base_rd + 0.03 + tc0.rd_mod * 0.4),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt0),
                                w_nas: Some(nas_info.w_nas * 0.96),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: true,
                                formants: nas_form,
                                ..Default::default()
                            },
                        );
                    }

                    kb.push(
                        t_start + n_dur * 0.50,
                        KnotProps {
                            f0: Some(f0_n(tc_mid.st)),
                            av: Some(core_nas_av),
                            rd: Some(base_rd + 0.03 + tc_mid.rd_mod * 0.4),
                            ah: Some(0.0),
                            tilt_db: Some(nas_tilt_mid),
                            w_nas: Some(nas_info.w_nas),
                            nas_zero_hz: Some(nas_z),
                            nas_zero_direct: Some(true),
                            allow_nasal_bias: true,
                            formants: nas_form,
                            ..Default::default()
                        },
                    );

                    if clean_end {
                        let off_span = (if has_next_in_phrase {
                            0.011_f64
                        } else {
                            0.016_f64
                        })
                        .min(n_dur * 0.24);
                        let exit_form = if has_next_in_phrase {
                            blend_formants(nas_form, next_after_n_form, 0.28)
                        } else {
                            nas_form
                        };
                        kb.push(
                            t_end - off_span,
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(core_nas_av * db_to_gain(-2.6)),
                                rd: Some(base_rd + 0.032 + tc_end.rd_mod * 0.4),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(nas_info.w_nas),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: true,
                                formants: blend_formants(nas_form, exit_form, 0.35),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - off_span * 0.45,
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(core_nas_av * db_to_gain(-11.0)),
                                rd: Some(base_rd + 0.045),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(if has_next_in_phrase {
                                    nas_info.w_nas * 0.85
                                } else {
                                    nas_info.w_nas * 0.72
                                }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: true,
                                formants: blend_formants(nas_form, exit_form, 0.70),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - off_span * 0.16,
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(core_nas_av * db_to_gain(-26.5)),
                                rd: Some(base_rd + 0.055),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(if has_next_in_phrase {
                                    nas_info.w_nas * 0.45
                                } else {
                                    0.0
                                }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                bw1: Some(open_glot_bw1_mid * 0.86),
                                bw2: Some(open_glot_bw2_mid * 0.88),
                                formants: exit_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end,
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.055),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(0.0),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: exit_form,
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_end);
                        prev_end_av = 0.0;
                        prev_formants = exit_form;
                    } else {
                        let liaison_form = blend_formants(nas_form, next_after_n_form, 0.34);
                        kb.push(
                            t_end - (n_dur * 0.24).min(0.012),
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(core_nas_av * 0.94),
                                rd: Some(base_rd + 0.032 + tc_end.rd_mod * 0.4),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(if next_is_oral_voiced_obstr {
                                    nas_info.w_nas * 0.55
                                } else {
                                    nas_info.w_nas * 0.90
                                }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: !next_is_oral_voiced_obstr,
                                formants: blend_formants(nas_form, liaison_form, 0.55),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - 0.002,
                            KnotProps {
                                f0: Some(f0_n(tc_end.st)),
                                av: Some(if next_is_oral_voiced_obstr {
                                    0.46
                                } else {
                                    core_nas_av * 0.92
                                }),
                                rd: Some(base_rd + 0.03 + tc_end.rd_mod * 0.4),
                                ah: Some(0.0),
                                tilt_db: Some(nas_tilt_end),
                                w_nas: Some(if next_is_oral_voiced_obstr {
                                    0.0
                                } else {
                                    nas_info.w_nas * 0.62
                                }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: Some(true),
                                allow_nasal_bias: !next_is_oral_voiced_obstr,
                                formants: liaison_form,
                                ..Default::default()
                            },
                        );
                        prev_end_av = if next_is_oral_voiced_obstr {
                            0.46
                        } else {
                            core_nas_av * 0.92
                        };
                        prev_formants = liaison_form;
                    }

                    events_gt.push(GroundTruthEvent {
                        t: t_end,
                        kind: "元音结束".to_string(),
                        label: format!("{} 拨音结束", tok.kana),
                    });
                    add_phone(
                        &mut phones_gt,
                        t_start,
                        t_end,
                        nas_info.phone_label,
                        "moraic_nasal",
                    );
                    target_guide_segments.push(TargetGuideSegment {
                        label: nas_info.phone_label.to_string(),
                        pinyin_part: "n".to_string(),
                        role: "coda".to_string(),
                        hint: format!("拨音 ん 同化为 [{}] 鼻共振段", nas_info.phone_label),
                    });

                    syllables_gt.push(GroundTruthSyllable {
                        xmin: t_start,
                        xmax: t_end,
                        text: tok.kana.clone(),
                        pinyin: tok.romaji.clone(),
                        phonetic: Some(nas_info.phone_label.to_string()),
                        romaji: Some(tok.romaji.clone()),
                        pitch: Some(p_str.clone()),
                        accented: Some(p_str.contains("H*")),
                        mora_count: Some(1),
                        tone: tone_code,
                        ..Default::default()
                    });

                    cursor = t_end;
                    has_prev_in_phrase = true;
                    prev_ended_voiced = !clean_end;
                    prev_ended_with_moraic_n = !clean_end && !next_is_oral_voiced_obstr;
                    prev_was_moraic_n = true;
                    prev_was_devoiced = false;
                    prev_end_st = Some(tc_end.st);
                    prev_end_f0 = f0_from_st(tc_end.st);
                    continue;
                }

                let spec_key = select_consonant_spec_key(&tok.cons, &tok.vowel);
                let spec = japanese_consonant_spec_female(spec_key)
                    .or_else(|| japanese_consonant_spec_female("zero"))
                    .unwrap();
                let phone_label = spec.phone_label;
                let v_key = select_vowel_key(&tok.cons, &tok.vowel);
                let main_v_form = get_vowel_formants(v_key, true);
                let palatal_start_form = if spec.palatal_glide {
                    Some(get_vowel_formants("i", true))
                } else {
                    None
                };
                let target_v_form = palatal_start_form.unwrap_or(main_v_form);

                let raw_locus_form: FormantQuad = match spec.locus {
                    Some(loc) => [
                        loc[0] * locus_freq_scale,
                        loc[1] * locus_freq_scale,
                        loc[2] * locus_freq_scale,
                        loc[3] * locus_freq_scale,
                    ],
                    None => main_v_form,
                };
                let locus_form: FormantQuad = if spec_key == "k_u" {
                    [
                        raw_locus_form[0],
                        0.68 * raw_locus_form[1] + 0.32 * target_v_form[1],
                        0.84 * raw_locus_form[2] + 0.16 * target_v_form[2],
                        raw_locus_form[3],
                    ]
                } else {
                    raw_locus_form
                };

                let next_spec = next_tok.and_then(|nt| {
                    if nt.unit_type == JapaneseUnitType::Cv {
                        japanese_consonant_spec_female(select_consonant_spec_key(
                            &nt.cons, &nt.vowel,
                        ))
                    } else {
                        None
                    }
                });
                let next_locus_form: Option<FormantQuad> = if let Some(nsp) = next_spec {
                    if let Some(loc) = nsp.locus {
                        Some([
                            loc[0] * locus_freq_scale,
                            loc[1] * locus_freq_scale,
                            loc[2] * locus_freq_scale,
                            loc[3] * locus_freq_scale,
                        ])
                    } else {
                        next_tok.map(|nt| {
                            get_vowel_formants(select_vowel_key(&nt.cons, &nt.vowel), true)
                        })
                    }
                } else if let Some(nt) = next_tok {
                    if nt.unit_type == JapaneseUnitType::N {
                        let after_n = tokens.get(tok_idx + 2);
                        Some(get_vowel_formants(
                            resolve_moraic_nasal_for_token(after_n).vowel_key,
                            false,
                        ))
                    } else {
                        Some(get_vowel_formants(
                            select_vowel_key(&nt.cons, &nt.vowel),
                            true,
                        ))
                    }
                } else {
                    None
                };

                let tc_onset = eval_japanese_pitch_st(tok_idx, tok, 0.0, prev_end_st, phr_model);
                let f0_onset = f0_from_st(tc_onset.st);
                let has_accent_star = tok.mora_pitches.contains(&JapanesePitchLabel::HStar);
                let syl_subg_mid = eval_japanese_subglottal_envelope(tok_idx, tok, 0.45, phr_model);
                let raw_ja_av_peak = if has_accent_star {
                    0.95
                } else if tok.is_phrase_final {
                    0.88
                } else {
                    0.91
                };
                let av_peak = clamp(raw_ja_av_peak * syl_subg_mid.gain_mul, 0.70, 1.02);

                let medial_cons_scale =
                    if !tok.is_phrase_initial && phrase_moras >= 4 && !tok.geminate {
                        0.86
                    } else {
                        1.0
                    };
                let post_devoiced_cl_scale = if prev_was_devoiced && !tok.geminate {
                    0.66
                } else {
                    1.0
                };

                let t_syl_start: f64;
                let t_voicing_onset: f64;
                let mut cons_consumed_in_mora = 0.0_f64;
                let mut onset_f0_micro = 1.0_f64;
                let mut planned_devoiced_vowel_dur = 0.0_f64;
                let handoff_vowel_frac: f64;
                let mut custom_onset_start_form: Option<FormantQuad> = None;

                match spec.kind {
                    JapaneseConsonantType::StopVoiceless => {
                        let closure_sec = spec.closure_sec.unwrap_or(0.044);
                        let burst_sec = spec.burst_sec.unwrap_or(0.0065);
                        let vot_sec = spec.vot_sec.unwrap_or(0.026);
                        let ah_level = spec.ah_level.unwrap_or(0.34);
                        let bp = spec.bp.unwrap_or([1000.0, 4000.0]);
                        let peaks = spec.peaks.unwrap_or([1600.0, 2600.0]);
                        let bw = spec.bw.unwrap_or([300.0, 500.0]);
                        let burst_amp = spec.burst_amp.unwrap_or(0.27);
                        let is_ku = spec_key == "k_u";
                        let is_velar_k = tok.cons == "k" || tok.cons == "kj";

                        let single_cl = scale_cons_dur(
                            closure_sec * medial_cons_scale * post_devoiced_cl_scale,
                        )
                        .max(0.014);
                        let cl_dur = if tok.geminate {
                            base_mora * 0.88 + single_cl * 0.72
                        } else {
                            single_cl
                        };
                        let burst_dur = scale_cons_dur(burst_sec);
                        let gem_vot_raw = if tok.vowel == "i" || tok.vowel == "u" {
                            0.0155
                        } else {
                            0.0135
                        };
                        let vot_base = if tok.geminate {
                            gem_vot_raw
                        } else {
                            vot_sec * if tok.is_phrase_initial { 1.0 } else { 0.86 }
                        };
                        let vot_total = if tok.geminate {
                            clamp(
                                scale_cons_dur(vot_base) + vot_bias_sec * 0.35,
                                0.0115,
                                0.022,
                            )
                        } else {
                            clamp(scale_cons_dur(vot_base) + vot_bias_sec, 0.012, 0.078)
                        };
                        let eff_ah = (if tok.geminate {
                            ah_level * 0.45
                        } else if is_ku {
                            ah_level * 1.06
                        } else {
                            ah_level
                        }) * (1.0 + 0.08 * fast_ratio);

                        let t_cl_start = cursor;
                        let t_rel = t_cl_start + cl_dur;
                        let t_voi = t_rel + vot_total;

                        if tok.devoiced {
                            planned_devoiced_vowel_dur = if !has_next_in_phrase {
                                (0.056 / speed).max(scale_dur(0.054))
                            } else if next_has_geminate {
                                (0.046 / speed).max(scale_dur(0.044))
                            } else {
                                (0.040 / speed).max(scale_dur(0.038))
                            };
                        }

                        stop_closures.push(StopClosureInterval {
                            start: t_cl_start,
                            end: t_rel,
                            ..Default::default()
                        });
                        if tok.geminate || prev_ended_voiced {
                            events_gt.push(GroundTruthEvent {
                                t: t_cl_start,
                                kind: "闭塞起".to_string(),
                                label: if tok.geminate {
                                    format!("っ{phone_label} 促音闭塞起")
                                } else {
                                    format!("{phone_label} 闭塞起")
                                },
                            });
                        }

                        let cl_pre_coart = if tok.geminate { 0.20 } else { 0.16 };
                        kb.push(
                            t_cl_start + 0.002,
                            KnotProps {
                                f0: Some(if prev_ended_voiced {
                                    0.55 * prev_end_f0 + 0.45 * f0_onset
                                } else {
                                    f0_onset
                                }),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.18)
                                } else {
                                    blend_formants(locus_form, target_v_form, 0.04)
                                },
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_cl_start + cl_dur * 0.50,
                            KnotProps {
                                f0: Some(f0_onset * 1.014),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: locus_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_rel - 0.002,
                            KnotProps {
                                f0: Some(f0_onset * 1.028),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.13),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: blend_formants(locus_form, target_v_form, cl_pre_coart),
                                ..Default::default()
                            },
                        );

                        let t_asp_peak = if tok.devoiced {
                            t_rel + (burst_dur * 0.60).min(vot_total * 0.24)
                        } else {
                            (t_voi - 0.0074).min(t_rel + (burst_dur * 0.60).min(vot_total * 0.24))
                        };
                        let vot_coart_end = clamp(0.36 + vot_total * 4.4, 0.40, 0.56);
                        handoff_vowel_frac = vot_coart_end;

                        kb.push(
                            t_asp_peak,
                            KnotProps {
                                f0: Some(f0_onset * 1.028),
                                av: Some(0.0),
                                ah: Some(eff_ah * if tok.devoiced { 1.02 } else { 1.0 }),
                                rd: Some(base_rd + 0.14),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: blend_formants(
                                    locus_form,
                                    target_v_form,
                                    cl_pre_coart + 0.08,
                                ),
                                ..Default::default()
                            },
                        );

                        if tok.devoiced {
                            kb.push(
                                t_voi - 0.002,
                                KnotProps {
                                    f0: Some(f0_onset * 1.022),
                                    av: Some(0.0),
                                    ah: Some(0.22),
                                    rd: Some(base_rd + 0.12),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(locus_form, target_v_form, 0.46),
                                    ..Default::default()
                                },
                            );
                        } else {
                            if vot_total >= 0.020 {
                                kb.push(
                                    (t_voi - 0.0070).min(t_rel + vot_total * 0.46),
                                    KnotProps {
                                        f0: Some(f0_onset * 1.026),
                                        av: Some(0.0),
                                        ah: Some(eff_ah * 0.38),
                                        rd: Some(base_rd + 0.13),
                                        tilt_db: Some(tc_onset.tilt_db),
                                        bw1: Some(open_glot_bw1_mid),
                                        bw2: Some(open_glot_bw2_mid),
                                        formants: blend_formants(
                                            locus_form,
                                            target_v_form,
                                            vot_coart_end * 0.68,
                                        ),
                                        ..Default::default()
                                    },
                                );
                            }
                            let t_ah_zero =
                                (t_voi - 0.0062).min((t_asp_peak + 0.0010).max(t_voi - 0.0078));
                            kb.push(
                                t_ah_zero,
                                KnotProps {
                                    f0: Some(f0_onset * 1.024),
                                    av: Some(av_peak * db_to_gain(-28.0)),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.11),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid),
                                    bw2: Some(open_glot_bw2_mid),
                                    formants: blend_formants(
                                        locus_form,
                                        target_v_form,
                                        vot_coart_end * 0.86,
                                    ),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_voi - 0.0018,
                                KnotProps {
                                    f0: Some(f0_onset * 1.022),
                                    av: Some(av_peak * db_to_gain(-26.5)),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.095),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid * 0.88),
                                    bw2: Some(open_glot_bw2_mid * 0.90),
                                    formants: blend_formants(
                                        locus_form,
                                        target_v_form,
                                        vot_coart_end,
                                    ),
                                    ..Default::default()
                                },
                            );
                        }

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                            soft_lp_hz: spec.soft_lp_hz.map(|v| v * cons_freq_scale),
                            step_mix: Some(spec.step_mix.unwrap_or(0.22)),
                            burst_peak_mul: spec.burst_peak_mul.or(if is_velar_k {
                                Some(1.64)
                            } else {
                                None
                            }),
                            amp_rel: Some(
                                (burst_amp
                                    * (if tok.geminate {
                                        1.12
                                    } else if tok.devoiced {
                                        1.14
                                    } else {
                                        1.0
                                    })
                                    * high_speed_obstr_boost)
                                    .min(0.45),
                            ),
                            attack_ms: Some(if is_ku || is_velar_k || tok.cons == "t" {
                                0.55
                            } else {
                                0.80
                            }),
                            ..Default::default()
                        });

                        if tok.devoiced {
                            let t_dev_end = t_voi + planned_devoiced_vowel_dur;
                            let is_palatal_stop = matches!(spec_key, "k_i" | "kj" | "p_i");
                            let dev_fric_amp = if is_palatal_stop {
                                spec.fric_tail_amp
                                    .map(|a| (a * 1.55).max(0.21))
                                    .unwrap_or(0.18)
                            } else if is_ku {
                                spec.fric_tail_amp
                                    .map(|a| (a * 1.45).max(0.19))
                                    .unwrap_or(0.16)
                            } else {
                                spec.fric_tail_amp
                                    .map(|a| (a * 1.35).max(0.14))
                                    .unwrap_or(0.12)
                            };
                            consonants.push(ConsonantDescriptor {
                                start: t_rel + burst_dur * 0.60,
                                end: (t_voi + 0.012).max(
                                    t_dev_end - if has_next_in_phrase { 0.004 } else { 0.002 },
                                ),
                                kind: Some("fricative".to_string()),
                                use_jet_model: Some(is_palatal_stop),
                                manner: if is_palatal_stop {
                                    Some("fricative_sib".to_string())
                                } else {
                                    None
                                },
                                bp_low: Some(
                                    (if is_palatal_stop { 2650.0 } else { bp[0] })
                                        * cons_freq_scale,
                                ),
                                bp_high: Some(
                                    (if is_palatal_stop { 7800.0 } else { bp[1] })
                                        * cons_freq_scale,
                                ),
                                peak1: Some(
                                    (if is_palatal_stop { 3600.0 } else { peaks[0] })
                                        * cons_freq_scale,
                                ),
                                peak2: Some(
                                    (if is_palatal_stop { 5350.0 } else { peaks[1] })
                                        * cons_freq_scale,
                                ),
                                bw1: Some(bw[0] * 1.35 * cons_freq_scale),
                                bw2: Some(bw[1] * 1.35 * cons_freq_scale),
                                hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                                soft_lp_hz: spec.soft_lp_hz.map(|v| v * cons_freq_scale),
                                amp_rel: Some((dev_fric_amp * high_speed_obstr_boost).min(0.32)),
                                attack_ms: Some(2.2),
                                release_ms: Some(if has_next_in_phrase { 14.0 } else { 32.0 }),
                                ..Default::default()
                            });
                        } else if let Some(fric_tail_amp) = spec.fric_tail_amp {
                            if vot_total > (if is_ku { 0.012 } else { 0.017 }) && !tok.geminate {
                                let tail_start_mul = if spec_key == "kj" || spec_key == "k_i" {
                                    0.85
                                } else {
                                    0.55
                                };
                                consonants.push(ConsonantDescriptor {
                                    start: t_rel + burst_dur * tail_start_mul,
                                    end: (t_voi + 0.002)
                                        .min(t_rel + burst_dur + if is_ku { 0.022 } else { 0.019 }),
                                    kind: Some("affricate".to_string()),
                                    use_jet_model: Some(matches!(spec_key, "k_i" | "kj" | "k_e")),
                                    manner: Some("affricate_unasp".to_string()),
                                    bp_low: Some(bp[0] * cons_freq_scale),
                                    bp_high: Some(bp[1] * cons_freq_scale),
                                    peak1: Some(peaks[0] * cons_freq_scale),
                                    peak2: Some(peaks[1] * cons_freq_scale),
                                    bw1: Some(
                                        bw[0] * (if is_ku { 1.18 } else { 1.25 }) * cons_freq_scale,
                                    ),
                                    bw2: Some(
                                        bw[1] * (if is_ku { 1.18 } else { 1.25 }) * cons_freq_scale,
                                    ),
                                    hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                                    soft_lp_hz: spec.soft_lp_hz.map(|v| v * cons_freq_scale),
                                    amp_rel: Some(fric_tail_amp * high_speed_obstr_boost),
                                    attack_ms: Some(if is_ku { 1.2 } else { 1.6 }),
                                    crest_frac: if is_ku { Some(0.24) } else { None },
                                    end_floor: Some(0.10),
                                    ..Default::default()
                                });
                            }
                        }

                        landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                        events_gt.push(GroundTruthEvent {
                            t: t_rel,
                            kind: "除阻".to_string(),
                            label: format!("{phone_label} 除阻"),
                        });
                        if !tok.devoiced {
                            events_gt.push(GroundTruthEvent {
                                t: t_voi,
                                kind: "浊音起振".to_string(),
                                label: format!("{} 浊音起振", tok.kana),
                            });
                        }

                        add_phone(&mut phones_gt, t_rel, t_voi, phone_label, "stop_release");
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: tok.cons.clone(),
                            role: "initial".to_string(),
                            hint: if tok.geminate {
                                "促音长闭塞后干净不送气除阻（~14 ms VOT）".to_string()
                            } else {
                                "除阻冲直条 → 中短 VOT 起振".to_string()
                            },
                        });

                        t_syl_start = if tok.geminate { t_cl_start } else { t_rel };
                        t_voicing_onset = t_voi;
                        cons_consumed_in_mora = vot_total
                            + if tok.is_phrase_initial {
                                single_cl * 0.30
                            } else {
                                single_cl * 0.58
                            };
                        onset_f0_micro = if tok.geminate { 1.022 } else { 1.028 };
                    }
                    JapaneseConsonantType::StopVoiced => {
                        // Tokyo Japanese medial `/ɡ/` softening applies ONLY AP-internally
                        // (`ありがとう`, `花が`, `すごい`), NEVER on word/AP-initial `/ɡ/`
                        // (`学校`, `学生`), which is always a full voiced velar plosive `[ɡ]`.
                        let is_soft_medial_g = spec.medial_lenition
                            && prev_ended_voiced
                            && !tok.is_ap_initial
                            && !tok.geminate;
                        if is_soft_medial_g {
                            let bp = spec.bp.unwrap_or([1150.0, 4050.0]);
                            let peaks = spec.peaks.unwrap_or([1640.0, 2580.0]);
                            let bw = spec.bw.unwrap_or([205.0, 420.0]);
                            let burst_amp = spec.burst_amp.unwrap_or(0.27);
                            let cl_dur = scale_cons_dur(0.026 * medial_cons_scale).max(0.017);
                            let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.0065));
                            let vot_dur = scale_cons_dur(0.007);

                            let t_start = cursor;
                            let t_rel = t_start + cl_dur;
                            let t_voi = t_rel + vot_dur;
                            let vel_nas_z = 2250.0 * cons_freq_scale;
                            handoff_vowel_frac = 0.30;

                            // Brief partial velar occlusion (-24 dB) prevents collapsing into
                            // a vowel glide `[j/w]` while keeping intervocalic `/ɡ/` softer than initial `[ɡ]`.
                            stop_closures.push(StopClosureInterval {
                                start: t_start,
                                end: t_rel,
                                fade_in_ms: Some(2.5),
                                fade_out_ms: Some(2.0),
                                atten_db: Some(-24.0),
                            });

                            kb.push(
                                t_start + (cl_dur * 0.18).min(0.003),
                                KnotProps {
                                    f0: Some(0.55 * prev_end_f0 + 0.45 * (f0_onset * 0.97)),
                                    av: Some(0.38),
                                    rd: Some(base_rd + 0.045),
                                    tilt_db: Some(tc_onset.tilt_db + 0.7),
                                    voiced_stop: Some(0.78),
                                    w_nas: Some(0.14),
                                    nas_zero_hz: Some(vel_nas_z),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + cl_dur * 0.55,
                                KnotProps {
                                    f0: Some(f0_onset * 0.968),
                                    av: Some(0.36),
                                    rd: Some(base_rd + 0.045),
                                    tilt_db: Some(tc_onset.tilt_db + 0.7),
                                    voiced_stop: Some(0.80),
                                    w_nas: Some(0.16),
                                    nas_zero_hz: Some(vel_nas_z),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_rel - 0.0018,
                                KnotProps {
                                    f0: Some(f0_onset * 0.974),
                                    av: Some(0.38),
                                    rd: Some(base_rd + 0.04),
                                    tilt_db: Some(tc_onset.tilt_db + 0.4),
                                    voiced_stop: Some(0.74),
                                    w_nas: Some(0.10),
                                    nas_zero_hz: Some(vel_nas_z),
                                    formants: blend_formants(locus_form, target_v_form, 0.14),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_voi - 0.0012,
                                KnotProps {
                                    f0: Some(f0_onset * 0.988),
                                    av: Some(0.76),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    voiced_stop: Some(0.0),
                                    w_nas: Some(0.0),
                                    nas_zero_hz: Some(vel_nas_z),
                                    formants: blend_formants(locus_form, target_v_form, 0.30),
                                    ..Default::default()
                                },
                            );

                            consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(peaks[0] * cons_freq_scale),
                                peak2: Some(peaks[1] * cons_freq_scale),
                                bw1: Some(bw[0] * cons_freq_scale),
                                bw2: Some(bw[1] * cons_freq_scale),
                                hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                                soft_lp_hz: spec.soft_lp_hz.map(|v| v * cons_freq_scale),
                                step_mix: Some(0.18),
                                burst_peak_mul: spec.burst_peak_mul.or(Some(1.55)),
                                amp_rel: Some(burst_amp * 0.78),
                                attack_ms: Some(0.65),
                                ..Default::default()
                            });

                            landmarks.extend_from_slice(&[t_start, t_rel, t_voi]);
                            events_gt.push(GroundTruthEvent {
                                t: t_start,
                                kind: "浊音起振".to_string(),
                                label: format!("{phone_label} 词中柔和软腭闭塞起"),
                            });
                            events_gt.push(GroundTruthEvent {
                                t: t_rel,
                                kind: "除阻".to_string(),
                                label: format!("{phone_label} 软腭通音释放"),
                            });

                            add_phone(&mut phones_gt, t_start, t_voi, phone_label, "voiced_stop");
                            target_guide_segments.push(TargetGuideSegment {
                                label: phone_label.to_string(),
                                pinyin_part: tok.cons.clone(),
                                role: "initial".to_string(),
                                hint: "词中柔和软腭浊闭塞与轻除阻 [ɡ~ɣ]".to_string(),
                            });

                            t_syl_start = t_start;
                            t_voicing_onset = t_voi;
                            cons_consumed_in_mora = vot_dur + cl_dur * 0.62;
                            onset_f0_micro = 0.986;
                        } else {
                            let closure_sec = spec.closure_sec.unwrap_or(0.040);
                            let burst_sec = spec.burst_sec.unwrap_or(0.0055);
                            let vot_sec = spec.vot_sec.unwrap_or(0.007);
                            let voice_bar_av = spec.voice_bar_av.unwrap_or(0.62);
                            let voiced_stop_val = spec.voiced_stop.unwrap_or(0.84);
                            let bp = spec.bp.unwrap_or([1000.0, 4000.0]);
                            let peaks = spec.peaks.unwrap_or([1600.0, 2500.0]);
                            let bw = spec.bw.unwrap_or([300.0, 500.0]);
                            let burst_amp = spec.burst_amp.unwrap_or(0.132);

                            let cl_base = closure_sec * medial_cons_scale;
                            let cl_dur = if tok.geminate {
                                base_mora * 0.86 + scale_cons_dur(cl_base)
                            } else {
                                scale_cons_dur(cl_base).max(0.012)
                            };
                            let burst_dur = scale_cons_dur(burst_sec);
                            let vot_dur = scale_cons_dur(vot_sec);

                            let t_cl_start = cursor;
                            let t_rel = t_cl_start + cl_dur;
                            let t_voi = t_rel + vot_dur;
                            handoff_vowel_frac = 0.30;

                            stop_closures.push(StopClosureInterval {
                                start: t_cl_start,
                                end: t_rel,
                                ..Default::default()
                            });

                            let post_silence_voiced = !prev_ended_voiced && !has_prev_in_phrase;
                            let start_f0_mul = if post_silence_voiced { 0.982 } else { 0.95 };
                            if !prev_ended_voiced {
                                anchor_silence_before(
                                    &mut kb,
                                    has_prev_in_phrase,
                                    t_cl_start,
                                    f0_onset * start_f0_mul,
                                    locus_form,
                                    Some(tc_onset.tilt_db + 1.0),
                                );
                            }

                            kb.push(
                                t_cl_start + (cl_dur * 0.25).min(0.004),
                                KnotProps {
                                    f0: Some(if prev_ended_voiced {
                                        0.58 * prev_end_f0 + 0.42 * (f0_onset * 0.95)
                                    } else {
                                        f0_onset * start_f0_mul
                                    }),
                                    av: Some(voice_bar_av),
                                    rd: Some(base_rd + 0.055),
                                    tilt_db: Some(tc_onset.tilt_db + 1.0),
                                    w_nas: Some(0.0),
                                    voiced_stop: Some(voiced_stop_val),
                                    formants: if has_prev_in_phrase {
                                        blend_formants(prev_formants, locus_form, 0.22)
                                    } else {
                                        locus_form
                                    },
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_cl_start + cl_dur * 0.52,
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_voiced { 0.988 } else { 0.956 },
                                    ),
                                    av: Some(voice_bar_av * 0.98),
                                    rd: Some(base_rd + 0.048),
                                    tilt_db: Some(tc_onset.tilt_db + 0.8),
                                    w_nas: Some(0.0),
                                    voiced_stop: Some(voiced_stop_val),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_rel - 0.002,
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_voiced { 0.992 } else { 0.964 },
                                    ),
                                    av: Some(voice_bar_av * 0.96),
                                    rd: Some(base_rd + 0.04),
                                    tilt_db: Some(tc_onset.tilt_db + 0.5),
                                    w_nas: Some(0.0),
                                    voiced_stop: Some(voiced_stop_val),
                                    formants: blend_formants(locus_form, target_v_form, 0.15),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_voi - 0.0012,
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_voiced { 0.996 } else { 0.974 },
                                    ),
                                    av: Some(0.74),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    w_nas: Some(0.0),
                                    voiced_stop: Some(0.0),
                                    formants: blend_formants(locus_form, target_v_form, 0.30),
                                    ..Default::default()
                                },
                            );

                            consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(peaks[0] * cons_freq_scale),
                                peak2: Some(peaks[1] * cons_freq_scale),
                                bw1: Some(bw[0] * cons_freq_scale),
                                bw2: Some(bw[1] * cons_freq_scale),
                                hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                                soft_lp_hz: spec.soft_lp_hz.map(|v| v * cons_freq_scale),
                                step_mix: Some(spec.step_mix.unwrap_or(0.20)),
                                burst_peak_mul: spec.burst_peak_mul,
                                amp_rel: Some(burst_amp),
                                attack_ms: Some(0.65),
                                ..Default::default()
                            });

                            landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                            events_gt.push(GroundTruthEvent {
                                t: t_cl_start,
                                kind: "浊音起振".to_string(),
                                label: format!("{phone_label} 浊声杠起振"),
                            });
                            events_gt.push(GroundTruthEvent {
                                t: t_rel,
                                kind: "除阻".to_string(),
                                label: format!("{phone_label} 浊塞音除阻"),
                            });

                            add_phone(
                                &mut phones_gt,
                                t_cl_start,
                                t_voi,
                                phone_label,
                                "voiced_stop",
                            );
                            target_guide_segments.push(TargetGuideSegment {
                                label: phone_label.to_string(),
                                pinyin_part: tok.cons.clone(),
                                role: "initial".to_string(),
                                hint: "低频浊声杠（Voice Bar）→ 除阻入元音".to_string(),
                            });

                            t_syl_start = t_cl_start;
                            t_voicing_onset = t_voi;
                            cons_consumed_in_mora = vot_dur + scale_cons_dur(cl_base) * 0.55;
                            onset_f0_micro = if post_silence_voiced { 0.996 } else { 0.974 };
                        }
                    }
                    JapaneseConsonantType::AffricateVoiceless => {
                        let closure_sec = spec.closure_sec.unwrap_or(0.034);
                        let fric_sec = spec.fric_sec.unwrap_or(0.052);
                        let asp_sec = spec.asp_sec.unwrap_or(0.006);
                        let ah_level = spec.ah_level.unwrap_or(0.20);
                        let pop_bp = spec.pop_bp.unwrap_or([2900.0, 7000.0]);
                        let pop_amp = spec.pop_amp.unwrap_or(0.11);
                        let bp = spec.bp.unwrap_or([3450.0, 9800.0]);
                        let zero_hz = spec.zero_hz.unwrap_or(2480.0);
                        let peaks = spec.peaks.unwrap_or([4980.0, 7120.0]);
                        let bw = spec.bw.unwrap_or([880.0, 1280.0]);
                        let jet_low = spec.jet_low.unwrap_or(4200.0);
                        let soft_lp_hz = spec.soft_lp_hz.unwrap_or(10400.0);
                        let fric_amp = spec.fric_amp.unwrap_or(0.30);

                        let single_cl = scale_cons_dur(
                            closure_sec * if prev_was_devoiced { 0.85 } else { 1.0 },
                        )
                        .max(0.015);
                        let cl_dur = if tok.geminate {
                            base_mora * 0.85 + single_cl * 0.72
                        } else {
                            single_cl
                        };
                        let fric_dur = (scale_cons_dur(fric_sec * medial_cons_scale)
                            + vot_bias_sec * 0.5)
                            .max(0.022);
                        let asp_dur = (scale_cons_dur(if tok.geminate { 0.004 } else { asp_sec })
                            + vot_bias_sec * 0.4)
                            .max(0.004);

                        let t_cl_start = cursor;
                        let t_rel = t_cl_start + cl_dur;
                        let t_fric_end = t_rel + fric_dur;
                        let t_voi = t_fric_end + asp_dur;
                        handoff_vowel_frac = 0.50;

                        if tok.devoiced {
                            planned_devoiced_vowel_dur = if !has_next_in_phrase {
                                (0.056 / speed).max(scale_dur(0.054))
                            } else if next_has_geminate {
                                (0.046 / speed).max(scale_dur(0.044))
                            } else {
                                (0.040 / speed).max(scale_dur(0.038))
                            };
                        }

                        stop_closures.push(StopClosureInterval {
                            start: t_cl_start,
                            end: t_rel,
                            ..Default::default()
                        });
                        if tok.geminate || prev_ended_voiced {
                            events_gt.push(GroundTruthEvent {
                                t: t_cl_start,
                                kind: "闭塞起".to_string(),
                                label: if tok.geminate {
                                    format!("っ{phone_label} 促音闭塞起")
                                } else {
                                    format!("{phone_label} 闭塞起")
                                },
                            });
                        }

                        kb.push(
                            t_cl_start + 0.002,
                            KnotProps {
                                f0: Some(if prev_ended_voiced {
                                    0.55 * prev_end_f0 + 0.45 * f0_onset
                                } else {
                                    f0_onset
                                }),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.18)
                                } else {
                                    blend_formants(locus_form, target_v_form, 0.04)
                                },
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_cl_start + cl_dur * 0.50,
                            KnotProps {
                                f0: Some(f0_onset * 1.012),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: locus_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_rel - 0.002,
                            KnotProps {
                                f0: Some(f0_onset * 1.022),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.13),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: blend_formants(locus_form, target_v_form, 0.14),
                                ..Default::default()
                            },
                        );

                        if tok.devoiced {
                            kb.push(
                                t_rel + fric_dur * 0.45,
                                KnotProps {
                                    f0: Some(f0_onset * 1.022),
                                    av: Some(0.0),
                                    ah: Some(ah_level * 0.65),
                                    rd: Some(base_rd + 0.13),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(locus_form, target_v_form, 0.28),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_fric_end,
                                KnotProps {
                                    f0: Some(f0_onset * 1.022),
                                    av: Some(0.0),
                                    ah: Some(ah_level),
                                    rd: Some(base_rd + 0.13),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(locus_form, target_v_form, 0.40),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_voi - 0.002,
                                KnotProps {
                                    f0: Some(f0_onset * 1.018),
                                    av: Some(0.0),
                                    ah: Some(0.20),
                                    rd: Some(base_rd + 0.12),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(locus_form, target_v_form, 0.50),
                                    ..Default::default()
                                },
                            );
                        } else {
                            let t_aff_mid = (t_voi - 0.0085).min(t_rel + fric_dur * 0.40);
                            kb.push(
                                t_aff_mid,
                                KnotProps {
                                    f0: Some(f0_onset * 1.022),
                                    av: Some(0.0),
                                    ah: Some(ah_level * 0.50),
                                    rd: Some(base_rd + 0.13),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(locus_form, target_v_form, 0.28),
                                    ..Default::default()
                                },
                            );
                            let t_aff_ah_zero =
                                (t_voi - 0.0062).min((t_aff_mid + 0.0015).max(t_voi - 0.0080));
                            kb.push(
                                t_aff_ah_zero,
                                KnotProps {
                                    f0: Some(f0_onset * 1.020),
                                    av: Some(av_peak * db_to_gain(-28.0)),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.11),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid),
                                    bw2: Some(open_glot_bw2_mid),
                                    formants: blend_formants(locus_form, target_v_form, 0.42),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_voi - 0.0018,
                                KnotProps {
                                    f0: Some(f0_onset * 1.018),
                                    av: Some(av_peak * db_to_gain(-26.5)),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.095),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid * 0.88),
                                    bw2: Some(open_glot_bw2_mid * 0.90),
                                    formants: blend_formants(locus_form, target_v_form, 0.50),
                                    ..Default::default()
                                },
                            );
                        }

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + (fric_dur * 0.35).min(0.004),
                            kind: Some("burst".to_string()),
                            bp_low: Some(pop_bp[0] * cons_freq_scale),
                            bp_high: Some(pop_bp[1] * cons_freq_scale),
                            peak1: Some(pop_bp[0] * 1.35 * cons_freq_scale),
                            peak2: Some(pop_bp[1] * 0.88 * cons_freq_scale),
                            bw1: Some(480.0 * cons_freq_scale),
                            bw2: Some(820.0 * cons_freq_scale),
                            hp_stages: Some(2),
                            soft_lp_hz: Some(pop_bp[1] * 1.08 * cons_freq_scale),
                            step_mix: Some(0.30),
                            amp_rel: Some(
                                pop_amp
                                    * (if tok.geminate {
                                        1.15
                                    } else if tok.devoiced {
                                        1.28
                                    } else {
                                        1.0
                                    })
                                    * high_speed_obstr_boost,
                            ),
                            attack_ms: Some(0.65),
                            ..Default::default()
                        });

                        let aff_end = if tok.devoiced {
                            t_voi + planned_devoiced_vowel_dur
                                - if has_next_in_phrase { 0.0065 } else { 0.003 }
                        } else {
                            t_voi + 0.004
                        };
                        let pal_lip_shift =
                            if tok.cons == "tɕ" && matches!(tok.vowel.as_str(), "u" | "o") {
                                0.92
                            } else {
                                1.0
                            };
                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: aff_end,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_asp".to_string()),
                            hold_frac: Some(if tok.devoiced { 0.56 } else { 0.50 }),
                            bp_low: Some(bp[0] * pal_lip_shift * cons_freq_scale),
                            bp_high: Some(bp[1] * pal_lip_shift * cons_freq_scale),
                            zero_hz: Some(zero_hz * pal_lip_shift * cons_freq_scale),
                            peak1: Some(peaks[0] * pal_lip_shift * cons_freq_scale),
                            peak2: Some(peaks[1] * pal_lip_shift * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: Some(jet_low * pal_lip_shift * cons_freq_scale),
                            jet_shelf_db: Some(spec.jet_shelf_db.unwrap_or(3.0) + 0.7 * fast_ratio),
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: spec.hp_stages,
                            lp_stages: spec.lp_stages,
                            soft_lp_hz: Some(soft_lp_hz * pal_lip_shift * cons_freq_scale),
                            amp_rel: Some(
                                (fric_amp
                                    * (if tok.geminate {
                                        1.10
                                    } else if tok.devoiced {
                                        1.42
                                    } else {
                                        1.0
                                    })
                                    * high_speed_obstr_boost)
                                    .min(0.46),
                            ),
                            attack_ms: Some(0.85),
                            end_floor: Some(if tok.devoiced { 0.22 } else { 0.20 }),
                            ..Default::default()
                        });

                        landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                        events_gt.push(GroundTruthEvent {
                            t: t_rel,
                            kind: "除阻".to_string(),
                            label: format!("{phone_label} 塞擦除阻"),
                        });
                        events_gt.push(GroundTruthEvent {
                            t: t_voi,
                            kind: "摩擦结束".to_string(),
                            label: format!("{phone_label} 摩擦结束"),
                        });

                        add_phone(
                            &mut phones_gt,
                            t_rel,
                            t_voi,
                            phone_label,
                            "affricate_release",
                        );
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: slice_except_last_char(&tok.romaji),
                            role: "initial".to_string(),
                            hint: "塞擦除阻冲直条 → 清脆龈腭/齿龈咝音摩擦段".to_string(),
                        });

                        t_syl_start = if tok.geminate { t_cl_start } else { t_rel };
                        t_voicing_onset = t_voi;
                        cons_consumed_in_mora = (t_voi - t_rel) * 0.78
                            + if tok.is_phrase_initial {
                                0.0
                            } else {
                                single_cl * 0.52
                            };
                        onset_f0_micro = 1.024;
                    }
                    JapaneseConsonantType::AffricateVoiced => {
                        let closure_sec = spec.closure_sec.unwrap_or(0.022);
                        let fric_sec = spec.fric_sec.unwrap_or(0.050);
                        let voice_bar_av = spec.voice_bar_av.unwrap_or(0.46);
                        let voiced_stop_val = spec.voiced_stop.unwrap_or(0.74);
                        let bp = spec.bp.unwrap_or([3350.0, 9450.0]);
                        let zero_hz = spec.zero_hz.unwrap_or(2420.0);
                        let peaks = spec.peaks.unwrap_or([4580.0, 6620.0]);
                        let bw = spec.bw.unwrap_or([840.0, 1220.0]);
                        let jet_low = spec.jet_low.unwrap_or(3980.0);
                        let soft_lp_hz = spec.soft_lp_hz.unwrap_or(9800.0);
                        let fric_amp = spec.fric_amp.unwrap_or(0.27);
                        let is_alveolar_dz = tok.cons == "dz";

                        let is_strong_affricate =
                            !prev_ended_voiced || prev_was_moraic_n || tok.geminate;
                        let is_lenited_medial = !is_strong_affricate;
                        let cl_dur = if is_lenited_medial {
                            scale_cons_dur(0.010)
                        } else if tok.geminate {
                            base_mora * 0.85 + scale_cons_dur(closure_sec)
                        } else {
                            scale_cons_dur(closure_sec).max(0.011)
                        };
                        let fric_dur =
                            scale_cons_dur(fric_sec * if is_lenited_medial { 0.92 } else { 1.0 })
                                .max(0.018);
                        let t_cl_start = cursor;
                        let t_rel = t_cl_start + cl_dur;
                        let t_voi = t_rel + fric_dur;
                        handoff_vowel_frac = 0.42;

                        if is_strong_affricate {
                            stop_closures.push(StopClosureInterval {
                                start: t_cl_start,
                                end: t_rel,
                                ..Default::default()
                            });
                        }
                        let post_silence_aff = !prev_ended_voiced && !has_prev_in_phrase;
                        let start_aff_f0_mul = if post_silence_aff { 0.988 } else { 0.96 };
                        if !prev_ended_voiced {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_cl_start,
                                f0_onset * start_aff_f0_mul,
                                locus_form,
                                Some(tc_onset.tilt_db + 0.6),
                            );
                        }
                        kb.push(
                            t_cl_start + (cl_dur * 0.30).min(0.0035),
                            KnotProps {
                                f0: Some(if prev_ended_voiced {
                                    0.48 * prev_end_f0 + 0.52 * (f0_onset * 0.97)
                                } else {
                                    f0_onset * start_aff_f0_mul
                                }),
                                av: Some(if is_lenited_medial {
                                    0.44
                                } else {
                                    voice_bar_av
                                }),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(tc_onset.tilt_db + 0.6),
                                w_nas: Some(0.0),
                                voiced_stop: Some(if is_lenited_medial {
                                    0.20
                                } else {
                                    voiced_stop_val
                                }),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.36)
                                } else {
                                    locus_form
                                },
                                ..Default::default()
                            },
                        );
                        if is_strong_affricate && cl_dur >= 0.012 {
                            kb.push(
                                t_rel - 0.0015,
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_aff { 0.992 } else { 0.972 },
                                    ),
                                    av: Some(voice_bar_av * 0.96),
                                    rd: Some(base_rd + 0.04),
                                    tilt_db: Some(tc_onset.tilt_db + 0.5),
                                    w_nas: Some(0.0),
                                    voiced_stop: Some(voiced_stop_val * 0.92),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                        }
                        kb.push(
                            t_rel + fric_dur * 0.48,
                            KnotProps {
                                f0: Some(f0_onset * if post_silence_aff { 0.995 } else { 0.980 }),
                                av: Some(voice_bar_av * 1.06),
                                rd: Some(base_rd + 0.048),
                                tilt_db: Some(tc_onset.tilt_db + 0.3),
                                w_nas: Some(0.0),
                                voiced_stop: Some(if is_strong_affricate { 0.12 } else { 0.0 }),
                                bw1: Some(bw_base[0] + 30.0),
                                bw2: Some(bw_base[1] + 40.0),
                                formants: blend_formants(locus_form, target_v_form, 0.24),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_voi - 0.002,
                            KnotProps {
                                f0: Some(f0_onset * if post_silence_aff { 0.998 } else { 0.988 }),
                                av: Some(0.68),
                                rd: Some(base_rd + 0.032),
                                tilt_db: Some(tc_onset.tilt_db),
                                w_nas: Some(0.0),
                                voiced_stop: Some(0.0),
                                formants: blend_formants(locus_form, target_v_form, 0.42),
                                ..Default::default()
                            },
                        );

                        if is_strong_affricate {
                            let pop_bp = spec.pop_bp.unwrap_or(if is_alveolar_dz {
                                [3200.0, 7600.0]
                            } else {
                                [2600.0, 6800.0]
                            });
                            consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + (fric_dur * 0.32).min(0.004),
                                kind: Some("burst".to_string()),
                                bp_low: Some(pop_bp[0] * cons_freq_scale),
                                bp_high: Some(pop_bp[1] * cons_freq_scale),
                                peak1: Some(peaks[0] * 0.90 * cons_freq_scale),
                                peak2: Some(peaks[1] * 0.92 * cons_freq_scale),
                                bw1: Some(520.0 * cons_freq_scale),
                                bw2: Some(860.0 * cons_freq_scale),
                                hp_stages: Some(2),
                                soft_lp_hz: Some(soft_lp_hz * cons_freq_scale),
                                step_mix: Some(0.24),
                                burst_peak_mul: Some(spec.burst_peak_mul.unwrap_or(1.22)),
                                amp_rel: Some(
                                    spec.pop_amp.unwrap_or(0.14) * (1.0 + 0.10 * fast_ratio),
                                ),
                                attack_ms: Some(0.65),
                                ..Default::default()
                            });
                        }

                        let dz_lip_shift =
                            if tok.cons == "dʑ" && matches!(tok.vowel.as_str(), "u" | "o") {
                                0.92
                            } else {
                                1.0
                            };
                        let peak1_hz = peaks[0] * dz_lip_shift * cons_freq_scale;
                        let peak2_hz = peaks[1] * dz_lip_shift * cons_freq_scale;
                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_voi + 0.003,
                            kind: Some(
                                (if is_lenited_medial {
                                    "fricative"
                                } else {
                                    "affricate"
                                })
                                .to_string(),
                            ),
                            use_jet_model: Some(true),
                            manner: Some(
                                (if is_lenited_medial {
                                    "fricative_sib"
                                } else {
                                    "affricate_asp"
                                })
                                .to_string(),
                            ),
                            hold_frac: Some(if is_strong_affricate { 0.56 } else { 0.50 }),
                            bp_low: Some(bp[0] * dz_lip_shift * cons_freq_scale),
                            bp_high: Some(bp[1] * dz_lip_shift * cons_freq_scale),
                            zero_hz: Some(zero_hz * dz_lip_shift * cons_freq_scale),
                            peak1: Some(peak1_hz),
                            peak2: Some(peak2_hz),
                            peak1_end: if is_strong_affricate {
                                Some(if is_alveolar_dz {
                                    peak1_hz * 0.96
                                } else {
                                    (2800.0 * cons_freq_scale).max(target_v_form[2])
                                })
                            } else {
                                None
                            },
                            peak2_end: if is_strong_affricate {
                                Some(peak2_hz * 0.95)
                            } else {
                                None
                            },
                            glide_start: if is_strong_affricate {
                                Some(0.52)
                            } else {
                                None
                            },
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: Some(jet_low * cons_freq_scale),
                            jet_shelf_db: spec.jet_shelf_db,
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: spec.hp_stages,
                            lp_stages: spec.lp_stages,
                            soft_lp_hz: Some(soft_lp_hz * cons_freq_scale),
                            voice_mod: spec.voice_mod,
                            amp_rel: Some(
                                (fric_amp
                                    * (if is_strong_affricate { 1.04 } else { 0.90 })
                                    * (1.0 + 0.10 * fast_ratio))
                                    .min(0.34),
                            ),
                            attack_ms: Some(if is_lenited_medial { 12.0 } else { 1.1 }),
                            release_ms: Some(16.0),
                            end_floor: if is_strong_affricate {
                                Some(0.22)
                            } else {
                                None
                            },
                            ..Default::default()
                        });

                        landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                        events_gt.push(GroundTruthEvent {
                            t: t_cl_start,
                            kind: "浊音起振".to_string(),
                            label: format!("{phone_label} 浊塞擦起振"),
                        });
                        events_gt.push(GroundTruthEvent {
                            t: t_voi,
                            kind: "摩擦结束".to_string(),
                            label: format!("{phone_label} 浊擦除阻"),
                        });

                        add_phone(
                            &mut phones_gt,
                            t_cl_start,
                            t_voi,
                            phone_label,
                            "voiced_affricate",
                        );
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: slice_except_last_char(&tok.romaji),
                            role: "initial".to_string(),
                            hint: "低频浊音与高频咝音同步叠加段".to_string(),
                        });

                        t_syl_start = t_cl_start;
                        t_voicing_onset = t_voi;
                        cons_consumed_in_mora = (t_voi - t_cl_start) * 0.65;
                        onset_f0_micro = if post_silence_aff { 0.996 } else { 0.982 };
                    }
                    JapaneseConsonantType::FricativeVoiced => {
                        let fric_sec = spec.fric_sec.unwrap_or(0.062);
                        let bp = spec.bp.unwrap_or([920.0, 4950.0]);
                        let peaks = spec.peaks.unwrap_or([1520.0, 3320.0]);
                        let bw = spec.bw.unwrap_or([1020.0, 1680.0]);
                        let soft_lp_hz = spec.soft_lp_hz.unwrap_or(5150.0);
                        let fric_amp = spec.fric_amp.unwrap_or(0.087);
                        let v_bar_av = spec.voice_bar_av.unwrap_or(0.48);
                        let v_stop_amt = spec.voiced_stop.unwrap_or(0.32);

                        let single_fric = scale_cons_dur(fric_sec * medial_cons_scale).max(0.020);
                        let fric_dur = if tok.geminate {
                            base_mora * 0.78 + single_fric * 0.85
                        } else {
                            single_fric
                        };
                        let t_start = cursor;
                        let t_end = t_start + fric_dur;
                        let disp_label = if tok.geminate {
                            format!("{phone_label}ː")
                        } else {
                            phone_label.to_string()
                        };
                        handoff_vowel_frac = 0.40;

                        let post_silence_v = !prev_ended_voiced && !has_prev_in_phrase;
                        let v_start_f0_mul = if post_silence_v { 0.990 } else { 0.972 };
                        if !prev_ended_voiced {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_start,
                                f0_onset * v_start_f0_mul,
                                locus_form,
                                Some(tc_onset.tilt_db + 0.8),
                            );
                        }

                        kb.push(
                            t_start + (fric_dur * 0.18).min(0.004),
                            KnotProps {
                                f0: Some(if prev_ended_voiced {
                                    0.52 * prev_end_f0 + 0.48 * (f0_onset * 0.98)
                                } else {
                                    f0_onset * v_start_f0_mul
                                }),
                                av: Some(if prev_ended_voiced {
                                    0.45 * prev_end_av + 0.55 * v_bar_av
                                } else {
                                    v_bar_av
                                }),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.045),
                                tilt_db: Some(tc_onset.tilt_db + 0.8),
                                w_nas: Some(0.0),
                                voiced_stop: Some(v_stop_amt),
                                bw1: Some(bw_base[0] + 42.0),
                                bw2: Some(bw_base[1] + 52.0),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.30)
                                } else {
                                    locus_form
                                },
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_start + fric_dur * 0.55,
                            KnotProps {
                                f0: Some(f0_onset * if post_silence_v { 0.995 } else { 0.984 }),
                                av: Some(v_bar_av * 1.10),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.040),
                                tilt_db: Some(tc_onset.tilt_db + 0.4),
                                w_nas: Some(0.0),
                                voiced_stop: Some(v_stop_amt * 0.72),
                                bw1: Some(bw_base[0] + 34.0),
                                bw2: Some(bw_base[1] + 44.0),
                                formants: blend_formants(locus_form, target_v_form, 0.22),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - 0.002,
                            KnotProps {
                                f0: Some(f0_onset * if post_silence_v { 0.998 } else { 0.992 }),
                                av: Some(0.68),
                                ah: Some(0.0),
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tc_onset.tilt_db),
                                w_nas: Some(0.0),
                                voiced_stop: Some(0.0),
                                formants: blend_formants(
                                    locus_form,
                                    target_v_form,
                                    handoff_vowel_frac,
                                ),
                                ..Default::default()
                            },
                        );

                        consonants.push(ConsonantDescriptor {
                            start: t_start,
                            end: t_end + 0.003,
                            kind: Some("fricative".to_string()),
                            use_jet_model: Some(false),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: Some(spec.jet_low.unwrap_or(1120.0) * cons_freq_scale),
                            jet_shelf_db: spec.jet_shelf_db,
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                            lp_stages: Some(spec.lp_stages.unwrap_or(2)),
                            soft_lp_hz: Some(soft_lp_hz * cons_freq_scale),
                            voice_mod: Some(spec.voice_mod.unwrap_or(0.82)),
                            amp_rel: Some(
                                fric_amp
                                    * (if tok.geminate { 1.08 } else { 1.0 })
                                    * (1.0 + 0.10 * fast_ratio),
                            ),
                            attack_ms: Some(if prev_ended_voiced {
                                12.0
                            } else {
                                spec.attack_ms.unwrap_or(15.0)
                            }),
                            release_ms: Some(14.0),
                            ..Default::default()
                        });

                        landmarks.extend_from_slice(&[t_start, t_end]);
                        events_gt.push(GroundTruthEvent {
                            t: t_start,
                            kind: "浊音起振".to_string(),
                            label: format!("{disp_label} 唇齿浊擦起振"),
                        });
                        events_gt.push(GroundTruthEvent {
                            t: t_end,
                            kind: "摩擦结束".to_string(),
                            label: format!("{disp_label} 唇齿浊擦结束"),
                        });
                        add_phone(
                            &mut phones_gt,
                            t_start,
                            t_end,
                            &disp_label,
                            "voiced_fricative",
                        );
                        target_guide_segments.push(TargetGuideSegment {
                            label: disp_label,
                            pinyin_part: "v".to_string(),
                            role: "initial".to_string(),
                            hint: "声带周期振动叠加柔和宽带唇齿湍流 [v] → 平滑进入元音".to_string(),
                        });

                        t_syl_start = t_start;
                        t_voicing_onset = t_end;
                        cons_consumed_in_mora =
                            single_fric * if tok.is_phrase_initial { 0.48 } else { 0.65 };
                        onset_f0_micro = if post_silence_v { 0.998 } else { 0.990 };
                    }
                    JapaneseConsonantType::FricativeSib
                    | JapaneseConsonantType::FricativePalatal
                    | JapaneseConsonantType::FricativeBilabial
                    | JapaneseConsonantType::FricativeGlottal => {
                        let fric_sec = spec.fric_sec.unwrap_or(0.076);
                        let bp = spec.bp.unwrap_or([900.0, 4400.0]);
                        let peaks = spec.peaks.unwrap_or([1550.0, 2900.0]);
                        let bw = spec.bw.unwrap_or([600.0, 1000.0]);
                        let soft_lp_hz = spec.soft_lp_hz.unwrap_or(4600.0);
                        let fric_amp = spec.fric_amp.unwrap_or(0.14);

                        let is_final_devoiced_su = tok.devoiced && !has_next_in_phrase;
                        let is_weak_devoiced_fric = tok.devoiced
                            && matches!(
                                spec.kind,
                                JapaneseConsonantType::FricativeBilabial
                                    | JapaneseConsonantType::FricativePalatal
                            );
                        let single_fric = (if tok.devoiced {
                            scale_cons_dur(if is_final_devoiced_su {
                                0.068
                            } else if is_weak_devoiced_fric {
                                (fric_sec * 1.02).max(0.064)
                            } else {
                                fric_sec * 0.86
                            })
                        } else {
                            scale_cons_dur(fric_sec * medial_cons_scale)
                        })
                        .max(0.022);
                        let fric_dur = if tok.geminate {
                            single_fric * 2.08
                        } else {
                            single_fric
                        };
                        let t_start = cursor;
                        let t_end = t_start + fric_dur;
                        let disp_label = if tok.geminate {
                            format!("{phone_label}ː")
                        } else {
                            phone_label.to_string()
                        };

                        if tok.devoiced {
                            planned_devoiced_vowel_dur = if is_final_devoiced_su {
                                (0.068 / speed).max(scale_dur(0.074))
                            } else {
                                (0.036 / speed).max(scale_dur(0.038))
                            };
                        }

                        let fric_anchor_form: FormantQuad =
                            if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                if has_prev_in_phrase {
                                    blend_formants(prev_formants, main_v_form, 0.25)
                                } else {
                                    blend_formants(get_vowel_formants("a", true), main_v_form, 0.72)
                                }
                            } else {
                                locus_form
                            };
                        custom_onset_start_form = Some(fric_anchor_form);
                        let fric_handoff_frac =
                            if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                0.84
                            } else {
                                0.52
                            };
                        handoff_vowel_frac = fric_handoff_frac;

                        if !prev_ended_voiced {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_start,
                                f0_onset,
                                fric_anchor_form,
                                Some(tc_onset.tilt_db),
                            );
                        }

                        let is_voiced_medial_h = spec.kind
                            == JapaneseConsonantType::FricativeGlottal
                            && prev_ended_voiced
                            && !tok.geminate
                            && !tok.devoiced;
                        kb.push(
                            t_start + 0.0058,
                            KnotProps {
                                f0: Some(if prev_ended_voiced {
                                    0.60 * prev_end_f0 + 0.40 * f0_onset
                                } else {
                                    f0_onset
                                }),
                                av: Some(if is_voiced_medial_h { 0.34 } else { 0.0 }),
                                ah: Some(if is_voiced_medial_h { 0.16 } else { 0.0 }),
                                rd: Some(base_rd + if is_voiced_medial_h { 0.16 } else { 0.12 }),
                                tilt_db: Some(
                                    tc_onset.tilt_db + if is_voiced_medial_h { 1.2 } else { 0.0 },
                                ),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                    fric_anchor_form
                                } else if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.26)
                                } else {
                                    blend_formants(locus_form, target_v_form, 0.06)
                                },
                                ..Default::default()
                            },
                        );

                        let raw_ah_mid = if spec.kind == JapaneseConsonantType::FricativeSib {
                            if tok.devoiced {
                                if is_final_devoiced_su {
                                    0.16
                                } else {
                                    0.12
                                }
                            } else {
                                0.035
                            }
                        } else {
                            spec.ah_level.unwrap_or(0.16)
                                * if !tok.is_phrase_initial && !tok.geminate {
                                    0.84
                                } else {
                                    1.0
                                }
                        };

                        if tok.devoiced {
                            kb.push(
                                t_start + (fric_dur * 0.26).max(0.0085),
                                KnotProps {
                                    f0: Some(f0_onset * 1.008),
                                    av: Some(0.0),
                                    ah: Some(raw_ah_mid * 0.74),
                                    rd: Some(base_rd + 0.13),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(fric_anchor_form, target_v_form, 0.18),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + (fric_dur * 0.58).max(0.012),
                                KnotProps {
                                    f0: Some(f0_onset * 1.015),
                                    av: Some(0.0),
                                    ah: Some(raw_ah_mid),
                                    rd: Some(base_rd + 0.13),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(fric_anchor_form, target_v_form, 0.36),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_end - 0.0025,
                                KnotProps {
                                    f0: Some(f0_onset * 1.018),
                                    av: Some(0.0),
                                    ah: Some(if is_final_devoiced_su { 0.22 } else { 0.17 }),
                                    rd: Some(base_rd + 0.12),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(fric_anchor_form, target_v_form, 0.54),
                                    ..Default::default()
                                },
                            );
                        } else {
                            let t_fric_mid1 =
                                (t_end - 0.0092).min(t_start + (fric_dur * 0.34).max(0.0082));
                            kb.push(
                                t_fric_mid1,
                                KnotProps {
                                    f0: Some(f0_onset * 1.010),
                                    av: Some(if is_voiced_medial_h { 0.28 } else { 0.0 }),
                                    ah: Some(raw_ah_mid),
                                    rd: Some(
                                        base_rd + if is_voiced_medial_h { 0.17 } else { 0.13 },
                                    ),
                                    tilt_db: Some(
                                        tc_onset.tilt_db
                                            + if is_voiced_medial_h { 1.4 } else { 0.0 },
                                    ),
                                    bw1: Some(open_glot_bw1_full),
                                    bw2: Some(open_glot_bw2_full),
                                    formants: blend_formants(
                                        fric_anchor_form,
                                        target_v_form,
                                        fric_handoff_frac * 0.42,
                                    ),
                                    ..Default::default()
                                },
                            );
                            let t_fric_mid2 = (t_end - 0.0076)
                                .min((t_start + fric_dur * 0.60).max(t_end - 0.014));
                            if t_fric_mid2 > t_fric_mid1 + 0.0012 {
                                kb.push(
                                    t_fric_mid2,
                                    KnotProps {
                                        f0: Some(f0_onset * 1.015),
                                        av: Some(if is_voiced_medial_h { 0.36 } else { 0.0 }),
                                        ah: Some(raw_ah_mid * 0.32),
                                        rd: Some(
                                            base_rd + if is_voiced_medial_h { 0.14 } else { 0.12 },
                                        ),
                                        tilt_db: Some(
                                            tc_onset.tilt_db
                                                + if is_voiced_medial_h { 0.8 } else { 0.0 },
                                        ),
                                        bw1: Some(open_glot_bw1_mid),
                                        bw2: Some(open_glot_bw2_mid),
                                        formants: blend_formants(
                                            fric_anchor_form,
                                            target_v_form,
                                            fric_handoff_frac * 0.72,
                                        ),
                                        ..Default::default()
                                    },
                                );
                            }
                            let t_fric_ah_zero =
                                (t_end - 0.0062).min((t_fric_mid1 + 0.0015).max(t_end - 0.0080));
                            kb.push(
                                t_fric_ah_zero,
                                KnotProps {
                                    f0: Some(f0_onset * 1.017),
                                    av: Some(if is_voiced_medial_h {
                                        0.48
                                    } else {
                                        av_peak * db_to_gain(-28.0)
                                    }),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.11),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid),
                                    bw2: Some(open_glot_bw2_mid),
                                    formants: blend_formants(
                                        fric_anchor_form,
                                        target_v_form,
                                        fric_handoff_frac * 0.88,
                                    ),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_end - 0.0018,
                                KnotProps {
                                    f0: Some(f0_onset * 1.018),
                                    av: Some(if is_voiced_medial_h {
                                        0.62
                                    } else {
                                        av_peak * db_to_gain(-26.5)
                                    }),
                                    ah: Some(0.0),
                                    rd: Some(base_rd + 0.095),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid * 0.88),
                                    bw2: Some(open_glot_bw2_mid * 0.90),
                                    formants: blend_formants(
                                        fric_anchor_form,
                                        target_v_form,
                                        fric_handoff_frac,
                                    ),
                                    ..Default::default()
                                },
                            );
                        }

                        let use_jet = matches!(
                            spec.kind,
                            JapaneseConsonantType::FricativeSib
                                | JapaneseConsonantType::FricativePalatal
                        );
                        let su_shift = if tok.cons == "s" && tok.vowel == "u" {
                            0.90
                        } else if tok.cons == "ɕ" && matches!(tok.vowel.as_str(), "u" | "o") {
                            0.92
                        } else {
                            1.0
                        };

                        let fric_sound_end = if tok.devoiced {
                            t_end + planned_devoiced_vowel_dur
                                - if is_final_devoiced_su {
                                    0.002
                                } else if has_next_in_phrase {
                                    0.0065
                                } else {
                                    0.003
                                }
                        } else if spec.kind == JapaneseConsonantType::FricativeGlottal {
                            t_end - 0.003
                        } else if spec.kind == JapaneseConsonantType::FricativeSib {
                            t_end + 0.0045
                        } else {
                            t_end
                        };
                        let eff_release_ms = if is_final_devoiced_su {
                            68.0
                        } else if tok.devoiced {
                            24.0
                        } else {
                            16.0
                        };
                        let devoiced_fric_boost = if is_weak_devoiced_fric {
                            if spec.kind == JapaneseConsonantType::FricativeBilabial {
                                2.35
                            } else {
                                2.05
                            }
                        } else if tok.devoiced && tok.is_phrase_initial {
                            1.32
                        } else {
                            1.0
                        };
                        let speed_fric_clarity = if use_jet {
                            high_speed_obstr_boost
                        } else {
                            1.0 + 0.08 * fast_ratio
                        };
                        let eff_amp_rel = (if is_final_devoiced_su {
                            fric_amp * 0.92
                        } else {
                            fric_amp
                                * if tok.geminate {
                                    1.06
                                } else {
                                    devoiced_fric_boost
                                }
                        }) * speed_fric_clarity;

                        let attack_ms_val = if is_weak_devoiced_fric {
                            11.0
                        } else if is_final_devoiced_su {
                            18.0
                        } else if tok.geminate {
                            20.0
                        } else {
                            ((spec.attack_ms.unwrap_or(22.0) * cons_speed_mul).round()).max(10.0)
                        };

                        consonants.push(ConsonantDescriptor {
                            start: t_start,
                            end: fric_sound_end,
                            kind: Some("fricative".to_string()),
                            use_jet_model: Some(use_jet),
                            manner: if use_jet {
                                Some("fricative_sib".to_string())
                            } else {
                                None
                            },
                            bp_low: Some(bp[0] * su_shift * cons_freq_scale),
                            bp_high: Some(bp[1] * su_shift * cons_freq_scale),
                            zero_hz: spec.zero_hz.map(|z| z * su_shift * cons_freq_scale),
                            peak1: Some(peaks[0] * su_shift * cons_freq_scale),
                            peak2: Some(peaks[1] * su_shift * cons_freq_scale),
                            peak1_end: if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                Some(main_v_form[1])
                            } else {
                                None
                            },
                            peak2_end: if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                Some(main_v_form[2])
                            } else {
                                None
                            },
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: spec.jet_low.map(|jl| jl * su_shift * cons_freq_scale),
                            jet_shelf_db: spec
                                .jet_shelf_db
                                .map(|js| js + if use_jet { 0.7 * fast_ratio } else { 0.0 }),
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                            lp_stages: Some(spec.lp_stages.unwrap_or(2)),
                            soft_lp_hz: Some(soft_lp_hz * su_shift * cons_freq_scale),
                            amp_rel: Some(eff_amp_rel),
                            attack_ms: Some(attack_ms_val),
                            release_ms: Some(eff_release_ms),
                            ..Default::default()
                        });

                        landmarks.extend_from_slice(&[t_start, t_end]);
                        events_gt.push(GroundTruthEvent {
                            t: t_end,
                            kind: "摩擦结束".to_string(),
                            label: format!("{disp_label} 摩擦结束"),
                        });
                        add_phone(&mut phones_gt, t_start, t_end, &disp_label, "fricative");
                        let p_part = {
                            let s = slice_except_last_char(&tok.romaji);
                            if s.is_empty() {
                                "h".to_string()
                            } else {
                                s
                            }
                        };
                        target_guide_segments.push(TargetGuideSegment {
                            label: disp_label,
                            pinyin_part: p_part,
                            role: "initial".to_string(),
                            hint: match spec.kind {
                                JapaneseConsonantType::FricativeBilabial => {
                                    "柔和宽带双唇气流 [ɸ] → 元音起振".to_string()
                                }
                                JapaneseConsonantType::FricativePalatal => {
                                    "硬腭清擦音 [ç] → 元音起振".to_string()
                                }
                                _ => "清擦音湍流结束 → 元音周期起振".to_string(),
                            },
                        });

                        t_syl_start = t_start;
                        t_voicing_onset = t_end;
                        cons_consumed_in_mora = single_fric
                            * if spec.kind == JapaneseConsonantType::FricativeGlottal {
                                if tok.is_phrase_initial {
                                    0.92
                                } else {
                                    0.86
                                }
                            } else if tok.is_phrase_initial {
                                0.78
                            } else {
                                0.76
                            };
                        onset_f0_micro = 1.018;
                    }
                    JapaneseConsonantType::Nasal => {
                        let hold_sec = spec.hold_sec.unwrap_or(0.060);
                        let hold_av = clamp(
                            spec.hold_av.unwrap_or(0.80) * syl_subg_mid.gain_mul,
                            0.74,
                            0.86,
                        );
                        let w_nas = spec.w_nas.unwrap_or(0.94);
                        let nas_zero_hz = spec.nas_zero_hz.unwrap_or(1780.0);

                        let single_hold = scale_cons_dur(hold_sec * medial_cons_scale).max(0.024);
                        let hold_dur = if tok.geminate {
                            single_hold + base_mora * 0.85
                        } else {
                            single_hold
                        };
                        let t_start = cursor;
                        let t_end = t_start + hold_dur;
                        let nz = nas_zero_hz * cons_freq_scale;
                        handoff_vowel_frac = 0.24;
                        let nas_onset_tilt = clamp(tc_onset.tilt_db + 0.45, -2.2, 4.8);

                        if prev_ended_voiced {
                            // Keep abrupt <= 6 ms oral F1/F2 closure/release landmarks (anti-`[w]`),
                            // while preserving a rich sonorant nasal murmur (`hold_av ~ 0.80-0.82`,
                            // gentler `bw1 ~ 118` with damped `bw2/bw3`) so `/m, n/` never denasalize to `/b, d/`.
                            kb.push(
                                t_start + (hold_dur * 0.08).min(0.003),
                                KnotProps {
                                    f0: Some(0.55 * prev_end_f0 + 0.45 * (f0_onset * 0.988)),
                                    av: Some(hold_av),
                                    rd: Some(base_rd + 0.032),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(118.0),
                                    bw2: Some(220.0),
                                    bw3: Some(300.0),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + hold_dur * 0.50,
                                KnotProps {
                                    f0: Some(0.25 * prev_end_f0 + 0.75 * (f0_onset * 0.994)),
                                    av: Some(hold_av),
                                    rd: Some(base_rd + 0.032),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(118.0),
                                    bw2: Some(220.0),
                                    bw3: Some(300.0),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_end - 0.0035,
                                KnotProps {
                                    f0: Some(f0_onset * 0.998),
                                    av: Some((hold_av * 1.03).min(0.88)),
                                    rd: Some(base_rd + 0.025),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas * 0.90),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(114.0),
                                    bw2: Some(205.0),
                                    bw3: Some(280.0),
                                    formants: blend_formants(locus_form, target_v_form, 0.10),
                                    ..Default::default()
                                },
                            );
                            landmarks.push(t_start);
                        } else {
                            let post_silence_nas = !has_prev_in_phrase;
                            let n_f0_mul0 = if post_silence_nas { 0.994 } else { 0.975 };
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_start,
                                f0_onset * n_f0_mul0,
                                locus_form,
                                Some(nas_onset_tilt),
                            );
                            kb.push(
                                t_start - 0.002,
                                KnotProps {
                                    f0: Some(f0_onset * n_f0_mul0),
                                    av: Some(hold_av * db_to_gain(-27.0)),
                                    rd: Some(base_rd + 0.09),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas * 0.80),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(open_glot_bw1_mid * 0.88),
                                    bw2: Some(open_glot_bw2_mid * 0.90),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + (hold_dur * 0.14).min(0.004),
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_nas { 0.996 } else { 0.982 },
                                    ),
                                    av: Some(hold_av * db_to_gain(-8.5)),
                                    rd: Some(base_rd + 0.05),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(122.0),
                                    bw2: Some(220.0),
                                    bw3: Some(300.0),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            if hold_dur >= 0.026 {
                                kb.push(
                                    t_start + (hold_dur * 0.30).min(0.012),
                                    KnotProps {
                                        f0: Some(
                                            f0_onset * if post_silence_nas { 0.998 } else { 0.988 },
                                        ),
                                        av: Some(hold_av * db_to_gain(-1.2)),
                                        rd: Some(base_rd + 0.036),
                                        tilt_db: Some(nas_onset_tilt),
                                        w_nas: Some(w_nas),
                                        nas_zero_hz: Some(nz),
                                        nas_zero_direct: Some(true),
                                        bw1: Some(118.0),
                                        bw2: Some(220.0),
                                        bw3: Some(300.0),
                                        formants: locus_form,
                                        ..Default::default()
                                    },
                                );
                            }
                            kb.push(
                                t_start + hold_dur * 0.55,
                                KnotProps {
                                    f0: Some(
                                        f0_onset * if post_silence_nas { 0.999 } else { 0.993 },
                                    ),
                                    av: Some(hold_av),
                                    rd: Some(base_rd + 0.032),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(118.0),
                                    bw2: Some(220.0),
                                    bw3: Some(300.0),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_end - 0.0035,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some((hold_av * 1.03).min(0.88)),
                                    rd: Some(base_rd + 0.025),
                                    tilt_db: Some(nas_onset_tilt),
                                    w_nas: Some(w_nas * 0.90),
                                    nas_zero_hz: Some(nz),
                                    nas_zero_direct: Some(true),
                                    bw1: Some(114.0),
                                    bw2: Some(205.0),
                                    bw3: Some(280.0),
                                    formants: blend_formants(locus_form, target_v_form, 0.10),
                                    ..Default::default()
                                },
                            );
                            landmarks.push(t_start);
                        }

                        landmarks.push(t_end);
                        events_gt.push(GroundTruthEvent {
                            t: t_end,
                            kind: "浊音起振".to_string(),
                            label: format!("{phone_label} 鼻音释放"),
                        });
                        add_phone(
                            &mut phones_gt,
                            t_start,
                            t_end,
                            phone_label,
                            "sonorant_initial",
                        );
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: tok.cons.clone(),
                            role: "initial".to_string(),
                            hint: "鼻音共振杠 → 口腔释放能量跃升".to_string(),
                        });

                        t_syl_start = t_start;
                        t_voicing_onset = t_end;
                        cons_consumed_in_mora = hold_dur * 0.62;
                    }
                    JapaneseConsonantType::Tap => {
                        let tap_sec = spec.tap_sec.unwrap_or(0.023);
                        let bp = spec.bp.unwrap_or([2400.0, 6300.0]);
                        let peaks = spec.peaks.unwrap_or([3420.0, 4920.0]);
                        let bw = spec.bw.unwrap_or([560.0, 900.0]);
                        let soft_lp_hz = spec.soft_lp_hz.unwrap_or(6650.0);
                        let burst_amp = spec.burst_amp.unwrap_or(0.128);

                        let is_palatal_tap = spec_key == "ɾj";
                        let is_intervocalic_tap = prev_ended_voiced;
                        let raw_tap = if is_palatal_tap {
                            0.025
                        } else if is_intervocalic_tap {
                            tap_sec
                        } else {
                            // Utterance-initial or post-pause `/ɾ/` is realized as a slightly firmer
                            // lateralized alveolar tap `[ɺ]` (~26-32 ms).
                            tap_sec * 1.25
                        };
                        let min_tap = if speed > 1.0 {
                            (0.019 * cons_speed_mul).max(0.012)
                        } else if is_palatal_tap {
                            0.024
                        } else if is_intervocalic_tap {
                            0.020
                        } else {
                            0.024
                        };
                        let max_tap = if speed < 1.0 {
                            0.038
                        } else if is_palatal_tap {
                            0.028
                        } else if is_intervocalic_tap {
                            0.025
                        } else {
                            0.032
                        };
                        let single_tap_dur = clamp(scale_cons_dur(raw_tap), min_tap, max_tap);
                        let gem_pre_cl = if tok.geminate { base_mora * 0.85 } else { 0.0 };
                        let tap_dur = single_tap_dur;

                        if tok.geminate {
                            stop_closures.push(StopClosureInterval {
                                start: cursor,
                                end: cursor + gem_pre_cl,
                                ..Default::default()
                            });
                        }
                        let t_start = cursor + gem_pre_cl;
                        let t_mid = t_start + tap_dur * 0.50;
                        let t_end = t_start + tap_dur;
                        handoff_vowel_frac = if is_palatal_tap { 0.56 } else { 0.50 };

                        if !is_intervocalic_tap {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_start,
                                f0_onset * 0.994,
                                locus_form,
                                Some(tc_onset.tilt_db),
                            );
                        }

                        kb.push(
                            t_start + 0.002,
                            KnotProps {
                                f0: Some(if is_intervocalic_tap {
                                    0.62 * prev_end_f0 + 0.38 * (f0_onset * 0.985)
                                } else {
                                    f0_onset * 0.992
                                }),
                                av: Some(if is_palatal_tap {
                                    0.18
                                } else if is_intervocalic_tap {
                                    0.22
                                } else {
                                    0.24
                                }),
                                rd: Some(base_rd + 0.045),
                                tilt_db: Some(tc_onset.tilt_db + 0.5),
                                w_nas: Some(if prev_ended_with_moraic_n { 0.10 } else { 0.0 }),
                                voiced_stop: Some(if is_intervocalic_tap { 0.38 } else { 0.44 }),
                                w_lat: Some(0.06),
                                formants: if has_prev_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.62)
                                } else {
                                    locus_form
                                },
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_mid,
                            KnotProps {
                                f0: Some(f0_onset * if is_intervocalic_tap { 0.98 } else { 0.99 }),
                                av: Some(if is_palatal_tap { 0.055 } else { 0.065 }),
                                rd: Some(base_rd + 0.068),
                                tilt_db: Some(tc_onset.tilt_db + 0.7),
                                w_nas: Some(0.0),
                                voiced_stop: Some(0.68),
                                w_lat: Some(0.08),
                                bw1: Some(bw_base[0] + 45.0),
                                bw2: Some(bw_base[1] + 55.0),
                                formants: locus_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - 0.001,
                            KnotProps {
                                f0: Some(f0_onset * 0.998),
                                av: Some(if is_palatal_tap { 0.74 } else { 0.82 }),
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tc_onset.tilt_db),
                                w_nas: Some(0.0),
                                voiced_stop: Some(0.0),
                                w_lat: Some(0.0),
                                formants: blend_formants(
                                    locus_form,
                                    target_v_form,
                                    handoff_vowel_frac,
                                ),
                                ..Default::default()
                            },
                        );

                        consonants.push(ConsonantDescriptor {
                            start: t_end - 0.002,
                            end: t_end + 0.0046,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(2),
                            soft_lp_hz: Some(soft_lp_hz * cons_freq_scale),
                            step_mix: Some(if is_intervocalic_tap { 0.08 } else { 0.12 }),
                            amp_rel: Some(if is_intervocalic_tap {
                                burst_amp
                            } else {
                                burst_amp * 1.15
                            }),
                            attack_ms: Some(0.65),
                            ..Default::default()
                        });

                        landmarks.extend_from_slice(&[t_start, t_mid, t_end]);
                        events_gt.push(GroundTruthEvent {
                            t: t_end,
                            kind: "闪音触拍".to_string(),
                            label: format!("{phone_label} 舌尖闪音释放"),
                        });
                        add_phone(&mut phones_gt, t_start, t_end, phone_label, "tap");
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: "r".to_string(),
                            role: "initial".to_string(),
                            hint: "约 21 ms 轻巧舌尖弹音 [ɾ] 瞬态轻触 → 迅速恢复元音".to_string(),
                        });

                        t_syl_start = if tok.geminate { cursor } else { t_start };
                        t_voicing_onset = t_end;
                        cons_consumed_in_mora = tap_dur * 0.82;
                    }
                    JapaneseConsonantType::Glide => {
                        let hold_sec = spec.hold_sec.unwrap_or(0.041);
                        let hold_av = spec.hold_av.unwrap_or(0.70);

                        let single_hold = scale_cons_dur(hold_sec * medial_cons_scale).max(0.015);
                        let gem_pre_cl = if tok.geminate { base_mora * 0.85 } else { 0.0 };
                        if tok.geminate {
                            stop_closures.push(StopClosureInterval {
                                start: cursor,
                                end: cursor + gem_pre_cl,
                                ..Default::default()
                            });
                        }
                        let hold_dur = single_hold;
                        let t_start = cursor + gem_pre_cl;
                        let t_end = t_start + hold_dur;
                        handoff_vowel_frac = 0.44;

                        if prev_ended_voiced {
                            let entry_av = clamp(
                                0.52 * (if prev_end_av > 0.2 { prev_end_av } else { 0.74 })
                                    + 0.48 * (hold_av * 1.04),
                                0.68,
                                0.84,
                            );
                            kb.push(
                                t_start + (hold_dur * 0.22).min(0.004),
                                KnotProps {
                                    f0: Some(0.68 * prev_end_f0 + 0.32 * (f0_onset * 0.992)),
                                    av: Some(entry_av),
                                    rd: Some(base_rd + 0.03),
                                    tilt_db: Some(tc_onset.tilt_db + 0.3),
                                    w_nas: Some(if prev_ended_with_moraic_n { 0.18 } else { 0.0 }),
                                    formants: blend_formants(prev_formants, locus_form, 0.28),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + hold_dur * 0.56,
                                KnotProps {
                                    f0: Some(0.30 * prev_end_f0 + 0.70 * (f0_onset * 0.996)),
                                    av: Some(clamp(hold_av * 1.06, 0.70, 0.84)),
                                    rd: Some(base_rd + 0.025),
                                    tilt_db: Some(tc_onset.tilt_db + 0.2),
                                    w_nas: Some(if prev_ended_with_moraic_n { 0.05 } else { 0.0 }),
                                    formants: blend_formants(
                                        prev_formants,
                                        locus_form,
                                        cos_smooth(0.92),
                                    ),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_end - 0.0025,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(clamp(hold_av * 1.10, 0.72, 0.86)),
                                    rd: Some(base_rd + 0.02),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    w_nas: Some(0.0),
                                    formants: blend_formants(locus_form, main_v_form, 0.44),
                                    ..Default::default()
                                },
                            );
                        } else {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_start,
                                f0_onset * 0.995,
                                locus_form,
                                Some(tc_onset.tilt_db),
                            );
                            kb.push(
                                t_start - 0.002,
                                KnotProps {
                                    f0: Some(f0_onset * 0.995),
                                    av: Some(hold_av * db_to_gain(-27.0)),
                                    rd: Some(base_rd + 0.11),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    bw1: Some(open_glot_bw1_mid * 0.88),
                                    bw2: Some(open_glot_bw2_mid * 0.90),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_start + (hold_dur * 0.20).min(0.004),
                                KnotProps {
                                    f0: Some(f0_onset * 0.997),
                                    av: Some(hold_av * db_to_gain(-9.5)),
                                    rd: Some(base_rd + 0.055),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    formants: locus_form,
                                    ..Default::default()
                                },
                            );
                            if hold_dur >= 0.024 {
                                kb.push(
                                    t_start + (hold_dur * 0.42).min(0.012),
                                    KnotProps {
                                        f0: Some(f0_onset * 0.999),
                                        av: Some(hold_av * db_to_gain(-1.8)),
                                        rd: Some(base_rd + 0.032),
                                        tilt_db: Some(tc_onset.tilt_db),
                                        formants: blend_formants(locus_form, main_v_form, 0.12),
                                        ..Default::default()
                                    },
                                );
                            }
                            kb.push(
                                t_end - 0.0025,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(hold_av * 1.08),
                                    rd: Some(base_rd + 0.02),
                                    tilt_db: Some(tc_onset.tilt_db),
                                    formants: blend_formants(locus_form, main_v_form, 0.44),
                                    ..Default::default()
                                },
                            );
                            landmarks.push(t_start);
                        }

                        events_gt.push(GroundTruthEvent {
                            t: t_end,
                            kind: "浊音起振".to_string(),
                            label: format!("{phone_label} 半元音过渡"),
                        });
                        add_phone(&mut phones_gt, t_start, t_end, phone_label, "glide");
                        target_guide_segments.push(TargetGuideSegment {
                            label: phone_label.to_string(),
                            pinyin_part: first_char_or(&tok.romaji, "y"),
                            role: "initial".to_string(),
                            hint: "半元音共振峰平滑滑入核心元音".to_string(),
                        });

                        t_syl_start = if tok.geminate { cursor } else { t_start };
                        t_voicing_onset = t_end;
                        cons_consumed_in_mora = hold_dur * 0.65;
                    }
                    JapaneseConsonantType::Zero => {
                        handoff_vowel_frac = 1.0;
                        let gem_glottal_hold = if tok.geminate {
                            let dur = base_mora * 0.85;
                            stop_closures.push(StopClosureInterval {
                                start: cursor,
                                end: cursor + dur,
                                ..Default::default()
                            });
                            dur
                        } else {
                            0.0
                        };
                        let init_pre_pad = if !prev_ended_voiced && !tok.long && !tok.geminate {
                            scale_cons_dur(0.022)
                        } else {
                            0.0
                        };
                        let t_voi = cursor + gem_glottal_hold + init_pre_pad;
                        if !prev_ended_voiced {
                            anchor_silence_before(
                                &mut kb,
                                has_prev_in_phrase,
                                t_voi,
                                f0_onset,
                                main_v_form,
                                Some(tc_onset.tilt_db),
                            );
                            if !tok.devoiced {
                                kb.push(
                                    t_voi - 0.002,
                                    KnotProps {
                                        f0: Some(f0_onset),
                                        av: Some(av_peak * db_to_gain(-27.0)),
                                        ah: Some(0.0),
                                        rd: Some(base_rd + 0.11),
                                        tilt_db: Some(tc_onset.tilt_db),
                                        bw1: Some(open_glot_bw1_mid * 0.88),
                                        bw2: Some(open_glot_bw2_mid * 0.90),
                                        formants: main_v_form,
                                        ..Default::default()
                                    },
                                );
                            }
                            landmarks.push(t_voi);
                        }
                        events_gt.push(GroundTruthEvent {
                            t: t_voi,
                            kind: "浊音起振".to_string(),
                            label: format!("{} 元音起振", tok.kana),
                        });
                        t_syl_start = if tok.geminate { cursor } else { t_voi };
                        t_voicing_onset = t_voi;
                        if !tok.long {
                            cons_consumed_in_mora = if !prev_ended_voiced {
                                scale_cons_dur(0.048)
                            } else {
                                scale_cons_dur(0.024)
                            };
                        }
                    }
                }

                if speed > 1.05 {
                    cons_consumed_in_mora = cons_consumed_in_mora.min(base_mora * 0.58);
                }

                let vowel_moras = if tok.long { 2usize } else { 1usize };
                // Subtle Japanese intrinsic vowel duration (`/a/` > `/e, o/` > `/i, u/`)
                // while preserving mora isochrony.
                let intrinsic_v_mul = match tok.vowel.as_str() {
                    "a" => 1.06,
                    "i" | "u" => 0.92,
                    _ => 1.0,
                };
                let vowel_dur = if tok.devoiced {
                    if planned_devoiced_vowel_dur > 0.0 {
                        planned_devoiced_vowel_dur
                    } else {
                        (0.036 / speed).max((base_mora - cons_consumed_in_mora) * 0.52)
                    }
                } else if tok.long {
                    let min_short_v =
                        ((if phrase_moras >= 4 { 0.064 } else { 0.074 }) / speed).max(0.028);
                    let single_v_dur =
                        ((base_mora - cons_consumed_in_mora) * intrinsic_v_mul).max(min_short_v);
                    single_v_dur
                        + base_mora
                            * intrinsic_v_mul
                            * if tok.is_phrase_final { 1.08 } else { 1.02 }
                } else {
                    // Han (1994) / Idemaru & Guion (2008): Japanese vowels preceding a geminate
                    // are slightly lengthened (~1.05x), NOT shortened.
                    let pre_sokuon_clip = if next_has_geminate { 1.05 } else { 1.0 };
                    let is_true_clause_final = tok.is_phrase_final
                        && !tok.is_continuation_final
                        && phr_model
                            .map(|m| m.is_clause_final_phrase)
                            .unwrap_or(prosody_ctx.is_clause_final);
                    let phrase_final_stretch = if is_true_clause_final && phrase_moras >= 3 {
                        1.12
                    } else if tok.is_phrase_final && phrase_moras >= 3 {
                        1.03
                    } else {
                        1.0
                    };
                    let min_short_v =
                        ((if phrase_moras >= 4 { 0.062 } else { 0.070 }) / speed).max(0.026);
                    ((base_mora - cons_consumed_in_mora)
                        * intrinsic_v_mul
                        * pre_sokuon_clip
                        * phrase_final_stretch)
                        .max(min_short_v)
                };
                let t_vowel_end = t_voicing_onset + vowel_dur;

                let base_v_disp = if tok.vowel == "u" { "ɯ" } else { &tok.vowel };
                let vowel_phone_text = if tok.devoiced {
                    format!("{base_v_disp}\u{0325}")
                } else if tok.long {
                    format!("{base_v_disp}ː")
                } else {
                    base_v_disp.to_string()
                };

                if tok.devoiced {
                    let is_final_breath_tail = !has_next_in_phrase;
                    let dev_entry_form = blend_formants(
                        custom_onset_start_form.unwrap_or(locus_form),
                        main_v_form,
                        0.62,
                    );
                    let tc_dev_end =
                        eval_japanese_pitch_st(tok_idx, tok, 1.0, prev_end_st, phr_model);
                    events_gt.push(GroundTruthEvent {
                        t: t_voicing_onset,
                        kind: "元音清化".to_string(),
                        label: format!("{} [{}] 高元音清化", tok.kana, vowel_phone_text),
                    });
                    if is_final_breath_tail {
                        kb.push(
                            t_voicing_onset + (vowel_dur * 0.16).min(0.005),
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.28),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: dev_entry_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_voicing_onset + vowel_dur * 0.50,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.18),
                                rd: Some(base_rd + 0.11),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: main_v_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_vowel_end - (vowel_dur * 0.20).min(0.006),
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.03),
                                rd: Some(base_rd + 0.10),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: main_v_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_vowel_end,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.09),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: main_v_form,
                                ..Default::default()
                            },
                        );
                        prev_formants = main_v_form;
                    } else {
                        let end_dev_form = match next_locus_form {
                            Some(nl) => blend_formants(main_v_form, nl, 0.36),
                            None => main_v_form,
                        };
                        kb.push(
                            t_voicing_onset + (vowel_dur * 0.14).min(0.004),
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(if next_has_geminate { 0.24 } else { 0.21 }),
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tc_onset.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: dev_entry_form,
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_voicing_onset + vowel_dur * 0.42,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(if next_has_geminate { 0.15 } else { 0.13 }),
                                rd: Some(base_rd + 0.11),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_full),
                                bw2: Some(open_glot_bw2_full),
                                formants: main_v_form,
                                ..Default::default()
                            },
                        );
                        let t_dev_ah_zero =
                            (t_voicing_onset + vowel_dur * 0.64).max(t_vowel_end - 0.0075);
                        kb.push(
                            t_dev_ah_zero,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.10),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: match next_locus_form {
                                    Some(nl) => blend_formants(main_v_form, nl, 0.24),
                                    None => main_v_form,
                                },
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_vowel_end - 0.0015,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.0),
                                ah: Some(0.0),
                                rd: Some(base_rd + 0.09),
                                tilt_db: Some(tc_dev_end.tilt_db),
                                bw1: Some(open_glot_bw1_mid),
                                bw2: Some(open_glot_bw2_mid),
                                formants: end_dev_form,
                                ..Default::default()
                            },
                        );
                        prev_formants = end_dev_form;
                    }
                    landmarks.push(t_vowel_end);
                    events_gt.push(GroundTruthEvent {
                        t: t_vowel_end,
                        kind: "元音结束".to_string(),
                        label: format!("{} 清化元音结束", tok.kana),
                    });
                    add_phone(
                        &mut phones_gt,
                        t_voicing_onset,
                        t_vowel_end,
                        &vowel_phone_text,
                        "devoiced_vowel",
                    );
                    target_guide_segments.push(TargetGuideSegment {
                        label: vowel_phone_text,
                        pinyin_part: tok.vowel.clone(),
                        role: "final".to_string(),
                        hint: "高元音清化段（无声带基频横杠，保留清晰元音共振峰气声平滑衔接）"
                            .to_string(),
                    });
                    prev_ended_voiced = false;
                    prev_ended_with_moraic_n = false;
                    prev_was_moraic_n = false;
                    prev_was_devoiced = true;
                    prev_end_av = 0.0;
                    prev_end_st = Some(tc_dev_end.st);
                    prev_end_f0 = f0_from_st(tc_dev_end.st);
                } else {
                    let is_seamless_hiatus =
                        spec.kind == JapaneseConsonantType::Zero && prev_ended_voiced;
                    let has_locus_or_glottal_coart = spec.locus.is_some()
                        || spec.kind == JapaneseConsonantType::FricativeGlottal;
                    let eff_locus_weight = if is_seamless_hiatus {
                        0.58
                    } else if has_locus_or_glottal_coart {
                        clamp(1.0 - handoff_vowel_frac, 0.08, 0.74)
                    } else {
                        0.0
                    };
                    let trans_dur = (vowel_dur * if tok.long { 0.16 } else { 0.42 }).min(
                        scale_cons_dur(if is_seamless_hiatus {
                            0.044
                        } else if tok.long && spec.kind == JapaneseConsonantType::Tap {
                            0.019
                        } else {
                            spec.trans_sec
                        }),
                    );
                    let effective_start_form = if is_seamless_hiatus {
                        prev_formants
                    } else {
                        custom_onset_start_form.unwrap_or(locus_form)
                    };
                    let glide_dur = if palatal_start_form.is_some() {
                        (vowel_dur * if spec_key == "ɾj" { 0.42 } else { 0.36 }).min(
                            scale_cons_dur(if spec_key == "ɾj" { 0.056 } else { 0.046 }),
                        )
                    } else {
                        0.0
                    };
                    let antic_dur = if next_locus_form.is_some() {
                        (vowel_dur * 0.34).min(scale_cons_dur(if next_has_geminate {
                            0.038
                        } else {
                            0.032
                        }))
                    } else {
                        0.0
                    };

                    let sample_formants_at = |t: f64| -> FormantQuad {
                        let mut f = main_v_form;
                        let dt_on = t - t_voicing_onset;
                        if let Some(p_start) = palatal_start_form {
                            if dt_on < glide_dur {
                                let ug = clamp(dt_on / glide_dur.max(1e-4), 0.0, 1.0);
                                f = blend_formants(p_start, main_v_form, cos_smooth(ug));
                            }
                        }
                        if dt_on < trans_dur
                            && eff_locus_weight > 0.01
                            && (has_locus_or_glottal_coart || is_seamless_hiatus)
                        {
                            let u = clamp(dt_on / trans_dur.max(1e-4), 0.0, 1.0);
                            let w_f1 = eff_locus_weight * (1.0 - u).powf(1.65);
                            let w_f23 = eff_locus_weight * (1.0 - u).powf(1.35);
                            f = [
                                f[0] * (1.0 - w_f1) + effective_start_form[0] * w_f1,
                                f[1] * (1.0 - w_f23) + effective_start_form[1] * w_f23,
                                f[2] * (1.0 - w_f23) + effective_start_form[2] * w_f23,
                                f[3] * (1.0 - w_f23) + effective_start_form[3] * w_f23,
                            ];
                        }
                        let dt_end = t_vowel_end - t;
                        if antic_dur > 0.005 && dt_end < antic_dur {
                            if let Some(nl) = next_locus_form {
                                let u = 1.0 - clamp(dt_end / antic_dur, 0.0, 1.0);
                                let w_ant =
                                    (if next_has_geminate { 0.40 } else { 0.34 }) * cos_smooth(u);
                                f = blend_formants(f, nl, w_ant);
                            }
                        }
                        f
                    };

                    let is_nasal_onset = spec.kind == JapaneseConsonantType::Nasal;
                    let is_tap_onset = spec.kind == JapaneseConsonantType::Tap;
                    let is_oral_voiced_obstr_onset = matches!(
                        spec.kind,
                        JapaneseConsonantType::StopVoiced
                            | JapaneseConsonantType::AffricateVoiced
                            | JapaneseConsonantType::FricativeVoiced
                    );
                    let ini_nas_zero = if is_nasal_onset {
                        spec.nas_zero_hz.unwrap_or(1520.0) * cons_freq_scale
                    } else {
                        default_nas_zero
                    };
                    let needs_clean_end =
                        !has_next_in_phrase || next_starts_voiceless || tok.glottal_cut;

                    if has_accent_star {
                        let star_frac = if vowel_moras == 2 && tok.accented_mora_offset == 0 {
                            0.38
                        } else {
                            0.52
                        };
                        events_gt.push(GroundTruthEvent {
                            t: t_voicing_onset + vowel_dur * star_frac,
                            kind: "音调降阶".to_string(),
                            label: format!("{} 音调核降阶", tok.kana),
                        });
                    }

                    let is_voiceless_onset = matches!(
                        spec.kind,
                        JapaneseConsonantType::StopVoiceless
                            | JapaneseConsonantType::AffricateVoiceless
                            | JapaneseConsonantType::FricativeSib
                            | JapaneseConsonantType::FricativePalatal
                            | JapaneseConsonantType::FricativeBilabial
                            | JapaneseConsonantType::FricativeGlottal
                    ) || (spec.kind == JapaneseConsonantType::Zero
                        && !prev_ended_voiced);

                    let next_is_moraic_n = next_tok
                        .map(|nt| nt.unit_type == JapaneseUnitType::N)
                        .unwrap_or(false);
                    let next_is_nasal_onset = next_spec
                        .map(|nsp| nsp.kind == JapaneseConsonantType::Nasal)
                        .unwrap_or(false);
                    let pre_nas_span = if next_is_moraic_n {
                        (vowel_dur * 0.52).min(scale_cons_dur(0.056))
                    } else if next_is_nasal_onset {
                        (vowel_dur * 0.24).min(scale_cons_dur(0.016))
                    } else {
                        0.0
                    };
                    let pre_nas_peak = if next_is_moraic_n { 0.42 } else { 0.34 };
                    let next_moraic_nas_z = if next_is_moraic_n {
                        resolve_moraic_nasal_for_token(tokens.get(tok_idx + 2)).nas_zero_female
                            * cons_freq_scale
                    } else if next_is_nasal_onset {
                        next_spec.and_then(|nsp| nsp.nas_zero_hz).unwrap_or(1660.0)
                            * cons_freq_scale
                    } else {
                        default_nas_zero
                    };

                    let emit_ja_vowel_knot = |kb: &mut KnotBuilder,
                                              t_k: f64,
                                              av_override: Option<f64>,
                                              rd_extra: f64,
                                              bw_relax_frac: f64,
                                              is_final_mute: bool|
                     -> f64 {
                        let frac = clamp((t_k - t_voicing_onset) / vowel_dur.max(1e-4), 0.0, 1.0);
                        let tc = eval_japanese_pitch_st(tok_idx, tok, frac, prev_end_st, phr_model);
                        let dt_on = t_k - t_voicing_onset;
                        let micro_f0 = if dt_on < 0.022 {
                            1.0 + (onset_f0_micro - 1.0) * (1.0 - dt_on / 0.022)
                        } else {
                            1.0
                        };
                        let f0_k = f0_from_st(tc.st) * micro_f0;
                        let f0_effort_rd = clamp(-0.01 * (tc.st / 3.0), -0.015, 0.015);

                        let carry_nas = if is_nasal_onset && dt_on < 0.030 {
                            0.48 * (1.0 - dt_on / 0.030).powf(1.50)
                        } else if !is_oral_voiced_obstr_onset
                            && spec.kind == JapaneseConsonantType::Zero
                            && prev_ended_with_moraic_n
                            && dt_on < 0.028
                        {
                            0.44 * (1.0 - dt_on / 0.028).powf(1.55)
                        } else {
                            0.0
                        };
                        let dt_end = t_vowel_end - t_k;
                        let pre_nas = if pre_nas_span > 0.005 && dt_end < pre_nas_span {
                            pre_nas_peak * cos_smooth(1.0 - dt_end / pre_nas_span)
                        } else {
                            0.0
                        };
                        let w_nas_k = if is_oral_voiced_obstr_onset && pre_nas == 0.0 {
                            0.0
                        } else {
                            carry_nas.max(pre_nas)
                        };
                        let nas_z = if carry_nas >= pre_nas {
                            ini_nas_zero
                        } else {
                            next_moraic_nas_z
                        };

                        let rise = if is_seamless_hiatus {
                            0.90 + 0.10 * (std::f64::consts::PI * (frac * 1.5).min(1.0)).sin()
                        } else {
                            1.0 - (if !is_voiceless_onset { 0.15 } else { 0.25 })
                                * (-frac / 0.12).exp()
                        };
                        let relax_start = if tok.long { 0.74 } else { 0.42 };
                        let relax = if next_has_geminate || tok.glottal_cut {
                            1.0
                        } else if frac > relax_start {
                            1.0 - (if tok.is_phrase_final {
                                0.30
                            } else if needs_clean_end {
                                0.17
                            } else {
                                0.08
                            }) * ((frac - relax_start) / (1.0 - relax_start)).powf(1.38)
                        } else {
                            1.0
                        };

                        let subg_k =
                            eval_japanese_subglottal_envelope(tok_idx, tok, frac, phr_model);
                        let inst_subg_ratio = if syl_subg_mid.gain_mul > 1e-4 {
                            subg_k.gain_mul / syl_subg_mid.gain_mul
                        } else {
                            1.0
                        };
                        let av_k = match av_override {
                            Some(ov_av) => {
                                if ov_av > 0.0 {
                                    ov_av * clamp(inst_subg_ratio, 0.88, 1.12)
                                } else {
                                    0.0
                                }
                            }
                            None => av_peak * inst_subg_ratio * rise * relax,
                        };
                        let bw1_hint = if bw_relax_frac > 0.01 {
                            Some(
                                bw_base[0]
                                    + bw_relax_frac * (open_glot_bw1_mid * 0.84 - bw_base[0]),
                            )
                        } else {
                            None
                        };
                        let bw2_hint = if bw_relax_frac > 0.01 {
                            Some(
                                bw_base[1]
                                    + bw_relax_frac * (open_glot_bw2_mid * 0.86 - bw_base[1]),
                            )
                        } else {
                            None
                        };

                        kb.push(
                            t_k,
                            KnotProps {
                                f0: Some(f0_k),
                                av: Some(av_k),
                                rd: Some(base_rd + tc.rd_mod + f0_effort_rd + rd_extra),
                                ah: Some(0.0),
                                tilt_db: Some(tc.tilt_db),
                                w_nas: Some(if is_final_mute { 0.0 } else { w_nas_k }),
                                nas_zero_hz: Some(nas_z),
                                nas_zero_direct: if !is_final_mute && w_nas_k > 0.01 {
                                    Some(true)
                                } else {
                                    None
                                },
                                allow_nasal_bias: !is_final_mute
                                    && (!is_oral_voiced_obstr_onset || pre_nas > 0.0),
                                creak: Some(tc.creak),
                                bw1: bw1_hint,
                                bw2: bw2_hint,
                                formants: sample_formants_at(t_k),
                                ..Default::default()
                            },
                        );
                        av_k
                    };

                    if is_voiceless_onset {
                        let dt1 = (vowel_dur * 0.12).min(0.0058);
                        let dt2 = (vowel_dur * 0.25).min(0.015);
                        emit_ja_vowel_knot(
                            &mut kb,
                            t_voicing_onset,
                            Some(av_peak * db_to_gain(-11.0)),
                            0.052,
                            0.68,
                            false,
                        );
                        emit_ja_vowel_knot(
                            &mut kb,
                            t_voicing_onset + dt1,
                            Some(av_peak * db_to_gain(-3.0)),
                            0.026,
                            0.30,
                            false,
                        );
                        if dt2 > dt1 + 0.002 {
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_voicing_onset + dt2,
                                Some(av_peak * db_to_gain(-0.5)),
                                0.006,
                                0.0,
                                false,
                            );
                        }
                    } else {
                        let start_av = if is_seamless_hiatus {
                            if tok.is_ap_initial {
                                clamp(
                                    0.5 * (if prev_end_av > 0.2 { prev_end_av } else { 0.72 })
                                        + 0.5 * (av_peak * 0.76),
                                    0.64,
                                    0.82,
                                )
                            } else {
                                clamp(
                                    0.5 * (if prev_end_av > 0.2 { prev_end_av } else { 0.78 })
                                        + 0.5 * (av_peak * 0.88),
                                    0.72,
                                    0.88,
                                )
                            }
                        } else if spec.kind == JapaneseConsonantType::Glide {
                            clamp(av_peak * 0.88, 0.72, 0.88)
                        } else if is_nasal_onset || is_tap_onset {
                            av_peak * 0.84
                        } else if spec.kind == JapaneseConsonantType::FricativeVoiced {
                            av_peak * 0.78
                        } else {
                            av_peak * 0.76
                        };
                        emit_ja_vowel_knot(
                            &mut kb,
                            t_voicing_onset,
                            Some(start_av),
                            if is_seamless_hiatus && tok.is_ap_initial {
                                0.015
                            } else {
                                0.006
                            },
                            0.0,
                            false,
                        );
                        emit_ja_vowel_knot(
                            &mut kb,
                            t_voicing_onset + (vowel_dur * 0.18).min(0.012),
                            Some(av_peak * 0.94),
                            0.0,
                            0.0,
                            false,
                        );
                    }

                    let last_onset_knot_t = kb.knots.last().map(|k| k.t).unwrap_or(t_voicing_onset);
                    let interior_fracs: &[f64] = if tok.long {
                        &[0.14, 0.26, 0.38, 0.50, 0.62, 0.74, 0.85]
                    } else {
                        &[0.22, 0.38, 0.54, 0.70, 0.83]
                    };
                    for &frac in interior_fracs {
                        let t_k = t_voicing_onset + frac * vowel_dur;
                        if t_k <= last_onset_knot_t + 0.004 {
                            continue;
                        }
                        if needs_clean_end && t_vowel_end - t_k < (vowel_dur * 0.30).min(0.019) {
                            continue;
                        }
                        emit_ja_vowel_knot(&mut kb, t_k, None, 0.0, 0.0, false);
                    }

                    if needs_clean_end {
                        if next_has_geminate || tok.glottal_cut {
                            let cut_span = (vowel_dur * 0.20).min(0.011);
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_vowel_end - cut_span,
                                Some(av_peak * 0.80),
                                -0.015,
                                0.0,
                                false,
                            );
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_vowel_end - cut_span * 0.42,
                                Some(av_peak * db_to_gain(-10.5)),
                                -0.01,
                                0.0,
                                false,
                            );
                            emit_ja_vowel_knot(&mut kb, t_vowel_end, Some(0.0), -0.01, 0.25, true);
                            prev_end_av = 0.0;
                        } else {
                            let off_span = (if has_next_in_phrase {
                                0.015_f64
                            } else {
                                0.022_f64
                            })
                            .min(vowel_dur * 0.25);
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_vowel_end - off_span,
                                Some(av_peak * db_to_gain(-3.2)),
                                if has_next_in_phrase { 0.025 } else { 0.035 },
                                0.16,
                                false,
                            );
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_vowel_end - off_span * 0.46,
                                Some(av_peak * db_to_gain(-11.5)),
                                if has_next_in_phrase { 0.045 } else { 0.055 },
                                0.40,
                                false,
                            );
                            emit_ja_vowel_knot(
                                &mut kb,
                                t_vowel_end - off_span * 0.16,
                                Some(av_peak * db_to_gain(-27.5)),
                                0.10,
                                0.70,
                                true,
                            );
                            emit_ja_vowel_knot(&mut kb, t_vowel_end, Some(0.0), 0.11, 0.85, true);
                            prev_end_av = 0.0;
                        }
                        landmarks.push(t_vowel_end);
                    } else {
                        let next_is_zero_same_ap = next_tok
                            .map(|nt| {
                                nt.unit_type == JapaneseUnitType::Cv
                                    && nt.cons == "zero"
                                    && !nt.is_ap_initial
                            })
                            .unwrap_or(false);
                        let next_is_tap = next_tok
                            .map(|nt| {
                                nt.unit_type == JapaneseUnitType::Cv
                                    && (nt.cons == "ɾ" || nt.cons == "ɾj")
                            })
                            .unwrap_or(false);
                        let end_voiced_av = if next_is_zero_same_ap {
                            av_peak * 0.88
                        } else if next_is_tap {
                            av_peak * 0.60
                        } else {
                            av_peak * 0.78
                        };
                        prev_end_av = emit_ja_vowel_knot(
                            &mut kb,
                            t_vowel_end,
                            Some(end_voiced_av),
                            0.005,
                            0.0,
                            false,
                        );
                    }

                    events_gt.push(GroundTruthEvent {
                        t: t_vowel_end,
                        kind: "元音结束".to_string(),
                        label: format!("{} 元音结束", tok.kana),
                    });
                    add_phone(
                        &mut phones_gt,
                        t_voicing_onset,
                        t_vowel_end,
                        &vowel_phone_text,
                        "vowel",
                    );
                    target_guide_segments.push(TargetGuideSegment {
                        label: vowel_phone_text,
                        pinyin_part: if tok.long {
                            format!("{}{}", tok.vowel, tok.vowel)
                        } else {
                            tok.vowel.clone()
                        },
                        role: "final".to_string(),
                        hint: if tok.long {
                            "双拍长元音稳态共振峰段（约 2 倍单拍时长）".to_string()
                        } else if next_has_geminate {
                            "促音前短促截断元音 → 紧接静默闭塞".to_string()
                        } else {
                            "元音周期共振峰稳态段".to_string()
                        },
                    });

                    prev_ended_voiced = !needs_clean_end;
                    prev_ended_with_moraic_n = false;
                    prev_was_moraic_n = false;
                    prev_was_devoiced = false;
                    prev_formants = sample_formants_at(t_vowel_end);
                    let end_st =
                        eval_japanese_pitch_st(tok_idx, tok, 1.0, prev_end_st, phr_model).st;
                    prev_end_st = Some(end_st);
                    prev_end_f0 = f0_from_st(end_st);
                }

                syllables_gt.push(GroundTruthSyllable {
                    xmin: t_syl_start,
                    xmax: t_vowel_end,
                    text: tok.kana.clone(),
                    pinyin: tok.romaji.clone(),
                    phonetic: Some(tok.romaji.clone()),
                    romaji: Some(tok.romaji.clone()),
                    pitch: Some(p_str.clone()),
                    accented: Some(p_str.contains("H*")),
                    mora_count: Some(tok.mora_count),
                    devoiced: Some(tok.devoiced),
                    tone: tone_code,
                    ..Default::default()
                });

                if !has_next_in_phrase {
                    let end_phrase_f0 = prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.90);
                    let hold_tilt = kb.last_tilt_db;
                    kb.push(
                        t_vowel_end + 0.006,
                        KnotProps {
                            f0: Some(end_phrase_f0),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(base_rd + 0.08),
                            tilt_db: Some(hold_tilt),
                            w_nas: Some(0.0),
                            bw1: Some(open_glot_bw1_mid),
                            bw2: Some(open_glot_bw2_mid),
                            formants: prev_formants,
                            ..Default::default()
                        },
                    );
                }

                has_prev_in_phrase = true;
                cursor = t_vowel_end;
            }
        }
    }

    let total_duration = cursor + tail_sil;
    let final_tilt = kb.last_tilt_db;
    kb.push(
        total_duration,
        KnotProps {
            f0: Some(prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.90)),
            av: Some(0.0),
            ah: Some(0.0),
            rd: Some(base_rd + 0.02),
            tilt_db: Some(final_tilt),
            w_nas: Some(0.0),
            formants: prev_formants,
            ..Default::default()
        },
    );

    add_phone(&mut phones_gt, cursor, total_duration, "", "silence");

    let syllable_count = syllables_gt.len();
    let mut full_syllables: Vec<GroundTruthSyllable> = Vec::with_capacity(syllable_count * 2 + 2);
    let mut s_cur = 0.0_f64;
    for mut sy in syllables_gt {
        if sy.xmin > s_cur + 1e-4 {
            full_syllables.push(GroundTruthSyllable {
                xmin: s_cur,
                xmax: sy.xmin,
                text: String::new(),
                pinyin: String::new(),
                phonetic: Some(String::new()),
                romaji: Some(String::new()),
                tone: 0,
                ..Default::default()
            });
        }
        let xmin = full_syllables.last().map(|s| s.xmax).unwrap_or(sy.xmin);
        sy.xmin = xmin;
        s_cur = sy.xmax;
        full_syllables.push(sy);
    }
    if total_duration > s_cur + 1e-4 {
        full_syllables.push(GroundTruthSyllable {
            xmin: s_cur,
            xmax: total_duration,
            text: String::new(),
            pinyin: String::new(),
            phonetic: Some(String::new()),
            romaji: Some(String::new()),
            tone: 0,
            ..Default::default()
        });
    }

    let mut merged_phones: Vec<GroundTruthPhone> = Vec::with_capacity(phones_gt.len());
    for ph in phones_gt {
        if let Some(prev) = merged_phones.last_mut() {
            if prev.role == "silence" && ph.role == "silence" {
                prev.xmax = ph.xmax;
                continue;
            }
        }
        merged_phones.push(ph);
    }
    if let Some(first_ph) = merged_phones.first_mut() {
        first_ph.xmin = 0.0;
    }
    if let Some(last_ph) = merged_phones.last_mut() {
        last_ph.xmax = total_duration;
    }
    if let Some(first_sy) = full_syllables.first_mut() {
        first_sy.xmin = 0.0;
    }
    if let Some(last_sy) = full_syllables.last_mut() {
        last_sy.xmax = total_duration;
    }

    events_gt.sort_by(|a, b| a.t.total_cmp(&b.t));
    landmarks.sort_by(|a, b| a.total_cmp(b));

    let mut boundary_count = 0usize;
    let mut last_bnd = -1.0_f64;
    if merged_phones.len() >= 2 {
        for ph in &merged_phones[..merged_phones.len() - 1] {
            let t = ph.xmax;
            if t <= 0.002 || t >= total_duration - 0.002 {
                continue;
            }
            if last_bnd >= 0.0 && t - last_bnd <= 0.001 {
                continue;
            }
            boundary_count += 1;
            last_bnd = t;
        }
    }

    let seg_count = target_guide_segments.len();
    let target_guide = TargetGuide {
        segments: target_guide_segments,
        segment_count: Some(seg_count),
        boundary_count,
        summary: format!(
            "本题目标：切出 {seg_count} 个音段（共 {boundary_count} 条边界），静音与闭塞留空"
        ),
        rule_summary:
            "静音与清塞音/促音闭塞留空，依次切出各可听音段的起止边界（注意促音闭塞、浊声杠与长音双拍时长）"
                .to_string(),
    };

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref,
        vt_scale,
        seed,
        noise_floor_db,
        knots: kb.knots,
        landmarks,
        stop_closures,
        consonants,
        ..SynthesisPlan::default()
    };

    let ground_truth = GroundTruth {
        duration: total_duration,
        syllables: full_syllables,
        phones: merged_phones,
        events: events_gt,
        target_guide,
    };

    Ok(CompileJapaneseResult {
        plan,
        ground_truth,
        tokens,
        meta: CompileJapaneseMeta {
            lang: "ja".to_string(),
            voice,
            f0_ref,
            vt_scale,
            speed,
            devoicing,
            syllable_count,
            mora_count: total_mora_count,
        },
    })
}

pub fn compile_japanese_utterance(
    input: &str,
    overrides: Option<&JapaneseCompileOverrides>,
) -> CompileJapaneseResult {
    try_compile_japanese_utterance(input, overrides).unwrap_or_else(|e| panic!("{e}"))
}

pub fn compile_utterance(
    input: &str,
    overrides: Option<&JapaneseCompileOverrides>,
) -> CompileJapaneseResult {
    compile_japanese_utterance(input, overrides)
}
