use std::f64::consts::PI;

use crate::types::{
    IpaBoundaryKind, IpaProsodyOptions, IpaProsodyPlan, IpaProsodySample, IpaSandhiMode,
    IpaScheduledItem, IpaSyllableProsodySpan, IpaToneKind, ParsedIpaSyllableToken, ParsedIpaToken,
};

const SAMPLE_STEP_SEC: f64 = 0.005;
const SLOPE_ANTICIPATION_ETA: f64 = 0.14;
const CONCAVE_PIVOT_RATIO: f64 = 0.54;
const OXYTONIC_ARCH_PIVOT_RATIO: f64 = 0.44;

const LAMBDA_LEVEL: f64 = 34.0;
const LAMBDA_CONTOUR: f64 = 38.0;
const LAMBDA_CONCAVE_FALL: f64 = 45.0;
const LAMBDA_CONCAVE_RISE: f64 = 46.0;
const LAMBDA_CHECKED: f64 = 60.0;
const LAMBDA_NEUTRAL: f64 = 22.0;
const LAMBDA_ACCENT: f64 = 32.0;
const LAMBDA_STRESS_PEAK: f64 = 38.0;
const LAMBDA_STRESS_FALL: f64 = 40.0;
const LAMBDA_OXYTONIC_ARCH: f64 = 42.0;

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

/// Asymmetric Chao 5-level pitch-scale mapping to semitones relative to `f0Ref`.
/// Default `range_st = Some(11.0)` (`None` defaults to `11.0`):
///   `5 -> +5.00 st`, `4 -> +2.325 st`, `3 -> -0.35 st`, `2 -> -3.175 st`, `1 -> -6.00 st`.
#[inline]
pub fn chao_level_to_semitones(level: f64, range_st: Option<f64>) -> f64 {
    let tone_range_st = range_st.unwrap_or(11.0);
    let scale = tone_range_st / 11.0;
    let clamped = clamp(level, 1.0, 5.0);
    if clamped >= 3.0 {
        scale * (-0.35 + ((clamped - 3.0) / 2.0) * 5.35)
    } else {
        scale * (-0.35 + ((clamped - 3.0) / 2.0) * 5.65)
    }
}

#[derive(Debug, Clone, Copy)]
struct QtaStage {
    dur: f64,
    t0_target: f64,
    t1_target: f64,
    lambda: f64,
    eta: f64,
}

#[derive(Debug, Clone, Copy)]
struct QtaState {
    y: f64,
    v: f64,
}

#[inline]
fn evaluate_qta_stage(stage: QtaStage, init: QtaState, tau: f64) -> QtaState {
    let d = stage.dur.max(1e-5);
    let delta = stage.t1_target - stage.t0_target;
    let eta = if delta.abs() > 1e-6 { stage.eta } else { 0.0 };
    let b = stage.t0_target + eta * delta;
    let m = (stage.t1_target - b) / d;
    let lam = stage.lambda;

    let c1 = init.y - b;
    let c2 = init.v - m + lam * c1;
    let exp_term = (-lam * tau).exp();
    let lin = c1 + c2 * tau;

    let y = m * tau + b + lin * exp_term;
    let v = m + (c2 - lam * lin) * exp_term;
    QtaState { y, v }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrailingBoundary {
    Boundary(IpaBoundaryKind),
    Eof,
}

struct PhraseSyllableEntry<'a> {
    item: &'a IpaScheduledItem,
    syl: &'a ParsedIpaSyllableToken,
}

struct IntonationPhrase<'a> {
    entries: Vec<PhraseSyllableEntry<'a>>,
    t_start: f64,
    t_end: f64,
    has_lexical_tone: bool,
    ends_with_question: bool,
    trailing_boundary: TrailingBoundary,
}

