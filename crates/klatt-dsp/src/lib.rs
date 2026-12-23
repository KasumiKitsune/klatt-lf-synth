//! Unified Klatt-LF Source-Tract Physical DSP Synthesis Kernel (`crates/klatt-dsp`).

pub mod consonants;
pub mod glottal_lf;
pub mod mastering;
pub mod resonators;
pub mod studio_voiceprints_data;
pub mod trajectory;
pub mod voice_print;

use std::borrow::Cow;

use klatt_types::{
    create_prng, resolve_voice_profile, PhoneticsPrinciples, SynthesisCurves, SynthesisKnot,
    SynthesisOutput, SynthesisPlan, SynthesizePlanOptions, VoiceGender, VoicePrint,
};

pub use consonants::{rms_normalize_slice, synthesize_consonant_track, ParallelTractTracks};
pub use glottal_lf::{
    design_lowpass_sinc_fir, generate_glottal_source, generate_glottal_source_with_ext, get_lf_lut,
    solve_lf_cycle_params, GlottalSourceExt, GlottalSourceOutput, GlottalSourceParams,
    LfCycleParams, LfLut, LpNoiseSource,
};
pub use mastering::{
    apply_all_pass_phase_rotator, apply_causal_cavity_fir64_in_place, apply_frame_rms_leveling,
    apply_lookahead_limiter, build_closure_atten_db, build_closure_mask,
    generate_studio_ambient_noise, run_mastering_chain, MasteringChainParams,
};
pub use resonators::{
    biquad_coeffs_allpass, biquad_coeffs_bpf, biquad_coeffs_high_shelf, biquad_coeffs_hpf,
    biquad_coeffs_low_shelf, biquad_coeffs_lpf, biquad_coeffs_notch, biquad_coeffs_peak_eq, clamp,
    run_bandpass, run_bandpass_in_place, run_bandpass_into, run_biquad, run_biquad_in_place,
    run_biquad_into, run_klatt_output_lp_filter, run_klatt_output_lp_filter_in_place,
    run_klatt_parallel_resonator, run_klatt_tilt_filter, run_klatt_tilt_filter_in_place,
    run_normal_form_resonator, run_normal_form_resonator_in_place, run_pole_zero_branch,
    run_pole_zero_branch_in_place, run_weighted_direct_pole_zero_in_place,
    run_weighted_pole_zero_in_place, BiquadCoeffs, ParamTrack, TWO_PI,
};
pub use trajectory::{
    box_blur_pass, build_landmark_mask, eval_dual_scale_track, gaussian_smooth_3_pass,
    make_dual_scale_track, pchip_eval, pchip_eval_into, smooth_3_pass_into, TrajectoryMode,
};
pub use voice_print::{
    adapt_cavity_fir_to_sample_rate, adapt_voice_print_compile_overrides, extract_voice_print,
    get_studio_voice_print, get_studio_voice_print_ref, resolve_voice_print, studio_voice_prints,
    AdaptedCompileOverrides, VOICE_PRINT_BASE_SR, VOICE_PRINT_FIR_TAPS, VOICE_PRINT_GCI_PHASE,
    VOICE_PRINT_RESIDUAL_LEN,
};

pub const DEFAULT_PRINCIPLES: PhoneticsPrinciples = PhoneticsPrinciples {
    open_phase_breath: true,
    fast_landmarks: true,
    piriform_notch: true,
    unvoiced_post_mix: false,
    eddy_flutter: true,
    all_pass_phase: false,
    studio_voice_print: true,
};

pub const MAX_SYNTH_DURATION_SEC: f64 = 25.0;

const DSP_FASTPATH_BLOCK: usize = 4096;

#[inline]
fn valid_num(v: Option<f64>, fallback: f64) -> f64 {
    match v {
        Some(x) if x.is_finite() => x,
        _ => fallback,
    }
}

