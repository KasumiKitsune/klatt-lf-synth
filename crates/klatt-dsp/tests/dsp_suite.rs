//! Comprehensive Acoustic, Physical Continuity & Realtime Performance Regression Suite
//! for `klatt-dsp`.

use std::time::Instant;

use klatt_dsp::{
    adapt_cavity_fir_to_sample_rate, adapt_voice_print_compile_overrides, apply_frame_rms_leveling,
    biquad_coeffs_allpass, biquad_coeffs_bpf, biquad_coeffs_low_shelf, biquad_coeffs_notch,
    extract_voice_print, generate_glottal_source, get_studio_voice_print, resolve_voice_print,
    run_biquad, run_klatt_tilt_filter, run_normal_form_resonator, run_pole_zero_branch,
    studio_voice_prints, synthesize_from_plan, GlottalSourceParams, ParamTrack, DEFAULT_PRINCIPLES,
    MAX_SYNTH_DURATION_SEC, VOICE_PRINT_BASE_SR, VOICE_PRINT_FIR_TAPS, VOICE_PRINT_GCI_PHASE,
    VOICE_PRINT_RESIDUAL_LEN,
};
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, ExtractVoicePrintOptions, PhoneticsPrinciplesPatch,
    PhoneticsVoice, StopClosureInterval, SynthesisKnot, SynthesisPlan, SynthesizePlanOptions,
    VoiceGender, VoicePrintSetting, VoiceSliceInput, SUPPORTED_VOICES,
};

fn fft_in_place(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = (-std::f64::consts::TAU) / (len as f64);
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        let half = len >> 1;
        let mut i = 0usize;
        while i < n {
            let mut w_r = 1.0;
            let mut w_i = 0.0;
            for k in 0..half {
                let u_r = re[i + k];
                let u_i = im[i + k];
                let v_r = re[i + k + half] * w_r - im[i + k + half] * w_i;
                let v_i = re[i + k + half] * w_i + im[i + k + half] * w_r;
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + half] = u_r - v_r;
                im[i + k + half] = u_i - v_i;
                let next_wr = w_r * wlen_r - w_i * wlen_i;
                w_i = w_r * wlen_i + w_i * wlen_r;
                w_r = next_wr;
            }
            i += len;
        }
        len <<= 1;
    }
}

fn zero_phase_bandpass(input: &[f64], sr: f64, f_low: f64, f_high: f64) -> Vec<f64> {
    let make_hpf = |fc: f64| -> (f64, f64, f64, f64, f64) {
        let w0 = (std::f64::consts::TAU * fc) / sr;
        let c = w0.cos();
        let alpha = w0.sin() / std::f64::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        (
            (1.0 + c) / (2.0 * a0),
            -(1.0 + c) / a0,
            (1.0 + c) / (2.0 * a0),
            (-2.0 * c) / a0,
            (1.0 - alpha) / a0,
        )
    };
    let make_lpf = |fc: f64| -> (f64, f64, f64, f64, f64) {
        let w0 = (std::f64::consts::TAU * fc) / sr;
        let c = w0.cos();
        let alpha = w0.sin() / std::f64::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        (
            (1.0 - c) / (2.0 * a0),
            (1.0 - c) / a0,
            (1.0 - c) / (2.0 * a0),
            (-2.0 * c) / a0,
            (1.0 - alpha) / a0,
        )
    };
    let filt_fwd_bwd = |x: &[f64], cf: (f64, f64, f64, f64, f64)| -> Vec<f64> {
        let (b0, b1, b2, a1, a2) = cf;
        let n = x.len();
        let mut y = vec![0.0; n];
        let mut z1 = 0.0;
        let mut z2 = 0.0;
        for i in 0..n {
            let xi = x[i];
            let yi = b0 * xi + z1;
            z1 = b1 * xi - a1 * yi + z2;
            z2 = b2 * xi - a2 * yi;
            y[i] = yi;
        }
        z1 = 0.0;
        z2 = 0.0;
        for i in (0..n).rev() {
            let xi = y[i];
            let yi = b0 * xi + z1;
            z1 = b1 * xi - a1 * yi + z2;
            z2 = b2 * xi - a2 * yi;
            y[i] = yi;
        }
        y
    };

    let hp = make_hpf(f_low);
    let lp = make_lpf(f_high.min(0.475 * sr));
    let mut buf = filt_fwd_bwd(input, hp);
    buf = filt_fwd_bwd(&buf, hp);
    buf = filt_fwd_bwd(&buf, lp);
    buf = filt_fwd_bwd(&buf, lp);
    buf
}

fn eval_subsample_nccf(x: &[f64], offset: usize, wlen: usize, tau: f64) -> f64 {
    let mut mean0 = 0.0;
    for i in 0..wlen {
        mean0 += x[offset + i];
    }
    mean0 /= wlen as f64;
    let mut e0 = 0.0;
    for i in 0..wlen {
        let d = x[offset + i] - mean0;
        e0 += d * d;
    }
    if e0 < 1e-16 {
        return 0.0;
    }

    let tau_int = tau.floor() as isize;
    let frac = tau - (tau_int as f64);
    let mut xt = vec![0.0; wlen];

    if frac.abs() < 1e-6 {
        let base = (offset as isize + tau_int) as usize;
        xt.copy_from_slice(&x[base..base + wlen]);
    } else {
        let half = 6isize;
        let mut weights = [0.0; 12];
        for m in (-half + 1)..=half {
            let d = frac - (m as f64);
            let sinc = if d.abs() < 1e-9 {
                1.0
            } else {
                (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d)
            };
            let win = 0.5 + 0.5 * ((std::f64::consts::PI * d) / (half as f64)).cos();
            weights[(m + half - 1) as usize] = sinc * win;
        }
        for m in (-half + 1)..=half {
            let w = weights[(m + half - 1) as usize];
            let base = offset as isize + tau_int + m;
            if base >= 0 && (base as usize) + wlen <= x.len() {
                let b = base as usize;
                for i in 0..wlen {
                    xt[i] += w * x[b + i];
                }
            }
        }
    }

    let mut mean_t = 0.0;
    for &v in &xt {
        mean_t += v;
    }
    mean_t /= wlen as f64;
    let mut et = 0.0;
    let mut dot = 0.0;
    for i in 0..wlen {
        let d0 = x[offset + i] - mean0;
        let dt = xt[i] - mean_t;
        et += dt * dt;
        dot += d0 * dt;
    }
    if et < 1e-16 {
        0.0
    } else {
        dot / (e0 * et).sqrt()
    }
}

fn measure_vowel_core_hnr(pcm: &[f32], t_start: f64, t_end: f64, sr: u32) -> (f64, f64, f64) {
    let sr_f = sr as f64;
    let i0 = ((t_start * sr_f).floor().max(0.0) as usize).min(pcm.len());
    let i1 = ((t_end * sr_f).ceil().max(0.0) as usize).min(pcm.len());
    let seg: Vec<f64> = pcm[i0..i1].iter().map(|&v| v as f64).collect();

    let seg_lo = zero_phase_bandpass(&seg, sr_f, 100.0, 2500.0);
    let seg_hi = zero_phase_bandpass(&seg, sr_f, 2500.0, 6000.0);

    let lag_min = ((sr_f / 480.0).floor() as usize).max(2);
    let lag_max = (sr_f / 65.0).ceil() as usize;
    let wlen = ((0.032 * sr_f).round() as usize).min(seg.len() - lag_max - 8);
    let hop = ((0.012 * sr_f).round() as usize).max(1);

    let r_to_db = |r: f64| -> f64 {
        let rc = r.clamp(1e-5, 0.99995);
        10.0 * (rc / (1.0 - rc)).log10()
    };

    let mut bb_list = Vec::new();
    let mut lo_list = Vec::new();
    let mut hi_list = Vec::new();

    let mut st = 0usize;
    while st + wlen + lag_max + 7 <= seg.len() {
        let mut best_lag = lag_min;
        let mut best_coarse = -1.0;
        for tau in lag_min..=lag_max {
            let r = eval_subsample_nccf(&seg, st, wlen, tau as f64);
            if r > best_coarse {
                best_coarse = r;
                best_lag = tau;
            }
        }
        let mut best_r = best_coarse;
        let mut best_tau = best_lag as f64;
        for k in -5..=5 {
            let cand_tau = (best_lag as f64) + (k as f64) * 0.1;
            let r = eval_subsample_nccf(&seg, st, wlen, cand_tau);
            if r > best_r {
                best_r = r;
                best_tau = cand_tau;
            }
        }
        if best_r >= 0.5 {
            let mut r_lo = -1.0_f64;
            let mut r_hi = -1.0_f64;
            for dt in [-0.25, 0.0, 0.25] {
                r_lo = r_lo.max(eval_subsample_nccf(&seg_lo, st, wlen, best_tau + dt));
                r_hi = r_hi.max(eval_subsample_nccf(&seg_hi, st, wlen, best_tau + dt));
            }
            bb_list.push(r_to_db(best_r));
            lo_list.push(r_to_db(r_lo));
            hi_list.push(r_to_db(r_hi));
        }
        st += hop;
    }

    let median = |mut v: Vec<f64>| -> f64 {
        v.sort_by(|a, b| a.total_cmp(b));
        let mid = v.len() >> 1;
        if !v.len().is_multiple_of(2) {
            v[mid]
        } else {
            0.5 * (v[mid - 1] + v[mid])
        }
    };

    (median(bb_list), median(lo_list), median(hi_list))
}

fn eval_fir_db(fir: &[f32], sr: u32, f_hz: f64) -> f64 {
    let w = (std::f64::consts::TAU * f_hz) / (sr as f64);
    let mut re = 0.0;
    let mut im = 0.0;
    for (k, &tap) in fir.iter().enumerate() {
        let kf = k as f64;
        re += (tap as f64) * (w * kf).cos();
        im -= (tap as f64) * (w * kf).sin();
    }
    20.0 * re.hypot(im).max(1e-12).log10()
}

fn eval_fir_band_mean_db(fir: &[f32], sr: u32, f_lo: f64, f_hi: f64) -> f64 {
    let mut lin_sum = 0.0;
    let mut cnt = 0usize;
    let mut f = f_lo;
    while f <= f_hi {
        let w = (std::f64::consts::TAU * f) / (sr as f64);
        let mut re = 0.0;
        let mut im = 0.0;
        for (k, &tap) in fir.iter().enumerate() {
            let kf = k as f64;
            re += (tap as f64) * (w * kf).cos();
            im -= (tap as f64) * (w * kf).sin();
        }
        lin_sum += re.hypot(im);
        cnt += 1;
        f += 35.0;
    }
    20.0 * (lin_sum / (cnt.max(1) as f64)).log10()
}

fn measure_air_to_body_ratio_db(pcm: &[f32], sr: u32) -> f64 {
    let nfft = 1024usize;
    let hop = 512usize;
    let half = 513usize;
    let mut win = vec![0.0; nfft];
    for i in 0..nfft {
        win[i] = 0.5 - 0.5 * ((std::f64::consts::TAU * (i as f64)) / ((nfft - 1) as f64)).cos();
    }
    let mut re = vec![0.0; nfft];
    let mut im = vec![0.0; nfft];
    let mut lo_e = 0.0;
    let mut hi_e = 0.0;
    let mut st = 0usize;
    while st + nfft <= pcm.len() {
        let mut sq = 0.0;
        for i in 0..nfft {
            let v = pcm[st + i] as f64;
            sq += v * v;
        }
        if (sq / (nfft as f64)).sqrt() >= 0.015 {
            for i in 0..nfft {
                re[i] = (pcm[st + i] as f64) * win[i];
                im[i] = 0.0;
            }
            fft_in_place(&mut re, &mut im);
            for k in 1..half {
                let f = ((k * (sr as usize)) as f64) / (nfft as f64);
                let p = re[k] * re[k] + im[k] * im[k];
                if (300.0..=2500.0).contains(&f) {
                    lo_e += p;
                }
                if (3500.0..=9000.0).contains(&f) {
                    hi_e += p;
                }
            }
        }
        st += hop;
    }
    10.0 * (hi_e.max(1e-18) / lo_e.max(1e-18)).log10()
}