fn group_into_phrases<'a>(schedule: &'a [IpaScheduledItem]) -> Vec<IntonationPhrase<'a>> {
    let mut phrases: Vec<IntonationPhrase<'a>> = Vec::new();
    let mut buf: Vec<PhraseSyllableEntry<'a>> = Vec::new();

    let flush = |buf: &mut Vec<PhraseSyllableEntry<'a>>,
                 phrases: &mut Vec<IntonationPhrase<'a>>,
                 trailing_boundary: TrailingBoundary| {
        if buf.is_empty() {
            return;
        }
        let entries = std::mem::take(buf);
        let t_start = entries[0].item.t_start;
        let t_end = entries.last().unwrap().item.t_end;
        let has_lexical_tone = entries
            .iter()
            .any(|e| !e.syl.tone.surface_targets().is_empty());
        let ends_with_question =
            trailing_boundary == TrailingBoundary::Boundary(IpaBoundaryKind::Question);
        phrases.push(IntonationPhrase {
            entries,
            t_start,
            t_end,
            has_lexical_tone,
            ends_with_question,
            trailing_boundary,
        });
    };

    for item in schedule {
        match &item.token {
            ParsedIpaToken::Pause(p) => {
                flush(
                    &mut buf,
                    &mut phrases,
                    TrailingBoundary::Boundary(p.boundary),
                );
            }
            ParsedIpaToken::Syllable(syl) => {
                buf.push(PhraseSyllableEntry { item, syl });
            }
        }
    }
    flush(&mut buf, &mut phrases, TrailingBoundary::Eof);
    phrases
}

#[inline]
fn is_concave_dipping(pts: &[f64]) -> bool {
    pts.len() == 3 && pts[0] <= 2.5 && pts[1] <= 1.5 && pts[2] >= 3.5
}

fn resolve_phrase_surface_targets(
    entries: &[PhraseSyllableEntry<'_>],
    sandhi_mode: IpaSandhiMode,
) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = entries
        .iter()
        .map(|e| e.syl.tone.surface_targets().to_vec())
        .collect();
    if sandhi_mode != IpaSandhiMode::Auto {
        return out;
    }

    for i in 0..entries.len().saturating_sub(1) {
        if entries[i].syl.tone.sandhi_targets.is_some() {
            continue;
        }
        if is_concave_dipping(&out[i]) {
            if is_concave_dipping(&out[i + 1]) {
                out[i] = vec![3.0, 5.0];
            } else if !out[i + 1].is_empty() {
                out[i] = vec![2.0, 1.0];
            }
        }
    }
    out
}

#[inline]
fn compute_declination_st(t: f64, phrase: &IntonationPhrase<'_>, enable_declination: bool) -> f64 {
    if !enable_declination || phrase.entries.len() <= 1 {
        return 0.0;
    }
    let span = (phrase.t_end - phrase.t_start).max(0.05);
    let total_drop = (0.85 * (1.0 + span / 0.35).ln()).min(2.2)
        * if phrase.ends_with_question { 0.45 } else { 1.0 };
    let u = clamp((t - phrase.t_start) / span, 0.0, 1.0);
    -total_drop * ((1.0 + 2.2 * u).ln() / 3.2_f64.ln())
}