/// Synthesize a complete mono speech or singing waveform from a `SynthesisPlan`.
pub fn synthesize_from_plan(
    plan: &SynthesisPlan,
    options: Option<&SynthesizePlanOptions>,
) -> SynthesisOutput {
    let raw_sr = options.and_then(|o| o.sample_rate).unwrap_or(44100) as f64;
    let sr = clamp(raw_sr, 16000.0, 96000.0).round() as u32;
    let sr_f = sr as f64;

    let raw_os = options.and_then(|o| o.oversample).unwrap_or(4) as f64;
    let oversample = clamp(raw_os, 2.0, 8.0).round() as u32;

    let principles = DEFAULT_PRINCIPLES.apply_patch(options.and_then(|o| o.principles.as_ref()));

    let max_dur = match options.and_then(|o| o.max_duration_sec) {
        Some(m) if m.is_finite() && m > 0.05 => clamp(m, 0.1, 900.0),
        _ => MAX_SYNTH_DURATION_SEC,
    };
    let duration = clamp(
        if plan.duration.is_finite() {
            plan.duration
        } else {
            0.5
        },
        0.05,
        max_dur,
    );
    let n = ((duration * sr_f).round() as usize).max(64);

    let noise_floor_linear = match plan.noise_floor_db {
        Some(nf) if nf.is_finite() => 10.0_f64.powf(clamp(nf, -66.0, -20.0) / 20.0),
        _ => 0.0,
    };
    let allow_silent_fast_path = !(noise_floor_linear > 0.0);

    let profile = resolve_voice_profile(plan.voice);
    let voice = profile.gender;

    let active_voice_print: Option<Cow<'_, VoicePrint>> =
        if let Some(vp_opt) = options.and_then(|o| o.voice_print.as_ref()) {
            if vp_opt.is_disabled() {
                None
            } else if let Some(vp) = vp_opt.custom_voice_print() {
                Some(Cow::Borrowed(vp))
            } else if let Some(sl) = options.and_then(|o| o.voice_slice.as_ref()) {
                Some(Cow::Owned(extract_voice_print(
                    &sl.pcm,
                    sl.sample_rate,
                    None,
                )))
            } else {
                Some(Cow::Borrowed(get_studio_voice_print_ref(profile.id)))
            }
        } else if let Some(sl) = options.and_then(|o| o.voice_slice.as_ref()) {
            Some(Cow::Owned(extract_voice_print(
                &sl.pcm,
                sl.sample_rate,
                None,
            )))
        } else if let Some(vp_plan) = plan.voice_print.as_ref() {
            if vp_plan.is_disabled() {
                None
            } else if let Some(vp) = vp_plan.custom_voice_print() {
                Some(Cow::Borrowed(vp))
            } else if let Some(sl) = plan.voice_slice.as_ref() {
                Some(Cow::Owned(extract_voice_print(
                    &sl.pcm,
                    sl.sample_rate,
                    None,
                )))
            } else {
                Some(Cow::Borrowed(get_studio_voice_print_ref(profile.id)))
            }
        } else if let Some(sl) = plan.voice_slice.as_ref() {
            Some(Cow::Owned(extract_voice_print(
                &sl.pcm,
                sl.sample_rate,
                None,
            )))
        } else if principles.studio_voice_print {
            Some(Cow::Borrowed(get_studio_voice_print_ref(profile.id)))
        } else {
            None
        };

    let is_singing = options
        .and_then(|o| o.is_singing)
        .or(plan.is_singing)
        .unwrap_or_else(|| plan.disable_larynx_coupling.unwrap_or(false));

    let vt_scale_raw = if plan.vt_scale.is_finite() && plan.vt_scale != 0.0 {
        plan.vt_scale
    } else {
        1.0
    };
    let vt_scale = clamp(vt_scale_raw, 0.75, 1.3);
    let inv_vt = 1.0 / vt_scale;
    let hf_scale = clamp(profile.high_formant_scale, 0.85, 1.18);
    let high_inv_vt = inv_vt * hf_scale;
    let chest_mul = clamp(profile.chest_body_mul, 0.78, 1.32);
    let pres_offset_db = clamp(profile.presence_db_offset, -2.5, 2.5);
    let larynx_coupling = clamp(profile.larynx_coupling, 0.0, 0.035);

    let default_f0_ref = (if voice == VoiceGender::Male {
        128.0
    } else {
        220.0
    }) * profile.f0_scale;
    let f0_ref = if plan.f0_ref.is_finite() && plan.f0_ref > 0.0 {
        clamp(plan.f0_ref, 48.0, 1180.0)
    } else {
        default_f0_ref
    };
    let seed = plan.seed;

    let def_modal_rd = clamp(
        (if voice == VoiceGender::Male {
            0.88
        } else {
            0.95
        }) + profile.rd_offset,
        0.35,
        3.0,
    );
    let def_f1 = (if voice == VoiceGender::Male {
        450.0
    } else {
        500.0
    }) * profile.formant_scale[0]
        * inv_vt;
    let def_f2 = (if voice == VoiceGender::Male {
        1350.0
    } else {
        1500.0
    }) * profile.formant_scale[1]
        * inv_vt;
    let def_f3 = (if voice == VoiceGender::Male {
        2420.0
    } else {
        2600.0
    }) * profile.formant_scale[2]
        * inv_vt;
    let def_f4 = (if voice == VoiceGender::Male {
        3450.0
    } else {
        3800.0
    }) * profile.formant_scale[3]
        * inv_vt;
    let def_nas_z = (if voice == VoiceGender::Male {
        1180.0
    } else {
        1380.0
    }) * inv_vt
        * profile.formant_scale[1];
    let def_bw1 = (if voice == VoiceGender::Male {
        76.0
    } else {
        84.0
    }) * profile.bw_scale[0];
    let def_bw2 = (if voice == VoiceGender::Male {
        95.0
    } else {
        105.0
    }) * profile.bw_scale[1];
    let def_bw3 = (if voice == VoiceGender::Male {
        130.0
    } else {
        144.0
    }) * profile.bw_scale[2];
    let def_bw4 = (if voice == VoiceGender::Male {
        190.0
    } else {
        212.0
    }) * profile.bw_scale[3];

    let fallback_knot = SynthesisKnot {
        t: 0.0,
        f0: Some(f0_ref),
        av: Some(0.0),
        rd: Some(def_modal_rd),
        ah: Some(0.0),
        tilt_db: Some(0.0),
        w_nas: Some(0.0),
        nas_zero_hz: Some(def_nas_z),
        w_lat: Some(0.0),
        voiced_stop: Some(0.0),
        creak: Some(0.0),
        f1: Some(def_f1),
        f2: Some(def_f2),
        f3: Some(def_f3),
        f4: Some(def_f4),
        bw1: Some(def_bw1),
        bw2: Some(def_bw2),
        bw3: Some(def_bw3),
        bw4: Some(def_bw4),
        ..SynthesisKnot::default()
    };

    let knot_t_margin = duration.max(1.0) * 2.0 + 10.0;
    let knot_t_min = -knot_t_margin;
    let knot_t_max = duration + knot_t_margin;
    let clamp_knot_t = |t: f64| -> f64 {
        if t.is_finite() {
            clamp(t, knot_t_min, knot_t_max)
        } else {
            0.0
        }
    };

    let mut raw_knots: Vec<&SynthesisKnot> = if plan.knots.is_empty() {
        vec![&fallback_knot]
    } else {
        let mut refs: Vec<&SynthesisKnot> = plan.knots.iter().collect();
        refs.sort_by(|a, b| {
            let ta = clamp_knot_t(a.t);
            let tb = clamp_knot_t(b.t);
            ta.total_cmp(&tb)
        });
        refs
    };

    let mut knots: Vec<&SynthesisKnot> = Vec::with_capacity(raw_knots.len());
    for k in raw_knots.drain(..) {
        let kt = clamp_knot_t(k.t);
        if let Some(last) = knots.last_mut() {
            let last_t = clamp_knot_t(last.t);
            if kt - last_t < 1e-5 {
                *last = k;
                continue;
            }
        }
        knots.push(k);
    }

    let m = knots.len();
    let mut ts = vec![0.0; m];
    let mut k_f0 = vec![0.0; m];
    let mut k_av = vec![0.0; m];
    let mut k_rd = vec![0.0; m];
    let mut k_ah = vec![0.0; m];
    let mut k_tilt_db = vec![0.0; m];
    let mut k_w_nas = vec![0.0; m];
    let mut k_nas_z = vec![0.0; m];
    let mut k_w_lat = vec![0.0; m];
    let mut k_v_stop = vec![0.0; m];
    let mut k_creak = vec![0.0; m];
    let mut k_f1 = vec![0.0; m];
    let mut k_f2 = vec![0.0; m];
    let mut k_f3 = vec![0.0; m];
    let mut k_f4 = vec![0.0; m];
    let mut k_bw1 = vec![0.0; m];
    let mut k_bw2 = vec![0.0; m];
    let mut k_bw3 = vec![0.0; m];
    let mut k_bw4 = vec![0.0; m];

    let mut has_tilt_db = false;
    let mut has_w_nas = false;
    let mut has_w_lat = false;
    let mut has_creak = false;
    let mut has_breathy_ah = false;
    let mut has_nas_direct = false;
    let mut has_nas_pole = false;
    let mut has_nas_zero_bw = false;
    let mut has_nas2 = false;
    let mut has_lat_custom = false;
    let mut has_f5_ov = false;
    let mut has_bw5_ov = false;
    let mut has_oq_ov = false;
    let mut has_creak_irreg = false;
    let mut has_sub_mix = false;

    for (i, k) in knots.iter().enumerate() {
        ts[i] = clamp_knot_t(k.t);
        k_f0[i] = valid_num(k.f0, f0_ref);
        k_av[i] = clamp(valid_num(k.av, 0.0), 0.0, 1.2);
        k_rd[i] = clamp(valid_num(k.rd, def_modal_rd), 0.35, 3.0);
        k_ah[i] = clamp(valid_num(k.ah, 0.0), 0.0, 1.2);
        k_tilt_db[i] = clamp(valid_num(k.tilt_db, 0.0), -12.0, 20.0);
        if k_tilt_db[i].abs() > 1e-6 {
            has_tilt_db = true;
        }
        k_w_nas[i] = clamp(valid_num(k.w_nas, 0.0), 0.0, 1.0);
        if k_w_nas[i] > 1e-6 {
            has_w_nas = true;
        }
        k_nas_z[i] = valid_num(k.nas_zero_hz, def_nas_z);
        k_w_lat[i] = clamp(valid_num(k.w_lat, 0.0), 0.0, 1.0);
        if k_w_lat[i] > 1e-6 {
            has_w_lat = true;
        }
        k_v_stop[i] = clamp(valid_num(k.voiced_stop, 0.0), 0.0, 1.0);
        k_creak[i] = clamp(valid_num(k.creak, 0.0), 0.0, 1.0);
        if k_creak[i] > 1e-6 {
            has_creak = true;
        }
        if k.breathy_ah.is_some_and(|v| v.is_finite() && v > 1e-6) {
            has_breathy_ah = true;
        }
        if k.nas_zero_direct == Some(true)
            || k.nas_pole_hz.is_some()
            || k.nas_pole2_hz.is_some()
            || k.nas_zero2_hz.is_some()
        {
            has_nas_direct = true;
        }
        if k.nas_pole_hz.is_some() {
            has_nas_pole = true;
        }
        if k.nas_zero_bw.is_some() {
            has_nas_zero_bw = true;
        }
        if k.nas_pole2_hz.is_some() || k.nas_zero2_hz.is_some() {
            has_nas2 = true;
        }
        if k.lat_zero_hz.is_some() || k.lat_pole_hz.is_some() {
            has_lat_custom = true;
        }
        if k.f5.is_some() {
            has_f5_ov = true;
        }
        if k.bw5.is_some() {
            has_bw5_ov = true;
        }
        if k.oq_override.is_some() {
            has_oq_ov = true;
        }
        if k.creak_irregularity.is_some() {
            has_creak_irreg = true;
        }
        if k.subharmonic_mix.is_some() {
            has_sub_mix = true;
        }
        k_f1[i] = valid_num(k.f1, def_f1);
        k_f2[i] = valid_num(k.f2, def_f2);
        k_f3[i] = valid_num(k.f3, def_f3);
        k_f4[i] = valid_num(k.f4, def_f4);
        k_bw1[i] = valid_num(k.bw1, def_bw1) * 1.12;
        k_bw2[i] = valid_num(k.bw2, def_bw2) * 1.22;
        k_bw3[i] = valid_num(k.bw3, def_bw3) * 1.22;
        k_bw4[i] = valid_num(k.bw4, def_bw4) * 1.10;
    }

    // 2. Multi-Scale Articulatory Trajectories
    let mut scratch_a = vec![0.0; n];
    let mut scratch_b = vec![0.0; n];
    let mut raw_work = vec![0.0; n];
    let mut fast_work = vec![0.0; n];
    let mut pchip_h = vec![0.0; m.saturating_sub(1).max(1)];
    let mut pchip_delta = vec![0.0; m.saturating_sub(1).max(1)];
    let mut pchip_d = vec![0.0; m.max(1)];

    let bounded_landmarks: Vec<f64> = if principles.fast_landmarks {
        let lm_min = -1.0;
        let lm_max = duration + 1.0;
        plan.landmarks
            .iter()
            .copied()
            .filter(|&t| t.is_finite() && (lm_min..=lm_max).contains(&t))
            .collect()
    } else {
        Vec::new()
    };
    let lm_mask = if principles.fast_landmarks {
        Some(build_landmark_mask(&bounded_landmarks, n, sr_f, 0.014))
    } else {
        None
    };
    let lm_formant_mask = if principles.fast_landmarks {
        Some(build_landmark_mask(&bounded_landmarks, n, sr_f, 0.0085))
    } else {
        None
    };

    let f0_arr = if let Some(ps_sec) = plan.pitch_smooth_sec.filter(|v| v.is_finite()) {
        pchip_eval_into(
            &ts,
            &k_f0,
            n,
            sr_f,
            &mut raw_work,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
        );
        let mut out_f0 = vec![0.0; n];
        smooth_3_pass_into(
            &raw_work,
            clamp(ps_sec, 0.0008, 0.05) * sr_f,
            &mut scratch_a,
            &mut scratch_b,
            &mut out_f0,
        );
        out_f0
    } else {
        eval_dual_scale_track(
            &ts,
            &k_f0,
            n,
            sr_f,
            lm_mask.as_deref(),
            false,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Pitch,
        )
    };

    let mut av_arr = eval_dual_scale_track(
        &ts,
        &k_av,
        n,
        sr_f,
        lm_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Source,
    );
    let rd_arr = eval_dual_scale_track(
        &ts,
        &k_rd,
        n,
        sr_f,
        lm_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Source,
    );
    let mut ah_arr = eval_dual_scale_track(
        &ts,
        &k_ah,
        n,
        sr_f,
        lm_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Fast,
    );
    let knot_tilt_arr = if has_tilt_db {
        Some(eval_dual_scale_track(
            &ts,
            &k_tilt_db,
            n,
            sr_f,
            lm_mask.as_deref(),
            false,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Source,
        ))
    } else {
        None
    };
    let mut w_nas_arr = if has_w_nas {
        Some(eval_dual_scale_track(
            &ts,
            &k_w_nas,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let nas_z_arr = if has_w_nas {
        Some(eval_dual_scale_track(
            &ts,
            &k_nas_z,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let mut w_lat_arr = if has_w_lat {
        Some(eval_dual_scale_track(
            &ts,
            &k_w_lat,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let v_stop_arr = eval_dual_scale_track(
        &ts,
        &k_v_stop,
        n,
        sr_f,
        lm_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Fast,
    );
    let creak_arr = if has_creak {
        Some(eval_dual_scale_track(
            &ts,
            &k_creak,
            n,
            sr_f,
            lm_mask.as_deref(),
            false,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Pitch,
        ))
    } else {
        None
    };

    let mut f1_arr = eval_dual_scale_track(
        &ts,
        &k_f1,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut f2_arr = eval_dual_scale_track(
        &ts,
        &k_f2,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut f3_arr = eval_dual_scale_track(
        &ts,
        &k_f3,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut f4_arr = eval_dual_scale_track(
        &ts,
        &k_f4,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut bw1_arr = eval_dual_scale_track(
        &ts,
        &k_bw1,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut bw2_arr = eval_dual_scale_track(
        &ts,
        &k_bw2,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut bw3_arr = eval_dual_scale_track(
        &ts,
        &k_bw3,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );
    let mut bw4_arr = eval_dual_scale_track(
        &ts,
        &k_bw4,
        n,
        sr_f,
        lm_formant_mask.as_deref(),
        principles.fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        &mut scratch_a,
        &mut scratch_b,
        &mut pchip_h,
        &mut pchip_delta,
        &mut pchip_d,
        TrajectoryMode::Formant,
    );

    let breathy_ah_arr = if has_breathy_ah {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.breathy_ah, 0.0), 0.0, 1.2))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Fast,
        ))
    } else {
        None
    };

    let nas_scale_ref = inv_vt * profile.formant_scale[0];
    let def_nas_pole_f = (if voice == VoiceGender::Male {
        255.0
    } else {
        290.0
    }) * nas_scale_ref;
    let def_nas_zero_bw = if voice == VoiceGender::Male {
        136.0
    } else {
        148.0
    };
    let nas_pole_arr = if has_w_nas && has_nas_pole {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| valid_num(k.nas_pole_hz, def_nas_pole_f))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let nas_zero_bw_arr = if has_w_nas && has_nas_zero_bw {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.nas_zero_bw, def_nas_zero_bw), 45.0, 1200.0))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let def_nas_pole2_f = (if voice == VoiceGender::Male {
        1020.0
    } else {
        1160.0
    }) * nas_scale_ref;
    let def_nas_zero2_f = (if voice == VoiceGender::Male {
        1620.0
    } else {
        1840.0
    }) * nas_scale_ref;
    let nas_pole2_arr = if has_w_nas && has_nas2 {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| valid_num(k.nas_pole2_hz, def_nas_pole2_f))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let nas_zero2_arr = if has_w_nas && has_nas2 {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| valid_num(k.nas_zero2_hz, def_nas_zero2_f))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };

    let lat_scale_ref = inv_vt * profile.formant_scale[2];
    let def_lat_pole_f = (if voice == VoiceGender::Male {
        2680.0
    } else {
        3080.0
    }) * lat_scale_ref;
    let def_lat_zero_f = (if voice == VoiceGender::Male {
        2040.0
    } else {
        2260.0
    }) * lat_scale_ref;
    let lat_zero_arr = if has_w_lat && has_lat_custom {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| valid_num(k.lat_zero_hz, def_lat_zero_f))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let lat_pole_arr = if has_w_lat && has_lat_custom {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| valid_num(k.lat_pole_hz, def_lat_pole_f))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };

    let f5_ov_arr = if has_f5_ov {
        let f5_def_tmp = (if voice == VoiceGender::Male {
            4460.0
        } else {
            5080.0
        }) * high_inv_vt;
        let vals: Vec<f64> = knots.iter().map(|k| valid_num(k.f5, f5_def_tmp)).collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };
    let bw5_ov_arr = if has_bw5_ov {
        let bw5_def_tmp = if voice == VoiceGender::Male {
            295.0
        } else {
            335.0
        };
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.bw5, bw5_def_tmp), 80.0, 1800.0))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_formant_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Formant,
        ))
    } else {
        None
    };

    let oq_ov_arr = if has_oq_ov {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.oq_override, 0.0), 0.0, 0.92))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_mask.as_deref(),
            principles.fast_landmarks,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Source,
        ))
    } else {
        None
    };
    let creak_irreg_arr = if has_creak_irreg {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.creak_irregularity, 0.0), 0.0, 1.0))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_mask.as_deref(),
            false,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Pitch,
        ))
    } else {
        None
    };
    let sub_mix_arr = if has_sub_mix {
        let vals: Vec<f64> = knots
            .iter()
            .map(|k| clamp(valid_num(k.subharmonic_mix, 0.0), 0.0, 1.0))
            .collect();
        Some(eval_dual_scale_track(
            &ts,
            &vals,
            n,
            sr_f,
            lm_mask.as_deref(),
            false,
            &mut raw_work,
            &mut fast_work,
            &mut scratch_a,
            &mut scratch_b,
            &mut pchip_h,
            &mut pchip_delta,
            &mut pchip_d,
            TrajectoryMode::Pitch,
        ))
    } else {
        None
    };

    let mut f1_tract_arr = lm_mask.unwrap_or_else(|| vec![0.0; n]);
    let mut f5_arr = lm_formant_mask.unwrap_or_else(|| vec![0.0; n]);
    let mut f6_arr = raw_work;
    let mut bw5_arr = fast_work;

    // 2b. Biomechanical Larynx-Height F0 <-> Vocal-Tract Coupling
    if larynx_coupling > 1e-5 && !plan.disable_larynx_coupling.unwrap_or(false) {
        let inv_ln2 = 1.0 / std::f64::consts::LN_2;
        for i in 0..n {
            let av_gate = clamp((av_arr[i] - 0.04) / 0.18, 0.0, 1.0);
            if av_gate > 0.0 {
                let f0_safe = clamp(f0_arr[i], 48.0, 1180.0);
                let d_oct = clamp((f0_safe / f0_ref).ln() * inv_ln2, -0.6, 0.6);
                scratch_a[i] = d_oct * av_gate;
            } else {
                scratch_a[i] = 0.0;
            }
        }
        run_biquad_into(
            &scratch_a,
            biquad_coeffs_lpf(12.0, sr_f, std::f64::consts::FRAC_1_SQRT_2),
            &mut scratch_b,
        );
        for i in 0..n {
            let d_oct = scratch_b[i];
            if d_oct.abs() > 1e-6 {
                let shift_f1 = clamp(1.2 * larynx_coupling * d_oct, -0.0215, 0.0215);
                let shift_upper = clamp(0.8 * larynx_coupling * d_oct, -0.0215, 0.0215);
                f1_arr[i] *= 1.0 + shift_f1;
                f2_arr[i] *= 1.0 + shift_upper;
                f3_arr[i] *= 1.0 + shift_upper;
                f4_arr[i] *= 1.0 + shift_upper;
            }
        }
    }

    // 2c. Live Coarticulated Upper Formants (F5, F6) & Fant (1997) Open-Glottis B1/B2 Damping
    let mut bw6_arr = vec![0.0; n];

    let f5_base = (if voice == VoiceGender::Male {
        4460.0
    } else {
        5080.0
    }) * high_inv_vt;
    let f6_base = (if voice == VoiceGender::Male {
        5620.0
    } else {
        6380.0
    }) * high_inv_vt;
    let f4_ref = (if voice == VoiceGender::Male {
        3480.0
    } else {
        3960.0
    }) * high_inv_vt;
    let bw5_base = if voice == VoiceGender::Male {
        295.0
    } else {
        335.0
    };
    let bw6_base = if voice == VoiceGender::Male {
        430.0
    } else {
        480.0
    };

    let tr_f1_floor = (if voice == VoiceGender::Male {
        435.0
    } else {
        495.0
    }) * inv_vt
        * profile.formant_scale[0];
    let boxy_f1_center = (if voice == VoiceGender::Male {
        515.0
    } else {
        560.0
    }) * inv_vt;
    let boxy_f1_inv_width = 1.0
        / ((if voice == VoiceGender::Male {
            260.0
        } else {
            265.0
        }) * inv_vt);
    let open_jaw_thr = (if voice == VoiceGender::Male {
        610.0
    } else {
        695.0
    }) * inv_vt
        * profile.formant_scale[0];
    let wall_box_damp = (if voice == VoiceGender::Male {
        112.0 * chest_mul.powf(1.8)
    } else if chest_mul > 1.06 {
        124.0
    } else {
        156.0
    }) * if is_singing { 0.38 } else { 1.0 };
    let open_rad_slope = if is_singing { 0.14 } else { 0.28 };

    let num_blocks = n.div_ceil(DSP_FASTPATH_BLOCK);
    let mut block_max_av = vec![0.0_f32; num_blocks];
    let mut block_max_ah = vec![0.0_f32; num_blocks];
    let vel_step = ((0.004 * sr_f).round() as usize).max(1);
    let bw2_base_floor = if voice == VoiceGender::Male {
        108.0
    } else {
        118.0
    };
    let bw3_base_floor = if voice == VoiceGender::Male {
        155.0
    } else {
        170.0
    };

    for i in 0..n {
        let ah = if ah_arr[i] > 0.0 { ah_arr[i] } else { 0.0 };
        ah_arr[i] = ah;
        let w_nas = w_nas_arr.as_ref().map_or(0.0, |a| clamp(a[i], 0.0, 1.0));
        let w_lat = w_lat_arr.as_ref().map_or(0.0, |a| clamp(a[i], 0.0, 1.0));
        let av = clamp(av_arr[i], 0.0, 1.2);
        av_arr[i] = av;
        if let Some(ref mut wn) = w_nas_arr {
            wn[i] = w_nas;
        }
        if let Some(ref mut wl) = w_lat_arr {
            wl[i] = w_lat;
        }

        let b_idx = i / DSP_FASTPATH_BLOCK;
        if (av as f32) > block_max_av[b_idx] {
            block_max_av[b_idx] = av as f32;
        }
        let bah_i = breathy_ah_arr.as_ref().map_or(0.0, |a| a[i].max(0.0));
        let ah_block_eff = ah.max(bah_i);
        if (ah_block_eff as f32) > block_max_ah[b_idx] {
            block_max_ah[b_idx] = ah_block_eff as f32;
        }

        let unvoiced_w = clamp(1.0 - av * 1.8, 0.0, 1.0);
        let open_pull = clamp(ah * 1.15, 0.0, 0.85) * unvoiced_w;
        let f1_target = f1_arr[i].max(tr_f1_floor);
        let f1_eff = f1_arr[i] + open_pull * (f1_target - f1_arr[i]);
        f1_tract_arr[i] = f1_eff;

        let df4 = f4_arr[i] - f4_ref;
        f5_arr[i] = if let Some(ref f5o) = f5_ov_arr {
            clamp(f5o[i], 3200.0, 0.442 * sr_f)
        } else {
            clamp(f5_base + 0.52 * df4, 3500.0, 0.442 * sr_f)
        };
        f6_arr[i] = clamp(f6_base + 0.42 * (f5_arr[i] - f5_base), 4300.0, 0.448 * sr_f);

        let boxy_dist = (f1_arr[i] - boxy_f1_center) * boxy_f1_inv_width;
        let wall_loss = (-boxy_dist * boxy_dist).exp();
        let low_f1_wall_yield = 26.0 * clamp((390.0 - f1_arr[i]) / 160.0, 0.0, 1.0);
        let open_rad_loss = (f1_arr[i] - open_jaw_thr).max(0.0) * open_rad_slope;
        let soft_effort_bw = 18.0 * clamp((0.78 - av) / 0.42, 0.0, 1.0) * clamp(av * 4.0, 0.0, 1.0);

        let delta_b1_ah = (if voice == VoiceGender::Male {
            235.0
        } else {
            265.0
        }) * clamp(ah, 0.0, 1.15);
        let delta_b2_ah = delta_b1_ah * clamp(f1_eff / (2.0 * f2_arr[i]).max(400.0), 0.12, 0.5);

        let pal_rad_loss = (if voice == VoiceGender::Male {
            0.09
        } else {
            0.27
        }) * (f2_arr[i]
            - if voice == VoiceGender::Male {
                2350.0
            } else {
                1860.0
            })
        .max(0.0);

        // Close-formant proximity damping: prevents cascade Q-stacking ("BWOING-ERRR")
        // on erhua, rhotics, palatals, and low-back vowels where adjacent formants converge.
        let gap23 = (f3_arr[i] - f2_arr[i]).abs();
        let prox23 = clamp((540.0 - gap23) / 540.0, 0.0, 1.0);
        let gap12 = (f2_arr[i] - f1_arr[i]).abs();
        let prox12 = clamp((400.0 - gap12) / 400.0, 0.0, 1.0);

        // Dynamic formant-velocity damping: eliminates Jew's-harp harmonic pinging during
        // rapid vowel glides and CV transitions while adding 0 Hz on steady vowels.
        let i_prev = i.saturating_sub(vel_step);
        let i_next = (i + vel_step).min(n - 1);
        let span_s = (((i_next - i_prev).max(1)) as f64) / sr_f;
        let v_f1 = (f1_arr[i_next] - f1_arr[i_prev]).abs() / (span_s * 1000.0); // Hz/ms
        let v_f2 = (f2_arr[i_next] - f2_arr[i_prev]).abs() / (span_s * 1000.0); // Hz/ms
        let v_f3 = (f3_arr[i_next] - f3_arr[i_prev]).abs() / (span_s * 1000.0); // Hz/ms
        let vel_damp1 = 30.0 * clamp((v_f1 - 2.5) / 14.0, 0.0, 1.0);
        let vel_damp2 = 54.0 * clamp((v_f2 - 5.5) / 26.0, 0.0, 1.0);
        let vel_damp3 = 48.0 * clamp((v_f3 - 6.0) / 30.0, 0.0, 1.0);

        // Pitch-adaptive harmonic-spacing damping for high F0 (female speech & singing vibrato)
        // so narrow F1/F2 peaks do not pop individual harmonics sequentially like a jaw harp.
        let f0_excess = (f0_arr[i] - 220.0).max(0.0);
        let hi_f0_damp1 = (0.08 * f0_excess).min(34.0);
        let hi_f0_damp2 = (0.14 * f0_excess).min(58.0);

        // Creak-phase damping: prevents isolated creak impulses from ringing like a plucked spring.
        let cr_i = creak_arr.as_ref().map_or(0.0, |c| clamp(c[i], 0.0, 1.0));
        let creak_damp1 = 38.0 * cr_i;
        let creak_damp2 = 50.0 * cr_i;

        bw1_arr[i] += wall_box_damp * wall_loss
            + low_f1_wall_yield
            + open_rad_loss
            + soft_effort_bw
            + 92.0 * w_nas
            + delta_b1_ah
            + 34.0 * prox12
            + vel_damp1
            + hi_f0_damp1
            + creak_damp1;
        bw2_arr[i] = (bw2_arr[i]
            + 15.0 * wall_loss
            + 0.65 * open_rad_loss
            + pal_rad_loss
            + 0.55 * soft_effort_bw
            + 56.0 * w_nas
            + delta_b2_ah
            + 44.0 * prox12
            + 52.0 * prox23
            + vel_damp2
            + hi_f0_damp2
            + creak_damp2)
            .max(bw2_base_floor + 0.018 * f2_arr[i]);
        bw3_arr[i] = (bw3_arr[i]
            + 0.45 * pal_rad_loss
            + 42.0 * w_nas
            + 0.46 * delta_b1_ah
            + 68.0 * prox23
            + vel_damp3)
            .max(bw3_base_floor + 0.022 * f3_arr[i]);
        bw4_arr[i] += 36.0 * w_nas + 0.58 * delta_b1_ah;
        bw5_arr[i] = bw5_ov_arr.as_ref().map_or(bw5_base, |b5| b5[i]) + 0.52 * delta_b1_ah;
        bw6_arr[i] = bw6_base + 0.62 * delta_b1_ah;
    }
    drop(f5_ov_arr);
    drop(bw5_ov_arr);

    // 3. Streaming-Block 4x Oversampled GCI-Locked Hybrid Fant LF Glottal Source
    let glot_ext = if oq_ov_arr.is_some() || creak_irreg_arr.is_some() || sub_mix_arr.is_some() {
        Some(GlottalSourceExt {
            oq_override_arr: oq_ov_arr.as_deref(),
            creak_irregularity_arr: creak_irreg_arr.as_deref(),
            subharmonic_mix_arr: sub_mix_arr.as_deref(),
        })
    } else {
        None
    };
    let GlottalSourceOutput {
        glottal: mut glottal_or_murmur,
        open_env,
        period_boundary,
        glottal_mod50,
    } = generate_glottal_source_with_ext(
        GlottalSourceParams {
            f0_arr: &f0_arr,
            av_arr: &av_arr,
            rd_arr: &rd_arr,
            creak_arr: creak_arr.as_deref(),
            f0_ref,
            sr,
            oversample,
            seed,
            voice_print: active_voice_print.as_deref(),
            is_singing,
        },
        glot_ext.as_ref(),
    );
    drop(oq_ov_arr);
    drop(creak_irreg_arr);
    drop(sub_mix_arr);

    // 4. Physical Glottal Source Shaping
    let glot_ref_rms = compute_unit_voicing_ref_rms(&glottal_or_murmur, &av_arr, 0.22);

    run_biquad_into(
        &glottal_or_murmur,
        biquad_coeffs_lpf(
            if voice == VoiceGender::Male {
                255.0
            } else {
                265.0
            },
            sr_f,
            std::f64::consts::FRAC_1_SQRT_2,
        ),
        &mut scratch_a,
    );
    let chest_weight = if voice == VoiceGender::Male {
        0.93
    } else {
        0.81
    };
    let chest_sub_gain = clamp(
        (chest_mul
            - if voice == VoiceGender::Male {
                0.98
            } else {
                0.86
            })
            * if voice == VoiceGender::Male {
                2.4
            } else {
                1.38
            },
        -0.08,
        if voice == VoiceGender::Male {
            0.55
        } else {
            0.30
        },
    );

    let z_dir = ((-TWO_PI * 255.0) / sr_f).exp();
    let dir_base = compute_lip_radiation_dir_base(voice, sr_f);

    let mut prev_glot = 0.0;
    for i in 0..n {
        let g = glottal_or_murmur[i];
        let g_dir = g - z_dir * prev_glot;
        prev_glot = g;

        let non_oral = w_nas_arr
            .as_ref()
            .map_or(0.0, |a| a[i])
            .max(w_lat_arr.as_ref().map_or(0.0, |a| 0.8 * a[i]))
            .max(v_stop_arr[i]);
        let oral_w = clamp(1.0 - 1.15 * non_oral, 0.0, 1.0);
        scratch_b[i] = g * chest_weight + chest_sub_gain * scratch_a[i] + oral_w * dir_base * g_dir;
    }

    let ug_decay = ((-TWO_PI * 113.2) / sr_f).exp();
    let mut ug_state = 0.0_f64;
    for slot in glottal_or_murmur.iter_mut() {
        let g = *slot;
        if g == 0.0 && ug_state.abs() < 1e-12 {
            ug_state = 0.0;
            *slot = 0.0;
        } else {
            ug_state = g + ug_decay * ug_state;
            *slot = ug_state;
        }
    }
    let mur_scale = clamp(profile.f0_scale, 0.8, 1.16);
    if voice == VoiceGender::Male {
        run_bandpass_in_place(
            &mut glottal_or_murmur,
            70.0 * mur_scale,
            235.0 * mur_scale,
            sr_f,
            1,
            1,
        );
    } else {
        run_bandpass_in_place(
            &mut glottal_or_murmur,
            128.0 * mur_scale,
            390.0 * mur_scale,
            sr_f,
            1,
            1,
        );
    }
    let murmur_bp = glottal_or_murmur;

    run_biquad_into(
        &av_arr,
        biquad_coeffs_lpf(
            if is_singing { 0.85 } else { 2.6 },
            sr_f,
            std::f64::consts::FRAC_1_SQRT_2,
        ),
        &mut scratch_a,
    );
    let base_tilt_db = (if voice == VoiceGender::Male {
        1.15
    } else {
        1.56
    }) - 0.85 * pres_offset_db;
    for i in 0..n {
        let av = av_arr[i];
        let (effort_brighten, low_effort_soft, rd_tilt, knot_tilt) = if is_singing {
            // Smooth C1 effort tilt + vibrato-safe decrescendo deadband + full-range Rd/knot tilt.
            let u_e = clamp((av - 0.64) / 0.41, 0.0, 1.0);
            let eb = -1.05 * u_e * u_e * (3.0 - 2.0 * u_e);
            let decresc = clamp((scratch_a[i] - av - 0.065) / 0.16, 0.0, 1.0);
            let les = 2.10 * clamp((0.66 - av) / 0.34, 0.0, 1.0) + 1.15 * decresc;
            let rt = 1.45 * clamp(rd_arr[i] - def_modal_rd, -0.55, 1.45);
            let kt = knot_tilt_arr.as_ref().map_or(0.0, |k| k[i]);
            (eb, les, rt, kt)
        } else {
            let decresc = clamp((scratch_a[i] - av - 0.01) / 0.14, 0.0, 1.0);
            let eb = if av > 0.82 {
                -1.15 * clamp((av - 0.82) / 0.15, 0.0, 1.0)
            } else {
                0.0
            };
            let les = 2.25 * clamp((0.68 - av) / 0.34, 0.0, 1.0) + 1.35 * decresc;
            let rt = 1.45 * clamp(rd_arr[i] - def_modal_rd, -0.25, 0.85);
            let kt = knot_tilt_arr.as_ref().map_or(0.0, |k| 0.40 * k[i]);
            (eb, les, rt, kt)
        };
        let creak_warmth = creak_arr.as_ref().map_or(0.0, |cr| {
            if cr[i] > 0.04 {
                1.8 * clamp((cr[i] - 0.04) / 0.50, 0.0, 1.0)
            } else {
                0.0
            }
        });
        scratch_a[i] = clamp(
            base_tilt_db + effort_brighten + low_effort_soft + rd_tilt + knot_tilt + creak_warmth,
            0.1,
            16.0,
        );
    }
    drop(knot_tilt_arr);
    drop(creak_arr);

    let mut sig = vec![0.0; n];
    run_klatt_tilt_filter(
        &scratch_b,
        ParamTrack::Slice(&scratch_a),
        sr_f,
        &mut sig,
        Some(&period_boundary),
    );

    let src_ref_rms = compute_unit_voicing_ref_rms(&sig, &av_arr, glot_ref_rms * 1.8);

    let breath_air_trim = if active_voice_print.is_some() {
        0.82
    } else {
        1.0
    };
    let open_breath_gain = (if principles.open_phase_breath {
        if voice == VoiceGender::Male {
            0.0056
        } else {
            0.0063
        }
    } else {
        0.0009
    }) * breath_air_trim;

    let br_norm: f64;
    {
        let mut br_rand = create_prng(seed ^ 0x510e_527f);
        #[allow(clippy::approx_constant)]
        let hp_c = biquad_coeffs_hpf(clamp(2300.0, 15.0, 0.445 * sr_f), sr_f, 0.7071);
        #[allow(clippy::approx_constant)]
        let lp_c = biquad_coeffs_lpf(
            clamp(7600.0_f64.min(0.465 * sr_f), 2340.0, 0.482 * sr_f),
            sr_f,
            0.7071,
        );
        let mut h1z1 = 0.0;
        let mut h1z2 = 0.0;
        let mut h2z1 = 0.0;
        let mut h2z2 = 0.0;
        let mut lpz1 = 0.0;
        let mut lpz2 = 0.0;
        let mut br_sq = 0.0;
        let mut br_cnt = 0usize;

        for b in 0..num_blocks {
            let b_start = b * DSP_FASTPATH_BLOCK;
            let b_end = (b_start + DSP_FASTPATH_BLOCK).min(n);
            let need_block = !allow_silent_fast_path
                || block_max_av[b] > 1e-3
                || (b + 1 < num_blocks && block_max_av[b + 1] > 1e-3);

            if !need_block {
                h1z1 = 0.0;
                h1z2 = 0.0;
                h2z1 = 0.0;
                h2z2 = 0.0;
                lpz1 = 0.0;
                lpz2 = 0.0;
                scratch_a[b_start..b_end].fill(0.0);
                continue;
            }

            let mut i = b_start;
            while i < b_end {
                let u1 = br_rand.next_f64().max(1e-12);
                let u2 = br_rand.next_f64();
                let mag = (-2.0 * u1.ln()).sqrt();
                let ang = TWO_PI * u2;
                let x0 = mag * ang.cos();
                let y10 = hp_c.b0 * x0 + h1z1;
                h1z1 = hp_c.b1 * x0 - hp_c.a1 * y10 + h1z2;
                h1z2 = hp_c.b2 * x0 - hp_c.a2 * y10;
                let y20 = hp_c.b0 * y10 + h2z1;
                h2z1 = hp_c.b1 * y10 - hp_c.a1 * y20 + h2z2;
                h2z2 = hp_c.b2 * y10 - hp_c.a2 * y20;
                let y30 = lp_c.b0 * y20 + lpz1;
                lpz1 = lp_c.b1 * y20 - lp_c.a1 * y30 + lpz2;
                lpz2 = lp_c.b2 * y20 - lp_c.a2 * y30;
                scratch_a[i] = y30;
                br_sq += y30 * y30;
                br_cnt += 1;

                if i + 1 < b_end {
                    let x1 = mag * ang.sin();
                    let y11 = hp_c.b0 * x1 + h1z1;
                    h1z1 = hp_c.b1 * x1 - hp_c.a1 * y11 + h1z2;
                    h1z2 = hp_c.b2 * x1 - hp_c.a2 * y11;
                    let y21 = hp_c.b0 * y11 + h2z1;
                    h2z1 = hp_c.b1 * y11 - hp_c.a1 * y21 + h2z2;
                    h2z2 = hp_c.b2 * y11 - hp_c.a2 * y21;
                    let y31 = lp_c.b0 * y21 + lpz1;
                    lpz1 = lp_c.b1 * y21 - lp_c.a1 * y31 + lpz2;
                    lpz2 = lp_c.b2 * y21 - lp_c.a2 * y31;
                    scratch_a[i + 1] = y31;
                    br_sq += y31 * y31;
                    br_cnt += 1;
                }
                i += 2;
            }
        }
        br_norm = if br_cnt > 0 && br_sq > 1e-12 {
            1.0 / (br_sq / (br_cnt as f64)).sqrt()
        } else {
            0.0
        };
    }

    let asp_norm: f64;
    {
        let mut asp_lp_source = LpNoiseSource::new(sr_f, seed ^ 0x6a09_e667);
        let asp_lpf_c = biquad_coeffs_lpf(
            7600.0_f64.min(0.46 * sr_f),
            sr_f,
            std::f64::consts::FRAC_1_SQRT_2,
        );
        let mut ax_prev = 0.0;
        let mut az1 = 0.0;
        let mut az2 = 0.0;
        let mut asp_sq = 0.0;
        let mut asp_cnt = 0usize;

        for b in 0..num_blocks {
            let b_start = b * DSP_FASTPATH_BLOCK;
            let b_end = (b_start + DSP_FASTPATH_BLOCK).min(n);
            let need_block = !allow_silent_fast_path
                || block_max_ah[b] > 1e-4
                || (b + 1 < num_blocks && block_max_ah[b + 1] > 1e-4);

            if !need_block {
                asp_lp_source.reset_state();
                ax_prev = 0.0;
                az1 = 0.0;
                az2 = 0.0;
                scratch_b[b_start..b_end].fill(0.0);
                continue;
            }

            for slot in &mut scratch_b[b_start..b_end] {
                let ax = asp_lp_source.next_sample();
                let x_diff = ax + 0.85 * dir_base * (ax - z_dir * ax_prev);
                ax_prev = ax;
                let yi = asp_lpf_c.b0 * x_diff + az1;
                az1 = asp_lpf_c.b1 * x_diff - asp_lpf_c.a1 * yi + az2;
                az2 = asp_lpf_c.b2 * x_diff - asp_lpf_c.a2 * yi;
                *slot = yi;
                asp_sq += yi * yi;
                asp_cnt += 1;
            }
        }
        asp_norm = if asp_cnt > 0 && asp_sq > 1e-12 {
            1.0 / (asp_sq / (asp_cnt as f64)).sqrt()
        } else {
            0.0
        };
    }

    let f1_ref_cascade = (if voice == VoiceGender::Male {
        480.0
    } else {
        545.0
    }) * inv_vt
        * profile.formant_scale[0];
    for b in 0..num_blocks {
        let b_start = b * DSP_FASTPATH_BLOCK;
        let b_end = (b_start + DSP_FASTPATH_BLOCK).min(n);

        if allow_silent_fast_path && block_max_av[b] <= 1e-6 && block_max_ah[b] <= 1e-6 {
            let residual = sig[b_start..b_end].iter().any(|&v| v.abs() >= 1e-11);
            if !residual {
                sig[b_start..b_end].fill(0.0);
                continue;
            }
        }

        for i in b_start..b_end {
            let av = av_arr[i];
            let ah = ah_arr[i];
            let mut excitation = sig[i];
            let bah = breathy_ah_arr.as_ref().map_or(0.0, |a| a[i].max(0.0));
            if av <= 1e-6 && ah <= 1e-6 && bah <= 1e-6 && excitation.abs() < 1e-11 {
                sig[i] = 0.0;
                continue;
            }
            let wide_open_atten = if f1_tract_arr[i] > 800.0 {
                let raw = 1.0 / (1.0 + 0.0028 * (f1_tract_arr[i] - 800.0));
                if is_singing {
                    raw.max(0.84)
                } else {
                    raw
                }
            } else {
                1.0
            };
            let f1_scale_comp = clamp(f1_ref_cascade / f1_tract_arr[i].max(210.0), 0.56, 1.85)
                .powf(0.08)
                * wide_open_atten;
            excitation *= f1_scale_comp;

            if av > 1e-3 && open_env[i] > 0.0 {
                let o_pulse = open_env[i].powf(1.38);
                let rd_scale = 1.0 + 0.14 * clamp(rd_arr[i] - 1.06, 0.0, 0.6);
                excitation += o_pulse
                    * av
                    * open_breath_gain
                    * src_ref_rms
                    * rd_scale
                    * f1_scale_comp
                    * scratch_a[i]
                    * br_norm;
            }

            if ah > 1e-4 {
                let adduct_frac = clamp((av - 0.24) / 0.38, 0.0, 1.0);
                // Preserve modal vowel HNR for rd <= 1.25; relax gate smoothly only in breathy/slack regime.
                let rd_abduct = if rd_arr[i] > 1.25 {
                    clamp((rd_arr[i] - 1.25) / 0.85, 0.0, 0.58)
                } else {
                    0.0
                };
                let adduct_gate = 1.0 - (0.985 - rd_abduct) * adduct_frac;
                let ah_scale =
                    ah * 0.42 * src_ref_rms * adduct_gate * f1_scale_comp * glottal_mod50[i];
                excitation += ah_scale * scratch_b[i] * asp_norm;
            }

            if bah > 1e-4 {
                // Explicit breathy/murmur aspiration track bypasses modal adduct_gate and rides open-glottis phase.
                let breath_mod = 0.55 + 0.45 * open_env[i];
                let bah_scale = bah * 0.54 * src_ref_rms * f1_scale_comp * breath_mod;
                excitation += bah_scale * scratch_b[i] * asp_norm;
            }

            sig[i] = excitation;
        }
    }
    drop(rd_arr);
    drop(ah_arr);
    drop(breathy_ah_arr);

    // 5. State-Continuous Pitch-Synchronous Cascade Vocal Tract (in-place on `sig`)
    if let (Some(ref wn), Some(ref nz)) = (&w_nas_arr, &nas_z_arr) {
        let nas_scale = inv_vt * profile.formant_scale[0];
        let nas_anchor_f = (if voice == VoiceGender::Male {
            460.0
        } else {
            500.0
        }) * nas_scale;
        let nas_anchor_bw = if voice == VoiceGender::Male {
            122.0
        } else {
            132.0
        };
        let nas_pole_f = (if voice == VoiceGender::Male {
            255.0
        } else {
            280.0
        }) * nas_scale;
        // Warm natural FNP bandwidth (94-104 Hz) with zero-sweep fixed-frequency pole-zero cascade:
        // keeps ~265 Hz nasal murmur rich and resonant without booming or springy pole-sweeping.
        let nas_pole_bw = if has_nas_direct {
            if voice == VoiceGender::Male {
                94.0
            } else {
                104.0
            }
        } else if voice == VoiceGender::Male {
            114.0
        } else {
            124.0
        };
        let nas_zero_bw = if has_nas_direct {
            if voice == VoiceGender::Male {
                138.0
            } else {
                150.0
            }
        } else if voice == VoiceGender::Male {
            136.0
        } else {
            148.0
        };
        if has_nas_direct {
            let p_track = match nas_pole_arr.as_deref() {
                Some(s) => ParamTrack::Slice(s),
                None => ParamTrack::Const(nas_pole_f),
            };
            let zb_track = match nas_zero_bw_arr.as_deref() {
                Some(s) => ParamTrack::Slice(s),
                None => ParamTrack::Const(nas_zero_bw),
            };
            run_weighted_direct_pole_zero_in_place(
                &mut sig,
                wn,
                p_track,
                ParamTrack::Const(nas_pole_bw),
                ParamTrack::Slice(nz),
                zb_track,
                0.18,
                sr_f,
                Some(&period_boundary),
            );
            if let (Some(ref p2), Some(ref z2)) = (&nas_pole2_arr, &nas_zero2_arr) {
                run_weighted_direct_pole_zero_in_place(
                    &mut sig,
                    wn,
                    ParamTrack::Slice(p2),
                    ParamTrack::Const(if voice == VoiceGender::Male {
                        185.0
                    } else {
                        210.0
                    }),
                    ParamTrack::Slice(z2),
                    ParamTrack::Const(if voice == VoiceGender::Male {
                        215.0
                    } else {
                        240.0
                    }),
                    0.06,
                    sr_f,
                    Some(&period_boundary),
                );
            }
        } else {
            run_weighted_pole_zero_in_place(
                &mut sig,
                wn,
                nas_anchor_f,
                nas_anchor_bw,
                nas_pole_f,
                nas_pole_bw,
                ParamTrack::Slice(nz),
                nas_zero_bw,
                0.18,
                sr_f,
                Some(&period_boundary),
            );
        }
    }
    drop(nas_z_arr);
    drop(nas_pole_arr);
    drop(nas_zero_bw_arr);
    drop(nas_pole2_arr);
    drop(nas_zero2_arr);

    if let Some(ref wl) = w_lat_arr {
        let lat_scale = inv_vt * profile.formant_scale[2];
        let lat_anchor_f = (if voice == VoiceGender::Male {
            2350.0
        } else {
            2680.0
        }) * lat_scale;
        let lat_anchor_bw = if voice == VoiceGender::Male {
            150.0
        } else {
            170.0
        };
        let lat_pole_f = (if voice == VoiceGender::Male {
            2680.0
        } else {
            3080.0
        }) * lat_scale;
        let lat_pole_bw = if voice == VoiceGender::Male {
            124.0
        } else {
            140.0
        };
        let lat_zero_f = (if voice == VoiceGender::Male {
            2040.0
        } else {
            2260.0
        }) * lat_scale;
        let lat_zero_bw = if voice == VoiceGender::Male {
            126.0
        } else {
            142.0
        };
        if has_lat_custom {
            let lp_track = match lat_pole_arr.as_deref() {
                Some(s) => ParamTrack::Slice(s),
                None => ParamTrack::Const(lat_pole_f),
            };
            let lz_track = match lat_zero_arr.as_deref() {
                Some(s) => ParamTrack::Slice(s),
                None => ParamTrack::Const(lat_zero_f),
            };
            run_weighted_direct_pole_zero_in_place(
                &mut sig,
                wl,
                lp_track,
                ParamTrack::Const(lat_pole_bw),
                lz_track,
                ParamTrack::Const(lat_zero_bw),
                0.14,
                sr_f,
                Some(&period_boundary),
            );
        } else {
            run_weighted_pole_zero_in_place(
                &mut sig,
                wl,
                lat_anchor_f,
                lat_anchor_bw,
                lat_pole_f,
                lat_pole_bw,
                ParamTrack::Const(lat_zero_f),
                lat_zero_bw,
                0.14,
                sr_f,
                Some(&period_boundary),
            );
        }
    }
    drop(lat_zero_arr);
    drop(lat_pole_arr);

    // Gently damp upper oral formants (F2/F3) during consonantal nasal occlusion (w_nas > 0.48)
    // WITHOUT widening B1 so the low ~265 Hz nasal murmur resonates full and sonorant.
    if let Some(ref wn) = w_nas_arr {
        for i in 0..n {
            let w = wn[i];
            if w > 0.48 {
                let nas_cons = clamp((w - 0.48) / 0.34, 0.0, 1.0);
                bw2_arr[i] += 185.0 * nas_cons;
                bw3_arr[i] += 250.0 * nas_cons;
            }
        }
    }

    let delta_bw1 = if principles.open_phase_breath {
        48.0
    } else {
        0.0
    };
    let delta_bw2 = if principles.open_phase_breath {
        34.0
    } else {
        0.0
    };
    let delta_bw3 = if principles.open_phase_breath {
        16.0
    } else {
        0.0
    };

    run_normal_form_resonator_in_place(
        &mut sig,
        ParamTrack::Slice(&f1_tract_arr),
        ParamTrack::Slice(&bw1_arr),
        sr_f,
        Some(&open_env),
        Some(&av_arr),
        delta_bw1,
        Some(&period_boundary),
    );
    drop(f1_tract_arr);
    drop(bw1_arr);

    run_normal_form_resonator_in_place(
        &mut sig,
        ParamTrack::Slice(&f2_arr),
        ParamTrack::Slice(&bw2_arr),
        sr_f,
        Some(&open_env),
        Some(&av_arr),
        delta_bw2,
        Some(&period_boundary),
    );
    run_normal_form_resonator_in_place(
        &mut sig,
        ParamTrack::Slice(&f3_arr),
        ParamTrack::Slice(&bw3_arr),
        sr_f,
        Some(&open_env),
        Some(&av_arr),
        delta_bw3,
        Some(&period_boundary),
    );
    run_normal_form_resonator_in_place(
        &mut sig,
        ParamTrack::Slice(&f4_arr),
        ParamTrack::Slice(&bw4_arr),
        sr_f,
        None,
        None,
        0.0,
        Some(&period_boundary),
    );

    if f5_base < 0.435 * sr_f {
        run_normal_form_resonator_in_place(
            &mut sig,
            ParamTrack::Slice(&f5_arr),
            ParamTrack::Slice(&bw5_arr),
            sr_f,
            None,
            None,
            0.0,
            Some(&period_boundary),
        );
    }

    if f6_base < 0.442 * sr_f {
        run_normal_form_resonator_in_place(
            &mut sig,
            ParamTrack::Slice(&f6_arr),
            ParamTrack::Slice(&bw6_arr),
            sr_f,
            None,
            None,
            0.0,
            Some(&period_boundary),
        );
    }

    if principles.piriform_notch {
        let pir_zero_f = (if voice == VoiceGender::Male {
            4360.0
        } else {
            4860.0
        }) * high_inv_vt;
        if pir_zero_f < 0.425 * sr_f {
            let pir_pole_f = pir_zero_f * 0.90;
            run_pole_zero_branch_in_place(
                &mut sig,
                ParamTrack::Const(pir_pole_f),
                ParamTrack::Const(if voice == VoiceGender::Male {
                    340.0
                } else {
                    380.0
                }),
                ParamTrack::Const(pir_zero_f),
                ParamTrack::Const(if voice == VoiceGender::Male {
                    390.0
                } else {
                    430.0
                }),
                sr_f,
                None,
                Some(&period_boundary),
            );
        }
    }

    // 6. Transglottal Neck-Wall Murmur & Smooth dB-Domain Oral Stop-Closure Attenuation (-48 dB)
    let mut tract_sq = 0.0;
    let mut mur_sq = 0.0;
    for i in 0..n {
        tract_sq += sig[i] * sig[i];
        mur_sq += murmur_bp[i] * murmur_bp[i];
    }
    let murmur_scale = if mur_sq > 1e-12 && tract_sq > 1e-12 {
        ((tract_sq / (n as f64)).sqrt() / (mur_sq / (n as f64)).sqrt()) * 0.031 * chest_mul.sqrt()
    } else {
        0.0
    };

    let raw_closure_mask = build_closure_mask(&plan.stop_closures, n, sr);
    let raw_closure_atten_db = build_closure_atten_db(&plan.stop_closures, n, sr);

    // Optional implosive larynx-lowering crescendo murmur envelope during pre-release closure
    let has_implosive = plan.consonants.iter().any(|c| {
        c.transient_mode.as_deref() == Some("implosive")
            && c.implosive_crescendo_db.unwrap_or(0.0) > 0.1
    });
    let implosive_cresc_mul = if has_implosive {
        let mut mul = vec![1.0_f64; n];
        for c in &plan.consonants {
            if c.transient_mode.as_deref() != Some("implosive") {
                continue;
            }
            let cresc_db = clamp(c.implosive_crescendo_db.unwrap_or(11.0), 0.0, 18.0);
            if cresc_db <= 0.1 {
                continue;
            }
            // Find matching closure ending near c.start (or default 72ms pre-release window)
            let (win_s, win_e) = plan
                .stop_closures
                .iter()
                .find(|cl| (cl.end - c.start).abs() <= 0.014)
                .map(|cl| (cl.start, cl.end))
                .unwrap_or(((c.start - 0.072).max(0.0), c.start));
            let i0 = ((win_s * sr_f).floor().max(0.0) as usize).min(n);
            let i1 = ((win_e * sr_f).ceil().max(0.0) as usize).min(n);
            let span = i1.saturating_sub(i0).max(1) as f64;
            for i in i0..i1 {
                let u = ((i - i0) as f64) / span;
                // Strong larynx-lowering crescendo: builds from -4 dB to +cresc_db right before release
                let db = -3.0 + (u.powf(0.85)) * (cresc_db + 3.0);
                let g = 10.0_f64.powf(db / 20.0);
                if g > mul[i] {
                    mul[i] = g;
                }
            }
        }
        Some(mul)
    } else {
        None
    };

    for i in 0..n {
        let atten_db = raw_closure_atten_db[i];
        let vs = v_stop_arr[i];
        let w_nas = w_nas_arr.as_ref().map_or(0.0, |a| a[i]);
        let w_lat = w_lat_arr.as_ref().map_or(0.0, |a| a[i]);
        let oral_closure_gain = if atten_db < -1e-6 {
            10.0_f64.powf(atten_db / 20.0)
        } else {
            1.0
        };
        // Gentle (-1.3 dB) nasal cascade balance instead of -9 dB kill: preserves rich, loud
        // ~265 Hz nasal sonorant hum while upper-formant damping + FNZ carve place cues.
        let nas_cons = if w_nas > 0.48 {
            clamp((w_nas - 0.48) / 0.34, 0.0, 1.0)
        } else {
            0.0
        };
        let nas_oral_atten = 1.0 - 0.14 * nas_cons;
        let cresc_g = implosive_cresc_mul.as_ref().map_or(1.0, |m| m[i]);
        let vs_mul = if cresc_g > 1.05 { 5.2 } else { 3.6 };
        let occ_boost = (3.8 + 1.2 * nas_cons) * w_nas + 1.95 * w_lat + vs_mul * vs * cresc_g;
        sig[i] = sig[i] * oral_closure_gain * nas_oral_atten
            + if occ_boost > 1e-3 {
                murmur_bp[i] * murmur_scale * occ_boost
            } else {
                0.0
            };
    }
    drop(murmur_bp);
    drop(w_nas_arr);
    drop(w_lat_arr);

    // 7. Zero-Latency 64-Tap Causal Cavity FIR, Klatt Output Reconstruction & Utterance RMS Normalization
    {
        let tract_tracks = ParallelTractTracks {
            f2_arr: &f2_arr,
            f3_arr: &f3_arr,
            f4_arr: &f4_arr,
            f5_arr: &f5_arr,
            f6_arr: &f6_arr,
            bw2_arr: &bw2_arr,
            bw3_arr: &bw3_arr,
            bw4_arr: &bw4_arr,
            bw5_arr: &bw5_arr,
            bw6_arr: &bw6_arr,
            period_boundary: &period_boundary,
            glottal_mod50: &glottal_mod50,
            av_arr: &av_arr,
        };
        run_mastering_chain(
            MasteringChainParams {
                voiced_body: &mut sig,
                closure_mask: &raw_closure_mask,
                av_arr: &av_arr,
                v_stop_arr: &v_stop_arr,
                open_env: &open_env,
                scratch_a: &mut scratch_a,
                scratch_b: &mut scratch_b,
                voice,
                sr,
                seed,
                noise_floor_db: plan.noise_floor_db,
                stop_closures: &plan.stop_closures,
                consonants: &plan.consonants,
                principles,
                tract_tracks: Some(&tract_tracks),
                voice_print: active_voice_print.as_deref(),
                is_singing,
            },
            Some(profile),
        );
    }

    let mut pcm = vec![0.0_f32; n];
    for i in 0..n {
        let v = sig[i];
        pcm[i] = if v.is_finite() { v as f32 } else { 0.0 };
    }

    let step_sec = 0.005;
    let num_pts = ((duration / step_sec).floor() as usize + 1).max(2);
    let mut times = Vec::with_capacity(num_pts);
    let mut f0_curve = Vec::with_capacity(num_pts);
    let mut f1_curve = Vec::with_capacity(num_pts);
    let mut f2_curve = Vec::with_capacity(num_pts);
    let mut f3_curve = Vec::with_capacity(num_pts);

    for k in 0..num_pts {
        let t = duration.min((k as f64) * step_sec);
        let idx = ((t * sr_f).round() as usize).min(n - 1);
        times.push((t * 10000.0).round() / 10000.0);
        f0_curve.push(if av_arr[idx] > 0.08 {
            (f0_arr[idx] * 100.0).round() / 100.0
        } else {
            0.0
        });
        f1_curve.push((f1_arr[idx] * 10.0).round() / 10.0);
        f2_curve.push((f2_arr[idx] * 10.0).round() / 10.0);
        f3_curve.push((f3_arr[idx] * 10.0).round() / 10.0);
    }

    SynthesisOutput {
        pcm,
        sample_rate: sr,
        duration: (n as f64) / sr_f,
        curves: SynthesisCurves {
            times,
            f0: f0_curve,
            f1: f1_curve,
            f2: f2_curve,
            f3: f3_curve,
        },
    }
}

