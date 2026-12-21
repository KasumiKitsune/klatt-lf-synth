//! Zero-Latency 64-Tap Causal Cavity FIR, Klatt Output Reconstruction,
//! Static Whole-Utterance Active-Voiced RMS Normalization & O(N) Lookahead Limiter.

use std::borrow::Cow;

use klatt_types::{
    generate_gaussian_noise, ConsonantDescriptor, PhoneticsPrinciples, StopClosureInterval,
    VoiceGender, VoicePrint, VoiceProfile,
};

use crate::consonants::{synthesize_consonant_track, ParallelTractTracks};
use crate::resonators::{
    biquad_coeffs_hpf, biquad_coeffs_lpf, clamp, run_biquad_in_place,
    run_klatt_output_lp_filter_in_place, TWO_PI,
};
use crate::trajectory::gaussian_smooth_3_pass;
use crate::voice_print::{adapt_cavity_fir_to_sample_rate, VOICE_PRINT_FIR_TAPS};

const CAVITY_SILENT_BLOCK: usize = 256;

/// Zero-allocation 64-tap causal minimum-phase cavity micro-resonance FIR convolution.
pub fn apply_causal_cavity_fir64_in_place(
    sig: &mut [f64],
    scratch_in: &mut [f64],
    av_arr: Option<&[f64]>,
    voice_print: &VoicePrint,
    sr: u32,
) {
    let n = sig.len();
    if n == 0 {
        return;
    }
    let mix = clamp(voice_print.cavity_mix, 0.0, 1.0);
    if mix <= 1e-6 || voice_print.cavity_fir64.is_empty() {
        return;
    }

    let fir: Cow<'_, [f32]> = if voice_print.sample_rate == sr
        && voice_print.cavity_fir64.len() == VOICE_PRINT_FIR_TAPS
    {
        Cow::Borrowed(&voice_print.cavity_fir64)
    } else {
        Cow::Owned(adapt_cavity_fir_to_sample_rate(
            &voice_print.cavity_fir64,
            voice_print.sample_rate,
            sr,
        ))
    };

    let taps = VOICE_PRINT_FIR_TAPS.min(fir.len());
    let mut h = [0.0_f64; 64];
    h[0] = 1.0 - mix + mix * (fir[0] as f64);
    for k in 1..taps {
        h[k] = mix * (fir[k] as f64);
    }

    scratch_in[..n].copy_from_slice(sig);

    let prefix_end = n.min(63);
    for i in 0..prefix_end {
        let mut acc = 0.0;
        for k in 0..=i {
            acc += h[k] * scratch_in[i - k];
        }
        sig[i] = acc;
    }

    let mut b_start = 63usize;
    while b_start < n {
        let b_end = (b_start + CAVITY_SILENT_BLOCK).min(n);

        let mut is_silent_block = true;
        if let Some(av) = av_arr.filter(|a| a.len() == n) {
            for &v in &av[b_start..b_end] {
                if v > 1e-6 {
                    is_silent_block = false;
                    break;
                }
            }
        }
        if is_silent_block {
            let scan_start = b_start - 63;
            for &v in &scratch_in[scan_start..b_end] {
                if v.abs() > 1e-12 {
                    is_silent_block = false;
                    break;
                }
            }
            if is_silent_block {
                sig[b_start..b_end].fill(0.0);
                b_start += CAVITY_SILENT_BLOCK;
                continue;
            }
        }

        let mut i = b_start;
        let b_end2 = b_end.saturating_sub(1);
        while i < b_end2 {
            let win = &scratch_in[(i - 63)..=(i + 1)];
            let mut acc0 = 0.0;
            let mut acc1 = 0.0;
            for k in 0..64 {
                let hk = h[k];
                acc0 += hk * win[63 - k];
                acc1 += hk * win[64 - k];
            }
            sig[i] = acc0;
            sig[i + 1] = acc1;
            i += 2;
        }
        if i < b_end {
            let win = &scratch_in[(i - 63)..=i];
            let mut acc = 0.0;
            for k in 0..64 {
                acc += h[k] * win[63 - k];
            }
            sig[i] = acc;
        }

        b_start += CAVITY_SILENT_BLOCK;
    }
}

