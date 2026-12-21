//! DSP Edge-Case Safety Battery (Cases 01–04)
//!
//! Verifies that all public filter primitives and glottal phase stepping in `klatt-dsp`
//! remain finite, pole-stable (`|a2| < 1.0`), and non-corrupting across NaN, Inf,
//! negative/zero, out-of-range, and low sample-rate inputs.

use klatt_dsp::{
    adapt_cavity_fir_to_sample_rate, apply_lookahead_limiter, biquad_coeffs_allpass,
    biquad_coeffs_bpf, biquad_coeffs_high_shelf, biquad_coeffs_hpf, biquad_coeffs_low_shelf,
    biquad_coeffs_lpf, biquad_coeffs_notch, biquad_coeffs_peak_eq, build_closure_atten_db,
    build_closure_mask, clamp, extract_voice_print, generate_glottal_source, run_bandpass_in_place,
    run_biquad, run_klatt_parallel_resonator, run_klatt_tilt_filter_in_place, run_mastering_chain,
    run_normal_form_resonator_in_place, run_pole_zero_branch_in_place,
    run_weighted_direct_pole_zero_in_place, BiquadCoeffs, GlottalSourceParams, LpNoiseSource,
    MasteringChainParams, ParamTrack, DEFAULT_PRINCIPLES, VOICE_PRINT_FIR_TAPS,
};
use klatt_types::{
    ConsonantDescriptor, ExtractVoicePrintOptions, StopClosureInterval, VoiceGender,
};

fn assert_biquad_stable(label: &str, c: BiquadCoeffs) {
    assert!(
        c.b0.is_finite()
            && c.b1.is_finite()
            && c.b2.is_finite()
            && c.a1.is_finite()
            && c.a2.is_finite(),
        "{label}: non-finite biquad coeffs: {c:?}"
    );
    assert!(
        c.a2.abs() < 1.0,
        "{label}: unstable pole |a2| >= 1.0: a2={} ({c:?})",
        c.a2
    );
}

fn assert_biquad_unity(label: &str, c: BiquadCoeffs) {
    assert_biquad_stable(label, c);
    assert_eq!(
        (c.b0, c.b1, c.b2, c.a1, c.a2),
        (1.0, 0.0, 0.0, 0.0, 0.0),
        "{label}: expected unity bypass coeffs, got {c:?}"
    );
}

