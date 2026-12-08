//! Klatt Spectral Tilt (`LpFilter1`), Pitch-Synchronous Normal-Form
//! Cascade/Parallel Resonators, Exact-Cancellation Pole-Zero Branches & RBJ Filters.

pub const TWO_PI: f64 = std::f64::consts::TAU;

#[inline]
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if !v.is_finite() {
        return lo;
    }
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

#[derive(Clone, Copy)]
pub enum ParamTrack<'a> {
    Const(f64),
    Slice(&'a [f64]),
}

impl<'a> ParamTrack<'a> {
    #[inline]
    pub fn is_const(self) -> bool {
        matches!(self, ParamTrack::Const(_))
    }

    #[inline]
    pub fn at(self, idx: usize) -> f64 {
        match self {
            ParamTrack::Const(v) => v,
            ParamTrack::Slice(s) => {
                if s.is_empty() {
                    0.0
                } else if idx < s.len() {
                    s[idx]
                } else {
                    s[s.len() - 1]
                }
            }
        }
    }
}

impl From<f64> for ParamTrack<'_> {
    #[inline]
    fn from(v: f64) -> Self {
        ParamTrack::Const(v)
    }
}

impl<'a> From<&'a [f64]> for ParamTrack<'a> {
    #[inline]
    fn from(s: &'a [f64]) -> Self {
        ParamTrack::Slice(s)
    }
}

impl<'a> From<&'a Vec<f64>> for ParamTrack<'a> {
    #[inline]
    fn from(v: &'a Vec<f64>) -> Self {
        ParamTrack::Slice(v.as_slice())
    }
}

// ---------------------------------------------------------------------------
// Biquad Filters (RBJ Audio EQ Cookbook) — Zero Hot-Loop Allocation
// ---------------------------------------------------------------------------

pub fn biquad_coeffs_hpf(fc: f64, sr: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 10.0, 0.47 * sr);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: (1.0 + c) / (2.0 * a0),
        b1: -(1.0 + c) / a0,
        b2: (1.0 + c) / (2.0 * a0),
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

pub fn biquad_coeffs_lpf(fc: f64, sr: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 1.0, 0.482 * sr);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: (1.0 - c) / (2.0 * a0),
        b1: (1.0 - c) / a0,
        b2: (1.0 - c) / (2.0 * a0),
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

pub fn biquad_coeffs_bpf(fc: f64, sr: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 15.0, 0.47 * sr);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q.max(1e-4));
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: alpha / a0,
        b1: 0.0,
        b2: -alpha / a0,
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

pub fn biquad_coeffs_notch(fc: f64, sr: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 15.0, 0.47 * sr);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q.max(1e-4));
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: 1.0 / a0,
        b1: (-2.0 * c) / a0,
        b2: 1.0 / a0,
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

pub fn biquad_coeffs_allpass(fc: f64, sr: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 15.0, 0.47 * sr);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q.max(1e-4));
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: (1.0 - alpha) / a0,
        b1: (-2.0 * c) / a0,
        b2: 1.0,
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

pub fn biquad_coeffs_low_shelf(fc: f64, sr: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 30.0, 0.46 * sr);
    let a_amp = 10.0_f64.powf(gain_db / 40.0);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let two_sqrt_a_alpha = 2.0 * a_amp.sqrt() * (s / (2.0 * q));
    let a0 = a_amp + 1.0 + (a_amp - 1.0) * c + two_sqrt_a_alpha;
    BiquadCoeffs {
        b0: (a_amp * (a_amp + 1.0 - (a_amp - 1.0) * c + two_sqrt_a_alpha)) / a0,
        b1: (2.0 * a_amp * (a_amp - 1.0 - (a_amp + 1.0) * c)) / a0,
        b2: (a_amp * (a_amp + 1.0 - (a_amp - 1.0) * c - two_sqrt_a_alpha)) / a0,
        a1: (-2.0 * (a_amp - 1.0 + (a_amp + 1.0) * c)) / a0,
        a2: (a_amp + 1.0 + (a_amp - 1.0) * c - two_sqrt_a_alpha) / a0,
    }
}

pub fn biquad_coeffs_high_shelf(fc: f64, sr: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 80.0, 0.46 * sr);
    let a_amp = 10.0_f64.powf(gain_db / 40.0);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let two_sqrt_a_alpha = 2.0 * a_amp.sqrt() * (s / (2.0 * q));
    let a0 = a_amp + 1.0 - (a_amp - 1.0) * c + two_sqrt_a_alpha;
    BiquadCoeffs {
        b0: (a_amp * (a_amp + 1.0 + (a_amp - 1.0) * c + two_sqrt_a_alpha)) / a0,
        b1: (-2.0 * a_amp * (a_amp - 1.0 + (a_amp + 1.0) * c)) / a0,
        b2: (a_amp * (a_amp + 1.0 + (a_amp - 1.0) * c - two_sqrt_a_alpha)) / a0,
        a1: (2.0 * (a_amp - 1.0 - (a_amp + 1.0) * c)) / a0,
        a2: (a_amp + 1.0 - (a_amp - 1.0) * c - two_sqrt_a_alpha) / a0,
    }
}