// ---------------------------------------------------------------------------
// O(N) Monotonic Deque 5 ms Lookahead Peak Limiter
// ---------------------------------------------------------------------------

pub fn apply_lookahead_limiter(
    sig: &mut [f64],
    sr: u32,
    scratch_a: &mut [f64],
    scratch_b: &mut [f64],
) {
    let n = sig.len();
    if n == 0 {
        return;
    }
    let sr_f = sr as f64;
    let ceil_lim = 10.0_f64.powf(-0.5 / 20.0);
    let hard_ceil = 10.0_f64.powf(-0.35 / 20.0);
    let win = ((0.005 * sr_f).round() as usize).max(3);
    let half = win >> 1;

    let mut raw_need = vec![1.0_f64; n];
    let mut exceeds = false;
    for i in 0..n {
        let mut s = sig[i];
        if !s.is_finite() {
            s = if s.is_nan() {
                0.0
            } else {
                s.signum() * hard_ceil
            };
            sig[i] = s;
        }
        let need = s.abs() / ceil_lim;
        if !need.is_finite() {
            raw_need[i] = 1e12;
            exceeds = true;
        } else if need > 1.0 {
            raw_need[i] = need;
            exceeds = true;
        }
    }
    if !exceeds {
        return;
    }

    let mut peak_need = vec![1.0_f64; n];
    let mut deq = vec![0usize; n];
    let mut head = 0usize;
    let mut tail = 0usize;

    let init_end = (n - 1).min(half);
    for j in 0..=init_end {
        let v = raw_need[j];
        while tail > head && raw_need[deq[tail - 1]] <= v {
            tail -= 1;
        }
        deq[tail] = j;
        tail += 1;
    }

    for i in 0..n {
        let right = i + half;
        if right < n && right > init_end {
            let v = raw_need[right];
            while tail > head && raw_need[deq[tail - 1]] <= v {
                tail -= 1;
            }
            deq[tail] = right;
            tail += 1;
        }
        if i > half {
            let left = i - half;
            while head < tail && deq[head] < left {
                head += 1;
            }
        }
        peak_need[i] = raw_need[deq[head]];
    }

    let smooth_need = gaussian_smooth_3_pass(&peak_need, 0.0016 * sr_f, scratch_a, scratch_b);
    for i in 0..n {
        let sn = smooth_need[i];
        let g = if sn.is_finite() && sn > 1.0 { sn } else { 1.0 };
        let mut v = sig[i] / g;
        if !v.is_finite() {
            v = 0.0;
        } else if v > hard_ceil {
            v = hard_ceil;
        } else if v < -hard_ceil {
            v = -hard_ceil;
        }
        sig[i] = v;
    }
}

// ---------------------------------------------------------------------------
// Static Whole-Utterance Active-Voiced RMS Normalization (Zero AGC Pumping)
// ---------------------------------------------------------------------------

