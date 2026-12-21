//! Klatt `LpNoiseSource` & Streaming-Block 4x Oversampled GCI-Phase-Locked
//! Hybrid Fant LF + Mucosal Residual Glottal Source with C^infinity Physiological 1/f Micro-Flutter.

use std::sync::OnceLock;

use klatt_types::{create_prng, MulberryPrng, VoicePrint};

use crate::resonators::{biquad_coeffs_lpf, clamp, is_valid_sr, wrap_unit_phase, TWO_PI};

// ---------------------------------------------------------------------------
// Sample-rate-invariant Klatt `klsyn88` aerodynamic low-pass turbulence source
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct LpNoiseSource {
    rand: MulberryPrng,
    b: f64,
    dc_comp: f64,
    y1: f64,
}

impl LpNoiseSource {
    pub fn new(sr: f64, seed: u32) -> Self {
        let rand = create_prng(seed);
        if !is_valid_sr(sr) {
            return Self {
                rand,
                b: 0.0,
                dc_comp: 1.0,
                y1: 0.0,
            };
        }
        let old_b = 0.75_f64;
        let f1k = 1000.0_f64;
        let g1k = (1.0 - old_b)
            / (1.0 - 2.0 * old_b * ((TWO_PI * f1k) / 10000.0).cos() + old_b * old_b).sqrt();
        let g2 = g1k * g1k;
        let cos_w = ((TWO_PI * f1k.min(0.42 * sr)) / sr).cos();
        let q = (1.0 - g2 * cos_w) / (1.0 - g2).max(1e-12);
        let b = clamp(q - (q * q - 1.0).max(0.0).sqrt(), 0.0, 0.995);
        let dc_comp = 1.0 - b;
        Self {
            rand,
            b,
            dc_comp,
            y1: 0.0,
        }
    }

    #[inline]
    pub fn next_sample(&mut self) -> f64 {
        let r0 = self.rand.next_f64();
        let r1 = self.rand.next_f64();
        let r2 = self.rand.next_f64();
        let r3 = self.rand.next_f64();
        let u = r0 + r1 + r2 + r3 - 2.0;
        let y = self.dc_comp * u + self.b * self.y1;
        self.y1 = y;
        y
    }

    #[inline]
    pub fn reset_state(&mut self) {
        self.y1 = 0.0;
    }

    pub fn fill<'a>(&mut self, out: &'a mut [f64]) -> &'a mut [f64] {
        for slot in out.iter_mut() {
            *slot = self.next_sample();
        }
        out
    }
}

// ---------------------------------------------------------------------------
// 4x Oversampled Continuous-Phase Fant LF Glottal Source (65-row LUT)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct LfCycleParams {
    pub rd_safe: f64,
    pub te: f64,
    pub tp: f64,
    pub tr: f64,
    pub ta: f64,
    pub eps: f64,
    pub alpha: f64,
    pub wg: f64,
    pub sin_wg_te: f64,
    pub exp_neg_u: f64,
}

pub struct LfLut {
    pub wave: Vec<f64>,
    pub open: Vec<f64>,
    pub te: Vec<f64>,
    pub stride: usize,
}

pub fn solve_lf_cycle_params(rd: f64) -> LfCycleParams {
    let rd_safe = clamp(rd, 0.35, 3.0);
    let rap = clamp((-1.08 + 4.02 * rd_safe) / 100.0, 0.0045, 0.22);
    let rkp = clamp((22.4 + 11.8 * rd_safe) / 100.0, 0.22, 0.62);
    let te = clamp(0.36 + 0.21 * rd_safe, 0.40, 0.89);
    let tp = te / (1.0 + rkp);
    let tr = (1.0 - te).max(0.06);
    let ta = rap.min(0.84 * tr);

    let ratio = ta / tr;
    let mut u_lo = 1e-5;
    let mut u_hi = tr / ta + 2.0;
    for _ in 0..48 {
        let u_mid = 0.5 * (u_lo + u_hi);
        let f_mid = ratio * u_mid - (1.0 - (-u_mid).exp());
        if f_mid < 0.0 {
            u_lo = u_mid;
        } else {
            u_hi = u_mid;
        }
    }
    let u = 0.5 * (u_lo + u_hi);
    let eps = u / tr;
    let exp_neg_u = (-u).exp();
    let i_ret = -(1.0 / eps - (tr * exp_neg_u) / (1.0 - exp_neg_u).max(1e-12));

    let wg = std::f64::consts::PI / tp;
    let wg_te = wg * te;
    let sin_wg_te = wg_te.sin();
    let cot_wg_te = wg_te.cos() / sin_wg_te;

    let eval_i_open = |alpha: f64| -> f64 {
        let exp_at = clamp(alpha * te, -60.0, 60.0).exp();
        let num = alpha - wg * cot_wg_te + wg / (exp_at * sin_wg_te);
        -num / (alpha * alpha + wg * wg)
    };

    let mut a_lo = -12.0 / te;
    let mut a_hi = wg * cot_wg_te.abs() + 8.0 / te;
    while eval_i_open(a_lo) + i_ret < 0.0 && a_lo > -80.0 / te {
        a_lo *= 1.5;
    }
    while eval_i_open(a_hi) + i_ret > 0.0 && a_hi < 80.0 / te {
        a_hi *= 1.5;
    }

    for _ in 0..50 {
        let a_mid = 0.5 * (a_lo + a_hi);
        if eval_i_open(a_mid) + i_ret > 0.0 {
            a_lo = a_mid;
        } else {
            a_hi = a_mid;
        }
    }
    let alpha = 0.5 * (a_lo + a_hi);

    LfCycleParams {
        rd_safe,
        te,
        tp,
        tr,
        ta,
        eps,
        alpha,
        wg,
        sin_wg_te,
        exp_neg_u,
    }
}

