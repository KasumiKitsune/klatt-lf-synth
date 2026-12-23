//! Korean utterance compiler: `ParsedKoreanToken` -> `SynthesisPlan` + `GroundTruth`.

use crate::acoustic_tables::{
    decompose_jungseong, glide_onset_formants, korean_coda_spec, korean_onset_spec,
    korean_vowel_bandwidths, korean_vowel_formant_by_gender, KoreanConsonantManner,
    KoreanGlideKind,
};
use crate::parser::try_parse_korean_sequence;
use crate::types::{
    BoundaryTone, CompileKoreanMeta, CompileKoreanResult, FormantQuad, Jongseong,
    KoreanCompileOverrides, KoreanSyllableToken, ParsedKoreanToken,
};
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, SpanProsodyContext, StopClosureInterval, SynthesisKnot,
    SynthesisPlan, TargetGuide, TargetGuideSegment, VoiceGender, VowelFormantShift,
};

#[inline]
fn st_to_hz(f0_ref: f64, st: f64) -> f64 {
    (f0_ref * (2.0_f64).powf(st / 12.0)).clamp(55.0, 520.0)
}

#[inline]
fn blend_formants(a: FormantQuad, b: FormantQuad, alpha: f64) -> FormantQuad {
    let t = alpha.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

#[inline]
fn scale_formants(
    raw: FormantQuad,
    profile_scale: [f64; 4],
    inv_vt: f64,
    shift: Option<&VowelFormantShift>,
) -> FormantQuad {
    let f1_s = shift.and_then(|s| s.f1_scale).unwrap_or(1.0);
    let f2_s = shift.and_then(|s| s.f2_scale).unwrap_or(1.0);
    let f3_s = shift.and_then(|s| s.f3_scale).unwrap_or(1.0);
    [
        (raw[0] * profile_scale[0] * inv_vt * f1_s).clamp(180.0, 1200.0),
        (raw[1] * profile_scale[1] * inv_vt * f2_s).clamp(550.0, 3400.0),
        (raw[2] * profile_scale[2] * inv_vt * f3_s).clamp(1600.0, 4200.0),
        (raw[3] * profile_scale[3] * inv_vt).clamp(2800.0, 4900.0),
    ]
}

#[inline]
fn scale_locus(raw_female: FormantQuad, locus_freq_scale: f64) -> FormantQuad {
    [
        (raw_female[0] * locus_freq_scale).clamp(180.0, 1000.0),
        (raw_female[1] * locus_freq_scale).clamp(580.0, 3200.0),
        (raw_female[2] * locus_freq_scale).clamp(1700.0, 4100.0),
        (raw_female[3] * locus_freq_scale).clamp(2800.0, 4800.0),
    ]
}

#[derive(Default, Clone, Copy)]
struct KnotProps {
    f0: Option<f64>,
    av: Option<f64>,
    rd: Option<f64>,
    ah: Option<f64>,
    breathy_ah: Option<f64>,
    tilt_db: Option<f64>,
    w_nas: Option<f64>,
    nas_zero_hz: Option<f64>,
    w_lat: Option<f64>,
    lat_zero_hz: Option<f64>,
    lat_pole_hz: Option<f64>,
    voiced_stop: Option<f64>,
    formants: Option<FormantQuad>,
    bws: Option<FormantQuad>,
}

/// Stateful knot builder modeled after `klatt-japanese::KnotBuilder`.
/// Always populates every acoustic track (`f1..f4`, `bw1..bw4`, `f0`, `av`, `rd`, `ah`, `tilt_db`)
/// so `klatt-dsp` never snaps omitted fields back to schwa defaults, and never emits `oq_override`
/// transitions through `0.0` (which would clamp `oq` to 0.36 mid-vowel in `glottal_lf.rs`).
struct KoreanKnotBuilder {
    knots: Vec<SynthesisKnot>,
    base_rd: f64,
    default_nas_zero: f64,
    lat_zero_hz: f64,
    lat_pole_hz: f64,
    last_f0: f64,
    last_formants: FormantQuad,
    last_bws: FormantQuad,
    last_tilt_db: f64,
}

impl KoreanKnotBuilder {
    fn new(
        f0_ref: f64,
        base_rd: f64,
        default_nas_zero: f64,
        lat_zero_hz: f64,
        lat_pole_hz: f64,
        init_formants: FormantQuad,
        init_bws: FormantQuad,
    ) -> Self {
        Self {
            knots: Vec::new(),
            base_rd,
            default_nas_zero,
            lat_zero_hz,
            lat_pole_hz,
            last_f0: f0_ref,
            last_formants: init_formants,
            last_bws: init_bws,
            last_tilt_db: 0.0,
        }
    }

    fn push(&mut self, t: f64, props: KnotProps) {
        let min_t = self.knots.last().map(|k| k.t + 1e-4).unwrap_or(0.0);
        let safe_t = t.max(min_t);

        let f0 = props.f0.unwrap_or(self.last_f0).clamp(55.0, 520.0);
        let av = props.av.unwrap_or(0.0).clamp(0.0, 1.05);
        let rd = props.rd.unwrap_or(self.base_rd).clamp(
            (self.base_rd - 0.18).max(0.50),
            (self.base_rd + 0.22).min(2.35),
        );
        let ah = props.ah.unwrap_or(0.0).clamp(0.0, 0.95);
        let breathy_ah = props.breathy_ah.unwrap_or(0.0).clamp(0.0, 0.35);
        let tilt_db = props.tilt_db.unwrap_or(self.last_tilt_db).clamp(-2.5, 4.5);
        let w_nas = props.w_nas.unwrap_or(0.0).clamp(0.0, 1.0);
        let nas_zero_hz = props.nas_zero_hz.unwrap_or(self.default_nas_zero);
        let w_lat = props.w_lat.unwrap_or(0.0).clamp(0.0, 1.0);
        let voiced_stop = props.voiced_stop.unwrap_or(0.0).clamp(0.0, 1.0);
        let f = props.formants.unwrap_or(self.last_formants);
        let bw = props.bws.unwrap_or(self.last_bws);

        self.last_f0 = f0;
        self.last_formants = f;
        self.last_bws = bw;
        self.last_tilt_db = tilt_db;

        self.knots.push(SynthesisKnot {
            t: safe_t,
            f0: Some(f0),
            av: Some(av),
            rd: Some(rd),
            ah: Some(ah),
            breathy_ah: if breathy_ah > 1e-4 {
                Some(breathy_ah)
            } else {
                Some(0.0)
            },
            tilt_db: Some(tilt_db),
            w_nas: Some(w_nas),
            nas_zero_hz: Some(nas_zero_hz),
            w_lat: Some(w_lat),
            lat_zero_hz: props.lat_zero_hz.or(if w_lat > 1e-4 {
                Some(self.lat_zero_hz)
            } else {
                None
            }),
            lat_pole_hz: props.lat_pole_hz.or(if w_lat > 1e-4 {
                Some(self.lat_pole_hz)
            } else {
                None
            }),
            voiced_stop: Some(voiced_stop),
            f1: Some(f[0]),
            f2: Some(f[1]),
            f3: Some(f[2]),
            f4: Some(f[3]),
            bw1: Some(bw[0]),
            bw2: Some(bw[1]),
            bw3: Some(bw[2]),
            bw4: Some(bw[3]),
            ..Default::default()
        });
    }
}

/// Compute Seoul Korean Accentual Phrase (AP) pitch target in semitones relative to `f0_ref`.
fn compute_ap_pitch_st(
    syl: &KoreanSyllableToken,
    high_ap: bool,
    f0_span_eff: f64,
    declination_st: f64,
    prosody_ctx: &SpanProsodyContext,
) -> (f64, f64) {
    // Calibrated against native Seoul Korean (ko-KR) F0 contours:
    // - Low-initial AP (lenis/sonorant): starts low (-3.8 st) and rises smoothly across the AP.
    // - High-initial AP (aspirated/tense/s/h): starts high (+2.8 st) and stays elevated or gently tapers.
    // - Avoids abrupt syllable-2 spikes and Mandarin-Tone-4 drops on high-initial monosyllables.
    let base_st = if syl.ap_len <= 1 {
        if high_ap {
            2.6
        } else {
            -3.6
        }
    } else if syl.ap_len == 2 {
        match (high_ap, syl.pos_in_ap) {
            (false, 0) => -3.8,
            (false, _) => 1.8,
            (true, 0) => 2.8,
            (true, _) => 2.0,
        }
    } else if syl.ap_len == 3 {
        match (high_ap, syl.pos_in_ap) {
            (false, 0) => -3.8,
            (false, 1) => 0.6,
            (false, _) => 2.2,
            (true, 0) => 3.0,
            (true, 1) => 1.4,
            (true, _) => 1.8,
        }
    } else if syl.ap_len == 4 {
        match (high_ap, syl.pos_in_ap) {
            (false, 0) => -3.8,
            (false, 1) => -1.2,
            (false, 2) => 0.6,
            (false, _) => 1.8,
            (true, 0) => 3.2,
            (true, 1) => 1.6,
            (true, 2) => -0.6,
            (true, _) => 1.2,
        }
    } else {
        // 5+ syllables (e.g. 안녕하세요 / 테스트입니다): smooth Seoul AP arch
        let frac = syl.pos_in_ap as f64 / (syl.ap_len - 1) as f64;
        if high_ap {
            // High start (+3.4 st) tapering smoothly down toward AP end
            3.4 - 4.6 * frac
        } else {
            // Low start (-4.0 st) rising smoothly toward AP final H (+0.8 st)
            -4.0 + 4.8 * frac
        }
    };

    let start_st = base_st * f0_span_eff + declination_st;
    let end_st = match syl.boundary_tone {
        BoundaryTone::None => {
            // Slight natural continuation drift within AP
            if !high_ap && syl.pos_in_ap + 1 < syl.ap_len {
                start_st + 0.4 * f0_span_eff
            } else {
                start_st
            }
        }
        BoundaryTone::DeclarativeL => {
            if prosody_ctx.in_question && prosody_ctx.is_clause_final {
                if prosody_ctx.is_wh_question {
                    2.6 * f0_span_eff + declination_st
                } else {
                    5.2 * f0_span_eff + declination_st
                }
            } else {
                // Smooth sentence-final declarative fall (L%)
                -5.2 * f0_span_eff + declination_st
            }
        }
        BoundaryTone::InterrogativeH => {
            if prosody_ctx.is_wh_question {
                2.6 * f0_span_eff + declination_st
            } else {
                5.4 * f0_span_eff + declination_st
            }
        }
        BoundaryTone::ContinuationLH => {
            // Smooth monotonic Seoul Korean continuation rise (no Tone-3 dip)
            (start_st + 3.2 * f0_span_eff).max(3.6 * f0_span_eff + declination_st)
        }
    };

    (start_st, end_st)
}

pub fn try_compile_korean_utterance(
    input: &str,
    overrides: Option<&KoreanCompileOverrides>,
) -> Result<CompileKoreanResult, String> {
    let tokens = try_parse_korean_sequence(input)?;
    let ov = overrides.cloned().unwrap_or_default();

    let voice = ov.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let is_male = gender == VoiceGender::Male;

    let f0_scale = ov.f0_scale.unwrap_or(1.0).clamp(0.5, 2.0);
    let f0_span = ov.f0_span.unwrap_or(1.0).clamp(0.2, 2.5);
    let f0_span_eff = f0_span * profile.f0_span_mul;
    let rd_bias = ov.rd_bias.unwrap_or(0.0).clamp(-0.6, 0.8);
    let vt_scale = ov.vt_scale.unwrap_or(1.0).clamp(0.7, 1.4);
    let speed = ov.speed.unwrap_or(1.0).clamp(0.4, 2.5);
    let vot_bias_sec = ov.vot_bias_ms.unwrap_or(0.0).clamp(-35.0, 50.0) * 0.001;
    let nasal_bias = ov.nasal_bias.unwrap_or(1.0).clamp(0.0, 2.0);
    let seed = ov.seed.unwrap_or(1337);
    let prosody_ctx = ov
        .prosody_context
        .unwrap_or_else(SpanProsodyContext::standalone);

    let inv_vt = 1.0 / vt_scale;
    let f0_ref_base = if is_male { 128.0 } else { 220.0 };
    let f0_ref = f0_ref_base * profile.f0_scale * f0_scale;
    let base_rd =
        (if is_male { 0.865 } else { 0.965 } + profile.rd_offset + rd_bias).clamp(0.55, 2.35);
    let profile_cons_mul = (profile.formant_scale[1] + profile.formant_scale[2]) * 0.5;
    let locus_freq_scale = (if is_male { 0.85 } else { 1.0 }) * inv_vt * profile_cons_mul;
    let cons_freq_scale = (if is_male { 0.90 } else { 1.0 }) * inv_vt * profile_cons_mul;
    let default_nas_zero = (if is_male { 1450.0 } else { 1650.0 }) * inv_vt;
    let lat_zero_hz = (if is_male { 2040.0 } else { 2260.0 }) * inv_vt;
    let lat_pole_hz = (if is_male { 2680.0 } else { 3080.0 }) * inv_vt;

    let time_scale = 1.0 / speed;

    // Pre-identify AP high/low initial class per ap_index
    let mut ap_high_map: Vec<bool> = Vec::new();
    for tok in &tokens {
        if let ParsedKoreanToken::Syllable(s) = tok {
            if s.ap_index >= ap_high_map.len() {
                ap_high_map.resize(s.ap_index + 1, false);
            }
            if s.is_ap_initial {
                ap_high_map[s.ap_index] = s.choseong.triggers_high_ap_tone();
            }
        }
    }

    let default_v =
        korean_vowel_formant_by_gender(gender, "eo").unwrap_or([600.0, 1100.0, 2850.0, 4050.0]);
    let default_bw = [
        76.0 * profile.bw_scale[0],
        104.0 * profile.bw_scale[1],
        150.0 * profile.bw_scale[2],
        222.0 * profile.bw_scale[3],
    ];

    // Helper to compute target initial formants for any syllable (used for pause pre-positioning)
    let syl_initial_formants = |syl: &KoreanSyllableToken| -> FormantQuad {
        let onset = korean_onset_spec(syl.choseong, syl.jungseong, syl.preceded_by_sonorant, false);
        if onset.manner != KoreanConsonantManner::Null
            && onset.manner != KoreanConsonantManner::FricativeGlottal
        {
            scale_locus(onset.locus_female, locus_freq_scale)
        } else {
            let vdec = decompose_jungseong(syl.jungseong, syl.is_word_initial);
            let raw = glide_onset_formants(gender, vdec.glide)
                .or_else(|| korean_vowel_formant_by_gender(gender, vdec.nucleus.as_key()))
                .unwrap_or(default_v);
            scale_formants(
                raw,
                profile.formant_scale,
                inv_vt,
                ov.vowel_formant_shift.as_ref(),
            )
        }
    };

    let first_formants = tokens
        .iter()
        .find_map(|tok| match tok {
            ParsedKoreanToken::Syllable(s) => Some(syl_initial_formants(s)),
            _ => None,
        })
        .unwrap_or_else(|| {
            scale_formants(
                default_v,
                profile.formant_scale,
                inv_vt,
                ov.vowel_formant_shift.as_ref(),
            )
        });

    let mut kb = KoreanKnotBuilder::new(
        f0_ref,
        base_rd,
        default_nas_zero,
        lat_zero_hz,
        lat_pole_hz,
        first_formants,
        default_bw,
    );

    let mut landmarks: Vec<f64> = Vec::new();
    let mut stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut gt_syllables: Vec<GroundTruthSyllable> = Vec::new();
    let mut gt_phones: Vec<GroundTruthPhone> = Vec::new();
    let mut gt_events: Vec<GroundTruthEvent> = Vec::new();
    let mut guide_segments: Vec<TargetGuideSegment> = Vec::new();

    let lead_in = 0.04 * time_scale;
    let mut t = lead_in;
    let mut ip_syl_idx: usize = 0;
    let mut prev_coda = Jongseong::None;
    let mut prev_was_syllable = false;

    // Initial silence anchor knot pre-positioned to first syllable formants
    kb.push(
        0.0,
        KnotProps {
            f0: Some(f0_ref),
            av: Some(0.0),
            rd: Some(base_rd),
            ah: Some(0.0),
            tilt_db: Some(0.0),
            formants: Some(first_formants),
            bws: Some(default_bw),
            ..Default::default()
        },
    );

    let mut syllable_count = 0usize;

    for (tok_idx, tok) in tokens.iter().enumerate() {
        match tok {
            ParsedKoreanToken::Pause(p) => {
                let dur = (p.duration_sec * time_scale).max(0.05);
                let p_start = t;
                let p_end = t + dur;
                let prev_f = kb.last_formants;
                let next_f = tokens[tok_idx + 1..]
                    .iter()
                    .find_map(|nt| match nt {
                        ParsedKoreanToken::Syllable(s) => Some(syl_initial_formants(s)),
                        _ => None,
                    })
                    .unwrap_or(prev_f);

                kb.push(
                    p_start + 0.010,
                    KnotProps {
                        av: Some(0.0),
                        ah: Some(0.0),
                        breathy_ah: Some(0.0),
                        tilt_db: Some(0.0),
                        formants: Some(prev_f),
                        ..Default::default()
                    },
                );
                if dur > 0.06 {
                    kb.push(
                        p_start + dur * 0.55,
                        KnotProps {
                            av: Some(0.0),
                            ah: Some(0.0),
                            breathy_ah: Some(0.0),
                            tilt_db: Some(0.0),
                            formants: Some(blend_formants(prev_f, next_f, 0.65)),
                            ..Default::default()
                        },
                    );
                }
                kb.push(
                    p_end - 0.004,
                    KnotProps {
                        av: Some(0.0),
                        ah: Some(0.0),
                        breathy_ah: Some(0.0),
                        tilt_db: Some(0.0),
                        formants: Some(next_f),
                        ..Default::default()
                    },
                );

                gt_phones.push(GroundTruthPhone {
                    xmin: p_start,
                    xmax: p_end,
                    text: "sil".to_string(),
                    role: "pause".to_string(),
                });
                landmarks.push(p_start);
                t = p_end;
                if p.is_major {
                    ip_syl_idx = 0;
                }
                prev_coda = Jongseong::None;
                prev_was_syllable = false;
            }
            ParsedKoreanToken::Syllable(syl) => {
                syllable_count += 1;

                let high_ap = ap_high_map.get(syl.ap_index).copied().unwrap_or(false);
                let declination_st =
                    prosody_ctx.declination_offset_st - (ip_syl_idx as f64 * 0.22).min(2.2);
                let (ap_start_st, ap_end_st) =
                    compute_ap_pitch_st(syl, high_ap, f0_span_eff, declination_st, &prosody_ctx);

                let after_rieul_coda = !syl.is_word_initial && prev_coda == Jongseong::Rieul;
                let onset = korean_onset_spec(
                    syl.choseong,
                    syl.jungseong,
                    syl.preceded_by_sonorant,
                    after_rieul_coda,
                );
                let vdec = decompose_jungseong(syl.jungseong, syl.is_word_initial);
                let v_raw = korean_vowel_formant_by_gender(gender, vdec.nucleus.as_key())
                    .unwrap_or(default_v);
                let v_f = scale_formants(
                    v_raw,
                    profile.formant_scale,
                    inv_vt,
                    ov.vowel_formant_shift.as_ref(),
                );
                let v_bw_raw = korean_vowel_bandwidths(gender, vdec.nucleus);
                let v_bw = [
                    v_bw_raw[0] * profile.bw_scale[0],
                    v_bw_raw[1] * profile.bw_scale[1],
                    v_bw_raw[2] * profile.bw_scale[2],
                    v_bw_raw[3] * profile.bw_scale[3],
                ];
                let coda_opt = korean_coda_spec(syl.jongseong);

                // Phrase-initial consonant F0 perturbation (key cue for 3-way stop contrast)
                let cons_f0_perturb = if syl.is_ap_initial {
                    onset.f0_onset_st * 0.16 * f0_span_eff
                } else {
                    onset.f0_onset_st * 0.08 * f0_span_eff
                };
                let f0_onset = st_to_hz(f0_ref, ap_start_st + cons_f0_perturb);
                let f0_mid = st_to_hz(f0_ref, ap_start_st);
                let f0_end = st_to_hz(f0_ref, ap_end_st);

                let onset_locus = scale_locus(onset.locus_female, locus_freq_scale);
                let onset_target_f = if onset.manner == KoreanConsonantManner::Null
                    || onset.manner == KoreanConsonantManner::FricativeGlottal
                {
                    v_f
                } else {
                    onset_locus
                };

                // Subtle inter-word AP breath/gap with formant pre-positioning
                if syl.is_word_initial && prev_was_syllable {
                    let word_gap = 0.022 * time_scale;
                    kb.push(
                        t + 0.005,
                        KnotProps {
                            f0: Some(kb.last_f0),
                            av: Some(0.0),
                            ah: Some(0.0),
                            tilt_db: Some(0.0),
                            formants: Some(blend_formants(kb.last_formants, onset_target_f, 0.5)),
                            ..Default::default()
                        },
                    );
                    t += word_gap;
                    kb.push(
                        t - 0.003,
                        KnotProps {
                            f0: Some(f0_onset),
                            av: Some(0.0),
                            ah: Some(0.0),
                            tilt_db: Some(0.0),
                            formants: Some(onset_target_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                }

                let syl_start = t;
                let onset_start = t;

                // -------------------------------------------------------------
                // 1. Onset consonant rendering
                // -------------------------------------------------------------
                match onset.manner {
                    KoreanConsonantManner::Null => {
                        // Smooth pre-anchor if starting right after silence
                        if !prev_was_syllable {
                            kb.push(
                                t,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(0.0),
                                    ah: Some(0.0),
                                    rd: Some(base_rd),
                                    tilt_db: Some(0.0),
                                    formants: Some(v_f),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                    KoreanConsonantManner::StopLenis
                    | KoreanConsonantManner::StopAspirated
                    | KoreanConsonantManner::StopTense => {
                        let clos_dur = (onset.closure_sec * time_scale).max(0.020);
                        let burst_dur = (onset.burst_sec * time_scale).max(0.005);
                        let vot_dur = ((onset.vot_sec + vot_bias_sec) * time_scale).max(0.006);

                        let t_clos_end = t + clos_dur;
                        let t_burst_end = t_clos_end + burst_dur;
                        let t_vot_end = t_clos_end + vot_dur;

                        if onset.voiced_intervocalic {
                            // Voiced intervocalic lenis stop: smooth voice bar during closure
                            kb.push(
                                t,
                                KnotProps {
                                    f0: Some(f0_onset * 0.97),
                                    av: Some(0.28),
                                    rd: Some(base_rd + 0.08),
                                    ah: Some(0.0),
                                    tilt_db: Some(1.0),
                                    voiced_stop: Some(0.55),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_clos_end,
                                KnotProps {
                                    f0: Some(f0_onset * 0.98),
                                    av: Some(0.26),
                                    rd: Some(base_rd + 0.08),
                                    ah: Some(0.0),
                                    tilt_db: Some(1.0),
                                    voiced_stop: Some(0.55),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        } else {
                            // Voiceless closure
                            stop_closures.push(StopClosureInterval {
                                start: t,
                                end: t_clos_end,
                                fade_in_ms: Some(5.0),
                                fade_out_ms: Some(3.0),
                                atten_db: Some(-42.0),
                            });
                            kb.push(
                                t,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(0.0),
                                    rd: Some(base_rd),
                                    ah: Some(0.0),
                                    tilt_db: Some(0.0),
                                    voiced_stop: Some(0.0),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                            kb.push(
                                t_clos_end,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(0.0),
                                    rd: Some(base_rd + onset.rd_offset),
                                    ah: Some(onset.ah_level * 0.65),
                                    tilt_db: Some(onset.tilt_db_offset),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        }

                        // Release burst descriptor
                        let burst_attack =
                            if matches!(onset.manner, KoreanConsonantManner::StopTense) {
                                1.6
                            } else {
                                2.4
                            };
                        consonants.push(ConsonantDescriptor {
                            kind: Some("burst".to_string()),
                            manner: Some("stop".to_string()),
                            start: t_clos_end,
                            end: t_burst_end,
                            attack_ms: Some(burst_attack),
                            release_ms: Some(4.5),
                            step_mix: Some(
                                if matches!(onset.manner, KoreanConsonantManner::StopTense) {
                                    0.52
                                } else {
                                    0.46
                                },
                            ),
                            bp_low: Some(onset.bp[0] * cons_freq_scale),
                            bp_high: Some(onset.bp[1] * cons_freq_scale),
                            peak1: Some(onset.peaks[0] * cons_freq_scale),
                            peak2: Some(onset.peaks[1] * cons_freq_scale),
                            bw1: Some(onset.bw[0]),
                            bw2: Some(onset.bw[1]),
                            amp_rel: Some(onset.burst_amp),
                            ..Default::default()
                        });

                        // Aspiration / VOT interval: smoothly transition formants from locus toward vowel
                        let mid_vot_f = blend_formants(onset_locus, v_f, 0.35);
                        kb.push(
                            t_burst_end,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(if onset.voiced_intervocalic { 0.45 } else { 0.0 }),
                                rd: Some(base_rd + onset.rd_offset),
                                ah: Some(onset.ah_level),
                                breathy_ah: Some(onset.breathy_ah),
                                tilt_db: Some(onset.tilt_db_offset),
                                voiced_stop: Some(0.0),
                                formants: Some(mid_vot_f),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );

                        if t_vot_end > t_burst_end + 0.004 {
                            let end_vot_f = blend_formants(onset_locus, v_f, 0.72);
                            kb.push(
                                t_vot_end - 0.002,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(if onset.voiced_intervocalic { 0.65 } else { 0.0 }),
                                    rd: Some(base_rd + onset.rd_offset),
                                    ah: Some(onset.ah_level * 0.78),
                                    breathy_ah: Some(onset.breathy_ah),
                                    tilt_db: Some(onset.tilt_db_offset),
                                    formants: Some(end_vot_f),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        }

                        gt_events.push(GroundTruthEvent {
                            t: t_clos_end,
                            kind: "release".to_string(),
                            label: onset.ipa.to_string(),
                        });
                        landmarks.push(t_clos_end);
                        landmarks.push(t_vot_end);

                        t = t_vot_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: onset.ipa.to_string(),
                            role: "onset".to_string(),
                        });
                    }
                    KoreanConsonantManner::AffricateLenis
                    | KoreanConsonantManner::AffricateAspirated
                    | KoreanConsonantManner::AffricateTense => {
                        let clos_dur = (onset.closure_sec * time_scale).max(0.020);
                        let fric_dur = (onset.fric_sec * time_scale).max(0.018);
                        let asp_dur =
                            ((onset.vot_sec + vot_bias_sec * 0.6) * time_scale).max(0.004);

                        let t_clos_end = t + clos_dur;
                        let t_fric_end = t_clos_end + fric_dur;
                        let t_onset_end = t_fric_end + asp_dur;

                        if onset.voiced_intervocalic {
                            kb.push(
                                t,
                                KnotProps {
                                    f0: Some(f0_onset * 0.97),
                                    av: Some(0.24),
                                    rd: Some(base_rd + 0.08),
                                    tilt_db: Some(1.0),
                                    voiced_stop: Some(0.50),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        } else {
                            stop_closures.push(StopClosureInterval {
                                start: t,
                                end: t_clos_end,
                                fade_in_ms: Some(5.0),
                                fade_out_ms: Some(3.0),
                                atten_db: Some(-42.0),
                            });
                            kb.push(
                                t,
                                KnotProps {
                                    f0: Some(f0_onset),
                                    av: Some(0.0),
                                    ah: Some(0.0),
                                    tilt_db: Some(0.0),
                                    voiced_stop: Some(0.0),
                                    formants: Some(onset_locus),
                                    bws: Some(v_bw),
                                    ..Default::default()
                                },
                            );
                        }

                        let affr_manner =
                            if matches!(onset.manner, KoreanConsonantManner::AffricateAspirated) {
                                "affricate_asp"
                            } else {
                                "affricate_unasp"
                            };
                        consonants.push(ConsonantDescriptor {
                            kind: Some("fric".to_string()),
                            manner: Some(affr_manner.to_string()),
                            start: t_clos_end,
                            end: t_fric_end,
                            attack_ms: Some(3.0),
                            release_ms: Some(8.0),
                            bp_low: Some(onset.bp[0] * cons_freq_scale),
                            bp_high: Some(onset.bp[1] * cons_freq_scale),
                            peak1: Some(onset.peaks[0] * cons_freq_scale),
                            peak2: Some(onset.peaks[1] * cons_freq_scale),
                            bw1: Some(onset.bw[0]),
                            bw2: Some(onset.bw[1]),
                            amp_rel: Some(onset.fric_amp),
                            voice_mod: if onset.voiced_intervocalic {
                                Some(0.45)
                            } else {
                                None
                            },
                            ..Default::default()
                        });

                        kb.push(
                            t_clos_end,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(if onset.voiced_intervocalic { 0.34 } else { 0.0 }),
                                rd: Some(base_rd + onset.rd_offset),
                                ah: Some(onset.ah_level * 0.6),
                                tilt_db: Some(onset.tilt_db_offset),
                                voiced_stop: Some(0.0),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_onset_end,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(if onset.voiced_intervocalic { 0.56 } else { 0.0 }),
                                rd: Some(base_rd + onset.rd_offset),
                                ah: Some(onset.ah_level * 0.8),
                                breathy_ah: Some(onset.breathy_ah),
                                tilt_db: Some(onset.tilt_db_offset),
                                formants: Some(blend_formants(onset_locus, v_f, 0.65)),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );

                        landmarks.push(t_clos_end);
                        landmarks.push(t_onset_end);
                        t = t_onset_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: onset.ipa.to_string(),
                            role: "onset".to_string(),
                        });
                    }
                    KoreanConsonantManner::FricativeLenis
                    | KoreanConsonantManner::FricativeTense
                    | KoreanConsonantManner::FricativeGlottal => {
                        let clos_dur = onset.closure_sec * time_scale;
                        let fric_dur = (onset.fric_sec * time_scale).max(0.028);
                        let vot_dur = (onset.vot_sec * time_scale).max(0.002);

                        if clos_dur > 0.003 {
                            stop_closures.push(StopClosureInterval {
                                start: t,
                                end: t + clos_dur,
                                fade_in_ms: Some(4.0),
                                fade_out_ms: Some(3.0),
                                atten_db: Some(-36.0),
                            });
                            t += clos_dur;
                        }
                        let t_fric_start = t;
                        let t_fric_end = t + fric_dur;
                        let t_onset_end = t_fric_end + vot_dur;

                        if onset.fric_amp > 0.01 {
                            consonants.push(ConsonantDescriptor {
                                kind: Some("fric".to_string()),
                                manner: Some("fricative".to_string()),
                                start: t_fric_start,
                                end: t_fric_end,
                                attack_ms: Some(10.0),
                                release_ms: Some(10.0),
                                bp_low: Some(onset.bp[0] * cons_freq_scale),
                                bp_high: Some(onset.bp[1] * cons_freq_scale),
                                peak1: Some(onset.peaks[0] * cons_freq_scale),
                                peak2: Some(onset.peaks[1] * cons_freq_scale),
                                bw1: Some(onset.bw[0]),
                                bw2: Some(onset.bw[1]),
                                amp_rel: Some(onset.fric_amp),
                                voice_mod: if onset.voiced_intervocalic {
                                    Some(0.50)
                                } else {
                                    None
                                },
                                ..Default::default()
                            });
                        }

                        let fric_f =
                            if matches!(onset.manner, KoreanConsonantManner::FricativeGlottal) {
                                v_f
                            } else {
                                onset_locus
                            };

                        kb.push(
                            t_fric_start,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(if onset.voiced_intervocalic { 0.42 } else { 0.0 }),
                                rd: Some(base_rd + onset.rd_offset),
                                ah: Some(onset.ah_level),
                                breathy_ah: Some(onset.breathy_ah),
                                tilt_db: Some(onset.tilt_db_offset),
                                formants: Some(fric_f),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_onset_end,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(if onset.voiced_intervocalic {
                                    0.62
                                } else {
                                    0.04
                                }),
                                rd: Some(base_rd + onset.rd_offset),
                                ah: Some(onset.ah_level * 0.6),
                                breathy_ah: Some(onset.breathy_ah),
                                tilt_db: Some(onset.tilt_db_offset),
                                formants: Some(blend_formants(fric_f, v_f, 0.70)),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );

                        landmarks.push(t_fric_start);
                        landmarks.push(t_onset_end);
                        t = t_onset_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: onset.ipa.to_string(),
                            role: "onset".to_string(),
                        });
                    }
                    KoreanConsonantManner::Nasal => {
                        let hold = (onset.hold_sec * time_scale).max(0.032);
                        let t_end = t + hold;
                        let nas_w = (onset.w_nas * nasal_bias).clamp(0.0, 1.0);
                        kb.push(
                            t,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.68),
                                rd: Some(base_rd + 0.05),
                                ah: Some(0.0),
                                tilt_db: Some(0.5),
                                w_nas: Some(nas_w),
                                nas_zero_hz: Some(onset.nas_zero_hz * inv_vt),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - 0.006,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.74),
                                rd: Some(base_rd + 0.04),
                                ah: Some(0.0),
                                tilt_db: Some(0.4),
                                w_nas: Some(nas_w),
                                nas_zero_hz: Some(onset.nas_zero_hz * inv_vt),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_end);
                        t = t_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: onset.ipa.to_string(),
                            role: "onset".to_string(),
                        });
                    }
                    KoreanConsonantManner::LiquidFlap => {
                        let tap = (onset.hold_sec * time_scale).max(0.020);
                        let t_mid = t + tap * 0.5;
                        let t_end = t + tap;
                        stop_closures.push(StopClosureInterval {
                            start: t,
                            end: t_end,
                            fade_in_ms: Some(4.0),
                            fade_out_ms: Some(4.0),
                            atten_db: Some(-5.5),
                        });
                        kb.push(
                            t_mid,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.62),
                                rd: Some(base_rd),
                                tilt_db: Some(0.0),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_end);
                        t = t_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: "ɾ".to_string(),
                            role: "onset".to_string(),
                        });
                    }
                    KoreanConsonantManner::LiquidLateral => {
                        let hold = (onset.hold_sec * time_scale).max(0.036);
                        let t_end = t + hold;
                        kb.push(
                            t,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.74),
                                rd: Some(base_rd),
                                tilt_db: Some(0.0),
                                w_lat: Some(onset.w_lat),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_end - 0.006,
                            KnotProps {
                                f0: Some(f0_onset),
                                av: Some(0.78),
                                rd: Some(base_rd),
                                tilt_db: Some(0.0),
                                w_lat: Some(onset.w_lat),
                                formants: Some(onset_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_end);
                        t = t_end;
                        gt_phones.push(GroundTruthPhone {
                            xmin: onset_start,
                            xmax: t,
                            text: "l".to_string(),
                            role: "onset".to_string(),
                        });
                    }
                }

                // -------------------------------------------------------------
                // 2. Nucleus vowel + optional glide
                // -------------------------------------------------------------
                let vowel_start = t;
                let base_v_dur = if vdec.glide != KoreanGlideKind::None {
                    0.112
                } else {
                    0.090
                };
                let final_lengthen = if syl.boundary_tone != BoundaryTone::None {
                    1.32
                } else if syl.is_ap_final {
                    1.12
                } else {
                    1.0
                };
                let coda_compress = if coda_opt.is_some() { 0.88 } else { 1.0 };
                let vowel_dur =
                    (base_v_dur * final_lengthen * coda_compress * time_scale).max(0.055);
                let vowel_end = vowel_start + vowel_dur;

                // Post-consonant glottal voice quality settles smoothly from onset perturbation to modal voice
                let onset_rd = base_rd + onset.rd_offset;
                let onset_ramp = (0.012 * time_scale).min(vowel_dur * 0.22);
                let settle_t = (vowel_start + (onset.trans_sec * time_scale).min(vowel_dur * 0.45))
                    .max(vowel_start + onset_ramp + 0.008)
                    .min(vowel_end - 0.010);

                if let Some(glide_raw) = glide_onset_formants(gender, vdec.glide) {
                    let g_f = scale_formants(
                        glide_raw,
                        profile.formant_scale,
                        inv_vt,
                        ov.vowel_formant_shift.as_ref(),
                    );
                    let g_hold = (0.026 * time_scale).min(vowel_dur * 0.28);
                    let g_ramp = (0.044 * time_scale).min(vowel_dur * 0.45);
                    kb.push(
                        vowel_start + onset_ramp,
                        KnotProps {
                            f0: Some(f0_onset),
                            av: Some(0.84),
                            rd: Some(onset_rd),
                            ah: Some(onset.ah_level * 0.12),
                            breathy_ah: Some(onset.breathy_ah * 0.35),
                            tilt_db: Some(onset.tilt_db_offset * 0.7),
                            formants: Some(g_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                    kb.push(
                        vowel_start + g_hold.max(onset_ramp + 0.006),
                        KnotProps {
                            f0: Some(f0_mid),
                            av: Some(0.90),
                            rd: Some(base_rd),
                            ah: Some(0.0),
                            breathy_ah: Some(0.0),
                            tilt_db: Some(0.0),
                            formants: Some(g_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                    kb.push(
                        (vowel_start + g_hold + g_ramp).min(vowel_end - 0.012),
                        KnotProps {
                            f0: Some(f0_mid),
                            av: Some(0.94),
                            rd: Some(base_rd),
                            ah: Some(0.0),
                            tilt_db: Some(0.0),
                            formants: Some(v_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                } else {
                    // Monophthong nucleus: clean onset ramp carrying laryngeal contrast via rd & tilt_db
                    kb.push(
                        vowel_start + onset_ramp,
                        KnotProps {
                            f0: Some(f0_onset),
                            av: Some(0.86),
                            rd: Some(onset_rd),
                            ah: Some(onset.ah_level * 0.10),
                            breathy_ah: Some(onset.breathy_ah * 0.30),
                            tilt_db: Some(onset.tilt_db_offset * 0.75),
                            formants: Some(v_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                    if settle_t > vowel_start + onset_ramp + 0.006 {
                        kb.push(
                            settle_t,
                            KnotProps {
                                f0: Some(f0_mid),
                                av: Some(0.94),
                                rd: Some(base_rd),
                                ah: Some(0.0),
                                breathy_ah: Some(0.0),
                                tilt_db: Some(0.0),
                                formants: Some(v_f),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                    }
                }

                // Continuation LH%: smooth monotonic midpoint rise toward comma boundary
                if syl.boundary_tone == BoundaryTone::ContinuationLH {
                    let mid_t = vowel_start + vowel_dur * 0.50;
                    let mid_f0 = st_to_hz(f0_ref, ap_start_st + (ap_end_st - ap_start_st) * 0.45);
                    kb.push(
                        mid_t,
                        KnotProps {
                            f0: Some(mid_f0),
                            av: Some(0.92),
                            rd: Some(base_rd),
                            tilt_db: Some(0.0),
                            formants: Some(v_f),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                }

                // Vowel end knot
                let end_av =
                    if syl.boundary_tone == BoundaryTone::DeclarativeL && coda_opt.is_none() {
                        0.72
                    } else {
                        0.88
                    };
                kb.push(
                    vowel_end,
                    KnotProps {
                        f0: Some(f0_end),
                        av: Some(end_av),
                        rd: Some(base_rd),
                        ah: Some(0.0),
                        breathy_ah: Some(0.0),
                        tilt_db: Some(0.0),
                        formants: Some(v_f),
                        bws: Some(v_bw),
                        ..Default::default()
                    },
                );

                t = vowel_end;
                gt_phones.push(GroundTruthPhone {
                    xmin: vowel_start,
                    xmax: t,
                    text: vdec.ipa.to_string(),
                    role: "nucleus".to_string(),
                });

                // -------------------------------------------------------------
                // 3. Coda (받침) rendering: unreleased stops vs nasal/lateral sonorants
                // -------------------------------------------------------------
                if let Some(coda) = coda_opt {
                    let coda_start = t;
                    let c_locus = scale_locus(coda.locus_female, locus_freq_scale);
                    let trans = (coda.trans_sec * time_scale).max(0.016);
                    let hold = (coda.hold_sec * time_scale).max(0.028);

                    if coda.is_unreleased_stop {
                        // Unreleased stop [k̚, t̚, p̚]:
                        // 1) Formant transition from vowel into closure place
                        // 2) Silent StopClosureInterval with NO release burst ConsonantDescriptor
                        let t_clos_start = coda_start + trans;
                        let eff_hold = if syl.followed_in_ap {
                            hold * 0.72
                        } else {
                            hold
                        };
                        let t_coda_end = t_clos_start + eff_hold;

                        kb.push(
                            t_clos_start,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(0.42),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(0.5),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        stop_closures.push(StopClosureInterval {
                            start: t_clos_start,
                            end: t_coda_end,
                            fade_in_ms: Some(8.0),
                            fade_out_ms: Some(6.0),
                            atten_db: Some(-42.0),
                        });
                        kb.push(
                            t_clos_start + 0.006,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(0.0),
                                ah: Some(0.0),
                                tilt_db: Some(0.0),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_coda_end,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(0.0),
                                ah: Some(0.0),
                                tilt_db: Some(0.0),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        landmarks.push(t_clos_start);
                        t = t_coda_end;
                    } else if coda.w_lat > 0.1 {
                        // Lateral coda ㄹ [l]
                        let t_hold_start = coda_start + trans;
                        let t_coda_end = t_hold_start + hold;
                        kb.push(
                            t_hold_start,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(0.76),
                                rd: Some(base_rd),
                                tilt_db: Some(0.0),
                                w_lat: Some(coda.w_lat),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_coda_end,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(if syl.boundary_tone == BoundaryTone::DeclarativeL {
                                    0.46
                                } else {
                                    0.72
                                }),
                                rd: Some(base_rd),
                                tilt_db: Some(0.0),
                                w_lat: Some(coda.w_lat),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        t = t_coda_end;
                    } else {
                        // Nasal coda ㄴ [n], ㅁ [m], ㅇ [ŋ]
                        let t_hold_start = coda_start + trans;
                        let t_coda_end = t_hold_start + hold;
                        let nas_w = (coda.w_nas * nasal_bias).clamp(0.0, 1.0);
                        kb.push(
                            t_hold_start,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(0.72),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(0.4),
                                w_nas: Some(nas_w),
                                nas_zero_hz: Some(coda.nas_zero_hz * inv_vt),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        kb.push(
                            t_coda_end,
                            KnotProps {
                                f0: Some(f0_end),
                                av: Some(if syl.boundary_tone == BoundaryTone::DeclarativeL {
                                    0.42
                                } else {
                                    0.68
                                }),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(0.4),
                                w_nas: Some(nas_w),
                                nas_zero_hz: Some(coda.nas_zero_hz * inv_vt),
                                formants: Some(c_locus),
                                bws: Some(v_bw),
                                ..Default::default()
                            },
                        );
                        t = t_coda_end;
                    }

                    gt_phones.push(GroundTruthPhone {
                        xmin: coda_start,
                        xmax: t,
                        text: coda.ipa.to_string(),
                        role: "coda".to_string(),
                    });
                }

                // Build syllable IPA label
                let mut ipa_str = String::new();
                ipa_str.push_str(onset.ipa);
                ipa_str.push_str(vdec.ipa);
                if let Some(coda) = coda_opt {
                    ipa_str.push_str(coda.ipa);
                }

                gt_syllables.push(GroundTruthSyllable {
                    xmin: syl_start,
                    xmax: t,
                    text: syl.original.clone(),
                    pinyin: syl.romanized.clone(),
                    tone: 0,
                    phonetic: Some(syl.surface.clone()),
                    romaji: Some(syl.romanized.clone()),
                    pitch: Some(syl.pitch_label.clone()),
                    word_initial: Some(syl.is_word_initial),
                    word_final: Some(syl.is_word_final),
                    ipa: Some(ipa_str.clone()),
                    ..Default::default()
                });

                guide_segments.push(TargetGuideSegment {
                    label: syl.surface.clone(),
                    pinyin_part: syl.romanized.clone(),
                    role: if syl.is_ap_initial {
                        "ap_init"
                    } else {
                        "syllable"
                    }
                    .to_string(),
                    hint: format!("{} [{}] ({})", syl.surface, ipa_str, syl.pitch_label),
                });

                // Keep next token's pause clean without snapping formants
                let next_is_pause = tokens
                    .get(tok_idx + 1)
                    .map(|nt| nt.is_pause())
                    .unwrap_or(true);
                if next_is_pause && coda_opt.map(|c| !c.is_unreleased_stop).unwrap_or(true) {
                    let release_tail = 0.026 * time_scale;
                    kb.push(
                        t + release_tail,
                        KnotProps {
                            f0: Some(f0_end),
                            av: Some(0.0),
                            ah: Some(0.0),
                            tilt_db: Some(0.4),
                            formants: Some(kb.last_formants),
                            bws: Some(v_bw),
                            ..Default::default()
                        },
                    );
                    t += release_tail;
                }

                prev_coda = syl.jongseong;
                prev_was_syllable = true;
                ip_syl_idx += 1;
            }
        }
    }

    let tail_out = 0.06 * time_scale;
    let total_duration = t + tail_out;
    kb.push(
        total_duration,
        KnotProps {
            av: Some(0.0),
            ah: Some(0.0),
            breathy_ah: Some(0.0),
            tilt_db: Some(0.0),
            formants: Some(kb.last_formants),
            ..Default::default()
        },
    );

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref,
        vt_scale,
        seed,
        noise_floor_db: ov.noise_floor_db,
        knots: kb.knots,
        landmarks,
        stop_closures,
        consonants,
        pitch_smooth_sec: Some(0.032),
        disable_larynx_coupling: None,
        voice_print: None,
        voice_slice: None,
        is_singing: Some(false),
    };

    let ap_count = ap_high_map.len();
    let target_guide = TargetGuide {
        segment_count: Some(guide_segments.len()),
        boundary_count: ap_count,
        summary: format!("{} Korean syllables across {} AP(s)", syllable_count, ap_count),
        rule_summary: "Seoul Korean standard phonology (표준발음법) + 3-way laryngeal stop contrast + AP intonation".to_string(),
        segments: guide_segments,
    };

    let ground_truth = GroundTruth {
        duration: total_duration,
        syllables: gt_syllables,
        phones: gt_phones,
        events: gt_events,
        target_guide,
    };

    let meta = CompileKoreanMeta {
        lang: "ko".to_string(),
        voice,
        f0_ref,
        vt_scale,
        speed,
        syllable_count,
        ap_count,
    };

    Ok(CompileKoreanResult {
        plan,
        ground_truth,
        tokens,
        meta,
    })
}

pub fn compile_korean_utterance(
    input: &str,
    overrides: Option<&KoreanCompileOverrides>,
) -> CompileKoreanResult {
    try_compile_korean_utterance(input, overrides).unwrap_or_else(|e| panic!("{e}"))
}

pub fn compile_utterance(
    input: &str,
    overrides: Option<&KoreanCompileOverrides>,
) -> CompileKoreanResult {
    compile_korean_utterance(input, overrides)
}
