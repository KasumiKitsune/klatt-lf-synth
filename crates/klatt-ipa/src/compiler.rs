use std::collections::HashMap;
use std::f64::consts::PI;

use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, StopClosureInterval, SynthesisKnot, SynthesisPlan,
    TargetGuide, TargetGuideSegment, VoiceGender, VowelFormantShift,
};

use crate::acoustic_map::{
    blend_ipa_formants, is_known_ipa_vowel_base, resolve_ipa_consonant_spec_for_voice,
    resolve_ipa_vowel_target_for_voice, resolve_syllabic_sonorant_target,
    try_normalize_consonant_base,
};
use crate::prosody::{build_ipa_prosody_plan, chao_level_to_semitones};
use crate::tokenizer::{parse_ipa_sequence, try_parse_ipa_sequence};
use crate::types::{
    CompileIpaMeta, CompileIpaResult, IpaBoundaryKind, IpaCompileOverrides,
    IpaConsonantAcousticSpec, IpaFormantQuad, IpaInputFormat, IpaPhonationMode, IpaProsodyOptions,
    IpaProsodySample, IpaScheduledItem, IpaSegmentCategory, IpaSyllableProsodySpan, IpaToneKind,
    IpaVowelAcousticTarget, ParsedIpaSegment, ParsedIpaSyllableToken, ParsedIpaToken,
};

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
fn smooth_max_hz(a: f64, b: f64, k: f64) -> f64 {
    let m = a.max(b);
    let d = (a - b).abs();
    if k * d > 24.0 {
        m
    } else {
        m + (1.0 + (-k * d).exp()).ln() / k
    }
}

#[inline]
fn is_lax_short_vowel(base: &str) -> bool {
    matches!(base, "ə" | "ɚ" | "ɪ" | "ʏ" | "ʊ" | "ɐ")
}

#[inline]
fn is_tense_close_offglide(base: &str) -> bool {
    matches!(
        base,
        "i" | "y" | "u" | "ɯ" | "ɯᵝ" | "ɨ" | "ʉ" | "j" | "ɥ" | "w"
    )
}

#[inline]
fn is_sibilant_base(base: &str) -> bool {
    matches!(base, "s" | "z" | "ʃ" | "ʒ" | "ʂ" | "ʐ" | "ɕ" | "ʑ")
}

#[inline]
fn is_prenasal_base(base: &str) -> bool {
    matches!(base, "ᵐb" | "ⁿd" | "ᵑɡ" | "ᵑg" | "mb" | "nd" | "ŋɡ")
}

#[inline]
fn apply_formant_shift(
    formants: IpaFormantQuad,
    shift: Option<VowelFormantShift>,
) -> IpaFormantQuad {
    let Some(sh) = shift else {
        return formants;
    };
    let s1 = sh
        .f1_scale
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    let s2 = sh
        .f2_scale
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    let s3 = sh
        .f3_scale
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    [
        formants[0] * s1,
        formants[1] * s2,
        formants[2] * s3,
        formants[3],
    ]
}

struct ResolvedVocalicNode {
    seg: ParsedIpaSegment,
    target: IpaVowelAcousticTarget,
    w_lat: f64,
    lat_zero_hz: Option<f64>,
    lat_pole_hz: Option<f64>,
    is_syllabic_consonant: bool,
    role: &'static str,
    dur_sec: f64,
}

struct PlannedOnsetItem {
    seg: ParsedIpaSegment,
    spec: IpaConsonantAcousticSpec,
    dur_sec: f64,
    closure_dur: f64,
    prenasal_dur: f64,
    burst_dur: f64,
    fric_dur: f64,
    vot_dur: f64,
}

struct PlannedCodaItem {
    seg: ParsedIpaSegment,
    spec: IpaConsonantAcousticSpec,
    dur_sec: f64,
    is_unreleased_stop: bool,
    is_glottal_stop: bool,
}

struct PlannedSyllable {
    token_index: usize,
    token: ParsedIpaSyllableToken,
    t_start: f64,
    t_nucleus_start: f64,
    t_vocalic_end: f64,
    t_voiced_end: f64,
    t_end: f64,
    is_phrase_final: bool,
    is_checked: bool,
    is_neutral: bool,
    onset_items: Vec<PlannedOnsetItem>,
    vocalic_nodes: Vec<ResolvedVocalicNode>,
    coda_items: Vec<PlannedCodaItem>,
    prep_formants: IpaFormantQuad,
    onset_f0_perturb_st: f64,
}

enum PlannedItem {
    Syllable(PlannedSyllable),
    Pause { t_start: f64, t_end: f64 },
}

struct KnotInput {
    f0: f64,
    av: Option<f64>,
    rd: Option<f64>,
    ah: Option<f64>,
    breathy_ah: Option<f64>,
    tilt_db: Option<f64>,
    w_nas: Option<f64>,
    nas_zero_hz: Option<f64>,
    nas_zero_direct: Option<bool>,
    nas_pole2_hz: Option<f64>,
    nas_zero2_hz: Option<f64>,
    w_lat: Option<f64>,
    lat_zero_hz: Option<f64>,
    lat_pole_hz: Option<f64>,
    voiced_stop: Option<f64>,
    creak: Option<f64>,
    creak_irregularity: Option<f64>,
    subharmonic_mix: Option<f64>,
    formants: IpaFormantQuad,
    bandwidths: Option<IpaFormantQuad>,
}

impl KnotInput {
    #[inline]
    fn new(f0: f64, formants: IpaFormantQuad) -> Self {
        Self {
            f0,
            av: None,
            rd: None,
            ah: None,
            breathy_ah: None,
            tilt_db: None,
            w_nas: None,
            nas_zero_hz: None,
            nas_zero_direct: None,
            nas_pole2_hz: None,
            nas_zero2_hz: None,
            w_lat: None,
            lat_zero_hz: None,
            lat_pole_hz: None,
            voiced_stop: None,
            creak: None,
            creak_irregularity: None,
            subharmonic_mix: None,
            formants,
            bandwidths: None,
        }
    }
}

#[derive(Default)]
struct TurbulenceExtra {
    burst_peak_mul: Option<f64>,
    attack_ms: Option<f64>,
    release_ms: Option<f64>,
    end_floor: Option<f64>,
    peak1_end: Option<f64>,
    peak2_end: Option<f64>,
    zero_depth_db: Option<f64>,
}

#[inline]
fn compute_coart_peak_ends(
    spec: &IpaConsonantAcousticSpec,
    next_formants: IpaFormantQuad,
) -> (Option<f64>, Option<f64>) {
    // Dynamic anticipatory coarticulation of fricative/affricate spectral peaks toward following vowel:
    // rounded/back vowels lower peak1/peak2; high-front vowels raise peak1/peak2.
    if next_formants[1] < 1150.0 {
        (Some(spec.peak1 * 0.88), Some(spec.peak2 * 0.90))
    } else if next_formants[1] > 2150.0 {
        (Some(spec.peak1 * 1.07), Some(spec.peak2 * 1.06))
    } else {
        (None, None)
    }
}

#[allow(clippy::too_many_arguments)]
fn push_consonant_turbulence(
    cons_vec: &mut Vec<ConsonantDescriptor>,
    kind: &str,
    manner: &str,
    start: f64,
    end: f64,
    spec: &IpaConsonantAcousticSpec,
    amp_rel: f64,
    extra: TurbulenceExtra,
) {
    if end - start < 0.002 || amp_rel <= 1e-4 {
        return;
    }
    cons_vec.push(ConsonantDescriptor {
        kind: Some(kind.to_string()),
        manner: Some(manner.to_string()),
        start,
        end,
        attack_ms: extra.attack_ms,
        release_ms: extra.release_ms,
        burst_peak_mul: extra.burst_peak_mul,
        end_floor: extra.end_floor,
        use_jet_model: Some(
            if kind == "burst" && spec.transient_mode.as_deref() != Some("click") {
                false
            } else {
                spec.use_jet_model
            },
        ),
        bp_low: Some(spec.bp_low),
        bp_high: Some(spec.bp_high),
        zero_hz: spec.zero_hz,
        zero_depth_db: extra.zero_depth_db,
        peak1: Some(spec.peak1),
        peak2: Some(spec.peak2),
        peak1_end: extra.peak1_end,
        peak2_end: extra.peak2_end,
        bw1: Some(spec.bw1),
        bw2: Some(spec.bw2),
        w1: Some(spec.w1),
        w2: Some(spec.w2),
        jet_mix: Some(spec.jet_mix),
        jet_low: spec.jet_low,
        jet_shelf_db: spec.jet_shelf_db,
        ear_dip_db: spec.ear_dip_db,
        hp_stages: Some(spec.hp_stages),
        lp_stages: Some(spec.lp_stages),
        soft_lp_hz: Some(spec.soft_lp_hz),
        step_mix: Some(spec.step_mix),
        amp_rel: Some(amp_rel),
        voice_mod: Some(spec.voice_mod),
        transient_mode: spec.transient_mode.clone(),
        peak3: spec.peak3,
        bw3: spec.bw3,
        w3: spec.w3,
        trill_mod_hz: if kind == "burst" {
            None
        } else {
            spec.trill_mod_hz
        },
        trill_mod_depth: if kind == "burst" {
            None
        } else {
            spec.trill_mod_depth
        },
        implosive_crescendo_db: spec.implosive_crescendo_db,
        ..ConsonantDescriptor::default()
    });
}

fn glide_seg_to_vowel_target(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
    following_formants: Option<IpaFormantQuad>,
    formant_shift: Option<VowelFormantShift>,
) -> (IpaVowelAcousticTarget, f64) {
    if seg.category == IpaSegmentCategory::Vowel || is_known_ipa_vowel_base(&seg.base) {
        let mut t = resolve_ipa_vowel_target_for_voice(seg, voice, vt_scale);
        t.formants = apply_formant_shift(t.formants, formant_shift);
        return (t, 0.0);
    }
    if seg.base == "j" {
        let mut v_seg = seg.clone();
        v_seg.base = "i".to_string();
        v_seg.category = IpaSegmentCategory::Vowel;
        let mut t = resolve_ipa_vowel_target_for_voice(&v_seg, voice, vt_scale);
        t.formants = apply_formant_shift(t.formants, formant_shift);
        return (t, 0.0);
    }
    if seg.base == "ɥ" {
        let mut y_seg = seg.clone();
        y_seg.base = "y".to_string();
        y_seg.category = IpaSegmentCategory::Vowel;
        let mut y_base = resolve_ipa_vowel_target_for_voice(&y_seg, voice, vt_scale);
        let yu_spec = resolve_ipa_consonant_spec_for_voice(seg, voice, vt_scale, None);
        y_base.formants = apply_formant_shift(yu_spec.locus, formant_shift);
        return (y_base, 0.0);
    }
    if seg.base == "w" {
        let mut u_seg = seg.clone();
        u_seg.base = "u".to_string();
        u_seg.category = IpaSegmentCategory::Vowel;
        let mut t = resolve_ipa_vowel_target_for_voice(&u_seg, voice, vt_scale);
        t.formants = apply_formant_shift(t.formants, formant_shift);
        return (t, 0.0);
    }
    let c_spec = resolve_ipa_consonant_spec_for_voice(seg, voice, vt_scale, following_formants);
    let profile = resolve_voice_profile(voice);
    let bw_g = if profile.gender == VoiceGender::Male {
        0.91
    } else {
        1.0
    };
    let target = IpaVowelAcousticTarget {
        formants: apply_formant_shift(c_spec.locus, formant_shift),
        bandwidths: [
            74.0 * bw_g * profile.bw_scale[0],
            102.0 * bw_g * profile.bw_scale[1],
            148.0 * bw_g * profile.bw_scale[2],
            218.0 * bw_g * profile.bw_scale[3],
        ],
        w_nas: c_spec.w_nas,
        nas_zero_hz: c_spec.nas_zero_hz,
        rd_delta: c_spec.onset_rd_delta,
        ah_min: if seg.modifiers.voiceless { 0.58 } else { 0.0 },
        creak_min: if seg.modifiers.creaky { 0.55 } else { 0.0 },
        duration_mul: seg.modifiers.length_mul,
        breathy_ah: c_spec.breathy_ah,
        nas_zero_direct: false,
        nas_pole2_hz: None,
        nas_zero2_hz: None,
    };
    (target, c_spec.w_lat)
}

fn map_tone_to_summary_int(tok: &ParsedIpaSyllableToken) -> i32 {
    if tok.tone.kind == IpaToneKind::Neutral {
        return 5;
    }
    let t = tok.tone.surface_targets();
    if t.is_empty() {
        return 0;
    }
    if tok.tone.is_checked {
        return 4;
    }
    let first = t[0];
    let last = *t.last().unwrap();
    if t.len() >= 3 && t[1] < first.min(last) - 0.3 {
        return 3;
    }
    if (last - first).abs() <= 0.45 {
        if first >= 4.0 {
            1
        } else if first <= 2.2 {
            3
        } else {
            1
        }
    } else if last > first {
        2
    } else {
        4
    }
}

