//! Physical Source-Filter Singing Coupling Rules (`acoustics`).
//!
//! - Two-zone Cantor Digitalis / Sundberg `aggiustamento` (`2*F0` passaggio attraction +
//!   `F1 >= F0 + margin` open-jaw tracking + high-soprano `F2` co-tracking + male `copertura`)
//! - Monotonic formant separation guards (`F1 + 190 <= F2`, `F2 + 240 <= F3`, `F3 + 260 <= F4`)
//! - 3-formant Classical/Opera Singer's Formant Cluster (`F3 + F4 + F5`) & 8 vocal-tract styles
//! - Explicit-gender high-pitch harmonic-formant collision protection (`B1..B4` floors)
//! - Full-range `Rd [0.35, 3.0]` register & phonation engine (Chest / Mix / Head / Falsetto /
//!   Belt / Breathy / Fry) with `breathy_ah`, `tilt_db`, `creak`, `oq_override`, and phase-lagged
//!   vibrato AM/tilt/formant coupling.

use std::f64::consts::PI;

use klatt_types::VoiceGender;
use serde::{Deserialize, Serialize};

use crate::types::SingingStyle;

pub type SingingFormantQuad = [f64; 4];

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if !v.is_finite() {
        return a;
    }
    if v < a {
        a
    } else if v > b {
        b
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

/// Singing vocal register & phonation mode (parsed from `SingingNote::register`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingingRegister {
    #[default]
    Auto,
    Chest,
    Mix,
    Head,
    Falsetto,
    Belt,
    Breathy,
    Fry,
}

impl SingingRegister {
    pub fn parse_opt(raw: Option<&str>) -> Self {
        let Some(s) = raw else {
            return Self::Auto;
        };
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" | "modal" | "default" => Self::Auto,
            "chest" | "m1" | "full" => Self::Chest,
            "mix" | "mixed" | "voix_mixte" | "voix-mixte" => Self::Mix,
            "head" | "m2" | "head_voice" | "head-voice" => Self::Head,
            "falsetto" | "falset" | "light" => Self::Falsetto,
            "belt" | "belting" | "pressed" | "twang" => Self::Belt,
            "breathy" | "whisper" | "airy" | "soft" => Self::Breathy,
            "fry" | "vocal_fry" | "vocal-fry" | "creak" | "creaky" | "growl" => Self::Fry,
            _ => Self::Auto,
        }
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
    let f0_hz = clamp(opts.f0_hz, 36.0, 1480.0);
    let gender = opts.gender;
    let style = opts.style;
    let vib_signal = clamp(opts.vib_signal, -1.2, 1.2);

    // Protect rhotic vowels/offglides ('er_r' F3 ~1555–1710 Hz) from upward Singer's Formant pull
    let non_rhotic_w = clamp((f3 - 1950.0) / 380.0, 0.0, 1.0);

