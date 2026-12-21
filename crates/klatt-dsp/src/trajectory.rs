//! PCHIP Monotonic Interpolation & Multi-Scale Biomechanical Trajectory Smoother.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrajectoryMode {
    Source,
    Fast,
    Pitch,
    Formant,
}

#[inline]
fn sanitize_finite(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[inline]
fn box_blur_window_mean_scaled(src: &[f64], n: usize, i: usize, r: usize, inv_w: f64) -> f64 {
    let left_pad = r.saturating_sub(i);
    let right_pad = (i + r).saturating_sub(n - 1);
    let start = i.saturating_sub(r);
    let end = (i + r).min(n - 1);

    let mut acc = (sanitize_finite(src[0]) * inv_w) * (left_pad as f64);
    for &val in &src[start..=end] {
        acc += sanitize_finite(val) * inv_w;
    }
    acc += (sanitize_finite(src[n - 1]) * inv_w) * (right_pad as f64);
    if acc.is_finite() {
        acc
    } else {
        0.0
    }
}

pub fn box_blur_pass(src: &[f64], dst: &mut [f64], radius: usize) {
    let n = src.len().min(dst.len());
    if n == 0 {
        return;
    }
    let all_safe = src[..n].iter().all(|&v| v.abs() < 1e290);
    if radius == 0 || n == 1 {
        if all_safe {
            dst[..n].copy_from_slice(&src[..n]);
        } else {
            for (out, &val) in dst[..n].iter_mut().zip(&src[..n]) {
                *out = sanitize_finite(val);
            }
        }
        return;
    }
    let r = radius.min(n - 1);
    let inv_w = 1.0 / ((2 * r + 1) as f64);

    if all_safe {
        let mut sum = src[0] * ((r + 1) as f64);
        for &val in &src[1..=r] {
            sum += val;
        }
        dst[0] = sum * inv_w;

        for i in 1..n {
            let out_idx = if i > r { i - r - 1 } else { 0 };
            let in_idx = (i + r).min(n - 1);
            sum -= src[out_idx];
            sum += src[in_idx];
            dst[i] = sum * inv_w;
        }
        return;
    }

    let mut sum = sanitize_finite(src[0]) * ((r + 1) as f64);
    for &val in &src[1..=r] {
        sum += sanitize_finite(val);
    }
    if sum.is_finite() {
        dst[0] = sum * inv_w;
    } else {
        dst[0] = box_blur_window_mean_scaled(src, n, 0, r, inv_w);
    }

    for i in 1..n {
        let out_idx = if i > r { i - r - 1 } else { 0 };
        let in_idx = (i + r).min(n - 1);
        sum -= sanitize_finite(src[out_idx]);
        sum += sanitize_finite(src[in_idx]);
        if sum.is_finite() {
            dst[i] = sum * inv_w;
        } else {
            dst[i] = box_blur_window_mean_scaled(src, n, i, r, inv_w);
        }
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
    if n == 0 {
        return;
    }
    if n <= 2 || !sigma_samples.is_finite() || sigma_samples < 0.5 {
        for (dst, &val) in out[..n].iter_mut().zip(&src[..n]) {
            *dst = sanitize_finite(val);
        }
        return;
    }
    let r_f = (((4.0 * sigma_samples * sigma_samples + 1.0).sqrt() - 1.0) * 0.5).round();
    let r = if r_f.is_finite() {
        (r_f.max(1.0) as usize).min(n - 1)
    } else {
        n - 1
    };

    if scratch_a.len() >= n && scratch_b.len() >= n {
        box_blur_pass(&src[..n], &mut scratch_a[..n], r);
        box_blur_pass(&scratch_a[..n], &mut scratch_b[..n], r);
        box_blur_pass(&scratch_b[..n], &mut out[..n], r);
    } else {
        let mut owned_a = if scratch_a.len() < n {
            Some(vec![0.0; n])
        } else {
            None
        };
        let mut owned_b = if scratch_b.len() < n {
            Some(vec![0.0; n])
        } else {
            None
        };
        let buf_a: &mut [f64] = match owned_a.as_mut() {
            Some(v) => v.as_mut_slice(),
            None => &mut scratch_a[..n],
        };
        let buf_b: &mut [f64] = match owned_b.as_mut() {
            Some(v) => v.as_mut_slice(),
            None => &mut scratch_b[..n],
        };
        box_blur_pass(&src[..n], buf_a, r);
        box_blur_pass(buf_a, buf_b, r);
        box_blur_pass(buf_b, &mut out[..n], r);
    }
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

#[inline]
fn same_nonzero_sign(a: f64, b: f64) -> bool {
    a != 0.0 && b != 0.0 && (a > 0.0) == (b > 0.0)
}

#[inline]
fn opposite_nonzero_sign(a: f64, b: f64) -> bool {
    a != 0.0 && b != 0.0 && (a > 0.0) != (b > 0.0)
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
    if n == 0 {
        return;
    }
    if m == 0 {
        out[..n].fill(0.0);
        return;
    }
    let y_first = sanitize_finite(ys[0]);
    if m == 1 {
        out[..n].fill(y_first);
        return;
    }
    let inv_sr = 1.0 / sr;
    if !sr.is_finite()
        || sr <= 0.0
        || !inv_sr.is_finite()
        || h.len() < m - 1
        || delta.len() < m - 1
        || d.len() < m
    {
        out[..n].fill(y_first);
        return;
    }

    for i in 0..(m - 1) {
        let t0 = sanitize_finite(ts[i]);
        let t1 = sanitize_finite(ts[i + 1]);
        let y0 = sanitize_finite(ys[i]);
        let y1 = sanitize_finite(ys[i + 1]);
        let raw_dt = t1 - t0;
        let dt = if raw_dt.is_finite() {
            raw_dt.max(1e-7)
        } else if t1 > t0 {
            f64::MAX
        } else {
            1e-7
        };
        h[i] = dt;

        let dy = y1 - y0;
        let d_val = if raw_dt.is_finite() && dy.is_finite() {
            dy / dt
        } else if t1 > t0 {
            let half_dt = (0.5 * t1 - 0.5 * t0).max(0.5e-7);
            (0.5 * y1 - 0.5 * y0) / half_dt
        } else {
            let half_dy = 0.5 * y1 - 0.5 * y0;
            (2.0 * half_dy) / 1e-7
        };
        delta[i] = if d_val.is_finite() { d_val } else { 0.0 };
    }

    if m == 2 {
        d[0] = delta[0];
        d[1] = delta[0];
    } else {
        for i in 1..(m - 1) {
            if !same_nonzero_sign(delta[i - 1], delta[i]) {
                d[i] = 0.0;
            } else {
                let (h_prev, h_curr) = if h[i - 1] > 1e150 || h[i] > 1e150 {
                    let scale = h[i - 1].max(h[i]);
                    (h[i - 1] / scale, h[i] / scale)
                } else {
                    (h[i - 1], h[i])
                };
                let w1 = 2.0 * h_curr + h_prev;
                let w2 = h_curr + 2.0 * h_prev;
                let denom = w1 / delta[i - 1] + w2 / delta[i];
                let cand = if denom.is_finite() && denom != 0.0 {
                    (w1 + w2) / denom
                } else {
                    let d_scale = delta[i - 1].abs().max(delta[i].abs());
                    if d_scale > 0.0 && d_scale.is_finite() {
                        let r0 = delta[i - 1] / d_scale;
                        let r1 = delta[i] / d_scale;
                        let denom_norm = w1 / r0 + w2 / r1;
                        if denom_norm.is_finite() && denom_norm != 0.0 {
                            d_scale * ((w1 + w2) / denom_norm)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                };
                d[i] = if cand.is_finite() { cand } else { 0.0 };
            }
        }

        let (h0, h1) = if h[0] > 1e150 || h[1] > 1e150 {
            let scale = h[0].max(h[1]);
            (h[0] / scale, h[1] / scale)
        } else {
            (h[0], h[1])
        };
        let mut d0 = ((2.0 * h0 + h1) * delta[0] - h0 * delta[1]) / (h0 + h1);
        if !d0.is_finite() || !same_nonzero_sign(d0, delta[0]) {
            d0 = 0.0;
        } else if opposite_nonzero_sign(delta[0], delta[1]) && d0.abs() > (3.0 * delta[0]).abs() {
            let cap = 3.0 * delta[0];
            d0 = if cap.is_finite() { cap } else { delta[0] };
        }
        d[0] = d0;

        let (hn1, hn2) = if h[m - 2] > 1e150 || h[m - 3] > 1e150 {
            let scale = h[m - 2].max(h[m - 3]);
            (h[m - 2] / scale, h[m - 3] / scale)
        } else {
            (h[m - 2], h[m - 3])
        };
        let mut dn = ((2.0 * hn1 + hn2) * delta[m - 2] - hn1 * delta[m - 3]) / (hn1 + hn2);
        if !dn.is_finite() || !same_nonzero_sign(dn, delta[m - 2]) {
            dn = 0.0;
        } else if opposite_nonzero_sign(delta[m - 2], delta[m - 3])
            && dn.abs() > (3.0 * delta[m - 2]).abs()
        {
            let cap = 3.0 * delta[m - 2];
            dn = if cap.is_finite() { cap } else { delta[m - 2] };
        }
        d[m - 1] = dn;
    }

    let mut seg = 0usize;
    let t_first = sanitize_finite(ts[0]);
    let t_last = sanitize_finite(ts[m - 1]);
    let y_last = sanitize_finite(ys[m - 1]);

    let fast_eval = ts[..m].iter().all(|&t| t.abs() < 1e150)
        && ys[..m].iter().all(|&y| y.abs() < 1e150)
        && ts[..m].windows(2).all(|w| w[1] >= w[0])
        && (0..(m - 1)).all(|i| (h[i] * d[i]).abs() < 1e150 && (h[i] * d[i + 1]).abs() < 1e150);

    if fast_eval {
        for (i, slot) in out[..n].iter_mut().enumerate() {
            let t = (i as f64) * inv_sr;
            if t <= t_first {
                *slot = y_first;
                continue;
            }
            if t >= t_last {
                *slot = y_last;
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
        return;
    }

    for (i, slot) in out[..n].iter_mut().enumerate() {
        let t = (i as f64) * inv_sr;
        if t <= t_first {
            *slot = y_first;
            continue;
        }
        if t >= t_last {
            *slot = y_last;
            continue;
        }
        while seg < m - 2 && t >= sanitize_finite(ts[seg + 1]) {
            seg += 1;
        }
        let t_curr = sanitize_finite(ts[seg]);
        let t_next = sanitize_finite(ts[seg + 1]);
        let y0 = sanitize_finite(ys[seg]);
        let y1 = sanitize_finite(ys[seg + 1]);
        let hi = h[seg];
        let raw_s = if (t_next - t_curr).is_finite() {
            (t - t_curr) / hi
        } else {
            let half_span = 0.5 * t_next - 0.5 * t_curr;
            if half_span.is_finite() && half_span > 0.0 {
                (0.5 * t - 0.5 * t_curr) / half_span
            } else {
                0.0
            }
        };
        let s = if raw_s.is_finite() {
            raw_s.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        let term1 = h10 * hi * d[seg];
        let term2 = h11 * hi * d[seg + 1];
        let val = h00 * y0
            + if term1.is_finite() { term1 } else { 0.0 }
            + h01 * y1
            + if term2.is_finite() { term2 } else { 0.0 };
        *slot = if val.is_finite() { val } else { y0 };
    }
}

pub fn pchip_eval(ts: &[f64], ys: &[f64], num_samples: usize, sr: f64) -> Vec<f64> {
    let m = ts.len().min(ys.len());
    let mut out = vec![0.0; num_samples];
    let mut h = vec![0.0; m.saturating_sub(1).max(1)];
    let mut delta = vec![0.0; m.saturating_sub(1).max(1)];
    let mut d = vec![0.0; m.max(1)];
    pchip_eval_into(
        ts,
        ys,
        num_samples,
        sr,
        &mut out,
        &mut h,
        &mut delta,
        &mut d,
    );
    out
}

pub fn build_landmark_mask(landmarks: &[f64], num_samples: usize, sr: f64, sigma: f64) -> Vec<f64> {
    let mut mask = vec![0.0; num_samples];
    if landmarks.is_empty()
        || num_samples == 0
        || !sr.is_finite()
        || sr <= 0.0
        || !sigma.is_finite()
        || sigma <= 0.0
    {
        return mask;
    }
    let inv_2sig2 = 0.5 / (sigma * sigma);
    let inv_sr = 1.0 / sr;
    if !inv_2sig2.is_finite() || !inv_sr.is_finite() {
        return mask;
    }
    let half_win_f = (sigma * 3.6 * sr).ceil();
    let max_idx = (num_samples - 1) as f64;

    for &t_lm in landmarks {
        if !t_lm.is_finite() {
            continue;
        }
        let center_f = (t_lm * sr).round();
        if !center_f.is_finite() {
            continue;
        }
        let start_f = center_f - half_win_f;
        let end_f = center_f + half_win_f;
        if end_f < 0.0 || start_f > max_idx {
            continue;
        }
        let i0 = start_f.clamp(0.0, max_idx) as usize;
        let i1 = end_f.clamp(0.0, max_idx) as usize;
        if i0 > i1 {
            continue;
        }
        for i in i0..=i1 {
            let dt = (i as f64) * inv_sr - t_lm;
            let exponent = -dt * dt * inv_2sig2;
            let g = if exponent.is_finite() {
                exponent.exp()
            } else {
                let x = dt / sigma;
                (-0.5 * x * x).exp()
            };
            if g.is_finite() && g > mask[i] {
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
    if num_samples == 0 {
        return out;
    }
    let mut owned_raw = if raw_work.len() < num_samples {
        Some(vec![0.0; num_samples])
    } else {
        None
    };
    let raw_slice: &mut [f64] = match owned_raw.as_mut() {
        Some(v) => v.as_mut_slice(),
        None => &mut raw_work[..num_samples],
    };
    pchip_eval_into(ts, ys, num_samples, sr, raw_slice, h_buf, delta_buf, d_buf);
    match mode {
        TrajectoryMode::Fast => {
            smooth_3_pass_into(raw_slice, 0.0018 * sr, scratch_a, scratch_b, &mut out);
            out
        }
        TrajectoryMode::Pitch => {
            smooth_3_pass_into(raw_slice, 0.0215 * sr, scratch_a, scratch_b, &mut out);
            out
        }
        TrajectoryMode::Formant => {
            smooth_3_pass_into(raw_slice, 0.0094 * sr, scratch_a, scratch_b, &mut out);
            if !fast_landmarks {
                return out;
            }
            let Some(lm) = lm_mask else {
                return out;
            };
            let mut owned_fast = if fast_work.len() < num_samples {
                Some(vec![0.0; num_samples])
            } else {
                None
            };
            let fast_slice: &mut [f64] = match owned_fast.as_mut() {
                Some(v) => v.as_mut_slice(),
                None => &mut fast_work[..num_samples],
            };
            smooth_3_pass_into(raw_slice, 0.0048 * sr, scratch_a, scratch_b, fast_slice);
            let blend_len = num_samples.min(lm.len());
            for i in 0..blend_len {
                let w = 0.54 * sanitize_finite(lm[i]);
                out[i] = out[i] * (1.0 - w) + fast_slice[i] * w;
            }
            out
        }
        TrajectoryMode::Source => {
            smooth_3_pass_into(raw_slice, 0.0108 * sr, scratch_a, scratch_b, &mut out);
            if !fast_landmarks {
                return out;
            }
            let Some(lm) = lm_mask else {
                return out;
            };
            let mut owned_fast = if fast_work.len() < num_samples {
                Some(vec![0.0; num_samples])
            } else {
                None
            };
            let fast_slice: &mut [f64] = match owned_fast.as_mut() {
                Some(v) => v.as_mut_slice(),
                None => &mut fast_work[..num_samples],
            };
            smooth_3_pass_into(raw_slice, 0.002 * sr, scratch_a, scratch_b, fast_slice);
            let blend_len = num_samples.min(lm.len());
            for i in 0..blend_len {
                let w = sanitize_finite(lm[i]);
                out[i] = out[i] * (1.0 - w) + fast_slice[i] * w;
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
