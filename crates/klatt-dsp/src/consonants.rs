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
            (0.0055 * sr_f).round() as usize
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

        if kind == "burst" {
            let core_len = len.saturating_sub(ring_extra).max(4);
            let default_atk_ms = if is_click {
                0.28
            } else if is_ejective {
                0.55
            } else if is_implosive {
                1.6
            } else {
                1.2
            };
            let atk_n = ((c.attack_ms.unwrap_or(default_atk_ms) * 0.001 * sr_f).round() as usize)
                .max(if is_click { 2 } else { 4 });
            let default_decay = if is_click {
                0.34
            } else if is_ejective {
                0.40
            } else {
                0.46
            };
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
            if is_click {
                // Rarefaction impulse: sharp negative-pressure cavity pop + damped resonant ring
                let raref_scale = c.step_mix.unwrap_or(0.75) * 2.4;
                let raref_span = ((0.0028 * sr_f).round() as usize).max(10);
                for k in 0..raref_span {
                    if pad + k >= work_len {
                        break;
                    }
                    let u = (k as f64) / (raref_span as f64);
                    let env_d = (-2.6 * u).exp() * (0.5 - 0.5 * (TWO_PI * u.min(0.5)).cos());
                    let asym = -(std::f64::consts::PI * u * 1.5).sin()
                        + 0.55 * (TWO_PI * u * 1.8).sin();
                    raw[pad + k] += raref_scale * env_d * asym;
                }
            } else {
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
            // Compress extreme single-sample noise crests on clicks/ejectives so peak normalization
            // preserves genuinely high perceived burst energy (+8..12 dB click pop / +6 dB ejective).
            if is_click || is_ejective {
                let drive = if is_click { 2.8 } else { 2.1 };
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
            let peak_cap = if is_click {
                10.0
            } else if is_ejective {
                5.8
            } else {
                2.8
            };
            let peak_mul = clamp(c.burst_peak_mul.unwrap_or(0.8), 0.25, peak_cap);
            let burst_gain = (amp_rel * ref_rms * peak_mul) / peak_abs;
            let head_fade = if is_click {
                ((0.00022 * sr_f).round() as usize).max(2)
            } else if is_ejective || c.burst_peak_mul.unwrap_or(0.0) > 1.0 {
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