#[inline]
fn compute_lip_radiation_dir_base(voice: VoiceGender, sr_f: f64) -> f64 {
    let base = if voice == VoiceGender::Male {
        3.25
    } else {
        2.72
    };
    let sr_scale = if sr_f.is_finite() && sr_f > 0.0 {
        clamp(sr_f / 24000.0, 0.25, 8.0)
    } else {
        1.0
    };
    base * sr_scale
}

const REF_RMS_AV_FLOOR: f64 = 1e-3;
const REF_RMS_PRIOR_WEIGHT: f64 = 1e-3;

/// Computes a voicing-normalized unit-voicing (`av = 1.0`) RMS reference over all active
/// samples (`av > 1e-3`) using squared-voicing weighting (`sum(sig^2) / sum(av^2)`),
/// smoothly blending toward `fallback` only as total voicing weight approaches zero.
#[inline]
fn compute_unit_voicing_ref_rms(signal: &[f64], av_arr: &[f64], fallback: f64) -> f64 {
    let fb = if fallback.is_finite() && fallback >= 0.0 {
        fallback
    } else {
        0.0
    };
    let n = signal.len().min(av_arr.len());
    let mut sig_sq = 0.0_f64;
    let mut av_sq = 0.0_f64;
    for i in 0..n {
        let av = av_arr[i];
        if av.is_finite() && av > REF_RMS_AV_FLOOR {
            let s = signal[i];
            if s.is_finite() {
                sig_sq += s * s;
                av_sq += av * av;
            }
        }
    }
    if av_sq <= 0.0 || !sig_sq.is_finite() || !av_sq.is_finite() {
        return fb;
    }
    let ms = (sig_sq + REF_RMS_PRIOR_WEIGHT * fb * fb) / (av_sq + REF_RMS_PRIOR_WEIGHT);
    if ms.is_finite() && ms >= 0.0 {
        ms.sqrt()
    } else {
        fb
    }
}