const LF_RD_MIN: f64 = 0.35;
const LF_RD_MAX: f64 = 3.0;
const LF_RD_STEPS: usize = 88;
const LF_PHASE_N: usize = 2048;
const CENTS_TO_RATIO: f64 = std::f64::consts::LN_2 / 1200.0;
const LF_RESIDUAL_RMS_REF: f64 = 0.155;
const GLOTTAL_BLOCK_BASE: usize = 4096;

static CACHED_LF_LUT: OnceLock<LfLut> = OnceLock::new();

pub fn get_lf_lut() -> &'static LfLut {
    CACHED_LF_LUT.get_or_init(|| {
        let rows = LF_RD_STEPS + 1;
        let stride = LF_PHASE_N + 1;
        let mut wave = vec![0.0; rows * stride];
        let mut open = vec![0.0; rows * stride];
        let mut te_arr = vec![0.0; rows];
        let mut e_tmp = vec![0.0; LF_PHASE_N];
        let mut w_tmp = vec![0.0; LF_PHASE_N];
        let mut raw_row = vec![0.0; LF_PHASE_N];
        let inv_n = 1.0 / (LF_PHASE_N as f64);

        let k_radius: isize = 14;
        let k_sigma_base = 2.85_f64;
        let mut kernel = vec![0.0; (2 * k_radius + 1) as usize];

        for r in 0..rows {
            let rd = LF_RD_MIN + ((r as f64) * (LF_RD_MAX - LF_RD_MIN)) / (LF_RD_STEPS as f64);
            let lf = solve_lf_cycle_params(rd);
            let LfCycleParams {
                te,
                eps,
                alpha,
                wg,
                sin_wg_te,
                exp_neg_u,
                ..
            } = lf;
            te_arr[r] = te;
            let open_norm = -1.0 / ((alpha * te).exp() * sin_wg_te);
            let ret_denom = (1.0 - exp_neg_u).max(1e-12);
            let inv_te = 1.0 / te;

            let mut sum_e = 0.0;
            let mut sum_w = 0.0;
            for k in 0..LF_PHASE_N {
                let tau = (k as f64) * inv_n;
                let val = if tau < te {
                    open_norm * (alpha * tau).exp() * (wg * tau).sin()
                } else {
                    -((-eps * (tau - te)).exp() - exp_neg_u) / ret_denom
                };
                let s_pi = (std::f64::consts::PI * tau).sin();
                let w = s_pi * s_pi;
                e_tmp[k] = val;
                w_tmp[k] = w;
                sum_e += val;
                sum_w += w;
            }
            let dc_coeff = if sum_w > 1e-12 { sum_e / sum_w } else { 0.0 };
            for k in 0..LF_PHASE_N {
                raw_row[k] = e_tmp[k] - dc_coeff * w_tmp[k];
            }

            let sigma_bins = k_sigma_base * (0.88 + 0.25 * clamp((rd - 0.72) / 1.2, 0.0, 1.2));
            let inv_2sig2 = 0.5 / (sigma_bins * sigma_bins);
            let mut k_sum = 0.0;
            for m in -k_radius..=k_radius {
                let mf = m as f64;
                let kv = (-mf * mf * inv_2sig2).exp();
                kernel[(m + k_radius) as usize] = kv;
                k_sum += kv;
            }
            let inv_k_sum = 1.0 / k_sum;
            for kv in kernel.iter_mut() {
                *kv *= inv_k_sum;
            }

            let row_off = r * stride;
            let mut mean_check = 0.0;
            for k in 0..LF_PHASE_N {
                let mut acc = 0.0;
                for m in -k_radius..=k_radius {
                    let idx = ((k as isize + m + LF_PHASE_N as isize) as usize) & (LF_PHASE_N - 1);
                    acc += raw_row[idx] * kernel[(m + k_radius) as usize];
                }
                wave[row_off + k] = acc;
                mean_check += acc;

                let tau = (k as f64) * inv_n;
                if tau < te {
                    let s_open = (std::f64::consts::PI * tau * inv_te).sin();
                    open[row_off + k] = if s_open > 0.0 { s_open.powf(1.38) } else { 0.0 };
                } else {
                    open[row_off + k] = 0.0;
                }
            }
            let mean_fix = mean_check * inv_n;
            for k in 0..LF_PHASE_N {
                wave[row_off + k] -= mean_fix;
            }
            wave[row_off + LF_PHASE_N] = wave[row_off];
            open[row_off + LF_PHASE_N] = open[row_off];
        }

        LfLut {
            wave,
            open,
            te: te_arr,
            stride,
        }
    })
}