/// Exact bit-compatible port of TypeScript `computeDeterministicSeed` (UTF-16 code units + FNV-1a).
fn compute_deterministic_seed(tokens: &[ParsedIpaToken]) -> u32 {
    let mut h: u32 = 2166136261;
    for tok in tokens {
        let s: &str = match tok {
            ParsedIpaToken::Syllable(syl) => {
                if !syl.ipa.is_empty() {
                    &syl.ipa
                } else {
                    &syl.raw
                }
            }
            ParsedIpaToken::Pause(p) => &p.raw,
        };
        for cu in s.encode_utf16() {
            h ^= cu as u32;
            h = h.wrapping_mul(16777619);
        }
        h ^= 0x20;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn interpolate_prosody_samples(samples: &[IpaProsodySample], t: f64) -> IpaProsodySample {
    let n = samples.len();
    let first = samples[0];
    if n == 1 || t <= first.t {
        return first;
    }
    let last = samples[n - 1];
    if t >= last.t {
        return last;
    }

    let mut lo = 0usize;
    let mut hi = n - 1;
    while lo + 1 < hi {
        let mid = (lo + hi) >> 1;
        if samples[mid].t <= t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s0 = samples[lo];
    let s1 = samples[hi];
    let dt = (s1.t - s0.t).max(1e-6);
    let u = clamp((t - s0.t) / dt, 0.0, 1.0);
    IpaProsodySample {
        t,
        f0_hz: s0.f0_hz + (s1.f0_hz - s0.f0_hz) * u,
        semitones: s0.semitones + (s1.semitones - s0.semitones) * u,
        rd_delta: s0.rd_delta + (s1.rd_delta - s0.rd_delta) * u,
        tilt_db: s0.tilt_db + (s1.tilt_db - s0.tilt_db) * u,
        creak: s0.creak + (s1.creak - s0.creak) * u,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_trill_trajectory<P, F>(
    knots: &mut Vec<SynthesisKnot>,
    landmarks: &mut Vec<f64>,
    stop_closures: &mut Vec<StopClosureInterval>,
    consonants: &mut Vec<ConsonantDescriptor>,
    push_knot: &mut P,
    base_rd: f64,
    t0: f64,
    t1: f64,
    spec: &IpaConsonantAcousticSpec,
    next_target_form: IpaFormantQuad,
    mut eval_f0_at: F,
) where
    P: FnMut(&mut Vec<SynthesisKnot>, f64, KnotInput),
    F: FnMut(f64) -> (f64, f64, f64),
{
    let dur = (t1 - t0).max(0.036);
    let is_bilabial_trill = spec.base == "ʙ";
    let rate = if spec.trill_rate_hz > 10.0 {
        spec.trill_rate_hz
    } else {
        28.0
    };
    let n_taps: usize = if dur > 0.125 || is_bilabial_trill {
        ((dur * rate).round() as usize).clamp(2, 7)
    } else if spec.base == "r" {
        if dur >= 0.076 {
            3
        } else {
            2
        }
    } else if dur >= 0.092 {
        3
    } else {
        2
    };
    let clos_dur = if is_bilabial_trill {
        clamp(
            0.017 * (dur / (0.048 * n_taps as f64).max(0.095)),
            0.013,
            0.020,
        )
    } else {
        clamp(
            0.012 * (dur / (0.035 * n_taps as f64).max(0.085)),
            0.0085,
            0.0125,
        )
    };
    let open_total = (dur - n_taps as f64 * clos_dur).max(0.016);
    let lead_open = if n_taps >= 3 {
        open_total * 0.16
    } else {
        open_total * 0.22
    };
    let tail_open = if n_taps >= 3 {
        open_total * 0.18
    } else {
        open_total * 0.26
    };
    let inter_open = if n_taps > 1 {
        (open_total - lead_open - tail_open) / (n_taps - 1) as f64
    } else {
        0.0
    };

    let open_form: IpaFormantQuad = if is_bilabial_trill {
        // Bilabial lip trill ʙ keeps deep lip-rounded low F1/F2 throughout the trill cycles
        [
            spec.locus[0] + 65.0,
            0.84 * spec.locus[1] + 0.16 * next_target_form[1],
            0.85 * spec.locus[2] + 0.15 * next_target_form[2],
            spec.locus[3],
        ]
    } else {
        let open_f1 =
            (spec.locus[0] + 125.0).max(0.35 * spec.locus[0] + 0.65 * next_target_form[0]);
        [
            open_f1,
            0.62 * spec.locus[1] + 0.38 * next_target_form[1],
            0.75 * spec.locus[2] + 0.25 * next_target_form[2],
            spec.locus[3],
        ]
    };
    let clos_form: IpaFormantQuad = [
        (spec.locus[0] - 45.0).max(200.0),
        spec.locus[1],
        spec.locus[2],
        spec.locus[3],
    ];

    // Raised fricative trill (e.g. Czech r̝) OR voiceless trill (r̥, ʀ̥, ʙ̥) trill-modulated airflow flutter
    if spec.trill_mod_hz.is_some() && spec.fric_amp > 1e-4 {
        push_consonant_turbulence(
            consonants,
            "fricative",
            "fricative_sib",
            t0,
            t1,
            spec,
            spec.fric_amp,
            TurbulenceExtra {
                attack_ms: Some(12.0),
                release_ms: Some(14.0),
                ..TurbulenceExtra::default()
            },
        );
    } else if !spec.voiced {
        let mut vl_spec = spec.clone();
        vl_spec.trill_mod_hz = Some(rate);
        vl_spec.trill_mod_depth = Some(0.84);
        vl_spec.bp_low = 1400.0;
        vl_spec.bp_high = 6200.0;
        vl_spec.peak1 = 2300.0;
        vl_spec.peak2 = 4100.0;
        push_consonant_turbulence(
            consonants,
            "fricative",
            "fricative",
            t0,
            t1,
            &vl_spec,
            0.22,
            TurbulenceExtra {
                attack_ms: Some(10.0),
                release_ms: Some(12.0),
                ..TurbulenceExtra::default()
            },
        );
    }

    landmarks.push(t0);
    let t_lead_mid = t0 + (0.5 * lead_open).max(0.002);
    let (p_lead_f0, p_lead_tilt, p_lead_amp) = eval_f0_at(t_lead_mid);
    let mut k_lead = KnotInput::new(p_lead_f0, open_form);
    k_lead.av = Some(if spec.voiced { 0.79 * p_lead_amp } else { 0.0 });
    k_lead.ah = Some(if spec.voiced {
        0.0
    } else {
        spec.ah_level.max(0.68)
    });
    k_lead.rd = Some(base_rd + spec.onset_rd_delta);
    k_lead.tilt_db = Some(p_lead_tilt);
    k_lead.voiced_stop = Some(0.0);
    push_knot(knots, t_lead_mid, k_lead);

    let mut cur = t0 + lead_open;
    let v_stop_val = if spec.voiced {
        if is_bilabial_trill {
            0.24
        } else {
            0.06
        }
    } else {
        0.0
    };

    for k in 0..n_taps {
        let c_start = cur;
        let c_end = (c_start + clos_dur).min(t1 - 0.004);
        let c_mid = 0.5 * (c_start + c_end);
        stop_closures.push(StopClosureInterval {
            start: c_start,
            end: c_end,
            fade_in_ms: Some(1.5),
            fade_out_ms: Some(1.5),
            atten_db: Some(if is_bilabial_trill { -32.0 } else { -24.0 }),
        });
        landmarks.push(c_start);
        landmarks.push(c_mid);
        landmarks.push(c_end);

        let (p_clos_f0, p_clos_tilt, p_clos_amp) = eval_f0_at(c_mid);
        let mut k_clos = KnotInput::new(p_clos_f0, clos_form);
        k_clos.av = Some(if spec.voiced { 0.76 * p_clos_amp } else { 0.0 });
        k_clos.ah = Some(if spec.voiced { 0.0 } else { 0.10 });
        k_clos.rd = Some(base_rd - 0.02);
        k_clos.tilt_db = Some(p_clos_tilt + 0.6);
        k_clos.voiced_stop = Some(v_stop_val);
        push_knot(knots, c_mid, k_clos);

        let eff_burst_amp = if !spec.voiced {
            spec.burst_amp.max(0.28)
        } else {
            spec.burst_amp * if is_bilabial_trill { 1.35 } else { 0.78 }
        };
        if eff_burst_amp > 1e-4 && c_end + 0.003 < t1 {
            let b_end = (c_end + spec.burst_sec.clamp(0.003, 0.006)).min(t1 - 0.001);
            push_consonant_turbulence(
                consonants,
                "burst",
                "burst",
                c_end,
                b_end,
                spec,
                eff_burst_amp,
                TurbulenceExtra {
                    burst_peak_mul: Some(if !spec.voiced { 1.35 } else { 0.95 }),
                    ..TurbulenceExtra::default()
                },
            );
        }

        let open_span = if k + 1 < n_taps {
            inter_open
        } else {
            tail_open
        };
        let t_open_mid = c_end + (0.52 * open_span).max(0.002);
        let (p_open_f0, p_open_tilt, p_open_amp) = eval_f0_at(t_open_mid);
        let out_form = if is_bilabial_trill {
            if k + 1 == n_taps {
                blend_ipa_formants(open_form, next_target_form, 0.42)
            } else {
                open_form
            }
        } else if k + 1 == n_taps {
            blend_ipa_formants(open_form, next_target_form, 0.58)
        } else {
            blend_ipa_formants(open_form, next_target_form, 0.35)
        };
        let mut k_open = KnotInput::new(p_open_f0, out_form);
        k_open.av = Some(if spec.voiced { 0.88 * p_open_amp } else { 0.0 });
        k_open.ah = Some(if spec.voiced {
            0.015
        } else {
            spec.ah_level.max(0.68)
        });
        k_open.rd = Some(base_rd + spec.onset_rd_delta);
        k_open.tilt_db = Some(p_open_tilt - 0.4);
        k_open.voiced_stop = Some(0.0);
        push_knot(knots, t_open_mid.min(t1 - 0.0008), k_open);

        cur = c_end + open_span;
    }
    landmarks.push(t1);
}

#[allow(clippy::too_many_arguments)]
fn emit_tap_trajectory<P>(
    knots: &mut Vec<SynthesisKnot>,
    landmarks: &mut Vec<f64>,
    stop_closures: &mut Vec<StopClosureInterval>,
    consonants: &mut Vec<ConsonantDescriptor>,
    push_knot: &mut P,
    base_rd: f64,
    t0: f64,
    t1: f64,
    spec: &IpaConsonantAcousticSpec,
    entry_form: IpaFormantQuad,
    exit_form: IpaFormantQuad,
    f0_hz: f64,
    amp_mul: f64,
    start_voiced: bool,
) where
    P: FnMut(&mut Vec<SynthesisKnot>, f64, KnotInput),
{
    let dur = (t1 - t0).max(0.016);
    let t_mid = 0.5 * (t0 + t1);
    let half_clos = (dur * 0.22).min(0.0052);
    let clos_start = t_mid - half_clos;
    let clos_end = t_mid + half_clos;

    stop_closures.push(StopClosureInterval {
        start: clos_start,
        end: clos_end,
        fade_in_ms: Some(1.5),
        fade_out_ms: Some(1.5),
        atten_db: Some(-24.0),
    });
    landmarks.extend_from_slice(&[t0, clos_start, t_mid, clos_end, t1]);

    if spec.burst_amp > 1e-4 && clos_end + 0.002 < t1 {
        let b_end = (clos_end + spec.burst_sec.clamp(0.003, 0.005)).min(t1);
        push_consonant_turbulence(
            consonants,
            "burst",
            "burst",
            clos_end,
            b_end,
            spec,
            spec.burst_amp * if spec.voiced { 0.72 } else { 1.05 },
            TurbulenceExtra {
                burst_peak_mul: Some(0.85),
                ..TurbulenceExtra::default()
            },
        );
    }

    let mut k0 = KnotInput::new(f0_hz, blend_ipa_formants(entry_form, spec.locus, 0.55));
    k0.av = Some(if spec.voiced {
        (if start_voiced { 0.76 } else { 0.70 }) * amp_mul
    } else {
        0.0
    });
    k0.ah = Some(if spec.voiced {
        0.0
    } else {
        spec.ah_level.max(0.36)
    });
    k0.rd = Some(base_rd);
    k0.w_lat = Some(spec.w_lat);
    k0.lat_zero_hz = spec.lat_zero_hz;
    k0.lat_pole_hz = spec.lat_pole_hz;
    k0.voiced_stop = Some(0.0);
    push_knot(knots, t0 + 0.001, k0);

    let mut km = KnotInput::new(f0_hz, spec.locus);
    km.av = Some(if spec.voiced { 0.76 * amp_mul } else { 0.0 });
    km.ah = Some(if spec.voiced { 0.0 } else { 0.14 });
    km.rd = Some(base_rd - 0.02);
    km.w_lat = Some(spec.w_lat);
    km.lat_zero_hz = spec.lat_zero_hz;
    km.lat_pole_hz = spec.lat_pole_hz;
    km.voiced_stop = Some(if spec.voiced { 0.14 } else { 0.0 });
    push_knot(knots, t_mid, km);

    let mut k1 = KnotInput::new(f0_hz, blend_ipa_formants(spec.locus, exit_form, 0.55));
    k1.av = Some(if spec.voiced { 0.78 * amp_mul } else { 0.0 });
    k1.ah = Some(if spec.voiced {
        0.01
    } else {
        spec.ah_level.max(0.36)
    });
    k1.rd = Some(base_rd);
    k1.w_lat = Some(spec.w_lat * 0.6);
    k1.lat_zero_hz = spec.lat_zero_hz;
    k1.lat_pole_hz = spec.lat_pole_hz;
    k1.voiced_stop = Some(0.0);
    push_knot(knots, t1 - 0.001, k1);
}

fn build_silent_fallback_result(
    tokens: &[ParsedIpaToken],
    overrides: &IpaCompileOverrides,
) -> CompileIpaResult {
    let voice = overrides.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let base_f0 = overrides
        .f0
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| clamp(v, 48.0, 960.0))
        .unwrap_or(
            (if profile.gender == VoiceGender::Male {
                132.0
            } else {
                225.0
            }) * profile.f0_scale,
        );
    let vt_scale = clamp(
        overrides.vt_scale.filter(|v| v.is_finite()).unwrap_or(1.0),
        0.72,
        1.35,
    );
    let speed = clamp(
        overrides.speed.filter(|v| v.is_finite()).unwrap_or(1.0),
        0.5,
        2.5,
    );
    let seed = overrides
        .seed
        .unwrap_or_else(|| compute_deterministic_seed(tokens));
    let dur = 0.14;
    let formants = [500.0, 1500.0, 2500.0, 3800.0];
    let bw = [74.0, 102.0, 148.0, 220.0];
    let make_k = |t: f64| SynthesisKnot {
        t,
        f0: Some(base_f0),
        av: Some(0.0),
        rd: Some(1.25),
        ah: Some(0.0),
        tilt_db: Some(0.0),
        w_nas: Some(0.0),
        nas_zero_hz: Some(1480.0),
        w_lat: Some(0.0),
        voiced_stop: Some(0.0),
        creak: Some(0.0),
        f1: Some(formants[0]),
        f2: Some(formants[1]),
        f3: Some(formants[2]),
        f4: Some(formants[3]),
        bw1: Some(bw[0]),
        bw2: Some(bw[1]),
        bw3: Some(bw[2]),
        bw4: Some(bw[3]),
        ..SynthesisKnot::default()
    };

    CompileIpaResult {
        plan: SynthesisPlan {
            duration: dur,
            voice,
            f0_ref: base_f0,
            vt_scale,
            seed,
            noise_floor_db: overrides.noise_floor_db,
            knots: vec![make_k(0.0), make_k(dur)],
            landmarks: Vec::new(),
            stop_closures: Vec::new(),
            consonants: Vec::new(),
            pitch_smooth_sec: Some(0.0045),
            ..SynthesisPlan::default()
        },
        ground_truth: GroundTruth {
            duration: dur,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: dur,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                ..GroundTruthSyllable::default()
            }],
            phones: vec![GroundTruthPhone {
                xmin: 0.0,
                xmax: dur,
                text: String::new(),
                role: "silence".to_string(),
            }],
            events: Vec::new(),
            target_guide: TargetGuide {
                segments: Vec::new(),
                segment_count: Some(0),
                boundary_count: 0,
                summary: "IPA 音段目标：共 0 个音段（0 条声学边界）".to_string(),
                rule_summary: "静音留空，按各 IPA 音段声学边界切分起止位置".to_string(),
            },
        },
        tokens: tokens.to_vec(),
        meta: CompileIpaMeta {
            lang: "ipa".to_string(),
            voice,
            f0_ref: base_f0,
            vt_scale,
            speed,
            syllable_count: 0,
            has_lexical_tone: false,
            format: overrides.format.unwrap_or(IpaInputFormat::Auto),
        },
    }
}

/// Fallible token-to-plan compiler returning `Err` when no syllable tokens exist.
pub fn try_compile_ipa_from_tokens(
    tokens: &[ParsedIpaToken],
    overrides: Option<&IpaCompileOverrides>,
) -> Result<CompileIpaResult, String> {
    let default_ov = IpaCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);

    let active_syl_tokens: Vec<&ParsedIpaSyllableToken> =
        tokens.iter().filter_map(|t| t.as_syllable()).collect();
    if tokens.is_empty() || active_syl_tokens.is_empty() {
        return Err("Cannot compile IPA utterance: no valid syllable tokens provided.".to_string());
    }

    for syl in &active_syl_tokens {
        for seg in syl
            .onset
            .iter()
            .chain(syl.medial.iter())
            .chain(syl.offglide.iter())
            .chain(syl.coda.iter())
        {
            if seg.category != IpaSegmentCategory::Vowel
                && try_normalize_consonant_base(&seg.base).is_none()
            {
                return Err(format!(
                    "Unknown IPA consonant base '{}' in syllable \"{}\".",
                    seg.base, syl.raw
                ));
            }
        }
        if syl.nucleus.category != IpaSegmentCategory::Vowel
            && !is_known_ipa_vowel_base(&syl.nucleus.base)
            && try_normalize_consonant_base(&syl.nucleus.base).is_none()
        {
            return Err(format!(
                "Unknown IPA consonant base '{}' in syllable \"{}\".",
                syl.nucleus.base, syl.raw
            ));
        }
    }

    let voice = ov.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let base_f0 = ov
        .f0
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| clamp(v, 48.0, 960.0))
        .unwrap_or(
            (if profile.gender == VoiceGender::Male {
                132.0
            } else {
                225.0
            }) * profile.f0_scale,
        );
    let vt_scale = clamp(
        ov.vt_scale.filter(|v| v.is_finite()).unwrap_or(1.0),
        0.72,
        1.35,
    );
    let plan_vt_scale = if matches!(voice, PhoneticsVoice::Female | PhoneticsVoice::Male) {
        vt_scale
    } else {
        clamp(vt_scale / profile.high_formant_scale, 0.75, 1.30)
    };
    let speed = clamp(ov.speed.filter(|v| v.is_finite()).unwrap_or(1.0), 0.5, 2.5);
    let rd_bias = clamp(
        ov.rd_bias.filter(|v| v.is_finite()).unwrap_or(0.0),
        -0.45,
        0.75,
    );
    let tone_range_st = ov
        .tone_range_st
        .filter(|v| v.is_finite())
        .map(|v| clamp(v, 3.0, 20.0))
        .unwrap_or(11.0);
    let use_declination = ov.declination.unwrap_or(true);
    let base_rd = if profile.gender == VoiceGender::Male {
        0.90
    } else {
        0.96
    };
    let default_bw: IpaFormantQuad = if profile.gender == VoiceGender::Male {
        [
            68.0 * profile.bw_scale[0],
            92.0 * profile.bw_scale[1],
            136.0 * profile.bw_scale[2],
            200.0 * profile.bw_scale[3],
        ]
    } else {
        [
            74.0 * profile.bw_scale[0],
            102.0 * profile.bw_scale[1],
            148.0 * profile.bw_scale[2],
            220.0 * profile.bw_scale[3],
        ]
    };

    let cons_speed_mul = if speed >= 1.0 {
        speed.powf(-0.68).max(0.35)
    } else {
        speed.powf(-0.58).min(1.65)
    };
    let vot_speed_mul = if speed >= 1.0 {
        speed.powf(-0.50).max(0.42)
    } else {
        speed.powf(-0.45).min(1.45)
    };
    let vowel_speed_mul = 1.0 / speed;

    let seed = ov
        .seed
        .unwrap_or_else(|| compute_deterministic_seed(tokens));

    // =========================================================================
    // STAGE 1: Segmental Duration Calculation & Schedule Construction
    // =========================================================================
    let lead_sil = clamp(0.065 / speed.powf(0.55), 0.038, 0.095);
    let tail_sil = clamp(0.075 / speed.powf(0.55), 0.042, 0.110);
    let mut cursor = lead_sil;

    let mut planned: Vec<PlannedItem> = Vec::with_capacity(tokens.len());
    let mut schedule: Vec<IpaScheduledItem> = Vec::with_capacity(tokens.len());

    #[derive(Clone, Copy)]
    struct PhrasePosMeta {
        phrase_syl_count: usize,
        syl_idx_in_phrase: usize,
        ends_with_question: bool,
    }
    let mut phrase_pos_by_token_idx: HashMap<usize, PhrasePosMeta> = HashMap::new();
    {
        let mut run_indices: Vec<usize> = Vec::new();
        let flush_run = |run: &mut Vec<usize>,
                         map: &mut HashMap<usize, PhrasePosMeta>,
                         ends_with_question: bool| {
            let cnt = run.len();
            for (k, &tok_idx) in run.iter().enumerate() {
                map.insert(
                    tok_idx,
                    PhrasePosMeta {
                        phrase_syl_count: cnt,
                        syl_idx_in_phrase: k,
                        ends_with_question,
                    },
                );
            }
            run.clear();
        };
        for (i, tk) in tokens.iter().enumerate() {
            match tk {
                ParsedIpaToken::Pause(p) => {
                    flush_run(
                        &mut run_indices,
                        &mut phrase_pos_by_token_idx,
                        p.boundary == IpaBoundaryKind::Question,
                    );
                }
                ParsedIpaToken::Syllable(_) => {
                    run_indices.push(i);
                }
            }
        }
        flush_run(&mut run_indices, &mut phrase_pos_by_token_idx, false);
    }

    for (t_idx, tok_enum) in tokens.iter().enumerate() {
        match tok_enum {
            ParsedIpaToken::Pause(p) => {
                let raw_pause = if p.duration_sec.is_finite() && p.duration_sec > 0.0 {
                    p.duration_sec
                } else if p.boundary == IpaBoundaryKind::Minor {
                    0.095
                } else {
                    0.22
                };
                let pause_dur = (raw_pause / speed.powf(0.72)).max(0.046);
                let t_start = cursor;
                let t_end = cursor + pause_dur;
                planned.push(PlannedItem::Pause { t_start, t_end });
                schedule.push(IpaScheduledItem {
                    token_index: t_idx,
                    token: tok_enum.clone(),
                    t_start,
                    t_end,
                    t_nucleus_start: None,
                });
                cursor += pause_dur;
            }
            ParsedIpaToken::Syllable(tok) => {
                let is_phrase_final = match tokens.get(t_idx + 1) {
                    None => true,
                    Some(ParsedIpaToken::Pause(_)) => true,
                    Some(ParsedIpaToken::Syllable(_)) => false,
                };
                let last_coda = tok.coda.last();
                let is_glottal_coda = matches!(last_coda, Some(c) if c.base == "ʔ");
                let is_unreleased_stop_coda = matches!(
                    last_coda,
                    Some(c)
                        if c.category == IpaSegmentCategory::Stop
                            && c.base != "ʔ"
                            && (c.modifiers.unreleased || tok.tone.is_checked)
                );
                let is_checked = tok.tone.is_checked || is_glottal_coda || is_unreleased_stop_coda;
                let is_neutral = tok.tone.kind == IpaToneKind::Neutral;

                // 1a. Resolve nucleus & medial/offglide targets
                let is_syllabic_cons = tok.nucleus.category != IpaSegmentCategory::Vowel
                    && !is_known_ipa_vowel_base(&tok.nucleus.base);
                let (mut nuc_target, nuc_w_lat, nuc_lat_zero, nuc_lat_pole) = if is_syllabic_cons {
                    let (t, wl) = resolve_syllabic_sonorant_target(&tok.nucleus, voice, vt_scale);
                    let c_sp =
                        resolve_ipa_consonant_spec_for_voice(&tok.nucleus, voice, vt_scale, None);
                    (t, wl, c_sp.lat_zero_hz, c_sp.lat_pole_hz)
                } else {
                    (
                        resolve_ipa_vowel_target_for_voice(&tok.nucleus, voice, vt_scale),
                        0.0,
                        None,
                        None,
                    )
                };
                nuc_target.formants = apply_formant_shift(nuc_target.formants, ov.formant_shift);

                let medial_resolved: Vec<(IpaVowelAcousticTarget, f64)> = tok
                    .medial
                    .iter()
                    .map(|m_seg| {
                        glide_seg_to_vowel_target(
                            m_seg,
                            voice,
                            vt_scale,
                            Some(nuc_target.formants),
                            ov.formant_shift,
                        )
                    })
                    .collect();

                let mut offglide_resolved: Vec<(IpaVowelAcousticTarget, f64)> =
                    Vec::with_capacity(tok.offglide.len());
                let mut prev_voc_form = nuc_target.formants;
                for o_seg in &tok.offglide {
                    let (mut raw_off, raw_w_lat) = glide_seg_to_vowel_target(
                        o_seg,
                        voice,
                        vt_scale,
                        Some(prev_voc_form),
                        ov.formant_shift,
                    );
                    let relaxed_form = if is_tense_close_offglide(&o_seg.base) {
                        blend_ipa_formants(raw_off.formants, prev_voc_form, 0.30)
                    } else {
                        raw_off.formants
                    };
                    raw_off.formants = relaxed_form;
                    offglide_resolved.push((raw_off, raw_w_lat));
                    prev_voc_form = relaxed_form;
                }

                let first_vocalic_formants = medial_resolved
                    .first()
                    .map(|(t, _)| t.formants)
                    .unwrap_or(nuc_target.formants);
                let last_vocalic_formants = offglide_resolved
                    .last()
                    .map(|(t, _)| t.formants)
                    .unwrap_or(nuc_target.formants);

                // 1b. Plan onset consonant cluster
                let cluster_scale = if tok.onset.len() >= 3 {
                    0.68
                } else if tok.onset.len() == 2 {
                    0.78
                } else {
                    1.0
                };
                let eff_cons_scale = (cons_speed_mul * cluster_scale).max(0.35);

                let mut reversed_specs: Vec<IpaConsonantAcousticSpec> =
                    Vec::with_capacity(tok.onset.len());
                let mut lookahead_form = first_vocalic_formants;
                for c_seg in tok.onset.iter().rev() {
                    let sp = resolve_ipa_consonant_spec_for_voice(
                        c_seg,
                        voice,
                        vt_scale,
                        Some(lookahead_form),
                    );
                    if sp.locus_weight > 0.05 {
                        lookahead_form = sp.locus;
                    }
                    reversed_specs.push(sp);
                }
                reversed_specs.reverse();
                let onset_specs = reversed_specs;

                let mut onset_items: Vec<PlannedOnsetItem> = Vec::with_capacity(tok.onset.len());
                let mut onset_total_dur = 0.0;
                for (k, c_seg) in tok.onset.iter().enumerate() {
                    let sp = onset_specs[k].clone();
                    let post_sibilant_unasp = k > 0
                        && is_sibilant_base(&tok.onset[k - 1].base)
                        && !c_seg.modifiers.aspirated
                        && !sp.voiced;

                    let mut closure_dur = 0.0;
                    let mut prenasal_dur = 0.0;
                    let mut burst_dur = 0.0;
                    let mut fric_dur = 0.0;
                    let mut vot_dur = 0.0;
                    let dur_sec: f64;

                    match sp.category {
                        IpaSegmentCategory::Stop => {
                            if sp.base == "ʔ" {
                                closure_dur = (sp.closure_sec * eff_cons_scale * 0.78).max(0.018);
                                dur_sec = closure_dur;
                            } else {
                                let total_clos =
                                    (sp.closure_sec * eff_cons_scale).max(0.35 * sp.closure_sec);
                                let is_prenasal = is_prenasal_base(&c_seg.base)
                                    || (sp.voiced && sp.w_nas >= 0.55);
                                if is_prenasal {
                                    prenasal_dur = total_clos * 0.56;
                                    closure_dur = total_clos * 0.44;
                                } else {
                                    closure_dur = total_clos;
                                }
                                burst_dur = sp.burst_sec;
                                if sp.transient_mode.as_deref() == Some("click")
                                    && sp.fric_sec > 0.0
                                {
                                    fric_dur =
                                        (sp.fric_sec * eff_cons_scale).max(0.35 * sp.fric_sec);
                                }
                                let raw_vot = if post_sibilant_unasp {
                                    sp.vot_sec.min(0.012)
                                } else {
                                    sp.vot_sec
                                };
                                vot_dur = if raw_vot > 0.0 {
                                    (raw_vot
                                        * vot_speed_mul
                                        * if tok.onset.len() > 1 { 0.88 } else { 1.0 })
                                    .max(0.35 * raw_vot)
                                } else {
                                    0.0
                                };
                                if sp.nasal_release || sp.lateral_release {
                                    vot_dur = vot_dur.max(0.030 * eff_cons_scale);
                                }
                                dur_sec =
                                    prenasal_dur + closure_dur + burst_dur + fric_dur + vot_dur;
                            }
                        }
                        IpaSegmentCategory::Affricate => {
                            closure_dur =
                                (sp.closure_sec * eff_cons_scale).max(0.35 * sp.closure_sec);
                            burst_dur = sp.burst_sec;
                            fric_dur = (sp.fric_sec * eff_cons_scale).max(0.35 * sp.fric_sec);
                            vot_dur = if sp.vot_sec > 0.0 {
                                (sp.vot_sec * vot_speed_mul).max(0.35 * sp.vot_sec)
                            } else {
                                0.0
                            };
                            if matches!(sp.base.as_str(), "tɬ" | "dɮ") && !sp.ejective {
                                vot_dur = vot_dur.max(0.016);
                            }
                            dur_sec = closure_dur + fric_dur + vot_dur;
                        }
                        IpaSegmentCategory::Fricative => {
                            fric_dur = if sp.base == "ɦ" {
                                clamp(sp.fric_sec * eff_cons_scale, 0.036, 0.055)
                            } else {
                                (sp.fric_sec * eff_cons_scale).max(0.35 * sp.fric_sec)
                            };
                            if matches!(sp.base.as_str(), "ɬ" | "ɮ") {
                                vot_dur = 0.016;
                            }
                            dur_sec = fric_dur + vot_dur;
                        }
                        IpaSegmentCategory::Trill => {
                            let rate = if sp.trill_rate_hz > 0.0 {
                                sp.trill_rate_hz
                            } else {
                                28.0
                            };
                            let min_trill = if speed <= 1.15 {
                                0.098
                            } else {
                                (0.35 * sp.hold_sec).max(2.0 / rate.max(22.0))
                            };
                            dur_sec = (sp.hold_sec * eff_cons_scale.max(0.55)).max(min_trill);
                        }
                        IpaSegmentCategory::Tap => {
                            dur_sec = clamp(
                                sp.hold_sec * clamp(cons_speed_mul, 0.72, 1.15),
                                0.020,
                                0.032,
                            );
                        }
                        _ => {
                            let raw_hold = (sp.hold_sec * eff_cons_scale).max(0.35 * sp.hold_sec);
                            dur_sec = if sp.base == "ɥ" && speed <= 1.05 {
                                raw_hold.max(0.058)
                            } else {
                                raw_hold
                            };
                        }
                    }

                    onset_items.push(PlannedOnsetItem {
                        seg: c_seg.clone(),
                        spec: sp,
                        dur_sec,
                        closure_dur,
                        prenasal_dur,
                        burst_dur,
                        fric_dur,
                        vot_dur,
                    });
                    onset_total_dur += dur_sec;
                }

                // 1c. Plan vocalic rhyme (medial + nucleus + offglide)
                let base_nuc_sec = if is_syllabic_cons {
                    0.162
                } else if is_lax_short_vowel(&tok.nucleus.base) {
                    0.148
                } else {
                    0.176
                };
                let has_labiopalatal_medial = tok.medial.iter().any(|m| m.base == "ɥ");
                let medial_base_add = if has_labiopalatal_medial { 0.048 } else { 0.0 };
                let offglide_base_add = match tok.offglide.len() {
                    0 => 0.0,
                    1 => 0.044,
                    _ => 0.068,
                };
                let mut raw_vocalic_sec =
                    (base_nuc_sec + medial_base_add + offglide_base_add) * nuc_target.duration_mul;

                if is_checked {
                    raw_vocalic_sec *= 0.52;
                } else if is_neutral {
                    raw_vocalic_sec *= 0.58;
                }
                if tok.stress == 1 {
                    raw_vocalic_sec *= 1.20;
                } else if tok.stress == 2 {
                    raw_vocalic_sec *= 1.06;
                }
                if is_phrase_final {
                    raw_vocalic_sec *= if is_checked {
                        1.06
                    } else if is_neutral {
                        1.05
                    } else {
                        1.18
                    };
                } else if let Some(p_meta) = phrase_pos_by_token_idx.get(&t_idx) {
                    if p_meta.phrase_syl_count >= 3 && tok.stress == 0 && !is_checked && !is_neutral
                    {
                        let idx_in_phr = p_meta.syl_idx_in_phrase;
                        let n_phr = p_meta.phrase_syl_count;
                        let is_penultimate_weak = idx_in_phr + 2 == n_phr && n_phr >= 4;
                        let foot_elastic_mul = if is_penultimate_weak {
                            0.92
                        } else if idx_in_phr == 0 {
                            1.05
                        } else if idx_in_phr % 2 == 1 {
                            1.07
                        } else {
                            0.93
                        };
                        raw_vocalic_sec *= foot_elastic_mul;
                    }
                }

                let min_vocalic_sec = if is_checked {
                    0.036
                } else if is_neutral {
                    0.040
                } else {
                    0.046
                };
                let total_vocalic_dur = (raw_vocalic_sec * vowel_speed_mul).max(min_vocalic_sec);

                let mut vocalic_nodes: Vec<ResolvedVocalicNode> = Vec::new();
                let mut rem_voc_dur = total_vocalic_dur;
                if !medial_resolved.is_empty() {
                    let med_share = clamp(
                        (if has_labiopalatal_medial { 0.30 } else { 0.22 })
                            * medial_resolved.len() as f64,
                        0.18,
                        0.42,
                    );
                    let min_med_total = if has_labiopalatal_medial && !is_checked {
                        (total_vocalic_dur * 0.45).min((0.059 * vowel_speed_mul).max(0.059))
                    } else {
                        0.0
                    };
                    let med_total = (total_vocalic_dur * med_share).max(min_med_total);
                    let per_med = med_total / medial_resolved.len() as f64;
                    for (m, &(m_target, m_w_lat)) in medial_resolved.iter().enumerate() {
                        vocalic_nodes.push(ResolvedVocalicNode {
                            seg: tok.medial[m].clone(),
                            target: m_target,
                            w_lat: m_w_lat,
                            lat_zero_hz: None,
                            lat_pole_hz: None,
                            is_syllabic_consonant: false,
                            role: "medial",
                            dur_sec: per_med,
                        });
                    }
                    rem_voc_dur -= med_total;
                }

                if !offglide_resolved.is_empty() {
                    let nuc_dur = rem_voc_dur * 0.54;
                    let off_total = rem_voc_dur - nuc_dur;
                    vocalic_nodes.push(ResolvedVocalicNode {
                        seg: tok.nucleus.clone(),
                        target: nuc_target,
                        w_lat: nuc_w_lat,
                        lat_zero_hz: nuc_lat_zero,
                        lat_pole_hz: nuc_lat_pole,
                        is_syllabic_consonant: is_syllabic_cons,
                        role: if is_syllabic_cons {
                            "syllabic_consonant"
                        } else {
                            "vowel"
                        },
                        dur_sec: nuc_dur,
                    });
                    let per_off = off_total / offglide_resolved.len() as f64;
                    for (o, &(o_target, o_w_lat)) in offglide_resolved.iter().enumerate() {
                        vocalic_nodes.push(ResolvedVocalicNode {
                            seg: tok.offglide[o].clone(),
                            target: o_target,
                            w_lat: o_w_lat,
                            lat_zero_hz: None,
                            lat_pole_hz: None,
                            is_syllabic_consonant: false,
                            role: "offglide",
                            dur_sec: per_off,
                        });
                    }
                } else {
                    vocalic_nodes.push(ResolvedVocalicNode {
                        seg: tok.nucleus.clone(),
                        target: nuc_target,
                        w_lat: nuc_w_lat,
                        lat_zero_hz: nuc_lat_zero,
                        lat_pole_hz: nuc_lat_pole,
                        is_syllabic_consonant: is_syllabic_cons,
                        role: if is_syllabic_cons {
                            "syllabic_consonant"
                        } else {
                            "vowel"
                        },
                        dur_sec: rem_voc_dur,
                    });
                }

                // 1d. Plan coda segments
                let coda_cluster_scale = if tok.coda.len() >= 2 { 0.78 } else { 1.0 };
                let mut coda_items: Vec<PlannedCodaItem> = Vec::with_capacity(tok.coda.len());
                let mut coda_total_dur = 0.0;
                let mut voiced_coda_ext_dur = 0.0;
                let mut all_prev_coda_voiced = true;

                for (k, c_seg) in tok.coda.iter().enumerate() {
                    let sp = resolve_ipa_consonant_spec_for_voice(
                        c_seg,
                        voice,
                        vt_scale,
                        Some(last_vocalic_formants),
                    );
                    let is_last_coda = k + 1 == tok.coda.len();
                    let is_glot = sp.base == "ʔ";
                    // Cross-syllable geminate CC merging (e.g. /ˈfat.to/ -> single unified closure + single release burst)
                    let is_geminate_merged = is_last_coda
                        && !is_glot
                        && matches!(
                            sp.category,
                            IpaSegmentCategory::Stop | IpaSegmentCategory::Affricate
                        )
                        && matches!(
                            tokens.get(t_idx + 1),
                            Some(ParsedIpaToken::Syllable(next_tok))
                                if next_tok.onset.first().is_some_and(|no| {
                                    no.base == c_seg.base && no.voiced == c_seg.voiced
                                })
                        );
                    let is_unrel_stop = (sp.category == IpaSegmentCategory::Stop
                        && !is_glot
                        && (c_seg.modifiers.unreleased || (is_last_coda && tok.tone.is_checked)))
                        || is_geminate_merged;

                    let dur_sec = if is_glot {
                        (0.038 * cons_speed_mul.max(0.45)).max(0.022)
                    } else if is_unrel_stop {
                        (0.044 * cons_speed_mul.max(0.45)).max(0.024)
                    } else {
                        match sp.category {
                            IpaSegmentCategory::Nasal
                            | IpaSegmentCategory::Liquid
                            | IpaSegmentCategory::Glide => {
                                let base_hold = sp.hold_sec.max(0.062);
                                let pros_mul = if is_checked {
                                    0.62
                                } else if is_neutral {
                                    0.68
                                } else if is_phrase_final {
                                    1.12
                                } else {
                                    1.0
                                };
                                (base_hold * pros_mul * cons_speed_mul * coda_cluster_scale)
                                    .max(0.35 * base_hold)
                            }
                            IpaSegmentCategory::Trill => {
                                let rate = if sp.trill_rate_hz > 0.0 {
                                    sp.trill_rate_hz
                                } else {
                                    28.0
                                };
                                let min_trill = if speed <= 1.15 {
                                    0.096
                                } else {
                                    (0.35 * sp.hold_sec).max(2.0 / rate.max(22.0))
                                };
                                (sp.hold_sec * cons_speed_mul.max(0.55)).max(min_trill)
                            }
                            IpaSegmentCategory::Tap => clamp(
                                sp.hold_sec * clamp(cons_speed_mul, 0.72, 1.15),
                                0.020,
                                0.032,
                            ),
                            IpaSegmentCategory::Stop => {
                                let clos =
                                    (sp.closure_sec * 0.85 * cons_speed_mul * coda_cluster_scale)
                                        .max(0.022);
                                clos + sp.burst_sec + 0.012
                            }
                            IpaSegmentCategory::Affricate => {
                                let clos =
                                    (sp.closure_sec * 0.80 * cons_speed_mul * coda_cluster_scale)
                                        .max(0.020);
                                let fric =
                                    (sp.fric_sec * 0.82 * cons_speed_mul * coda_cluster_scale)
                                        .max(0.022);
                                clos + fric
                            }
                            _ => (sp.fric_sec * 0.82 * cons_speed_mul * coda_cluster_scale)
                                .max(0.35 * sp.fric_sec),
                        }
                    };

                    if all_prev_coda_voiced && sp.voiced && !is_unrel_stop && !is_glot {
                        voiced_coda_ext_dur += dur_sec;
                    } else {
                        all_prev_coda_voiced = false;
                    }

                    coda_items.push(PlannedCodaItem {
                        seg: c_seg.clone(),
                        spec: sp,
                        dur_sec,
                        is_unreleased_stop: is_unrel_stop,
                        is_glottal_stop: is_glot,
                    });
                    coda_total_dur += dur_sec;
                }

                let t_start = cursor;
                let t_nucleus_start = t_start + onset_total_dur;
                let t_vocalic_end = t_nucleus_start + total_vocalic_dur;
                let t_voiced_end = t_vocalic_end + voiced_coda_ext_dur;
                let t_end = t_vocalic_end + coda_total_dur;

                let prep_formants = match onset_items.first() {
                    Some(first_onset) if first_onset.spec.locus_weight > 0.05 => {
                        blend_ipa_formants(
                            first_vocalic_formants,
                            first_onset.spec.locus,
                            first_onset.spec.locus_weight,
                        )
                    }
                    _ => first_vocalic_formants,
                };
                let onset_f0_perturb_st = onset_items
                    .last()
                    .map(|last| last.spec.f0_perturb_st)
                    .unwrap_or(0.0);

                planned.push(PlannedItem::Syllable(PlannedSyllable {
                    token_index: t_idx,
                    token: tok.clone(),
                    t_start,
                    t_nucleus_start,
                    t_vocalic_end,
                    t_voiced_end,
                    t_end,
                    is_phrase_final,
                    is_checked,
                    is_neutral,
                    onset_items,
                    vocalic_nodes,
                    coda_items,
                    prep_formants,
                    onset_f0_perturb_st,
                }));
                schedule.push(IpaScheduledItem {
                    token_index: t_idx,
                    token: tok_enum.clone(),
                    t_start,
                    t_end,
                    t_nucleus_start: Some(t_nucleus_start),
                });
                cursor = t_end;
            }
        }
    }

    let total_duration = cursor + tail_sil;

    // =========================================================================
    // STAGE 2: Prosody Plan Evaluation & Continuous Klatt-LF Knot Compilation
    // =========================================================================
    let prosody = build_ipa_prosody_plan(
        &schedule,
        IpaProsodyOptions {
            f0_ref: base_f0,
            tone_range_st: ov.tone_range_st,
            declination: ov.declination,
            sandhi_mode: ov.sandhi_mode,
            prosody_context: ov.prosody_context,
        },
    );

    let mut span_by_token_index: HashMap<usize, &IpaSyllableProsodySpan> = HashMap::new();
    for sp in &prosody.spans {
        span_by_token_index.insert(sp.token_index, sp);
    }

    let total_syl_count = active_syl_tokens.len();
    let mut seen_syl_counter = 0usize;

    let eval_prosody_for_syllable =
        |p_syl: &PlannedSyllable, syl_seq_idx: usize, t: f64| -> (f64, f64, f64, f64, f64, f64) {
            let span = span_by_token_index.get(&p_syl.token_index).copied();
            let amp_mul = if let Some(sp) = span {
                clamp(sp.amplitude_mul, 0.65, 1.25)
            } else if p_syl.token.stress == 1 {
                1.08
            } else {
                1.0
            };

            if let Some(sp) = span.filter(|s| s.samples.len() > 2) {
                let samp = interpolate_prosody_samples(&sp.samples, t);
                return (
                    clamp(samp.f0_hz, 45.0, 980.0),
                    samp.semitones,
                    samp.rd_delta,
                    samp.tilt_db,
                    samp.creak,
                    amp_mul,
                );
            }

            let tok = &p_syl.token;
            let targets = tok.tone.surface_targets();
            let v_start = p_syl.t_nucleus_start;
            let v_span = (p_syl.t_voiced_end - v_start).max(0.018);
            let u = clamp((t - v_start) / v_span, 0.0, 1.0);

            let mut st = if targets.len() >= 3 {
                let st0 = chao_level_to_semitones(targets[0], Some(tone_range_st));
                let st1 = chao_level_to_semitones(targets[1], Some(tone_range_st));
                let st2 = chao_level_to_semitones(*targets.last().unwrap(), Some(tone_range_st));
                let pivot = 0.46;
                if u <= pivot {
                    st0 + (st1 - st0) * cos_smooth(u / pivot)
                } else {
                    st1 + (st2 - st1) * cos_smooth((u - pivot) / (1.0 - pivot))
                }
            } else if targets.len() == 2 {
                let st0 = chao_level_to_semitones(targets[0], Some(tone_range_st));
                let st1 = chao_level_to_semitones(targets[1], Some(tone_range_st));
                st0 + (st1 - st0) * cos_smooth(u)
            } else if targets.len() == 1 {
                chao_level_to_semitones(targets[0], Some(tone_range_st))
            } else if let Some(sp) = span.filter(|s| !s.samples.is_empty()) {
                interpolate_prosody_samples(&sp.samples, t).semitones
            } else if tok.stress == 1 {
                1.8 - 1.2 * u
            } else {
                -0.4 - 0.8 * u
            };

            if use_declination && total_syl_count > 1 {
                let prog = (syl_seq_idx as f64 + u) / total_syl_count as f64;
                st -= 1.35 * prog;
            }

            let f0_hz = clamp(base_f0 * 2.0_f64.powf(st / 12.0), 48.0, 960.0);
            let mut tilt_db = if p_syl.is_neutral {
                2.8 + 1.2 * u
            } else if tok.stress == 1 || st > 2.2 {
                -1.4 - 0.35 * clamp((st - 1.5) / 3.5, 0.0, 1.0)
            } else if st < -2.2 {
                1.0 + 0.5 * clamp((-st - 2.2) / 3.0, 0.0, 1.0)
            } else {
                0.0
            };
            if p_syl.is_phrase_final && u > 0.74 && !p_syl.is_checked {
                let u_tail = (u - 0.74) / 0.26;
                tilt_db = tilt_db * (1.0 - cos_smooth(u_tail)) + 3.6 * cos_smooth(u_tail);
            }

            let low_creak = if st < -3.6 {
                0.24 * clamp((-st - 3.6) / 2.2, 0.0, 1.0) * (PI * u).sin()
            } else {
                0.0
            };
            let rd_delta = if p_syl.is_neutral {
                0.08
            } else if st > 2.5 {
                -0.04
            } else if st < -3.0 {
                0.05
            } else {
                0.0
            };

            (f0_hz, st, rd_delta, tilt_db, low_creak, amp_mul)
        };

    let mut knots: Vec<SynthesisKnot> = Vec::new();
    let mut landmarks: Vec<f64> = Vec::new();
    let mut stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut raw_syllables_gt: Vec<GroundTruthSyllable> = Vec::new();
    let mut phones_gt: Vec<GroundTruthPhone> = Vec::new();
    let mut events_gt: Vec<GroundTruthEvent> = Vec::new();
    let mut guide_segments: Vec<TargetGuideSegment> = Vec::new();

    let mut push_knot = |knots_vec: &mut Vec<SynthesisKnot>, raw_t: f64, props: KnotInput| {
        let min_t = knots_vec.last().map(|k| k.t + 1e-4).unwrap_or(0.0);
        let t = if !knots_vec.is_empty() && raw_t < min_t {
            min_t
        } else {
            raw_t.max(0.0)
        };
        let bw = props.bandwidths.unwrap_or(default_bw);
        knots_vec.push(SynthesisKnot {
            t,
            f0: Some(clamp(props.f0, 45.0, 980.0)),
            av: Some(clamp(props.av.unwrap_or(0.0), 0.0, 1.15)),
            rd: Some(clamp(
                props.rd.unwrap_or(base_rd) + profile.rd_offset + rd_bias,
                0.52,
                2.45,
            )),
            ah: Some(clamp(props.ah.unwrap_or(0.0), 0.0, 1.15)),
            breathy_ah: props.breathy_ah.map(|v| clamp(v, 0.0, 1.0)),
            tilt_db: Some(clamp(props.tilt_db.unwrap_or(0.0), -5.0, 10.0)),
            w_nas: Some(clamp(props.w_nas.unwrap_or(0.0), 0.0, 1.0)),
            nas_zero_hz: Some(props.nas_zero_hz.unwrap_or(1480.0)),
            nas_zero_direct: props.nas_zero_direct,
            nas_pole2_hz: props.nas_pole2_hz,
            nas_zero2_hz: props.nas_zero2_hz,
            w_lat: Some(clamp(props.w_lat.unwrap_or(0.0), 0.0, 1.0)),
            lat_zero_hz: props.lat_zero_hz,
            lat_pole_hz: props.lat_pole_hz,
            voiced_stop: Some(clamp(props.voiced_stop.unwrap_or(0.0), 0.0, 1.0)),
            creak: Some(clamp(props.creak.unwrap_or(0.0), 0.0, 1.0)),
            creak_irregularity: props.creak_irregularity.map(|v| clamp(v, 0.0, 1.0)),
            subharmonic_mix: props.subharmonic_mix.map(|v| clamp(v, 0.0, 1.0)),
            f1: Some(props.formants[0]),
            f2: Some(props.formants[1]),
            f3: Some(props.formants[2]),
            f4: Some(props.formants[3]),
            bw1: Some(bw[0]),
            bw2: Some(bw[1]),
            bw3: Some(bw[2]),
            bw4: Some(bw[3]),
            ..SynthesisKnot::default()
        });
    };

    let add_phone =
        |phones_vec: &mut Vec<GroundTruthPhone>, xmin: f64, xmax: f64, text: &str, role: &str| {
            let start = phones_vec.last().map(|p| p.xmax).unwrap_or(xmin);
            let end = xmax.max(start + 1e-4);
            phones_vec.push(GroundTruthPhone {
                xmin: start,
                xmax: end,
                text: text.to_string(),
                role: role.to_string(),
            });
        };

    let add_event = |events_vec: &mut Vec<GroundTruthEvent>, t: f64, kind: &str, label: String| {
        events_vec.push(GroundTruthEvent {
            t: clamp(t, 0.0, total_duration),
            kind: kind.to_string(),
            label,
        });
    };

    let apply_vowel_high_pitch_f1_guard =
        |formants: IpaFormantQuad, f0_hz: f64, av_val: f64| -> IpaFormantQuad {
            if f0_hz > 260.0 && av_val > 0.04 {
                let f1_floor = 1.065 * f0_hz;
                let f1_safe = (formants[1] - 180.0).min(smooth_max_hz(formants[0], f1_floor, 0.08));
                [f1_safe, formants[1], formants[2], formants[3]]
            } else {
                formants
            }
        };

    let find_next_planned_syllable = |from_idx: usize| -> Option<(&PlannedSyllable, usize)> {
        let mut seq = 0usize;
        for (i, it) in planned.iter().enumerate() {
            if let PlannedItem::Syllable(syl) = it {
                if i >= from_idx {
                    return Some((syl, seq));
                }
                seq += 1;
            }
        }
        None
    };

    let (first_syl, _) = find_next_planned_syllable(0).expect("at least 1 syllable exists");
    let (first_prep_f0, _, _, first_prep_tilt, _, _) =
        eval_prosody_for_syllable(first_syl, 0, first_syl.t_nucleus_start);
    let first_onset_f0 = clamp(
        first_prep_f0 * 2.0_f64.powf(first_syl.onset_f0_perturb_st / 12.0),
        48.0,
        960.0,
    );

    {
        let mut k0 = KnotInput::new(first_onset_f0, first_syl.prep_formants);
        k0.av = Some(0.0);
        k0.ah = Some(0.0);
        k0.rd = Some(1.25);
        k0.tilt_db = Some(first_prep_tilt);
        push_knot(&mut knots, 0.0, k0);

        let t_pre_lead = (lead_sil - (lead_sil * 0.55).max(0.028)).max(0.004);
        let mut k1 = KnotInput::new(first_onset_f0, first_syl.prep_formants);
        k1.av = Some(0.0);
        k1.ah = Some(0.0);
        k1.rd = Some(1.18);
        k1.tilt_db = Some(first_prep_tilt);
        push_knot(&mut knots, t_pre_lead, k1);

        let mut k2 = KnotInput::new(first_onset_f0, first_syl.prep_formants);
        k2.av = Some(0.0);
        k2.ah = Some(0.0);
        k2.rd = Some(1.12);
        k2.tilt_db = Some(first_prep_tilt);
        push_knot(&mut knots, lead_sil - 0.002, k2);
    }
    add_phone(&mut phones_gt, 0.0, lead_sil, "", "silence");

    let mut prev_exit_f0 = first_onset_f0;
    let mut prev_exit_formants = first_syl.prep_formants;
    let mut prev_ended_voiced = false;
    let mut prev_was_open_word_final = false;

    for (p_idx, item) in planned.iter().enumerate() {
        match item {
            PlannedItem::Pause { t_start, t_end } => {
                let t_p0 = *t_start;
                let t_p1 = *t_end;
                let pause_dur = t_p1 - t_p0;

                let t_hold = t_p0 + (pause_dur * 0.20).min(0.018);
                let mut kh = KnotInput::new(prev_exit_f0, prev_exit_formants);
                kh.av = Some(0.0);
                kh.ah = Some(0.0);
                kh.rd = Some(1.30);
                kh.tilt_db = Some(4.2);
                push_knot(&mut knots, t_hold, kh);

                if let Some((next_syl, next_seq_idx)) = find_next_planned_syllable(p_idx + 1) {
                    let (next_f0, _, _, next_tilt, _, _) =
                        eval_prosody_for_syllable(next_syl, next_seq_idx, next_syl.t_nucleus_start);
                    let next_target_f0 = clamp(
                        next_f0 * 2.0_f64.powf(next_syl.onset_f0_perturb_st / 12.0),
                        48.0,
                        960.0,
                    );
                    let lead_window = (pause_dur * 0.52).min(0.065).max(0.027);
                    let t_prep = (t_p1 - lead_window).max(t_hold + 0.004);
                    if t_prep < t_p1 - 0.004 {
                        let mut kp = KnotInput::new(next_target_f0, next_syl.prep_formants);
                        kp.av = Some(0.0);
                        kp.ah = Some(0.0);
                        kp.rd = Some(1.20);
                        kp.tilt_db = Some(next_tilt);
                        push_knot(&mut knots, t_prep, kp);
                    }
                    let mut ke = KnotInput::new(next_target_f0, next_syl.prep_formants);
                    ke.av = Some(0.0);
                    ke.ah = Some(0.0);
                    ke.rd = Some(1.14);
                    ke.tilt_db = Some(next_tilt);
                    push_knot(&mut knots, t_p1 - 0.002, ke);
                    prev_exit_f0 = next_target_f0;
                    prev_exit_formants = next_syl.prep_formants;
                }

                add_phone(&mut phones_gt, t_p0, t_p1, "", "silence");
                prev_ended_voiced = false;
                prev_was_open_word_final = false;
            }
            PlannedItem::Syllable(p_syl) => {
                let syl_seq_idx = seen_syl_counter;
                seen_syl_counter += 1;
                let tok = &p_syl.token;
                let first_voc_form = p_syl.vocalic_nodes[0].target.formants;
                let (nuc_pros_f0, _, _, nuc_pros_tilt, _, _) =
                    eval_prosody_for_syllable(p_syl, syl_seq_idx, p_syl.t_nucleus_start);

                // ===============================================================
                // 2A. Synthesize Onset Consonant Cluster
                // ===============================================================
                let mut c_cursor = p_syl.t_start;
                for (k, o_item) in p_syl.onset_items.iter().enumerate() {
                    let sp = &o_item.spec;
                    let t_c0 = c_cursor;
                    let t_c1 = c_cursor + o_item.dur_sec;
                    let next_target_form = if k + 1 < p_syl.onset_items.len() {
                        p_syl.onset_items[k + 1].spec.locus
                    } else {
                        first_voc_form
                    };
                    let coart_locus = if sp.locus_weight > 0.05 {
                        blend_ipa_formants(next_target_form, sp.locus, sp.locus_weight)
                    } else {
                        next_target_form
                    };

                    let (c_pros_f0, _, _, _, _, c_pros_amp) =
                        eval_prosody_for_syllable(p_syl, syl_seq_idx, t_c0);
                    let f0_onset = clamp(
                        c_pros_f0 * 2.0_f64.powf(sp.f0_perturb_st / 12.0),
                        48.0,
                        960.0,
                    );

                    match sp.category {
                        IpaSegmentCategory::Stop => {
                            if sp.base == "ʔ" {
                                landmarks.push(t_c0);
                                stop_closures.push(StopClosureInterval {
                                    start: t_c0,
                                    end: t_c1,
                                    ..StopClosureInterval::default()
                                });
                                let mut ka = KnotInput::new(f0_onset, next_target_form);
                                ka.av = Some(0.0);
                                ka.ah = Some(0.0);
                                ka.rd = Some(0.74);
                                ka.creak = Some(0.14);
                                ka.creak_irregularity = Some(0.45);
                                push_knot(&mut knots, t_c0 + 0.002, ka);

                                let mut kb = KnotInput::new(f0_onset, next_target_form);
                                kb.av = Some(0.0);
                                kb.ah = Some(0.0);
                                kb.rd = Some(0.76);
                                kb.creak = Some(0.14);
                                kb.creak_irregularity = Some(0.45);
                                push_knot(&mut knots, t_c1 - 0.001, kb);

                                landmarks.push(t_c1);
                                add_event(
                                    &mut events_gt,
                                    t_c1,
                                    "喉塞除阻",
                                    format!("{} 声门开启", o_item.seg.raw),
                                );
                            } else {
                                let mut t_oral_start = t_c0;
                                if o_item.prenasal_dur > 0.004 {
                                    t_oral_start = t_c0 + o_item.prenasal_dur;
                                    landmarks.push(t_c0);
                                    let mut kp0 = KnotInput::new(f0_onset, coart_locus);
                                    kp0.av = Some(0.72 * c_pros_amp);
                                    kp0.ah = Some(0.0);
                                    kp0.rd = Some(base_rd + 0.04);
                                    kp0.w_nas = Some(sp.w_nas);
                                    kp0.nas_zero_hz = Some(sp.nas_zero_hz);
                                    push_knot(&mut knots, t_c0 + 0.002, kp0);

                                    let mut kp1 = KnotInput::new(f0_onset, coart_locus);
                                    kp1.av = Some(0.68 * c_pros_amp);
                                    kp1.ah = Some(0.0);
                                    kp1.rd = Some(base_rd + 0.02);
                                    kp1.w_nas = Some(sp.w_nas * 0.85);
                                    kp1.nas_zero_hz = Some(sp.nas_zero_hz);
                                    push_knot(&mut knots, t_oral_start - 0.002, kp1);
                                    add_event(
                                        &mut events_gt,
                                        t_c0,
                                        "鼻冠起始",
                                        format!("{} 鼻音段", o_item.seg.raw),
                                    );
                                }

                                let t_release = t_oral_start + o_item.closure_dur;
                                landmarks.push(t_oral_start);
                                stop_closures.push(StopClosureInterval {
                                    start: t_oral_start,
                                    end: t_release,
                                    ..StopClosureInterval::default()
                                });

                                let raw_bar_av =
                                    if sp.voiced && sp.phonation == IpaPhonationMode::Breathy {
                                        if tok.word_initial {
                                            0.0
                                        } else if prev_ended_voiced {
                                            0.16
                                        } else {
                                            sp.voice_bar_av
                                        }
                                    } else {
                                        sp.voice_bar_av
                                    };
                                let bar_av = if sp.voiced {
                                    raw_bar_av * c_pros_amp
                                } else {
                                    0.0
                                };
                                let is_click = sp.transient_mode.as_deref() == Some("click");
                                let is_implosive =
                                    sp.transient_mode.as_deref() == Some("implosive");
                                let mut kc0 = KnotInput::new(f0_onset, coart_locus);
                                kc0.av = Some(if is_implosive { bar_av * 0.62 } else { bar_av });
                                kc0.ah = Some(0.0);
                                kc0.rd = Some(
                                    base_rd
                                        + if sp.voiced {
                                            if sp.phonation == IpaPhonationMode::Breathy {
                                                0.08
                                            } else {
                                                -0.02
                                            }
                                        } else {
                                            0.16
                                        },
                                );
                                kc0.voiced_stop = Some(sp.voiced_stop);
                                kc0.w_nas = Some(0.0);
                                push_knot(&mut knots, t_oral_start + 0.002, kc0);

                                let mut kc1 = KnotInput::new(f0_onset, coart_locus);
                                kc1.av = Some(if is_implosive {
                                    (bar_av * 1.18).min(0.92)
                                } else {
                                    bar_av
                                });
                                kc1.ah = Some(0.0);
                                kc1.rd = Some(
                                    base_rd
                                        + if sp.voiced {
                                            if sp.phonation == IpaPhonationMode::Breathy {
                                                0.12
                                            } else {
                                                -0.02
                                            }
                                        } else {
                                            0.18
                                        },
                                );
                                kc1.voiced_stop = Some(sp.voiced_stop);
                                kc1.w_nas = Some(0.0);
                                push_knot(&mut knots, t_release - 0.001, kc1);

                                landmarks.push(t_release);
                                if o_item.burst_dur > 0.001 && sp.burst_amp > 0.0 {
                                    let peak_mul = if is_click {
                                        6.4
                                    } else if sp.ejective {
                                        4.8
                                    } else if is_implosive {
                                        0.55
                                    } else if sp.base == "ʡ" {
                                        1.85
                                    } else if sp.base == "q" {
                                        1.25
                                    } else {
                                        match sp.phonation {
                                            IpaPhonationMode::Aspirated => 1.24,
                                            IpaPhonationMode::Breathy => 0.96,
                                            _ => 0.88,
                                        }
                                    };
                                    let is_labial_velar = matches!(sp.base.as_str(), "kp" | "ɡb");
                                    if is_labial_velar {
                                        // Doubly-articulated k͡p/ɡ͡b: velar onset pop + 5ms delayed labial pop
                                        let mut vel_sp = sp.clone();
                                        vel_sp.peak1 = sp.peak2;
                                        vel_sp.peak2 = sp.peak2 * 1.6;
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "burst",
                                            "burst",
                                            t_release,
                                            t_release + (o_item.burst_dur * 0.55).max(0.004),
                                            &vel_sp,
                                            sp.burst_amp * 0.85,
                                            TurbulenceExtra {
                                                burst_peak_mul: Some(1.15),
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "burst",
                                            "burst",
                                            t_release + 0.0045,
                                            t_release + o_item.burst_dur + 0.0045,
                                            sp,
                                            sp.burst_amp,
                                            TurbulenceExtra {
                                                burst_peak_mul: Some(1.10),
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                    } else {
                                        let burst_manner = if is_click {
                                            match sp.base.as_str() {
                                                "ʘ" => "click_bilabial",
                                                "ǀ" => "click_dental",
                                                "ǃ" => "click_postalveolar",
                                                "ǂ" => "click_palatal",
                                                "ǁ" => "click_lateral",
                                                _ => "burst",
                                            }
                                        } else {
                                            "burst"
                                        };
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "burst",
                                            burst_manner,
                                            t_release,
                                            t_release + o_item.burst_dur,
                                            sp,
                                            sp.burst_amp,
                                            TurbulenceExtra {
                                                burst_peak_mul: Some(peak_mul),
                                                zero_depth_db: if sp.base == "ǁ" {
                                                    Some(-6.0)
                                                } else {
                                                    None
                                                },
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                    }
                                    // Uvular stop /q/: brief grave uvular scrape tail after release
                                    if sp.base == "q"
                                        && !sp.ejective
                                        && sp.phonation != IpaPhonationMode::Aspirated
                                        && sp.fric_amp > 1e-4
                                    {
                                        let q_f0 = t_release + o_item.burst_dur;
                                        let q_f1 = (q_f0 + 0.014).min(t_c1);
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "fricative",
                                            "fricative",
                                            q_f0,
                                            q_f1,
                                            sp,
                                            sp.fric_amp,
                                            TurbulenceExtra {
                                                attack_ms: Some(2.0),
                                                release_ms: Some(8.0),
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                    }
                                    // Click accompaniment: quick coupled dorsal [k] release gluing click onto vowel
                                    if is_click
                                        && o_item.seg.base.chars().count() >= 2
                                        && !sp.voiced
                                        && o_item.vot_dur >= 0.012
                                    {
                                        let k_t0 = (t_c1 - 0.008).max(
                                            t_release + o_item.burst_dur + o_item.fric_dur + 0.004,
                                        );
                                        let k_t1 = (k_t0 + 0.005).min(t_c1);
                                        let mut k_ac_sp = sp.clone();
                                        k_ac_sp.transient_mode = None;
                                        k_ac_sp.bp_low = 950.0;
                                        k_ac_sp.bp_high = 3800.0;
                                        k_ac_sp.peak1 = 1650.0;
                                        k_ac_sp.peak2 = 2700.0;
                                        k_ac_sp.peak3 = None;
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "burst",
                                            "burst",
                                            k_t0,
                                            k_t1,
                                            &k_ac_sp,
                                            0.08,
                                            TurbulenceExtra {
                                                burst_peak_mul: Some(0.65),
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                    }
                                    add_event(
                                        &mut events_gt,
                                        t_release,
                                        if is_click {
                                            "吸气音释放"
                                        } else if sp.ejective {
                                            "喷音爆破"
                                        } else if is_implosive {
                                            "内爆音除阻"
                                        } else {
                                            "塞音除阻"
                                        },
                                        format!("{} 爆破冲直条", o_item.seg.raw),
                                    );
                                }

                                // Subtle brief wet suction tail on affricated clicks (ǀ, ǁ)
                                if is_click && o_item.fric_dur > 0.002 && sp.fric_amp > 1e-4 {
                                    let f_start = t_release + o_item.burst_dur * 0.65;
                                    let f_end = (f_start + o_item.fric_dur).min(t_c1);
                                    let mut tail_sp = sp.clone();
                                    tail_sp.use_jet_model = false;
                                    push_consonant_turbulence(
                                        &mut consonants,
                                        "fricative",
                                        "fricative",
                                        f_start,
                                        f_end,
                                        &tail_sp,
                                        sp.fric_amp,
                                        TurbulenceExtra {
                                            attack_ms: Some(1.0),
                                            release_ms: Some(10.0),
                                            zero_depth_db: if sp.base == "ǁ" {
                                                Some(-8.5)
                                            } else {
                                                None
                                            },
                                            ..TurbulenceExtra::default()
                                        },
                                    );
                                }

                                if o_item.vot_dur > 0.002 {
                                    let t_burst_end =
                                        (t_release + o_item.burst_dur + o_item.fric_dur)
                                            .min(t_c1 - 0.001);
                                    if sp.ejective {
                                        // Dead-silent 38–52ms glottalic lag between loud ejective burst and pressed vowel onset
                                        if t_c1 - t_burst_end > 0.004 {
                                            stop_closures.push(StopClosureInterval {
                                                start: t_burst_end,
                                                end: t_c1,
                                                fade_in_ms: Some(1.5),
                                                fade_out_ms: Some(1.5),
                                                atten_db: Some(-54.0),
                                            });
                                        }
                                        let mut ke0 = KnotInput::new(f0_onset, coart_locus);
                                        ke0.av = Some(0.0);
                                        ke0.ah = Some(0.0);
                                        ke0.rd = Some(base_rd - 0.26);
                                        ke0.creak = Some(0.14);
                                        ke0.creak_irregularity = Some(0.40);
                                        ke0.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_burst_end + 0.001, ke0);

                                        let mut ke1 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.72),
                                        );
                                        ke1.av = Some(0.0);
                                        ke1.ah = Some(0.0);
                                        ke1.rd = Some(base_rd - 0.24);
                                        ke1.creak = Some(0.16);
                                        ke1.creak_irregularity = Some(0.40);
                                        ke1.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_c1 - 0.001, ke1);
                                    } else if is_click && !sp.voiced {
                                        // Tight 12-18ms post-click dorsal release coupling click naturally into vowel
                                        let hold_end = (t_c1 - 0.005).max(t_burst_end + 0.002);
                                        if hold_end - t_burst_end > 0.003 {
                                            stop_closures.push(StopClosureInterval {
                                                start: t_burst_end,
                                                end: hold_end,
                                                fade_in_ms: Some(1.2),
                                                fade_out_ms: Some(1.5),
                                                atten_db: Some(-36.0),
                                            });
                                        }
                                        let mut kcl0 = KnotInput::new(f0_onset, coart_locus);
                                        kcl0.av = Some(0.0);
                                        kcl0.ah = Some(0.0);
                                        kcl0.rd = Some(base_rd);
                                        kcl0.w_lat = Some(sp.w_lat);
                                        kcl0.lat_zero_hz = sp.lat_zero_hz;
                                        kcl0.lat_pole_hz = sp.lat_pole_hz;
                                        push_knot(&mut knots, t_burst_end + 0.0015, kcl0);

                                        let mut kcl1 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.55),
                                        );
                                        kcl1.av = Some(0.0);
                                        kcl1.ah = Some(0.03);
                                        kcl1.rd = Some(base_rd);
                                        kcl1.w_lat = Some(sp.w_lat * 0.65);
                                        kcl1.lat_zero_hz = sp.lat_zero_hz;
                                        kcl1.lat_pole_hz = sp.lat_pole_hz;
                                        push_knot(&mut knots, t_c1 - 0.001, kcl1);
                                    } else if sp.nasal_release || sp.lateral_release {
                                        let mut kr0 = KnotInput::new(f0_onset, coart_locus);
                                        kr0.av =
                                            Some(if sp.voiced { 0.64 * c_pros_amp } else { 0.0 });
                                        kr0.ah = Some(if sp.voiced { 0.0 } else { 0.28 });
                                        kr0.rd = Some(base_rd + sp.onset_rd_delta);
                                        if sp.nasal_release {
                                            kr0.w_nas = Some(0.85);
                                            kr0.nas_zero_hz = Some(sp.nas_zero_hz);
                                        }
                                        if sp.lateral_release {
                                            kr0.w_lat = Some(0.82);
                                            kr0.lat_zero_hz = sp.lat_zero_hz.or(Some(2260.0));
                                            kr0.lat_pole_hz = sp.lat_pole_hz.or(Some(3080.0));
                                        }
                                        push_knot(&mut knots, t_release + 0.002, kr0);

                                        let mut kr1 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.55),
                                        );
                                        kr1.av =
                                            Some(if sp.voiced { 0.74 * c_pros_amp } else { 0.0 });
                                        kr1.ah = Some(if sp.voiced { 0.0 } else { 0.14 });
                                        kr1.rd = Some(base_rd + sp.onset_rd_delta);
                                        if sp.nasal_release {
                                            kr1.w_nas = Some(0.65);
                                            kr1.nas_zero_hz = Some(sp.nas_zero_hz);
                                        }
                                        if sp.lateral_release {
                                            kr1.w_lat = Some(0.60);
                                            kr1.lat_zero_hz = sp.lat_zero_hz.or(Some(2260.0));
                                            kr1.lat_pole_hz = sp.lat_pole_hz.or(Some(3080.0));
                                        }
                                        push_knot(&mut knots, t_c1 - 0.001, kr1);
                                    } else if sp.phonation == IpaPhonationMode::Breathy && sp.voiced
                                    {
                                        let t_mid_breathy = 0.5 * (t_release + t_c1);
                                        let slack_rd = base_rd + sp.onset_rd_delta;
                                        let mut kb0 = KnotInput::new(f0_onset, coart_locus);
                                        kb0.av = Some(sp.hold_av * c_pros_amp);
                                        kb0.ah = Some(sp.ah_level.min(0.10));
                                        kb0.breathy_ah = if sp.breathy_ah > 0.0 {
                                            Some(sp.breathy_ah)
                                        } else {
                                            None
                                        };
                                        kb0.rd = Some(slack_rd);
                                        kb0.tilt_db = Some(nuc_pros_tilt + 2.2);
                                        kb0.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_release + 0.002, kb0);

                                        let mut kb1 = KnotInput::new(
                                            clamp(
                                                nuc_pros_f0
                                                    * 2.0_f64
                                                        .powf((sp.f0_perturb_st * 0.65) / 12.0),
                                                48.0,
                                                960.0,
                                            ),
                                            blend_ipa_formants(coart_locus, next_target_form, 0.68),
                                        );
                                        kb1.av = Some(0.64 * c_pros_amp);
                                        kb1.ah = Some(0.04);
                                        kb1.breathy_ah = if sp.breathy_ah > 0.0 {
                                            Some(sp.breathy_ah * 0.65)
                                        } else {
                                            None
                                        };
                                        kb1.rd = Some(slack_rd);
                                        kb1.tilt_db = Some(nuc_pros_tilt + 2.2);
                                        push_knot(&mut knots, t_mid_breathy, kb1);

                                        let mut kb2 = KnotInput::new(
                                            clamp(
                                                nuc_pros_f0
                                                    * 2.0_f64
                                                        .powf((sp.f0_perturb_st * 0.35) / 12.0),
                                                48.0,
                                                960.0,
                                            ),
                                            blend_ipa_formants(coart_locus, next_target_form, 0.88),
                                        );
                                        kb2.av = Some(0.74 * c_pros_amp);
                                        kb2.ah = Some(0.0);
                                        kb2.breathy_ah = if sp.breathy_ah > 0.0 {
                                            Some(sp.breathy_ah * 0.30)
                                        } else {
                                            None
                                        };
                                        kb2.rd = Some(base_rd + sp.onset_rd_delta * 0.85);
                                        kb2.tilt_db = Some(nuc_pros_tilt + 1.8);
                                        push_knot(&mut knots, t_c1 - 0.001, kb2);
                                    } else if sp.phonation == IpaPhonationMode::Aspirated {
                                        let fric_end = (t_burst_end
                                            + (o_item.vot_dur * 0.42).min(0.024))
                                        .min(t_c1);
                                        push_consonant_turbulence(
                                            &mut consonants,
                                            "fricative",
                                            "fricative",
                                            t_burst_end,
                                            fric_end,
                                            sp,
                                            sp.fric_amp,
                                            TurbulenceExtra {
                                                attack_ms: Some(3.0),
                                                release_ms: Some(12.0),
                                                ..TurbulenceExtra::default()
                                            },
                                        );
                                        let mut ka0 = KnotInput::new(f0_onset, coart_locus);
                                        ka0.av = Some(0.0);
                                        ka0.ah = Some(sp.ah_level);
                                        ka0.rd = Some(base_rd + 0.24);
                                        ka0.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_release + 0.002, ka0);

                                        let mut ka1 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.55),
                                        );
                                        ka1.av = Some(0.0);
                                        ka1.ah = Some(sp.ah_level * 0.86);
                                        ka1.rd = Some(base_rd + 0.20);
                                        push_knot(
                                            &mut knots,
                                            t_release + o_item.vot_dur * 0.62,
                                            ka1,
                                        );

                                        let mut ka2 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.82),
                                        );
                                        ka2.av = Some(0.0);
                                        ka2.ah = Some(sp.ah_level * 0.38);
                                        ka2.rd = Some(base_rd + sp.onset_rd_delta);
                                        push_knot(&mut knots, t_c1 - 0.001, ka2);
                                    } else {
                                        let mut kt0 = KnotInput::new(f0_onset, coart_locus);
                                        kt0.av =
                                            Some(if sp.voiced { 0.54 * c_pros_amp } else { 0.0 });
                                        kt0.ah = Some(if sp.voiced { 0.0 } else { sp.ah_level });
                                        kt0.rd = Some(base_rd + sp.onset_rd_delta);
                                        kt0.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_release + 0.0015, kt0);

                                        let mut kt1 = KnotInput::new(
                                            f0_onset,
                                            blend_ipa_formants(coart_locus, next_target_form, 0.42),
                                        );
                                        kt1.av =
                                            Some(if sp.voiced { 0.72 * c_pros_amp } else { 0.0 });
                                        kt1.ah =
                                            Some(if sp.voiced { 0.0 } else { sp.ah_level * 0.35 });
                                        kt1.rd = Some(base_rd + sp.onset_rd_delta);
                                        kt1.voiced_stop = Some(0.0);
                                        push_knot(&mut knots, t_c1 - 0.001, kt1);
                                    }
                                }
                                landmarks.push(t_c1);
                            }
                        }
                        IpaSegmentCategory::Affricate => {
                            let t_release = t_c0 + o_item.closure_dur;
                            let t_fric_end = t_release + o_item.fric_dur;
                            landmarks.push(t_c0);
                            stop_closures.push(StopClosureInterval {
                                start: t_c0,
                                end: t_release,
                                ..StopClosureInterval::default()
                            });

                            let raw_aff_bar_av =
                                if sp.voiced && sp.phonation == IpaPhonationMode::Breathy {
                                    if tok.word_initial {
                                        0.0
                                    } else if prev_ended_voiced {
                                        0.16
                                    } else {
                                        sp.voice_bar_av
                                    }
                                } else {
                                    sp.voice_bar_av
                                };
                            let bar_av = if sp.voiced {
                                raw_aff_bar_av * c_pros_amp
                            } else {
                                0.0
                            };
                            let mut kc0 = KnotInput::new(f0_onset, coart_locus);
                            kc0.av = Some(bar_av);
                            kc0.ah = Some(0.0);
                            kc0.rd = Some(
                                base_rd
                                    + if sp.voiced {
                                        if sp.phonation == IpaPhonationMode::Breathy {
                                            0.08
                                        } else {
                                            -0.02
                                        }
                                    } else {
                                        0.16
                                    },
                            );
                            kc0.voiced_stop = Some(sp.voiced_stop);
                            push_knot(&mut knots, t_c0 + 0.002, kc0);

                            let mut kc1 = KnotInput::new(f0_onset, coart_locus);
                            kc1.av = Some(bar_av);
                            kc1.ah = Some(0.0);
                            kc1.rd = Some(
                                base_rd
                                    + if sp.voiced {
                                        if sp.phonation == IpaPhonationMode::Breathy {
                                            0.12
                                        } else {
                                            -0.02
                                        }
                                    } else {
                                        0.18
                                    },
                            );
                            kc1.voiced_stop = Some(sp.voiced_stop);
                            push_knot(&mut knots, t_release - 0.001, kc1);

                            landmarks.push(t_release);
                            let is_asp_aff = sp.phonation == IpaPhonationMode::Aspirated;
                            let is_breathy_aff =
                                sp.phonation == IpaPhonationMode::Breathy && sp.voiced;
                            let turb_end = if is_asp_aff {
                                (t_fric_end + o_item.vot_dur * 0.45).min(t_c1)
                            } else {
                                t_fric_end
                            };
                            let (p1_end, p2_end) = compute_coart_peak_ends(sp, next_target_form);
                            let is_lat_aff = matches!(sp.base.as_str(), "tɬ" | "dɮ");
                            push_consonant_turbulence(
                                &mut consonants,
                                "affricate",
                                if is_asp_aff {
                                    "affricate_asp"
                                } else {
                                    "affricate_unasp"
                                },
                                t_release,
                                turb_end,
                                sp,
                                sp.fric_amp,
                                TurbulenceExtra {
                                    end_floor: if is_breathy_aff { Some(0.44) } else { None },
                                    peak1_end: p1_end,
                                    peak2_end: p2_end,
                                    zero_depth_db: if is_lat_aff { Some(-18.5) } else { None },
                                    ..TurbulenceExtra::default()
                                },
                            );
                            add_event(
                                &mut events_gt,
                                t_release,
                                "塞擦除阻",
                                format!("{} 塞擦乱流起始", o_item.seg.raw),
                            );

                            if is_breathy_aff {
                                let mut kb0 = KnotInput::new(f0_onset, sp.locus);
                                kb0.av = Some(0.30 * c_pros_amp);
                                kb0.ah = Some(sp.ah_level.min(0.09));
                                kb0.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah)
                                } else {
                                    None
                                };
                                kb0.rd = Some(base_rd + sp.onset_rd_delta);
                                kb0.tilt_db = Some(nuc_pros_tilt + 1.8);
                                kb0.voiced_stop = Some(0.0);
                                kb0.w_lat = Some(sp.w_lat);
                                kb0.lat_zero_hz = sp.lat_zero_hz;
                                kb0.lat_pole_hz = sp.lat_pole_hz;
                                push_knot(&mut knots, t_release + 0.003, kb0);

                                let mut kb1 = KnotInput::new(
                                    clamp(
                                        nuc_pros_f0 * 2.0_f64.powf((sp.f0_perturb_st * 0.6) / 12.0),
                                        48.0,
                                        960.0,
                                    ),
                                    blend_ipa_formants(sp.locus, next_target_form, 0.45),
                                );
                                kb1.av = Some(0.52 * c_pros_amp);
                                kb1.ah = Some(0.05);
                                kb1.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah * 0.65)
                                } else {
                                    None
                                };
                                kb1.rd = Some(base_rd + sp.onset_rd_delta);
                                kb1.tilt_db = Some(nuc_pros_tilt + 2.0);
                                kb1.w_lat = Some(sp.w_lat * 0.5);
                                kb1.lat_zero_hz = sp.lat_zero_hz;
                                kb1.lat_pole_hz = sp.lat_pole_hz;
                                push_knot(&mut knots, t_fric_end, kb1);

                                let mut kb2 = KnotInput::new(
                                    clamp(
                                        nuc_pros_f0
                                            * 2.0_f64.powf((sp.f0_perturb_st * 0.35) / 12.0),
                                        48.0,
                                        960.0,
                                    ),
                                    blend_ipa_formants(coart_locus, next_target_form, 0.80),
                                );
                                kb2.av = Some(0.74 * c_pros_amp);
                                kb2.ah = Some(0.0);
                                kb2.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah * 0.25)
                                } else {
                                    None
                                };
                                kb2.rd = Some(base_rd + sp.onset_rd_delta * 0.80);
                                kb2.tilt_db = Some(nuc_pros_tilt + 1.5);
                                push_knot(&mut knots, t_c1 - 0.001, kb2);
                            } else if sp.ejective {
                                if t_c1 - t_fric_end > 0.004 {
                                    stop_closures.push(StopClosureInterval {
                                        start: t_fric_end,
                                        end: t_c1,
                                        fade_in_ms: Some(2.0),
                                        fade_out_ms: Some(2.0),
                                        atten_db: Some(-36.0),
                                    });
                                }
                                let mut ke0 = KnotInput::new(f0_onset, coart_locus);
                                ke0.av = Some(0.0);
                                ke0.ah = Some(0.0);
                                ke0.rd = Some(base_rd - 0.22);
                                ke0.creak = Some(0.14);
                                ke0.creak_irregularity = Some(0.45);
                                ke0.w_lat = Some(sp.w_lat);
                                ke0.lat_zero_hz = sp.lat_zero_hz;
                                ke0.lat_pole_hz = sp.lat_pole_hz;
                                push_knot(&mut knots, t_release + 0.003, ke0);

                                let mut ke1 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.62),
                                );
                                ke1.av = Some(0.0);
                                ke1.ah = Some(0.0);
                                ke1.rd = Some(base_rd - 0.20);
                                ke1.creak = Some(0.16);
                                ke1.creak_irregularity = Some(0.45);
                                push_knot(&mut knots, t_c1 - 0.001, ke1);
                            } else if is_asp_aff {
                                let mut ka0 = KnotInput::new(f0_onset, coart_locus);
                                ka0.av = Some(0.0);
                                ka0.ah = Some(0.24);
                                ka0.rd = Some(base_rd + 0.22);
                                ka0.voiced_stop = Some(0.0);
                                push_knot(&mut knots, t_release + 0.003, ka0);

                                let mut ka1 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.42),
                                );
                                ka1.av = Some(0.0);
                                ka1.ah = Some(sp.ah_level);
                                ka1.rd = Some(base_rd + 0.22);
                                push_knot(&mut knots, t_fric_end, ka1);

                                let mut ka2 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.80),
                                );
                                ka2.av = Some(0.0);
                                ka2.ah = Some(sp.ah_level * 0.40);
                                ka2.rd = Some(base_rd + sp.onset_rd_delta);
                                push_knot(&mut knots, t_c1 - 0.001, ka2);
                            } else {
                                let mut ku0 = KnotInput::new(f0_onset, coart_locus);
                                ku0.av = Some(if sp.voiced { 0.52 * c_pros_amp } else { 0.0 });
                                ku0.ah = Some(if sp.voiced { 0.04 } else { 0.10 });
                                ku0.rd = Some(base_rd + sp.onset_rd_delta);
                                ku0.w_lat = Some(sp.w_lat);
                                ku0.lat_zero_hz = sp.lat_zero_hz;
                                ku0.lat_pole_hz = sp.lat_pole_hz;
                                ku0.voiced_stop = Some(0.0);
                                push_knot(&mut knots, t_release + 0.003, ku0);

                                if is_lat_aff && t_c1 - t_fric_end >= 0.006 {
                                    // Distinct ~15ms voiced [l] lateral release glide separating tɬ/dɮ from tʃ/dʒ
                                    let mut kl_rel = KnotInput::new(f0_onset, sp.locus);
                                    kl_rel.av = Some(0.68 * c_pros_amp);
                                    kl_rel.ah = Some(0.02);
                                    kl_rel.rd = Some(base_rd);
                                    kl_rel.w_lat = Some(0.86);
                                    kl_rel.lat_zero_hz = sp.lat_zero_hz;
                                    kl_rel.lat_pole_hz = sp.lat_pole_hz;
                                    push_knot(&mut knots, t_fric_end + 0.002, kl_rel);
                                }

                                let mut ku1 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.52),
                                );
                                ku1.av = Some(if sp.voiced || is_lat_aff {
                                    0.74 * c_pros_amp
                                } else {
                                    0.0
                                });
                                ku1.ah = Some(if sp.voiced || is_lat_aff { 0.0 } else { 0.12 });
                                ku1.rd = Some(base_rd + sp.onset_rd_delta);
                                ku1.w_lat = Some(sp.w_lat * 0.65);
                                ku1.lat_zero_hz = sp.lat_zero_hz;
                                ku1.lat_pole_hz = sp.lat_pole_hz;
                                push_knot(&mut knots, t_c1 - 0.001, ku1);
                            }
                            landmarks.push(t_c1);
                        }
                        IpaSegmentCategory::Fricative => {
                            landmarks.push(t_c0);
                            add_event(
                                &mut events_gt,
                                t_c0,
                                "擦音起始",
                                format!("{} 擦音段", o_item.seg.raw),
                            );
                            let first_voc_bw = p_syl.vocalic_nodes[0].target.bandwidths;

                            if sp.base == "ɦ" {
                                landmarks.push(t_c0 + o_item.dur_sec * 0.32);
                                let n_glot_steps = 5usize;
                                for gs in 0..=n_glot_steps {
                                    let u = gs as f64 / n_glot_steps as f64;
                                    let cs = cos_smooth(u);
                                    let rise_u = if u <= 0.32 {
                                        0.0
                                    } else {
                                        cos_smooth((u - 0.32) / 0.68)
                                    };
                                    let tt =
                                        t_c0 + 0.0015 + u * (o_item.dur_sec - 0.0025).max(0.002);
                                    let (pr_f0, _, _, pr_tilt, _, pr_amp) =
                                        eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                                    let f0_g = clamp(
                                        pr_f0
                                            * 2.0_f64.powf(
                                                (sp.f0_perturb_st * (1.0 - 0.65 * cs)) / 12.0,
                                            ),
                                        48.0,
                                        960.0,
                                    );
                                    let av_g = (0.35 + (0.72 - 0.35) * rise_u) * pr_amp;
                                    let rd_g = base_rd + 0.34 + (0.12 - 0.34) * cs;
                                    let ah_g = 0.08 + (0.02 - 0.08) * cs;
                                    let guarded_next = apply_vowel_high_pitch_f1_guard(
                                        next_target_form,
                                        f0_g,
                                        av_g,
                                    );
                                    let mut kg = KnotInput::new(f0_g, guarded_next);
                                    kg.av = Some(av_g);
                                    kg.ah = Some(ah_g);
                                    kg.breathy_ah = if sp.breathy_ah > 0.0 {
                                        Some(sp.breathy_ah * (1.0 - 0.65 * cs))
                                    } else {
                                        None
                                    };
                                    kg.rd = Some(rd_g);
                                    kg.tilt_db = Some(pr_tilt + 2.0 * (1.0 - 0.45 * cs));
                                    kg.bandwidths = Some(first_voc_bw);
                                    push_knot(&mut knots, tt, kg);
                                }
                            } else if sp.base == "h" {
                                let h_form = apply_vowel_high_pitch_f1_guard(
                                    next_target_form,
                                    nuc_pros_f0,
                                    0.5,
                                );
                                let mut kh0 = KnotInput::new(f0_onset, h_form);
                                kh0.av = Some(if prev_ended_voiced {
                                    0.12 * c_pros_amp
                                } else {
                                    0.0
                                });
                                kh0.ah = Some(sp.ah_level);
                                kh0.rd = Some(base_rd + 0.24);
                                kh0.tilt_db = Some(nuc_pros_tilt + 1.2);
                                kh0.bandwidths = Some(first_voc_bw);
                                push_knot(&mut knots, t_c0 + 0.002, kh0);

                                let mut kh1 = KnotInput::new(nuc_pros_f0, h_form);
                                kh1.av = Some(0.0);
                                kh1.ah = Some(sp.ah_level * 0.90);
                                kh1.rd = Some(base_rd + 0.22);
                                kh1.tilt_db = Some(nuc_pros_tilt + 1.0);
                                kh1.bandwidths = Some(first_voc_bw);
                                push_knot(&mut knots, t_c0 + o_item.dur_sec * 0.62, kh1);

                                let mut kh2 = KnotInput::new(nuc_pros_f0, h_form);
                                kh2.av = Some(0.18 * c_pros_amp);
                                kh2.ah = Some(sp.ah_level * 0.35);
                                kh2.rd = Some(base_rd + 0.14);
                                kh2.tilt_db = Some(nuc_pros_tilt + 0.6);
                                kh2.bandwidths = Some(first_voc_bw);
                                push_knot(&mut knots, t_c1 - 0.001, kh2);
                            } else if sp.base == "ʕ" || sp.base == "ʢ" {
                                // Pharyngeal ʕ / Epiglottal ʢ: high-F1 constriction + ~48-52 Hz aryepiglottic trill
                                let (p1_end, p2_end) =
                                    compute_coart_peak_ends(sp, next_target_form);
                                if sp.fric_amp > 1e-4 {
                                    push_consonant_turbulence(
                                        &mut consonants,
                                        "fricative",
                                        "fricative",
                                        t_c0,
                                        t_c1,
                                        sp,
                                        sp.fric_amp,
                                        TurbulenceExtra {
                                            attack_ms: Some(12.0),
                                            release_ms: Some(14.0),
                                            peak1_end: p1_end,
                                            peak2_end: p2_end,
                                            ..TurbulenceExtra::default()
                                        },
                                    );
                                }
                                let trill_hz = sp.trill_mod_hz.unwrap_or(50.0);
                                let n_ph_steps = ((o_item.dur_sec / 0.005).ceil() as usize).max(6);
                                for ps in 0..=n_ph_steps {
                                    let u = ps as f64 / n_ph_steps as f64;
                                    let tt =
                                        t_c0 + 0.0015 + u * (o_item.dur_sec - 0.0025).max(0.002);
                                    let mod_wave =
                                        0.5 + 0.5 * (2.0 * PI * trill_hz * (tt - t_c0)).cos();
                                    let av_ph = (0.30 + 0.44 * mod_wave) * c_pros_amp;
                                    let form_ph = blend_ipa_formants(
                                        sp.locus,
                                        next_target_form,
                                        if u > 0.75 { (u - 0.75) * 1.4 } else { 0.0 },
                                    );
                                    let mut kp = KnotInput::new(f0_onset, form_ph);
                                    kp.av = Some(av_ph);
                                    kp.ah = Some(sp.ah_level);
                                    kp.rd = Some(base_rd + sp.onset_rd_delta);
                                    kp.creak = Some(if sp.base == "ʢ" { 0.28 } else { 0.22 });
                                    kp.creak_irregularity = Some(0.45);
                                    kp.tilt_db = Some(-1.2);
                                    push_knot(&mut knots, tt, kp);
                                }
                            } else {
                                let t_fric_only_end = (t_c0 + o_item.fric_dur).min(t_c1);
                                let is_lat_fric = matches!(sp.base.as_str(), "ɬ" | "ɮ");
                                let (p1_end, p2_end) =
                                    compute_coart_peak_ends(sp, next_target_form);
                                if sp.fric_amp > 1e-4 {
                                    push_consonant_turbulence(
                                        &mut consonants,
                                        "fricative",
                                        if sp.use_jet_model {
                                            "fricative_sib"
                                        } else {
                                            "fricative"
                                        },
                                        t_c0,
                                        t_fric_only_end,
                                        sp,
                                        sp.fric_amp,
                                        TurbulenceExtra {
                                            attack_ms: Some(22.0),
                                            release_ms: Some(if is_lat_fric { 10.0 } else { 20.0 }),
                                            peak1_end: p1_end,
                                            peak2_end: p2_end,
                                            zero_depth_db: if is_lat_fric {
                                                Some(-18.5)
                                            } else {
                                                None
                                            },
                                            ..TurbulenceExtra::default()
                                        },
                                    );
                                }

                                let fric_av = if sp.voiced {
                                    sp.hold_av * c_pros_amp
                                } else {
                                    0.0
                                };
                                let mut kf0 = KnotInput::new(f0_onset, coart_locus);
                                kf0.av = Some(fric_av);
                                kf0.ah = Some(sp.ah_level);
                                kf0.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah)
                                } else {
                                    None
                                };
                                kf0.rd = Some(base_rd + sp.onset_rd_delta);
                                kf0.w_lat = Some(sp.w_lat);
                                kf0.lat_zero_hz = sp.lat_zero_hz;
                                kf0.lat_pole_hz = sp.lat_pole_hz;
                                kf0.w_nas = Some(sp.w_nas);
                                kf0.nas_zero_hz = Some(sp.nas_zero_hz);
                                push_knot(&mut knots, t_c0 + 0.003, kf0);

                                let mut kf1 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.35),
                                );
                                kf1.av = Some(fric_av);
                                kf1.ah = Some(sp.ah_level);
                                kf1.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah)
                                } else {
                                    None
                                };
                                kf1.rd = Some(base_rd + sp.onset_rd_delta);
                                kf1.w_lat = Some(sp.w_lat);
                                kf1.lat_zero_hz = sp.lat_zero_hz;
                                kf1.lat_pole_hz = sp.lat_pole_hz;
                                kf1.w_nas = Some(sp.w_nas);
                                kf1.nas_zero_hz = Some(sp.nas_zero_hz);
                                push_knot(&mut knots, t_c0 + o_item.fric_dur * 0.65, kf1);

                                if is_lat_fric && t_c1 - t_fric_only_end >= 0.006 {
                                    // 15ms voiced [l] lateral release glide for ɬ/ɮ (prevents [ʃ/ʒ] confusion)
                                    let mut kl_rel = KnotInput::new(f0_onset, sp.locus);
                                    kl_rel.av = Some(0.68 * c_pros_amp);
                                    kl_rel.ah = Some(0.02);
                                    kl_rel.rd = Some(base_rd);
                                    kl_rel.w_lat = Some(0.86);
                                    kl_rel.lat_zero_hz = sp.lat_zero_hz;
                                    kl_rel.lat_pole_hz = sp.lat_pole_hz;
                                    push_knot(&mut knots, t_fric_only_end + 0.002, kl_rel);
                                }

                                let mut kf2 = KnotInput::new(
                                    f0_onset,
                                    blend_ipa_formants(coart_locus, next_target_form, 0.65),
                                );
                                kf2.av = Some(if is_lat_fric {
                                    0.76 * c_pros_amp
                                } else {
                                    fric_av
                                });
                                kf2.ah = Some(if is_lat_fric { 0.0 } else { sp.ah_level * 0.45 });
                                kf2.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah * 0.5)
                                } else {
                                    None
                                };
                                kf2.rd = Some(base_rd + sp.onset_rd_delta * 0.7);
                                kf2.w_lat = Some(if is_lat_fric { 0.68 } else { sp.w_lat * 0.5 });
                                kf2.lat_zero_hz = sp.lat_zero_hz;
                                kf2.lat_pole_hz = sp.lat_pole_hz;
                                kf2.w_nas = Some(sp.w_nas * 0.4);
                                kf2.nas_zero_hz = Some(sp.nas_zero_hz);
                                push_knot(&mut knots, t_c1 - 0.001, kf2);
                            }
                            landmarks.push(t_c1);
                        }
                        IpaSegmentCategory::Trill => {
                            add_event(
                                &mut events_gt,
                                t_c0,
                                "颤音起始",
                                format!("{} 多周期拍击", o_item.seg.raw),
                            );
                            emit_trill_trajectory(
                                &mut knots,
                                &mut landmarks,
                                &mut stop_closures,
                                &mut consonants,
                                &mut push_knot,
                                base_rd,
                                t_c0,
                                t_c1,
                                sp,
                                next_target_form,
                                |tt| {
                                    let (pr_f0, _, _, pr_tilt, _, pr_amp) =
                                        eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                                    (
                                        clamp(
                                            pr_f0 * 2.0_f64.powf((sp.f0_perturb_st * 0.5) / 12.0),
                                            48.0,
                                            960.0,
                                        ),
                                        pr_tilt,
                                        pr_amp,
                                    )
                                },
                            );
                        }
                        IpaSegmentCategory::Tap => {
                            let t_mid = 0.5 * (t_c0 + t_c1);
                            add_event(
                                &mut events_gt,
                                t_mid,
                                "闪音轻击",
                                format!("{} 快速弹击", o_item.seg.raw),
                            );
                            emit_tap_trajectory(
                                &mut knots,
                                &mut landmarks,
                                &mut stop_closures,
                                &mut consonants,
                                &mut push_knot,
                                base_rd,
                                t_c0,
                                t_c1,
                                sp,
                                if prev_ended_voiced {
                                    prev_exit_formants
                                } else {
                                    coart_locus
                                },
                                next_target_form,
                                f0_onset,
                                c_pros_amp,
                                prev_ended_voiced,
                            );
                        }
                        _ => {
                            landmarks.push(t_c0);
                            add_event(
                                &mut events_gt,
                                t_c0,
                                "响音起始",
                                format!("{} 声母起始", o_item.seg.raw),
                            );
                            let step = 0.008;
                            let n_steps = ((o_item.dur_sec / step).ceil() as usize).max(2);
                            let is_nasal_onset = sp.category == IpaSegmentCategory::Nasal;
                            for s in 0..=n_steps {
                                let u = s as f64 / n_steps as f64;
                                let tt = t_c0 + u * (o_item.dur_sec - 0.001);
                                let (pr_f0, _, pr_rd, pr_tilt, pr_creak, pr_amp) =
                                    eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                                // Nasals stay occluded until the abrupt oral release landmark at t_c1
                                // (no slow [w]-like formant glide during nasal closure!)
                                let blend_to_next = if is_nasal_onset {
                                    0.0
                                } else if u > 0.68 {
                                    cos_smooth((u - 0.68) / 0.32) * 0.42
                                } else {
                                    0.0
                                };
                                let form = blend_ipa_formants(
                                    coart_locus,
                                    next_target_form,
                                    blend_to_next,
                                );
                                let son_av = if sp.voiced { sp.hold_av * pr_amp } else { 0.0 };
                                let mut ks = KnotInput::new(
                                    clamp(
                                        pr_f0
                                            * 2.0_f64
                                                .powf((sp.f0_perturb_st * (1.0 - 0.4 * u)) / 12.0),
                                        48.0,
                                        960.0,
                                    ),
                                    form,
                                );
                                ks.av = Some(son_av);
                                ks.ah = Some(if sp.voiced {
                                    sp.ah_level
                                } else {
                                    sp.ah_level.max(0.45)
                                });
                                ks.rd = Some(base_rd + sp.onset_rd_delta + pr_rd);
                                ks.tilt_db = Some(pr_tilt + if sp.w_nas > 0.4 { 1.2 } else { 0.4 });
                                ks.w_nas = Some(if is_nasal_onset {
                                    sp.w_nas
                                } else {
                                    sp.w_nas
                                        * if u > 0.82 {
                                            1.0 - 0.45 * ((u - 0.82) / 0.18)
                                        } else {
                                            1.0
                                        }
                                });
                                ks.nas_zero_hz = Some(sp.nas_zero_hz);
                                if is_nasal_onset {
                                    ks.nas_zero_direct = Some(true);
                                }
                                ks.w_lat = Some(
                                    sp.w_lat
                                        * if u > 0.80 {
                                            1.0 - 0.50 * ((u - 0.80) / 0.20)
                                        } else {
                                            1.0
                                        },
                                );
                                ks.lat_zero_hz = sp.lat_zero_hz;
                                ks.lat_pole_hz = sp.lat_pole_hz;
                                ks.breathy_ah = if sp.breathy_ah > 0.0 {
                                    Some(sp.breathy_ah)
                                } else {
                                    None
                                };
                                ks.creak = Some((pr_creak * 0.18).min(0.045));
                                push_knot(&mut knots, tt, ks);
                            }
                            landmarks.push(t_c1);
                        }
                    }

                    add_phone(&mut phones_gt, t_c0, t_c1, &o_item.seg.raw, "onset");
                    guide_segments.push(TargetGuideSegment {
                        label: o_item.seg.raw.clone(),
                        pinyin_part: o_item.seg.raw.clone(),
                        role: "onset".to_string(),
                        hint: format!("{} onset", sp.category),
                    });
                    c_cursor = t_c1;
                }

                // ===============================================================
                // 2B. Synthesize Vocalic Core (Medial + Nucleus + Offglide)
                // ===============================================================
                let v_start = p_syl.t_nucleus_start;
                let v_end = p_syl.t_vocalic_end;
                let v_total = v_end - v_start;
                add_event(
                    &mut events_gt,
                    v_start,
                    "元音起始",
                    format!("{} 韵核起振", tok.ipa),
                );

                struct VocalicSpanInfo<'b> {
                    node: &'b ResolvedVocalicNode,
                    t0: f64,
                    t1: f64,
                }
                let mut v_spans: Vec<VocalicSpanInfo<'_>> =
                    Vec::with_capacity(p_syl.vocalic_nodes.len());
                let mut v_cur = v_start;
                for vn in &p_syl.vocalic_nodes {
                    let t0 = v_cur;
                    let t1 = v_cur + vn.dur_sec;
                    v_spans.push(VocalicSpanInfo { node: vn, t0, t1 });
                    add_phone(&mut phones_gt, t0, t1, &vn.seg.raw, vn.role);
                    guide_segments.push(TargetGuideSegment {
                        label: vn.seg.raw.clone(),
                        pinyin_part: vn.seg.raw.clone(),
                        role: vn.role.to_string(),
                        hint: if vn.role == "vowel" {
                            "韵腹稳态共振峰".to_string()
                        } else {
                            format!("{} 过渡", vn.role)
                        },
                    });
                    v_cur = t1;
                }

                let last_onset_item = p_syl.onset_items.last();
                let last_onset_spec = last_onset_item.map(|it| &it.spec);
                let post_release_elapsed = match last_onset_item {
                    Some(it) => match it.spec.category {
                        IpaSegmentCategory::Stop => it.vot_dur,
                        IpaSegmentCategory::Affricate => it.fric_dur * 0.55 + it.vot_dur,
                        _ => 0.0,
                    },
                    None => 0.0,
                };
                let rem_locus_frac = match last_onset_spec {
                    Some(sp) => {
                        if post_release_elapsed > 0.002 {
                            clamp(
                                1.0 - post_release_elapsed / (sp.trans_sec * 1.25).max(0.024),
                                0.16,
                                1.0,
                            )
                        } else {
                            1.0
                        }
                    }
                    None => 0.0,
                };
                let onset_locus_form: Option<IpaFormantQuad> = match last_onset_spec {
                    Some(sp) if sp.locus_weight > 0.05 => Some(blend_ipa_formants(
                        first_voc_form,
                        sp.locus,
                        sp.locus_weight * rem_locus_frac,
                    )),
                    _ => None,
                };
                let first_span_dur = v_spans[0].t1 - v_spans[0].t0;
                let first_is_medial = v_spans[0].node.role == "medial";
                let onset_trans_dur = match last_onset_spec {
                    Some(sp) => (if first_is_medial {
                        first_span_dur * 0.36
                    } else {
                        v_total * 0.45
                    })
                    .min((sp.trans_sec * rem_locus_frac).max(0.012)),
                    None => 0.0,
                };

                let first_coda = p_syl.coda_items.first();
                let has_nasal_coda = matches!(first_coda, Some(c) if c.spec.w_nas >= 0.55);
                let has_lateral_coda = matches!(first_coda, Some(c) if c.spec.w_lat >= 0.55);
                let has_unrel_stop_coda = matches!(first_coda, Some(c) if c.is_unreleased_stop);
                let has_glottal_coda = matches!(first_coda, Some(c) if c.is_glottal_stop);
                let glot_shut_win = if has_glottal_coda {
                    (v_total * 0.42).min(0.018)
                } else {
                    0.0
                };
                if has_glottal_coda && glot_shut_win > 0.004 {
                    landmarks.push(v_end - glot_shut_win);
                }

                let next_adjacent_syl: Option<&PlannedSyllable> = if !p_syl.is_phrase_final {
                    match planned.get(p_idx + 1) {
                        Some(PlannedItem::Syllable(ns)) => Some(ns),
                        _ => None,
                    }
                } else {
                    None
                };

                let knot_step = 0.0075;
                let n_voc_steps = ((v_total / knot_step).ceil() as usize).max(3);
                let breathy_carry_dur = match last_onset_spec {
                    Some(sp) if sp.phonation == IpaPhonationMode::Breathy => v_total * 0.35,
                    _ => 0.0,
                };

                // P2: Dynamic post-release glides for secondary articulations (ʲ, ʷ, ˠ, ˤ) & CˤV emphatic spread
                let is_male_v = profile.gender == VoiceGender::Male;
                let inv_vt_v = 1.0 / clamp(vt_scale, 0.70, 1.40);
                let v_s1 =
                    (if is_male_v { 0.865 } else { 1.0 }) * inv_vt_v * profile.formant_scale[0];
                let v_s2 =
                    (if is_male_v { 0.848 } else { 1.0 }) * inv_vt_v * profile.formant_scale[1];
                let v_s3 =
                    (if is_male_v { 0.868 } else { 1.0 }) * inv_vt_v * profile.formant_scale[2];
                let v_s4 =
                    (if is_male_v { 0.858 } else { 1.0 }) * inv_vt_v * profile.formant_scale[3];

                let onset_mods = last_onset_item.map(|it| it.seg.modifiers);
                let coda_pharyng = first_coda.is_some_and(|fc| fc.seg.modifiers.pharyngealized);
                let has_pharyng_spread =
                    onset_mods.is_some_and(|m| m.pharyngealized) || coda_pharyng;
                let sec_art_glide: Option<(IpaFormantQuad, f64)> = onset_mods.and_then(|m| {
                    if m.palatalized {
                        Some((
                            [295.0 * v_s1, 2520.0 * v_s2, 3220.0 * v_s3, 4150.0 * v_s4],
                            0.034,
                        ))
                    } else if m.labialized {
                        Some((
                            [330.0 * v_s1, 780.0 * v_s2, 2560.0 * v_s3, 3920.0 * v_s4],
                            0.034,
                        ))
                    } else if m.velarized {
                        Some((
                            [420.0 * v_s1, 1020.0 * v_s2, 2740.0 * v_s3, 3960.0 * v_s4],
                            0.032,
                        ))
                    } else if m.pharyngealized {
                        Some((
                            [780.0 * v_s1, 1080.0 * v_s2, 2640.0 * v_s3, 3920.0 * v_s4],
                            0.036,
                        ))
                    } else {
                        None
                    }
                });
                let last_onset_is_implosive = last_onset_spec
                    .is_some_and(|sp| sp.transient_mode.as_deref() == Some("implosive"));
                let last_onset_is_click =
                    last_onset_spec.is_some_and(|sp| sp.transient_mode.as_deref() == Some("click"));
                let last_onset_is_ejective = last_onset_spec.is_some_and(|sp| sp.ejective);
                let last_onset_nasal_carry: Option<(f64, f64)> = last_onset_spec.and_then(|sp| {
                    if sp.category == IpaSegmentCategory::Nasal && sp.w_nas >= 0.55 {
                        Some((0.48_f64.min(sp.w_nas * 0.54), sp.nas_zero_hz))
                    } else {
                        None
                    }
                });
                let is_hiatus_after = p_syl.coda_items.is_empty()
                    && p_syl.token.word_final
                    && next_adjacent_syl
                        .is_some_and(|ns| ns.onset_items.is_empty() && ns.token.word_initial);
                let is_hiatus_before = p_syl.onset_items.is_empty()
                    && p_syl.token.word_initial
                    && prev_was_open_word_final;

                for s in 0..=n_voc_steps {
                    let u = s as f64 / n_voc_steps as f64;
                    let tt = v_start + u * (v_total - 0.0006).max(0.001);
                    let (pr_f0, _, pr_rd, pr_tilt, pr_creak, pr_amp) =
                        eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                    let dt_from_onset = tt - v_start;

                    let cf0_st = p_syl.onset_f0_perturb_st * (-dt_from_onset / 0.026).exp();
                    let f0_inst = clamp(pr_f0 * 2.0_f64.powf(cf0_st / 12.0), 48.0, 960.0);

                    // Sample vocalic sub-spans
                    let mut idx = 0usize;
                    while idx + 1 < v_spans.len() && tt >= v_spans[idx].t1 {
                        idx += 1;
                    }
                    let cur = &v_spans[idx];
                    let local_u = clamp((tt - cur.t0) / (cur.t1 - cur.t0).max(1e-4), 0.0, 1.0);

                    let mut form = cur.node.target.formants;
                    let mut bw = cur.node.target.bandwidths;
                    let mut w_nas = cur.node.target.w_nas;
                    let mut nas_z = cur.node.target.nas_zero_hz;
                    let mut nas_z_direct = if cur.node.target.nas_zero_direct {
                        Some(true)
                    } else {
                        None
                    };
                    let mut nas_p2 = cur.node.target.nas_pole2_hz;
                    let mut nas_z2 = cur.node.target.nas_zero2_hz;
                    let mut w_lat = cur.node.w_lat;
                    let mut lat_z = cur.node.lat_zero_hz;
                    let mut lat_p = cur.node.lat_pole_hz;
                    let mut rd_d = cur.node.target.rd_delta;
                    let mut ah_m = cur.node.target.ah_min;
                    let mut bah_m = cur.node.target.breathy_ah;
                    let mut cr_m = cur.node.target.creak_min;

                    let fwd_split = if cur.node.role == "medial" {
                        0.58
                    } else {
                        0.45
                    };
                    let bwd_split = if idx > 0 && v_spans[idx - 1].node.role == "medial" {
                        0.34
                    } else {
                        0.45
                    };

                    if idx + 1 < v_spans.len() && local_u > fwd_split {
                        let nxt = &v_spans[idx + 1];
                        let w = cos_smooth((local_u - fwd_split) / (1.0 - fwd_split)) * 0.50;
                        form = blend_ipa_formants(form, nxt.node.target.formants, w);
                        bw = blend_ipa_formants(bw, nxt.node.target.bandwidths, w);
                        w_nas = w_nas * (1.0 - w) + nxt.node.target.w_nas * w;
                        w_lat = w_lat * (1.0 - w) + nxt.node.w_lat * w;
                        rd_d = rd_d * (1.0 - w) + nxt.node.target.rd_delta * w;
                        ah_m = ah_m * (1.0 - w) + nxt.node.target.ah_min * w;
                        bah_m = bah_m * (1.0 - w) + nxt.node.target.breathy_ah * w;
                        cr_m = cr_m * (1.0 - w) + nxt.node.target.creak_min * w;
                        if nxt.node.target.nas_zero_direct {
                            nas_z_direct = Some(true);
                            nas_p2 = nas_p2.or(nxt.node.target.nas_pole2_hz);
                            nas_z2 = nas_z2.or(nxt.node.target.nas_zero2_hz);
                        }
                    } else if idx > 0 && local_u < bwd_split {
                        let prv = &v_spans[idx - 1];
                        let w = (1.0 - cos_smooth(local_u / bwd_split)) * 0.50;
                        form = blend_ipa_formants(form, prv.node.target.formants, w);
                        bw = blend_ipa_formants(bw, prv.node.target.bandwidths, w);
                        w_nas = w_nas * (1.0 - w) + prv.node.target.w_nas * w;
                        w_lat = w_lat * (1.0 - w) + prv.node.w_lat * w;
                        bah_m = bah_m * (1.0 - w) + prv.node.target.breathy_ah * w;
                    }

                    if has_pharyng_spread {
                        // Vowel-spanning emphatic pharyngealization harmony (CˤV / VCˤ)
                        form[0] = (form[0] + 82.0 * v_s1).min(920.0 * v_s1);
                        form[1] = 0.62 * form[1] + 0.38 * (1120.0 * v_s2);
                    }
                    if let Some((sec_target, sec_dur)) = sec_art_glide {
                        if dt_from_onset < sec_dur && sec_dur > 0.004 {
                            let w_sec = 1.0 - cos_smooth(dt_from_onset / sec_dur);
                            form = blend_ipa_formants(form, sec_target, w_sec * 0.62);
                        }
                    }
                    if let Some(loc_form) = onset_locus_form {
                        if onset_trans_dur > 0.004 && tt - v_start < onset_trans_dur {
                            let w_loc = 1.0 - cos_smooth((tt - v_start) / onset_trans_dur);
                            form = blend_ipa_formants(form, loc_form, w_loc * 0.85);
                        }
                    }
                    if let Some((carry_w, carry_z)) = last_onset_nasal_carry {
                        // Decouple velic decay (28ms smooth carryover) from crisp 6ms oral F1/F2 release:
                        // preserves full nasal sonorant resonance without turning /m,n,ŋ,ɴ/ into [b,d,g]!
                        let carry_dur = 0.028;
                        if dt_from_onset < carry_dur {
                            let w_c = carry_w * (1.0 - cos_smooth(dt_from_onset / carry_dur));
                            if w_c > w_nas {
                                w_nas = w_c;
                                nas_z = carry_z;
                                nas_z_direct = Some(true);
                            }
                        }
                    }
                    if last_onset_is_implosive && dt_from_onset < 0.024 {
                        // Ingressive low-F1 release dip on implosives
                        let w_imp = 1.0 - cos_smooth(dt_from_onset / 0.024);
                        form[0] = form[0] * (1.0 - 0.38 * w_imp) + (215.0 * v_s1) * (0.38 * w_imp);
                    }

                    if let Some(fc) = first_coda {
                        if has_unrel_stop_coda {
                            let pinch_win = (v_total * 0.45).min(0.024);
                            if v_end - tt <= pinch_win {
                                let u_pinch = cos_smooth(1.0 - (v_end - tt) / pinch_win.max(1e-4));
                                form = blend_ipa_formants(form, fc.spec.locus, 0.84 * u_pinch);
                            }
                        } else if has_glottal_coda {
                            if v_end - tt <= glot_shut_win {
                                let u_glot =
                                    cos_smooth(1.0 - (v_end - tt) / glot_shut_win.max(1e-4));
                                let target_pressed_delta = 0.76 - base_rd;
                                rd_d = rd_d * (1.0 - u_glot) + target_pressed_delta * u_glot;
                                cr_m = cr_m.max(0.14 * u_glot);
                            }
                        } else {
                            let coda_win = (v_total * 0.36).min(0.036);
                            if v_end - tt <= coda_win && fc.spec.locus_weight > 0.05 {
                                let u_coda = cos_smooth(1.0 - (v_end - tt) / coda_win.max(1e-4));
                                form = blend_ipa_formants(form, fc.spec.locus, 0.46 * u_coda);
                                if has_nasal_coda && w_nas < 0.40 {
                                    w_nas = w_nas.max(0.40 * u_coda);
                                    nas_z = fc.spec.nas_zero_hz;
                                }
                                if has_lateral_coda {
                                    w_lat = w_lat.max(0.45 * u_coda);
                                    lat_z = lat_z.or(fc.spec.lat_zero_hz);
                                    lat_p = lat_p.or(fc.spec.lat_pole_hz);
                                }
                            }
                        }
                    } else if let Some(next_syl) = next_adjacent_syl {
                        if !next_syl.onset_items.is_empty() {
                            let next_win = (v_total * 0.20).min(0.016);
                            if v_end - tt <= next_win {
                                let u_next = cos_smooth(1.0 - (v_end - tt) / next_win.max(1e-4));
                                form =
                                    blend_ipa_formants(form, next_syl.prep_formants, 0.26 * u_next);
                            }
                        }
                    }

                    let intra_exhale_mul = match phrase_pos_by_token_idx.get(&p_syl.token_index) {
                        Some(pm)
                            if pm.phrase_syl_count >= 3
                                && p_syl.is_phrase_final
                                && !pm.ends_with_question
                                && u > 0.35 =>
                        {
                            1.0 - 0.10 * cos_smooth((u - 0.35) / 0.65)
                        }
                        _ => 1.0,
                    };

                    let mut env_av = 0.84 * pr_amp * intra_exhale_mul;
                    if last_onset_is_click {
                        // Preserve +6..+8 dB real-human click-to-vowel peak headroom + smooth 24 ms vowel
                        // onset swell so booming [a] never backward-masks the open-air click pop.
                        env_av *= 0.50;
                        if dt_from_onset < 0.024 {
                            env_av *= 0.14 + 0.86 * cos_smooth(dt_from_onset / 0.024);
                        }
                    }
                    if last_onset_is_implosive && dt_from_onset < 0.024 {
                        // High-amplitude ingressive release boost on implosives
                        let w_imp = 1.0 - cos_smooth(dt_from_onset / 0.024);
                        env_av *= 1.0 + 0.14 * w_imp;
                    }
                    if dt_from_onset < 0.016
                        && !last_onset_is_ejective
                        && !matches!(last_onset_spec, Some(sp) if sp.voiced)
                    {
                        env_av *= 0.42 + 0.58 * cos_smooth(dt_from_onset / 0.016);
                    }
                    // Brief hiatus dip separating space-delimited isolated IPA vowels (V # V)
                    if is_hiatus_before && dt_from_onset < 0.018 {
                        let u_hi = cos_smooth(dt_from_onset / 0.018);
                        env_av *= 0.04 + 0.96 * u_hi;
                        cr_m = cr_m.max(0.10 * (1.0 - u_hi));
                    }
                    if is_hiatus_after && v_end - tt < 0.020 {
                        let u_hi = cos_smooth((v_end - tt) / 0.020);
                        env_av *= 0.04 + 0.96 * u_hi;
                    }
                    if has_unrel_stop_coda && v_end - tt < 0.014 {
                        env_av *= 0.35 + 0.65 * cos_smooth((v_end - tt) / 0.014);
                    } else if has_glottal_coda && v_end - tt <= glot_shut_win {
                        let u_shut = cos_smooth(1.0 - (v_end - tt) / glot_shut_win.max(1e-4));
                        env_av *= 1.0 - u_shut;
                    } else if p_syl.coda_items.is_empty() && p_syl.is_phrase_final && u > 0.78 {
                        let u_fade = (u - 0.78) / 0.22;
                        env_av *= 1.0 - 0.62 * cos_smooth(u_fade);
                    } else if p_syl.coda_items.is_empty()
                        && matches!(
                            next_adjacent_syl.and_then(|ns| ns.onset_items.first()),
                            Some(oi) if matches!(oi.spec.category, IpaSegmentCategory::Stop | IpaSegmentCategory::Affricate)
                        )
                        && v_end - tt < 0.018
                    {
                        let u_seal = 1.0 - (v_end - tt) / 0.018;
                        env_av *= 1.0 - 0.72 * cos_smooth(u_seal);
                    }

                    if cur.node.seg.modifiers.voiceless {
                        env_av = 0.0;
                    }

                    let mut ah_val = ah_m;
                    let mut breathy_ah_val = bah_m;
                    let mut rd_val = base_rd + pr_rd + rd_d;
                    let mut tilt_val = pr_tilt;
                    if last_onset_is_ejective && dt_from_onset < 0.028 {
                        // Pressed laryngeal attack immediately following ejective glottalic lag
                        let w_ej = (-dt_from_onset / 0.016).exp();
                        rd_val -= 0.22 * w_ej;
                        cr_m = cr_m.max(0.16 * w_ej);
                    }
                    if breathy_carry_dur > 0.002 && dt_from_onset < breathy_carry_dur {
                        if let Some(sp) = last_onset_spec {
                            let w_br = 1.0 - cos_smooth(dt_from_onset / breathy_carry_dur);
                            if sp.base == "ɦ" {
                                rd_val += 0.12 * w_br;
                                ah_val = ah_val.max(0.02 * w_br);
                                breathy_ah_val = breathy_ah_val.max(sp.breathy_ah * 0.45 * w_br);
                                tilt_val += 1.1 * w_br;
                            } else {
                                let carry_rd = sp.onset_rd_delta * 0.75 * w_br;
                                if !(has_glottal_coda && v_end - tt <= glot_shut_win) {
                                    rd_val += carry_rd;
                                } else {
                                    rd_val += carry_rd
                                        * clamp((v_end - tt) / glot_shut_win.max(1e-4), 0.0, 1.0);
                                }
                                breathy_ah_val = breathy_ah_val.max(sp.breathy_ah * 0.55 * w_br);
                                tilt_val += 1.5 * w_br;
                            }
                        }
                    }

                    let safe_creak = if cr_m > 0.05 {
                        pr_creak.max(cr_m)
                    } else {
                        cr_m.max((pr_creak * 0.35).min(0.14))
                    };

                    let guarded_form = if !cur.node.is_syllabic_consonant {
                        apply_vowel_high_pitch_f1_guard(form, f0_inst, env_av)
                    } else {
                        form
                    };

                    let mut kv = KnotInput::new(f0_inst, guarded_form);
                    kv.av = Some(env_av);
                    kv.ah = Some(ah_val);
                    kv.breathy_ah = if breathy_ah_val > 1e-4 {
                        Some(breathy_ah_val)
                    } else {
                        None
                    };
                    kv.rd = Some(rd_val);
                    kv.tilt_db = Some(tilt_val);
                    kv.w_nas = Some(w_nas);
                    kv.nas_zero_hz = Some(nas_z);
                    kv.nas_zero_direct = nas_z_direct;
                    kv.nas_pole2_hz = nas_p2;
                    kv.nas_zero2_hz = nas_z2;
                    kv.w_lat = Some(w_lat);
                    kv.lat_zero_hz = lat_z;
                    kv.lat_pole_hz = lat_p;
                    kv.creak = Some(if cur.node.target.creak_min > 0.2 {
                        safe_creak.max(0.76)
                    } else {
                        safe_creak
                    });
                    if cur.node.target.creak_min > 0.2 {
                        // Deeper organic diplophonic secondary-pulse damping for explicit IPA creaky vowels (a̰)
                        kv.creak_irregularity = Some(0.72);
                        kv.subharmonic_mix = Some(0.84);
                    }
                    kv.bandwidths = Some(bw);
                    push_knot(&mut knots, tt, kv);

                    prev_exit_f0 = f0_inst;
                    prev_exit_formants = guarded_form;
                }

                // ===============================================================
                // 2C. Synthesize Coda Consonants
                // ===============================================================
                let mut coda_cur = v_end;
                for (k, c_item) in p_syl.coda_items.iter().enumerate() {
                    let sp = &c_item.spec;
                    let t_c0 = coda_cur;
                    let t_c1 = coda_cur + c_item.dur_sec;

                    if c_item.is_unreleased_stop {
                        landmarks.push(t_c0);
                        stop_closures.push(StopClosureInterval {
                            start: t_c0,
                            end: t_c1,
                            ..StopClosureInterval::default()
                        });
                        let mut ku0 = KnotInput::new(prev_exit_f0, sp.locus);
                        ku0.av = Some(0.0);
                        ku0.ah = Some(0.0);
                        ku0.rd = Some(base_rd + 0.14);
                        ku0.voiced_stop = Some(0.0);
                        ku0.w_nas = Some(0.0);
                        push_knot(&mut knots, t_c0 + 0.0015, ku0);

                        let mut ku1 = KnotInput::new(prev_exit_f0, sp.locus);
                        ku1.av = Some(0.0);
                        ku1.ah = Some(0.0);
                        ku1.rd = Some(base_rd + 0.18);
                        ku1.voiced_stop = Some(0.0);
                        ku1.w_nas = Some(0.0);
                        push_knot(&mut knots, t_c1 - 0.001, ku1);

                        landmarks.push(t_c1);
                        prev_exit_formants = sp.locus;
                        prev_ended_voiced = false;
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        add_event(
                            &mut events_gt,
                            t_c0,
                            "唯闭收束",
                            format!("{} 入声唯闭塞尾", c_item.seg.raw),
                        );
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "唯闭塞音静默持阻（零爆破）".to_string(),
                        });
                    } else if c_item.is_glottal_stop {
                        landmarks.push(t_c0);
                        stop_closures.push(StopClosureInterval {
                            start: t_c0,
                            end: t_c1,
                            ..StopClosureInterval::default()
                        });
                        let mut kg0 = KnotInput::new(prev_exit_f0 * 0.98, prev_exit_formants);
                        kg0.av = Some(0.0);
                        kg0.ah = Some(0.0);
                        kg0.rd = Some(0.76);
                        kg0.creak = Some(0.14);
                        kg0.creak_irregularity = Some(0.45);
                        kg0.voiced_stop = Some(0.0);
                        push_knot(&mut knots, t_c0 + 0.0015, kg0);

                        let mut kg1 = KnotInput::new(prev_exit_f0 * 0.97, prev_exit_formants);
                        kg1.av = Some(0.0);
                        kg1.ah = Some(0.0);
                        kg1.rd = Some(0.76);
                        kg1.creak = Some(0.0);
                        kg1.voiced_stop = Some(0.0);
                        push_knot(&mut knots, t_c1 - 0.001, kg1);

                        landmarks.push(t_c1);
                        prev_ended_voiced = false;
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        add_event(
                            &mut events_gt,
                            t_c0,
                            "喉塞急收",
                            format!("{} 紧喉截断", c_item.seg.raw),
                        );
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "声门紧闭急收".to_string(),
                        });
                    } else if sp.category == IpaSegmentCategory::Trill {
                        add_event(
                            &mut events_gt,
                            t_c0,
                            "韵尾颤音",
                            format!("{} 韵尾颤音", c_item.seg.raw),
                        );
                        emit_trill_trajectory(
                            &mut knots,
                            &mut landmarks,
                            &mut stop_closures,
                            &mut consonants,
                            &mut push_knot,
                            base_rd,
                            t_c0,
                            t_c1,
                            sp,
                            sp.locus,
                            |tt| {
                                let (pr_f0, _, _, pr_tilt, _, pr_amp) =
                                    eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                                prev_exit_f0 = pr_f0;
                                (pr_f0, pr_tilt, pr_amp)
                            },
                        );
                        prev_exit_formants = sp.locus;
                        prev_ended_voiced = sp.voiced;
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "韵尾颤音".to_string(),
                        });
                    } else if sp.category == IpaSegmentCategory::Tap {
                        let t_mid = 0.5 * (t_c0 + t_c1);
                        let (pr_mid_f0, _, _, _, _, pr_mid_amp) =
                            eval_prosody_for_syllable(p_syl, syl_seq_idx, t_mid);
                        add_event(
                            &mut events_gt,
                            t_mid,
                            "韵尾闪音",
                            format!("{} 韵尾轻击", c_item.seg.raw),
                        );
                        emit_tap_trajectory(
                            &mut knots,
                            &mut landmarks,
                            &mut stop_closures,
                            &mut consonants,
                            &mut push_knot,
                            base_rd,
                            t_c0,
                            t_c1,
                            sp,
                            prev_exit_formants,
                            sp.locus,
                            pr_mid_f0,
                            pr_mid_amp,
                            true,
                        );
                        prev_exit_f0 = pr_mid_f0;
                        prev_exit_formants = sp.locus;
                        prev_ended_voiced = sp.voiced;
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "韵尾闪音".to_string(),
                        });
                    } else if matches!(
                        sp.category,
                        IpaSegmentCategory::Nasal
                            | IpaSegmentCategory::Liquid
                            | IpaSegmentCategory::Glide
                    ) {
                        landmarks.push(t_c0);
                        let n_coda_steps = ((c_item.dur_sec / 0.008).ceil() as usize).max(3);
                        for s in 0..=n_coda_steps {
                            let u = s as f64 / n_coda_steps as f64;
                            let tt = t_c0 + u * (c_item.dur_sec - 0.001).max(0.001);
                            let (pr_f0, _, pr_rd, pr_tilt, pr_creak, pr_amp) =
                                eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                            let fade_tail = if p_syl.is_phrase_final
                                && k + 1 == p_syl.coda_items.len()
                                && u > 0.62
                            {
                                1.0 - 0.68 * cos_smooth((u - 0.62) / 0.38)
                            } else {
                                1.0 - 0.16 * u
                            };
                            let form = blend_ipa_formants(
                                prev_exit_formants,
                                sp.locus,
                                0.55 + 0.45 * cos_smooth(u),
                            );
                            let mut ks = KnotInput::new(pr_f0, form);
                            ks.av = Some(
                                (if sp.voiced { sp.hold_av } else { 0.0 }) * pr_amp * fade_tail,
                            );
                            ks.ah = Some(if sp.voiced { sp.ah_level } else { 0.45 });
                            ks.rd = Some(base_rd + pr_rd + 0.05);
                            ks.tilt_db = Some(pr_tilt + if sp.w_nas > 0.4 { 1.6 } else { 0.8 });
                            ks.w_nas = Some(sp.w_nas);
                            ks.nas_zero_hz = Some(sp.nas_zero_hz);
                            if sp.category == IpaSegmentCategory::Nasal {
                                ks.nas_zero_direct = Some(true);
                            }
                            ks.w_lat = Some(sp.w_lat);
                            ks.lat_zero_hz = sp.lat_zero_hz;
                            ks.lat_pole_hz = sp.lat_pole_hz;
                            ks.creak = Some((pr_creak * 0.18).min(0.045));
                            push_knot(&mut knots, tt, ks);
                            prev_exit_f0 = pr_f0;
                        }
                        prev_exit_formants = sp.locus;
                        prev_ended_voiced = sp.voiced;
                        landmarks.push(t_c1);
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        add_event(
                            &mut events_gt,
                            t_c0,
                            "韵尾起始",
                            format!("{} 响音韵尾", c_item.seg.raw),
                        );
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "响音韵尾收束".to_string(),
                        });
                    } else if matches!(
                        sp.category,
                        IpaSegmentCategory::Stop | IpaSegmentCategory::Affricate
                    ) {
                        let clos_frac = if sp.category == IpaSegmentCategory::Stop {
                            0.68
                        } else {
                            0.45
                        };
                        let t_rel = t_c0 + c_item.dur_sec * clos_frac;
                        landmarks.push(t_c0);
                        stop_closures.push(StopClosureInterval {
                            start: t_c0,
                            end: t_rel,
                            ..StopClosureInterval::default()
                        });
                        let bar_av = if sp.voiced {
                            sp.voice_bar_av * 0.85
                        } else {
                            0.0
                        };
                        let mut kc0 = KnotInput::new(prev_exit_f0, sp.locus);
                        kc0.av = Some(bar_av);
                        kc0.ah = Some(0.0);
                        kc0.rd = Some(base_rd + 0.12);
                        kc0.voiced_stop = Some(sp.voiced_stop);
                        push_knot(&mut knots, t_c0 + 0.002, kc0);

                        let mut kc1 = KnotInput::new(prev_exit_f0, sp.locus);
                        kc1.av = Some(bar_av * 0.7);
                        kc1.ah = Some(0.0);
                        kc1.rd = Some(base_rd + 0.14);
                        kc1.voiced_stop = Some(sp.voiced_stop);
                        push_knot(&mut knots, t_rel - 0.001, kc1);

                        landmarks.push(t_rel);
                        if sp.category == IpaSegmentCategory::Stop {
                            push_consonant_turbulence(
                                &mut consonants,
                                "burst",
                                "burst",
                                t_rel,
                                (t_rel + sp.burst_sec.max(0.005)).min(t_c1),
                                sp,
                                sp.burst_amp * 0.68,
                                TurbulenceExtra::default(),
                            );
                        } else {
                            push_consonant_turbulence(
                                &mut consonants,
                                "affricate",
                                "affricate_unasp",
                                t_rel,
                                t_c1,
                                sp,
                                sp.fric_amp * 0.78,
                                TurbulenceExtra::default(),
                            );
                        }
                        let mut ke = KnotInput::new(prev_exit_f0, sp.locus);
                        ke.av = Some(0.0);
                        ke.ah = Some(0.06);
                        ke.rd = Some(base_rd + 0.18);
                        push_knot(&mut knots, t_c1 - 0.001, ke);

                        prev_exit_formants = sp.locus;
                        prev_ended_voiced = false;
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        add_event(
                            &mut events_gt,
                            t_rel,
                            "韵尾除阻",
                            format!("{} 韵尾释放", c_item.seg.raw),
                        );
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "塞/塞擦韵尾除阻".to_string(),
                        });
                    } else {
                        landmarks.push(t_c0);
                        let followed_by_voiceless = matches!(
                            next_adjacent_syl.and_then(|ns| ns.onset_items.first()),
                            Some(oi) if !oi.spec.voiced
                        ) || (k + 1 < p_syl.coda_items.len()
                            && !p_syl.coda_items[k + 1].spec.voiced);
                        let is_devoiced_uvular =
                            sp.base == "ʁ" && (followed_by_voiceless || p_syl.is_phrase_final);

                        if sp.base != "ɦ" && sp.base != "h" && sp.fric_amp > 1e-4 {
                            let turb_end = if sp.voiced && !is_devoiced_uvular {
                                t_c0 + c_item.dur_sec * 0.82
                            } else {
                                t_c1
                            };
                            push_consonant_turbulence(
                                &mut consonants,
                                "fricative",
                                if sp.use_jet_model {
                                    "fricative_sib"
                                } else {
                                    "fricative"
                                },
                                t_c0,
                                turb_end,
                                sp,
                                sp.fric_amp * if is_devoiced_uvular { 1.05 } else { 0.85 },
                                TurbulenceExtra {
                                    attack_ms: Some(10.0),
                                    release_ms: Some(16.0),
                                    ..TurbulenceExtra::default()
                                },
                            );
                        }
                        if sp.voiced {
                            let n_fric_coda_steps =
                                ((c_item.dur_sec / 0.012).ceil() as usize).max(3);
                            for fs in 0..=n_fric_coda_steps {
                                let u = fs as f64 / n_fric_coda_steps as f64;
                                let tt = t_c0 + 0.0015 + u * (c_item.dur_sec - 0.0025).max(0.002);
                                let (pr_f0, _, pr_rd, pr_tilt, pr_creak, pr_amp) =
                                    eval_prosody_for_syllable(p_syl, syl_seq_idx, tt);
                                let is_terminal =
                                    p_syl.is_phrase_final && k + 1 == p_syl.coda_items.len();
                                let taper = if is_devoiced_uvular {
                                    (1.0 - 0.88 * cos_smooth(u)) * 0.65
                                } else if is_terminal && u > 0.55 {
                                    1.0 - 0.85 * cos_smooth((u - 0.55) / 0.45)
                                } else {
                                    1.0 - 0.22 * u
                                };
                                let form = blend_ipa_formants(
                                    prev_exit_formants,
                                    sp.locus,
                                    0.42 + 0.58 * cos_smooth((u / 0.65).min(1.0)),
                                );
                                let mut kf = KnotInput::new(pr_f0, form);
                                kf.av = Some(sp.hold_av * pr_amp * taper);
                                kf.ah = Some(sp.ah_level * (1.0 - 0.5 * u));
                                kf.rd = Some(
                                    base_rd
                                        + pr_rd
                                        + sp.onset_rd_delta
                                        + if is_terminal { 0.14 * u } else { 0.04 },
                                );
                                kf.tilt_db =
                                    Some(pr_tilt + 1.2 + if is_terminal { 1.8 * u } else { 0.0 });
                                kf.w_lat = Some(sp.w_lat);
                                kf.lat_zero_hz = sp.lat_zero_hz;
                                kf.lat_pole_hz = sp.lat_pole_hz;
                                kf.creak = Some((pr_creak * 0.15).min(0.04));
                                push_knot(&mut knots, tt, kf);
                                prev_exit_f0 = pr_f0;
                            }
                            prev_ended_voiced = !p_syl.is_phrase_final;
                        } else {
                            let c_form = if sp.base == "h" {
                                prev_exit_formants
                            } else {
                                sp.locus
                            };
                            let mut kf0 = KnotInput::new(prev_exit_f0, c_form);
                            kf0.av = Some(0.0);
                            kf0.ah = Some(if sp.base == "h" {
                                sp.ah_level * 0.75
                            } else {
                                sp.ah_level
                            });
                            kf0.rd = Some(base_rd + 0.16);
                            kf0.w_lat = Some(sp.w_lat);
                            kf0.lat_zero_hz = sp.lat_zero_hz;
                            kf0.lat_pole_hz = sp.lat_pole_hz;
                            push_knot(&mut knots, t_c0 + 0.002, kf0);

                            let mut kf1 = KnotInput::new(prev_exit_f0, c_form);
                            kf1.av = Some(0.0);
                            kf1.ah = Some(0.0);
                            kf1.rd = Some(base_rd + 0.20);
                            push_knot(&mut knots, t_c1 - 0.001, kf1);
                            prev_ended_voiced = false;
                        }
                        landmarks.push(t_c1);
                        prev_exit_formants = if sp.base == "h" || sp.base == "ɦ" {
                            prev_exit_formants
                        } else {
                            sp.locus
                        };
                        add_phone(&mut phones_gt, t_c0, t_c1, &c_item.seg.raw, "coda");
                        add_event(
                            &mut events_gt,
                            t_c0,
                            "韵尾擦音",
                            format!("{} 韵尾擦音", c_item.seg.raw),
                        );
                        guide_segments.push(TargetGuideSegment {
                            label: c_item.seg.raw.clone(),
                            pinyin_part: c_item.seg.raw.clone(),
                            role: "coda".to_string(),
                            hint: "擦音韵尾".to_string(),
                        });
                    }

                    coda_cur = t_c1;
                }

                if p_syl.coda_items.is_empty() {
                    prev_ended_voiced =
                        !p_syl.vocalic_nodes.last().unwrap().seg.modifiers.voiceless;
                    prev_was_open_word_final = p_syl.token.word_final && prev_ended_voiced;
                } else {
                    prev_was_open_word_final = false;
                }

                if p_syl.is_phrase_final {
                    landmarks.push(p_syl.t_end);
                    let mut kp = KnotInput::new(prev_exit_f0 * 0.98, prev_exit_formants);
                    kp.av = Some(0.0);
                    kp.ah = Some(0.0);
                    kp.rd = Some(1.32);
                    kp.tilt_db = Some(4.8);
                    kp.w_nas = Some(0.0);
                    kp.w_lat = Some(0.0);
                    push_knot(&mut knots, p_syl.t_end + 0.003, kp);
                }

                add_event(
                    &mut events_gt,
                    p_syl.t_end,
                    "音节结束",
                    format!("{} 音节结束", tok.ipa),
                );
                raw_syllables_gt.push(GroundTruthSyllable {
                    xmin: p_syl.t_start,
                    xmax: p_syl.t_end,
                    text: tok.raw.clone(),
                    pinyin: tok.ipa.clone(),
                    phonetic: Some(tok.ipa.clone()),
                    tone: map_tone_to_summary_int(tok),
                    ..GroundTruthSyllable::default()
                });
            }
        }
    }

    // Final trailing silence & smooth terminal decay
    {
        let mut kt = KnotInput::new(prev_exit_f0 * 0.95, prev_exit_formants);
        kt.av = Some(0.0);
        kt.ah = Some(0.0);
        kt.rd = Some(1.35);
        kt.tilt_db = Some(5.2);
        push_knot(&mut knots, total_duration, kt);
    }
    add_phone(&mut phones_gt, cursor, total_duration, "", "silence");

    // Build gapless monotonic [0, totalDuration] syllable groundTruth
    let mut syllables_gt: Vec<GroundTruthSyllable> = Vec::with_capacity(raw_syllables_gt.len() + 3);
    let mut s_cur = 0.0;
    for mut sy in raw_syllables_gt {
        if sy.xmin > s_cur + 1e-4 {
            syllables_gt.push(GroundTruthSyllable {
                xmin: s_cur,
                xmax: sy.xmin,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                ..GroundTruthSyllable::default()
            });
        }
        let xmin = syllables_gt.last().map(|s| s.xmax).unwrap_or(sy.xmin);
        sy.xmin = xmin;
        s_cur = sy.xmax;
        syllables_gt.push(sy);
    }
    if total_duration > s_cur + 1e-4 {
        syllables_gt.push(GroundTruthSyllable {
            xmin: s_cur,
            xmax: total_duration,
            text: String::new(),
            pinyin: String::new(),
            tone: 0,
            ..GroundTruthSyllable::default()
        });
    }
    if let Some(last_syl) = syllables_gt.last_mut() {
        last_syl.xmax = total_duration;
    }
    if let Some(last_ph) = phones_gt.last_mut() {
        last_ph.xmax = total_duration;
    }

    events_gt.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    landmarks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut boundary_count = 0usize;
    let mut last_bnd = -1.0;
    for p in phones_gt.iter().take(phones_gt.len().saturating_sub(1)) {
        let b = p.xmax;
        if b <= 0.002 || b >= total_duration - 0.002 {
            continue;
        }
        if last_bnd >= 0.0 && b - last_bnd <= 1e-3 {
            continue;
        }
        boundary_count += 1;
        last_bnd = b;
    }

    let seg_count = guide_segments.len();
    let target_guide = TargetGuide {
        segments: guide_segments,
        segment_count: Some(seg_count),
        boundary_count,
        summary: format!(
            "IPA 音段目标：共 {} 个音段（{} 条声学边界）",
            seg_count, boundary_count
        ),
        rule_summary: "静音留空，按各 IPA 音段声学边界切分起止位置".to_string(),
    };

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref: base_f0,
        vt_scale: plan_vt_scale,
        seed,
        noise_floor_db: ov.noise_floor_db,
        knots,
        landmarks,
        stop_closures,
        consonants,
        pitch_smooth_sec: Some(0.0045),
        ..SynthesisPlan::default()
    };

    let has_lexical_tone = active_syl_tokens.iter().any(|s| {
        !s.tone.targets.is_empty()
            && s.tone.kind != IpaToneKind::Unmarked
            && s.tone.kind != IpaToneKind::Accent
    });

    Ok(CompileIpaResult {
        plan,
        ground_truth: GroundTruth {
            duration: total_duration,
            syllables: syllables_gt,
            phones: phones_gt,
            events: events_gt,
            target_guide,
        },
        tokens: tokens.to_vec(),
        meta: CompileIpaMeta {
            lang: "ipa".to_string(),
            voice,
            f0_ref: base_f0,
            vt_scale,
            speed,
            syllable_count: active_syl_tokens.len(),
            has_lexical_tone,
            format: ov.format.unwrap_or(IpaInputFormat::Auto),
        },
    })
}