#[cfg(test)]
mod differentiator_tests {
    use super::*;

    #[test]
    fn test_lip_radiation_dir_base_24khz_calibration_and_clamping() {
        // Exact 24 kHz voiced radiation calibration must be preserved.
        assert_eq!(
            compute_lip_radiation_dir_base(VoiceGender::Male, 24000.0),
            3.25
        );
        assert_eq!(
            compute_lip_radiation_dir_base(VoiceGender::Female, 24000.0),
            2.72
        );

        // Linear scaling across 16 kHz..96 kHz.
        for &(sr, ratio) in &[(16000.0, 16.0 / 24.0), (48000.0, 2.0), (96000.0, 4.0)] {
            assert!(
                (compute_lip_radiation_dir_base(VoiceGender::Male, sr) - 3.25 * ratio).abs()
                    < 1e-12
            );
            assert!(
                (compute_lip_radiation_dir_base(VoiceGender::Female, sr) - 2.72 * ratio).abs()
                    < 1e-12
            );
        }

        // Safe clamping on low, extreme, and invalid sample rates.
        for &edge_sr in &[0.0, -24000.0, 50.0, 1000.0, f64::NAN, f64::INFINITY, 1e9] {
            let m = compute_lip_radiation_dir_base(VoiceGender::Male, edge_sr);
            let f = compute_lip_radiation_dir_base(VoiceGender::Female, edge_sr);
            assert!(m.is_finite() && m > 0.0 && m <= 3.25 * 8.0 + 1e-12);
            assert!(f.is_finite() && f > 0.0 && f <= 2.72 * 8.0 + 1e-12);
        }
    }

