use klatt_types::{resolve_voice_profile, PhoneticsVoice, VoiceGender};

use crate::acoustic_tables::{
    StaticConsonantEntry, StaticVowelEntry, ASPIRATED_VOT_BY_BASE, BREATHY_VOT_BY_BASE,
    CONSONANT_ALIASES, IPA_CONSONANT_TABLE_FEMALE, IPA_VOWEL_TABLE_FEMALE, VOWEL_ALIASES,
};
use crate::types::{
    IpaConsonantAcousticSpec, IpaFormantQuad, IpaPhonationMode, IpaSegmentCategory,
    IpaVowelAcousticTarget, ParsedIpaSegment,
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
fn db_to_lin(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
pub fn blend_ipa_formants(a: IpaFormantQuad, b: IpaFormantQuad, w_b: f64) -> IpaFormantQuad {
    let w = clamp(w_b, 0.0, 1.0);
    let w_a = 1.0 - w;
    [
        a[0] * w_a + b[0] * w,
        a[1] * w_a + b[1] * w,
        a[2] * w_a + b[2] * w,
        a[3] * w_a + b[3] * w,
    ]
}

#[inline]
pub fn lookup_ipa_vowel_female(base: &str) -> Option<&'static StaticVowelEntry> {
    IPA_VOWEL_TABLE_FEMALE.iter().find(|e| e.base == base)
}

#[inline]
pub fn is_known_ipa_vowel_base(base: &str) -> bool {
    lookup_ipa_vowel_female(base).is_some()
}

#[inline]
pub fn lookup_ipa_consonant_female(base: &str) -> Option<&'static StaticConsonantEntry> {
    IPA_CONSONANT_TABLE_FEMALE.iter().find(|e| e.base == base)
}

fn normalize_vowel_base(base: &str) -> String {
    if is_known_ipa_vowel_base(base) {
        return base.to_string();
    }
    for &(k, v) in VOWEL_ALIASES {
        if k == base {
            return v.to_string();
        }
    }
    let stripped: String = base
        .chars()
        .filter(|&c| {
            let cp = c as u32;
            !((0x0300..=0x036F).contains(&cp) || (0x1DC0..=0x1DFF).contains(&cp))
        })
        .collect();
    if is_known_ipa_vowel_base(&stripped) {
        return stripped;
    }
    "ə".to_string()
}

fn split_click_accompaniment(base: &str) -> Option<(char, &'static str)> {
    let mut chars = base.chars().filter(|&c| c != '\u{0361}' && c != '\u{035C}');
    let first = chars.next()?;
    let second = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if !matches!(first, 'k' | 'ɡ' | 'g' | 'ŋ' | 'q' | 'ɢ' | 'ɴ') {
        return None;
    }
    let click = match second {
        'ʘ' => "ʘ",
        'ǀ' => "ǀ",
        'ǃ' => "ǃ",
        'ǂ' => "ǂ",
        'ǁ' => "ǁ",
        _ => return None,
    };
    Some((first, click))
}

/// Normalizes a consonant base symbol to a known key in `IPA_CONSONANT_TABLE_FEMALE`.
/// Returns `None` if the symbol is unrecognized (without falling back to `"t"`).
pub fn try_normalize_consonant_base(base: &str) -> Option<String> {
    if lookup_ipa_consonant_female(base).is_some() {
        return Some(base.to_string());
    }
    let no_tie: String = base
        .chars()
        .filter(|&c| c != '\u{0361}' && c != '\u{035C}')
        .collect();
    if lookup_ipa_consonant_female(&no_tie).is_some() {
        return Some(no_tie);
    }
    if let Some((_, click)) = split_click_accompaniment(&no_tie) {
        return Some(click.to_string());
    }
    for &(k, v) in CONSONANT_ALIASES {
        if k == base {
            return Some(v.to_string());
        }
    }
    for &(k, v) in CONSONANT_ALIASES {
        if k == no_tie {
            return Some(v.to_string());
        }
    }
    None
}

fn normalize_consonant_base(base: &str) -> String {
    try_normalize_consonant_base(base).unwrap_or_else(|| "t".to_string())
}

#[inline]
fn lookup_aspirated_vot(base: &str) -> Option<(f64, f64)> {
    for &(k, vot, ah) in ASPIRATED_VOT_BY_BASE {
        if k == base {
            return Some((vot, ah));
        }
    }
    None
}

#[inline]
fn lookup_breathy_vot(base: &str) -> Option<f64> {
    for &(k, vot) in BREATHY_VOT_BY_BASE {
        if k == base {
            return Some(vot);
        }
    }
    None
}

/// Public gender-based vowel acoustic resolver required by the Track 5 contract.
#[inline]
pub fn resolve_ipa_vowel_target(
    seg: &ParsedIpaSegment,
    gender: VoiceGender,
) -> IpaVowelAcousticTarget {
    let voice = match gender {
        VoiceGender::Female => PhoneticsVoice::Female,
        VoiceGender::Male => PhoneticsVoice::Male,
    };
    resolve_ipa_vowel_target_for_voice(seg, voice, 1.0)
}

