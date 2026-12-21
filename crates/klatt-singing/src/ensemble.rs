//! Multi-Part Stereo Choir, Harmony & Auto-Double-Track (ADT) Engine (`ensemble`).
//!
//! Renders independent vocal parts through `crate::sing`, applies deterministic seed decorrelation,
//! sub-sample fractional timing offsets, cent-level pitch detuning, vocal-tract formant scaling
//! jitter (anti-comb-filtering), constant-power stereo panning, and transparent peak-safety
//! normalization.

use std::f64::consts::FRAC_PI_4;

use crate::sanitize::{
    max_ensemble_shift_samples, sanitize_gain_db, sanitize_timing_jitter_ms,
    sanitize_transpose_semitones,
};
use crate::types::{
    AutoDoubleTrackOptions, ChoirPart, EnsembleOptions, SingOptions, SingResult, SingingScoreInput,
    StereoSingResult, VocalScore,
};

const DEFAULT_SAMPLE_RATE: u32 = 24000;
const DEFAULT_BASE_SEED: u32 = 20250101;
const DEFAULT_NORM_TRIGGER: f64 = 0.96;
const DEFAULT_NORM_TARGET: f64 = 0.94;

/// Add a mono PCM buffer into stereo L/R `f64` accumulators with sub-sample fractional delay
/// (`delay_samples >= 0.0`) using linear interpolation and constant-power stereo gains.
fn mix_fractional_delayed(
    src: &[f32],
    delay_samples: f64,
    gain_l: f64,
    gain_r: f64,
    out_l: &mut [f64],
    out_r: &mut [f64],
) {
    if src.is_empty() {
        return;
    }
    let delay = delay_samples.max(0.0);
    let int_delay = delay.floor() as usize;
    let frac = delay - (int_delay as f64);

    if frac <= 1e-9 {
        let len = src.len().min(out_l.len().saturating_sub(int_delay));
        for i in 0..len {
            let s = src[i] as f64;
            if s.is_finite() {
                let dst = int_delay + i;
                out_l[dst] += s * gain_l;
                out_r[dst] += s * gain_r;
            }
        }
    } else {
        // Fractional delay y[k] = (1 - frac) * x[k - int_delay] + frac * x[k - int_delay - 1]
        let one_minus = 1.0 - frac;
        let max_k = (src.len() + 1).min(out_l.len().saturating_sub(int_delay));
        for k in 0..max_k {
            let x0 = if k < src.len() {
                let v = src[k] as f64;
                if v.is_finite() {
                    v
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let x_prev = if k > 0 && (k - 1) < src.len() {
                let v = src[k - 1] as f64;
                if v.is_finite() {
                    v
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let interp = one_minus * x0 + frac * x_prev;
            let dst = int_delay + k;
            out_l[dst] += interp * gain_l;
            out_r[dst] += interp * gain_r;
        }
    }
}

/// Synthesize and mix multiple vocal parts into a stereo choir/harmony mix.
///
/// Each `ChoirPart` is rendered independently via `crate::sing` with deterministic `seed_offset`,
/// `pitch_detune_cents`, `vt_scale_jitter` (anti-comb-filtering), fractional `timing_jitter_ms`,
/// linear `gain_db`, and constant-power stereo panning (`pan ∈ [-1.0, 1.0]`).
pub fn sing_ensemble(
    parts: &[ChoirPart],
    opts: Option<EnsembleOptions>,
) -> Result<StereoSingResult, String> {
    if parts.is_empty() {
        return Err("sing_ensemble requires at least one ChoirPart".to_string());
    }

    let opts = opts.unwrap_or_default();
    let sample_rate = opts
        .sample_rate
        .unwrap_or(DEFAULT_SAMPLE_RATE)
        .clamp(8000, 192000);
    let base_seed = opts.base_seed.unwrap_or(DEFAULT_BASE_SEED);
    let include_stems = opts.include_stems.unwrap_or(false);

    struct RenderedPart {
        result: SingResult,
        shift_samples: f64,
        gain_l: f64,
        gain_r: f64,
    }

    let mut rendered: Vec<RenderedPart> = Vec::with_capacity(parts.len());

    for (idx, part) in parts.iter().enumerate() {
        let mut part_score = part.score.clone();
        let mut part_opts = part.options.clone().unwrap_or_default();

        // Force unified sample rate across all stems in the stereo mix
        part_opts.sample_rate = Some(sample_rate);

        if let Some(voice) = part.voice {
            part_opts.voice = Some(voice);
        }
        if let Some(style) = part.style {
            part_opts.style = Some(style);
        }

        // Deterministic per-part seed (decorrelating jitter, breath noise & micro-variations)
        let seed_offset = part
            .seed_offset
            .unwrap_or_else(|| (idx as u32).wrapping_mul(7919));
        let resolved_seed = part_opts
            .seed
            .or(part_score.seed)
            .unwrap_or(base_seed)
            .wrapping_add(seed_offset);
        part_opts.seed = Some(resolved_seed);
        part_score.seed = Some(resolved_seed);

        // Apply cent-level pitch detune via fractional `transpose_semitones`
        if let Some(detune_cents) = part.pitch_detune_cents {
            if detune_cents.is_finite() && detune_cents.abs() > 1e-6 {
                let base_transpose = sanitize_transpose_semitones(
                    part_opts
                        .transpose_semitones
                        .or(part_score.transpose_semitones),
                );
                part_opts.transpose_semitones = Some(sanitize_transpose_semitones(Some(
                    base_transpose + detune_cents / 100.0,
                )));
            }
        }

        // Apply vocal-tract scale jitter (anti-comb-filtering) within engine safe bounds
        if let Some(vt_jitter) = part.vt_scale_jitter {
            if vt_jitter.is_finite() && vt_jitter.abs() > 1e-6 {
                let base_vt = part_opts
                    .vt_scale
                    .or(part_score.vt_scale)
                    .filter(|v| v.is_finite())
                    .unwrap_or(1.0);
                part_opts.vt_scale = Some((base_vt + vt_jitter).clamp(0.82, 1.18));
            }
        }

        let sing_res = crate::sing(&SingingScoreInput::Score(part_score), Some(&part_opts))?;

        let timing_ms = sanitize_timing_jitter_ms(part.timing_jitter_ms);
        let shift_samples = timing_ms * (sample_rate as f64) / 1000.0;

        let gain_db = sanitize_gain_db(part.gain_db, 0.0);
        let gain_lin = 10.0_f64.powf(gain_db / 20.0);

        // Constant-power panning: pan ∈ [-1.0, 1.0] -> theta = (pan + 1) * PI / 4
        let pan = part
            .pan
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(-1.0, 1.0);
        let theta = (pan + 1.0) * FRAC_PI_4;
        let gain_l = theta.cos() * gain_lin;
        let gain_r = theta.sin() * gain_lin;

        rendered.push(RenderedPart {
            result: sing_res,
            shift_samples,
            gain_l,
            gain_r,
        });
    }

    // Shift all parts together if any part has a negative timing offset so nothing is clipped at t=0.
    let min_shift = rendered
        .iter()
        .map(|p| p.shift_samples)
        .fold(0.0_f64, f64::min);
    let base_offset = if min_shift < 0.0 { -min_shift } else { 0.0 };

    let max_extra_samples = max_ensemble_shift_samples(sample_rate);
    let max_part_len = rendered
        .iter()
        .map(|p| p.result.pcm.len())
        .max()
        .unwrap_or(0);
    let max_total_samples = max_part_len.saturating_add(max_extra_samples);

    let total_samples = rendered
        .iter()
        .map(|p| {
            let eff_delay = (p.shift_samples + base_offset).clamp(0.0, max_extra_samples as f64);
            let extra = eff_delay.ceil() as usize;
            p.result.pcm.len().saturating_add(extra)
        })
        .max()
        .unwrap_or(0)
        .min(max_total_samples);

    let mut mix_l = vec![0.0_f64; total_samples];
    let mut mix_r = vec![0.0_f64; total_samples];

    for p in &rendered {
        let eff_delay = (p.shift_samples + base_offset).clamp(0.0, max_extra_samples as f64);
        mix_fractional_delayed(
            &p.result.pcm,
            eff_delay,
            p.gain_l,
            p.gain_r,
            &mut mix_l,
            &mut mix_r,
        );
    }

    // Compute stereo peak and apply transparent linear peak-safety normalization (zero THD).
    let mut peak = 0.0_f64;
    for i in 0..total_samples {
        let l = if mix_l[i].is_finite() { mix_l[i] } else { 0.0 };
        let r = if mix_r[i].is_finite() { mix_r[i] } else { 0.0 };
        mix_l[i] = l;
        mix_r[i] = r;
        let a = l.abs().max(r.abs());
        if a > peak {
            peak = a;
        }
    }

    let (trigger, target_peak) = match opts.normalize_peak {
        Some(custom) if custom.is_finite() => {
            let t = custom.clamp(0.05, 0.99);
            (t, t)
        }
        _ => (DEFAULT_NORM_TRIGGER, DEFAULT_NORM_TARGET),
    };

    let (norm_scale, hard_lim) = if peak > trigger && peak > 0.0 {
        (target_peak / peak, target_peak)
    } else {
        (1.0, trigger)
    };

    let mut pcm_left = Vec::with_capacity(total_samples);
    let mut pcm_right = Vec::with_capacity(total_samples);
    let mut interleaved_stereo = Vec::with_capacity(total_samples * 2);

    for i in 0..total_samples {
        let l = (mix_l[i] * norm_scale).clamp(-hard_lim, hard_lim) as f32;
        let r = (mix_r[i] * norm_scale).clamp(-hard_lim, hard_lim) as f32;
        let l_safe = if l.is_finite() { l } else { 0.0 };
        let r_safe = if r.is_finite() { r } else { 0.0 };
        pcm_left.push(l_safe);
        pcm_right.push(r_safe);
        interleaved_stereo.push(l_safe);
        interleaved_stereo.push(r_safe);
    }

    let stems = if include_stems {
        Some(rendered.into_iter().map(|p| p.result).collect())
    } else {
        None
    };

    let duration = (total_samples as f64) / (sample_rate as f64);

    Ok(StereoSingResult {
        pcm_left,
        pcm_right,
        interleaved_stereo,
        sample_rate,
        duration,
        stems,
    })
}

/// Generate a lush studio Auto-Double-Tracked (ADT) stereo vocal around a lead score.
///
/// Combines stereo panning spread, asymmetric sub-millisecond/millisecond Haas delays,
/// opposite-sign cent detuning, vocal-tract formant spread (`vt_scale_jitter`), and distinct
/// per-double seeds to eliminate phase-cancellation comb artifacts.
pub fn sing_auto_double_track(
    score: &VocalScore,
    base_opts: Option<SingOptions>,
    adt: Option<AutoDoubleTrackOptions>,
) -> Result<StereoSingResult, String> {
    let adt = adt.unwrap_or_default();
    let include_center_lead = adt.include_center_lead.unwrap_or(true);
    let copies = adt.copies.unwrap_or(2).min(12);
    let copies = if !include_center_lead && copies == 0 {
        2
    } else {
        copies
    };

    let spread_pan = adt
        .spread_pan
        .filter(|v| v.is_finite())
        .unwrap_or(0.65)
        .clamp(0.0, 1.0);
    let max_delay_ms = adt
        .max_delay_ms
        .filter(|v| v.is_finite())
        .unwrap_or(18.0)
        .clamp(0.0, 60.0);
    let detune_cents = adt
        .detune_cents
        .filter(|v| v.is_finite())
        .unwrap_or(9.0)
        .clamp(0.0, 50.0);
    let formant_spread = adt
        .formant_spread
        .filter(|v| v.is_finite())
        .unwrap_or(0.035)
        .clamp(0.0, 0.14);
    let double_gain_db = sanitize_gain_db(adt.double_gain_db, -5.5);

    let sample_rate = base_opts.as_ref().and_then(|o| o.sample_rate);
    let base_seed = base_opts
        .as_ref()
        .and_then(|o| o.seed)
        .or(score.seed)
        .unwrap_or(DEFAULT_BASE_SEED);

    let mut parts: Vec<ChoirPart> = Vec::with_capacity(copies + usize::from(include_center_lead));

    if include_center_lead {
        parts.push(ChoirPart {
            score: score.clone(),
            voice: None,
            style: None,
            gain_db: Some(0.0),
            pan: Some(0.0),
            timing_jitter_ms: Some(0.0),
            pitch_detune_cents: Some(0.0),
            vt_scale_jitter: Some(0.0),
            seed_offset: Some(0),
            options: base_opts.clone(),
        });
    }

    for i in 0..copies {
        // Symmetric stereo position t in [-1.0, +1.0]
        let t = if copies == 1 {
            1.0
        } else {
            -1.0 + 2.0 * (i as f64) / ((copies - 1) as f64)
        };
        let pan = t * spread_pan;

        // Asymmetric positive delay across doubles so L and R never share identical comb notches.
        let delay_frac = if copies == 1 {
            0.75
        } else {
            // Staggered non-uniform spread in [0.42, 1.0]
            let u = (i as f64) / ((copies - 1) as f64);
            0.42 + 0.58 * u
        };
        let delay_ms = max_delay_ms * delay_frac;

        // Opposite-sign detuning with subtle asymmetry so beats don't phase-lock
        let detune_sign = if i % 2 == 0 { -1.0 } else { 1.0 };
        let detune_mag = if copies <= 2 {
            if i == 0 {
                0.88
            } else {
                1.0
            }
        } else {
            0.55 + 0.45 * t.abs()
        };
        let pitch_detune = detune_sign * detune_cents * detune_mag;

        // Opposite formant shift across stereo field to prevent comb-filtering on identical vowels
        let vt_jitter = t * formant_spread;

        // Distinct deterministic seed per double
        let seed_offset = ((i as u32) + 1).wrapping_mul(104729);

        parts.push(ChoirPart {
            score: score.clone(),
            voice: None,
            style: None,
            gain_db: Some(double_gain_db),
            pan: Some(pan),
            timing_jitter_ms: Some(delay_ms),
            pitch_detune_cents: Some(pitch_detune),
            vt_scale_jitter: Some(vt_jitter),
            seed_offset: Some(seed_offset),
            options: base_opts.clone(),
        });
    }

    sing_ensemble(
        &parts,
        Some(EnsembleOptions {
            sample_rate,
            include_stems: Some(false),
            normalize_peak: None,
            base_seed: Some(base_seed),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SingingNote;
    use klatt_types::PhoneticsVoice;

    fn short_test_score(midi: f64, lyric: &str) -> VocalScore {
        VocalScore {
            bpm: Some(120.0),
            lang: Some("en".to_string()),
            voice: Some(PhoneticsVoice::FemaleBright),
            lead_silence_sec: Some(0.02),
            tail_silence_sec: Some(0.04),
            notes: vec![
                SingingNote::new(midi, 0.5, lyric),
                SingingNote::new(midi + 2.0, 0.5, "ah"),
            ],
            ..VocalScore::default()
        }
    }

    fn rms(samples: &[f32]) -> f64 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = samples.iter().map(|&x| (x as f64) * (x as f64)).sum();
        (sum / samples.len() as f64).sqrt()
    }

    fn pearson_corr(a: &[f32], b: &[f32]) -> f64 {
        let n = a.len().min(b.len());
        if n == 0 {
            return 0.0;
        }
        let mean_a = a[..n].iter().map(|&x| x as f64).sum::<f64>() / n as f64;
        let mean_b = b[..n].iter().map(|&x| x as f64).sum::<f64>() / n as f64;
        let mut num = 0.0;
        let mut da = 0.0;
        let mut db = 0.0;
        for i in 0..n {
            let xa = a[i] as f64 - mean_a;
            let xb = b[i] as f64 - mean_b;
            num += xa * xb;
            da += xa * xa;
            db += xb * xb;
        }
        let denom = (da * db).sqrt();
        if denom <= 1e-12 {
            0.0
        } else {
            num / denom
        }
    }

    #[test]
    fn test_ensemble_stereo_separation_and_stems() {
        let left_part = ChoirPart {
            score: short_test_score(60.0, "la"),
            pan: Some(-1.0), // hard left
            gain_db: Some(0.0),
            ..ChoirPart::default()
        };
        let res_left = sing_ensemble(
            &[left_part],
            Some(EnsembleOptions {
                sample_rate: Some(16000),
                include_stems: Some(true),
                ..EnsembleOptions::default()
            }),
        )
        .expect("hard-left ensemble should succeed");

        let rms_l = rms(&res_left.pcm_left);
        let rms_r = rms(&res_left.pcm_right);
        assert!(rms_l > 0.01, "expected audible left channel, got {rms_l}");
        assert!(
            rms_r < 1e-6,
            "expected silent right channel for pan=-1.0, got {rms_r}"
        );
        assert_eq!(
            res_left.interleaved_stereo.len(),
            res_left.pcm_left.len() * 2
        );
        assert_eq!(res_left.stems.as_ref().map(|s| s.len()), Some(1));

        // Verify interleaved layout matches pcm_left / pcm_right
        for i in 0..res_left.pcm_left.len() {
            assert_eq!(res_left.interleaved_stereo[2 * i], res_left.pcm_left[i]);
            assert_eq!(
                res_left.interleaved_stereo[2 * i + 1],
                res_left.pcm_right[i]
            );
        }
    }

    #[test]
    fn test_adt_decorrelation_safety_and_determinism() {
        let score = short_test_score(64.0, "la");
        let base_opts = SingOptions {
            sample_rate: Some(16000),
            seed: Some(4242),
            ..SingOptions::default()
        };
        let adt_opts = AutoDoubleTrackOptions {
            copies: Some(2),
            spread_pan: Some(0.8),
            max_delay_ms: Some(16.0),
            detune_cents: Some(10.0),
            formant_spread: Some(0.04),
            include_center_lead: Some(true),
            double_gain_db: Some(-4.0),
        };

        let r1 = sing_auto_double_track(&score, Some(base_opts.clone()), Some(adt_opts))
            .expect("ADT render 1 should succeed");
        let r2 = sing_auto_double_track(&score, Some(base_opts), Some(adt_opts))
            .expect("ADT render 2 should succeed");

        // Bit-exact determinism
        assert_eq!(r1.pcm_left, r2.pcm_left);
        assert_eq!(r1.pcm_right, r2.pcm_right);
        assert_eq!(r1.interleaved_stereo, r2.interleaved_stereo);

        // Zero NaN/Inf and zero clipping (<= 0.96)
        let peak_l = r1.pcm_left.iter().copied().fold(0.0_f32, |acc, x| {
            assert!(x.is_finite(), "NaN/Inf in pcm_left");
            acc.max(x.abs())
        });
        let peak_r = r1.pcm_right.iter().copied().fold(0.0_f32, |acc, x| {
            assert!(x.is_finite(), "NaN/Inf in pcm_right");
            acc.max(x.abs())
        });
        assert!(peak_l > 0.01 && peak_l <= 0.965, "peak_l={peak_l}");
        assert!(peak_r > 0.01 && peak_r <= 0.965, "peak_r={peak_r}");

        // L and R must be genuinely decorrelated (not identical mono copies!)
        let corr = pearson_corr(&r1.pcm_left, &r1.pcm_right);
        assert!(
            corr < 0.985,
            "ADT stereo channels should be decorrelated (got Pearson r={corr:.4})"
        );

        // Verify L - R side energy is substantial
        let side: Vec<f32> = r1
            .pcm_left
            .iter()
            .zip(r1.pcm_right.iter())
            .map(|(l, r)| l - r)
            .collect();
        assert!(
            rms(&side) > 0.005,
            "expected audible stereo side energy in ADT"
        );
    }

    #[test]
    fn test_ensemble_peak_safety_normalization_and_empty_error() {
        assert!(sing_ensemble(&[], None).is_err());

        // Stack 4 loud voices to trigger peak-safety normalization (<= 0.94 when > 0.96)
        let score = short_test_score(62.0, "la");
        let parts: Vec<ChoirPart> = (0..4)
            .map(|i| ChoirPart {
                score: score.clone(),
                gain_db: Some(6.0),
                pan: Some(-0.6 + 0.4 * (i as f64)),
                timing_jitter_ms: Some((i as f64) * 5.0 - 5.0), // includes negative shift test!
                pitch_detune_cents: Some((i as f64 - 1.5) * 6.0),
                vt_scale_jitter: Some((i as f64 - 1.5) * 0.02),
                seed_offset: Some((i as u32) * 997),
                ..ChoirPart::default()
            })
            .collect();

        let res = sing_ensemble(
            &parts,
            Some(EnsembleOptions {
                sample_rate: Some(16000),
                ..EnsembleOptions::default()
            }),
        )
        .expect("loud 4-part ensemble should normalize cleanly");

        let peak = res
            .interleaved_stereo
            .iter()
            .copied()
            .fold(0.0_f32, |acc, x| {
                assert!(x.is_finite());
                acc.max(x.abs())
            });
        assert!(
            (0.90..=0.941).contains(&peak),
            "expected peak normalized cleanly to ~0.94, got {peak}"
        );
    }

    #[test]
    fn test_ensemble_extreme_gain_db_preserves_healthy_part() {
        // Baseline DSP harness case 16: gain_db = 7000.0 on one part must not poison or erase
        // a healthy 0.0 dB part in the same stereo choir mix.
        let extreme_part = ChoirPart {
            score: short_test_score(60.0, "la"),
            gain_db: Some(7000.0),
            pan: Some(-1.0), // hard left
            ..ChoirPart::default()
        };
        let healthy_part = ChoirPart {
            score: short_test_score(64.0, "la"),
            gain_db: Some(0.0),
            pan: Some(1.0), // hard right
            ..ChoirPart::default()
        };

        let res = sing_ensemble(
            &[extreme_part, healthy_part],
            Some(EnsembleOptions {
                sample_rate: Some(16000),
                ..EnsembleOptions::default()
            }),
        )
        .expect("ensemble with extreme gain_db should succeed");

        assert!(
            res.interleaved_stereo.iter().all(|x| x.is_finite()),
            "all stereo samples must remain finite"
        );
        let rms_l = rms(&res.pcm_left);
        let rms_r = rms(&res.pcm_right);
        assert!(rms_l > 0.01, "expected audible left channel, got {rms_l}");
        assert!(
            rms_r > 0.002,
            "expected healthy 0.0 dB right channel to remain audible, got {rms_r}"
        );
    }

    #[test]
    fn test_ensemble_extreme_timing_jitter_is_bounded() {
        let sample_rate = 16000u32;
        let parts = vec![
            ChoirPart {
                score: short_test_score(60.0, "la"),
                timing_jitter_ms: Some(1e12),
                pan: Some(-0.5),
                ..ChoirPart::default()
            },
            ChoirPart {
                score: short_test_score(64.0, "la"),
                timing_jitter_ms: Some(-1e12),
                pan: Some(0.5),
                ..ChoirPart::default()
            },
        ];

        let res = sing_ensemble(
            &parts,
            Some(EnsembleOptions {
                sample_rate: Some(sample_rate),
                include_stems: Some(true),
                ..EnsembleOptions::default()
            }),
        )
        .expect("ensemble with extreme timing_jitter_ms should complete safely");

        let max_stem_len = res
            .stems
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.pcm.len())
            .max()
            .unwrap_or(0);
        let max_expected_len = max_stem_len + max_ensemble_shift_samples(sample_rate);
        assert!(
            res.pcm_left.len() <= max_expected_len,
            "buffer length {} exceeded bounded max {}",
            res.pcm_left.len(),
            max_expected_len
        );
        assert!(res.interleaved_stereo.iter().all(|x| x.is_finite()));
        assert!(rms(&res.pcm_left) > 0.01);
        assert!(rms(&res.pcm_right) > 0.01);
    }

    #[test]
    fn test_adt_extreme_double_gain_db_stays_finite_and_audible() {
        let score = short_test_score(64.0, "la");
        let base_opts = SingOptions {
            sample_rate: Some(16000),
            seed: Some(777),
            ..SingOptions::default()
        };
        let adt_opts = AutoDoubleTrackOptions {
            copies: Some(2),
            include_center_lead: Some(true),
            double_gain_db: Some(7000.0),
            ..AutoDoubleTrackOptions::default()
        };

        let res = sing_auto_double_track(&score, Some(base_opts), Some(adt_opts))
            .expect("ADT with extreme double_gain_db should succeed");
        assert!(res.interleaved_stereo.iter().all(|x| x.is_finite()));
        assert!(rms(&res.pcm_left) > 0.01);
        assert!(rms(&res.pcm_right) > 0.01);
    }
}