    #[test]
    fn test_lip_radiation_and_aspiration_differentiator_cross_rate_invariance() {
        let srs = [16000.0_f64, 24000.0, 48000.0, 96000.0];

        // 1. Pure leaky lip-radiation differentiator magnitude |dir_base * (1 - z_dir e^{-jw})|
        //    at 1000 Hz across 16, 24, 48, 96 kHz (was 2.33 dB drift with powf(0.85)).
        for voice in [VoiceGender::Male, VoiceGender::Female] {
            let mut gain_dbs = Vec::with_capacity(srs.len());
            for &sr_f in &srs {
                let z_dir = ((-TWO_PI * 255.0) / sr_f).exp();
                let dir_base = compute_lip_radiation_dir_base(voice, sr_f);
                let w = (TWO_PI * 1000.0) / sr_f;
                let re = dir_base * (1.0 - z_dir * w.cos());
                let im = dir_base * (z_dir * w.sin());
                gain_dbs.push(20.0 * re.hypot(im).log10());
            }
            let drift = gain_dbs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - gain_dbs.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                drift < 0.5,
                "pure lip-radiation {voice:?} cross-rate gain drift exceeded 0.5 dB: {drift:.3} dB (gains={gain_dbs:?})"
            );
        }

        // 2. Voiced lip-radiation transfer function H_rad(f) = chest_weight + dir_base * (1 - z_dir e^{-jw})
        //    evaluated at low (200 Hz) vs mid-high (1500 Hz) across 16, 24, 48, 96 kHz.
        for (voice, chest_weight) in [(VoiceGender::Male, 0.93_f64), (VoiceGender::Female, 0.81)] {
            let mut tilt_dbs = Vec::with_capacity(srs.len());
            for &sr_f in &srs {
                let z_dir = ((-TWO_PI * 255.0) / sr_f).exp();
                let dir_base = compute_lip_radiation_dir_base(voice, sr_f);
                let eval_mag_db = |f_hz: f64| -> f64 {
                    let w = (TWO_PI * f_hz) / sr_f;
                    let re = chest_weight + dir_base * (1.0 - z_dir * w.cos());
                    let im = dir_base * (z_dir * w.sin());
                    20.0 * re.hypot(im).log10()
                };
                tilt_dbs.push(eval_mag_db(1500.0) - eval_mag_db(200.0));
            }
            let drift = tilt_dbs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - tilt_dbs.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                drift < 0.5,
                "lip-radiation {voice:?} cross-rate tilt drift exceeded 0.5 dB: {drift:.3} dB (tilts={tilt_dbs:?})"
            );
        }

        // 3. Aspiration noise pre-emphasis H_asp(f) = 1 + 0.85 * dir_base * (1 - z_dir e^{-jw})
        //    across 16, 24, 48, 96 kHz.
        for voice in [VoiceGender::Male, VoiceGender::Female] {
            let mut asp_tilts = Vec::with_capacity(srs.len());
            for &sr_f in &srs {
                let z_dir = ((-TWO_PI * 255.0) / sr_f).exp();
                let dir_base = compute_lip_radiation_dir_base(voice, sr_f);
                let eval_asp_db = |f_hz: f64| -> f64 {
                    let w = (TWO_PI * f_hz) / sr_f;
                    let re = 1.0 + 0.85 * dir_base * (1.0 - z_dir * w.cos());
                    let im = 0.85 * dir_base * (z_dir * w.sin());
                    20.0 * re.hypot(im).log10()
                };
                asp_tilts.push(eval_asp_db(1200.0) - eval_asp_db(200.0));
            }
            let drift = asp_tilts.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - asp_tilts.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                drift < 0.5,
                "aspiration {voice:?} cross-rate tilt drift exceeded 0.5 dB: {drift:.3} dB (tilts={asp_tilts:?})"
            );
        }
    }
}