/// Full 6-voice + `vtScale` vowel acoustic resolver used by `compiler` and `klatt-singing`.
pub fn resolve_ipa_vowel_target_for_voice(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> IpaVowelAcousticTarget {
    let profile = resolve_voice_profile(voice);
    let norm_base = normalize_vowel_base(&seg.base);
    let entry = lookup_ipa_vowel_female(&norm_base)
        .or_else(|| lookup_ipa_vowel_female("a"))
        .expect("IPA_VOWEL_TABLE_FEMALE contains 'a'");
    let mods = &seg.modifiers;

    let [mut f1, mut f2, mut f3, mut f4] = entry.f;
    let [mut b1, mut b2, b3, b4] = entry.bw;

    // 1. Secondary articulation & place diacritics in canonical female 1.0x Hz space
    if mods.centralized {
        f1 = 0.68 * f1 + 0.32 * 515.0;
        f2 = 0.68 * f2 + 0.32 * 1560.0;
        f3 = 0.68 * f3 + 0.32 * 2760.0;
    }
    if mods.mid_centralized {
        f1 = 0.75 * f1 + 0.25 * 515.0;
        f2 = 0.75 * f2 + 0.25 * 1560.0;
        f3 = 0.75 * f3 + 0.25 * 2760.0;
    }
    if mods.raised {
        f1 -= 65.0;
    }
    if mods.lowered {
        f1 += 65.0;
    }
    if mods.more_rounded {
        f2 *= 0.91;
        f3 *= 0.95;
    }
    if mods.less_rounded {
        f2 *= 1.08;
        f3 *= 1.03;
    }
    if mods.atr {
        f1 -= 45.0;
        f2 += 55.0;
    }
    if mods.rtr {
        f1 += 55.0;
        f2 -= 75.0;
    }
    if mods.advanced {
        f2 += 140.0;
        f3 += 45.0;
    }
    if mods.retracted {
        f2 -= 140.0;
        f3 -= 40.0;
    }
    if mods.dental {
        f2 = 0.85 * f2 + 0.15 * 1760.0;
    }
    if mods.labialized {
        f2 = (f2 * 0.83).min(0.72 * f2 + 0.28 * 860.0);
        f3 *= 0.90;
    }
    if mods.palatalized {
        if f2 < 2450.0 {
            f2 = f2 + 0.62 * (2450.0 - f2);
        }
        f3 = f3.max(0.75 * f3 + 0.25 * 3180.0);
    }
    if mods.velarized {
        f1 += 28.0;
        f2 = if f2 > 1050.0 {
            0.64 * 1050.0 + 0.36 * f2
        } else {
            f2 * 0.94
        };
    }
    if mods.pharyngealized {
        f1 = (f1 + 115.0).min(895.0);
        f2 = if f2 > 1080.0 {
            0.52 * f2 + 0.48 * 1080.0
        } else {
            f2 * 0.93
        };
    }
    if mods.rhotic || seg.base == "ɜ˞" || seg.base == "ə˞" || seg.base == "ɝ" || norm_base == "ɝ"
    {
        f3 = f3.min(0.86 * 1710.0 + 0.14 * f3.min(2050.0));
        f4 = f4.min(3660.0);
    }

    if mods.nasalized {
        if matches!(norm_base.as_str(), "ɛ" | "œ" | "e" | "ø") {
            f1 = (f1 + 48.0).min(760.0);
            f2 *= 0.94;
        } else if matches!(norm_base.as_str(), "ɔ" | "o") {
            f1 = f1.max(615.0);
            f2 = f2.min(940.0);
        } else if matches!(norm_base.as_str(), "a" | "ɑ" | "æ") {
            f1 = (f1 - 45.0).max(560.0);
            f2 *= 0.94;
        } else if matches!(norm_base.as_str(), "i" | "y" | "ɪ" | "ʏ") {
            f1 = (f1 + 58.0).min(460.0);
            f2 *= 0.95;
        } else if matches!(norm_base.as_str(), "u" | "ʊ") {
            f1 = (f1 + 52.0).min(465.0);
            f2 *= 0.95;
        } else if matches!(norm_base.as_str(), "ə" | "ʌ") {
            f1 = (f1 + 35.0).min(640.0);
        }
    }

    // Monotonic formant separation before tract scaling
    f1 = clamp(f1, 225.0, 940.0);
    f2 = clamp(f2, (f1 + 185.0).max(620.0), 3150.0);
    f3 = clamp(f3, (f2 + 210.0).max(1520.0), 3780.0);
    f4 = clamp(f4, (f3 + 320.0).max(3250.0), 4550.0);

    // 2. Fant non-uniform male pharynx/oral scaling + 6-voice profile + vtScale
    let is_back_rounded = (norm_base == "u" || norm_base == "o") && !mods.palatalized;
    let g_male: IpaFormantQuad = if profile.gender == VoiceGender::Male {
        [
            0.865,
            if is_back_rounded { 0.89 } else { 0.848 },
            0.868,
            0.858,
        ]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    let safe_vt = if vt_scale.is_finite() { vt_scale } else { 1.0 };
    let inv_vt = 1.0 / clamp(safe_vt, 0.70, 1.40);

    let formants: IpaFormantQuad = [
        f1 * g_male[0] * inv_vt * profile.formant_scale[0],
        f2 * g_male[1] * inv_vt * profile.formant_scale[1],
        f3 * g_male[2] * inv_vt * profile.formant_scale[2],
        f4 * g_male[3] * inv_vt * profile.formant_scale[3],
    ];

    // 3. Bandwidth damping & phonation / nasalization operators
    if mods.nasalized {
        b1 += 58.0;
        b2 += 26.0;
    }
    if mods.breathy || mods.voiceless {
        b1 += 42.0;
        b2 += 18.0;
    }
    let bw_gender = if profile.gender == VoiceGender::Male {
        0.91
    } else {
        1.0
    };
    let bandwidths: IpaFormantQuad = [
        b1 * bw_gender * profile.bw_scale[0],
        b2 * bw_gender * profile.bw_scale[1],
        b3 * bw_gender * profile.bw_scale[2],
        b4 * bw_gender * profile.bw_scale[3],
    ];

    let mut rd_delta = 0.0;
    let mut ah_min: f64 = 0.0;
    let mut creak_min = 0.0;
    let mut breathy_ah = 0.0;

    if mods.atr {
        rd_delta += 0.08;
    }
    if mods.rtr {
        rd_delta -= 0.08;
    }
    if mods.breathy {
        rd_delta += 0.54;
        ah_min = ah_min.max(0.54);
        breathy_ah = 0.52;
    }
    if mods.voiceless {
        rd_delta += 0.60;
        ah_min = ah_min.max(0.62);
    }
    if mods.creaky {
        creak_min = 0.58;
        rd_delta -= 0.16;
    }

    let raw_nas_zero_fem = if mods.nasalized {
        clamp(f1 * 1.48, 860.0, (0.56 * (f1 + f2)).max(980.0).min(1180.0))
    } else {
        480.0
    };
    let nas_scale = (if profile.gender == VoiceGender::Male {
        0.90
    } else {
        1.0
    }) * inv_vt
        * profile.formant_scale[0];

    let safe_len = if mods.length_mul.is_finite() {
        mods.length_mul
    } else {
        1.0
    };

    IpaVowelAcousticTarget {
        formants,
        bandwidths,
        w_nas: if mods.nasalized { 0.46 } else { 0.0 },
        nas_zero_hz: (raw_nas_zero_fem * nas_scale).round(),
        rd_delta,
        ah_min,
        creak_min,
        duration_mul: clamp(safe_len, 0.35, 3.0),
        breathy_ah,
        nas_zero_direct: mods.nasalized,
        nas_pole2_hz: if mods.nasalized {
            Some((1220.0 * nas_scale).round())
        } else {
            None
        },
        nas_zero2_hz: if mods.nasalized {
            Some((1980.0 * nas_scale).round())
        } else {
            None
        },
    }
}

/// Public gender-based consonant acoustic resolver required by the Track 5 contract.
#[inline]
pub fn resolve_ipa_consonant_spec(
    seg: &ParsedIpaSegment,
    gender: VoiceGender,
) -> IpaConsonantAcousticSpec {
    let voice = match gender {
        VoiceGender::Female => PhoneticsVoice::Female,
        VoiceGender::Male => PhoneticsVoice::Male,
    };
    resolve_ipa_consonant_spec_for_voice(seg, voice, 1.0, None)
}

/// Full 6-voice + `vtScale` + lookahead coarticulation consonant resolver.
pub fn resolve_ipa_consonant_spec_for_voice(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
    following_formants: Option<IpaFormantQuad>,
) -> IpaConsonantAcousticSpec {
    let profile = resolve_voice_profile(voice);
    let safe_vt = if vt_scale.is_finite() { vt_scale } else { 1.0 };
    let inv_vt = 1.0 / clamp(safe_vt, 0.70, 1.40);
    let norm_base = normalize_consonant_base(&seg.base);
    let click_accomp = split_click_accompaniment(&seg.base).map(|(a, _)| a);
    let is_click = matches!(norm_base.as_str(), "ʘ" | "ǀ" | "ǃ" | "ǂ" | "ǁ");
    let is_implosive = matches!(norm_base.as_str(), "ɓ" | "ɗ" | "ᶑ" | "ʄ" | "ɠ" | "ʛ");
    let base_spec = lookup_ipa_consonant_female(&norm_base)
        .or_else(|| lookup_ipa_consonant_female("t"))
        .expect("IPA_CONSONANT_TABLE_FEMALE contains 't'");
    let mods = &seg.modifiers;
    let intrinsic_dark_l = seg.base == "ɫ";

    let safe_len = if mods.length_mul.is_finite() {
        mods.length_mul
    } else {
        1.0
    };
    let len_mul = clamp(safe_len, 0.45, 2.6);
    let category = if seg.category == IpaSegmentCategory::Vowel {
        IpaSegmentCategory::Glide
    } else {
        base_spec.category
    };
    let is_stop_or_aff = matches!(
        category,
        IpaSegmentCategory::Stop | IpaSegmentCategory::Affricate
    );
    let is_glottal_stop = norm_base == "ʔ";

    // 1. Laryngeal voicing & 4-way VOT / phonation state machine
    let accomp_voiced = matches!(click_accomp, Some('ɡ' | 'g' | 'ɢ' | 'ŋ' | 'ɴ'));
    let voiced = !is_glottal_stop
        && !mods.voiceless
        && !mods.ejective
        && (base_spec.voiced || seg.voiced || mods.voiced_override || accomp_voiced);

    let mut phonation: IpaPhonationMode = base_spec.phonation;
    let mut closure_sec = base_spec.closure_sec * len_mul;
    let mut burst_sec = base_spec.burst_sec;
    let mut fric_sec = base_spec.fric_sec * len_mul;
    let mut vot_sec = base_spec.vot_sec;
    let hold_sec = base_spec.hold_sec * len_mul;
    let mut trans_sec = base_spec.trans_sec;
    let mut voiced_stop = if voiced { base_spec.voiced_stop } else { 0.0 };
    let mut voice_bar_av = if voiced { base_spec.voice_bar_av } else { 0.0 };
    let mut hold_av = if voiced { base_spec.hold_av } else { 0.0 };
    let mut ah_level = base_spec.ah_level;
    let mut onset_rd_delta = base_spec.onset_rd_delta;
    let mut f0_perturb_st = base_spec.f0_perturb_st;
    let mut burst_amp = base_spec.burst_amp;
    let mut fric_amp = base_spec.fric_amp;
    let mut voice_mod = if voiced { base_spec.voice_mod } else { 0.0 };
    let mut breathy_ah = if norm_base == "ɦ" { 0.26 } else { 0.0 };
    let mut transient_mode: Option<String> = if is_click {
        Some("click".to_string())
    } else if is_implosive {
        Some("implosive".to_string())
    } else {
        None
    };
    let implosive_crescendo_db: Option<f64> = if is_implosive && voiced {
        Some(13.5)
    } else {
        None
    };

    if mods.ejective {
        phonation = IpaPhonationMode::Creaky;
        voiced_stop = 0.0;
        voice_bar_av = 0.0;
        hold_av = 0.0;
        voice_mod = 0.0;
        ah_level = 0.0;
        vot_sec = if category == IpaSegmentCategory::Affricate {
            0.038
        } else {
            0.052
        };
        burst_amp = (burst_amp * 2.25).clamp(0.88, 1.15);
        onset_rd_delta = -0.26;
        f0_perturb_st = 0.72;
        transient_mode = Some("ejective".to_string());
    } else if mods.voiceless {
        phonation = IpaPhonationMode::Voiceless;
        voiced_stop = 0.0;
        voice_bar_av = 0.0;
        hold_av = 0.0;
        voice_mod = 0.0;
        ah_level = ah_level.max(0.36);
        onset_rd_delta = onset_rd_delta.max(0.16);
        f0_perturb_st = 0.30;
    } else if is_stop_or_aff && !is_glottal_stop {
        if voiced && (mods.breathy || mods.aspirated) {
            phonation = IpaPhonationMode::Breathy;
            voiced_stop = 0.12;
            voice_bar_av = 0.08;
            hold_av = 0.48;
            breathy_ah = 0.34;
            vot_sec = lookup_breathy_vot(&norm_base).unwrap_or(
                if category == IpaSegmentCategory::Affricate {
                    0.028
                } else {
                    0.040
                },
            );
            ah_level = 0.09;
            voice_mod = 0.80;
            if category == IpaSegmentCategory::Affricate {
                onset_rd_delta = 0.36;
                f0_perturb_st = -0.88;
                closure_sec = closure_sec.max(0.050 * len_mul);
                fric_sec = 0.046 * len_mul;
                burst_amp = base_spec.burst_amp * 0.72;
                fric_amp = clamp(base_spec.fric_amp * 0.62, 0.095, 0.120);
            } else {
                onset_rd_delta = 0.38;
                f0_perturb_st = -0.92;
                closure_sec = closure_sec.max(0.054 * len_mul);
                burst_amp = if norm_base == "b" || norm_base == "ᵐb" {
                    0.18
                } else {
                    base_spec.burst_amp * 0.72
                };
                fric_sec = 0.0;
                fric_amp = 0.0;
            }
        } else if voiced {
            phonation = if mods.creaky {
                IpaPhonationMode::Creaky
            } else {
                IpaPhonationMode::Voiced
            };
            if is_implosive {
                voiced_stop = base_spec.voiced_stop.max(0.94);
                voice_bar_av = base_spec.voice_bar_av.max(0.56);
                vot_sec = base_spec.vot_sec;
                onset_rd_delta = if mods.creaky {
                    -0.18
                } else {
                    base_spec.onset_rd_delta
                };
                f0_perturb_st = if mods.creaky {
                    0.80
                } else {
                    base_spec.f0_perturb_st
                };
            } else {
                voiced_stop = 0.88;
                voice_bar_av = 0.38;
                vot_sec = base_spec.vot_sec;
                onset_rd_delta = if mods.creaky { -0.18 } else { -0.04 };
                f0_perturb_st = if mods.creaky { -0.60 } else { -0.38 };
            }
        } else if mods.aspirated {
            phonation = IpaPhonationMode::Aspirated;
            let (asp_vot, asp_ah) = lookup_aspirated_vot(&norm_base).unwrap_or((0.068, 0.86));
            vot_sec = asp_vot;
            ah_level = asp_ah;
            if category == IpaSegmentCategory::Affricate {
                fric_sec = fric_sec.max(0.040 * len_mul);
                burst_amp = burst_amp.max(0.56);
                fric_amp = fric_amp.max(db_to_lin(-11.2));
            } else {
                burst_amp *= 1.18;
                fric_amp = fric_amp.max(db_to_lin(-16.0));
            }
            onset_rd_delta = 0.14;
            f0_perturb_st = 0.42;
        } else {
            phonation = IpaPhonationMode::Modal;
        }
    } else if mods.voiced_override && !base_spec.voiced && voiced {
        phonation = IpaPhonationMode::Voiced;
        hold_av = hold_av.max(0.58);
        voice_mod = voice_mod.max(0.84);
        f0_perturb_st = -0.35;
    } else if mods.breathy {
        phonation = IpaPhonationMode::Breathy;
        breathy_ah = if norm_base == "ɦ" { 0.26 } else { 0.36 };
        ah_level = if norm_base == "ɦ" {
            0.08
        } else {
            ah_level.max(0.12)
        };
        onset_rd_delta = if norm_base == "ɦ" {
            0.34
        } else {
            onset_rd_delta.max(0.36)
        };
        voice_mod = voice_mod.max(0.85);
        f0_perturb_st -= 0.45;
    } else if mods.aspirated && !voiced {
        phonation = IpaPhonationMode::Aspirated;
        ah_level = ah_level.max(0.68);
        onset_rd_delta = onset_rd_delta.max(0.14);
    } else if mods.creaky {
        phonation = IpaPhonationMode::Creaky;
        onset_rd_delta -= 0.18;
        f0_perturb_st -= 0.45;
    }

    // 2. Locus & secondary articulation operators in Female 1.0x Hz space
    let [mut lf1, mut lf2, mut lf3, mut lf4] = base_spec.locus;
    let mut locus_weight = base_spec.locus_weight;
    let mut bp_low = base_spec.bp_low;
    let mut bp_high = base_spec.bp_high;
    let mut zero_hz = base_spec.zero_hz;
    let mut peak1 = base_spec.peak1;
    let mut peak2 = base_spec.peak2;
    let mut jet_low = base_spec.jet_low;
    let mut soft_lp_hz = base_spec.soft_lp_hz;

    let is_male = profile.gender == VoiceGender::Male;
    let locus_scale_f1 = (if is_male { 0.865 } else { 1.0 }) * inv_vt * profile.formant_scale[0];
    let locus_scale_f2 = (if is_male { 0.848 } else { 1.0 }) * inv_vt * profile.formant_scale[1];
    let locus_scale_f3 = (if is_male { 0.868 } else { 1.0 }) * inv_vt * profile.formant_scale[2];
    let locus_scale_f4 = (if is_male { 0.858 } else { 1.0 }) * inv_vt * profile.formant_scale[3];

    let follow_fem: Option<IpaFormantQuad> = following_formants.map(|ff| {
        [
            ff[0] / locus_scale_f1,
            ff[1] / locus_scale_f2,
            ff[2] / locus_scale_f3,
            ff[3] / locus_scale_f4,
        ]
    });

    if let Some(ff) = follow_fem {
        let is_bilabial_coart = matches!(norm_base.as_str(), "p" | "b" | "ᵐb");
        let is_dorsal_velar = matches!(norm_base.as_str(), "k" | "ɡ" | "ᵑɡ");

        if locus_weight <= 0.01 {
            [lf1, lf2, lf3, lf4] = ff;
        } else if is_bilabial_coart
            && ff[1] > 1700.0
            && !mods.labialized
            && !mods.velarized
            && !mods.palatalized
        {
            lf2 = lf2.max(ff[1] * 0.62);
            lf3 = 0.45 * lf3 + 0.55 * ff[2];
            locus_weight = locus_weight.min(0.62);
            trans_sec = trans_sec.min(0.026);
        } else if norm_base == "m" && ff[1] > 1700.0 && !mods.palatalized {
            trans_sec = trans_sec.min(0.026);
        } else if norm_base == "x" || norm_base == "ɣ" {
            lf1 = 0.35 * lf1 + 0.65 * ff[0];
            lf2 = 0.28 * lf2 + 0.72 * ff[1];
            peak1 = clamp(0.35 * peak1 + 0.65 * ff[1], 920.0, 2050.0);
        } else if is_dorsal_velar {
            lf2 = 0.56 * lf2 + 0.44 * ff[1];
            lf3 = 0.78 * lf3 + 0.22 * ff[2];
            let f2_ratio = clamp(ff[1] / 1650.0, 0.68, 1.55);
            peak1 *= f2_ratio.powf(0.65);
            peak2 *= f2_ratio.powf(0.50);
            bp_low *= f2_ratio.powf(0.55);
            soft_lp_hz *= f2_ratio.powf(0.45);
        } else if norm_base == "ŋ" {
            // Velar nasal Sussman locus equation: high F2 + velar F3 pinch (never [w] dip!)
            lf2 = clamp(0.76 * ff[1] + 460.0, 1480.0, 2380.0);
            lf3 = clamp(0.65 * 2280.0 + 0.35 * ff[2], 2150.0, 2680.0);
        } else {
            // P2 Full-IPA Sussman locus equations (F2_onset = k * F2_V + c) across all remaining places
            let sussman_kc: Option<(f64, f64, bool)> = match norm_base.as_str() {
                // Bilabial (non-golden)
                "ɸ" | "β" | "ɓ" | "ʘ" => Some((0.72, 360.0, false)),
                // Labiodental
                "f" | "v" | "ɱ" | "ⱱ" | "ʋ" | "pf" | "bv" => Some((0.68, 460.0, false)),
                // Dental
                "θ" | "ð" | "tθ" | "dð" | "ǀ" => Some((0.44, 1040.0, false)),
                // Retroflex (preserve deep retroflex F3 dip)
                "ʈ" | "ɖ" | "ɳ" | "ɽ" | "ʂ" | "ʐ" | "ʈʂ" | "ɖʐ" | "ɻ" | "ɭ" | "ᶑ" => {
                    Some((0.40, 1040.0, false))
                }
                // Postalveolar
                "ʃ" | "ʒ" | "tʃ" | "dʒ" | "ǃ" => Some((0.46, 1140.0, false)),
                // Palatal / Alveolo-palatal
                "c" | "ɟ" | "ɲ" | "ʎ" | "ç" | "ʝ" | "cç" | "ɟʝ" | "ʄ" | "ǂ" | "ȶ" | "ȡ" | "ȵ"
                | "ȴ" => Some((0.30, 1820.0, false)),
                // Dorsal velar (extended)
                "kx" | "ɡɣ" | "ɠ" | "ʟ" | "ɰ" => Some((0.76, 420.0, true)),
                // Uvular (retracted grave)
                "q" | "ɢ" | "ɴ" | "χ" | "ʁ" | "ʀ" | "qχ" | "ʛ" => Some((0.34, 620.0, false)),
                // Pharyngeal & Epiglottal (high F1 constriction; ʕ keeps F2 >= 1420 Hz to avoid [wa])
                "ʕ" => Some((0.20, 1140.0, false)),
                "ħ" | "ʡ" | "ʜ" | "ʢ" => Some((0.22, 860.0, false)),
                // Labial-velar
                "kp" | "ɡb" | "ŋm" | "ʍ" => Some((0.48, 420.0, false)),
                // Lateral alveolar
                "ɬ" | "ɮ" | "tɬ" | "dɮ" | "ǁ" | "ɺ" => Some((0.38, 1060.0, false)),
                _ => None,
            };
            if let Some((k_slope, c_int, scale_velar_peaks)) = sussman_kc {
                let target_f2 = clamp(k_slope * ff[1] + c_int, 720.0, 2850.0);
                lf2 = 0.45 * lf2 + 0.55 * target_f2;
                if scale_velar_peaks {
                    let f2_ratio = clamp(ff[1] / 1650.0, 0.70, 1.50);
                    peak1 *= f2_ratio.powf(0.55);
                    peak2 *= f2_ratio.powf(0.45);
                }
            }
        }
    }

    if mods.dental {
        lf2 = 0.72 * lf2 + 0.28 * 1760.0;
        peak1 *= 0.92;
        peak2 *= 0.94;
    }
    if mods.advanced {
        lf2 += 120.0;
        peak1 *= 1.06;
        peak2 *= 1.05;
    }
    if mods.retracted {
        lf2 -= 125.0;
        lf3 -= 90.0;
        peak1 *= 0.92;
        peak2 *= 0.93;
    }
    if mods.labialized {
        lf2 = (lf2 * 0.80).min(0.68 * lf2 + 0.32 * 840.0);
        lf3 *= 0.90;
        bp_low *= 0.84;
        bp_high *= 0.88;
        peak1 *= 0.84;
        peak2 *= 0.86;
        if let Some(ref mut z) = zero_hz {
            *z *= 0.84;
        }
        if let Some(ref mut jl) = jet_low {
            *jl *= 0.84;
        }
        soft_lp_hz *= 0.86;
        trans_sec = trans_sec.max(0.044);
    }
    if mods.palatalized {
        lf2 = 0.24 * lf2 + 0.76 * 2450.0;
        lf3 = lf3.max(3080.0);
        peak1 = peak1.max(peak1 * 1.12);
        trans_sec = trans_sec.max(0.048);
    }
    if mods.velarized || intrinsic_dark_l {
        lf1 += 42.0;
        lf2 = 0.20 * lf2 + 0.80 * 1050.0;
        lf3 = lf3.min(2880.0);
        trans_sec = trans_sec.max(0.044);
    }
    if mods.pharyngealized {
        lf1 = (lf1 + 115.0).max(480.0);
        lf2 = 0.42 * lf2 + 0.58 * 1060.0;
        peak1 *= 0.88;
        trans_sec = trans_sec.max(0.046);
    }
    if mods.rhotic {
        lf3 = lf3.min(1710.0);
        lf4 = lf4.min(3660.0);
    }
    if mods.apical {
        lf3 = (lf3 - 120.0).max(1650.0);
        peak1 *= 0.94;
    }
    if mods.laminal {
        lf2 += 90.0;
        peak1 *= 1.05;
    }
    if mods.linguolabial {
        lf2 = 0.65 * lf2 + 0.35 * 1450.0;
        peak1 *= 0.86;
    }
    if matches!(click_accomp, Some('q' | 'ɢ' | 'ɴ')) {
        lf1 += 45.0;
        lf2 = 0.55 * lf2 + 0.45 * 1080.0;
    }

    // Supraglottal trill modulation (uvular scrape, aryepiglottic pharyngeal/epiglottal trill, Czech r̝)
    let (mut trill_mod_hz, mut trill_mod_depth): (Option<f64>, Option<f64>) =
        match norm_base.as_str() {
            "ʁ" => (Some(28.0), Some(0.42)),
            "χ" => (Some(29.0), Some(0.76)),
            "qχ" => (Some(28.0), Some(0.72)),
            "ʜ" => (Some(38.0), Some(0.84)),
            "ʕ" => (Some(48.0), Some(0.78)),
            "ʢ" => (Some(52.0), Some(0.86)),
            _ => (None, None),
        };
    if norm_base == "r" && mods.raised {
        // Czech raised fricative trill /r̝/: simultaneous alveolar trill + sibilant frication
        fric_amp = fric_amp.max(0.24);
        bp_low = 2100.0;
        bp_high = 6800.0;
        peak1 = 3100.0;
        peak2 = 4900.0;
        trill_mod_hz = Some(28.0);
        trill_mod_depth = Some(0.62);
    }

    // 3. Nasalization, click accompaniment & unreleased stop operators
    let mut w_nas = base_spec.w_nas;
    let mut nas_zero_hz = base_spec.nas_zero_hz;
    if matches!(click_accomp, Some('ŋ' | 'ɴ')) {
        w_nas = 0.88;
        nas_zero_hz = if click_accomp == Some('ɴ') {
            4100.0
        } else {
            3800.0
        };
    }
    if mods.nasalized {
        w_nas = w_nas.max(0.68);
        if base_spec.w_nas <= 0.01 && !matches!(click_accomp, Some('ŋ' | 'ɴ')) {
            nas_zero_hz = 480.0;
        }
    }

    if mods.unreleased {
        burst_sec = 0.0;
        burst_amp = 0.0;
        vot_sec = 0.0;
        if category == IpaSegmentCategory::Stop {
            fric_sec = 0.0;
            fric_amp = 0.0;
            ah_level = 0.0;
        }
    }

    // 4. Scale locus & turbulence frequencies to target speaker vocal tract
    let scaled_locus: IpaFormantQuad = [
        clamp(lf1, 200.0, 900.0) * locus_scale_f1,
        clamp(lf2, 580.0, 3150.0) * locus_scale_f2,
        clamp(lf3, 1500.0, 3750.0) * locus_scale_f3,
        clamp(lf4, 3200.0, 4500.0) * locus_scale_f4,
    ];

    let cons_freq_scale = (if is_male { 0.91 } else { 1.0 }) * inv_vt * profile.high_formant_scale;
    let scale_turb_hz = |hz: f64, lo: f64, hi: f64| -> f64 { clamp(hz * cons_freq_scale, lo, hi) };

    let scaled_bp_low = scale_turb_hz(bp_low, 220.0, 9200.0);
    let scaled_bp_high = scale_turb_hz(bp_high, scaled_bp_low + 350.0, 11600.0);
    let nas_scale = (if is_male { 0.90 } else { 1.0 }) * inv_vt * profile.formant_scale[0];
    let bw_male_scale = if is_male { 0.94 } else { 1.0 };

    // Place-specific lateral antiformant zero/pole (Hz)
    let lat_scale = (if is_male { 0.868 } else { 1.0 }) * inv_vt * profile.formant_scale[2];
    let (lat_zero_hz, lat_pole_hz) = if base_spec.w_lat > 0.01 || norm_base == "ǁ" {
        let (z_fem, p_fem) = if intrinsic_dark_l || (norm_base == "l" && mods.velarized) {
            (1580.0, 2480.0)
        } else {
            match norm_base.as_str() {
                "ɭ" => (1720.0, 2520.0),
                "ʎ" | "ȴ" => (3120.0, 3680.0),
                "ʟ" => (1480.0, 2380.0),
                "ɬ" | "ɮ" | "tɬ" | "dɮ" | "ǁ" => (2150.0, 2980.0),
                _ => (2260.0, 3080.0),
            }
        };
        (
            Some((z_fem * lat_scale).round()),
            Some((p_fem * lat_scale).round()),
        )
    } else {
        (None, None)
    };

    // Optional 3rd turbulence resonator peak for broadband clicks, laterals, uvulars, epiglottals, ɧ
    let (peak3, bw3, w3) = match norm_base.as_str() {
        "ɬ" | "ɮ" | "tɬ" | "dɮ" => (
            Some(scale_turb_hz(7400.0, 1200.0, 11800.0)),
            Some(1050.0 * bw_male_scale),
            Some(0.36),
        ),
        "χ" | "qχ" => (
            Some(scale_turb_hz(5200.0, 1200.0, 11800.0)),
            Some(1000.0 * bw_male_scale),
            Some(0.28),
        ),
        "ħ" | "ʜ" => (
            Some(scale_turb_hz(4800.0, 1200.0, 11800.0)),
            Some(920.0 * bw_male_scale),
            Some(0.32),
        ),
        "ɧ" => (
            Some(scale_turb_hz(5600.0, 1200.0, 11800.0)),
            Some(900.0 * bw_male_scale),
            Some(0.42),
        ),
        "ʘ" => (
            Some(scale_turb_hz(2900.0, 1200.0, 11800.0)),
            Some(480.0 * bw_male_scale),
            Some(0.08),
        ),
        "ǀ" => (
            Some(scale_turb_hz(2680.0, 1200.0, 11800.0)),
            Some(320.0 * bw_male_scale),
            Some(0.20),
        ),
        "ǃ" => (
            Some(scale_turb_hz(3250.0, 1200.0, 11800.0)),
            Some(420.0 * bw_male_scale),
            Some(0.06),
        ),
        "ǂ" => (
            Some(scale_turb_hz(4250.0, 1200.0, 11800.0)),
            Some(460.0 * bw_male_scale),
            Some(0.14),
        ),
        "ǁ" => (
            Some(scale_turb_hz(3850.0, 1200.0, 11800.0)),
            Some(340.0 * bw_male_scale),
            Some(0.24),
        ),
        _ => (None, None, None),
    };

    IpaConsonantAcousticSpec {
        base: norm_base,
        category,
        voiced,
        phonation,
        closure_sec,
        burst_sec,
        fric_sec,
        vot_sec,
        hold_sec,
        trans_sec,
        locus: scaled_locus,
        locus_weight,
        voiced_stop,
        voice_bar_av,
        hold_av,
        ah_level,
        onset_rd_delta,
        f0_perturb_st,
        w_nas,
        nas_zero_hz: (nas_zero_hz
            * if mods.nasalized
                && base_spec.w_nas <= 0.01
                && !matches!(click_accomp, Some('ŋ' | 'ɴ'))
            {
                1.0
            } else {
                nas_scale
            })
        .round(),
        w_lat: base_spec.w_lat,
        trill_rate_hz: base_spec.trill_rate_hz,
        burst_amp,
        fric_amp,
        voice_mod,
        use_jet_model: base_spec.use_jet_model,
        bp_low: scaled_bp_low,
        bp_high: scaled_bp_high,
        zero_hz: zero_hz.map(|z| scale_turb_hz(z, 260.0, 9600.0)),
        peak1: scale_turb_hz(peak1, 320.0, 10200.0),
        peak2: scale_turb_hz(peak2, 520.0, 11200.0),
        bw1: base_spec.bw1 * bw_male_scale,
        bw2: base_spec.bw2 * bw_male_scale,
        w1: base_spec.w1,
        w2: base_spec.w2,
        jet_mix: base_spec.jet_mix,
        jet_low: jet_low.map(|jl| scale_turb_hz(jl, 420.0, 9600.0)),
        jet_shelf_db: base_spec.jet_shelf_db,
        ear_dip_db: base_spec.ear_dip_db,
        hp_stages: base_spec.hp_stages,
        lp_stages: base_spec.lp_stages,
        soft_lp_hz: scale_turb_hz(soft_lp_hz, 1200.0, 11800.0),
        step_mix: base_spec.step_mix,
        lat_zero_hz,
        lat_pole_hz,
        transient_mode,
        peak3,
        bw3,
        w3,
        trill_mod_hz,
        trill_mod_depth,
        implosive_crescendo_db,
        breathy_ah,
        ejective: mods.ejective,
        nasal_release: mods.nasal_release,
        lateral_release: mods.lateral_release,
    }
}

/// Resolves syllabic sonorant nuclei (`[m̩, n̩, ŋ̩, l̩, ɹ̩, ɻ̩, ɲ̩, ɳ̩, ɴ̩]`) into `(IpaVowelAcousticTarget, w_lat)`.
pub fn resolve_syllabic_sonorant_target(
    seg: &ParsedIpaSegment,
    voice: PhoneticsVoice,
    vt_scale: f64,
) -> (IpaVowelAcousticTarget, f64) {
    let profile = resolve_voice_profile(voice);
    let c_spec = resolve_ipa_consonant_spec_for_voice(seg, voice, vt_scale, None);
    let bw_gender = if profile.gender == VoiceGender::Male {
        0.91
    } else {
        1.0
    };
    let mods = &seg.modifiers;
    let base_bw: IpaFormantQuad = [
        (76.0 + if mods.breathy { 40.0 } else { 0.0 }) * bw_gender * profile.bw_scale[0],
        104.0 * bw_gender * profile.bw_scale[1],
        148.0 * bw_gender * profile.bw_scale[2],
        218.0 * bw_gender * profile.bw_scale[3],
    ];
    let safe_len = if mods.length_mul.is_finite() {
        mods.length_mul
    } else {
        1.0
    };
    let target = IpaVowelAcousticTarget {
        formants: c_spec.locus,
        bandwidths: base_bw,
        w_nas: c_spec.w_nas,
        nas_zero_hz: c_spec.nas_zero_hz,
        rd_delta: (if mods.breathy { 0.50 } else { 0.04 }) - if mods.creaky { 0.16 } else { 0.0 },
        ah_min: if mods.voiceless {
            0.58
        } else if mods.breathy {
            0.48
        } else {
            0.0
        },
        creak_min: if mods.creaky { 0.58 } else { 0.0 },
        duration_mul: clamp(safe_len, 0.35, 3.0),
        breathy_ah: if mods.breathy { 0.32 } else { 0.0 },
        nas_zero_direct: false,
        nas_pole2_hz: None,
        nas_zero2_hz: None,
    };
    (target, c_spec.w_lat)
}