pub fn apply_frame_rms_leveling(
    sig: &mut [f64],
    sr: u32,
    _scratch_a: &mut [f64],
    _scratch_b: &mut [f64],
    av_arr: Option<&[f64]>,
) -> f64 {
    let n = sig.len();
    let target_rms = 10.0_f64.powf(-15.05 / 20.0);
    if n == 0 {
        return target_rms;
    }

    if let Some(av) = av_arr.filter(|a| a.len() == n) {
        let voiced_count = av.iter().filter(|&&v| v > 0.12).count();
        if voiced_count == 0 || (voiced_count as f64) / (n.max(1) as f64) < 0.01 {
            return target_rms;
        }
    }

    let frame_len = ((0.02 * (sr as f64)).round() as usize).max(16);
    let mut max_frame_sq = 0.0;
    let mut frame_sqs = Vec::with_capacity((n / frame_len) + 2);

    let mut st = 0usize;
    while st < n {
        let end = (st + frame_len).min(n);
        let len = end - st;
        let mut av_sum = 0.0;
        let mut sq = 0.0;
        if let Some(av) = av_arr.filter(|a| a.len() == n) {
            for i in st..end {
                av_sum += av[i];
                let v = sig[i];
                sq += v * v;
            }
        } else {
            for &v in &sig[st..end] {
                sq += v * v;
            }
        }
        let mean_av = if av_arr.is_some_and(|a| a.len() == n) {
            av_sum / (len as f64)
        } else {
            1.0
        };
        if mean_av > 0.16 {
            let m_sq = sq / (len as f64);
            frame_sqs.push(m_sq);
            if m_sq > max_frame_sq {
                max_frame_sq = m_sq;
            }
        }
        st += frame_len;
    }

    const ABS_VOICED_FLOOR: f64 = 1e-4;
    if frame_sqs.is_empty() || max_frame_sq.sqrt() < ABS_VOICED_FLOOR {
        return target_rms;
    }

    let thr_sq = (ABS_VOICED_FLOOR * ABS_VOICED_FLOOR).max(0.04 * max_frame_sq);
    let mut active_sq_sum = 0.0;
    let mut active_cnt = 0usize;
    for &fsq in &frame_sqs {
        if fsq >= thr_sq {
            active_sq_sum += fsq;
            active_cnt += 1;
        }
    }
    let active_rms = if active_cnt > 0 {
        (active_sq_sum / (active_cnt as f64)).sqrt()
    } else {
        0.0
    };
    if active_rms > ABS_VOICED_FLOOR {
        let gain = clamp(target_rms / active_rms, 0.05, 12.0);
        for v in sig.iter_mut() {
            *v *= gain;
        }
    }
    target_rms
}

pub fn build_closure_mask(stop_closures: &[StopClosureInterval], n: usize, sr: u32) -> Vec<f64> {
    let mut mask = vec![0.0_f64; n];
    if stop_closures.is_empty() || n == 0 {
        return mask;
    }
    let sr_f = sr as f64;
    for cl in stop_closures {
        if !cl.start.is_finite() || !cl.end.is_finite() || cl.end <= 0.0 {
            continue;
        }
        let fi_ms = cl
            .fade_in_ms
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(6.5);
        let fo_ms = cl
            .fade_out_ms
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(4.2);
        let fade_in_n = ((fi_ms * 0.001 * sr_f).round() as usize).max(2);
        let fade_out_n = ((fo_ms * 0.001 * sr_f).round() as usize).max(2);
        let i0_signed = (cl.start * sr_f).floor() as isize;
        let i1_signed = ((cl.end * sr_f).ceil() as isize).min((n as isize) - 1);
        let i0 = i0_signed.max(0) as usize;
        if i1_signed < i0 as isize {
            continue;
        }
        let i1 = i1_signed as usize;
        for i in i0..=i1 {
            let fade_in = if i - i0 < fade_in_n {
                0.5 - 0.5 * ((std::f64::consts::PI * ((i - i0) as f64)) / (fade_in_n as f64)).cos()
            } else {
                1.0
            };
            let fade_out = if i1 - i < fade_out_n {
                0.5 - 0.5 * ((std::f64::consts::PI * ((i1 - i) as f64)) / (fade_out_n as f64)).cos()
            } else {
                1.0
            };
            let m = fade_in.min(fade_out);
            if m > mask[i] {
                mask[i] = m;
            }
        }
    }
    mask
}