/// Case 01: All 8 RBJ biquad constructors stay finite with `|a2| < 1.0` under
/// negative/zero/NaN/Inf `q`, extreme `gain_db` (e.g. `13000.0`), and invalid/low `sr`.
#[test]
fn case_01_rbj_biquad_constructors_extreme_q_gain_and_sr() {
    let bad_qs = [
        -2.0,
        -0.001,
        0.0,
        f64::NAN,
        f64::NEG_INFINITY,
        f64::INFINITY,
        1e12,
    ];
    let bad_gains = [
        -13000.0,
        -500.0,
        0.0,
        500.0,
        13000.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let fcs = [-100.0, 0.0, 50.0, 1000.0, 50000.0, f64::NAN, f64::INFINITY];
    let valid_srs = [20.0, 100.0, 44100.0];
    let invalid_srs = [0.0, -44100.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

    #[allow(clippy::approx_constant)]
    for &sr in &invalid_srs {
        assert_biquad_unity("hpf invalid sr", biquad_coeffs_hpf(1000.0, sr, 0.7071));
        assert_biquad_unity("lpf invalid sr", biquad_coeffs_lpf(1000.0, sr, 0.7071));
        assert_biquad_unity("bpf invalid sr", biquad_coeffs_bpf(1000.0, sr, 0.7071));
        assert_biquad_unity("notch invalid sr", biquad_coeffs_notch(1000.0, sr, 0.7071));
        assert_biquad_unity(
            "allpass invalid sr",
            biquad_coeffs_allpass(1000.0, sr, 0.7071),
        );
        assert_biquad_unity(
            "low_shelf invalid sr",
            biquad_coeffs_low_shelf(250.0, sr, 6.0, 0.7071),
        );
        assert_biquad_unity(
            "high_shelf invalid sr",
            biquad_coeffs_high_shelf(4000.0, sr, 6.0, 0.7071),
        );
        assert_biquad_unity(
            "peak_eq invalid sr",
            biquad_coeffs_peak_eq(1000.0, sr, 6.0, 1.0),
        );
    }

    let mut impulse = vec![0.0; 256];
    impulse[0] = 1.0;

    for &sr in &valid_srs {
        for &fc in &fcs {
            for &q in &bad_qs {
                for (name, c) in [
                    ("hpf", biquad_coeffs_hpf(fc, sr, q)),
                    ("lpf", biquad_coeffs_lpf(fc, sr, q)),
                    ("bpf", biquad_coeffs_bpf(fc, sr, q)),
                    ("notch", biquad_coeffs_notch(fc, sr, q)),
                    ("allpass", biquad_coeffs_allpass(fc, sr, q)),
                ] {
                    assert_biquad_stable(&format!("{name}(fc={fc}, sr={sr}, q={q})"), c);
                    let out = run_biquad(&impulse, c);
                    assert!(
                        out.iter().all(|v| v.is_finite()),
                        "{name}(fc={fc}, sr={sr}, q={q}) produced non-finite output"
                    );
                }

                for &g in &bad_gains {
                    for (name, c) in [
                        ("low_shelf", biquad_coeffs_low_shelf(fc, sr, g, q)),
                        ("high_shelf", biquad_coeffs_high_shelf(fc, sr, g, q)),
                        ("peak_eq", biquad_coeffs_peak_eq(fc, sr, g, q)),
                    ] {
                        assert_biquad_stable(&format!("{name}(fc={fc}, sr={sr}, g={g}, q={q})"), c);
                        let out = run_biquad(&impulse, c);
                        assert!(
                            out.iter().all(|v| v.is_finite()),
                            "{name}(fc={fc}, sr={sr}, g={g}, q={q}) produced non-finite output"
                        );
                    }
                }
            }
        }
    }
}

/// Case 02: Safe `clamp` honors `hi` when `lo > hi`, and all public resonator/filter loops
/// reject non-positive/non-finite `sr` without corrupting buffers and stay finite/bounded at low `sr`.
#[test]
fn case_02_safe_clamp_and_resonator_sr_guards() {
    // Low sample rate: lo (110.0) > hi (0.45 * 100.0 = 45.0) must stay <= hi (below Nyquist).
    let sr_low = 100.0;
    let nyq_ceil = 0.45 * sr_low;
    assert!(clamp(30.0, 110.0, nyq_ceil) <= nyq_ceil);
    assert!(clamp(200.0, 110.0, nyq_ceil) <= nyq_ceil);
    assert!(clamp(f64::NAN, 110.0, nyq_ceil) <= nyq_ceil);

    let base_sig: Vec<f64> = (0..128)
        .map(|i| {
            if i == 0 {
                1.0
            } else {
                0.1 * ((i as f64) * 0.25).sin()
            }
        })
        .collect();
    let weights = vec![0.5; base_sig.len()];

    // Non-positive and non-finite sr must return cleanly without corrupting buffers.
    for &bad_sr in &[0.0, -44100.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut s1 = base_sig.clone();
        run_normal_form_resonator_in_place(
            &mut s1,
            ParamTrack::Const(500.0),
            ParamTrack::Const(80.0),
            bad_sr,
            None,
            None,
            0.0,
            None,
        );
        assert_eq!(s1, base_sig, "normal_form corrupted buffer for sr={bad_sr}");

        let mut s2 = base_sig.clone();
        run_pole_zero_branch_in_place(
            &mut s2,
            ParamTrack::Const(500.0),
            ParamTrack::Const(80.0),
            ParamTrack::Const(1200.0),
            ParamTrack::Const(120.0),
            bad_sr,
            None,
            None,
        );
        assert_eq!(s2, base_sig, "pole_zero corrupted buffer for sr={bad_sr}");

        let mut s3 = base_sig.clone();
        run_weighted_direct_pole_zero_in_place(
            &mut s3,
            &weights,
            ParamTrack::Const(300.0),
            ParamTrack::Const(90.0),
            ParamTrack::Const(1200.0),
            ParamTrack::Const(120.0),
            0.18,
            bad_sr,
            None,
        );
        assert_eq!(
            s3, base_sig,
            "weighted_direct_pole_zero corrupted buffer for sr={bad_sr}"
        );

        let mut out_par = vec![0.25; base_sig.len()];
        let expected_par = out_par.clone();
        run_klatt_parallel_resonator(
            &base_sig,
            ParamTrack::Const(1500.0),
            ParamTrack::Const(100.0),
            bad_sr,
            &mut out_par,
            None,
            1.0,
        );
        assert_eq!(
            out_par, expected_par,
            "parallel_resonator corrupted buffer for sr={bad_sr}"
        );

        let mut s5 = base_sig.clone();
        run_bandpass_in_place(&mut s5, 200.0, 2000.0, bad_sr, 1, 1);
        assert_eq!(s5, base_sig, "bandpass corrupted buffer for sr={bad_sr}");

        let mut s6 = base_sig.clone();
        run_klatt_tilt_filter_in_place(&mut s6, ParamTrack::Const(6.0), bad_sr, None);
        assert_eq!(s6, base_sig, "tilt_filter corrupted buffer for sr={bad_sr}");
    }

    // Low positive sample rates must produce finite, bounded samples (no pole blowup).
    for &low_sr in &[20.0, 50.0, 100.0, 200.0] {
        let mut s1 = base_sig.clone();
        run_normal_form_resonator_in_place(
            &mut s1,
            ParamTrack::Const(500.0),
            ParamTrack::Const(80.0),
            low_sr,
            None,
            None,
            0.0,
            None,
        );
        assert!(
            s1.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "normal_form unstable at low_sr={low_sr}"
        );

        let mut s2 = base_sig.clone();
        run_pole_zero_branch_in_place(
            &mut s2,
            ParamTrack::Const(500.0),
            ParamTrack::Const(80.0),
            ParamTrack::Const(1200.0),
            ParamTrack::Const(120.0),
            low_sr,
            None,
            None,
        );
        assert!(
            s2.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "pole_zero unstable at low_sr={low_sr}"
        );

        let mut s3 = base_sig.clone();
        run_weighted_direct_pole_zero_in_place(
            &mut s3,
            &weights,
            ParamTrack::Const(300.0),
            ParamTrack::Const(90.0),
            ParamTrack::Const(1200.0),
            ParamTrack::Const(120.0),
            0.18,
            low_sr,
            None,
        );
        assert!(
            s3.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "weighted_direct_pole_zero unstable at low_sr={low_sr}"
        );

        let mut out_par = vec![0.0; base_sig.len()];
        run_klatt_parallel_resonator(
            &base_sig,
            ParamTrack::Const(1500.0),
            ParamTrack::Const(100.0),
            low_sr,
            &mut out_par,
            None,
            1.0,
        );
        assert!(
            out_par.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "parallel_resonator unstable at low_sr={low_sr}"
        );

        let mut s5 = base_sig.clone();
        run_bandpass_in_place(&mut s5, 200.0, 2000.0, low_sr, 1, 1);
        assert!(
            s5.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "bandpass unstable at low_sr={low_sr}"
        );

        let mut s6 = base_sig.clone();
        run_klatt_tilt_filter_in_place(&mut s6, ParamTrack::Const(6.0), low_sr, None);
        assert!(
            s6.iter().all(|v| v.is_finite() && v.abs() < 1e4),
            "tilt_filter unstable at low_sr={low_sr}"
        );
    }
}

/// Case 03: `run_weighted_direct_pole_zero_in_place` clamps `weight_arr[i]` to `[0.0, 1.0]`
/// and sanitizes `atten_mul` so NaN or out-of-range weights never propagate NaN or invert polarity.
#[test]
fn case_03_weighted_pole_zero_clamps_weights_and_atten_mul() {
    let sr = 24000.0;
    let n = 64;

    // Positive DC input with extreme/NaN weights and atten_mul = 0.5:
    // Previously `weight = 5.0` gave `1.0 - 0.5 * 5.0 = -1.5` (polarity inversion)
    // and `weight = NaN` propagated `NaN` to `sig[i]`.
    let mut sig = vec![1.0; n];
    let mut weights = vec![0.0; n];
    for (i, w) in weights.iter_mut().enumerate() {
        *w = match i % 5 {
            0 => f64::NAN,
            1 => 5.0,
            2 => -3.0,
            3 => f64::INFINITY,
            _ => f64::NEG_INFINITY,
        };
    }

    run_weighted_direct_pole_zero_in_place(
        &mut sig,
        &weights,
        ParamTrack::Const(300.0),
        ParamTrack::Const(100.0),
        ParamTrack::Const(1500.0),
        ParamTrack::Const(150.0),
        0.5,
        sr,
        None,
    );

    assert!(
        sig.iter().all(|v| v.is_finite()),
        "weighted_direct_pole_zero propagated non-finite sample"
    );
    // Steady-state DC response of unity-DC pole-zero cascade with positive input must stay non-negative (non-inverted).
    for (i, &v) in sig.iter().enumerate().skip(16) {
        assert!(
            (-1e-6..=2.0).contains(&v),
            "sample {i} inverted or unbounded: {v}"
        );
    }

    // Also test non-finite and out-of-range atten_mul
    for &bad_atten in &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.0, 3.0] {
        let mut s = vec![1.0; n];
        let w = vec![1.0; n];
        run_weighted_direct_pole_zero_in_place(
            &mut s,
            &w,
            ParamTrack::Const(300.0),
            ParamTrack::Const(100.0),
            ParamTrack::Const(1500.0),
            ParamTrack::Const(150.0),
            bad_atten,
            sr,
            None,
        );
        assert!(
            s.iter().all(|v| v.is_finite()),
            "non-finite output for atten_mul={bad_atten}"
        );
        for (i, &v) in s.iter().enumerate().skip(16) {
            assert!(
                (-1e-6..=2.0).contains(&v),
                "sample {i} inverted or unbounded for atten_mul={bad_atten}: {v}"
            );
        }
    }
}

/// Case 04: Glottal source rejects `sr == 0` cleanly and wraps phase modulo `1.0`
/// without NaN or runaway when `f0_inst >= sr_os`.
#[test]
fn case_04_glottal_source_sr_zero_and_high_f0_phase_wrap() {
    let n = 128;
    let f0_arr = vec![800.0; n];
    let av_arr = vec![0.8; n];
    let rd_arr = vec![0.9; n];

    // sr == 0 must return cleanly with all finite samples
    let out_zero = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_arr,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 180.0,
        sr: 0,
        oversample: 4,
        seed: 42,
        voice_print: None,
        is_singing: false,
    });
    assert_eq!(out_zero.glottal.len(), n);
    assert!(out_zero.glottal.iter().all(|v| v.is_finite() && *v == 0.0));
    assert!(out_zero.open_env.iter().all(|v| v.is_finite()));
    assert!(out_zero.glottal_mod50.iter().all(|v| v.is_finite()));

    // Very low sr where f0_inst (800 Hz) >= sr_os (100 * 2 = 200 Hz) -> phase jumps by 4.0 per substep
    let out_low_sr = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_arr,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 180.0,
        sr: 100,
        oversample: 2,
        seed: 42,
        voice_print: None,
        is_singing: false,
    });
    assert_eq!(out_low_sr.glottal.len(), n);
    assert!(
        out_low_sr.glottal.iter().all(|v| v.is_finite()),
        "glottal output had non-finite samples when f0_inst >= sr_os"
    );
    assert!(
        out_low_sr.open_env.iter().all(|v| v.is_finite()),
        "open_env had non-finite samples when f0_inst >= sr_os"
    );
    assert!(
        out_low_sr.glottal_mod50.iter().all(|v| v.is_finite()),
        "glottal_mod50 had non-finite samples when f0_inst >= sr_os"
    );

    // LpNoiseSource with invalid sr must also produce finite samples
    for &bad_sr in &[0.0, -44100.0, f64::NAN, f64::INFINITY] {
        let mut ns = LpNoiseSource::new(bad_sr, 123);
        let mut buf = vec![0.0; 64];
        ns.fill(&mut buf);
        assert!(
            buf.iter().all(|v| v.is_finite()),
            "LpNoiseSource produced non-finite samples for sr={bad_sr}"
        );
    }
}

