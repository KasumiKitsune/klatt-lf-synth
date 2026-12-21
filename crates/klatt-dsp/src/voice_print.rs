//! Route 2 Realtime Inverse-Filtering Acoustic VoicePrint Extractor,
//! 6 Frozen `STUDIO_VOICE_PRINTS`, & Sample-Rate-Adaptive 64-Tap Minimum-Phase Cavity FIR.

use std::cell::RefCell;
use std::sync::OnceLock;

use klatt_types::{
    resolve_voice_profile, ExtractVoicePrintOptions, PhoneticsVoice, VoiceGender, VoicePrint,
    VoicePrintSetting, VoiceSliceInput,
};
use serde::{Deserialize, Serialize};

use crate::resonators::{clamp, TWO_PI};
use crate::studio_voiceprints_data::RAW_STUDIO_VOICE_PRINTS;

pub const VOICE_PRINT_BASE_SR: u32 = 24000;
pub const VOICE_PRINT_RESIDUAL_LEN: usize = 256;
pub const VOICE_PRINT_FIR_TAPS: usize = 64;
pub const VOICE_PRINT_GCI_PHASE: f64 = 0.6;

const FFT_N: usize = 1024;
const FFT_HALF: usize = 512;
const H_MIN: usize = 3;
const H_MAX: usize = 28;
const H_COUNT: usize = H_MAX - H_MIN + 1;
const MAX_SCAN_FRAMES: usize = 56;
const MAX_TOP_CANDS: usize = 24;
const MAX_MODAL_FRAMES: usize = 14;

struct VoicePrintTables {
    bit_rev_1024: [u16; FFT_N],
    twiddle_cos: [f64; FFT_HALF],
    twiddle_sin: [f64; FFT_HALF],
    harm_cos: Vec<f64>,
    harm_sin: Vec<f64>,
}

static VP_TABLES: OnceLock<VoicePrintTables> = OnceLock::new();

fn get_vp_tables() -> &'static VoicePrintTables {
    VP_TABLES.get_or_init(|| {
        let mut bit_rev_1024 = [0u16; FFT_N];
        let mut j = 0usize;
        for slot in bit_rev_1024.iter_mut().skip(1) {
            let mut bit = FFT_N >> 1;
            while (j & bit) != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            *slot = j as u16;
        }

        let mut twiddle_cos = [0.0; FFT_HALF];
        let mut twiddle_sin = [0.0; FFT_HALF];
        for k in 0..FFT_HALF {
            let ang = (-TWO_PI * (k as f64)) / (FFT_N as f64);
            twiddle_cos[k] = ang.cos();
            twiddle_sin[k] = ang.sin();
        }

        let mut harm_cos = vec![0.0; H_COUNT * VOICE_PRINT_RESIDUAL_LEN];
        let mut harm_sin = vec![0.0; H_COUNT * VOICE_PRINT_RESIDUAL_LEN];
        for h in H_MIN..=H_MAX {
            let row = (h - H_MIN) * VOICE_PRINT_RESIDUAL_LEN;
            for k in 0..VOICE_PRINT_RESIDUAL_LEN {
                let ang = (TWO_PI * ((h * k) as f64)) / (VOICE_PRINT_RESIDUAL_LEN as f64);
                harm_cos[row + k] = ang.cos();
                harm_sin[row + k] = ang.sin();
            }
        }

        VoicePrintTables {
            bit_rev_1024,
            twiddle_cos,
            twiddle_sin,
            harm_cos,
            harm_sin,
        }
    })
}

struct VoicePrintWork {
    fft_re: [f64; FFT_N],
    fft_im: [f64; FFT_N],
    psd: [f64; FFT_HALF + 1],
    log_mag: [f64; FFT_HALF + 1],
    lpc_r: [f64; 36],
    lpc_a: [f64; 36],
    lpc_prev: [f64; 36],
    acc_cycle: [f64; VOICE_PRINT_RESIDUAL_LEN],
    tmp_cycle: [f64; VOICE_PRINT_RESIDUAL_LEN],
    res64: [f64; VOICE_PRINT_RESIDUAL_LEN],
    charm: [f64; H_COUNT],
    sharm: [f64; H_COUNT],
    cand_starts: [usize; MAX_SCAN_FRAMES],
    cand_rms: [f64; MAX_SCAN_FRAMES],
    cand_zcr: [f64; MAX_SCAN_FRAMES],
    top_starts: [usize; MAX_TOP_CANDS],
    top_rms: [f64; MAX_TOP_CANDS],
    vf_starts: [usize; MAX_TOP_CANDS],
    vf_f0: [f64; MAX_TOP_CANDS],
    vf_t0: [f64; MAX_TOP_CANDS],
    vf_score: [f64; MAX_TOP_CANDS],
    sort_buf: [f64; MAX_TOP_CANDS],
    modal_starts: [usize; MAX_MODAL_FRAMES],
    modal_t0: [f64; MAX_MODAL_FRAMES],
    frame_pcm: [f64; 2048],
    dec_buf: [f64; 1024],
    rlocal: [f64; 32],
    hann_lpc: [f64; 2048],
    hann_fft: [f64; FFT_N],
    pre_win: [f64; 2048],
    ug_deriv: [f64; 2048],
}