fn make_synthetic_speech_slice(sr: u32, dur_sec: f64, f0_base: f64) -> VoiceSliceInput {
    let sr_f = sr as f64;
    let n = (sr_f * dur_sec).round() as usize;
    let mut raw = vec![0.0_f64; n];
    let mut phase = 0.0_f64;
    for (i, slot) in raw.iter_mut().enumerate() {
        let t = (i as f64) / sr_f;
        let f0 = f0_base * (1.0 + 0.06 * (std::f64::consts::TAU * 1.4 * t).sin());
        let phrase_pos = t % 1.25;
        let env = if phrase_pos < 1.02 {
            1.0_f64
                .min(phrase_pos / 0.04)
                .min((1.02 - phrase_pos) / 0.05)
        } else {
            0.0
        };
        let mut glot = 0.0;
        for h in 1..=24 {
            glot -=
                (h as f64).powf(-1.25) * (std::f64::consts::TAU * (h as f64) * (phase - 0.6)).cos();
        }
        *slot = env * 0.18 * glot;
        phase += f0 / sr_f;
        if phase >= 1.0 {
            phase -= 1.0;
        }
    }
    let apply_res = |sig: &mut [f64], f: f64, bw: f64| {
        let r = ((-std::f64::consts::PI * bw) / sr_f).exp();
        let a1 = -2.0 * r * ((std::f64::consts::TAU * f) / sr_f).cos();
        let a2 = r * r;
        let g = 1.0 - r;
        let mut y1 = 0.0;
        let mut y2 = 0.0;
        for v in sig.iter_mut() {
            let y = g * *v - a1 * y1 - a2 * y2;
            y2 = y1;
            y1 = y;
            *v = y;
        }
    };
    apply_res(&mut raw, 620.0, 90.0);
    apply_res(&mut raw, 1480.0, 110.0);
    VoiceSliceInput {
        pcm: raw.into_iter().map(|v| v as f32).collect(),
        sample_rate: sr,
    }
}

fn spectral_centroid(pcm: &[f32], t0: f64, t1: f64, sr: u32) -> f64 {
    let sr_f = sr as f64;
    let i0 = ((t0 * sr_f).floor().max(0.0) as usize).min(pcm.len());
    let i1 = ((t1 * sr_f).ceil().max(0.0) as usize).min(pcm.len());
    let nfft = 512usize;
    let half = (nfft >> 1) + 1;
    let mut acc = vec![0.0; half];
    let mut re = vec![0.0; nfft];
    let mut im = vec![0.0; nfft];
    let mut st = i0;
    while st + nfft <= i1 {
        for i in 0..nfft {
            let w = 0.5 - 0.5 * ((std::f64::consts::TAU * (i as f64)) / ((nfft - 1) as f64)).cos();
            re[i] = (pcm[st + i] as f64) * w;
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im);
        for k in 1..half {
            acc[k] += re[k] * re[k] + im[k] * im[k];
        }
        st += 128;
    }
    let df = sr_f / (nfft as f64);
    let mut num = 0.0;
    let mut den = 0.0;
    for k in 1..half {
        num += (k as f64) * df * acc[k];
        den += acc[k];
    }
    if den > 1e-16 {
        num / den
    } else {
        0.0
    }
}

#[test]
fn gate_1_all_six_voices_modal_vowel_hnr_peak_and_timbre_ordering() {
    let sr = 24000u32;
    for voice in SUPPORTED_VOICES {
        let p = resolve_voice_profile(voice);
        let f0 = (if p.gender == VoiceGender::Female {
            220.0
        } else {
            128.0
        }) * p.f0_scale;
        let rd = (if p.gender == VoiceGender::Female {
            0.95
        } else {
            0.88
        }) + p.rd_offset;
        let base_f = if p.gender == VoiceGender::Female {
            [680.0, 1340.0, 2680.0, 3850.0]
        } else {
            [600.0, 1200.0, 2480.0, 3450.0]
        };
        let f1 = base_f[0] * p.formant_scale[0];
        let f2 = base_f[1] * p.formant_scale[1];
        let f3 = base_f[2] * p.formant_scale[2];
        let f4 = base_f[3] * p.formant_scale[3];

        let mk_knot = |t: f64, f0_k: f64, av_k: f64| SynthesisKnot {
            t,
            f0: Some(f0_k),
            av: Some(av_k),
            rd: Some(rd),
            f1: Some(f1),
            f2: Some(f2),
            f3: Some(f3),
            f4: Some(f4),
            ..Default::default()
        };

        let plan = SynthesisPlan {
            duration: 0.72,
            voice,
            f0_ref: f0,
            vt_scale: 1.0,
            seed: 20261205,
            noise_floor_db: None,
            knots: vec![
                mk_knot(0.0, f0, 0.0),
                mk_knot(0.05, f0, 0.91),
                mk_knot(0.66, f0 * 0.97, 0.89),
                mk_knot(0.72, f0 * 0.95, 0.0),
            ],
            ..Default::default()
        };

        let with_vp = synthesize_from_plan(
            &plan,
            Some(&SynthesizePlanOptions {
                sample_rate: Some(sr),
                oversample: Some(4),
                ..Default::default()
            }),
        );
        let without_vp = synthesize_from_plan(
            &plan,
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
            with_vp.pcm.iter().all(|v| v.is_finite()),
            "{voice}: NaN/Inf detected"
        );
        let peak = with_vp.pcm.iter().fold(0.0_f32, |acc, &v| acc.max(v.abs()));
        assert!(
            peak > 0.25 && peak <= 1.0,
            "{voice}: peak {peak:.4} outside (0.25, 1.0]"
        );

        let (hnr_bb, hnr_lo, hnr_hi) = measure_vowel_core_hnr(&with_vp.pcm, 0.14, 0.56, sr);
        let air_lift_db = measure_air_to_body_ratio_db(&with_vp.pcm, sr)
            - measure_air_to_body_ratio_db(&without_vp.pcm, sr);

        assert!(hnr_bb > 25.0, "{voice}: BB HNR {hnr_bb:.2} dB");
        assert!(hnr_lo > 25.0, "{voice}: Lo HNR {hnr_lo:.2} dB");
        assert!(hnr_hi > 14.0, "{voice}: HF HNR {hnr_hi:.2} dB");
        assert!((2.5..=6.5).contains(&air_lift_db));
    }

    let cardinal_vowels = [
        (
            "a",
            [760.0, 1260.0, 2680.0, 3850.0],
            [680.0, 1120.0, 2480.0, 3450.0],
        ),
        (
            "i",
            [310.0, 2580.0, 3250.0, 4150.0],
            [275.0, 2240.0, 2920.0, 3650.0],
        ),
        (
            "u",
            [340.0, 920.0, 2560.0, 3800.0],
            [305.0, 820.0, 2320.0, 3400.0],
        ),
        (
            "e",
            [480.0, 2180.0, 2920.0, 4000.0],
            [425.0, 1920.0, 2620.0, 3550.0],
        ),
        (
            "o",
            [500.0, 960.0, 2640.0, 3820.0],
            [445.0, 860.0, 2420.0, 3420.0],
        ),
    ];

    for voice in SUPPORTED_VOICES {
        let p = resolve_voice_profile(voice);
        let f0 = (if p.gender == VoiceGender::Female {
            220.0
        } else {
            128.0
        }) * p.f0_scale;
        let rd = (if p.gender == VoiceGender::Female {
            0.95
        } else {
            0.88
        }) + p.rd_offset;
        for (v_name, fem_f, male_f) in cardinal_vowels {
            let base_f = if p.gender == VoiceGender::Female {
                fem_f
            } else {
                male_f
            };
            let base_bw = if p.gender == VoiceGender::Female {
                [82.0, 102.0, 142.0, 210.0]
            } else {
                [74.0, 92.0, 130.0, 192.0]
            };
            let mk_k = |t: f64, f0_k: f64, av_k: f64| SynthesisKnot {
                t,
                f0: Some(f0_k),
                av: Some(av_k),
                rd: Some(rd),
                f1: Some(base_f[0] * p.formant_scale[0]),
                f2: Some(base_f[1] * p.formant_scale[1]),
                f3: Some(base_f[2] * p.formant_scale[2]),
                f4: Some(base_f[3] * p.formant_scale[3]),
                bw1: Some(base_bw[0] * p.bw_scale[0]),
                bw2: Some(base_bw[1] * p.bw_scale[1]),
                bw3: Some(base_bw[2] * p.bw_scale[2]),
                bw4: Some(base_bw[3] * p.bw_scale[3]),
                ..Default::default()
            };
            let out = synthesize_from_plan(
                &SynthesisPlan {
                    duration: 0.56,
                    voice,
                    f0_ref: f0,
                    vt_scale: 1.0,
                    seed: 202612,
                    knots: vec![
                        mk_k(0.0, f0, 0.0),
                        mk_k(0.04, f0, 0.92),
                        mk_k(0.49, f0 * 0.975, 0.9),
                        mk_k(0.56, f0 * 0.95, 0.0),
                    ],
                    ..Default::default()
                },
                Some(&SynthesizePlanOptions {
                    sample_rate: Some(sr),
                    oversample: Some(4),
                    ..Default::default()
                }),
            );
            let (bb, _lo, hi) = measure_vowel_core_hnr(&out.pcm, 0.12, 0.43, sr);
            assert!(
                bb > 25.0 && hi > 14.0,
                "{voice} /{v_name}/ failed HNR gate: BB={bb:.2} dB, HF={hi:.2} dB"
            );
        }
    }
}

