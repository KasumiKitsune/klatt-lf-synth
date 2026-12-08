//! PCHIP Monotonic Interpolation & Multi-Scale Biomechanical Trajectory Smoother.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrajectoryMode {
    Source,
    Fast,
    Pitch,
    Formant,
}

pub fn box_blur_pass(src: &[f64], dst: &mut [f64], radius: usize) {
    let n = src.len().min(dst.len());
    if n == 0 {
        return;
    }
    if radius == 0 || n == 1 {
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    let r = radius.min(n - 1);
    let inv_w = 1.0 / ((2 * r + 1) as f64);

    let mut sum = src[0] * ((r + 1) as f64);
    for &val in &src[1..=r] {
        sum += val;
    }
    dst[0] = sum * inv_w;

    for i in 1..n {
        let out_idx = if i >= r + 1 { i - r - 1 } else { 0 };
        let in_idx = (i + r).min(n - 1);
        sum -= src[out_idx];
        sum += src[in_idx];
        dst[i] = sum * inv_w;
    }
}

pub fn smooth_3_pass_into(
    src: &[f64],
    sigma_samples: f64,
    scratch_a: &mut [f64],
    scratch_b: &mut [f64],
    out: &mut [f64],
) {
    let n = src.len().min(out.len());
    if n <= 2 || sigma_samples < 0.5 {
        out[..n].copy_from_slice(&src[..n]);
        return;
    }
    let r = (((4.0 * sigma_samples * sigma_samples + 1.0).sqrt() - 1.0) * 0.5)
        .round()
        .max(1.0) as usize;
    box_blur_pass(&src[..n], &mut scratch_a[..n], r);
    box_blur_pass(&scratch_a[..n], &mut scratch_b[..n], r);
    box_blur_pass(&scratch_b[..n], &mut out[..n], r);
}

pub fn gaussian_smooth_3_pass(
    src: &[f64],
    sigma_samples: f64,
    scratch_a: &mut [f64],
    scratch_b: &mut [f64],
) -> Vec<f64> {
    let mut out = vec![0.0; src.len()];
    smooth_3_pass_into(src, sigma_samples, scratch_a, scratch_b, &mut out);
    out
}

#[allow(clippy::too_many_arguments)]
pub fn pchip_eval_into(
    ts: &[f64],
    ys: &[f64],
    num_samples: usize,
    sr: f64,
    out: &mut [f64],
    h: &mut [f64],
    delta: &mut [f64],
    d: &mut [f64],
) {
    let m = ts.len().min(ys.len());
    let n = num_samples.min(out.len());
    if m == 0 {
        out[..n].fill(0.0);
        return;
    }
    if m == 1 {
        out[..n].fill(ys[0]);
        return;
    }

    for i in 0..(m - 1) {
        let dt = (ts[i + 1] - ts[i]).max(1e-7);
        h[i] = dt;
        delta[i] = (ys[i + 1] - ys[i]) / dt;
    }

    if m == 2 {
        d[0] = delta[0];
        d[1] = delta[0];
    } else {
        for i in 1..(m - 1) {
            if delta[i - 1] * delta[i] <= 0.0 {
                d[i] = 0.0;
            } else {
                let w1 = 2.0 * h[i] + h[i - 1];
                let w2 = h[i] + 2.0 * h[i - 1];
                d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
            }
        }
        let mut d0 = ((2.0 * h[0] + h[1]) * delta[0] - h[0] * delta[1]) / (h[0] + h[1]);
        if d0 * delta[0] <= 0.0 {
            d0 = 0.0;
        } else if delta[0] * delta[1] < 0.0 && d0.abs() > (3.0 * delta[0]).abs() {
            d0 = 3.0 * delta[0];
        }
        d[0] = d0;

        let mut dn = ((2.0 * h[m - 2] + h[m - 3]) * delta[m - 2] - h[m - 2] * delta[m - 3])
            / (h[m - 2] + h[m - 3]);
        if dn * delta[m - 2] <= 0.0 {
            dn = 0.0;
        } else if delta[m - 2] * delta[m - 3] < 0.0 && dn.abs() > (3.0 * delta[m - 2]).abs() {
            dn = 3.0 * delta[m - 2];
        }
        d[m - 1] = dn;
    }

    let inv_sr = 1.0 / sr;
    let mut seg = 0usize;
    let t_first = ts[0];
    let t_last = ts[m - 1];

    for (i, slot) in out[..n].iter_mut().enumerate() {
        let t = (i as f64) * inv_sr;
        if t <= t_first {
            *slot = ys[0];
            continue;
        }
        if t >= t_last {
            *slot = ys[m - 1];
            continue;
        }
        while seg < m - 2 && t >= ts[seg + 1] {
            seg += 1;
        }
        let hi = h[seg];
        let s = (t - ts[seg]) / hi;
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        *slot = h00 * ys[seg] + h10 * hi * d[seg] + h01 * ys[seg + 1] + h11 * hi * d[seg + 1];
    }
}

pub fn pchip_eval(ts: &[f64], ys: &[f64], num_samples: usize, sr: f64) -> Vec<f64> {
    let m = ts.len().min(ys.len());
    let mut out = vec![0.0; num_samples];
    let mut h = vec![0.0; m.saturating_sub(1).max(1)];
    let mut delta = vec![0.0; m.saturating_sub(1).max(1)];
    let mut d = vec![0.0; m.max(1)];
    pchip_eval_into(ts, ys, num_samples, sr, &mut out, &mut h, &mut delta, &mut d);
    out
}

pub fn build_landmark_mask(landmarks: &[f64], num_samples: usize, sr: f64, sigma: f64) -> Vec<f64> {
    let mut mask = vec![0.0; num_samples];
    if landmarks.is_empty() || num_samples == 0 {
        return mask;
    }
    let inv_2sig2 = 0.5 / (sigma * sigma);
    let half_win = (sigma * 3.6 * sr).ceil() as isize;
    let inv_sr = 1.0 / sr;

    for &t_lm in landmarks {
        if !t_lm.is_finite() {
            continue;
        }
        let center = (t_lm * sr).round() as isize;
        let i0 = (center - half_win).max(0) as usize;
        let i1 = (center + half_win).min((num_samples as isize) - 1);
        if i1 < i0 as isize {
            continue;
        }
        for i in i0..=(i1 as usize) {
            let dt = (i as f64) * inv_sr - t_lm;
            let g = (-dt * dt * inv_2sig2).exp();
            if g > mask[i] {
                mask[i] = g;
            }
        }
    }
    mask
}

#[allow(clippy::too_many_arguments)]
pub fn eval_dual_scale_track(
    ts: &[f64],
    ys: &[f64],
    num_samples: usize,
    sr: f64,
    lm_mask: Option<&[f64]>,
    fast_landmarks: bool,
    raw_work: &mut [f64],
    fast_work: &mut [f64],
    scratch_a: &mut [f64],
    scratch_b: &mut [f64],
    h_buf: &mut [f64],
    delta_buf: &mut [f64],
    d_buf: &mut [f64],
    mode: TrajectoryMode,
) -> Vec<f64> {
    let mut out = vec![0.0; num_samples];
    pchip_eval_into(ts, ys, num_samples, sr, raw_work, h_buf, delta_buf, d_buf);
    match mode {
        TrajectoryMode::Fast => {
            smooth_3_pass_into(raw_work, 0.0018 * sr, scratch_a, scratch_b, &mut out);
            out
        }
        TrajectoryMode::Pitch => {
            smooth_3_pass_into(raw_work, 0.0215 * sr, scratch_a, scratch_b, &mut out);
            out
        }
        TrajectoryMode::Formant => {
            smooth_3_pass_into(raw_work, 0.0094 * sr, scratch_a, scratch_b, &mut out);
            if !fast_landmarks {
                return out;
            }
            let Some(lm) = lm_mask else {
                return out;
            };
            smooth_3_pass_into(raw_work, 0.0048 * sr, scratch_a, scratch_b, fast_work);
            for i in 0..num_samples {
                let w = 0.54 * lm[i];
                out[i] = out[i] * (1.0 - w) + fast_work[i] * w;
            }
            out
        }
        TrajectoryMode::Source => {
            smooth_3_pass_into(raw_work, 0.0108 * sr, scratch_a, scratch_b, &mut out);
            if !fast_landmarks {
                return out;
            }
            let Some(lm) = lm_mask else {
                return out;
            };
            smooth_3_pass_into(raw_work, 0.002 * sr, scratch_a, scratch_b, fast_work);
            for i in 0..num_samples {
                let w = lm[i];
                out[i] = out[i] * (1.0 - w) + fast_work[i] * w;
            }
            out
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn make_dual_scale_track(
    ts: &[f64],
    ys: &[f64],
    num_samples: usize,
    sr: f64,
    lm_mask: Option<&[f64]>,
    fast_landmarks: bool,
    scratch_a: &mut [f64],
    scratch_b: &mut [f64],
    mode: TrajectoryMode,
) -> Vec<f64> {
    let m = ts.len().min(ys.len());
    let mut raw_work = vec![0.0; num_samples];
    let mut fast_work = vec![0.0; num_samples];
    let mut h_buf = vec![0.0; m.saturating_sub(1).max(1)];
    let mut delta_buf = vec![0.0; m.saturating_sub(1).max(1)];
    let mut d_buf = vec![0.0; m.max(1)];
    eval_dual_scale_track(
        ts,
        ys,
        num_samples,
        sr,
        lm_mask,
        fast_landmarks,
        &mut raw_work,
        &mut fast_work,
        scratch_a,
        scratch_b,
        &mut h_buf,
        &mut delta_buf,
        &mut d_buf,
        mode,
    )
}