#[cfg(test)]
mod ref_rms_tests {
    use super::*;
    use klatt_types::{PhoneticsPrinciplesPatch, PhoneticsVoice, SynthesisKnot};

    fn make_steady_vowel_plan(
        voice: PhoneticsVoice,
        av: f64,
        ah: f64,
        breathy_ah: Option<f64>,
    ) -> SynthesisPlan {
        let f0 = if voice == PhoneticsVoice::Male {
            130.0
        } else {
            220.0
        };
        let mk_knot = |t: f64, av_v: f64| SynthesisKnot {
            t,
            f0: Some(f0),
            av: Some(av_v),
            ah: Some(ah),
            breathy_ah,
            rd: Some(1.0),
            f1: Some(720.0),
            f2: Some(1220.0),
            f3: Some(2620.0),
            f4: Some(3650.0),
            ..Default::default()
        };
        SynthesisPlan {
            duration: 0.45,
            voice,
            f0_ref: f0,
            vt_scale: 1.0,
            seed: 20261220,
            noise_floor_db: Some(-120.0),
            knots: vec![
                mk_knot(0.0, 0.0),
                mk_knot(0.04, av),
                mk_knot(0.41, av),
                mk_knot(0.45, 0.0),
            ],
            ..Default::default()
        }
    }

