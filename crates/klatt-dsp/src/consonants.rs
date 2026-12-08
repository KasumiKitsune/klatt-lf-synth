//! Unified Klatt Parallel Vocal-Tract Formant Bank (`-F2..F6 + AB`)
//! & Aerodynamic Front-Cavity Consonant Synthesizer (`LpNoiseSource` + 50% Glottal Modulation).

use klatt_types::{generate_gaussian_noise, ConsonantDescriptor};

use crate::glottal_lf::LpNoiseSource;
use crate::resonators::{
    biquad_coeffs_high_shelf, biquad_coeffs_hpf, biquad_coeffs_lpf, biquad_coeffs_peak_eq, clamp,
    run_bandpass_in_place, run_bandpass_into, run_biquad, run_biquad_in_place,
    run_klatt_parallel_resonator, run_normal_form_resonator, run_pole_zero_branch, ParamTrack,
    TWO_PI,
};

pub struct ParallelTractTracks<'a> {
    pub f2_arr: &'a [f64],
    pub f3_arr: &'a [f64],
    pub f4_arr: &'a [f64],
    pub f5_arr: &'a [f64],
    pub f6_arr: &'a [f64],
    pub bw2_arr: &'a [f64],
    pub bw3_arr: &'a [f64],
    pub bw4_arr: &'a [f64],
    pub bw5_arr: &'a [f64],
    pub bw6_arr: &'a [f64],
    pub period_boundary: &'a [u8],
    pub glottal_mod50: &'a [f64],
    pub av_arr: &'a [f64],
}

pub fn rms_normalize_slice(buf: &[f64], offset: usize, len: usize) -> f64 {
    let mut sq = 0.0;
    for k in 0..len {
        let v = buf[offset + k];
        sq += v * v;
    }
    let rms = (sq / (len.max(1) as f64)).sqrt();
    if rms > 1e-12 {
        1.0 / rms
    } else {
        0.0
    }
}

fn build_klatt_turbulence_excitation(work_len: usize, sr: f64, seed: u32) -> Vec<f64> {
    let mut lp_src = LpNoiseSource::new(sr, seed);
    let mut lp = vec![0.0; work_len];
    lp_src.fill(&mut lp);
    let mut raw = vec![0.0; work_len];
    if work_len == 0 {
        return raw;
    }
    let mut prev = lp[0];
    for i in 0..work_len {
        let x = lp[i];
        let diff = x - prev;
        prev = x;
        raw[i] = 1.35 * diff + 0.22 * x;
    }
    raw
}