/// Case 11: `apply_lookahead_limiter` sanitizes `NaN` (to `0.0`) and `±Inf` (to `±hard_ceil`)
/// before computing lookahead gain reduction, keeping all output samples finite and bounded
/// within `[-hard_ceil, hard_ceil]`, even when no finite sample exceeds `ceil_lim`.
#[test]
fn case_11_lookahead_limiter_sanitizes_nan_and_inf() {
    let sr = 44100u32;
    let n = 1024usize;
    let hard_ceil = 10.0_f64.powf(-0.35 / 20.0);
    let mut scratch_a = vec![0.0_f64; n];
    let mut scratch_b = vec![0.0_f64; n];

    // 1. Sub-ceiling signal with NaN only (must not early-return with NaN intact)
    let mut sig_nan_only: Vec<f64> = (0..n)
        .map(|i| 0.3 * ((2.0 * std::f64::consts::PI * 220.0 * (i as f64)) / (sr as f64)).sin())
        .collect();
    sig_nan_only[128] = f64::NAN;
    sig_nan_only[512] = f64::NAN;
    apply_lookahead_limiter(&mut sig_nan_only, sr, &mut scratch_a, &mut scratch_b);
    assert!(
        sig_nan_only
            .iter()
            .all(|v| v.is_finite() && v.abs() <= hard_ceil),
        "sub-ceiling NaN bypassed apply_lookahead_limiter"
    );
    assert_eq!(sig_nan_only[128], 0.0);
    assert_eq!(sig_nan_only[512], 0.0);

    // 2. Signal with NaN, +Inf, -Inf, and loud finite peaks
    let mut sig_mixed: Vec<f64> = (0..n)
        .map(|i| 1.4 * ((2.0 * std::f64::consts::PI * 440.0 * (i as f64)) / (sr as f64)).sin())
        .collect();
    sig_mixed[100] = f64::NAN;
    sig_mixed[300] = f64::INFINITY;
    sig_mixed[600] = f64::NEG_INFINITY;
    sig_mixed[800] = f64::MAX;
    apply_lookahead_limiter(&mut sig_mixed, sr, &mut scratch_a, &mut scratch_b);
    assert!(
        sig_mixed
            .iter()
            .all(|v| v.is_finite() && v.abs() <= hard_ceil),
        "apply_lookahead_limiter emitted non-finite or out-of-bounds samples"
    );
    assert_eq!(sig_mixed[100], 0.0);
    assert!(sig_mixed[300] > 0.0 && sig_mixed[300] <= hard_ceil);
    assert!(sig_mixed[600] < 0.0 && sig_mixed[600] >= -hard_ceil);
}