    /// Computes orthogonal residual RMS relative to `base` in `[t0, t1]` so static
    /// utterance-wide RMS leveling cancels out cleanly.
    fn relative_residual_rms(test_pcm: &[f32], base_pcm: &[f32], sr: u32, t0: f64, t1: f64) -> f64 {
        let i0 = ((t0 * sr as f64).round() as usize).min(test_pcm.len());
        let i1 = ((t1 * sr as f64).round() as usize)
            .min(test_pcm.len())
            .min(base_pcm.len());
        let mut dot = 0.0_f64;
        let mut base_sq = 0.0_f64;
        for i in i0..i1 {
            let b = base_pcm[i] as f64;
            let x = test_pcm[i] as f64;
            dot += x * b;
            base_sq += b * b;
        }
        assert!(
            base_sq > 1e-18,
            "base signal is silent in measurement window"
        );
        let alpha = dot / base_sq;
        let mut res_sq = 0.0_f64;
        for i in i0..i1 {
            let r = (test_pcm[i] as f64) - alpha * (base_pcm[i] as f64);
            res_sq += r * r;
        }
        (res_sq / base_sq).sqrt()
    }

    #[test]
    fn test_compute_unit_voicing_ref_rms_invariance_and_smooth_fallback() {
        let n = 4800usize;
        let unit_sig: Vec<f64> = (0..n)
            .map(|i| 0.35 * (TWO_PI * 140.0 * (i as f64) / 24000.0).sin())
            .collect();
        let fallback = 0.396;
        let expected_unit_rms = (unit_sig.iter().map(|s| s * s).sum::<f64>() / (n as f64)).sqrt();

        // 1. Invariance across av = 0.05, 0.24, 0.26, 0.30, 1.00 and exact match at av = 1.00.
        let mut rms_vals = Vec::new();
        for &av in &[0.05, 0.24, 0.26, 0.30, 1.00] {
            let sig: Vec<f64> = unit_sig.iter().map(|&s| s * av).collect();
            let av_arr = vec![av; n];
            let est = compute_unit_voicing_ref_rms(&sig, &av_arr, fallback);
            assert!(est.is_finite() && est > 0.0);
            let err_db = 20.0 * (est / expected_unit_rms).log10().abs();
            assert!(
                err_db < 0.01,
                "unit-voicing RMS at av={av} deviated by {err_db:.4} dB (est={est}, expected={expected_unit_rms})"
            );
            rms_vals.push(est);
        }
        let step_024_026_db = 20.0 * (rms_vals[2] / rms_vals[1]).log10().abs();
        assert!(
            step_024_026_db < 0.01,
            "step across av=0.24..0.26 was {step_024_026_db:.4} dB"
        );

        // 2. Unvoiced av = 0.0 returns exact calibrated fallback.
        let zero_sig = vec![0.0; n];
        let zero_av = vec![0.0; n];
        assert_eq!(
            compute_unit_voicing_ref_rms(&zero_sig, &zero_av, fallback),
            fallback
        );

        // 3. Smooth monotonic blend to fallback as total voicing weight approaches zero.
        let short_n = 200usize;
        let short_unit = &unit_sig[..short_n];
        let short_expected_rms =
            (short_unit.iter().map(|s| s * s).sum::<f64>() / (short_n as f64)).sqrt();
        let mut prev = fallback;
        for &av in &[0.0, 1e-4, 1.2e-3, 2e-3, 5e-3, 0.05] {
            let sig: Vec<f64> = short_unit.iter().map(|&s| s * av).collect();
            let av_arr = vec![av; short_n];
            let est = compute_unit_voicing_ref_rms(&sig, &av_arr, fallback);
            assert!(est.is_finite());
            // short_expected_rms (~0.240) < fallback (0.396), so est decreases monotonically.
            assert!(
                est <= prev + 1e-12 && est >= short_expected_rms - 1e-6,
                "non-monotonic blend at av={av}: est={est}, prev={prev}, target={short_expected_rms}"
            );
            prev = est;
        }

        // 4. Non-finite and negative inputs are safely ignored.
        let mut dirty_sig = unit_sig.clone();
        let mut dirty_av = vec![0.5; n];
        dirty_sig[10] = f64::NAN;
        dirty_sig[20] = f64::INFINITY;
        dirty_av[30] = f64::NAN;
        dirty_av[40] = -0.5;
        dirty_av[50] = f64::INFINITY;
        let dirty_est = compute_unit_voicing_ref_rms(&dirty_sig, &dirty_av, fallback);
        assert!(dirty_est.is_finite() && dirty_est > 0.0);
    }