/// Per-sample oral stop-closure attenuation in dB (0.0 outside closures, negative dB inside),
/// honoring optional per-interval `fade_in_ms`, `fade_out_ms`, and `atten_db` (default -48.0 dB).
pub fn build_closure_atten_db(
    stop_closures: &[StopClosureInterval],
    n: usize,
    sr: u32,
) -> Vec<f64> {
    let mut atten = vec![0.0_f64; n];
    if stop_closures.is_empty() || n == 0 {
        return atten;
    }
    let sr_f = sr as f64;
    for cl in stop_closures {
        if !cl.start.is_finite() || !cl.end.is_finite() || cl.end <= 0.0 {
            continue;
        }
        let fi_ms = cl
            .fade_in_ms
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(6.5);
        let fo_ms = cl
            .fade_out_ms
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(4.2);
        let target_db = cl
            .atten_db
            .filter(|v| v.is_finite())
            .map(|v| clamp(v, -72.0, 0.0))
            .unwrap_or(-48.0);
        let fade_in_n = ((fi_ms * 0.001 * sr_f).round() as usize).max(2);
        let fade_out_n = ((fo_ms * 0.001 * sr_f).round() as usize).max(2);
        let i0_signed = (cl.start * sr_f).floor() as isize;
        let i1_signed = ((cl.end * sr_f).ceil() as isize).min((n as isize) - 1);
        let i0 = i0_signed.max(0) as usize;
        if i1_signed < i0 as isize {
            continue;
        }
        let i1 = i1_signed as usize;
        for i in i0..=i1 {
            let fade_in = if i - i0 < fade_in_n {
                0.5 - 0.5 * ((std::f64::consts::PI * ((i - i0) as f64)) / (fade_in_n as f64)).cos()
            } else {
                1.0
            };
            let fade_out = if i1 - i < fade_out_n {
                0.5 - 0.5 * ((std::f64::consts::PI * ((i1 - i) as f64)) / (fade_out_n as f64)).cos()
            } else {
                1.0
            };
            let m = fade_in.min(fade_out);
            let db = target_db * m;
            if db < atten[i] {
                atten[i] = db;
            }
        }
    }
    atten
}

pub fn generate_studio_ambient_noise(n: usize, sr: u32, seed: u32) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    let sr_f = sr as f64;
    let raw = generate_gaussian_noise(n, seed ^ 0xbb67_ae85);
    let mut pink = vec![0.0_f64; n];
    let mut b0 = 0.0;
    let mut b1 = 0.0;
    let mut b2 = 0.0;
    let mut b3 = 0.0;
    let mut b4 = 0.0;
    let mut b5 = 0.0;
    let mut b6 = 0.0;
    for i in 0..n {
        let w = raw[i];
        b0 = 0.99886 * b0 + w * 0.0555179;
        b1 = 0.99332 * b1 + w * 0.0750759;
        b2 = 0.969 * b2 + w * 0.153852;
        b3 = 0.8665 * b3 + w * 0.3104856;
        b4 = 0.55 * b4 + w * 0.5329522;
        b5 = -0.7616 * b5 - w * 0.016898;
        pink[i] = b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362;
        b6 = w * 0.115926;
    }

    run_biquad_in_place(
        &mut pink,
        biquad_coeffs_hpf(55.0, sr_f, std::f64::consts::FRAC_1_SQRT_2),
    );

    let alpha1 = ((-TWO_PI * 260.0) / sr_f).exp();
    let mut lp1 = 0.0;
    for slot in pink.iter_mut() {
        lp1 = alpha1 * lp1 + (1.0 - alpha1) * *slot;
        *slot = lp1;
    }

    run_biquad_in_place(
        &mut pink,
        biquad_coeffs_lpf(
            950.0_f64.min(0.38 * sr_f),
            sr_f,
            std::f64::consts::FRAC_1_SQRT_2,
        ),
    );

    let edge_n = ((0.005 * sr_f).round() as usize).max(4).min(n >> 2);
    for i in 0..edge_n {
        let g = 0.5 - 0.5 * ((std::f64::consts::PI * (i as f64)) / (edge_n as f64)).cos();
        pink[i] *= g;
        pink[n - 1 - i] *= g;
    }
    pink
}