/// Case 13: Voice-print FIR builders stay finite under `NaN`/`Inf` inputs and return
/// a clean identity impulse `[1.0, 0.0, ...]` for all-infinite inputs.
#[test]
fn case_13_voice_print_fir_sanitizes_non_finite_inputs() {
    let sr = 44100u32;
    let no_cache = ExtractVoicePrintOptions {
        use_cache: Some(false),
        ..Default::default()
    };

    // All-infinite pcm -> identity FIR [1.0, 0.0, ...]
    let all_inf_pcm = vec![f32::INFINITY; 4096];
    let vp_inf = extract_voice_print(&all_inf_pcm, sr, Some(&no_cache));
    assert_eq!(vp_inf.cavity_fir64.len(), VOICE_PRINT_FIR_TAPS);
    assert_eq!(vp_inf.cavity_fir64[0], 1.0);
    assert!(vp_inf.cavity_fir64[1..].iter().all(|&v| v == 0.0));
    assert!(vp_inf.glottal_residual256.iter().all(|v| v.is_finite()));

    // Mixed voiced pcm with injected NaN and ±Inf -> all 64 FIR taps finite
    let mut mixed_pcm: Vec<f32> = (0..4096)
        .map(|i| 0.35 * ((2.0 * std::f32::consts::PI * 160.0 * (i as f32)) / (sr as f32)).sin())
        .collect();
    mixed_pcm[201] = f32::NAN;
    mixed_pcm[502] = f32::INFINITY;
    mixed_pcm[903] = f32::NEG_INFINITY;
    mixed_pcm[1505] = f32::INFINITY;
    let vp_mixed = extract_voice_print(&mixed_pcm, sr, Some(&no_cache));
    assert_eq!(vp_mixed.cavity_fir64.len(), VOICE_PRINT_FIR_TAPS);
    assert!(
        vp_mixed.cavity_fir64.iter().all(|v| v.is_finite()),
        "extract_voice_print produced non-finite FIR taps on mixed NaN/Inf pcm"
    );

    // adapt_cavity_fir_to_sample_rate with all-Inf and mixed NaN/Inf
    let all_inf_fir = vec![f32::INFINITY; VOICE_PRINT_FIR_TAPS];
    let adapted_inf = adapt_cavity_fir_to_sample_rate(&all_inf_fir, 44100, 24000);
    assert_eq!(adapted_inf.len(), VOICE_PRINT_FIR_TAPS);
    assert_eq!(adapted_inf[0], 1.0);
    assert!(adapted_inf[1..].iter().all(|&v| v == 0.0));

    let mut mixed_fir = vec![0.0_f32; VOICE_PRINT_FIR_TAPS];
    mixed_fir[0] = 1.0;
    mixed_fir[2] = f32::NAN;
    mixed_fir[5] = f32::INFINITY;
    let adapted_mixed = adapt_cavity_fir_to_sample_rate(&mixed_fir, 44100, 24000);
    assert_eq!(adapted_mixed.len(), VOICE_PRINT_FIR_TAPS);
    assert!(
        adapted_mixed.iter().all(|v| v.is_finite()),
        "adapt_cavity_fir_to_sample_rate produced non-finite FIR taps"
    );
}

