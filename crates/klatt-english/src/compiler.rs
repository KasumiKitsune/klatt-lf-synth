use crate::acoustic_tables::{
    clamp_f64, db_to_lin, english_consonant_spec, english_vowel_def,
    english_vowel_formant_for_gender,
};
use crate::parser::{
    is_aspirated_onset_stop_ext, parse_english_sequence, parse_english_structured,
};
use crate::prosody::{
    annotate_english_prosody, eval_english_pitch_contour, eval_english_subglottal_arch,
};
use crate::types::{
    CompileEnglishMeta, CompileEnglishResult, EnglishCompileOverrides, EnglishConsonantKind,
    EnglishConsonantSpec, EnglishStructuredInput, FormantQuad, ParsedEnglishToken,
};
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, StopClosureInterval, SynthesisKnot, SynthesisPlan,
    TargetGuide, TargetGuideSegment, VoiceGender,
};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy)]
struct KnotBuildProps {
    formants: FormantQuad,
    f0: Option<f64>,
    av: f64,
    rd: Option<f64>,
    ah: f64,
    tilt_db: Option<f64>,
    w_nas: f64,
    allow_nasal_bias: bool,
    nas_zero_hz: Option<f64>,
    w_lat: f64,
    voiced_stop: f64,
    creak: f64,
    bw1: Option<f64>,
    bw2: Option<f64>,
    bw3: Option<f64>,
    bw4: Option<f64>,
    breathy_ah: Option<f64>,
    nas_pole_hz: Option<f64>,
    nas_zero_direct: Option<bool>,
}

impl KnotBuildProps {
    fn base(formants: FormantQuad) -> Self {
        Self {
            formants,
            f0: None,
            av: 0.0,
            rd: None,
            ah: 0.0,
            tilt_db: None,
            w_nas: 0.0,
            allow_nasal_bias: false,
            nas_zero_hz: None,
            w_lat: 0.0,
            voiced_stop: 0.0,
            creak: 0.0,
            bw1: None,
            bw2: None,
            bw3: None,
            bw4: None,
            breathy_ah: None,
            nas_pole_hz: None,
            nas_zero_direct: None,
        }
    }
}

struct TrajectorySink {
    knots: Vec<SynthesisKnot>,
    phones_gt: Vec<GroundTruthPhone>,
    events_gt: Vec<GroundTruthEvent>,
    target_guide_segments: Vec<TargetGuideSegment>,
    f0_ref: f64,
    base_rd: f64,
    rd_bias: f64,
    nasal_bias: f64,
    default_nas_zero: f64,
    bw_base: [f64; 4],
    last_tilt_db: f64,
}

impl TrajectorySink {
    fn push_knot(&mut self, t: f64, props: KnotBuildProps) {
        let f = props.formants;
        let tilt_val = clamp_f64(props.tilt_db.unwrap_or(self.last_tilt_db), -3.2, 6.0, 0.0);
        self.last_tilt_db = tilt_val;
        let min_t = self.knots.last().map(|k| k.t + 1e-4).unwrap_or(0.0);
        self.knots.push(SynthesisKnot {
            t: t.max(min_t),
            f0: Some(props.f0.unwrap_or(self.f0_ref)),
            av: Some(clamp_f64(props.av, 0.0, 1.15, 0.0)),
            rd: Some(clamp_f64(
                props.rd.unwrap_or(self.base_rd) + self.rd_bias,
                0.55,
                2.45,
                self.base_rd,
            )),
            ah: Some(clamp_f64(props.ah, 0.0, 1.1, 0.0)),
            tilt_db: Some(tilt_val),
            w_nas: Some(clamp_f64(
                props.w_nas
                    + if props.allow_nasal_bias {
                        self.nasal_bias
                    } else {
                        0.0
                    },
                0.0,
                1.0,
                0.0,
            )),
            nas_zero_hz: Some(props.nas_zero_hz.unwrap_or(self.default_nas_zero)),
            w_lat: Some(clamp_f64(props.w_lat, 0.0, 1.0, 0.0)),
            voiced_stop: Some(clamp_f64(props.voiced_stop, 0.0, 1.0, 0.0)),
            creak: Some(clamp_f64(props.creak, 0.0, 1.0, 0.0)),
            f1: Some(f[0]),
            f2: Some(f[1]),
            f3: Some(f[2]),
            f4: Some(f[3]),
            bw1: Some(props.bw1.unwrap_or(self.bw_base[0])),
            bw2: Some(props.bw2.unwrap_or(self.bw_base[1])),
            bw3: Some(props.bw3.unwrap_or(self.bw_base[2])),
            bw4: Some(props.bw4.unwrap_or(self.bw_base[3])),
            breathy_ah: props.breathy_ah,
            nas_pole_hz: props.nas_pole_hz,
            nas_zero_direct: props.nas_zero_direct,
            ..SynthesisKnot::default()
        });
    }

    fn add_phone(
        &mut self,
        xmin: f64,
        xmax: f64,
        text: &str,
        role: &str,
        guide_info: Option<TargetGuideSegment>,
    ) {
        if xmax - xmin < 1e-4 {
            return;
        }
        if let Some(last) = self.phones_gt.last_mut() {
            if xmin > last.xmax + 1e-4 {
                if last.role == "silence" && last.text.is_empty() {
                    last.xmax = xmin;
                } else {
                    let prev_xmax = last.xmax;
                    self.phones_gt.push(GroundTruthPhone {
                        xmin: prev_xmax,
                        xmax: xmin,
                        text: String::new(),
                        role: "silence".to_string(),
                    });
                }
            }
        } else if xmin > 1e-4 {
            self.phones_gt.push(GroundTruthPhone {
                xmin: 0.0,
                xmax: xmin,
                text: String::new(),
                role: "silence".to_string(),
            });
        }

        let start = self.phones_gt.last().map(|p| p.xmax).unwrap_or(xmin);
        if xmax > start + 1e-4 {
            if role == "silence" && text.is_empty() {
                if let Some(last) = self.phones_gt.last_mut() {
                    if last.role == "silence" && last.text.is_empty() {
                        last.xmax = xmax;
                        return;
                    }
                }
            }
            self.phones_gt.push(GroundTruthPhone {
                xmin: start,
                xmax,
                text: text.to_string(),
                role: role.to_string(),
            });
            if role != "silence" {
                if let Some(g) = guide_info {
                    self.target_guide_segments.push(g);
                }
            }
        }
    }

    fn add_event(&mut self, t: f64, kind: &str, label: String) {
        self.events_gt.push(GroundTruthEvent {
            t,
            kind: kind.to_string(),
            label,
        });
    }
}

#[inline]
fn is_labial_consonant_ipa(ipa: &str) -> bool {
    matches!(ipa, "pʰ" | "p" | "b" | "m" | "f" | "v")
}

#[inline]
fn blend_formants(fa: FormantQuad, fb: FormantQuad, wb: f64) -> FormantQuad {
    let w = clamp_f64(wb, 0.0, 1.0, 0.0);
    let wa = 1.0 - w;
    [
        fa[0] * wa + fb[0] * w,
        fa[1] * wa + fb[1] * w,
        fa[2] * wa + fb[2] * w,
        fa[3] * wa + fb[3] * w,
    ]
}

pub fn resolve_onset_spec_key(
    sym: &str,
    idx_in_onset: usize,
    onset_arr: &[String],
    stress: u8,
    force_asp: bool,
    word_initial: bool,
) -> &'static str {
    if sym == "P" || sym == "T" || sym == "K" {
        let asp = is_aspirated_onset_stop_ext(
            sym,
            idx_in_onset,
            onset_arr,
            stress,
            force_asp,
            word_initial,
        );
        return match (sym, asp) {
            ("P", true) => "P_ASP",
            ("P", false) => "P_UNASP",
            ("T", true) => "T_ASP",
            ("T", false) => "T_UNASP",
            ("K", true) => "K_ASP",
            _ => "K_UNASP",
        };
    }
    if sym == "L" || sym == "L_CLEAR" {
        return "L_CLEAR";
    }
    if sym == "L_DARK" {
        return "L_DARK";
    }
    if let Some((k, _)) = crate::acoustic_tables::ENGLISH_CONSONANT_SPECS
        .binary_search_by_key(&sym, |&(k, _)| k)
        .ok()
        .map(|i| &crate::acoustic_tables::ENGLISH_CONSONANT_SPECS[i])
    {
        return k;
    }
    "T_UNASP"
}

pub fn resolve_coda_spec_key(sym: &str) -> &'static str {
    match sym {
        "P" => "P_UNASP",
        "T" => "T_UNASP",
        "K" => "K_UNASP",
        "L" | "L_DARK" | "L_CLEAR" => "L_DARK",
        _ => {
            if let Some((k, _)) = crate::acoustic_tables::ENGLISH_CONSONANT_SPECS
                .binary_search_by_key(&sym, |&(k, _)| k)
                .ok()
                .map(|i| &crate::acoustic_tables::ENGLISH_CONSONANT_SPECS[i])
            {
                k
            } else {
                "T_UNASP"
            }
        }
    }
}

pub fn compile_english_utterance(
    input: &str,
    overrides: Option<&EnglishCompileOverrides>,
) -> CompileEnglishResult {
    try_compile_english_utterance(input, overrides).unwrap_or_else(|e| panic!("{e}"))
}

pub fn try_compile_english_utterance(
    input: &str,
    overrides: Option<&EnglishCompileOverrides>,
) -> Result<CompileEnglishResult, String> {
    let tokens = parse_english_sequence(input);
    compile_from_parsed_tokens(tokens, overrides)
}

pub fn compile_english_structured(
    input: &EnglishStructuredInput,
    overrides: Option<&EnglishCompileOverrides>,
) -> CompileEnglishResult {
    try_compile_english_structured(input, overrides).unwrap_or_else(|e| panic!("{e}"))
}

pub fn try_compile_english_structured(
    input: &EnglishStructuredInput,
    overrides: Option<&EnglishCompileOverrides>,
) -> Result<CompileEnglishResult, String> {
    let tokens = parse_english_structured(input);
    compile_from_parsed_tokens(tokens, overrides)
}

