//! Continuous Automation Lanes, Analytic Variable Tempo Map & Deterministic Humanization (`automation`).
//!
//! Pure Rust, zero external dependencies.

use klatt_types::create_prng;
use serde::{Deserialize, Serialize};

use crate::types::{
    AutomationInterp, AutomationLane, HumanizeConfig, SingingNote, TempoCurve, TempoEvent,
};

#[inline]
fn clamp_safe(v: f64, lo: f64, hi: f64) -> f64 {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if !v.is_finite() {
        lo
    } else if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Evaluate a continuous `AutomationLane` at `(beat, sec)`.
///
/// Supports:
/// - Uniform dense grids (`values` + `dt_sec` + optional `start_sec`), linearly interpolated on `sec`.
/// - Sparse breakpoint `points` (matched on `sec` when points specify `sec`, else on `beat`) with
///   `Step`, `Linear`, or overshoot-free Fritsch-Carlson monotone `Cubic` Hermite interpolation.
pub fn eval_automation_lane(lane: &AutomationLane, beat: f64, sec: f64) -> Option<f64> {
    if let Some(ref vals) = lane.values {
        if !vals.is_empty() {
            let dt = lane
                .dt_sec
                .filter(|v| v.is_finite() && *v > 1e-6)
                .unwrap_or(0.010);
            let start = lane.start_sec.filter(|v| v.is_finite()).unwrap_or(0.0);
            if vals.len() == 1 || !sec.is_finite() || sec <= start {
                return vals.first().copied().filter(|v| v.is_finite());
            }
            let pos = (sec - start) / dt;
            let last_idx = vals.len() - 1;
            if pos >= last_idx as f64 {
                return vals[last_idx].is_finite().then_some(vals[last_idx]);
            }
            let i0 = (pos.floor() as usize).min(last_idx);
            let i1 = (i0 + 1).min(last_idx);
            let frac = clamp_safe(pos - (i0 as f64), 0.0, 1.0);
            let v0 = vals[i0];
            let v1 = vals[i1];
            return match (v0.is_finite(), v1.is_finite()) {
                (true, true) => Some(v0 + (v1 - v0) * frac),
                (true, false) => Some(v0),
                (false, true) => Some(v1),
                (false, false) => None,
            };
        }
    }

    if lane.points.is_empty() {
        return None;
    }

    // Determine whether points are authored in seconds or beats
    let use_sec = lane
        .points
        .iter()
        .any(|p| p.sec.is_some_and(|s| s.is_finite()))
        && !lane
            .points
            .iter()
            .any(|p| p.beat.is_some_and(|b| b.is_finite()) && p.sec.is_none());

    let query = if use_sec { sec } else { beat };
    if !query.is_finite() {
        return None;
    }

    let mut pts: Vec<(f64, f64, AutomationInterp)> = Vec::with_capacity(lane.points.len());
    for p in &lane.points {
        if !p.value.is_finite() {
            continue;
        }
        let x_opt = if use_sec {
            p.sec.filter(|v| v.is_finite())
        } else {
            p.beat
                .filter(|v| v.is_finite())
                .or_else(|| p.sec.filter(|v| v.is_finite()))
        };
        if let Some(x) = x_opt {
            pts.push((x, p.value, p.interp.unwrap_or(AutomationInterp::Linear)));
        }
    }
    if pts.is_empty() {
        return None;
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Coalesce identical x-coordinates (keep last value at duplicate x for step/discontinuity semantics)
    let mut uniq: Vec<(f64, f64, AutomationInterp)> = Vec::with_capacity(pts.len());
    for pt in pts {
        if let Some(last) = uniq.last_mut() {
            if (pt.0 - last.0).abs() <= 1e-12 {
                *last = pt;
                continue;
            }
        }
        uniq.push(pt);
    }

    let m = uniq.len();
    if m == 1 || query <= uniq[0].0 {
        return Some(uniq[0].1);
    }
    if query >= uniq[m - 1].0 {
        return Some(uniq[m - 1].1);
    }

    // Binary search for segment [idx, idx + 1] with uniq[idx].0 <= query <= uniq[idx + 1].0
    let pos = uniq.partition_point(|p| p.0 <= query);
    let idx = pos.saturating_sub(1).min(m - 2);
    let (x0, v0, interp) = uniq[idx];
    let (x1, v1, _) = uniq[idx + 1];
    let h = x1 - x0;
    if h <= 1e-12 {
        return Some(v1);
    }
    let u = clamp_safe((query - x0) / h, 0.0, 1.0);

    match interp {
        AutomationInterp::Step => Some(if u >= 1.0 { v1 } else { v0 }),
        AutomationInterp::Linear => Some(v0 + (v1 - v0) * u),
        AutomationInterp::Cubic => {
            // Fritsch-Carlson monotone cubic Hermite spline (C1 continuous, zero overshoot)
            let secant = |k: usize| -> f64 {
                let dx = (uniq[k + 1].0 - uniq[k].0).max(1e-12);
                (uniq[k + 1].1 - uniq[k].1) / dx
            };
            let tangent = |k: usize| -> f64 {
                if k == 0 {
                    secant(0)
                } else if k + 1 >= m {
                    secant(m - 2)
                } else {
                    let d_prev = secant(k - 1);
                    let d_next = secant(k);
                    if d_prev * d_next <= 0.0 {
                        0.0
                    } else {
                        let h_prev = (uniq[k].0 - uniq[k - 1].0).max(1e-12);
                        let h_next = (uniq[k + 1].0 - uniq[k].0).max(1e-12);
                        let w1 = 2.0 * h_next + h_prev;
                        let w2 = h_next + 2.0 * h_prev;
                        (w1 + w2) / (w1 / d_prev + w2 / d_next)
                    }
                }
            };
            let m0 = tangent(idx);
            let m1 = tangent(idx + 1);
            let u2 = u * u;
            let u3 = u2 * u;
            let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
            let h10 = u3 - 2.0 * u2 + u;
            let h01 = -2.0 * u3 + 3.0 * u2;
            let h11 = u3 - u2;
            let val = h00 * v0 + h10 * h * m0 + h01 * v1 + h11 * h * m1;
            let lo = v0.min(v1);
            let hi = v0.max(v1);
            Some(clamp_safe(val, lo, hi))
        }
    }
}

/// Evaluate an `AutomationLane` and clamp the resulting finite value to `[lo, hi]`.
#[inline]
pub fn eval_automation_lane_clamped(
    lane: &AutomationLane,
    beat: f64,
    sec: f64,
    lo: f64,
    hi: f64,
) -> Option<f64> {
    eval_automation_lane(lane, beat, sec).map(|v| clamp_safe(v, lo, hi))
}

#[derive(Debug, Clone, Copy)]
struct TempoSegment {
    beat_start: f64,
    beat_end: f64,
    sec_start: f64,
    sec_end: f64,
    bpm_start: f64,
    bpm_end: f64,
    linear: bool,
}

/// Analytic variable tempo map supporting `TempoCurve::Step` and exact closed-form
/// `TempoCurve::Linear` ritardando / accelerando ramps.
#[derive(Debug, Clone)]
pub struct TempoMapResolver {
    base_bpm: f64,
    segments: Vec<TempoSegment>,
    tail_beat: f64,
    tail_sec: f64,
    tail_bpm: f64,
}

impl TempoMapResolver {
    /// Create a constant-tempo resolver at `base_bpm`.
    pub fn constant(base_bpm: f64) -> Self {
        let bpm = clamp_safe(base_bpm, 20.0, 360.0);
        Self {
            base_bpm: bpm,
            segments: Vec::new(),
            tail_beat: 0.0,
            tail_sec: 0.0,
            tail_bpm: bpm,
        }
    }

    /// Build a resolver from `base_bpm` and optional `TempoEvent`s.
    ///
    /// Convention: each event's `curve` governs the span `[event[k].beat, event[k+1].beat]`:
    /// - `TempoCurve::Step`: constant `event[k].bpm` across `[b0, b1)`.
    /// - `TempoCurve::Linear`: linear BPM ramp from `event[k].bpm` to `event[k+1].bpm`,
    ///   with exact analytic duration `Δt = 60 * Δb * ln(bpm2 / bpm1) / (bpm2 - bpm1)`.
    pub fn new(base_bpm: f64, events: Option<&[TempoEvent]>) -> Self {
        let base = clamp_safe(base_bpm, 20.0, 360.0);
        let Some(raw_events) = events else {
            return Self::constant(base);
        };
        let mut cleaned: Vec<TempoEvent> = raw_events
            .iter()
            .filter(|e| e.beat.is_finite() && e.bpm.is_finite() && e.bpm > 0.0)
            .map(|e| TempoEvent {
                beat: e.beat.max(0.0),
                bpm: clamp_safe(e.bpm, 20.0, 360.0),
                curve: e.curve,
            })
            .collect();
        if cleaned.is_empty() {
            return Self::constant(base);
        }

        // Stable sort by beat so later events at the same beat win
        cleaned.sort_by(|a, b| a.beat.total_cmp(&b.beat));

        let mut merged: Vec<TempoEvent> = Vec::with_capacity(cleaned.len() + 1);
        for ev in cleaned {
            if let Some(last) = merged.last_mut() {
                if (ev.beat - last.beat).abs() <= 1e-9 {
                    *last = ev;
                    continue;
                }
            }
            merged.push(ev);
        }

        if merged[0].beat > 1e-9 {
            merged.insert(
                0,
                TempoEvent {
                    beat: 0.0,
                    bpm: base,
                    curve: TempoCurve::Step,
                },
            );
        }

        let mut segments: Vec<TempoSegment> = Vec::with_capacity(merged.len().saturating_sub(1));
        let mut cur_sec = 0.0_f64;

        for w in merged.windows(2) {
            let e0 = w[0];
            let e1 = w[1];
            let db = (e1.beat - e0.beat).max(0.0);
            let linear = e0.curve == TempoCurve::Linear && (e1.bpm - e0.bpm).abs() > 1e-6;
            let dt = if db <= 1e-12 {
                0.0
            } else if linear {
                60.0 * db * (e1.bpm / e0.bpm).ln() / (e1.bpm - e0.bpm)
            } else {
                60.0 * db / e0.bpm
            };
            let next_sec = cur_sec + dt;
            segments.push(TempoSegment {
                beat_start: e0.beat,
                beat_end: e1.beat,
                sec_start: cur_sec,
                sec_end: next_sec,
                bpm_start: e0.bpm,
                bpm_end: if linear { e1.bpm } else { e0.bpm },
                linear,
            });
            cur_sec = next_sec;
        }

        let last = *merged.last().unwrap();
        Self {
            base_bpm: merged[0].bpm,
            segments,
            tail_beat: last.beat,
            tail_sec: cur_sec,
            tail_bpm: last.bpm,
        }
    }

    #[inline]
    pub fn is_constant(&self) -> bool {
        self.segments.is_empty()
    }

    #[inline]
    pub fn base_bpm(&self) -> f64 {
        self.base_bpm
    }

    /// Instantaneous BPM at musical `beat`.
    pub fn bpm_at_beat(&self, beat: f64) -> f64 {
        if !beat.is_finite() || beat <= 0.0 || self.segments.is_empty() {
            return if beat >= self.tail_beat {
                self.tail_bpm
            } else {
                self.base_bpm
            };
        }
        if beat >= self.tail_beat {
            return self.tail_bpm;
        }
        let idx = self
            .segments
            .partition_point(|s| s.beat_end <= beat)
            .min(self.segments.len() - 1);
        let seg = &self.segments[idx];
        if seg.linear {
            let span = (seg.beat_end - seg.beat_start).max(1e-12);
            let u = clamp_safe((beat - seg.beat_start) / span, 0.0, 1.0);
            seg.bpm_start + (seg.bpm_end - seg.bpm_start) * u
        } else {
            seg.bpm_start
        }
    }

    /// Convert musical `beat` (relative to score beat 0.0) into elapsed seconds (analytic).
    pub fn beat_to_sec(&self, beat: f64) -> f64 {
        if !beat.is_finite() {
            return 0.0;
        }
        if beat <= 0.0 {
            return 60.0 * beat / self.base_bpm;
        }
        if self.segments.is_empty() || beat >= self.tail_beat {
            return self.tail_sec + 60.0 * (beat - self.tail_beat) / self.tail_bpm;
        }
        let idx = self
            .segments
            .partition_point(|s| s.beat_end <= beat)
            .min(self.segments.len() - 1);
        let seg = &self.segments[idx];
        let db = beat - seg.beat_start;
        if db <= 0.0 {
            return seg.sec_start;
        }
        if seg.linear {
            let span = (seg.beat_end - seg.beat_start).max(1e-12);
            let slope = (seg.bpm_end - seg.bpm_start) / span;
            let bpm_at_b = seg.bpm_start + slope * db;
            if (bpm_at_b - seg.bpm_start).abs() > 1e-6 {
                seg.sec_start + 60.0 * (bpm_at_b / seg.bpm_start).ln() / slope
            } else {
                seg.sec_start + 60.0 * db / seg.bpm_start
            }
        } else {
            seg.sec_start + 60.0 * db / seg.bpm_start
        }
    }

    /// Inverse mapping: convert elapsed seconds (relative to beat 0.0) back into musical beat.
    pub fn sec_to_beat(&self, sec: f64) -> f64 {
        if !sec.is_finite() {
            return 0.0;
        }
        if sec <= 0.0 {
            return sec * self.base_bpm / 60.0;
        }
        if self.segments.is_empty() || sec >= self.tail_sec {
            return self.tail_beat + (sec - self.tail_sec) * self.tail_bpm / 60.0;
        }
        let idx = self
            .segments
            .partition_point(|s| s.sec_end <= sec)
            .min(self.segments.len() - 1);
        let seg = &self.segments[idx];
        let dt = sec - seg.sec_start;
        if dt <= 0.0 {
            return seg.beat_start;
        }
        if seg.linear {
            let span = (seg.beat_end - seg.beat_start).max(1e-12);
            let slope = (seg.bpm_end - seg.bpm_start) / span;
            if slope.abs() > 1e-9 {
                let db = (seg.bpm_start / slope) * (slope * dt / 60.0).exp_m1();
                seg.beat_start + clamp_safe(db, 0.0, span)
            } else {
                seg.beat_start + dt * seg.bpm_start / 60.0
            }
        } else {
            seg.beat_start + dt * seg.bpm_start / 60.0
        }
    }

    /// Generate MIDI Set-Tempo (`FF 51`) events `(beat, microseconds_per_quarter)` over
    /// `[0.0, total_beats]` whose piecewise-constant durations match this resolver's exact
    /// analytic [`Self::beat_to_sec`] integral (including `TempoCurve::Linear` `@rit`/`@accel` ramps).
    ///
    /// - Constant-tempo (`TempoCurve::Step`) spans emit a single event at the segment start.
    /// - Linear ramps (`TempoCurve::Linear`) subdivide at `steps_per_beat` (clamped `>= 1`) using
    ///   exact integral-averaged microseconds per quarter-note `round(1e6 * (beat_to_sec(b1) - beat_to_sec(b0)) / (b1 - b0))`,
    ///   locking external FluidSynth / DAW MIDI tracks to `0.0 ms` drift against vocal synthesis.
    pub fn to_midi_tempo_events(&self, total_beats: f64, steps_per_beat: u32) -> Vec<(f64, u32)> {
        let bpm_to_us = |bpm: f64| -> u32 {
            (60_000_000.0 / clamp_safe(bpm, 20.0, 360.0))
                .round()
                .clamp(166_667.0, 3_000_000.0) as u32
        };

        let end_beat = if total_beats.is_finite() && total_beats > 0.0 {
            total_beats
        } else {
            0.0
        };
        if self.segments.is_empty() || end_beat <= 0.0 {
            return vec![(0.0, bpm_to_us(self.base_bpm))];
        }

        let spb = steps_per_beat.max(1) as f64;
        let mut out: Vec<(f64, u32)> = Vec::new();
        let push_event = |out: &mut Vec<(f64, u32)>, beat: f64, us: u32| {
            if let Some(last) = out.last_mut() {
                if (beat - last.0).abs() <= 1e-9 {
                    last.1 = us;
                    return;
                }
                if last.1 == us {
                    return;
                }
            }
            out.push((beat, us));
        };

        for seg in &self.segments {
            if seg.beat_start >= end_beat - 1e-12 {
                break;
            }
            let seg_hi = seg.beat_end.min(end_beat);
            let span = seg_hi - seg.beat_start;
            if span <= 1e-12 {
                continue;
            }
            if !seg.linear {
                push_event(&mut out, seg.beat_start, bpm_to_us(seg.bpm_start));
            } else {
                let n_steps = ((span * spb).ceil() as usize).max(1);
                let db = span / (n_steps as f64);
                for k in 0..n_steps {
                    let b0 = seg.beat_start + (k as f64) * db;
                    let b1 = if k + 1 == n_steps {
                        seg_hi
                    } else {
                        seg.beat_start + ((k + 1) as f64) * db
                    };
                    let dt = (self.beat_to_sec(b1) - self.beat_to_sec(b0)).max(0.0);
                    let sub_db = (b1 - b0).max(1e-12);
                    let us = ((dt / sub_db) * 1_000_000.0)
                        .round()
                        .clamp(166_667.0, 3_000_000.0) as u32;
                    push_event(&mut out, b0, us);
                }
            }
        }

        if self.tail_beat <= end_beat + 1e-9 {
            push_event(
                &mut out,
                self.tail_beat.min(end_beat),
                bpm_to_us(self.tail_bpm),
            );
        }
        if out.is_empty() {
            out.push((0.0, bpm_to_us(self.base_bpm)));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanizedNoteDelta {
    pub timing_shift_sec: f64,
    pub pitch_drift_cents: f64,
    pub dynamics_mul: f64,
    pub inject_pre_breath: bool,
}

impl Default for HumanizedNoteDelta {
    fn default() -> Self {
        Self {
            timing_shift_sec: 0.0,
            pitch_drift_cents: 0.0,
            dynamics_mul: 1.0,
            inject_pre_breath: false,
        }
    }
}

/// Deterministic rhythmic swing + timing/pitch/dynamics humanization deltas for a score.
///
/// Uses `klatt_types::create_prng` so identical `(score, config, seed)` inputs are bit-identical.
pub fn compute_humanize_deltas(
    notes: &[SingingNote],
    beat_starts: &[f64],
    config: &HumanizeConfig,
    seed: u32,
) -> Vec<HumanizedNoteDelta> {
    compute_humanize_deltas_with_tempo(notes, beat_starts, config, seed, None)
}

/// Tempo-aware variant of `compute_humanize_deltas` converting swing beat offsets accurately
/// through `TempoMapResolver` when available.
pub fn compute_humanize_deltas_with_tempo(
    notes: &[SingingNote],
    beat_starts: &[f64],
    config: &HumanizeConfig,
    seed: u32,
    tempo: Option<&TempoMapResolver>,
) -> Vec<HumanizedNoteDelta> {
    let n = notes.len();
    let mut out = vec![HumanizedNoteDelta::default(); n];
    if n == 0 {
        return out;
    }

    let swing_ratio = clamp_safe(config.swing_ratio.unwrap_or(0.5), 0.5, 0.75);
    let swing_grid = clamp_safe(config.swing_grid_beats.unwrap_or(0.5), 0.125, 2.0);
    let jitter_sec_max = clamp_safe(config.timing_jitter_ms.unwrap_or(0.0), 0.0, 45.0) * 0.001;
    let drift_cents_max = clamp_safe(config.pitch_drift_cents.unwrap_or(0.0), 0.0, 40.0);
    let dyn_jitter_max = clamp_safe(config.dynamics_jitter.unwrap_or(0.0), 0.0, 0.35);
    let breath_prob = clamp_safe(config.onset_breath_prob.unwrap_or(0.0), 0.0, 1.0);

    let mut rand = create_prng(seed ^ 0x4855_4d41);
    macro_rules! next_bell {
        ($r:expr) => {{
            // Bounded 3-sample Irwin-Hall bell in [-1.0, 1.0]
            let u = $r.next_f64() + $r.next_f64() + $r.next_f64();
            (u - 1.5) / 1.5
        }};
    }

    let mut pitch_walk = 0.0_f64;
    let mut prev_was_rest = true;

    for i in 0..n {
        let nt = &notes[i];
        let b_start = beat_starts.get(i).copied().unwrap_or(i as f64);
        let is_rest = nt.pitch.is_none()
            || nt.lyric.as_deref().is_some_and(|l| {
                matches!(l.trim().to_ascii_lowercase().as_str(), "r" | "rest" | "sil")
            });

        if is_rest {
            let can_inject_breath =
                breath_prob > 0.0 && nt.breath.is_none() && rand.next_f64() < breath_prob;
            out[i] = HumanizedNoteDelta {
                timing_shift_sec: 0.0,
                pitch_drift_cents: 0.0,
                dynamics_mul: 1.0,
                inject_pre_breath: can_inject_breath,
            };
            prev_was_rest = true;
            continue;
        }

        // 1. Swing offset for off-beat notes aligned to `swing_grid`
        let mut swing_shift_sec = 0.0_f64;
        if (swing_ratio - 0.5).abs() > 1e-4 {
            let pair_beats = 2.0 * swing_grid;
            let phase = (b_start.rem_euclid(pair_beats)) / pair_beats;
            if (phase - 0.5).abs() < 0.08 {
                let delta_beats = (swing_ratio - 0.5) * pair_beats;
                swing_shift_sec = if let Some(tm) = tempo {
                    tm.beat_to_sec(b_start + delta_beats) - tm.beat_to_sec(b_start)
                } else {
                    let est_spb = match (nt.duration_sec, nt.beats) {
                        (Some(ds), Some(bs)) if ds.is_finite() && bs.is_finite() && bs > 1e-4 => {
                            clamp_safe(ds / bs, 0.15, 3.0)
                        }
                        _ => 0.6,
                    };
                    delta_beats * est_spb
                };
            }
        }

        // 2. Micro-timing jitter (skip shifting beat 0 backward)
        let timing_jitter = if jitter_sec_max > 0.0 {
            let raw = next_bell!(rand) * jitter_sec_max;
            if i == 0 {
                raw.max(0.0)
            } else {
                raw
            }
        } else {
            0.0
        };

        // 3. Correlated pitch drift walk (organic human intonation drift across phrase)
        let pitch_drift = if drift_cents_max > 0.0 {
            let step = next_bell!(rand) * drift_cents_max;
            pitch_walk = if prev_was_rest {
                0.55 * step
            } else {
                clamp_safe(
                    0.65 * pitch_walk + 0.35 * step,
                    -drift_cents_max,
                    drift_cents_max,
                )
            };
            pitch_walk
        } else {
            0.0
        };

        // 4. Dynamics multiplier
        let dyn_mul = if dyn_jitter_max > 0.0 {
            clamp_safe(1.0 + next_bell!(rand) * dyn_jitter_max, 0.65, 1.35)
        } else {
            1.0
        };

        // 5. Phrase-onset breath flag when preceded by silence/rest
        let inject_breath = prev_was_rest && breath_prob > 0.0 && rand.next_f64() < breath_prob;

        out[i] = HumanizedNoteDelta {
            timing_shift_sec: swing_shift_sec + timing_jitter,
            pitch_drift_cents: pitch_drift,
            dynamics_mul: dyn_mul,
            inject_pre_breath: inject_breath,
        };
        prev_was_rest = false;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AutomationPoint;

    #[test]
    fn test_tempo_map_analytic_linear_ritardando_and_roundtrip() {
        // 120 BPM for beats 0..4 (2.0s), then linear ritardando 120->80 over beats 4..8,
        // then steady 80 BPM for beats 8..12 (3.0s).
        let events = [
            TempoEvent {
                beat: 4.0,
                bpm: 120.0,
                curve: TempoCurve::Linear,
            },
            TempoEvent {
                beat: 8.0,
                bpm: 80.0,
                curve: TempoCurve::Step,
            },
        ];
        let tm = TempoMapResolver::new(120.0, Some(&events));

        assert!((tm.beat_to_sec(0.0) - 0.0).abs() < 1e-12);
        assert!((tm.beat_to_sec(4.0) - 2.0).abs() < 1e-12);

        // Exact closed-form integral: 60 * 4 * ln(80/120) / (80 - 120) = 6 * ln(1.5)
        let expected_rit_dur = 60.0 * 4.0 * (120.0_f64 / 80.0).ln() / 40.0;
        let t8 = tm.beat_to_sec(8.0);
        assert!(
            (t8 - (2.0 + expected_rit_dur)).abs() < 1e-12,
            "ritardando integral mismatch: got {t8}, expected {}",
            2.0 + expected_rit_dur
        );

        let t12 = tm.beat_to_sec(12.0);
        assert!((t12 - (t8 + 3.0)).abs() < 1e-12);
        assert!((tm.bpm_at_beat(6.0) - 100.0).abs() < 1e-9);

        // Exact analytic inverse round-trip across all regions
        for &b in &[0.0, 1.5, 4.0, 5.25, 6.0, 7.9, 8.0, 10.5, 16.0] {
            let s = tm.beat_to_sec(b);
            let b_back = tm.sec_to_beat(s);
            assert!(
                (b_back - b).abs() < 1e-10,
                "round-trip failed at beat {b}: sec={s}, back={b_back}"
            );
        }
    }

    #[test]
    fn test_tempo_map_to_midi_tempo_events_locks_linear_ritardando() {
        let events = [
            TempoEvent {
                beat: 0.0,
                bpm: 138.0,
                curve: TempoCurve::Step,
            },
            TempoEvent {
                beat: 8.0,
                bpm: 138.0,
                curve: TempoCurve::Linear,
            },
            TempoEvent {
                beat: 20.0,
                bpm: 94.0,
                curve: TempoCurve::Step,
            },
        ];
        let tm = TempoMapResolver::new(138.0, Some(&events));
        let midi_evs = tm.to_midi_tempo_events(24.0, 4);
        assert_eq!(midi_evs[0].0, 0.0);
        // Reconstruct elapsed seconds purely from piecewise-constant MIDI FF 51 events
        let mut midi_sec = 0.0_f64;
        for w in midi_evs.windows(2) {
            let db = w[1].0 - w[0].0;
            midi_sec += db * (w[0].1 as f64) * 1e-6;
        }
        if let Some(&(last_b, last_us)) = midi_evs.last() {
            midi_sec += (24.0 - last_b) * (last_us as f64) * 1e-6;
        }
        let analytic_sec = tm.beat_to_sec(24.0);
        assert!(
            (midi_sec - analytic_sec).abs() < 1e-4,
            "MIDI tempo sync drift too high: midi_sec={midi_sec:.6}, analytic={analytic_sec:.6}"
        );
    }

    #[test]
    fn test_automation_lane_step_linear_cubic_and_dense() {
        let lane = AutomationLane {
            points: vec![
                AutomationPoint {
                    beat: Some(0.0),
                    sec: None,
                    value: 0.2,
                    interp: Some(AutomationInterp::Cubic),
                },
                AutomationPoint {
                    beat: Some(2.0),
                    sec: None,
                    value: 0.9,
                    interp: Some(AutomationInterp::Linear),
                },
                AutomationPoint {
                    beat: Some(4.0),
                    sec: None,
                    value: 0.5,
                    interp: Some(AutomationInterp::Step),
                },
                AutomationPoint {
                    beat: Some(6.0),
                    sec: None,
                    value: 1.0,
                    interp: None,
                },
            ],
            ..Default::default()
        };

        // Clamped endpoints
        assert_eq!(eval_automation_lane(&lane, -1.0, 0.0), Some(0.2));
        assert_eq!(eval_automation_lane(&lane, 10.0, 0.0), Some(1.0));

        // Monotone cubic in [0, 2]: strictly within [0.2, 0.9] and monotonically increasing
        let mut prev = 0.2;
        for step in 1..=20 {
            let b = (step as f64) * 0.1;
            let v = eval_automation_lane(&lane, b, 0.0).unwrap();
            assert!(
                v >= prev - 1e-12 && v <= 0.9 + 1e-12,
                "cubic overshoot at b={b}: {v}"
            );
            prev = v;
        }

        // Linear in [2, 4]
        assert!((eval_automation_lane(&lane, 3.0, 0.0).unwrap() - 0.7).abs() < 1e-12);

        // Step in [4, 6)
        assert!((eval_automation_lane(&lane, 5.99, 0.0).unwrap() - 0.5).abs() < 1e-12);
        assert!((eval_automation_lane(&lane, 6.0, 0.0).unwrap() - 1.0).abs() < 1e-12);

        // Dense grid evaluation
        let dense = AutomationLane {
            dt_sec: Some(0.1),
            start_sec: Some(0.5),
            values: Some(vec![0.0, 1.0, 0.5]),
            ..Default::default()
        };
        assert_eq!(eval_automation_lane(&dense, 0.0, 0.4), Some(0.0));
        assert!((eval_automation_lane(&dense, 0.0, 0.55).unwrap() - 0.5).abs() < 1e-12);
        assert!((eval_automation_lane(&dense, 0.0, 0.65).unwrap() - 0.75).abs() < 1e-12);
        assert_eq!(eval_automation_lane(&dense, 0.0, 1.2), Some(0.5));
    }

    #[test]
    fn test_humanize_deltas_determinism_and_swing() {
        let notes = vec![
            SingingNote::new("C4", 0.5, "la"),
            SingingNote::new("D4", 0.5, "la"),
            SingingNote::new("E4", 0.5, "la"),
            SingingNote::new("F4", 0.5, "la"),
        ];
        let beats = [0.0, 0.5, 1.0, 1.5];
        let cfg = HumanizeConfig {
            swing_ratio: Some(0.66),
            swing_grid_beats: Some(0.5),
            timing_jitter_ms: Some(8.0),
            pitch_drift_cents: Some(7.0),
            dynamics_jitter: Some(0.08),
            onset_breath_prob: Some(0.5),
        };
        let tm = TempoMapResolver::constant(120.0);
        let d1 = compute_humanize_deltas_with_tempo(&notes, &beats, &cfg, 42, Some(&tm));
        let d2 = compute_humanize_deltas_with_tempo(&notes, &beats, &cfg, 42, Some(&tm));
        assert_eq!(d1, d2, "humanize must be bit-identical for same seed");

        // Off-beat notes (beats 0.5, 1.5) should shift later by ~(0.66 - 0.5) * 1.0 beat = 0.08s at 120 BPM
        assert!(
            d1[1].timing_shift_sec > 0.06,
            "expected offbeat swing shift: {:?}",
            d1[1]
        );
        assert!(
            d1[3].timing_shift_sec > 0.06,
            "expected offbeat swing shift: {:?}",
            d1[3]
        );
    }
}