    #[test]
    fn test_excitation_domain_src_ref_rms_continuity_hnr_and_modal_calibration() {
        let sr = 24000u32;
        let sr_f = sr as f64;
        let n = (0.40 * sr_f) as usize;
        let av_sweep = [0.05_f64, 0.15, 0.24, 0.26, 0.30, 1.00];

        for (voice, f0, open_breath_gain) in [
            (VoiceGender::Male, 130.0_f64, 0.0056_f64),
            (VoiceGender::Female, 220.0_f64, 0.0063_f64),
        ] {
            let f0_arr = vec![f0; n];
            let rd_arr = vec![1.0_f64; n];
            let z_dir = ((-TWO_PI * 255.0) / sr_f).exp();
            let dir_base = compute_lip_radiation_dir_base(voice, sr_f);
            let chest_weight = if voice == VoiceGender::Male {
                0.93
            } else {
                0.81
            };

            let mut src_refs = Vec::new();
            let mut exc_hnr_dbs = Vec::new();

            for &av in &av_sweep {
                let av_arr = vec![av; n];
                let GlottalSourceOutput {
                    glottal,
                    open_env,
                    period_boundary,
                    ..
                } = generate_glottal_source(GlottalSourceParams {
                    f0_arr: &f0_arr,
                    av_arr: &av_arr,
                    rd_arr: &rd_arr,
                    creak_arr: None,
                    f0_ref: f0,
                    sr,
                    oversample: 4,
                    seed: 20261220,
                    voice_print: None,
                    is_singing: false,
                });

                let glot_ref_rms = compute_unit_voicing_ref_rms(&glottal, &av_arr, 0.22);

                let mut shaped = vec![0.0_f64; n];
                let mut prev_g = 0.0_f64;
                for i in 0..n {
                    let g = glottal[i];
                    shaped[i] = g * chest_weight + dir_base * (g - z_dir * prev_g);
                    prev_g = g;
                }
                let tilt_arr = vec![
                    if voice == VoiceGender::Male {
                        1.15
                    } else {
                        1.56
                    };
                    n
                ];
                let mut sig = vec![0.0_f64; n];
                run_klatt_tilt_filter(
                    &shaped,
                    ParamTrack::Slice(&tilt_arr),
                    sr_f,
                    &mut sig,
                    Some(&period_boundary),
                );

                let src_ref_rms = compute_unit_voicing_ref_rms(&sig, &av_arr, glot_ref_rms * 1.8);
                src_refs.push(src_ref_rms);

                // Verify av = 1.00 matches legacy av > 0.25 calibration within < 0.5 dB (in fact < 0.01 dB).
                if (av - 1.0).abs() < 1e-9 {
                    let legacy_glot =
                        (glottal.iter().map(|g| g * g).sum::<f64>() / n as f64).sqrt();
                    let legacy_src = (sig.iter().map(|s| s * s).sum::<f64>() / n as f64).sqrt();
                    assert!(
                        20.0 * (glot_ref_rms / legacy_glot).log10().abs() < 0.01,
                        "{voice:?}: av=1.0 glot_ref_rms drifted from legacy calibration"
                    );
                    assert!(
                        20.0 * (src_ref_rms / legacy_src).log10().abs() < 0.01,
                        "{voice:?}: av=1.0 src_ref_rms drifted from legacy calibration"
                    );
                }

                // Excitation-domain open-phase breath HNR using unit-RMS breath noise envelope.
                let mut sig_sq = 0.0_f64;
                let mut br_sq = 0.0_f64;
                let core_start = n / 5;
                let core_end = (4 * n) / 5;
                for i in core_start..core_end {
                    sig_sq += sig[i] * sig[i];
                    if open_env[i] > 0.0 {
                        let o_pulse = open_env[i].powf(1.38);
                        let br_env = o_pulse * av * open_breath_gain * src_ref_rms;
                        br_sq += br_env * br_env;
                    }
                }
                exc_hnr_dbs.push(10.0 * (sig_sq / br_sq).log10());
            }

            // Continuous src_ref_rms across av = 0.24 (idx 2) to av = 0.26 (idx 3).
            let src_step_db = 20.0 * (src_refs[3] / src_refs[2]).log10().abs();
            assert!(
                src_step_db < 1.0,
                "{voice:?}: src_ref_rms step across av=0.24..0.26 was {src_step_db:.3} dB (refs={src_refs:?})"
            );

            // Constant excitation-domain open-phase breath HNR within 1.0 dB across av = 0.15..=1.00.
            let hnr_slice = &exc_hnr_dbs[1..];
            let hnr_span = hnr_slice.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - hnr_slice.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                hnr_span < 1.0,
                "{voice:?}: excitation open-phase breath HNR drift across av=0.15..1.00 exceeded 1.0 dB: {hnr_span:.3} dB (hnrs={hnr_slice:?})"
            );
        }
    }

    #[test]
    fn test_voicing_sweep_continuity_across_0_25_end_to_end() {
        let sr = 24000u32;
        let av_sweep = [0.05_f64, 0.15, 0.24, 0.26, 0.30, 1.00];

        for voice in [PhoneticsVoice::Male, PhoneticsVoice::Female] {
            let mut open_breath_hnr_db = Vec::new();
            let mut ah_unit_rel_db = Vec::new();
            let mut bah_unit_rel_db = Vec::new();

            for &av in &av_sweep {
                let base_plan = make_steady_vowel_plan(voice, av, 0.0, None);
                let base_out = synthesize_from_plan(
                    &base_plan,
                    Some(&SynthesizePlanOptions {
                        sample_rate: Some(sr),
                        oversample: Some(4),
                        principles: Some(PhoneticsPrinciplesPatch {
                            open_phase_breath: Some(false),
                            studio_voice_print: Some(false),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                );

                // A. Open-phase breath HNR (ratio of voiced harmonic core to open-phase breath)
                let breath_out = synthesize_from_plan(
                    &base_plan,
                    Some(&SynthesizePlanOptions {
                        sample_rate: Some(sr),
                        oversample: Some(4),
                        principles: Some(PhoneticsPrinciplesPatch {
                            open_phase_breath: Some(true),
                            studio_voice_print: Some(false),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                );
                let breath_ratio =
                    relative_residual_rms(&breath_out.pcm, &base_out.pcm, sr, 0.10, 0.36);
                assert!(breath_ratio.is_finite() && breath_ratio > 0.0);
                open_breath_hnr_db.push(-20.0 * breath_ratio.log10());

                // B. `ah` aspiration anchored to unit-voicing level (av * residual / voiced_core)
                let ah_plan = make_steady_vowel_plan(voice, av, 0.35, None);
                let ah_out = synthesize_from_plan(
                    &ah_plan,
                    Some(&SynthesizePlanOptions {
                        sample_rate: Some(sr),
                        oversample: Some(4),
                        principles: Some(PhoneticsPrinciplesPatch {
                            open_phase_breath: Some(false),
                            studio_voice_print: Some(false),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                );
                let ah_ratio = relative_residual_rms(&ah_out.pcm, &base_out.pcm, sr, 0.10, 0.36);
                assert!(ah_ratio.is_finite() && ah_ratio > 0.0);
                ah_unit_rel_db.push(20.0 * (av * ah_ratio).log10());

                // C. `breathy_ah` aspiration anchored to unit-voicing level
                let bah_plan = make_steady_vowel_plan(voice, av, 0.0, Some(0.35));
                let bah_out = synthesize_from_plan(
                    &bah_plan,
                    Some(&SynthesizePlanOptions {
                        sample_rate: Some(sr),
                        oversample: Some(4),
                        principles: Some(PhoneticsPrinciplesPatch {
                            open_phase_breath: Some(false),
                            studio_voice_print: Some(false),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                );
                let bah_ratio = relative_residual_rms(&bah_out.pcm, &base_out.pcm, sr, 0.10, 0.36);
                assert!(bah_ratio.is_finite() && bah_ratio > 0.0);
                bah_unit_rel_db.push(20.0 * (av * bah_ratio).log10());
            }

            // Index 2 is av=0.24, index 3 is av=0.26.
            let breath_step_db = (open_breath_hnr_db[3] - open_breath_hnr_db[2]).abs();
            let ah_step_db = (ah_unit_rel_db[3] - ah_unit_rel_db[2]).abs();
            let bah_step_db = (bah_unit_rel_db[3] - bah_unit_rel_db[2]).abs();

            assert!(
                breath_step_db < 1.0,
                "{voice:?}: open-phase breath jump across av=0.24..0.26 was {breath_step_db:.3} dB (hnrs={open_breath_hnr_db:?})"
            );
            assert!(
                ah_step_db < 1.0,
                "{voice:?}: ah jump across av=0.24..0.26 was {ah_step_db:.3} dB (ah={ah_unit_rel_db:?})"
            );
            assert!(
                bah_step_db < 1.0,
                "{voice:?}: breathy_ah jump across av=0.24..0.26 was {bah_step_db:.3} dB (bah={bah_unit_rel_db:?})"
            );

            // Soft-voicing region av = 0.15..=0.30 (constant effort tilt) stays within 1.0 dB.
            let soft_slice = &open_breath_hnr_db[1..=4];
            let soft_span = soft_slice.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - soft_slice.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                soft_span < 1.0,
                "{voice:?}: post-tract open-phase breath HNR drift across av=0.15..0.30 exceeded 1.0 dB: {soft_span:.3} dB (hnrs={soft_slice:?})"
            );

            // Full sweep av = 0.15..=1.00 eliminates the 10.5 dB quadratic av^2 drift.
            let full_slice = &open_breath_hnr_db[1..];
            let full_span = full_slice.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - full_slice.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                full_span < 2.5,
                "{voice:?}: post-tract open-phase breath HNR drift across av=0.15..1.00 exceeded 2.5 dB: {full_span:.3} dB (hnrs={full_slice:?})"
            );
        }
    }

    #[test]
    fn test_unvoiced_aspiration_av_zero_is_finite_and_calibrated() {
        let sr = 24000u32;
        for voice in [PhoneticsVoice::Male, PhoneticsVoice::Female] {
            let unvoiced_plan = make_steady_vowel_plan(voice, 0.0, 0.45, Some(0.25));
            let out = synthesize_from_plan(
                &unvoiced_plan,
                Some(&SynthesizePlanOptions {
                    sample_rate: Some(sr),
                    oversample: Some(4),
                    principles: Some(PhoneticsPrinciplesPatch {
                        studio_voice_print: Some(false),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
            );
            assert!(
                out.pcm.iter().all(|v| v.is_finite()),
                "{voice:?}: non-finite sample in unvoiced aspiration output"
            );
            let i0 = (0.08 * sr as f64) as usize;
            let i1 = (0.37 * sr as f64) as usize;
            let rms = (out.pcm[i0..i1]
                .iter()
                .map(|&v| (v as f64) * (v as f64))
                .sum::<f64>()
                / ((i1 - i0) as f64))
                .sqrt();
            assert!(
                rms > 1e-3 && rms < 0.9,
                "{voice:?}: unvoiced aspiration RMS out of calibrated range: {rms:.6}"
            );
        }
    }
}