    // 1. Vocal-tract posture across all 8 singing styles
    match style {
        SingingStyle::Ballad => {
            f2 *= 0.985;
            f3 *= 1.0 - 0.014 * non_rhotic_w;
        }
        SingingStyle::BreathyBallad => {
            f1 *= 0.985;
            f2 *= 0.974;
            f3 *= 1.0 - 0.020 * non_rhotic_w;
        }
        SingingStyle::Classical => {
            f1 *= 0.955;
            f2 *= 0.945;
            // Male passaggio `copertura` (gentle lip/pharyngeal rounding on E4–A4)
            if gender == VoiceGender::Male && f0_hz > 300.0 {
                let cov = cos_smooth((f0_hz - 300.0) / 140.0);
                f2 *= 1.0 - 0.048 * cov;
            }
            let sf_f3 = if gender == VoiceGender::Male {
                2760.0
            } else {
                3040.0
            };
            let sf_f4 = if gender == VoiceGender::Male {
                3160.0
            } else {
                3480.0
            };
            let w3 = 0.38 * non_rhotic_w;
            let w4 = 0.44 * non_rhotic_w;
            f3 = f3 * (1.0 - w3) + sf_f3 * w3;
            f4 = f4 * (1.0 - w4) + sf_f4 * w4;
        }
        SingingStyle::Opera => {
            f1 *= 0.935;
            f2 *= 0.925;
            if gender == VoiceGender::Male && f0_hz > 285.0 {
                let cov = cos_smooth((f0_hz - 285.0) / 145.0);
                f2 *= 1.0 - 0.068 * cov;
            }
            let sf_f3 = if gender == VoiceGender::Male {
                2680.0
            } else {
                2980.0
            };
            let sf_f4 = if gender == VoiceGender::Male {
                3080.0
            } else {
                3420.0
            };
            let w3 = 0.48 * non_rhotic_w;
            let w4 = 0.54 * non_rhotic_w;
            f3 = f3 * (1.0 - w3) + sf_f3 * w3;
            f4 = f4 * (1.0 - w4) + sf_f4 * w4;
        }
        SingingStyle::Anime => {
            // Shorter, brighter pop/anime vocal-tract posture with crisp upper articulation
            f1 *= 1.022;
            f2 *= 1.038;
            f3 *= 1.0 + 0.030 * non_rhotic_w;
            f4 *= 1.032;
        }
        SingingStyle::RockBelt => {
            // Open jaw + epilaryngeal twang projection
            f1 *= 1.035;
            let twang_f3 = if gender == VoiceGender::Male {
                2880.0
            } else {
                3180.0
            };
            let twang_f4 = if gender == VoiceGender::Male {
                3320.0
            } else {
                3620.0
            };
            let w_tw = (0.20 + 0.16 * clamp((effort - 0.55) / 0.40, 0.0, 1.0)) * non_rhotic_w;
            f3 = f3 * (1.0 - w_tw) + twang_f3 * w_tw;
            f4 = f4 * (1.0 - w_tw * 0.9) + twang_f4 * (w_tw * 0.9);
        }
        SingingStyle::Choir => {
            // Blended, darker ensemble vowel posture without piercing solo ring
            f1 *= 0.945;
            f2 *= 0.940;
            f3 *= 1.0 - 0.025 * non_rhotic_w;
            f4 *= 0.975;
        }
        SingingStyle::Pop => {
            if gender == VoiceGender::Male && f0_hz > 265.0 {
                let pitch_drive = clamp((f0_hz - 265.0) / 155.0, 0.0, 1.0);
                let belt_drive = clamp((effort - 0.62) / 0.32, 0.0, 1.0);
                let ring_w = 0.12 * pitch_drive * belt_drive * non_rhotic_w;
                if ring_w > 0.002 {
                    f3 = f3 * (1.0 - ring_w) + 2840.0 * ring_w;
                    f4 = f4 * (1.0 - ring_w * 0.85) + 3290.0 * (ring_w * 0.85);
                }
            } else if gender == VoiceGender::Female && effort > 0.72 {
                let tw = 0.022 * clamp((effort - 0.72) / 0.28, 0.0, 1.0) * non_rhotic_w;
                f3 *= 1.0 + tw;
                f4 *= 1.0 + tw * 0.8;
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
    let mut f1_effort = clamp(f1 + effort_jaw_hz, 220.0, 980.0);

    // 3. Two-Zone Cantor Digitalis / Sundberg `aggiustamento`:
    //    Zone A: Passaggio `F1 ≈ 2*F0` gentle harmonic attraction (Henrich/Joliveau/Wolfe)
    //    Zone B: High-pitch `F1 >= F0 + margin` open-jaw resonance tracking + soprano `F2` co-tracking
    let mut f1_tuned = f1_effort;
    if opts.f1_tracking {
        let (male_margin, female_margin): (f64, f64) = match style {
            SingingStyle::Opera => (42.0, 48.0),
            SingingStyle::Classical => (38.0, 42.0),
            SingingStyle::RockBelt => (38.0, 42.0),
            SingingStyle::Choir => (32.0, 34.0),
            SingingStyle::Anime => (30.0, 34.0),
            _ => (35.0, 38.0),
        };

        // Zone A: Passaggio 2*F0 gentle attraction (only when 2*F0 is near existing F1)
        let two_f0 = 2.0 * f0_hz;
        let (z1_lo, z1_hi, z1_max_w) = if gender == VoiceGender::Male {
            (
                165.0,
                275.0,
                match style {
                    SingingStyle::Classical | SingingStyle::Opera => 0.24,
                    _ => 0.13,
                },
            )
        } else {
            (
                245.0,
                395.0,
                match style {
                    SingingStyle::Classical | SingingStyle::Opera => 0.26,
                    _ => 0.14,
                },
            )
        };
        if f0_hz > z1_lo
            && f0_hz < z1_hi
            && two_f0 > f1_effort - 110.0
            && two_f0 < f1_effort + 135.0
        {
            let env_lo = cos_smooth((f0_hz - z1_lo) / 35.0);
            let env_hi = 1.0 - cos_smooth((f0_hz - (z1_hi - 45.0)) / 45.0);
            let prox = 1.0 - clamp((two_f0 - f1_effort).abs() / 135.0, 0.0, 1.0);
            let w_2f0 = z1_max_w * env_lo * env_hi * prox;
            f1_effort = clamp(f1_effort + w_2f0 * (two_f0 - f1_effort), 220.0, 980.0);
            f1_tuned = f1_effort;
        }

        // Zone B: High-pitch F1 >= F0 + margin open-jaw tuning
        if gender == VoiceGender::Male {
            if f0_hz > 224.0 {
                let track_blend = cos_smooth((f0_hz - 224.0) / 34.0);
                let f1_floor = f0_hz + male_margin;
                let tracked = 940.0_f64.min(smooth_max_hz(f1_effort, f1_floor, 0.045));
                f1_tuned = f1_effort + track_blend * (tracked - f1_effort);
            }
        } else if f0_hz > 160.0 {
            let f1_floor = f0_hz + female_margin;
            f1_tuned = 1080.0_f64.min(smooth_max_hz(f1_effort, f1_floor, 0.032));
        }

        let jaw_lift = (f1_tuned - f1_effort).max(0.0);
        if jaw_lift > 4.0 {
            let denom = if gender == VoiceGender::Male {
                460.0
            } else {
                540.0
            };
            let w_jaw = clamp(jaw_lift / denom, 0.0, 0.68);
            let open_neutral_f2 = if gender == VoiceGender::Male {
                1285.0
            } else {
                1520.0
            };
            f2 += 0.44 * w_jaw * (open_neutral_f2 - f2);
        }

        // High-soprano F2 -> 2*F0 / open-vowel co-tracking so back vowels (/u, o/) open smoothly
        // instead of crashing into F1 on A5–C6+.
        if gender == VoiceGender::Female && f0_hz > 520.0 {
            let hi_w = cos_smooth((f0_hz - 520.0) / 260.0);
            let target_f2_floor = (f1_tuned + 280.0).max((2.0 * f0_hz).min(1820.0));
            if f2 < target_f2_floor {
                f2 += 0.58 * hi_w * (target_f2_floor - f2);
            }
        }
    }

    // 4. Subtle phase-decoupled pharyngeal vibrato linkage (reduced from 0.0042 to 0.0024 to avoid
    //    in-phase synthetic shimmer while keeping natural vocal-tract compliance)
    let vib_mul = 1.0 + 0.0024 * vib_signal;
    let f1_raw = clamp(f1_tuned * vib_mul, 200.0, 1100.0);
    let f2_raw = clamp(f2 * vib_mul, 580.0, 3450.0);
    let f3_raw = clamp(f3 * (1.0 + 0.0014 * vib_signal), 1420.0, 4450.0);
    let f4_raw = clamp(f4, 2800.0, 4950.0);

    // 5. Monotonic formant separation guards: eliminates high-soprano F1 > F2 inversion on /u, o/
    //    and F2/F3 cascade pole collision on front /i/ in Classical/Opera.
    let f1_out = f1_raw;
    let f2_out = clamp(f2_raw.max(f1_out + 190.0), 580.0, 3450.0);
    let f3_out = clamp(f3_raw.max(f2_out + 240.0), 1420.0, 4450.0);
    let f4_out = clamp(f4_raw.max(f3_out + 260.0), 2800.0, 4950.0);

    [f1_out, f2_out, f3_out, f4_out]
}

/// Safe F5 upper bound strictly below Nyquist (8000 Hz) and klatt-dsp's `0.442 * sr` cap (7072 Hz)
/// at the lowest supported sample rate (16 kHz).
const F5_NYQUIST_CEIL_HZ: f64 = 6800.0;

/// Optional 3rd-member Singer's Formant Cluster (`F5`, `BW5`) override for Classical/Opera/RockBelt.
pub fn compute_singing_f5_cluster(
    gender: VoiceGender,
    style: SingingStyle,
    inv_vt: f64,
    f4_hz: f64,
) -> Option<(f64, f64)> {
    let scale = clamp(inv_vt, 0.78, 1.25);
    let f4_safe = if f4_hz.is_finite() {
        f4_hz.max(2000.0)
    } else {
        3500.0
    };
    match style {
        SingingStyle::Classical => {
            let base = (if gender == VoiceGender::Male {
                3540.0
            } else {
                3880.0
            }) * scale;
            let min_gap = 310.0;
            let max_f5 = 5200.0_f64.max(f4_safe + min_gap).min(F5_NYQUIST_CEIL_HZ);
            let f5 = clamp(base.max(f4_safe + min_gap), 3350.0, max_f5);
            let bw5 = if gender == VoiceGender::Male {
                250.0
            } else {
                280.0
            };
            Some((f5, bw5))
        }
        SingingStyle::Opera => {
            let base = (if gender == VoiceGender::Male {
                3440.0
            } else {
                3780.0
            }) * scale;
            let min_gap = 280.0;
            let max_f5 = 5050.0_f64.max(f4_safe + min_gap).min(F5_NYQUIST_CEIL_HZ);
            let f5 = clamp(base.max(f4_safe + min_gap), 3280.0, max_f5);
            let bw5 = if gender == VoiceGender::Male {
                235.0
            } else {
                265.0
            };
            Some((f5, bw5))
        }
        SingingStyle::RockBelt => {
            let base = (if gender == VoiceGender::Male {
                3780.0
            } else {
                4160.0
            }) * scale;
            let min_gap = 340.0;
            let max_f5 = 5400.0_f64.max(f4_safe + min_gap).min(F5_NYQUIST_CEIL_HZ);
            let f5 = clamp(base.max(f4_safe + min_gap), 3550.0, max_f5);
            let bw5 = if gender == VoiceGender::Male {
                285.0
            } else {
                320.0
            };
            Some((f5, bw5))
        }
        _ => None,
    }
}

/// Explicit-gender singing bandwidths (fixes `FemaleBright` misclassification where `bw_base[0] = 68.4 <= 70.5`).
pub fn compute_singing_bandwidths(
    bw_base: [f64; 4],
    f0_hz: f64,
    gender: VoiceGender,
    f1_tracking: bool,
) -> [f64; 4] {
    compute_singing_bandwidths_for_style(bw_base, f0_hz, gender, SingingStyle::Pop, f1_tracking)
}

/// Style- and gender-aware singing bandwidths with high-F0 harmonic-spacing floors and
/// Classical/Opera Singer's Formant Cluster `B3/B4` shimmer control.
pub fn compute_singing_bandwidths_for_style(
    bw_base: [f64; 4],
    f0_hz: f64,
    gender: VoiceGender,
    style: SingingStyle,
    f1_tracking: bool,
) -> [f64; 4] {
    const BW_MIN: [f64; 4] = [25.0, 35.0, 50.0, 60.0];
    const BW_MAX: [f64; 4] = [1000.0, 1200.0, 1500.0, 2000.0];
    const BW_FALLBACK_MALE: [f64; 4] = [66.0, 90.0, 132.0, 195.0];
    const BW_FALLBACK_FEMALE: [f64; 4] = [72.0, 100.0, 148.0, 220.0];

    let f0 = clamp(f0_hz, 36.0, 1480.0);
    let fallback = if gender == VoiceGender::Male {
        BW_FALLBACK_MALE
    } else {
        BW_FALLBACK_FEMALE
    };
    let mut bws = [0.0_f64; 4];
    for i in 0..4 {
        let raw = bw_base[i];
        let v = if raw.is_finite() {
            raw
        } else if raw.is_infinite() && raw.is_sign_positive() {
            BW_MAX[i]
        } else if raw.is_infinite() && raw.is_sign_negative() {
            BW_MIN[i]
        } else {
            fallback[i]
        };
        bws[i] = clamp(v, BW_MIN[i], BW_MAX[i]);
    }

    // Gentle B3/B4 widening when Classical/Opera clusters F3+F4+F5 tightly so vibrato harmonics
    // do not ring brassily across a steep double-pole cliff.
    let (sf_b3_mul, sf_b4_mul) = match style {
        SingingStyle::Classical => (1.12, 1.10),
        SingingStyle::Opera => (1.16, 1.14),
        SingingStyle::Choir => (1.10, 1.08),
        SingingStyle::BreathyBallad => (1.08, 1.05),
        _ => (1.0, 1.0),
    };
    bws[2] = (bws[2] * sf_b3_mul).max(BW_MIN[2]);
    bws[3] = (bws[3] * sf_b4_mul).max(BW_MIN[3]);

    if !f1_tracking || f0 <= 215.0 {
        return [
            bws[0].max(BW_MIN[0]),
            bws[1].max(BW_MIN[1]),
            bws[2].max(BW_MIN[2]),
            bws[3].max(BW_MIN[3]),
        ];
    }

    if gender == VoiceGender::Male {
        let bw1_floor = (0.235 * f0 + 4.0).max(BW_MIN[0]);
        let bw2_floor = (0.305 * f0 + 18.0).max(BW_MIN[1]);
        let bw3_floor = (0.120 * f0 + 108.0).max(BW_MIN[2]);
        let bw4_floor = if f0 > 330.0 {
            0.10 * (f0 - 330.0) + 195.0
        } else {
            BW_MIN[3]
        };
        return [
            bws[0].max(bw1_floor),
            bws[1].max(bw2_floor),
            bws[2].max(bw3_floor),
            bws[3].max(bw4_floor),
        ];
    }

    // Female branch (applies identically to Female, FemaleWarm, and FemaleBright!)
    if f0 <= 235.0 {
        return [
            bws[0].max(BW_MIN[0]),
            bws[1].max(BW_MIN[1]),
            bws[2].max(BW_MIN[2]),
            bws[3].max(BW_MIN[3]),
        ];
    }
    let bw1_floor = (0.185 * f0 - 14.0).max(BW_MIN[0]);
    let bw2_floor = (0.130 * f0 - 6.0).max(BW_MIN[1]);
    let bw3_floor = if f0 > 460.0 {
        0.095 * (f0 - 460.0) + 152.0
    } else {
        BW_MIN[2]
    };
    let bw4_floor = if f0 > 520.0 {
        0.105 * (f0 - 520.0) + 215.0
    } else {
        BW_MIN[3]
    };
    [
        bws[0].max(bw1_floor),
        bws[1].max(bw2_floor),
        bws[2].max(bw3_floor),
        bws[3].max(bw4_floor),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingGlottalState {
    pub av: f64,
    pub rd: f64,
}

/// Full expressive singing glottal & spectral state mapping to all `klatt-dsp` physical controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingExpressionState {
    pub av: f64,
    pub rd: f64,
    pub tilt_db: f64,
    pub breathy_ah: f64,
    pub creak: f64,
    pub creak_irregularity: Option<f64>,
    pub subharmonic_mix: Option<f64>,
    pub oq_override: Option<f64>,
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
    let expr = compute_singing_expression(&SingingExpressionParams {
        f0_hz,
        f0_ref,
        dynamics,
        gender,
        base_rd,
        style,
        vib_signal,
        vib_lag_signal: vib_signal,
        rd_delta: 0.0,
        register: SingingRegister::Auto,
        breathiness: None,
        tension: None,
        growl: None,
    });
    SingingGlottalState {
        av: expr.av,
        rd: expr.rd,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SingingExpressionParams {
    pub f0_hz: f64,
    pub f0_ref: f64,
    pub dynamics: f64,
    pub gender: VoiceGender,
    pub base_rd: f64,
    pub style: SingingStyle,
    pub vib_signal: f64,
    /// Phase-lagged vibrato signal (~45° behind FM) used for organic AM & spectral-tilt coupling.
    pub vib_lag_signal: f64,
    pub rd_delta: f64,
    pub register: SingingRegister,
    /// Optional per-note breathiness `[0.0, 1.0]`.
    pub breathiness: Option<f64>,
    /// Optional per-note vocal tension `[-1.0, 1.0]` (`<0` relaxed/slack, `>0` pressed/belted).
    pub tension: Option<f64>,
    /// Optional per-note vocal fry / growl grit `[0.0, 1.0]`.
    pub growl: Option<f64>,
}

pub fn compute_singing_expression(p: &SingingExpressionParams) -> SingingExpressionState {
    let effort = clamp(p.dynamics, 0.08, 1.0);
    let f0_hz = clamp(p.f0_hz, 36.0, 1480.0);
    let vib = clamp(p.vib_signal, -1.2, 1.2);
    let vib_lag = clamp(p.vib_lag_signal, -1.2, 1.2);
    let tension = p.tension.map(|v| clamp(v, -1.0, 1.0)).unwrap_or(0.0);
    let user_breath = p.breathiness.map(|v| clamp(v, 0.0, 1.0));
    let user_growl = p.growl.map(|v| clamp(v, 0.0, 1.0)).unwrap_or(0.0);

    // Style baseline offsets: (rd_shift, tilt_db_shift, base_breathy_ah)
    let (style_rd_shift, style_tilt_db, style_breathy_base) = match p.style {
        SingingStyle::Pop => (0.0, -0.35, 0.015),
        SingingStyle::Ballad => (0.075, 0.95, 0.045),
        SingingStyle::Classical => (-0.035, 0.65, 0.0),
        SingingStyle::Opera => (-0.075, 0.90, 0.0),
        SingingStyle::Anime => (-0.045, -0.95, 0.010),
        SingingStyle::BreathyBallad => (0.32, 2.40, 0.145),
        SingingStyle::RockBelt => (-0.22, -1.45, 0.0),
        SingingStyle::Choir => (0.11, 1.85, 0.030),
    };

    let (mut av, mut rd, m_mix) = if p.gender == VoiceGender::Male {
        let mix_shift = cos_smooth((effort - 0.46) / 0.26);
        let high_belt_push = clamp((effort - 0.72) / 0.28, 0.0, 1.0);
        let style_pass_shift = match p.style {
            SingingStyle::RockBelt => 55.0,
            SingingStyle::Opera | SingingStyle::Classical => 22.0,
            SingingStyle::BreathyBallad => -32.0,
            _ => 0.0,
        };
        let pass_hz = 273.0 + 132.0 * mix_shift + 38.0 * high_belt_push + style_pass_shift;
        let pass_width = 18.0 + 18.0 * mix_shift;
        let m_mix = 1.0 / (1.0 + (-(f0_hz - pass_hz) / pass_width).exp());

        let upper_chest_relief = 0.095 * clamp((f0_hz - 235.0) / 165.0, 0.0, 1.0);
        let rd_m1 = clamp(
            p.base_rd + style_rd_shift + 0.28 * (0.72 - effort) + upper_chest_relief,
            0.46,
            1.45,
        );
        let rd_m2 = clamp(
            p.base_rd + style_rd_shift + 0.56 + 0.44 * (0.55 - effort),
            1.18,
            2.35,
        );

        let rd = (1.0 - m_mix) * rd_m1 + m_mix * rd_m2;

        let raw_av = 0.24 + 0.72 * effort.powf(0.88);
        let safe_ref = p.f0_ref.max(65.0);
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
        // Phase-lagged AM vibrato (~45° behind FM, 0.44 dB depth — organic, no synthetic tremolo)
        let vib_am = db_to_gain(0.44 * vib_lag);
        let av = clamp(
            raw_av * low_ref_comp * soft_head_atten * belt_bloom * vib_am,
            0.18,
            1.06,
        );
        (av, rd, m_mix)
    } else {
        // Female coupling
        let style_pass_shift = match p.style {
            SingingStyle::RockBelt => 85.0,
            SingingStyle::BreathyBallad => -45.0,
            _ => 0.0,
        };
        let pass_hz = 490.0 + 95.0 * (effort - 0.62) + style_pass_shift;
        let m_mix = 1.0 / (1.0 + (-(f0_hz - pass_hz) / 72.0).exp());

        let rd_m1 = clamp(
            p.base_rd + style_rd_shift + 0.32 * (0.70 - effort),
            0.48,
            1.62,
        );
        let rd_m2 = clamp(
            p.base_rd + style_rd_shift + 0.24 + 0.38 * (0.68 - effort),
            0.86,
            2.30,
        );
        let rd = (1.0 - m_mix) * rd_m1 + m_mix * rd_m2;

        let raw_av = 0.23 + 0.73 * effort.powf(0.90);
        let safe_ref = p.f0_ref.max(80.0);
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
        let vib_am = db_to_gain(0.46 * vib_lag);
        let av = clamp(
            raw_av * octave_comp * high_register_lift * vib_am,
            0.18,
            1.06,
        );
        (av, rd, m_mix)
    };

    // Apply register override on coordinated (Rd, tilt_db, breathy_ah, av, oq_override, creak)
    let reg_tilt_db: f64;
    let mut reg_breathy = 0.0;
    let mut oq_override: Option<f64> = None;
    let mut reg_creak: f64 = 0.0;

    match p.register {
        SingingRegister::Auto => {
            // Subtle natural breathiness on soft M2 head/falsetto notes
            reg_breathy = 0.055 * m_mix * clamp((0.62 - effort) / 0.42, 0.0, 1.0);
            reg_tilt_db = 1.15 * m_mix * clamp((0.68 - effort) / 0.45, 0.0, 1.0);
        }
        SingingRegister::Chest => {
            rd = clamp(rd - 0.18, 0.45, 1.18);
            reg_tilt_db = -0.75;
            av = clamp(av * 1.04, 0.20, 1.08);
        }
        SingingRegister::Mix => {
            rd = clamp(0.55 * rd + 0.45 * 1.08, 0.72, 1.42);
            reg_tilt_db = 0.35;
            reg_breathy = 0.025;
        }
        SingingRegister::Head => {
            rd = clamp(rd.max(1.38) + 0.22, 1.32, 2.25);
            reg_tilt_db = 2.20;
            reg_breathy = 0.075;
            oq_override = Some(clamp(0.68 + 0.10 * (1.0 - effort), 0.64, 0.80));
            av = clamp(av * 0.94, 0.18, 1.02);
        }
        SingingRegister::Falsetto => {
            rd = clamp(rd.max(1.78) + 0.38, 1.75, 2.75);
            reg_tilt_db = 4.20;
            reg_breathy = 0.165;
            oq_override = Some(clamp(0.76 + 0.10 * (1.0 - effort), 0.72, 0.88));
            av = clamp(av * 0.86, 0.16, 0.94);
        }
        SingingRegister::Belt => {
            rd = clamp(rd - 0.34, 0.42, 0.82);
            reg_tilt_db = -1.75;
            av = clamp(av * 1.08, 0.28, 1.10);
        }
        SingingRegister::Breathy => {
            rd = clamp(rd + 0.46, 1.25, 2.65);
            reg_tilt_db = 3.10;
            reg_breathy = 0.20;
            av = clamp(av * 0.88, 0.16, 0.96);
        }
        SingingRegister::Fry => {
            rd = clamp(rd - 0.14, 0.48, 1.25);
            reg_tilt_db = 0.85;
            reg_creak = 0.48;
            av = clamp(av * 0.88, 0.18, 0.95);
        }
    }

    // Apply per-note tension, expressive rd_delta, and gentler vibrato Rd/tilt coupling
    rd += -0.36 * tension + p.rd_delta - 0.024 * vib;
    rd = clamp(rd, 0.38, 2.90);

    // Phase-lagged spectral tilt vibrato (±0.50 dB) + tension tilt
    let vib_tilt_db = -0.50 * vib_lag;
    let tilt_db = clamp(
        style_tilt_db + reg_tilt_db - 2.1 * tension + vib_tilt_db,
        -4.0,
        10.0,
    );

    // Breathiness track (`breathy_ah` bypasses klatt-dsp modal `adduct_gate`!)
    let auto_breathy = style_breathy_base * clamp(1.15 - 0.55 * effort, 0.35, 1.15) + reg_breathy;
    let breathy_ah = match user_breath {
        Some(ub) => clamp(ub * 0.38 + reg_breathy * 0.4, 0.0, 0.48),
        None => clamp(auto_breathy, 0.0, 0.36),
    };

    // Vocal fry / rock growl subharmonic creak
    let creak = clamp(reg_creak.max(user_growl * 0.65), 0.0, 0.85);
    let (creak_irregularity, subharmonic_mix) = if creak > 0.02 {
        let irreg = clamp(0.24 + 0.42 * user_growl.max(reg_creak), 0.15, 0.75);
        let sub = clamp(0.45 + 0.45 * user_growl.max(reg_creak), 0.35, 0.92);
        (Some(irreg), Some(sub))
    } else {
        (None, None)
    };

    SingingExpressionState {
        av,
        rd,
        tilt_db,
        breathy_ah,
        creak,
        creak_irregularity,
        subharmonic_mix,
        oq_override,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f5_cluster_stays_above_f4_and_below_nyquist_under_high_inv_vt() {
        let styles = [
            (SingingStyle::Classical, 310.0),
            (SingingStyle::Opera, 280.0),
            (SingingStyle::RockBelt, 340.0),
        ];
        for (style, min_gap) in styles {
            for gender in [VoiceGender::Male, VoiceGender::Female] {
                for &f4_hz in &[3600.0, 4800.0, 5200.0, 5600.0] {
                    let (f5, bw5) = compute_singing_f5_cluster(gender, style, 1.0 / 0.78, f4_hz)
                        .expect("style should produce F5 cluster");
                    assert!(
                        f5 >= f4_hz + min_gap - 1e-9,
                        "style={style:?} gender={gender:?} f4={f4_hz}: f5={f5} < f4+min_gap"
                    );
                    assert!(
                        f5 < 7072.0,
                        "style={style:?} gender={gender:?} f4={f4_hz}: f5={f5} exceeds 16 kHz Nyquist margin"
                    );
                    assert!(bw5.is_finite() && bw5 > 0.0);
                }
            }
        }
    }

    #[test]
    fn singing_bandwidths_sanitize_invalid_bw_base_for_all_modes() {
        let malformed_cases = [
            [-50.0, 0.0, f64::NAN, 120.0],
            [f64::NEG_INFINITY, f64::INFINITY, -1.0, f64::NAN],
        ];
        for bw_base in malformed_cases {
            for gender in [VoiceGender::Male, VoiceGender::Female] {
                for style in [
                    SingingStyle::Pop,
                    SingingStyle::Classical,
                    SingingStyle::Opera,
                    SingingStyle::RockBelt,
                ] {
                    for f1_tracking in [false, true] {
                        for &f0 in &[80.0, 200.0, 225.0, 440.0, 880.0] {
                            let out = compute_singing_bandwidths_for_style(
                                bw_base,
                                f0,
                                gender,
                                style,
                                f1_tracking,
                            );
                            for (idx, bw) in out.iter().enumerate() {
                                assert!(
                                    bw.is_finite() && *bw > 0.0,
                                    "bw[{idx}]={bw} invalid for bw_base={bw_base:?}, gender={gender:?}, style={style:?}, f1_tracking={f1_tracking}, f0={f0}"
                                );
                            }
                        }
                    }
                }
            }
        }

        // Also verify public wrapper `compute_singing_bandwidths`
        let wrapped = compute_singing_bandwidths(
            [-50.0, 0.0, f64::NAN, 120.0],
            140.0,
            VoiceGender::Female,
            false,
        );
        assert!(wrapped.iter().all(|v| v.is_finite() && *v > 0.0));

        // Valid positive bandwidths remain unchanged when f1_tracking is disabled
        let valid = [68.4, 95.0, 140.0, 210.0];
        let unchanged = compute_singing_bandwidths_for_style(
            valid,
            180.0,
            VoiceGender::Female,
            SingingStyle::Pop,
            false,
        );
        assert_eq!(unchanged, valid);
    }
}