pub fn compile_from_parsed_tokens(
    mut tokens: Vec<ParsedEnglishToken>,
    overrides: Option<&EnglishCompileOverrides>,
) -> Result<CompileEnglishResult, String> {
    let default_overrides = EnglishCompileOverrides::default();
    let ov = overrides.unwrap_or(&default_overrides);

    let voice = ov.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let is_male = gender == VoiceGender::Male;

    let f0_scale = clamp_f64(ov.f0_scale.unwrap_or(1.0), 0.7, 1.4, 1.0);
    let f0_span = clamp_f64(ov.f0_span.unwrap_or(1.0), 0.5, 1.6, 1.0);
    let f0_span_eff = f0_span * profile.f0_span_mul;
    let rd_bias = clamp_f64(ov.rd_bias.unwrap_or(0.0), -0.5, 0.7, 0.0);
    let vt_scale = clamp_f64(ov.vt_scale.unwrap_or(1.0), 0.82, 1.18, 1.0);
    let plan_vt_scale = if matches!(voice, PhoneticsVoice::Female | PhoneticsVoice::Male) {
        vt_scale
    } else {
        clamp_f64(vt_scale / profile.high_formant_scale, 0.76, 1.28, vt_scale)
    };
    let speed = clamp_f64(ov.speed.unwrap_or(1.0), 0.5, 2.5, 1.0);
    let vot_bias_sec = clamp_f64(ov.vot_bias_ms.unwrap_or(0.0), -30.0, 40.0, 0.0) * 0.001;
    let nasal_bias = clamp_f64(ov.nasal_bias.unwrap_or(0.0), -0.4, 0.4, 0.0);
    let noise_floor_db = ov
        .noise_floor_db
        .filter(|v| v.is_finite())
        .map(|v| v.min(-48.0));

    let cons_speed_mul = if (speed - 1.0).abs() < 1e-12 {
        1.0
    } else if speed > 1.0 {
        speed.powf(-1.15).max(0.35)
    } else {
        speed.powf(-0.68)
    };
    let sib_speed_mul = if (speed - 1.0).abs() < 1e-12 {
        1.0
    } else if speed > 1.0 {
        speed.powf(-0.95).max(0.42)
    } else {
        speed.powf(-0.68)
    };
    let fast_ratio = if speed > 1.0 {
        clamp_f64((speed - 1.0) / 1.5, 0.0, 1.0, 0.0)
    } else {
        0.0
    };
    let sibilant_clarity_boost = 1.0 + 0.16 * fast_ratio;

    let v_shift = ov.vowel_formant_shift.unwrap_or_default();
    let f1_mul = clamp_f64(v_shift.f1_scale.unwrap_or(1.0), 0.7, 1.4, 1.0);
    let f2_mul = clamp_f64(v_shift.f2_scale.unwrap_or(1.0), 0.7, 1.4, 1.0);
    let f3_mul = clamp_f64(v_shift.f3_scale.unwrap_or(1.0), 0.75, 1.3, 1.0);

    let inv_vt = 1.0 / vt_scale;
    let profile_cons_mul = (profile.formant_scale[1] + profile.formant_scale[2]) * 0.5;
    let cons_freq_scale = (if is_male { 0.89 } else { 1.0 }) * inv_vt * profile_cons_mul;
    let f0_ref_base = if is_male { 122.0 } else { 212.0 };
    let f0_ref = f0_ref_base * profile.f0_scale * f0_scale;
    let base_rd = (if is_male { 0.88 } else { 0.95 }) + profile.rd_offset;
    let bw_raw: [f64; 4] = if is_male {
        [66.0, 92.0, 134.0, 198.0]
    } else {
        [72.0, 100.0, 148.0, 220.0]
    };
    let bw_base: [f64; 4] = [
        bw_raw[0] * profile.bw_scale[0],
        bw_raw[1] * profile.bw_scale[1],
        bw_raw[2] * profile.bw_scale[2],
        bw_raw[3] * profile.bw_scale[3],
    ];
    let default_nas_zero = (if is_male { 1310.0 } else { 1520.0 }) * inv_vt * profile_cons_mul;

    let first_syl_idx = tokens.iter().position(|tk| tk.is_syllable());
    if tokens.is_empty() || first_syl_idx.is_none() {
        return Err(
            "无法解析英语输入：未找到有效英文单词、数字、IPA 或 ARPAbet 音标，请检查输入（如“Hello world”或“/ˈʃiːp/”）。"
                .to_string(),
        );
    }
    if let Some(ctx) = ov.prosody_context {
        // Propagate clause-level question type from SpanProsodyContext onto the last phrase
        if ctx.is_wh_question || ctx.in_question {
            let last_phrase_start = tokens
                .iter()
                .rposition(|tk| tk.is_pause())
                .map(|idx| idx + 1)
                .unwrap_or(0);
            for tk in &mut tokens[last_phrase_start..] {
                if tk.is_syllable() {
                    if ctx.is_wh_question {
                        tk.is_wh_question = true;
                        tk.in_question_phrase = false;
                    } else if ctx.in_question && !tk.is_wh_question {
                        tk.in_question_phrase = true;
                    }
                }
            }
        }
    }
    annotate_english_prosody(&mut tokens);
    if let Some(ctx) = ov.prosody_context {
        let first_phrase_end = tokens
            .iter()
            .position(|tk| tk.is_pause())
            .unwrap_or(tokens.len());
        let last_phrase_start = tokens
            .iter()
            .rposition(|tk| tk.is_pause())
            .map(|idx| idx + 1)
            .unwrap_or(0);
        for (idx, tk) in tokens.iter_mut().enumerate() {
            if !tk.is_syllable() {
                continue;
            }
            tk.span_declination_offset_st = ctx.declination_offset_st;
            if !ctx.is_clause_initial && idx < first_phrase_end {
                tk.is_span_non_initial = true;
            }
            if !ctx.is_clause_final && idx >= last_phrase_start {
                tk.is_major_boundary = false;
                tk.is_final_phrase = false;
                tk.suppress_final_boundary = true;
            }
        }
    }

    let seed: u32 = match ov.seed {
        Some(s) => s,
        None => {
            let sig_str = tokens
                .iter()
                .map(|t| {
                    if t.is_syllable() {
                        t.arpabet.as_str()
                    } else {
                        "|"
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut h: u32 = 2166136261;
            for b in sig_str.bytes() {
                h ^= b as u32;
                h = h.wrapping_mul(16777619);
            }
            h
        }
    };

    let mut sink = TrajectorySink {
        knots: Vec::new(),
        phones_gt: Vec::new(),
        events_gt: Vec::new(),
        target_guide_segments: Vec::new(),
        f0_ref,
        base_rd,
        rd_bias,
        nasal_bias,
        default_nas_zero,
        bw_base,
        last_tilt_db: 0.0,
    };
    let mut landmarks: Vec<f64> = Vec::new();
    let mut stop_closures: Vec<StopClosureInterval> = Vec::new();
    let mut consonants: Vec<ConsonantDescriptor> = Vec::new();
    let mut syllables_gt: Vec<GroundTruthSyllable> = Vec::new();

    let ax_fallback = english_vowel_formant_for_gender(gender, "AX").unwrap();
    let get_vowel_formants = |key: &str, apply_shift: bool| -> FormantQuad {
        let raw = english_vowel_formant_for_gender(gender, key).unwrap_or(ax_fallback);
        [
            raw[0] * inv_vt * profile.formant_scale[0] * if apply_shift { f1_mul } else { 1.0 },
            raw[1] * inv_vt * profile.formant_scale[1] * if apply_shift { f2_mul } else { 1.0 },
            raw[2] * inv_vt * profile.formant_scale[2] * if apply_shift { f3_mul } else { 1.0 },
            raw[3] * inv_vt * profile.formant_scale[3],
        ]
    };

    let f2_front_pivot =
        (if is_male { 1420.0 } else { 1680.0 }) * inv_vt * profile.formant_scale[1];
    let palatal_locus_form: FormantQuad = if is_male {
        [
            262.0 * inv_vt * profile.formant_scale[0],
            1980.0 * inv_vt * profile.formant_scale[1],
            2500.0 * inv_vt * profile.formant_scale[2],
            3490.0 * inv_vt * profile.formant_scale[3],
        ]
    } else {
        [
            305.0 * inv_vt * profile.formant_scale[0],
            2340.0 * inv_vt * profile.formant_scale[1],
            2880.0 * inv_vt * profile.formant_scale[2],
            3990.0 * inv_vt * profile.formant_scale[3],
        ]
    };

    let get_spec_locus = |spec: &EnglishConsonantSpec,
                          ref_vowel_form: FormantQuad|
     -> FormantQuad {
        if spec.kind == EnglishConsonantKind::GlottalFric {
            return ref_vowel_form;
        }
        if spec.velar_nasal {
            let is_front = ref_vowel_form[1] >= f2_front_pivot;
            let ng_base = get_vowel_formants(if is_front { "NG_FRONT" } else { "NG_BACK" }, false);
            return [
                ng_base[0],
                0.65 * ng_base[1] + 0.35 * ref_vowel_form[1],
                ng_base[2],
                ng_base[3],
            ];
        }
        let raw_opt = if is_male { spec.locus_m } else { spec.locus_f };
        let Some(raw) = raw_opt else {
            return ref_vowel_form;
        };
        let scaled: FormantQuad = [
            raw[0] * inv_vt * profile.formant_scale[0],
            raw[1] * inv_vt * profile.formant_scale[1],
            raw[2] * inv_vt * profile.formant_scale[2],
            raw[3] * inv_vt * profile.formant_scale[3],
        ];
        if spec.velar {
            // Vowel-conditioned velar pinch (G_FRONT / K_FRONT vs G_BACK / K_BACK):
            // Front vowels: palatalized high F2 ABOVE vowel F2 + pinched F3 -> diverging F2/F3 wedge (never rising F2 like /b/!).
            // Back/central vowels: compact mid-frequency F2 matched slightly above vowel F2 + low pinched F3.
            let is_front = ref_vowel_form[1] >= f2_front_pivot;
            if is_front {
                let f2_lo =
                    (if is_male { 1880.0 } else { 2200.0 }) * inv_vt * profile.formant_scale[1];
                let f2_hi =
                    (if is_male { 2180.0 } else { 2540.0 }) * inv_vt * profile.formant_scale[1];
                let f2_vel = (ref_vowel_form[1]
                    + (if is_male { 210.0 } else { 245.0 }) * inv_vt * profile.formant_scale[1])
                    .clamp(f2_lo, f2_hi);
                let f3_lo =
                    (if is_male { 2120.0 } else { 2480.0 }) * inv_vt * profile.formant_scale[2];
                let f3_hi =
                    (if is_male { 2380.0 } else { 2760.0 }) * inv_vt * profile.formant_scale[2];
                let f3_vel = (f2_vel
                    + (if is_male { 230.0 } else { 265.0 }) * inv_vt * profile.formant_scale[2])
                    .clamp(f3_lo, f3_hi);
                return [scaled[0], f2_vel, f3_vel, scaled[3]];
            } else {
                let f2_lo =
                    (if is_male { 1090.0 } else { 1260.0 }) * inv_vt * profile.formant_scale[1];
                let f2_hi =
                    (if is_male { 1600.0 } else { 1860.0 }) * inv_vt * profile.formant_scale[1];
                let f2_vel = (ref_vowel_form[1]
                    + (if is_male { 165.0 } else { 195.0 }) * inv_vt * profile.formant_scale[1])
                    .clamp(f2_lo, f2_hi);
                let f3_max =
                    (if is_male { 1980.0 } else { 2280.0 }) * inv_vt * profile.formant_scale[2];
                let f3_vel = (f2_vel
                    + (if is_male { 380.0 } else { 440.0 }) * inv_vt * profile.formant_scale[2])
                    .min(f3_max);
                return [scaled[0], f2_vel, f3_vel, scaled[3]];
            }
        }
        if is_labial_consonant_ipa(spec.ipa) {
            return [
                scaled[0],
                0.40 * scaled[1] + 0.60 * ref_vowel_form[1],
                0.52 * scaled[2] + 0.48 * ref_vowel_form[2],
                scaled[3],
            ];
        }
        if spec.kind == EnglishConsonantKind::ApproximantR {
            return [
                scaled[0],
                0.72 * scaled[1] + 0.28 * ref_vowel_form[1],
                scaled[2],
                scaled[3],
            ];
        }
        if spec.kind == EnglishConsonantKind::LateralClear {
            let is_front = ref_vowel_form[1] >= f2_front_pivot;
            let coart_f2 = if is_front {
                (0.54 * scaled[1] + 0.46 * ref_vowel_form[1]).max(
                    (if is_male { 1480.0 } else { 1740.0 }) * inv_vt * profile.formant_scale[1],
                )
            } else {
                0.68 * scaled[1] + 0.32 * ref_vowel_form[1]
            };
            return [scaled[0], coart_f2, scaled[2], scaled[3]];
        }
        scaled
    };

    let f0_from_st = |st: f64| -> f64 {
        clamp_f64(
            f0_ref * 2.0_f64.powf((st * f0_span_eff) / 12.0),
            58.0,
            560.0,
            f0_ref,
        )
    };

    let scale_dur = |sec: f64| -> f64 { (sec / speed).max(0.004) };
    let scale_cons_dur = |sec: f64, is_voiceless_sib: bool| -> f64 {
        (sec * if is_voiceless_sib {
            sib_speed_mul
        } else {
            cons_speed_mul
        })
        .max(0.004)
    };

    let lead_sil = 0.080;
    let tail_sil = 0.125;
    let mut cursor = lead_sil;
    let mut prev_end_st: Option<f64> = None;
    let mut prev_ended_voiced = false;
    let mut prev_ended_with_coda_link = false;
    let mut prev_ended_with_nasal_link = false;
    let mut prev_link_nas_zero = default_nas_zero;
    let mut prev_end_av = 0.0_f64;
    let mut prev_ended_palatalized = false;
    let schwa_neutral_form = get_vowel_formants("AX", false);
    let mut prev_formants: FormantQuad = schwa_neutral_form;

    let vdef_ax = english_vowel_def("AX").unwrap();
    let compute_syllable_init_target = |target_syl: Option<&ParsedEnglishToken>,
                                        cur_prev_formants: FormantQuad|
     -> (f64, f64, FormantQuad, FormantQuad) {
        let Some(ts) = target_syl else {
            return (f0_ref * 0.92, 2.8, cur_prev_formants, schwa_neutral_form);
        };
        let ap_nuc = if ts.nucleus.is_empty() {
            "AX"
        } else {
            ts.nucleus.as_str()
        };
        let ap_vdef = english_vowel_def(ap_nuc).unwrap_or(vdef_ax);
        let ap_raw_form = get_vowel_formants(ap_vdef.segs[0].k, true);
        let ap_init_v_form = if ts.stress == 0 && !ap_vdef.reduced && ap_nuc != "AA" {
            blend_formants(ap_raw_form, schwa_neutral_form, 0.18)
        } else {
            ap_raw_form
        };
        let target_form = if !ts.onset.is_empty() {
            let ap_spec_key = resolve_onset_spec_key(
                &ts.onset[0],
                0,
                &ts.onset,
                ts.stress,
                ts.onset_force_asp.first().copied().unwrap_or(false),
                ts.word_initial,
            );
            let spec = english_consonant_spec(ap_spec_key).unwrap();
            get_spec_locus(spec, ap_init_v_form)
        } else {
            ap_init_v_form
        };
        let p_on = eval_english_pitch_contour(ts, 0.0, None);
        (
            f0_from_st(p_on.st),
            p_on.tilt_db,
            target_form,
            ap_init_v_form,
        )
    };

    let (first_f0, first_tilt, first_form, _) =
        compute_syllable_init_target(tokens.get(first_syl_idx.unwrap()), prev_formants);
    sink.push_knot(
        0.0,
        KnotBuildProps {
            f0: Some(first_f0),
            rd: Some(1.18),
            tilt_db: Some(first_tilt),
            ..KnotBuildProps::base(first_form)
        },
    );
    sink.push_knot(
        lead_sil - 0.032,
        KnotBuildProps {
            f0: Some(first_f0),
            rd: Some(1.16),
            tilt_db: Some(first_tilt),
            ..KnotBuildProps::base(first_form)
        },
    );

    let open_glot_bw1 = (if is_male { 200.0 } else { 220.0 }) * profile.bw_scale[0];
    let open_glot_bw2 = (if is_male { 152.0 } else { 168.0 }) * profile.bw_scale[1];

    for t_idx in 0..tokens.len() {
        if tokens[t_idx].is_pause() {
            let raw_pause = tokens[t_idx].duration_sec.unwrap_or(0.150);
            let natural_pause = if (raw_pause - 0.170).abs() < 0.003 {
                0.290
            } else if (raw_pause - 0.135).abs() < 0.003 {
                0.190
            } else if (raw_pause - 0.175).abs() < 0.003 {
                0.225
            } else {
                raw_pause
            };
            let pause_dur = scale_dur(natural_pause).max(0.045);
            let t_p0 = cursor;
            let t_p1 = cursor + pause_dur;
            let pause_exit_f0 = prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.90);
            let pause_exit_tilt = sink.last_tilt_db;
            let after_pause_syl = tokens[t_idx + 1..].iter().find(|tk| tk.is_syllable());
            let (next_f0, next_tilt, next_pause_target_form, _) =
                compute_syllable_init_target(after_pause_syl, prev_formants);

            let t_hold_prev = t_p0 + (pause_dur * 0.20).min(0.020);
            sink.push_knot(
                t_hold_prev,
                KnotBuildProps {
                    f0: Some(pause_exit_f0),
                    rd: Some(1.28),
                    tilt_db: Some(pause_exit_tilt),
                    ..KnotBuildProps::base(prev_formants)
                },
            );

            let pre_lead_sec = (pause_dur * 0.48).clamp(0.028, 0.065);
            let t_pre_reach = (t_p0 + pause_dur * 0.50)
                .min(t_p1 - pre_lead_sec)
                .max(t_hold_prev + 0.006);
            if t_pre_reach < t_p1 - 0.006 {
                sink.push_knot(
                    t_pre_reach,
                    KnotBuildProps {
                        f0: Some(next_f0),
                        rd: Some(1.20),
                        tilt_db: Some(next_tilt),
                        ..KnotBuildProps::base(next_pause_target_form)
                    },
                );
            }
            if t_p1 - 0.026 > t_pre_reach + 0.004 {
                sink.push_knot(
                    t_p1 - 0.026,
                    KnotBuildProps {
                        f0: Some(next_f0),
                        rd: Some(1.18),
                        tilt_db: Some(next_tilt),
                        ..KnotBuildProps::base(next_pause_target_form)
                    },
                );
            }
            sink.push_knot(
                t_p1 - 0.004,
                KnotBuildProps {
                    f0: Some(next_f0),
                    rd: Some(1.15),
                    tilt_db: Some(next_tilt),
                    ..KnotBuildProps::base(next_pause_target_form)
                },
            );
            sink.add_phone(t_p0, t_p1, "", "silence", None);
            cursor = t_p1;
            prev_formants = next_pause_target_form;
            prev_end_st = None;
            prev_ended_voiced = false;
            prev_ended_with_coda_link = false;
            prev_ended_with_nasal_link = false;
            prev_end_av = 0.0;
            prev_ended_palatalized = false;
            continue;
        }

        let syl = &tokens[t_idx];
        let syl_onset = &syl.onset;
        let syl_onset_force_asp = &syl.onset_force_asp;
        let syl_coda = &syl.coda;
        let syl_stress = syl.stress;
        let syl_nucleus = if syl.nucleus.is_empty() {
            "AX"
        } else {
            syl.nucleus.as_str()
        };
        let syl_ipa = &syl.ipa;
        let syl_word_initial = syl.word_initial;
        let phrase_len = syl.phrase_len.max(1);

        let prev_tok = if t_idx > 0 {
            Some(&tokens[t_idx - 1])
        } else {
            None
        };
        let next_tok = tokens.get(t_idx + 1);
        let has_next_in_phrase = next_tok.map(|tk| tk.is_syllable()).unwrap_or(false);
        let empty_vec: Vec<String> = Vec::new();
        let next_onset = next_tok
            .filter(|tk| tk.is_syllable())
            .map(|tk| &tk.onset)
            .unwrap_or(&empty_vec);
        let next_stress = next_tok
            .filter(|tk| tk.is_syllable())
            .map(|tk| tk.stress)
            .unwrap_or(0);
        let next_word_initial = next_tok
            .filter(|tk| tk.is_syllable())
            .map(|tk| tk.word_initial)
            .unwrap_or(false);
        let next_syl_starts_vowel = has_next_in_phrase && next_onset.is_empty();

        let is_connected = phrase_len >= 3;
        let is_unstressed = syl_stress == 0;
        let is_primary = syl_stress == 1;
        let clean_syl_word = syl
            .word
            .to_ascii_lowercase()
            .trim_matches(|c: char| !(c.is_ascii_lowercase() || c == '\''))
            .to_string();
        let is_word_are = clean_syl_word == "are"
            && syl_nucleus == "AA"
            && syl_coda.len() == 1
            && syl_coda[0] == "R";
        let is_aux_are = is_word_are && !is_primary;
        let is_non_final_stressed_are = is_word_are && is_primary && has_next_in_phrase;

        let vdef = english_vowel_def(syl_nucleus).unwrap_or(vdef_ax);

        let coda_specs: Vec<&'static EnglishConsonantSpec> = syl_coda
            .iter()
            .map(|c_sym| english_consonant_spec(resolve_coda_spec_key(c_sym)).unwrap())
            .collect();
        let will_flap_final_t = next_syl_starts_vowel
            && ((syl_coda.len() == 1 && (syl_coda[0] == "T" || syl_coda[0] == "D"))
                || (syl_coda.len() == 2
                    && ((syl_coda[0] == "R" && (syl_coda[1] == "T" || syl_coda[1] == "D"))
                        || (syl_coda[0] == "N" && syl_coda[1] == "T"))));
        let has_voiceless_coda_obstruent =
            !will_flap_final_t && coda_specs.iter().any(|sp| sp.obstruent && !sp.voiced);
        let has_voiced_coda_obstruent = !has_voiceless_coda_obstruent
            && !will_flap_final_t
            && coda_specs.iter().any(|sp| sp.obstruent && sp.voiced);
        let has_any_coda = !syl_coda.is_empty();

        let is_underlying_voiceless_coda = coda_specs.iter().any(|sp| sp.obstruent && !sp.voiced);
        let seg0_key = if syl_nucleus == "AY" && is_underlying_voiceless_coda {
            "AY_raise"
        } else if syl_nucleus == "AW" && is_underlying_voiceless_coda {
            "AW_raise"
        } else {
            vdef.segs[0].k
        };
        let seg_last_key = vdef.segs.last().unwrap().k;

        let is_high_front_nucleus = matches!(syl_nucleus, "IY" | "IH" | "EY" | "EH");
        let has_back_glide_or_liquid_onset = syl_onset
            .last()
            .map(|s| matches!(s.as_str(), "W" | "R" | "L" | "L_DARK"))
            .unwrap_or(false);
        let has_back_glide_or_liquid_follow = syl_coda
            .first()
            .map(|s| matches!(s.as_str(), "W" | "R" | "L" | "L_DARK"))
            .unwrap_or(false)
            || (syl_coda.is_empty()
                && has_next_in_phrase
                && next_onset
                    .first()
                    .map(|s| matches!(s.as_str(), "W" | "R" | "L" | "L_DARK"))
                    .unwrap_or(false));
        let protect_front_between_glides = is_high_front_nucleus
            && (has_back_glide_or_liquid_onset || has_back_glide_or_liquid_follow);
        let is_liquid_sandwich = (syl_onset.iter().any(|s| s == "R" || s == "L"))
            && (syl_coda
                .iter()
                .any(|s| s == "L" || s == "L_DARK" || s == "R")
                || (syl_coda.is_empty()
                    && has_next_in_phrase
                    && next_onset
                        .first()
                        .map(|s| s == "R" || s == "L")
                        .unwrap_or(false)));
        let is_rhotic_to_lateral_syllable = syl_onset.iter().any(|s| s == "R")
            && (syl_coda.iter().any(|s| s == "L" || s == "L_DARK")
                || (syl_coda.is_empty()
                    && has_next_in_phrase
                    && next_onset.first().map(|s| s == "L").unwrap_or(false)));

        let centralize_w = if is_unstressed {
            if vdef.reduced || (protect_front_between_glides && syl_nucleus == "IY") {
                0.0
            } else if syl_nucleus == "AA" {
                0.06
            } else if matches!(syl_nucleus, "IY" | "UW" | "EY" | "OW") {
                if syl.is_phrase_final {
                    0.06
                } else {
                    0.12
                }
            } else if syl.is_phrase_final {
                0.16
            } else {
                0.26
            }
        } else {
            0.0
        };

        let base_first_v_form = get_vowel_formants(seg0_key, true);
        let base_last_v_form = get_vowel_formants(seg_last_key, true);

        // Keep /ɪɹ, iɹ/ high-front (`clearly/clear/here/near`) instead of dropping into [ɛɹ] ("clare-ly")
        let is_high_front_pre_r =
            matches!(syl_nucleus, "IH" | "IY") && syl_coda.first().map(String::as_str) == Some("R");
        // AmE pre-nasal /æ/ raising (`man/hand/can/plan/family` -> [eə̯ ~ ɛə̯])
        let is_pre_nasal_ae = syl_nucleus == "AE"
            && (syl_coda
                .first()
                .map(|c| matches!(c.as_str(), "M" | "N" | "NG"))
                .unwrap_or(false)
                || (syl_coda.is_empty()
                    && has_next_in_phrase
                    && !next_word_initial
                    && next_onset
                        .first()
                        .map(|c| matches!(c.as_str(), "M" | "N" | "NG"))
                        .unwrap_or(false)));

        let raw_first_v_form: FormantQuad = if is_rhotic_to_lateral_syllable && vdef.reduced {
            [
                base_first_v_form[0] + 34.0 * inv_vt,
                base_first_v_form[1] * 0.96,
                base_first_v_form[2].max((if is_male { 2280.0 } else { 2640.0 }) * inv_vt),
                base_first_v_form[3],
            ]
        } else if is_high_front_pre_r && syl_nucleus == "IH" {
            let iy_form = get_vowel_formants("IY", true);
            blend_formants(base_first_v_form, iy_form, 0.62)
        } else if is_pre_nasal_ae {
            [
                (base_first_v_form[0]
                    - (if is_male { 140.0 } else { 165.0 }) * inv_vt * profile.formant_scale[0])
                    .max(460.0 * inv_vt),
                base_first_v_form[1]
                    + (if is_male { 195.0 } else { 235.0 }) * inv_vt * profile.formant_scale[1],
                base_first_v_form[2],
                base_first_v_form[3],
            ]
        } else {
            base_first_v_form
        };
        let raw_last_v_form: FormantQuad = if is_rhotic_to_lateral_syllable && vdef.reduced {
            raw_first_v_form
        } else if is_high_front_pre_r && syl_nucleus == "IH" {
            raw_first_v_form
        } else {
            base_last_v_form
        };
        let first_v_form = if centralize_w > 0.01 {
            blend_formants(raw_first_v_form, schwa_neutral_form, centralize_w)
        } else {
            raw_first_v_form
        };
        let last_v_form = if centralize_w > 0.01 {
            blend_formants(raw_last_v_form, schwa_neutral_form, centralize_w)
        } else {
            raw_last_v_form
        };

        let pitch_onset = eval_english_pitch_contour(syl, 0.0, prev_end_st);
        let f0_syl_start = f0_from_st(pitch_onset.st);
        let tilt_syl_start = pitch_onset.tilt_db;

        let mut vowel_sec = vdef.base_sec;
        if is_aux_are {
            vowel_sec = if syl_stress == 2 {
                if syl.is_phrase_initial {
                    0.060
                } else {
                    0.055
                }
            } else {
                0.052
            };
        } else if is_non_final_stressed_are {
            vowel_sec = 0.092;
        } else {
            if is_primary {
                vowel_sec *= if syl.is_nuclear { 1.15 } else { 1.10 };
            } else if syl_stress == 2 {
                vowel_sec *= 0.90;
            } else {
                vowel_sec = if vdef.reduced {
                    vdef.base_sec
                } else {
                    (vdef.base_sec * 0.45).min(0.070)
                };
            }

            if will_flap_final_t {
                vowel_sec *= 0.90;
            } else if has_voiceless_coda_obstruent {
                vowel_sec *= 0.75;
            } else if has_voiced_coda_obstruent {
                vowel_sec *= 1.22;
            }

            if syl.is_phrase_final && !syl.suppress_final_boundary {
                if is_unstressed {
                    vowel_sec *= if has_any_coda { 1.14 } else { 1.24 };
                } else {
                    vowel_sec *= if syl.is_final_phrase { 1.22 } else { 1.16 };
                }
            } else if is_connected || syl.suppress_final_boundary {
                vowel_sec *= if is_unstressed { 0.84 } else { 0.90 };
            }
            let subg_mid = eval_english_subglottal_arch(syl, 0.5);
            vowel_sec *= subg_mid.dur_mul;
        }

        let is_syllabic_consonant = is_unstressed
            && matches!(syl_nucleus, "AX" | "IX")
            && syl_coda.len() == 1
            && matches!(syl_coda[0].as_str(), "N" | "L_DARK")
            && !syl_onset
                .last()
                .map(|c| c == &syl_coda[0] || (c == "L" && syl_coda[0] == "L_DARK"))
                .unwrap_or(false);
        if is_syllabic_consonant {
            vowel_sec = (vowel_sec * 0.36).clamp(0.016, 0.024);
        }

        if is_liquid_sandwich {
            vowel_sec *= 1.32;
        } else if protect_front_between_glides && is_unstressed {
            vowel_sec = vowel_sec.max(0.072);
        }
        let min_vowel_sec = if is_aux_are {
            0.054
        } else if is_syllabic_consonant {
            0.016
        } else if is_liquid_sandwich {
            0.074
        } else if protect_front_between_glides {
            0.068
        } else if is_unstressed {
            0.048
        } else {
            0.060
        };
        let raw_clamped_vowel_sec = vowel_sec.max(min_vowel_sec);
        let vowel_dur = if speed > 1.0 && vdef.diphthong && syl_stress > 0 {
            (raw_clamped_vowel_sec / speed.powf(0.90)).max(0.056)
        } else {
            scale_dur(raw_clamped_vowel_sec).max(if speed > 1.0 { 0.024 } else { 0.004 })
        };

        let onset_len = syl_onset.len();
        let onset_cluster_mul = if onset_len >= 3 {
            0.68
        } else if onset_len == 2 {
            0.78
        } else {
            1.0
        };
        let onset_stress_mul = if is_unstressed {
            if is_connected && !syl.is_phrase_initial {
                0.66
            } else {
                0.74
            }
        } else if is_connected && !syl.is_phrase_initial {
            0.88
        } else {
            1.0
        };
        let cons_amp_mul = if is_unstressed { 0.78 } else { 1.0 };

        let mut t_syl_start: Option<f64> = None;
        let mut onset_f0_boost = 1.0_f64;
        let mut handoff_vowel_frac = 0.0_f64;
        let mut onset_ah_carry = 0.0_f64;
        let has_prev_syl_in_phrase = prev_tok.map(|tk| tk.is_syllable()).unwrap_or(false);
        let mut last_onset_spec: Option<&'static EnglishConsonantSpec> = None;
        let mut last_onset_locus: FormantQuad = first_v_form;
        let mut breathy_vowel_onset_from_h = false;
        let mut linked_from_voiced = false;
        let mut linked_from_coda = false;
        let mut carry_over_nasal_link = false;
        let mut carry_over_nasal_zero = default_nas_zero;
        let mut hiatus_vowel_link = false;

        // A. Syllable Onset Consonants
        if onset_len == 0 {
            if prev_ended_with_coda_link {
                linked_from_coda = true;
                if prev_ended_voiced {
                    linked_from_voiced = true;
                    if prev_ended_with_nasal_link {
                        carry_over_nasal_link = true;
                        carry_over_nasal_zero = prev_link_nas_zero;
                    }
                } else {
                    landmarks.push(cursor);
                }
            } else if prev_ended_voiced {
                linked_from_voiced = true;
                hiatus_vowel_link = true;
            } else {
                let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                let t_pre = (cursor - 0.004).max(0.002);
                if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                    sink.push_knot(
                        t_pre,
                        KnotBuildProps {
                            f0: Some(f0_syl_start),
                            rd: Some(1.16),
                            tilt_db: Some(tilt_syl_start),
                            ..KnotBuildProps::base(first_v_form)
                        },
                    );
                }
            }
            t_syl_start = Some(cursor);
            prev_ended_with_coda_link = false;
            prev_ended_with_nasal_link = false;
        } else {
            prev_ended_with_coda_link = false;
            prev_ended_with_nasal_link = false;
            for c_idx in 0..onset_len {
                let c_sym = &syl_onset[c_idx];
                let force_asp = syl_onset_force_asp.get(c_idx).copied().unwrap_or(false);
                let is_word_ini_c = syl_word_initial && c_idx == 0;
                let prev_allows_flap = prev_tok
                    .filter(|tk| tk.is_syllable())
                    .map(|tk| tk.coda.is_empty() || (tk.coda.len() == 1 && tk.coda[0] == "R"))
                    .unwrap_or(false);
                let prev_allows_glottal_t = prev_tok
                    .filter(|tk| tk.is_syllable())
                    .map(|tk| {
                        tk.coda.is_empty()
                            || (tk.coda.len() == 1 && matches!(tk.coda[0].as_str(), "R" | "N"))
                    })
                    .unwrap_or(false);
                // AmE pre-nasal /t/ glottalization [ʔn̩] (`button/mountain/certain/cotton/kitten/written`)
                let is_pre_nasal_t_glottal = c_sym == "T"
                    && is_unstressed
                    && !syl_word_initial
                    && onset_len == 1
                    && !force_asp
                    && prev_ended_voiced
                    && prev_allows_glottal_t
                    && matches!(syl_nucleus, "AX" | "IH" | "IX")
                    && syl_coda.first().map(String::as_str) == Some("N");
                if is_pre_nasal_t_glottal {
                    let glot_dur = scale_cons_dur(0.036, false).max(0.016);
                    let t0 = cursor;
                    let t1 = t0 + glot_dur;
                    stop_closures.push(StopClosureInterval {
                        start: t0 + 0.004,
                        end: t1 - 0.003,
                        fade_in_ms: Some(2.0),
                        fade_out_ms: Some(2.0),
                        atten_db: Some(-42.0),
                    });
                    sink.push_knot(
                        t0 + 0.002,
                        KnotBuildProps {
                            f0: Some(f0_syl_start * 0.92),
                            av: 0.24,
                            rd: Some(base_rd + 0.16),
                            tilt_db: Some(tilt_syl_start + 1.4),
                            creak: 0.42,
                            ..KnotBuildProps::base(blend_formants(
                                prev_formants,
                                first_v_form,
                                0.35,
                            ))
                        },
                    );
                    sink.push_knot(
                        t0 + glot_dur * 0.50,
                        KnotBuildProps {
                            f0: Some(f0_syl_start * 0.88),
                            av: 0.0,
                            rd: Some(base_rd + 0.22),
                            tilt_db: Some(tilt_syl_start + 1.8),
                            creak: 0.45,
                            ..KnotBuildProps::base(first_v_form)
                        },
                    );
                    sink.push_knot(
                        t1 - 0.002,
                        KnotBuildProps {
                            f0: Some(f0_syl_start * 0.94),
                            av: 0.22,
                            rd: Some(base_rd + 0.12),
                            tilt_db: Some(tilt_syl_start + 1.0),
                            creak: 0.34,
                            w_nas: 0.45,
                            nas_pole_hz: Some(265.0),
                            nas_zero_direct: Some(true),
                            ..KnotBuildProps::base(first_v_form)
                        },
                    );
                    landmarks.extend_from_slice(&[t0, t1]);
                    sink.add_event(t0, "喉塞", "ʔ 鼻音前 /t/ 喉塞化 [ʔn̩]".to_string());
                    sink.add_phone(
                        t0,
                        t1,
                        "ʔ",
                        "glottal_stop",
                        Some(TargetGuideSegment {
                            label: "ʔ".to_string(),
                            pinyin_part: "t".to_string(),
                            role: "onset".to_string(),
                            hint: "鼻音前 /t/ 喉塞阻断 → 鼻腔释放 [ʔn̩]".to_string(),
                        }),
                    );
                    if t_syl_start.is_none() {
                        t_syl_start = Some(t0);
                    }
                    cursor = t1;
                    prev_formants = first_v_form;
                    prev_ended_voiced = false;
                    prev_ended_palatalized = false;
                    last_onset_spec = None;
                    continue;
                }

                let is_onset_flap = (c_sym == "T" || c_sym == "D")
                    && is_unstressed
                    && !syl_word_initial
                    && onset_len == 1
                    && !force_asp
                    && prev_ended_voiced
                    && prev_allows_flap;
                let spec_key = if is_onset_flap {
                    "DX"
                } else {
                    resolve_onset_spec_key(
                        c_sym,
                        c_idx,
                        syl_onset,
                        syl_stress,
                        force_asp,
                        is_word_ini_c,
                    )
                };
                let spec = english_consonant_spec(spec_key).unwrap();
                let is_voiceless_sib = spec.sibilant && !spec.voiced;

                let next_target_form = if c_idx + 1 < onset_len {
                    let next_spec_key = resolve_onset_spec_key(
                        &syl_onset[c_idx + 1],
                        c_idx + 1,
                        syl_onset,
                        syl_stress,
                        false,
                        false,
                    );
                    get_spec_locus(english_consonant_spec(next_spec_key).unwrap(), first_v_form)
                } else {
                    first_v_form
                };
                let locus_form = get_spec_locus(spec, next_target_form);
                let dur_mul = onset_cluster_mul * onset_stress_mul;

                match spec.kind {
                    EnglishConsonantKind::StopAsp => {
                        let is_tr_affricated =
                            c_sym == "T" && c_idx + 1 < onset_len && syl_onset[c_idx + 1] == "R";
                        let next_is_devoiced_son = c_idx + 1 < onset_len
                            && matches!(syl_onset[c_idx + 1].as_str(), "L" | "R" | "W" | "Y");
                        let cl_dur =
                            scale_cons_dur(spec.closure_sec.unwrap_or(0.050) * dur_mul, false)
                                .max(0.014);
                        let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.008), false);
                        let fric_dur = scale_cons_dur(
                            (spec.fric_sec.unwrap_or(0.019)
                                + if is_tr_affricated { 0.012 } else { 0.0 })
                                * if is_unstressed { 0.62 } else { 1.0 },
                            false,
                        );
                        let asp_base = spec.asp_sec.unwrap_or(0.045)
                            * (if is_unstressed { 0.44 } else { 1.0 })
                            * (if next_is_devoiced_son {
                                0.56
                            } else if onset_len > 1 {
                                0.76
                            } else {
                                1.0
                            });
                        let min_asp = if speed > 1.0 {
                            (0.014 * cons_speed_mul).max(0.010)
                        } else if next_is_devoiced_son {
                            0.012
                        } else {
                            0.016
                        };
                        let asp_dur = (scale_cons_dur(asp_base, false)
                            + if is_unstressed {
                                vot_bias_sec * 0.40
                            } else {
                                vot_bias_sec
                            })
                        .max(min_asp);

                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_voi = t_rel + burst_dur + fric_dur + asp_dur;
                        let bp = if is_tr_affricated {
                            [1850.0, 6800.0]
                        } else {
                            spec.bp.unwrap_or([1000.0, 4000.0])
                        };
                        let peaks = if is_tr_affricated {
                            [2650.0, 4250.0]
                        } else {
                            spec.peaks.unwrap_or([1800.0, 3000.0])
                        };
                        let bw = if is_tr_affricated {
                            [620.0, 980.0]
                        } else {
                            spec.bw.unwrap_or([350.0, 600.0])
                        };
                        let ah_level = spec.ah_level.unwrap_or(0.58);

                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            fade_out_ms: Some(1.6),
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start),
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1 * 0.88),
                                bw2: Some(open_glot_bw2 * 0.90),
                                ..KnotBuildProps::base(if has_prev_syl_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.24)
                                } else {
                                    blend_formants(locus_form, next_target_form, 0.05)
                                })
                            },
                        );
                        sink.push_knot(
                            t_cl0 + cl_dur * 0.52,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.016),
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1 * 0.92),
                                bw2: Some(open_glot_bw2 * 0.92),
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.032),
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1),
                                bw2: Some(open_glot_bw2),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.16,
                                ))
                            },
                        );

                        let b_peak1 = if spec.velar {
                            clamp_f64(
                                locus_form[1],
                                1100.0 * cons_freq_scale,
                                2550.0 * cons_freq_scale,
                                peaks[0] * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = if spec.velar {
                            clamp_f64(
                                locus_form[2],
                                1850.0 * cons_freq_scale,
                                2950.0 * cons_freq_scale,
                                peaks[1] * cons_freq_scale,
                            )
                        } else {
                            peaks[1] * cons_freq_scale
                        };

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: spec.hp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(4800.0) * cons_freq_scale),
                            step_mix: spec.step_mix,
                            amp_rel: Some(
                                spec.burst_amp.unwrap_or(0.35)
                                    * (if is_unstressed { 0.76 } else { 1.0 })
                                    * (1.0 + 0.10 * fast_ratio),
                            ),
                            attack_ms: Some(0.85),
                            ..ConsonantDescriptor::default()
                        });

                        if fric_dur > 0.003 {
                            consonants.push(ConsonantDescriptor {
                                start: t_rel + burst_dur * 0.45,
                                end: t_rel + burst_dur + fric_dur + 0.006,
                                kind: Some("affricate".to_string()),
                                use_jet_model: if is_tr_affricated { Some(true) } else { None },
                                zero_hz: if is_tr_affricated {
                                    Some(1520.0 * cons_freq_scale)
                                } else {
                                    None
                                },
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(b_peak1),
                                peak2: Some(b_peak2),
                                bw1: Some(bw[0] * cons_freq_scale),
                                bw2: Some(bw[1] * cons_freq_scale),
                                hp_stages: spec.hp_stages,
                                soft_lp_hz: Some(
                                    (if is_tr_affricated {
                                        7200.0
                                    } else {
                                        spec.soft_lp_hz.unwrap_or(4800.0)
                                    }) * cons_freq_scale,
                                ),
                                amp_rel: Some(
                                    spec.fric_amp.unwrap_or(0.09)
                                        * (if is_tr_affricated { 1.48 } else { 1.0 })
                                        * cons_amp_mul
                                        * (1.0 + 0.10 * fast_ratio),
                                ),
                                attack_ms: Some(if is_tr_affricated { 1.2 } else { 1.8 }),
                                crest_frac: Some(0.24),
                                end_floor: Some(0.14),
                                ..ConsonantDescriptor::default()
                            });
                        }

                        handoff_vowel_frac = 0.78;
                        onset_ah_carry = ah_level * 0.20 * cons_amp_mul;
                        sink.push_knot(
                            t_rel + burst_dur * 0.7,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.032),
                                ah: ah_level * cons_amp_mul,
                                rd: Some(1.48),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1),
                                bw2: Some(open_glot_bw2),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.28,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_rel + (t_voi - t_rel) * 0.50,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.026),
                                ah: ah_level * 0.88 * cons_amp_mul,
                                rd: Some(1.42),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1),
                                bw2: Some(open_glot_bw2),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.56,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_voi - 0.0025,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.020),
                                ah: ah_level * 0.44 * cons_amp_mul,
                                rd: Some(1.28),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1 * 0.88),
                                bw2: Some(open_glot_bw2 * 0.90),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    handoff_vowel_frac,
                                ))
                            },
                        );

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_voi]);
                        sink.add_event(t_rel, "除阻", format!("{} 除阻", spec.ipa));
                        sink.add_event(
                            t_voi,
                            "浊音起振",
                            format!("{} 送气结束 / 浊音起振", spec.ipa),
                        );
                        sink.add_phone(
                            t_rel,
                            t_voi,
                            spec.ipa,
                            "aspiration",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: "清塞音除阻冲直条 → 送气气流结束起振".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t_rel);
                        }
                        cursor = t_voi;
                        prev_ended_voiced = false;
                        prev_ended_palatalized = false;
                        onset_f0_boost = 1.032;
                    }
                    EnglishConsonantKind::StopUnasp => {
                        let vot_spec = spec.vot_sec.unwrap_or(0.018);
                        let cl_dur =
                            scale_cons_dur(spec.closure_sec.unwrap_or(0.044) * dur_mul, false)
                                .max(0.012);
                        let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.008), false);
                        let raw_vot = scale_cons_dur(vot_spec, false) + vot_bias_sec * 0.25;
                        let vot_dur = if vot_bias_sec == 0.0 {
                            clamp_f64(
                                scale_cons_dur(vot_spec, false),
                                if speed > 1.0 { 0.008 } else { 0.014 },
                                0.022,
                                0.018,
                            )
                        } else {
                            clamp_f64(raw_vot, 0.008, 0.036, 0.018)
                        };

                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_voi = t_rel + vot_dur;
                        let bp = spec.bp.unwrap_or([1000.0, 4400.0]);
                        let peaks = spec.peaks.unwrap_or([1720.0, 2980.0]);
                        let bw = spec.bw.unwrap_or([300.0, 520.0]);

                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start),
                                av: 0.0,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                voiced_stop: 0.0,
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.01),
                                av: 0.0,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                voiced_stop: 0.0,
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel + burst_dur * 0.65,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.015),
                                av: 0.0,
                                ah: 0.16,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        handoff_vowel_frac = 0.30;
                        onset_ah_carry = 0.025;
                        sink.push_knot(
                            t_voi - 0.0018,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.015),
                                av: 0.0,
                                ah: 0.06,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    handoff_vowel_frac,
                                ))
                            },
                        );

                        let b_peak1 = if spec.velar {
                            clamp_f64(
                                locus_form[1] * 1.06,
                                1100.0 * cons_freq_scale,
                                2450.0 * cons_freq_scale,
                                peaks[0] * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = peaks[1] * cons_freq_scale;

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: spec.hp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(4600.0) * cons_freq_scale),
                            step_mix: spec.step_mix,
                            amp_rel: Some(spec.burst_amp.unwrap_or(0.33) * cons_amp_mul),
                            attack_ms: Some(0.85),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_voi]);
                        sink.add_event(t_rel, "除阻", format!("{} 去送气除阻", spec.ipa));
                        sink.add_event(t_voi, "浊音起振", format!("{} 短 VOT 起振", spec.ipa));
                        sink.add_phone(
                            t_rel,
                            t_voi,
                            spec.ipa,
                            "stop_release",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: "不送气短除阻冲直条 → 立即起振".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t_rel);
                        }
                        cursor = t_voi;
                        prev_ended_voiced = false;
                        prev_ended_palatalized = false;
                        onset_f0_boost = 1.020;
                    }
                    EnglishConsonantKind::Tap => {
                        let min_tap = if speed > 1.0 {
                            (0.018 * cons_speed_mul).max(0.011)
                        } else {
                            0.018
                        };
                        let max_tap = if speed < 1.0 { 0.036 } else { 0.030 };
                        let tap_dur = clamp_f64(
                            scale_cons_dur(spec.tap_sec.unwrap_or(0.022), false),
                            min_tap,
                            max_tap,
                            0.022,
                        );
                        let t0 = cursor;
                        let t_mid = t0 + tap_dur * 0.50;
                        let t1 = t0 + tap_dur;
                        let bp = spec.bp.unwrap_or([1450.0, 4700.0]);
                        let peaks = spec.peaks.unwrap_or([2280.0, 3680.0]);
                        let bw = spec.bw.unwrap_or([540.0, 880.0]);

                        sink.push_knot(
                            t0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 0.99),
                                av: 0.36,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start + 0.5),
                                voiced_stop: 0.28,
                                ..KnotBuildProps::base(blend_formants(
                                    prev_formants,
                                    locus_form,
                                    0.76,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_mid,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 0.982),
                                av: 0.18,
                                rd: Some(spec.onset_rd + 0.08),
                                tilt_db: Some(tilt_syl_start + 0.6),
                                voiced_stop: 0.72,
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t1 - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start),
                                av: 0.56,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.46,
                                ))
                            },
                        );

                        consonants.push(ConsonantDescriptor {
                            start: t_mid,
                            end: t_mid + scale_cons_dur(0.006, false),
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(5000.0) * cons_freq_scale),
                            step_mix: Some(0.18),
                            amp_rel: Some(spec.burst_amp.unwrap_or(0.088) * cons_amp_mul),
                            attack_ms: Some(1.0),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t0, t1]);
                        sink.add_event(t_mid, "闪音", "ɾ 齿龈闪音轻弹".to_string());
                        sink.add_phone(
                            t0,
                            t1,
                            "ɾ",
                            "tap",
                            Some(TargetGuideSegment {
                                label: "ɾ".to_string(),
                                pinyin_part: "ɾ".to_string(),
                                role: "onset".to_string(),
                                hint: "约 24 ms 极短浊音凹陷 → 齿龈闪音 /ɾ/".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = true;
                        prev_ended_palatalized = false;
                        onset_f0_boost = 1.0;
                    }
                    EnglishConsonantKind::StopVoiced => {
                        let cl_dur = scale_cons_dur(
                            spec.closure_sec.unwrap_or(0.048)
                                * if syl.is_phrase_initial { 1.06 } else { dur_mul },
                            false,
                        )
                        .max(0.013);
                        let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.007), false);
                        let vot_dur = clamp_f64(
                            scale_cons_dur(spec.vot_sec.unwrap_or(0.011), false),
                            if speed > 1.0 { 0.006 } else { 0.009 },
                            0.015,
                            0.011,
                        );

                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_voi = t_rel + vot_dur;
                        let v_bar_av = if prev_ended_voiced { 0.48 } else { 0.40 };
                        let bp = spec.bp.unwrap_or([900.0, 3950.0]);
                        let peaks = spec.peaks.unwrap_or([1620.0, 2820.0]);
                        let bw = spec.bw.unwrap_or([300.0, 520.0]);
                        let post_silence_v_stop =
                            !prev_ended_voiced && !has_prev_syl_in_phrase && c_idx == 0;

                        let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                        let t_pre = (t_cl0 - 0.004).max(0.002);
                        if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                            sink.push_knot(
                                t_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(1.16),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                        }

                        let is_dr_affricated =
                            c_sym == "D" && c_idx + 1 < onset_len && syl_onset[c_idx + 1] == "R";
                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            fade_out_ms: Some(1.6),
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + (cl_dur * 0.25).min(0.005),
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_v_stop { 0.982 } else { 0.955 },
                                ),
                                av: v_bar_av * if is_unstressed { 0.78 } else { 1.0 },
                                rd: Some(base_rd + 0.06),
                                tilt_db: Some(tilt_syl_start + 1.2),
                                voiced_stop: 0.94,
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.0025,
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_v_stop { 0.988 } else { 0.962 },
                                ),
                                av: v_bar_av * 0.95 * if is_unstressed { 0.78 } else { 1.0 },
                                rd: Some(base_rd + 0.05),
                                tilt_db: Some(tilt_syl_start + 0.9),
                                voiced_stop: 0.92,
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel + 0.0015,
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_v_stop { 0.992 } else { 0.970 },
                                ),
                                av: if is_unstressed { 0.36 } else { 0.48 },
                                ah: 0.02,
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start + 0.4),
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t_voi - 0.0015,
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_v_stop { 0.996 } else { 0.980 },
                                ),
                                av: if is_unstressed { 0.46 } else { 0.68 },
                                rd: Some(spec.onset_rd),
                                tilt_db: Some(tilt_syl_start),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.22,
                                ))
                            },
                        );

                        let b_peak1 = if is_dr_affricated {
                            2480.0 * cons_freq_scale
                        } else if spec.velar {
                            clamp_f64(
                                locus_form[1],
                                1100.0 * cons_freq_scale,
                                2550.0 * cons_freq_scale,
                                peaks[0] * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = if is_dr_affricated {
                            3920.0 * cons_freq_scale
                        } else if spec.velar {
                            clamp_f64(
                                locus_form[2],
                                1850.0 * cons_freq_scale,
                                2900.0 * cons_freq_scale,
                                peaks[1] * cons_freq_scale,
                            )
                        } else {
                            peaks[1] * cons_freq_scale
                        };
                        let eff_bp_lo = if is_dr_affricated {
                            1750.0 * cons_freq_scale
                        } else if spec.velar {
                            (b_peak1 * 0.68).max(950.0 * cons_freq_scale)
                        } else {
                            bp[0] * cons_freq_scale
                        };
                        let eff_bp_hi = if is_dr_affricated {
                            6200.0 * cons_freq_scale
                        } else if spec.velar {
                            (b_peak2 * 1.45).min(4800.0 * cons_freq_scale)
                        } else {
                            bp[1] * cons_freq_scale
                        };
                        let v_burst_amp = spec.burst_amp.unwrap_or(0.21)
                            * if spec.velar {
                                cons_amp_mul.max(0.90)
                            } else {
                                cons_amp_mul
                            };

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(eff_bp_lo),
                            bp_high: Some(eff_bp_hi),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: spec.hp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(4200.0) * cons_freq_scale),
                            step_mix: spec.step_mix,
                            burst_peak_mul: if spec.velar { Some(1.48) } else { None },
                            amp_rel: Some(v_burst_amp),
                            attack_ms: Some(if spec.velar { 0.65 } else { 0.95 }),
                            ..ConsonantDescriptor::default()
                        });
                        if is_dr_affricated {
                            consonants.push(ConsonantDescriptor {
                                start: t_rel + burst_dur * 0.40,
                                end: t_rel + burst_dur + scale_cons_dur(0.018, false),
                                kind: Some("affricate".to_string()),
                                use_jet_model: Some(true),
                                manner: Some("affricate_unasp".to_string()),
                                bp_low: Some(1750.0 * cons_freq_scale),
                                bp_high: Some(6200.0 * cons_freq_scale),
                                zero_hz: Some(1420.0 * cons_freq_scale),
                                peak1: Some(2480.0 * cons_freq_scale),
                                peak2: Some(3920.0 * cons_freq_scale),
                                bw1: Some(680.0 * cons_freq_scale),
                                bw2: Some(1020.0 * cons_freq_scale),
                                w1: Some(0.46),
                                w2: Some(0.32),
                                jet_mix: Some(0.28),
                                jet_low: Some(2100.0 * cons_freq_scale),
                                hp_stages: Some(2),
                                lp_stages: Some(2),
                                soft_lp_hz: Some(6600.0 * cons_freq_scale),
                                voice_mod: Some(0.80),
                                amp_rel: Some(0.11 * cons_amp_mul),
                                attack_ms: Some(1.2),
                                end_floor: Some(0.14),
                                ..ConsonantDescriptor::default()
                            });
                        }

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_voi]);
                        sink.add_event(t_cl0, "闭塞起", format!("{} 浊闭塞声杠起", spec.ipa));
                        sink.add_event(t_rel, "除阻", format!("{} 浊塞音除阻", spec.ipa));
                        sink.add_event(t_voi, "浊音起振", format!("{} 进入元音", spec.ipa));
                        sink.add_phone(
                            t_cl0,
                            t_voi,
                            spec.ipa,
                            "voiced_stop",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: "低频浊音声杠 → 柔和除阻进入元音".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t_cl0);
                        }
                        cursor = t_voi;
                        prev_ended_voiced = true;
                        prev_ended_palatalized = false;
                        onset_f0_boost = if post_silence_v_stop { 0.995 } else { 0.972 };
                    }
                    EnglishConsonantKind::AffricateVoiceless
                    | EnglishConsonantKind::AffricateVoiced => {
                        let is_voiced = spec.voiced;
                        let cl_dur =
                            scale_cons_dur(spec.closure_sec.unwrap_or(0.046) * dur_mul, false)
                                .max(0.013);
                        let fric_dur =
                            scale_cons_dur(spec.fric_sec.unwrap_or(0.058) * dur_mul, !is_voiced)
                                .max(0.022);
                        let asp_dur = if is_voiced {
                            0.0
                        } else {
                            (scale_cons_dur(spec.asp_sec.unwrap_or(0.024) * dur_mul, false)
                                + vot_bias_sec * 0.6)
                                .max(0.008)
                        };

                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_end = t_rel + fric_dur + asp_dur;
                        let bp = spec.bp.unwrap_or([2050.0, 7000.0]);
                        let peaks = spec.peaks.unwrap_or([2880.0, 4580.0]);
                        let bw = spec.bw.unwrap_or([700.0, 1080.0]);
                        let ah_level = spec.ah_level.unwrap_or(0.38);
                        let post_silence_aff = is_voiced
                            && !prev_ended_voiced
                            && !has_prev_syl_in_phrase
                            && c_idx == 0;

                        if is_voiced {
                            let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                            let t_pre = (t_cl0 - 0.004).max(0.002);
                            if !prev_ended_voiced
                                && !has_prev_syl_in_phrase
                                && t_pre > last_t + 0.002
                            {
                                sink.push_knot(
                                    t_pre,
                                    KnotBuildProps {
                                        f0: Some(f0_syl_start),
                                        rd: Some(1.16),
                                        tilt_db: Some(tilt_syl_start),
                                        ..KnotBuildProps::base(locus_form)
                                    },
                                );
                            }
                        }
                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            fade_out_ms: Some(1.6),
                            ..StopClosureInterval::default()
                        });

                        if is_voiced {
                            sink.push_knot(
                                t_cl0 + (cl_dur * 0.25).min(0.004),
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_aff { 0.985 } else { 0.96 },
                                    ),
                                    av: if prev_ended_voiced { 0.46 } else { 0.36 },
                                    rd: Some(base_rd + 0.08),
                                    tilt_db: Some(tilt_syl_start + 1.0),
                                    voiced_stop: 0.90,
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                t_rel - 0.0025,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_aff { 0.990 } else { 0.965 },
                                    ),
                                    av: 0.36,
                                    rd: Some(base_rd + 0.08),
                                    tilt_db: Some(tilt_syl_start + 0.8),
                                    voiced_stop: 0.86,
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                t_rel + fric_dur * 0.5,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_aff { 0.994 } else { 0.975 },
                                    ),
                                    av: 0.44,
                                    rd: Some(base_rd + 0.10),
                                    tilt_db: Some(tilt_syl_start + 0.5),
                                    voiced_stop: 0.38,
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.22,
                                    ))
                                },
                            );
                            sink.push_knot(
                                t_end - 0.0025,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_aff { 0.997 } else { 0.985 },
                                    ),
                                    av: if is_unstressed { 0.34 } else { 0.58 },
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.42,
                                    ))
                                },
                            );
                        } else {
                            handoff_vowel_frac = 0.54;
                            onset_ah_carry = ah_level * 0.18 * cons_amp_mul;
                            sink.push_knot(
                                t_cl0 + 0.002,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1 * 0.88),
                                    bw2: Some(open_glot_bw2 * 0.90),
                                    ..KnotBuildProps::base(if has_prev_syl_in_phrase {
                                        blend_formants(prev_formants, locus_form, 0.24)
                                    } else {
                                        locus_form
                                    })
                                },
                            );
                            sink.push_knot(
                                t_cl0 + cl_dur * 0.52,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.012),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                t_rel - 0.002,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.025),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1),
                                    bw2: Some(open_glot_bw2),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.14,
                                    ))
                                },
                            );
                            sink.push_knot(
                                t_rel + fric_dur * 0.65,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.02),
                                    ah: ah_level * 0.55 * cons_amp_mul,
                                    rd: Some(1.44),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1),
                                    bw2: Some(open_glot_bw2),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.34,
                                    ))
                                },
                            );
                            sink.push_knot(
                                t_end - 0.0025,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.02),
                                    ah: ah_level * 0.48 * cons_amp_mul,
                                    rd: Some(1.30),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1 * 0.88),
                                    bw2: Some(open_glot_bw2 * 0.90),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        handoff_vowel_frac,
                                    ))
                                },
                            );
                        }

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel
                                + scale_cons_dur(if is_voiced { 0.007 } else { 0.0065 }, false),
                            kind: Some("burst".to_string()),
                            bp_low: Some(
                                (if is_voiced { 1750.0 } else { 2350.0 }) * cons_freq_scale,
                            ),
                            bp_high: Some(
                                (if is_voiced { 6200.0 } else { 7200.0 }) * cons_freq_scale,
                            ),
                            peak1: Some(
                                (if is_voiced { 2550.0 } else { 3650.0 }) * cons_freq_scale,
                            ),
                            peak2: Some(
                                (if is_voiced { 3950.0 } else { 5450.0 }) * cons_freq_scale,
                            ),
                            bw1: Some(450.0 * cons_freq_scale),
                            bw2: Some(720.0 * cons_freq_scale),
                            hp_stages: Some(2),
                            soft_lp_hz: Some(
                                (if is_voiced { 6600.0 } else { 7600.0 }) * cons_freq_scale,
                            ),
                            step_mix: Some(0.42),
                            burst_peak_mul: Some(if is_voiced { 1.85 } else { 2.05 }),
                            amp_rel: Some(
                                (if is_voiced { 0.38 } else { 0.52 })
                                    * (if is_unstressed { 0.85 } else { 1.0 })
                                    * (if is_voiced {
                                        1.0
                                    } else {
                                        sibilant_clarity_boost
                                    }),
                            ),
                            attack_ms: Some(0.45),
                            ..ConsonantDescriptor::default()
                        });
                        consonants.push(ConsonantDescriptor {
                            start: t_rel + scale_cons_dur(0.002, false),
                            end: (if is_voiced {
                                t_end
                            } else {
                                t_rel + fric_dur * 0.68
                            }) + 0.005,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_unasp".to_string()),
                            hold_frac: Some(0.62),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            zero_hz: Some(spec.zero_hz.unwrap_or(1560.0) * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: Some(spec.jet_low.unwrap_or(2400.0) * cons_freq_scale),
                            jet_shelf_db: Some(
                                spec.jet_shelf_db.unwrap_or(0.2)
                                    + if !is_voiced { 0.7 * fast_ratio } else { 0.0 },
                            ),
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: spec.hp_stages,
                            lp_stages: spec.lp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(7400.0) * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                spec.voice_mod.unwrap_or(0.84)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(
                                spec.fric_amp.unwrap_or(0.25)
                                    * (if is_unstressed { 0.80 } else { 1.0 })
                                    * (if is_voiced {
                                        1.0
                                    } else {
                                        sibilant_clarity_boost
                                    }),
                            ),
                            attack_ms: Some(1.5),
                            end_floor: Some(0.18),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_end]);
                        sink.add_event(t_rel, "除阻", format!("{} 破擦除阻", spec.ipa));
                        sink.add_event(t_end, "摩擦结束", format!("{} 摩擦结束", spec.ipa));
                        if !is_voiced {
                            sink.add_event(t_end, "浊音起振", format!("{} 浊音起振", spec.ipa));
                        }

                        let ph_start = if is_voiced { t_cl0 } else { t_rel };
                        sink.add_phone(
                            ph_start,
                            t_end,
                            spec.ipa,
                            if is_voiced {
                                "voiced_affricate"
                            } else {
                                "affricate_release"
                            },
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: if is_voiced {
                                    "浊闭塞声杠 → 龈后浊擦释放"
                                } else {
                                    "闭塞除阻 → 龈后强咝摩擦结束"
                                }
                                .to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(ph_start);
                        }
                        cursor = t_end;
                        prev_ended_voiced = is_voiced;
                        prev_ended_palatalized = false;
                        onset_f0_boost = if is_voiced {
                            if post_silence_aff {
                                0.996
                            } else {
                                0.985
                            }
                        } else {
                            1.024
                        };
                    }
                    EnglishConsonantKind::Fricative => {
                        let is_voiced = spec.voiced;
                        let prev_same_fric = c_idx == 0
                            && prev_tok
                                .filter(|tk| tk.is_syllable())
                                .and_then(|tk| tk.coda.last())
                                .map(|last_c| last_c == c_sym)
                                .unwrap_or(false);
                        let fric_dur_mul = if spec.sibilant && is_unstressed {
                            dur_mul.max(0.82)
                        } else if spec.ipa == "ð" && is_unstressed {
                            dur_mul.clamp(0.58, 0.72)
                        } else {
                            dur_mul
                        };
                        let fric_amp_scale = if spec.sibilant && is_unstressed {
                            cons_amp_mul.max(0.82)
                        } else {
                            cons_amp_mul
                        };
                        let min_fric_dur = if spec.ipa == "ð" && is_unstressed {
                            0.018
                        } else {
                            0.022
                        };
                        let fric_dur = scale_cons_dur(
                            spec.fric_sec.unwrap_or(0.088)
                                * fric_dur_mul
                                * if prev_same_fric { 0.68 } else { 1.0 },
                            is_voiceless_sib,
                        )
                        .max(min_fric_dur);

                        let t0 = cursor;
                        let t1 = t0 + fric_dur;
                        let bp = spec.bp.unwrap_or([1500.0, 8000.0]);
                        let peaks = spec.peaks.unwrap_or([3000.0, 6000.0]);
                        let bw = spec.bw.unwrap_or([1100.0, 1600.0]);
                        let post_silence_v_fric = is_voiced
                            && !prev_ended_voiced
                            && !has_prev_syl_in_phrase
                            && c_idx == 0;

                        let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                        let t_pre = (t0 - 0.004).max(0.002);
                        if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                            sink.push_knot(
                                t_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(1.16),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                        }

                        if is_voiced {
                            let v_av = if is_unstressed {
                                0.38
                            } else if spec.ipa == "ð" {
                                0.42
                            } else {
                                0.46
                            };
                            let v_stop_amt = if spec.ipa == "ð" { 0.26 } else { 0.36 };
                            sink.push_knot(
                                t0 + (fric_dur * 0.20).min(0.005),
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start
                                            * if post_silence_v_fric { 0.988 } else { 0.965 },
                                    ),
                                    av: v_av,
                                    ah: 0.018,
                                    rd: Some(base_rd + 0.06),
                                    tilt_db: Some(tilt_syl_start + 1.0),
                                    voiced_stop: v_stop_amt,
                                    bw1: Some(bw_base[0] + 50.0),
                                    bw2: Some(bw_base[1] + 60.0),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                t0 + fric_dur * 0.58,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start
                                            * if post_silence_v_fric { 0.994 } else { 0.974 },
                                    ),
                                    av: v_av * 1.08,
                                    ah: 0.018,
                                    rd: Some(base_rd + 0.05),
                                    tilt_db: Some(tilt_syl_start + 0.6),
                                    voiced_stop: v_stop_amt * 0.82,
                                    bw1: Some(bw_base[0] + 45.0),
                                    bw2: Some(bw_base[1] + 55.0),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.22,
                                    ))
                                },
                            );
                            sink.push_knot(
                                t1 - 0.0025,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start
                                            * if post_silence_v_fric { 0.998 } else { 0.986 },
                                    ),
                                    av: if is_unstressed {
                                        v_av * 1.18
                                    } else {
                                        v_av * 1.28
                                    },
                                    ah: 0.010,
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.38,
                                    ))
                                },
                            );
                        } else {
                            handoff_vowel_frac = 0.40;
                            onset_ah_carry =
                                spec.ah_release.unwrap_or(0.08) * 0.42 * fric_amp_scale;
                            sink.push_knot(
                                t0 + 0.004,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1 * 0.88),
                                    bw2: Some(open_glot_bw2 * 0.90),
                                    ..KnotBuildProps::base(if has_prev_syl_in_phrase {
                                        blend_formants(prev_formants, locus_form, 0.24)
                                    } else {
                                        blend_formants(locus_form, next_target_form, 0.06)
                                    })
                                },
                            );
                            let t_fric_mid1 = (t0 + fric_dur * 0.44).min(t1 - 0.009);
                            sink.push_knot(
                                t_fric_mid1,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.008),
                                    ah: spec.ah_release.unwrap_or(0.08) * 0.35 * fric_amp_scale,
                                    rd: Some(1.22),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1),
                                    bw2: Some(open_glot_bw2),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        0.18,
                                    ))
                                },
                            );
                            let t_fric_mid2 =
                                (t0 + fric_dur * 0.68).max(t1 - 0.016).min(t1 - 0.0055);
                            if t_fric_mid2 > t_fric_mid1 + 0.0015 {
                                sink.push_knot(
                                    t_fric_mid2,
                                    KnotBuildProps {
                                        f0: Some(f0_syl_start * 1.015),
                                        ah: spec.ah_release.unwrap_or(0.08) * 0.72 * fric_amp_scale,
                                        rd: Some(1.24),
                                        tilt_db: Some(tilt_syl_start),
                                        bw1: Some(open_glot_bw1),
                                        bw2: Some(open_glot_bw2),
                                        ..KnotBuildProps::base(blend_formants(
                                            locus_form,
                                            next_target_form,
                                            0.28,
                                        ))
                                    },
                                );
                            }
                            sink.push_knot(
                                t1 - 0.0022,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.02),
                                    ah: spec.ah_release.unwrap_or(0.08) * fric_amp_scale,
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start),
                                    bw1: Some(open_glot_bw1 * 0.88),
                                    bw2: Some(open_glot_bw2 * 0.90),
                                    ..KnotBuildProps::base(blend_formants(
                                        locus_form,
                                        next_target_form,
                                        handoff_vowel_frac,
                                    ))
                                },
                            );
                        }

                        let next_is_stop = c_idx + 1 < onset_len
                            && matches!(syl_onset[c_idx + 1].as_str(), "P" | "T" | "K");
                        let tail_overlap = if next_is_stop { 0.002 } else { 0.008 };

                        let attack_ms = if spec.ipa == "ð" {
                            10.0
                        } else if prev_ended_voiced || prev_same_fric {
                            (15.0 * sib_speed_mul).round().max(10.0)
                        } else {
                            (22.0 * sib_speed_mul).round().max(12.0)
                        };
                        let release_ms = if next_is_stop {
                            10.0
                        } else if spec.ipa == "ð" {
                            14.0
                        } else {
                            20.0
                        };

                        consonants.push(ConsonantDescriptor {
                            start: t0,
                            end: t1 + tail_overlap,
                            kind: Some("fricative".to_string()),
                            use_jet_model: Some(spec.sibilant),
                            manner: if spec.sibilant {
                                Some("fricative_sib".to_string())
                            } else {
                                None
                            },
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            zero_hz: spec.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: spec.w1,
                            w2: spec.w2,
                            jet_mix: spec.jet_mix,
                            jet_low: Some(spec.jet_low.unwrap_or(2200.0) * cons_freq_scale),
                            jet_shelf_db: spec.jet_shelf_db.map(|s| {
                                s + if is_voiceless_sib {
                                    0.8 * fast_ratio
                                } else {
                                    0.0
                                }
                            }),
                            ear_dip_db: spec.ear_dip_db,
                            hp_stages: spec.hp_stages,
                            lp_stages: spec.lp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(9000.0) * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                spec.voice_mod.unwrap_or(0.84)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(
                                spec.fric_amp.unwrap_or(0.08)
                                    * fric_amp_scale
                                    * if is_voiceless_sib {
                                        sibilant_clarity_boost
                                    } else {
                                        1.0
                                    },
                            ),
                            attack_ms: Some(attack_ms),
                            release_ms: Some(release_ms),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t0, t1]);
                        sink.add_event(t1, "摩擦结束", format!("{} 摩擦结束", spec.ipa));
                        if !is_voiced && !next_is_stop {
                            sink.add_event(t1, "浊音起振", format!("{} 浊音起振", spec.ipa));
                        }
                        sink.add_phone(
                            t0,
                            t1,
                            spec.ipa,
                            if is_voiced {
                                "voiced_fricative"
                            } else {
                                "fricative"
                            },
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: if is_voiced {
                                    "声带振动叠加调制擦音 → 进入元音"
                                } else {
                                    "湍流擦音起 → 擦音结束"
                                }
                                .to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = is_voiced;
                        prev_ended_palatalized = false;
                        onset_f0_boost = if is_voiced {
                            if post_silence_v_fric {
                                0.996
                            } else {
                                0.985
                            }
                        } else {
                            1.020
                        };
                    }
                    EnglishConsonantKind::GlottalFric => {
                        let h_dur_mul = if is_unstressed {
                            0.80
                        } else if syl.is_phrase_initial || is_word_ini_c {
                            1.0
                        } else {
                            dur_mul
                        };
                        let fric_dur =
                            scale_cons_dur(spec.fric_sec.unwrap_or(0.064) * h_dur_mul, false)
                                .max(0.020);
                        let t0 = cursor;
                        let t1 = t0 + fric_dur;
                        let ah_level =
                            spec.ah_level.unwrap_or(0.46) * if is_unstressed { 0.82 } else { 1.0 };
                        let intervocalic = prev_ended_voiced;
                        let h_start_form = if intervocalic {
                            blend_formants(prev_formants, next_target_form, 0.78)
                        } else {
                            next_target_form
                        };

                        let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                        let t_pre = (t0 - 0.004).max(0.002);
                        if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                            sink.push_knot(
                                t_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(1.16),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(h_start_form)
                                },
                            );
                        }

                        sink.push_knot(
                            t0 + (fric_dur * 0.18).min(0.005),
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 0.994),
                                av: if intervocalic { 0.18 } else { 0.0 },
                                ah: ah_level * 0.72,
                                rd: Some(if intervocalic { 1.36 } else { 1.28 }),
                                tilt_db: Some(tilt_syl_start + 1.2),
                                bw1: Some(open_glot_bw1),
                                bw2: Some(open_glot_bw2),
                                ..KnotBuildProps::base(h_start_form)
                            },
                        );
                        sink.push_knot(
                            t0 + fric_dur * 0.45,
                            KnotBuildProps {
                                f0: Some(f0_syl_start),
                                av: if intervocalic { 0.20 } else { 0.0 },
                                ah: ah_level,
                                rd: Some(if intervocalic { 1.32 } else { 1.24 }),
                                tilt_db: Some(tilt_syl_start + 0.8),
                                bw1: Some(open_glot_bw1),
                                bw2: Some(open_glot_bw2),
                                ..KnotBuildProps::base(blend_formants(
                                    h_start_form,
                                    next_target_form,
                                    0.65,
                                ))
                            },
                        );
                        let t_h_pre = (t0 + fric_dur * 0.68).max(t1 - 0.010);
                        if t_h_pre < t1 - 0.0035 {
                            sink.push_knot(
                                t_h_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.004),
                                    av: if intervocalic { 0.28 } else { 0.04 },
                                    ah: ah_level * 0.36,
                                    rd: Some(1.18),
                                    tilt_db: Some(tilt_syl_start + 0.3),
                                    bw1: Some(open_glot_bw1 * 0.90),
                                    bw2: Some(open_glot_bw2 * 0.92),
                                    ..KnotBuildProps::base(next_target_form)
                                },
                            );
                        }
                        sink.push_knot(
                            t1 - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * 1.006),
                                av: if intervocalic { 0.38 } else { 0.18 },
                                ah: ah_level * 0.08,
                                rd: Some(1.10),
                                tilt_db: Some(tilt_syl_start),
                                bw1: Some(open_glot_bw1 * 0.78),
                                bw2: Some(open_glot_bw2 * 0.80),
                                ..KnotBuildProps::base(next_target_form)
                            },
                        );

                        let h_bp_lo = clamp_f64(
                            next_target_form[1] * 0.52,
                            520.0 * cons_freq_scale,
                            1550.0 * cons_freq_scale,
                            520.0 * cons_freq_scale,
                        );
                        let h_bp_hi = clamp_f64(
                            next_target_form[3] * 1.25,
                            3600.0 * cons_freq_scale,
                            6200.0 * cons_freq_scale,
                            3600.0 * cons_freq_scale,
                        );
                        let h_att_rel = (14.0 * cons_speed_mul).round().max(8.0);
                        consonants.push(ConsonantDescriptor {
                            start: t0,
                            end: t1,
                            kind: Some("fricative".to_string()),
                            bp_low: Some(h_bp_lo),
                            bp_high: Some(h_bp_hi),
                            peak1: Some(clamp_f64(next_target_form[1], 750.0, 3300.0, 1500.0)),
                            peak2: Some(clamp_f64(next_target_form[2], 1650.0, 4200.0, 2500.0)),
                            bw1: Some(580.0 * cons_freq_scale),
                            bw2: Some(920.0 * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(5800.0 * cons_freq_scale),
                            amp_rel: Some(
                                spec.fric_amp.unwrap_or(0.046)
                                    * if is_unstressed { 0.80 } else { 1.0 },
                            ),
                            attack_ms: Some(h_att_rel),
                            release_ms: Some(h_att_rel),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t0, t1]);
                        sink.add_event(t1, "摩擦结束", "h 气息擦音结束".to_string());
                        sink.add_event(t1, "浊音起振", "h 转入元音起振".to_string());
                        sink.add_phone(
                            t0,
                            t1,
                            "h",
                            "fricative",
                            Some(TargetGuideSegment {
                                label: "h".to_string(),
                                pinyin_part: "h".to_string(),
                                role: "onset".to_string(),
                                hint: "声道预置后续元音 F1–F4 气声过渡 → 平滑起振".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = false;
                        prev_ended_palatalized = false;
                        breathy_vowel_onset_from_h = true;
                        onset_f0_boost = 1.008;
                    }
                    EnglishConsonantKind::Nasal => {
                        let hold_dur =
                            scale_cons_dur(spec.hold_sec.unwrap_or(0.074) * dur_mul, false)
                                .max(0.018);
                        let t0 = cursor;
                        let t1 = t0 + hold_dur;
                        let nz = (if is_male {
                            spec.nas_zero_m
                        } else {
                            spec.nas_zero_f
                        })
                        .unwrap_or(1310.0)
                            * inv_vt
                            * profile_cons_mul;
                        let av_scale = if is_unstressed { 0.74 } else { 1.0 };
                        let hold_av = spec.hold_av.unwrap_or(0.82);
                        let w_nas = spec.w_nas.unwrap_or(0.90);
                        let soft_attack = !prev_ended_voiced;
                        let post_silence_son =
                            !prev_ended_voiced && !has_prev_syl_in_phrase && c_idx == 0;

                        let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                        let t_pre = (t0 - 0.004).max(0.002);
                        if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                            sink.push_knot(
                                t_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(1.16),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                        }

                        sink.push_knot(
                            t0 + (hold_dur * 0.16).min(if soft_attack { 0.004 } else { 0.004 }),
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_son { 0.995 } else { 0.975 },
                                ),
                                av: hold_av * av_scale * if soft_attack { 0.82 } else { 0.94 },
                                rd: Some(base_rd + if soft_attack { 0.12 } else { 0.09 }),
                                tilt_db: Some(tilt_syl_start + 0.6),
                                w_nas,
                                nas_zero_hz: Some(nz),
                                nas_pole_hz: Some(265.0),
                                nas_zero_direct: Some(true),
                                bw1: Some(120.0 * profile.bw_scale[0]),
                                bw2: Some(255.0 * profile.bw_scale[1]),
                                bw3: Some(335.0 * profile.bw_scale[2]),
                                ..KnotBuildProps::base(if has_prev_syl_in_phrase {
                                    blend_formants(prev_formants, locus_form, 0.72)
                                } else {
                                    locus_form
                                })
                            },
                        );
                        sink.push_knot(
                            t0 + hold_dur * 0.50,
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_son { 0.998 } else { 0.985 },
                                ),
                                av: hold_av * av_scale,
                                rd: Some(base_rd + 0.10),
                                tilt_db: Some(tilt_syl_start + 0.5),
                                w_nas,
                                nas_zero_hz: Some(nz),
                                nas_pole_hz: Some(265.0),
                                nas_zero_direct: Some(true),
                                bw1: Some(120.0 * profile.bw_scale[0]),
                                bw2: Some(255.0 * profile.bw_scale[1]),
                                bw3: Some(335.0 * profile.bw_scale[2]),
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t1 - 0.0025,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * if post_silence_son { 1.0 } else { 0.995 }),
                                av: hold_av * av_scale * 0.96,
                                rd: Some(base_rd + 0.08),
                                tilt_db: Some(tilt_syl_start),
                                w_nas,
                                nas_zero_hz: Some(nz),
                                nas_pole_hz: Some(265.0),
                                nas_zero_direct: Some(true),
                                bw1: Some(118.0 * profile.bw_scale[0]),
                                bw2: Some(245.0 * profile.bw_scale[1]),
                                bw3: Some(325.0 * profile.bw_scale[2]),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.10,
                                ))
                            },
                        );

                        landmarks.push(t1);
                        sink.add_event(t1, "浊音起振", format!("{} 鼻音释放进入元音", spec.ipa));
                        sink.add_phone(
                            t0,
                            t1,
                            spec.ipa,
                            "sonorant_initial",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: "鼻腔低频共振杠 → 口腔打开进入元音".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = true;
                        prev_ended_palatalized = false;
                    }
                    EnglishConsonantKind::LateralClear | EnglishConsonantKind::LateralDark => {
                        let hold_dur =
                            scale_cons_dur(spec.hold_sec.unwrap_or(0.068) * dur_mul, false)
                                .max(0.018);
                        let t0 = cursor;
                        let t1 = t0 + hold_dur;
                        let av_scale = if is_unstressed { 0.75 } else { 1.0 };
                        let hold_av = spec.hold_av.unwrap_or(0.62);
                        let w_lat = spec.w_lat.unwrap_or(0.84);
                        let soft_attack = !prev_ended_voiced;
                        let post_silence_lat =
                            !prev_ended_voiced && !has_prev_syl_in_phrase && c_idx == 0;

                        let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                        let t_pre = (t0 - 0.004).max(0.002);
                        if !prev_ended_voiced && !has_prev_syl_in_phrase && t_pre > last_t + 0.002 {
                            sink.push_knot(
                                t_pre,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    rd: Some(1.16),
                                    tilt_db: Some(tilt_syl_start),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                        }

                        let after_asp_stop = c_idx > 0
                            && is_aspirated_onset_stop_ext(
                                &syl_onset[c_idx - 1],
                                c_idx - 1,
                                syl_onset,
                                syl_stress,
                                syl_onset_force_asp.get(c_idx - 1).copied().unwrap_or(false),
                                syl_word_initial && c_idx == 1,
                            );
                        if after_asp_stop {
                            // Post-aspirated-stop lateral devoicing (`play/clean/please`)
                            let dev_end = t0 + hold_dur * 0.46;
                            sink.push_knot(
                                t0 + (hold_dur * 0.16).min(0.005),
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.01),
                                    av: 0.06,
                                    ah: 0.42,
                                    breathy_ah: Some(0.32),
                                    rd: Some(1.36),
                                    tilt_db: Some(tilt_syl_start + 0.8),
                                    w_lat,
                                    bw1: Some(open_glot_bw1),
                                    bw2: Some(open_glot_bw2),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                dev_end,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    av: hold_av * av_scale * 0.72,
                                    ah: 0.14,
                                    breathy_ah: Some(0.10),
                                    rd: Some(spec.onset_rd + 0.08),
                                    tilt_db: Some(tilt_syl_start + 0.3),
                                    w_lat,
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            consonants.push(ConsonantDescriptor {
                                start: t0,
                                end: dev_end + 0.004,
                                kind: Some("fricative".to_string()),
                                bp_low: Some(1200.0 * cons_freq_scale),
                                bp_high: Some(5400.0 * cons_freq_scale),
                                peak1: Some(locus_form[1].clamp(1200.0, 2600.0)),
                                peak2: Some(locus_form[2].clamp(2200.0, 3800.0)),
                                bw1: Some(520.0 * cons_freq_scale),
                                bw2: Some(860.0 * cons_freq_scale),
                                hp_stages: Some(1),
                                soft_lp_hz: Some(5800.0 * cons_freq_scale),
                                amp_rel: Some(0.045 * cons_amp_mul),
                                attack_ms: Some(4.0),
                                release_ms: Some(8.0),
                                ..ConsonantDescriptor::default()
                            });
                        } else {
                            sink.push_knot(
                                t0 + (hold_dur * 0.22).min(0.006),
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_lat { 0.995 } else { 0.98 },
                                    ),
                                    av: hold_av * av_scale * if soft_attack { 0.44 } else { 0.92 },
                                    rd: Some(spec.onset_rd + if soft_attack { 0.10 } else { 0.0 }),
                                    tilt_db: Some(tilt_syl_start + 0.5),
                                    w_lat,
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            sink.push_knot(
                                t0 + hold_dur * 0.52,
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_lat { 0.998 } else { 0.99 },
                                    ),
                                    av: hold_av * av_scale,
                                    rd: Some(spec.onset_rd),
                                    tilt_db: Some(tilt_syl_start + 0.3),
                                    w_lat,
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                        }
                        sink.push_knot(
                            t1 - 0.003,
                            KnotBuildProps {
                                f0: Some(f0_syl_start * if post_silence_lat { 1.0 } else { 0.996 }),
                                av: hold_av * av_scale * 1.04,
                                rd: Some(spec.onset_rd - 0.03),
                                tilt_db: Some(tilt_syl_start),
                                w_lat,
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.16,
                                ))
                            },
                        );

                        landmarks.push(t1);
                        sink.add_event(t1, "浊音起振", format!("{} 边音释放", spec.ipa));
                        sink.add_phone(
                            t0,
                            t1,
                            spec.ipa,
                            "sonorant_initial",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: "舌侧边音共振杠 → 舌尖利落释放".to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = true;
                        prev_ended_palatalized = false;
                    }
                    EnglishConsonantKind::ApproximantR | EnglishConsonantKind::Glide => {
                        let from_palatal_release =
                            c_sym == "Y" && c_idx == 0 && prev_ended_palatalized;
                        let prev_ended_with_r = c_sym == "R"
                            && c_idx == 0
                            && prev_ended_voiced
                            && prev_tok
                                .filter(|tk| tk.is_syllable())
                                .and_then(|tk| tk.coda.last())
                                .map(|s| s == "R")
                                .unwrap_or(false);
                        let hold_dur = scale_cons_dur(
                            spec.hold_sec.unwrap_or(0.062)
                                * dur_mul
                                * if from_palatal_release {
                                    0.72
                                } else if prev_ended_with_r {
                                    0.76
                                } else {
                                    1.0
                                },
                            false,
                        )
                        .max(0.016);

                        let t0 = cursor;
                        let t1 = t0 + hold_dur;
                        let av_scale = if is_unstressed { 0.76 } else { 1.0 };
                        let hold_av = spec.hold_av.unwrap_or(0.68);
                        let soft_attack = !prev_ended_voiced && !from_palatal_release;
                        let post_silence_app = !prev_ended_voiced
                            && !has_prev_syl_in_phrase
                            && c_idx == 0
                            && !from_palatal_release;

                        if !from_palatal_release {
                            let last_t = sink.knots.last().map(|k| k.t).unwrap_or(-1.0);
                            let t_pre = (t0 - 0.004).max(0.002);
                            if !prev_ended_voiced
                                && !has_prev_syl_in_phrase
                                && t_pre > last_t + 0.002
                            {
                                sink.push_knot(
                                    t_pre,
                                    KnotBuildProps {
                                        f0: Some(f0_syl_start),
                                        rd: Some(1.16),
                                        tilt_db: Some(tilt_syl_start),
                                        ..KnotBuildProps::base(locus_form)
                                    },
                                );
                            }
                        }

                        let init_form = if from_palatal_release {
                            blend_formants(palatal_locus_form, locus_form, 0.72)
                        } else if has_prev_syl_in_phrase || c_idx > 0 {
                            blend_formants(prev_formants, locus_form, 0.30)
                        } else {
                            locus_form
                        };

                        let after_asp_stop = c_idx > 0
                            && is_aspirated_onset_stop_ext(
                                &syl_onset[c_idx - 1],
                                c_idx - 1,
                                syl_onset,
                                syl_stress,
                                syl_onset_force_asp.get(c_idx - 1).copied().unwrap_or(false),
                                syl_word_initial && c_idx == 1,
                            );
                        if after_asp_stop {
                            // Post-aspirated-stop rhotic/glide devoicing (`pray/cry/tree/twin/quick/pure`)
                            let dev_end = t0 + hold_dur * 0.48;
                            sink.push_knot(
                                t0 + (hold_dur * 0.16).min(0.005),
                                KnotBuildProps {
                                    f0: Some(f0_syl_start * 1.012),
                                    av: 0.08,
                                    ah: 0.46,
                                    breathy_ah: Some(0.34),
                                    rd: Some(1.38),
                                    tilt_db: Some(tilt_syl_start + 0.8),
                                    bw1: Some(open_glot_bw1),
                                    bw2: Some(open_glot_bw2),
                                    ..KnotBuildProps::base(init_form)
                                },
                            );
                            sink.push_knot(
                                dev_end,
                                KnotBuildProps {
                                    f0: Some(f0_syl_start),
                                    av: hold_av * av_scale * 0.72,
                                    ah: 0.14,
                                    breathy_ah: Some(0.10),
                                    rd: Some(spec.onset_rd + 0.08),
                                    tilt_db: Some(tilt_syl_start + 0.3),
                                    ..KnotBuildProps::base(locus_form)
                                },
                            );
                            consonants.push(ConsonantDescriptor {
                                start: t0,
                                end: dev_end + 0.004,
                                kind: Some("fricative".to_string()),
                                bp_low: Some(1050.0 * cons_freq_scale),
                                bp_high: Some(5200.0 * cons_freq_scale),
                                peak1: Some(locus_form[1].clamp(900.0, 2600.0)),
                                peak2: Some(locus_form[2].clamp(1500.0, 3600.0)),
                                bw1: Some(540.0 * cons_freq_scale),
                                bw2: Some(880.0 * cons_freq_scale),
                                hp_stages: Some(1),
                                soft_lp_hz: Some(5600.0 * cons_freq_scale),
                                amp_rel: Some(0.052 * cons_amp_mul),
                                attack_ms: Some(4.0),
                                release_ms: Some(8.0),
                                ..ConsonantDescriptor::default()
                            });
                        } else {
                            sink.push_knot(
                                t0 + (hold_dur * 0.22).min(0.006),
                                KnotBuildProps {
                                    f0: Some(
                                        f0_syl_start * if post_silence_app { 0.995 } else { 0.98 },
                                    ),
                                    av: hold_av
                                        * av_scale
                                        * if soft_attack {
                                            0.38
                                        } else if from_palatal_release {
                                            0.68
                                        } else {
                                            0.86
                                        },
                                    ah: if from_palatal_release {
                                        0.04
                                    } else if spec.kind == EnglishConsonantKind::ApproximantR {
                                        0.012
                                    } else {
                                        0.0
                                    },
                                    rd: Some(spec.onset_rd + if soft_attack { 0.12 } else { 0.0 }),
                                    tilt_db: Some(tilt_syl_start + 0.4),
                                    ..KnotBuildProps::base(init_form)
                                },
                            );
                        }
                        sink.push_knot(
                            t0 + hold_dur * 0.52,
                            KnotBuildProps {
                                f0: Some(
                                    f0_syl_start * if post_silence_app { 0.998 } else { 0.99 },
                                ),
                                av: hold_av * av_scale,
                                ah: if spec.kind == EnglishConsonantKind::ApproximantR {
                                    0.010
                                } else {
                                    0.0
                                },
                                rd: Some(spec.onset_rd - 0.02),
                                tilt_db: Some(tilt_syl_start + 0.2),
                                ..KnotBuildProps::base(locus_form)
                            },
                        );
                        sink.push_knot(
                            t1 - 0.003,
                            KnotBuildProps {
                                f0: Some(f0_syl_start),
                                av: hold_av * av_scale * 1.06,
                                rd: Some(base_rd + 0.02),
                                tilt_db: Some(tilt_syl_start),
                                ..KnotBuildProps::base(blend_formants(
                                    locus_form,
                                    next_target_form,
                                    0.32,
                                ))
                            },
                        );

                        sink.add_event(t1, "浊音起振", format!("{} 滑音过渡", spec.ipa));
                        sink.add_phone(
                            t0,
                            t1,
                            spec.ipa,
                            "sonorant_initial",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "onset".to_string(),
                                hint: if spec.kind == EnglishConsonantKind::ApproximantR {
                                    "F3 深度下探近音 → 平滑上滑进入元音"
                                } else {
                                    "半元音滑音起 → 平滑进入元音核"
                                }
                                .to_string(),
                            }),
                        );

                        if t_syl_start.is_none() {
                            t_syl_start = Some(t0);
                        }
                        cursor = t1;
                        prev_ended_voiced = true;
                        prev_ended_palatalized = false;
                    }
                }

                prev_formants = sink
                    .knots
                    .last()
                    .map(|k| [k.f1.unwrap(), k.f2.unwrap(), k.f3.unwrap(), k.f4.unwrap()])
                    .unwrap_or(locus_form);
                last_onset_spec = Some(spec);
                last_onset_locus = locus_form;
            }
        }

        // B. Vowel Nucleus / Diphthong / Schwa Reduction Trajectory
        let t_vowel_start = cursor;
        let t_vowel_end = t_vowel_start + vowel_dur;

        let base_diph_c0 = if vdef.diphthong {
            if is_underlying_voiceless_coda {
                0.20
            } else {
                0.22
            }
        } else {
            0.24
        };
        let base_diph_c1 = if vdef.diphthong {
            if is_underlying_voiceless_coda {
                0.70
            } else {
                0.76
            }
        } else {
            0.78
        };
        let diph_c0 = if vdef.diphthong && fast_ratio > 0.0 {
            base_diph_c0 * (1.0 - 0.20 * fast_ratio)
        } else {
            base_diph_c0
        };
        let diph_c1 = if vdef.diphthong && fast_ratio > 0.0 {
            base_diph_c1 + (0.84 - base_diph_c1) * 0.42 * fast_ratio
        } else {
            base_diph_c1
        };

        let sample_core_vowel_formants = |u_frac: f64| -> FormantQuad {
            let mut base_f = if vdef.segs.len() == 1 {
                raw_first_v_form
            } else if u_frac <= diph_c0 {
                raw_first_v_form
            } else if u_frac >= diph_c1 {
                raw_last_v_form
            } else {
                let gu = (u_frac - diph_c0) / (diph_c1 - diph_c0);
                let w = 0.5 - 0.5 * (PI * gu).cos();
                blend_formants(raw_first_v_form, raw_last_v_form, w)
            };
            if centralize_w > 0.01 {
                base_f = blend_formants(base_f, schwa_neutral_form, centralize_w);
            }
            base_f
        };

        let first_coda_will_be_unreleased_stop = !syl_coda.is_empty()
            && coda_specs[0].kind == EnglishConsonantKind::StopUnasp
            && (syl_coda.len() > 1
                || (has_next_in_phrase
                    && !next_onset.is_empty()
                    && !(syl_coda[0] == "T" && next_onset[0] == "Y")
                    && next_onset[0] != "HH"));

        let mut antic_form: Option<FormantQuad> = None;
        let mut antic_weight = 0.26;
        let mut antic_span = (vowel_dur * 0.30).min(scale_cons_dur(0.038, false));
        let mut rhotic_f3_target: Option<f64> = None;
        let mut rhotic_f3_span = 0.0_f64;

        if !syl_coda.is_empty() {
            let first_coda_spec = coda_specs[0];
            if first_coda_spec.kind == EnglishConsonantKind::ApproximantR {
                let r_coda_base = get_vowel_formants("R_CODA", false);
                // Keep F2 high-front on /ɪɹ, iɹ/ (`clearly/here/near`) so it never drops into [ɛɹ]
                let f2_r_blend = if is_high_front_pre_r {
                    0.42 * r_coda_base[1] + 0.58 * last_v_form[1]
                } else {
                    0.76 * r_coda_base[1] + 0.24 * last_v_form[1]
                };
                antic_form = Some([
                    if is_high_front_pre_r {
                        0.40 * r_coda_base[0] + 0.60 * last_v_form[0]
                    } else {
                        r_coda_base[0]
                    },
                    f2_r_blend,
                    r_coda_base[2],
                    r_coda_base[3],
                ]);
                // Earlier pre-R F3 rhotacization anticipation across `/ɑɹ, ɔɹ, ɛɹ, ɪɹ/`
                rhotic_f3_target = Some(r_coda_base[2]);
                rhotic_f3_span = if is_aux_are {
                    (vowel_dur * 0.42).min(scale_cons_dur(0.032, false))
                } else {
                    (vowel_dur * 0.64).min(scale_cons_dur(0.155, false))
                };
            } else {
                antic_form = Some(get_spec_locus(first_coda_spec, last_v_form));
            }

            if first_coda_spec.kind == EnglishConsonantKind::LateralDark {
                antic_weight = if is_rhotic_to_lateral_syllable {
                    0.48
                } else {
                    0.66
                };
                antic_span = if is_rhotic_to_lateral_syllable {
                    (vowel_dur * 0.26).min(scale_cons_dur(0.036, false))
                } else {
                    (vowel_dur * 0.40).min(scale_cons_dur(0.062, false))
                };
            } else if first_coda_spec.kind == EnglishConsonantKind::ApproximantR {
                antic_weight = if is_aux_are { 0.48 } else { 0.56 };
                antic_span = if is_aux_are {
                    (vowel_dur * 0.34).min(scale_cons_dur(0.022, false))
                } else {
                    (vowel_dur * 0.38).min(scale_cons_dur(0.052, false))
                };
            } else if first_coda_spec.velar_nasal {
                antic_weight = 0.54;
                antic_span = (vowel_dur * 0.40).min(scale_cons_dur(0.050, false));
            } else if first_coda_spec.kind == EnglishConsonantKind::Nasal {
                antic_weight = if vdef.diphthong { 0.28 } else { 0.40 };
                antic_span = (vowel_dur * 0.34).min(scale_cons_dur(0.044, false));
            } else if first_coda_will_be_unreleased_stop {
                antic_weight = if vdef.diphthong { 0.34 } else { 0.56 };
                antic_span = (vowel_dur * 0.36).min(scale_cons_dur(0.046, false));
            } else {
                antic_weight = if vdef.diphthong { 0.16 } else { 0.32 };
                antic_span = if vdef.diphthong {
                    (vowel_dur * 0.20).min(scale_cons_dur(0.024, false))
                } else {
                    (vowel_dur * 0.30).min(scale_cons_dur(0.036, false))
                };
            }
        } else if has_next_in_phrase && !next_onset.is_empty() {
            let next_c0_key = resolve_onset_spec_key(
                &next_onset[0],
                0,
                next_onset,
                next_stress,
                false,
                next_word_initial,
            );
            antic_form = Some(get_spec_locus(
                english_consonant_spec(next_c0_key).unwrap(),
                last_v_form,
            ));
            antic_weight = if protect_front_between_glides {
                0.10
            } else if vdef.diphthong {
                0.16
            } else {
                0.22
            };
            antic_span = if protect_front_between_glides {
                (vowel_dur * 0.16).min(scale_cons_dur(0.016, false))
            } else {
                (vowel_dur * 0.24).min(scale_cons_dur(0.030, false))
            };
        }

        let fast_plateau_protect = protect_front_between_glides || is_rhotic_to_lateral_syllable;
        let onset_trans_dur = if let Some(los) = last_onset_spec {
            (vowel_dur
                * if fast_plateau_protect {
                    0.24
                } else if vdef.diphthong {
                    0.32
                } else {
                    0.42
                })
            .min(scale_cons_dur(
                los.trans_sec.unwrap_or(0.038) * if fast_plateau_protect { 0.62 } else { 1.0 },
                false,
            ))
        } else {
            0.0
        };
        let onset_locus_w = if handoff_vowel_frac > 0.01 {
            clamp_f64(1.0 - handoff_vowel_frac, 0.10, 0.74, 0.60)
        } else if let Some(los) = last_onset_spec {
            los.locus_weight.unwrap_or(0.60)
        } else {
            0.0
        };

        let link_trans_dur = if linked_from_voiced || linked_from_coda {
            (vowel_dur * 0.34).min(scale_cons_dur(0.022, false))
        } else {
            0.0
        };

        let vowel_entry_prev_formants = prev_formants;
        let sample_full_vowel_formants_at = |t: f64| -> FormantQuad {
            let u_frac = clamp_f64((t - t_vowel_start) / vowel_dur.max(1e-4), 0.0, 1.0, 0.0);
            let mut f = sample_core_vowel_formants(u_frac);

            let dt_on = t - t_vowel_start;
            if onset_trans_dur > 0.004 && dt_on < onset_trans_dur && onset_locus_w > 0.01 {
                let u = clamp_f64(dt_on / onset_trans_dur, 0.0, 1.0, 0.0);
                let w_f1 = onset_locus_w * (1.0 - u).powf(1.75);
                let w_f23 = onset_locus_w * (1.0 - u).powf(1.35);
                f = [
                    f[0] * (1.0 - w_f1) + last_onset_locus[0] * w_f1,
                    f[1] * (1.0 - w_f23) + last_onset_locus[1] * w_f23,
                    f[2] * (1.0 - w_f23) + last_onset_locus[2] * w_f23,
                    f[3] * (1.0 - w_f23) + last_onset_locus[3] * w_f23,
                ];
            } else if link_trans_dur > 0.004 && dt_on < link_trans_dur {
                let u = clamp_f64(dt_on / link_trans_dur, 0.0, 1.0, 0.0);
                let w_link = 0.62 * (0.5 + 0.5 * (PI * u).cos());
                f = blend_formants(f, vowel_entry_prev_formants, w_link);
            }

            let dt_end = t_vowel_end - t;
            if let Some(af) = antic_form {
                if antic_span > 0.004 && dt_end < antic_span {
                    let u = 1.0 - clamp_f64(dt_end / antic_span, 0.0, 1.0, 0.0);
                    let w_a = antic_weight * (0.5 - 0.5 * (PI * u).cos());
                    f = blend_formants(f, af, w_a);
                }
            }
            if let Some(r_f3) = rhotic_f3_target {
                if rhotic_f3_span > 0.004 && dt_end < rhotic_f3_span {
                    let u_r = 1.0 - clamp_f64(dt_end / rhotic_f3_span, 0.0, 1.0, 0.0);
                    let w_r = 0.68 * (0.5 - 0.5 * (PI * u_r).cos());
                    let target_f3 = f[2] * (1.0 - w_r) + r_f3 * w_r;
                    f[2] = f[2].min(target_f3);
                }
            }
            f
        };

        let mut est_sonorant_coda_dur = 0.0;
        for csp in &coda_specs {
            if csp.sonorant {
                est_sonorant_coda_dur += scale_cons_dur(
                    csp.hold_sec.unwrap_or(0.075)
                        * if has_voiceless_coda_obstruent {
                            0.78
                        } else {
                            0.98
                        },
                    false,
                );
            } else {
                break;
            }
        }
        let total_voiced_rhyme = vowel_dur + est_sonorant_coda_dur;

        let subg_syl_mid = eval_english_subglottal_arch(syl, 0.45);
        let raw_av_peak = if is_primary {
            if is_non_final_stressed_are {
                0.86
            } else if syl.is_nuclear {
                1.02
            } else {
                0.98
            }
        } else if syl_stress == 2 {
            if is_aux_are {
                if syl.is_phrase_initial {
                    0.78
                } else {
                    0.74
                }
            } else {
                0.79
            }
        } else if is_aux_are {
            0.66
        } else if vdef.reduced {
            if syl.is_phrase_final {
                0.56
            } else {
                0.52
            }
        } else if syl.is_phrase_final {
            0.61
        } else {
            0.57
        };
        let av_peak = clamp_f64(raw_av_peak * subg_syl_mid.gain_mul, 0.44, 1.08, 0.60);

        let onset_was_nasal = last_onset_spec
            .map(|sp| sp.kind == EnglishConsonantKind::Nasal)
            .unwrap_or(false);
        let first_coda_is_nasal = coda_specs
            .first()
            .map(|sp| sp.kind == EnglishConsonantKind::Nasal)
            .unwrap_or(false);
        let first_coda_is_voiceless_stop = !will_flap_final_t
            && coda_specs
                .first()
                .map(|sp| {
                    sp.kind == EnglishConsonantKind::StopUnasp
                        || sp.kind == EnglishConsonantKind::AffricateVoiceless
                })
                .unwrap_or(false);

        let next_onset_will_glottal_t = has_next_in_phrase
            && next_onset.len() == 1
            && next_onset[0] == "T"
            && next_stress == 0
            && !next_word_initial
            && !next_tok
                .and_then(|tk| tk.onset_force_asp.first().copied())
                .unwrap_or(false)
            && next_tok
                .map(|tk| {
                    matches!(tk.nucleus.as_str(), "AX" | "IH" | "IX")
                        && tk.coda.first().map(String::as_str) == Some("N")
                })
                .unwrap_or(false)
            && (syl_coda.is_empty()
                || (syl_coda.len() == 1 && matches!(syl_coda[0].as_str(), "R" | "N")));

        let next_onset_will_flap = !next_onset_will_glottal_t
            && has_next_in_phrase
            && next_onset.len() == 1
            && (next_onset[0] == "T" || next_onset[0] == "D")
            && next_stress == 0
            && !next_word_initial
            && !next_tok
                .and_then(|tk| tk.onset_force_asp.first().copied())
                .unwrap_or(false)
            && (syl_coda.is_empty() || (syl_coda.len() == 1 && syl_coda[0] == "R"));

        let next_onset_is_voiceless = if next_onset_will_flap || next_onset_will_glottal_t {
            false
        } else if has_next_in_phrase && !next_onset.is_empty() {
            let n_key = resolve_onset_spec_key(
                &next_onset[0],
                0,
                next_onset,
                next_stress,
                false,
                next_word_initial,
            );
            !english_consonant_spec(n_key).unwrap().voiced
        } else {
            false
        };

        let vowel_needs_clean_mute_end = (!has_any_coda
            && (!has_next_in_phrase || next_onset_is_voiceless))
            || first_coda_is_voiceless_stop
            || (!will_flap_final_t
                && coda_specs
                    .first()
                    .map(|sp| sp.obstruent && !sp.voiced)
                    .unwrap_or(false));

        let num_v_knots = 8usize;
        for k in 0..=num_v_knots {
            let frac = (k as f64) / (num_v_knots as f64);
            let t_k = t_vowel_start + frac * vowel_dur;
            let u_rhyme = clamp_f64(
                (t_k - t_vowel_start) / total_voiced_rhyme.max(1e-4),
                0.0,
                1.0,
                0.0,
            );
            let pc = eval_english_pitch_contour(syl, u_rhyme, prev_end_st);
            let subg_k = eval_english_subglottal_arch(syl, u_rhyme);
            let inst_subg_ratio = if subg_syl_mid.gain_mul > 1e-4 {
                subg_k.gain_mul / subg_syl_mid.gain_mul
            } else {
                1.0
            };
            let tilt_k = pc.tilt_db;

            let dt_on = t_k - t_vowel_start;
            let f0_perturb = if dt_on < 0.028 {
                1.0 + (onset_f0_boost - 1.0) * (1.0 - dt_on / 0.028)
            } else {
                1.0
            };
            let f0_k = f0_from_st(pc.st) * f0_perturb;

            let carry_nas = if onset_was_nasal && dt_on < 0.028 {
                0.62 * (1.0 - dt_on / 0.028).powf(1.35)
            } else if carry_over_nasal_link && dt_on < 0.028 {
                0.50 * (1.0 - dt_on / 0.028).powf(1.35)
            } else {
                0.0
            };
            let pre_nas = if first_coda_is_nasal && frac > 0.58 {
                0.46 * ((frac - 0.58) / 0.42).powf(1.2)
            } else {
                0.0
            };
            let w_nas_k = carry_nas.max(pre_nas);
            let nas_z = if first_coda_is_nasal && pre_nas >= carry_nas {
                (if is_male {
                    coda_specs[0].nas_zero_m
                } else {
                    coda_specs[0].nas_zero_f
                })
                .unwrap_or(1310.0)
                    * inv_vt
                    * profile_cons_mul
            } else if let Some(los) = last_onset_spec.filter(|_| onset_was_nasal) {
                (if is_male {
                    los.nas_zero_m
                } else {
                    los.nas_zero_f
                })
                .unwrap_or(1310.0)
                    * inv_vt
                    * profile_cons_mul
            } else if carry_over_nasal_link && carry_nas > 0.0 {
                carry_over_nasal_zero
            } else {
                default_nas_zero
            };

            let rise = if onset_len == 0 && !prev_ended_voiced {
                1.0 - 0.28 * (-frac / 0.11).exp()
            } else if hiatus_vowel_link {
                1.0 - 0.22 * (-frac / 0.12).exp()
            } else {
                1.0 - (if prev_ended_voiced { 0.14 } else { 0.22 }) * (-frac / 0.12).exp()
            };
            let relax = if frac > 0.42 {
                1.0 - (if has_any_coda { 0.08 } else { 0.18 }) * ((frac - 0.42) / 0.58).powf(1.35)
            } else {
                1.0
            };
            let mut av_k = av_peak * inst_subg_ratio * rise * relax;
            let mut ah_k = if breathy_vowel_onset_from_h && dt_on < 0.009 {
                0.06 * (1.0 - dt_on / 0.009).powf(1.5)
            } else if k == 0 && onset_ah_carry > 0.0 {
                onset_ah_carry
            } else {
                0.0
            };

            if k == 0 {
                av_k = if breathy_vowel_onset_from_h {
                    av_peak * 0.68
                } else if hiatus_vowel_link {
                    av_peak * 0.70
                } else if linked_from_coda && prev_ended_voiced && prev_end_av > 0.2 {
                    clamp_f64(
                        0.42 * prev_end_av + 0.58 * (av_peak * 0.80),
                        0.36,
                        0.88,
                        0.60,
                    )
                } else if prev_ended_voiced {
                    av_peak * 0.80
                } else if onset_len == 0 {
                    av_peak * 0.38
                } else {
                    av_peak * db_to_lin(-10.5)
                };
            } else if k == num_v_knots && vowel_needs_clean_mute_end {
                let taper_dt = (vowel_dur * 0.16).min(if first_coda_is_voiceless_stop {
                    0.013
                } else {
                    0.020
                });
                let t_taper = t_k - taper_dt;
                let last_pushed_t = sink.knots.last().map(|kn| kn.t).unwrap_or(0.0);
                if t_taper > last_pushed_t + 0.0012 {
                    sink.push_knot(
                        t_taper,
                        KnotBuildProps {
                            f0: Some(f0_k),
                            av: av_peak
                                * if first_coda_is_voiceless_stop {
                                    0.54
                                } else {
                                    0.46
                                },
                            rd: Some(
                                base_rd
                                    + pc.rd_mod
                                    + if first_coda_is_voiceless_stop {
                                        0.03
                                    } else {
                                        0.07
                                    },
                            ),
                            tilt_db: Some(tilt_k),
                            w_nas: w_nas_k,
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: true,
                            ..KnotBuildProps::base(sample_full_vowel_formants_at(t_taper))
                        },
                    );
                }
                av_k = 0.0;
                ah_k = 0.0;
            }

            let f0_effort_rd = -0.05 * (pc.st / 3.0);
            let h_breath_rd = if breathy_vowel_onset_from_h && dt_on < 0.010 {
                0.06 * (1.0 - dt_on / 0.010)
            } else if k == 0 && !prev_ended_voiced && onset_len > 0 {
                0.11
            } else {
                0.0
            };
            let rd_k = base_rd
                + pc.rd_mod
                + subg_k.rd_delta * 0.45
                + f0_effort_rd
                + h_breath_rd
                + if is_unstressed { 0.03 } else { 0.0 };

            let vowel_w_nas = if av_k > 0.02 { w_nas_k } else { 0.0 };
            let vowel_nas_direct = vowel_w_nas > 0.05 && carry_nas >= pre_nas;
            sink.push_knot(
                t_k,
                KnotBuildProps {
                    f0: Some(f0_k),
                    av: av_k,
                    rd: Some(rd_k),
                    ah: ah_k,
                    tilt_db: Some(tilt_k),
                    w_nas: vowel_w_nas,
                    nas_zero_hz: Some(nas_z),
                    nas_pole_hz: if vowel_w_nas > 0.05 {
                        Some(265.0)
                    } else {
                        None
                    },
                    nas_zero_direct: if vowel_nas_direct { Some(true) } else { None },
                    allow_nasal_bias: av_k > 0.02,
                    creak: pc.creak,
                    bw1: Some(if is_aux_are {
                        bw_base[0] + 14.0
                    } else {
                        bw_base[0]
                    }),
                    ..KnotBuildProps::base(sample_full_vowel_formants_at(t_k))
                },
            );

            if k == 0 && !prev_ended_voiced && onset_len > 0 && !breathy_vowel_onset_from_h {
                let step_span = vowel_dur / (num_v_knots as f64);
                let dt1 = (step_span * 0.36).min(0.0055);
                let dt2 = (step_span * 0.72).min(0.0135);
                if dt1 >= 0.0012 {
                    sink.push_knot(
                        t_vowel_start + dt1,
                        KnotBuildProps {
                            f0: Some(f0_k * 0.996),
                            av: av_peak * db_to_lin(-3.0),
                            rd: Some(base_rd + pc.rd_mod + f0_effort_rd + 0.05),
                            ah: onset_ah_carry * 0.30,
                            tilt_db: Some(tilt_k),
                            w_nas: w_nas_k,
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: true,
                            creak: pc.creak,
                            bw1: Some(if is_aux_are {
                                bw_base[0] + 14.0
                            } else {
                                bw_base[0]
                            }),
                            ..KnotBuildProps::base(sample_full_vowel_formants_at(
                                t_vowel_start + dt1,
                            ))
                        },
                    );
                }
                if dt2 > dt1 + 0.002 && dt2 < step_span - 0.001 {
                    sink.push_knot(
                        t_vowel_start + dt2,
                        KnotBuildProps {
                            f0: Some(f0_k * 0.993),
                            av: av_peak * db_to_lin(-0.5),
                            rd: Some(base_rd + pc.rd_mod + f0_effort_rd + 0.015),
                            tilt_db: Some(tilt_k),
                            w_nas: w_nas_k,
                            nas_zero_hz: Some(nas_z),
                            allow_nasal_bias: true,
                            creak: pc.creak,
                            bw1: Some(if is_aux_are {
                                bw_base[0] + 14.0
                            } else {
                                bw_base[0]
                            }),
                            ..KnotBuildProps::base(sample_full_vowel_formants_at(
                                t_vowel_start + dt2,
                            ))
                        },
                    );
                }
            }
        }

        let vowel_ipa = vdef.ipa;
        sink.add_phone(
            t_vowel_start,
            t_vowel_end,
            vowel_ipa,
            "vowel",
            Some(TargetGuideSegment {
                label: vowel_ipa.to_string(),
                pinyin_part: vowel_ipa.to_string(),
                role: "nucleus".to_string(),
                hint: if vdef.diphthong {
                    "元音起振 → 双元音共振峰平滑滑动"
                } else if is_unstressed {
                    "弱读短元音核心段"
                } else {
                    "元音稳定共振峰核心段"
                }
                .to_string(),
            }),
        );

        cursor = t_vowel_end;
        prev_formants = sample_full_vowel_formants_at(t_vowel_end);
        prev_ended_voiced = !vowel_needs_clean_mute_end;
        prev_end_av = if vowel_needs_clean_mute_end {
            0.0
        } else {
            av_peak * 0.78
        };
        prev_ended_palatalized = false;

        if !has_any_coda {
            sink.add_event(t_vowel_end, "元音结束", format!("{syl_ipa} 元音结束"));
            let pc_end = eval_english_pitch_contour(syl, 1.0, prev_end_st);
            prev_end_st = Some(pc_end.st);
            if vowel_needs_clean_mute_end {
                landmarks.push(t_vowel_end);
            }
        }

        // C. Syllable Coda Consonants
        let coda_len = syl_coda.len();
        let coda_cluster_mul = if coda_len >= 3 {
            0.68
        } else if coda_len == 2 {
            0.84
        } else {
            1.0
        };

        let next_syl_link_target =
            if next_syl_starts_vowel && next_tok.map(|tk| tk.is_syllable()).unwrap_or(false) {
                Some(compute_syllable_init_target(next_tok, prev_formants))
            } else {
                None
            };
        let next_syl_entry_av =
            if let Some(nt) = next_tok.filter(|tk| next_syl_starts_vowel && tk.is_syllable()) {
                match nt.stress {
                    1 => 0.80,
                    2 => 0.64,
                    _ => 0.46,
                }
            } else {
                0.56
            };

        for c_idx in 0..coda_len {
            let c_sym_raw = &syl_coda[c_idx];
            let spec = coda_specs[c_idx];
            let is_last_coda = c_idx + 1 == coda_len;
            let next_coda_voiceless = if !is_last_coda {
                !coda_specs[c_idx + 1].voiced
            } else {
                false
            };

            let mut next_syl_starts_voiceless_or_pause = !has_next_in_phrase;
            let mut next_syl_starts_consonant = false;
            let next_onset_first_sym = if has_next_in_phrase && !next_onset.is_empty() {
                next_onset[0].as_str()
            } else {
                ""
            };
            if has_next_in_phrase && !next_onset.is_empty() {
                next_syl_starts_consonant = true;
                if next_onset_will_flap || next_onset_will_glottal_t {
                    next_syl_starts_voiceless_or_pause = false;
                } else {
                    let n_spec = english_consonant_spec(resolve_onset_spec_key(
                        &next_onset[0],
                        0,
                        next_onset,
                        next_stress,
                        false,
                        next_word_initial,
                    ))
                    .unwrap();
                    next_syl_starts_voiceless_or_pause = !n_spec.voiced;
                }
            }
            let needs_clean_end = if is_last_coda {
                next_syl_starts_voiceless_or_pause
            } else {
                next_coda_voiceless
            };
            let is_coda_link_to_vowel = is_last_coda && next_syl_starts_vowel;

            let coda_form = get_spec_locus(spec, prev_formants);
            let u_pitch = clamp_f64(
                0.75 + 0.25 * (((c_idx + 1) as f64) / (coda_len as f64)),
                0.0,
                1.0,
                1.0,
            );
            let pc_coda = eval_english_pitch_contour(syl, u_pitch, prev_end_st);
            let f0_coda = f0_from_st(pc_coda.st);
            let tilt_coda = pc_coda.tilt_db;
            let link_end_f0 = if let Some((nt_f0, _, _, _)) =
                next_syl_link_target.filter(|_| is_coda_link_to_vowel)
            {
                0.42 * f0_coda + 0.58 * nt_f0
            } else {
                f0_coda * 0.985
            };

            match spec.kind {
                EnglishConsonantKind::Nasal => {
                    let clip_mul = if is_syllabic_consonant {
                        1.32
                    } else if has_voiceless_coda_obstruent {
                        0.78
                    } else if is_coda_link_to_vowel && coda_len == 1 {
                        0.78
                    } else if syl.is_phrase_final && is_last_coda {
                        1.18
                    } else {
                        0.96
                    };
                    let hold_dur = scale_cons_dur(
                        spec.hold_sec.unwrap_or(0.076) * coda_cluster_mul * clip_mul,
                        false,
                    )
                    .max(0.018);
                    let t0 = cursor;
                    let t1 = t0 + hold_dur;
                    let nz = (if is_male {
                        spec.nas_zero_m
                    } else {
                        spec.nas_zero_f
                    })
                    .unwrap_or(1310.0)
                        * inv_vt
                        * profile_cons_mul;
                    let w_nas = spec.w_nas.unwrap_or(0.90);
                    let exit_nas_form = if let Some((_, _, _, nt_init_v)) =
                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                    {
                        blend_formants(coda_form, nt_init_v, 0.28)
                    } else {
                        coda_form
                    };
                    let exit_nas_av = if needs_clean_end {
                        av_peak * 0.42
                    } else if is_coda_link_to_vowel {
                        clamp_f64(
                            0.52 * (av_peak * 0.68) + 0.48 * next_syl_entry_av,
                            0.40,
                            0.74,
                            0.56,
                        )
                    } else {
                        av_peak * 0.56
                    };

                    sink.add_event(t0, "鼻音起", format!("{} 鼻韵尾起", spec.ipa));
                    sink.push_knot(
                        t0 + (hold_dur * 0.20).min(0.006),
                        KnotBuildProps {
                            f0: Some(f0_coda),
                            av: av_peak * 0.68,
                            rd: Some(base_rd + pc_coda.rd_mod + 0.05),
                            tilt_db: Some(tilt_coda + 0.6),
                            w_nas,
                            nas_zero_hz: Some(nz),
                            nas_pole_hz: Some(265.0),
                            nas_zero_direct: Some(true),
                            allow_nasal_bias: true,
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(blend_formants(prev_formants, coda_form, 0.80))
                        },
                    );
                    sink.push_knot(
                        t1 - if is_coda_link_to_vowel {
                            0.003
                        } else {
                            (hold_dur * 0.24).min(0.010)
                        },
                        KnotBuildProps {
                            f0: Some(link_end_f0),
                            av: exit_nas_av,
                            rd: Some(
                                base_rd
                                    + pc_coda.rd_mod
                                    + if is_coda_link_to_vowel { 0.05 } else { 0.09 },
                            ),
                            tilt_db: Some(
                                if let Some((_, nt_tilt, _, _)) =
                                    next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                                {
                                    0.5 * (tilt_coda + nt_tilt)
                                } else {
                                    tilt_coda + 0.8
                                },
                            ),
                            w_nas: if is_coda_link_to_vowel {
                                w_nas * 0.84
                            } else {
                                w_nas
                            },
                            nas_zero_hz: Some(nz),
                            nas_pole_hz: Some(265.0),
                            nas_zero_direct: Some(true),
                            allow_nasal_bias: true,
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(exit_nas_form)
                        },
                    );
                    if needs_clean_end {
                        sink.push_knot(
                            t1,
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.98),
                                rd: Some(base_rd + 0.24),
                                tilt_db: Some(tilt_coda + 1.2),
                                nas_zero_hz: Some(nz),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        landmarks.push(t1);
                    }

                    sink.add_phone(
                        t0,
                        t1,
                        spec.ipa,
                        "coda_nasal",
                        Some(TargetGuideSegment {
                            label: spec.ipa.to_string(),
                            pinyin_part: spec.ipa.to_string(),
                            role: "coda".to_string(),
                            hint: "高频消退 → 鼻韵尾共振收束".to_string(),
                        }),
                    );
                    if is_last_coda {
                        sink.add_event(t1, "元音结束", format!("{syl_ipa} 音节结束"));
                    }
                    cursor = t1;
                    prev_formants = exit_nas_form;
                    prev_ended_voiced = !needs_clean_end;
                    prev_end_av = if needs_clean_end { 0.0 } else { exit_nas_av };
                    if is_coda_link_to_vowel {
                        prev_ended_with_coda_link = true;
                        prev_ended_with_nasal_link = true;
                        prev_link_nas_zero = nz;
                    }
                }
                EnglishConsonantKind::LateralDark => {
                    let clip_mul = if is_syllabic_consonant {
                        1.32
                    } else if has_voiceless_coda_obstruent {
                        0.80
                    } else if is_coda_link_to_vowel && coda_len == 1 {
                        0.80
                    } else if syl.is_phrase_final && is_last_coda {
                        1.22
                    } else {
                        1.02
                    };
                    let hold_dur = scale_cons_dur(
                        spec.hold_sec.unwrap_or(0.088) * coda_cluster_mul * clip_mul,
                        false,
                    )
                    .max(0.020);
                    let t0 = cursor;
                    let t1 = t0 + hold_dur;
                    let w_lat = spec.w_lat.unwrap_or(0.74);
                    let target_lat_form = if is_coda_link_to_vowel && coda_len == 1 {
                        blend_formants(coda_form, get_vowel_formants("L_CLEAR", false), 0.45)
                    } else {
                        coda_form
                    };
                    let exit_lat_form = if let Some((_, _, _, nt_init_v)) =
                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                    {
                        blend_formants(target_lat_form, nt_init_v, 0.24)
                    } else {
                        target_lat_form
                    };
                    let exit_lat_av = if needs_clean_end {
                        av_peak * 0.44
                    } else if is_coda_link_to_vowel {
                        clamp_f64(
                            0.52 * (av_peak * 0.72) + 0.48 * next_syl_entry_av,
                            0.42,
                            0.78,
                            0.60,
                        )
                    } else {
                        av_peak * 0.60
                    };

                    sink.push_knot(
                        t0 + (hold_dur * 0.24).min(0.010),
                        KnotBuildProps {
                            f0: Some(f0_coda),
                            av: av_peak * 0.74,
                            rd: Some(base_rd + pc_coda.rd_mod + 0.04),
                            tilt_db: Some(tilt_coda + 0.5),
                            w_lat,
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(blend_formants(
                                prev_formants,
                                target_lat_form,
                                0.74,
                            ))
                        },
                    );
                    sink.push_knot(
                        t1 - if is_coda_link_to_vowel {
                            0.003
                        } else {
                            (hold_dur * 0.24).min(0.012)
                        },
                        KnotBuildProps {
                            f0: Some(link_end_f0),
                            av: exit_lat_av,
                            rd: Some(
                                base_rd
                                    + pc_coda.rd_mod
                                    + if is_coda_link_to_vowel { 0.04 } else { 0.08 },
                            ),
                            tilt_db: Some(
                                if let Some((_, nt_tilt, _, _)) =
                                    next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                                {
                                    0.5 * (tilt_coda + nt_tilt)
                                } else {
                                    tilt_coda + 0.7
                                },
                            ),
                            w_lat: if is_coda_link_to_vowel {
                                w_lat * 0.52
                            } else {
                                w_lat
                            },
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(exit_lat_form)
                        },
                    );
                    if needs_clean_end {
                        sink.push_knot(
                            t1,
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.98),
                                rd: Some(base_rd + 0.24),
                                tilt_db: Some(tilt_coda + 1.2),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        landmarks.push(t1);
                    }

                    sink.add_phone(
                        t0,
                        t1,
                        "ɫ",
                        "coda_lateral",
                        Some(TargetGuideSegment {
                            label: "ɫ".to_string(),
                            pinyin_part: "ɫ".to_string(),
                            role: "coda".to_string(),
                            hint: "F2 下沉至软腭区 → 词尾暗边音 [ɫ] 共鸣".to_string(),
                        }),
                    );
                    if is_last_coda {
                        sink.add_event(t1, "元音结束", format!("{syl_ipa} 暗边音结束"));
                    }
                    cursor = t1;
                    prev_formants = exit_lat_form;
                    prev_ended_voiced = !needs_clean_end;
                    prev_end_av = if needs_clean_end { 0.0 } else { exit_lat_av };
                    if is_coda_link_to_vowel {
                        prev_ended_with_coda_link = true;
                    }
                }
                EnglishConsonantKind::ApproximantR => {
                    let next_starts_with_r =
                        is_last_coda && has_next_in_phrase && next_onset_first_sym == "R";
                    let clip_mul = if has_voiceless_coda_obstruent {
                        0.78
                    } else if next_starts_with_r || is_coda_link_to_vowel {
                        0.72
                    } else if syl.is_phrase_final && is_last_coda {
                        1.18
                    } else {
                        0.96
                    };
                    let hold_dur = (if is_aux_are {
                        scale_cons_dur(
                            if next_starts_with_r {
                                0.038
                            } else if syl_stress == 2 {
                                0.048
                            } else {
                                0.042
                            },
                            false,
                        )
                    } else if is_non_final_stressed_are {
                        scale_cons_dur(0.052, false)
                    } else {
                        scale_cons_dur(
                            spec.hold_sec.unwrap_or(0.070) * coda_cluster_mul * clip_mul,
                            false,
                        )
                    })
                    .max(0.016);

                    let t0 = cursor;
                    let t1 = t0 + hold_dur;
                    let r_coda_base = get_vowel_formants("R_CODA", false);
                    let r_coda_form: FormantQuad = [
                        r_coda_base[0],
                        0.80 * r_coda_base[1] + 0.20 * prev_formants[1],
                        r_coda_base[2],
                        r_coda_base[3],
                    ];
                    let exit_r_form = if let Some((_, _, _, nt_init_v)) =
                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                    {
                        blend_formants(r_coda_form, nt_init_v, 0.16)
                    } else {
                        r_coda_form
                    };
                    let exit_r_av = if needs_clean_end {
                        av_peak * 0.46
                    } else if is_coda_link_to_vowel {
                        clamp_f64(
                            0.52 * (av_peak * 0.74) + 0.48 * next_syl_entry_av,
                            0.42,
                            0.80,
                            0.60,
                        )
                    } else {
                        av_peak * 0.70
                    };

                    sink.push_knot(
                        t0 + (hold_dur * 0.15).min(0.006),
                        KnotBuildProps {
                            f0: Some(f0_coda),
                            av: av_peak * 0.82,
                            rd: Some(base_rd + pc_coda.rd_mod + 0.03),
                            tilt_db: Some(tilt_coda + 0.3),
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(blend_formants(prev_formants, r_coda_form, 0.72))
                        },
                    );
                    sink.push_knot(
                        t0 + hold_dur * 0.44,
                        KnotBuildProps {
                            f0: Some(f0_coda * 0.994),
                            av: av_peak * 0.78,
                            rd: Some(base_rd + pc_coda.rd_mod + 0.04),
                            tilt_db: Some(tilt_coda + 0.4),
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(r_coda_form)
                        },
                    );
                    sink.push_knot(
                        t1 - (hold_dur * 0.12).min(0.0035),
                        KnotBuildProps {
                            f0: Some(link_end_f0),
                            av: exit_r_av,
                            rd: Some(
                                base_rd
                                    + pc_coda.rd_mod
                                    + if is_coda_link_to_vowel { 0.04 } else { 0.06 },
                            ),
                            tilt_db: Some(
                                if let Some((_, nt_tilt, _, _)) =
                                    next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                                {
                                    0.5 * (tilt_coda + nt_tilt)
                                } else {
                                    tilt_coda + 0.5
                                },
                            ),
                            creak: pc_coda.creak,
                            ..KnotBuildProps::base(exit_r_form)
                        },
                    );
                    if needs_clean_end {
                        sink.push_knot(
                            t1,
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.98),
                                rd: Some(base_rd + 0.14),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(r_coda_form)
                            },
                        );
                        landmarks.push(t1);
                    }

                    sink.add_phone(
                        t0,
                        t1,
                        "ɹ",
                        "coda_approximant",
                        Some(TargetGuideSegment {
                            label: "ɹ".to_string(),
                            pinyin_part: "ɹ".to_string(),
                            role: "coda".to_string(),
                            hint: "F3 深度下探 → 美式儿化韵尾收束".to_string(),
                        }),
                    );
                    if is_last_coda {
                        sink.add_event(t1, "元音结束", format!("{syl_ipa} 卷舌尾结束"));
                    }
                    cursor = t1;
                    prev_formants = exit_r_form;
                    prev_ended_voiced = !needs_clean_end;
                    prev_end_av = if needs_clean_end { 0.0 } else { exit_r_av };
                    if is_coda_link_to_vowel {
                        prev_ended_with_coda_link = true;
                    }
                }
                EnglishConsonantKind::StopUnasp => {
                    if c_idx == 0 {
                        sink.add_event(cursor, "元音结束", format!("{vowel_ipa} 闭塞截断"));
                    }
                    let is_palatalized_before_y = is_last_coda
                        && c_sym_raw == "T"
                        && next_syl_starts_consonant
                        && next_onset_first_sym == "Y";
                    let is_released_before_h =
                        is_last_coda && next_syl_starts_consonant && next_onset_first_sym == "HH";
                    let is_pre_consonantal = !is_last_coda
                        || (has_next_in_phrase
                            && next_syl_starts_consonant
                            && !is_palatalized_before_y
                            && !is_released_before_h);
                    let is_phrase_final_stop = is_last_coda && !has_next_in_phrase;

                    if is_pre_consonantal {
                        let is_ts_cluster =
                            c_sym_raw == "T" && c_idx + 1 < coda_len && syl_coda[c_idx + 1] == "S";
                        // Word-final /nt # C/ (e.g. "point one" in 3.14 / 3.12): glottalized unreleased [nʔ]
                        let is_nt_pre_cons_glottal = c_sym_raw == "T"
                            && is_last_coda
                            && c_idx > 0
                            && syl_coda[c_idx - 1] == "N";
                        let cl_dur = scale_cons_dur(
                            (if is_ts_cluster {
                                0.032
                            } else if is_nt_pre_cons_glottal {
                                0.038
                            } else {
                                0.042
                            }) * coda_cluster_mul,
                            false,
                        )
                        .max(if is_ts_cluster { 0.012 } else { 0.014 });
                        let t_cl0 = cursor;
                        let t_end = t_cl0 + cl_dur;
                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_end,
                            fade_in_ms: if is_nt_pre_cons_glottal {
                                Some(2.0)
                            } else {
                                None
                            },
                            fade_out_ms: if is_ts_cluster || is_nt_pre_cons_glottal {
                                Some(2.0)
                            } else {
                                None
                            },
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda * if is_nt_pre_cons_glottal { 0.94 } else { 1.0 }),
                                rd: Some(1.32),
                                tilt_db: Some(tilt_coda + 1.0),
                                creak: if is_nt_pre_cons_glottal { 0.34 } else { 0.0 },
                                ..KnotBuildProps::base(blend_formants(
                                    prev_formants,
                                    coda_form,
                                    0.38,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_cl0 + cl_dur * 0.55,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                rd: Some(1.32),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            t_end - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                rd: Some(1.32),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        landmarks.extend_from_slice(&[t_cl0, t_end]);
                        let unrel_ipa = format!("{}\u{031A}", spec.ipa);
                        sink.add_event(t_cl0, "失爆", format!("{unrel_ipa} 辅音前不除阻"));
                        sink.add_phone(
                            t_cl0,
                            t_end,
                            &unrel_ipa,
                            "coda_stop_unreleased",
                            Some(TargetGuideSegment {
                                label: unrel_ipa.clone(),
                                pinyin_part: unrel_ipa.clone(),
                                role: "coda".to_string(),
                                hint: "辅音前词尾清塞音失爆（无除阻脉冲）".to_string(),
                            }),
                        );
                        cursor = t_end;
                        prev_formants = coda_form;
                        prev_ended_voiced = false;
                        prev_end_av = 0.0;
                    } else if is_palatalized_before_y {
                        let cl_dur = scale_cons_dur(0.030 * coda_cluster_mul, false).max(0.012);
                        let rel_dur = scale_cons_dur(0.028, false).max(0.012);
                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_end = t_rel + rel_dur;

                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                rd: Some(1.28),
                                tilt_db: Some(tilt_coda + 0.6),
                                ..KnotBuildProps::base(blend_formants(
                                    coda_form,
                                    palatal_locus_form,
                                    0.58,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                rd: Some(1.28),
                                tilt_db: Some(tilt_coda + 0.6),
                                ..KnotBuildProps::base(palatal_locus_form)
                            },
                        );
                        sink.push_knot(
                            t_rel + rel_dur * 0.50,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                ah: 0.18,
                                rd: Some(1.34),
                                tilt_db: Some(tilt_coda + 0.6),
                                ..KnotBuildProps::base(palatal_locus_form)
                            },
                        );
                        sink.push_knot(
                            t_end - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                av: 0.16,
                                ah: 0.08,
                                rd: Some(1.24),
                                tilt_db: Some(tilt_coda + 0.4),
                                ..KnotBuildProps::base(palatal_locus_form)
                            },
                        );

                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_end + 0.005,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_unasp".to_string()),
                            bp_low: Some(2300.0 * cons_freq_scale),
                            bp_high: Some(7200.0 * cons_freq_scale),
                            zero_hz: Some(1680.0 * cons_freq_scale),
                            peak1: Some(3220.0 * cons_freq_scale),
                            peak2: Some(4920.0 * cons_freq_scale),
                            bw1: Some(760.0 * cons_freq_scale),
                            bw2: Some(1150.0 * cons_freq_scale),
                            w1: Some(0.46),
                            w2: Some(0.32),
                            jet_mix: Some(0.28),
                            jet_low: Some(2700.0 * cons_freq_scale),
                            jet_shelf_db: Some(0.2),
                            ear_dip_db: Some(-3.2),
                            hp_stages: Some(2),
                            lp_stages: Some(2),
                            soft_lp_hz: Some(7500.0 * cons_freq_scale),
                            amp_rel: Some(0.115 * sibilant_clarity_boost),
                            attack_ms: Some(1.2),
                            end_floor: Some(0.14),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_end]);
                        sink.add_event(t_rel, "除阻", "t 腭化连读除阻".to_string());
                        sink.add_phone(
                            t_rel,
                            t_end,
                            spec.ipa,
                            "coda_stop_release",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "coda".to_string(),
                                hint: "跨词 /t/ + /j/ 齿龈硬腭化柔和擦音除阻".to_string(),
                            }),
                        );

                        cursor = t_end;
                        prev_formants = palatal_locus_form;
                        prev_ended_voiced = true;
                        prev_end_av = 0.16;
                        prev_ended_palatalized = true;
                    } else if is_coda_link_to_vowel
                        && c_sym_raw == "T"
                        && (coda_len == 1
                            || (coda_len == 2 && matches!(syl_coda[0].as_str(), "R" | "N")))
                    {
                        let min_flap = if speed > 1.0 {
                            (0.018 * cons_speed_mul).max(0.012)
                        } else {
                            0.018
                        };
                        let max_flap = if speed < 1.0 { 0.032 } else { 0.026 };
                        let flap_dur =
                            clamp_f64(scale_cons_dur(0.022, false), min_flap, max_flap, 0.022);
                        let t0 = cursor;
                        let t_mid = t0 + flap_dur * 0.48;
                        let t_end = t0 + flap_dur;
                        let dx_spec = english_consonant_spec("DX").unwrap();
                        let flap_form = get_spec_locus(dx_spec, prev_formants);
                        let exit_flap_form =
                            if let Some((_, _, _, nt_init_v)) = next_syl_link_target {
                                blend_formants(flap_form, nt_init_v, 0.42)
                            } else {
                                flap_form
                            };
                        let exit_flap_av = clamp_f64(
                            0.46 * (av_peak * 0.68) + 0.54 * next_syl_entry_av,
                            0.42,
                            0.74,
                            0.58,
                        );

                        sink.push_knot(
                            t0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                av: clamp_f64(av_peak * 0.54, 0.28, 0.46, 0.36),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(tilt_coda + 0.5),
                                voiced_stop: 0.32,
                                ..KnotBuildProps::base(blend_formants(
                                    prev_formants,
                                    flap_form,
                                    0.68,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_mid,
                            KnotBuildProps {
                                f0: Some(0.55 * f0_coda + 0.45 * link_end_f0),
                                av: 0.20,
                                rd: Some(base_rd + 0.07),
                                tilt_db: Some(tilt_coda + 0.6),
                                voiced_stop: 0.58,
                                bw1: Some(bw_base[0] + 28.0),
                                bw2: Some(bw_base[1] + 36.0),
                                ..KnotBuildProps::base(flap_form)
                            },
                        );
                        sink.push_knot(
                            t_end - 0.0022,
                            KnotBuildProps {
                                f0: Some(link_end_f0),
                                av: exit_flap_av,
                                rd: Some(base_rd + 0.02),
                                tilt_db: Some(
                                    if let Some((_, nt_tilt, _, _)) = next_syl_link_target {
                                        0.5 * (tilt_coda + nt_tilt)
                                    } else {
                                        tilt_coda
                                    },
                                ),
                                ..KnotBuildProps::base(exit_flap_form)
                            },
                        );

                        let bp = dx_spec.bp.unwrap_or([1650.0, 5200.0]);
                        let peaks = dx_spec.peaks.unwrap_or([2480.0, 3920.0]);
                        let bw = dx_spec.bw.unwrap_or([500.0, 820.0]);
                        consonants.push(ConsonantDescriptor {
                            start: t_mid,
                            end: t_end.min(t_mid + scale_cons_dur(0.006, false)),
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(
                                dx_spec.soft_lp_hz.unwrap_or(5400.0) * cons_freq_scale,
                            ),
                            step_mix: Some(0.16),
                            amp_rel: Some(dx_spec.burst_amp.unwrap_or(0.105) * 0.85),
                            attack_ms: Some(0.9),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t0, t_end]);
                        sink.add_event(t_mid, "闪音", "ɾ 跨词齿龈闪音连读".to_string());
                        sink.add_phone(
                            t0,
                            t_end,
                            "ɾ",
                            "tap",
                            Some(TargetGuideSegment {
                                label: "ɾ".to_string(),
                                pinyin_part: "t".to_string(),
                                role: "coda".to_string(),
                                hint: "跨词元音间词尾 /t/ 声带延续齿龈闪音过渡 [ɾ]".to_string(),
                            }),
                        );

                        cursor = t_end;
                        prev_formants = exit_flap_form;
                        prev_ended_voiced = true;
                        prev_end_av = exit_flap_av;
                        prev_ended_with_coda_link = true;
                    } else {
                        let cl_dur = scale_cons_dur(
                            (if is_coda_link_to_vowel { 0.032 } else { 0.056 })
                                * if is_phrase_final_stop {
                                    coda_cluster_mul.max(0.90)
                                } else {
                                    coda_cluster_mul
                                },
                            false,
                        )
                        .max(0.013);
                        let rel_dur = scale_cons_dur(
                            if is_coda_link_to_vowel {
                                0.020
                            } else if c_sym_raw == "P" {
                                0.050
                            } else {
                                0.056
                            },
                            false,
                        )
                        .max(0.012);
                        let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.0085), false);
                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_end = t_rel + rel_dur;
                        let bp = spec.bp.unwrap_or([1050.0, 4800.0]);
                        let peaks = spec.peaks.unwrap_or([1760.0, 3080.0]);
                        let bw = spec.bw.unwrap_or([320.0, 540.0]);
                        let exit_stop_form = if let Some((_, _, _, nt_init_v)) =
                            next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                        {
                            blend_formants(coda_form, nt_init_v, 0.62)
                        } else {
                            coda_form
                        };
                        let exit_stop_f0 = if let Some((nt_f0, _, _, _)) =
                            next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                        {
                            nt_f0
                        } else {
                            f0_coda
                        };
                        let exit_tilt_1 = if let Some((_, nt_tilt, _, _)) =
                            next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                        {
                            nt_tilt
                        } else {
                            tilt_coda + 1.0
                        };
                        let exit_tilt_2 = if let Some((_, nt_tilt, _, _)) =
                            next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                        {
                            nt_tilt
                        } else {
                            tilt_coda + 1.2
                        };

                        stop_closures.push(StopClosureInterval {
                            start: t_cl0,
                            end: t_rel,
                            fade_out_ms: Some(1.6),
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t_cl0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                rd: Some(1.32),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(blend_formants(
                                    prev_formants,
                                    coda_form,
                                    0.34,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_cl0 + cl_dur * 0.55,
                            KnotBuildProps {
                                f0: Some(0.5 * (f0_coda + exit_stop_f0)),
                                rd: Some(1.32),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(exit_stop_f0),
                                rd: Some(1.32),
                                tilt_db: Some(exit_tilt_1),
                                ..KnotBuildProps::base(if is_coda_link_to_vowel {
                                    blend_formants(coda_form, exit_stop_form, 0.35)
                                } else {
                                    coda_form
                                })
                            },
                        );
                        sink.push_knot(
                            t_rel + rel_dur * 0.28,
                            KnotBuildProps {
                                f0: Some(exit_stop_f0),
                                ah: if is_coda_link_to_vowel { 0.20 } else { 0.36 },
                                rd: Some(1.42),
                                tilt_db: Some(exit_tilt_2),
                                ..KnotBuildProps::base(if is_coda_link_to_vowel {
                                    blend_formants(coda_form, exit_stop_form, 0.65)
                                } else {
                                    coda_form
                                })
                            },
                        );
                        sink.push_knot(
                            t_rel + rel_dur * 0.68,
                            KnotBuildProps {
                                f0: Some(exit_stop_f0),
                                ah: if is_coda_link_to_vowel { 0.10 } else { 0.18 },
                                rd: Some(1.44),
                                tilt_db: Some(exit_tilt_2),
                                ..KnotBuildProps::base(exit_stop_form)
                            },
                        );
                        sink.push_knot(
                            if is_coda_link_to_vowel {
                                t_end - 0.0022
                            } else {
                                t_end
                            },
                            KnotBuildProps {
                                f0: Some(exit_stop_f0),
                                rd: Some(1.38),
                                tilt_db: Some(exit_tilt_2),
                                ..KnotBuildProps::base(exit_stop_form)
                            },
                        );

                        let b_peak1 = if spec.velar {
                            clamp_f64(
                                coda_form[1] * 1.05,
                                1050.0 * cons_freq_scale,
                                2400.0 * cons_freq_scale,
                                peaks[0] * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = peaks[1] * cons_freq_scale;

                        let burst_rel_mul = if is_phrase_final_stop {
                            1.24
                        } else if is_coda_link_to_vowel {
                            0.76
                        } else {
                            0.72
                        };
                        consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: spec.hp_stages,
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(5000.0) * cons_freq_scale),
                            step_mix: Some(spec.step_mix.unwrap_or(0.32) * 0.95),
                            burst_peak_mul: if is_phrase_final_stop {
                                Some(1.38)
                            } else {
                                None
                            },
                            amp_rel: Some(
                                spec.burst_amp.unwrap_or(0.34)
                                    * burst_rel_mul
                                    * (1.0 + 0.10 * fast_ratio),
                            ),
                            attack_ms: Some(0.75),
                            ..ConsonantDescriptor::default()
                        });

                        let puff_amp = if is_phrase_final_stop {
                            if c_sym_raw == "T" {
                                0.175
                            } else if c_sym_raw == "K" {
                                0.165
                            } else {
                                0.140
                            }
                        } else {
                            0.070
                        };
                        consonants.push(ConsonantDescriptor {
                            start: t_rel + burst_dur * 0.40,
                            end: t_end,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_unasp".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some(bw[0] * 1.20 * cons_freq_scale),
                            bw2: Some(bw[1] * 1.20 * cons_freq_scale),
                            w1: Some(0.46),
                            w2: Some(0.30),
                            jet_mix: Some(0.32),
                            jet_low: Some((bp[0] * 1.15).max(600.0) * cons_freq_scale),
                            jet_shelf_db: Some(if c_sym_raw == "T" { 1.0 } else { -0.8 }),
                            ear_dip_db: Some(-2.8),
                            hp_stages: spec.hp_stages,
                            lp_stages: Some(2),
                            soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(5200.0) * cons_freq_scale),
                            amp_rel: Some(puff_amp),
                            attack_ms: Some(1.4),
                            end_floor: Some(0.10),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t_cl0, t_rel]);
                        sink.add_event(t_rel, "除阻", format!("{} 词尾轻除阻", spec.ipa));
                        sink.add_phone(
                            t_rel,
                            t_end,
                            spec.ipa,
                            "coda_stop_release",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "coda".to_string(),
                                hint: "词尾无声闭塞后清晰微除阻冲直条与短促气流释放".to_string(),
                            }),
                        );

                        cursor = t_end;
                        prev_formants = exit_stop_form;
                        prev_ended_voiced = false;
                        prev_end_av = 0.0;
                        if is_coda_link_to_vowel {
                            prev_ended_with_coda_link = true;
                        }
                    }
                }
                EnglishConsonantKind::StopVoiced => {
                    if c_idx == 0 {
                        sink.add_event(cursor, "元音结束", format!("{vowel_ipa} 转入浊闭塞"));
                    }
                    let is_coda_d_flap = is_coda_link_to_vowel
                        && c_sym_raw == "D"
                        && (coda_len == 1 || (coda_len == 2 && syl_coda[0] == "R"));
                    if is_coda_d_flap {
                        let min_flap = if speed > 1.0 {
                            (0.018 * cons_speed_mul).max(0.012)
                        } else {
                            0.018
                        };
                        let max_flap = if speed < 1.0 { 0.032 } else { 0.026 };
                        let flap_dur =
                            clamp_f64(scale_cons_dur(0.022, false), min_flap, max_flap, 0.022);
                        let t0 = cursor;
                        let t_mid = t0 + flap_dur * 0.48;
                        let t_end = t0 + flap_dur;
                        let dx_spec = english_consonant_spec("DX").unwrap();
                        let flap_form = get_spec_locus(dx_spec, prev_formants);
                        let exit_flap_form =
                            if let Some((_, _, _, nt_init_v)) = next_syl_link_target {
                                blend_formants(flap_form, nt_init_v, 0.42)
                            } else {
                                flap_form
                            };
                        let exit_flap_av = clamp_f64(
                            0.46 * (av_peak * 0.68) + 0.54 * next_syl_entry_av,
                            0.42,
                            0.74,
                            0.58,
                        );

                        sink.push_knot(
                            t0 + 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda),
                                av: clamp_f64(av_peak * 0.54, 0.28, 0.46, 0.36),
                                rd: Some(base_rd + 0.04),
                                tilt_db: Some(tilt_coda + 0.5),
                                voiced_stop: 0.32,
                                ..KnotBuildProps::base(blend_formants(
                                    prev_formants,
                                    flap_form,
                                    0.68,
                                ))
                            },
                        );
                        sink.push_knot(
                            t_mid,
                            KnotBuildProps {
                                f0: Some(0.55 * f0_coda + 0.45 * link_end_f0),
                                av: 0.20,
                                rd: Some(base_rd + 0.07),
                                tilt_db: Some(tilt_coda + 0.6),
                                voiced_stop: 0.58,
                                bw1: Some(bw_base[0] + 28.0),
                                bw2: Some(bw_base[1] + 36.0),
                                ..KnotBuildProps::base(flap_form)
                            },
                        );
                        sink.push_knot(
                            t_end - 0.0022,
                            KnotBuildProps {
                                f0: Some(link_end_f0),
                                av: exit_flap_av,
                                rd: Some(base_rd + 0.02),
                                tilt_db: Some(
                                    if let Some((_, nt_tilt, _, _)) = next_syl_link_target {
                                        0.5 * (tilt_coda + nt_tilt)
                                    } else {
                                        tilt_coda
                                    },
                                ),
                                ..KnotBuildProps::base(exit_flap_form)
                            },
                        );

                        let bp = dx_spec.bp.unwrap_or([1650.0, 5200.0]);
                        let peaks = dx_spec.peaks.unwrap_or([2480.0, 3920.0]);
                        let bw = dx_spec.bw.unwrap_or([500.0, 820.0]);
                        consonants.push(ConsonantDescriptor {
                            start: t_mid,
                            end: t_end.min(t_mid + scale_cons_dur(0.006, false)),
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(
                                dx_spec.soft_lp_hz.unwrap_or(5400.0) * cons_freq_scale,
                            ),
                            step_mix: Some(0.16),
                            amp_rel: Some(dx_spec.burst_amp.unwrap_or(0.105) * 0.85),
                            attack_ms: Some(0.9),
                            ..ConsonantDescriptor::default()
                        });

                        landmarks.extend_from_slice(&[t0, t_end]);
                        sink.add_event(t_mid, "闪音", "ɾ 跨词浊齿龈闪音连读".to_string());
                        sink.add_phone(
                            t0,
                            t_end,
                            "ɾ",
                            "tap",
                            Some(TargetGuideSegment {
                                label: "ɾ".to_string(),
                                pinyin_part: "d".to_string(),
                                role: "coda".to_string(),
                                hint: "跨词元音间词尾 /d/ 声带延续齿龈闪音过渡 [ɾ]".to_string(),
                            }),
                        );

                        cursor = t_end;
                        prev_formants = exit_flap_form;
                        prev_ended_voiced = true;
                        prev_end_av = exit_flap_av;
                        prev_ended_with_coda_link = true;
                    } else {
                        let is_palatalized_before_y = is_last_coda
                            && c_sym_raw == "D"
                            && next_syl_starts_consonant
                            && next_onset_first_sym == "Y";
                        let is_pre_consonantal = !is_last_coda
                            || (has_next_in_phrase
                                && next_syl_starts_consonant
                                && !is_palatalized_before_y);
                        let is_phrase_final_stop = is_last_coda && !has_next_in_phrase;
                        let is_smooth_voiced_stop_link = is_coda_link_to_vowel
                            && (coda_len == 1 || (c_idx > 0 && coda_specs[c_idx - 1].sonorant));

                        let cl_dur = scale_cons_dur(
                            (if is_smooth_voiced_stop_link {
                                0.022
                            } else if is_coda_link_to_vowel {
                                0.028
                            } else if is_pre_consonantal {
                                0.034
                            } else {
                                0.048
                            }) * coda_cluster_mul,
                            false,
                        )
                        .max(0.011);
                        let rel_dur = scale_cons_dur(
                            if is_palatalized_before_y {
                                0.030
                            } else if is_smooth_voiced_stop_link {
                                0.014
                            } else if is_pre_consonantal {
                                0.006
                            } else if is_phrase_final_stop {
                                0.036
                            } else {
                                0.020
                            },
                            false,
                        )
                        .max(if is_pre_consonantal {
                            0.004
                        } else {
                            0.008
                        });
                        let burst_dur = scale_cons_dur(spec.burst_sec.unwrap_or(0.0075), false);
                        let t_cl0 = cursor;
                        let t_rel = t_cl0 + cl_dur;
                        let t_end = t_rel + rel_dur;
                        let bp = spec.bp.unwrap_or([920.0, 4250.0]);
                        let peaks = spec.peaks.unwrap_or([1680.0, 2920.0]);
                        let bw = spec.bw.unwrap_or([300.0, 520.0]);
                        let rel_target_form = if is_palatalized_before_y {
                            palatal_locus_form
                        } else if let Some((_, _, _, nt_init_v)) =
                            next_syl_link_target.filter(|_| is_smooth_voiced_stop_link)
                        {
                            blend_formants(coda_form, nt_init_v, 0.36)
                        } else {
                            coda_form
                        };

                        if !is_smooth_voiced_stop_link {
                            stop_closures.push(StopClosureInterval {
                                start: t_cl0,
                                end: t_rel,
                                ..StopClosureInterval::default()
                            });
                        }
                        sink.push_knot(
                            t_cl0 + (cl_dur * 0.25).min(0.004),
                            KnotBuildProps {
                                f0: Some(if is_smooth_voiced_stop_link {
                                    f0_coda * 0.985
                                } else {
                                    f0_coda * 0.97
                                }),
                                av: if is_smooth_voiced_stop_link {
                                    0.50
                                } else {
                                    0.48
                                },
                                rd: Some(
                                    base_rd
                                        + if is_smooth_voiced_stop_link {
                                            0.06
                                        } else {
                                            0.12
                                        },
                                ),
                                tilt_db: Some(tilt_coda + 0.8),
                                voiced_stop: if is_smooth_voiced_stop_link {
                                    0.72
                                } else {
                                    0.92
                                },
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(if is_smooth_voiced_stop_link {
                                    0.5 * (f0_coda + link_end_f0)
                                } else {
                                    f0_coda * 0.95
                                }),
                                av: if is_smooth_voiced_stop_link {
                                    0.44
                                } else {
                                    0.38
                                },
                                rd: Some(
                                    base_rd
                                        + if is_smooth_voiced_stop_link {
                                            0.07
                                        } else {
                                            0.16
                                        },
                                ),
                                tilt_db: Some(tilt_coda + 0.8),
                                voiced_stop: if is_smooth_voiced_stop_link {
                                    0.56
                                } else {
                                    0.88
                                },
                                ..KnotBuildProps::base(if is_smooth_voiced_stop_link {
                                    blend_formants(coda_form, rel_target_form, 0.45)
                                } else {
                                    rel_target_form
                                })
                            },
                        );
                        if is_smooth_voiced_stop_link {
                            let exit_v_stop_av =
                                clamp_f64(0.45 * 0.56 + 0.55 * next_syl_entry_av, 0.44, 0.74, 0.58);
                            sink.push_knot(
                                t_rel + rel_dur * 0.35,
                                KnotBuildProps {
                                    f0: Some(link_end_f0),
                                    av: 0.52,
                                    ah: 0.012,
                                    rd: Some(base_rd + 0.04),
                                    tilt_db: Some(
                                        if let Some((_, nt_tilt, _, _)) = next_syl_link_target {
                                            0.5 * (tilt_coda + nt_tilt)
                                        } else {
                                            tilt_coda + 0.4
                                        },
                                    ),
                                    ..KnotBuildProps::base(blend_formants(
                                        coda_form,
                                        rel_target_form,
                                        0.72,
                                    ))
                                },
                            );
                            sink.push_knot(
                                t_end - 0.0022,
                                KnotBuildProps {
                                    f0: Some(link_end_f0),
                                    av: exit_v_stop_av,
                                    rd: Some(base_rd + 0.02),
                                    tilt_db: Some(
                                        if let Some((_, nt_tilt, _, _)) = next_syl_link_target {
                                            nt_tilt
                                        } else {
                                            tilt_coda
                                        },
                                    ),
                                    ..KnotBuildProps::base(rel_target_form)
                                },
                            );
                            prev_end_av = exit_v_stop_av;
                        } else {
                            sink.push_knot(
                                t_rel + (rel_dur * 0.35).min(0.003),
                                KnotBuildProps {
                                    f0: Some(f0_coda * 0.94),
                                    av: if needs_clean_end { 0.26 } else { 0.40 },
                                    ah: if is_phrase_final_stop {
                                        0.15
                                    } else if is_pre_consonantal {
                                        0.0
                                    } else {
                                        0.04
                                    },
                                    rd: Some(base_rd + 0.22),
                                    tilt_db: Some(tilt_coda + 1.2),
                                    voiced_stop: if is_pre_consonantal { 0.78 } else { 0.0 },
                                    ..KnotBuildProps::base(rel_target_form)
                                },
                            );
                            if needs_clean_end {
                                sink.push_knot(
                                    t_end,
                                    KnotBuildProps {
                                        f0: Some(f0_coda * 0.93),
                                        rd: Some(1.42),
                                        tilt_db: Some(tilt_coda + 1.5),
                                        ..KnotBuildProps::base(rel_target_form)
                                    },
                                );
                                prev_end_av = 0.0;
                            } else {
                                prev_end_av = 0.40;
                            }
                        }

                        let b_peak1 = if spec.velar {
                            clamp_f64(
                                coda_form[1] * 1.04,
                                1000.0 * cons_freq_scale,
                                2350.0 * cons_freq_scale,
                                peaks[0] * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = peaks[1] * cons_freq_scale;

                        if is_palatalized_before_y {
                            consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_end + 0.005,
                                kind: Some("affricate".to_string()),
                                use_jet_model: Some(true),
                                manner: Some("affricate_unasp".to_string()),
                                bp_low: Some(2050.0 * cons_freq_scale),
                                bp_high: Some(6600.0 * cons_freq_scale),
                                zero_hz: Some(1540.0 * cons_freq_scale),
                                peak1: Some(2920.0 * cons_freq_scale),
                                peak2: Some(4520.0 * cons_freq_scale),
                                bw1: Some(740.0 * cons_freq_scale),
                                bw2: Some(1120.0 * cons_freq_scale),
                                w1: Some(0.46),
                                w2: Some(0.32),
                                jet_mix: Some(0.28),
                                jet_low: Some(2400.0 * cons_freq_scale),
                                jet_shelf_db: Some(-0.2),
                                ear_dip_db: Some(-3.2),
                                hp_stages: Some(2),
                                lp_stages: Some(2),
                                soft_lp_hz: Some(7000.0 * cons_freq_scale),
                                voice_mod: Some(0.84),
                                amp_rel: Some(0.105),
                                attack_ms: Some(1.4),
                                end_floor: Some(0.16),
                                ..ConsonantDescriptor::default()
                            });
                            prev_ended_palatalized = true;
                        } else if !is_pre_consonantal {
                            consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(b_peak1),
                                peak2: Some(b_peak2),
                                bw1: Some(bw[0] * cons_freq_scale),
                                bw2: Some(bw[1] * cons_freq_scale),
                                hp_stages: spec.hp_stages,
                                soft_lp_hz: Some(
                                    spec.soft_lp_hz.unwrap_or(4500.0) * cons_freq_scale,
                                ),
                                step_mix: Some(spec.step_mix.unwrap_or(0.28) * 0.90),
                                amp_rel: Some(
                                    spec.burst_amp.unwrap_or(0.22)
                                        * if is_phrase_final_stop {
                                            1.02
                                        } else if is_smooth_voiced_stop_link {
                                            0.54
                                        } else {
                                            0.72
                                        },
                                ),
                                attack_ms: Some(0.90),
                                ..ConsonantDescriptor::default()
                            });
                            if is_phrase_final_stop {
                                consonants.push(ConsonantDescriptor {
                                    start: t_rel + burst_dur * 0.45,
                                    end: t_end,
                                    kind: Some("affricate".to_string()),
                                    use_jet_model: Some(true),
                                    manner: Some("affricate_unasp".to_string()),
                                    bp_low: Some(bp[0] * cons_freq_scale),
                                    bp_high: Some(bp[1] * cons_freq_scale),
                                    peak1: Some(b_peak1),
                                    peak2: Some(b_peak2),
                                    bw1: Some(bw[0] * 1.25 * cons_freq_scale),
                                    bw2: Some(bw[1] * 1.25 * cons_freq_scale),
                                    w1: Some(0.46),
                                    w2: Some(0.30),
                                    jet_mix: Some(0.32),
                                    jet_low: Some((bp[0] * 1.15).max(550.0) * cons_freq_scale),
                                    jet_shelf_db: Some(-1.0),
                                    ear_dip_db: Some(-2.8),
                                    hp_stages: spec.hp_stages,
                                    lp_stages: Some(2),
                                    soft_lp_hz: Some(
                                        spec.soft_lp_hz.unwrap_or(4500.0) * cons_freq_scale,
                                    ),
                                    amp_rel: Some(0.068),
                                    attack_ms: Some(1.6),
                                    end_floor: Some(0.10),
                                    ..ConsonantDescriptor::default()
                                });
                            }
                        }

                        landmarks.extend_from_slice(&[t_cl0, t_rel, t_end]);
                        sink.add_event(
                            t_rel,
                            if is_pre_consonantal {
                                "失爆"
                            } else {
                                "除阻"
                            },
                            if is_pre_consonantal {
                                format!("{} 辅音前不除阻浊闭塞", spec.ipa)
                            } else {
                                format!("{} 词尾浊除阻", spec.ipa)
                            },
                        );
                        sink.add_phone(
                            t_cl0,
                            t_end,
                            spec.ipa,
                            "coda_voiced_stop",
                            Some(TargetGuideSegment {
                                label: spec.ipa.to_string(),
                                pinyin_part: spec.ipa.to_string(),
                                role: "coda".to_string(),
                                hint: "词尾浊塞音低频声杠 → 柔和释放".to_string(),
                            }),
                        );

                        cursor = t_end;
                        prev_formants = rel_target_form;
                        prev_ended_voiced = !needs_clean_end;
                        if is_coda_link_to_vowel {
                            prev_ended_with_coda_link = true;
                        }
                    }
                }
                EnglishConsonantKind::Fricative
                | EnglishConsonantKind::AffricateVoiceless
                | EnglishConsonantKind::AffricateVoiced => {
                    if c_idx == 0 {
                        sink.add_event(cursor, "元音结束", format!("{vowel_ipa} 进入韵尾擦音"));
                    }
                    let is_aff = spec.kind.is_affricate();
                    let is_voiced = spec.voiced;
                    let is_voiceless_coda_sib = spec.sibilant && !is_voiced;
                    let is_phrase_final_obstr = is_last_coda && !has_next_in_phrase;
                    let next_same_sibilant = is_last_coda
                        && has_next_in_phrase
                        && !next_onset.is_empty()
                        && next_onset[0] == *c_sym_raw;

                    let cl_dur = if is_aff {
                        scale_cons_dur(
                            (if is_phrase_final_obstr { 0.048 } else { 0.040 }) * coda_cluster_mul,
                            false,
                        )
                        .max(0.014)
                    } else {
                        0.0
                    };
                    let fric_spec = spec.fric_sec.unwrap_or(0.080);
                    let fric_base = if is_aff {
                        fric_spec * if is_phrase_final_obstr { 1.52 } else { 1.15 }
                    } else {
                        fric_spec
                            * if next_same_sibilant {
                                0.58
                            } else if is_voiced {
                                0.94
                            } else if has_next_in_phrase {
                                0.84
                            } else {
                                1.14
                            }
                    };
                    let fric_dur =
                        scale_cons_dur(fric_base * coda_cluster_mul, is_voiceless_coda_sib)
                            .max(0.022);

                    let t0 = cursor;
                    let t_rel = t0 + cl_dur;
                    let t1 = t_rel + fric_dur;
                    let bp = spec.bp.unwrap_or([2000.0, 7000.0]);
                    let peaks = spec.peaks.unwrap_or([2900.0, 4500.0]);
                    let bw = spec.bw.unwrap_or([900.0, 1400.0]);
                    let exit_fric_form = if let Some((_, _, _, nt_init_v)) =
                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                    {
                        blend_formants(coda_form, nt_init_v, 0.36)
                    } else {
                        coda_form
                    };

                    if is_aff {
                        stop_closures.push(StopClosureInterval {
                            start: t0,
                            end: t_rel,
                            ..StopClosureInterval::default()
                        });
                        sink.push_knot(
                            t0 + (cl_dur * 0.25).min(0.003),
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.97),
                                av: if is_voiced { 0.42 } else { 0.0 },
                                rd: Some(base_rd + 0.12),
                                tilt_db: Some(tilt_coda + 0.8),
                                voiced_stop: if is_voiced { 0.90 } else { 0.0 },
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            t_rel - 0.002,
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.96),
                                av: if is_voiced { 0.36 } else { 0.0 },
                                rd: Some(base_rd + 0.14),
                                tilt_db: Some(tilt_coda + 0.8),
                                voiced_stop: if is_voiced { 0.86 } else { 0.0 },
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.add_event(t_rel, "除阻", format!("{} 词尾破擦除阻", spec.ipa));
                    }

                    if is_voiced {
                        sink.push_knot(
                            t_rel + (fric_dur * 0.20).min(0.004),
                            KnotBuildProps {
                                f0: Some(f0_coda * 0.96),
                                av: 0.42,
                                rd: Some(base_rd + 0.14),
                                tilt_db: Some(tilt_coda + 1.0),
                                voiced_stop: 0.38,
                                bw1: Some(bw_base[0] + 60.0),
                                bw2: Some(bw_base[1] + 70.0),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            t1 - if is_coda_link_to_vowel {
                                0.003
                            } else {
                                (fric_dur * 0.25).min(0.008)
                            },
                            KnotBuildProps {
                                f0: Some(if is_coda_link_to_vowel {
                                    link_end_f0
                                } else {
                                    f0_coda * 0.94
                                }),
                                av: if needs_clean_end {
                                    0.20
                                } else if is_coda_link_to_vowel {
                                    0.44
                                } else {
                                    0.36
                                },
                                rd: Some(base_rd + if is_coda_link_to_vowel { 0.12 } else { 0.22 }),
                                tilt_db: Some(
                                    if let Some((_, nt_tilt, _, _)) =
                                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                                    {
                                        0.5 * (tilt_coda + nt_tilt)
                                    } else {
                                        tilt_coda + 1.2
                                    },
                                ),
                                voiced_stop: if is_coda_link_to_vowel { 0.12 } else { 0.30 },
                                ..KnotBuildProps::base(exit_fric_form)
                            },
                        );
                        if needs_clean_end {
                            sink.push_knot(
                                t1,
                                KnotBuildProps {
                                    f0: Some(f0_coda * 0.93),
                                    rd: Some(1.42),
                                    tilt_db: Some(tilt_coda + 1.5),
                                    ..KnotBuildProps::base(coda_form)
                                },
                            );
                        }
                        prev_end_av = if needs_clean_end {
                            0.0
                        } else if is_coda_link_to_vowel {
                            0.44
                        } else {
                            0.36
                        };
                    } else {
                        let exit_f0 = if let Some((nt_f0, _, _, _)) =
                            next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                        {
                            nt_f0
                        } else {
                            f0_coda
                        };
                        sink.push_knot(
                            t_rel + 0.003,
                            KnotBuildProps {
                                f0: Some(exit_f0),
                                ah: if is_aff { 0.16 } else { 0.0 },
                                rd: Some(1.34),
                                tilt_db: Some(tilt_coda + 1.0),
                                ..KnotBuildProps::base(coda_form)
                            },
                        );
                        sink.push_knot(
                            if is_coda_link_to_vowel {
                                t1 - 0.0022
                            } else {
                                t1
                            },
                            KnotBuildProps {
                                f0: Some(exit_f0),
                                rd: Some(1.38),
                                tilt_db: Some(
                                    if let Some((_, nt_tilt, _, _)) =
                                        next_syl_link_target.filter(|_| is_coda_link_to_vowel)
                                    {
                                        nt_tilt
                                    } else {
                                        tilt_coda + 1.2
                                    },
                                ),
                                ..KnotBuildProps::base(exit_fric_form)
                            },
                        );
                        prev_end_av = 0.0;
                    }

                    consonants.push(ConsonantDescriptor {
                        start: t_rel,
                        end: t1,
                        kind: Some(if is_aff { "affricate" } else { "fricative" }.to_string()),
                        use_jet_model: Some(is_aff || spec.sibilant),
                        manner: if is_aff {
                            Some(
                                if is_voiced {
                                    "affricate_unasp"
                                } else {
                                    "affricate_asp"
                                }
                                .to_string(),
                            )
                        } else if spec.sibilant {
                            Some("fricative_sib".to_string())
                        } else {
                            None
                        },
                        hold_frac: if is_aff { Some(0.56) } else { None },
                        bp_low: Some(bp[0] * cons_freq_scale),
                        bp_high: Some(bp[1] * cons_freq_scale),
                        zero_hz: spec.zero_hz.map(|z| z * cons_freq_scale),
                        peak1: Some(peaks[0] * cons_freq_scale),
                        peak2: Some(peaks[1] * cons_freq_scale),
                        bw1: Some(bw[0] * cons_freq_scale),
                        bw2: Some(bw[1] * cons_freq_scale),
                        w1: spec.w1,
                        w2: spec.w2,
                        jet_mix: spec.jet_mix,
                        jet_low: Some(spec.jet_low.unwrap_or(2400.0) * cons_freq_scale),
                        jet_shelf_db: spec.jet_shelf_db.map(|s| {
                            s + if is_voiceless_coda_sib {
                                0.8 * fast_ratio
                            } else {
                                0.0
                            }
                        }),
                        ear_dip_db: spec.ear_dip_db,
                        hp_stages: spec.hp_stages,
                        lp_stages: spec.lp_stages,
                        soft_lp_hz: Some(spec.soft_lp_hz.unwrap_or(7200.0) * cons_freq_scale),
                        voice_mod: Some(if is_voiced {
                            if is_phrase_final_obstr {
                                0.62
                            } else {
                                spec.voice_mod.unwrap_or(0.84)
                            }
                        } else {
                            0.0
                        }),
                        amp_rel: Some(
                            spec.fric_amp.unwrap_or(0.10)
                                * (if is_aff { 0.94 } else { 0.88 })
                                * if is_voiceless_coda_sib {
                                    sibilant_clarity_boost
                                } else {
                                    1.0
                                },
                        ),
                        attack_ms: Some(if is_aff {
                            1.4
                        } else if c_sym_raw == "S" && c_idx > 0 && syl_coda[c_idx - 1] == "T" {
                            4.0
                        } else {
                            (16.0 * sib_speed_mul).round().max(10.0)
                        }),
                        release_ms: Some(if next_same_sibilant {
                            12.0
                        } else {
                            (24.0 * sib_speed_mul).round().max(14.0)
                        }),
                        end_floor: if is_aff { Some(0.16) } else { None },
                        ..ConsonantDescriptor::default()
                    });

                    landmarks.extend_from_slice(&[t0, t1]);
                    sink.add_event(t1, "摩擦结束", format!("{} 词尾摩擦结束", spec.ipa));
                    let ph_start = if is_aff && !is_voiced { t_rel } else { t0 };
                    sink.add_phone(
                        ph_start,
                        t1,
                        spec.ipa,
                        if is_voiced {
                            "coda_voiced_fricative"
                        } else {
                            "coda_fricative"
                        },
                        Some(TargetGuideSegment {
                            label: spec.ipa.to_string(),
                            pinyin_part: spec.ipa.to_string(),
                            role: "coda".to_string(),
                            hint: if is_voiced {
                                "词尾浊擦音（声带调制湍流）收束"
                            } else {
                                "词尾清擦音湍流收束"
                            }
                            .to_string(),
                        }),
                    );

                    cursor = t1;
                    prev_formants = exit_fric_form;
                    prev_ended_voiced = is_voiced && !needs_clean_end;
                    if is_coda_link_to_vowel {
                        prev_ended_with_coda_link = true;
                    }
                }
                _ => {}
            }

            prev_end_st = Some(pc_coda.st);
        }

        let syl_tone_num = match syl_stress {
            1 => 1,
            2 => 2,
            _ => 5,
        };
        syllables_gt.push(GroundTruthSyllable {
            xmin: t_syl_start.unwrap_or(t_vowel_start),
            xmax: cursor,
            text: if syl.syllable_text.is_empty() {
                syl_ipa.clone()
            } else {
                syl.syllable_text.clone()
            },
            pinyin: syl_ipa.clone(),
            tone: syl_tone_num,
            phonetic: Some(syl_ipa.clone()),
            stress: Some(syl_stress),
            word: if syl.word.is_empty() {
                None
            } else {
                Some(syl.word.clone())
            },
            word_initial: Some(syl.word_initial),
            word_final: Some(syl.word_final),
            ipa: Some(syl_ipa.clone()),
            arpabet: Some(syl.arpabet.clone()),
            ..GroundTruthSyllable::default()
        });

        if !has_next_in_phrase {
            let end_phrase_f0 = prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.86);
            sink.push_knot(
                cursor + 0.006,
                KnotBuildProps {
                    f0: Some(end_phrase_f0),
                    rd: Some(1.46),
                    tilt_db: Some(sink.last_tilt_db),
                    ..KnotBuildProps::base(prev_formants)
                },
            );
        }
    }

    let total_duration = cursor + tail_sil;
    sink.push_knot(
        total_duration,
        KnotBuildProps {
            f0: Some(prev_end_st.map(&f0_from_st).unwrap_or(f0_ref * 0.86)),
            rd: Some(1.48),
            tilt_db: Some(sink.last_tilt_db),
            ..KnotBuildProps::base(prev_formants)
        },
    );

    sink.add_phone(cursor, total_duration, "", "silence", None);

    let active_syl_count = syllables_gt.len();
    let mut full_syllables: Vec<GroundTruthSyllable> = Vec::with_capacity(active_syl_count * 2 + 1);
    let mut s_cur = 0.0_f64;
    for mut sy in syllables_gt {
        if sy.xmin > s_cur + 1e-4 {
            full_syllables.push(GroundTruthSyllable {
                xmin: s_cur,
                xmax: sy.xmin,
                text: String::new(),
                pinyin: String::new(),
                tone: 0,
                phonetic: Some(String::new()),
                stress: Some(0),
                ..GroundTruthSyllable::default()
            });
        }
        let xmin = full_syllables
            .last()
            .map(|prev| prev.xmax)
            .unwrap_or(sy.xmin);
        s_cur = sy.xmax;
        sy.xmin = xmin;
        full_syllables.push(sy);
    }
    if total_duration > s_cur + 1e-4 {
        full_syllables.push(GroundTruthSyllable {
            xmin: s_cur,
            xmax: total_duration,
            text: String::new(),
            pinyin: String::new(),
            tone: 0,
            phonetic: Some(String::new()),
            stress: Some(0),
            ..GroundTruthSyllable::default()
        });
    }

    let TrajectorySink {
        knots,
        mut phones_gt,
        mut events_gt,
        target_guide_segments,
        ..
    } = sink;

    if let Some(last_ph) = phones_gt.last_mut() {
        last_ph.xmax = total_duration;
    }
    if let Some(last_sy) = full_syllables.last_mut() {
        last_sy.xmax = total_duration;
    }
    events_gt.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    landmarks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut boundary_count = 0usize;
    let mut last_bnd = -1.0_f64;
    for i in 0..phones_gt.len().saturating_sub(1) {
        let t = phones_gt[i].xmax;
        if t <= 0.002 || t >= total_duration - 0.002 {
            continue;
        }
        if last_bnd >= 0.0 && t - last_bnd <= 0.001 {
            continue;
        }
        boundary_count += 1;
        last_bnd = t;
    }

    let seg_count = target_guide_segments.len();
    let target_guide = TargetGuide {
        segments: target_guide_segments,
        segment_count: Some(seg_count),
        boundary_count,
        summary: format!(
            "本题目标：切出 {seg_count} 个音段（共 {boundary_count} 条边界），静音与闭塞留空"
        ),
        rule_summary:
            "静音与清塞音闭塞留空，按音段顺序切出辅音释放/摩擦、元音核及韵尾边界（注意 /s/ 后清塞音去送气短 VOT 与词尾清浊前元音时长差异）"
                .to_string(),
    };

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref,
        vt_scale: plan_vt_scale,
        seed,
        noise_floor_db,
        knots,
        landmarks,
        stop_closures,
        consonants,
        ..SynthesisPlan::default()
    };

    let ground_truth = GroundTruth {
        duration: total_duration,
        syllables: full_syllables,
        phones: phones_gt,
        events: events_gt,
        target_guide,
    };

    Ok(CompileEnglishResult {
        plan,
        ground_truth,
        tokens,
        meta: CompileEnglishMeta {
            lang: "en".to_string(),
            voice,
            f0_ref,
            vt_scale,
            speed,
            syllable_count: active_syl_count,
        },
    })
}
