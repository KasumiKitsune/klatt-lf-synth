//! Shared Singing Parameter Sanitizer (`sanitize`).
//!
//! Centralizes deterministic physical and musical bounds for ensemble mixing,
//! score compilation, and pitch-contour integration so extreme or non-finite
//! inputs cannot poison stereo mixes, trigger unbounded allocations, or lock
//! vocal F0 at the lower bound.

/// Minimum allowed part or double-track gain in dB (16-bit noise floor).
pub const GAIN_DB_MIN: f64 = -96.0;
/// Maximum allowed part or double-track gain in dB (~15.85x linear gain).
pub const GAIN_DB_MAX: f64 = 24.0;

/// Minimum allowed ensemble timing jitter/offset in milliseconds.
pub const TIMING_JITTER_MS_MIN: f64 = -500.0;
/// Maximum allowed ensemble timing jitter/offset in milliseconds.
pub const TIMING_JITTER_MS_MAX: f64 = 500.0;

/// Minimum allowed score transposition in semitones (-6 octaves).
pub const TRANSPOSE_SEMITONES_MIN: f64 = -72.0;
/// Maximum allowed score transposition in semitones (+6 octaves).
pub const TRANSPOSE_SEMITONES_MAX: f64 = 72.0;

/// Minimum musical singing MIDI target entering the pitch ODE (~34.65 Hz, C#1).
/// Slightly below the 36.0 Hz output floor (~MIDI 25.66) so valid low notes stay
/// bit-identical while extreme low MIDI notes (e.g. 0) avoid multi-octave dead zones.
pub const SINGING_MIDI_MIN: f64 = 25.0;
/// Maximum musical singing MIDI target entering the pitch ODE (~1567.98 Hz, G6).
/// Slightly above the 1480.0 Hz output ceiling (~MIDI 90.00) so valid high notes stay
/// bit-identical and upward overflow cleanly saturates at 1480.0 Hz without multi-octave dead zones.
pub const SINGING_MIDI_MAX: f64 = 91.0;

/// Clamp `v` into `[lo, hi]` with signed-infinity awareness:
/// - `+Inf` maps to `hi`
/// - `-Inf` and `NaN` map to `lo`
/// - Finite values are clamped normally into `[lo, hi]`
#[inline]
pub fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if v.is_nan() {
        lo
    } else if v.is_infinite() {
        if v.is_sign_positive() {
            hi
        } else {
            lo
        }
    } else if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Sanitize `gain_db` / `double_gain_db` into `[GAIN_DB_MIN, GAIN_DB_MAX]`.
/// Non-finite or missing values fall back to `default_db` (also clamped).
#[inline]
pub fn sanitize_gain_db(gain_db: Option<f64>, default_db: f64) -> f64 {
    let raw = gain_db.filter(|v| v.is_finite()).unwrap_or(default_db);
    clamp_f64(raw, GAIN_DB_MIN, GAIN_DB_MAX)
}

/// Sanitize ensemble `timing_jitter_ms` into `[TIMING_JITTER_MS_MIN, TIMING_JITTER_MS_MAX]`.
/// Non-finite or missing values fall back to `0.0`.
#[inline]
pub fn sanitize_timing_jitter_ms(timing_jitter_ms: Option<f64>) -> f64 {
    let raw = timing_jitter_ms.filter(|v| v.is_finite()).unwrap_or(0.0);
    clamp_f64(raw, TIMING_JITTER_MS_MIN, TIMING_JITTER_MS_MAX)
}

/// Maximum bounded sample padding needed across all ensemble parts for the
/// sanitized `[TIMING_JITTER_MS_MIN, TIMING_JITTER_MS_MAX]` timing range.
#[inline]
pub fn max_ensemble_shift_samples(sample_rate: u32) -> usize {
    let max_span_ms = TIMING_JITTER_MS_MAX - TIMING_JITTER_MS_MIN;
    ((max_span_ms * (sample_rate as f64)) / 1000.0).ceil() as usize
}

/// Sanitize `transpose_semitones` into `[TRANSPOSE_SEMITONES_MIN, TRANSPOSE_SEMITONES_MAX]`.
/// `NaN` or `None` falls back to `0.0`; `+Inf` / `-Inf` saturate to the upper / lower bound.
#[inline]
pub fn sanitize_transpose_semitones(transpose_semitones: Option<f64>) -> f64 {
    match transpose_semitones {
        Some(v) if !v.is_nan() => clamp_f64(v, TRANSPOSE_SEMITONES_MIN, TRANSPOSE_SEMITONES_MAX),
        _ => 0.0,
    }
}