pub fn biquad_coeffs_peak_eq(fc: f64, sr: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let f = clamp(fc, 40.0, 0.465 * sr);
    let a_amp = 10.0_f64.powf(gain_db / 40.0);
    let w0 = (TWO_PI * f) / sr;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q);
    let a0 = 1.0 + alpha / a_amp;
    BiquadCoeffs {
        b0: (1.0 + alpha * a_amp) / a0,
        b1: (-2.0 * c) / a0,
        b2: (1.0 - alpha * a_amp) / a0,
        a1: (-2.0 * c) / a0,
        a2: (1.0 - alpha / a_amp) / a0,
    }
}

pub fn run_biquad_in_place(buf: &mut [f64], coeffs: BiquadCoeffs) {
    let BiquadCoeffs { b0, b1, b2, a1, a2 } = coeffs;
    let mut z1 = 0.0_f64;
    let mut z2 = 0.0_f64;
    for slot in buf.iter_mut() {
        let x = *slot;
        if x == 0.0 && z1.abs() < 1e-15 && z2.abs() < 1e-15 {
            z1 = 0.0;
            z2 = 0.0;
            *slot = 0.0;
            continue;
        }
        let yi = b0 * x + z1;
        z1 = b1 * x - a1 * yi + z2;
        z2 = b2 * x - a2 * yi;
        *slot = yi;
    }
}

pub fn run_biquad_into(input: &[f64], coeffs: BiquadCoeffs, out: &mut [f64]) {
    let n = input.len().min(out.len());
    let BiquadCoeffs { b0, b1, b2, a1, a2 } = coeffs;
    let mut z1 = 0.0_f64;
    let mut z2 = 0.0_f64;
    for i in 0..n {
        let x = input[i];
        if x == 0.0 && z1.abs() < 1e-15 && z2.abs() < 1e-15 {
            z1 = 0.0;
            z2 = 0.0;
            out[i] = 0.0;
            continue;
        }
        let yi = b0 * x + z1;
        z1 = b1 * x - a1 * yi + z2;
        z2 = b2 * x - a2 * yi;
        out[i] = yi;
    }
}

pub fn run_biquad(input: &[f64], coeffs: BiquadCoeffs) -> Vec<f64> {
    let mut out = vec![0.0; input.len()];
    run_biquad_into(input, coeffs, &mut out);
    out
}

pub fn run_bandpass_in_place(
    buf: &mut [f64],
    f_low: f64,
    f_high: f64,
    sr: f64,
    hp_stages: u32,
    lp_stages: u32,
) {
    let lo = clamp(f_low, 15.0, 0.445 * sr);
    let hi = clamp(f_high.max(lo + 40.0), lo + 40.0, 0.482 * sr);
    let hp_c = biquad_coeffs_hpf(lo, sr, 0.7071);
    let lp_c = biquad_coeffs_lpf(hi, sr, 0.7071);
    let hp_n = hp_stages.max(1);
    for _ in 0..hp_n {
        run_biquad_in_place(buf, hp_c);
    }
    for _ in 0..lp_stages {
        run_biquad_in_place(buf, lp_c);
    }
}

pub fn run_bandpass_into(
    input: &[f64],
    f_low: f64,
    f_high: f64,
    sr: f64,
    out: &mut [f64],
    hp_stages: u32,
    lp_stages: u32,
) {
    let n = input.len().min(out.len());
    out[..n].copy_from_slice(&input[..n]);
    run_bandpass_in_place(&mut out[..n], f_low, f_high, sr, hp_stages, lp_stages);
}

pub fn run_bandpass(
    input: &[f64],
    f_low: f64,
    f_high: f64,
    sr: f64,
    hp_stages: u32,
    lp_stages: u32,
) -> Vec<f64> {
    let mut out = input.to_vec();
    run_bandpass_in_place(&mut out, f_low, f_high, sr, hp_stages, lp_stages);
    out
}

// ---------------------------------------------------------------------------
// Klatt Exact Unity-DC 1-Pole Spectral Tilt Filter (`LpFilter1` at 3000 Hz)
// ---------------------------------------------------------------------------