/// Compiles a pre-parsed `&[ParsedIpaToken]` sequence into a Klatt-LF `SynthesisPlan` + `GroundTruth`.
pub fn compile_ipa_from_tokens(
    tokens: &[ParsedIpaToken],
    overrides: Option<&IpaCompileOverrides>,
) -> CompileIpaResult {
    let default_ov = IpaCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);
    try_compile_ipa_from_tokens(tokens, Some(ov))
        .unwrap_or_else(|_| build_silent_fallback_result(tokens, ov))
}

/// Fallible one-call IPA/X-SAMPA compiler returning `Err` on empty/non-syllabic input.
pub fn try_compile_ipa_utterance(
    input: &str,
    overrides: Option<&IpaCompileOverrides>,
) -> Result<CompileIpaResult, String> {
    let default_ov = IpaCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);
    let parse_opts = ov.to_parse_options();
    let tokens = try_parse_ipa_sequence(input, Some(&parse_opts))?;
    try_compile_ipa_from_tokens(&tokens, Some(ov))
}

/// Compiles an IPA or X-SAMPA string directly into a Klatt-LF `SynthesisPlan` + `GroundTruth`.
pub fn compile_ipa_utterance(
    input: &str,
    overrides: Option<&IpaCompileOverrides>,
) -> CompileIpaResult {
    let default_ov = IpaCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_ov);
    let parse_opts = ov.to_parse_options();
    let tokens = parse_ipa_sequence(input, Some(&parse_opts));
    compile_ipa_from_tokens(&tokens, Some(ov))
}