#[inline]
fn sanitize_av(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn sanitize_res_entry(v: f32) -> f64 {
    let vf = v as f64;
    if vf.is_finite() {
        vf
    } else {
        0.0
    }
}

pub fn design_lowpass_sinc_fir(taps: usize, cutoff_norm: f64) -> Vec<f64> {
    if taps == 0 {
        return Vec::new();
    }
    if !cutoff_norm.is_finite() || cutoff_norm <= 0.0 {
        return vec![0.0; taps];
    }
    if taps == 1 {
        return vec![1.0];
    }
    if cutoff_norm >= 0.5 {
        let mut h = vec![0.0; taps];
        h[(taps - 1) >> 1] = 1.0;
        return h;
    }
    let half = ((taps - 1) >> 1) as isize;
    let mut h = vec![0.0; taps];
    let mut sum = 0.0;
    for (i, slot) in h.iter_mut().enumerate() {
        let m = (i as isize) - half;
        let sinc = if m == 0 {
            2.0 * cutoff_norm
        } else {
            let mf = m as f64;
            (TWO_PI * cutoff_norm * mf).sin() / (std::f64::consts::PI * mf)
        };
        let x = (TWO_PI * (i as f64)) / ((taps - 1) as f64);
        let win = 0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos()
            - 0.01168 * (3.0 * x).cos();
        *slot = sinc * win;
        sum += *slot;
    }
    if !sum.is_finite() || sum.abs() <= 1e-15 {
        return vec![0.0; taps];
    }
    let inv_sum = 1.0 / sum;
    for slot in h.iter_mut() {
        *slot *= inv_sum;
    }
    h
}

pub struct GlottalSourceParams<'a> {
    pub f0_arr: &'a [f64],
    pub av_arr: &'a [f64],
    pub rd_arr: &'a [f64],
    pub creak_arr: Option<&'a [f64]>,
    pub f0_ref: f64,
    pub sr: u32,
    pub oversample: u32,
    pub seed: u32,
    pub voice_print: Option<&'a VoicePrint>,
    pub is_singing: bool,
}

pub struct GlottalSourceOutput {
    pub glottal: Vec<f64>,
    pub open_env: Vec<f64>,
    pub period_boundary: Vec<u8>,
    pub glottal_mod50: Vec<f64>,
}

#[derive(Default)]
pub struct GlottalSourceExt<'a> {
    pub oq_override_arr: Option<&'a [f64]>,
    pub creak_irregularity_arr: Option<&'a [f64]>,
    pub subharmonic_mix_arr: Option<&'a [f64]>,
}

pub fn generate_glottal_source(params: GlottalSourceParams<'_>) -> GlottalSourceOutput {
    generate_glottal_source_with_ext(params, None)
}

