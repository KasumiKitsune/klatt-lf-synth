use crate::acoustic_tables::{
    blend_formants, clamp_f64, clamp_or, consonant_spec_by_gender, vowel_formant_by_gender,
};
use crate::parser::{
    classify_mandarin_prosodic_syntax, decompose_final_with_context,
    get_vowel_phone_ipa_for_syllable, parse_pinyin_sequence, parse_tokens_from_resolution,
    select_initial_code,
};
use crate::tone_contour::{
    apply_tone_sandhi_with_context, eval_tone_contour, FLAG_COMMA_CONT, FLAG_IN_QUESTION,
    FLAG_NON_CLAUSE_FINAL, FLAG_TONE_DRILL, FLAG_WEAK_FUNC,
};
use crate::types::{
    CompileMandarinMeta, CompileMandarinResult, ConsonantMannerType, FormantTuple,
    MandarinCompileOverrides, MandarinProsodicSyntaxInfo, ParsedPinyinToken, PinyinTokenKind,
    UtteranceResolution,
};
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, StopClosureInterval, SynthesisKnot, SynthesisPlan,
    TargetGuide, TargetGuideSegment, VoiceGender,
};
use std::f64::consts::PI;

struct KnotProps {
    f0: Option<f64>,
    av: Option<f64>,
    rd: Option<f64>,
    ah: Option<f64>,
    tilt_db: Option<f64>,
    w_nas: Option<f64>,
    nas_pole_hz: Option<f64>,
    nas_zero_hz: Option<f64>,
    nas_zero_direct: Option<bool>,
    allow_nasal_bias: bool,
    w_lat: Option<f64>,
    voiced_stop: Option<f64>,
    creak: Option<f64>,
    formants: FormantTuple,
    bw1: Option<f64>,
    bw2: Option<f64>,
    bw3: Option<f64>,
    bw4: Option<f64>,
}

impl KnotProps {
    fn base(formants: FormantTuple) -> Self {
        Self {
            f0: None,
            av: None,
            rd: None,
            ah: None,
            tilt_db: None,
            w_nas: None,
            nas_pole_hz: None,
            nas_zero_hz: None,
            nas_zero_direct: None,
            allow_nasal_bias: false,
            w_lat: None,
            voiced_stop: None,
            creak: None,
            formants,
            bw1: None,
            bw2: None,
            bw3: None,
            bw4: None,
        }
    }
}

#[inline]
fn cos_smooth(u: f64) -> f64 {
    0.5 - 0.5 * (PI * clamp_f64(u, 0.0, 1.0)).cos()
}

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
fn smooth_max_hz(a: f64, b: f64, k: f64) -> f64 {
    let m = a.max(b);
    let d = (a - b).abs();
    if k * d > 24.0 {
        return m;
    }
    m + (1.0 + (-k * d).exp()).ln() / k
}

#[inline]
fn has_packed_flag(raw_downstep: Option<i32>, flag: i32) -> bool {
    match raw_downstep {
        Some(v) if v >= 64 => (v & flag) != 0,
        _ => false,
    }
}

#[inline]
fn is_interrogative_downstep(raw_downstep: Option<i32>) -> bool {
    has_packed_flag(raw_downstep, FLAG_IN_QUESTION)
}

#[inline]
fn is_comma_cont_downstep(raw_downstep: Option<i32>) -> bool {
    has_packed_flag(raw_downstep, FLAG_COMMA_CONT)
}

#[inline]
fn is_weak_func_downstep(raw_downstep: Option<i32>) -> bool {
    has_packed_flag(raw_downstep, FLAG_WEAK_FUNC)
}

#[inline]
fn is_tone_drill_downstep(raw_downstep: Option<i32>) -> bool {
    has_packed_flag(raw_downstep, FLAG_TONE_DRILL)
}

pub fn eval_mandarin_subglottal_arch(u_phrase: f64, in_question: bool, is_comma_cont: bool) -> f64 {
    let u = clamp_f64(u_phrase, 0.0, 1.0);
    let peak_u = 0.30;
    let start_val = 0.94;
    let peak_val = 1.07;
    let end_val = if in_question {
        0.99
    } else if is_comma_cont {
        0.84
    } else {
        0.82
    };
    if u <= peak_u {
        start_val + (peak_val - start_val) * cos_smooth(u / peak_u)
    } else {
        peak_val + (end_val - peak_val) * cos_smooth((u - peak_u) / (1.0 - peak_u))
    }
}

fn eval_mandarin_syllable_base_av(
    tok: &ParsedPinyinToken,
    syn_info: Option<&MandarinProsodicSyntaxInfo>,
) -> f64 {
    let surf_tone = tok.surface_tone.or(tok.tone).unwrap_or(5);
    let eff_tone = if surf_tone == 40 { 4 } else { surf_tone };
    let phrase_len = tok.phrase_len.unwrap_or(1);
    let in_question = is_interrogative_downstep(tok.downstep_level);
    let is_conn = phrase_len >= 3 && !is_tone_drill_downstep(tok.downstep_level);
    let is_phrase_final = tok.is_phrase_final.unwrap_or(false);
    let is_phrase_initial = tok.is_phrase_initial.unwrap_or(false);
    let foot_role = tok.foot_role.as_deref().unwrap_or("");

    if eff_tone == 5 {
        if syn_info.is_some_and(|s| s.is_final_modal_particle) && phrase_len <= 5 {
            return 0.64;
        }
        return if is_phrase_final { 0.66 } else { 0.70 };
    }
    if !is_conn {
        return if is_phrase_final {
            0.90
        } else if foot_role == "foot_ini" {
            0.95
        } else if foot_role == "foot_fin" {
            0.91
        } else {
            0.88
        };
    }
    if syn_info.is_some_and(|s| s.is_light_bridge_func) {
        return 0.53;
    }
    if foot_role == "weak_ini" || is_weak_func_downstep(tok.downstep_level) {
        return 0.77;
    }
    if foot_role == "foot_mono" {
        return 0.81;
    }
    if syn_info.is_some_and(|s| s.is_verb_bridge_before_boundary) && eff_tone != 1 {
        return 0.79;
    }
    if syn_info.map_or(0, |s| s.sense_boundary_strength) >= 1 {
        return 0.84;
    }
    if is_phrase_final {
        return if in_question {
            0.94
        } else if phrase_len >= 4 {
            0.77
        } else {
            0.85
        };
    }
    let is_penultimate_weak = phrase_len >= 6
        && syn_info.map_or(0, |s| s.syl_idx_in_phrase) + 2 == phrase_len
        && eff_tone != 1
        && eff_tone != 4;
    if is_penultimate_weak {
        return 0.74;
    }
    if foot_role == "foot_ini" {
        if is_phrase_initial && phrase_len >= 6 {
            return if eff_tone == 1 || eff_tone == 4 {
                0.92
            } else {
                0.84
            };
        }
        return if eff_tone == 1 || eff_tone == 4 {
            1.02
        } else {
            0.84
        };
    }
    if foot_role == "foot_fin" {
        return if eff_tone == 1 || eff_tone == 4 {
            0.97
        } else {
            0.85
        };
    }
    0.85
}

#[allow(clippy::too_many_arguments)]
fn compute_mandarin_vowel_tilt_db(
    surface_tone: i32,
    u_rhyme: f64,
    st: f64,
    foot_role: Option<&str>,
    is_connected_phrase: bool,
    has_next_in_phrase: bool,
    in_question: bool,
    effort_tilt_offset_db: f64,
) -> f64 {
    let eff_tone = if surface_tone == 40 { 4 } else { surface_tone };
    let is_prominent =
        matches!(foot_role, Some("foot_ini" | "mono")) || (!is_connected_phrase && eff_tone != 5);

    if eff_tone == 5 {
        if in_question && st > 1.0 {
            return clamp_f64(1.8 - 0.5 * clamp_f64((st - 1.0) / 2.0, 0.0, 1.0), 0.8, 2.2);
        }
        let base_soft = 3.25
            + 1.35 * u_rhyme
            + if !has_next_in_phrase {
                0.65 * u_rhyme
            } else {
                0.0
            }
            + (effort_tilt_offset_db * 0.35).max(0.0);
        return clamp_f64(base_soft, 3.0, 5.8);
    }

    let mut tilt_db = if eff_tone == 1 {
        -1.70 - 0.55 * (PI * u_rhyme).sin() - if is_prominent { 0.35 } else { 0.0 }
    } else if eff_tone == 4 {
        let peak_bell = (-((u_rhyme - 0.14) / 0.28).powi(2)).exp();
        let peak_bright = -(1.95 + if is_prominent { 0.65 } else { 0.25 }) * peak_bell;
        let fall_warmth = 1.25 * clamp_f64((u_rhyme - 0.32) / 0.68, 0.0, 1.0).powf(1.25);
        peak_bright + fall_warmth
    } else if eff_tone == 2 {
        let rise_progress = u_rhyme.powf(1.2);
        0.55 - (2.15 + if is_prominent { 0.30 } else { 0.0 }) * rise_progress
    } else {
        0.85 + 0.65 * (PI * (u_rhyme / 0.80).min(1.0)).sin()
    };

    if in_question && st > 2.2 {
        tilt_db -= 0.45 * clamp_f64((st - 2.2) / 2.2, 0.0, 1.0);
    }

    tilt_db += effort_tilt_offset_db;

    if !has_next_in_phrase && !in_question && u_rhyme > 0.74 {
        let u_tail = (u_rhyme - 0.74) / 0.26;
        let target_sigh = 3.9 + 1.4 * u_tail;
        let w_sigh = cos_smooth(u_tail);
        tilt_db = tilt_db * (1.0 - w_sigh) + target_sigh * w_sigh;
    }

    clamp_f64(tilt_db, -2.8, 6.0)
}