/// Case 14: `build_closure_mask` and `build_closure_atten_db` taper smoothly to zero at both
/// edges on short stop closures (< 10.7 ms default fade_in + fade_out), handle single-sample
/// closures (`i0 == i1`) cleanly without division by zero, and remain unchanged on long closures.
#[test]
fn case_14_short_stop_closure_fades_and_single_sample_edge() {
    let sr = 44100u32;
    let n = 4410usize; // 100 ms

    // Short closures under default 6.5 ms + 4.2 ms = 10.7 ms
    for &dur_sec in &[0.002, 0.005, 0.008, 0.010] {
        let cl = StopClosureInterval {
            start: 0.020,
            end: 0.020 + dur_sec,
            fade_in_ms: None,
            fade_out_ms: None,
            atten_db: Some(-48.0),
        };
        let mask = build_closure_mask(&[cl], n, sr);
        let atten = build_closure_atten_db(&[cl], n, sr);

        assert!(mask.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        assert!(atten
            .iter()
            .all(|v| v.is_finite() && *v <= 0.0 && *v >= -48.0));

        // Max sample-to-sample step in mask must be small (smooth taper, no 0.9855 step drop)
        let max_mask_step = mask
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_mask_step < 0.02,
            "short closure ({dur_sec}s) had steep mask discontinuity: max_step={max_mask_step}"
        );

        let max_atten_step = atten
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_atten_step < 1.0,
            "short closure ({dur_sec}s) had steep atten_db discontinuity: max_step={max_atten_step}"
        );

        // Both edges must start and end at 0.0
        let i0 = (cl.start * (sr as f64)).floor() as usize;
        let i1 = (cl.end * (sr as f64)).ceil() as usize;
        assert_eq!(mask[i0], 0.0);
        assert_eq!(mask[i1], 0.0);
        assert_eq!(atten[i0], 0.0);
        assert_eq!(atten[i1], 0.0);
    }

    // Zero-length / single-sample closure (i0 == i1): emits 0.0 without NaN or div-by-zero
    let single_cl = StopClosureInterval {
        start: 0.050,
        end: 0.050,
        fade_in_ms: None,
        fade_out_ms: None,
        atten_db: Some(-48.0),
    };
    let mask_single = build_closure_mask(&[single_cl], n, sr);
    let atten_single = build_closure_atten_db(&[single_cl], n, sr);
    assert!(mask_single.iter().all(|&v| v == 0.0));
    assert!(atten_single.iter().all(|&v| v == 0.0));

    // Long closure (> 10.7 ms) reaches full 1.0 plateau and -48.0 dB
    let long_cl = StopClosureInterval {
        start: 0.020,
        end: 0.060,
        fade_in_ms: None,
        fade_out_ms: None,
        atten_db: Some(-48.0),
    };
    let mask_long = build_closure_mask(&[long_cl], n, sr);
    let atten_long = build_closure_atten_db(&[long_cl], n, sr);
    let mid = (0.040 * (sr as f64)) as usize;
    assert_eq!(mask_long[mid], 1.0);
    assert_eq!(atten_long[mid], -48.0);
}