pub fn apply_all_pass_phase_rotator(sig: &mut [f64], f_rot: f64, sr: u32) {
    let sr_f = sr as f64;
    let t_ap = ((std::f64::consts::PI * clamp(f_rot * 0.55, 40.0, 0.4 * sr_f)) / sr_f).tan();
    let a = (t_ap - 1.0) / (t_ap + 1.0);
    let mut x_prev = 0.0_f64;
    let mut y_prev = 0.0_f64;
    for slot in sig.iter_mut() {
        let x = *slot;
        let y = a * x + x_prev - a * y_prev;
        x_prev = x;
        y_prev = y;
        *slot = y;
    }
}

pub struct MasteringChainParams<'a> {
    pub voiced_body: &'a mut [f64],
    pub closure_mask: &'a [f64],
    pub av_arr: &'a [f64],
    pub v_stop_arr: &'a [f64],
    pub open_env: &'a [f64],
    pub scratch_a: &'a mut [f64],
    pub scratch_b: &'a mut [f64],
    pub voice: VoiceGender,
    pub sr: u32,
    pub seed: u32,
    pub noise_floor_db: Option<f64>,
    pub stop_closures: &'a [StopClosureInterval],
    pub consonants: &'a [ConsonantDescriptor],
    pub principles: PhoneticsPrinciples,
    pub tract_tracks: Option<&'a ParallelTractTracks<'a>>,
    pub voice_print: Option<&'a VoicePrint>,
    pub is_singing: bool,
}