fn compile_from_parsed_tokens(
    mut tokens: Vec<ParsedPinyinToken>,
    overrides: Option<&MandarinCompileOverrides>,
) -> Result<CompileMandarinResult, String> {
    let default_ov = MandarinCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);

    let voice = ov.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;

    let user_f0_scale = clamp_or(ov.f0_scale, 0.7, 1.4, 1.0);
    let f0_scale = user_f0_scale * profile.f0_scale;
    let f0_span = clamp_or(ov.f0_span, 0.5, 1.6, 1.0) * profile.f0_span_mul;
    let rd_bias = clamp_or(ov.rd_bias, -0.5, 0.7, 0.0);
    let vt_scale = clamp_or(ov.vt_scale, 0.82, 1.18, 1.0);
    let speed = clamp_or(ov.speed, 0.5, 2.5, 1.0);
    let vot_bias_sec = clamp_or(ov.vot_bias_ms, -30.0, 40.0, 0.0) * 0.001;
    let nasal_bias = clamp_or(ov.nasal_bias, -0.4, 0.4, 0.0);
    let tone_sandhi = ov.tone_sandhi.unwrap_or(true);
    let lexical_neutral_tone = ov.lexical_neutral_tone.unwrap_or(true);
    let noise_floor_db = ov.noise_floor_db.filter(|v| v.is_finite());

    let fast_voiceless_clarity_db = if speed > 1.3 {
        0.50 + 1.25 * clamp_f64((speed - 1.3) / 1.2, 0.0, 1.0)
    } else {
        0.0
    };
    let fast_voiceless_clarity_gain = if fast_voiceless_clarity_db > 0.0 {
        db_to_gain(fast_voiceless_clarity_db)
    } else {
        1.0
    };

    let v_shift = ov.vowel_formant_shift.unwrap_or_default();
    let f1_mul = clamp_or(v_shift.f1_scale, 0.7, 1.4, 1.0);
    let f2_mul = clamp_or(v_shift.f2_scale, 0.7, 1.4, 1.0);
    let f3_mul = clamp_or(v_shift.f3_scale, 0.75, 1.3, 1.0);

    let [p_f1, p_f2, p_f3, p_f4] = profile.formant_scale;
    let [p_bw1, p_bw2, p_bw3, p_bw4] = profile.bw_scale;
    let inv_vt = 1.0 / vt_scale;
    // Male specs in CONSONANT_SPECS_MALE already bake in 0.85 locus & 0.91 spectral gender scaling.
    let spec_locus_scale = inv_vt;
    let locus_base_scale = (if gender == VoiceGender::Male {
        0.85
    } else {
        1.0
    }) * inv_vt;
    let spec_freq_scale = inv_vt * profile.high_formant_scale;
    let cons_freq_scale = (if gender == VoiceGender::Male {
        0.91
    } else {
        1.0
    }) * inv_vt
        * profile.high_formant_scale;
    let f0_ref_base = if gender == VoiceGender::Male {
        136.0
    } else {
        232.0
    };
    let f0_ref = f0_ref_base * f0_scale;
    let base_rd = if gender == VoiceGender::Male {
        0.90
    } else {
        0.96
    };
    let bw_base: FormantTuple = if gender == VoiceGender::Male {
        [66.0 * p_bw1, 90.0 * p_bw2, 132.0 * p_bw3, 195.0 * p_bw4]
    } else {
        [72.0 * p_bw1, 100.0 * p_bw2, 148.0 * p_bw3, 220.0 * p_bw4]
    };
    let nas_pole_base = (if gender == VoiceGender::Male {
        245.0
    } else {
        272.0
    }) * inv_vt
        * p_f1;
    let nas_zero_n = (if gender == VoiceGender::Male {
        1520.0
    } else {
        1750.0
    }) * inv_vt
        * p_f2;
    // Velar /ŋ/ has negligible anterior oral side-branch -> high antiformant bypass (~2780 M / ~3200 F)
    // paired with wide nasal murmur bandwidths & abrupt <= 6 ms closure landmark.
    let nas_zero_ng = (if gender == VoiceGender::Male {
        2780.0
    } else {
        3200.0
    }) * inv_vt
        * p_f3;

    let plan_vt_scale = if matches!(voice, PhoneticsVoice::Female | PhoneticsVoice::Male) {
        vt_scale
    } else {
        clamp_f64(vt_scale / profile.high_formant_scale, 0.76, 1.28)
    };

    let scale_locus_tuple = |loc: FormantTuple| -> FormantTuple {
        [
            loc[0] * spec_locus_scale * p_f1,
            loc[1] * spec_locus_scale * p_f2,
            loc[2] * spec_locus_scale * p_f3,
            loc[3] * spec_locus_scale * p_f4,
        ]
    };

    let first_syl_idx = tokens
        .iter()
        .position(|tk| tk.kind == PinyinTokenKind::Syllable);
    let Some(first_syl_i) = first_syl_idx else {
        return Err(
            "无法解析普通话输入：未找到有效汉字或带调拼音，请检查输入（如“你好世界”或“ni3 hao3”）。"
                .to_string(),
        );
    };

    let prosody_ctx = ov.prosody_context;
    let ctx_decl_st = prosody_ctx.map_or(0.0, |c| {
        if c.declination_offset_st.is_finite() {
            c.declination_offset_st.clamp(-6.0, 6.0)
        } else {
            0.0
        }
    });
    let ctx_is_clause_initial = prosody_ctx.is_none_or(|c| c.is_clause_initial);
    let ctx_is_clause_final = prosody_ctx.is_none_or(|c| c.is_clause_final);

    apply_tone_sandhi_with_context(&mut tokens, tone_sandhi, lexical_neutral_tone, prosody_ctx);
    let syntax_prosody_vec = classify_mandarin_prosodic_syntax(&tokens);

    let seed = match ov.seed {
        Some(s) => s,
        None => {
            let sig_str = tokens
                .iter()
                .map(|t| {
                    if t.kind == PinyinTokenKind::Syllable {
                        t.pinyin.as_deref().unwrap_or("")
                    } else {
                        "|"
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut h: u32 = 2_166_136_261;
            for b in sig_str.bytes() {
                h ^= b as u32;
                h = h.wrapping_mul(16_777_619);
            }
            h
        }
    };

    let mut knots: Vec<SynthesisKnot> = Vec::new();
    let mut landmarks: Vec<f64> = Vec::new();
    let mut stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut syllables_gt: Vec<GroundTruthSyllable> = Vec::new();
    let mut phones_gt: Vec<GroundTruthPhone> = Vec::new();
    let mut events_gt: Vec<GroundTruthEvent> = Vec::new();

    let get_vowel_formants = |key: &str, apply_vowel_shift: bool| -> FormantTuple {
        let raw = vowel_formant_by_gender(gender, key)
            .or_else(|| vowel_formant_by_gender(gender, "a_back"))
            .unwrap_or([750.0, 1200.0, 2600.0, 3600.0]);
        [
            raw[0] * inv_vt * p_f1 * if apply_vowel_shift { f1_mul } else { 1.0 },
            raw[1] * inv_vt * p_f2 * if apply_vowel_shift { f2_mul } else { 1.0 },
            raw[2] * inv_vt * p_f3 * if apply_vowel_shift { f3_mul } else { 1.0 },
            raw[3] * inv_vt * p_f4,
        ]
    };

    let apply_high_pitch_vowel_f1_floor =
        |formants: FormantTuple, f0_hz: f64, av_val: f64| -> FormantTuple {
            if f0_hz > 260.0 && av_val > 0.04 {
                let f1_floor = 1.065 * f0_hz;
                let f1_tracked =
                    (formants[1] - 180.0).min(smooth_max_hz(formants[0], f1_floor, 0.08));
                return [f1_tracked, formants[1], formants[2], formants[3]];
            }
            formants
        };

    let f0_from_st = |st: f64| -> f64 {
        clamp_f64(
            f0_ref * 2.0_f64.powf(((st + ctx_decl_st) * f0_span) / 12.0),
            44.0,
            580.0,
        )
    };

    let glottal_fallback =
        consonant_spec_by_gender(gender, "glottal").expect("glottal spec must exist");

    let mut push_knot = |raw_t: f64, props: KnotProps| {
        let f = props.formants;
        let min_t = knots.last().map_or(0.0, |k| k.t + 1e-4);
        let t = if !knots.is_empty() && raw_t < min_t {
            min_t
        } else {
            raw_t.max(min_t)
        };
        let creak_val = clamp_f64(props.creak.unwrap_or(0.0), 0.0, 1.0);
        knots.push(SynthesisKnot {
            t,
            f0: Some(props.f0.unwrap_or(f0_ref)),
            av: Some(clamp_f64(props.av.unwrap_or(0.0), 0.0, 1.15)),
            rd: Some(clamp_f64(
                props.rd.unwrap_or(base_rd) + profile.rd_offset + rd_bias,
                0.55,
                2.45,
            )),
            ah: Some(clamp_f64(props.ah.unwrap_or(0.0), 0.0, 1.1)),
            tilt_db: Some(clamp_f64(props.tilt_db.unwrap_or(0.0), -4.0, 10.0)),
            w_nas: Some(clamp_f64(
                props.w_nas.unwrap_or(0.0)
                    + if props.allow_nasal_bias {
                        nasal_bias
                    } else {
                        0.0
                    },
                0.0,
                1.0,
            )),
            nas_pole_hz: props.nas_pole_hz,
            nas_zero_hz: Some(props.nas_zero_hz.unwrap_or(nas_zero_n)),
            nas_zero_direct: props.nas_zero_direct,
            w_lat: Some(clamp_f64(props.w_lat.unwrap_or(0.0), 0.0, 1.0)),
            voiced_stop: Some(clamp_f64(props.voiced_stop.unwrap_or(0.0), 0.0, 1.0)),
            creak: Some(creak_val),
            creak_irregularity: if creak_val > 0.04 { Some(0.18) } else { None },
            subharmonic_mix: if creak_val > 0.05 { Some(0.14) } else { None },
            f1: Some(f[0]),
            f2: Some(f[1]),
            f3: Some(f[2]),
            f4: Some(f[3]),
            bw1: Some(props.bw1.map_or(bw_base[0], |b| b * p_bw1)),
            bw2: Some(props.bw2.map_or(bw_base[1], |b| b * p_bw2)),
            bw3: Some(props.bw3.map_or(bw_base[2], |b| b * p_bw3)),
            bw4: Some(props.bw4.map_or(bw_base[3], |b| b * p_bw4)),
            ..SynthesisKnot::default()
        });
    };

    let lead_sil_base = if ctx_is_clause_initial { 0.080 } else { 0.032 };
    let tail_sil_base = if ctx_is_clause_final { 0.110 } else { 0.042 };
    let lead_sil = if (speed - 1.0).abs() < 1e-12 {
        lead_sil_base
    } else {
        lead_sil_base / speed.powf(0.70)
    };
    let tail_sil = if (speed - 1.0).abs() < 1e-12 {
        tail_sil_base
    } else {
        tail_sil_base / speed.powf(0.70)
    };

    let mut cursor = lead_sil;
    let mut prev_tone: i32 = 1;
    let mut prev_end_st: Option<f64> = None;
    let mut prev_ended_voiced = false;
    let mut prev_had_nasal_coda = false;
    let mut prev_end_av = 0.0_f64;
    let mut prev_final = String::new();
    let mut prev_formants: FormantTuple;

    let resolve_syllable_silent_prep =
        |syl_idx: usize, ref_prev_tone: i32| -> (f64, f64, f64, FormantTuple) {
            let syl_tok = &tokens[syl_idx];
            let s_ini = syl_tok.initial.as_deref().unwrap_or("");
            let s_fin = syl_tok.final_str.as_deref().unwrap_or("a");
            let s_surf_tone = syl_tok.surface_tone.or(syl_tok.tone).unwrap_or(5);
            let s_tc = eval_tone_contour(
                s_surf_tone,
                0.0,
                ref_prev_tone,
                syl_tok.phrase_pos.unwrap_or(0.0),
                syl_tok.downstep_level.unwrap_or(0) as f64,
                syl_tok.is_phrase_final.unwrap_or(false),
                None,
                syl_tok.phrase_len.unwrap_or(1),
            );
            let s_f0 = f0_from_st(s_tc.st);
            let s_ini_code = select_initial_code(s_ini, s_fin);
            let s_spec = consonant_spec_by_gender(gender, s_ini_code).unwrap_or(glottal_fallback);
            let s_decomp = decompose_final_with_context(s_ini, s_fin, s_surf_tone);
            let s_first_v_form = get_vowel_formants(s_decomp.segments[0].v, true);
            let s_raw_locus = s_spec.locus.map_or(s_first_v_form, scale_locus_tuple);
            let s_is_velar = s_ini_code == "g" || s_ini_code == "k";
            let s_formants = if s_is_velar {
                [
                    s_raw_locus[0],
                    0.58 * s_raw_locus[1] + 0.42 * s_first_v_form[1],
                    0.82 * s_raw_locus[2] + 0.18 * s_first_v_form[2],
                    s_raw_locus[3],
                ]
            } else {
                s_raw_locus
            };
            let s_syn_info = syntax_prosody_vec[syl_idx].as_ref();
            let s_phr_len = syl_tok.phrase_len.unwrap_or(1);
            let s_is_conn = s_phr_len >= 3 && !is_tone_drill_downstep(syl_tok.downstep_level);
            let s_in_q = is_interrogative_downstep(syl_tok.downstep_level);
            let s_is_comma = is_comma_cont_downstep(syl_tok.downstep_level);
            let mut s_effort_tilt = 0.0;
            if s_is_conn && s_surf_tone != 5 {
                let s_u0 = if s_phr_len > 1 {
                    (s_syn_info.map_or(0, |s| s.syl_idx_in_phrase) as f64) / (s_phr_len as f64)
                } else {
                    0.0
                };
                let s_arch0 = eval_mandarin_subglottal_arch(s_u0, s_in_q, s_is_comma);
                let s_av0 = clamp_f64(
                    eval_mandarin_syllable_base_av(syl_tok, s_syn_info) * s_arch0,
                    0.68,
                    1.04,
                );
                let s_effort_db = 20.0 * (s_av0 / 0.90).max(0.55).log10();
                s_effort_tilt = clamp_f64(-0.68 * s_effort_db, -0.85, 1.45);
            }
            let has_next_in_phr = match s_syn_info {
                Some(si) => si.syl_idx_in_phrase + 1 < si.phrase_syl_count,
                None => !syl_tok.is_phrase_final.unwrap_or(false),
            };
            let s_tilt = compute_mandarin_vowel_tilt_db(
                s_surf_tone,
                0.0,
                s_tc.st,
                syl_tok.foot_role.as_deref(),
                s_is_conn,
                has_next_in_phr,
                s_in_q,
                s_effort_tilt,
            );
            (s_f0, s_spec.onset_rd, s_tilt, s_formants)
        };

    let (first_f0, first_rd, first_tilt, first_formants) =
        resolve_syllable_silent_prep(first_syl_i, 1);
    push_knot(
        0.0,
        KnotProps {
            f0: Some(first_f0),
            av: Some(0.0),
            rd: Some(1.32),
            tilt_db: Some(first_tilt),
            ..KnotProps::base(first_formants)
        },
    );
    if lead_sil >= 0.032 {
        push_knot(
            lead_sil * 0.45,
            KnotProps {
                f0: Some(first_f0),
                av: Some(0.0),
                rd: Some(first_rd),
                tilt_db: Some(first_tilt),
                ..KnotProps::base(first_formants)
            },
        );
    }
    prev_formants = first_formants;

    let mut target_guide_segments: Vec<TargetGuideSegment> = Vec::new();

    let add_phone =
        |phones: &mut Vec<GroundTruthPhone>, xmin: f64, xmax: f64, text: &str, role: &str| {
            if xmax - xmin < 1e-4 {
                return;
            }
            if let Some(last) = phones.last_mut() {
                if xmin > last.xmax + 1e-4 {
                    if last.role == "silence" && last.text.is_empty() {
                        last.xmax = xmin;
                    } else {
                        let prev_max = last.xmax;
                        phones.push(GroundTruthPhone {
                            xmin: prev_max,
                            xmax: xmin,
                            text: String::new(),
                            role: "silence".to_string(),
                        });
                    }
                }
            } else if xmin > 1e-4 {
                phones.push(GroundTruthPhone {
                    xmin: 0.0,
                    xmax: xmin,
                    text: String::new(),
                    role: "silence".to_string(),
                });
            }
            let start = phones.last().map_or(xmin, |l| l.xmax);
            if xmax > start + 1e-4 {
                if role == "silence" && text.is_empty() {
                    if let Some(last) = phones.last_mut() {
                        if last.role == "silence" && last.text.is_empty() {
                            last.xmax = xmax;
                            return;
                        }
                    }
                }
                phones.push(GroundTruthPhone {
                    xmin: start,
                    xmax,
                    text: text.to_string(),
                    role: role.to_string(),
                });
            }
        };

    for tok_idx in 0..tokens.len() {
        let tok = &tokens[tok_idx];

        if tok.kind == PinyinTokenKind::Pause {
            let prev_clause_len =
                if tok_idx > 0 && tokens[tok_idx - 1].kind == PinyinTokenKind::Syllable {
                    tokens[tok_idx - 1].phrase_len.unwrap_or(0)
                } else {
                    0
                };
            let base_pause_sec = tok.duration_sec.unwrap_or(0.13);
            let long_clause_breath_mul = if prev_clause_len >= 8 && base_pause_sec <= 0.29 {
                1.46
            } else {
                1.0
            };
            let pause_dur = (base_pause_sec * long_clause_breath_mul) / speed;
            let t_pause_start = cursor;
            let t_pause_end = cursor + pause_dur;

            let next_after_pause = (tok_idx + 1..tokens.len())
                .find(|&look| tokens[look].kind == PinyinTokenKind::Syllable);

            let pause_exit_f0 = prev_end_st.map_or(f0_ref * 0.92, |st| f0_from_st(st) * 0.96);
            let next_prep = next_after_pause.map(|ni| resolve_syllable_silent_prep(ni, prev_tone));
            let (target_pause_f0, target_pause_rd, target_pause_tilt, target_pause_formants) =
                match next_prep {
                    Some((nf0, nrd, ntilt, nform)) => (nf0, nrd, ntilt, nform),
                    None => (f0_ref * 0.94, 1.38, 4.8, prev_formants),
                };

            let t_early = t_pause_start + (pause_dur * 0.20).min(0.012);
            let min_advance_sec = (pause_dur * 0.55).min((pause_dur * 0.55).max(0.028));
            let t_pre_anchor = (t_early + 0.006)
                .max((t_pause_start + pause_dur * 0.45).min(t_pause_end - min_advance_sec));
            let t_pre_end = (t_pre_anchor + 0.004).max(t_pause_end - 0.006);

            push_knot(
                t_early,
                KnotProps {
                    f0: Some(pause_exit_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(1.38),
                    tilt_db: Some(5.2),
                    ..KnotProps::base(prev_formants)
                },
            );
            push_knot(
                t_pre_anchor,
                KnotProps {
                    f0: Some(target_pause_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(0.5 * (1.38 + target_pause_rd)),
                    tilt_db: Some(0.5 * (4.2 + target_pause_tilt)),
                    ..KnotProps::base(blend_formants(prev_formants, target_pause_formants, 0.55))
                },
            );
            push_knot(
                t_pre_end,
                KnotProps {
                    f0: Some(target_pause_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(target_pause_rd),
                    tilt_db: Some(target_pause_tilt),
                    ..KnotProps::base(target_pause_formants)
                },
            );

            add_phone(&mut phones_gt, t_pause_start, t_pause_end, "", "silence");
            cursor = t_pause_end;
            prev_ended_voiced = false;
            prev_had_nasal_coda = false;
            prev_end_av = 0.0;
            prev_end_st = None;
            prev_final.clear();
            prev_formants = target_pause_formants;
            continue;
        }

        let tok_initial = tok.initial.as_deref().unwrap_or("");
        let tok_final = tok.final_str.as_deref().unwrap_or("a");
        let tok_marked = tok
            .marked
            .as_deref()
            .or(tok.pinyin.as_deref())
            .unwrap_or("");
        let tok_tone = tok.tone.unwrap_or(5);
        let tok_surface_tone = tok.surface_tone.unwrap_or(tok_tone);
        let tok_phrase_pos = tok.phrase_pos.unwrap_or(0.0);
        let tok_downstep = tok.downstep_level;
        let tok_downstep_f64 = tok_downstep.unwrap_or(0) as f64;
        let tok_is_phrase_initial = tok.is_phrase_initial.unwrap_or(false);
        let tok_is_phrase_final = tok.is_phrase_final.unwrap_or(false);
        let tok_phrase_len = tok.phrase_len.unwrap_or(1);
        let tok_in_question = is_interrogative_downstep(tok_downstep);

        let ini_code = select_initial_code(tok_initial, tok_final);
        let spec = consonant_spec_by_gender(gender, ini_code).unwrap_or(glottal_fallback);
        let phone_label = spec.phone_label.unwrap_or(spec.label);
        let decomp = decompose_final_with_context(tok_initial, tok_final, tok_surface_tone);
        let segs = &decomp.segments;
        let coda = decomp.coda;
        let is_high_zero_final = tok_initial.is_empty()
            && matches!(tok_final.as_bytes().first(), Some(b'i' | b'u' | b'v'));

        let next_tok = tokens.get(tok_idx + 1);
        let has_next_in_phrase = next_tok.is_some_and(|nt| nt.kind == PinyinTokenKind::Syllable);
        let next_initial = if has_next_in_phrase {
            next_tok.and_then(|nt| nt.initial.as_deref()).unwrap_or("")
        } else {
            ""
        };
        let next_final = if has_next_in_phrase {
            next_tok
                .and_then(|nt| nt.final_str.as_deref())
                .unwrap_or("a")
        } else {
            "a"
        };
        let next_spec = if has_next_in_phrase {
            consonant_spec_by_gender(gender, select_initial_code(next_initial, next_final))
        } else {
            None
        };
        let next_starts_voiceless = next_spec.is_some_and(|ns| ns.manner.is_voiceless_onset());
        let next_is_glide_or_high_zero = has_next_in_phrase
            && (next_spec.is_some_and(|ns| ns.manner == ConsonantMannerType::Glide)
                || (next_initial.is_empty()
                    && matches!(next_final.as_bytes().first(), Some(b'i' | b'u' | b'v'))));
        let next_first_vowel_form: Option<FormantTuple> = if has_next_in_phrase {
            let ns_tone = next_tok.and_then(|nt| nt.surface_tone).unwrap_or(1);
            let nd = decompose_final_with_context(next_initial, next_final, ns_tone);
            Some(get_vowel_formants(nd.segments[0].v, true))
        } else {
            None
        };
        let next_locus_form: Option<FormantTuple> = match next_spec.and_then(|ns| ns.locus) {
            Some(loc) => Some(scale_locus_tuple(loc)),
            None => next_first_vowel_form,
        };

        let syn_info = syntax_prosody_vec[tok_idx].as_ref();
        let syl_idx_in_phrase = syn_info.map_or(0, |s| s.syl_idx_in_phrase);
        let is_tone_drill = is_tone_drill_downstep(tok_downstep);
        let tok_is_comma_cont = is_comma_cont_downstep(tok_downstep);
        let is_connected_phrase = tok_phrase_len >= 3;
        let is_neutral = tok_surface_tone == 5;
        let next_is_clitic =
            has_next_in_phrase && next_tok.and_then(|nt| nt.surface_tone) == Some(5);

        let non_final_cit_core = if tok_surface_tone == 3 {
            0.194
        } else if tok_surface_tone == 4 {
            0.164
        } else {
            0.180
        };
        let non_final_cit_coda = if coda.is_some() { 0.030 } else { 0.0 };
        let non_final_cit_tri = if segs.len() >= 3 { 0.018 } else { 0.0 };
        let non_final_cit_total = non_final_cit_core + non_final_cit_coda + non_final_cit_tri;

        let is_erhua = tok_final.len() >= 2 && tok_final.ends_with('r') && tok_final != "er";
        let is_open_compound_neutral = is_neutral
            && matches!(
                tok_final,
                "iang" | "uang" | "ian" | "uan" | "ia" | "ua" | "iao" | "uai" | "ang" | "an"
            );

        let mut rhyme_base = if is_neutral {
            if is_open_compound_neutral {
                if tok_is_phrase_final {
                    0.162
                } else {
                    0.152
                }
            } else if coda.is_some() {
                if tok_is_phrase_final {
                    0.138
                } else {
                    0.128
                }
            } else if tok_is_phrase_final {
                if syn_info.is_some_and(|s| s.is_final_modal_particle) && tok_phrase_len <= 5 {
                    0.114
                } else {
                    0.120
                }
            } else {
                0.104
            }
        } else if !is_connected_phrase {
            if tok_is_phrase_final {
                let mut rb = if tok_surface_tone == 3 {
                    0.264
                } else if tok_surface_tone == 4 {
                    0.216
                } else {
                    0.242
                };
                if coda.is_some() {
                    rb += 0.052;
                }
                if segs.len() >= 3 {
                    rb += 0.026;
                }
                rb
            } else {
                non_final_cit_total
            }
        } else if is_tone_drill {
            non_final_cit_total * if tok_is_phrase_final { 1.12 } else { 0.80 }
        } else {
            let sb = syn_info.map_or(0, |s| s.sense_boundary_strength);
            let next_sb = if has_next_in_phrase {
                syntax_prosody_vec
                    .get(tok_idx + 1)
                    .and_then(|o| o.as_ref())
                    .map_or(0, |s| s.sense_boundary_strength)
            } else {
                0
            };
            let foot_role_str = tok.foot_role.as_deref().unwrap_or("");
            let is_penultimate_foot_ini = tok_phrase_len >= 6
                && syl_idx_in_phrase + 2 == tok_phrase_len
                && foot_role_str == "foot_ini";

            let tok_is_non_clause_final =
                tok_downstep.is_some_and(|d| (d & FLAG_NON_CLAUSE_FINAL) != 0);
            let prosodic_mul = if tok_is_phrase_final {
                if tok_is_non_clause_final {
                    0.92
                } else if tok_phrase_len >= 8 {
                    if tok_surface_tone == 3 {
                        1.29
                    } else {
                        1.26
                    }
                } else if tok_phrase_len >= 6 {
                    if tok_surface_tone == 3 {
                        1.20
                    } else {
                        1.17
                    }
                } else if tok_surface_tone == 3 {
                    1.14
                } else {
                    1.11
                }
            } else if sb == 2 {
                if tok_surface_tone == 4 {
                    1.11
                } else {
                    1.02
                }
            } else if sb == 1 {
                if tok_phrase_len >= 8 {
                    0.96
                } else {
                    0.85
                }
            } else if syn_info.is_some_and(|s| s.is_light_bridge_func) {
                0.55
            } else if foot_role_str == "foot_fin" {
                if tok_phrase_len >= 8 {
                    0.88
                } else if tok_phrase_len >= 7 {
                    0.83
                } else {
                    0.82
                }
            } else if next_is_clitic {
                if tok_phrase_len >= 7 {
                    0.74
                } else {
                    0.78
                }
            } else if foot_role_str == "foot_ini" {
                if tok_is_phrase_initial {
                    if tok_phrase_len >= 8 {
                        0.68
                    } else if tok_phrase_len >= 7 {
                        0.72
                    } else {
                        0.76
                    }
                } else if syn_info.is_some_and(|s| s.is_verb_bridge_before_boundary) {
                    if next_sb == 2 {
                        0.59
                    } else if tok_surface_tone == 1 {
                        0.705
                    } else {
                        0.65
                    }
                } else if is_penultimate_foot_ini {
                    if tok_phrase_len >= 8 {
                        0.58
                    } else {
                        0.63
                    }
                } else if tok_phrase_len >= 6 {
                    if tok_surface_tone == 1 || tok_surface_tone == 4 {
                        0.67
                    } else {
                        0.63
                    }
                } else {
                    0.75
                }
            } else if tok_phrase_len >= 6 {
                0.62
            } else {
                0.72
            };
            non_final_cit_total * prosodic_mul
        };
        if is_erhua {
            rhyme_base += 0.044;
        }
        // P2 intrinsic vowel duration scaling: open /a/ & diphthongs > mid > high/apical monophthongs
        if !is_neutral && !is_tone_drill {
            let intrinsic_mul = match tok_final {
                "ai" | "ao" | "iao" | "uai" => 1.06,
                "a" | "ia" | "ua" | "an" | "ian" | "uan" | "van" | "ang" | "iang" | "uang" => 1.03,
                "ei" | "ou" | "ie" | "ve" | "uo" | "iu" | "iou" | "ui" | "uei" => 1.02,
                "i" | "u" | "v" | "in" | "ing" | "vn" => 0.96,
                _ => 1.0,
            };
            rhyme_base *= intrinsic_mul;
        }

        let nominal_rhyme_dur = rhyme_base / speed;
        let rhyme_dur = if speed <= 1.0 {
            nominal_rhyme_dur
        } else {
            (rhyme_base / speed.powf(0.94)).max(if is_neutral { 0.044 } else { 0.062 })
        };

        let prev_was_major_sense_boundary = tok_idx > 0
            && tokens[tok_idx - 1].kind == PinyinTokenKind::Syllable
            && syntax_prosody_vec[tok_idx - 1]
                .as_ref()
                .map_or(0, |s| s.sense_boundary_strength)
                == 2;
        let next_is_major_sense_boundary = has_next_in_phrase
            && syntax_prosody_vec
                .get(tok_idx + 1)
                .and_then(|o| o.as_ref())
                .map_or(0, |s| s.sense_boundary_strength)
                == 2;

        let cons_dur_mul = if is_neutral {
            0.58
        } else if is_connected_phrase {
            if tok_is_phrase_initial {
                0.84
            } else if prev_was_major_sense_boundary {
                1.12
            } else if tok_is_phrase_final {
                0.84
            } else if syn_info.is_some_and(|s| s.is_light_bridge_func) {
                0.60
            } else if syn_info.map_or(0, |s| s.sense_boundary_strength) == 2 {
                0.78
            } else if tok.foot_role.as_deref() == Some("foot_ini") {
                if next_is_major_sense_boundary {
                    0.58
                } else if tok_phrase_len >= 6 && syl_idx_in_phrase + 2 == tok_phrase_len {
                    0.58
                } else if tok_phrase_len >= 6 && tok_surface_tone != 1 && tok_surface_tone != 4 {
                    0.62
                } else {
                    0.77
                }
            } else {
                0.66
            }
        } else {
            1.0
        };

        let cons_speed_scale = if speed > 1.0 {
            let short_rhyme_agility = if nominal_rhyme_dur >= 0.160 {
                1.0
            } else if nominal_rhyme_dur <= 0.070 {
                0.84
            } else {
                1.0 - 0.16 * cos_smooth((0.160 - nominal_rhyme_dur) / 0.090)
            };
            (speed.powf(-0.92) * short_rhyme_agility).max(0.35)
        } else if speed < 1.0 {
            speed.powf(-0.72)
        } else {
            1.0
        };

        let cons_amp_mul = if is_neutral {
            if tok_is_phrase_final {
                0.88
            } else {
                0.78
            }
        } else if is_connected_phrase && !tok_is_phrase_initial {
            0.92
        } else {
            1.0
        };
        let voiceless_cons_amp_mul = cons_amp_mul * fast_voiceless_clarity_gain;

        let scale_dur = |sec: f64| -> f64 {
            if (speed - 1.0).abs() < 1e-12 {
                sec.max(0.003)
            } else {
                (sec * cons_speed_scale).max(0.0025)
            }
        };
        let scale_cons_dur = |sec: f64| -> f64 {
            if (speed - 1.0).abs() < 1e-12 {
                (sec * cons_dur_mul).max(0.003)
            } else {
                (sec * cons_dur_mul * cons_speed_scale).max(0.0025)
            }
        };

        let first_v_form = get_vowel_formants(segs[0].v, true);
        let raw_locus = spec.locus.map_or(first_v_form, scale_locus_tuple);
        let is_velar = ini_code == "g" || ini_code == "k";
        let locus_form: FormantTuple = if is_velar {
            [
                raw_locus[0],
                0.58 * raw_locus[1] + 0.42 * first_v_form[1],
                0.82 * raw_locus[2] + 0.18 * first_v_form[2],
                raw_locus[3],
            ]
        } else {
            raw_locus
        };

        let tone_start = eval_tone_contour(
            tok_surface_tone,
            0.0,
            prev_tone,
            tok_phrase_pos,
            tok_downstep_f64,
            tok_is_phrase_final,
            prev_end_st,
            tok_phrase_len,
        );
        let f0_start = f0_from_st(tone_start.st);
        let prev_end_f0 = prev_end_st.map_or(f0_start, f0_from_st);
        let base_role_av = eval_mandarin_syllable_base_av(tok, syn_info);

        let eval_syl_subglottal_at = |u_rh: f64| -> (f64, f64, f64) {
            if !is_connected_phrase || is_tone_drill {
                return (base_role_av, 0.0, 0.0);
            }
            let u_phr = if tok_phrase_len > 1 {
                clamp_f64(
                    ((syl_idx_in_phrase as f64) + u_rh) / (tok_phrase_len as f64),
                    0.0,
                    1.0,
                )
            } else {
                0.5
            };
            let arch = eval_mandarin_subglottal_arch(u_phr, tok_in_question, tok_is_comma_cont);
            if is_neutral {
                let neu_av = clamp_f64(base_role_av * (0.94 + 0.08 * arch), 0.64, 0.73);
                let tail_u = if !tok_in_question && u_phr > 0.70 {
                    cos_smooth((u_phr - 0.70) / 0.30)
                } else {
                    0.0
                };
                return (neu_av, 0.85 * tail_u, tail_u);
            }
            let eff_t = if tok_surface_tone == 40 {
                4
            } else {
                tok_surface_tone
            };
            let t4_crest = if eff_t == 4 {
                1.0 + 0.06 * (-((u_rh - 0.14) / 0.22).powi(2)).exp()
            } else {
                1.0
            };
            let inst_av = clamp_f64(base_role_av * arch * t4_crest, 0.48, 1.06);
            let effort_db = 20.0 * (inst_av / 0.90).max(0.55).log10();
            let raw_tail_u = if !tok_in_question && u_phr > 0.70 {
                cos_smooth((u_phr - 0.70) / 0.30)
            } else {
                0.0
            };
            let high_crest_gate = if eff_t == 4 {
                clamp_f64((u_rh - 0.26) / 0.54, 0.0, 1.0)
            } else {
                1.0
            };
            let tail_u = raw_tail_u * high_crest_gate;
            let raw_effort_tilt = -0.72 * effort_db + 0.85 * tail_u;
            let effort_tilt = if raw_effort_tilt > 0.0 {
                clamp_f64(raw_effort_tilt * high_crest_gate, -0.90, 1.95)
            } else {
                clamp_f64(raw_effort_tilt, -0.90, 1.95)
            };
            (inst_av, effort_tilt, tail_u)
        };

        let (_, onset_effort_tilt, _) = eval_syl_subglottal_at(0.0);
        let onset_tilt_target = compute_mandarin_vowel_tilt_db(
            tok_surface_tone,
            0.0,
            tone_start.st,
            tok.foot_role.as_deref(),
            is_connected_phrase && !is_tone_drill,
            has_next_in_phrase,
            tok_in_question,
            onset_effort_tilt,
        );

        let t_syl_audible_start: f64;
        let t_voicing_onset: f64;
        let mut onset_f0_boost = 1.0_f64;
        let open_glot_bw1 = (if gender == VoiceGender::Male {
            198.0
        } else {
            218.0
        }) * p_bw1;
        let open_glot_bw2 = (if gender == VoiceGender::Male {
            148.0
        } else {
            165.0
        }) * p_bw2;
        let mut handoff_vowel_frac = 0.0_f64;
        let mut onset_ah_carry = 0.0_f64;
        let has_prev_syl_in_phrase =
            tok_idx > 0 && tokens[tok_idx - 1].kind == PinyinTokenKind::Syllable;

        let coart_peak1_end = spec.peaks.map(|pk| {
            0.90 * (pk[0] * spec_freq_scale)
                + 0.10 * (pk[0] * 0.78 * spec_freq_scale).max(first_v_form[2])
        });
        let coart_peak2_end = spec.peaks.map(|pk| {
            0.92 * (pk[1] * spec_freq_scale)
                + 0.08 * (pk[1] * 0.82 * spec_freq_scale).max(first_v_form[3])
        });

        let spec_bp = spec.bp.unwrap_or([360.0, 2900.0]);
        let spec_peaks = spec.peaks.unwrap_or([850.0, 1820.0]);
        let bp_scale = if spec.bp.is_some() {
            spec_freq_scale
        } else {
            cons_freq_scale
        };
        let pk_scale = if spec.peaks.is_some() {
            spec_freq_scale
        } else {
            cons_freq_scale
        };
        let bw_scale = if spec.bw.is_some() {
            spec_freq_scale
        } else {
            cons_freq_scale
        };
        let env_scale = cons_speed_scale.min(1.0);

        match spec.manner {
            ConsonantMannerType::StopUnasp => {
                let cl_dur = scale_cons_dur(
                    spec.closure_sec.unwrap_or(0.046)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.88
                        } else {
                            1.0
                        },
                );
                let burst_dur = scale_dur(spec.burst_sec.unwrap_or(0.008));
                let vot_base_1x =
                    clamp_f64(spec.vot_sec.unwrap_or(0.018) * cons_dur_mul, 0.014, 0.026);
                let vot_dur = if (speed - 1.0).abs() < 1e-12 {
                    vot_base_1x
                } else {
                    (vot_base_1x * cons_speed_scale).max(0.005)
                };
                let t_cl_start = cursor;
                let t_rel = t_cl_start + cl_dur;
                let t_voi = t_rel + vot_dur;

                handoff_vowel_frac = 0.28;
                onset_ah_carry = 0.025 * cons_amp_mul;
                stop_closures.push(StopClosureInterval {
                    start: t_cl_start,
                    end: t_rel,
                    fade_in_ms: Some(3.0),
                    fade_out_ms: Some(2.2),
                    ..StopClosureInterval::default()
                });
                push_knot(
                    t_cl_start + 0.002,
                    KnotProps {
                        f0: Some(if has_prev_syl_in_phrase {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start
                        }),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.85),
                        bw2: Some(open_glot_bw2 * 0.88),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.14)
                        } else {
                            blend_formants(locus_form, first_v_form, 0.04)
                        })
                    },
                );
                push_knot(
                    t_cl_start + cl_dur * 0.52,
                    KnotProps {
                        f0: Some(f0_start * 1.01),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(locus_form)
                    },
                );
                push_knot(
                    t_rel - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.12))
                    },
                );
                push_knot(
                    t_rel + burst_dur * 0.75,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.20 * cons_amp_mul),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.18))
                    },
                );
                push_knot(
                    t_voi - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.07 * cons_amp_mul),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.84),
                        bw2: Some(open_glot_bw2 * 0.86),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.28))
                    },
                );

                let burst_peak1 = if is_velar {
                    (950.0 * cons_freq_scale).max(locus_form[1] * 1.02)
                } else {
                    spec_peaks[0] * pk_scale
                };
                let burst_peak2 = if is_velar {
                    locus_form[2] * 1.04
                } else {
                    spec_peaks[1] * pk_scale
                };

                consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel + burst_dur,
                    kind: Some("burst".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    peak1: Some(burst_peak1),
                    peak2: Some(burst_peak2),
                    bw1: Some(spec.bw.map_or(300.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(520.0, |b| b[1]) * bw_scale),
                    hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    step_mix: Some(spec.step_mix.unwrap_or(0.35)),
                    amp_rel: Some(spec.burst_amp.unwrap_or(0.45) * voiceless_cons_amp_mul),
                    attack_ms: Some(0.85),
                    ..ConsonantDescriptor::default()
                });

                landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "除阻".to_string(),
                    label: format!("{phone_label} 除阻"),
                });
                events_gt.push(GroundTruthEvent {
                    t: t_voi,
                    kind: "浊音起振".to_string(),
                    label: format!("{tok_marked} 浊音起振"),
                });

                add_phone(&mut phones_gt, t_rel, t_voi, phone_label, "stop_release");
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "stop_release".to_string(),
                    hint: "除阻冲直条 → 元音起振".to_string(),
                });
                t_syl_audible_start = t_rel;
                t_voicing_onset = t_voi;
                onset_f0_boost = 1.020;
            }

            ConsonantMannerType::StopAsp => {
                let cl_dur = scale_cons_dur(spec.closure_sec.unwrap_or(0.046));
                let burst_dur = scale_dur(spec.burst_sec.unwrap_or(0.008));
                let fric_sec_raw = spec.fric_sec.unwrap_or(0.0);
                let fric_dur = if fric_sec_raw > 0.0 {
                    scale_cons_dur(fric_sec_raw)
                } else {
                    0.0
                };
                let asp_base_1x = (if is_connected_phrase {
                    0.022_f64
                } else {
                    0.015_f64
                })
                .max((spec.asp_sec.unwrap_or(0.048) * cons_dur_mul).max(0.003) + vot_bias_sec);
                let asp_dur = if (speed - 1.0).abs() < 1e-12 {
                    asp_base_1x
                } else {
                    (asp_base_1x * cons_speed_scale).max(0.008)
                };
                let ah_level = spec.ah_level.unwrap_or(0.72) * cons_amp_mul;
                let t_cl_start = cursor;
                let t_rel = t_cl_start + cl_dur;
                let t_voi = t_rel + burst_dur + fric_dur + asp_dur;

                stop_closures.push(StopClosureInterval {
                    start: t_cl_start,
                    end: t_rel,
                    fade_in_ms: Some(3.0),
                    fade_out_ms: Some(2.2),
                    ..StopClosureInterval::default()
                });
                push_knot(
                    t_cl_start + 0.002,
                    KnotProps {
                        f0: Some(if has_prev_syl_in_phrase {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start
                        }),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.86),
                        bw2: Some(open_glot_bw2 * 0.88),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.14)
                        } else {
                            blend_formants(locus_form, first_v_form, 0.04)
                        })
                    },
                );
                push_knot(
                    t_cl_start + cl_dur * 0.52,
                    KnotProps {
                        f0: Some(f0_start * 1.012),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.92),
                        bw2: Some(open_glot_bw2 * 0.92),
                        ..KnotProps::base(locus_form)
                    },
                );
                push_knot(
                    t_rel - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.025),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.14))
                    },
                );

                let burst_peak1 = if is_velar {
                    (950.0 * cons_freq_scale).max(locus_form[1] * 1.02)
                } else {
                    spec_peaks[0] * pk_scale
                };
                let burst_peak2 = if is_velar {
                    locus_form[2] * 1.04
                } else {
                    spec_peaks[1] * pk_scale
                };

                consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel + burst_dur,
                    kind: Some("burst".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    peak1: Some(burst_peak1),
                    peak2: Some(burst_peak2),
                    bw1: Some(spec.bw.map_or(300.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(520.0, |b| b[1]) * bw_scale),
                    hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    step_mix: Some(spec.step_mix.unwrap_or(0.32)),
                    amp_rel: Some(spec.burst_amp.unwrap_or(0.48) * voiceless_cons_amp_mul),
                    attack_ms: Some(0.85),
                    ..ConsonantDescriptor::default()
                });
                if fric_dur > 0.002 && spec.fric_amp.unwrap_or(0.0) > 0.0 {
                    consonants.push(ConsonantDescriptor {
                        start: t_rel + burst_dur * 0.45,
                        end: t_rel + burst_dur + fric_dur + 0.008 * env_scale,
                        kind: Some("affricate".to_string()),
                        bp_low: Some(spec_bp[0] * bp_scale),
                        bp_high: Some(spec_bp[1] * bp_scale),
                        peak1: Some(burst_peak1),
                        peak2: Some(burst_peak2),
                        bw1: Some(spec.bw.map_or(320.0, |b| b[0]) * bw_scale),
                        bw2: Some(spec.bw.map_or(540.0, |b| b[1]) * bw_scale),
                        hp_stages: Some(spec.hp_stages.unwrap_or(1)),
                        soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                        amp_rel: Some(spec.fric_amp.unwrap_or(0.0) * voiceless_cons_amp_mul),
                        attack_ms: Some(2.2),
                        crest_frac: Some(0.22),
                        end_floor: Some(0.10),
                        ..ConsonantDescriptor::default()
                    });
                }

                let is_palatalized_labial = ini_code == "p_i";
                handoff_vowel_frac = if is_palatalized_labial { 0.48 } else { 0.62 };
                onset_ah_carry = ah_level * 0.24;
                let t_asp_mid = t_rel + (t_voi - t_rel) * 0.48;
                push_knot(
                    t_rel + burst_dur * 0.65,
                    KnotProps {
                        f0: Some(f0_start * 1.025),
                        av: Some(0.0),
                        ah: Some(ah_level),
                        rd: Some(1.44),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.20))
                    },
                );
                push_knot(
                    t_asp_mid,
                    KnotProps {
                        f0: Some(f0_start * 1.022),
                        av: Some(0.0),
                        ah: Some(ah_level * 0.90),
                        rd: Some(1.38),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(
                            locus_form,
                            first_v_form,
                            if is_palatalized_labial { 0.34 } else { 0.44 },
                        ))
                    },
                );
                push_knot(
                    t_voi - 0.0025,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(ah_level * 0.46),
                        rd: Some(1.24),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(blend_formants(
                            locus_form,
                            first_v_form,
                            handoff_vowel_frac,
                        ))
                    },
                );

                landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "除阻".to_string(),
                    label: format!("{phone_label} 除阻"),
                });
                events_gt.push(GroundTruthEvent {
                    t: t_voi,
                    kind: "浊音起振".to_string(),
                    label: format!("{phone_label} 送气结束 / 浊音起振"),
                });

                add_phone(&mut phones_gt, t_rel, t_voi, phone_label, "aspiration");
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "aspiration".to_string(),
                    hint: "除阻冲直条 → 送气结束 / 元音起振".to_string(),
                });
                t_syl_audible_start = t_rel;
                t_voicing_onset = t_voi;
                onset_f0_boost = 1.026;
            }

            ConsonantMannerType::AffricateUnasp => {
                let cl_base_1x = (if is_connected_phrase && !tok_is_phrase_initial {
                    0.041_f64
                } else {
                    0.046_f64
                })
                .max(
                    (spec.closure_sec.unwrap_or(0.047)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.90
                        } else {
                            1.0
                        })
                    .max(0.003),
                );
                let burst_base_1x =
                    clamp_f64(spec.burst_sec.unwrap_or(0.006).max(0.003), 0.0048, 0.0072);
                let fric_base_1x = clamp_f64(
                    (spec.fric_sec.unwrap_or(0.029)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.92
                        } else {
                            1.0
                        })
                    .max(0.003)
                        + vot_bias_sec * 0.30,
                    0.023,
                    0.035,
                );
                let cl_dur = if (speed - 1.0).abs() < 1e-12 {
                    cl_base_1x
                } else {
                    (cl_base_1x * cons_speed_scale).max(0.012)
                };
                let burst_dur = if (speed - 1.0).abs() < 1e-12 {
                    burst_base_1x
                } else {
                    (burst_base_1x * cons_speed_scale).max(0.0025)
                };
                let fric_dur = if (speed - 1.0).abs() < 1e-12 {
                    fric_base_1x
                } else {
                    (fric_base_1x * cons_speed_scale).max(0.009)
                };
                let t_cl_start = cursor;
                let t_rel = t_cl_start + cl_dur;
                let t_voi = t_rel + burst_dur + fric_dur;

                let is_retro_aff = spec.label == "zh";
                let is_pal_aff = spec.label == "j";
                let b_lo = (if is_retro_aff {
                    2350.0
                } else if is_pal_aff {
                    3100.0
                } else {
                    3900.0
                }) * cons_freq_scale;
                let b_hi = (if is_retro_aff {
                    6900.0
                } else if is_pal_aff {
                    8500.0
                } else {
                    9900.0
                }) * cons_freq_scale;
                let b_p1 = (if is_retro_aff {
                    3580.0
                } else if is_pal_aff {
                    4550.0
                } else {
                    5350.0
                }) * cons_freq_scale;
                let b_p2 = (if is_retro_aff {
                    5400.0
                } else if is_pal_aff {
                    6650.0
                } else {
                    7950.0
                }) * cons_freq_scale;

                handoff_vowel_frac = 0.36;
                onset_ah_carry = 0.025 * cons_amp_mul;
                stop_closures.push(StopClosureInterval {
                    start: t_cl_start,
                    end: t_rel,
                    fade_in_ms: Some(3.0),
                    fade_out_ms: Some(2.2),
                    ..StopClosureInterval::default()
                });
                push_knot(
                    t_cl_start + 0.002,
                    KnotProps {
                        f0: Some(if has_prev_syl_in_phrase {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start
                        }),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.14)
                        } else {
                            blend_formants(locus_form, first_v_form, 0.04)
                        })
                    },
                );
                push_knot(
                    t_cl_start + cl_dur * 0.52,
                    KnotProps {
                        f0: Some(f0_start * 1.01),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        ..KnotProps::base(locus_form)
                    },
                );
                push_knot(
                    t_rel - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.12))
                    },
                );
                push_knot(
                    (t_voi - 0.004).min((t_rel + 0.003 * env_scale).max(t_voi - 0.010 * env_scale)),
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.12 * cons_amp_mul),
                        rd: Some(1.12),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.24))
                    },
                );
                push_knot(
                    t_voi - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.02),
                        av: Some(0.0),
                        ah: Some(0.08 * cons_amp_mul),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.86),
                        bw2: Some(open_glot_bw2 * 0.88),
                        ..KnotProps::base(blend_formants(
                            locus_form,
                            first_v_form,
                            handoff_vowel_frac,
                        ))
                    },
                );

                consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel + burst_dur,
                    kind: Some("burst".to_string()),
                    bp_low: Some(b_lo),
                    bp_high: Some(b_hi),
                    peak1: Some(b_p1),
                    peak2: Some(b_p2),
                    bw1: Some(420.0 * cons_freq_scale),
                    bw2: Some(680.0 * cons_freq_scale),
                    hp_stages: Some(2),
                    soft_lp_hz: Some(
                        (if is_retro_aff {
                            7200.0
                        } else if is_pal_aff {
                            8900.0
                        } else {
                            10500.0
                        }) * cons_freq_scale,
                    ),
                    step_mix: Some(0.46),
                    burst_peak_mul: Some(2.22),
                    amp_rel: Some(
                        spec.burst_amp.unwrap_or(0.54).max(0.56) * voiceless_cons_amp_mul,
                    ),
                    attack_ms: Some(0.45),
                    ..ConsonantDescriptor::default()
                });
                consonants.push(ConsonantDescriptor {
                    start: t_rel + burst_dur * 0.35,
                    end: t_voi + 0.003 * env_scale,
                    kind: Some("affricate".to_string()),
                    use_jet_model: Some(true),
                    manner: Some("affricate_unasp".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    zero_hz: spec.zero_hz.map(|z| z * spec_freq_scale),
                    peak1: Some(spec_peaks[0] * pk_scale),
                    peak2: Some(spec_peaks[1] * pk_scale),
                    peak1_end: coart_peak1_end,
                    peak2_end: coart_peak2_end,
                    glide_start: Some(0.30),
                    bw1: Some(spec.bw.map_or(640.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(1020.0, |b| b[1]) * bw_scale),
                    w1: Some(spec.w1.unwrap_or(0.46)),
                    w2: Some(spec.w2.unwrap_or(0.30)),
                    jet_mix: Some(spec.jet_mix.unwrap_or(0.28)),
                    jet_low: spec.jet_low.map(|j| j * spec_freq_scale),
                    jet_shelf_db: Some(spec.jet_shelf_db.unwrap_or(2.2)),
                    ear_dip_db: Some(spec.ear_dip_db.unwrap_or(-2.6)),
                    hp_stages: Some(spec.hp_stages.unwrap_or(2)),
                    lp_stages: Some(spec.lp_stages.unwrap_or(1)),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    amp_rel: Some(spec.fric_amp.unwrap_or(0.15) * voiceless_cons_amp_mul),
                    attack_ms: Some(0.65),
                    crest_frac: Some(0.20),
                    end_floor: Some(0.06),
                    ..ConsonantDescriptor::default()
                });

                landmarks.extend_from_slice(&[t_cl_start, t_rel, t_voi]);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "除阻".to_string(),
                    label: format!("{phone_label} 除阻"),
                });
                events_gt.push(GroundTruthEvent {
                    t: t_voi,
                    kind: "摩擦结束".to_string(),
                    label: format!("{phone_label} 摩擦结束 / 浊音起振"),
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
                    pinyin_part: tok_initial.to_string(),
                    role: "affricate_release".to_string(),
                    hint: "除阻冲直条 → 摩擦结束 / 元音起振".to_string(),
                });
                t_syl_audible_start = t_rel;
                t_voicing_onset = t_voi;
                onset_f0_boost = 1.020;
            }

            ConsonantMannerType::AffricateAsp => {
                let cl_base_1x = (if is_connected_phrase && !tok_is_phrase_initial {
                    0.042_f64
                } else {
                    0.048_f64
                })
                .max(
                    (spec.closure_sec.unwrap_or(0.048)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.90
                        } else {
                            1.0
                        })
                    .max(0.003),
                );
                let burst_base_1x =
                    clamp_f64(spec.burst_sec.unwrap_or(0.0068).max(0.003), 0.0055, 0.0080);
                let fric_base_1x = clamp_f64(
                    (spec.fric_sec.unwrap_or(0.032)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.92
                        } else {
                            1.0
                        })
                    .max(0.003),
                    0.025,
                    0.048,
                );
                let asp_base_1x = clamp_f64(
                    (spec.asp_sec.unwrap_or(0.048)
                        * if is_connected_phrase && !tok_is_phrase_initial {
                            0.92
                        } else {
                            1.0
                        })
                    .max(0.003)
                        + vot_bias_sec,
                    0.032,
                    0.060,
                );
                let cl_dur = if (speed - 1.0).abs() < 1e-12 {
                    cl_base_1x
                } else {
                    (cl_base_1x * cons_speed_scale).max(0.012)
                };
                let burst_dur = if (speed - 1.0).abs() < 1e-12 {
                    burst_base_1x
                } else {
                    (burst_base_1x * cons_speed_scale).max(0.0025)
                };
                let fric_dur = if (speed - 1.0).abs() < 1e-12 {
                    fric_base_1x
                } else {
                    (fric_base_1x * cons_speed_scale).max(0.010)
                };
                let asp_dur = if (speed - 1.0).abs() < 1e-12 {
                    asp_base_1x
                } else {
                    (asp_base_1x * cons_speed_scale).max(0.011)
                };
                let ah_level = spec.ah_level.unwrap_or(0.74);
                let t_cl_start = cursor;
                let t_rel = t_cl_start + cl_dur;
                let t_fric_end = t_rel + burst_dur + fric_dur;
                let t_voi = t_fric_end + asp_dur;

                let is_retro_aff = spec.label == "ch";
                let is_pal_aff = spec.label == "q";
                let b_lo = (if is_retro_aff {
                    2350.0
                } else if is_pal_aff {
                    3100.0
                } else {
                    3900.0
                }) * cons_freq_scale;
                let b_hi = (if is_retro_aff {
                    6900.0
                } else if is_pal_aff {
                    8500.0
                } else {
                    9900.0
                }) * cons_freq_scale;
                let b_p1 = (if is_retro_aff {
                    3580.0
                } else if is_pal_aff {
                    4550.0
                } else {
                    5350.0
                }) * cons_freq_scale;
                let b_p2 = (if is_retro_aff {
                    5400.0
                } else if is_pal_aff {
                    6650.0
                } else {
                    7950.0
                }) * cons_freq_scale;

                handoff_vowel_frac = 0.84;
                onset_ah_carry = ah_level * 0.20 * cons_amp_mul;
                stop_closures.push(StopClosureInterval {
                    start: t_cl_start,
                    end: t_rel,
                    fade_in_ms: Some(3.0),
                    fade_out_ms: Some(2.2),
                    ..StopClosureInterval::default()
                });
                push_knot(
                    t_cl_start + 0.002,
                    KnotProps {
                        f0: Some(if has_prev_syl_in_phrase {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start
                        }),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.14)
                        } else {
                            blend_formants(locus_form, first_v_form, 0.04)
                        })
                    },
                );
                push_knot(
                    t_cl_start + cl_dur * 0.52,
                    KnotProps {
                        f0: Some(f0_start * 1.012),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        ..KnotProps::base(locus_form)
                    },
                );
                push_knot(
                    t_rel - 0.002,
                    KnotProps {
                        f0: Some(f0_start * 1.026),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.12))
                    },
                );
                push_knot(
                    t_rel + (burst_dur + fric_dur) * 0.55,
                    KnotProps {
                        f0: Some(f0_start * 1.024),
                        av: Some(0.0),
                        ah: Some(ah_level * 0.24 * cons_amp_mul),
                        rd: Some(1.38),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.30))
                    },
                );
                push_knot(
                    t_fric_end,
                    KnotProps {
                        f0: Some(f0_start * 1.022),
                        av: Some(0.0),
                        ah: Some(ah_level * cons_amp_mul),
                        rd: Some(1.46),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.56))
                    },
                );
                push_knot(
                    t_fric_end + asp_dur * 0.55,
                    KnotProps {
                        f0: Some(f0_start * 1.020),
                        av: Some(0.0),
                        ah: Some(ah_level * 0.88 * cons_amp_mul),
                        rd: Some(1.42),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.74))
                    },
                );
                push_knot(
                    t_voi - 0.0025,
                    KnotProps {
                        f0: Some(f0_start * 1.018),
                        av: Some(0.0),
                        ah: Some(ah_level * 0.44 * cons_amp_mul),
                        rd: Some(1.24),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(blend_formants(
                            locus_form,
                            first_v_form,
                            handoff_vowel_frac,
                        ))
                    },
                );

                consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel + burst_dur,
                    kind: Some("burst".to_string()),
                    bp_low: Some(b_lo),
                    bp_high: Some(b_hi),
                    peak1: Some(b_p1),
                    peak2: Some(b_p2),
                    bw1: Some(420.0 * cons_freq_scale),
                    bw2: Some(680.0 * cons_freq_scale),
                    hp_stages: Some(2),
                    soft_lp_hz: Some(
                        (if is_retro_aff {
                            7300.0
                        } else if is_pal_aff {
                            9000.0
                        } else {
                            10600.0
                        }) * cons_freq_scale,
                    ),
                    step_mix: Some(0.46),
                    burst_peak_mul: Some(2.15),
                    amp_rel: Some(spec.burst_amp.unwrap_or(0.58) * voiceless_cons_amp_mul),
                    attack_ms: Some(0.45),
                    ..ConsonantDescriptor::default()
                });
                consonants.push(ConsonantDescriptor {
                    start: t_rel + burst_dur * 0.35,
                    end: t_fric_end + 0.005 * env_scale,
                    kind: Some("affricate".to_string()),
                    use_jet_model: Some(true),
                    manner: Some("affricate_unasp".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    zero_hz: spec.zero_hz.map(|z| z * spec_freq_scale),
                    peak1: Some(spec_peaks[0] * pk_scale),
                    peak2: Some(spec_peaks[1] * pk_scale),
                    peak1_end: coart_peak1_end,
                    peak2_end: coart_peak2_end,
                    glide_start: Some(0.25),
                    bw1: Some(spec.bw.map_or(660.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(1050.0, |b| b[1]) * bw_scale),
                    w1: Some(spec.w1.unwrap_or(0.46)),
                    w2: Some(spec.w2.unwrap_or(0.30)),
                    jet_mix: Some(spec.jet_mix.unwrap_or(0.28)),
                    jet_low: spec.jet_low.map(|j| j * spec_freq_scale),
                    jet_shelf_db: Some(spec.jet_shelf_db.unwrap_or(2.2)),
                    ear_dip_db: Some(spec.ear_dip_db.unwrap_or(-2.8)),
                    hp_stages: Some(spec.hp_stages.unwrap_or(2)),
                    lp_stages: Some(spec.lp_stages.unwrap_or(1)),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    amp_rel: Some(spec.fric_amp.unwrap_or(0.18) * voiceless_cons_amp_mul),
                    attack_ms: Some(0.65),
                    crest_frac: Some(0.20),
                    end_floor: Some(0.08),
                    ..ConsonantDescriptor::default()
                });

                let is_dental_aff = spec.label == "c";
                let asp_f2 = if is_dental_aff {
                    clamp_f64(
                        first_v_form[1].max(1880.0 * cons_freq_scale),
                        1650.0 * cons_freq_scale,
                        3100.0 * cons_freq_scale,
                    )
                } else {
                    clamp_f64(
                        first_v_form[1],
                        720.0 * cons_freq_scale,
                        2950.0 * cons_freq_scale,
                    )
                };
                let asp_f3 = if is_dental_aff {
                    clamp_f64(
                        first_v_form[2].max(3200.0 * cons_freq_scale),
                        2800.0 * cons_freq_scale,
                        4400.0 * cons_freq_scale,
                    )
                } else {
                    clamp_f64(
                        first_v_form[2],
                        1850.0 * cons_freq_scale,
                        3950.0 * cons_freq_scale,
                    )
                };
                consonants.push(ConsonantDescriptor {
                    start: t_fric_end - 0.004 * env_scale,
                    end: t_voi + 0.004 * env_scale,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(false),
                    bp_low: Some(clamp_f64(
                        asp_f2 * if is_dental_aff { 0.85 } else { 0.62 },
                        (if is_dental_aff { 1550.0 } else { 500.0 }) * cons_freq_scale,
                        2400.0 * cons_freq_scale,
                    )),
                    bp_high: Some(clamp_f64(
                        asp_f3 * 1.28,
                        (if is_dental_aff { 4200.0 } else { 2550.0 }) * cons_freq_scale,
                        6800.0 * cons_freq_scale,
                    )),
                    peak1: Some(asp_f2),
                    peak2: Some(asp_f3),
                    bw1: Some(430.0 * cons_freq_scale),
                    bw2: Some(710.0 * cons_freq_scale),
                    hp_stages: Some(if is_dental_aff { 2 } else { 1 }),
                    lp_stages: Some(2),
                    soft_lp_hz: Some(
                        (if is_dental_aff {
                            7200.0
                        } else if is_pal_aff {
                            5800.0
                        } else {
                            4900.0
                        }) * cons_freq_scale,
                    ),
                    amp_rel: Some(
                        (if is_dental_aff { 0.105 } else { 0.165 }) * voiceless_cons_amp_mul,
                    ),
                    attack_ms: Some(5.5 * env_scale),
                    release_ms: Some(15.0 * env_scale),
                    ..ConsonantDescriptor::default()
                });

                landmarks.extend_from_slice(&[t_cl_start, t_rel, t_fric_end, t_voi]);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "除阻".to_string(),
                    label: format!("{phone_label} 除阻"),
                });
                events_gt.push(GroundTruthEvent {
                    t: t_fric_end,
                    kind: "摩擦结束".to_string(),
                    label: format!("{phone_label} 摩擦转送气"),
                });
                events_gt.push(GroundTruthEvent {
                    t: t_voi,
                    kind: "浊音起振".to_string(),
                    label: format!("{phone_label} 浊音起振"),
                });

                add_phone(&mut phones_gt, t_rel, t_voi, phone_label, "aspiration");
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "aspiration".to_string(),
                    hint: "除阻冲直条 → 摩擦送气结束 / 元音起振".to_string(),
                });
                t_syl_audible_start = t_rel;
                t_voicing_onset = t_voi;
                onset_f0_boost = 1.024;
            }

            ConsonantMannerType::Fricative => {
                let is_sib_fric = matches!(spec.label, "s" | "sh" | "x");
                let is_labiodental = tok_initial == "f";
                let fric_base_1x = if is_sib_fric {
                    (if is_neutral { 0.062_f64 } else { 0.088_f64 })
                        .max(spec.fric_sec.unwrap_or(0.108) * cons_dur_mul)
                } else {
                    (spec.fric_sec.unwrap_or(0.088) * cons_dur_mul).max(0.003)
                };
                let fric_dur = if (speed - 1.0).abs() < 1e-12 {
                    fric_base_1x
                } else {
                    (fric_base_1x * cons_speed_scale).max(0.016)
                };
                let t_start = cursor;
                let t_end = t_start + fric_dur;
                let ah_rel = spec.ah_release.unwrap_or(0.10);

                handoff_vowel_frac = if is_sib_fric { 0.42 } else { 0.36 };
                onset_ah_carry = (if is_sib_fric { 0.035 } else { ah_rel * 0.36 }) * cons_amp_mul;
                if !prev_ended_voiced {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                }
                push_knot(
                    t_start + 0.003 * env_scale,
                    KnotProps {
                        f0: Some(if has_prev_syl_in_phrase {
                            0.58 * prev_end_f0 + 0.42 * f0_start
                        } else {
                            f0_start
                        }),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.90),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.16)
                        } else {
                            blend_formants(locus_form, first_v_form, 0.06)
                        })
                    },
                );
                push_knot(
                    t_start + fric_dur * 0.44,
                    KnotProps {
                        f0: Some(f0_start * 1.008),
                        av: Some(0.0),
                        ah: Some((if is_sib_fric { 0.06 } else { 0.0 }) * cons_amp_mul),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1),
                        bw2: Some(open_glot_bw2),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.18))
                    },
                );
                if is_sib_fric {
                    push_knot(
                        (t_end - 0.004)
                            .min((t_start + fric_dur * 0.68).max(t_end - 0.016 * env_scale)),
                        KnotProps {
                            f0: Some(f0_start * 1.012),
                            av: Some(0.0),
                            ah: Some(0.10 * cons_amp_mul),
                            rd: Some(1.16),
                            tilt_db: Some(onset_tilt_target),
                            bw1: Some(open_glot_bw1),
                            bw2: Some(open_glot_bw2),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.30))
                        },
                    );
                } else {
                    push_knot(
                        (t_end - 0.004)
                            .min((t_start + fric_dur * 0.68).max(t_end - 0.014 * env_scale)),
                        KnotProps {
                            f0: Some(f0_start * 1.01),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            bw1: Some(open_glot_bw1),
                            bw2: Some(open_glot_bw2),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.26))
                        },
                    );
                }
                push_knot(
                    t_end - 0.0025,
                    KnotProps {
                        f0: Some(f0_start * 1.018),
                        av: Some(0.0),
                        ah: Some((if is_sib_fric { 0.08 } else { ah_rel }) * cons_amp_mul),
                        rd: Some(spec.onset_rd),
                        tilt_db: Some(onset_tilt_target),
                        bw1: Some(open_glot_bw1 * 0.88),
                        bw2: Some(open_glot_bw2 * 0.90),
                        ..KnotProps::base(blend_formants(
                            locus_form,
                            first_v_form,
                            handoff_vowel_frac,
                        ))
                    },
                );

                let pre_overlap = if is_sib_fric && prev_ended_voiced {
                    0.010 * env_scale
                } else {
                    0.0
                };
                consonants.push(ConsonantDescriptor {
                    start: (t_start - pre_overlap).max(0.0),
                    end: t_end + (if is_sib_fric { 0.008 } else { 0.007 }) * env_scale,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(is_sib_fric),
                    manner: if is_sib_fric {
                        Some("fricative_sib".to_string())
                    } else {
                        None
                    },
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    zero_hz: spec.zero_hz.map(|z| z * spec_freq_scale),
                    peak1: Some(spec_peaks[0] * pk_scale),
                    peak2: Some(spec_peaks[1] * pk_scale),
                    peak1_end: coart_peak1_end,
                    peak2_end: coart_peak2_end,
                    glide_start: Some(0.48),
                    bw1: Some(spec.bw.map_or(380.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(680.0, |b| b[1]) * bw_scale),
                    w1: spec.w1,
                    w2: spec.w2,
                    jet_mix: spec.jet_mix,
                    jet_low: spec.jet_low.map(|j| j * spec_freq_scale),
                    jet_shelf_db: spec.jet_shelf_db,
                    ear_dip_db: spec.ear_dip_db,
                    hp_stages: Some(spec.hp_stages.unwrap_or(2)),
                    lp_stages: Some(spec.lp_stages.unwrap_or(if is_sib_fric { 1 } else { 2 })),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    amp_rel: Some(spec.fric_amp.unwrap_or(0.12) * voiceless_cons_amp_mul),
                    attack_ms: Some(
                        (if is_sib_fric {
                            if prev_ended_voiced {
                                34.0
                            } else {
                                45.0
                            }
                        } else if is_labiodental {
                            22.0
                        } else {
                            18.0
                        }) * env_scale,
                    ),
                    release_ms: Some(
                        (if is_sib_fric || is_labiodental {
                            18.0
                        } else {
                            15.0
                        }) * env_scale,
                    ),
                    ..ConsonantDescriptor::default()
                });

                landmarks.extend_from_slice(&[t_start, t_end]);
                events_gt.push(GroundTruthEvent {
                    t: t_end,
                    kind: "摩擦结束".to_string(),
                    label: format!("{phone_label} 摩擦结束 / 浊音起振"),
                });
                add_phone(&mut phones_gt, t_start, t_end, phone_label, "fricative");
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "fricative".to_string(),
                    hint: "高频擦音起 → 擦音结束 / 元音起振".to_string(),
                });
                t_syl_audible_start = t_start;
                t_voicing_onset = t_end;
                onset_f0_boost = 1.018;
            }

            ConsonantMannerType::GlottalFric => {
                // Mandarin /h/ is a voiceless velar fricative [x] — keep audible dorsal friction
                // even intervocalically / in neutral tone (e.g. 喜欢 xǐ-huan, NOT xǐ-wan).
                let fric_dur =
                    scale_cons_dur(spec.fric_sec.unwrap_or(0.070)).max(0.048 / speed.powf(0.85));
                let ah_level = spec.ah_level.unwrap_or(0.56) * cons_amp_mul;
                let t_start = cursor;
                let t_end = t_start + fric_dur;
                let intervocalic = prev_ended_voiced;

                if !prev_ended_voiced {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                }
                if intervocalic {
                    landmarks.push(t_start);
                    push_knot(
                        t_start + 0.005 * env_scale,
                        KnotProps {
                            f0: Some(0.65 * prev_end_f0 + 0.35 * f0_start),
                            av: Some(0.06),
                            ah: Some(ah_level * 0.78),
                            rd: Some(1.42),
                            tilt_db: Some(onset_tilt_target + 1.5),
                            ..KnotProps::base(blend_formants(prev_formants, locus_form, 0.78))
                        },
                    );
                    push_knot(
                        t_start + fric_dur * 0.52,
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.015),
                            ah: Some(ah_level * 0.94),
                            rd: Some(1.46),
                            tilt_db: Some(onset_tilt_target + 1.2),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.36))
                        },
                    );
                    push_knot(
                        t_end - 0.004 * env_scale,
                        KnotProps {
                            f0: Some(f0_start * 1.006),
                            av: Some(0.08),
                            ah: Some(ah_level * 0.58),
                            rd: Some(1.26),
                            tilt_db: Some(onset_tilt_target),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.64))
                        },
                    );
                } else {
                    push_knot(
                        t_start + 0.007 * env_scale,
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(ah_level * 0.80),
                            rd: Some(1.40),
                            tilt_db: Some(onset_tilt_target),
                            ..KnotProps::base(locus_form)
                        },
                    );
                    push_knot(
                        t_start + fric_dur * 0.52,
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(ah_level * 0.94),
                            rd: Some(1.36),
                            tilt_db: Some(onset_tilt_target),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.34))
                        },
                    );
                    push_knot(
                        t_end - 0.004 * env_scale,
                        KnotProps {
                            f0: Some(f0_start * 1.008),
                            av: Some(0.0),
                            ah: Some(ah_level * 0.58),
                            rd: Some(1.22),
                            tilt_db: Some(onset_tilt_target),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.62))
                        },
                    );
                    landmarks.push(t_start);
                }

                consonants.push(ConsonantDescriptor {
                    start: t_start,
                    end: t_end + 0.005 * env_scale,
                    kind: Some("fricative".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    peak1: Some(spec_peaks[0] * pk_scale),
                    peak2: Some(spec_peaks[1] * pk_scale),
                    peak1_end: Some(first_v_form[1]),
                    peak2_end: Some(first_v_form[2]),
                    glide_start: Some(0.28),
                    bw1: Some(spec.bw.map_or(420.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(740.0, |b| b[1]) * bw_scale),
                    hp_stages: Some(1),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    voice_mod: Some(0.0),
                    amp_rel: Some(
                        spec.fric_amp.unwrap_or(0.15)
                            * voiceless_cons_amp_mul
                            * if intervocalic { 1.04 } else { 1.0 },
                    ),
                    attack_ms: Some(22.0 * env_scale),
                    release_ms: Some(20.0 * env_scale),
                    ..ConsonantDescriptor::default()
                });

                landmarks.push(t_end);
                events_gt.push(GroundTruthEvent {
                    t: t_end,
                    kind: "摩擦结束".to_string(),
                    label: format!("{phone_label} 擦音结束"),
                });
                add_phone(&mut phones_gt, t_start, t_end, phone_label, "fricative");
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "fricative".to_string(),
                    hint: "舌根气流擦音起 → 元音共振峰亮起".to_string(),
                });
                handoff_vowel_frac = if intervocalic { 0.68 } else { 0.62 };
                onset_ah_carry = ah_level * 0.18;
                t_syl_audible_start = t_start;
                t_voicing_onset = t_end;
                onset_f0_boost = 1.008;
            }

            ConsonantMannerType::Nasal => {
                let nasal_hold_mul = if is_neutral {
                    if tok_initial == "n" {
                        0.78
                    } else {
                        0.68
                    }
                } else if is_connected_phrase {
                    if tok_is_phrase_initial {
                        0.88
                    } else {
                        0.78
                    }
                } else if tok_is_phrase_initial {
                    1.04
                } else {
                    0.94
                };
                let hold_dur = scale_dur(spec.hold_sec.unwrap_or(0.074) * nasal_hold_mul)
                    .max(0.046 / speed.powf(0.85));
                let hold_av = spec.hold_av.unwrap_or(0.82).clamp(0.80, 0.86);
                let w_nas = spec.w_nas.unwrap_or(0.88).clamp(0.84, 0.90);
                let t_start = cursor;
                let t_rel = t_start + hold_dur;
                let nz = spec
                    .nas_zero_hz
                    .map_or(1520.0 * cons_freq_scale, |z| z * spec_freq_scale);
                let son_scale = if is_neutral { 0.92 } else { 1.0 };
                let son_tilt = if is_neutral {
                    3.0
                } else {
                    (onset_tilt_target + 1.8).clamp(1.2, 2.8)
                };

                if !prev_ended_voiced {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                }
                let start_nas_av = if prev_ended_voiced && prev_end_av > 0.2 {
                    clamp_f64(0.35 * prev_end_av + 0.65 * hold_av * son_scale, 0.72, 0.85)
                } else {
                    hold_av * son_scale * 0.92
                };
                // Abrupt <= 6 ms oral F1/F2 closure landmark paired with a rich, sonorant 270 Hz
                // nasal murmur (hold_av 0.80–0.86, gentle bw1=118, damped bw2/bw3) so /m, n/
                // neither glide into [w] nor denasalize into [b, d].
                push_knot(
                    t_start + 0.004 * env_scale,
                    KnotProps {
                        f0: Some(if prev_ended_voiced {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start * 0.992
                        }),
                        av: Some(start_nas_av),
                        rd: Some(base_rd + 0.06),
                        tilt_db: Some(son_tilt),
                        w_nas: Some(w_nas),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nz),
                        nas_zero_direct: Some(true),
                        bw1: Some(118.0),
                        bw2: Some(245.0),
                        bw3: Some(325.0),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.72)
                        } else {
                            locus_form
                        })
                    },
                );
                push_knot(
                    t_start + hold_dur * 0.52,
                    KnotProps {
                        f0: Some(f0_start * 0.996),
                        av: Some(hold_av * son_scale),
                        rd: Some(base_rd + 0.04),
                        tilt_db: Some(son_tilt),
                        w_nas: Some(w_nas),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nz),
                        nas_zero_direct: Some(true),
                        bw1: Some(118.0),
                        bw2: Some(245.0),
                        bw3: Some(325.0),
                        ..KnotProps::base(locus_form)
                    },
                );
                // Keep F1/F2 locked to nasal locus until t_rel - 4 ms while velum decays smoothly
                // into the vowel via carry_nas (26–32 ms) without an oral plosive release step.
                push_knot(
                    t_rel - 0.004 * env_scale,
                    KnotProps {
                        f0: Some(f0_start * 0.999),
                        av: Some(hold_av * son_scale),
                        rd: Some(base_rd + 0.03),
                        tilt_db: Some(0.5 * (son_tilt + onset_tilt_target)),
                        w_nas: Some(w_nas * 0.84),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nz),
                        nas_zero_direct: Some(true),
                        bw1: Some(115.0),
                        bw2: Some(225.0),
                        bw3: Some(305.0),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.16))
                    },
                );

                if !prev_ended_voiced {
                    landmarks.push(t_start);
                }
                landmarks.push(t_rel);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "浊音起振".to_string(),
                    label: format!("{phone_label} 声韵交界"),
                });
                add_phone(
                    &mut phones_gt,
                    t_start,
                    t_rel,
                    phone_label,
                    "sonorant_initial",
                );
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "sonorant_initial".to_string(),
                    hint: "低频鼻音杠起 → 元音能量骤增".to_string(),
                });
                t_syl_audible_start = t_start;
                t_voicing_onset = t_rel;
            }

            ConsonantMannerType::Lateral => {
                let hold_dur = scale_cons_dur(spec.hold_sec.unwrap_or(0.064));
                let hold_av = spec.hold_av.unwrap_or(0.56);
                let w_lat = spec.w_lat.unwrap_or(0.88);
                let t_start = cursor;
                let t_rel = t_start + hold_dur;
                let son_scale = if is_neutral { 0.84 } else { 1.0 };
                let lat_tilt = if is_neutral {
                    3.4
                } else {
                    (onset_tilt_target + 1.2).max(0.5)
                };

                if !prev_ended_voiced {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                }
                push_knot(
                    t_start + 0.005 * env_scale,
                    KnotProps {
                        f0: Some(if prev_ended_voiced {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start * 0.994
                        }),
                        av: Some(if prev_ended_voiced && prev_end_av > 0.2 {
                            clamp_f64(0.40 * prev_end_av + 0.60 * hold_av * son_scale, 0.48, 0.68)
                        } else {
                            hold_av * son_scale
                        }),
                        rd: Some(base_rd + 0.06),
                        tilt_db: Some(lat_tilt),
                        w_lat: Some(w_lat),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(prev_formants, locus_form, 0.24)
                        } else {
                            locus_form
                        })
                    },
                );
                push_knot(
                    t_rel - 0.004 * env_scale,
                    KnotProps {
                        f0: Some(f0_start),
                        av: Some(hold_av * son_scale * 1.05),
                        rd: Some(base_rd + 0.03),
                        tilt_db: Some(0.5 * (lat_tilt + onset_tilt_target)),
                        w_lat: Some(w_lat * 0.88),
                        ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.22))
                    },
                );

                if !prev_ended_voiced {
                    landmarks.push(t_start);
                }
                landmarks.push(t_rel);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "浊音起振".to_string(),
                    label: format!("{phone_label} 舌尖释放"),
                });
                add_phone(
                    &mut phones_gt,
                    t_start,
                    t_rel,
                    phone_label,
                    "sonorant_initial",
                );
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "sonorant_initial".to_string(),
                    hint: "边音共振杠起 → 舌尖释放进入元音".to_string(),
                });
                t_syl_audible_start = t_start;
                t_voicing_onset = t_rel;
            }

            ConsonantMannerType::Approximant => {
                // Intervocalic Mandarin /r/ (e.g. 自然而然): keep deep retroflex F3 dip (~1680 F / ~1428 M)
                // and light postalveolar friction so it sounds unmistakably retroflex [ɻ], never lateral [l].
                let intervocalic_r = prev_ended_voiced;
                let hold_dur = scale_cons_dur(
                    spec.hold_sec.unwrap_or(0.064) * if intervocalic_r { 0.94 } else { 1.0 },
                );
                let hold_av = if intervocalic_r {
                    0.68
                } else {
                    spec.hold_av.unwrap_or(0.44)
                };
                let r_voiced_stop = if intervocalic_r { 0.10 } else { 0.24 };
                let r_fric_mul = if intervocalic_r { 0.74 } else { 1.0 };
                let t_start = cursor;
                let t_rel = t_start + hold_dur;
                let son_scale = if is_neutral { 0.84 } else { 1.0 };
                let r_tilt = if is_neutral {
                    3.4
                } else if intervocalic_r {
                    (onset_tilt_target + 0.6).max(0.3)
                } else {
                    (onset_tilt_target + 1.0).max(0.4)
                };
                let r_locus: FormantTuple = [
                    locus_form[0],
                    0.92 * locus_form[1] + 0.08 * first_v_form[1],
                    locus_form[2],
                    locus_form[3],
                ];

                if !prev_ended_voiced {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(r_locus)
                        },
                    );
                }
                push_knot(
                    t_start + 0.005 * env_scale,
                    KnotProps {
                        f0: Some(if prev_ended_voiced {
                            0.55 * prev_end_f0 + 0.45 * f0_start
                        } else {
                            f0_start * 0.994
                        }),
                        av: Some(hold_av * son_scale),
                        ah: Some(
                            spec.ah_level.unwrap_or(0.04) * if intervocalic_r { 0.72 } else { 1.0 },
                        ),
                        rd: Some(base_rd + if intervocalic_r { 0.04 } else { 0.06 }),
                        tilt_db: Some(r_tilt),
                        w_nas: Some(0.0),
                        voiced_stop: Some(r_voiced_stop),
                        ..KnotProps::base(if has_prev_syl_in_phrase {
                            blend_formants(
                                prev_formants,
                                r_locus,
                                if intervocalic_r { 0.64 } else { 0.36 },
                            )
                        } else {
                            r_locus
                        })
                    },
                );
                push_knot(
                    t_start + hold_dur * 0.58,
                    KnotProps {
                        f0: Some(f0_start * 0.996),
                        av: Some(hold_av * son_scale * if intervocalic_r { 0.96 } else { 0.96 }),
                        ah: Some(
                            spec.ah_level.unwrap_or(0.04) * if intervocalic_r { 0.72 } else { 1.0 },
                        ),
                        rd: Some(base_rd + if intervocalic_r { 0.03 } else { 0.05 }),
                        tilt_db: Some(r_tilt),
                        w_nas: Some(0.0),
                        voiced_stop: Some(r_voiced_stop * 0.85),
                        ..KnotProps::base(r_locus)
                    },
                );
                push_knot(
                    t_rel - 0.003 * env_scale,
                    KnotProps {
                        f0: Some(f0_start),
                        av: Some(
                            (hold_av * son_scale * if intervocalic_r { 1.12 } else { 1.18 })
                                .min(0.95),
                        ),
                        ah: Some(spec.ah_level.unwrap_or(0.04) * 0.45),
                        rd: Some(base_rd + 0.02),
                        tilt_db: Some(onset_tilt_target),
                        w_nas: Some(0.0),
                        voiced_stop: Some(0.0),
                        ..KnotProps::base(blend_formants(r_locus, first_v_form, 0.24))
                    },
                );
                let r_tail_overlap = (if tok_final == "i" { 0.020 } else { 0.015 }) * env_scale;
                consonants.push(ConsonantDescriptor {
                    start: t_start,
                    end: t_rel + r_tail_overlap,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(true),
                    manner: Some("approximant_r".to_string()),
                    bp_low: Some(spec_bp[0] * bp_scale),
                    bp_high: Some(spec_bp[1] * bp_scale),
                    zero_hz: spec.zero_hz.map(|z| z * spec_freq_scale),
                    peak1: Some(spec_peaks[0] * pk_scale),
                    peak2: Some(spec_peaks[1] * pk_scale),
                    peak1_end: Some((1600.0 * cons_freq_scale).max(first_v_form[2])),
                    peak2_end: Some(first_v_form[3]),
                    glide_start: Some(0.35),
                    bw1: Some(spec.bw.map_or(600.0, |b| b[0]) * bw_scale),
                    bw2: Some(spec.bw.map_or(920.0, |b| b[1]) * bw_scale),
                    w1: Some(spec.w1.unwrap_or(0.54)),
                    w2: Some(spec.w2.unwrap_or(0.26)),
                    jet_mix: Some(spec.jet_mix.unwrap_or(0.20)),
                    jet_low: spec.jet_low.map(|j| j * spec_freq_scale),
                    jet_shelf_db: Some(spec.jet_shelf_db.unwrap_or(-1.8)),
                    ear_dip_db: Some(spec.ear_dip_db.unwrap_or(-2.4)),
                    hp_stages: Some(spec.hp_stages.unwrap_or(2)),
                    lp_stages: Some(spec.lp_stages.unwrap_or(2)),
                    soft_lp_hz: spec.soft_lp_hz.map(|s| s * spec_freq_scale),
                    voice_mod: Some(spec.voice_mod.unwrap_or(0.88)),
                    amp_rel: Some(spec.fric_amp.unwrap_or(0.04) * cons_amp_mul * r_fric_mul),
                    attack_ms: Some(20.0 * env_scale),
                    release_ms: Some(26.0 * env_scale),
                    ..ConsonantDescriptor::default()
                });

                if !prev_ended_voiced {
                    landmarks.push(t_start);
                }
                landmarks.push(t_rel);
                events_gt.push(GroundTruthEvent {
                    t: t_rel,
                    kind: "浊音起振".to_string(),
                    label: format!("{phone_label} 声韵交界"),
                });
                add_phone(
                    &mut phones_gt,
                    t_start,
                    t_rel,
                    phone_label,
                    "sonorant_initial",
                );
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "sonorant_initial".to_string(),
                    hint: "卷舌浊擦/通音起 → 稳定元音共振峰".to_string(),
                });
                t_syl_audible_start = t_start;
                t_voicing_onset = t_rel;
            }

            ConsonantMannerType::Glide => {
                let is_homorganic = (tok_initial == "y"
                    && matches!(tok_final, "i" | "in" | "ing" | "v" | "vn"))
                    || (tok_initial == "w" && tok_final == "u");
                let base_hold_sec = spec.hold_sec.unwrap_or(0.042);
                let raw_glide_sec = if prev_ended_voiced {
                    if is_homorganic {
                        0.034
                    } else {
                        0.026
                    }
                } else if is_homorganic {
                    base_hold_sec * 0.88
                } else {
                    0.034
                };
                let hold_dur = if prev_ended_voiced {
                    scale_cons_dur(raw_glide_sec)
                } else {
                    scale_dur(raw_glide_sec)
                };
                let t_start = cursor;
                let t_rel = t_start + hold_dur;
                let target_glide_av = if is_neutral {
                    0.66
                } else {
                    spec.hold_av.unwrap_or(0.76)
                };
                let glide_tilt = if is_neutral {
                    3.3
                } else {
                    onset_tilt_target + 0.4
                };

                if prev_ended_voiced {
                    // Homorganic V+Glide hiatus (e.g. 负五 fù wǔ, 意义 yì yì): dip AV & tighten F1
                    // slightly so identical-quality syllables do not slur into a single long vowel.
                    let is_same_vowel_glide_hiatus = !prev_had_nasal_coda
                        && ((tok_initial == "w"
                            && matches!(prev_final.as_str(), "u" | "ou" | "ao" | "iu" | "iao"))
                            || (tok_initial == "y"
                                && matches!(
                                    prev_final.as_str(),
                                    "i" | "ei" | "ai" | "ui" | "uai"
                                )));
                    let entry_av = if is_same_vowel_glide_hiatus {
                        0.48
                    } else {
                        clamp_f64(
                            if prev_end_av > 0.2 { prev_end_av } else { 0.72 },
                            0.68,
                            0.80,
                        )
                    };
                    let mid_av = if is_same_vowel_glide_hiatus {
                        0.42
                    } else {
                        clamp_f64(0.45 * entry_av + 0.55 * target_glide_av, 0.71, 0.81)
                    };
                    let exit_av = clamp_f64(if is_neutral { 0.66 } else { 0.79 }, 0.66, 0.82);
                    let mut mid_locus = blend_formants(prev_formants, locus_form, cos_smooth(0.90));
                    if is_same_vowel_glide_hiatus {
                        mid_locus[0] = (mid_locus[0] - 35.0).max(220.0);
                    }

                    push_knot(
                        t_start + hold_dur * 0.24,
                        KnotProps {
                            f0: Some(0.70 * prev_end_f0 + 0.30 * f0_start),
                            av: Some(entry_av),
                            rd: Some(base_rd + 0.03),
                            tilt_db: Some(
                                glide_tilt + if is_same_vowel_glide_hiatus { 1.2 } else { 0.0 },
                            ),
                            w_nas: Some(if prev_had_nasal_coda { 0.08 } else { 0.0 }),
                            ..KnotProps::base(blend_formants(
                                prev_formants,
                                locus_form,
                                cos_smooth(0.52),
                            ))
                        },
                    );
                    push_knot(
                        t_start + hold_dur * 0.60,
                        KnotProps {
                            f0: Some(0.34 * prev_end_f0 + 0.66 * f0_start),
                            av: Some(mid_av),
                            rd: Some(base_rd + 0.02),
                            tilt_db: Some(
                                glide_tilt + if is_same_vowel_glide_hiatus { 1.4 } else { 0.0 },
                            ),
                            w_nas: Some(0.0),
                            ..KnotProps::base(mid_locus)
                        },
                    );
                    push_knot(
                        t_rel - 0.002 * env_scale,
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(exit_av),
                            rd: Some(base_rd + 0.02),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.44))
                        },
                    );
                } else {
                    push_knot(
                        (t_start - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                    push_knot(
                        t_start + 0.004 * env_scale,
                        KnotProps {
                            f0: Some(f0_start * 0.996),
                            av: Some(if is_neutral { 0.45 } else { 0.55 }),
                            rd: Some(base_rd + 0.08),
                            tilt_db: Some(glide_tilt),
                            w_nas: Some(0.0),
                            ..KnotProps::base(locus_form)
                        },
                    );
                    push_knot(
                        t_start + hold_dur * 0.50,
                        KnotProps {
                            f0: Some(f0_start * 0.998),
                            av: Some(target_glide_av * 0.95),
                            rd: Some(base_rd + 0.04),
                            tilt_db: Some(glide_tilt),
                            w_nas: Some(0.0),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.18))
                        },
                    );
                    push_knot(
                        t_rel - 0.003 * env_scale,
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(if is_neutral { 0.65 } else { 0.78 }),
                            rd: Some(base_rd + 0.02),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            ..KnotProps::base(blend_formants(locus_form, first_v_form, 0.42))
                        },
                    );
                    landmarks.push(t_start);
                }

                add_phone(
                    &mut phones_gt,
                    t_start,
                    t_rel,
                    phone_label,
                    "sonorant_initial",
                );
                target_guide_segments.push(TargetGuideSegment {
                    label: phone_label.to_string(),
                    pinyin_part: tok_initial.to_string(),
                    role: "sonorant_initial".to_string(),
                    hint: "声母半元音滑音起 → 稳定元音共振峰".to_string(),
                });
                t_syl_audible_start = t_start;
                t_voicing_onset = t_rel;
            }

            ConsonantMannerType::GlottalStop => {
                if prev_ended_voiced {
                    if !is_high_zero_final && !is_neutral {
                        // Subtle intervocalic glottal dip (distinguishes 西安 xi1'an1 from 先 xian1)
                        let dip_dur = (0.013 * env_scale).max(0.006);
                        push_knot(
                            cursor + dip_dur * 0.45,
                            KnotProps {
                                f0: Some(0.5 * prev_end_f0 + 0.5 * f0_start),
                                av: Some(0.26),
                                ah: Some(0.015),
                                rd: Some((base_rd - 0.06).max(0.65)),
                                tilt_db: Some(onset_tilt_target + 1.2),
                                w_nas: Some(0.0),
                                w_lat: Some(0.0),
                                creak: Some(0.09),
                                ..KnotProps::base(blend_formants(prev_formants, first_v_form, 0.55))
                            },
                        );
                        landmarks.push(cursor + dip_dur * 0.45);
                        t_syl_audible_start = cursor;
                        t_voicing_onset = cursor + dip_dur;
                    } else {
                        t_syl_audible_start = cursor;
                        t_voicing_onset = cursor;
                    }
                } else {
                    let t_voi = cursor
                        + if (speed - 1.0).abs() < 1e-12 {
                            0.008
                        } else {
                            0.008 * env_scale
                        };
                    push_knot(
                        (t_voi - 0.004).max(0.002),
                        KnotProps {
                            f0: Some(f0_start),
                            av: Some(0.0),
                            ah: Some(0.0),
                            rd: Some(spec.onset_rd),
                            tilt_db: Some(onset_tilt_target),
                            w_nas: Some(0.0),
                            w_lat: Some(0.0),
                            ..KnotProps::base(first_v_form)
                        },
                    );
                    landmarks.push(t_voi);
                    t_syl_audible_start = t_voi;
                    t_voicing_onset = t_voi;
                }
            }
        }

        let t_rhyme_end = t_voicing_onset + rhyme_dur;
        let mut coda_dur = 0.0_f64;
        if let Some(coda_str) = coda {
            if is_neutral {
                coda_dur = clamp_f64(rhyme_dur * 0.22, 0.026 / speed, 0.034 / speed);
            } else if is_connected_phrase && !tok_is_phrase_final {
                let coda_frac = if coda_str == "ng" { 0.34 } else { 0.30 };
                let coda_min = if coda_str == "ng" { 0.050 } else { 0.044 };
                coda_dur = (coda_min / speed).max(rhyme_dur * coda_frac);
            } else {
                let coda_frac = if coda_str == "ng" { 0.36 } else { 0.32 };
                let coda_min = if coda_str == "ng" { 0.072 } else { 0.062 };
                coda_dur = (coda_min / speed).max(rhyme_dur * coda_frac);
            }
            coda_dur = coda_dur.min(rhyme_dur - (0.055 / speed).max(0.032));
        }
        let t_vowel_end = t_rhyme_end - coda_dur;
        let vowel_dur = (t_vowel_end - t_voicing_onset).max(0.032);

        let fixed_cap_frac = if is_open_compound_neutral { 0.20 } else { 0.32 };
        let mut fixed_total = 0.0;
        let mut flex_weight = 0.0;
        for sg in segs {
            if let Some(fs) = sg.fixed_sec {
                fixed_total += (fs / speed).min(vowel_dur * fixed_cap_frac);
            } else {
                flex_weight += sg.w;
            }
        }
        let rem_dur = (vowel_dur - fixed_total).max(0.02);

        let mut seg_intervals: Vec<(&'static str, f64, f64, f64)> = Vec::with_capacity(segs.len());
        let mut v_cursor = t_voicing_onset;
        for (s_idx, sg) in segs.iter().enumerate() {
            let dur = match sg.fixed_sec {
                Some(fs) => (fs / speed).min(vowel_dur * fixed_cap_frac),
                None => (rem_dur * sg.w) / flex_weight.max(1e-6),
            };
            let c_frac = if s_idx == 0 && segs.len() > 1 && tok_initial.is_empty() {
                0.56
            } else {
                0.45
            };
            seg_intervals.push((sg.v, v_cursor, v_cursor + dur, v_cursor + c_frac * dur));
            v_cursor += dur;
        }

        let locus_weight = if handoff_vowel_frac > 0.01 {
            clamp_f64(1.0 - handoff_vowel_frac, 0.08, 0.72)
        } else {
            spec.locus_weight
        };
        let trans_dur = (vowel_dur * if is_open_compound_neutral { 0.28 } else { 0.44 }).min(
            scale_dur(spec.trans_sec * if is_open_compound_neutral { 0.62 } else { 1.0 }),
        );
        let zero_carry_dur = if tok_initial.is_empty() && prev_ended_voiced {
            (vowel_dur * 0.46).min(0.038 / speed)
        } else {
            0.0
        };
        let antic_dur = if coda.is_none() && next_locus_form.is_some() {
            (vowel_dur
                * if next_is_glide_or_high_zero {
                    0.38
                } else {
                    0.28
                })
            .min(
                (if next_is_glide_or_high_zero {
                    0.044
                } else {
                    0.034
                }) / speed,
            )
        } else {
            0.0
        };
        let coda_target_form = coda.map(|c| {
            let key = if c == "ng" {
                if tok_final == "ing" {
                    "ng_coda_front"
                } else {
                    "ng_coda"
                }
            } else {
                "n_coda"
            };
            get_vowel_formants(key, false)
        });
        let is_high_front_n = coda == Some("n") && (tok_final == "in" || tok_final == "vn");
        let schwa_lift_f1 = if is_high_front_n {
            (if gender == VoiceGender::Male {
                48.0
            } else {
                56.0
            }) * inv_vt
                * p_f1
        } else {
            0.0
        };

        let is_fast_conversational_bridge = tok_phrase_len >= 5
            && !is_tone_drill
            && !tok_is_phrase_initial
            && !tok_is_phrase_final
            && syn_info.map_or(0, |s| s.sense_boundary_strength) == 0;
        let hypo_formant_pull = if is_fast_conversational_bridge {
            if syn_info.is_some_and(|s| s.is_light_bridge_func) || is_neutral {
                0.16
            } else if syn_info.is_some_and(|s| s.is_verb_bridge_before_boundary) {
                0.12
            } else if rhyme_base < 0.130 {
                0.09
            } else {
                0.0
            }
        } else {
            0.0
        };
        let hypo_pitch_pull = if is_fast_conversational_bridge {
            if syn_info.is_some_and(|s| s.is_light_bridge_func) {
                0.22
            } else if syn_info.is_some_and(|s| s.is_verb_bridge_before_boundary) {
                0.14
            } else {
                0.0
            }
        } else {
            0.0
        };
        let neutral_schwa_form: FormantTuple = [
            510.0 * locus_base_scale * p_f1,
            1480.0 * locus_base_scale * p_f2,
            2580.0 * locus_base_scale * p_f3,
            3680.0 * locus_base_scale * p_f4,
        ];

        let sample_base_vowel_at = |t: f64| -> FormantTuple {
            if seg_intervals.len() == 1 || t <= seg_intervals[0].3 {
                return get_vowel_formants(seg_intervals[0].0, true);
            }
            let last_idx = seg_intervals.len() - 1;
            if t >= seg_intervals[last_idx].3 {
                return get_vowel_formants(seg_intervals[last_idx].0, true);
            }
            for i in 0..last_idx {
                let c0 = seg_intervals[i].3;
                let c1 = seg_intervals[i + 1].3;
                if t >= c0 && t <= c1 {
                    let u = (t - c0) / (c1 - c0).max(1e-4);
                    return blend_formants(
                        get_vowel_formants(seg_intervals[i].0, true),
                        get_vowel_formants(seg_intervals[i + 1].0, true),
                        cos_smooth(u),
                    );
                }
            }
            first_v_form
        };

        let sample_vowel_formants_at = |t: f64| -> FormantTuple {
            let mut f = sample_base_vowel_at(t);
            let dt_on = t - t_voicing_onset;
            if dt_on < trans_dur && locus_weight > 0.01 && spec.locus.is_some() {
                let u = clamp_f64(dt_on / trans_dur.max(1e-4), 0.0, 1.0);
                let w_locus_f1 = locus_weight * (1.0 - u).powf(1.75);
                let w_locus_f23 = locus_weight * (1.0 - u).powf(1.35);
                f = [
                    f[0] * (1.0 - w_locus_f1) + locus_form[0] * w_locus_f1,
                    f[1] * (1.0 - w_locus_f23) + locus_form[1] * w_locus_f23,
                    f[2] * (1.0 - w_locus_f23) + locus_form[2] * w_locus_f23,
                    f[3] * (1.0 - w_locus_f23) + locus_form[3] * w_locus_f23,
                ];
            } else if zero_carry_dur > 0.004 && dt_on < zero_carry_dur {
                let u = clamp_f64(dt_on / zero_carry_dur, 0.0, 1.0);
                f = blend_formants(prev_formants, f, cos_smooth(u));
            }

            let dt_end = t_vowel_end - t;
            if let Some(ctf) = coda_target_form {
                let coda_trans_dur = if tok_final == "ing" {
                    (vowel_dur * 0.20).min(0.020 / speed)
                } else if tok_final == "ian" || tok_final == "van" || is_open_compound_neutral {
                    (vowel_dur * 0.22).min(0.024 / speed)
                } else {
                    (vowel_dur * 0.36).min(0.045 / speed)
                };
                if dt_end < coda_trans_dur {
                    let u = 1.0 - clamp_f64(dt_end / coda_trans_dur, 0.0, 1.0);
                    let s = cos_smooth(u);
                    f = blend_formants(f, ctf, 0.38 * s);
                    if schwa_lift_f1 > 0.0 {
                        f[0] += schwa_lift_f1 * (PI * (u * 0.85).min(1.0)).sin();
                    }
                }
            } else if antic_dur > 0.005 && dt_end < antic_dur {
                if let Some(nlf) = next_locus_form {
                    let u = 1.0 - clamp_f64(dt_end / antic_dur, 0.0, 1.0);
                    let w_antic = (if next_is_glide_or_high_zero {
                        0.38
                    } else {
                        0.28
                    }) * cos_smooth(u);
                    f = blend_formants(f, nlf, w_antic);
                }
            }

            if hypo_formant_pull > 0.0 {
                f = [
                    f[0] * (1.0 - hypo_formant_pull) + neutral_schwa_form[0] * hypo_formant_pull,
                    f[1] * (1.0 - hypo_formant_pull) + neutral_schwa_form[1] * hypo_formant_pull,
                    f[2] * (1.0 - hypo_formant_pull) + neutral_schwa_form[2] * hypo_formant_pull,
                    f[3],
                ];
            }
            f
        };

        let (av_peak, _, _) = eval_syl_subglottal_at(0.45);
        let is_nasal_initial = spec.manner == ConsonantMannerType::Nasal;
        let ini_nas_zero = if is_nasal_initial {
            spec.nas_zero_hz
                .map_or(1480.0 * cons_freq_scale, |z| z * spec_freq_scale)
        } else {
            nas_zero_n
        };
        let is_nasalized_erhua = is_erhua
            && matches!(
                tok_final,
                "angr" | "iangr" | "uangr" | "engr" | "ingr" | "ongr" | "iongr"
            );
        let tok_is_non_clause_final =
            tok_downstep.is_some_and(|d| (d & FLAG_NON_CLAUSE_FINAL) != 0);
        let has_sense_group_caesura = has_next_in_phrase
            && syn_info.map_or(0, |s| s.sense_boundary_strength) == 2
            && next_starts_voiceless;
        let needs_clean_end =
            !has_next_in_phrase || next_starts_voiceless || has_sense_group_caesura;
        let vowel_end_rhyme_frac = vowel_dur / rhyme_dur.max(1e-4);
        let num_v_knots: usize = 8;

        for k in 0..=num_v_knots {
            let frac = (k as f64) / (num_v_knots as f64);
            let t_k = t_voicing_onset + frac * vowel_dur;
            let u_rhyme = clamp_f64((t_k - t_voicing_onset) / rhyme_dur.max(1e-4), 0.0, 1.0);
            let (av_peak_k, effort_tilt_k, breath_tail_u_k) = eval_syl_subglottal_at(u_rhyme);
            let tc = eval_tone_contour(
                tok_surface_tone,
                u_rhyme,
                prev_tone,
                tok_phrase_pos,
                tok_downstep_f64,
                tok_is_phrase_final,
                prev_end_st,
                tok_phrase_len,
            );
            let eff_rd_mod = if is_neutral {
                0.06
            } else if tc.creak > 0.02 {
                clamp_f64(tc.rd_mod * 0.90, -0.06, 0.24)
            } else {
                clamp_f64(tc.rd_mod * 0.62, -0.06, 0.20)
            };

            let dt_onset = t_k - t_voicing_onset;
            let micro_boost = if dt_onset < 0.022 {
                1.0 + (onset_f0_boost - 1.0) * (1.0 - dt_onset / 0.022)
            } else {
                1.0
            };
            let anchor_st = prev_end_st.map_or(0.0, |st| 0.65 * st);
            let eff_st = if hypo_pitch_pull > 0.0 {
                tc.st * (1.0 - hypo_pitch_pull) + anchor_st * hypo_pitch_pull
            } else {
                tc.st
            };
            let f0_k = f0_from_st(eff_st) * micro_boost;

            let carry_nas_span = if coda.is_some() {
                0.015
            } else if is_neutral {
                0.026
            } else {
                0.030
            };
            let carry_nas = if is_nasal_initial && dt_onset < carry_nas_span {
                (if coda.is_some() { 0.075 } else { 0.48 })
                    * (1.0 - dt_onset / carry_nas_span).powf(1.45)
            } else if tok_initial.is_empty() && prev_had_nasal_coda && dt_onset < 0.016 {
                0.075 * (1.0 - dt_onset / 0.016)
            } else {
                0.0
            };
            let pre_nas_start_rhyme = 0.60;
            let pre_nas = if coda.is_some()
                && u_rhyme > pre_nas_start_rhyme
                && vowel_end_rhyme_frac > pre_nas_start_rhyme + 0.01
            {
                0.34 * cos_smooth(
                    (u_rhyme - pre_nas_start_rhyme) / (vowel_end_rhyme_frac - pre_nas_start_rhyme),
                )
            } else if is_nasalized_erhua {
                0.26 + 0.24 * cos_smooth(frac)
            } else {
                0.0
            };
            let w_nas_k = carry_nas.max(pre_nas);
            let use_ng_nas = (carry_nas <= pre_nas) && (coda == Some("ng") || is_nasalized_erhua);
            let nas_z = if carry_nas > pre_nas {
                ini_nas_zero
            } else if use_ng_nas {
                nas_zero_ng
            } else {
                nas_zero_n
            };
            let nas_direct_k = if w_nas_k > 0.01 { Some(true) } else { None };
            let nas_pole_k = if w_nas_k > 0.01 {
                Some(nas_pole_base)
            } else {
                None
            };

            let is_seamless_voiced_start = matches!(
                spec.manner,
                ConsonantMannerType::Glide
                    | ConsonantMannerType::Approximant
                    | ConsonantMannerType::Lateral
            ) || (prev_ended_voiced && is_high_zero_final);
            let rise = 1.0
                - (if is_seamless_voiced_start {
                    0.14
                } else if is_nasal_initial {
                    0.22
                } else {
                    0.34
                }) * (-frac / if is_seamless_voiced_start { 0.16 } else { 0.14 }).exp();
            let sense_boundary_relax =
                if syn_info.map_or(0, |s| s.sense_boundary_strength) >= 2 && frac > 0.55 {
                    1.0 - 0.08 * cos_smooth((frac - 0.55) / 0.45)
                } else {
                    1.0
                };
            let relax = if frac > 0.36 {
                1.0 - (if coda.is_some() { 0.10 } else { 0.22 }) * ((frac - 0.36) / 0.64).powf(1.35)
            } else {
                1.0
            };
            let tone_tail_drop = if tok_surface_tone == 4 {
                1.0 - 0.15 * frac.powf(1.55)
            } else {
                1.0
            };
            let mut av_k = av_peak_k * rise * relax * tone_tail_drop * sense_boundary_relax;
            let mut ah_k = 0.0;
            let mut tilt_k = compute_mandarin_vowel_tilt_db(
                tok_surface_tone,
                u_rhyme,
                tc.st,
                tok.foot_role.as_deref(),
                is_connected_phrase && !is_tone_drill,
                has_next_in_phrase,
                tok_in_question,
                effort_tilt_k,
            );

            if k == 0 {
                if spec.manner == ConsonantMannerType::Glide {
                    av_k = clamp_f64(av_peak * 0.86, 0.66, 0.82);
                } else if is_high_zero_final && prev_ended_voiced {
                    av_k = clamp_f64(
                        if prev_end_av > 0.2 { prev_end_av } else { 0.72 },
                        0.68,
                        0.80,
                    );
                } else if tok_initial.is_empty() && prev_ended_voiced {
                    av_k = clamp_f64(av_peak * 0.56, 0.44, 0.60);
                } else if is_nasal_initial {
                    av_k = (av_peak * 0.90).min(spec.hold_av.unwrap_or(0.82) * 1.04);
                } else if matches!(
                    spec.manner,
                    ConsonantMannerType::Approximant | ConsonantMannerType::Lateral
                ) {
                    av_k = clamp_f64(av_peak * 0.82, 0.58, 0.80);
                } else {
                    let soft_start = matches!(
                        spec.manner,
                        ConsonantMannerType::GlottalStop
                            | ConsonantMannerType::StopAsp
                            | ConsonantMannerType::AffricateAsp
                            | ConsonantMannerType::Fricative
                            | ConsonantMannerType::GlottalFric
                    );
                    av_k = av_peak
                        * if soft_start {
                            db_to_gain(-10.5)
                        } else {
                            db_to_gain(-8.0)
                        };
                    ah_k = if onset_ah_carry > 0.0 {
                        onset_ah_carry
                    } else if spec.manner == ConsonantMannerType::GlottalStop && !prev_ended_voiced
                    {
                        0.015
                    } else {
                        0.0
                    };
                }
            } else if k == num_v_knots && coda.is_none() {
                if needs_clean_end {
                    let step_span = vowel_dur / (num_v_knots as f64);
                    let off_span = (if has_next_in_phrase {
                        0.015_f64
                    } else {
                        0.022_f64
                    })
                    .min(step_span * 0.82);
                    let av_off1 = av_peak * db_to_gain(-3.5);
                    let av_off2 = av_peak * db_to_gain(-11.5);
                    let av_off3 = av_peak * db_to_gain(-23.0);
                    push_knot(
                        t_k - off_span,
                        KnotProps {
                            f0: Some(f0_k),
                            av: Some(av_off1),
                            rd: Some(
                                base_rd + eff_rd_mod + if has_next_in_phrase { 0.06 } else { 0.12 },
                            ),
                            ah: Some(0.0),
                            tilt_db: Some(if has_next_in_phrase {
                                tilt_k + 0.8
                            } else {
                                tilt_k.max(3.6)
                            }),
                            w_nas: Some(0.0),
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: true,
                            w_lat: Some(0.0),
                            creak: Some(0.0),
                            ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                                sample_vowel_formants_at(t_k - off_span),
                                f0_k,
                                av_off1,
                            ))
                        },
                    );
                    push_knot(
                        t_k - off_span * 0.48,
                        KnotProps {
                            f0: Some(f0_k),
                            av: Some(av_off2),
                            rd: Some(
                                base_rd + eff_rd_mod + if has_next_in_phrase { 0.09 } else { 0.16 },
                            ),
                            ah: Some(if has_next_in_phrase { 0.0 } else { 0.02 }),
                            tilt_db: Some(if has_next_in_phrase {
                                tilt_k + 1.4
                            } else {
                                tilt_k.max(4.6)
                            }),
                            w_nas: Some(0.0),
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: true,
                            w_lat: Some(0.0),
                            creak: Some(0.0),
                            ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                                sample_vowel_formants_at(t_k - off_span * 0.48),
                                f0_k,
                                av_off2,
                            ))
                        },
                    );
                    push_knot(
                        t_k - off_span * 0.18,
                        KnotProps {
                            f0: Some(f0_k),
                            av: Some(av_off3),
                            rd: Some(
                                base_rd + eff_rd_mod + if has_next_in_phrase { 0.12 } else { 0.19 },
                            ),
                            ah: Some(if has_next_in_phrase { 0.0 } else { 0.03 }),
                            tilt_db: Some(if has_next_in_phrase {
                                tilt_k + 2.0
                            } else {
                                tilt_k.max(5.4)
                            }),
                            w_nas: Some(0.0),
                            nas_zero_hz: Some(nas_z),
                            w_lat: Some(0.0),
                            creak: Some(0.0),
                            ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                                sample_vowel_formants_at(t_k - off_span * 0.18),
                                f0_k,
                                av_off3,
                            ))
                        },
                    );
                    av_k = 0.0;
                    ah_k = if has_next_in_phrase { 0.0 } else { 0.03 };
                    tilt_k = if has_next_in_phrase {
                        tilt_k + 2.2
                    } else {
                        tilt_k.max(5.8)
                    };
                } else if next_is_glide_or_high_zero {
                    av_k = clamp_f64(av_peak * 0.84, 0.68, 0.80);
                } else {
                    av_k = clamp_f64(av_peak * 0.72, 0.58, 0.76);
                }
            }

            let f0_effort_rd = -0.05 * (tc.st / 3.0);
            let protect_glide_boundary_rd = (k == 0
                && (spec.manner == ConsonantMannerType::Glide
                    || (prev_ended_voiced && is_high_zero_final)))
                || (k == num_v_knots && coda.is_none() && next_is_glide_or_high_zero);
            let subglottal_relax_rd = if protect_glide_boundary_rd {
                0.0
            } else {
                0.055 * breath_tail_u_k
                    + if syn_info.map_or(0, |s| s.sense_boundary_strength) >= 2 && frac > 0.55 {
                        0.025 * cos_smooth((frac - 0.55) / 0.45)
                    } else {
                        0.0
                    }
            };
            let rd_k = if k == 0 && spec.manner.is_voiceless_onset() {
                spec.onset_rd.max(base_rd + 0.11)
            } else {
                base_rd
                    + eff_rd_mod
                    + f0_effort_rd
                    + subglottal_relax_rd
                    + if needs_clean_end && frac > 0.75 {
                        0.06 * ((frac - 0.75) / 0.25)
                    } else {
                        0.0
                    }
                    + if k == num_v_knots && !has_next_in_phrase {
                        0.18
                    } else {
                        0.0
                    }
            };

            let form_k = if w_nas_k < 0.45 {
                apply_high_pitch_vowel_f1_floor(sample_vowel_formants_at(t_k), f0_k, av_k)
            } else {
                sample_vowel_formants_at(t_k)
            };

            push_knot(
                t_k,
                KnotProps {
                    f0: Some(f0_k),
                    av: Some(av_k),
                    rd: Some(rd_k),
                    ah: Some(ah_k),
                    tilt_db: Some(if tok_is_non_clause_final && k == num_v_knots {
                        tilt_k.min(2.6)
                    } else {
                        tilt_k
                    }),
                    w_nas: Some(w_nas_k),
                    nas_pole_hz: nas_pole_k,
                    nas_zero_hz: Some(nas_z),
                    nas_zero_direct: nas_direct_k,
                    allow_nasal_bias: (!needs_clean_end || k < num_v_knots)
                        && (coda.is_none() || u_rhyme > pre_nas_start_rhyme),
                    w_lat: Some(0.0),
                    creak: Some(if is_neutral { 0.0 } else { tc.creak }),
                    ..KnotProps::base(form_k)
                },
            );

            if k == 0 && is_nasal_initial && coda.is_none() && carry_nas_span >= 0.020 {
                let step_span = vowel_dur / (num_v_knots as f64);
                let dt_carry = (carry_nas_span * 0.48).min(step_span * 0.65);
                if dt_carry >= 0.008 && dt_carry < step_span * 0.85 {
                    let t_carry = t_k + dt_carry;
                    let carry_mid = 0.48 * (1.0 - dt_carry / carry_nas_span).powf(1.45);
                    let u_carry =
                        clamp_f64((t_carry - t_voicing_onset) / rhyme_dur.max(1e-4), 0.0, 1.0);
                    let (av_peak_c, _, _) = eval_syl_subglottal_at(u_carry);
                    let av_carry = av_k.max(av_peak_c * 0.92);
                    push_knot(
                        t_carry,
                        KnotProps {
                            f0: Some(f0_k),
                            av: Some(av_carry),
                            rd: Some(rd_k),
                            ah: Some(0.0),
                            tilt_db: Some(tilt_k),
                            w_nas: Some(carry_mid),
                            nas_pole_hz: Some(nas_pole_base),
                            nas_zero_hz: Some(ini_nas_zero),
                            nas_zero_direct: Some(true),
                            allow_nasal_bias: true,
                            w_lat: Some(0.0),
                            creak: Some(if is_neutral { 0.0 } else { tc.creak }),
                            ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                                sample_vowel_formants_at(t_carry),
                                f0_k,
                                av_carry,
                            ))
                        },
                    );
                }
            }

            if k == 0 && spec.manner.is_voiceless_onset() {
                let step_span = vowel_dur / (num_v_knots as f64);
                let dt1 = 0.0055_f64.min(step_span * 0.34);
                let dt2 = 0.0135_f64.min(step_span * 0.72);
                let av_on1 = av_peak * db_to_gain(-3.2);
                let av_on2 = av_peak * db_to_gain(-0.6);
                push_knot(
                    t_voicing_onset + dt1,
                    KnotProps {
                        f0: Some(f0_k * 0.997),
                        av: Some(av_on1),
                        rd: Some(base_rd + eff_rd_mod + 0.055),
                        ah: Some(onset_ah_carry * 0.32),
                        tilt_db: Some(tilt_k),
                        w_nas: Some(w_nas_k),
                        nas_zero_hz: Some(nas_z),
                        allow_nasal_bias: coda.is_none(),
                        w_lat: Some(0.0),
                        creak: Some(0.0),
                        ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                            sample_vowel_formants_at(t_voicing_onset + dt1),
                            f0_k * 0.997,
                            av_on1,
                        ))
                    },
                );
                if dt2 > dt1 + 0.002 {
                    push_knot(
                        t_voicing_onset + dt2,
                        KnotProps {
                            f0: Some(f0_k * 0.994),
                            av: Some(av_on2),
                            rd: Some(base_rd + eff_rd_mod + 0.018),
                            ah: Some(0.0),
                            tilt_db: Some(tilt_k),
                            w_nas: Some(w_nas_k),
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: coda.is_none(),
                            w_lat: Some(0.0),
                            creak: Some(0.0),
                            ..KnotProps::base(apply_high_pitch_vowel_f1_floor(
                                sample_vowel_formants_at(t_voicing_onset + dt2),
                                f0_k * 0.994,
                                av_on2,
                            ))
                        },
                    );
                }
            }
            if k == num_v_knots && coda.is_none() {
                prev_end_av = av_k;
            }
        }

        // Subtle voiced-modulated homorganic apical frication for ʅ (zhi/chi/shi/ri) & ɿ (zi/ci/si)
        if tok_final == "i" && vowel_dur > 0.035 {
            if matches!(tok_initial, "zh" | "ch" | "sh" | "r") {
                consonants.push(ConsonantDescriptor {
                    start: t_voicing_onset,
                    end: t_vowel_end,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(false),
                    manner: Some("apical_retroflex".to_string()),
                    bp_low: Some(1850.0 * cons_freq_scale),
                    bp_high: Some(5200.0 * cons_freq_scale),
                    peak1: Some(2650.0 * cons_freq_scale),
                    peak2: Some(3950.0 * cons_freq_scale),
                    bw1: Some(460.0 * cons_freq_scale),
                    bw2: Some(740.0 * cons_freq_scale),
                    hp_stages: Some(2),
                    lp_stages: Some(2),
                    soft_lp_hz: Some(5600.0 * cons_freq_scale),
                    voice_mod: Some(0.86),
                    amp_rel: Some(0.030 * cons_amp_mul),
                    attack_ms: Some(14.0 * env_scale),
                    release_ms: Some(20.0 * env_scale),
                    ..ConsonantDescriptor::default()
                });
            } else if matches!(tok_initial, "z" | "c" | "s") {
                consonants.push(ConsonantDescriptor {
                    start: t_voicing_onset,
                    end: t_vowel_end,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(false),
                    manner: Some("apical_dental".to_string()),
                    bp_low: Some(3800.0 * cons_freq_scale),
                    bp_high: Some(8600.0 * cons_freq_scale),
                    peak1: Some(5100.0 * cons_freq_scale),
                    peak2: Some(7200.0 * cons_freq_scale),
                    bw1: Some(620.0 * cons_freq_scale),
                    bw2: Some(980.0 * cons_freq_scale),
                    hp_stages: Some(2),
                    lp_stages: Some(1),
                    soft_lp_hz: Some(9200.0 * cons_freq_scale),
                    voice_mod: Some(0.88),
                    amp_rel: Some(0.022 * cons_amp_mul),
                    attack_ms: Some(12.0 * env_scale),
                    release_ms: Some(18.0 * env_scale),
                    ..ConsonantDescriptor::default()
                });
            }
        }

        let vowel_ipa = get_vowel_phone_ipa_for_syllable(tok_initial, tok_final);
        let raw_vowel_pinyin = match coda {
            Some(c_str) => {
                let slice = &tok_final[..tok_final.len().saturating_sub(c_str.len())];
                if slice.is_empty() {
                    segs[0].v.replace('v', "ü")
                } else {
                    slice.replace('v', "ü")
                }
            }
            None => tok_final.replace('v', "ü"),
        };
        add_phone(
            &mut phones_gt,
            t_voicing_onset,
            t_vowel_end,
            vowel_ipa,
            "vowel",
        );
        target_guide_segments.push(TargetGuideSegment {
            label: vowel_ipa.to_string(),
            pinyin_part: raw_vowel_pinyin,
            role: "vowel".to_string(),
            hint: if coda.is_some() {
                "元音首条周期竖纹 → 高频变暗转入鼻尾".to_string()
            } else {
                "元音首条周期竖纹 → 尾音结束".to_string()
            },
        });

        if let Some(coda_str) = coda {
            let coda_ipa = if coda_str == "ng" { "ŋ" } else { "n" };
            let coda_key = if coda_str == "ng" {
                if tok_final == "ing" {
                    "ng_coda_front"
                } else {
                    "ng_coda"
                }
            } else {
                "n_coda"
            };
            let coda_form = get_vowel_formants(coda_key, false);
            let nas_z = if coda_str == "ng" {
                nas_zero_ng
            } else {
                nas_zero_n
            };

            events_gt.push(GroundTruthEvent {
                t: t_vowel_end,
                kind: "鼻音起".to_string(),
                label: format!("{coda_ipa} 鼻韵尾起"),
            });

            let tc_mid = eval_tone_contour(
                tok_surface_tone,
                0.80,
                prev_tone,
                tok_phrase_pos,
                tok_downstep_f64,
                tok_is_phrase_final,
                prev_end_st,
                tok_phrase_len,
            );
            let tc_end = eval_tone_contour(
                tok_surface_tone,
                0.98,
                prev_tone,
                tok_phrase_pos,
                tok_downstep_f64,
                tok_is_phrase_final,
                prev_end_st,
                tok_phrase_len,
            );
            let mid_rd_mod = if is_neutral {
                0.06
            } else {
                clamp_f64(tc_mid.rd_mod * 0.58, -0.05, 0.18)
            };
            let end_rd_mod = if is_neutral {
                0.08
            } else {
                clamp_f64(tc_end.rd_mod * 0.58, -0.05, 0.18)
            };

            // Keep abrupt <= 6 ms oral F1/F2 closure landmark (high-F2 ng_coda_front / dorsal ng_coda)
            // while ramping velic coupling smoothly over 16–22 ms into a rich sonorant nasal murmur
            // (strong AV, gentle bw1=118, damped bw2/bw3) so codas hum cleanly without sounding like [d/g].
            let coda_close_w_nas = if coda_str == "ng" { 0.68 } else { 0.64 };
            let coda_mid_w_nas = if coda_str == "ng" { 0.86 } else { 0.84 };
            let coda_end_w_nas = if coda_str == "ng" { 0.88 } else { 0.85 };
            let t_coda_close = t_vowel_end + (0.006 * env_scale).min(coda_dur * 0.20);
            let t_coda_mid =
                (t_vowel_end + (0.019 * env_scale).min(coda_dur * 0.50)).max(t_coda_close + 0.004);
            let t_coda_late = t_rhyme_end - (coda_dur * 0.24).min(0.012);
            let (av_peak_coda_mid, effort_tilt_coda_mid, breath_tail_mid) =
                eval_syl_subglottal_at(0.82);
            let (av_peak_coda_end, effort_tilt_coda_end, breath_tail_end) =
                eval_syl_subglottal_at(0.98);
            let coda_mid_tilt = if is_neutral {
                3.2
            } else {
                clamp_f64(2.1 + effort_tilt_coda_mid * 0.70, 1.5, 3.4)
            };
            let coda_murmur_av = if next_is_glide_or_high_zero {
                clamp_f64(av_peak_coda_mid * 0.80, 0.68, 0.82)
            } else {
                clamp_f64(av_peak_coda_mid * 0.76, 0.62, 0.80)
            };
            let coda_nas_direct = Some(true);

            // Sharp <= 6 ms oral F1/F2 closure landmark right after t_vowel_end, mid-velic ramp
            landmarks.push(t_vowel_end);
            push_knot(
                t_coda_close,
                KnotProps {
                    f0: Some(f0_from_st(tc_mid.st)),
                    av: Some((coda_murmur_av * 1.04).min(0.84)),
                    rd: Some(base_rd + mid_rd_mod + 0.04),
                    tilt_db: Some(coda_mid_tilt * 0.85),
                    w_nas: Some(coda_close_w_nas),
                    nas_pole_hz: Some(nas_pole_base),
                    nas_zero_hz: Some(nas_z),
                    nas_zero_direct: coda_nas_direct,
                    allow_nasal_bias: true,
                    creak: Some(0.0),
                    bw1: Some(112.0),
                    bw2: Some(220.0),
                    bw3: Some(300.0),
                    ..KnotProps::base(blend_formants(
                        sample_vowel_formants_at(t_vowel_end),
                        coda_form,
                        0.76,
                    ))
                },
            );

            push_knot(
                t_coda_mid,
                KnotProps {
                    f0: Some(f0_from_st(tc_mid.st)),
                    av: Some(coda_murmur_av),
                    rd: Some(
                        base_rd
                            + mid_rd_mod
                            + 0.05
                            + if next_is_glide_or_high_zero {
                                0.0
                            } else {
                                0.040 * breath_tail_mid
                            },
                    ),
                    tilt_db: Some(coda_mid_tilt),
                    w_nas: Some(coda_mid_w_nas),
                    nas_pole_hz: Some(nas_pole_base),
                    nas_zero_hz: Some(nas_z),
                    nas_zero_direct: coda_nas_direct,
                    allow_nasal_bias: true,
                    creak: Some(0.0),
                    bw1: Some(118.0),
                    bw2: Some(245.0),
                    bw3: Some(325.0),
                    ..KnotProps::base(coda_form)
                },
            );

            if needs_clean_end {
                let coda_exit_late = match (has_next_in_phrase, next_locus_form) {
                    (true, Some(nlf)) => blend_formants(coda_form, nlf, 0.14),
                    _ => coda_form,
                };
                let coda_exit_end = match (has_next_in_phrase, next_locus_form) {
                    (true, Some(nlf)) => blend_formants(coda_form, nlf, 0.28),
                    _ => coda_form,
                };
                push_knot(
                    t_coda_late,
                    KnotProps {
                        f0: Some(f0_from_st(tc_end.st)),
                        av: Some(av_peak_coda_end * if has_next_in_phrase { 0.54 } else { 0.48 }),
                        rd: Some(base_rd + end_rd_mod + 0.10 + 0.04 * breath_tail_end),
                        tilt_db: Some(if has_next_in_phrase || tok_is_non_clause_final {
                            clamp_f64(2.4 + effort_tilt_coda_end * 0.6, 1.8, 3.8)
                        } else {
                            4.0
                        }),
                        w_nas: Some(coda_end_w_nas),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nas_z),
                        nas_zero_direct: coda_nas_direct,
                        allow_nasal_bias: true,
                        creak: Some(0.0),
                        bw1: Some(122.0),
                        bw2: Some(250.0),
                        bw3: Some(330.0),
                        ..KnotProps::base(coda_exit_late)
                    },
                );
                push_knot(
                    t_rhyme_end,
                    KnotProps {
                        f0: Some(f0_from_st(tc_end.st)),
                        av: Some(0.0),
                        ah: Some(0.0),
                        rd: Some(base_rd + end_rd_mod + 0.16),
                        tilt_db: Some(if has_next_in_phrase || tok_is_non_clause_final {
                            3.0
                        } else {
                            4.8
                        }),
                        w_nas: Some(coda_end_w_nas * 0.55),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nas_z),
                        nas_zero_direct: coda_nas_direct,
                        ..KnotProps::base(coda_exit_end)
                    },
                );
                prev_end_av = 0.0;
                prev_formants = coda_exit_end;
            } else {
                let liaison_av = if next_is_glide_or_high_zero {
                    clamp_f64(av_peak * 0.80, 0.68, 0.80)
                } else {
                    clamp_f64(av_peak * 0.74, 0.64, 0.78)
                };
                let liaison_w_nas =
                    if next_spec.is_some_and(|ns| ns.manner == ConsonantMannerType::Nasal) {
                        coda_end_w_nas
                    } else if next_is_glide_or_high_zero {
                        0.24
                    } else {
                        0.50
                    };
                let late_form = match (next_is_glide_or_high_zero, next_locus_form) {
                    (true, Some(nlf)) => blend_formants(coda_form, nlf, 0.14),
                    _ => coda_form,
                };
                let liaison_form = match next_locus_form {
                    Some(nlf) => blend_formants(
                        coda_form,
                        nlf,
                        if next_is_glide_or_high_zero {
                            0.48
                        } else {
                            0.24
                        },
                    ),
                    None => coda_form,
                };

                push_knot(
                    t_coda_late,
                    KnotProps {
                        f0: Some(f0_from_st(tc_end.st)),
                        av: Some(if next_is_glide_or_high_zero {
                            clamp_f64(0.5 * (av_peak * 0.74 + liaison_av), 0.68, 0.80)
                        } else {
                            coda_murmur_av
                        }),
                        rd: Some(base_rd + end_rd_mod + 0.04),
                        tilt_db: Some(if next_is_glide_or_high_zero {
                            2.0
                        } else {
                            coda_mid_tilt
                        }),
                        w_nas: Some(if next_is_glide_or_high_zero {
                            coda_mid_w_nas * 0.72
                        } else {
                            coda_end_w_nas * 0.92
                        }),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nas_z),
                        nas_zero_direct: coda_nas_direct,
                        allow_nasal_bias: true,
                        creak: Some(0.0),
                        bw1: if next_is_glide_or_high_zero {
                            Some(108.0)
                        } else {
                            Some(118.0)
                        },
                        bw2: if next_is_glide_or_high_zero {
                            Some(180.0)
                        } else {
                            Some(245.0)
                        },
                        bw3: if next_is_glide_or_high_zero {
                            Some(235.0)
                        } else {
                            Some(325.0)
                        },
                        ..KnotProps::base(late_form)
                    },
                );
                push_knot(
                    t_rhyme_end - 0.002 * env_scale,
                    KnotProps {
                        f0: Some(f0_from_st(tc_end.st)),
                        av: Some(liaison_av),
                        rd: Some(base_rd + end_rd_mod + 0.03),
                        tilt_db: Some(if is_neutral {
                            3.2
                        } else if next_is_glide_or_high_zero {
                            1.6
                        } else {
                            2.4
                        }),
                        w_nas: Some(liaison_w_nas),
                        nas_pole_hz: Some(nas_pole_base),
                        nas_zero_hz: Some(nas_z),
                        nas_zero_direct: coda_nas_direct,
                        creak: Some(0.0),
                        ..KnotProps::base(liaison_form)
                    },
                );
                prev_end_av = liaison_av;
                prev_formants = liaison_form;
            }

            add_phone(
                &mut phones_gt,
                t_vowel_end,
                t_rhyme_end,
                coda_ipa,
                "coda_nasal",
            );
            target_guide_segments.push(TargetGuideSegment {
                label: coda_ipa.to_string(),
                pinyin_part: coda_str.to_string(),
                role: "coda_nasal".to_string(),
                hint: "高频能量跌落 → 鼻韵尾收束".to_string(),
            });
            events_gt.push(GroundTruthEvent {
                t: t_rhyme_end,
                kind: "元音结束".to_string(),
                label: format!("{tok_marked} 音节结束"),
            });
            prev_end_st = Some(tc_end.st);
        } else {
            let tc_final = eval_tone_contour(
                tok_surface_tone,
                1.0,
                prev_tone,
                tok_phrase_pos,
                tok_downstep_f64,
                tok_is_phrase_final,
                prev_end_st,
                tok_phrase_len,
            );
            events_gt.push(GroundTruthEvent {
                t: t_rhyme_end,
                kind: "元音结束".to_string(),
                label: format!("{tok_marked} 元音结束"),
            });
            prev_formants = sample_vowel_formants_at(t_rhyme_end);
            prev_end_st = Some(tc_final.st);
        }

        if needs_clean_end {
            landmarks.push(t_rhyme_end);
        }

        let display_txt = tok
            .hanzi
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(tok_marked)
            .to_string();
        syllables_gt.push(GroundTruthSyllable {
            xmin: t_syl_audible_start,
            xmax: t_rhyme_end,
            text: display_txt,
            pinyin: tok_marked.to_string(),
            raw_pinyin: tok.pinyin.clone(),
            tone: tok_tone,
            surface_tone: Some(if tok_surface_tone == 30 {
                3
            } else {
                tok_surface_tone
            }),
            ..GroundTruthSyllable::default()
        });

        if !has_next_in_phrase {
            let exit_f0 = prev_end_st.map_or(f0_ref * 0.88, |st| f0_from_st(st) * 0.97);
            push_knot(
                t_rhyme_end + 0.006 * env_scale,
                KnotProps {
                    f0: Some(exit_f0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(1.38),
                    tilt_db: Some(5.6),
                    w_nas: Some(0.0),
                    ..KnotProps::base(prev_formants)
                },
            );
        }

        if has_sense_group_caesura {
            let caesura_dur = 0.056 / speed;
            let t_caesura_end = t_rhyme_end + caesura_dur;
            let (nf0, nrd, ntilt, nform) =
                resolve_syllable_silent_prep(tok_idx + 1, tok_surface_tone);
            push_knot(
                t_rhyme_end + (caesura_dur * 0.22).min(0.008),
                KnotProps {
                    f0: Some(prev_end_st.map_or(f0_ref * 0.92, |st| f0_from_st(st) * 0.98)),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(1.34),
                    tilt_db: Some(4.6),
                    w_nas: Some(0.0),
                    ..KnotProps::base(prev_formants)
                },
            );
            push_knot(
                (t_rhyme_end + 0.012).max(t_caesura_end - 0.004),
                KnotProps {
                    f0: Some(nf0),
                    av: Some(0.0),
                    ah: Some(0.0),
                    rd: Some(nrd),
                    tilt_db: Some(ntilt),
                    w_nas: Some(0.0),
                    ..KnotProps::base(nform)
                },
            );
            add_phone(&mut phones_gt, t_rhyme_end, t_caesura_end, "", "silence");
            cursor = t_caesura_end;
            prev_tone = tok_surface_tone;
            prev_ended_voiced = false;
            prev_had_nasal_coda = false;
            prev_end_av = 0.0;
            prev_final.clear();
            prev_formants = nform;
        } else {
            cursor = t_rhyme_end;
            prev_tone = tok_surface_tone;
            prev_ended_voiced = true;
            prev_had_nasal_coda = coda.is_some();
            prev_final = tok_final.to_string();
        }
    }

    let total_duration = cursor + tail_sil;
    push_knot(
        total_duration,
        KnotProps {
            f0: Some(prev_end_st.map_or(f0_ref * 0.88, |st| f0_from_st(st) * 0.94)),
            av: Some(0.0),
            ah: Some(0.0),
            rd: Some(1.38),
            tilt_db: Some(5.8),
            w_nas: Some(0.0),
            ..KnotProps::base(prev_formants)
        },
    );

    add_phone(&mut phones_gt, cursor, total_duration, "", "silence");

    let syllable_count = syllables_gt.len();
    let mut full_syllables: Vec<GroundTruthSyllable> = Vec::with_capacity(syllable_count * 2 + 1);
    let mut s_cur = 0.0_f64;
    for sy in syllables_gt {
        if sy.xmin > s_cur + 1e-4 {
            full_syllables.push(GroundTruthSyllable {
                xmin: s_cur,
                xmax: sy.xmin,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                ..GroundTruthSyllable::default()
            });
        }
        let xmin = full_syllables.last().map_or(sy.xmin, |l| l.xmax);
        let xmax = sy.xmax;
        full_syllables.push(GroundTruthSyllable { xmin, ..sy });
        s_cur = xmax;
    }
    if total_duration > s_cur + 1e-4 {
        full_syllables.push(GroundTruthSyllable {
            xmin: s_cur,
            xmax: total_duration,
            text: String::new(),
            pinyin: String::new(),
            tone: 0,
            ..GroundTruthSyllable::default()
        });
    }

    if let Some(last_ph) = phones_gt.last_mut() {
        last_ph.xmax = total_duration;
    }
    if let Some(last_sy) = full_syllables.last_mut() {
        last_sy.xmax = total_duration;
    }
    events_gt.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    landmarks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut boundary_count: usize = 0;
    let mut last_bnd = -1.0_f64;
    for i in 0..phones_gt.len().saturating_sub(1) {
        let t = phones_gt[i].xmax;
        if t <= 0.002 || t >= total_duration - 0.002 {
            continue;
        }
        if last_bnd >= 0.0 && t - last_bnd <= 0.001 {
            continue;
        }
        boundary_count += 1;
        last_bnd = t;
    }

    let seg_count = target_guide_segments.len();
    let target_guide = TargetGuide {
        segments: target_guide_segments,
        segment_count: Some(seg_count),
        boundary_count,
        summary: format!(
            "本题目标：切出 {seg_count} 个音段（共 {boundary_count} 条边界），静音与闭塞留空"
        ),
        rule_summary: "静音与塞音闭塞留空，只需切出以上各音段的起止边界（清塞音从除阻冲直条开始）"
            .to_string(),
    };

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref,
        vt_scale: plan_vt_scale,
        seed,
        noise_floor_db,
        knots,
        landmarks,
        stop_closures,
        consonants,
        ..SynthesisPlan::default()
    };

    let ground_truth = GroundTruth {
        duration: total_duration,
        syllables: full_syllables,
        phones: phones_gt,
        events: events_gt,
        target_guide,
    };

    Ok(CompileMandarinResult {
        plan,
        ground_truth,
        tokens,
        meta: CompileMandarinMeta {
            lang: "zh".to_string(),
            voice,
            f0_ref,
            vt_scale,
            speed,
            tone_sandhi,
            lexical_neutral_tone,
            syllable_count,
        },
    })
}

