//! DSP Edge-Case Safety Battery (Cases 01–04)
//!
//! Verifies that all public filter primitives and glottal phase stepping in `klatt-dsp`
//! remain finite, pole-stable (`|a2| < 1.0`), and non-corrupting across NaN, Inf,
//! negative/zero, out-of-range, and low sample-rate inputs.

use klatt_dsp::{
    biquad_coeffs_allpass, biquad_coeffs_bpf, biquad_coeffs_high_shelf, biquad_coeffs_hpf,
    biquad_coeffs_low_shelf, biquad_coeffs_lpf, biquad_coeffs_notch, biquad_coeffs_peak_eq, clamp,
    generate_glottal_source, run_bandpass_in_place, run_biquad, run_klatt_parallel_resonator,
    run_klatt_tilt_filter_in_place, run_normal_form_resonator_in_place,
    run_pole_zero_branch_in_place, run_weighted_direct_pole_zero_in_place, BiquadCoeffs,
    GlottalSourceParams, LpNoiseSource, ParamTrack,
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
    let bad_qs = [-2.0, -0.001, 0.0, f64::NAN, f64::NEG_INFINITY, f64::INFINITY, 1e12];
    let bad_gains = [-13000.0, -500.0, 0.0, 500.0, 13000.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let fcs = [-100.0, 0.0, 50.0, 1000.0, 50000.0, f64::NAN, f64::INFINITY];
    let valid_srs = [20.0, 100.0, 44100.0];
    let invalid_srs = [0.0, -44100.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

    for &sr in &invalid_srs {
        assert_biquad_unity("hpf invalid sr", biquad_coeffs_hpf(1000.0, sr, 0.7071));
        assert_biquad_unity("lpf invalid sr", biquad_coeffs_lpf(1000.0, sr, 0.7071));
        assert_biquad_unity("bpf invalid sr", biquad_coeffs_bpf(1000.0, sr, 0.7071));
        assert_biquad_unity("notch invalid sr", biquad_coeffs_notch(1000.0, sr, 0.7071));
        assert_biquad_unity("allpass invalid sr", biquad_coeffs_allpass(1000.0, sr, 0.7071));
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
                        assert_biquad_stable(
                            &format!("{name}(fc={fc}, sr={sr}, g={g}, q={q})"),
                            c,
                        );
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
        .map(|i| if i == 0 { 1.0 } else { 0.1 * ((i as f64) * 0.25).sin() })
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
            v >= -1e-6 && v <= 2.0,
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
                v >= -1e-6 && v <= 2.0,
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