pub fn run_klatt_tilt_filter_in_place(
    buf: &mut [f64],
    tilt_db_arr: ParamTrack<'_>,
    sr: f64,
    period_boundary: Option<&[u8]>,
) {
    let n = buf.len();
    if n == 0 {
        return;
    }
    let f_ref = 3000.0_f64.min(0.44 * sr);
    let cos_w = ((TWO_PI * f_ref) / sr).cos();
    let is_const = tilt_db_arr.is_const();

    let compute_ab = |tilt_db: f64| -> (f64, f64) {
        let t = clamp(tilt_db, 0.0, 34.0);
        if t <= 0.015 {
            return (1.0, 0.0);
        }
        let g = clamp(10.0_f64.powf(-t / 20.0), 0.02, 0.999);
        let g2 = g * g;
        let q = (1.0 - g2 * cos_w) / (1.0 - g2).max(1e-12);
        let b = q - (q * q - 1.0).max(0.0).sqrt();
        (1.0 - b, b)
    };

    let (mut a, mut b) = compute_ab(tilt_db_arr.at(0));
    let mut y1 = 0.0_f64;
    let mut dirty_idx: Option<usize> = None;

    for i in 0..n {
        let x = buf[i];
        let is_boundary = !is_const
            && i > 0
            && match period_boundary {
                Some(pb) if pb.len() == n => pb[i] != 0,
                _ => true,
            };
        if x == 0.0 && y1.abs() < 1e-11 {
            y1 = 0.0;
            buf[i] = 0.0;
            if is_boundary {
                dirty_idx = Some(i);
            }
            continue;
        }
        if is_boundary {
            let (na, nb) = compute_ab(tilt_db_arr.at(i));
            a = na;
            b = nb;
            dirty_idx = None;
        } else if !is_const {
            if let Some(d_idx) = dirty_idx {
                let (na, nb) = compute_ab(tilt_db_arr.at(d_idx));
                a = na;
                b = nb;
                dirty_idx = None;
            }
        }
        y1 = a * x + b * y1;
        buf[i] = y1;
    }
}

pub fn run_klatt_tilt_filter(
    input: &[f64],
    tilt_db_arr: ParamTrack<'_>,
    sr: f64,
    out: &mut [f64],
    period_boundary: Option<&[u8]>,
) {
    let n = input.len().min(out.len());
    out[..n].copy_from_slice(&input[..n]);
    run_klatt_tilt_filter_in_place(&mut out[..n], tilt_db_arr, sr, period_boundary);
}

pub fn run_klatt_output_lp_filter_in_place(buf: &mut [f64], sr: f64) {
    run_biquad_in_place(buf, biquad_coeffs_lpf(16200.0_f64.min(0.478 * sr), sr, 0.68));
}

pub fn run_klatt_output_lp_filter(input: &[f64], sr: f64, out: &mut [f64]) {
    run_biquad_into(
        input,
        biquad_coeffs_lpf(16200.0_f64.min(0.478 * sr), sr, 0.68),
        out,
    );
}

// ---------------------------------------------------------------------------
// Unconditionally Stable Normal-Form Complex Resonators & Pole-Zero Branches
// ---------------------------------------------------------------------------