fn build_empty_silent_result(
    overrides: Option<&MandarinCompileOverrides>,
) -> CompileMandarinResult {
    let default_ov = MandarinCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);
    let voice = ov.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let user_f0_scale = clamp_or(ov.f0_scale, 0.7, 1.4, 1.0);
    let f0_ref = (if gender == VoiceGender::Male {
        136.0
    } else {
        232.0
    }) * user_f0_scale
        * profile.f0_scale;
    let vt_scale = clamp_or(ov.vt_scale, 0.82, 1.18, 1.0);
    let plan_vt_scale = if matches!(voice, PhoneticsVoice::Female | PhoneticsVoice::Male) {
        vt_scale
    } else {
        clamp_f64(vt_scale / profile.high_formant_scale, 0.76, 1.28)
    };
    let speed = clamp_or(ov.speed, 0.5, 2.5, 1.0);
    let tone_sandhi = ov.tone_sandhi.unwrap_or(true);
    let lexical_neutral_tone = ov.lexical_neutral_tone.unwrap_or(true);
    let duration = (0.190 / speed.powf(0.70)).max(0.05);
    let neutral_f =
        vowel_formant_by_gender(gender, "eng_e").unwrap_or([500.0, 1400.0, 2600.0, 3800.0]);
    let [p_bw1, p_bw2, p_bw3, p_bw4] = profile.bw_scale;
    let bw = if gender == VoiceGender::Male {
        [66.0 * p_bw1, 90.0 * p_bw2, 132.0 * p_bw3, 195.0 * p_bw4]
    } else {
        [72.0 * p_bw1, 100.0 * p_bw2, 148.0 * p_bw3, 220.0 * p_bw4]
    };
    let make_silent_knot = |t: f64| SynthesisKnot {
        t,
        f0: Some(f0_ref),
        av: Some(0.0),
        rd: Some(clamp_f64(1.32 + profile.rd_offset, 0.55, 2.45)),
        ah: Some(0.0),
        tilt_db: Some(4.5),
        w_nas: Some(0.0),
        nas_zero_hz: Some(1400.0),
        w_lat: Some(0.0),
        voiced_stop: Some(0.0),
        creak: Some(0.0),
        f1: Some(neutral_f[0]),
        f2: Some(neutral_f[1]),
        f3: Some(neutral_f[2]),
        f4: Some(neutral_f[3]),
        bw1: Some(bw[0]),
        bw2: Some(bw[1]),
        bw3: Some(bw[2]),
        bw4: Some(bw[3]),
        ..SynthesisKnot::default()
    };

    CompileMandarinResult {
        plan: SynthesisPlan {
            duration,
            voice,
            f0_ref,
            vt_scale: plan_vt_scale,
            seed: ov.seed.unwrap_or(20260417),
            noise_floor_db: ov.noise_floor_db.filter(|v| v.is_finite()),
            knots: vec![make_silent_knot(0.0), make_silent_knot(duration)],
            landmarks: Vec::new(),
            stop_closures: Vec::new(),
            consonants: Vec::new(),
            ..SynthesisPlan::default()
        },
        ground_truth: GroundTruth {
            duration,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: duration,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                ..GroundTruthSyllable::default()
            }],
            phones: vec![GroundTruthPhone {
                xmin: 0.0,
                xmax: duration,
                text: String::new(),
                role: "silence".to_string(),
            }],
            events: Vec::new(),
            target_guide: TargetGuide {
                segments: Vec::new(),
                segment_count: Some(0),
                boundary_count: 0,
                summary: "本题目标：切出 0 个音段（共 0 条边界），静音与闭塞留空".to_string(),
                rule_summary:
                    "静音与塞音闭塞留空，只需切出以上各音段的起止边界（清塞音从除阻冲直条开始）"
                        .to_string(),
            },
        },
        tokens: Vec::new(),
        meta: CompileMandarinMeta {
            lang: "zh".to_string(),
            voice,
            f0_ref,
            vt_scale,
            speed,
            tone_sandhi,
            lexical_neutral_tone,
            syllable_count: 0,
        },
    }
}

pub fn try_compile_mandarin_utterance(
    input: &str,
    overrides: Option<&MandarinCompileOverrides>,
) -> Result<CompileMandarinResult, String> {
    let lexical_neutral_tone = overrides
        .and_then(|o| o.lexical_neutral_tone)
        .unwrap_or(true);
    let tokens = parse_pinyin_sequence(input, lexical_neutral_tone);
    compile_from_parsed_tokens(tokens, overrides)
}

pub fn compile_mandarin_from_resolution(
    resolution: &UtteranceResolution,
    overrides: Option<&MandarinCompileOverrides>,
) -> CompileMandarinResult {
    let lexical_neutral_tone = overrides
        .and_then(|o| o.lexical_neutral_tone)
        .unwrap_or(true);
    let tokens = parse_tokens_from_resolution(resolution, lexical_neutral_tone);
    compile_from_parsed_tokens(tokens, overrides)
        .unwrap_or_else(|_| build_empty_silent_result(overrides))
}

pub fn compile_mandarin_utterance(
    input: &str,
    overrides: Option<&MandarinCompileOverrides>,
) -> CompileMandarinResult {
    try_compile_mandarin_utterance(input, overrides)
        .unwrap_or_else(|_| build_empty_silent_result(overrides))
}