fn build_local_eddy_flutter(len: usize, sr: f64, seed: u32, c_idx: usize) -> Vec<f64> {
    let warm = ((0.08 * sr).round() as usize).max(64);
    let stat_len = (len + warm).max((0.14 * sr).round() as usize);
    let local_seed = (seed ^ 0x3c6e_f372)
        .wrapping_add(((c_idx as u32).wrapping_add(1)).wrapping_mul(0x9e37_79b1));
    let mut bp = generate_gaussian_noise(stat_len, local_seed);
    run_bandpass_in_place(&mut bp, 14.0, 38.0, sr, 1, 1);

    let measure_start = warm.min(stat_len >> 2);
    let measure_span = (stat_len - measure_start).max(1);
    let mut sq = 0.0;
    for &v in &bp[measure_start..stat_len] {
        sq += v * v;
    }
    let scale = if sq > 1e-12 {
        0.048 / (sq / (measure_span as f64)).sqrt()
    } else {
        0.0
    };

    let mut out = vec![0.0; len];
    let base_off = stat_len - len;
    for k in 0..len {
        out[k] = clamp(1.0 + bp[base_off + k] * scale, 0.84, 1.16);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn compute_coarticulated_parallel_bank(
    raw: &[f64],
    tract: &ParallelTractTracks<'_>,
    i_start: usize,
    pad: usize,
    work_len: usize,
    sr: f64,
    bp_low: f64,
    bp_high: f64,
) -> Vec<f64> {
    let n_total = tract.f2_arr.len();
    let mut f2_sub = vec![0.0; work_len];
    let mut f3_sub = vec![0.0; work_len];
    let mut f4_sub = vec![0.0; work_len];
    let mut f5_sub = vec![0.0; work_len];
    let mut f6_sub = vec![0.0; work_len];
    let mut bw2_sub = vec![0.0; work_len];
    let mut bw3_sub = vec![0.0; work_len];
    let mut bw4_sub = vec![0.0; work_len];
    let mut bw5_sub = vec![0.0; work_len];
    let mut bw6_sub = vec![0.0; work_len];
    let mut pb_sub = vec![0u8; work_len];

    for k in 0..work_len {
        let raw_idx = (i_start as isize) + (k as isize) - (pad as isize);
        let idx = raw_idx.clamp(0, (n_total as isize) - 1) as usize;
        f2_sub[k] = tract.f2_arr[idx];
        f3_sub[k] = tract.f3_arr[idx];
        f4_sub[k] = tract.f4_arr[idx];
        f5_sub[k] = tract.f5_arr[idx];
        f6_sub[k] = tract.f6_arr[idx];
        bw2_sub[k] = (tract.bw2_arr[idx] * 1.25).max(110.0);
        bw3_sub[k] = (tract.bw3_arr[idx] * 1.28).max(145.0);
        bw4_sub[k] = (tract.bw4_arr[idx] * 1.25).max(195.0);
        bw5_sub[k] = (tract.bw5_arr[idx] * 1.2).max(250.0);
        bw6_sub[k] = (tract.bw6_arr[idx] * 1.2).max(340.0);
        pb_sub[k] = tract.period_boundary[idx];
    }
    if work_len > 0 {
        pb_sub[0] = 1;
    }

    let band_weight = |f_mid: f64| -> f64 {
        let lo_gate = clamp(
            (f_mid - bp_low * 0.58) / (bp_low * 0.55).max(350.0),
            0.14,
            1.0,
        );
        let hi_gate = clamp(
            (bp_high * 1.25 - f_mid) / (bp_high * 0.35).max(600.0),
            0.12,
            1.0,
        );
        lo_gate * hi_gate
    };

    let mid_idx = work_len >> 1;
    let a2 = 0.62 * band_weight(f2_sub[mid_idx]);
    let a3 = 0.78 * band_weight(f3_sub[mid_idx]);
    let a4 = 0.72 * band_weight(f4_sub[mid_idx]);
    let a5 = if f5_sub[mid_idx] < 0.44 * sr {
        0.56 * band_weight(f5_sub[mid_idx])
    } else {
        0.0
    };
    let a6 = if f6_sub[mid_idx] < 0.445 * sr {
        0.42 * band_weight(f6_sub[mid_idx])
    } else {
        0.0
    };

    let mut bank = vec![0.0; work_len];
    let mut tmp = vec![0.0; work_len];

    run_klatt_parallel_resonator(
        raw,
        ParamTrack::Slice(&f2_sub),
        ParamTrack::Slice(&bw2_sub),
        sr,
        &mut tmp,
        Some(&pb_sub),
        -a2,
    );
    for k in 0..work_len {
        bank[k] += tmp[k];
    }

    run_klatt_parallel_resonator(
        raw,
        ParamTrack::Slice(&f3_sub),
        ParamTrack::Slice(&bw3_sub),
        sr,
        &mut tmp,
        Some(&pb_sub),
        a3,
    );
    for k in 0..work_len {
        bank[k] += tmp[k];
    }

    run_klatt_parallel_resonator(
        raw,
        ParamTrack::Slice(&f4_sub),
        ParamTrack::Slice(&bw4_sub),
        sr,
        &mut tmp,
        Some(&pb_sub),
        -a4,
    );
    for k in 0..work_len {
        bank[k] += tmp[k];
    }

    if a5 > 0.02 {
        run_klatt_parallel_resonator(
            raw,
            ParamTrack::Slice(&f5_sub),
            ParamTrack::Slice(&bw5_sub),
            sr,
            &mut tmp,
            Some(&pb_sub),
            a5,
        );
        for k in 0..work_len {
            bank[k] += tmp[k];
        }
    }
    if a6 > 0.02 {
        run_klatt_parallel_resonator(
            raw,
            ParamTrack::Slice(&f6_sub),
            ParamTrack::Slice(&bw6_sub),
            sr,
            &mut tmp,
            Some(&pb_sub),
            -a6,
        );
        for k in 0..work_len {
            bank[k] += tmp[k];
        }
    }

    bank
}

#[allow(clippy::too_many_arguments)]
pub fn synthesize_consonant_track(
    consonants: &[ConsonantDescriptor],
    n: usize,
    sr: u32,
    ref_rms: f64,
    eddy_flutter: bool,
    seed: u32,
    open_env: Option<&[f64]>,
    tract: Option<&ParallelTractTracks<'_>>,
) -> Vec<f64> {
    let mut out = vec![0.0; n];
    if consonants.is_empty() || ref_rms <= 1e-8 || n == 0 {
        return out;
    }
    let sr_f = sr as f64;

    for (c_idx, c) in consonants.iter().enumerate() {
        let kind = c
            .kind
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("fricative");
        let i_start = ((c.start * sr_f).floor().max(0.0) as usize).min(n);
        let ring_extra = if kind == "burst" {
            if c.transient_mode.as_deref() == Some("click") {
                (0.011 * sr_f).round() as usize
            } else {
                (0.0055 * sr_f).round() as usize
            }
        } else {
            0
        };
        let i_end = (((c.end * sr_f).ceil().max(0.0) as usize) + ring_extra).min(n);
        if i_end <= i_start + 5 {
            continue;
        }
        let len = i_end - i_start;

        let local_flutter = if eddy_flutter {
            Some(build_local_eddy_flutter(len, sr_f, seed, c_idx))
        } else {
            None
        };

        let pad = if kind == "burst" {
            ((0.0015 * sr_f).round() as usize).min(48)
        } else {
            ((0.004 * sr_f).round() as usize).min(128)
        };
        let work_len = len + pad;
        let turb_seed = seed.wrapping_add((c_idx as u32).wrapping_mul(7919)) ^ 0x243f_6a88;
        let mut raw = build_klatt_turbulence_excitation(work_len, sr_f, turb_seed);

        let t_mode = c.transient_mode.as_deref().unwrap_or("pulmonic");
        let is_click = t_mode == "click";
        let is_ejective = t_mode == "ejective";
        let is_implosive = t_mode == "implosive";
        let trill_mod_hz = c
            .trill_mod_hz
            .filter(|v| v.is_finite() && *v >= 8.0 && *v <= 75.0)
            .unwrap_or(0.0);
        let trill_mod_depth = c
            .trill_mod_depth
            .filter(|v| v.is_finite())
            .map(|v| clamp(v, 0.0, 0.96))
            .unwrap_or(0.0);
        let trill_phase0 = (((seed ^ ((c_idx as u32).wrapping_mul(0x9e37_79b1))) & 0xFFFF) as f64
            / 65536.0)
            * TWO_PI;
        let eval_trill_am = |k: usize| -> f64 {
            if trill_mod_hz > 0.0 && trill_mod_depth > 1e-4 {
                let ph = trill_phase0 + TWO_PI * trill_mod_hz * ((k as f64) / sr_f);
                1.0 - trill_mod_depth * 0.5 * (1.0 - ph.cos())
            } else {
                1.0
            }
        };

        if is_click && kind == "burst" {
            // Dedicated physical damped-oral-cavity + wet-tissue micro-cavitation click synthesizer.
            // Models velaric ingressive rarefaction shockwaves + staggered saliva-meniscus peel snaps
            // ringing narrow hollow oral-cavity modes (tau ~ 3.8-5.5 ms, 5-9 cycles, ZERO white-noise static).
            let is_affricated = c.use_jet_model.unwrap_or(false);
            let p1 = clamp(c.peak1.unwrap_or(1360.0), 420.0, 0.44 * sr_f);
            let p2 = clamp(c.peak2.unwrap_or(2400.0), 650.0, 0.45 * sr_f);
            let bw1 = clamp(c.bw1.unwrap_or(110.0), 75.0, 980.0);
            let bw2 = clamp(c.bw2.unwrap_or(180.0), 105.0, 1450.0);

            // Identify click place from explicit manner tag (compiler.rs) or acoustic signature (unit tests).
            let click_place: u8 = match c.manner.as_deref() {
                Some("click_bilabial") => 0,
                Some("click_dental") => 1,
                Some("click_postalveolar") => 2,
                Some("click_palatal") => 3,
                Some("click_lateral") => 4,
                _ => {
                    if is_affricated {
                        if p1 >= 3400.0 || (p2 >= 3900.0 && p1 < 2200.0) {
                            // Dental [ǀ] has high dental peak vs lateral [ǁ]
                            if p1 < 2200.0 || p1 >= 4000.0 {
                                1
                            } else {
                                4
                            }
                        } else {
                            4
                        }
                    } else if p1 <= 1180.0 {
                        0
                    } else if p1 >= 1900.0 || p2 >= 2150.0 {
                        3
                    } else {
                        2
                    }
                }
            };

            // Helper: deterministic pseudo-random in [-1, 1] for subtle organic micro-timing jitter
            let mut rng_state: u32 = turb_seed ^ 0x9e37_79b1;
            let mut next_jitter = || -> f64 {
                rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
                let u = ((rng_state >> 8) as f64) / 16777216.0;
                2.0 * u - 1.0
            };

            // Place-specific staggered wet-tissue micro-cavitation pulse schedules: (offset_ms, amp, width_ms)
            // ZERO broadband white-noise static — every snap is a crisp rarefaction-rebound cavitation wavelet.
            let core_ms = ((len.saturating_sub(ring_extra)) as f64) * 1000.0 / sr_f;
            let (mut pulses, chirp_start_mul, chirp_end_mul, chirp_tau_ms, main_pulse_idx): (
                Vec<(f64, f64, f64)>,
                f64,
                f64,
                f64,
                usize,
            ) = match click_place {
                0 => {
                    // [ʘ] Bilabial kiss-smack ("MWOP!"): 4 juicy wet lip-peel snaps over ~10-12 ms
                    // + downward lip-opening cavity expansion chirp (~1200 -> 840 Hz)
                    let span = clamp(core_ms * 0.72, 6.0, 11.8);
                    (
                        vec![
                            (0.0, 0.52, 0.42),
                            (span * 0.30, 0.80, 0.46),
                            (span * 0.62, 1.00, 0.48),
                            (span, 0.54, 0.40),
                        ],
                        1.34,
                        0.92,
                        6.8,
                        1,
                    )
                }
                1 => {
                    // [ǀ] Dental wet click ("TSK!"): 8 dense sharp wet dental micro-cavitation snaps over ~22-25 ms
                    let span = clamp(core_ms * 0.90, 9.0, 24.0);
                    (
                        vec![
                            (0.0, 0.42, 0.16),
                            (span * 0.13, 0.60, 0.17),
                            (span * 0.27, 0.76, 0.16),
                            (span * 0.42, 0.92, 0.17),
                            (span * 0.56, 1.00, 0.18),
                            (span * 0.71, 0.74, 0.16),
                            (span * 0.86, 0.54, 0.15),
                            (span, 0.34, 0.14),
                        ],
                        1.12,
                        0.95,
                        11.0,
                        3,
                    )
                }
                2 => {
                    // [ǃ] Postalveolar hollow cork-pop ("p'TOK!"): bold expanding-cavity rarefaction pop
                    // sweeping downward ~25% over 6-9 ms (~1600 -> 1200 Hz) with thickened body
                    (
                        vec![
                            (0.0, 1.00, 0.38),
                            (1.65, 0.38, 0.32),
                        ],
                        1.29,
                        0.96,
                        4.8,
                        0,
                    )
                }
                3 => {
                    // [ǂ] Palatoalveolar wet palatal snap ("TʲOK!"): crisp 3-pulse wet palatal blade peel
                    // sweeping downward ~22% over 6-8 ms (~2750 -> 2120 Hz)
                    let span = clamp(core_ms * 0.44, 3.6, 5.8);
                    (
                        vec![
                            (0.0, 0.58, 0.22),
                            (span * 0.48, 1.00, 0.21),
                            (span, 0.42, 0.19),
                        ],
                        1.25,
                        0.96,
                        4.4,
                        0,
                    )
                }
                _ => {
                    // [ǁ] Alveolar lateral cheek-pop ("KLK!"): 7 dense wet lateral micro-cavitation snaps
                    // over ~21-24 ms + downward lateral cavity-expansion chirp (~2540 -> 1860 Hz)
                    let span = clamp(core_ms * 0.90, 9.0, 23.2);
                    (
                        vec![
                            (0.0, 0.68, 0.24),
                            (span * 0.15, 0.50, 0.20),
                            (span * 0.31, 0.84, 0.22),
                            (span * 0.47, 1.00, 0.23),
                            (span * 0.65, 0.68, 0.20),
                            (span * 0.83, 0.48, 0.19),
                            (span, 0.34, 0.18),
                        ],
                        1.24,
                        0.91,
                        9.2,
                        2,
                    )
                }
            };

            let mut exc = vec![0.0_f64; work_len];
            let mut last_pulse_s = 0usize;
            let mut chirp_anchor_s = 0usize;
            for (p_idx, (off_ms, p_amp, w_ms)) in pulses.drain(..).enumerate() {
                let jitter_ms = if p_idx == 0 { 0.0 } else { next_jitter() * 0.22 };
                let start_s = (((off_ms + jitter_ms).max(0.0)) * 0.001 * sr_f).round() as usize;
                if p_idx == main_pulse_idx {
                    chirp_anchor_s = start_s;
                }
                let shock_n = ((w_ms * 0.001 * sr_f).round() as usize).max(4);
                let pol_var = 1.0 + 0.08 * next_jitter();
                if start_s + shock_n > last_pulse_s {
                    last_pulse_s = start_s + shock_n;
                }
                for k in 0..shock_n {
                    let dst = pad + start_s + k;
                    if dst >= work_len {
                        break;
                    }
                    let u = (k as f64) / (shock_n as f64);
                    // Asymmetric negative-pressure cavitation shockwave: sharp rarefaction dip + crisp rebound
                    let half_sin = (std::f64::consts::PI * u).sin();
                    let dip = -(half_sin.powf(1.18));
                    let rebound = 0.48 * (TWO_PI * u).sin() * (1.0 - 0.28 * u);
                    exc[dst] += p_amp * pol_var * (dip + rebound);
                }
            }

            // Build downward rarefaction cavity-expansion chirp tracks (biological signature of expanding
            // oral suction cavity during tongue/lip snap release).
            let chirp_tau_s = (chirp_tau_ms * 0.001 * sr_f).max(8.0);
            let p1_start = clamp(p1 * chirp_start_mul, 420.0, 0.45 * sr_f);
            let p1_end = clamp(p1 * chirp_end_mul, 380.0, 0.44 * sr_f);
            let p2_start = clamp(p2 * (1.0 + 0.72 * (chirp_start_mul - 1.0)), 620.0, 0.455 * sr_f);
            let p2_end = clamp(p2 * (1.0 - 0.65 * (1.0 - chirp_end_mul)), 560.0, 0.45 * sr_f);

            let (body_f0, body_f1, body_bw, w_body) = match click_place {
                0 => (clamp(p1 * 0.92, 740.0, 960.0), clamp(p1 * 0.68, 560.0, 740.0), 125.0, 0.28),
                1 => (1650.0, 1480.0, 300.0, 0.05),
                2 => (clamp(p1 * 0.96, 980.0, 1280.0), clamp(p1 * 0.74, 760.0, 1020.0), 135.0, 0.16),
                3 => (1360.0, 1120.0, 165.0, 0.09),
                _ => (1080.0, 870.0, 118.0, 0.36), // [ǁ] expanding 1080->870 Hz hollow cheek-pop!
            };

            let mut p1_track = vec![p1_start; work_len];
            let mut p2_track = vec![p2_start; work_len];
            let mut body_track = vec![body_f0; work_len];
            let chirp_start_idx = pad + chirp_anchor_s;
            for k in 0..work_len {
                if k > chirp_start_idx {
                    let dt = (k - chirp_start_idx) as f64;
                    let dec = (-dt / chirp_tau_s).exp();
                    p1_track[k] = p1_end + (p1_start - p1_end) * dec;
                    p2_track[k] = p2_end + (p2_start - p2_end) * dec;
                    body_track[k] = body_f1 + (body_f0 - body_f1) * dec;
                }
            }

            let mut r1 = vec![0.0_f64; work_len];
            let mut r2 = vec![0.0_f64; work_len];
            run_normal_form_resonator(
                &exc,
                ParamTrack::Slice(&p1_track),
                ParamTrack::Const(bw1),
                sr_f,
                &mut r1,
                None,
                None,
                0.0,
                None,
            );
            run_normal_form_resonator(
                &exc,
                ParamTrack::Slice(&p2_track),
                ParamTrack::Const(bw2),
                sr_f,
                &mut r2,
                None,
                None,
                0.0,
                None,
            );

            let mut r_body = vec![0.0_f64; work_len];
            run_normal_form_resonator(
                &exc,
                ParamTrack::Slice(&body_track),
                ParamTrack::Const(body_bw),
                sr_f,
                &mut r_body,
                None,
                None,
                0.0,
                None,
            );

            let peak_norm = |buf: &[f64]| -> f64 {
                let mut pk = 1e-12_f64;
                for k in 0..len {
                    let a = buf[k + pad].abs();
                    if a > pk {
                        pk = a;
                    }
                }
                1.0 / pk
            };

            let pn1 = peak_norm(&r1);
            let pn2 = peak_norm(&r2);
            let pn_body = peak_norm(&r_body);

            let r3_opt = c.peak3.filter(|v| v.is_finite() && *v > 320.0).map(|p3_raw| {
                let p3 = clamp(p3_raw, 420.0, 0.455 * sr_f);
                let bw3 = clamp(c.bw3.unwrap_or(480.0), 180.0, 1600.0);
                let mut r3 = vec![0.0_f64; work_len];
                run_normal_form_resonator(
                    &exc,
                    ParamTrack::Const(p3),
                    ParamTrack::Const(bw3),
                    sr_f,
                    &mut r3,
                    None,
                    None,
                    0.0,
                    None,
                );
                let pn3 = peak_norm(&r3);
                let w3 = clamp(c.w3.unwrap_or(0.16), 0.04, 0.45);
                (r3, pn3, w3)
            });

            let w1 = clamp(c.w1.unwrap_or(0.66), 0.15, 0.88);
            let w2 = clamp(c.w2.unwrap_or(0.28), 0.08, 0.65);

            let mut shaped = vec![0.0_f64; len];
            for k in 0..len {
                let mut s = w1 * r1[k + pad] * pn1
                    + w2 * r2[k + pad] * pn2
                    + w_body * r_body[k + pad] * pn_body;
                if let Some((ref r3, pn3, w3)) = r3_opt {
                    s += w3 * r3[k + pad] * pn3;
                }
                shaped[k] = s;
            }

            run_biquad_in_place(&mut shaped, biquad_coeffs_hpf(240.0, sr_f, 0.7071));
            if let Some(zh) = c.zero_hz {
                if zh > 350.0 && zh < 0.44 * sr_f {
                    run_biquad_in_place(
                        &mut shaped,
                        biquad_coeffs_peak_eq(
                            zh,
                            sr_f,
                            clamp(c.zero_depth_db.unwrap_or(-6.5), -9.5, -2.0),
                            1.35,
                        ),
                    );
                }
            }
            if let Some(slp) = c.soft_lp_hz {
                if slp > 0.0 && slp < 0.475 * sr_f {
                    run_biquad_in_place(&mut shaped, biquad_coeffs_lpf(slp, sr_f, 0.68));
                }
            }

            // Gentle post-pulse tail decay so narrow cavity modes ring out naturally for 5-9 cycles
            // (tau ~ 3.8-5.5 ms) instead of getting choked into a 2-cycle [t] tick.
            let decay_tau = match click_place {
                2 => 0.018 * sr_f, // [ǃ] let 85-95 Hz woody cavity mode ring naturally 6-9 cycles
                3 => 0.016 * sr_f, // [ǂ] let 95-105 Hz palatal snap ring cleanly 6-9 cycles
                0 => 0.012 * sr_f, // [ʘ] warm lip-cavity ring after last peel snap
                _ => 0.0095 * sr_f, // [ǀ, ǁ] crisp decay after final micro-cavitation snap
            };
            let head_fade = ((0.00014 * sr_f).round() as usize).max(2);
            let tail_fade = ((0.0030 * sr_f).round() as usize).max(4);
            let decay_anchor = last_pulse_s.min(len.saturating_sub(1));
            for k in 0..len {
                let mut env = if k < head_fade {
                    0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (head_fade as f64)).cos()
                } else if k > decay_anchor {
                    (-((k - decay_anchor) as f64) / decay_tau.max(4.0)).exp()
                } else {
                    1.0
                };
                if len - 1 - k < tail_fade {
                    env *= 0.5
                        - 0.5
                            * ((std::f64::consts::PI * ((len - 1 - k) as f64)) / (tail_fade as f64))
                                .cos();
                }
                shaped[k] *= env;
            }

            let mut peak_abs = 1e-9_f64;
            for &v in &shaped {
                let a = v.abs();
                if a > peak_abs {
                    peak_abs = a;
                }
            }
            let amp_rel = c.amp_rel.unwrap_or(1.10);
            let peak_mul = clamp(c.burst_peak_mul.unwrap_or(6.2), 0.8, 10.5);
            let burst_gain = (amp_rel * ref_rms * peak_mul) / peak_abs;
            for k in 0..len {
                out[i_start + k] += shaped[k] * burst_gain;
            }
            continue;
        }

        if kind == "burst" {
            let core_len = len.saturating_sub(ring_extra).max(4);
            let default_atk_ms = if is_ejective {
                0.55
            } else if is_implosive {
                1.6
            } else {
                1.2
            };
            let atk_n = ((c.attack_ms.unwrap_or(default_atk_ms) * 0.001 * sr_f).round() as usize)
                .max(4);
            let default_decay = if is_ejective { 0.40 } else { 0.46 };
            let tau = ((core_len as f64) * c.decay_frac.unwrap_or(default_decay)).max(2.0);
            for (k, slot) in raw.iter_mut().enumerate() {
                let kk = (k as isize) - (pad as isize);
                let env = if kk < 0 {
                    0.0
                } else if (kk as usize) < atk_n {
                    0.5 - 0.5 * ((std::f64::consts::PI * (kk as f64)) / (atk_n as f64)).cos()
                } else {
                    (-(((kk as usize) - atk_n) as f64) / tau).exp()
                };
                *slot *= env;
            }
            let step_polarity = if is_implosive {
                -0.72
            } else if is_ejective {
                1.85
            } else {
                1.0
            };
            let step_scale = c.step_mix.unwrap_or(0.32) * 0.58 * step_polarity;
            let step_atk = ((0.0011 * sr_f).round() as usize).max(4);
            let step_span = ((0.0042 * sr_f).round() as usize).max(step_atk * 2 + 2);
            for k in 0..step_span {
                if pad + k >= work_len {
                    break;
                }
                let u = (k as f64) / (step_span as f64);
                let win = 0.5 - 0.5 * (TWO_PI * u).cos();
                let bipolar = (TWO_PI * u).sin();
                raw[pad + k] += step_scale * win * bipolar;
            }
        }

        if c.use_jet_model.unwrap_or(false) {
            let bp_low = clamp(c.bp_low.unwrap_or(1800.0), 180.0, 0.43 * sr_f);
            let bp_high = clamp(c.bp_high.unwrap_or(9000.0), bp_low + 280.0, 0.482 * sr_f);
            let hp_stages = c.hp_stages.unwrap_or(2);
            let lp_stages = c.lp_stages.unwrap_or(1);
            let mut bp = vec![0.0; work_len];
            run_bandpass_into(&raw, bp_low, bp_high, sr_f, &mut bp, hp_stages, lp_stages);

            if let Some(zh) = c.zero_hz {
                if zh > 180.0 && zh < 0.44 * sr_f {
                    run_biquad_in_place(
                        &mut bp,
                        biquad_coeffs_peak_eq(
                            zh,
                            sr_f,
                            c.zero_depth_db.unwrap_or(-12.5),
                            c.zero_q.unwrap_or(1.25),
                        ),
                    );
                }
            }

            let p1_start = clamp(c.peak1.unwrap_or(3200.0), 320.0, 0.448 * sr_f);
            let p2_start = clamp(c.peak2.unwrap_or(5400.0), 420.0, 0.45 * sr_f);
            let p1_end = clamp(c.peak1_end.unwrap_or(p1_start), 320.0, 0.448 * sr_f);
            let p2_end = clamp(c.peak2_end.unwrap_or(p2_start), 420.0, 0.45 * sr_f);
            let bw1 = (p1_start * 0.185).max(c.bw1.unwrap_or(p1_start * 0.21));
            let bw2 = (p2_start * 0.195).max(c.bw2.unwrap_or(p2_start * 0.22));

            let has_glide = (p1_end - p1_start).abs() > 5.0 || (p2_end - p2_start).abs() > 5.0;
            let mut p1_vec = Vec::new();
            let mut p2_vec = Vec::new();
            if has_glide {
                p1_vec.resize(work_len, p1_start);
                p2_vec.resize(work_len, p2_start);
                let glide_start_frac = clamp(c.glide_start.unwrap_or(0.38), 0.0, 0.9);
                let denom_len = (len.saturating_sub(1).max(1)) as f64;
                for k in 0..work_len {
                    let u = if k <= pad {
                        0.0
                    } else {
                        clamp(((k - pad) as f64) / denom_len, 0.0, 1.0)
                    };
                    let g = if u <= glide_start_frac {
                        0.0
                    } else {
                        0.5 - 0.5
                            * (std::f64::consts::PI
                                * ((u - glide_start_frac) / (1.0 - glide_start_frac)))
                                .cos()
                    };
                    p1_vec[k] = p1_start + g * (p1_end - p1_start);
                    p2_vec[k] = p2_start + g * (p2_end - p2_start);
                }
            }

            let mut r1 = vec![0.0; work_len];
            let mut r2 = vec![0.0; work_len];
            let p1_track = if has_glide {
                ParamTrack::Slice(&p1_vec)
            } else {
                ParamTrack::Const(p1_start)
            };
            let p2_track = if has_glide {
                ParamTrack::Slice(&p2_vec)
            } else {
                ParamTrack::Const(p2_start)
            };
            run_normal_form_resonator(
                &bp,
                p1_track,
                ParamTrack::Const(bw1),
                sr_f,
                &mut r1,
                None,
                None,
                0.0,
                None,
            );
            run_normal_form_resonator(
                &bp,
                p2_track,
                ParamTrack::Const(bw2),
                sr_f,
                &mut r2,
                None,
                None,
                0.0,
                None,
            );

            let jet_lo = clamp(c.jet_low.unwrap_or(p1_start * 0.86), 400.0, 0.435 * sr_f);
            let jet_hi = clamp(
                c.jet_high.unwrap_or(bp_high.max(p2_start * 1.2)),
                jet_lo + 300.0,
                0.482 * sr_f,
            );
            let mut jet_buf = vec![0.0; work_len];
            run_bandpass_into(&raw, jet_lo, jet_hi, sr_f, &mut jet_buf, 2, 1);
            if c.tilt_db_per_oct.map_or(true, |v| v.abs() > 1e-12) {
                let shelf_hz = clamp((jet_lo * jet_hi).sqrt(), 1400.0, 0.43 * sr_f);
                let sibilant_air_boost = if p1_start >= 3600.0 { 2.8 } else { 1.4 };
                run_biquad_in_place(
                    &mut jet_buf,
                    biquad_coeffs_high_shelf(
                        shelf_hz,
                        sr_f,
                        c.jet_shelf_db.unwrap_or(2.2) + sibilant_air_boost,
                        0.65,
                    ),
                );
            }

            let par_bank_and_gain = tract.map(|tr| {
                let bank = compute_coarticulated_parallel_bank(
                    &bp,
                    tr,
                    i_start,
                    pad,
                    work_len,
                    sr_f,
                    bp_low.min(1600.0),
                    bp_high,
                );
                let gp = rms_normalize_slice(&bank, pad, len);
                (bank, gp)
            });

            let g1 = rms_normalize_slice(&r1, pad, len);
            let g2 = rms_normalize_slice(&r2, pad, len);
            let g_j = rms_normalize_slice(&jet_buf, pad, len);

            let w_par = if par_bank_and_gain.is_some() {
                if p1_start >= 3600.0 {
                    0.30
                } else {
                    0.38
                }
            } else {
                0.0
            };
            let front_scale = 1.0 - 0.42 * w_par;
            let w1 = c.w1.unwrap_or(0.44) * 0.88 * front_scale;
            let w2 = c.w2.unwrap_or(0.32) * front_scale;
            let w_j = (c.jet_mix.unwrap_or(0.3)
                + if p1_start >= 3600.0 { 0.18 } else { 0.12 })
                * front_scale;

            let r3_and_gain = c.peak3.filter(|v| v.is_finite() && *v > 220.0).map(|p3_raw| {
                let p3 = clamp(p3_raw, 320.0, 0.455 * sr_f);
                let bw3 = (p3 * 0.18).max(c.bw3.unwrap_or(p3 * 0.22));
                let mut r3 = vec![0.0; work_len];
                run_normal_form_resonator(
                    &bp,
                    ParamTrack::Const(p3),
                    ParamTrack::Const(bw3),
                    sr_f,
                    &mut r3,
                    None,
                    None,
                    0.0,
                    None,
                );
                let g3 = rms_normalize_slice(&r3, pad, len);
                let w3 = c.w3.unwrap_or(0.22) * front_scale;
                (r3, g3, w3)
            });

            let mut shaped = vec![0.0; len];
            for k in 0..len {
                let mut s = w1 * r1[k + pad] * g1
                    + w2 * r2[k + pad] * g2
                    + w_j * jet_buf[k + pad] * g_j;
                if let Some((ref r3, g3, w3)) = r3_and_gain {
                    s += w3 * r3[k + pad] * g3;
                }
                if let Some((ref bank, g_par)) = par_bank_and_gain {
                    s += w_par * bank[k + pad] * g_par;
                }
                shaped[k] = s;
            }

            let ear_dip_db = clamp(c.ear_dip_db.unwrap_or(-2.2), -3.4, 0.0);
            if ear_dip_db < -0.1 && 3700.0 < 0.44 * sr_f {
                run_biquad_in_place(
                    &mut shaped,
                    biquad_coeffs_peak_eq(c.ear_dip_hz.unwrap_or(3720.0), sr_f, ear_dip_db, 1.28),
                );
            }

            if let Some(slp) = c.soft_lp_hz {
                if slp > 0.0 && slp * 1.06 < 0.48 * sr_f {
                    run_biquad_in_place(
                        &mut shaped,
                        biquad_coeffs_lpf((slp * 1.06).min(0.482 * sr_f), sr_f, 0.64),
                    );
                }
            }

            if c.manner.as_deref() == Some("affricate_asp") {
                let soft_cut = clamp(p2_start * 1.1, 3100.0, 0.455 * sr_f);
                let soft_buf = run_biquad(&shaped, biquad_coeffs_lpf(soft_cut, sr_f, 0.65));
                let hold_f = clamp(c.hold_frac.unwrap_or(0.58), 0.3, 0.82);
                let denom = (len.saturating_sub(1).max(1)) as f64;
                for k in 0..len {
                    let u = (k as f64) / denom;
                    if u > hold_f {
                        let m = 0.5
                            - 0.5
                                * (std::f64::consts::PI * ((u - hold_f) / (1.0 - hold_f))).cos();
                        shaped[k] = shaped[k] * (1.0 - 0.36 * m) + soft_buf[k] * (0.36 * m);
                    }
                }
            }

            let mut env = vec![0.0; len];
            let manner = c
                .manner
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(if kind == "affricate" {
                    "affricate_unasp"
                } else {
                    "fricative_sib"
                });

            if manner == "affricate_unasp" {
                let atk_n = ((c.attack_ms.unwrap_or(0.85) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.09).floor() as usize)
                    .max(2);
                let burst_end = (atk_n + ((0.0055 * sr_f).round() as usize))
                    .min((len as f64 * 0.30).floor() as usize)
                    .max(atk_n + 2);
                let end_floor = clamp(c.end_floor.unwrap_or(0.14), 0.0, 0.45);
                let tail_n = ((0.0045 * sr_f).round() as usize).max(4);
                for k in 0..len {
                    let mut e = if k < atk_n {
                        (0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (atk_n as f64)).cos())
                            * 1.62
                    } else if k <= burst_end {
                        let ub = ((k - atk_n) as f64) / ((burst_end - atk_n).max(1) as f64);
                        1.62 - 0.62 * (0.5 - 0.5 * (std::f64::consts::PI * ub).cos())
                    } else {
                        let denom = len.saturating_sub(1).saturating_sub(burst_end).max(1) as f64;
                        let u = ((k - burst_end) as f64) / denom;
                        end_floor + (1.0 - end_floor) * (1.0 - u).powf(1.35)
                    };
                    if len - 1 - k < tail_n {
                        e *= 0.5
                            - 0.5
                                * ((std::f64::consts::PI * ((len - 1 - k) as f64))
                                    / (tail_n as f64))
                                    .cos();
                    }
                    env[k] = e;
                }
            } else if manner == "affricate_asp" {
                let atk_n = ((c.attack_ms.unwrap_or(0.90) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.08).floor() as usize)
                    .max(2);
                let burst_end = (atk_n + ((0.0055 * sr_f).round() as usize)).max(atk_n + 2);
                let hold_idx = ((len as f64 * clamp(c.hold_frac.unwrap_or(0.60), 0.35, 0.84))
                    .floor() as usize)
                    .max(burst_end + 2);
                let tail_floor = clamp(c.end_floor.unwrap_or(0.22), 0.0, 0.45);
                let tail_n = ((0.0065 * sr_f).round() as usize).max(4);
                for k in 0..len {
                    let mut e = if k < atk_n {
                        (0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (atk_n as f64)).cos())
                            * 1.48
                    } else if k <= burst_end {
                        let ub = ((k - atk_n) as f64) / ((burst_end - atk_n).max(1) as f64);
                        1.48 - 0.44 * (0.5 - 0.5 * (std::f64::consts::PI * ub).cos())
                    } else if k <= hold_idx {
                        let uh = ((k - burst_end) as f64) / ((hold_idx - burst_end).max(1) as f64);
                        1.04 - 0.06 * uh
                    } else {
                        let denom = len.saturating_sub(1).saturating_sub(hold_idx).max(1) as f64;
                        let u = ((k - hold_idx) as f64) / denom;
                        let cos_fade = 0.5 + 0.5 * (std::f64::consts::PI * u.powf(0.84)).cos();
                        tail_floor + (0.98 - tail_floor) * cos_fade
                    };
                    if len - 1 - k < tail_n {
                        e *= 0.5
                            - 0.5
                                * ((std::f64::consts::PI * ((len - 1 - k) as f64))
                                    / (tail_n as f64))
                                    .cos();
                    }
                    env[k] = e;
                }
            } else {
                let atk_n = ((c.attack_ms.unwrap_or(26.0) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.45).floor() as usize)
                    .max(8);
                let rel_n = ((c.release_ms.unwrap_or(23.0) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.45).floor() as usize)
                    .max(8);
                let denom = (len.saturating_sub(1).max(1)) as f64;
                for k in 0..len {
                    let mut e = 1.0;
                    if k < atk_n {
                        let ua = (k as f64) / (atk_n as f64);
                        e = (0.5 - 0.5 * (std::f64::consts::PI * ua).cos()).powf(1.12);
                    } else if k >= len - rel_n {
                        let ur = ((len - 1 - k) as f64) / (rel_n as f64);
                        e = (0.5 - 0.5 * (std::f64::consts::PI * ur).cos()).powf(1.08);
                    }
                    let u_mid = (k as f64) / denom;
                    e *= 0.86 + 0.18 * (std::f64::consts::PI * u_mid.powf(0.88)).sin();
                    env[k] = e;
                }
            }

            let mut env_sq = 0.0;
            for k in 0..len {
                let v = shaped[k] * env[k];
                env_sq += v * v;
            }
            let env_rms = (env_sq / (len as f64)).sqrt();
            if env_rms < 1e-12 {
                continue;
            }

            let amp_rel = c.amp_rel.unwrap_or(0.14);
            let voice_mod = clamp(c.voice_mod.unwrap_or(0.0), 0.0, 0.95);
            let hf_place_lift = 1.0 + 0.34 * clamp((p1_start - 3300.0) / 3800.0, 0.0, 1.0);
            let diffuse_lift = if p1_start < 2200.0 || c.bw1.unwrap_or(0.0) >= 1000.0 {
                1.16
            } else {
                1.0
            };
            let gain = (amp_rel * 0.94 * hf_place_lift * diffuse_lift * ref_rms) / env_rms;

            for k in 0..len {
                let idx = i_start + k;
                let fl = local_flutter.as_ref().map_or(1.0, |f| f[k]);
                let oe = open_env.map_or(0.0, |o| o[idx]);
                let klatt_mod = match tract {
                    Some(tr) if voice_mod <= 0.0 => 0.5 + 0.5 * tr.glottal_mod50[idx],
                    _ => 1.0,
                };
                let vm = if voice_mod > 0.0 && open_env.is_some() {
                    1.0 - voice_mod + voice_mod * 1.45 * oe.max(0.0).powf(0.82)
                } else {
                    klatt_mod
                };
                let tam = eval_trill_am(k);
                out[idx] += shaped[k] * env[k] * gain * fl * vm * tam;
            }
            continue;
        }

        // Non-jet branch: plosive release bursts, aspiration frication, and diffuse fricatives
        let bp_low = clamp(c.bp_low.unwrap_or(1200.0), 160.0, 0.42 * sr_f);
        let bp_high = clamp(c.bp_high.unwrap_or(7400.0), bp_low + 240.0, 0.478 * sr_f);
        let hp_stages = c.hp_stages.unwrap_or(if bp_low >= 1700.0 { 2 } else { 1 });
        let lp_stages = c.lp_stages.unwrap_or(1);
        let mut bp = vec![0.0; work_len];
        run_bandpass_into(&raw, bp_low, bp_high, sr_f, &mut bp, hp_stages, lp_stages);

        if let Some(zh) = c.zero_hz {
            if zh > 150.0 && zh < 0.44 * sr_f {
                let mut z_out = vec![0.0; work_len];
                let mut z_scratch = vec![0.0; work_len];
                let p_ref = clamp(c.peak1.unwrap_or(3200.0), 300.0, 0.448 * sr_f);
                run_pole_zero_branch(
                    &bp,
                    ParamTrack::Const(p_ref),
                    ParamTrack::Const((p_ref * 0.24).max(280.0)),
                    ParamTrack::Const(zh),
                    ParamTrack::Const(c.zero_bw.unwrap_or(340.0)),
                    sr_f,
                    Some(&mut z_scratch),
                    &mut z_out,
                    None,
                );
                bp = z_out;
            }
        }

        let p1_start = clamp(c.peak1.unwrap_or(3200.0), 300.0, 0.448 * sr_f);
        let p2_start = clamp(c.peak2.unwrap_or(5200.0), 400.0, 0.45 * sr_f);
        let p1_end = clamp(c.peak1_end.unwrap_or(p1_start), 300.0, 0.448 * sr_f);
        let p2_end = clamp(c.peak2_end.unwrap_or(p2_start), 400.0, 0.45 * sr_f);
        let bw1 = (p1_start * 0.2).max(c.bw1.unwrap_or((p1_start * 0.2).max(190.0)));
        let bw2 = (p2_start * 0.21).max(c.bw2.unwrap_or((p2_start * 0.22).max(280.0)));

        let has_glide = (p1_end - p1_start).abs() > 5.0 || (p2_end - p2_start).abs() > 5.0;
        let mut p1_vec = Vec::new();
        let mut p2_vec = Vec::new();
        if has_glide {
            p1_vec.resize(work_len, p1_start);
            p2_vec.resize(work_len, p2_start);
            let glide_start_frac = clamp(c.glide_start.unwrap_or(0.45), 0.0, 0.92);
            let denom_len = (len.saturating_sub(1).max(1)) as f64;
            for k in 0..work_len {
                let u = if k <= pad {
                    0.0
                } else {
                    clamp(((k - pad) as f64) / denom_len, 0.0, 1.0)
                };
                let g = if u <= glide_start_frac {
                    0.0
                } else {
                    0.5 - 0.5
                        * (std::f64::consts::PI
                            * ((u - glide_start_frac) / (1.0 - glide_start_frac)))
                            .cos()
                };
                p1_vec[k] = p1_start + g * (p1_end - p1_start);
                p2_vec[k] = p2_start + g * (p2_end - p2_start);
            }
        }

        let mut r1 = vec![0.0; work_len];
        let mut r2 = vec![0.0; work_len];
        let p1_track = if has_glide {
            ParamTrack::Slice(&p1_vec)
        } else {
            ParamTrack::Const(p1_start)
        };
        let p2_track = if has_glide {
            ParamTrack::Slice(&p2_vec)
        } else {
            ParamTrack::Const(p2_start)
        };
        run_normal_form_resonator(
            &bp,
            p1_track,
            ParamTrack::Const(bw1),
            sr_f,
            &mut r1,
            None,
            None,
            0.0,
            None,
        );
        run_normal_form_resonator(
            &bp,
            p2_track,
            ParamTrack::Const(bw2),
            sr_f,
            &mut r2,
            None,
            None,
            0.0,
            None,
        );

        let par_bank_and_gain = tract.map(|tr| {
            let bank = compute_coarticulated_parallel_bank(
                &bp, tr, i_start, pad, work_len, sr_f, bp_low, bp_high,
            );
            let gp = rms_normalize_slice(&bank, pad, len);
            (bank, gp)
        });

        let g1 = rms_normalize_slice(&r1, pad, len);
        let g2 = rms_normalize_slice(&r2, pad, len);
        let g_air = rms_normalize_slice(&bp, pad, len);
        let w_par = if par_bank_and_gain.is_some() {
            0.42
        } else {
            0.0
        };
        let front_scale = 1.0 - 0.45 * w_par;
        let mix2 = c.peak2_mix.unwrap_or(0.34) * front_scale;
        let mix_air = (if kind == "burst" { 0.28 } else { 0.24 }) * front_scale;
        let mix1 = (1.0 - 0.55 * mix2 - 0.5 * mix_air - 0.4 * w_par).max(0.22);

        let r3_and_gain = c.peak3.filter(|v| v.is_finite() && *v > 220.0).map(|p3_raw| {
            let p3 = clamp(p3_raw, 300.0, 0.455 * sr_f);
            let bw3 = (p3 * 0.19).max(c.bw3.unwrap_or((p3 * 0.22).max(260.0)));
            let mut r3 = vec![0.0; work_len];
            run_normal_form_resonator(
                &bp,
                ParamTrack::Const(p3),
                ParamTrack::Const(bw3),
                sr_f,
                &mut r3,
                None,
                None,
                0.0,
                None,
            );
            let g3 = rms_normalize_slice(&r3, pad, len);
            let w3 = c.w3.unwrap_or(0.22) * front_scale;
            (r3, g3, w3)
        });

        let mut shaped = vec![0.0; len];
        for k in 0..len {
            let mut s = mix1 * r1[k + pad] * g1
                + mix2 * r2[k + pad] * g2
                + mix_air * bp[k + pad] * g_air;
            if let Some((ref r3, g3, w3)) = r3_and_gain {
                s += w3 * r3[k + pad] * g3;
            }
            if let Some((ref bank, g_par)) = par_bank_and_gain {
                s += w_par * bank[k + pad] * g_par;
            }
            shaped[k] = s;
        }
        if kind == "burst" {
            run_biquad_in_place(
                &mut shaped,
                biquad_coeffs_hpf((bp_low * 0.68).max(185.0), sr_f, 0.7071),
            );
        }
        if let Some(slp) = c.soft_lp_hz {
            if slp > 0.0 && slp * 1.06 < 0.478 * sr_f {
                run_biquad_in_place(
                    &mut shaped,
                    biquad_coeffs_lpf((slp * 1.06).min(0.48 * sr_f), sr_f, 0.65),
                );
            }
        }

        let amp_rel = c.amp_rel.unwrap_or(0.16);
        let voice_mod = clamp(c.voice_mod.unwrap_or(0.0), 0.0, 0.95);

        if kind == "burst" {
            let mut peak_abs = 1e-9_f64;
            for &v in &shaped {
                let a = v.abs();
                if a > peak_abs {
                    peak_abs = a;
                }
            }
            // Compress extreme single-sample noise crests on ejectives so peak normalization
            // preserves genuinely high perceived ejective burst energy (+6 dB).
            if is_ejective {
                let drive = 2.1;
                let inv_ref = drive / peak_abs;
                peak_abs = 1e-9;
                for slot in shaped.iter_mut() {
                    *slot = (*slot * inv_ref).tanh();
                    let a = slot.abs();
                    if a > peak_abs {
                        peak_abs = a;
                    }
                }
            }
            let peak_cap = if is_ejective { 5.8 } else { 2.8 };
            let peak_mul = clamp(c.burst_peak_mul.unwrap_or(0.8), 0.25, peak_cap);
            let burst_gain = (amp_rel * ref_rms * peak_mul) / peak_abs;
            let head_fade = if is_ejective || c.burst_peak_mul.unwrap_or(0.0) > 1.0 {
                ((0.00045 * sr_f).round() as usize).max(2)
            } else {
                ((0.0008 * sr_f).round() as usize).max(3)
            };
            let tail_fade = ((0.0032 * sr_f).round() as usize).max(5);
            for k in 0..len {
                let w = if k < head_fade {
                    0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (head_fade as f64)).cos()
                } else if len - 1 - k < tail_fade {
                    0.5 - 0.5
                        * ((std::f64::consts::PI * ((len - 1 - k) as f64)) / (tail_fade as f64))
                            .cos()
                } else {
                    1.0
                };
                let fl = local_flutter.as_ref().map_or(1.0, |f| f[k]);
                out[i_start + k] += shaped[k] * burst_gain * w * fl;
            }
            continue;
        }

        let mut sum_sq = 0.0;
        for &v in &shaped {
            sum_sq += v * v;
        }
        let rms = (sum_sq / (len as f64)).sqrt();
        if rms < 1e-12 {
            continue;
        }
        let target_scale = (amp_rel * 0.88 * ref_rms) / rms;

        if kind == "affricate" {
            let atk_n = ((c.attack_ms.unwrap_or(4.5) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.28).floor() as usize)
                .max(5);
            let crest_idx = ((len as f64 * c.crest_frac.unwrap_or(0.28)).floor() as usize).max(atk_n);
            let end_floor = clamp(c.end_floor.unwrap_or(0.14), 0.0, 0.5);
            let tail_n = ((0.0045 * sr_f).round() as usize).max(5);
            for k in 0..len {
                let mut env = if k < atk_n {
                    0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (atk_n as f64)).cos()
                } else if k <= crest_idx {
                    1.0
                } else {
                    let denom = len.saturating_sub(1).saturating_sub(crest_idx).max(1) as f64;
                    let u = ((k - crest_idx) as f64) / denom;
                    let smooth_decay = (1.0 - u).powf(0.95);
                    end_floor * (1.0 - u) + (1.0 - end_floor) * smooth_decay
                };
                if len - 1 - k < tail_n {
                    env *= 0.5
                        - 0.5
                            * ((std::f64::consts::PI * ((len - 1 - k) as f64)) / (tail_n as f64))
                                .cos();
                }
                let idx = i_start + k;
                let fl = local_flutter.as_ref().map_or(1.0, |f| f[k]);
                let klatt_mod = match tract {
                    Some(tr) if voice_mod <= 0.0 => 0.5 + 0.5 * tr.glottal_mod50[idx],
                    _ => 1.0,
                };
                let vm = if let Some(oe) = open_env.filter(|_| voice_mod > 0.0) {
                    1.0 - voice_mod + voice_mod * 1.38 * oe[idx]
                } else {
                    klatt_mod
                };
                let tam = eval_trill_am(k);
                out[idx] += shaped[k] * target_scale * env * fl * vm * tam;
            }
        } else {
            let atk_n = ((c.attack_ms.unwrap_or(20.0) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.44).floor() as usize)
                .max(6);
            let rel_n = ((c.release_ms.unwrap_or(18.0) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.44).floor() as usize)
                .max(6);
            let denom = (len.saturating_sub(1).max(1)) as f64;
            for k in 0..len {
                let mut env = 1.0;
                if k < atk_n {
                    env = 0.5 - 0.5 * ((std::f64::consts::PI * (k as f64)) / (atk_n as f64)).cos();
                } else if k >= len - rel_n {
                    env = 0.5
                        - 0.5
                            * ((std::f64::consts::PI * ((len - 1 - k) as f64)) / (rel_n as f64))
                                .cos();
                }
                let u_mid = (k as f64) / denom;
                env *= 0.9 + 0.14 * (std::f64::consts::PI * u_mid).sin();
                let idx = i_start + k;
                let fl = local_flutter.as_ref().map_or(1.0, |f| f[k]);
                let klatt_mod = match tract {
                    Some(tr) if voice_mod <= 0.0 => 0.5 + 0.5 * tr.glottal_mod50[idx],
                    _ => 1.0,
                };
                let vm = if let Some(oe) = open_env.filter(|_| voice_mod > 0.0) {
                    1.0 - voice_mod + voice_mod * 1.38 * oe[idx]
                } else {
                    klatt_mod
                };
                let tam = eval_trill_am(k);
                out[idx] += shaped[k] * target_scale * env * fl * vm * tam;
            }
        }
    }

    out
}