#[test]
fn gate_2_frozen_studio_voiceprints_and_realtime_extractor_under_15ms() {
    assert_eq!(VOICE_PRINT_BASE_SR, 24000);
    assert_eq!(VOICE_PRINT_RESIDUAL_LEN, 256);
    assert_eq!(VOICE_PRINT_FIR_TAPS, 64);
    assert!((VOICE_PRINT_GCI_PHASE - 0.6).abs() < 1e-12);

    let all_prints = studio_voice_prints();
    assert_eq!(all_prints.len(), 6);

    for (voice, vp_ref) in all_prints {
        let vp = get_studio_voice_print(*voice);
        assert_eq!(vp.id, voice.as_str());
        assert_eq!(vp.sample_rate, 24000);
        assert_eq!(vp.glottal_residual256.len(), 256);
        assert_eq!(vp.cavity_fir64.len(), 64);
        assert_eq!(vp.glottal_residual256, vp_ref.glottal_residual256);
        assert_eq!(vp.cavity_fir64, vp_ref.cavity_fir64);

        let mut mean = 0.0;
        let mut sq = 0.0;
        let mut min_val = f64::INFINITY;
        let mut min_idx = 0usize;
        for (k, &v) in vp.glottal_residual256.iter().enumerate() {
            let vf = v as f64;
            mean += vf;
            sq += vf * vf;
            if vf < min_val {
                min_val = vf;
                min_idx = k;
            }
        }
        mean /= 256.0;
        let rms = (sq / 256.0).sqrt();
        assert!(mean.abs() < 1e-5, "{voice}: residual mean={mean}");
        assert!((rms - 1.0).abs() < 1e-4, "{voice}: residual rms={rms}");
        assert!(min_idx == 153 || min_idx == 154);

        for h in [0usize, 1, 2, 29, 30, 32, 48] {
            let mut re = 0.0;
            let mut im = 0.0;
            for (k, &v) in vp.glottal_residual256.iter().enumerate() {
                let ang = (std::f64::consts::TAU * ((h * k) as f64)) / 256.0;
                re += (v as f64) * ang.cos();
                im -= (v as f64) * ang.sin();
            }
            assert!(re.hypot(im) / 128.0 < 1e-4);
        }

        let max_tail = vp.cavity_fir64[1..]
            .iter()
            .fold(0.0_f32, |a, &v| a.max(v.abs()));
        assert!(vp.cavity_fir64[0] > 1.1 && vp.cavity_fir64[0] > max_tail * 3.5);
        assert!(eval_fir_band_mean_db(&vp.cavity_fir64, 24000, 150.0, 1200.0).abs() < 0.2);
        let air_db = eval_fir_band_mean_db(&vp.cavity_fir64, 24000, 4200.0, 8200.0);
        assert!((1.8..=4.2).contains(&air_db));
    }

    let warmup = make_synthetic_speech_slice(24000, 2.0, 190.0);
    let no_cache_opts = ExtractVoicePrintOptions {
        use_cache: Some(false),
        ..Default::default()
    };
    let _ = extract_voice_print(&warmup.pcm, warmup.sample_rate, Some(&no_cache_opts));

    for (name, f0_src) in [("synth_female_5s", 205.0), ("synth_male_5s", 112.0)] {
        let slice = make_synthetic_speech_slice(24000, 5.0, f0_src);
        assert_eq!(slice.pcm.len(), 120_000);

        let opts = ExtractVoicePrintOptions {
            id: Some(name.to_string()),
            use_cache: Some(false),
            ..Default::default()
        };

        let mut best_ms = f64::INFINITY;
        let mut vp = None;
        for _ in 0..5 {
            let t0 = Instant::now();
            let res = extract_voice_print(&slice.pcm, slice.sample_rate, Some(&opts));
            let dt_ms = t0.elapsed().as_secs_f64() * 1000.0;
            if dt_ms < best_ms {
                best_ms = dt_ms;
            }
            vp = Some(res);
        }
        let vp = vp.unwrap();
        let lo_err_db =
            eval_fir_band_mean_db(&vp.cavity_fir64, vp.sample_rate, 150.0, 1200.0).abs();

        assert!(best_ms < 15.0, "{name}: took {best_ms:.3} ms");
        assert_eq!(vp.glottal_residual256.len(), 256);
        assert_eq!(vp.cavity_fir64.len(), 64);
        assert!((f0_src * 0.90..=f0_src * 1.10).contains(&vp.f0_median_hz));

        let mean: f64 = vp
            .glottal_residual256
            .iter()
            .map(|&v| v as f64)
            .sum::<f64>()
            / 256.0;
        let rms: f64 = (vp
            .glottal_residual256
            .iter()
            .map(|&v| (v as f64).powi(2))
            .sum::<f64>()
            / 256.0)
            .sqrt();
        let min_idx = vp
            .glottal_residual256
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;

        assert!(mean.abs() < 1e-5);
        assert!((rms - 1.0).abs() < 1e-4);
        assert!(min_idx == 153 || min_idx == 154);
        assert!(vp.cavity_fir64[0] > 1.05);
        assert!(lo_err_db < 0.4);
    }

    let base_fir = &get_studio_voice_print(PhoneticsVoice::Female).cavity_fir64;
    assert_eq!(
        adapt_cavity_fir_to_sample_rate(base_fir, 24000, 24000),
        *base_fir
    );
    let ref_5k_db = eval_fir_db(base_fir, 24000, 5000.0);
    for sr in [16000u32, 44100, 48000] {
        let adapted = adapt_cavity_fir_to_sample_rate(base_fir, 24000, sr);
        assert_eq!(adapted.len(), 64);
        assert!(adapted[0] > 1.02);
        assert!(eval_fir_band_mean_db(&adapted, sr, 150.0, 1200.0).abs() < 0.4);
        assert!((eval_fir_db(&adapted, sr, 5000.0) - ref_5k_db).abs() < 0.9);
    }

    assert!(resolve_voice_print(
        PhoneticsVoice::Female,
        Some(&VoicePrintSetting::Disabled(false)),
        None
    )
    .is_none());
    let builtin_vp = get_studio_voice_print(PhoneticsVoice::Female);
    let builtin_adapt = adapt_voice_print_compile_overrides(
        Some(PhoneticsVoice::Female),
        None,
        None,
        Some(&VoicePrintSetting::Custom(builtin_vp)),
        None,
    );
    assert!(builtin_adapt.f0_scale.is_none());
    assert!(builtin_adapt.vt_scale.is_none());

    let male_slice = make_synthetic_speech_slice(24000, 2.0, 106.0);
    let auto_male = adapt_voice_print_compile_overrides(None, None, None, None, Some(&male_slice));
    assert_eq!(auto_male.voice, Some(PhoneticsVoice::Male));
    assert!((0.74..0.86).contains(&auto_male.f0_scale.unwrap()));
    assert!((1.03..1.10).contains(&auto_male.vt_scale.unwrap()));
}

