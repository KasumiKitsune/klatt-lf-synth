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
    const REF_SR: f64 = 24000.0;
    let sr_scale = if sr.is_finite() && sr > 0.0 {
        clamp(sr / REF_SR, 0.05, 8.0)
    } else {
        1.0
    };
    let diff_gain = 1.35 * sr_scale;
    let mut prev = lp[0];
    for i in 0..work_len {
        let x = lp[i];
        let diff = x - prev;
        prev = x;
        raw[i] = diff_gain * diff + 0.22 * x;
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
    if work_len == 0
        || n_total == 0
        || tract.f3_arr.len() != n_total
        || tract.f4_arr.len() != n_total
        || tract.f5_arr.len() != n_total
        || tract.f6_arr.len() != n_total
        || tract.bw2_arr.len() != n_total
        || tract.bw3_arr.len() != n_total
        || tract.bw4_arr.len() != n_total
        || tract.bw5_arr.len() != n_total
        || tract.bw6_arr.len() != n_total
        || tract.period_boundary.len() != n_total
    {
        return vec![0.0; work_len];
    }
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

#[inline]
fn sanitize_opt_f64(v: Option<f64>, default: f64, lo: f64, hi: f64) -> f64 {
    let x = match v {
        Some(val) if val.is_finite() => val,
        _ => default,
    };
    clamp(x, lo, hi)
}

#[inline]
fn sanitize_freq(v: Option<f64>, default: f64, min_hz: f64, max_nyq_frac: f64, sr_f: f64) -> f64 {
    let hi = (max_nyq_frac * sr_f).max(1.0);
    let lo = min_hz.min(hi);
    sanitize_opt_f64(v, default, lo, hi)
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn sanitize_band_bounds(
    raw_lo: Option<f64>,
    default_lo: f64,
    min_lo: f64,
    max_lo_frac: f64,
    raw_hi: Option<f64>,
    default_hi: f64,
    min_gap: f64,
    max_hi_frac: f64,
    sr_f: f64,
) -> (f64, f64) {
    let hi_max = (max_hi_frac * sr_f).max(2.0);
    let gap = min_gap.min(hi_max * 0.25);
    let lo_max = (max_lo_frac * sr_f).min(hi_max - gap).max(1.0);
    let lo_min = min_lo.min(lo_max);
    let lo = sanitize_opt_f64(raw_lo, default_lo, lo_min, lo_max);
    let hi_min = (lo + gap).min(hi_max);
    let hi = sanitize_opt_f64(raw_hi, default_hi, hi_min, hi_max);
    (lo, hi)
}

#[inline]
fn time_to_sample_index(t: f64, sr_f: f64, n: usize, ceil: bool) -> Option<usize> {
    if t.is_nan() {
        return None;
    }
    if !t.is_finite() {
        return Some(if t.is_sign_positive() { n } else { 0 });
    }
    let scaled = t * sr_f;
    if !scaled.is_finite() {
        return Some(if scaled.is_sign_positive() { n } else { 0 });
    }
    let rounded = if ceil { scaled.ceil() } else { scaled.floor() };
    if rounded <= 0.0 {
        Some(0)
    } else if rounded >= n as f64 {
        Some(n)
    } else {
        Some(rounded as usize)
    }
}

struct SanitizedConsonant<'a> {
    kind: &'a str,
    manner: Option<&'a str>,
    transient_mode: &'a str,
    i_start: usize,
    len: usize,
    ring_extra: usize,
    use_jet_model: bool,
    trill_mod_hz: f64,
    trill_mod_depth: f64,
    attack_ms: Option<f64>,
    release_ms: Option<f64>,
    decay_frac: Option<f64>,
    step_mix: f64,
    burst_peak_mul: Option<f64>,
    bp_low: f64,
    bp_high: f64,
    hp_stages: u32,
    lp_stages: u32,
    zero_hz: Option<f64>,
    zero_depth_db: f64,
    zero_q: f64,
    zero_bw: f64,
    peak1: f64,
    peak2: f64,
    peak1_end: f64,
    peak2_end: f64,
    peak3: Option<f64>,
    bw1: Option<f64>,
    bw2: Option<f64>,
    bw3: Option<f64>,
    glide_start: Option<f64>,
    jet_low: f64,
    jet_high: f64,
    apply_jet_shelf: bool,
    jet_shelf_db: f64,
    w1: Option<f64>,
    w2: Option<f64>,
    w3: Option<f64>,
    jet_mix: f64,
    peak2_mix: f64,
    ear_dip_db: f64,
    ear_dip_hz: f64,
    soft_lp_hz: Option<f64>,
    hold_frac: Option<f64>,
    end_floor: Option<f64>,
    crest_frac: f64,
    amp_rel: f64,
    voice_mod: f64,
}

impl<'a> SanitizedConsonant<'a> {
    fn from_descriptor(c: &'a ConsonantDescriptor, n: usize, sr_f: f64) -> Option<Self> {
        let kind = c
            .kind
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("fricative");
        let manner = c.manner.as_deref().filter(|s| !s.is_empty());
        let transient_mode = c.transient_mode.as_deref().unwrap_or("pulmonic");
        let is_click_burst = transient_mode == "click" && kind == "burst";
        let use_jet_model = c.use_jet_model.unwrap_or(false);

        let i_start = time_to_sample_index(c.start, sr_f, n, false)?;
        let ring_extra = if kind == "burst" {
            if transient_mode == "click" {
                (0.011 * sr_f).round() as usize
            } else {
                (0.0055 * sr_f).round() as usize
            }
        } else {
            0
        };
        let i_end_raw = time_to_sample_index(c.end, sr_f, n, true)?;
        let i_end = i_end_raw.saturating_add(ring_extra).min(n);
        if i_end <= i_start.saturating_add(5) {
            return None;
        }
        let len = i_end - i_start;

        let trill_mod_hz = c
            .trill_mod_hz
            .filter(|v| v.is_finite() && *v >= 8.0 && *v <= 75.0)
            .unwrap_or(0.0);
        let trill_mod_depth = c
            .trill_mod_depth
            .filter(|v| v.is_finite())
            .map(|v| clamp(v, 0.0, 0.96))
            .unwrap_or(0.0);

        let (bp_low, bp_high) = if use_jet_model {
            sanitize_band_bounds(
                c.bp_low, 1800.0, 180.0, 0.43, c.bp_high, 9000.0, 280.0, 0.482, sr_f,
            )
        } else {
            sanitize_band_bounds(
                c.bp_low, 1200.0, 160.0, 0.42, c.bp_high, 7400.0, 240.0, 0.478, sr_f,
            )
        };

        let default_hp_stages = if use_jet_model || bp_low >= 1700.0 {
            2
        } else {
            1
        };
        let hp_stages = c.hp_stages.unwrap_or(default_hp_stages).clamp(1, 8);
        let lp_stages = c.lp_stages.unwrap_or(1).min(8);

        let (peak1, peak2, peak1_end, peak2_end, peak3) = if is_click_burst {
            let p1 = sanitize_freq(c.peak1, 1360.0, 420.0, 0.44, sr_f);
            let p2 = sanitize_freq(c.peak2, 2400.0, 650.0, 0.45, sr_f);
            let p3 = c
                .peak3
                .filter(|v| v.is_finite() && *v > 320.0)
                .map(|v| sanitize_freq(Some(v), v, 420.0, 0.455, sr_f));
            (p1, p2, p1, p2, p3)
        } else if use_jet_model {
            let p1 = sanitize_freq(c.peak1, 3200.0, 320.0, 0.448, sr_f);
            let p2 = sanitize_freq(c.peak2, 5400.0, 420.0, 0.45, sr_f);
            let p1_e = sanitize_freq(c.peak1_end, p1, 320.0, 0.448, sr_f);
            let p2_e = sanitize_freq(c.peak2_end, p2, 420.0, 0.45, sr_f);
            let p3 = c
                .peak3
                .filter(|v| v.is_finite() && *v > 220.0)
                .map(|v| sanitize_freq(Some(v), v, 320.0, 0.455, sr_f));
            (p1, p2, p1_e, p2_e, p3)
        } else {
            let p1 = sanitize_freq(c.peak1, 3200.0, 300.0, 0.448, sr_f);
            let p2 = sanitize_freq(c.peak2, 5200.0, 400.0, 0.45, sr_f);
            let p1_e = sanitize_freq(c.peak1_end, p1, 300.0, 0.448, sr_f);
            let p2_e = sanitize_freq(c.peak2_end, p2, 400.0, 0.45, sr_f);
            let p3 = c
                .peak3
                .filter(|v| v.is_finite() && *v > 220.0)
                .map(|v| sanitize_freq(Some(v), v, 300.0, 0.455, sr_f));
            (p1, p2, p1_e, p2_e, p3)
        };

        let (jet_low, jet_high) = sanitize_band_bounds(
            c.jet_low,
            peak1 * 0.86,
            400.0,
            0.435,
            c.jet_high,
            bp_high.max(peak2 * 1.2),
            300.0,
            0.482,
            sr_f,
        );

        let zero_min_hz = if is_click_burst {
            350.0
        } else if use_jet_model {
            180.0
        } else {
            150.0
        };
        let zero_hz = c
            .zero_hz
            .filter(|v| v.is_finite() && *v > zero_min_hz && *v < 0.44 * sr_f);
        let zero_depth_db = if is_click_burst {
            sanitize_opt_f64(c.zero_depth_db, -6.5, -9.5, -2.0)
        } else {
            sanitize_opt_f64(c.zero_depth_db, -12.5, -36.0, 12.0)
        };
        let zero_q = sanitize_opt_f64(c.zero_q, 1.25, 0.2, 20.0);
        let zero_bw = sanitize_opt_f64(c.zero_bw, 340.0, 40.0, 4000.0);

        let default_amp_rel = if is_click_burst {
            1.10
        } else if use_jet_model {
            0.14
        } else {
            0.16
        };
        let amp_rel = sanitize_opt_f64(c.amp_rel, default_amp_rel, 0.0, 10.0);

        Some(Self {
            kind,
            manner,
            transient_mode,
            i_start,
            len,
            ring_extra,
            use_jet_model,
            trill_mod_hz,
            trill_mod_depth,
            attack_ms: c
                .attack_ms
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 1000.0)),
            release_ms: c
                .release_ms
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 1000.0)),
            decay_frac: c
                .decay_frac
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.01, 10.0)),
            step_mix: sanitize_opt_f64(c.step_mix, 0.32, 0.0, 4.0),
            burst_peak_mul: c
                .burst_peak_mul
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 12.0)),
            bp_low,
            bp_high,
            hp_stages,
            lp_stages,
            zero_hz,
            zero_depth_db,
            zero_q,
            zero_bw,
            peak1,
            peak2,
            peak1_end,
            peak2_end,
            peak3,
            bw1: c
                .bw1
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 20.0, 12000.0)),
            bw2: c
                .bw2
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 20.0, 12000.0)),
            bw3: c
                .bw3
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 20.0, 12000.0)),
            glide_start: c
                .glide_start
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 0.95)),
            jet_low,
            jet_high,
            apply_jet_shelf: c
                .tilt_db_per_oct
                .is_none_or(|v| v.is_finite() && v.abs() > 1e-12),
            jet_shelf_db: sanitize_opt_f64(c.jet_shelf_db, 2.2, -24.0, 24.0),
            w1: c.w1.filter(|v| v.is_finite()).map(|v| clamp(v, 0.0, 4.0)),
            w2: c.w2.filter(|v| v.is_finite()).map(|v| clamp(v, 0.0, 4.0)),
            w3: c.w3.filter(|v| v.is_finite()).map(|v| clamp(v, 0.0, 4.0)),
            jet_mix: sanitize_opt_f64(c.jet_mix, 0.3, 0.0, 4.0),
            peak2_mix: sanitize_opt_f64(c.peak2_mix, 0.34, 0.0, 4.0),
            ear_dip_db: sanitize_opt_f64(c.ear_dip_db, -2.2, -3.4, 0.0),
            ear_dip_hz: sanitize_freq(c.ear_dip_hz, 3720.0, 80.0, 0.44, sr_f),
            soft_lp_hz: c.soft_lp_hz.filter(|v| v.is_finite() && *v > 0.0),
            hold_frac: c
                .hold_frac
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 1.0)),
            end_floor: c
                .end_floor
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 0.5)),
            crest_frac: sanitize_opt_f64(c.crest_frac, 0.28, 0.0, 1.0),
            amp_rel,
            voice_mod: sanitize_opt_f64(c.voice_mod, 0.0, 0.0, 0.95),
        })
    }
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
    if consonants.is_empty() || !ref_rms.is_finite() || ref_rms <= 1e-8 || n == 0 || sr == 0 {
        return out;
    }
    let sr_f = sr as f64;

    for (c_idx, raw_c) in consonants.iter().enumerate() {
        let Some(s) = SanitizedConsonant::from_descriptor(raw_c, n, sr_f) else {
            continue;
        };
        let kind = s.kind;
        let i_start = s.i_start;
        let ring_extra = s.ring_extra;
        let len = s.len;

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

        let t_mode = s.transient_mode;
        let is_click = t_mode == "click";
        let is_ejective = t_mode == "ejective";
        let is_implosive = t_mode == "implosive";
        let trill_mod_hz = s.trill_mod_hz;
        let trill_mod_depth = s.trill_mod_depth;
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
            let is_affricated = s.use_jet_model;
            let p1 = s.peak1;
            let p2 = s.peak2;
            let bw1 = clamp(s.bw1.unwrap_or(110.0), 75.0, 980.0);
            let bw2 = clamp(s.bw2.unwrap_or(180.0), 105.0, 1450.0);

            // Identify click place from explicit manner tag (compiler.rs) or acoustic signature (unit tests).
            let click_place: u8 = match s.manner {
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
                        vec![(0.0, 1.00, 0.38), (1.65, 0.38, 0.32)],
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
                let jitter_ms = if p_idx == 0 {
                    0.0
                } else {
                    next_jitter() * 0.22
                };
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
            let p1_start = sanitize_freq(Some(p1 * chirp_start_mul), p1, 420.0, 0.45, sr_f);
            let p1_end = sanitize_freq(Some(p1 * chirp_end_mul), p1, 380.0, 0.44, sr_f);
            let p2_start = sanitize_freq(
                Some(p2 * (1.0 + 0.72 * (chirp_start_mul - 1.0))),
                p2,
                620.0,
                0.455,
                sr_f,
            );
            let p2_end = sanitize_freq(
                Some(p2 * (1.0 - 0.65 * (1.0 - chirp_end_mul))),
                p2,
                560.0,
                0.45,
                sr_f,
            );

            let (body_f0, body_f1, body_bw, w_body) = match click_place {
                0 => (
                    clamp(p1 * 0.92, 740.0, 960.0),
                    clamp(p1 * 0.68, 560.0, 740.0),
                    125.0,
                    0.28,
                ),
                1 => (1650.0, 1480.0, 300.0, 0.05),
                2 => (
                    clamp(p1 * 0.96, 980.0, 1280.0),
                    clamp(p1 * 0.74, 760.0, 1020.0),
                    135.0,
                    0.16,
                ),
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

            let r3_opt = s.peak3.map(|p3| {
                let bw3 = clamp(s.bw3.unwrap_or(480.0), 180.0, 1600.0);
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
                let w3 = clamp(s.w3.unwrap_or(0.16), 0.04, 0.45);
                (r3, pn3, w3)
            });

            let w1 = clamp(s.w1.unwrap_or(0.66), 0.15, 0.88);
            let w2 = clamp(s.w2.unwrap_or(0.28), 0.08, 0.65);

            let mut shaped = vec![0.0_f64; len];
            for k in 0..len {
                let mut s_val = w1 * r1[k + pad] * pn1
                    + w2 * r2[k + pad] * pn2
                    + w_body * r_body[k + pad] * pn_body;
                if let Some((ref r3, pn3, w3)) = r3_opt {
                    s_val += w3 * r3[k + pad] * pn3;
                }
                shaped[k] = s_val;
            }

            #[allow(clippy::approx_constant)]
            run_biquad_in_place(
                &mut shaped,
                biquad_coeffs_hpf(240.0_f64.min(0.45 * sr_f), sr_f, 0.7071),
            );
            if let Some(zh) = s.zero_hz {
                run_biquad_in_place(
                    &mut shaped,
                    biquad_coeffs_peak_eq(zh, sr_f, s.zero_depth_db, 1.35),
                );
            }
            if let Some(slp) = s.soft_lp_hz {
                if slp < 0.475 * sr_f {
                    run_biquad_in_place(&mut shaped, biquad_coeffs_lpf(slp, sr_f, 0.68));
                }
            }

            // Gentle post-pulse tail decay so narrow cavity modes ring out naturally for 5-9 cycles
            // (tau ~ 3.8-5.5 ms) instead of getting choked into a 2-cycle [t] tick.
            let decay_tau = match click_place {
                2 => 0.018 * sr_f,  // [ǃ] let 85-95 Hz woody cavity mode ring naturally 6-9 cycles
                3 => 0.016 * sr_f,  // [ǂ] let 95-105 Hz palatal snap ring cleanly 6-9 cycles
                0 => 0.012 * sr_f,  // [ʘ] warm lip-cavity ring after last peel snap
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
                            * ((std::f64::consts::PI * ((len - 1 - k) as f64))
                                / (tail_fade as f64))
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
            let amp_rel = s.amp_rel;
            let peak_mul = clamp(s.burst_peak_mul.unwrap_or(6.2), 0.8, 10.5);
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
            let atk_n =
                ((s.attack_ms.unwrap_or(default_atk_ms) * 0.001 * sr_f).round() as usize).max(4);
            let default_decay = if is_ejective { 0.40 } else { 0.46 };
            let tau = ((core_len as f64) * s.decay_frac.unwrap_or(default_decay)).max(2.0);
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
            let step_scale = s.step_mix * 0.58 * step_polarity;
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

        if s.use_jet_model {
            let bp_low = s.bp_low;
            let bp_high = s.bp_high;
            let hp_stages = s.hp_stages;
            let lp_stages = s.lp_stages;
            let mut bp = vec![0.0; work_len];
            run_bandpass_into(&raw, bp_low, bp_high, sr_f, &mut bp, hp_stages, lp_stages);

            if let Some(zh) = s.zero_hz {
                run_biquad_in_place(
                    &mut bp,
                    biquad_coeffs_peak_eq(zh, sr_f, s.zero_depth_db, s.zero_q),
                );
            }

            let p1_start = s.peak1;
            let p2_start = s.peak2;
            let p1_end = s.peak1_end;
            let p2_end = s.peak2_end;
            let bw1 = (p1_start * 0.185).max(s.bw1.unwrap_or(p1_start * 0.21));
            let bw2 = (p2_start * 0.195).max(s.bw2.unwrap_or(p2_start * 0.22));

            let has_glide = (p1_end - p1_start).abs() > 5.0 || (p2_end - p2_start).abs() > 5.0;
            let mut p1_vec = Vec::new();
            let mut p2_vec = Vec::new();
            if has_glide {
                p1_vec.resize(work_len, p1_start);
                p2_vec.resize(work_len, p2_start);
                let glide_start_frac = clamp(s.glide_start.unwrap_or(0.38), 0.0, 0.9);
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

            let jet_lo = s.jet_low;
            let jet_hi = s.jet_high;
            let mut jet_buf = vec![0.0; work_len];
            run_bandpass_into(&raw, jet_lo, jet_hi, sr_f, &mut jet_buf, 2, 1);
            if s.apply_jet_shelf {
                let shelf_hz =
                    sanitize_freq(Some((jet_lo * jet_hi).sqrt()), 1400.0, 1400.0, 0.43, sr_f);
                let sibilant_air_boost = if p1_start >= 3600.0 { 2.8 } else { 1.4 };
                let shelf_gain_db = clamp(s.jet_shelf_db + sibilant_air_boost, -24.0, 24.0);
                run_biquad_in_place(
                    &mut jet_buf,
                    biquad_coeffs_high_shelf(shelf_hz, sr_f, shelf_gain_db, 0.65),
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
            let w1 = s.w1.unwrap_or(0.44) * 0.88 * front_scale;
            let w2 = s.w2.unwrap_or(0.32) * front_scale;
            let w_j = (s.jet_mix + if p1_start >= 3600.0 { 0.18 } else { 0.12 }) * front_scale;

            let r3_and_gain = s.peak3.map(|p3| {
                let bw3 = (p3 * 0.18).max(s.bw3.unwrap_or(p3 * 0.22));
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
                let w3 = s.w3.unwrap_or(0.22) * front_scale;
                (r3, g3, w3)
            });

            let mut shaped = vec![0.0; len];
            for k in 0..len {
                let mut s_val =
                    w1 * r1[k + pad] * g1 + w2 * r2[k + pad] * g2 + w_j * jet_buf[k + pad] * g_j;
                if let Some((ref r3, g3, w3)) = r3_and_gain {
                    s_val += w3 * r3[k + pad] * g3;
                }
                if let Some((ref bank, g_par)) = par_bank_and_gain {
                    s_val += w_par * bank[k + pad] * g_par;
                }
                shaped[k] = s_val;
            }

            let ear_dip_db = s.ear_dip_db;
            if ear_dip_db < -0.1 && 3700.0 < 0.44 * sr_f {
                run_biquad_in_place(
                    &mut shaped,
                    biquad_coeffs_peak_eq(s.ear_dip_hz, sr_f, ear_dip_db, 1.28),
                );
            }

            if let Some(slp) = s.soft_lp_hz {
                if slp * 1.06 < 0.48 * sr_f {
                    run_biquad_in_place(
                        &mut shaped,
                        biquad_coeffs_lpf((slp * 1.06).min(0.482 * sr_f), sr_f, 0.64),
                    );
                }
            }

            if s.manner == Some("affricate_asp") {
                let soft_cut = sanitize_freq(Some(p2_start * 1.1), 3100.0, 3100.0, 0.455, sr_f);
                let soft_buf = run_biquad(&shaped, biquad_coeffs_lpf(soft_cut, sr_f, 0.65));
                let hold_f = clamp(s.hold_frac.unwrap_or(0.58), 0.3, 0.82);
                let denom = (len.saturating_sub(1).max(1)) as f64;
                for k in 0..len {
                    let u = (k as f64) / denom;
                    if u > hold_f {
                        let m = 0.5
                            - 0.5 * (std::f64::consts::PI * ((u - hold_f) / (1.0 - hold_f))).cos();
                        shaped[k] = shaped[k] * (1.0 - 0.36 * m) + soft_buf[k] * (0.36 * m);
                    }
                }
            }

            let mut env = vec![0.0; len];
            let manner = s.manner.unwrap_or(if kind == "affricate" {
                "affricate_unasp"
            } else {
                "fricative_sib"
            });

            if manner == "affricate_unasp" {
                let atk_n = ((s.attack_ms.unwrap_or(0.85) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.09).floor() as usize)
                    .max(2);
                let burst_end = (atk_n + ((0.0055 * sr_f).round() as usize))
                    .min((len as f64 * 0.30).floor() as usize)
                    .max(atk_n + 2);
                let end_floor = clamp(s.end_floor.unwrap_or(0.14), 0.0, 0.45);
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
                let atk_n = ((s.attack_ms.unwrap_or(0.90) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.08).floor() as usize)
                    .max(2);
                let burst_end = (atk_n + ((0.0055 * sr_f).round() as usize)).max(atk_n + 2);
                let hold_idx = ((len as f64 * clamp(s.hold_frac.unwrap_or(0.60), 0.35, 0.84))
                    .floor() as usize)
                    .max(burst_end + 2);
                let tail_floor = clamp(s.end_floor.unwrap_or(0.22), 0.0, 0.45);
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
                let max_fade = (len / 2).max(1);
                let atk_n = ((s.attack_ms.unwrap_or(26.0) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.45).floor() as usize)
                    .max(8)
                    .min(max_fade);
                let rel_n = ((s.release_ms.unwrap_or(23.0) * 0.001 * sr_f).round() as usize)
                    .min((len as f64 * 0.45).floor() as usize)
                    .max(8)
                    .min(max_fade);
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

            let amp_rel = s.amp_rel;
            let voice_mod = s.voice_mod;
            let hf_place_lift = 1.0 + 0.34 * clamp((p1_start - 3300.0) / 3800.0, 0.0, 1.0);
            let diffuse_lift = if p1_start < 2200.0 || s.bw1.unwrap_or(0.0) >= 1000.0 {
                1.16
            } else {
                1.0
            };
            let gain = (amp_rel * 0.94 * hf_place_lift * diffuse_lift * ref_rms) / env_rms;

            for k in 0..len {
                let idx = i_start + k;
                let fl = local_flutter.as_ref().map_or(1.0, |f| f[k]);
                let oe = open_env
                    .and_then(|o| o.get(idx).copied())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let klatt_mod = match tract {
                    Some(tr) if voice_mod <= 0.0 && idx < tr.glottal_mod50.len() => {
                        let gm = tr.glottal_mod50[idx];
                        if gm.is_finite() {
                            0.5 + 0.5 * gm
                        } else {
                            1.0
                        }
                    }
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
        let bp_low = s.bp_low;
        let bp_high = s.bp_high;
        let hp_stages = s.hp_stages;
        let lp_stages = s.lp_stages;
        let mut bp = vec![0.0; work_len];
        run_bandpass_into(&raw, bp_low, bp_high, sr_f, &mut bp, hp_stages, lp_stages);

        if let Some(zh) = s.zero_hz {
            let mut z_out = vec![0.0; work_len];
            let mut z_scratch = vec![0.0; work_len];
            let p_ref = s.peak1;
            run_pole_zero_branch(
                &bp,
                ParamTrack::Const(p_ref),
                ParamTrack::Const((p_ref * 0.24).max(280.0)),
                ParamTrack::Const(zh),
                ParamTrack::Const(s.zero_bw),
                sr_f,
                Some(&mut z_scratch),
                &mut z_out,
                None,
            );
            bp = z_out;
        }

        let p1_start = s.peak1;
        let p2_start = s.peak2;
        let p1_end = s.peak1_end;
        let p2_end = s.peak2_end;
        let bw1 = (p1_start * 0.2).max(s.bw1.unwrap_or((p1_start * 0.2).max(190.0)));
        let bw2 = (p2_start * 0.21).max(s.bw2.unwrap_or((p2_start * 0.22).max(280.0)));

        let has_glide = (p1_end - p1_start).abs() > 5.0 || (p2_end - p2_start).abs() > 5.0;
        let mut p1_vec = Vec::new();
        let mut p2_vec = Vec::new();
        if has_glide {
            p1_vec.resize(work_len, p1_start);
            p2_vec.resize(work_len, p2_start);
            let glide_start_frac = clamp(s.glide_start.unwrap_or(0.45), 0.0, 0.92);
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
        let mix2 = s.peak2_mix * front_scale;
        let mix_air = (if kind == "burst" { 0.28 } else { 0.24 }) * front_scale;
        let mix1 = (1.0 - 0.55 * mix2 - 0.5 * mix_air - 0.4 * w_par).max(0.22);

        let r3_and_gain = s.peak3.map(|p3| {
            let bw3 = (p3 * 0.19).max(s.bw3.unwrap_or((p3 * 0.22).max(260.0)));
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
            let w3 = s.w3.unwrap_or(0.22) * front_scale;
            (r3, g3, w3)
        });

        let mut shaped = vec![0.0; len];
        for k in 0..len {
            let mut s_val =
                mix1 * r1[k + pad] * g1 + mix2 * r2[k + pad] * g2 + mix_air * bp[k + pad] * g_air;
            if let Some((ref r3, g3, w3)) = r3_and_gain {
                s_val += w3 * r3[k + pad] * g3;
            }
            if let Some((ref bank, g_par)) = par_bank_and_gain {
                s_val += w_par * bank[k + pad] * g_par;
            }
            shaped[k] = s_val;
        }
        if kind == "burst" {
            let hpf_hz = (bp_low * 0.68)
                .max(185.0_f64.min(0.45 * sr_f))
                .min(0.45 * sr_f);
            #[allow(clippy::approx_constant)]
            run_biquad_in_place(&mut shaped, biquad_coeffs_hpf(hpf_hz, sr_f, 0.7071));
        }
        if let Some(slp) = s.soft_lp_hz {
            if slp * 1.06 < 0.478 * sr_f {
                run_biquad_in_place(
                    &mut shaped,
                    biquad_coeffs_lpf((slp * 1.06).min(0.48 * sr_f), sr_f, 0.65),
                );
            }
        }

        let amp_rel = s.amp_rel;
        let voice_mod = s.voice_mod;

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
            let peak_mul = clamp(s.burst_peak_mul.unwrap_or(0.8), 0.25, peak_cap);
            let burst_gain = (amp_rel * ref_rms * peak_mul) / peak_abs;
            let head_fade = if is_ejective || s.burst_peak_mul.unwrap_or(0.0) > 1.0 {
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
            let atk_n = ((s.attack_ms.unwrap_or(4.5) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.28).floor() as usize)
                .max(5);
            let crest_idx = ((len as f64 * s.crest_frac).floor() as usize).max(atk_n);
            let end_floor = clamp(s.end_floor.unwrap_or(0.14), 0.0, 0.5);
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
                    Some(tr) if voice_mod <= 0.0 && idx < tr.glottal_mod50.len() => {
                        let gm = tr.glottal_mod50[idx];
                        if gm.is_finite() {
                            0.5 + 0.5 * gm
                        } else {
                            1.0
                        }
                    }
                    _ => 1.0,
                };
                let vm = if let Some(oe) = open_env.filter(|_| voice_mod > 0.0) {
                    let oe_val = oe
                        .get(idx)
                        .copied()
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    1.0 - voice_mod + voice_mod * 1.38 * oe_val
                } else {
                    klatt_mod
                };
                let tam = eval_trill_am(k);
                out[idx] += shaped[k] * target_scale * env * fl * vm * tam;
            }
        } else {
            let max_fade = (len / 2).max(1);
            let atk_n = ((s.attack_ms.unwrap_or(20.0) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.44).floor() as usize)
                .max(6)
                .min(max_fade);
            let rel_n = ((s.release_ms.unwrap_or(18.0) * 0.001 * sr_f).round() as usize)
                .min((len as f64 * 0.44).floor() as usize)
                .max(6)
                .min(max_fade);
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
                    Some(tr) if voice_mod <= 0.0 && idx < tr.glottal_mod50.len() => {
                        let gm = tr.glottal_mod50[idx];
                        if gm.is_finite() {
                            0.5 + 0.5 * gm
                        } else {
                            1.0
                        }
                    }
                    _ => 1.0,
                };
                let vm = if let Some(oe) = open_env.filter(|_| voice_mod > 0.0) {
                    let oe_val = oe
                        .get(idx)
                        .copied()
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0);
                    1.0 - voice_mod + voice_mod * 1.38 * oe_val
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

#[cfg(test)]
mod tests {
    use super::*;
    use klatt_types::{SynthesisKnot, SynthesisPlan, SynthesizePlanOptions};

    fn assert_all_finite(samples: &[f64], label: &str) {
        let bad = samples.iter().filter(|v| !v.is_finite()).count();
        assert_eq!(
            bad,
            0,
            "{label}: expected 0 non-finite samples, found {bad}/{}",
            samples.len()
        );
    }

    #[test]
    fn test_case_09_burst_infinite_end_does_not_overflow_or_emit_nan() {
        let sr = 24000;
        let n = 2400;
        for transient_mode in [
            None,
            Some("click".to_string()),
            Some("ejective".to_string()),
        ] {
            let desc = ConsonantDescriptor {
                kind: Some("burst".to_string()),
                transient_mode,
                start: 0.01,
                end: f64::INFINITY,
                peak1: Some(2800.0),
                peak2: Some(4600.0),
                amp_rel: Some(0.35),
                ..Default::default()
            };
            let track = synthesize_consonant_track(&[desc], n, sr, 0.18, true, 42, None, None);
            assert_eq!(track.len(), n);
            assert_all_finite(&track, "case_09 burst end=Inf");
            let peak = track.iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
            assert!(peak > 0.0, "expected audible finite burst output");
        }

        // Also test synthesize_from_plan end-to-end with end = INFINITY
        let plan = SynthesisPlan {
            duration: 0.1,
            f0_ref: 180.0,
            vt_scale: 1.0,
            seed: 9,
            knots: vec![
                SynthesisKnot {
                    t: 0.0,
                    f0: Some(180.0),
                    av: Some(0.6),
                    ..Default::default()
                },
                SynthesisKnot {
                    t: 0.1,
                    f0: Some(180.0),
                    av: Some(0.6),
                    ..Default::default()
                },
            ],
            consonants: vec![ConsonantDescriptor {
                kind: Some("burst".to_string()),
                start: 0.02,
                end: f64::INFINITY,
                amp_rel: Some(0.3),
                ..Default::default()
            }],
            ..Default::default()
        };
        let opts = SynthesizePlanOptions {
            sample_rate: Some(24000),
            ..Default::default()
        };
        let out = crate::synthesize_from_plan(&plan, Some(&opts));
        assert!(
            out.pcm.iter().all(|v| v.is_finite()),
            "synthesize_from_plan emitted non-finite PCM on burst end=Inf"
        );
    }

    #[test]
    fn test_case_10_jet_model_unclamped_biquad_and_gain_params_produce_zero_nans() {
        let sr = 24000;
        let n = 2400;

        let cases = [
            ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                start: 0.01,
                end: 0.08,
                use_jet_model: Some(true),
                zero_hz: Some(2600.0),
                zero_q: Some(0.0),
                zero_depth_db: Some(-12.5),
                ..Default::default()
            },
            ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                start: 0.01,
                end: 0.08,
                use_jet_model: Some(true),
                zero_hz: Some(2600.0),
                zero_q: Some(-3.5),
                zero_depth_db: Some(-1e6),
                jet_shelf_db: Some(1e6),
                amp_rel: Some(f64::INFINITY),
                ..Default::default()
            },
            ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                start: 0.01,
                end: 0.08,
                use_jet_model: Some(true),
                zero_hz: Some(2600.0),
                zero_q: Some(f64::NAN),
                zero_depth_db: Some(f64::INFINITY),
                jet_shelf_db: Some(f64::NEG_INFINITY),
                amp_rel: Some(f64::NAN),
                w1: Some(f64::NAN),
                w2: Some(f64::INFINITY),
                jet_mix: Some(f64::NAN),
                ..Default::default()
            },
        ];

        for (i, desc) in cases.iter().enumerate() {
            let track = synthesize_consonant_track(
                std::slice::from_ref(desc),
                n,
                sr,
                0.15,
                true,
                100 + i as u32,
                None,
                None,
            );
            assert_all_finite(&track, &format!("case_10 subcase {i}"));
            let peak = track.iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
            assert!(
                peak > 0.0 && peak.is_finite(),
                "case_10 subcase {i}: expected finite non-zero output, got peak={peak}"
            );
        }
    }

    #[test]
    fn test_low_sample_rate_keeps_all_filter_cutoffs_ordered_below_nyquist() {
        for sr in [1000_u32, 2000, 4000, 8000] {
            let sr_f = sr as f64;
            let n = sr as usize;
            let nyq_cap = 0.482 * sr_f;

            let jet_desc = ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                manner: Some("affricate_asp".to_string()),
                start: 0.05,
                end: 0.25,
                use_jet_model: Some(true),
                bp_low: Some(1800.0),
                bp_high: Some(900.0),
                jet_low: Some(2200.0),
                jet_high: Some(1500.0),
                peak1: Some(4000.0),
                peak2: Some(6000.0),
                peak3: Some(7500.0),
                zero_hz: Some(1200.0),
                ..Default::default()
            };
            let san = SanitizedConsonant::from_descriptor(&jet_desc, n, sr_f)
                .expect("expected valid sanitized consonant");
            assert!(
                san.bp_low < san.bp_high && san.bp_high <= nyq_cap + 1e-9,
                "sr={sr}: bp bounds invalid: lo={}, hi={}, cap={nyq_cap}",
                san.bp_low,
                san.bp_high
            );
            assert!(
                san.jet_low < san.jet_high && san.jet_high <= nyq_cap + 1e-9,
                "sr={sr}: jet bounds invalid: lo={}, hi={}, cap={nyq_cap}",
                san.jet_low,
                san.jet_high
            );
            assert!(san.peak1 < 0.5 * sr_f && san.peak2 < 0.5 * sr_f);

            let track_jet =
                synthesize_consonant_track(&[jet_desc], n, sr, 0.15, false, 7, None, None);
            assert_all_finite(&track_jet, &format!("low_sr={sr} jet"));

            let non_jet_desc = ConsonantDescriptor {
                kind: Some("burst".to_string()),
                start: 0.05,
                end: 0.15,
                use_jet_model: Some(false),
                bp_low: Some(1500.0),
                bp_high: Some(1000.0),
                ..Default::default()
            };
            let san_nj = SanitizedConsonant::from_descriptor(&non_jet_desc, n, sr_f)
                .expect("expected valid non-jet sanitized consonant");
            assert!(
                san_nj.bp_low < san_nj.bp_high && san_nj.bp_high <= 0.478 * sr_f + 1e-9,
                "sr={sr}: non-jet bp bounds invalid: lo={}, hi={}",
                san_nj.bp_low,
                san_nj.bp_high
            );
            let track_nj =
                synthesize_consonant_track(&[non_jet_desc], n, sr, 0.15, false, 8, None, None);
            assert_all_finite(&track_nj, &format!("low_sr={sr} non-jet"));
        }
    }

    #[test]
    fn test_short_6_and_7_sample_consonants_apply_attack_and_release_fades() {
        let sr = 24000_u32;
        let sr_f = sr as f64;
        let n = 256;
        let i_start = 40_usize;

        for use_jet in [true, false] {
            for len in [6_usize, 7, 12] {
                let start = (i_start as f64) / sr_f;
                let end = ((i_start + len) as f64) / sr_f;
                let desc = ConsonantDescriptor {
                    kind: Some("fricative".to_string()),
                    start,
                    end,
                    use_jet_model: Some(use_jet),
                    attack_ms: Some(26.0),
                    release_ms: Some(23.0),
                    amp_rel: Some(0.25),
                    ..Default::default()
                };
                let track = synthesize_consonant_track(&[desc], n, sr, 0.2, false, 99, None, None);
                assert_all_finite(&track, &format!("short len={len} use_jet={use_jet}"));

                let seg = &track[i_start..i_start + len];
                assert_eq!(
                    seg[0], 0.0,
                    "len={len} use_jet={use_jet}: attack fade must start at 0"
                );
                assert_eq!(
                    seg[len - 1],
                    0.0,
                    "len={len} use_jet={use_jet}: release fade must taper to 0"
                );
                let interior_peak = seg[1..len - 1].iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
                assert!(
                    interior_peak > 1e-6,
                    "len={len} use_jet={use_jet}: expected non-zero interior energy"
                );
            }
        }
    }

    #[test]
    fn test_empty_and_mismatched_parallel_tract_slices_do_not_panic() {
        let sr = 24000_u32;
        let n = 1200;

        let empty_tract = ParallelTractTracks {
            f2_arr: &[],
            f3_arr: &[],
            f4_arr: &[],
            f5_arr: &[],
            f6_arr: &[],
            bw2_arr: &[],
            bw3_arr: &[],
            bw4_arr: &[],
            bw5_arr: &[],
            bw6_arr: &[],
            period_boundary: &[],
            glottal_mod50: &[],
            av_arr: &[],
        };

        let bank = compute_coarticulated_parallel_bank(
            &vec![0.1; 128],
            &empty_tract,
            10,
            8,
            128,
            sr as f64,
            1200.0,
            6000.0,
        );
        assert_eq!(bank.len(), 128);
        assert!(bank.iter().all(|&v| v == 0.0));

        let mismatched_tract = ParallelTractTracks {
            f2_arr: &[1500.0; 10],
            f3_arr: &[2500.0; 5],
            f4_arr: &[3500.0; 10],
            f5_arr: &[4500.0; 10],
            f6_arr: &[5500.0; 10],
            bw2_arr: &[120.0; 10],
            bw3_arr: &[150.0; 10],
            bw4_arr: &[200.0; 10],
            bw5_arr: &[260.0; 10],
            bw6_arr: &[350.0; 10],
            period_boundary: &[0; 10],
            glottal_mod50: &[1.0; 3],
            av_arr: &[0.5; 10],
        };
        let bank_mm = compute_coarticulated_parallel_bank(
            &vec![0.1; 64],
            &mismatched_tract,
            0,
            4,
            64,
            sr as f64,
            1200.0,
            6000.0,
        );
        assert_eq!(bank_mm.len(), 64);
        assert!(bank_mm.iter().all(|&v| v == 0.0));

        for use_jet in [true, false] {
            let desc = ConsonantDescriptor {
                kind: Some("fricative".to_string()),
                start: 0.01,
                end: 0.04,
                use_jet_model: Some(use_jet),
                amp_rel: Some(0.2),
                ..Default::default()
            };
            let track_empty = synthesize_consonant_track(
                std::slice::from_ref(&desc),
                n,
                sr,
                0.15,
                false,
                55,
                Some(&[]),
                Some(&empty_tract),
            );
            assert_all_finite(&track_empty, &format!("empty_tract use_jet={use_jet}"));

            let track_mm = synthesize_consonant_track(
                &[desc],
                n,
                sr,
                0.15,
                false,
                56,
                Some(&[0.5; 5]),
                Some(&mismatched_tract),
            );
            assert_all_finite(&track_mm, &format!("mismatched_tract use_jet={use_jet}"));
        }
    }

    #[test]
    fn test_nan_timing_and_invalid_track_args_return_cleanly() {
        let desc_nan = ConsonantDescriptor {
            kind: Some("burst".to_string()),
            start: f64::NAN,
            end: 0.05,
            ..Default::default()
        };
        let track = synthesize_consonant_track(&[desc_nan], 512, 24000, 0.15, false, 1, None, None);
        assert!(track.iter().all(|&v| v == 0.0));

        let valid_desc = ConsonantDescriptor {
            kind: Some("fricative".to_string()),
            start: 0.01,
            end: 0.03,
            ..Default::default()
        };
        let track_nan_rms = synthesize_consonant_track(
            std::slice::from_ref(&valid_desc),
            512,
            24000,
            f64::NAN,
            false,
            1,
            None,
            None,
        );
        assert!(track_nan_rms.iter().all(|&v| v == 0.0));

        let track_zero_sr =
            synthesize_consonant_track(&[valid_desc], 512, 0, 0.15, false, 1, None, None);
        assert!(track_zero_sr.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn test_turbulence_excitation_cross_rate_spectral_tilt_and_safety() {
        // Verify cross-rate spectral tilt invariance across 16, 24, 48, and 96 kHz
        // using direct DFT band power (avoids RBJ biquad warping near Nyquist in the meter).
        let srs = [16000.0_f64, 24000.0, 48000.0, 96000.0];
        let mut ratios_db = Vec::with_capacity(srs.len());

        for &sr in &srs {
            let work_len = (sr * 0.8).round() as usize;
            let raw = build_klatt_turbulence_excitation(work_len, sr, 0x1234_5678);
            assert_all_finite(&raw, &format!("turbulence sr={sr}"));

            // Evaluate average Goertzel/DFT power across low (400..1500 Hz) and high (2000..6000 Hz)
            // grids using fixed-duration Hann windows so frequency resolution matches across rates.
            let win_len = (sr * 0.04).round() as usize;
            let hop = win_len / 2;
            let mut win = vec![0.0; win_len];
            for (i, slot) in win.iter_mut().enumerate() {
                *slot = 0.5 - 0.5 * ((TWO_PI * (i as f64)) / ((win_len - 1) as f64)).cos();
            }
            let goertzel_power = |seg: &[f64], f_hz: f64| -> f64 {
                let w = (TWO_PI * f_hz) / sr;
                let coeff = 2.0 * w.cos();
                let mut s1 = 0.0;
                let mut s2 = 0.0;
                for (i, &v) in seg.iter().enumerate() {
                    let s0 = v * win[i] + coeff * s1 - s2;
                    s2 = s1;
                    s1 = s0;
                }
                s1 * s1 + s2 * s2 - coeff * s1 * s2
            };

            let mut e_lo = 0.0;
            let mut e_hi = 0.0;
            let mut st = (sr * 0.05).round() as usize;
            while st + win_len <= raw.len() {
                let frame = &raw[st..st + win_len];
                for f in (400..=1500).step_by(100) {
                    e_lo += goertzel_power(frame, f as f64);
                }
                for f in (2000..=6000).step_by(200) {
                    e_hi += goertzel_power(frame, f as f64);
                }
                st += hop;
            }
            let ratio_db = 10.0 * (e_hi.max(1e-18) / e_lo.max(1e-18)).log10();
            ratios_db.push(ratio_db);
        }

        let min_db = ratios_db.iter().copied().fold(f64::INFINITY, f64::min);
        let max_db = ratios_db.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let drift_db = max_db - min_db;
        assert!(
            drift_db < 1.0,
            "turbulence excitation cross-rate tilt drift too high: {drift_db:.3} dB (ratios={ratios_db:?})"
        );

        // Verify safe clamping at low, extreme, and invalid sample rates.
        for &edge_sr in &[
            0.0,
            -24000.0,
            50.0,
            1000.0,
            8000.0,
            f64::NAN,
            f64::INFINITY,
            1e9,
        ] {
            let raw = build_klatt_turbulence_excitation(256, edge_sr, 42);
            assert_all_finite(&raw, &format!("edge sr={edge_sr}"));
            let peak = raw.iter().fold(0.0_f64, |a, &b| a.max(b.abs()));
            assert!(
                peak < 1e3,
                "turbulence excitation exploded at edge sr={edge_sr}: peak={peak}"
            );
        }
    }
}