/// Sanitize a single MIDI pitch target entering the pitch ODE.
/// Non-finite values (`NaN`, `±Inf`) are filtered out as `None` (rest);
/// finite values are clamped to `[SINGING_MIDI_MIN, SINGING_MIDI_MAX]`.
#[inline]
pub fn sanitize_midi_target(midi: f64) -> Option<f64> {
    if !midi.is_finite() {
        None
    } else {
        Some(clamp_f64(midi, SINGING_MIDI_MIN, SINGING_MIDI_MAX))
    }
}

/// Sanitize an optional MIDI pitch target entering the pitch ODE.
#[inline]
pub fn sanitize_midi_option(midi: Option<f64>) -> Option<f64> {
    midi.and_then(sanitize_midi_target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clamp_f64_handles_signed_infinities_and_nan() {
        assert_eq!(clamp_f64(f64::INFINITY, 36.0, 1480.0), 1480.0);
        assert_eq!(clamp_f64(f64::NEG_INFINITY, 36.0, 1480.0), 36.0);
        assert_eq!(clamp_f64(f64::NAN, 36.0, 1480.0), 36.0);
        assert_eq!(clamp_f64(440.0, 36.0, 1480.0), 440.0);
        assert_eq!(clamp_f64(10.0, 36.0, 1480.0), 36.0);
        assert_eq!(clamp_f64(5000.0, 36.0, 1480.0), 1480.0);
        // Reversed bounds still map +Inf -> hi, -Inf -> lo
        assert_eq!(clamp_f64(f64::INFINITY, 1480.0, 36.0), 1480.0);
        assert_eq!(clamp_f64(f64::NEG_INFINITY, 1480.0, 36.0), 36.0);
    }

    #[test]
    fn test_sanitize_gain_and_timing_and_transpose_and_midi() {
        assert_eq!(sanitize_gain_db(Some(7000.0), 0.0), GAIN_DB_MAX);
        assert_eq!(sanitize_gain_db(Some(-500.0), 0.0), GAIN_DB_MIN);
        assert_eq!(sanitize_gain_db(Some(f64::NAN), -5.5), -5.5);
        assert_eq!(sanitize_gain_db(Some(f64::INFINITY), -5.5), -5.5);
        assert_eq!(sanitize_gain_db(Some(-4.0), 0.0), -4.0);

        assert_eq!(sanitize_timing_jitter_ms(Some(1e12)), TIMING_JITTER_MS_MAX);
        assert_eq!(sanitize_timing_jitter_ms(Some(-1e12)), TIMING_JITTER_MS_MIN);
        assert_eq!(sanitize_timing_jitter_ms(Some(f64::NAN)), 0.0);
        assert_eq!(sanitize_timing_jitter_ms(Some(12.5)), 12.5);
        assert_eq!(max_ensemble_shift_samples(24000), 24000);

        assert_eq!(
            sanitize_transpose_semitones(Some(10000.0)),
            TRANSPOSE_SEMITONES_MAX
        );
        assert_eq!(
            sanitize_transpose_semitones(Some(-10000.0)),
            TRANSPOSE_SEMITONES_MIN
        );
        assert_eq!(
            sanitize_transpose_semitones(Some(f64::INFINITY)),
            TRANSPOSE_SEMITONES_MAX
        );
        assert_eq!(
            sanitize_transpose_semitones(Some(f64::NEG_INFINITY)),
            TRANSPOSE_SEMITONES_MIN
        );
        assert_eq!(sanitize_transpose_semitones(Some(f64::NAN)), 0.0);
        assert_eq!(sanitize_transpose_semitones(Some(2.0)), 2.0);

        assert_eq!(sanitize_midi_option(None), None);
        assert_eq!(sanitize_midi_option(Some(f64::NAN)), None);
        assert_eq!(sanitize_midi_option(Some(f64::INFINITY)), None);
        assert_eq!(sanitize_midi_option(Some(f64::NEG_INFINITY)), None);
        assert_eq!(sanitize_midi_option(Some(0.0)), Some(SINGING_MIDI_MIN));
        assert_eq!(sanitize_midi_option(Some(127.0)), Some(SINGING_MIDI_MAX));
        assert_eq!(sanitize_midi_option(Some(69.0)), Some(69.0));
    }
}