#[test]
fn gate_3_singing_flutter_continuity_safety_and_over_40x_realtime_throughput() {
    let sr = 24000u32;

    let mk_steady = |t: f64, av: f64| SynthesisKnot {
        t,
        f0: Some(220.0),
        av: Some(av),
        f1: Some(600.0),
        f2: Some(1450.0),
        f3: Some(2650.0),
        f4: Some(3800.0),
        ..Default::default()
    };
    let steady_plan = SynthesisPlan {
        duration: 1.2,
        voice: PhoneticsVoice::Female,
        f0_ref: 220.0,
        vt_scale: 1.0,
        seed: 99,
        knots: vec![
            mk_steady(0.0, 0.0),
            mk_steady(0.05, 0.9),
            mk_steady(1.15, 0.9),
            mk_steady(1.2, 0.0),
        ],
        ..Default::default()
    };
    let speech_steady = synthesize_from_plan(
        &steady_plan,
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            is_singing: Some(false),
            ..Default::default()
        }),
    );
    let singing_steady = synthesize_from_plan(
        &steady_plan,
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            is_singing: Some(true),
            ..Default::default()
        }),
    );

    let pitch_spread_cents = |pcm: &[f32]| -> f64 {
        let mut f0s = Vec::new();
        let w = 640usize;
        let mut st = (0.18 * (sr as f64)).round() as usize;
        let end = (1.05 * (sr as f64)).round() as usize;
        while st + w + 160 < end {
            let eval_r = |tau: usize| -> f64 {
                let mut dot = 0.0;
                let mut e0 = 0.0;
                let mut et = 0.0;
                for i in 0..w {
                    let a = pcm[st + i] as f64;
                    let b = pcm[st + i + tau] as f64;
                    dot += a * b;
                    e0 += a * a;
                    et += b * b;
                }
                dot / (e0 * et).sqrt()
            };
            let mut best_t = 109usize;
            let mut best_r = -1.0;
            for tau in 104..=115 {
                let r = eval_r(tau);
                if r > best_r {
                    best_r = r;
                    best_t = tau;
                }
            }
            let y0 = eval_r(best_t - 1);
            let y1 = best_r;
            let y2 = eval_r(best_t + 1);
            let t_sub = (best_t as f64) + (y2 - y0) / (2.0 * (2.0 * y1 - y2 - y0));
            f0s.push(1200.0 * (((sr as f64) / t_sub) / 220.0).log2());
            st += 480;
        }
        let min_c = f0s.iter().copied().fold(f64::INFINITY, f64::min);
        let max_c = f0s.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        max_c - min_c
    };

    let speech_span = pitch_spread_cents(&speech_steady.pcm);
    let sing_span = pitch_spread_cents(&singing_steady.pcm);
    assert!(speech_span > sing_span * 1.8 && speech_span >= 2.2 && sing_span <= 2.6);

    assert!(!DEFAULT_PRINCIPLES.unvoiced_post_mix);
    assert!(!DEFAULT_PRINCIPLES.all_pass_phase);

    let n_g = 6000usize;
    let f0_arr = vec![200.0; n_g];
    let mut av_arr = vec![0.0; n_g];
    for slot in &mut av_arr[1200..4800] {
        *slot = 0.9;
    }
    let rd_arr = vec![0.95; n_g];
    let g_out = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_arr,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 200.0,
        sr,
        oversample: 4,
        seed: 202604,
        voice_print: None,
        is_singing: false,
    });
    assert_eq!(g_out.period_boundary[10], 1);
    let voiced_bounds: Vec<usize> = (1680..4320)
        .filter(|&i| g_out.period_boundary[i] != 0)
        .collect();
    assert!((18..=26).contains(&voiced_bounds.len()));

    let dc_in = vec![1.0; 2000];
    let mut dc_out = vec![0.0; 2000];
    run_klatt_tilt_filter(&dc_in, ParamTrack::Const(9.5), 24000.0, &mut dc_out, None);
    assert!((dc_out[1999] - 1.0).abs() < 1e-6);

    let sig_in: Vec<f64> = (0..1024)
        .map(|i| (0.17 * (i as f64)).sin() + 0.4 * (0.63 * (i as f64)).cos())
        .collect();
    let mut pz_out = vec![0.0; 1024];
    let mut pz_scratch = vec![0.0; 1024];
    run_pole_zero_branch(
        &sig_in,
        ParamTrack::Const(500.0),
        ParamTrack::Const(132.0),
        ParamTrack::Const(500.0),
        ParamTrack::Const(132.0),
        24000.0,
        Some(&mut pz_scratch),
        &mut pz_out,
        Some(&g_out.period_boundary[..1024]),
    );
    let max_pz_err = sig_in
        .iter()
        .zip(pz_out.iter())
        .fold(0.0_f64, |m, (a, b)| m.max((a - b).abs()));
    assert!(max_pz_err < 1e-9);

    let mut excite = vec![0.0; 1200];
    for i in 0..600 {
        excite[i] = ((std::f64::consts::TAU * 1800.0 * (i as f64)) / 24000.0).sin();
    }
    let f_drop: Vec<f64> = (0..1200)
        .map(|i| if i < 600 { 1800.0 } else { 420.0 })
        .collect();
    let pb_all = vec![1u8; 1200];
    let mut res_out = vec![0.0; 1200];
    run_normal_form_resonator(
        &excite,
        ParamTrack::Slice(&f_drop),
        ParamTrack::Const(80.0),
        24000.0,
        &mut res_out,
        None,
        None,
        0.0,
        Some(&pb_all),
    );
    let pre_peak = res_out[300..600]
        .iter()
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    let post_peak = res_out[602..900]
        .iter()
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    assert!(post_peak < pre_peak * 0.85);

    let impulse = {
        let mut v = vec![0.0; 256];
        v[0] = 1.0;
        v
    };
    #[allow(clippy::approx_constant)]
    for cf in [
        biquad_coeffs_bpf(1200.0, 24000.0, 2.0),
        biquad_coeffs_notch(1200.0, 24000.0, 2.0),
        biquad_coeffs_low_shelf(250.0, 24000.0, 3.0, 0.7071),
        biquad_coeffs_allpass(800.0, 24000.0, 0.7071),
    ] {
        let y = run_biquad(&impulse, cf);
        assert!(y.iter().all(|v| v.is_finite()));
    }

    let make_cv_plan = |f1: f64, f2: f64, f3: f64, f4: f64| -> SynthesisPlan {
        let mk = |t: f64, f0: f64, av: f64, ah: f64| SynthesisKnot {
            t,
            f0: Some(f0),
            av: Some(av),
            ah: Some(ah),
            f1: Some(f1),
            f2: Some(f2),
            f3: Some(f3),
            f4: Some(f4),
            ..Default::default()
        };
        SynthesisPlan {
            duration: 0.34,
            voice: PhoneticsVoice::Female,
            f0_ref: 220.0,
            vt_scale: 1.0,
            seed: 101,
            knots: vec![
                mk(0.0, 220.0, 0.0, 0.0),
                mk(0.05, 220.0, 0.0, 0.36),
                mk(0.13, 220.0, 0.0, 0.36),
                mk(0.16, 220.0, 0.9, 0.0),
                mk(0.30, 215.0, 0.88, 0.0),
                mk(0.34, 212.0, 0.0, 0.0),
            ],
            landmarks: vec![0.15],
            stop_closures: vec![StopClosureInterval {
                start: 0.01,
                end: 0.045,
                ..Default::default()
            }],
            consonants: vec![
                ConsonantDescriptor {
                    kind: Some("burst".to_string()),
                    start: 0.043,
                    end: 0.053,
                    bp_low: Some(1100.0),
                    bp_high: Some(6800.0),
                    peak1: Some(2400.0),
                    peak2: Some(4600.0),
                    amp_rel: Some(0.28),
                    burst_peak_mul: Some(1.15),
                    ..Default::default()
                },
                ConsonantDescriptor {
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(true),
                    start: 0.055,
                    end: 0.135,
                    bp_low: Some(1500.0),
                    bp_high: Some(7800.0),
                    peak1: Some(3100.0),
                    peak2: Some(5200.0),
                    amp_rel: Some(0.18),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    };

    let out_i = synthesize_from_plan(
        &make_cv_plan(310.0, 2650.0, 3320.0, 4180.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let out_u = synthesize_from_plan(
        &make_cv_plan(330.0, 880.0, 2420.0, 3720.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let cent_i = spectral_centroid(&out_i.pcm, 0.06, 0.13, sr);
    let cent_u = spectral_centroid(&out_u.pcm, 0.06, 0.13, sr);
    assert!(cent_i > cent_u + 160.0);
    let burst_peak = out_i.pcm
        [((0.043 * 24000.0) as usize)..((0.053_f64 * 24000.0).ceil() as usize)]
        .iter()
        .fold(0.0_f32, |m, v| m.max(v.abs()));
    assert!(burst_peak > 0.04);

    let guarded = synthesize_from_plan(
        &SynthesisPlan {
            duration: 999.0,
            voice: PhoneticsVoice::Male,
            f0_ref: -10.0,
            vt_scale: f64::NAN,
            seed: 1,
            noise_floor_db: Some(f64::NAN),
            knots: vec![SynthesisKnot {
                t: 0.0,
                f0: Some(f64::NAN),
                av: Some(0.8),
                rd: Some(f64::NAN),
                f1: Some(f64::NAN),
                f2: Some(1500.0),
                f3: Some(2600.0),
                f4: Some(3800.0),
                ..Default::default()
            }],
            ..Default::default()
        },
        Some(&SynthesizePlanOptions {
            sample_rate: Some(16000),
            ..Default::default()
        }),
    );
    assert_eq!(guarded.duration, MAX_SYNTH_DURATION_SEC);
    assert!(guarded.pcm.iter().all(|v| v.is_finite()));

    let mut sig_lvl = vec![0.0; 24000];
    let mut av_lvl = vec![0.0; 24000];
    for i in 0..24000 {
        let t = (i as f64) / 24000.0;
        let env = if t < 0.45 {
            0.08
        } else if t > 0.55 {
            0.025
        } else {
            0.0
        };
        av_lvl[i] = if env > 0.0 { 0.85 } else { 0.0 };
        sig_lvl[i] = env * ((std::f64::consts::TAU * 220.0 * (i as f64)) / 24000.0).sin();
    }
    let orig_lvl = sig_lvl.clone();
    let mut sa = vec![0.0; 24000];
    let mut sb = vec![0.0; 24000];
    apply_frame_rms_leveling(&mut sig_lvl, 24000, &mut sa, &mut sb, Some(&av_lvl));
    let g_loud = sig_lvl[4800] / orig_lvl[4800];
    let g_quiet = sig_lvl[18000] / orig_lvl[18000];
    assert!((20.0 * (g_loud / g_quiet).log10()).abs() < 0.01);

    let mut bench_knots = Vec::new();
    let mut bench_landmarks = Vec::new();
    let mut bench_closures = Vec::new();
    let mut bench_consonants = Vec::new();
    let total_dur = 8.4;
    let num_syl = 28usize;
    for s in 0..num_syl {
        let t0 = 0.08 + (s as f64) * 0.29;
        if s % 7 == 6 {
            bench_knots.push(SynthesisKnot {
                t: t0,
                f0: Some(210.0),
                av: Some(0.0),
                f1: Some(500.0),
                f2: Some(1500.0),
                f3: Some(2600.0),
                f4: Some(3800.0),
                ..Default::default()
            });
            continue;
        }
        bench_landmarks.push(t0 + 0.055);
        if s % 3 == 0 {
            bench_closures.push(StopClosureInterval {
                start: t0 + 0.005,
                end: t0 + 0.042,
                ..Default::default()
            });
            bench_consonants.push(ConsonantDescriptor {
                kind: Some("burst".to_string()),
                start: t0 + 0.040,
                end: t0 + 0.052,
                bp_low: Some(1400.0),
                bp_high: Some(7200.0),
                peak1: Some(2800.0),
                peak2: Some(5100.0),
                amp_rel: Some(0.24),
                burst_peak_mul: Some(1.1),
                ..Default::default()
            });
        } else if s % 3 == 1 {
            bench_consonants.push(ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                use_jet_model: Some(true),
                start: t0,
                end: t0 + 0.065,
                bp_low: Some(2400.0),
                bp_high: Some(8800.0),
                peak1: Some(4600.0),
                peak2: Some(6800.0),
                amp_rel: Some(0.16),
                ..Default::default()
            });
        }
        let f0_s = 225.0 - 4.0 * ((s % 7) as f64);
        let f1_s = if s % 2 == 0 { 710.0 } else { 360.0 };
        let f2_s = if s % 2 == 0 { 1280.0 } else { 2380.0 };
        let w_nas = if s % 4 == 2 { Some(0.65) } else { Some(0.0) };
        let w_lat = if s % 5 == 3 { Some(0.55) } else { Some(0.0) };
        bench_knots.push(SynthesisKnot {
            t: t0 + 0.045,
            f0: Some(f0_s * 1.04),
            av: Some(0.0),
            ah: Some(if s % 3 == 0 { 0.22 } else { 0.0 }),
            w_nas,
            w_lat,
            f1: Some(f1_s * 0.85),
            f2: Some(f2_s),
            f3: Some(2720.0),
            f4: Some(3880.0),
            ..Default::default()
        });
        bench_knots.push(SynthesisKnot {
            t: t0 + 0.085,
            f0: Some(f0_s),
            av: Some(0.92),
            ah: Some(0.0),
            w_nas,
            w_lat,
            f1: Some(f1_s),
            f2: Some(f2_s),
            f3: Some(2720.0),
            f4: Some(3880.0),
            ..Default::default()
        });
        bench_knots.push(SynthesisKnot {
            t: t0 + 0.235,
            f0: Some(f0_s * 0.93),
            av: Some(0.86),
            w_nas: Some(0.0),
            w_lat: Some(0.0),
            f1: Some(f1_s * 0.94),
            f2: Some(f2_s * 0.96),
            f3: Some(2680.0),
            f4: Some(3840.0),
            ..Default::default()
        });
        bench_knots.push(SynthesisKnot {
            t: t0 + 0.275,
            f0: Some(f0_s * 0.90),
            av: Some(0.0),
            f1: Some(500.0),
            f2: Some(1500.0),
            f3: Some(2600.0),
            f4: Some(3800.0),
            ..Default::default()
        });
    }

    let bench_plan = SynthesisPlan {
        duration: total_dur,
        voice: PhoneticsVoice::Female,
        f0_ref: 220.0,
        vt_scale: 1.0,
        seed: 20261205,
        knots: bench_knots,
        landmarks: bench_landmarks,
        stop_closures: bench_closures,
        consonants: bench_consonants,
        ..Default::default()
    };
    let bench_opts = SynthesizePlanOptions {
        sample_rate: Some(24000),
        oversample: Some(4),
        ..Default::default()
    };

    let _ = synthesize_from_plan(&bench_plan, Some(&bench_opts));
    let mut best_sec = f64::INFINITY;
    let mut audio_dur = 0.0;
    for _ in 0..5 {
        let t0 = Instant::now();
        let out = synthesize_from_plan(&bench_plan, Some(&bench_opts));
        let dt = t0.elapsed().as_secs_f64();
        audio_dur = out.duration;
        if dt < best_sec {
            best_sec = dt;
        }
        assert!(out.pcm.iter().all(|v| v.is_finite()));
    }
    let x_realtime = audio_dur / best_sec;
    assert!(x_realtime > 40.0, "got {x_realtime:.1}x realtime");
}

#[test]
fn gate_4_anti_vocoder_mechanics_affricates_ambient_and_persona_ordering() {
    let sr = 24000u32;
    let f0_ref = 210.0;
    let mk_glide = |t: f64, f0: f64, av: f64| SynthesisKnot {
        t,
        f0: Some(f0),
        av: Some(av),
        f1: Some(520.0),
        f2: Some(1580.0),
        f3: Some(2720.0),
        f4: Some(3880.0),
        ..Default::default()
    };
    let glide_out = synthesize_from_plan(
        &SynthesisPlan {
            duration: 0.64,
            voice: PhoneticsVoice::Female,
            f0_ref,
            vt_scale: 1.0,
            seed: 101,
            knots: vec![
                mk_glide(0.0, f0_ref * 0.78, 0.0),
                mk_glide(0.06, f0_ref * 0.78, 0.9),
                mk_glide(0.56, f0_ref * 1.32, 0.9),
                mk_glide(0.64, f0_ref * 1.32, 0.0),
            ],
            ..Default::default()
        },
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            oversample: Some(4),
            ..Default::default()
        }),
    );
    let idx_lo = (0.14_f64 / 0.005).round() as usize;
    let idx_hi = (0.52_f64 / 0.005).round() as usize;
    let rel_f1 = (glide_out.curves.f1[idx_hi] - glide_out.curves.f1[idx_lo]) / 520.0;
    let rel_f2 = (glide_out.curves.f2[idx_hi] - glide_out.curves.f2[idx_lo]) / 1580.0;
    let rel_f3 = (glide_out.curves.f3[idx_hi] - glide_out.curves.f3[idx_lo]) / 2720.0;
    assert!(rel_f1 > 0.008 && rel_f1 < 0.044);
    assert!(rel_f2 > 0.005 && rel_f2 < rel_f1);
    assert!((rel_f2 - rel_f3).abs() < 0.003);

    let slap_out = synthesize_from_plan(
        &SynthesisPlan {
            duration: 0.26,
            voice: PhoneticsVoice::Female,
            f0_ref: 220.0,
            vt_scale: 1.0,
            seed: 77,
            knots: vec![
                SynthesisKnot {
                    t: 0.0,
                    f0: Some(220.0),
                    av: Some(0.0),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.08,
                    f0: Some(220.0),
                    av: Some(0.0),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.10,
                    f0: Some(220.0),
                    av: Some(0.9),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.16,
                    f0: Some(220.0),
                    av: Some(0.9),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.165,
                    f0: Some(220.0),
                    av: Some(0.0),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.26,
                    f0: Some(220.0),
                    av: Some(0.0),
                    f1: Some(500.0),
                    f2: Some(1500.0),
                    f3: Some(2500.0),
                    f4: Some(3800.0),
                    ..Default::default()
                },
            ],
            landmarks: vec![0.09, 0.162],
            consonants: vec![ConsonantDescriptor {
                kind: Some("burst".to_string()),
                start: 0.02,
                end: 0.026,
                bp_low: Some(1600.0),
                bp_high: Some(7200.0),
                peak1: Some(3400.0),
                peak2: Some(5400.0),
                amp_rel: Some(0.35),
                burst_peak_mul: Some(1.4),
                ..Default::default()
            }],
            ..Default::default()
        },
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let main_burst = slap_out.pcm[480..720]
        .iter()
        .fold(0.0_f32, |m, v| m.max(v.abs()));
    let slap_peak = slap_out.pcm[864..1104]
        .iter()
        .fold(0.0_f32, |m, v| m.max(v.abs()));
    assert!(slap_peak < main_burst * 0.003);

    let make_amb_plan = |nf: f64| SynthesisPlan {
        duration: 0.42,
        voice: PhoneticsVoice::Female,
        f0_ref: 220.0,
        vt_scale: 1.0,
        seed: 42,
        noise_floor_db: Some(nf),
        knots: vec![
            SynthesisKnot {
                t: 0.0,
                f0: Some(220.0),
                av: Some(0.0),
                f1: Some(680.0),
                f2: Some(1280.0),
                f3: Some(2680.0),
                f4: Some(3820.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.08,
                f0: Some(220.0),
                av: Some(0.0),
                f1: Some(680.0),
                f2: Some(1280.0),
                f3: Some(2680.0),
                f4: Some(3820.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.12,
                f0: Some(220.0),
                av: Some(0.92),
                f1: Some(680.0),
                f2: Some(1280.0),
                f3: Some(2680.0),
                f4: Some(3820.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.36,
                f0: Some(175.0),
                av: Some(0.75),
                creak: Some(0.35),
                f1: Some(680.0),
                f2: Some(1280.0),
                f3: Some(2680.0),
                f4: Some(3820.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.42,
                f0: Some(168.0),
                av: Some(0.0),
                f1: Some(680.0),
                f2: Some(1280.0),
                f3: Some(2680.0),
                f4: Some(3820.0),
                ..Default::default()
            },
        ],
        consonants: vec![
            ConsonantDescriptor {
                kind: Some("affricate".to_string()),
                manner: Some("affricate_asp".to_string()),
                use_jet_model: Some(true),
                start: 0.04,
                end: 0.095,
                bp_low: Some(2200.0),
                bp_high: Some(8600.0),
                peak1: Some(3800.0),
                peak1_end: Some(3200.0),
                peak2: Some(5800.0),
                peak2_end: Some(5100.0),
                zero_hz: Some(1900.0),
                soft_lp_hz: Some(9200.0),
                amp_rel: Some(0.20),
                ..Default::default()
            },
            ConsonantDescriptor {
                kind: Some("affricate".to_string()),
                use_jet_model: Some(false),
                start: 0.37,
                end: 0.41,
                bp_low: Some(1500.0),
                bp_high: Some(7000.0),
                peak1: Some(2900.0),
                peak2: Some(4900.0),
                zero_hz: Some(1400.0),
                amp_rel: Some(0.15),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let s_quiet = synthesize_from_plan(
        &make_amb_plan(-48.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let s_amb = synthesize_from_plan(
        &make_amb_plan(-33.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let rms_head = |pcm: &[f32]| -> f64 {
        let sil_n = 720usize;
        let sq: f64 = pcm[..sil_n].iter().map(|&v| (v as f64).powi(2)).sum();
        (sq / (sil_n as f64)).sqrt()
    };
    let diff_db = 20.0 * (rms_head(&s_amb.pcm) / rms_head(&s_quiet.pcm).max(1e-12)).log10();
    assert!(diff_db > 10.0);
}

#[test]
fn test_p1_full_ipa_dsp_primitives() {
    let sr = 24000u32;

    // 1. Widened LF Rd [0.35, 3.0] produces valid finite cycle params
    let lf_stiff = klatt_dsp::solve_lf_cycle_params(0.38);
    let lf_breathy = klatt_dsp::solve_lf_cycle_params(2.85);
    assert!(lf_stiff.te < lf_breathy.te);
    assert!(lf_stiff.ta < lf_breathy.ta);

    // 2. Breathy_ah bypasses modal adduct_gate and injects real breathiness
    let make_vowel = |breathy_ah: Option<f64>, rd: f64, creak: f64| SynthesisPlan {
        duration: 0.30,
        voice: PhoneticsVoice::Female,
        f0_ref: 210.0,
        vt_scale: 1.0,
        seed: 42,
        knots: vec![
            SynthesisKnot {
                t: 0.0,
                f0: Some(210.0),
                av: Some(0.0),
                rd: Some(rd),
                f1: Some(800.0),
                f2: Some(1400.0),
                f3: Some(2900.0),
                f4: Some(4000.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.04,
                f0: Some(210.0),
                av: Some(0.86),
                rd: Some(rd),
                breathy_ah,
                creak: Some(creak),
                creak_irregularity: if creak > 0.0 { Some(0.6) } else { None },
                subharmonic_mix: if creak > 0.0 { Some(0.5) } else { None },
                f1: Some(800.0),
                f2: Some(1400.0),
                f3: Some(2900.0),
                f4: Some(4000.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.26,
                f0: Some(205.0),
                av: Some(0.84),
                rd: Some(rd),
                breathy_ah,
                creak: Some(creak),
                creak_irregularity: if creak > 0.0 { Some(0.6) } else { None },
                subharmonic_mix: if creak > 0.0 { Some(0.5) } else { None },
                f1: Some(800.0),
                f2: Some(1400.0),
                f3: Some(2900.0),
                f4: Some(4000.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.30,
                f0: Some(200.0),
                av: Some(0.0),
                rd: Some(rd),
                f1: Some(800.0),
                f2: Some(1400.0),
                f3: Some(2900.0),
                f4: Some(4000.0),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let modal_out = synthesize_from_plan(
        &make_vowel(None, 0.95, 0.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let breathy_out = synthesize_from_plan(
        &make_vowel(Some(0.45), 1.75, 0.0),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    let creaky_out = synthesize_from_plan(
        &make_vowel(None, 0.72, 0.55),
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    assert!(modal_out.pcm.iter().all(|v| v.is_finite()));
    assert!(breathy_out.pcm.iter().all(|v| v.is_finite()));
    assert!(creaky_out.pcm.iter().all(|v| v.is_finite()));
    assert!(modal_out.pcm != breathy_out.pcm);
    assert!(modal_out.pcm != creaky_out.pcm);

    // 3. Fast tap closure mask honors custom fade_in_ms/fade_out_ms/atten_db
    let fast_att = klatt_dsp::build_closure_atten_db(
        &[StopClosureInterval {
            start: 0.050,
            end: 0.060,
            fade_in_ms: Some(1.5),
            fade_out_ms: Some(1.5),
            atten_db: Some(-24.0),
        }],
        (0.12 * sr as f64) as usize,
        sr,
    );
    let mid_idx = (0.055 * sr as f64) as usize;
    assert!((fast_att[mid_idx] - (-24.0)).abs() < 1e-6);

    // 4. Direct nasal/lateral pole-zero + click/ejective/implosive + trill AM + peak3
    let exotic_plan = SynthesisPlan {
        duration: 0.45,
        voice: PhoneticsVoice::Female,
        f0_ref: 215.0,
        vt_scale: 1.0,
        seed: 77,
        knots: vec![
            SynthesisKnot {
                t: 0.0,
                f0: Some(215.0),
                av: Some(0.0),
                f1: Some(500.0),
                f2: Some(1500.0),
                f3: Some(2700.0),
                f4: Some(3900.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.08,
                f0: Some(215.0),
                av: Some(0.84),
                w_nas: Some(0.45),
                nas_zero_hz: Some(1050.0),
                nas_pole_hz: Some(290.0),
                nas_zero_direct: Some(true),
                nas_pole2_hz: Some(1150.0),
                nas_zero2_hz: Some(1800.0),
                w_lat: Some(0.5),
                lat_zero_hz: Some(1650.0),
                lat_pole_hz: Some(2450.0),
                f1: Some(640.0),
                f2: Some(1150.0),
                f3: Some(2680.0),
                f4: Some(3920.0),
                f5: Some(4850.0),
                bw5: Some(320.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.40,
                f0: Some(200.0),
                av: Some(0.80),
                f1: Some(640.0),
                f2: Some(1150.0),
                f3: Some(2680.0),
                f4: Some(3920.0),
                ..Default::default()
            },
            SynthesisKnot {
                t: 0.45,
                f0: Some(195.0),
                av: Some(0.0),
                f1: Some(640.0),
                f2: Some(1150.0),
                f3: Some(2680.0),
                f4: Some(3920.0),
                ..Default::default()
            },
        ],
        stop_closures: vec![StopClosureInterval {
            start: 0.01,
            end: 0.05,
            ..Default::default()
        }],
        consonants: vec![
            ConsonantDescriptor {
                kind: Some("burst".to_string()),
                transient_mode: Some("click".to_string()),
                start: 0.050,
                end: 0.060,
                bp_low: Some(800.0),
                bp_high: Some(7200.0),
                peak1: Some(2200.0),
                peak2: Some(4200.0),
                peak3: Some(6200.0),
                w3: Some(0.24),
                burst_peak_mul: Some(4.8),
                amp_rel: Some(0.62),
                ..Default::default()
            },
            ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                start: 0.20,
                end: 0.30,
                bp_low: Some(650.0),
                bp_high: Some(3800.0),
                peak1: Some(1150.0),
                peak2: Some(2400.0),
                peak3: Some(3400.0),
                trill_mod_hz: Some(28.0),
                trill_mod_depth: Some(0.55),
                amp_rel: Some(0.14),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let ex_out = synthesize_from_plan(
        &exotic_plan,
        Some(&SynthesizePlanOptions {
            sample_rate: Some(sr),
            ..Default::default()
        }),
    );
    assert!(ex_out.pcm.iter().all(|v| v.is_finite()));
    let click_peak = ex_out.pcm[(0.048 * sr as f64) as usize..(0.068 * sr as f64) as usize]
        .iter()
        .fold(0.0_f32, |a, &b| a.max(b.abs()));
    assert!(click_peak > 0.25, "click peak too weak: {click_peak}");
}

#[test]
fn test_zero_sweep_nasal_pole_zero_and_organic_human_clicks() {
    use klatt_dsp::{run_weighted_direct_pole_zero_in_place, synthesize_consonant_track};

    let sr = 24000.0_f64;
    let n = (0.24 * sr) as usize;

    // 1. Zero-sweep verification: ramp w: 0 -> 1 -> 0 with pole=270Hz, zero=3800Hz (/ŋ/).
    // A 1000 Hz sinusoid sits right between 270 Hz and 3800 Hz: with the old pole-sweeping bug,
    // the pole swept right over 1000 Hz causing a huge springy +12..14 dB gain spike.
    // With zero-sweep fixed-frequency dual-section cascade, 1000 Hz gain stays completely flat!
    let mut sig = vec![0.0_f64; n];
    let mut w = vec![0.0_f64; n];
    for i in 0..n {
        let t = (i as f64) / sr;
        sig[i] = (std::f64::consts::TAU * 1000.0 * t).sin();
        w[i] = if t < 0.04 {
            0.0
        } else if t < 0.12 {
            (t - 0.04) / 0.08
        } else if t < 0.20 {
            1.0 - (t - 0.12) / 0.08
        } else {
            0.0
        };
    }
    run_weighted_direct_pole_zero_in_place(
        &mut sig,
        &w,
        ParamTrack::Const(270.0),
        ParamTrack::Const(98.0),
        ParamTrack::Const(3800.0),
        ParamTrack::Const(142.0),
        0.0,
        sr,
        None,
    );
    let max_abs_mid = sig.iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
    let max_gain_db = 20.0 * max_abs_mid.max(1e-9).log10();
    assert!(
        max_gain_db < 1.5,
        "Nasal pole swept across 1000 Hz! Peak gain during w ramp = {max_gain_db:.2} dB (expected < 1.5 dB)"
    );

    // 2. Organic damped-cavity clicks: all 5 IPA click places have high natural crest,
    // short decay tau <= 3.2 ms, tonal low flatness on abrupt clicks (ʘ, ǃ, ǂ), and place separation.
    struct ClickSpec {
        name: &'static str,
        p1: f64,
        p2: f64,
        p3: f64,
        bw1: f64,
        bw2: f64,
        bw3: f64,
        w1: f64,
        w2: f64,
        w3: f64,
        affricated: bool,
        soft_lp: f64,
    }
    let clicks = [
        ClickSpec {
            name: "ʘ",
            p1: 1080.0,
            p2: 2520.0,
            p3: 3500.0,
            bw1: 190.0,
            bw2: 520.0,
            bw3: 820.0,
            w1: 0.72,
            w2: 0.18,
            w3: 0.12,
            affricated: false,
            soft_lp: 4500.0,
        },
        ClickSpec {
            name: "ǀ",
            p1: 1650.0,
            p2: 4620.0,
            p3: 2420.0,
            bw1: 340.0,
            bw2: 780.0,
            bw3: 520.0,
            w1: 0.34,
            w2: 0.44,
            w3: 0.28,
            affricated: true,
            soft_lp: 8400.0,
        },
        ClickSpec {
            name: "ǃ",
            p1: 1360.0,
            p2: 1920.0,
            p3: 3150.0,
            bw1: 155.0,
            bw2: 260.0,
            bw3: 620.0,
            w1: 0.72,
            w2: 0.26,
            w3: 0.10,
            affricated: false,
            soft_lp: 4600.0,
        },
        ClickSpec {
            name: "ǂ",
            p1: 1520.0,
            p2: 2620.0,
            p3: 4250.0,
            bw1: 175.0,
            bw2: 340.0,
            bw3: 720.0,
            w1: 0.62,
            w2: 0.32,
            w3: 0.16,
            affricated: false,
            soft_lp: 6200.0,
        },
        ClickSpec {
            name: "ǁ",
            p1: 3680.0,
            p2: 2280.0,
            p3: 4650.0,
            bw1: 420.0,
            bw2: 360.0,
            bw3: 760.0,
            w1: 0.48,
            w2: 0.28,
            w3: 0.30,
            affricated: true,
            soft_lp: 7800.0,
        },
    ];
    let mut centroids = Vec::new();
    for (idx, cs) in clicks.iter().enumerate() {
        let desc = ConsonantDescriptor {
            kind: Some("burst".to_string()),
            transient_mode: Some("click".to_string()),
            start: 0.010,
            end: 0.018,
            use_jet_model: Some(cs.affricated),
            peak1: Some(cs.p1),
            peak2: Some(cs.p2),
            peak3: Some(cs.p3),
            bw1: Some(cs.bw1),
            bw2: Some(cs.bw2),
            bw3: Some(cs.bw3),
            w1: Some(cs.w1),
            w2: Some(cs.w2),
            w3: Some(cs.w3),
            soft_lp_hz: Some(cs.soft_lp),
            amp_rel: Some(0.98),
            burst_peak_mul: Some(4.6),
            ..Default::default()
        };
        let track = synthesize_consonant_track(
            &[desc],
            (0.05 * sr) as usize,
            sr as u32,
            0.15,
            false,
            1337 + idx as u32,
            None,
            None,
        );
        let seg = &track[(0.009 * sr) as usize..(0.029 * sr) as usize];
        let pk = seg.iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
        let rms = (seg.iter().map(|&v| v * v).sum::<f64>() / seg.len() as f64).sqrt();
        let crest = pk / rms.max(1e-12);
        assert!(
            crest >= 4.2,
            "Click {} crest too flat ({crest:.2}, sounds like static noise)",
            cs.name
        );

        let nfft = 1024usize;
        let mut re = vec![0.0_f64; nfft];
        let mut im = vec![0.0_f64; nfft];
        for k in 0..seg.len().min(nfft) {
            let win =
                0.5 - 0.5 * (std::f64::consts::TAU * (k as f64) / ((seg.len() - 1) as f64)).cos();
            re[k] = seg[k] * win;
        }
        fft_in_place(&mut re, &mut im);
        let mut sum_p = 0.0;
        let mut sum_fp = 0.0;
        let mut sum_log = 0.0;
        let mut cnt = 0usize;
        for b in 1..=(nfft / 2) {
            let f = (b as f64) * sr / (nfft as f64);
            if (300.0..=9500.0).contains(&f) {
                let p = (re[b] * re[b] + im[b] * im[b]).max(1e-24);
                sum_p += p;
                sum_fp += f * p;
                sum_log += p.ln();
                cnt += 1;
            }
        }
        let centroid = sum_fp / sum_p.max(1e-18);
        let flatness = (sum_log / (cnt as f64)).exp() / (sum_p / (cnt as f64));
        if !cs.affricated {
            assert!(
                flatness <= 0.08,
                "Abrupt click {} too noise-like (flatness={flatness:.3}, expected <= 0.08)",
                cs.name
            );
        }
        centroids.push((cs.name, centroid, crest, flatness));
    }
    // Verify bilabial ʘ is darkest and lateral/dental clicks are brightest
    assert!(
        centroids[0].1 < centroids[2].1 + 350.0
            && centroids[0].1 < centroids[1].1
            && centroids[2].1 < centroids[4].1,
        "Click place spectral ordering broken: {:?}",
        centroids
    );
}

#[test]
fn test_trajectory_landmark_mask_bounds_and_non_finite_guards() {
    use klatt_dsp::build_landmark_mask;

    // Extreme finite and non-finite landmarks must not overflow/panic and must stay finite.
    let extreme_lms = [
        -1e308,
        -1e20,
        1e20,
        1e308,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let mask = build_landmark_mask(&extreme_lms, 1024, 24000.0, 0.014);
    assert_eq!(mask.len(), 1024);
    assert!(mask.iter().all(|v| v.is_finite() && *v == 0.0));

    // Invalid sr or sigma returns all-zero finite mask without division by zero.
    for &(sr, sigma) in &[
        (0.0, 0.014),
        (-24000.0, 0.014),
        (f64::NAN, 0.014),
        (f64::INFINITY, 0.014),
        (24000.0, 0.0),
        (24000.0, -0.01),
        (24000.0, f64::NAN),
        (24000.0, f64::INFINITY),
        (24000.0, 1e-300),
        (1e-309, 0.014),
    ] {
        let m = build_landmark_mask(&[0.01], 256, sr, sigma);
        assert_eq!(m.len(), 256);
        assert!(m.iter().all(|v| v.is_finite() && *v == 0.0));
    }

    // Huge finite sigma stays finite.
    let huge_sig = build_landmark_mask(&[0.01], 64, 24000.0, 1e308);
    assert_eq!(huge_sig.len(), 64);
    assert!(huge_sig
        .iter()
        .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));

    // Zero num_samples and empty landmarks.
    assert!(build_landmark_mask(&[0.01, 1e20], 0, 24000.0, 0.014).is_empty());
    let empty_lm = build_landmark_mask(&[], 64, 24000.0, 0.014);
    assert!(empty_lm.iter().all(|&v| v == 0.0));

    // Valid in-range landmark produces Gaussian peak of 1.0 at the landmark sample.
    let sr = 1000.0;
    let valid = build_landmark_mask(&[0.05, 1e20, -1e20], 100, sr, 0.01);
    assert!(valid.iter().all(|v| v.is_finite()));
    assert!((valid[50] - 1.0).abs() < 1e-12);
    assert!(valid[40] > 0.5 && valid[40] < 1.0);
    assert!(valid[60] > 0.5 && valid[60] < 1.0);
    assert_eq!(valid[0], 0.0);
}

#[test]
fn test_trajectory_pchip_extreme_intervals_zero_sr_and_edge_cases() {
    use klatt_dsp::{pchip_eval, pchip_eval_into};

    // Extreme knot intervals [-1e308, 0.0, 1e308] and [-1e308, 1e308] must stay finite.
    let out3 = pchip_eval(&[-1e308, 0.0, 1e308], &[100.0, 200.0, 300.0], 128, 24000.0);
    assert_eq!(out3.len(), 128);
    assert!(out3.iter().all(|v| v.is_finite()));

    let out2 = pchip_eval(&[-1e308, 1e308], &[10.0, 20.0], 64, 24000.0);
    assert_eq!(out2.len(), 64);
    assert!(out2.iter().all(|v| v.is_finite()));

    // Zero, negative, and non-finite sample rates return finite fallback samples.
    for sr in [
        0.0,
        -24000.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1e-309,
    ] {
        let out = pchip_eval(&[0.0, 0.5, 1.0], &[150.0, 200.0, 180.0], 32, sr);
        assert_eq!(out.len(), 32);
        assert!(out
            .iter()
            .all(|v| v.is_finite() && (*v - 150.0).abs() < 1e-12));
    }

    // Empty inputs, single-knot tracks, and zero num_samples.
    assert!(pchip_eval(&[], &[], 16, 24000.0).iter().all(|&v| v == 0.0));
    assert!(pchip_eval(&[0.1], &[42.0], 16, 24000.0)
        .iter()
        .all(|&v| (v - 42.0).abs() < 1e-12));
    assert!(pchip_eval(&[0.1], &[f64::NAN], 16, 24000.0)
        .iter()
        .all(|&v| v == 0.0));
    assert!(pchip_eval(&[0.0, 1.0], &[1.0, 2.0], 0, 24000.0).is_empty());

    // Unsorted, duplicate, and non-finite knot timestamps/values.
    for (ts, ys) in [
        (&[0.5, 0.1, 0.9][..], &[100.0, 200.0, 300.0][..]),
        (&[1.0, 0.0][..], &[100.0, 200.0][..]),
        (
            &[0.0, 0.0, 0.02, 0.02, 0.05][..],
            &[1.0, 2.0, 3.0, 4.0, 5.0][..],
        ),
        (
            &[f64::NAN, 0.02, f64::INFINITY][..],
            &[f64::NAN, 10.0, f64::INFINITY][..],
        ),
    ] {
        let out = pchip_eval(ts, ys, 64, 1000.0);
        assert_eq!(out.len(), 64);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    // Scratch buffers shorter than m or m - 1, and out shorter than num_samples, must not panic.
    let ts = [0.0, 0.01, 0.02, 0.03];
    let ys = [110.0, 150.0, 130.0, 170.0];
    let mut out_short = vec![0.0; 8];
    let mut h_short = vec![0.0; 1];
    let mut delta_short = vec![0.0; 1];
    let mut d_short = vec![0.0; 2];
    pchip_eval_into(
        &ts,
        &ys,
        64,
        1000.0,
        &mut out_short,
        &mut h_short,
        &mut delta_short,
        &mut d_short,
    );
    assert!(out_short
        .iter()
        .all(|v| v.is_finite() && (*v - 110.0).abs() < 1e-12));

    // Normal monotonic track preserves exact endpoints and monotonicity.
    let norm = pchip_eval(&[0.0, 0.05, 0.10], &[100.0, 200.0, 300.0], 101, 1000.0);
    assert!((norm[0] - 100.0).abs() < 1e-12);
    assert!((norm[50] - 200.0).abs() < 1e-9);
    assert!((norm[100] - 300.0).abs() < 1e-12);
    assert!(norm.windows(2).all(|w| w[1] >= w[0] - 1e-12));
}

#[test]
fn test_trajectory_smoothing_blocks_nan_and_handles_short_scratch() {
    use klatt_dsp::{box_blur_pass, eval_dual_scale_track, smooth_3_pass_into, TrajectoryMode};

    // box_blur_pass must not let NaN/Inf poison the running sum or output.
    let src_poison = [
        1.0,
        2.0,
        f64::NAN,
        4.0,
        f64::INFINITY,
        6.0,
        f64::NEG_INFINITY,
        8.0,
    ];
    let mut dst = vec![0.0; src_poison.len()];
    box_blur_pass(&src_poison, &mut dst, 2);
    assert!(dst.iter().all(|v| v.is_finite()));
    // Last sample window should recover cleanly and be positive, not NaN.
    assert!(dst[7] > 0.0);

    // radius == 0 and n == 1 also sanitize non-finite values.
    let mut dst_r0 = vec![0.0; src_poison.len()];
    box_blur_pass(&src_poison, &mut dst_r0, 0);
    assert!(dst_r0.iter().all(|v| v.is_finite()));
    assert_eq!(dst_r0[2], 0.0);

    let mut dst_n1 = vec![0.0; 1];
    box_blur_pass(&[f64::NAN], &mut dst_n1, 3);
    assert_eq!(dst_n1[0], 0.0);

    // Extreme finite values (1e308) must not overflow running sum to Inf/NaN.
    let src_huge = [1e308; 8];
    let mut dst_huge = vec![0.0; 8];
    box_blur_pass(&src_huge, &mut dst_huge, 2);
    assert!(dst_huge.iter().all(|v| v.is_finite() && *v > 0.0));

    // smooth_3_pass_into rejects NaN/Inf sigma_samples and sanitizes src.
    let mut a = vec![0.0; 8];
    let mut b = vec![0.0; 8];
    let mut out = vec![0.0; 8];
    for sigma in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e200] {
        smooth_3_pass_into(&src_poison, sigma, &mut a, &mut b, &mut out);
        assert!(
            out.iter().all(|v| v.is_finite()),
            "non-finite output for sigma={sigma}"
        );
    }

    // Short scratch buffers in smooth_3_pass_into must not panic and must match full-scratch output.
    let clean = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let mut out_full = vec![0.0; 8];
    smooth_3_pass_into(&clean, 1.5, &mut a, &mut b, &mut out_full);
    let mut short_a = vec![0.0; 2];
    let mut short_b = vec![0.0; 1];
    let mut out_short = vec![0.0; 8];
    smooth_3_pass_into(&clean, 1.5, &mut short_a, &mut short_b, &mut out_short);
    assert_eq!(out_full, out_short);

    // eval_dual_scale_track with undersized scratch/work/mask slices must not panic.
    let mut raw = vec![0.0; 2];
    let mut fast = vec![0.0; 2];
    let mut h = vec![0.0; 1];
    let mut delta = vec![0.0; 1];
    let mut d = vec![0.0; 1];
    let lm = vec![0.5; 4];
    let track = eval_dual_scale_track(
        &[0.0, 0.01, 0.02],
        &[100.0, 200.0, 150.0],
        16,
        1000.0,
        Some(&lm),
        true,
        &mut raw,
        &mut fast,
        &mut short_a,
        &mut short_b,
        &mut h,
        &mut delta,
        &mut d,
        TrajectoryMode::Formant,
    );
    assert_eq!(track.len(), 16);
    assert!(track.iter().all(|v| v.is_finite()));
}

#[test]
fn test_synthesize_from_plan_extreme_landmarks_and_knots() {
    let mk_knot = |t: f64, av: f64| SynthesisKnot {
        t,
        f0: Some(210.0),
        av: Some(av),
        f1: Some(620.0),
        f2: Some(1400.0),
        f3: Some(2650.0),
        f4: Some(3800.0),
        ..Default::default()
    };

    let plan = SynthesisPlan {
        duration: 0.25,
        voice: PhoneticsVoice::Female,
        f0_ref: 210.0,
        vt_scale: 1.0,
        seed: 42,
        landmarks: vec![-1e20, 1e20, 1e308, f64::NAN, f64::INFINITY, 0.10],
        knots: vec![
            mk_knot(-1e308, 0.0),
            mk_knot(0.0, 0.0),
            mk_knot(0.05, 0.85),
            mk_knot(0.20, 0.85),
            mk_knot(1e308, 0.0),
        ],
        ..Default::default()
    };

    let out = synthesize_from_plan(
        &plan,
        Some(&SynthesizePlanOptions {
            sample_rate: Some(24000),
            oversample: Some(4),
            ..Default::default()
        }),
    );
    assert!(!out.pcm.is_empty());
    assert!(out.pcm.iter().all(|v| v.is_finite()));
}

#[test]
fn test_glottal_source_sanitizes_non_finite_and_negative_av() {
    let n = 512usize;
    let f0_arr = vec![160.0; n];
    let rd_arr = vec![0.95; n];

    // 1. Single NaN / Inf in av_arr during active voicing must not poison output or biquad state.
    let mut av_poison = vec![0.8; n];
    av_poison[128] = f64::NAN;
    av_poison[200] = f64::INFINITY;
    av_poison[260] = f64::NEG_INFINITY;
    let out_poison = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_poison,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 160.0,
        sr: 24000,
        oversample: 4,
        seed: 77,
        voice_print: None,
        is_singing: false,
    });
    assert!(
        out_poison.glottal.iter().all(|v| v.is_finite()),
        "non-finite av_arr poisoned glottal output"
    );
    assert!(out_poison.open_env.iter().all(|v| v.is_finite()));
    assert!(out_poison.glottal_mod50.iter().all(|v| v.is_finite()));
    // Subsequent voiced samples must remain active and non-zero.
    let tail_energy: f64 = out_poison.glottal[350..].iter().map(|v| v * v).sum();
    assert!(tail_energy > 1e-4, "voicing failed to recover after NaN av");

    // 2. All-negative and non-finite av_arr must stay completely silent (no polarity inversion or active voicing).
    let mut av_neg = vec![-0.8; n];
    av_neg[10] = f64::NAN;
    av_neg[20] = f64::NEG_INFINITY;
    av_neg[30] = f64::INFINITY;
    let out_neg = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_neg,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 160.0,
        sr: 24000,
        oversample: 4,
        seed: 77,
        voice_print: None,
        is_singing: false,
    });
    assert!(
        out_neg.glottal.iter().all(|&v| v == 0.0),
        "negative/non-finite av_arr produced non-zero glottal output"
    );
    assert!(out_neg.open_env.iter().all(|&v| v == 0.0));
    assert!(out_neg
        .glottal_mod50
        .iter()
        .all(|&v| (v - 1.0).abs() < 1e-12));

    // 3. Transition from positive to negative av must match positive to zero bit-for-bit.
    let mut av_to_neg = vec![0.8; n];
    let mut av_to_zero = vec![0.8; n];
    for i in 200..n {
        av_to_neg[i] = -0.8;
        av_to_zero[i] = 0.0;
    }
    let out_to_neg = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_to_neg,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 160.0,
        sr: 24000,
        oversample: 4,
        seed: 77,
        voice_print: None,
        is_singing: false,
    });
    let out_to_zero = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_to_zero,
        rd_arr: &rd_arr,
        creak_arr: None,
        f0_ref: 160.0,
        sr: 24000,
        oversample: 4,
        seed: 77,
        voice_print: None,
        is_singing: false,
    });
    assert_eq!(out_to_neg.glottal, out_to_zero.glottal);
    assert_eq!(out_to_neg.open_env, out_to_zero.open_env);
}

#[test]
fn test_design_lowpass_sinc_fir_edge_cases() {
    use klatt_dsp::design_lowpass_sinc_fir;

    // taps == 0 -> empty vector for any cutoff
    for cutoff in [0.25, 0.0, -0.5, 0.5, 1.0, f64::NAN, f64::INFINITY] {
        assert!(design_lowpass_sinc_fir(0, cutoff).is_empty());
    }

    // taps == 1 -> vec![1.0] for positive finite cutoff, vec![0.0] for non-positive/non-finite
    assert_eq!(design_lowpass_sinc_fir(1, 0.25), vec![1.0]);
    assert_eq!(design_lowpass_sinc_fir(1, 0.5), vec![1.0]);
    assert_eq!(design_lowpass_sinc_fir(1, 0.0), vec![0.0]);
    assert_eq!(design_lowpass_sinc_fir(1, -0.1), vec![0.0]);
    assert_eq!(design_lowpass_sinc_fir(1, f64::NAN), vec![0.0]);

    // Non-positive or non-finite cutoff -> zero-filled vector of length taps
    for taps in [2usize, 4, 17, 65] {
        for cutoff in [0.0, -0.25, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let h = design_lowpass_sinc_fir(taps, cutoff);
            assert_eq!(h.len(), taps);
            assert!(
                h.iter().all(|&v| v == 0.0),
                "expected zeros for taps={taps}, cutoff={cutoff}, got {h:?}"
            );
        }
    }

    // cutoff_norm >= 0.5 -> finite unit impulse centered at (taps - 1) >> 1
    for taps in [2usize, 4, 17, 65] {
        let center = (taps - 1) >> 1;
        for cutoff in [0.5, 0.75, 1.0, 100.0] {
            let h = design_lowpass_sinc_fir(taps, cutoff);
            assert_eq!(h.len(), taps);
            assert!(h.iter().all(|v| v.is_finite()));
            for (i, &v) in h.iter().enumerate() {
                let expected = if i == center { 1.0 } else { 0.0 };
                assert_eq!(v, expected, "taps={taps}, cutoff={cutoff}, idx={i}");
            }
        }
    }

    // Tiny cutoff where sum <= 1e-15 must stay finite
    for cutoff in [1e-20, 1e-300] {
        let h = design_lowpass_sinc_fir(17, cutoff);
        assert_eq!(h.len(), 17);
        assert!(h.iter().all(|v| v.is_finite()));
    }

    // Valid even and odd tap counts retain unity DC gain and finite taps
    for taps in [2usize, 4, 16, 17, 65] {
        let h = design_lowpass_sinc_fir(taps, 0.25);
        assert_eq!(h.len(), taps);
        assert!(h.iter().all(|v| v.is_finite()));
        let sum: f64 = h.iter().sum();
        assert!((sum - 1.0).abs() < 1e-12, "taps={taps}: DC sum={sum}");
        if taps % 2 == 1 {
            for i in 0..(taps / 2) {
                assert!(
                    (h[i] - h[taps - 1 - i]).abs() < 1e-12,
                    "taps={taps}: asymmetric at {i}"
                );
            }
        }
    }
}

#[test]
fn test_glottal_residual_sanitizes_non_finite_and_preserves_dc_balance() {
    let sr = 24000u32;
    let f0 = 150.0; // exact 160 samples per period at 24 kHz
    let period_samples = 160usize;
    let n = period_samples * 30; // 30 full periods = 4800 samples
    let f0_arr = vec![f0; n];
    let av_arr = vec![0.85; n];

    // 1. Non-finite entries in glottal_residual256 must never poison glottal output.
    let mut vp_bad = get_studio_voice_print(PhoneticsVoice::Female);
    vp_bad.residual_mix = 0.4;
    vp_bad.glottal_residual256[0] = f32::NAN;
    vp_bad.glottal_residual256[128] = f32::INFINITY;
    vp_bad.glottal_residual256[153] = f32::NEG_INFINITY;
    vp_bad.glottal_residual256[255] = f32::NAN;

    let rd_modal = vec![0.95; n];
    let out_bad = generate_glottal_source(GlottalSourceParams {
        f0_arr: &f0_arr,
        av_arr: &av_arr,
        rd_arr: &rd_modal,
        creak_arr: None,
        f0_ref: f0,
        sr,
        oversample: 4,
        seed: 123,
        voice_print: Some(&vp_bad),
        is_singing: true,
    });
    assert!(
        out_bad.glottal.iter().all(|v| v.is_finite()),
        "non-finite glottal_residual256 entry poisoned glottal output"
    );
    let energy: f64 = out_bad.glottal.iter().map(|v| v * v).sum();
    assert!(energy > 1e-2, "expected non-zero voiced output");

    // 2. Zero-mean residual with strong open/return asymmetry must stay zero-mean when te != 0.6.
    let mut vp_asym = get_studio_voice_print(PhoneticsVoice::Female);
    vp_asym.residual_mix = 0.45;
    vp_asym.flutter_cents = 0.0;
    for k in 0..256 {
        vp_asym.glottal_residual256[k] = if k < 128 { 1.0 } else { -1.0 };
    }

    // Test both low Rd (te ~ 0.45 < 0.6) and high Rd (te ~ 0.86 > 0.6).
    for rd_val in [0.45_f64, 2.4_f64] {
        let rd_arr = vec![rd_val; n];
        let out_with = generate_glottal_source(GlottalSourceParams {
            f0_arr: &f0_arr,
            av_arr: &av_arr,
            rd_arr: &rd_arr,
            creak_arr: None,
            f0_ref: f0,
            sr,
            oversample: 4,
            seed: 42,
            voice_print: Some(&vp_asym),
            is_singing: true,
        });
        let out_without = generate_glottal_source(GlottalSourceParams {
            f0_arr: &f0_arr,
            av_arr: &av_arr,
            rd_arr: &rd_arr,
            creak_arr: None,
            f0_ref: f0,
            sr,
            oversample: 4,
            seed: 42,
            voice_print: None,
            is_singing: true,
        });

        // Measure DC mean of the residual contribution across 20 interior steady-state periods.
        let start = period_samples * 5;
        let end = period_samples * 25;
        let mut diff_sum = 0.0;
        let mut diff_sq = 0.0;
        for i in start..end {
            let d = out_with.glottal[i] - out_without.glottal[i];
            diff_sum += d;
            diff_sq += d * d;
        }
        let count = (end - start) as f64;
        let residual_dc = diff_sum / count;
        let residual_rms = (diff_sq / count).sqrt();
        assert!(
            residual_rms > 0.01,
            "rd={rd_val}: expected active residual contribution, got rms={residual_rms}"
        );
        assert!(
            residual_dc.abs() < 1e-3,
            "rd={rd_val}: warped residual introduced DC bias {residual_dc:.6} (rms={residual_rms:.6})"
        );
    }
}

fn measure_band_ratio_db(
    pcm: &[f32],
    t_start: f64,
    t_end: f64,
    sr: u32,
    lo_band: (f64, f64),
    hi_band: (f64, f64),
) -> f64 {
    let sr_f = sr as f64;
    let i0 = ((t_start * sr_f).floor().max(0.0) as usize).min(pcm.len());
    let i1 = ((t_end * sr_f).ceil().max(0.0) as usize).min(pcm.len());
    let seg = &pcm[i0..i1];

    // Match frequency resolution (~15-24 Hz/bin) across 16/24/48/96 kHz.
    let nfft = ((sr_f * 0.04).round().max(1024.0) as usize).next_power_of_two();
    let hop = nfft / 2;
    let half = (nfft >> 1) + 1;
    let mut win = vec![0.0; nfft];
    for (i, slot) in win.iter_mut().enumerate() {
        *slot = 0.5 - 0.5 * ((std::f64::consts::TAU * (i as f64)) / ((nfft - 1) as f64)).cos();
    }

    let mut re = vec![0.0; nfft];
    let mut im = vec![0.0; nfft];
    let mut lo_e = 0.0;
    let mut hi_e = 0.0;

    let mut st = 0usize;
    let mut frames = 0usize;
    while st + nfft <= seg.len() {
        for i in 0..nfft {
            re[i] = (seg[st + i] as f64) * win[i];
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im);
        for k in 1..half {
            let f = ((k as f64) * sr_f) / (nfft as f64);
            let p = re[k] * re[k] + im[k] * im[k];
            if f >= lo_band.0 && f <= lo_band.1 {
                lo_e += p;
            }
            if f >= hi_band.0 && f <= hi_band.1 {
                hi_e += p;
            }
        }
        st += hop;
        frames += 1;
    }

    if frames == 0 && !seg.is_empty() {
        // Short burst segment: zero-pad single Hann-windowed frame.
        let m = seg.len().min(nfft);
        re.fill(0.0);
        im.fill(0.0);
        for i in 0..m {
            let w = if m > 1 {
                0.5 - 0.5 * ((std::f64::consts::TAU * (i as f64)) / ((m - 1) as f64)).cos()
            } else {
                1.0
            };
            re[i] = (seg[i] as f64) * w;
        }
        fft_in_place(&mut re, &mut im);
        for k in 1..half {
            let f = ((k as f64) * sr_f) / (nfft as f64);
            let p = re[k] * re[k] + im[k] * im[k];
            if f >= lo_band.0 && f <= lo_band.1 {
                lo_e += p;
            }
            if f >= hi_band.0 && f <= hi_band.1 {
                hi_e += p;
            }
        }
    }

    10.0 * (hi_e.max(1e-18) / lo_e.max(1e-18)).log10()
}

#[test]
fn test_cross_rate_fricative_and_plosive_turbulence_tilt_invariance() {
    use klatt_dsp::synthesize_consonant_track;

    let srs = [16000_u32, 24000, 48000, 96000];

    // 1. Fricative turbulence track across 16, 24, 48, and 96 kHz (isolates turbulence
    //    differentiator + front-cavity bandpass/resonators without parallel formant bank).
    let fric_desc = ConsonantDescriptor {
        kind: Some("fricative".to_string()),
        start: 0.05,
        end: 0.60,
        use_jet_model: Some(false),
        bp_low: Some(600.0),
        bp_high: Some(6400.0),
        peak1: Some(2600.0),
        peak2: Some(4600.0),
        amp_rel: Some(0.45),
        attack_ms: Some(15.0),
        release_ms: Some(15.0),
        ..Default::default()
    };

    let mut fric_ratios = Vec::with_capacity(srs.len());
    for &sr in &srs {
        let n = ((sr as f64) * 0.65).round() as usize;
        let track = synthesize_consonant_track(
            std::slice::from_ref(&fric_desc),
            n,
            sr,
            0.2,
            false,
            2026,
            None,
            None,
        );
        assert!(track.iter().all(|v| v.is_finite()));
        let pcm: Vec<f32> = track.iter().map(|&v| v as f32).collect();
        let ratio = measure_band_ratio_db(&pcm, 0.10, 0.55, sr, (600.0, 1800.0), (2200.0, 5800.0));
        fric_ratios.push(ratio);
    }
    let fric_drift = fric_ratios
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        - fric_ratios.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        fric_drift < 1.0,
        "fricative cross-rate tilt drift exceeded 1.0 dB: {fric_drift:.3} dB (ratios={fric_ratios:?})"
    );

    // 2. Plosive burst turbulence across 16, 24, 48, and 96 kHz.
    let mut bursts = Vec::new();
    for k in 0..10 {
        let t0 = 0.04 + (k as f64) * 0.06;
        bursts.push(ConsonantDescriptor {
            kind: Some("burst".to_string()),
            start: t0,
            end: t0 + 0.032,
            use_jet_model: Some(false),
            bp_low: Some(600.0),
            bp_high: Some(6400.0),
            peak1: Some(2400.0),
            peak2: Some(4400.0),
            amp_rel: Some(0.55),
            ..Default::default()
        });
    }

    let mut plosive_ratios = Vec::with_capacity(srs.len());
    for &sr in &srs {
        let n = ((sr as f64) * 0.68).round() as usize;
        let track = synthesize_consonant_track(&bursts, n, sr, 0.2, false, 4048, None, None);
        assert!(track.iter().all(|v| v.is_finite()));
        let pcm: Vec<f32> = track.iter().map(|&v| v as f32).collect();
        let ratio = measure_band_ratio_db(&pcm, 0.04, 0.64, sr, (600.0, 1800.0), (2200.0, 5800.0));
        plosive_ratios.push(ratio);
    }
    let plosive_drift = plosive_ratios
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        - plosive_ratios.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        plosive_drift < 1.0,
        "plosive burst cross-rate tilt drift exceeded 1.0 dB: {plosive_drift:.3} dB (ratios={plosive_ratios:?})"
    );
}

#[test]
fn test_cross_rate_voiced_lip_radiation_and_aspiration_tilt_invariance() {
    let srs = [16000_u32, 24000, 48000, 96000];

    // 1. Voiced vowel lip-radiation spectral balance across 16/24/48/96 kHz for Male & Female.
    //    Bands (120..500 Hz vs 600..1800 Hz) span the 255 Hz lip-radiation corner while staying
    //    below F4/F5/F6 cascade higher-pole Nyquist warping at 16 kHz.
    for (voice, f0, f1, f2, f3, f4) in [
        (PhoneticsVoice::Male, 128.0, 720.0, 1180.0, 2550.0, 3550.0),
        (PhoneticsVoice::Female, 190.0, 700.0, 1220.0, 2750.0, 3850.0),
    ] {
        let mk = |t: f64, av: f64| SynthesisKnot {
            t,
            f0: Some(f0),
            av: Some(av),
            ah: Some(0.0),
            f1: Some(f1),
            f2: Some(f2),
            f3: Some(f3),
            f4: Some(f4),
            ..Default::default()
        };
        let plan = SynthesisPlan {
            duration: 0.60,
            voice,
            f0_ref: f0,
            vt_scale: 1.0,
            seed: 777,
            knots: vec![mk(0.0, 0.0), mk(0.05, 0.85), mk(0.55, 0.85), mk(0.60, 0.0)],
            ..Default::default()
        };

        let mut ratios = Vec::with_capacity(srs.len());
        for &sr in &srs {
            let out = synthesize_from_plan(
                &plan,
                Some(&SynthesizePlanOptions {
                    sample_rate: Some(sr),
                    oversample: Some(4),
                    voice_print: Some(VoicePrintSetting::Disabled(false)),
                    principles: Some(PhoneticsPrinciplesPatch {
                        piriform_notch: Some(false),
                        studio_voice_print: Some(false),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
            );
            assert!(out.pcm.iter().all(|v| v.is_finite()));
            let ratio =
                measure_band_ratio_db(&out.pcm, 0.12, 0.48, sr, (120.0, 500.0), (600.0, 1800.0));
            ratios.push(ratio);
        }
        let drift = ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - ratios.iter().copied().fold(f64::INFINITY, f64::min);
        let drift_24_96 = ratios[1..]
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            - ratios[1..].iter().copied().fold(f64::INFINITY, f64::min);
        if voice == PhoneticsVoice::Male {
            assert!(
                drift < 0.5,
                "voiced Male lip-radiation cross-rate drift exceeded 0.5 dB: {drift:.3} dB (ratios={ratios:?})"
            );
        } else {
            // Female F5/F6 (5.1/6.4 kHz) introduce ~0.4 dB cascade higher-pole skirt boost at 16 kHz.
            assert!(
                drift < 0.9 && drift_24_96 < 0.5,
                "voiced Female lip-radiation cross-rate drift out of bounds: full={drift:.3} dB, 24-96={drift_24_96:.3} dB (ratios={ratios:?})"
            );
        }
    }

    // 2. Breathy / aspirated voiced speech spectral balance across 16/24/48/96 kHz.
    let mk_asp = |t: f64, av: f64, ah: f64| SynthesisKnot {
        t,
        f0: Some(150.0),
        av: Some(av),
        ah: Some(ah),
        f1: Some(680.0),
        f2: Some(1220.0),
        f3: Some(2550.0),
        f4: Some(3550.0),
        ..Default::default()
    };
    let asp_plan = SynthesisPlan {
        duration: 0.65,
        voice: PhoneticsVoice::Male,
        f0_ref: 150.0,
        vt_scale: 1.0,
        seed: 909,
        knots: vec![
            mk_asp(0.0, 0.0, 0.0),
            mk_asp(0.05, 0.65, 0.80),
            mk_asp(0.60, 0.65, 0.80),
            mk_asp(0.65, 0.0, 0.0),
        ],
        ..Default::default()
    };

    let mut asp_ratios = Vec::with_capacity(srs.len());
    for &sr in &srs {
        let out = synthesize_from_plan(
            &asp_plan,
            Some(&SynthesizePlanOptions {
                sample_rate: Some(sr),
                oversample: Some(4),
                voice_print: Some(VoicePrintSetting::Disabled(false)),
                principles: Some(PhoneticsPrinciplesPatch {
                    piriform_notch: Some(false),
                    studio_voice_print: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        );
        assert!(out.pcm.iter().all(|v| v.is_finite()));
        let ratio =
            measure_band_ratio_db(&out.pcm, 0.12, 0.55, sr, (120.0, 500.0), (600.0, 1500.0));
        asp_ratios.push(ratio);
    }
    let asp_drift = asp_ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - asp_ratios.iter().copied().fold(f64::INFINITY, f64::min);
    let asp_drift_24_96 = asp_ratios[1..]
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        - asp_ratios[1..]
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
    assert!(
        asp_drift < 0.6 && asp_drift_24_96 < 0.5,
        "aspirated speech cross-rate drift out of bounds: full={asp_drift:.3} dB, 24-96={asp_drift_24_96:.3} dB (ratios={asp_ratios:?})"
    );
}