#[inline]
fn eval_ipa_breath_group_arch(
    u_phr: f64,
    ends_with_question: bool,
    is_continuation_phrase: bool,
) -> f64 {
    let cu = clamp(u_phr, 0.0, 1.0);
    let peak_u = 0.36;
    let start_val = 0.96;
    let peak_val = 1.075;
    let end_val = if ends_with_question {
        1.00
    } else if is_continuation_phrase {
        0.93
    } else {
        0.885
    };
    if cu <= peak_u {
        let w = 0.5 - 0.5 * (PI * (cu / peak_u)).cos();
        start_val + (peak_val - start_val) * w
    } else {
        let w = 0.5 - 0.5 * (PI * ((cu - peak_u) / (1.0 - peak_u))).cos();
        peak_val + (end_val - peak_val) * w
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn compute_covariation_sample(
    t: f64,
    semitones: f64,
    f0_ref: f64,
    is_neutral: bool,
    phrase_tail_factor: f64,
    is_primary_stress_accent: bool,
    effort_tilt_bias_db: f64,
    effort_rd_bias: f64,
) -> IpaProsodySample {
    let f0_hz = f0_ref * 2.0_f64.powf(semitones / 12.0);

    let rd_from_pitch = if semitones >= 0.0 {
        -0.048 * semitones
    } else {
        -0.055 * semitones
    };
    let rd_delta = clamp(
        rd_from_pitch
            + if is_neutral { 0.18 } else { 0.0 }
            + phrase_tail_factor * 0.12
            + effort_rd_bias,
        -0.35,
        0.55,
    );

    let tilt_from_pitch = if is_primary_stress_accent {
        -1.8 - 0.22 * clamp((semitones - 2.6) / 2.0, -1.0, 1.0)
    } else if semitones > 0.0 {
        -2.4 * clamp(semitones / 4.8, 0.0, 1.0)
    } else {
        3.6 * clamp(-semitones / 6.0, 0.0, 1.0)
    };
    let tilt_tail_gain = if is_primary_stress_accent { 0.55 } else { 1.6 };
    let tilt_db = clamp(
        tilt_from_pitch
            + if is_neutral { 1.4 } else { 0.0 }
            + phrase_tail_factor * tilt_tail_gain
            + effort_tilt_bias_db,
        -2.4,
        5.2,
    );

    let creak = if semitones < -4.5 {
        let x = clamp((-4.5 - semitones) / 2.2, 0.0, 1.0);
        0.05 * x * x * (3.0 - 2.0 * x)
    } else {
        0.0
    };

    IpaProsodySample {
        t,
        f0_hz,
        semitones,
        rd_delta,
        tilt_db,
        creak,
    }
}

pub fn build_ipa_prosody_plan(
    schedule: &[IpaScheduledItem],
    options: IpaProsodyOptions,
) -> IpaProsodyPlan {
    let f0_ref = options.f0_ref;
    let tone_range_st = options.tone_range_st.unwrap_or(11.0);
    let enable_declination = options.declination.unwrap_or(true);
    let sandhi_mode = options.sandhi_mode.unwrap_or(IpaSandhiMode::None);
    let prosody_ctx = options.prosody_context;

    let phrases = group_into_phrases(schedule);
    let mut spans: Vec<IpaSyllableProsodySpan> = Vec::new();
    let mut global_syl_index = 0usize;

    for (phrase_idx, phrase) in phrases.iter().enumerate() {
        let is_last_phrase = phrase_idx + 1 == phrases.len();
        let ctx_non_final = is_last_phrase && prosody_ctx.is_some_and(|c| !c.is_clause_final);
        let ctx_question =
            is_last_phrase && prosody_ctx.is_some_and(|c| c.in_question && !c.is_wh_question);
        let ends_with_question = phrase.ends_with_question || ctx_question;
        let is_exclamation =
            phrase.trailing_boundary == TrailingBoundary::Boundary(IpaBoundaryKind::Exclamation);
        let is_continuation_phrase = ctx_non_final
            || (phrase.trailing_boundary == TrailingBoundary::Boundary(IpaBoundaryKind::Minor)
                && !is_last_phrase);
        let surface_targets_list = resolve_phrase_surface_targets(&phrase.entries, sandhi_mode);
        let any_downstep_in_phrase = phrase
            .entries
            .iter()
            .any(|e| e.syl.tone.has_downstep_after());
        let any_stress_in_phrase = phrase.entries.iter().any(|e| e.syl.stress > 0);

        let mut register_offset_st = prosody_ctx.map_or(0.0, |c| c.declination_offset_st);
        let mut qta_state: Option<QtaState> = None;
        let mut prev_last_chao_level = 3.0;
        let mut passed_nuclear_stress = false;

        for (idx, entry) in phrase.entries.iter().enumerate() {
            let item = entry.item;
            let syl = entry.syl;
            let pts = &surface_targets_list[idx];
            let is_phrase_initial = idx == 0;
            let is_phrase_final = idx + 1 == phrase.entries.len();
            let dur = (item.t_end - item.t_start).max(0.01);

            if syl.tone.has_upstep_before() {
                register_offset_st += 2.0;
            }

            let decl_start = compute_declination_st(item.t_start, phrase, enable_declination);
            let decl_mid = compute_declination_st(
                0.5 * (item.t_start + item.t_end),
                phrase,
                enable_declination,
            );
            let decl_end = compute_declination_st(item.t_end, phrase, enable_declination);

            let question_lift_end = if ends_with_question && is_phrase_final {
                3.4
            } else if is_exclamation && is_phrase_final {
                1.2
            } else {
                0.0
            };
            let question_lift_mid = if ends_with_question && is_phrase_final {
                1.2
            } else if is_exclamation && is_phrase_final {
                0.6
            } else {
                0.0
            };

            let mut amplitude_mul;
            let mut is_primary_stress_accent = false;
            let mut is_continuation_rise = false;
            let stages: Vec<QtaStage>;

            if phrase.has_lexical_tone {
                let stress_boost = match syl.stress {
                    1 => 1.15,
                    2 => 0.55,
                    _ => 0.0,
                };
                let stress_range_mul = if syl.stress == 1 { 1.1 } else { 1.0 };

                if syl.tone.kind == IpaToneKind::Neutral || pts.is_empty() {
                    amplitude_mul = 0.78;
                    let neutral_chao = if prev_last_chao_level <= 2.1 {
                        3.35
                    } else {
                        2.15
                    };
                    let base_st = chao_level_to_semitones(neutral_chao, Some(tone_range_st))
                        + register_offset_st;
                    stages = vec![QtaStage {
                        dur,
                        t0_target: base_st + decl_start,
                        t1_target: base_st + decl_end + question_lift_end,
                        lambda: LAMBDA_NEUTRAL,
                        eta: 0.0,
                    }];
                    prev_last_chao_level = neutral_chao;
                } else if pts.len() == 3 {
                    amplitude_mul = match syl.stress {
                        1 => 1.1,
                        2 => 1.04,
                        _ => 1.0,
                    };
                    let d1 = CONCAVE_PIVOT_RATIO * dur;
                    let d2 = dur - d1;
                    let st0 = chao_level_to_semitones(pts[0], Some(tone_range_st))
                        * stress_range_mul
                        + register_offset_st
                        + stress_boost
                        + decl_start;
                    let st1 = chao_level_to_semitones(pts[1], Some(tone_range_st))
                        + register_offset_st
                        + decl_mid
                        + question_lift_mid * 0.25;
                    let st2 = chao_level_to_semitones(pts[2], Some(tone_range_st))
                        * stress_range_mul
                        + register_offset_st
                        + stress_boost
                        + decl_end
                        + question_lift_end;
                    let lam1 = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else {
                        LAMBDA_CONCAVE_FALL
                    };
                    let lam2 = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else {
                        LAMBDA_CONCAVE_RISE
                    };
                    stages = vec![
                        QtaStage {
                            dur: d1,
                            t0_target: st0,
                            t1_target: st1,
                            lambda: lam1,
                            eta: SLOPE_ANTICIPATION_ETA,
                        },
                        QtaStage {
                            dur: d2,
                            t0_target: st1,
                            t1_target: st2,
                            lambda: lam2,
                            eta: SLOPE_ANTICIPATION_ETA,
                        },
                    ];
                    prev_last_chao_level = pts[2];
                } else {
                    amplitude_mul = match syl.stress {
                        1 => 1.1,
                        2 => 1.04,
                        _ => 1.0,
                    };
                    let p0 = pts[0];
                    let p1 = *pts.last().unwrap();
                    let st0 = chao_level_to_semitones(p0, Some(tone_range_st)) * stress_range_mul
                        + register_offset_st
                        + stress_boost
                        + decl_start;
                    let st1 = chao_level_to_semitones(p1, Some(tone_range_st)) * stress_range_mul
                        + register_offset_st
                        + stress_boost
                        + decl_end
                        + question_lift_end;
                    let is_slope = (p1 - p0).abs() > 1e-6 || question_lift_end > 0.0;
                    let lam = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else if is_slope {
                        LAMBDA_CONTOUR
                    } else {
                        LAMBDA_LEVEL
                    };
                    stages = vec![QtaStage {
                        dur,
                        t0_target: st0,
                        t1_target: st1,
                        lambda: lam,
                        eta: if is_slope {
                            SLOPE_ANTICIPATION_ETA
                        } else {
                            0.0
                        },
                    }];
                    prev_last_chao_level = p1;
                }
            } else if any_downstep_in_phrase {
                let base_pitch_st = if syl.tone.has_downstep_after() {
                    3.1
                } else if is_phrase_initial && register_offset_st >= -0.1 {
                    0.6
                } else if register_offset_st >= -0.1 {
                    2.6
                } else {
                    3.1
                };
                amplitude_mul = match syl.stress {
                    1 => 1.12,
                    2 => 1.04,
                    _ => 1.0,
                };
                let st0 = base_pitch_st + register_offset_st + decl_start;
                let st1 = base_pitch_st + register_offset_st + decl_end + question_lift_end;
                let lam = if syl.tone.is_checked {
                    LAMBDA_CHECKED
                } else {
                    LAMBDA_ACCENT
                };
                stages = vec![QtaStage {
                    dur,
                    t0_target: st0,
                    t1_target: st1,
                    lambda: lam,
                    eta: if question_lift_end > 0.0 {
                        SLOPE_ANTICIPATION_ETA
                    } else {
                        0.0
                    },
                }];
            } else if any_stress_in_phrase {
                if syl.word_initial
                    && idx > 0
                    && phrase.entries[idx..].iter().any(|e| e.syl.stress == 1)
                {
                    passed_nuclear_stress = false;
                }

                let decl_scale = 0.25;
                if syl.stress == 1 {
                    is_primary_stress_accent = true;
                    amplitude_mul = 1.12;
                    passed_nuclear_stress = true;

                    if is_phrase_final && !ends_with_question && !is_continuation_phrase {
                        let d1 = 0.56 * dur;
                        let d2 = dur - d1;
                        let lam = if syl.tone.is_checked {
                            LAMBDA_CHECKED
                        } else {
                            LAMBDA_STRESS_PEAK
                        };
                        stages = vec![
                            QtaStage {
                                dur: d1,
                                t0_target: (if is_phrase_initial { 2.45 } else { 2.15 })
                                    + register_offset_st
                                    + decl_start * decl_scale,
                                t1_target: 2.72 + register_offset_st + decl_mid * decl_scale,
                                lambda: lam,
                                eta: SLOPE_ANTICIPATION_ETA,
                            },
                            QtaStage {
                                dur: d2,
                                t0_target: 2.60 + register_offset_st + decl_mid * decl_scale,
                                t1_target: 0.15 + register_offset_st + decl_end * decl_scale,
                                lambda: lam,
                                eta: SLOPE_ANTICIPATION_ETA,
                            },
                        ];
                    } else {
                        let st0 = (if is_phrase_initial { 2.52 } else { 2.25 })
                            + register_offset_st
                            + decl_start * decl_scale;
                        let st1 =
                            2.66 + register_offset_st + decl_end * decl_scale + question_lift_end;
                        let lam = if syl.tone.is_checked {
                            LAMBDA_CHECKED
                        } else {
                            LAMBDA_STRESS_PEAK
                        };
                        stages = vec![QtaStage {
                            dur,
                            t0_target: st0,
                            t1_target: st1,
                            lambda: lam,
                            eta: SLOPE_ANTICIPATION_ETA,
                        }];
                    }
                } else if syl.stress == 2 {
                    amplitude_mul = 1.05;
                    let base_pitch_st = if passed_nuclear_stress { 0.65 } else { 1.35 };
                    let st0 = base_pitch_st + register_offset_st + decl_start * decl_scale;
                    let st1 = base_pitch_st
                        + register_offset_st
                        + decl_end * decl_scale
                        + question_lift_end;
                    let lam = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else {
                        LAMBDA_ACCENT
                    };
                    stages = vec![QtaStage {
                        dur,
                        t0_target: st0,
                        t1_target: st1,
                        lambda: lam,
                        eta: if question_lift_end > 0.0 {
                            SLOPE_ANTICIPATION_ETA
                        } else {
                            0.0
                        },
                    }];
                } else if passed_nuclear_stress {
                    amplitude_mul = 0.90;
                    let st0 = -1.60 + register_offset_st + decl_start * decl_scale;
                    let st1 =
                        -1.60 + register_offset_st + decl_end * decl_scale + question_lift_end;
                    let lam = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else {
                        LAMBDA_STRESS_FALL
                    };
                    stages = vec![QtaStage {
                        dur,
                        t0_target: st0,
                        t1_target: st1,
                        lambda: lam,
                        eta: SLOPE_ANTICIPATION_ETA,
                    }];
                } else {
                    amplitude_mul = 0.95;
                    let st0 = 0.15 + register_offset_st + decl_start * decl_scale;
                    let st1 = 0.25 + register_offset_st + decl_end * decl_scale + question_lift_end;
                    let lam = if syl.tone.is_checked {
                        LAMBDA_CHECKED
                    } else {
                        LAMBDA_ACCENT
                    };
                    stages = vec![QtaStage {
                        dur,
                        t0_target: st0,
                        t1_target: st1,
                        lambda: lam,
                        eta: 0.0,
                    }];
                }
            } else {
                let decl_scale = 0.20;
                if is_phrase_final {
                    if ends_with_question {
                        is_continuation_rise = true;
                        amplitude_mul = 1.08;
                        stages = vec![QtaStage {
                            dur,
                            t0_target: 0.40 + register_offset_st + decl_start * decl_scale,
                            t1_target: 0.40
                                + register_offset_st
                                + decl_end * decl_scale
                                + question_lift_end,
                            lambda: if syl.tone.is_checked {
                                LAMBDA_CHECKED
                            } else {
                                LAMBDA_CONTOUR
                            },
                            eta: SLOPE_ANTICIPATION_ETA,
                        }];
                    } else if is_continuation_phrase {
                        is_continuation_rise = true;
                        amplitude_mul = 1.08;
                        stages = vec![QtaStage {
                            dur,
                            t0_target: (if is_phrase_initial { 0.45 } else { 0.55 })
                                + register_offset_st
                                + decl_start * decl_scale,
                            t1_target: 2.15 + register_offset_st + decl_end * decl_scale,
                            lambda: if syl.tone.is_checked {
                                LAMBDA_CHECKED
                            } else {
                                LAMBDA_CONTOUR
                            },
                            eta: SLOPE_ANTICIPATION_ETA,
                        }];
                    } else {
                        amplitude_mul = 1.06;
                        let d1 = OXYTONIC_ARCH_PIVOT_RATIO * dur;
                        let d2 = dur - d1;
                        let lam = if syl.tone.is_checked {
                            LAMBDA_CHECKED
                        } else {
                            LAMBDA_OXYTONIC_ARCH
                        };
                        stages = vec![
                            QtaStage {
                                dur: d1,
                                t0_target: (if is_phrase_initial { 0.45 } else { 0.50 })
                                    + register_offset_st
                                    + decl_start * decl_scale,
                                t1_target: 1.56 + register_offset_st + decl_mid * decl_scale,
                                lambda: lam,
                                eta: 0.16,
                            },
                            QtaStage {
                                dur: d2,
                                t0_target: 1.42 + register_offset_st + decl_mid * decl_scale,
                                t1_target: -1.32 + register_offset_st + decl_end * decl_scale,
                                lambda: lam,
                                eta: 0.16,
                            },
                        ];
                    }
                } else if syl.word_final {
                    amplitude_mul = 1.05;
                    stages = vec![QtaStage {
                        dur,
                        t0_target: 0.35 + register_offset_st + decl_start * decl_scale,
                        t1_target: 1.35 + register_offset_st + decl_end * decl_scale,
                        lambda: if syl.tone.is_checked {
                            LAMBDA_CHECKED
                        } else {
                            LAMBDA_LEVEL
                        },
                        eta: SLOPE_ANTICIPATION_ETA,
                    }];
                } else {
                    amplitude_mul = 0.98;
                    stages = vec![QtaStage {
                        dur,
                        t0_target: 0.30 + register_offset_st + decl_start * decl_scale,
                        t1_target: 0.34 + register_offset_st + decl_end * decl_scale,
                        lambda: if syl.tone.is_checked {
                            LAMBDA_CHECKED
                        } else {
                            LAMBDA_ACCENT
                        },
                        eta: 0.0,
                    }];
                }
            }

            let phrase_syl_count = phrase.entries.len();
            if phrase_syl_count >= 3 {
                let u_syl_center = idx as f64 / (phrase_syl_count - 1).max(1) as f64;
                let syl_arch = eval_ipa_breath_group_arch(
                    u_syl_center,
                    ends_with_question,
                    is_continuation_phrase,
                );
                let post_accent_drop_mul = if !phrase.has_lexical_tone
                    && any_downstep_in_phrase
                    && register_offset_st < -0.5
                {
                    0.92
                } else {
                    1.0
                };
                let final_exhale_unmarked_mul = if !phrase.has_lexical_tone
                    && !any_downstep_in_phrase
                    && !any_stress_in_phrase
                    && is_phrase_final
                    && !ends_with_question
                    && !is_continuation_phrase
                {
                    0.945
                } else {
                    1.0
                };
                let exclam_mul = if is_exclamation && is_phrase_final {
                    1.07
                } else {
                    1.0
                };
                amplitude_mul = clamp(
                    amplitude_mul
                        * syl_arch
                        * post_accent_drop_mul
                        * final_exhale_unmarked_mul
                        * exclam_mul,
                    0.68,
                    1.22,
                );
            }

            let init_state = qta_state.unwrap_or(QtaState {
                y: stages[0].t0_target,
                v: 0.0,
            });

            let num_steps = ((dur / SAMPLE_STEP_SEC).round() as usize).max(2);
            let mut samples: Vec<IpaProsodySample> = Vec::with_capacity(num_steps + 1);
            let is_neutral = syl.tone.kind == IpaToneKind::Neutral;
            let mut f0_sum = 0.0;

            let mut stage_starts: Vec<f64> = vec![0.0];
            let mut stage_init_states: Vec<QtaState> = vec![init_state];
            for s_idx in 0..stages.len() {
                let end_state =
                    evaluate_qta_stage(stages[s_idx], stage_init_states[s_idx], stages[s_idx].dur);
                if s_idx + 1 < stages.len() {
                    stage_starts.push(stage_starts[s_idx] + stages[s_idx].dur);
                    stage_init_states.push(end_state);
                } else {
                    qta_state = Some(end_state);
                }
            }

            for step in 0..=num_steps {
                let u_syl = step as f64 / num_steps as f64;
                let tau = u_syl * dur;
                let t = if step == num_steps {
                    item.t_end
                } else {
                    item.t_start + tau
                };

                let mut active_idx = 0usize;
                while active_idx + 1 < stages.len() && tau > stage_starts[active_idx + 1] + 1e-12 {
                    active_idx += 1;
                }
                let local_tau = (tau - stage_starts[active_idx]).max(0.0);
                let st_state = evaluate_qta_stage(
                    stages[active_idx],
                    stage_init_states[active_idx],
                    local_tau,
                );

                let phrase_tail_factor =
                    if is_phrase_final && !ends_with_question && !is_continuation_rise {
                        clamp((u_syl - 0.35) / 0.65, 0.0, 1.0)
                            * if is_continuation_phrase { 0.35 } else { 1.0 }
                    } else {
                        0.0
                    };

                let mut effort_tilt_bias_db = 0.0;
                let mut effort_rd_bias = 0.0;
                if phrase_syl_count >= 3 {
                    let u_phr_inst =
                        clamp((idx as f64 + u_syl) / phrase_syl_count as f64, 0.0, 1.0);
                    let inst_arch = eval_ipa_breath_group_arch(
                        u_phr_inst,
                        ends_with_question,
                        is_continuation_phrase,
                    );
                    let effort_db = 20.0 * inst_arch.max(0.70).log10();
                    let exhale_tail =
                        if !ends_with_question && !is_continuation_phrase && u_phr_inst > 0.70 {
                            0.5 - 0.5 * (PI * ((u_phr_inst - 0.70) / 0.30)).cos()
                        } else {
                            0.0
                        };
                    effort_tilt_bias_db =
                        clamp(-0.52 * effort_db + 0.85 * exhale_tail, -0.55, 1.35);
                    effort_rd_bias = clamp(-0.020 * effort_db + 0.045 * exhale_tail, -0.025, 0.055);
                }

                let samp = compute_covariation_sample(
                    t,
                    st_state.y,
                    f0_ref,
                    is_neutral,
                    phrase_tail_factor,
                    is_primary_stress_accent,
                    effort_tilt_bias_db,
                    effort_rd_bias,
                );
                f0_sum += samp.f0_hz;
                samples.push(samp);
            }

            let onset_f0_hz = samples[0].f0_hz;
            let mean_f0_hz = f0_sum / samples.len() as f64;
            let end_f0_hz = samples.last().unwrap().f0_hz;

            spans.push(IpaSyllableProsodySpan {
                syllable_index: global_syl_index,
                token_index: item.token_index,
                t_start: item.t_start,
                t_end: item.t_end,
                onset_f0_hz,
                mean_f0_hz,
                end_f0_hz,
                amplitude_mul,
                samples,
            });
            global_syl_index += 1;

            if syl.tone.has_downstep_after() {
                register_offset_st -= if phrase.has_lexical_tone { 2.2 } else { 5.5 };
            }
        }
    }

    let mut flat_samples: Vec<IpaProsodySample> = Vec::new();
    for sp in &spans {
        for &s in &sp.samples {
            if let Some(last) = flat_samples.last_mut() {
                if s.t - last.t <= 1e-9 {
                    *last = s;
                    continue;
                }
            }
            flat_samples.push(s);
        }
    }

    IpaProsodyPlan {
        spans,
        f0_ref,
        flat_samples,
    }
}
