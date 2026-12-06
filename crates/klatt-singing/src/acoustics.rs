//! Physical Source-Filter Singing Coupling Rules (`acoustics`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/acoustics.ts`:
//! - Cantor Digitalis / Sundberg smooth open-jaw F1–F0 resonance tuning (`F1 >= F0 + 38 Hz` female,
//!   low-chest male preservation + upper-passaggio open-jaw ramp)
//! - Classical Singer's Formant Cluster & Male Tenor Mix epilaryngeal ring
//! - High-pitch harmonic-formant collision protection (`B1/B2` floors)
//! - Henrich / Fant vocal-effort & M1/M2 passaggio `av` / `rd` co-variation

use std::f64::consts::PI;

use klatt_types::VoiceGender;
use serde::{Deserialize, Serialize};

use crate::types::SingingStyle;

pub type SingingFormantQuad = [f64; 4];

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
fn cos_smooth(u: f64) -> f64 {
    0.5 - 0.5 * (PI * clamp(u, 0.0, 1.0)).cos()
}

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

/// Overflow-safe smooth maximum `~ max(a, b)` with softness `k` (`Hz^-1`, typical `0.028`–`0.045`).
#[inline]
pub fn smooth_max_hz(a: f64, b: f64, k: f64) -> f64 {
    let m = if a > b { a } else { b };
    let d = (a - b).abs();
    let k_safe = if k > 1e-9 { k } else { 0.028 };
    if k_safe * d > 24.0 {
        m
    } else {
        m + (1.0 + (-k_safe * d).exp()).ln() / k_safe
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TuneSingingFormantsOptions {
    pub base_formants: [f64; 4],
    pub f0_hz: f64,
    pub dynamics: f64,
    pub gender: VoiceGender,
    pub style: SingingStyle,
    pub f1_tracking: bool,
    pub vib_signal: f64,
}

pub fn tune_singing_formants(opts: &TuneSingingFormantsOptions) -> [f64; 4] {
    let effort = clamp(opts.dynamics, 0.08, 1.0);
    let [mut f1, mut f2, mut f3, mut f4] = opts.base_formants;
    let f0_hz = opts.f0_hz;
    let gender = opts.gender;
    let style = opts.style;
    let vib_signal = opts.vib_signal;

    // Protect rhotic vowels/offglides ('er_r' F3 ~1555–1710 Hz) from upward Singer's Formant pull
    let non_rhotic_w = clamp((f3 - 1950.0) / 380.0, 0.0, 1.0);

    // 1. Style vocal-tract posture
    match style {
        SingingStyle::Ballad => {
            f2 *= 0.986;
            f3 *= 1.0 - 0.012 * non_rhotic_w;
        }
        SingingStyle::Classical => {
            f1 *= 0.955;
            f2 *= 0.945;
            let sf_f3 = if gender == VoiceGender::Male {
                2780.0
            } else {
                3060.0
            };
            let sf_f4 = if gender == VoiceGender::Male {
                3160.0
            } else {
                3490.0
            };
            let w3 = 0.38 * non_rhotic_w;
            let w4 = 0.44 * non_rhotic_w;
            f3 = f3 * (1.0 - w3) + sf_f3 * w3;
            f4 = f4 * (1.0 - w4) + sf_f4 * w4;
        }
        SingingStyle::Pop => {
            if gender == VoiceGender::Male && f0_hz > 265.0 {
                let pitch_drive = clamp((f0_hz - 265.0) / 155.0, 0.0, 1.0);
                let belt_drive = clamp((effort - 0.62) / 0.32, 0.0, 1.0);
                let ring_w = 0.11 * pitch_drive * belt_drive * non_rhotic_w;
                if ring_w > 0.002 {
                    f3 = f3 * (1.0 - ring_w) + 2840.0 * ring_w;
                    f4 = f4 * (1.0 - ring_w * 0.85) + 3290.0 * (ring_w * 0.85);
                }
            }
        }
    }

    // 2. Vocal-effort jaw opening
    let jaw_open_scale = if gender == VoiceGender::Male {
        clamp((f1 - 245.0) / 290.0, 0.22, 1.0)
    } else {
        1.0
    };
    let effort_jaw_hz = 105.0 * (effort - 0.65) * jaw_open_scale;
    let f1_effort = clamp(f1 + effort_jaw_hz, 220.0, 980.0);

    // 3. Cantor Digitalis / Sundberg F1–F0 Open-Jaw Resonance Tuning
    let mut f1_tuned = f1_effort;
    if opts.f1_tracking {
        if gender == VoiceGender::Male {
            if f0_hz > 224.0 {
                let track_blend = cos_smooth((f0_hz - 224.0) / 34.0);
                let f1_floor = f0_hz + 35.0;
                let tracked = 920.0_f64.min(smooth_max_hz(f1_effort, f1_floor, 0.045));
                f1_tuned = f1_effort + track_blend * (tracked - f1_effort);
            }
        } else if f0_hz > 160.0 {
            let f1_floor = f0_hz + 38.0;
            f1_tuned = 1065.0_f64.min(smooth_max_hz(f1_effort, f1_floor, 0.032));
        }

        let jaw_lift = (f1_tuned - f1_effort).max(0.0);
        if jaw_lift > 4.0 {
            let denom = if gender == VoiceGender::Male {
                460.0
            } else {
                560.0
            };
            let w_jaw = clamp(jaw_lift / denom, 0.0, 0.62);
            let open_neutral_f2 = if gender == VoiceGender::Male {
                1275.0
            } else {
                1485.0
            };
            f2 += 0.40 * w_jaw * (open_neutral_f2 - f2);
        }
    }

    // 4. Micro-pharyngeal vibrato linkage
    let vib_mul = 1.0 + 0.0042 * clamp(vib_signal, -1.2, 1.2);
    [
        clamp(f1_tuned * vib_mul, 200.0, 1100.0),
        clamp(f2 * vib_mul, 580.0, 3450.0),
        clamp(f3 * (1.0 + 0.0025 * vib_signal), 1420.0, 4400.0),
        clamp(f4, 2800.0, 4950.0),
    ]
}

pub fn compute_singing_bandwidths(bw_base: [f64; 4], f0_hz: f64, f1_tracking: bool) -> [f64; 4] {
    if !f1_tracking || f0_hz <= 215.0 {
        return bw_base;
    }
    let is_male_tract = bw_base[0] <= 70.5;
    if is_male_tract {
        let bw1_floor = 0.235 * f0_hz + 4.0;
        let bw2_floor = 0.305 * f0_hz + 18.0;
        let bw3_floor = 0.120 * f0_hz + 108.0;
        return [
            bw_base[0].max(bw1_floor),
            bw_base[1].max(bw2_floor),
            bw_base[2].max(bw3_floor),
            bw_base[3],
        ];
    }
    if f0_hz <= 235.0 {
        return bw_base;
    }
    let bw1_floor = 0.185 * f0_hz - 14.0;
    let bw2_floor = 0.130 * f0_hz - 6.0;
    [
        bw_base[0].max(bw1_floor),
        bw_base[1].max(bw2_floor),
        bw_base[2],
        bw_base[3],
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingGlottalState {
    pub av: f64,
    pub rd: f64,
}

pub fn compute_singing_glottal_params(
    f0_hz: f64,
    f0_ref: f64,
    dynamics: f64,
    gender: VoiceGender,
    base_rd: f64,
    style: SingingStyle,
    vib_signal: f64,
) -> SingingGlottalState {
    let effort = clamp(dynamics, 0.08, 1.0);
    let style_rd_shift = match style {
        SingingStyle::Ballad => 0.065,
        SingingStyle::Classical => -0.025,
        SingingStyle::Pop => 0.0,
    };

    if gender == VoiceGender::Male {
        let mix_shift = cos_smooth((effort - 0.46) / 0.26);
        let high_belt_push = clamp((effort - 0.72) / 0.28, 0.0, 1.0);
        let pass_hz = 273.0 + 132.0 * mix_shift + 38.0 * high_belt_push;
        let pass_width = 16.5 + 18.0 * mix_shift;
        let m_mix = 1.0 / (1.0 + (-(f0_hz - pass_hz) / pass_width).exp());

        let upper_chest_relief = 0.105 * clamp((f0_hz - 235.0) / 165.0, 0.0, 1.0);
        let rd_m1 = clamp(
            base_rd + style_rd_shift + 0.25 * (0.72 - effort) + upper_chest_relief,
            0.75,
            1.16,
        );
        let rd_m2 = clamp(
            base_rd + style_rd_shift + 0.49 + 0.36 * (0.52 - effort),
            1.22,
            1.57,
        );

        let mut rd = (1.0 - m_mix) * rd_m1 + m_mix * rd_m2;
        rd = clamp(rd - 0.038 * vib_signal, 0.70, 1.85);

        let raw_av = 0.24 + 0.72 * effort.powf(0.88);
        let safe_ref = f0_ref.max(65.0);
        let high_effort_release = cos_smooth((effort - 0.68) / 0.14);
        let low_ref_exp = if f0_hz > safe_ref {
            0.08 * (1.0 - 0.75 * mix_shift) * (1.0 - 0.90 * high_effort_release)
        } else {
            0.08 * (1.0 - 0.75 * mix_shift)
        };
        let low_ref_comp =
            clamp(safe_ref / f0_hz.max(safe_ref * 0.86), 0.72, 1.04).powf(low_ref_exp);
        let soft_head_atten = 1.0 - 0.10 * m_mix * clamp((0.58 - effort) / 0.32, 0.0, 1.0);
        let high_belt_lift = if effort > 0.76 && f0_hz > safe_ref * 1.15 {
            0.06 * cos_smooth((effort - 0.76) / 0.16)
                * clamp((f0_hz / safe_ref - 1.15) / 0.65, 0.0, 1.0)
        } else {
            0.0
        };
        let belt_bloom =
            1.0 + 0.05 * mix_shift * clamp((f0_hz - 270.0) / 150.0, 0.0, 1.0) + high_belt_lift;
        let vib_am = db_to_gain(0.62 * vib_signal);
        let av = clamp(
            raw_av * low_ref_comp * soft_head_atten * belt_bloom * vib_am,
            0.18,
            1.04,
        );
        return SingingGlottalState { av, rd };
    }

    // Female coupling
    let pass_base_hz = 490.0;
    let pass_hz = pass_base_hz + 95.0 * (effort - 0.62);
    let m_mix = 1.0 / (1.0 + (-(f0_hz - pass_hz) / 72.0).exp());

    let rd_m1 = clamp(base_rd + style_rd_shift + 0.30 * (0.70 - effort), 0.65, 1.38);
    let rd_m2 = clamp(
        base_rd + style_rd_shift + 0.15 + 0.30 * (0.70 - effort),
        0.88,
        1.52,
    );
    let mut rd = (1.0 - m_mix) * rd_m1 + m_mix * rd_m2;
    rd = clamp(rd - 0.044 * vib_signal, 0.60, 2.25);

    let raw_av = 0.23 + 0.73 * effort.powf(0.90);
    let safe_ref = f0_ref.max(80.0);
    let high_effort_release = cos_smooth((effort - 0.68) / 0.14);
    let octave_exp = if f0_hz > safe_ref {
        0.14 * (1.0 - 0.90 * high_effort_release)
    } else {
        0.14
    };
    let octave_comp = clamp(safe_ref / f0_hz.max(safe_ref * 0.88), 0.42, 1.03).powf(octave_exp);
    let high_register_lift = if effort > 0.76 && f0_hz > safe_ref * 1.15 {
        1.0 + 0.072
            * cos_smooth((effort - 0.76) / 0.16)
            * clamp((f0_hz / safe_ref - 1.15) / 0.75, 0.0, 1.0)
    } else {
        1.0
    };
    let vib_am = db_to_gain(0.66 * vib_signal);
    let av = clamp(raw_av * octave_comp * high_register_lift * vib_am, 0.18, 1.04);

    SingingGlottalState { av, rd }
}