#[inline]
fn compute_min_flesh_bandwidth(f_hz: f64, nyq_guard_start: f64, nyq_guard_span: f64) -> f64 {
    let rad_floor = if f_hz > 1050.0 {
        35.0 + 0.015 * (f_hz - 1050.0)
    } else {
        35.0
    };
    if f_hz > nyq_guard_start {
        rad_floor.max(35.0 + ((f_hz - nyq_guard_start) / nyq_guard_span) * 340.0)
    } else {
        rad_floor
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_normal_form_resonator_in_place(
    sig: &mut [f64],
    f_arr: ParamTrack<'_>,
    bw_arr: ParamTrack<'_>,
    sr: f64,
    open_env: Option<&[f64]>,
    av_arr: Option<&[f64]>,
    delta_bw_open: f64,
    period_boundary: Option<&[u8]>,
) {
    let n = sig.len();
    if n == 0 {
        return;
    }
    let max_f = 0.45 * sr;
    let nyq_guard_start = 0.38 * sr;
    let nyq_guard_span = (max_f - nyq_guard_start).max(1.0);
    let pi_over_sr = std::f64::consts::PI / sr;
    let two_pi_over_sr = TWO_PI / sr;
    let c_open_const = if delta_bw_open > 0.0 {
        pi_over_sr * delta_bw_open
    } else {
        0.0
    };
    let open_mod_pair = if delta_bw_open > 0.0 {
        match (open_env, av_arr) {
            (Some(oe), Some(av)) if oe.len() >= n && av.len() >= n => Some((oe, av)),
            _ => None,
        }
    } else {
        None
    };
    let both_const = f_arr.is_const() && bw_arr.is_const();

    let mut zr = 0.0;
    let mut zi = 0.0;

    if let Some(pb) = period_boundary.filter(|p| p.len() == n) {
        let mut f_cur = clamp(f_arr.at(0), 110.0, max_f);
        let min_bw0 = compute_min_flesh_bandwidth(f_cur, nyq_guard_start, nyq_guard_span);
        let bw_cur = clamp(bw_arr.at(0), min_bw0, 2800.0);
        let mut r = (-pi_over_sr * bw_cur).exp();
        let w = two_pi_over_sr * f_cur;
        let mut cw = w.cos();
        let mut sw = w.sin();
        let mut pr = r * cw;
        let mut pi = r * sw;
        let mut a_cur = 1.0 - 2.0 * pr + r * r;
        let mut g = a_cur / (pi + 1e-12);
        let mut dirty_idx: Option<usize> = None;

        let update_coeffs = |idx: usize,
                             f_cur: &mut f64,
                             r: &mut f64,
                             cw: &mut f64,
                             sw: &mut f64,
                             pr: &mut f64,
                             pi: &mut f64,
                             a_cur: &mut f64,
                             g: &mut f64,
                             zr: &mut f64,
                             zi: &mut f64| {
            let f_next = clamp(f_arr.at(idx), 110.0, max_f);
            let min_bw = compute_min_flesh_bandwidth(f_next, nyq_guard_start, nyq_guard_span);
            let bw_next = clamp(bw_arr.at(idx), min_bw, 2800.0);
            let r_next = (-pi_over_sr * bw_next).exp();
            let w_next = two_pi_over_sr * f_next;
            let cw_next = w_next.cos();
            let sw_next = w_next.sin();
            let pr_next = r_next * cw_next;
            let pi_next = r_next * sw_next;
            let a_next = 1.0 - 2.0 * pr_next + r_next * r_next;

            if f_next < *f_cur * 0.94 && *a_cur > 1e-12 && (*zr != 0.0 || *zi != 0.0) {
                let e_scale = clamp(((a_next / *a_cur) / (0.94 * 0.94)).sqrt(), 0.4, 1.0);
                *zr *= e_scale;
                *zi *= e_scale;
            }

            *f_cur = f_next;
            *r = r_next;
            *cw = cw_next;
            *sw = sw_next;
            *pr = pr_next;
            *pi = pi_next;
            *a_cur = a_next;
            *g = a_next / (pi_next + 1e-12);
        };

        for i in 0..n {
            let xi = sig[i];
            let is_upd = i > 0 && pb[i] != 0 && !both_const;

            if xi == 0.0 && zr * zr + zi * zi < 1e-22 {
                zr = 0.0;
                zi = 0.0;
                sig[i] = 0.0;
                if is_upd {
                    dirty_idx = Some(i);
                }
                continue;
            }

            if is_upd {
                update_coeffs(
                    i, &mut f_cur, &mut r, &mut cw, &mut sw, &mut pr, &mut pi, &mut a_cur, &mut g,
                    &mut zr, &mut zi,
                );
                dirty_idx = None;
            } else if let Some(d_idx) = dirty_idx {
                update_coeffs(
                    d_idx, &mut f_cur, &mut r, &mut cw, &mut sw, &mut pr, &mut pi, &mut a_cur,
                    &mut g, &mut zr, &mut zi,
                );
                dirty_idx = None;
            }

            if let Some((oe, av)) = open_mod_pair {
                if av[i] > 0.05 {
                    let dm = clamp(c_open_const * oe[i], 0.0, 0.45);
                    let r_eff = r * (1.0 - dm + 0.5 * dm * dm - dm * dm * dm * 0.1666666667);
                    let pr_eff = r_eff * cw;
                    let pi_eff = r_eff * sw;
                    let g_eff = (1.0 - 2.0 * pr_eff + r_eff * r_eff) / (pi_eff + 1e-12);
                    let next_zr = pr_eff * zr - pi_eff * zi + g_eff * xi;
                    let next_zi = pi_eff * zr + pr_eff * zi;
                    zr = next_zr;
                    zi = next_zi;
                    sig[i] = zi;
                    continue;
                }
            }

            let next_zr = pr * zr - pi * zi + g * xi;
            let next_zi = pi * zr + pr * zi;
            zr = next_zr;
            zi = next_zi;
            sig[i] = zi;
        }
        return;
    }

    let hop = ((sr * 0.001).round() as usize).max(1);
    let mut f_prev = clamp(f_arr.at(0), 110.0, max_f);
    let min_bw0 = compute_min_flesh_bandwidth(f_prev, nyq_guard_start, nyq_guard_span);
    let bw0 = clamp(bw_arr.at(0), min_bw0, 2800.0);
    let mut r0 = (-pi_over_sr * bw0).exp();
    let w0 = two_pi_over_sr * f_prev;
    let mut cos0 = w0.cos();
    let mut sin0 = w0.sin();
    let mut a_prev = 1.0 - 2.0 * r0 * cos0 + r0 * r0;

    let mut seg_start = 0;
    while seg_start < n {
        let seg_end = (seg_start + hop).min(n);
        let seg_len = seg_end - seg_start;
        let next_idx = seg_end.min(n - 1);

        let f1 = clamp(f_arr.at(next_idx), 110.0, max_f);
        let min_bw1 = compute_min_flesh_bandwidth(f1, nyq_guard_start, nyq_guard_span);
        let bw1 = clamp(bw_arr.at(next_idx), min_bw1, 2800.0);
        let r1 = (-pi_over_sr * bw1).exp();
        let w1 = two_pi_over_sr * f1;
        let cos1 = w1.cos();
        let sin1 = w1.sin();
        let a_next = 1.0 - 2.0 * r1 * cos1 + r1 * r1;

        if f1 < f_prev * 0.94 && a_prev > 1e-12 {
            let e_scale = clamp(((a_next / a_prev) / (0.94 * 0.94)).sqrt(), 0.4, 1.0);
            zr *= e_scale;
            zi *= e_scale;
        }

        let inv_len = 1.0 / (seg_len as f64);
        let dr = (r1 - r0) * inv_len;
        let dcos = (cos1 - cos0) * inv_len;
        let dsin = (sin1 - sin0) * inv_len;

        let mut r = r0;
        let mut cw = cos0;
        let mut sw = sin0;

        if let Some((oe, av)) = open_mod_pair {
            for i in seg_start..seg_end {
                let xi = sig[i];
                let mut r_eff = r;
                if av[i] > 0.05 {
                    let dm = clamp(c_open_const * oe[i], 0.0, 0.45);
                    r_eff = r * (1.0 - dm + 0.5 * dm * dm - dm * dm * dm * 0.1666666667);
                }
                let pr = r_eff * cw;
                let pi = r_eff * sw;
                let pole_mod_sq = pr * pr + pi * pi;
                let g = (1.0 - 2.0 * pr + pole_mod_sq) / (pi + 1e-12);
                let next_zr = pr * zr - pi * zi + g * xi;
                let next_zi = pi * zr + pr * zi;
                zr = next_zr;
                zi = next_zi;
                sig[i] = zi;
                r += dr;
                cw += dcos;
                sw += dsin;
            }
        } else {
            for slot in &mut sig[seg_start..seg_end] {
                let xi = *slot;
                let pr = r * cw;
                let pi = r * sw;
                let pole_mod_sq = pr * pr + pi * pi;
                let g = (1.0 - 2.0 * pr + pole_mod_sq) / (pi + 1e-12);
                let next_zr = pr * zr - pi * zi + g * xi;
                let next_zi = pi * zr + pr * zi;
                zr = next_zr;
                zi = next_zi;
                *slot = zi;
                r += dr;
                cw += dcos;
                sw += dsin;
            }
        }

        f_prev = f1;
        a_prev = a_next;
        r0 = r1;
        cos0 = cos1;
        sin0 = sin1;
        seg_start += hop;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_normal_form_resonator(
    x: &[f64],
    f_arr: ParamTrack<'_>,
    bw_arr: ParamTrack<'_>,
    sr: f64,
    out: &mut [f64],
    open_env: Option<&[f64]>,
    av_arr: Option<&[f64]>,
    delta_bw_open: f64,
    period_boundary: Option<&[u8]>,
) {
    let n = x.len().min(out.len());
    out[..n].copy_from_slice(&x[..n]);
    run_normal_form_resonator_in_place(
        &mut out[..n],
        f_arr,
        bw_arr,
        sr,
        open_env,
        av_arr,
        delta_bw_open,
        period_boundary,
    );
}

#[derive(Clone, Copy)]
struct PoleZeroCoeffs {
    fp: f64,
    ap: f64,
    cp: f64,
    bp: f64,
    c1: f64,
    c2: f64,
    norm: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn run_pole_zero_branch_in_place(
    sig: &mut [f64],
    fp_arr: ParamTrack<'_>,
    bwp_arr: ParamTrack<'_>,
    fz_arr: ParamTrack<'_>,
    bwz_arr: ParamTrack<'_>,
    sr: f64,
    mut u_buf: Option<&mut [f64]>,
    period_boundary: Option<&[u8]>,
) {
    let n = sig.len();
    if n == 0 {
        return;
    }
    let max_f = 0.45 * sr;
    let nyq_guard_start = 0.38 * sr;
    let nyq_guard_span = (max_f - nyq_guard_start).max(1.0);
    let pi_over_sr = std::f64::consts::PI / sr;
    let two_pi_over_sr = TWO_PI / sr;
    const MAX_NYQ_GAIN: f64 = 2.0;

    let calc_coeffs = |idx: usize| -> PoleZeroCoeffs {
        let fp = clamp(fp_arr.at(idx), 110.0, max_f);
        let min_bwp = compute_min_flesh_bandwidth(fp, nyq_guard_start, nyq_guard_span);
        let bwp = clamp(bwp_arr.at(idx), min_bwp, 2800.0);
        let fz = clamp(fz_arr.at(idx), 110.0, max_f);
        let min_bwz = compute_min_flesh_bandwidth(fz, nyq_guard_start, nyq_guard_span);
        let bwz = clamp(bwz_arr.at(idx), min_bwz, 2800.0);

        let rp = (-pi_over_sr * bwp).exp();
        let cp = 2.0 * rp * (two_pi_over_sr * fp).cos();
        let bp = -rp * rp;
        let ap = (1.0 - cp - bp).max(1e-9);
        let nyq_pole_den = (1.0 + cp - bp).max(1e-6);
        let pole_nyq_mag = ap / nyq_pole_den;

        let rz = (-pi_over_sr * bwz).exp();
        let c1 = -2.0 * rz * (two_pi_over_sr * fz).cos();
        let c2 = rz * rz;
        let dc_zero_mag = 1.0 + c1 + c2;
        let nyq_zero_mag = (1.0 - c1 + c2).max(1e-6);
        let min_safe_norm = (pole_nyq_mag * nyq_zero_mag) / MAX_NYQ_GAIN;
        let norm = dc_zero_mag.max(min_safe_norm).max(1e-6);

        PoleZeroCoeffs {
            fp,
            ap,
            cp,
            bp,
            c1,
            c2,
            norm,
        }
    };

    let mut cur = calc_coeffs(0);
    let mut u1 = 0.0_f64;
    let mut u2 = 0.0_f64;
    let mut dirty_idx: Option<usize> = None;
    let all_const =
        fp_arr.is_const() && bwp_arr.is_const() && fz_arr.is_const() && bwz_arr.is_const();
    let hop = ((sr * 0.001).round() as usize).max(1);

    for i in 0..n {
        let xi = sig[i];
        let should_update = if !all_const && i > 0 {
            match period_boundary {
                Some(pb) if pb.len() == n => pb[i] != 0,
                _ => i % hop == 0,
            }
        } else {
            false
        };

        if xi == 0.0 && u1.abs() < 1e-11 && u2.abs() < 1e-11 {
            u1 = 0.0;
            u2 = 0.0;
            if let Some(ub) = u_buf.as_deref_mut() {
                if i < ub.len() {
                    ub[i] = 0.0;
                }
            }
            sig[i] = 0.0;
            if should_update {
                dirty_idx = Some(i);
            }
            continue;
        }

        if should_update || dirty_idx.is_some() {
            let upd_idx = if should_update {
                i
            } else {
                dirty_idx.unwrap_or(0)
            };
            let next = calc_coeffs(upd_idx);
            if next.fp < cur.fp * 0.94 && cur.ap > 1e-12 && (u1 != 0.0 || u2 != 0.0) {
                let e_scale = clamp(((next.ap / cur.ap) / (0.94 * 0.94)).sqrt(), 0.4, 1.0);
                u1 *= e_scale;
                u2 *= e_scale;
            }
            cur = next;
            dirty_idx = None;
        }

        let u0 = cur.ap * xi + cur.cp * u1 + cur.bp * u2;
        if let Some(ub) = u_buf.as_deref_mut() {
            if i < ub.len() {
                ub[i] = u0;
            }
        }
        sig[i] = (u0 + cur.c1 * u1 + cur.c2 * u2) / cur.norm;
        u2 = u1;
        u1 = u0;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_pole_zero_branch(
    x: &[f64],
    fp_arr: ParamTrack<'_>,
    bwp_arr: ParamTrack<'_>,
    fz_arr: ParamTrack<'_>,
    bwz_arr: ParamTrack<'_>,
    sr: f64,
    u_buf: Option<&mut [f64]>,
    out: &mut [f64],
    period_boundary: Option<&[u8]>,
) {
    let n = x.len().min(out.len());
    out[..n].copy_from_slice(&x[..n]);
    run_pole_zero_branch_in_place(
        &mut out[..n],
        fp_arr,
        bwp_arr,
        fz_arr,
        bwz_arr,
        sr,
        u_buf,
        period_boundary,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn run_weighted_pole_zero_in_place(
    sig: &mut [f64],
    weight_arr: &[f64],
    anchor_f: f64,
    anchor_bw: f64,
    pole_f: f64,
    pole_bw: f64,
    zero_f_arr_or_const: ParamTrack<'_>,
    zero_bw: f64,
    atten_mul: f64,
    sr: f64,
    period_boundary: Option<&[u8]>,
) {
    let n = sig.len().min(weight_arr.len());
    if n == 0 {
        return;
    }
    let max_f = 0.45 * sr;
    let nyq_guard_start = 0.38 * sr;
    let nyq_guard_span = (max_f - nyq_guard_start).max(1.0);
    let pi_over_sr = std::f64::consts::PI / sr;
    let two_pi_over_sr = TWO_PI / sr;
    const MAX_NYQ_GAIN: f64 = 2.0;
    let hop = ((sr * 0.001).round() as usize).max(1);

    let calc_coeffs = |idx: usize| -> PoleZeroCoeffs {
        let w = weight_arr[idx];
        let z_target = zero_f_arr_or_const.at(idx);
        let fp = clamp(anchor_f + w * (pole_f - anchor_f), 110.0, max_f);
        let min_bwp = compute_min_flesh_bandwidth(fp, nyq_guard_start, nyq_guard_span);
        let bwp = clamp(anchor_bw + w * (pole_bw - anchor_bw), min_bwp, 2800.0);
        let fz = clamp(anchor_f + w * (z_target - anchor_f), 110.0, max_f);
        let min_bwz = compute_min_flesh_bandwidth(fz, nyq_guard_start, nyq_guard_span);
        let bwz = clamp(anchor_bw + w * (zero_bw - anchor_bw), min_bwz, 2800.0);

        let rp = (-pi_over_sr * bwp).exp();
        let cp = 2.0 * rp * (two_pi_over_sr * fp).cos();
        let bp = -rp * rp;
        let ap = (1.0 - cp - bp).max(1e-9);
        let nyq_pole_den = (1.0 + cp - bp).max(1e-6);
        let pole_nyq_mag = ap / nyq_pole_den;

        let rz = (-pi_over_sr * bwz).exp();
        let c1 = -2.0 * rz * (two_pi_over_sr * fz).cos();
        let c2 = rz * rz;
        let dc_zero_mag = 1.0 + c1 + c2;
        let nyq_zero_mag = (1.0 - c1 + c2).max(1e-6);
        let min_safe_norm = (pole_nyq_mag * nyq_zero_mag) / MAX_NYQ_GAIN;
        let norm = dc_zero_mag.max(min_safe_norm).max(1e-6);

        PoleZeroCoeffs {
            fp,
            ap,
            cp,
            bp,
            c1,
            c2,
            norm,
        }
    };

    let mut cur = calc_coeffs(0);
    let mut u1 = 0.0_f64;
    let mut u2 = 0.0_f64;
    let mut dirty_idx: Option<usize> = None;

    for i in 0..n {
        let xi = sig[i];
        let should_update = i > 0
            && match period_boundary {
                Some(pb) if pb.len() == n => pb[i] != 0,
                _ => i % hop == 0,
            };

        if xi == 0.0 && u1.abs() < 1e-11 && u2.abs() < 1e-11 {
            u1 = 0.0;
            u2 = 0.0;
            sig[i] = 0.0;
            if should_update {
                dirty_idx = Some(i);
            }
            continue;
        }

        if should_update || dirty_idx.is_some() {
            let upd_idx = if should_update {
                i
            } else {
                dirty_idx.unwrap_or(0)
            };
            let next = calc_coeffs(upd_idx);
            if next.fp < cur.fp * 0.94 && cur.ap > 1e-12 && (u1 != 0.0 || u2 != 0.0) {
                let e_scale = clamp(((next.ap / cur.ap) / (0.94 * 0.94)).sqrt(), 0.4, 1.0);
                u1 *= e_scale;
                u2 *= e_scale;
            }
            cur = next;
            dirty_idx = None;
        }

        let u0 = cur.ap * xi + cur.cp * u1 + cur.bp * u2;
        let y0 = (u0 + cur.c1 * u1 + cur.c2 * u2) / cur.norm;
        u2 = u1;
        u1 = u0;
        sig[i] = y0 * (1.0 - atten_mul * weight_arr[i]);
    }
}

/// Direct-zero weighted pole-zero branch: keeps the antiformant zero centered at `zero_f_arr`
/// regardless of partial coupling weight `w ∈ [0, 1]`. At `w = 0`, pole == zero (exact unity
/// cancellation); as `w -> 1`, pole moves from `zero_f` to `pole_f` and zero bandwidth narrows
/// to `zero_bw`, growing notch depth cleanly without sweeping the antiformant through F1.
#[allow(clippy::too_many_arguments)]
pub fn run_weighted_direct_pole_zero_in_place(
    sig: &mut [f64],
    weight_arr: &[f64],
    pole_f_arr: ParamTrack<'_>,
    pole_bw_arr: ParamTrack<'_>,
    zero_f_arr: ParamTrack<'_>,
    zero_bw_arr: ParamTrack<'_>,
    atten_mul: f64,
    sr: f64,
    period_boundary: Option<&[u8]>,
) {
    let n = sig.len().min(weight_arr.len());
    if n == 0 {
        return;
    }
    let max_f = 0.45 * sr;
    let nyq_guard_start = 0.38 * sr;
    let nyq_guard_span = (max_f - nyq_guard_start).max(1.0);
    let pi_over_sr = std::f64::consts::PI / sr;
    let two_pi_over_sr = TWO_PI / sr;
    const MAX_NYQ_GAIN: f64 = 2.0;
    let hop = ((sr * 0.001).round() as usize).max(1);

    let calc_coeffs = |idx: usize| -> PoleZeroCoeffs {
        let w = clamp(weight_arr[idx], 0.0, 1.0);
        let z_target = clamp(zero_f_arr.at(idx), 110.0, max_f);
        let p_target = clamp(pole_f_arr.at(idx), 110.0, max_f);
        let z_bw_target = zero_bw_arr.at(idx);
        let p_bw_target = pole_bw_arr.at(idx);

        // Zero stays anchored at z_target; bandwidth widens smoothly as w -> 0.
        let fz = z_target;
        let min_bwz = compute_min_flesh_bandwidth(fz, nyq_guard_start, nyq_guard_span);
        let z_bw_wide = (z_bw_target * 2.1).max(260.0);
        let bwz = clamp(z_bw_wide + w * (z_bw_target - z_bw_wide), min_bwz, 2800.0);

        // Pole moves smoothly from z_target (exact cancellation at w=0) to p_target at w=1.
        let fp = clamp(fz + w * (p_target - fz), 110.0, max_f);
        let min_bwp = compute_min_flesh_bandwidth(fp, nyq_guard_start, nyq_guard_span);
        let bwp = clamp(bwz + w * (p_bw_target - bwz), min_bwp, 2800.0);

        let rp = (-pi_over_sr * bwp).exp();
        let cp = 2.0 * rp * (two_pi_over_sr * fp).cos();
        let bp = -rp * rp;
        let ap = (1.0 - cp - bp).max(1e-9);
        let nyq_pole_den = (1.0 + cp - bp).max(1e-6);
        let pole_nyq_mag = ap / nyq_pole_den;

        let rz = (-pi_over_sr * bwz).exp();
        let c1 = -2.0 * rz * (two_pi_over_sr * fz).cos();
        let c2 = rz * rz;
        let dc_zero_mag = 1.0 + c1 + c2;
        let nyq_zero_mag = (1.0 - c1 + c2).max(1e-6);
        let min_safe_norm = (pole_nyq_mag * nyq_zero_mag) / MAX_NYQ_GAIN;
        let norm = dc_zero_mag.max(min_safe_norm).max(1e-6);

        PoleZeroCoeffs {
            fp,
            ap,
            cp,
            bp,
            c1,
            c2,
            norm,
        }
    };

    let mut cur = calc_coeffs(0);
    let mut u1 = 0.0_f64;
    let mut u2 = 0.0_f64;
    let mut dirty_idx: Option<usize> = None;

    for i in 0..n {
        let xi = sig[i];
        let should_update = i > 0
            && match period_boundary {
                Some(pb) if pb.len() == n => pb[i] != 0,
                _ => i % hop == 0,
            };

        if xi == 0.0 && u1.abs() < 1e-11 && u2.abs() < 1e-11 {
            u1 = 0.0;
            u2 = 0.0;
            sig[i] = 0.0;
            if should_update {
                dirty_idx = Some(i);
            }
            continue;
        }

        if should_update || dirty_idx.is_some() {
            let upd_idx = if should_update {
                i
            } else {
                dirty_idx.unwrap_or(0)
            };
            let next = calc_coeffs(upd_idx);
            if next.fp < cur.fp * 0.94 && cur.ap > 1e-12 && (u1 != 0.0 || u2 != 0.0) {
                let e_scale = clamp(((next.ap / cur.ap) / (0.94 * 0.94)).sqrt(), 0.4, 1.0);
                u1 *= e_scale;
                u2 *= e_scale;
            }
            cur = next;
            dirty_idx = None;
        }

        let u0 = cur.ap * xi + cur.cp * u1 + cur.bp * u2;
        let y0 = (u0 + cur.c1 * u1 + cur.c2 * u2) / cur.norm;
        u2 = u1;
        u1 = u0;
        sig[i] = y0 * (1.0 - atten_mul * weight_arr[i]);
    }
}

pub fn run_klatt_parallel_resonator(
    x_diff: &[f64],
    f_arr: ParamTrack<'_>,
    bw_arr: ParamTrack<'_>,
    sr: f64,
    out: &mut [f64],
    period_boundary: Option<&[u8]>,
    sign: f64,
) {
    let n = x_diff.len().min(out.len());
    if n == 0 {
        return;
    }
    let max_f = 0.448 * sr;
    let pi_over_sr = std::f64::consts::PI / sr;
    let two_pi_over_sr = TWO_PI / sr;
    let is_const = f_arr.is_const() && bw_arr.is_const();
    let hop = ((sr * 0.001).round() as usize).max(1);

    let calc = |idx: usize| -> (f64, f64, f64) {
        let f = clamp(f_arr.at(idx), 160.0, max_f);
        let bw = clamp(bw_arr.at(idx), 45.0, 2600.0);
        let r = (-pi_over_sr * bw).exp();
        let w = two_pi_over_sr * f;
        let c = 2.0 * r * w.cos();
        let b = -r * r;
        let diff_gain = (2.0 - 2.0 * w.cos()).max(1e-6).sqrt().max(0.08);
        let peak_norm = (1.0 - r) * w.sin().max(0.14);
        let a = (sign * peak_norm) / diff_gain;
        (a, c, b)
    };

    let (mut cur_a, mut cur_c, mut cur_b) = calc(0);
    let mut y1 = 0.0_f64;
    let mut y2 = 0.0_f64;
    let mut dirty_idx: Option<usize> = None;

    for i in 0..n {
        let xi = x_diff[i];
        let upd = !is_const
            && i > 0
            && match period_boundary {
                Some(pb) if pb.len() == n => pb[i] != 0,
                _ => i % hop == 0,
            };

        if xi == 0.0 && y1.abs() < 1e-11 && y2.abs() < 1e-11 {
            y1 = 0.0;
            y2 = 0.0;
            out[i] = 0.0;
            if upd {
                dirty_idx = Some(i);
            }
            continue;
        }

        if upd || dirty_idx.is_some() {
            let idx = if upd { i } else { dirty_idx.unwrap_or(0) };
            let (na, nc, nb) = calc(idx);
            cur_a = na;
            cur_c = nc;
            cur_b = nb;
            dirty_idx = None;
        }

        let y0 = cur_a * xi + cur_c * y1 + cur_b * y2;
        y2 = y1;
        y1 = y0;
        out[i] = y0;
    }
}
