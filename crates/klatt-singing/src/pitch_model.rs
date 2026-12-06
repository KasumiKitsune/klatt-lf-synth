//! Saitou 2nd-Order Singing F0, Smooth Dynamics & AM-FM Vibrato Engine (`pitch_model`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/pitchModel.ts`.

use std::f64::consts::PI;

use klatt_types::{create_prng, VoiceGender};
use serde::{Deserialize, Serialize};

use crate::pitch_parser::{cents_to_hz, midi_to_cents};
use crate::types::{MandarinSingingToneMode, SingingStyle, VibratoConfig, VibratoOverride};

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
fn cos_window(u: f64) -> f64 {
    0.5 - 0.5 * (PI * clamp(u, 0.0, 1.0)).cos()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OnsetPitchCategory {
    #[default]
    None,
    Zero,
    Voiceless,
    Voiced,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchModelNoteSpec {
    pub beat_time: f64,
    pub end_time: f64,
    pub midi: Option<f64>,
    pub is_melisma: bool,
    pub portamento: bool,
    pub legato: bool,
    pub onset_category: OnsetPitchCategory,
    pub dynamics: Option<f64>,
    pub lexical_tone: Option<i32>,
    pub ornament: Option<bool>,
    pub sigh: Option<bool>,
    pub vibrato: Option<VibratoOverride>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PitchSampleAtTime {
    pub f0_hz: f64,
    pub vib_signal: f64,
    pub dynamics: f64,
    pub rd_delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledPitchContour {
    pub dt: f64,
    pub f0_hz_arr: Vec<f64>,
    pub vib_arr: Vec<f64>,
    pub dynamics_arr: Vec<f64>,
    pub rd_delta_arr: Vec<f64>,
}

impl CompiledPitchContour {
    #[inline]
    pub fn sample_at(&self, t: f64) -> PitchSampleAtTime {
        let n = self.f0_hz_arr.len();
        if n == 0 {
            return PitchSampleAtTime {
                f0_hz: 220.0,
                vib_signal: 0.0,
                dynamics: 0.72,
                rd_delta: 0.0,
            };
        }
        if t <= 0.0 {
            return PitchSampleAtTime {
                f0_hz: self.f0_hz_arr[0],
                vib_signal: self.vib_arr[0],
                dynamics: self.dynamics_arr[0],
                rd_delta: self.rd_delta_arr[0],
            };
        }
        let pos = t / self.dt;
        let i0 = (pos.floor() as usize).min(n - 1);
        let i1 = (i0 + 1).min(n - 1);
        let frac = clamp(pos - (i0 as f64), 0.0, 1.0);
        PitchSampleAtTime {
            f0_hz: self.f0_hz_arr[i0] + frac * (self.f0_hz_arr[i1] - self.f0_hz_arr[i0]),
            vib_signal: self.vib_arr[i0] + frac * (self.vib_arr[i1] - self.vib_arr[i0]),
            dynamics: self.dynamics_arr[i0] + frac * (self.dynamics_arr[i1] - self.dynamics_arr[i0]),
            rd_delta: self.rd_delta_arr[i0] + frac * (self.rd_delta_arr[i1] - self.rd_delta_arr[i0]),
        }
    }
}

pub fn resolve_vibrato_config(
    style: SingingStyle,
    gender: Option<VoiceGender>,
    global_cfg: Option<&VibratoOverride>,
    note_cfg: Option<&VibratoOverride>,
) -> VibratoConfig {
    let is_male = gender == Some(VoiceGender::Male);
    let mut merged = match style {
        SingingStyle::Classical => VibratoConfig {
            enabled: true,
            rate_hz: if is_male { 5.65 } else { 5.9 },
            depth_cents: if is_male { 42.0 } else { 44.0 },
            delay_sec: if is_male { 0.21 } else { 0.19 },
            fade_in_sec: 0.16,
            fade_out_sec: 0.09,
        },
        SingingStyle::Ballad => VibratoConfig {
            enabled: true,
            rate_hz: if is_male { 5.28 } else { 5.45 },
            depth_cents: if is_male { 32.0 } else { 34.0 },
            delay_sec: if is_male { 0.25 } else { 0.24 },
            fade_in_sec: 0.19,
            fade_out_sec: 0.10,
        },
        SingingStyle::Pop => VibratoConfig {
            enabled: true,
            rate_hz: if is_male { 5.42 } else { 5.6 },
            depth_cents: if is_male { 28.0 } else { 30.0 },
            delay_sec: if is_male { 0.24 } else { 0.23 },
            fade_in_sec: 0.17,
            fade_out_sec: 0.09,
        },
    };

    let apply_override = |cfg: &mut VibratoConfig, ov: &VibratoOverride| match ov {
        VibratoOverride::Enabled(en) => {
            cfg.enabled = *en;
        }
        VibratoOverride::Config(patch) => {
            cfg.enabled = patch.enabled.unwrap_or(true);
            if let Some(v) = patch.rate_hz {
                cfg.rate_hz = v;
            }
            if let Some(v) = patch.depth_cents {
                cfg.depth_cents = v;
            }
            if let Some(v) = patch.delay_sec {
                cfg.delay_sec = v;
            }
            if let Some(v) = patch.fade_in_sec {
                cfg.fade_in_sec = v;
            }
            if let Some(v) = patch.fade_out_sec {
                cfg.fade_out_sec = v;
            }
        }
    };

    if let Some(g) = global_cfg {
        apply_override(&mut merged, g);
    }
    if let Some(n) = note_cfg {
        apply_override(&mut merged, n);
    }

    VibratoConfig {
        enabled: merged.enabled,
        rate_hz: clamp(merged.rate_hz, 4.2, 7.4),
        depth_cents: clamp(merged.depth_cents, 0.0, 85.0),
        delay_sec: clamp(merged.delay_sec, 0.05, 1.2),
        fade_in_sec: clamp(merged.fade_in_sec, 0.04, 0.6),
        fade_out_sec: clamp(merged.fade_out_sec, 0.03, 0.4),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrnamentOnsetKind {
    None,
    T1,
    T2,
    T3,
    T4,
    T5,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrnamentTailKind {
    None,
    Sigh,
    T2Lift,
}

#[derive(Clone, Copy)]
struct SyllableSpanMeta {
    is_head: bool,
    is_tail: bool,
    head_lexical_tone: Option<i32>,
    head_ornament: Option<bool>,
    head_sigh: Option<bool>,
    syllable_span_dur: f64,
    span_ends_at_rest: bool,
    next_syllable_midi: Option<f64>,
}

#[derive(Clone, Copy)]
struct PitchTransitionCmd {
    switch_time: f64,
    beat_time: f64,
    end_time: f64,
    note_dur: f64,
    target_cents: f64,
    prev_cents: f64,
    omega: f64,
    zeta: f64,
    prep_start: f64,
    prep_end: f64,
    prep_amp_cents: f64,
    pre_aim_cents: f64,
    reset_from_silence: bool,
    silence_init_offset_cents: f64,
    onset_category: OnsetPitchCategory,
    is_melisma: bool,
    same_pitch_repeat: bool,
    onset_micro_scale: f64,
    voiceless_onset_cents: f64,
    voiceless_decay_tau: f64,
    orn_kind: OrnamentOnsetKind,
    orn_cents: f64,
    orn_dur: f64,
    onset_rd_delta: f64,
    onset_rd_dur: f64,
    tail_kind: OrnamentTailKind,
    tail_cents: f64,
    tail_dur: f64,
    tail_rd_delta: f64,
    tail_ends_at_rest: bool,
}

struct VibratoSpan {
    start_time: f64,
    end_time: f64,
    cfg: VibratoConfig,
}

struct BreathPhraseSpan {
    start_time: f64,
    end_time: f64,
    ends_at_rest: bool,
}

fn build_syllable_span_metadata(notes: &[PitchModelNoteSpec]) -> Vec<Option<SyllableSpanMeta>> {
    let mut out = vec![None; notes.len()];
    let mut i = 0usize;
    while i < notes.len() {
        let nt = &notes[i];
        if nt.midi.is_none() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < notes.len() && notes[j].midi.is_some() && notes[j].is_melisma {
            j += 1;
        }
        let end_idx = j - 1;
        let span_end = notes[end_idx].end_time;
        let span_dur = (span_end - nt.beat_time).max(0.04);
        let after_note = notes.get(j);
        let span_ends_at_rest = match after_note {
            Some(an) => an.midi.is_none(),
            None => true,
        };
        let next_syllable_midi = after_note.and_then(|an| an.midi);

        for m in i..=end_idx {
            out[m] = Some(SyllableSpanMeta {
                is_head: m == i && !notes[m].is_melisma,
                is_tail: m == end_idx,
                head_lexical_tone: if nt.is_melisma { None } else { nt.lexical_tone },
                head_ornament: nt.ornament,
                head_sigh: nt.sigh,
                syllable_span_dur: span_dur,
                span_ends_at_rest,
                next_syllable_midi,
            });
        }

        i = j;
    }
    out
}

pub fn build_smooth_dynamics_contour(
    notes: &[PitchModelNoteSpec],
    total_duration: f64,
    dt: f64,
) -> Vec<f64> {
    let dt_safe = if dt > 1e-5 { dt } else { 0.002 };
    let n = ((total_duration / dt_safe).ceil() as usize + 2).max(8);
    let first_dyn = notes
        .iter()
        .find(|nt| nt.midi.is_some())
        .map(|nt| clamp(nt.dynamics.unwrap_or(0.72), 0.08, 1.0))
        .unwrap_or(0.72);

    let mut target_arr = vec![first_dyn; n];
    let mut held_dyn = first_dyn;
    let mut note_cursor = 0usize;

    for (k, slot) in target_arr.iter_mut().enumerate() {
        let t = (k as f64) * dt_safe;
        while note_cursor + 1 < notes.len() && t >= notes[note_cursor + 1].beat_time {
            note_cursor += 1;
        }
        if let Some(cur) = notes.get(note_cursor) {
            if cur.midi.is_some() {
                held_dyn = clamp(cur.dynamics.unwrap_or(0.72), 0.08, 1.0);
            } else if note_cursor + 1 < notes.len() {
                let nxt = &notes[note_cursor + 1];
                if nxt.midi.is_some() && t > 0.5 * (cur.beat_time + cur.end_time) {
                    held_dyn = clamp(nxt.dynamics.unwrap_or(0.72), 0.08, 1.0);
                }
            }
        }
        *slot = held_dyn;
    }

    for i in 1..notes.len() {
        let prev = &notes[i - 1];
        let cur = &notes[i];
        if prev.midi.is_none() || cur.midi.is_none() {
            continue;
        }
        if !cur.legato && !cur.is_melisma {
            continue;
        }
        let d0 = clamp(prev.dynamics.unwrap_or(0.72), 0.08, 1.0);
        let d1 = clamp(cur.dynamics.unwrap_or(0.72), 0.08, 1.0);
        if (d1 - d0).abs() < 1e-4 {
            continue;
        }
        let prev_dur = (prev.end_time - prev.beat_time).max(0.04);
        let cur_dur = (cur.end_time - cur.beat_time).max(0.04);
        let pre_span = if cur.is_melisma {
            0.32_f64.min(prev_dur * 0.55)
        } else {
            0.14_f64.min(prev_dur * 0.42)
        };
        let post_span = if cur.is_melisma {
            0.32_f64.min(cur_dur * 0.55)
        } else {
            0.14_f64.min(cur_dur * 0.42)
        };
        let t0 = (cur.beat_time - pre_span).max(0.0);
        let t1 = (cur.beat_time + post_span).min(total_duration);
        let k0 = ((t0 / dt_safe).floor() as isize).max(0) as usize;
        let k1 = ((t1 / dt_safe).ceil() as usize).min(n - 1);
        let span = (t1 - t0).max(1e-4);
        for k in k0..=k1 {
            let u = clamp(((k as f64) * dt_safe - t0) / span, 0.0, 1.0);
            target_arr[k] = d0 + (d1 - d0) * cos_window(u);
        }
    }

    let mut breath_spans: Vec<BreathPhraseSpan> = Vec::new();
    let mut idx = 0usize;
    while idx < notes.len() {
        let nt = &notes[idx];
        if nt.midi.is_none() {
            idx += 1;
            continue;
        }
        let mut end_beat = nt.end_time;
        let mut j = idx + 1;
        while j < notes.len() && notes[j].midi.is_some() && notes[j].is_melisma {
            end_beat = notes[j].end_time;
            j += 1;
        }
        let ends_at_rest = j >= notes.len() || notes[j].midi.is_none();
        breath_spans.push(BreathPhraseSpan {
            start_time: nt.beat_time,
            end_time: end_beat,
            ends_at_rest,
        });
        idx = j;
    }

    for sp in breath_spans {
        let dur = sp.end_time - sp.start_time;
        if dur < 0.48 {
            continue;
        }
        let arch_amp = 0.038_f64.min(0.022 * 2.0_f64.min(dur));
        let k0 = ((sp.start_time / dt_safe).floor() as isize).max(0) as usize;
        let k1 = ((sp.end_time / dt_safe).ceil() as usize).min(n - 1);
        for k in k0..=k1 {
            let u = clamp(((k as f64) * dt_safe - sp.start_time) / dur, 0.0, 1.0);
            let arch = arch_amp * (PI * u.powf(0.82)).sin();
            let phrase_tail_soften = if sp.ends_at_rest && u > 0.72 {
                -0.024 * cos_window((u - 0.72) / 0.28)
            } else {
                0.0
            };
            target_arr[k] = clamp(target_arr[k] + arch + phrase_tail_soften, 0.08, 1.0);
        }
    }

    let mut out = vec![0.0; n];
    let alpha = 1.0 - (-dt_safe / 0.028).exp();
    let mut s = target_arr[0];
    for k in 0..n {
        s += alpha * (target_arr[k] - s);
        out[k] = s;
    }
    s = out[n - 1];
    for k in (0..n).rev() {
        s += alpha * (out[k] - s);
        out[k] = clamp(s, 0.08, 1.0);
    }

    out
}

pub fn build_singing_pitch_contour(
    notes: &[PitchModelNoteSpec],
    total_duration: f64,
    style: SingingStyle,
    global_vibrato: Option<&VibratoOverride>,
    tone_mode: MandarinSingingToneMode,
    seed: u32,
    gender: Option<VoiceGender>,
) -> CompiledPitchContour {
    let dt = 0.002_f64;
    let n = ((total_duration / dt).ceil() as usize + 2).max(8);
    let mut f0_hz_arr = vec![0.0; n];
    let mut vib_arr = vec![0.0; n];
    let mut rd_delta_arr = vec![0.0; n];
    let dynamics_arr = build_smooth_dynamics_contour(notes, total_duration, dt);

    let default_cents = notes
        .iter()
        .find_map(|nt| nt.midi)
        .map(midi_to_cents)
        .unwrap_or(0.0);

    let span_meta_list = build_syllable_span_metadata(notes);

    let mut cmds: Vec<PitchTransitionCmd> = Vec::new();
    let mut prev_midi: Option<f64> = None;
    let mut prev_pitched_end_time: Option<f64> = None;
    let mut prev_was_rest = true;
    let mut prev_note_dur = 0.5_f64;
    let mut prev_was_ornamental = false;

    for (i, nt) in notes.iter().enumerate() {
        let raw_rest_span = nt.end_time - nt.beat_time;
        let note_dur = raw_rest_span.max(0.04);
        let Some(nt_midi) = nt.midi else {
            if raw_rest_span >= 0.035 {
                prev_was_rest = true;
            }
            prev_note_dur = note_dur;
            prev_was_ornamental = false;
            continue;
        };

        let span = span_meta_list[i].unwrap();
        let target_cents = midi_to_cents(nt_midi);
        let prev_cents = match prev_midi {
            Some(pm) if !prev_was_rest => midi_to_cents(pm),
            _ => target_cents,
        };
        let delta_cents = if prev_was_rest {
            0.0
        } else {
            target_cents - prev_cents
        };
        let abs_jump = delta_cents.abs();
        let same_pitch_repeat = !prev_was_rest && abs_jump < 8.0 && !nt.is_melisma;

        let want_ornament = nt
            .ornament
            .or(span.head_ornament)
            .unwrap_or(tone_mode == MandarinSingingToneMode::Ornamental);
        let explicit_sigh = nt.sigh.or(span.head_sigh);
        let protect_core_pillar =
            tone_mode == MandarinSingingToneMode::Ornamental || want_ornament || prev_was_ornamental;

        let raw_lead = if nt.portamento {
            0.066
        } else if style == SingingStyle::Ballad {
            0.046
        } else {
            0.038
        };
        let max_prev_ratio = if protect_core_pillar { 0.16 } else { 0.34 };
        let mut short_prev_lead_cap = f64::INFINITY;
        if prev_note_dur < 0.22 {
            let u_prev = if prev_note_dur <= 0.12 {
                0.0
            } else {
                cos_window((prev_note_dur - 0.12) / 0.10)
            };
            let eff_max_prev_ratio = 0.14 + (max_prev_ratio - 0.14) * u_prev;
            let eff_abs_lead_cap = 0.014 + (raw_lead - 0.014) * u_prev;
            short_prev_lead_cap = eff_abs_lead_cap.min(prev_note_dur * eff_max_prev_ratio);
        }
        let mut lead_sec = if prev_was_rest {
            0.0
        } else {
            raw_lead
                .min(prev_note_dur * max_prev_ratio)
                .min(short_prev_lead_cap)
        };

        let mut omega: f64 = if nt.portamento {
            20.5
        } else if style == SingingStyle::Ballad {
            27.5
        } else {
            34.5
        };
        let mut zeta = if nt.portamento || !nt.legato {
            0.88
        } else if style == SingingStyle::Ballad {
            0.78
        } else {
            clamp(0.63 + 0.00028 * (abs_jump - 220.0).max(0.0), 0.63, 0.85)
        };

        let u_high_midi = cos_window(clamp((nt_midi - 70.0) / 6.0, 0.0, 1.0));
        if !prev_was_rest && !nt.portamento && delta_cents > 0.0 && u_high_midi > 0.0 {
            zeta = clamp(zeta + 0.11 * u_high_midi, 0.63, 0.92);
        }

        let mut prep_amp_cents = 0.0;
        let mut prep_dur_allowed = if protect_core_pillar {
            0.048_f64.min(prev_note_dur * 0.05)
        } else {
            0.095_f64.min(prev_note_dur * 0.38)
        };
        let min_prev_for_prep = if protect_core_pillar { 0.36 } else { 0.24 };
        let target_prep_scale = if note_dur < 0.16 {
            0.0
        } else if note_dur < 0.24 {
            (note_dur - 0.16) / 0.08
        } else {
            1.0
        };
        if !prev_was_rest
            && !nt.portamento
            && abs_jump >= 140.0
            && prev_note_dur >= min_prev_for_prep
            && target_prep_scale > 0.0
        {
            let sign_d = if delta_cents > 0.0 {
                1.0
            } else if delta_cents < 0.0 {
                -1.0
            } else {
                0.0
            };
            let cap_c: f64 = if protect_core_pillar { 14.0 } else { 20.0 };
            prep_amp_cents = -sign_d * cap_c.min(0.075 * abs_jump) * target_prep_scale;
        } else {
            prep_dur_allowed = 0.0;
        }

        let mut orn_kind = OrnamentOnsetKind::None;
        let mut orn_cents = 0.0_f64;
        let mut orn_dur = 0.0_f64;
        let mut onset_rd_delta = 0.0_f64;
        let mut onset_rd_dur = 0.0_f64;
        let mut pre_aim_cents = 0.0_f64;
        let mut silence_init_offset_cents = -18.0_f64;
        let mut onset_micro_scale = 1.0_f64;

        let can_ornament_onset = want_ornament
            && span.is_head
            && !nt.is_melisma
            && nt.lexical_tone.is_some()
            && span.syllable_span_dur >= 0.20
            && note_dur >= 0.14;

        if can_ornament_onset {
            let lex_tone = nt.lexical_tone.unwrap_or(1);
            if lex_tone == 1 {
                orn_kind = OrnamentOnsetKind::T1;
                orn_cents = 0.0;
                orn_dur = 0.040_f64.min(note_dur * 0.24);
                zeta = clamp(zeta + 0.06, 0.69, 0.95);
                if !nt.portamento {
                    omega = omega.max(38.0);
                }
                silence_init_offset_cents = -2.5;
                onset_micro_scale = 0.35;
                onset_rd_delta = -0.02;
                onset_rd_dur = orn_dur;
            } else if lex_tone == 2 {
                orn_kind = OrnamentOnsetKind::T2;
                orn_dur = 0.082_f64
                    .min(span.syllable_span_dur * 0.24)
                    .min(note_dur * 0.28);
                if !prev_was_rest && delta_cents <= -100.0 {
                    orn_cents =
                        -clamp(60.0 + 0.025 * 320.0_f64.min(-delta_cents - 100.0), 60.0, 68.0);
                } else if delta_cents.abs() < 50.0 {
                    orn_cents = if prev_was_rest { -58.0 } else { -62.0 };
                } else if !prev_was_rest && delta_cents >= 200.0 {
                    orn_cents =
                        -clamp(32.0 - 0.015 * 400.0_f64.min(delta_cents - 200.0), 26.0, 32.0);
                } else {
                    orn_cents = -44.0;
                }
                silence_init_offset_cents = 0.0;
                onset_micro_scale = 0.15;

                if !prev_was_rest && !nt.portamento && delta_cents < -20.0 {
                    lead_sec = 0.056_f64.min(prev_note_dur * 0.19);
                    omega = clamp(50.0 + 0.018 * abs_jump, 50.0, 68.0);
                    zeta = 0.95;
                    prep_amp_cents = 0.0;
                    prep_dur_allowed = 0.0;
                    pre_aim_cents = 0.45 * orn_cents;
                } else if !prev_was_rest && !nt.portamento && abs_jump >= 180.0 {
                    omega = omega.max(38.0);
                    zeta = zeta.max(0.84);
                }
            } else if lex_tone == 3 {
                orn_kind = OrnamentOnsetKind::T3;
                orn_dur = 0.095_f64
                    .min(span.syllable_span_dur * 0.28)
                    .min(note_dur * 0.28);
                if !prev_was_rest && delta_cents >= 100.0 {
                    orn_cents = -50.0;
                } else if delta_cents.abs() < 100.0 {
                    orn_cents = -43.0;
                } else {
                    orn_cents = -38.0;
                }
                silence_init_offset_cents = -5.0;
                onset_micro_scale = 0.20;
                onset_rd_delta = 0.06;
                onset_rd_dur = orn_dur;

                if !prev_was_rest && !nt.portamento && abs_jump >= 60.0 {
                    lead_sec = 0.055_f64.min(prev_note_dur * 0.19);
                    omega = clamp(51.0 + 0.018 * abs_jump, 51.0, 68.0);
                    zeta = 0.95;
                    prep_amp_cents = 0.0;
                    prep_dur_allowed = 0.0;
                    let sign_d = if delta_cents > 0.0 {
                        1.0
                    } else if delta_cents < 0.0 {
                        -1.0
                    } else {
                        0.0
                    };
                    pre_aim_cents = sign_d * 34.0_f64.min(0.085 * abs_jump);
                }
            } else if lex_tone == 4 {
                orn_kind = OrnamentOnsetKind::T4;
                orn_dur = 0.076_f64
                    .min(span.syllable_span_dur * 0.23)
                    .min(note_dur * 0.28);
                if !prev_was_rest && delta_cents >= 100.0 {
                    orn_cents = 72.0;
                } else if delta_cents.abs() < 50.0 {
                    orn_cents = 68.0;
                } else if !prev_was_rest && delta_cents <= -200.0 {
                    orn_cents = 50.0;
                } else {
                    orn_cents = 58.0;
                }
                silence_init_offset_cents = 0.0;
                onset_micro_scale = 0.15;
                onset_rd_delta = -0.06;
                onset_rd_dur = 0.045_f64.min(orn_dur);

                if !prev_was_rest && !nt.portamento && delta_cents > 20.0 {
                    lead_sec = 0.056_f64.min(prev_note_dur * 0.19);
                    omega = clamp(52.0 + 0.018 * abs_jump, 52.0, 70.0);
                    zeta = 0.95;
                    prep_amp_cents = 0.0;
                    prep_dur_allowed = 0.0;
                    pre_aim_cents = 0.58 * orn_cents;
                } else if !prev_was_rest && !nt.portamento && delta_cents < -40.0 {
                    omega = clamp(44.0 + 0.014 * abs_jump, 44.0, 60.0);
                    zeta = zeta.max(0.88);
                }
            } else if lex_tone == 5 || lex_tone == 0 {
                orn_kind = OrnamentOnsetKind::T5;
                orn_cents = 0.0;
                orn_dur = 0.045_f64.min(note_dur * 0.25);
                silence_init_offset_cents = -6.0;
                onset_micro_scale = 0.45;
                onset_rd_delta = 0.08;
                onset_rd_dur = note_dur;
                if !nt.portamento {
                    zeta = zeta.max(0.84);
                }
            }
        } else if want_ornament && !nt.portamento && abs_jump >= 180.0 {
            omega = omega.max(38.0);
            zeta = zeta.max(0.84);
        }

        if !prev_was_rest && prev_note_dur < 0.22 {
            lead_sec = lead_sec.min(short_prev_lead_cap);
        }

        let short_ceiling_sec = if can_ornament_onset { 0.22 } else { 0.26 };
        if !nt.portamento && note_dur < short_ceiling_sec {
            let d_clamped = clamp(note_dur, 0.075, short_ceiling_sec);
            let u_short =
                clamp((short_ceiling_sec - d_clamped) / (short_ceiling_sec - 0.075), 0.0, 1.0);
            let inv_dur_delta16 = (1.0 / d_clamped - 1.0 / 0.22).max(0.0);
            let eighth_bell =
                if !can_ornament_onset && d_clamped > 0.12 && d_clamped < short_ceiling_sec {
                    (PI * ((short_ceiling_sec - d_clamped) / (short_ceiling_sec - 0.12))).sin()
                } else {
                    0.0
                };
            let leap_scale = 0.65 + 0.35 * clamp((abs_jump - 180.0) / 300.0, 0.0, 1.0);
            let short_base_omega = omega + (34.5 - omega) * cos_window(u_short);
            let short_omega =
                short_base_omega + 18.0 * inv_dur_delta16 + 20.0 * eighth_bell * leap_scale;
            omega = omega.max(short_omega);

            let u_zeta_dur = cos_window(clamp(
                (short_ceiling_sec - d_clamped) / (short_ceiling_sec - 0.145),
                0.0,
                1.0,
            ));
            let u_zeta_leap = clamp((abs_jump - 200.0) / 200.0, 0.0, 1.0)
                * cos_window(clamp((short_ceiling_sec - d_clamped) / 0.085, 0.0, 1.0));
            let u_zeta = u_zeta_dur.max(u_zeta_leap);
            let target_short_zeta = 0.89 + 0.02 * clamp((0.12 - d_clamped) / 0.045, 0.0, 1.0);
            zeta += (target_short_zeta - zeta).max(0.0) * u_zeta;

            if !can_ornament_onset {
                let micro_atten = 1.0 - 0.45 * u_short;
                silence_init_offset_cents *= micro_atten;
                onset_micro_scale *= micro_atten;
            }
        }

        let high_voiceless_scale = 1.0 - 0.68 * u_high_midi;
        let up_jump_voiceless_scale = if !prev_was_rest && delta_cents > 40.0 {
            1.0 - 0.55 * cos_window(clamp((delta_cents - 40.0) / 320.0, 0.0, 1.0))
        } else {
            1.0
        };
        let voiceless_onset_cents =
            15.0 * high_voiceless_scale * up_jump_voiceless_scale * onset_micro_scale;
        let voiceless_decay_tau = 0.014 - 0.0035 * u_high_midi;

        let mut tail_kind = OrnamentTailKind::None;
        let mut tail_cents = 0.0_f64;
        let mut tail_dur = 0.0_f64;
        let mut tail_rd_delta = 0.0_f64;

        if span.is_tail {
            let auto_t4_phrase_sigh = explicit_sigh != Some(false)
                && want_ornament
                && span.head_lexical_tone == Some(4)
                && span.span_ends_at_rest
                && span.syllable_span_dur >= 0.42;

            if note_dur >= 0.16 && (explicit_sigh == Some(true) || auto_t4_phrase_sigh) {
                tail_kind = OrnamentTailKind::Sigh;
                tail_dur = 0.065_f64.min(note_dur * 0.20);
                tail_cents = if explicit_sigh == Some(true) {
                    -34.0
                } else {
                    -32.0
                };
                tail_rd_delta = 0.14;
            } else if want_ornament
                && span.head_lexical_tone == Some(2)
                && span.syllable_span_dur >= 0.50
                && note_dur >= 0.28
            {
                let next_syl_delta = span
                    .next_syllable_midi
                    .map(|m| midi_to_cents(m) - target_cents)
                    .unwrap_or(0.0);
                if span.span_ends_at_rest || next_syl_delta > -150.0 {
                    tail_kind = OrnamentTailKind::T2Lift;
                    tail_dur = 0.062_f64.min(note_dur * 0.19);
                    tail_cents = 15.0;
                }
            }
        }

        let switch_time = if prev_was_rest {
            if let Some(prev_end) = prev_pitched_end_time {
                let rest_gap = (nt.beat_time - prev_end).max(0.0);
                let pre_reset_lead = 0.16_f64.min((rest_gap - 0.015).max(0.0));
                silence_init_offset_cents = 0.0;
                (prev_end + 0.015_f64.min(rest_gap * 0.25)).max(nt.beat_time - pre_reset_lead)
            } else {
                let sw = 0.0;
                let pre_lead = nt.beat_time - sw;
                if pre_lead < 0.14 {
                    silence_init_offset_cents *= clamp((pre_lead - 0.09) / 0.05, 0.0, 1.0);
                }
                sw
            }
        } else {
            (nt.beat_time - lead_sec).max(0.0)
        };

        let prep_end = switch_time;
        let prep_start = if prep_dur_allowed > 0.0 {
            (switch_time - prep_dur_allowed).max(0.0)
        } else {
            switch_time
        };

        cmds.push(PitchTransitionCmd {
            switch_time,
            beat_time: nt.beat_time,
            end_time: nt.end_time,
            note_dur,
            target_cents,
            prev_cents,
            omega,
            zeta,
            prep_start,
            prep_end,
            prep_amp_cents,
            pre_aim_cents,
            reset_from_silence: prev_was_rest,
            silence_init_offset_cents,
            onset_category: nt.onset_category,
            is_melisma: nt.is_melisma,
            same_pitch_repeat,
            onset_micro_scale,
            voiceless_onset_cents,
            voiceless_decay_tau,
            orn_kind,
            orn_cents,
            orn_dur,
            onset_rd_delta,
            onset_rd_dur,
            tail_kind,
            tail_cents,
            tail_dur,
            tail_rd_delta,
            tail_ends_at_rest: span.span_ends_at_rest,
        });

        prev_midi = Some(nt_midi);
        prev_pitched_end_time = Some(nt.end_time);
        prev_was_rest = false;
        prev_note_dur = note_dur;
        prev_was_ornamental = want_ornament;
    }

    let mut vib_spans: Vec<VibratoSpan> = Vec::new();
    let mut vi = 0usize;
    while vi < notes.len() {
        let nt = &notes[vi];
        let Some(nt_midi) = nt.midi else {
            vi += 1;
            continue;
        };
        let cfg = resolve_vibrato_config(style, gender, global_vibrato, nt.vibrato.as_ref());
        let mut end_beat = nt.end_time;
        let mut vj = vi + 1;
        while vj < notes.len() {
            let nxt = &notes[vj];
            if let Some(nxt_midi) = nxt.midi {
                if nxt.is_melisma && (nxt_midi - nt_midi).abs() < 0.08 {
                    end_beat = nxt.end_time;
                    vj += 1;
                    continue;
                }
            }
            break;
        }
        vib_spans.push(VibratoSpan {
            start_time: nt.beat_time,
            end_time: end_beat,
            cfg,
        });
        vi = vj;
    }

    let mut rand = create_prng(seed ^ 0x051a_70f0);
    let mut rate_walk = 0.0_f64;
    let mut fine_drift = 0.0_f64;
    let mut smooth_drift_scale = 1.0_f64;

    let mut p = if let Some(c0) = cmds.first() {
        c0.target_cents + c0.silence_init_offset_cents
    } else {
        default_cents
    };
    let mut v = 0.0_f64;
    let mut cmd_idx = 0usize;
    let mut vib_phase = 0.0_f64;
    let mut span_idx = 0usize;

    let sub_steps = 4usize;
    let sub_dt = dt / (sub_steps as f64);

    for k in 0..n {
        let t = (k as f64) * dt;
        let inst_dyn = dynamics_arr[k];

        while cmd_idx + 1 < cmds.len() && t >= cmds[cmd_idx + 1].switch_time {
            cmd_idx += 1;
            let entered = &cmds[cmd_idx];
            if entered.reset_from_silence {
                p = entered.target_cents + entered.silence_init_offset_cents;
                v = 0.0;
            }
        }

        let cur_cmd = cmds.get(cmd_idx).copied();
        let mut target_p = match cur_cmd {
            Some(cm) => {
                if t >= cm.switch_time {
                    cm.target_cents
                } else {
                    cm.prev_cents
                }
            }
            None => default_cents,
        };
        let omega = cur_cmd.map(|c| c.omega).unwrap_or(32.0);
        let zeta = cur_cmd.map(|c| c.zeta).unwrap_or(0.75);

        if let Some(cm) = cur_cmd {
            if cm.pre_aim_cents != 0.0 && t >= cm.switch_time && t < cm.beat_time {
                let lead_span = (cm.beat_time - cm.switch_time).max(1e-4);
                let u_aim = clamp((t - cm.switch_time) / lead_span, 0.0, 1.0);
                target_p += cm.pre_aim_cents * (PI * u_aim).sin();
            }
        }

        let next_cmd = cmds.get(cmd_idx + 1).copied();
        if let Some(nc) = next_cmd {
            if nc.prep_amp_cents != 0.0 && t >= nc.prep_start && t <= nc.prep_end {
                let u_prep = (t - nc.prep_start) / (nc.prep_end - nc.prep_start).max(1e-4);
                target_p += nc.prep_amp_cents * (PI * u_prep).sin();
            }
        }

        for _ in 0..sub_steps {
            let acc = omega * omega * (target_p - p) - 2.0 * zeta * omega * v;
            v += acc * sub_dt;
            p += v * sub_dt;
        }

        let mut micro_cents = 0.0_f64;
        let mut rd_delta = 0.0_f64;

        if !cmds.is_empty() {
            let c_lo = cmd_idx.saturating_sub(1);
            let c_hi = (cmd_idx + 1).min(cmds.len() - 1);
            for cm in &cmds[c_lo..=c_hi] {
                let dt_beat = t - cm.beat_time;
                let m_scale = cm.onset_micro_scale;

                if cm.same_pitch_repeat
                    && cm.onset_category == OnsetPitchCategory::Zero
                    && dt_beat.abs() < 0.048
                {
                    let g = (-(dt_beat * dt_beat) / (2.0 * 0.015 * 0.015)).exp();
                    micro_cents -= 26.0 * g * m_scale;
                } else if !cm.is_melisma && (-0.004..=0.036).contains(&dt_beat) {
                    if cm.onset_category == OnsetPitchCategory::Voiceless {
                        let atk = if dt_beat < 0.003 {
                            cos_window((dt_beat + 0.004) / 0.007)
                        } else {
                            1.0
                        };
                        let decay = (-(dt_beat - 0.003).max(0.0) / cm.voiceless_decay_tau).exp();
                        micro_cents += cm.voiceless_onset_cents * atk * decay;
                    } else if cm.onset_category == OnsetPitchCategory::Voiced {
                        let atk = if dt_beat < 0.0 {
                            cos_window((dt_beat + 0.004) / 0.004)
                        } else {
                            1.0
                        };
                        let decay = (-dt_beat.max(0.0) / 0.015).exp();
                        micro_cents -= 14.0 * atk * decay * m_scale;
                    }
                }

                match cm.orn_kind {
                    OrnamentOnsetKind::T1 => {
                        if dt_beat >= -0.004 && dt_beat <= cm.onset_rd_dur {
                            let u_rd =
                                clamp((dt_beat + 0.004) / (cm.onset_rd_dur + 0.004), 0.0, 1.0);
                            rd_delta += cm.onset_rd_delta * (1.0 - cos_window(u_rd));
                        }
                    }
                    OrnamentOnsetKind::T2 if cm.orn_dur > 0.005 => {
                        let pre_lead = 0.008;
                        if dt_beat >= -pre_lead && dt_beat <= cm.orn_dur {
                            let hold_peak = 0.014_f64.min(cm.orn_dur * 0.20);
                            let env = if dt_beat < hold_peak {
                                cos_window((dt_beat + pre_lead) / (pre_lead + hold_peak))
                            } else {
                                1.0 - cos_window(
                                    (dt_beat - hold_peak) / (cm.orn_dur - hold_peak).max(0.012),
                                )
                            };
                            micro_cents += cm.orn_cents * env;
                        }
                    }
                    OrnamentOnsetKind::T3 if cm.orn_dur > 0.005 => {
                        if dt_beat >= 0.0 && dt_beat <= cm.orn_dur {
                            let u3 = clamp(dt_beat / cm.orn_dur, 0.0, 1.0);
                            let env3 = (PI * u3.powf(0.82)).sin();
                            micro_cents += cm.orn_cents * env3;
                            rd_delta += cm.onset_rd_delta * env3;
                        }
                    }
                    OrnamentOnsetKind::T4 if cm.orn_dur > 0.005 => {
                        let pre_lead = 0.006;
                        if dt_beat >= -pre_lead && dt_beat <= cm.orn_dur {
                            let hold_crown = 0.010_f64.min(cm.orn_dur * 0.16);
                            let env4 = if dt_beat < hold_crown {
                                cos_window((dt_beat + pre_lead) / (pre_lead + hold_crown))
                            } else {
                                1.0 - cos_window(
                                    (dt_beat - hold_crown) / (cm.orn_dur - hold_crown).max(0.012),
                                )
                            };
                            micro_cents += cm.orn_cents * env4;
                        }
                        if dt_beat >= -0.004 && dt_beat <= cm.onset_rd_dur {
                            let u_rd =
                                clamp((dt_beat + 0.004) / (cm.onset_rd_dur + 0.004), 0.0, 1.0);
                            rd_delta += cm.onset_rd_delta * (1.0 - cos_window(u_rd));
                        }
                    }
                    OrnamentOnsetKind::T5 => {
                        if t >= cm.beat_time - 0.006 && t <= cm.end_time {
                            let u_in = cos_window((t - (cm.beat_time - 0.006)) / 0.014);
                            let u_body =
                                clamp((t - cm.beat_time) / cm.note_dur.max(0.06), 0.0, 1.0);
                            rd_delta += cm.onset_rd_delta * u_in * (1.0 - 0.35 * u_body);
                        }
                    }
                    _ => {}
                }

                if cm.tail_kind != OrnamentTailKind::None && cm.tail_dur > 0.005 {
                    let t_tail_start = cm.end_time - cm.tail_dur;
                    if t >= t_tail_start && t <= cm.end_time + 0.006 {
                        let u_tail = clamp((t - t_tail_start) / cm.tail_dur, 0.0, 1.0);
                        match cm.tail_kind {
                            OrnamentTailKind::Sigh => {
                                let w_sigh = cos_window(u_tail);
                                micro_cents += cm.tail_cents * w_sigh;
                                rd_delta += cm.tail_rd_delta * w_sigh;
                            }
                            OrnamentTailKind::T2Lift => {
                                let w_lift = if cm.tail_ends_at_rest {
                                    cos_window(u_tail)
                                } else {
                                    (PI * u_tail.powf(0.88)).sin()
                                };
                                micro_cents += cm.tail_cents * w_lift;
                            }
                            OrnamentTailKind::None => {}
                        }
                    }
                }
            }
        }

        let r1 = rand.next_f64();
        let r2 = rand.next_f64();
        fine_drift = 0.985 * fine_drift + 0.015 * ((r1 + r2 - 1.0) * 18.0);
        let mut target_drift_scale = 1.0_f64;
        if let Some(cm) = cur_cmd {
            if cm.note_dur < 0.25 {
                let u_cur_short = clamp((0.25 - cm.note_dur) / (0.25 - 0.075), 0.0, 1.0);
                target_drift_scale =
                    target_drift_scale.min(1.0 - 0.92 * cos_window(u_cur_short));
            }
        }
        if let Some(nc) = next_cmd {
            if nc.note_dur < 0.22 && t >= nc.switch_time - 0.26 && t <= nc.switch_time {
                let u_next_short = clamp((0.22 - nc.note_dur) / (0.22 - 0.075), 0.0, 1.0);
                let w_pre = cos_window((t - (nc.switch_time - 0.26)) / 0.26);
                target_drift_scale =
                    target_drift_scale.min(1.0 - 0.92 * cos_window(u_next_short) * w_pre);
            }
        }
        smooth_drift_scale += (target_drift_scale - smooth_drift_scale) * 0.16;
        micro_cents += clamp(fine_drift, -4.0, 4.0) * smooth_drift_scale;

        while span_idx + 1 < vib_spans.len() && t >= vib_spans[span_idx].end_time {
            span_idx += 1;
        }
        let mut vib_norm = 0.0_f64;
        let mut vib_cents = 0.0_f64;

        if let Some(sp) = vib_spans.get(span_idx) {
            if t >= sp.start_time && t <= sp.end_time {
                let span_dur = sp.end_time - sp.start_time;
                let cfg = &sp.cfg;
                if cfg.enabled && cfg.depth_cents > 0.5 && span_dur >= 0.33 {
                    let eff_delay = cfg.delay_sec.min(span_dur * 0.42);
                    let t_vib_start = sp.start_time + eff_delay;
                    if t > t_vib_start {
                        let env_in = cos_window((t - t_vib_start) / cfg.fade_in_sec.max(0.04));
                        let env_out = cos_window((sp.end_time - t) / cfg.fade_out_sec.max(0.03));
                        let effort_scale = clamp(0.78 + 0.30 * inst_dyn, 0.78, 1.10);
                        let env = env_in * env_out * effort_scale;

                        rate_walk = 0.97 * rate_walk + 0.03 * (rand.next_f64() - 0.5) * 0.22;
                        let inst_rate = cfg.rate_hz * (1.0 + clamp(rate_walk, -0.035, 0.035));
                        vib_phase += 2.0 * PI * inst_rate * dt;
                        if vib_phase > 2.0 * PI {
                            vib_phase -= 2.0 * PI;
                        }
                        vib_norm = env * vib_phase.sin();
                        vib_cents = cfg.depth_cents * vib_norm;
                    } else {
                        vib_phase = 0.0;
                    }
                } else {
                    vib_phase = 0.0;
                }
            } else {
                vib_phase = 0.0;
            }
        } else {
            vib_phase = 0.0;
        }

        f0_hz_arr[k] = clamp(cents_to_hz(p + micro_cents + vib_cents), 52.0, 1150.0);
        vib_arr[k] = vib_norm;
        rd_delta_arr[k] = clamp(rd_delta, -0.22, 0.35);
    }

    CompiledPitchContour {
        dt,
        f0_hz_arr,
        vib_arr,
        dynamics_arr,
        rd_delta_arr,
    }
}