/// Case 15: `run_mastering_chain` safely skips malformed click descriptors with inverted
/// (`start > end + 0.012`), negative, or non-finite bounds without panicking.
#[test]
fn case_15_mastering_chain_guards_inverted_and_non_finite_click_bounds() {
    let sr = 44100u32;
    let n = 2205usize; // 50 ms
    let mut voiced_body: Vec<f64> = (0..n)
        .map(|i| 0.5 * ((2.0 * std::f64::consts::PI * 200.0 * (i as f64)) / (sr as f64)).sin())
        .collect();
    let closure_mask = vec![0.0_f64; n];
    let av_arr = vec![0.8_f64; n];
    let v_stop_arr = vec![0.0_f64; n];
    let open_env = vec![0.5_f64; n];
    let mut scratch_a = vec![0.0_f64; n];
    let mut scratch_b = vec![0.0_f64; n];

    let malformed_clicks = vec![
        ConsonantDescriptor {
            transient_mode: Some("click".to_string()),
            start: 0.040,
            end: 0.010, // start > end + 0.012 => c0 > c1
            ..Default::default()
        },
        ConsonantDescriptor {
            transient_mode: Some("click".to_string()),
            start: f64::NAN,
            end: 0.020,
            ..Default::default()
        },
        ConsonantDescriptor {
            transient_mode: Some("click".to_string()),
            start: 0.010,
            end: f64::INFINITY,
            ..Default::default()
        },
        ConsonantDescriptor {
            transient_mode: Some("click".to_string()),
            start: -0.050,
            end: -0.020, // c0 == c1 == 0
            ..Default::default()
        },
    ];

    run_mastering_chain(
        MasteringChainParams {
            voiced_body: &mut voiced_body,
            closure_mask: &closure_mask,
            av_arr: &av_arr,
            v_stop_arr: &v_stop_arr,
            open_env: &open_env,
            scratch_a: &mut scratch_a,
            scratch_b: &mut scratch_b,
            voice: VoiceGender::Female,
            sr,
            seed: 7,
            noise_floor_db: None,
            stop_closures: &[],
            consonants: &malformed_clicks,
            principles: DEFAULT_PRINCIPLES,
            tract_tracks: None,
            voice_print: None,
            is_singing: false,
        },
        None,
    );

    assert!(
        voiced_body.iter().all(|v| v.is_finite()),
        "run_mastering_chain produced non-finite samples with malformed click descriptors"
    );
}