pub fn run_mastering_chain(params: MasteringChainParams<'_>, profile: Option<&VoiceProfile>) {
    let MasteringChainParams {
        voiced_body,
        av_arr,
        open_env,
        scratch_a,
        scratch_b,
        voice,
        sr,
        seed,
        noise_floor_db,
        consonants,
        principles,
        tract_tracks,
        voice_print,
        is_singing,
        ..
    } = params;

    let n = voiced_body.len();
    if n == 0 {
        return;
    }
    let sr_f = sr as f64;
    let f0_scale = clamp(profile.map_or(1.0, |p| p.f0_scale), 0.76, 1.25);

    // Step 1: Profile-scaled sub-bass DC & rumble protection HPF
    let hpf_cutoff = (if voice == VoiceGender::Male {
        55.0
    } else {
        88.0
    }) * f0_scale.min(1.05);
    run_biquad_in_place(
        voiced_body,
        biquad_coeffs_hpf(hpf_cutoff, sr_f, std::f64::consts::FRAC_1_SQRT_2),
    );

    // Step 2: Same-Mouth Klatt Parallel Vocal-Tract Consonant Bank (`unvoiced_post_mix == false`)
    let par_cons = if !principles.unvoiced_post_mix && !consonants.is_empty() {
        let mut raw_sq = 0.0;
        let mut raw_cnt = 0usize;
        for i in 0..n {
            if av_arr[i] > 0.15 {
                raw_sq += voiced_body[i] * voiced_body[i];
                raw_cnt += 1;
            }
        }
        let raw_ref_rms = if raw_cnt > 0 {
            (raw_sq / (raw_cnt as f64)).sqrt()
        } else {
            0.05
        };
        Some(synthesize_consonant_track(
            consonants,
            n,
            sr,
            raw_ref_rms,
            principles.eddy_flutter,
            seed,
            Some(open_env),
            tract_tracks,
        ))
    } else {
        None
    };

    // Step 2.5: Zero-latency 64-tap causal minimum-phase anatomical cavity micro-resonance + air FIR
    if let Some(vp) = voice_print {
        apply_causal_cavity_fir64_in_place(voiced_body, scratch_a, Some(av_arr), vp, sr);
        if !is_singing {
            let f_disp = clamp(
                (if voice == VoiceGender::Male {
                    620.0
                } else {
                    750.0
                }) * f0_scale,
                180.0,
                0.35 * sr_f,
            );
            let t_ap = ((std::f64::consts::PI * f_disp) / sr_f).tan();
            let a_ap = (t_ap - 1.0) / (t_ap + 1.0);
            let mut x_prev = 0.0_f64;
            let mut y_prev = 0.0_f64;
            for slot in voiced_body.iter_mut() {
                let x = *slot;
                if x == 0.0 && x_prev.abs() < 1e-12 && y_prev.abs() < 1e-12 {
                    x_prev = 0.0;
                    y_prev = 0.0;
                    continue;
                }
                let y = a_ap * x + x_prev - a_ap * y_prev;
                x_prev = x;
                y_prev = y;
                *slot = y;
            }
        }
    }

    if let Some(pc) = par_cons {
        for i in 0..n {
            voiced_body[i] += pc[i];
        }
    }

    // Step 3: Clean Klatt Output Reconstruction Filter
    run_klatt_output_lp_filter_in_place(voiced_body, sr_f);

    if principles.all_pass_phase {
        apply_all_pass_phase_rotator(
            voiced_body,
            (if voice == VoiceGender::Male {
                165.0
            } else {
                225.0
            }) * f0_scale,
            sr,
        );
    }

    // Step 4: Static Whole-Utterance Active-Voiced RMS Normalization
    let leveled_vowel_rms =
        apply_frame_rms_leveling(voiced_body, sr, scratch_a, scratch_b, Some(av_arr));

    if principles.unvoiced_post_mix && !consonants.is_empty() {
        let cons_mix = synthesize_consonant_track(
            consonants,
            n,
            sr,
            leveled_vowel_rms,
            principles.eddy_flutter,
            seed,
            Some(open_env),
            tract_tracks,
        );
        for i in 0..n {
            voiced_body[i] += cons_mix[i];
        }
    }

    if let Some(nf_db) = noise_floor_db.filter(|v| v.is_finite()) {
        let amb_warm = generate_studio_ambient_noise(n, sr, seed);
        let mut a_sq = 0.0;
        for &v in &amb_warm {
            a_sq += v * v;
        }
        let amb_rms = if a_sq > 1e-12 {
            (a_sq / (n as f64)).sqrt()
        } else {
            1.0
        };
        let effective_db = clamp(nf_db, -66.0, -20.0);
        let target_amb = leveled_vowel_rms * 10.0_f64.powf(effective_db / 20.0);
        let amb_gain = target_amb / amb_rms;
        for i in 0..n {
            voiced_body[i] += amb_warm[i] * amb_gain;
        }
    }

    // Step 4.8: Preserve high-crest click transients via local soft saturation so the 5 ms
    // lookahead limiter does not duck adjacent vowels around a 1 ms rarefaction impulse.
    for c in consonants {
        if c.transient_mode.as_deref() == Some("click") {
            if !c.start.is_finite() || !c.end.is_finite() {
                continue;
            }
            let c0 = (((c.start - 0.002).max(0.0) * sr_f).floor() as usize).min(n);
            let c1 = (((c.end + 0.010).max(0.0) * sr_f).ceil() as usize).min(n);
            if c0 >= c1 {
                continue;
            }
            let knee = 0.90_f64;
            let headroom = 0.044_f64; // caps smoothly below -0.5 dBFS ceiling (0.944)
            for slot in &mut voiced_body[c0..c1] {
                let a = slot.abs();
                if a > knee {
                    let excess = (a - knee) / 0.35;
                    *slot = slot.signum() * (knee + headroom * excess.tanh());
                }
            }
        }
    }

    // Step 5: O(N) monotonic-deque 5 ms lookahead safety peak limiter
    apply_lookahead_limiter(voiced_body, sr, scratch_a, scratch_b);
}