pub fn generate_glottal_source_with_ext(
    params: GlottalSourceParams<'_>,
    ext: Option<&GlottalSourceExt<'_>>,
) -> GlottalSourceOutput {
    let oq_override_arr = ext.and_then(|e| e.oq_override_arr);
    let creak_irregularity_arr = ext.and_then(|e| e.creak_irregularity_arr);
    let subharmonic_mix_arr = ext.and_then(|e| e.subharmonic_mix_arr);
    let GlottalSourceParams {
        f0_arr,
        av_arr,
        rd_arr,
        creak_arr,
        f0_ref,
        sr,
        oversample,
        seed,
        voice_print,
        is_singing,
    } = params;

    let n = f0_arr.len().min(av_arr.len()).min(rd_arr.len());
    let mut glottal = vec![0.0; n];
    let mut open_env = vec![0.0; n];
    let mut glottal_mod50 = vec![0.0; n];
    let mut period_boundary = vec![0u8; n];
    if n == 0 || !is_valid_sr(sr as f64) {
        return GlottalSourceOutput {
            glottal,
            open_env,
            period_boundary,
            glottal_mod50,
        };
    }

    let os = (oversample.max(2)) as usize;
    let inv_os = 1.0 / (os as f64);
    let sr_f = sr as f64;
    let sr_os = sr_f * (os as f64);
    let inv_sr = 1.0 / sr_f;
    let inv_sr_os = 1.0 / sr_os;
    let safe_f0_ref = if f0_ref.is_finite() && f0_ref > 0.0 {
        clamp(f0_ref, 48.0, 1180.0)
    } else {
        180.0
    };
    let glottal_smooth_alpha = 1.0 - ((-TWO_PI * 255.0) / sr_os).exp();

    let lut = get_lf_lut();
    let lf_wave = &lut.wave;
    let lf_open = &lut.open;
    let lf_te = &lut.te;
    let lf_stride = lut.stride;

    let res_table: Option<&[f32]> = voice_print.and_then(|vp| {
        if vp.glottal_residual256.len() == 256
            && vp.residual_mix.is_finite()
            && vp.residual_mix > 1e-5
        {
            Some(vp.glottal_residual256.as_slice())
        } else {
            None
        }
    });
    let (res_open_integral, res_ret_integral) = if let Some(rt) = res_table {
        // Exact integrals of the piecewise-linear 256-entry residual over [0, 0.6] and [0.6, 1.0]
        // (split index 0.6 * 256 = 153.6) so warped lookup stays zero-mean for any te != 0.6.
        let mut open_area = 0.0;
        for k in 0..153 {
            open_area += 0.5 * (sanitize_res_entry(rt[k]) + sanitize_res_entry(rt[k + 1]));
        }
        let r153 = sanitize_res_entry(rt[153]);
        let r154 = sanitize_res_entry(rt[154]);
        let r_split = r153 + 0.6 * (r154 - r153);
        open_area += 0.6 * 0.5 * (r153 + r_split);

        let mut ret_area = 0.4 * 0.5 * (r_split + r154);
        for k in 154..256 {
            ret_area +=
                0.5 * (sanitize_res_entry(rt[k]) + sanitize_res_entry(rt[(k + 1) & 255]));
        }
        (open_area / 256.0, ret_area / 256.0)
    } else {
        (0.0, 0.0)
    };
    let base_res_mix = if let (Some(_), Some(vp)) = (res_table, voice_print) {
        clamp(vp.residual_mix, 0.0, 0.45) * LF_RESIDUAL_RMS_REF
    } else {
        0.0
    };
    let rd_step_scale = (LF_RD_MAX - LF_RD_MIN) / (LF_RD_STEPS as f64);

    let mut rand = create_prng(seed ^ 0x9e37_79b9);
    let fl_phi0 = rand.next_f64() * TWO_PI;
    let fl_phi1 = rand.next_f64() * TWO_PI;
    let fl_phi2 = rand.next_f64() * TWO_PI;
    let fl_phi3 = rand.next_f64() * TWO_PI;

    let raw_flutter_cents = voice_print
        .filter(|vp| vp.flutter_cents.is_finite())
        .map_or(3.8, |vp| vp.flutter_cents);
    let target_flutter_cents = if is_singing {
        clamp(raw_flutter_cents.min(1.15), 0.0, 1.2)
    } else {
        clamp(raw_flutter_cents, 0.0, 8.0)
    };
    let flutter_amp_ratio = target_flutter_cents * CENTS_TO_RATIO;

    const F_FL0: f64 = 1.15;
    const F_FL1: f64 = 4.1;
    const F_FL2: f64 = 6.9;
    const F_FL3: f64 = 11.3;
    let cos_d0 = (TWO_PI * F_FL0 * inv_sr).cos();
    let sin_d0 = (TWO_PI * F_FL0 * inv_sr).sin();
    let cos_d1 = (TWO_PI * F_FL1 * inv_sr).cos();
    let sin_d1 = (TWO_PI * F_FL1 * inv_sr).sin();
    let cos_d2 = (TWO_PI * F_FL2 * inv_sr).cos();
    let sin_d2 = (TWO_PI * F_FL2 * inv_sr).sin();
    let cos_d3 = (TWO_PI * F_FL3 * inv_sr).cos();
    let sin_d3 = (TWO_PI * F_FL3 * inv_sr).sin();

    let mut fl_re0 = fl_phi0.cos();
    let mut fl_im0 = fl_phi0.sin();
    let mut fl_re1 = fl_phi1.cos();
    let mut fl_im1 = fl_phi1.sin();
    let mut fl_re2 = fl_phi2.cos();
    let mut fl_im2 = fl_phi2.sin();
    let mut fl_re3 = fl_phi3.cos();
    let mut fl_im3 = fl_phi3.sin();

    let anchor_flutter_phasors = |sample_idx: usize,
                                  fl_re0: &mut f64,
                                  fl_im0: &mut f64,
                                  fl_re1: &mut f64,
                                  fl_im1: &mut f64,
                                  fl_re2: &mut f64,
                                  fl_im2: &mut f64,
                                  fl_re3: &mut f64,
                                  fl_im3: &mut f64| {
        let t = (sample_idx as f64) * inv_sr;
        let a0 = fl_phi0 + TWO_PI * F_FL0 * t;
        let a1 = fl_phi1 + TWO_PI * F_FL1 * t;
        let a2 = fl_phi2 + TWO_PI * F_FL2 * t;
        let a3 = fl_phi3 + TWO_PI * F_FL3 * t;
        *fl_re0 = a0.cos();
        *fl_im0 = a0.sin();
        *fl_re1 = a1.cos();
        *fl_im1 = a1.sin();
        *fl_re2 = a2.cos();
        *fl_im2 = a2.sin();
        *fl_re3 = a3.cos();
        *fl_im3 = a3.sin();
    };

    let mut rd_drift_rand = create_prng(seed ^ 0x7f4a_7c15);
    let rd_lp_c = biquad_coeffs_lpf(1.6, sr_f, std::f64::consts::FRAC_1_SQRT_2);
    let rd_analytical_rms = ((std::f64::consts::PI * 1.6) / (std::f64::consts::SQRT_2 * sr_f)).sqrt();
    let rd_drift_scale = if rd_analytical_rms > 1e-12 {
        0.002 / rd_analytical_rms
    } else {
        0.0
    };
    let mut rd_drift_z1 = 0.0_f64;
    let mut rd_drift_z2 = 0.0_f64;
    let mut rd_has_cached_spare = false;
    let mut rd_spare_gauss = 0.0;

    let av_lp_c = biquad_coeffs_lpf(
        if is_singing { 0.85 } else { 2.5 },
        sr_f,
        std::f64::consts::FRAC_1_SQRT_2,
    );
    let mut av_slow_z1 = 0.0_f64;
    let mut av_slow_z2 = 0.0_f64;

    let mut cycle_idx: usize = 0;
    let mut shimmer_state = 0.0;
    let mut jitter_state = 0.0;
    let mut creak_drift_state = 0.0;
    let mut voiced_dur_sec = 0.0;

    let mut active_voicing = false;
    let mut phase = 0.0_f64;
    let mut cur_rd_f = 24.0;
    let mut smooth_rd_f = 24.0;
    let mut cur_amp_scale = 0.0;
    let mut smooth_amp_scale = 0.0;
    let mut cur_cycle_pitch_mul = 1.0;

    let fir_taps = os * 16 + 1;
    let fir = design_lowpass_sinc_fir(fir_taps, 0.472 / (os as f64));
    let half = (fir_taps - 1) >> 1;
    let lead_base = half / os;
    let hist_len_os = 2 * half;
    let mut chunk_os = vec![0.0; hist_len_os + GLOTTAL_BLOCK_BASE * os];

    let start_new_cycle = |base_idx: usize,
                           rand: &mut MulberryPrng,
                           shimmer_state: &mut f64,
                           jitter_state: &mut f64,
                           creak_drift_state: &mut f64,
                           cycle_idx: &mut usize,
                           cur_rd_f: &mut f64,
                           cur_cycle_pitch_mul: &mut f64,
                           cur_amp_scale: &mut f64,
                           rd_drift_cur: f64,
                           av_slow_cur: f64,
                           voiced_dur_sec: f64| {
        let av = sanitize_av(av_arr[base_idx]);
        let rd_base = rd_arr[base_idx];
        let creak = creak_arr
            .and_then(|c| c.get(base_idx).copied())
            .map_or(0.0, |v| clamp(v, 0.0, 1.0));
        let oq_ov = oq_override_arr
            .and_then(|o| o.get(base_idx).copied())
            .filter(|v| v.is_finite() && *v > 0.05)
            .map(|v| clamp(v, 0.36, 0.92));
        let creak_irreg = creak_irregularity_arr
            .and_then(|c| c.get(base_idx).copied())
            .filter(|v| v.is_finite())
            .map(|v| clamp(v, 0.0, 1.0));
        let sub_mix = subharmonic_mix_arr
            .and_then(|s| s.get(base_idx).copied())
            .filter(|v| v.is_finite())
            .map(|v| clamp(v, 0.0, 1.0));

        let r0 = rand.next_f64();
        let r1 = rand.next_f64();
        let r2 = rand.next_f64();
        let r_gauss = (r0 + r1 + r2 - 1.5) * 0.88;
        *shimmer_state = 0.88 * *shimmer_state + 0.12 * r_gauss;
        let shimmer = clamp(0.0014 * *shimmer_state, -0.0045, 0.0045);

        let j0 = rand.next_f64();
        let j1 = rand.next_f64();
        let j_gauss = (j0 + j1 - 1.0) * 0.9;
        *jitter_state = 0.88 * *jitter_state + 0.12 * j_gauss;
        let micro_jitter = clamp(0.00022 * *jitter_state, -0.00075, 0.00075);

        let rd_slow_drift = clamp(rd_drift_cur * rd_drift_scale, -0.005, 0.005);

        let mut cycle_pitch_mul = 1.0 + micro_jitter;
        let mut amp_creak = 1.0;

        let (effort_firm, tail_soften) = if is_singing {
            // Smooth C1 effort curve without an av=0.82 threshold kink and with a vibrato-safe
            // decrescendo deadband so 5-6 Hz AM vibrato never rectifies into metallic shimmer.
            let u_e = clamp((av - 0.65) / 0.40, 0.0, 1.0);
            let ef = -0.028 * u_e * u_e * (3.0 - 2.0 * u_e);
            let decrescendo = clamp((av_slow_cur - av - 0.065) / 0.16, 0.0, 1.0);
            let ts = if av < 0.78 {
                0.032 * decrescendo + 0.014 * clamp((0.72 - av) / 0.28, 0.0, 1.0) * decrescendo
            } else {
                0.0
            };
            (ef, ts)
        } else {
            let ef = if av > 0.82 {
                -0.036 * clamp((av - 0.82) / 0.15, 0.0, 1.0)
            } else {
                0.0
            };
            let decrescendo = clamp((av_slow_cur - av - 0.012) / 0.13, 0.0, 1.0);
            let ts = if av < 0.82 {
                0.038 * decrescendo + 0.016 * clamp((0.75 - av) / 0.28, 0.0, 1.0) * decrescendo
            } else {
                0.0
            };
            (ef, ts)
        };
        let sustain_soften = if voiced_dur_sec > 0.085 {
            0.012 * ((voiced_dur_sec - 0.085) / 0.12).min(1.0)
        } else {
            0.0
        };

        let bass_closure = if is_singing {
            // Track instantaneous F0 so wide-range songs only firm glottal closure on actual
            // low-chest notes rather than across high falsetto passages.
            let f0_inst_ref = clamp(f0_arr[base_idx], 36.0, 1480.0);
            -0.10 * clamp((190.0 - f0_inst_ref) / 85.0, 0.0, 1.15)
        } else {
            -0.18 * clamp((205.0 - safe_f0_ref) / 85.0, 0.0, 1.25)
        };

        let mut rd_eff = rd_base
            + effort_firm
            + tail_soften
            + 0.018 * clamp(0.98 - rd_base, 0.0, 0.35)
            + bass_closure
            + sustain_soften
            + rd_slow_drift;

        if av < 0.5 {
            rd_eff += 0.18 * (0.5 - av);
        }

        if let Some(oq) = oq_ov {
            let rd_from_oq = clamp((oq - 0.36) / 0.21, LF_RD_MIN, LF_RD_MAX);
            rd_eff = rd_from_oq;
        }

        if creak > 0.02 {
            // Organic diplophonic creaky voice (vocal fry): alternating damped secondary pulses
            // with correlated low-pass period drift (no harsh electronic square/sawtooth buzz).
            let c_eff = clamp((creak - 0.02) / 0.10, 0.0, 1.0) * creak.powf(1.20);
            let sub = sub_mix.unwrap_or(creak * 0.85);
            let irreg = creak_irreg.unwrap_or(0.35 * creak);
            let is_secondary = (*cycle_idx & 1) != 0;
            let alt = if is_secondary { 1.0 } else { -1.0 };

            let c_rand = (rand.next_f64() + rand.next_f64() - 1.0) * 0.9;
            *creak_drift_state = 0.62 * *creak_drift_state + 0.38 * c_rand;

            let period_double = alt * (0.040 + 0.065 * sub) * c_eff;
            let organic_jitter = *creak_drift_state * (0.022 + 0.082 * irreg) * c_eff;
            let fry_drop = if c_eff > 0.25 && sub > 0.20 {
                1.0 - 0.13 * clamp((c_eff - 0.25) / 0.75, 0.0, 1.0) * sub
            } else {
                1.0
            };
            cycle_pitch_mul *= clamp((1.0 + period_double + organic_jitter) * fry_drop, 0.72, 1.25);

            // Diplophonic alternating pulse damping: secondary pulse is softer and slightly rounder
            let alt_amp_dip = (0.26 + 0.30 * sub) * c_eff;
            let organic_amp = *creak_drift_state * 0.08 * irreg * c_eff;
            amp_creak = clamp(
                1.0 - if is_secondary { alt_amp_dip } else { 0.0 } + organic_amp,
                0.32,
                1.10,
            );
            let rd_shift = if is_secondary {
                0.14 * c_eff
            } else {
                -0.06 * c_eff
            };
            rd_eff = clamp(rd_eff + rd_shift, LF_RD_MIN, LF_RD_MAX);
        } else {
            *creak_drift_state *= 0.85;
        }

        rd_eff = clamp(rd_eff, LF_RD_MIN, LF_RD_MAX);
        *cur_rd_f = ((rd_eff - LF_RD_MIN) / (LF_RD_MAX - LF_RD_MIN)) * (LF_RD_STEPS as f64);
        *cur_cycle_pitch_mul = cycle_pitch_mul;

        let f0_min_hz = if creak > 0.02 {
            30.0
        } else if is_singing {
            36.0
        } else {
            48.0
        };
        let f0_max_hz = if is_singing { 1480.0 } else { 1180.0 };
        let f0_approx = clamp(f0_arr[base_idx] * cycle_pitch_mul, f0_min_hz, f0_max_hz);
        *cur_amp_scale = amp_creak
            * (1.0 + shimmer)
            * (f0_approx / safe_f0_ref).powf(0.21)
            * (1.02 / rd_eff).powf(0.19);
        *cycle_idx += 1;
    };

    macro_rules! generate_baseband_step {
        ($base_idx:expr, $chunk_offset:expr) => {{
            let base_idx: usize = $base_idx;
            let chunk_offset: usize = $chunk_offset;
            if base_idx >= n {
                for sub in 0..os {
                    chunk_os[chunk_offset + sub] = 0.0;
                }
                true
            } else {
                let raw_flutter_wave =
                    0.42 * fl_im0 + 0.36 * fl_im1 + 0.15 * fl_im2 + 0.07 * fl_im3;
                {
                    let n_r0 = fl_re0 * cos_d0 - fl_im0 * sin_d0;
                    fl_im0 = fl_re0 * sin_d0 + fl_im0 * cos_d0;
                    fl_re0 = n_r0;
                    let n_r1 = fl_re1 * cos_d1 - fl_im1 * sin_d1;
                    fl_im1 = fl_re1 * sin_d1 + fl_im1 * cos_d1;
                    fl_re1 = n_r1;
                    let n_r2 = fl_re2 * cos_d2 - fl_im2 * sin_d2;
                    fl_im2 = fl_re2 * sin_d2 + fl_im2 * cos_d2;
                    fl_re2 = n_r2;
                    let n_r3 = fl_re3 * cos_d3 - fl_im3 * sin_d3;
                    fl_im3 = fl_re3 * sin_d3 + fl_im3 * cos_d3;
                    fl_re3 = n_r3;
                }

                let av = sanitize_av(av_arr[base_idx]);

                let av_slow_cur = if av <= 1e-6 && av_slow_z1.abs() < 1e-12 && av_slow_z2.abs() < 1e-12 {
                    av_slow_z1 = 0.0;
                    av_slow_z2 = 0.0;
                    0.0
                } else {
                    let y_av = av_lp_c.b0 * av + av_slow_z1;
                    av_slow_z1 = av_lp_c.b1 * av - av_lp_c.a1 * y_av + av_slow_z2;
                    av_slow_z2 = av_lp_c.b2 * av - av_lp_c.a2 * y_av;
                    y_av
                };

                if !active_voicing && av < 1e-4 {
                    if av <= 1e-6 && rd_drift_z1.abs() < 1e-12 && rd_drift_z2.abs() < 1e-12 {
                        rd_drift_z1 = 0.0;
                        rd_drift_z2 = 0.0;
                    } else {
                        let y_rd = rd_drift_z1;
                        rd_drift_z1 = -rd_lp_c.a1 * y_rd + rd_drift_z2;
                        rd_drift_z2 = -rd_lp_c.a2 * y_rd;
                    }
                    period_boundary[base_idx] = 1;
                    open_env[base_idx] = 0.0;
                    glottal_mod50[base_idx] = 1.0;
                    voiced_dur_sec = 0.0;
                    for sub in 0..os {
                        chunk_os[chunk_offset + sub] = 0.0;
                    }
                    true
                } else {
                    let g_noise = if rd_has_cached_spare {
                        rd_has_cached_spare = false;
                        rd_spare_gauss
                    } else {
                        let u1 = rd_drift_rand.next_f64().max(1e-12);
                        let u2 = rd_drift_rand.next_f64();
                        let mag = (-2.0 * u1.ln()).sqrt();
                        let ang = TWO_PI * u2;
                        rd_spare_gauss = mag * ang.sin();
                        rd_has_cached_spare = true;
                        mag * ang.cos()
                    };
                    let y_rd = rd_lp_c.b0 * g_noise + rd_drift_z1;
                    rd_drift_z1 = rd_lp_c.b1 * g_noise - rd_lp_c.a1 * y_rd + rd_drift_z2;
                    rd_drift_z2 = rd_lp_c.b2 * g_noise - rd_lp_c.a2 * y_rd;
                    let rd_drift_cur = y_rd;

                    let f0_base = f0_arr[base_idx];
                    let flutter_bloom = clamp(0.32 + voiced_dur_sec * 10.5, 0.32, 1.0);
                    let flutter_mul = 1.0 + flutter_amp_ratio * flutter_bloom * raw_flutter_wave;

                    let base_res_gate = if res_table.is_some() && av > 0.12 {
                        let u_av = clamp((av - 0.12) / 0.24, 0.0, 1.0);
                        let av_smooth_gate = u_av * u_av * (3.0 - 2.0 * u_av);
                        let onset_bloom = clamp(0.35 + voiced_dur_sec * 22.0, 0.35, 1.0);
                        let f0_presence_scale =
                            clamp(0.66 + 0.38 * ((f0_base - 105.0) / 105.0), 0.66, 1.06);
                        let f0_head_gate = if f0_base > 320.0 {
                            clamp(1.0 - (f0_base - 320.0) / 560.0, 0.30, 1.0)
                        } else {
                            1.0
                        };
                        base_res_mix * f0_presence_scale * av_smooth_gate * onset_bloom * f0_head_gate
                    } else {
                        0.0
                    };

                    let mut env_sum = 0.0;
                    let mut mod_sum = 0.0;
                    let mut all_zero = true;

                    for sub in 0..os {
                        if !active_voicing {
                            if av < 1e-4 {
                                period_boundary[base_idx] = 1;
                                voiced_dur_sec = 0.0;
                                chunk_os[chunk_offset + sub] = 0.0;
                                mod_sum += 1.0;
                                continue;
                            }
                            active_voicing = true;
                            phase = 0.0;
                            voiced_dur_sec = 0.0;
                            period_boundary[base_idx] = 1;
                            start_new_cycle(
                                base_idx,
                                &mut rand,
                                &mut shimmer_state,
                                &mut jitter_state,
                                &mut creak_drift_state,
                                &mut cycle_idx,
                                &mut cur_rd_f,
                                &mut cur_cycle_pitch_mul,
                                &mut cur_amp_scale,
                                rd_drift_cur,
                                av_slow_cur,
                                voiced_dur_sec,
                            );
                            smooth_rd_f = cur_rd_f;
                            smooth_amp_scale = cur_amp_scale;
                        }

                        smooth_rd_f += glottal_smooth_alpha * (cur_rd_f - smooth_rd_f);
                        smooth_amp_scale += glottal_smooth_alpha * (cur_amp_scale - smooth_amp_scale);

                        let r_idx = (smooth_rd_f as isize).clamp(0, (LF_RD_STEPS - 1) as isize) as usize;
                        let r_frac = smooth_rd_f - (r_idx as f64);
                        let ph_scaled = phase.clamp(0.0, 0.999_999_999_999) * (LF_PHASE_N as f64);
                        let k_idx = (ph_scaled as usize).min(LF_PHASE_N - 1);
                        let k_frac = ph_scaled - (k_idx as f64);

                        let off0 = r_idx * lf_stride + k_idx;
                        let off1 = off0 + lf_stride;

                        let w0 = lf_wave[off0] + k_frac * (lf_wave[off0 + 1] - lf_wave[off0]);
                        let w1 = lf_wave[off1] + k_frac * (lf_wave[off1 + 1] - lf_wave[off1]);
                        let mut glot_wave = w0 + r_frac * (w1 - w0);

                        if base_res_gate > 0.0 {
                            if let Some(rt) = res_table {
                                let te = (lf_te[r_idx] + r_frac * (lf_te[r_idx + 1] - lf_te[r_idx]))
                                    .clamp(1e-6, 1.0 - 1e-6);
                                let uw = if phase < te {
                                    0.6 * (phase / te)
                                } else {
                                    0.6 + 0.4 * ((phase - te) / (1.0 - te))
                                };
                                let r_pos = uw.max(0.0) * 256.0;
                                let r_int = r_pos as usize;
                                let r_i0 = r_int & 255;
                                let r_f = r_pos - (r_int as f64);
                                let r0 = sanitize_res_entry(rt[r_i0]);
                                let r1 = sanitize_res_entry(rt[(r_i0 + 1) & 255]);
                                let res_dc = (te / 0.6) * res_open_integral
                                    + ((1.0 - te) / 0.4) * res_ret_integral;
                                let res_val = (r0 + r_f * (r1 - r0)) - res_dc;
                                let rd_inst = LF_RD_MIN + smooth_rd_f * rd_step_scale;
                                let rd_gate = clamp(1.25 - 0.55 * (rd_inst - 1.0), 0.25, 1.15);
                                glot_wave += base_res_gate * rd_gate * res_val;
                            }
                        }

                        let sample_val = glot_wave * av * smooth_amp_scale;

                        let o0 = lf_open[off0] + k_frac * (lf_open[off0 + 1] - lf_open[off0]);
                        let o1 = lf_open[off1] + k_frac * (lf_open[off1 + 1] - lf_open[off1]);
                        let open_val = o0 + r_frac * (o1 - o0);

                        chunk_os[chunk_offset + sub] = sample_val;
                        if sample_val != 0.0 {
                            all_zero = false;
                        }
                        env_sum += open_val;
                        mod_sum += if av > 0.08 && phase >= 0.5 { 0.5 } else { 1.0 };

                        if av > 0.15 {
                            voiced_dur_sec += inv_sr_os;
                        } else {
                            voiced_dur_sec = (voiced_dur_sec - 2.0 * inv_sr_os).max(0.0);
                        }

                        let f0_min_sub = if creak_arr
                            .and_then(|c| c.get(base_idx).copied())
                            .map_or(false, |v| v > 0.02)
                        {
                            30.0
                        } else if is_singing {
                            36.0
                        } else {
                            48.0
                        };
                        let f0_max_sub = if is_singing { 1480.0 } else { 1180.0 };
                        let f0_inst = clamp(
                            f0_base * cur_cycle_pitch_mul * flutter_mul,
                            f0_min_sub,
                            f0_max_sub,
                        );
                        phase += f0_inst * inv_sr_os;

                        if phase >= 1.0 {
                            phase = wrap_unit_phase(phase);
                            period_boundary[base_idx] = 1;
                            if av < 1e-4 {
                                active_voicing = false;
                                phase = 0.0;
                            } else {
                                start_new_cycle(
                                    base_idx,
                                    &mut rand,
                                    &mut shimmer_state,
                                    &mut jitter_state,
                                    &mut creak_drift_state,
                                    &mut cycle_idx,
                                    &mut cur_rd_f,
                                    &mut cur_cycle_pitch_mul,
                                    &mut cur_amp_scale,
                                    rd_drift_cur,
                                    av_slow_cur,
                                    voiced_dur_sec,
                                );
                            }
                        }
                    }

                    open_env[base_idx] = env_sum * inv_os;
                    glottal_mod50[base_idx] = mod_sum * inv_os;
                    all_zero
                }
            }
        }};
    }

    anchor_flutter_phasors(
        0,
        &mut fl_re0,
        &mut fl_im0,
        &mut fl_re1,
        &mut fl_im1,
        &mut fl_re2,
        &mut fl_im2,
        &mut fl_re3,
        &mut fl_im3,
    );
    let mut history_has_non_zero = false;
    for m in 0..lead_base {
        if !generate_baseband_step!(m, half + m * os) {
            history_has_non_zero = true;
        }
    }

    let mut b_start = 0;
    while b_start < n {
        let b_len = GLOTTAL_BLOCK_BASE.min(n - b_start);
        let gen_start = b_start + lead_base;
        let gen_end_excl = gen_start + b_len;
        let clamped_gen_start = gen_start.min(n);
        let clamped_gen_end = gen_end_excl.min(n);

        if !active_voicing
            && !history_has_non_zero
            && av_slow_z1.abs() < 1e-12
            && av_slow_z2.abs() < 1e-12
            && rd_drift_z1.abs() < 1e-12
            && rd_drift_z2.abs() < 1e-12
        {
            let mut block_all_silent = true;
            for &av_v in &av_arr[clamped_gen_start..clamped_gen_end] {
                if sanitize_av(av_v) > 1e-6 {
                    block_all_silent = false;
                    break;
                }
            }
            if block_all_silent {
                av_slow_z1 = 0.0;
                av_slow_z2 = 0.0;
                rd_drift_z1 = 0.0;
                rd_drift_z2 = 0.0;
                voiced_dur_sec = 0.0;
                if clamped_gen_end > clamped_gen_start {
                    period_boundary[clamped_gen_start..clamped_gen_end].fill(1);
                    glottal_mod50[clamped_gen_start..clamped_gen_end].fill(1.0);
                }
                b_start += GLOTTAL_BLOCK_BASE;
                continue;
            }
        }

        anchor_flutter_phasors(
            gen_start,
            &mut fl_re0,
            &mut fl_im0,
            &mut fl_re1,
            &mut fl_im1,
            &mut fl_re2,
            &mut fl_im2,
            &mut fl_re3,
            &mut fl_im3,
        );

        let mut block_has_non_zero = history_has_non_zero;
        for m in 0..b_len {
            let is_zero = generate_baseband_step!(gen_start + m, hist_len_os + m * os);
            if !is_zero {
                block_has_non_zero = true;
            }
        }

        if block_has_non_zero {
            for loc in 0..b_len {
                let off = loc * os;
                let mut acc = 0.0;
                for j in 0..fir_taps {
                    acc += chunk_os[off + j] * fir[j];
                }
                glottal[b_start + loc] = acc;
            }
        }

        let tail_src = b_len * os;
        chunk_os.copy_within(tail_src..tail_src + hist_len_os, 0);
        history_has_non_zero = chunk_os[..hist_len_os].iter().any(|&v| v != 0.0);

        b_start += GLOTTAL_BLOCK_BASE;
    }

    period_boundary[0] = 1;
    GlottalSourceOutput {
        glottal,
        open_env,
        period_boundary,
        glottal_mod50,
    }
}