impl VoicePrintWork {
    fn new_boxed() -> Box<Self> {
        Box::new(Self {
            fft_re: [0.0; FFT_N],
            fft_im: [0.0; FFT_N],
            psd: [0.0; FFT_HALF + 1],
            log_mag: [0.0; FFT_HALF + 1],
            lpc_r: [0.0; 36],
            lpc_a: [0.0; 36],
            lpc_prev: [0.0; 36],
            acc_cycle: [0.0; VOICE_PRINT_RESIDUAL_LEN],
            tmp_cycle: [0.0; VOICE_PRINT_RESIDUAL_LEN],
            res64: [0.0; VOICE_PRINT_RESIDUAL_LEN],
            charm: [0.0; H_COUNT],
            sharm: [0.0; H_COUNT],
            cand_starts: [0; MAX_SCAN_FRAMES],
            cand_rms: [0.0; MAX_SCAN_FRAMES],
            cand_zcr: [0.0; MAX_SCAN_FRAMES],
            top_starts: [0; MAX_TOP_CANDS],
            top_rms: [0.0; MAX_TOP_CANDS],
            vf_starts: [0; MAX_TOP_CANDS],
            vf_f0: [0.0; MAX_TOP_CANDS],
            vf_t0: [0.0; MAX_TOP_CANDS],
            vf_score: [0.0; MAX_TOP_CANDS],
            sort_buf: [0.0; MAX_TOP_CANDS],
            modal_starts: [0; MAX_MODAL_FRAMES],
            modal_t0: [0.0; MAX_MODAL_FRAMES],
            frame_pcm: [0.0; 2048],
            dec_buf: [0.0; 1024],
            rlocal: [0.0; 32],
            hann_lpc: [0.0; 2048],
            hann_fft: [0.0; FFT_N],
            pre_win: [0.0; 2048],
            ug_deriv: [0.0; 2048],
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct SliceCacheKey {
    pcm_len: usize,
    hash_lo: u64,
    hash_hi: u64,
    sr: u32,
    target_sr: u32,
    id: String,
    f0_min_bits: u64,
    f0_max_bits: u64,
    res_mix_bits: u64,
    cav_mix_bits: u64,
    flut_bits: u64,
    air_bits: u64,
}

#[derive(Clone, PartialEq, Eq)]
struct AdaptedFirKey {
    fir_bits: Vec<u32>,
    src_sr: u32,
    dst_sr: u32,
}

thread_local! {
    static VP_WORK: RefCell<Box<VoicePrintWork>> = RefCell::new(VoicePrintWork::new_boxed());
    static SLICE_CACHE: RefCell<Vec<(SliceCacheKey, VoicePrint)>> = const { RefCell::new(Vec::new()) };
    static ADAPTED_FIR_CACHE: RefCell<Vec<(AdaptedFirKey, Vec<f32>)>> = const { RefCell::new(Vec::new()) };
}

fn hash_pcm_128(pcm: &[f32]) -> (u64, u64) {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325 ^ (pcm.len() as u64);
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15 ^ ((pcm.len() as u64).rotate_left(17));
    let mut chunks = pcm.chunks_exact(4);
    for c in &mut chunks {
        let w0 = (c[0].to_bits() as u64) | ((c[1].to_bits() as u64) << 32);
        let w1 = (c[2].to_bits() as u64) | ((c[3].to_bits() as u64) << 32);
        h1 = (h1 ^ w0).wrapping_mul(0x1000_0000_01b3);
        h2 = (h2 ^ w1).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    for &rem in chunks.remainder() {
        h1 = (h1 ^ (rem.to_bits() as u64)).wrapping_mul(0x1000_0000_01b3);
        h2 = h2.rotate_left(13) ^ (rem.to_bits() as u64);
    }
    (h1, h2)
}

fn fft1024_in_place(
    re: &mut [f64; FFT_N],
    im: &mut [f64; FFT_N],
    inverse: bool,
    tables: &VoicePrintTables,
) {
    for i in 0..FFT_N {
        let j = tables.bit_rev_1024[i] as usize;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let sign = if inverse { -1.0 } else { 1.0 };
    let mut len = 2usize;
    while len <= FFT_N {
        let half = len >> 1;
        let step = FFT_N / len;
        let mut i = 0usize;
        while i < FFT_N {
            for j in 0..half {
                let tw_idx = j * step;
                let w_r = tables.twiddle_cos[tw_idx];
                let w_i = sign * tables.twiddle_sin[tw_idx];
                let idx0 = i + j;
                let idx1 = idx0 + half;
                let u_r = re[idx0];
                let u_i = im[idx0];
                let x_r = re[idx1];
                let x_i = im[idx1];
                let v_r = x_r * w_r - x_i * w_i;
                let v_i = x_r * w_i + x_i * w_r;
                re[idx0] = u_r + v_r;
                im[idx0] = u_i + v_i;
                re[idx1] = u_r - v_r;
                im[idx1] = u_i - v_i;
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv_n = 1.0 / (FFT_N as f64);
        for i in 0..FFT_N {
            re[i] *= inv_n;
            im[i] *= inv_n;
        }
    }
}

fn solve_levinson_durbin(
    r: &[f64; 36],
    order: usize,
    a_out: &mut [f64; 36],
    lpc_prev: &mut [f64; 36],
) -> f64 {
    a_out[..=order].fill(0.0);
    a_out[0] = 1.0;
    if !(r[0] > 1e-12) {
        return 0.0;
    }
    let mut err = r[0];
    for m in 1..=order {
        let mut sum = r[m];
        for k in 1..m {
            sum += a_out[k] * r[m - k];
        }
        let rc = clamp(-sum / err.max(1e-15), -0.992, 0.992);
        lpc_prev[1..m].copy_from_slice(&a_out[1..m]);
        a_out[m] = rc;
        for k in 1..m {
            a_out[k] = lpc_prev[k] + rc * lpc_prev[m - k];
        }
        err *= 1.0 - rc * rc;
        if err <= 1e-14 {
            break;
        }
    }
    err
}

#[inline]
fn copy_frame_window(pcm: &[f32], start_with_hist: usize, total_len: usize, dst: &mut [f64]) {
    for i in 0..total_len {
        dst[i] = pcm[start_with_hist + i] as f64;
    }
}

fn select_voiced_candidate_frames(
    w: &mut VoicePrintWork,
    pcm: &[f32],
    n: usize,
    frame_len: usize,
    lpc_order: usize,
) -> usize {
    w.top_starts.fill(0);
    w.top_rms.fill(0.0);

    let avail_span = n.saturating_sub(frame_len + lpc_order).max(1);
    let denom_hop = (frame_len >> 1).max(32);
    let scan_count = ((avail_span / denom_hop) + 1).clamp(1, MAX_SCAN_FRAMES);
    let mut max_rms = 0.0;
    let step_mean = (frame_len >> 2).max(1) as f64;
    let half_samples = (frame_len >> 1).max(1) as f64;

    for c in 0..scan_count {
        let st = lpc_order
            + if scan_count > 1 {
                (c * (avail_span - 1)) / (scan_count - 1)
            } else {
                0
            };
        w.cand_starts[c] = st;
        let mut sum = 0.0;
        let mut i = 0;
        while i < frame_len {
            sum += pcm[st + i] as f64;
            i += 4;
        }
        let mean = sum / step_mean;
        let mut sq = 0.0;
        let mut zc = 0usize;
        let mut prev = (pcm[st] as f64) - mean;
        let mut k = 0;
        while k < frame_len {
            let v = (pcm[st + k] as f64) - mean;
            sq += v * v;
            if (v >= 0.0 && prev < 0.0) || (v < 0.0 && prev >= 0.0) {
                zc += 1;
            }
            prev = v;
            k += 2;
        }
        let r = (sq / half_samples).sqrt();
        w.cand_rms[c] = r;
        w.cand_zcr[c] = (zc as f64) / half_samples;
        if r > max_rms {
            max_rms = r;
        }
    }

    let mut top_count = 0usize;
    let rms_thr = max_rms * 0.14;
    for pass in 0..2 {
        top_count = 0;
        w.top_starts.fill(0);
        w.top_rms.fill(0.0);
        for c in 0..scan_count {
            let r = w.cand_rms[c];
            let ok = if pass == 0 {
                r >= rms_thr && w.cand_zcr[c] <= 0.32
            } else {
                r > 1e-6
            };
            if !ok {
                continue;
            }
            let mut pos = top_count;
            if top_count < MAX_TOP_CANDS {
                top_count += 1;
            } else if r <= w.top_rms[MAX_TOP_CANDS - 1] {
                continue;
            } else {
                pos = MAX_TOP_CANDS - 1;
            }
            while pos > 0 && r > w.top_rms[pos - 1] {
                w.top_rms[pos] = w.top_rms[pos - 1];
                w.top_starts[pos] = w.top_starts[pos - 1];
                pos -= 1;
            }
            w.top_rms[pos] = r;
            w.top_starts[pos] = w.cand_starts[c];
        }
        if top_count >= 4 {
            break;
        }
    }
    top_count
}

fn estimate_single_frame_f0(
    w: &mut VoicePrintWork,
    frame_len: usize,
    sr: u32,
    lag_min: usize,
    lag_max: usize,
) -> f64 {
    let dec_factor: usize = if sr >= 20000 { 4 } else { 2 };
    let lag_min_d = (lag_min / dec_factor).max(2);
    let lag_max_d = lag_max.div_ceil(dec_factor).max(lag_min_d + 1);
    let dec_len = frame_len / dec_factor;

    let mut m_sum = 0.0;
    if dec_factor == 4 {
        for i in 0..dec_len {
            let base = i << 2;
            let v = 0.25
                * (w.frame_pcm[base]
                    + w.frame_pcm[base + 1]
                    + w.frame_pcm[base + 2]
                    + w.frame_pcm[base + 3]);
            w.dec_buf[i] = v;
            m_sum += v;
        }
    } else {
        for i in 0..dec_len {
            let base = i << 1;
            let v = 0.5 * (w.frame_pcm[base] + w.frame_pcm[base + 1]);
            w.dec_buf[i] = v;
            m_sum += v;
        }
    }
    let mean = m_sum / (dec_len.max(1) as f64);
    for v in &mut w.dec_buf[..dec_len] {
        *v -= mean;
    }

    if dec_len <= lag_max_d + 12 {
        return -1.0;
    }
    let w_d = dec_len - lag_max_d - 1;
    let mut e0_d = 0.0;
    for i in 0..w_d {
        e0_d += w.dec_buf[i] * w.dec_buf[i];
    }
    if e0_d < 1e-12 {
        return -1.0;
    }

    let mut best_lag_d = lag_min_d;
    let mut best_score_d = -1.0;
    let mut run_e_d = 0.0;
    for i in 0..w_d {
        let v = w.dec_buf[i + lag_min_d];
        run_e_d += v * v;
    }
    let span_d = (lag_max_d - lag_min_d).max(1) as f64;
    for tau_d in lag_min_d..=lag_max_d {
        if tau_d > lag_min_d {
            let drop = w.dec_buf[tau_d - 1];
            let add = w.dec_buf[tau_d - 1 + w_d];
            run_e_d += add * add - drop * drop;
        }
        if run_e_d <= 1e-14 {
            continue;
        }
        let mut dot = 0.0;
        for i in 0..w_d {
            dot += w.dec_buf[i] * w.dec_buf[i + tau_d];
        }
        let r = dot / (e0_d * run_e_d).sqrt();
        let score = r * (1.0 - 0.045 * (((tau_d - lag_min_d) as f64) / span_d));
        if score > best_score_d {
            best_score_d = score;
            best_lag_d = tau_d;
        }
    }

    if frame_len <= lag_max + 33 {
        return -1.0;
    }
    let w_full = 224usize.min(frame_len - lag_max - 2);
    if w_full < 32 {
        return -1.0;
    }
    let mut e0 = 0.0;
    for i in 0..w_full {
        let v = w.frame_pcm[i] - mean;
        e0 += v * v;
    }
    if e0 < 1e-12 {
        return -1.0;
    }

    let t_lo = lag_min.max((best_lag_d * dec_factor).saturating_sub(dec_factor));
    let t_hi = lag_max.min(best_lag_d * dec_factor + dec_factor);
    if t_hi < t_lo {
        return -1.0;
    }
    let r_len = t_hi - t_lo + 1;
    let mut best_k = 0usize;
    let mut best_r = -1.0;
    for tau in t_lo..=t_hi {
        let mut dot = 0.0;
        let mut et = 0.0;
        for i in 0..w_full {
            let x0 = w.frame_pcm[i] - mean;
            let xt = w.frame_pcm[i + tau] - mean;
            dot += x0 * xt;
            et += xt * xt;
        }
        let r = if et > 1e-14 {
            dot / (e0 * et).sqrt()
        } else {
            0.0
        };
        let k = tau - t_lo;
        w.rlocal[k] = r;
        if r > best_r {
            best_r = r;
            best_k = k;
        }
    }
    if best_r < 0.5 {
        return -1.0;
    }

    let mut tau_sub = (t_lo + best_k) as f64;
    if best_k > 0 && best_k + 1 < r_len {
        let y0 = w.rlocal[best_k - 1];
        let y1 = w.rlocal[best_k];
        let y2 = w.rlocal[best_k + 1];
        let denom = 2.0 * (2.0 * y1 - y2 - y0);
        if denom.abs() > 1e-12 {
            tau_sub += clamp((y2 - y0) / denom, -0.5, 0.5);
        }
    }
    w.rlocal[31] = best_r;
    tau_sub
}

fn insertion_sort_f64(arr: &mut [f64], len: usize) {
    for i in 1..len {
        let v = arr[i];
        let mut j = i;
        while j > 0 && arr[j - 1] > v {
            arr[j] = arr[j - 1];
            j -= 1;
        }
        arr[j] = v;
    }
}

fn inverse_filter_frame_cycles(
    w: &mut VoicePrintWork,
    lpc_order: usize,
    frame_len: usize,
    lpc_win_len: usize,
    t0: f64,
) -> usize {
    for i in 0..lpc_win_len {
        let idx = lpc_order + i;
        w.pre_win[i] = (w.frame_pcm[idx] - 0.58 * w.frame_pcm[idx - 1]) * w.hann_lpc[i];
    }
    for k in 0..=lpc_order {
        let mut s = 0.0;
        let lim = lpc_win_len - k;
        for i in 0..lim {
            s += w.pre_win[i] * w.pre_win[i + k];
        }
        w.lpc_r[k] = s;
    }
    w.lpc_r[0] *= 1.0002;
    solve_levinson_durbin(&w.lpc_r, lpc_order, &mut w.lpc_a, &mut w.lpc_prev);

    for i in 0..frame_len {
        let base = lpc_order + i;
        let mut acc = w.frame_pcm[base];
        for k in 1..=lpc_order {
            acc += w.lpc_a[k] * w.frame_pcm[base - k];
        }
        w.ug_deriv[i] = acc;
    }

    let margin_lo = (0.64 * t0).ceil() as usize + 2;
    let tail_need = (0.44 * t0).ceil() as usize + 2;
    if frame_len <= tail_need + margin_lo + 4 {
        return 0;
    }
    let margin_hi = frame_len - tail_need;

    let mut min_val = 0.0;
    let mut min_idx: Option<usize> = None;
    let mut max_val = 0.0;
    let mut max_idx: Option<usize> = None;
    let search_end = margin_hi.min(margin_lo + ((1.25 * t0).ceil() as usize));
    for i in margin_lo..search_end {
        let v = w.ug_deriv[i];
        if v < min_val {
            min_val = v;
            min_idx = Some(i);
        }
        if v > max_val {
            max_val = v;
            max_idx = Some(i);
        }
    }
    let (pol, mut gci_idx) = match (min_idx, max_idx) {
        (_, Some(mx)) if max_val > 1.25 * min_val.abs() => (-1.0, mx),
        (Some(mn), _) => (1.0, mn),
        _ => return 0,
    };
    if gci_idx < margin_lo {
        return 0;
    }

    let mut added = 0usize;
    while gci_idx < margin_hi {
        let mut gci_sub = gci_idx as f64;
        if gci_idx > 1 && gci_idx + 2 < frame_len {
            let y0 = pol * w.ug_deriv[gci_idx - 1];
            let y1 = pol * w.ug_deriv[gci_idx];
            let y2 = pol * w.ug_deriv[gci_idx + 1];
            let denom = 2.0 * (2.0 * y1 - y2 - y0);
            if denom.abs() > 1e-12 {
                gci_sub += clamp((y2 - y0) / denom, -0.5, 0.5);
            }
        }
        let start_sample = gci_sub - VOICE_PRINT_GCI_PHASE * t0;
        if start_sample >= 1.0 && start_sample + t0 < (frame_len as f64) - 2.0 {
            let mut cyc_sq = 0.0;
            let step_t0 = t0 / (VOICE_PRINT_RESIDUAL_LEN as f64);
            for k in 0..VOICE_PRINT_RESIDUAL_LEN {
                let pos = start_sample + (k as f64) * step_t0;
                let idx0 = pos as usize;
                let frac = pos - (idx0 as f64);
                let v = pol * (w.ug_deriv[idx0] + frac * (w.ug_deriv[idx0 + 1] - w.ug_deriv[idx0]));
                w.tmp_cycle[k] = v;
                cyc_sq += v * v;
            }
            let cyc_rms = (cyc_sq / (VOICE_PRINT_RESIDUAL_LEN as f64)).sqrt();
            if cyc_rms > 1e-7 {
                let inv_rms = 1.0 / cyc_rms;
                for k in 0..VOICE_PRINT_RESIDUAL_LEN {
                    w.acc_cycle[k] += w.tmp_cycle[k] * inv_rms;
                }
                added += 1;
            }
        }

        let next_lo = ((gci_idx as f64) + 0.82 * t0).round() as usize;
        let next_hi = margin_hi.min(((gci_idx as f64) + 1.18 * t0).round() as usize);
        if next_lo >= margin_hi || next_lo > next_hi {
            break;
        }
        let mut best_next: Option<usize> = None;
        let mut best_next_v = 0.0;
        for j in next_lo..=next_hi {
            let v = pol * w.ug_deriv[j];
            if v < best_next_v {
                best_next_v = v;
                best_next = Some(j);
            }
        }
        match best_next {
            Some(bn) => gci_idx = bn,
            None => break,
        }
    }
    added
}

fn eval_harmonic_sum_into_res64(w: &mut VoicePrintWork, tables: &VoicePrintTables) {
    w.res64.fill(0.0);
    for hi in 0..H_COUNT {
        let c = w.charm[hi];
        let s = w.sharm[hi];
        let row = hi * VOICE_PRINT_RESIDUAL_LEN;
        for k in 0..VOICE_PRINT_RESIDUAL_LEN {
            w.res64[k] += c * tables.harm_cos[row + k] + s * tables.harm_sin[row + k];
        }
    }
}

fn synthesize_harmonic_residual256(
    w: &mut VoicePrintWork,
    cycle_count: usize,
    tables: &VoicePrintTables,
) -> Vec<f32> {
    let mut harm_energy = 0.0;
    w.charm.fill(0.0);
    w.sharm.fill(0.0);
    if cycle_count > 0 {
        let scale = 2.0 / ((VOICE_PRINT_RESIDUAL_LEN * cycle_count) as f64);
        for h in H_MIN..=H_MAX {
            let hi = h - H_MIN;
            let row = hi * VOICE_PRINT_RESIDUAL_LEN;
            let mut c = 0.0;
            let mut s = 0.0;
            for k in 0..VOICE_PRINT_RESIDUAL_LEN {
                let v = w.acc_cycle[k];
                c += v * tables.harm_cos[row + k];
                s += v * tables.harm_sin[row + k];
            }
            let lo_ramp = match h {
                3 => 0.18,
                4 => 0.48,
                5 => 0.8,
                _ => 1.0,
            };
            let taper = lo_ramp
                * if h <= 18 {
                    1.0
                } else {
                    0.5 * (1.0 + ((std::f64::consts::PI * ((h - 18) as f64)) / 11.0).cos())
                };
            c *= scale * taper;
            s *= scale * taper;
            w.charm[hi] = c;
            w.sharm[hi] = s;
            harm_energy += c * c + s * s;
        }
    }
    if harm_energy < 1e-12 {
        for h in H_MIN..=18 {
            let hi = h - H_MIN;
            let lo_ramp = match h {
                3 => 0.18,
                4 => 0.48,
                5 => 0.8,
                _ => 1.0,
            };
            let amp = -lo_ramp
                * (h as f64).powf(-1.35)
                * if h <= 12 {
                    1.0
                } else {
                    0.5 * (1.0 + ((std::f64::consts::PI * ((h - 12) as f64)) / 7.0).cos())
                };
            let ang = TWO_PI * (h as f64) * VOICE_PRINT_GCI_PHASE;
            w.charm[hi] = amp * ang.cos();
            w.sharm[hi] = amp * ang.sin();
        }
    }

    for _ in 0..2 {
        eval_harmonic_sum_into_res64(w, tables);
        let mut min_v = f64::INFINITY;
        let mut min_k = 0usize;
        for k in 0..VOICE_PRINT_RESIDUAL_LEN {
            if w.res64[k] < min_v {
                min_v = w.res64[k];
                min_k = k;
            }
        }
        let km1 = (min_k + VOICE_PRINT_RESIDUAL_LEN - 1) & 255;
        let kp1 = (min_k + 1) & 255;
        let denom = 2.0 * (2.0 * w.res64[min_k] - w.res64[kp1] - w.res64[km1]);
        let sub_k = (min_k as f64)
            + if denom.abs() > 1e-12 {
                clamp((w.res64[kp1] - w.res64[km1]) / denom, -0.5, 0.5)
            } else {
                0.0
            };
        let delta_u = sub_k / (VOICE_PRINT_RESIDUAL_LEN as f64) - VOICE_PRINT_GCI_PHASE;
        if delta_u.abs() < 1e-5 {
            break;
        }
        for h in H_MIN..=H_MAX {
            let hi = h - H_MIN;
            let theta = TWO_PI * (h as f64) * delta_u;
            let cs = theta.cos();
            let sn = theta.sin();
            let c0 = w.charm[hi];
            let s0 = w.sharm[hi];
            w.charm[hi] = c0 * cs + s0 * sn;
            w.sharm[hi] = s0 * cs - c0 * sn;
        }
    }
    eval_harmonic_sum_into_res64(w, tables);

    let mut r_mean = 0.0;
    for k in 0..VOICE_PRINT_RESIDUAL_LEN {
        r_mean += w.res64[k];
    }
    r_mean /= VOICE_PRINT_RESIDUAL_LEN as f64;
    let mut r_sq = 0.0;
    for k in 0..VOICE_PRINT_RESIDUAL_LEN {
        let v = w.res64[k] - r_mean;
        w.res64[k] = v;
        r_sq += v * v;
    }
    let r_norm = if r_sq > 1e-18 {
        1.0 / (r_sq / (VOICE_PRINT_RESIDUAL_LEN as f64)).sqrt()
    } else {
        1.0
    };
    let mut out = vec![0.0_f32; VOICE_PRINT_RESIDUAL_LEN];
    for k in 0..VOICE_PRINT_RESIDUAL_LEN {
        out[k] = (w.res64[k] * r_norm) as f32;
    }
    out
}

fn build_minimum_phase_causal_fir64(
    w: &mut VoicePrintWork,
    target_sr: u32,
    tables: &VoicePrintTables,
) -> Vec<f32> {
    let target_sr_f = target_sr as f64;
    for k in 0..=FFT_HALF {
        let v = if w.log_mag[k].is_finite() {
            w.log_mag[k]
        } else {
            0.0
        };
        w.fft_re[k] = v;
        w.fft_im[k] = 0.0;
        if k > 0 && k < FFT_HALF {
            w.fft_re[FFT_N - k] = v;
            w.fft_im[FFT_N - k] = 0.0;
        }
    }

    fft1024_in_place(&mut w.fft_re, &mut w.fft_im, true, tables);
    w.fft_im.fill(0.0);
    for i in 1..FFT_HALF {
        w.fft_re[i] *= 2.0;
    }
    for i in (FFT_HALF + 1)..FFT_N {
        w.fft_re[i] = 0.0;
    }

    fft1024_in_place(&mut w.fft_re, &mut w.fft_im, false, tables);
    for i in 0..FFT_N {
        let re = if w.fft_re[i].is_finite() {
            w.fft_re[i]
        } else {
            0.0
        };
        let ph = if w.fft_im[i].is_finite() {
            w.fft_im[i]
        } else {
            0.0
        };
        let mag = clamp(re, -12.0, 12.0).exp();
        w.fft_re[i] = mag * ph.cos();
        w.fft_im[i] = mag * ph.sin();
    }
    fft1024_in_place(&mut w.fft_re, &mut w.fft_im, true, tables);

    let mut fir64 = [0.0_f64; VOICE_PRINT_FIR_TAPS];
    for i in 0..VOICE_PRINT_FIR_TAPS {
        let win = if i >= 44 {
            0.5 * (1.0 + ((std::f64::consts::PI * ((i - 44) as f64)) / 19.0).cos())
        } else {
            1.0
        };
        fir64[i] = w.fft_re[i] * win;
    }

    let f_hi = 1200.0_f64.min(0.42 * target_sr_f);
    let mut lo_mag_sum = 0.0;
    let mut lo_cnt = 0usize;
    let mut f = 150.0;
    while f <= f_hi {
        let w_ang = (TWO_PI * f) / target_sr_f;
        let mut acc_re = 0.0;
        let mut acc_im = 0.0;
        for (k, &tap) in fir64.iter().enumerate() {
            let kf = k as f64;
            acc_re += tap * (w_ang * kf).cos();
            acc_im -= tap * (w_ang * kf).sin();
        }
        lo_mag_sum += acc_re.hypot(acc_im);
        lo_cnt += 1;
        f += 35.0;
    }
    let lo_mean = if lo_cnt > 0 && lo_mag_sum.is_finite() && lo_mag_sum > 1e-12 {
        lo_mag_sum / (lo_cnt as f64)
    } else {
        1.0
    };
    let inv_lo = 1.0 / lo_mean;
    let mut out = vec![0.0_f32; VOICE_PRINT_FIR_TAPS];
    for k in 0..VOICE_PRINT_FIR_TAPS {
        let tap = (fir64[k] * inv_lo) as f32;
        if !tap.is_finite() {
            return neutral_cavity_fir64();
        }
        out[k] = tap;
    }
    out
}

fn neutral_cavity_fir64() -> Vec<f32> {
    let mut fir = vec![0.0_f32; VOICE_PRINT_FIR_TAPS];
    fir[0] = 1.0;
    fir
}

#[allow(clippy::too_many_arguments)]
fn compute_cepstral_cavity_fir64(
    w: &mut VoicePrintWork,
    pcm: &[f32],
    use_modal_starts: bool,
    frame_count: usize,
    fft_win_len: usize,
    sr: u32,
    target_sr: u32,
    f0_median_hz: f64,
    air_shelf_db: f64,
    tables: &VoicePrintTables,
) -> Vec<f32> {
    if frame_count == 0 || fft_win_len == 0 || fft_win_len > FFT_N {
        return neutral_cavity_fir64();
    }

    let max_frames = frame_count.min(if use_modal_starts {
        w.modal_starts.len()
    } else {
        w.top_starts.len()
    });

    w.psd.fill(0.0);
    let win_denom = (fft_win_len.saturating_sub(1).max(1)) as f64;
    for i in 0..fft_win_len {
        w.hann_fft[i] = 0.5 - 0.5 * ((TWO_PI * (i as f64)) / win_denom).cos();
    }

    let mut spec_accum_frames = 0usize;
    let mut fi = 0usize;
    while fi < max_frames {
        w.fft_re.fill(0.0);
        w.fft_im.fill(0.0);
        let mut pair_frames = 0usize;
        let st_a = if use_modal_starts {
            w.modal_starts[fi]
        } else {
            w.top_starts[fi]
        };
        if st_a.saturating_add(fft_win_len) <= pcm.len() {
            for i in 0..fft_win_len {
                let s = pcm[st_a + i] as f64;
                w.fft_re[i] = if s.is_finite() {
                    s * w.hann_fft[i]
                } else {
                    0.0
                };
            }
            pair_frames += 1;
        }
        if fi + 1 < max_frames {
            let st_b = if use_modal_starts {
                w.modal_starts[fi + 1]
            } else {
                w.top_starts[fi + 1]
            };
            if st_b.saturating_add(fft_win_len) <= pcm.len() {
                for i in 0..fft_win_len {
                    let s = pcm[st_b + i] as f64;
                    w.fft_im[i] = if s.is_finite() {
                        s * w.hann_fft[i]
                    } else {
                        0.0
                    };
                }
                pair_frames += 1;
            }
        }
        if pair_frames == 0 {
            fi += 2;
            continue;
        }
        spec_accum_frames += pair_frames;
        fft1024_in_place(&mut w.fft_re, &mut w.fft_im, false, tables);
        w.psd[0] += w.fft_re[0] * w.fft_re[0] + w.fft_im[0] * w.fft_im[0];
        w.psd[FFT_HALF] +=
            w.fft_re[FFT_HALF] * w.fft_re[FFT_HALF] + w.fft_im[FFT_HALF] * w.fft_im[FFT_HALF];
        for k in 1..FFT_HALF {
            let nk = FFT_N - k;
            let m1 = w.fft_re[k] * w.fft_re[k] + w.fft_im[k] * w.fft_im[k];
            let m2 = w.fft_re[nk] * w.fft_re[nk] + w.fft_im[nk] * w.fft_im[nk];
            w.psd[k] += 0.5 * (m1 + m2);
        }
        fi += 2;
    }

    if spec_accum_frames == 0 {
        return neutral_cavity_fir64();
    }

    let denom = spec_accum_frames.max(1) as f64;
    for k in 0..=FFT_HALF {
        w.log_mag[k] = 0.5 * (w.psd[k] / denom).max(1e-18).ln();
    }

    let df_src = (sr as f64) / (FFT_N as f64);
    let df_tgt = (target_sr as f64) / (FFT_N as f64);
    for k in 0..=FFT_HALF {
        let f_hz = (k as f64) * df_tgt;
        let bin_f = clamp(f_hz / df_src, 0.0, FFT_HALF as f64);
        let b0 = (bin_f as usize).min(FFT_HALF - 1);
        let frac = bin_f - (b0 as f64);
        let val = w.log_mag[b0] + frac * (w.log_mag[b0 + 1] - w.log_mag[b0]);
        w.fft_re[k] = val;
        w.fft_im[k] = 0.0;
        if k > 0 && k < FFT_HALF {
            w.fft_re[FFT_N - k] = val;
            w.fft_im[FFT_N - k] = 0.0;
        }
    }

    fft1024_in_place(&mut w.fft_re, &mut w.fft_im, true, tables);

    let target_sr_f = target_sr as f64;
    let q_lo = ((0.00042 * target_sr_f).round() as usize).max(4);
    let pitch_cap = ((0.76 * target_sr_f) / f0_median_hz.max(85.0)).floor() as usize;
    let q_hi = ((0.0019 * target_sr_f).round() as usize)
        .min(pitch_cap)
        .min(48)
        .max(q_lo + 4);
    w.fft_im.fill(0.0);
    for n_idx in 0..FFT_N {
        let q = if n_idx <= FFT_HALF {
            n_idx
        } else {
            FFT_N - n_idx
        };
        if q < q_lo || q > q_hi {
            w.fft_re[n_idx] = 0.0;
        } else {
            let u = ((q - q_lo) as f64) / ((q_hi - q_lo).max(1) as f64);
            let win = if u < 0.25 {
                0.5 - 0.5 * ((std::f64::consts::PI * u) / 0.25).cos()
            } else if u > 0.72 {
                0.5 + 0.5 * ((std::f64::consts::PI * (u - 0.72)) / 0.28).cos()
            } else {
                1.0
            };
            w.fft_re[n_idx] *= win;
        }
    }
    fft1024_in_place(&mut w.fft_re, &mut w.fft_im, false, tables);

    let ln10_over_20 = std::f64::consts::LN_10 / 20.0;
    let nyq_tgt = 0.5 * target_sr_f;
    for k in 0..=FFT_HALF {
        let f_hz = (k as f64) * df_tgt;
        let raw_micro_db = (20.0 / std::f64::consts::LN_10) * w.fft_re[k];
        let clamped_micro_db = 2.4 * (raw_micro_db / 2.4).tanh();

        let micro_mask = if f_hz > 1180.0 && f_hz < 0.88 * nyq_tgt {
            let up = if f_hz < 1680.0 {
                0.5 - 0.5 * ((std::f64::consts::PI * (f_hz - 1180.0)) / 500.0).cos()
            } else {
                1.0
            };
            let hi_cut_start = 8600.0_f64.min(0.72 * nyq_tgt);
            let hi_cut_end = 10600.0_f64.min(0.88 * nyq_tgt);
            let dn = if f_hz > hi_cut_start {
                0.5 + 0.5
                    * (std::f64::consts::PI
                        * clamp(
                            (f_hz - hi_cut_start) / (hi_cut_end - hi_cut_start).max(100.0),
                            0.0,
                            1.0,
                        ))
                    .cos()
            } else {
                1.0
            };
            up * dn
        } else {
            0.0
        };

        let air_db = if f_hz > 2100.0 && f_hz < 0.9 * nyq_tgt {
            let air_up = if f_hz < 4600.0 {
                0.5 - 0.5 * ((std::f64::consts::PI * (f_hz - 2100.0)) / 2500.0).cos()
            } else {
                1.0
            };
            let air_dn_start = 7800.0_f64.min(0.68 * nyq_tgt);
            let air_dn_end = 10800.0_f64.min(0.9 * nyq_tgt);
            let air_dn = if f_hz > air_dn_start {
                0.5 + 0.5
                    * (std::f64::consts::PI
                        * clamp(
                            (f_hz - air_dn_start) / (air_dn_end - air_dn_start).max(100.0),
                            0.0,
                            1.0,
                        ))
                    .cos()
            } else {
                1.0
            };
            air_shelf_db * air_up * air_dn
        } else {
            0.0
        };

        w.log_mag[k] = (micro_mask * clamped_micro_db + air_db) * ln10_over_20;
    }

    build_minimum_phase_causal_fir64(w, target_sr, tables)
}

/// Extract an acoustic `VoicePrint` directly from a mono speech waveform in `< 12 ms`.
pub fn extract_voice_print(
    pcm: &[f32],
    sample_rate: u32,
    options: Option<&ExtractVoicePrintOptions>,
) -> VoicePrint {
    let sr = (if sample_rate == 0 {
        VOICE_PRINT_BASE_SR
    } else {
        sample_rate
    })
    .max(8000);
    let target_sr = options
        .and_then(|o| o.target_sample_rate)
        .filter(|&v| v > 0)
        .unwrap_or(VOICE_PRINT_BASE_SR)
        .max(8000);
    let f0_min_hz = clamp(
        options.and_then(|o| o.f0_min_hz).unwrap_or(65.0),
        45.0,
        240.0,
    );
    let f0_max_hz = clamp(
        options.and_then(|o| o.f0_max_hz).unwrap_or(460.0),
        f0_min_hz + 40.0,
        880.0,
    );
    let residual_mix = clamp(
        options.and_then(|o| o.residual_mix).unwrap_or(0.15),
        0.0,
        0.45,
    );
    let cavity_mix = clamp(options.and_then(|o| o.cavity_mix).unwrap_or(1.0), 0.0, 1.0);
    let flutter_cents = clamp(
        options.and_then(|o| o.flutter_cents).unwrap_or(3.8),
        0.0,
        8.0,
    );
    let air_shelf_db = clamp(
        options.and_then(|o| o.air_shelf_db).unwrap_or(2.65),
        0.0,
        4.5,
    );
    let id = options
        .and_then(|o| o.id.clone())
        .unwrap_or_else(|| "extracted".to_string());
    let use_cache = options.and_then(|o| o.use_cache).unwrap_or(true);

    let cache_key = if use_cache && !pcm.is_empty() {
        let (hash_lo, hash_hi) = hash_pcm_128(pcm);
        let key = SliceCacheKey {
            pcm_len: pcm.len(),
            hash_lo,
            hash_hi,
            sr,
            target_sr,
            id: id.clone(),
            f0_min_bits: f0_min_hz.to_bits(),
            f0_max_bits: f0_max_hz.to_bits(),
            res_mix_bits: residual_mix.to_bits(),
            cav_mix_bits: cavity_mix.to_bits(),
            flut_bits: flutter_cents.to_bits(),
            air_bits: air_shelf_db.to_bits(),
        };
        if let Some(hit) = SLICE_CACHE.with(|cell| {
            cell.borrow()
                .iter()
                .find(|(k, _)| k == &key)
                .map(|(_, vp)| vp.clone())
        }) {
            return hit;
        }
        Some(key)
    } else {
        None
    };

    let tables = get_vp_tables();
    let n = pcm.len();
    let lpc_order = clamp((sr as f64) / 1000.0, 14.0, 28.0).round() as usize;

    let result = VP_WORK.with(|cell| {
        let mut w_guard = cell.borrow_mut();
        let w = &mut **w_guard;
        w.top_starts.fill(0);
        w.top_rms.fill(0.0);
        w.modal_starts.fill(0);

        if n < lpc_order + 128 {
            let fallback_fir = neutral_cavity_fir64();
            let fallback_res = synthesize_harmonic_residual256(w, 0, tables);
            return VoicePrint {
                id,
                sample_rate: target_sr,
                f0_median_hz: 180.0,
                glottal_residual256: fallback_res,
                cavity_fir64: fallback_fir,
                residual_mix,
                cavity_mix,
                flutter_cents,
            };
        }

        let frame_len = 1792usize
            .min(((0.028 * (sr as f64)).round() as usize).max(128))
            .min(n - lpc_order - 2);
        let top_count = select_voiced_candidate_frames(w, pcm, n, frame_len, lpc_order);

        let lag_min = (((sr as f64) / f0_max_hz).floor() as usize).max(4);
        let lag_max = (((sr as f64) / f0_min_hz).ceil() as usize).min((frame_len >> 1) - 2);

        let mut vf_count = 0usize;
        for i in 0..top_count {
            let st = w.top_starts[i];
            copy_frame_window(pcm, st, frame_len, &mut w.frame_pcm);
            let tau_sub = estimate_single_frame_f0(w, frame_len, sr, lag_min, lag_max);
            if tau_sub > 0.0 {
                let r_peak = w.rlocal[31];
                w.vf_starts[vf_count] = st;
                w.vf_t0[vf_count] = tau_sub;
                w.vf_f0[vf_count] = (sr as f64) / tau_sub;
                w.vf_score[vf_count] = r_peak * w.top_rms[i].powf(0.3);
                w.sort_buf[vf_count] = w.vf_f0[vf_count];
                vf_count += 1;
            }
        }

        let mut f0_median_hz = 180.0;
        if vf_count > 0 {
            insertion_sort_f64(&mut w.sort_buf, vf_count);
            let mid = vf_count >> 1;
            let raw_med = if (vf_count & 1) != 0 {
                w.sort_buf[mid]
            } else {
                0.5 * (w.sort_buf[mid - 1] + w.sort_buf[mid])
            };
            let mut in_cnt = 0usize;
            for i in 0..vf_count {
                let f = w.sort_buf[i];
                if f >= raw_med * 0.65 && f <= raw_med * 1.52 {
                    w.sort_buf[in_cnt] = f;
                    in_cnt += 1;
                }
            }
            if in_cnt > 0 {
                let m2 = in_cnt >> 1;
                f0_median_hz = if (in_cnt & 1) != 0 {
                    w.sort_buf[m2]
                } else {
                    0.5 * (w.sort_buf[m2 - 1] + w.sort_buf[m2])
                };
            } else {
                f0_median_hz = raw_med;
            }
        }

        let mut modal_count = 0usize;
        for i in 0..vf_count {
            let f = w.vf_f0[i];
            if f < f0_median_hz * 0.65 || f > f0_median_hz * 1.52 {
                continue;
            }
            let sc = w.vf_score[i];
            let mut pos = modal_count;
            if modal_count < MAX_MODAL_FRAMES {
                modal_count += 1;
            } else if sc <= w.sort_buf[MAX_MODAL_FRAMES - 1] {
                continue;
            } else {
                pos = MAX_MODAL_FRAMES - 1;
            }
            while pos > 0 && sc > w.sort_buf[pos - 1] {
                w.sort_buf[pos] = w.sort_buf[pos - 1];
                w.modal_starts[pos] = w.modal_starts[pos - 1];
                w.modal_t0[pos] = w.modal_t0[pos - 1];
                pos -= 1;
            }
            w.sort_buf[pos] = sc;
            w.modal_starts[pos] = w.vf_starts[i];
            w.modal_t0[pos] = w.vf_t0[i];
        }

        let lpc_win_len = frame_len.min(((0.022 * (sr as f64)).round() as usize).max(256));
        let lpc_win_denom = (lpc_win_len.saturating_sub(1).max(1)) as f64;
        for i in 0..lpc_win_len {
            w.hann_lpc[i] = 0.5 - 0.5 * ((TWO_PI * (i as f64)) / lpc_win_denom).cos();
        }

        w.acc_cycle.fill(0.0);
        let mut cycle_count = 0usize;
        for fi in 0..modal_count {
            let st = w.modal_starts[fi];
            copy_frame_window(pcm, st - lpc_order, frame_len + lpc_order, &mut w.frame_pcm);
            let t0 = w.modal_t0[fi];
            cycle_count += inverse_filter_frame_cycles(w, lpc_order, frame_len, lpc_win_len, t0);
        }

        let glottal_residual256 = synthesize_harmonic_residual256(w, cycle_count, tables);

        let use_modal_starts = modal_count > 0;
        let spec_count = if use_modal_starts {
            modal_count
        } else {
            top_count.min(8)
        };
        let cavity_fir64 = if spec_count == 0 {
            neutral_cavity_fir64()
        } else {
            compute_cepstral_cavity_fir64(
                w,
                pcm,
                use_modal_starts,
                spec_count,
                FFT_N.min(frame_len),
                sr,
                target_sr,
                f0_median_hz,
                air_shelf_db,
                tables,
            )
        };

        VoicePrint {
            id,
            sample_rate: target_sr,
            f0_median_hz: (f0_median_hz * 100.0).round() / 100.0,
            glottal_residual256,
            cavity_fir64,
            residual_mix,
            cavity_mix,
            flutter_cents,
        }
    });

    if let Some(key) = cache_key {
        SLICE_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if cache.len() >= 16 {
                cache.remove(0);
            }
            cache.push((key, result.clone()));
        });
    }

    result
}

/// Resample a causal minimum-phase `cavityFir64` from `fir_sr` to `target_sr`, preserving
/// physical frequency peaks/valleys in Hz, zero-latency minimum-phase `h[0]`, and `1.000`
/// unity linear gain across `150 - 1200 Hz`.
pub fn adapt_cavity_fir_to_sample_rate(fir: &[f32], fir_sr: u32, target_sr: u32) -> Vec<f32> {
    let src_sr = (if fir_sr == 0 {
        VOICE_PRINT_BASE_SR
    } else {
        fir_sr
    })
    .max(8000);
    let dst_sr = (if target_sr == 0 {
        VOICE_PRINT_BASE_SR
    } else {
        target_sr
    })
    .max(8000);
    if src_sr == dst_sr && fir.len() == VOICE_PRINT_FIR_TAPS {
        if fir.iter().all(|v| v.is_finite()) {
            return fir.to_vec();
        }
        let mut sanitized = vec![0.0_f32; VOICE_PRINT_FIR_TAPS];
        let mut has_nonzero_finite = false;
        for (dst, &src) in sanitized.iter_mut().zip(fir.iter()) {
            if src.is_finite() {
                *dst = src;
                if src != 0.0 {
                    has_nonzero_finite = true;
                }
            }
        }
        return if has_nonzero_finite {
            sanitized
        } else {
            neutral_cavity_fir64()
        };
    }

    let key = AdaptedFirKey {
        fir_bits: fir.iter().map(|v| v.to_bits()).collect(),
        src_sr,
        dst_sr,
    };
    if let Some(cached) = ADAPTED_FIR_CACHE.with(|cell| {
        cell.borrow()
            .iter()
            .find(|(k, _)| k == &key)
            .map(|(_, v)| v.clone())
    }) {
        return cached;
    }

    let tables = get_vp_tables();
    let adapted = VP_WORK.with(|cell| {
        let mut w_guard = cell.borrow_mut();
        let w = &mut **w_guard;

        w.fft_re.fill(0.0);
        w.fft_im.fill(0.0);
        let copy_len = FFT_N.min(fir.len());
        let mut has_nonzero_finite = false;
        for i in 0..copy_len {
            let v = fir[i] as f64;
            if v.is_finite() {
                w.fft_re[i] = v;
                if v != 0.0 {
                    has_nonzero_finite = true;
                }
            }
        }
        if !has_nonzero_finite {
            return neutral_cavity_fir64();
        }
        fft1024_in_place(&mut w.fft_re, &mut w.fft_im, false, tables);

        let mut src_log_mag = [0.0_f64; FFT_HALF + 1];
        for k in 0..=FFT_HALF {
            let mag = w.fft_re[k].hypot(w.fft_im[k]);
            src_log_mag[k] = mag.max(1e-9).ln();
        }

        let df_src = (src_sr as f64) / (FFT_N as f64);
        let df_dst = (dst_sr as f64) / (FFT_N as f64);
        let src_nyq = 0.5 * (src_sr as f64);
        let dst_nyq = 0.5 * (dst_sr as f64);

        for k in 0..=FFT_HALF {
            let f_hz = (k as f64) * df_dst;
            let mut ln_val = 0.0;
            if f_hz < src_nyq {
                let bin_f = clamp(f_hz / df_src, 0.0, FFT_HALF as f64);
                let b0 = (bin_f as usize).min(FFT_HALF - 1);
                let frac = bin_f - (b0 as f64);
                ln_val = src_log_mag[b0] + frac * (src_log_mag[b0 + 1] - src_log_mag[b0]);
                if f_hz > 0.88 * src_nyq {
                    let u = clamp((f_hz - 0.88 * src_nyq) / (0.12 * src_nyq), 0.0, 1.0);
                    ln_val *= 0.5 + 0.5 * (std::f64::consts::PI * u).cos();
                }
            }
            if f_hz > 0.84 * dst_nyq {
                let u = clamp((f_hz - 0.84 * dst_nyq) / (0.14 * dst_nyq), 0.0, 1.0);
                ln_val *= 0.5 + 0.5 * (std::f64::consts::PI * u).cos();
            }
            w.log_mag[k] = ln_val;
        }

        build_minimum_phase_causal_fir64(w, dst_sr, tables)
    });

    ADAPTED_FIR_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.len() >= 32 {
            cache.remove(0);
        }
        cache.push((key, adapted.clone()));
    });

    adapted
}

// ---------------------------------------------------------------------------
// 6 Frozen Built-in `STUDIO_VOICE_PRINTS`
// ---------------------------------------------------------------------------

static STUDIO_VOICE_PRINTS_CELL: OnceLock<[(PhoneticsVoice, VoicePrint); 6]> = OnceLock::new();

pub fn studio_voice_prints() -> &'static [(PhoneticsVoice, VoicePrint)] {
    &STUDIO_VOICE_PRINTS_CELL.get_or_init(|| {
        RAW_STUDIO_VOICE_PRINTS.map(|raw| {
            (
                raw.voice,
                VoicePrint {
                    id: raw.id.to_string(),
                    sample_rate: raw.sample_rate,
                    f0_median_hz: raw.f0_median_hz,
                    glottal_residual256: raw.glottal_residual256.to_vec(),
                    cavity_fir64: raw.cavity_fir64.to_vec(),
                    residual_mix: raw.residual_mix,
                    cavity_mix: raw.cavity_mix,
                    flutter_cents: raw.flutter_cents,
                },
            )
        })
    })[..]
}

pub fn get_studio_voice_print_ref(voice: PhoneticsVoice) -> &'static VoicePrint {
    let all = studio_voice_prints();
    let idx = match voice {
        PhoneticsVoice::Female => 0,
        PhoneticsVoice::FemaleWarm => 1,
        PhoneticsVoice::FemaleBright => 2,
        PhoneticsVoice::Male => 3,
        PhoneticsVoice::MaleBright => 4,
        PhoneticsVoice::MaleDeep => 5,
    };
    &all[idx].1
}

pub fn get_studio_voice_print(voice: PhoneticsVoice) -> VoicePrint {
    get_studio_voice_print_ref(voice).clone()
}

pub fn resolve_voice_print(
    voice: PhoneticsVoice,
    setting: Option<&VoicePrintSetting>,
    slice: Option<&VoiceSliceInput>,
) -> Option<VoicePrint> {
    if let Some(s) = setting {
        if s.is_disabled() {
            return None;
        }
        if let Some(vp) = s.custom_voice_print() {
            return Some(vp.clone());
        }
    }
    if let Some(sl) = slice {
        return Some(extract_voice_print(&sl.pcm, sl.sample_rate, None));
    }
    Some(get_studio_voice_print(voice))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptedCompileOverrides {
    pub voice: Option<PhoneticsVoice>,
    pub f0_scale: Option<f64>,
    pub vt_scale: Option<f64>,
    pub resolved_voice_print: Option<VoicePrint>,
}

fn is_matching_builtin_print(vp: &VoicePrint, voice_override: Option<PhoneticsVoice>) -> bool {
    for (bv, bvp) in studio_voice_prints() {
        if bvp.id == vp.id
            && (bvp.f0_median_hz - vp.f0_median_hz).abs() < 1e-6
            && bvp.sample_rate == vp.sample_rate
            && bvp.glottal_residual256 == vp.glottal_residual256
            && bvp.cavity_fir64 == vp.cavity_fir64
        {
            return voice_override.is_none() || voice_override == Some(*bv);
        }
    }
    false
}

pub fn adapt_voice_print_compile_overrides(
    voice: Option<PhoneticsVoice>,
    f0_scale: Option<f64>,
    vt_scale: Option<f64>,
    setting: Option<&VoicePrintSetting>,
    slice: Option<&VoiceSliceInput>,
) -> AdaptedCompileOverrides {
    if setting.is_none() && slice.is_none() {
        return AdaptedCompileOverrides {
            voice,
            f0_scale,
            vt_scale,
            resolved_voice_print: None,
        };
    }
    if setting.is_some_and(|s| s.is_disabled())
        || (setting.is_some_and(|s| s.is_default_enabled()) && slice.is_none())
    {
        return AdaptedCompileOverrides {
            voice,
            f0_scale,
            vt_scale,
            resolved_voice_print: None,
        };
    }

    let fallback_voice = voice.unwrap_or(PhoneticsVoice::Female);
    let Some(vp) = resolve_voice_print(fallback_voice, setting, slice) else {
        return AdaptedCompileOverrides {
            voice,
            f0_scale,
            vt_scale,
            resolved_voice_print: None,
        };
    };

    let from_custom_setting = matches!(setting, Some(VoicePrintSetting::Custom(_)));
    let is_same_builtin = from_custom_setting && is_matching_builtin_print(&vp, voice);
    if is_same_builtin
        || !(vp.f0_median_hz.is_finite() && vp.f0_median_hz >= 55.0 && vp.f0_median_hz <= 450.0)
    {
        let resolved_voice = voice.or_else(|| vp.id.parse::<PhoneticsVoice>().ok());
        return AdaptedCompileOverrides {
            voice: resolved_voice,
            f0_scale,
            vt_scale,
            resolved_voice_print: Some(vp),
        };
    }

    let f0_med = vp.f0_median_hz;
    let target_voice = if let Some(v) = voice {
        v
    } else if f0_med < 92.0 {
        PhoneticsVoice::MaleDeep
    } else if f0_med < 152.0 {
        PhoneticsVoice::Male
    } else if f0_med < 202.0 {
        PhoneticsVoice::FemaleWarm
    } else if f0_med <= 238.0 {
        PhoneticsVoice::Female
    } else {
        PhoneticsVoice::FemaleBright
    };

    let profile = resolve_voice_profile(target_voice);
    let nominal_f0 = (if profile.gender == VoiceGender::Male {
        132.0
    } else {
        224.0
    }) * profile.f0_scale;
    let adapted_f0_scale = Some(f0_scale.unwrap_or_else(|| clamp(f0_med / nominal_f0, 0.72, 1.35)));
    let adapted_vt_scale =
        Some(vt_scale.unwrap_or_else(|| clamp((nominal_f0 / f0_med).powf(0.22), 0.90, 1.11)));

    AdaptedCompileOverrides {
        voice: Some(target_voice),
        f0_scale: adapted_f0_scale,
        vt_scale: adapted_vt_scale,
        resolved_voice_print: Some(vp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_voiced_clip(len: usize, sr: u32, f0_hz: f64) -> Vec<f32> {
        let sr_f = sr as f64;
        (0..len)
            .map(|i| {
                let t = (i as f64) / sr_f;
                let s = 0.45 * (TWO_PI * f0_hz * t).sin()
                    + 0.25 * (TWO_PI * 2.0 * f0_hz * t).sin()
                    + 0.12 * (TWO_PI * 3.0 * f0_hz * t).sin();
                s as f32
            })
            .collect()
    }

    fn make_quiet_alternating_clip(len: usize, amp: f32) -> Vec<f32> {
        (0..len)
            .map(|i| if (i & 1) == 0 { amp } else { -amp })
            .collect()
    }

    fn make_high_zcr_quiet_clip(len: usize, amp: f32) -> Vec<f32> {
        // Alternates every 2 samples so the stride-2 ZCR scan sees sign flips on every step
        // (ZCR > 0.32), while amplitude stays below the pass-1 RMS threshold (1e-6).
        (0..len)
            .map(|i| if ((i >> 1) & 1) == 0 { amp } else { -amp })
            .collect()
    }

    fn assert_neutral_fir(fir: &[f32]) {
        assert_eq!(fir.len(), VOICE_PRINT_FIR_TAPS);
        assert_eq!(fir[0], 1.0);
        assert!(fir[1..].iter().all(|&v| v == 0.0));
    }

    #[test]
    fn voice_print_stale_top_starts_after_long_voiced_clip_does_not_panic() {
        let sr = VOICE_PRINT_BASE_SR;
        let voiced = make_voiced_clip(48_000, sr, 180.0);
        let no_cache = ExtractVoicePrintOptions {
            use_cache: Some(false),
            ..Default::default()
        };

        let vp_voiced = extract_voice_print(&voiced, sr, Some(&no_cache));
        assert_eq!(vp_voiced.cavity_fir64.len(), VOICE_PRINT_FIR_TAPS);
        assert!(vp_voiced.cavity_fir64.iter().all(|v| v.is_finite()));

        // High-ZCR, sub-threshold RMS clip forces both candidate passes to return 0 frames.
        // Previously this reused a stale VP_WORK.top_starts[0] from the 48,000-sample clip
        // and panicked with index out of bounds on the 1,024-sample slice.
        let quiet_alt = make_quiet_alternating_clip(1024, 1e-7);
        let vp_quiet = extract_voice_print(&quiet_alt, sr, Some(&no_cache));

        assert_neutral_fir(&vp_quiet.cavity_fir64);
        assert_eq!(vp_quiet.glottal_residual256.len(), VOICE_PRINT_RESIDUAL_LEN);
        assert!(vp_quiet.glottal_residual256.iter().all(|v| v.is_finite()));
        assert_eq!(vp_quiet.f0_median_hz, 180.0);
    }

    #[test]
    fn voice_print_silent_and_sub_threshold_clips_are_deterministic_and_safe() {
        let sr = VOICE_PRINT_BASE_SR;
        let voiced = make_voiced_clip(48_000, sr, 210.0);
        let no_cache = ExtractVoicePrintOptions {
            use_cache: Some(false),
            ..Default::default()
        };

        // Prime thread-local VP_WORK with large frame offsets.
        let _ = extract_voice_print(&voiced, sr, Some(&no_cache));

        // Silent clip (all zeros) of 1024 samples.
        let silent = vec![0.0_f32; 1024];
        let vp_silent = extract_voice_print(&silent, sr, Some(&no_cache));
        assert_eq!(vp_silent.cavity_fir64.len(), VOICE_PRINT_FIR_TAPS);
        assert!(vp_silent.cavity_fir64.iter().all(|v| v.is_finite()));
        assert_eq!(
            vp_silent.glottal_residual256.len(),
            VOICE_PRINT_RESIDUAL_LEN
        );
        assert!(vp_silent.glottal_residual256.iter().all(|v| v.is_finite()));

        // Sub-threshold high-ZCR clip of 2048 samples produces the same neutral FIR
        // whether run after a long clip on this thread or on a clean thread.
        let sub_thr = make_high_zcr_quiet_clip(2048, 5e-7);
        let vp_after_voiced = extract_voice_print(&sub_thr, sr, Some(&no_cache));
        assert_neutral_fir(&vp_after_voiced.cavity_fir64);

        let vp_clean_thread = std::thread::spawn(move || {
            let opts = ExtractVoicePrintOptions {
                use_cache: Some(false),
                ..Default::default()
            };
            extract_voice_print(&sub_thr, sr, Some(&opts))
        })
        .join()
        .expect("worker thread panicked");

        assert_eq!(vp_after_voiced.cavity_fir64, vp_clean_thread.cavity_fir64);
        assert_eq!(
            vp_after_voiced.glottal_residual256,
            vp_clean_thread.glottal_residual256
        );
        assert_eq!(vp_after_voiced.f0_median_hz, vp_clean_thread.f0_median_hz);
    }

    #[test]
    fn compute_cepstral_cavity_fir64_guards_empty_and_out_of_bounds_frames() {
        let tables = get_vp_tables();
        let mut work = VoicePrintWork::new_boxed();
        let pcm = vec![0.1_f32; 1024];

        // frame_count == 0
        let fir_zero_frames = compute_cepstral_cavity_fir64(
            &mut work,
            &pcm,
            false,
            0,
            512,
            VOICE_PRINT_BASE_SR,
            VOICE_PRINT_BASE_SR,
            180.0,
            2.65,
            tables,
        );
        assert_neutral_fir(&fir_zero_frames);

        // fft_win_len == 0
        let fir_zero_win = compute_cepstral_cavity_fir64(
            &mut work,
            &pcm,
            false,
            1,
            0,
            VOICE_PRINT_BASE_SR,
            VOICE_PRINT_BASE_SR,
            180.0,
            2.65,
            tables,
        );
        assert_neutral_fir(&fir_zero_win);

        // Out-of-bounds stale offsets in top_starts are safely skipped and return neutral FIR.
        work.top_starts[0] = 24_965;
        work.top_starts[1] = usize::MAX - 10;
        let fir_oob = compute_cepstral_cavity_fir64(
            &mut work,
            &pcm,
            false,
            2,
            512,
            VOICE_PRINT_BASE_SR,
            VOICE_PRINT_BASE_SR,
            180.0,
            2.65,
            tables,
        );
        assert_neutral_fir(&fir_oob);
    }

    #[test]
    fn voice_print_fir_builders_sanitize_non_finite_inputs() {
        let tables = get_vp_tables();
        let mut work = VoicePrintWork::new_boxed();

        // 1. compute_cepstral_cavity_fir64 with NaN/+Inf/-Inf mixed into pcm
        let mut pcm_mixed = vec![0.0_f32; 2048];
        for (i, slot) in pcm_mixed.iter_mut().enumerate() {
            *slot = 0.25 * ((2.0 * std::f32::consts::PI * 180.0 * (i as f32)) / 44100.0).sin();
        }
        pcm_mixed[10] = f32::NAN;
        pcm_mixed[55] = f32::INFINITY;
        pcm_mixed[120] = f32::NEG_INFINITY;
        pcm_mixed[600] = f32::INFINITY;
        work.top_starts[0] = 0;
        work.top_starts[1] = 512;
        let fir_mixed = compute_cepstral_cavity_fir64(
            &mut work,
            &pcm_mixed,
            false,
            2,
            512,
            VOICE_PRINT_BASE_SR,
            VOICE_PRINT_BASE_SR,
            180.0,
            2.65,
            tables,
        );
        assert_eq!(fir_mixed.len(), VOICE_PRINT_FIR_TAPS);
        assert!(
            fir_mixed.iter().all(|v| v.is_finite()),
            "compute_cepstral_cavity_fir64 emitted non-finite taps on mixed NaN/Inf pcm"
        );

        // 2. build_minimum_phase_causal_fir64 with non-finite log_mag values
        work.log_mag.fill(0.0);
        work.log_mag[0] = f64::NAN;
        work.log_mag[17] = f64::INFINITY;
        work.log_mag[42] = f64::NEG_INFINITY;
        let fir_phase = build_minimum_phase_causal_fir64(&mut work, VOICE_PRINT_BASE_SR, tables);
        assert_eq!(fir_phase.len(), VOICE_PRINT_FIR_TAPS);
        assert!(
            fir_phase.iter().all(|v| v.is_finite()),
            "build_minimum_phase_causal_fir64 emitted non-finite taps on non-finite log_mag"
        );

        // 3. adapt_cavity_fir_to_sample_rate with all-infinite inputs returns clean identity impulse
        let all_inf = vec![f32::INFINITY; VOICE_PRINT_FIR_TAPS];
        let adapted_inf_resampled = adapt_cavity_fir_to_sample_rate(&all_inf, 44100, 24000);
        assert_neutral_fir(&adapted_inf_resampled);
        let adapted_inf_same_sr = adapt_cavity_fir_to_sample_rate(&all_inf, 44100, 44100);
        assert_neutral_fir(&adapted_inf_same_sr);

        let all_nan = vec![f32::NAN; VOICE_PRINT_FIR_TAPS];
        let adapted_nan_resampled = adapt_cavity_fir_to_sample_rate(&all_nan, 44100, 24000);
        assert_neutral_fir(&adapted_nan_resampled);
        let adapted_nan_same_sr = adapt_cavity_fir_to_sample_rate(&all_nan, 44100, 44100);
        assert_neutral_fir(&adapted_nan_same_sr);

        // 4. adapt_cavity_fir_to_sample_rate with mixed NaN/Inf and finite taps stays finite
        let mut mixed_fir = neutral_cavity_fir64();
        mixed_fir[3] = f32::NAN;
        mixed_fir[7] = f32::INFINITY;
        mixed_fir[11] = f32::NEG_INFINITY;
        let adapted_mixed_resampled = adapt_cavity_fir_to_sample_rate(&mixed_fir, 44100, 24000);
        assert_eq!(adapted_mixed_resampled.len(), VOICE_PRINT_FIR_TAPS);
        assert!(
            adapted_mixed_resampled.iter().all(|v| v.is_finite()),
            "adapt_cavity_fir_to_sample_rate emitted non-finite taps on mixed NaN/Inf FIR"
        );
        let adapted_mixed_same_sr = adapt_cavity_fir_to_sample_rate(&mixed_fir, 44100, 44100);
        assert_eq!(adapted_mixed_same_sr.len(), VOICE_PRINT_FIR_TAPS);
        assert!(
            adapted_mixed_same_sr.iter().all(|v| v.is_finite()),
            "adapt_cavity_fir_to_sample_rate (same sr) emitted non-finite taps"
        );
    }
}
