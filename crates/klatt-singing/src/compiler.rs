//! P-Center Pre-Utterance Scheduler & Multilingual Singing Trajectory Compiler (`compiler`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/compiler.ts`.

use std::f64::consts::PI;

use klatt_dsp::extract_voice_print;
use klatt_english::{
    english_consonant_spec, english_vowel_def, english_vowel_formant_for_gender,
    EnglishConsonantKind,
};
use klatt_ipa::{IpaPhonationMode, IpaSegmentCategory};
use klatt_japanese::{
    japanese_consonant_spec_female, japanese_vowel_formant_by_gender, parse_word_to_moras,
    resolve_moraic_nasal_allophone, select_consonant_spec_key as select_ja_cons_key,
    select_vowel_key as select_ja_vowel_key, JapaneseConsonantType, JapaneseSyllableToken,
    JapaneseUnitType,
};
use klatt_mandarin::{
    blend_formants, consonant_spec_female, get_vowel_phone_ipa_for_syllable, select_initial_code,
    vowel_formant_by_gender, ConsonantMannerType,
};
use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruthEvent, GroundTruthPhone, PhoneticsVoice,
    SingingGroundTruth, SingingNoteGroundTruth, StopClosureInterval, SynthesisKnot, SynthesisPlan,
    VoiceGender, VoicePrintSetting, VoiceProfile,
};

use crate::acoustics::{
    compute_singing_bandwidths_for_style, compute_singing_expression, compute_singing_f5_cluster,
    compute_singing_glottal_params, tune_singing_formants, SingingExpressionParams,
    SingingExpressionState, SingingFormantQuad, SingingRegister, TuneSingingFormantsOptions,
};
use crate::automation::{
    compute_humanize_deltas_with_tempo, eval_automation_lane, TempoMapResolver,
};
use crate::english_lyrics::{
    apply_english_cross_beat_liaison, build_english_onset_cluster_plan, detect_singing_language,
    english_singing_extra_vowel, get_english_consonant_locus, is_english_closed_consonant_spec,
    is_melisma_lyric_token, resolve_english_note_lyrics, EnglishNoteKind,
    EnglishSingingConsonantItem, EnglishSingingSyllableSpec,
};
use crate::ipa_lyrics::{
    build_ipa_onset_cluster_plan, is_cross_language_ipa_note_lyric, parse_single_ipa_singing_lyric,
    resolve_inline_ipa_with_continuations, resolve_ipa_note_lyrics, IpaNoteKind,
    IpaSingingConsonantItem, IpaSingingSyllableSpec, ResolvedIpaSingingNoteItem,
};
use crate::japanese_lyrics::{
    resolve_japanese_singing_phrase, resolve_score_note_languages, JapaneseSingingNoteKind,
};
use crate::korean_lyrics::{resolve_korean_note_lyrics, KoreanNoteKind};
use crate::mandarin_singing::{compute_erhua_singing_split, resolve_mandarin_singing_lyrics};
use crate::pitch_model::{
    build_singing_pitch_contour_ext, CompiledPitchContour, OnsetPitchCategory, PitchContourExtras,
    PitchModelNoteSpec,
};
use crate::pitch_parser::{midi_to_hz, parse_pitch_to_midi, parse_singing_dsl};
use crate::sanitize::{clamp_f64, sanitize_transpose_semitones};
use crate::types::{
    CompileSingingMeta, CompileSingingResult, MandarinSingingToneMode, NotePitchInput,
    PitchOrnament, SingOptions, SingingLanguage, SingingNote, SingingScoreInput, SingingStyle,
    VibratoOverride, VocalAutomation, VocalScore,
};

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    clamp_f64(v, lo, hi)
}

#[inline]
fn cos_smooth(u: f64) -> f64 {
    0.5 - 0.5 * (PI * clamp(u, 0.0, 1.0)).cos()
}

#[inline]
fn db_to_gain(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[inline]
fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

#[inline]
fn is_geminate_token(s: &str) -> bool {
    matches!(s, "っ" | "ッ" | "Q" | "q")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubNoteKind {
    Lyric,
    Melisma,
    Rest,
    GeminateBeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JaOffglideKind {
    Hetero,
    Ei,
}

#[derive(Debug, Clone)]
struct JaSecondMoraSpec {
    cons: String,
    vowel: String,
    vowel_key: String,
    palatal_medial: bool,
    geminate: bool,
    syl_token: JapaneseSyllableToken,
    mora1_trailing_nasal: bool,
}

#[derive(Debug, Clone)]
struct SubSyllableSpec {
    lang: SingingLanguage,
    kind: SubNoteKind,
    display_text: String,
    phonetic_text: String,
    // Mandarin
    zh_initial: Option<String>,
    zh_final: Option<String>,
    zh_lexical_tone: Option<i32>,
    zh_medial_key: Option<String>,
    zh_nucleus_key: Option<String>,
    zh_offglide_key: Option<String>,
    zh_coda: Option<String>,
    zh_is_erhua: bool,
    zh_is_nasalized_erhua: bool,
    // Japanese
    ja_unit_type: Option<JapaneseUnitType>,
    ja_cons: Option<String>,
    ja_vowel: Option<String>,
    ja_vowel_key: Option<String>,
    ja_palatal_medial: bool,
    ja_geminate: bool,
    #[allow(dead_code)]
    ja_long_vowel: bool,
    ja_trailing_nasal: bool,
    ja_trailing_sokuon: bool,
    ja_offglide_vowel: Option<String>,
    ja_offglide_kind: Option<JaOffglideKind>,
    ja_second_mora: Option<JaSecondMoraSpec>,
    ja_syl_token: Option<JapaneseSyllableToken>,
    // English
    en_syl: Option<EnglishSingingSyllableSpec>,
    en_liaison_label: Option<String>,
    ko_liaison_label: Option<String>,
    // IPA
    ipa_syl: Option<IpaSingingSyllableSpec>,
}

impl SubSyllableSpec {
    fn empty(
        lang: SingingLanguage,
        kind: SubNoteKind,
        display: impl Into<String>,
        phon: impl Into<String>,
    ) -> Self {
        Self {
            lang,
            kind,
            display_text: display.into(),
            phonetic_text: phon.into(),
            zh_initial: None,
            zh_final: None,
            zh_lexical_tone: None,
            zh_medial_key: None,
            zh_nucleus_key: None,
            zh_offglide_key: None,
            zh_coda: None,
            zh_is_erhua: false,
            zh_is_nasalized_erhua: false,
            ja_unit_type: None,
            ja_cons: None,
            ja_vowel: None,
            ja_vowel_key: None,
            ja_palatal_medial: false,
            ja_geminate: false,
            ja_long_vowel: false,
            ja_trailing_nasal: false,
            ja_trailing_sokuon: false,
            ja_offglide_vowel: None,
            ja_offglide_kind: None,
            ja_second_mora: None,
            ja_syl_token: None,
            en_syl: None,
            en_liaison_label: None,
            ko_liaison_label: None,
            ipa_syl: None,
        }
    }
}

struct SingingJaNasalAllophone {
    phone_label: &'static str,
    vowel_key: &'static str,
    w_nas: f64,
    nas_zero_female: f64,
}

fn resolve_singing_ja_nasal_allophone(
    next_syl: Option<&JapaneseSyllableToken>,
) -> SingingJaNasalAllophone {
    let Some(next_syl) = next_syl else {
        return SingingJaNasalAllophone {
            phone_label: "ɴ",
            vowel_key: "N_uvular",
            w_nas: 0.82,
            nas_zero_female: 1180.0,
        };
    };
    if next_syl.unit_type != JapaneseUnitType::Cv {
        return SingingJaNasalAllophone {
            phone_label: "ɴ",
            vowel_key: "N_uvular",
            w_nas: 0.82,
            nas_zero_female: 1180.0,
        };
    }
    let c = next_syl.cons.as_str();
    if matches!(c, "p" | "pj" | "b" | "bj" | "m" | "mj") {
        return SingingJaNasalAllophone {
            phone_label: "m",
            vowel_key: "N_m",
            w_nas: 0.92,
            nas_zero_female: 790.0,
        };
    }
    if matches!(c, "tɕ" | "dʑ" | "ɲ" | "ɕ") {
        return SingingJaNasalAllophone {
            phone_label: "n",
            vowel_key: "N_np",
            w_nas: 0.90,
            nas_zero_female: 1640.0,
        };
    }
    if matches!(c, "t" | "d" | "n" | "ɾ" | "ɾj" | "ts" | "dz" | "s") {
        return SingingJaNasalAllophone {
            phone_label: "n",
            vowel_key: "N_n",
            w_nas: 0.90,
            nas_zero_female: 1520.0,
        };
    }
    if matches!(c, "k" | "kj" | "g" | "gj") {
        let front_velar = next_syl.vowel == "i" || c == "kj" || c == "gj";
        return SingingJaNasalAllophone {
            phone_label: "ŋ",
            vowel_key: if front_velar { "N_ng_i" } else { "N_ng" },
            w_nas: 0.90,
            nas_zero_female: 2180.0,
        };
    }
    SingingJaNasalAllophone {
        phone_label: "ɴ",
        vowel_key: "N_uvular",
        w_nas: 0.82,
        nas_zero_female: 1180.0,
    }
}

fn parse_japanese_lyric_note(raw_lyric: &str) -> SubSyllableSpec {
    let trimmed = raw_lyric.trim();
    if is_geminate_token(trimmed) {
        return SubSyllableSpec::empty(SingingLanguage::Ja, SubNoteKind::GeminateBeat, "っ", "Q");
    }

    let mut parse_target = trimmed;
    let mut explicit_trailing_sokuon = trimmed.ends_with('っ') || trimmed.ends_with('ッ');
    if !explicit_trailing_sokuon
        && trimmed.len() >= 3
        && (trimmed.ends_with('q') || trimmed.ends_with('Q'))
        && trimmed[..trimmed.len() - 1]
            .chars()
            .all(|c| c.is_ascii_alphabetic())
    {
        explicit_trailing_sokuon = true;
        parse_target = &trimmed[..trimmed.len() - 1];
    }

    let moras = parse_word_to_moras(parse_target);
    let Some(first) = moras.first() else {
        let mut s = SubSyllableSpec::empty(
            SingingLanguage::Ja,
            SubNoteKind::Lyric,
            if trimmed.is_empty() { "あ" } else { trimmed },
            "a",
        );
        s.ja_unit_type = Some(JapaneseUnitType::Cv);
        s.ja_cons = Some("zero".to_string());
        s.ja_vowel = Some("a".to_string());
        s.ja_vowel_key = Some("a".to_string());
        return s;
    };

    if first.unit_type == JapaneseUnitType::N {
        let n_trailing_sokuon = first.glottal_cut || explicit_trailing_sokuon;
        let disp = if n_trailing_sokuon {
            trimmed.to_string()
        } else if first.kana.is_empty() {
            "ん".to_string()
        } else {
            first.kana.clone()
        };
        let mut s = SubSyllableSpec::empty(
            SingingLanguage::Ja,
            SubNoteKind::Lyric,
            disp,
            if n_trailing_sokuon { "NQ" } else { "N" },
        );
        s.ja_unit_type = Some(JapaneseUnitType::N);
        s.ja_cons = Some("N".to_string());
        s.ja_vowel = Some(String::new());
        s.ja_vowel_key = Some("N_uvular".to_string());
        s.ja_trailing_sokuon = n_trailing_sokuon;
        s.ja_syl_token = Some(first.clone());
        return s;
    }

    let spec_key = select_ja_cons_key(&first.cons, &first.vowel);
    let spec = japanese_consonant_spec_female(spec_key);
    let v_key = select_ja_vowel_key(&first.cons, &first.vowel).to_string();
    let second_cv_idx = moras
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, m)| m.unit_type == JapaneseUnitType::Cv)
        .map(|(idx, _)| idx);

    if second_cv_idx.is_none() {
        let has_trailing_nasal = moras
            .iter()
            .skip(1)
            .any(|m| m.unit_type == JapaneseUnitType::N);
        let has_trailing_sokuon = first.glottal_cut
            || explicit_trailing_sokuon
            || (moras.len() > 1 && moras.last().unwrap().glottal_cut);
        let has_long_vowel = first.long || trimmed.contains('ー');
        let kana_no_cut = first.kana.trim_end_matches(['っ', 'ッ']);
        let is_ei_diphthong = first.vowel == "e"
            && first.long
            && !trimmed.contains('ー')
            && (first.romaji.to_ascii_lowercase().ends_with("ei")
                || kana_no_cut.ends_with('い')
                || kana_no_cut.ends_with('イ'));
        let has_multi_mora_tail =
            has_trailing_nasal || has_trailing_sokuon || has_long_vowel || is_ei_diphthong;
        let base_rom = if first.romaji.is_empty() {
            first.vowel.as_str()
        } else {
            first.romaji.as_str()
        };
        let phonetic_text = format!(
            "{base_rom}{}{}",
            if has_trailing_nasal { "n" } else { "" },
            if has_trailing_sokuon { "Q" } else { "" }
        );
        let disp = if has_multi_mora_tail {
            trimmed.to_string()
        } else if !first.kana.is_empty() {
            first.kana.clone()
        } else {
            trimmed.to_string()
        };

        let mut s =
            SubSyllableSpec::empty(SingingLanguage::Ja, SubNoteKind::Lyric, disp, phonetic_text);
        s.ja_unit_type = Some(JapaneseUnitType::Cv);
        s.ja_cons = Some(first.cons.clone());
        s.ja_vowel = Some(first.vowel.clone());
        s.ja_vowel_key = Some(v_key);
        s.ja_palatal_medial = spec.is_some_and(|sp| sp.palatal_glide);
        s.ja_geminate = first.geminate;
        s.ja_long_vowel = has_long_vowel;
        s.ja_trailing_nasal = has_trailing_nasal;
        s.ja_trailing_sokuon = has_trailing_sokuon;
        if is_ei_diphthong {
            s.ja_offglide_vowel = Some("i".to_string());
            s.ja_offglide_kind = Some(JaOffglideKind::Ei);
        }
        s.ja_syl_token = Some(first.clone());
        return s;
    }

    let second_cv_idx = second_cv_idx.unwrap();
    let second_cv = &moras[second_cv_idx];

    // Heterogeneous V1 + V2 vowel sequence (e.g. だい, かい, おい, うい, アイ, ハイ)
    if second_cv_idx == 1 && second_cv.cons == "zero" && !second_cv.geminate {
        let has_trailing_nasal = moras
            .iter()
            .skip(2)
            .any(|m| m.unit_type == JapaneseUnitType::N);
        let has_trailing_sokuon = second_cv.glottal_cut
            || explicit_trailing_sokuon
            || (moras.len() > 2 && moras.last().unwrap().glottal_cut);
        let r1 = if first.romaji.is_empty() {
            first.vowel.as_str()
        } else {
            first.romaji.as_str()
        };
        let r2 = if second_cv.romaji.is_empty() {
            second_cv.vowel.as_str()
        } else {
            second_cv.romaji.as_str()
        };
        let phonetic_text = format!(
            "{r1}{r2}{}{}",
            if has_trailing_nasal { "n" } else { "" },
            if has_trailing_sokuon { "Q" } else { "" }
        );
        let mut s = SubSyllableSpec::empty(
            SingingLanguage::Ja,
            SubNoteKind::Lyric,
            trimmed,
            phonetic_text,
        );
        s.ja_unit_type = Some(JapaneseUnitType::Cv);
        s.ja_cons = Some(first.cons.clone());
        s.ja_vowel = Some(first.vowel.clone());
        s.ja_vowel_key = Some(v_key);
        s.ja_palatal_medial = spec.is_some_and(|sp| sp.palatal_glide);
        s.ja_geminate = first.geminate;
        s.ja_long_vowel = false;
        s.ja_trailing_nasal = has_trailing_nasal;
        s.ja_trailing_sokuon = has_trailing_sokuon;
        s.ja_offglide_vowel = Some(second_cv.vowel.clone());
        s.ja_offglide_kind = Some(JaOffglideKind::Hetero);
        s.ja_syl_token = Some(first.clone());
        return s;
    }

    // Two-CV-mora auto-split (e.g. エム, ここ, らく, から, いっしょ)
    let mora1_trailing_nasal = moras[1..second_cv_idx]
        .iter()
        .any(|m| m.unit_type == JapaneseUnitType::N);
    let has_trailing_nasal = moras
        .iter()
        .skip(second_cv_idx + 1)
        .any(|m| m.unit_type == JapaneseUnitType::N);
    let has_trailing_sokuon = second_cv.glottal_cut
        || explicit_trailing_sokuon
        || (moras.len() > second_cv_idx + 1 && moras.last().unwrap().glottal_cut);
    let m2_spec_key = select_ja_cons_key(&second_cv.cons, &second_cv.vowel);
    let m2_spec = japanese_consonant_spec_female(m2_spec_key);
    let m2_vowel_key = select_ja_vowel_key(&second_cv.cons, &second_cv.vowel).to_string();
    let r1 = if first.romaji.is_empty() {
        first.vowel.as_str()
    } else {
        first.romaji.as_str()
    };
    let r2 = if second_cv.romaji.is_empty() {
        second_cv.vowel.as_str()
    } else {
        second_cv.romaji.as_str()
    };
    let phonetic_text = format!(
        "{r1}{}{r2}{}{}",
        if mora1_trailing_nasal { "n" } else { "" },
        if has_trailing_nasal { "n" } else { "" },
        if has_trailing_sokuon { "Q" } else { "" }
    );

    let mut s = SubSyllableSpec::empty(
        SingingLanguage::Ja,
        SubNoteKind::Lyric,
        trimmed,
        phonetic_text,
    );
    s.ja_unit_type = Some(JapaneseUnitType::Cv);
    s.ja_cons = Some(first.cons.clone());
    s.ja_vowel = Some(first.vowel.clone());
    s.ja_vowel_key = Some(v_key);
    s.ja_palatal_medial = spec.is_some_and(|sp| sp.palatal_glide);
    s.ja_geminate = first.geminate;
    s.ja_long_vowel = second_cv.long;
    s.ja_trailing_nasal = has_trailing_nasal;
    s.ja_trailing_sokuon = has_trailing_sokuon;
    s.ja_second_mora = Some(JaSecondMoraSpec {
        cons: second_cv.cons.clone(),
        vowel: second_cv.vowel.clone(),
        vowel_key: m2_vowel_key,
        palatal_medial: m2_spec.is_some_and(|sp| sp.palatal_glide),
        geminate: second_cv.geminate,
        syl_token: second_cv.clone(),
        mora1_trailing_nasal,
    });
    s.ja_syl_token = Some(first.clone());
    s
}

#[inline]
fn compute_short_note_agility_scale(note_dur_sec: f64) -> f64 {
    if !note_dur_sec.is_finite() || note_dur_sec >= 0.22 {
        return 1.0;
    }
    if note_dur_sec <= 0.090 {
        return 0.62;
    }
    let u = (0.22 - note_dur_sec) / (0.22 - 0.090);
    1.0 - 0.38 * cos_smooth(u)
}

#[inline]
fn compute_fast_voiceless_clarity_gain(style: SingingStyle, bpm: f64, note_dur_sec: f64) -> f64 {
    let mut boost_db = 0.0_f64;
    if matches!(
        style,
        SingingStyle::Pop | SingingStyle::Anime | SingingStyle::RockBelt
    ) && bpm >= 132.0
    {
        let u_tempo = clamp((bpm - 132.0) / 28.0, 0.0, 1.0);
        boost_db = boost_db.max(1.25 + 0.30 * u_tempo);
    }
    if style == SingingStyle::Anime {
        boost_db = boost_db.max(0.75);
    }
    if note_dur_sec < 0.16 {
        let u_short = clamp((0.16 - note_dur_sec) / 0.07, 0.0, 1.0);
        boost_db = boost_db.max(1.20 + 0.35 * cos_smooth(u_short));
    }
    if boost_db > 0.0 {
        db_to_gain(clamp(boost_db, 0.0, 1.58))
    } else {
        1.0
    }
}

#[derive(Debug, Clone)]
struct ScheduledSingingItem {
    #[allow(dead_code)]
    index: usize,
    beat_time: f64,
    nominal_end: f64,
    effective_end: f64,
    pre_utterance_sec: f64,
    midi: Option<f64>,
    f0_target_hz: f64,
    note_beats: f64,
    dynamics: f64,
    has_explicit_dynamics: bool,
    has_explicit_legato: bool,
    has_explicit_sigh: bool,
    legato: bool,
    portamento: bool,
    breath: bool,
    ornament: Option<bool>,
    sigh: Option<bool>,
    vibrato: Option<VibratoOverride>,
    consonant_velocity: f64,
    register: SingingRegister,
    breathiness: Option<f64>,
    tension: Option<f64>,
    growl: Option<f64>,
    ornaments: Option<Vec<PitchOrnament>>,
    pitch_bend_cents: Option<f64>,
    humanize_pre_breath: bool,
    spec: SubSyllableSpec,
    sustained_spec: Option<SubSyllableSpec>,
    defers_tail_to_melisma: bool,
    onset_category: OnsetPitchCategory,
    same_pitch_vowel_reonset: bool,
    auto_phrase_sigh: bool,
}

#[inline]
fn min_effective_duration_sec(kind: SubNoteKind, prev_dur: f64) -> f64 {
    let base_floor: f64 = match kind {
        SubNoteKind::Rest | SubNoteKind::GeminateBeat => 0.015,
        SubNoteKind::Lyric | SubNoteKind::Melisma => 0.032,
    };
    base_floor.min(prev_dur.max(0.0))
}

fn verify_scheduled_items_invariants(items: &[ScheduledSingingItem]) -> Result<(), String> {
    const EPS: f64 = 1e-9;
    for (i, it) in items.iter().enumerate() {
        let xmin = it.beat_time - it.pre_utterance_sec;
        if !it.beat_time.is_finite()
            || !it.effective_end.is_finite()
            || !it.pre_utterance_sec.is_finite()
        {
            return Err(format!(
                "scheduled item {i} has non-finite timing (beat_time={}, effective_end={}, pre={})",
                it.beat_time, it.effective_end, it.pre_utterance_sec
            ));
        }
        if it.pre_utterance_sec < -EPS {
            return Err(format!(
                "scheduled item {i} has negative pre_utterance_sec ({})",
                it.pre_utterance_sec
            ));
        }
        if xmin < -EPS {
            return Err(format!(
                "scheduled item {i} starts before t=0 (xmin={xmin})"
            ));
        }
        if it.effective_end + EPS < it.beat_time {
            return Err(format!(
                "scheduled item {i} has effective_end ({}) < beat_time ({})",
                it.effective_end, it.beat_time
            ));
        }
        if let Some(next) = items.get(i + 1) {
            let next_xmin = next.beat_time - next.pre_utterance_sec;
            if it.beat_time > next.beat_time + EPS {
                return Err(format!(
                    "scheduled items {i}->{}: beat_time inverted ({} > {})",
                    i + 1,
                    it.beat_time,
                    next.beat_time
                ));
            }
            if it.effective_end > next_xmin + EPS {
                return Err(format!(
                    "scheduled items {i}->{}: effective_end ({}) overlaps next xmin ({next_xmin})",
                    i + 1,
                    it.effective_end
                ));
            }
        }
    }
    Ok(())
}

fn verify_ground_truth_invariants(
    syllables: &[SingingNoteGroundTruth],
    phones: &[GroundTruthPhone],
) -> Result<(), String> {
    const EPS: f64 = 1e-9;
    for (i, s) in syllables.iter().enumerate() {
        if !s.xmin.is_finite() || !s.beat_time.is_finite() || !s.xmax.is_finite() {
            return Err(format!(
                "ground truth syllable {i} has non-finite timing (xmin={}, beat_time={}, xmax={})",
                s.xmin, s.beat_time, s.xmax
            ));
        }
        if s.xmin > s.beat_time + EPS || s.beat_time > s.xmax + EPS {
            return Err(format!(
                "ground truth syllable {i} has inverted boundaries (xmin={}, beat_time={}, xmax={})",
                s.xmin, s.beat_time, s.xmax
            ));
        }
        if let Some(next) = syllables.get(i + 1) {
            if s.beat_time > next.beat_time + EPS {
                return Err(format!(
                    "ground truth syllables {i}->{}: beat_time inverted ({} > {})",
                    i + 1,
                    s.beat_time,
                    next.beat_time
                ));
            }
            if s.xmax > next.xmin + EPS {
                return Err(format!(
                    "ground truth syllables {i}->{}: intervals overlap (xmax={} > next.xmin={})",
                    i + 1,
                    s.xmax,
                    next.xmin
                ));
            }
        }
    }
    for (i, p) in phones.iter().enumerate() {
        if !p.xmin.is_finite() || !p.xmax.is_finite() {
            return Err(format!(
                "ground truth phone {i} has non-finite timing (xmin={}, xmax={})",
                p.xmin, p.xmax
            ));
        }
        if p.xmin > p.xmax + EPS {
            return Err(format!(
                "ground truth phone {i} has inverted boundaries (xmin={} > xmax={})",
                p.xmin, p.xmax
            ));
        }
        if let Some(next) = phones.get(i + 1) {
            if p.xmax > next.xmin + EPS {
                return Err(format!(
                    "ground truth phones {i}->{}: intervals overlap (xmax={} > next.xmin={})",
                    i + 1,
                    p.xmax,
                    next.xmin
                ));
            }
        }
    }
    Ok(())
}

#[inline]
fn apply_safe_pre_utterance_scale(base_sec: f64, combined_scale: f64, floor_sec: f64) -> f64 {
    if base_sec <= 0.0 {
        return 0.0;
    }
    let min_safe = base_sec.min(floor_sec);
    min_safe.max(base_sec * combined_scale)
}

struct PreUtteranceEstimate {
    raw_pre_sec: f64,
    category: OnsetPitchCategory,
    starts_voiceless: bool,
}

fn estimate_raw_pre_utterance_sec(
    sub: &SubSyllableSpec,
    consonant_velocity: f64,
    prev_was_geminate_beat: bool,
    note_dur_sec: f64,
) -> PreUtteranceEstimate {
    let vel_scale = clamp(1.0 / clamp(consonant_velocity, 0.5, 3.2), 0.35, 1.65);
    let agility_scale = compute_short_note_agility_scale(note_dur_sec);
    let combined_scale = clamp(vel_scale * agility_scale, 0.30, 1.65);
    if sub.kind != SubNoteKind::Lyric {
        return PreUtteranceEstimate {
            raw_pre_sec: 0.0,
            category: OnsetPitchCategory::None,
            starts_voiceless: sub.kind == SubNoteKind::GeminateBeat,
        };
    }

    match sub.lang {
        SingingLanguage::Ipa | SingingLanguage::Ko => {
            let plan = build_ipa_onset_cluster_plan(sub.ipa_syl.as_ref(), 1.0);
            if plan.raw_pre_sec <= 0.0 {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: plan.category,
                    starts_voiceless: plan.starts_voiceless,
                };
            }
            let len = plan.segments.len();
            let is_single_tap =
                len == 1 && plan.segments[0].item.seg.category == IpaSegmentCategory::Tap;
            let has_affricate = plan
                .segments
                .iter()
                .any(|s| s.item.seg.category == IpaSegmentCategory::Affricate);
            let floor_sec = if is_single_tap {
                0.014
            } else if len >= 2 {
                0.019 + 0.008 * ((len - 1) as f64)
            } else if has_affricate {
                0.021
            } else {
                0.019
            };
            PreUtteranceEstimate {
                raw_pre_sec: apply_safe_pre_utterance_scale(
                    plan.raw_pre_sec,
                    combined_scale,
                    floor_sec,
                ),
                category: plan.category,
                starts_voiceless: plan.starts_voiceless,
            }
        }
        SingingLanguage::En => {
            let plan = build_english_onset_cluster_plan(sub.en_syl.as_ref(), 1.0);
            if plan.raw_pre_sec <= 0.0 {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: plan.category,
                    starts_voiceless: plan.starts_voiceless,
                };
            }
            let len = plan.segments.len();
            let is_single_tap = len == 1 && plan.segments[0].spec.kind == EnglishConsonantKind::Tap;
            let has_affricate = plan.segments.iter().any(|s| {
                matches!(
                    s.spec.kind,
                    EnglishConsonantKind::AffricateVoiceless
                        | EnglishConsonantKind::AffricateVoiced
                )
            });
            let floor_sec = if is_single_tap {
                0.014
            } else if len >= 2 {
                0.019 + 0.008 * ((len - 1) as f64)
            } else if has_affricate {
                0.021
            } else {
                0.019
            };
            PreUtteranceEstimate {
                raw_pre_sec: apply_safe_pre_utterance_scale(
                    plan.raw_pre_sec,
                    combined_scale,
                    floor_sec,
                ),
                category: plan.category,
                starts_voiceless: plan.starts_voiceless,
            }
        }
        SingingLanguage::Zh => {
            let ini = sub.zh_initial.as_deref().unwrap_or("");
            let fin = sub.zh_final.as_deref().unwrap_or("a");
            if ini.is_empty() {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Zero,
                    starts_voiceless: false,
                };
            }
            let code = select_initial_code(ini, fin);
            let sp = consonant_spec_female(code)
                .or_else(|| consonant_spec_female("glottal"))
                .unwrap();
            match sp.manner {
                ConsonantMannerType::StopUnasp => {
                    let base_sec =
                        sp.closure_sec.unwrap_or(0.044) * 0.90 + sp.vot_sec.unwrap_or(0.017);
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::StopAsp => {
                    let base_sec = sp.closure_sec.unwrap_or(0.044) * 0.88
                        + sp.burst_sec.unwrap_or(0.008)
                        + sp.asp_sec.unwrap_or(0.044) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.020,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::AffricateUnasp => {
                    let base_sec = sp.closure_sec.unwrap_or(0.042) * 0.88
                        + sp.burst_sec.unwrap_or(0.006)
                        + sp.fric_sec.unwrap_or(0.028) * 0.92;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.021,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::AffricateAsp => {
                    let base_sec = sp.closure_sec.unwrap_or(0.042) * 0.86
                        + sp.burst_sec.unwrap_or(0.006)
                        + sp.fric_sec.unwrap_or(0.028) * 0.88
                        + sp.asp_sec.unwrap_or(0.042) * 0.86;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.022,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::Fricative => {
                    let base_sec = sp.fric_sec.unwrap_or(0.092) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::GlottalFric => {
                    let base_sec = sp.fric_sec.unwrap_or(0.068) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                ConsonantMannerType::Nasal
                | ConsonantMannerType::Lateral
                | ConsonantMannerType::Approximant => {
                    let base_sec = sp.hold_sec.unwrap_or(0.062) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiced,
                        starts_voiceless: false,
                    }
                }
                ConsonantMannerType::Glide => {
                    let base_sec = sp.hold_sec.unwrap_or(0.038) * 0.85;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.018,
                        ),
                        category: OnsetPitchCategory::Zero,
                        starts_voiceless: false,
                    }
                }
                ConsonantMannerType::GlottalStop => PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Zero,
                    starts_voiceless: false,
                },
            }
        }
        SingingLanguage::Ja => {
            if sub.ja_unit_type == Some(JapaneseUnitType::N) {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Voiced,
                    starts_voiceless: false,
                };
            }
            let cons = sub.ja_cons.as_deref().unwrap_or("zero");
            let vowel = sub.ja_vowel.as_deref().unwrap_or("a");
            if cons == "zero" {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Zero,
                    starts_voiceless: false,
                };
            }
            let spec_key = select_ja_cons_key(cons, vowel);
            let Some(sp) = japanese_consonant_spec_female(spec_key) else {
                return PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Zero,
                    starts_voiceless: false,
                };
            };
            let is_gem = sub.ja_geminate || prev_was_geminate_beat;
            match sp.kind {
                JapaneseConsonantType::StopVoiceless => {
                    let cl = if prev_was_geminate_beat {
                        0.018
                    } else if is_gem {
                        0.095
                    } else {
                        sp.closure_sec.unwrap_or(0.042) * 0.88
                    };
                    let vot = if is_gem {
                        0.014
                    } else {
                        sp.vot_sec.unwrap_or(0.024) * 0.90
                    };
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            cl + vot,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                JapaneseConsonantType::StopVoiced => {
                    let base_sec =
                        sp.closure_sec.unwrap_or(0.036) * 0.86 + sp.vot_sec.unwrap_or(0.007);
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.018,
                        ),
                        category: OnsetPitchCategory::Voiced,
                        starts_voiceless: false,
                    }
                }
                JapaneseConsonantType::AffricateVoiceless => {
                    let cl = if prev_was_geminate_beat {
                        0.016
                    } else if is_gem {
                        0.088
                    } else {
                        sp.closure_sec.unwrap_or(0.034) * 0.86
                    };
                    let base_sec = cl + sp.fric_sec.unwrap_or(0.048) * 0.88 + 0.005;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.021,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                JapaneseConsonantType::AffricateVoiced => {
                    let cl = if prev_was_geminate_beat {
                        0.014
                    } else if is_gem {
                        0.082
                    } else {
                        0.018
                    };
                    let base_sec = cl + sp.fric_sec.unwrap_or(0.050) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.021,
                        ),
                        category: OnsetPitchCategory::Voiced,
                        starts_voiceless: false,
                    }
                }
                JapaneseConsonantType::FricativeSib
                | JapaneseConsonantType::FricativePalatal
                | JapaneseConsonantType::FricativeBilabial
                | JapaneseConsonantType::FricativeGlottal => {
                    let mul = if is_gem && !prev_was_geminate_beat {
                        1.45
                    } else {
                        0.88
                    };
                    let base_sec = sp.fric_sec.unwrap_or(0.074) * mul;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiceless,
                        starts_voiceless: true,
                    }
                }
                JapaneseConsonantType::Nasal => {
                    let base_sec = sp.hold_sec.unwrap_or(0.054) * 0.88;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.019,
                        ),
                        category: OnsetPitchCategory::Voiced,
                        starts_voiceless: false,
                    }
                }
                JapaneseConsonantType::Tap => PreUtteranceEstimate {
                    raw_pre_sec: apply_safe_pre_utterance_scale(0.022, combined_scale, 0.014),
                    category: OnsetPitchCategory::Voiced,
                    starts_voiceless: false,
                },
                JapaneseConsonantType::Glide => {
                    let base_sec = sp.hold_sec.unwrap_or(0.038) * 0.86;
                    PreUtteranceEstimate {
                        raw_pre_sec: apply_safe_pre_utterance_scale(
                            base_sec,
                            combined_scale,
                            0.018,
                        ),
                        category: OnsetPitchCategory::Zero,
                        starts_voiceless: false,
                    }
                }
                _ => PreUtteranceEstimate {
                    raw_pre_sec: 0.0,
                    category: OnsetPitchCategory::Zero,
                    starts_voiceless: false,
                },
            }
        }
    }
}

struct KnotProps {
    f0: f64,
    av: f64,
    rd: f64,
    ah: f64,
    breathy_ah: f64,
    tilt_db: Option<f64>,
    w_nas: f64,
    nas_zero_hz: Option<f64>,
    w_lat: f64,
    voiced_stop: f64,
    creak: f64,
    creak_irregularity: Option<f64>,
    subharmonic_mix: Option<f64>,
    oq_override: Option<f64>,
    f5: Option<f64>,
    bw5: Option<f64>,
    formants: SingingFormantQuad,
    bw: Option<SingingFormantQuad>,
}

impl KnotProps {
    fn simple(f0: f64, av: f64, rd: f64, formants: SingingFormantQuad) -> Self {
        Self {
            f0,
            av,
            rd,
            ah: 0.0,
            breathy_ah: 0.0,
            tilt_db: None,
            w_nas: 0.0,
            nas_zero_hz: None,
            w_lat: 0.0,
            voiced_stop: 0.0,
            creak: 0.0,
            creak_irregularity: None,
            subharmonic_mix: None,
            oq_override: None,
            f5: None,
            bw5: None,
            formants,
            bw: None,
        }
    }
}

struct JaConsonantSpanResult {
    onset_locus_form: Option<SingingFormantQuad>,
    onset_locus_weight: f64,
    onset_trans_sec: f64,
    onset_ah_carry: f64,
    is_nasal_onset: bool,
    ini_nas_zero: f64,
}

struct JaConsonantSpanParams {
    cons: String,
    vowel: String,
    ja_geminate: bool,
    prev_was_gem: bool,
    t_start: f64,
    t_end: f64,
    dynamics: f64,
    target_vowel_form: SingingFormantQuad,
    next_vowel_dur: f64,
    fast_gain: f64,
    is_intervocalic_internal: bool,
}

struct ZhOrJaRimeSpanConfig<'a> {
    is_melisma_span: bool,
    t_span_start: f64,
    t_span_end: f64,
    onset_cat: OnsetPitchCategory,
    onset_loc_form: Option<SingingFormantQuad>,
    onset_loc_weight: f64,
    onset_tr_sec: f64,
    onset_ah: f64,
    nasal_onset: bool,
    nasal_onset_zero_hz: f64,
    has_medial: bool,
    medial_key: Option<&'a str>,
    nucleus_key: &'a str,
    vowel_phone_label: &'a str,
    has_zh_offglide: bool,
    zh_offglide_key: Option<&'a str>,
    zh_is_erhua: bool,
    zh_is_nasalized_erhua: bool,
    ja_offglide_vowel: Option<&'a str>,
    ja_offglide_kind: Option<JaOffglideKind>,
    has_zh_nasal_coda: bool,
    zh_coda_kind: Option<&'a str>,
    has_ja_trailing_nasal: bool,
    has_ja_trailing_sokuon: bool,
    next_ja_syl_for_tail: Option<&'a JapaneseSyllableToken>,
    span_next_is_voiced: bool,
    is_phrase_end_span: bool,
    has_next_score_item: bool,
    span_same_pitch_vowel_reonset: bool,
    span_next_same_pitch_vowel_reonset: bool,
    auto_phrase_sigh: bool,
    register: SingingRegister,
    breathiness: Option<f64>,
    tension: Option<f64>,
    growl: Option<f64>,
}

struct SingingPlanBuilder<'a> {
    lang: SingingLanguage,
    gender: VoiceGender,
    style: SingingStyle,
    f1_tracking: bool,
    f0_ref: f64,
    vt_scale: f64,
    inv_vt: f64,
    lead_sil: f64,
    tempo_resolver: &'a TempoMapResolver,
    automation: Option<&'a VocalAutomation>,
    active_ornament_release: Option<(f64, f64)>,
    active_humanize_breath_window: Option<(f64, f64)>,
    profile: &'static VoiceProfile,
    locus_base_scale: f64,
    cons_freq_scale: f64,
    base_rd: f64,
    rd_bias: f64,
    bw_base: [f64; 4],
    open_glot_bw1: f64,
    open_glot_bw2: f64,
    nas_zero_n: f64,
    nas_zero_ng: f64,
    pitch_contour: &'a CompiledPitchContour,
    knots: Vec<SynthesisKnot>,
    landmarks: Vec<f64>,
    stop_closures: Vec<StopClosureInterval>,
    consonants: Vec<ConsonantDescriptor>,
    phones_gt: Vec<GroundTruthPhone>,
    events_gt: Vec<GroundTruthEvent>,
    prev_formants: SingingFormantQuad,
    prev_ended_voiced: bool,
    prev_ended_with_nasal: bool,
    prev_end_av: f64,
}

impl<'a> SingingPlanBuilder<'a> {
    fn get_raw_speech_formants(&self, key: &str) -> SingingFormantQuad {
        let src = match self.lang {
            SingingLanguage::Zh => vowel_formant_by_gender(self.gender, key)
                .or_else(|| vowel_formant_by_gender(self.gender, "a_mid"))
                .unwrap_or([850.0, 1480.0, 2980.0, 4120.0]),
            SingingLanguage::Ja => japanese_vowel_formant_by_gender(self.gender, key)
                .or_else(|| japanese_vowel_formant_by_gender(self.gender, "a"))
                .unwrap_or([820.0, 1420.0, 2860.0, 4050.0]),
            SingingLanguage::Ko => klatt_korean::korean_vowel_formant_by_gender(self.gender, key)
                .or_else(|| klatt_korean::korean_vowel_formant_by_gender(self.gender, "a"))
                .unwrap_or([830.0, 1420.0, 2960.0, 4100.0]),
            SingingLanguage::En | SingingLanguage::Ipa => {
                english_vowel_formant_for_gender(self.gender, key)
                    .or_else(|| english_singing_extra_vowel(self.gender, key))
                    .or_else(|| english_vowel_formant_for_gender(self.gender, "AA"))
                    .unwrap_or([780.0, 1240.0, 2760.0, 3980.0])
            }
        };
        let [pf1, pf2, pf3, pf4] = self.profile.formant_scale;
        [
            src[0] * self.inv_vt * pf1,
            src[1] * self.inv_vt * pf2,
            src[2] * self.inv_vt * pf3,
            src[3] * self.inv_vt * pf4,
        ]
    }

    fn get_raw_speech_formants_for_lang(
        &self,
        sub_lang: SingingLanguage,
        key: &str,
    ) -> SingingFormantQuad {
        let src = match sub_lang {
            SingingLanguage::Ko => klatt_korean::korean_vowel_formant_by_gender(self.gender, key)
                .or_else(|| klatt_korean::korean_vowel_formant_by_gender(self.gender, "a"))
                .unwrap_or([830.0, 1420.0, 2960.0, 4100.0]),
            SingingLanguage::Zh => vowel_formant_by_gender(self.gender, key)
                .or_else(|| vowel_formant_by_gender(self.gender, "a_mid"))
                .unwrap_or([850.0, 1480.0, 2980.0, 4120.0]),
            SingingLanguage::Ja => japanese_vowel_formant_by_gender(self.gender, key)
                .or_else(|| japanese_vowel_formant_by_gender(self.gender, "a"))
                .unwrap_or([820.0, 1420.0, 2860.0, 4050.0]),
            SingingLanguage::En | SingingLanguage::Ipa => {
                english_vowel_formant_for_gender(self.gender, key)
                    .or_else(|| english_singing_extra_vowel(self.gender, key))
                    .or_else(|| english_vowel_formant_for_gender(self.gender, "AA"))
                    .unwrap_or([780.0, 1240.0, 2760.0, 3980.0])
            }
        };
        let [pf1, pf2, pf3, pf4] = self.profile.formant_scale;
        [
            src[0] * self.inv_vt * pf1,
            src[1] * self.inv_vt * pf2,
            src[2] * self.inv_vt * pf3,
            src[3] * self.inv_vt * pf4,
        ]
    }

    fn get_primary_speech_formants(
        &self,
        sub: Option<&SubSyllableSpec>,
        for_melisma: bool,
    ) -> SingingFormantQuad {
        let Some(sub) = sub else {
            let def_key = match self.lang {
                SingingLanguage::Zh => "a_mid",
                SingingLanguage::Ja => "a",
                SingingLanguage::Ko => "a",
                SingingLanguage::En | SingingLanguage::Ipa => "AA",
            };
            return self.get_raw_speech_formants(def_key);
        };
        match sub.lang {
            SingingLanguage::Ipa | SingingLanguage::Ko => {
                if let Some(ref ipa_syl) = sub.ipa_syl {
                    return ipa_syl.primary_vowel_target.formants;
                }
                self.get_raw_speech_formants_for_lang(SingingLanguage::En, "AA")
            }
            SingingLanguage::Zh => {
                let k = if for_melisma {
                    sub.zh_nucleus_key.as_deref().unwrap_or("a_mid")
                } else {
                    sub.zh_medial_key
                        .as_deref()
                        .or(sub.zh_nucleus_key.as_deref())
                        .unwrap_or("a_mid")
                };
                self.get_raw_speech_formants_for_lang(SingingLanguage::Zh, k)
            }
            SingingLanguage::Ja => {
                if for_melisma {
                    if let Some(ref m2) = sub.ja_second_mora {
                        return self
                            .get_raw_speech_formants_for_lang(SingingLanguage::Ja, &m2.vowel_key);
                    }
                }
                let k = sub.ja_vowel_key.as_deref().unwrap_or("a");
                self.get_raw_speech_formants_for_lang(SingingLanguage::Ja, k)
            }
            SingingLanguage::En => {
                let k = sub
                    .en_syl
                    .as_ref()
                    .map(|s| s.primary_vowel_key.as_str())
                    .unwrap_or("AA");
                self.get_raw_speech_formants_for_lang(SingingLanguage::En, k)
            }
        }
    }

    #[inline]
    fn scale_locus(&self, loc: [f64; 4]) -> SingingFormantQuad {
        let [pf1, pf2, pf3, pf4] = self.profile.formant_scale;
        [
            loc[0] * self.locus_base_scale * pf1,
            loc[1] * self.locus_base_scale * pf2,
            loc[2] * self.locus_base_scale * pf3,
            loc[3] * self.locus_base_scale * pf4,
        ]
    }

    #[inline]
    fn tune_closed_english_formants(
        &self,
        raw_loc: [f64; 4],
        f0_hz: f64,
        dynamics: f64,
        vib_signal: f64,
    ) -> SingingFormantQuad {
        let mut t = tune_singing_formants(&TuneSingingFormantsOptions {
            base_formants: raw_loc,
            f0_hz,
            dynamics: dynamics.min(0.65),
            gender: self.gender,
            style: self.style,
            f1_tracking: false,
            vib_signal,
        });
        let f1_lo = if self.gender == VoiceGender::Male {
            195.0
        } else {
            220.0
        };
        t[0] = clamp(t[0], f1_lo, 358.0);
        t
    }

    #[inline]
    fn beat_at_sec(&self, t_sec: f64) -> f64 {
        self.tempo_resolver
            .sec_to_beat((t_sec - self.lead_sil).max(0.0))
    }

    #[inline]
    fn compute_note_expression(
        &self,
        t_k: f64,
        f0_hz: f64,
        dyn_val: f64,
        vib_signal: f64,
        rd_delta: f64,
        register: SingingRegister,
        breathiness: Option<f64>,
        tension: Option<f64>,
        growl: Option<f64>,
    ) -> SingingExpressionState {
        // Sample continuous P2 `VocalAutomation` lanes at `(beat, t_sec)`
        let (
            eff_dyn,
            eff_breathiness,
            eff_tension,
            eff_growl,
            extra_tension_rd,
            extra_tension_tilt,
        ) = if let Some(auto) = self.automation {
            let beat = self.beat_at_sec(t_k);
            let d = auto
                .dynamics
                .as_ref()
                .and_then(|l| eval_automation_lane(l, beat, t_k))
                .map(|v| clamp(v, 0.08, 1.05))
                .unwrap_or(dyn_val);
            let br = auto
                .breathiness
                .as_ref()
                .and_then(|l| eval_automation_lane(l, beat, t_k))
                .map(|ab| clamp(breathiness.unwrap_or(0.0) + ab, 0.0, 1.0))
                .or(breathiness);
            let auto_t = auto
                .tension
                .as_ref()
                .and_then(|l| eval_automation_lane(l, beat, t_k))
                .map(|v| clamp(v, -1.0, 1.0));
            let tn = auto_t
                .map(|at| clamp(tension.unwrap_or(0.0) + at, -1.0, 1.0))
                .or(tension);
            // Allow automated tension full expressive Rd span [-0.55, +0.75] & tilt coupling
            let (et_rd, et_tilt) = match auto_t {
                Some(at) if at >= 0.0 => (-0.19 * at, -1.25 * at),
                Some(at) => (-0.39 * at, -1.45 * at),
                None => (0.0, 0.0),
            };
            let gr = auto
                .growl
                .as_ref()
                .and_then(|l| eval_automation_lane(l, beat, t_k))
                .map(|ag| clamp(growl.unwrap_or(0.0) + ag, 0.0, 1.0))
                .or(growl);
            (d, br, tn, gr, et_rd, et_tilt)
        } else {
            (dyn_val, breathiness, tension, growl, 0.0, 0.0)
        };

        // ~45° phase lag behind FM (~22 ms at 5.6 Hz) for organic AM & spectral-tilt vibrato
        let vib_lag = self
            .pitch_contour
            .sample_at((t_k - 0.022).max(0.0))
            .vib_signal;
        let mut st = compute_singing_expression(&SingingExpressionParams {
            f0_hz,
            f0_ref: self.f0_ref,
            dynamics: eff_dyn,
            gender: self.gender,
            base_rd: self.base_rd,
            style: self.style,
            vib_signal,
            vib_lag_signal: vib_lag,
            rd_delta: rd_delta + extra_tension_rd,
            register,
            breathiness: eff_breathiness,
            tension: eff_tension,
            growl: eff_growl,
        });
        if extra_tension_tilt.abs() > 1e-6 {
            st.tilt_db = clamp(st.tilt_db + extra_tension_tilt, -10.0, 18.0);
        }
        st
    }

    #[inline]
    fn singing_bw(&self, f0_hz: f64, track_f1: bool) -> [f64; 4] {
        compute_singing_bandwidths_for_style(self.bw_base, f0_hz, self.gender, self.style, track_f1)
    }

    fn push_knot(&mut self, raw_t: f64, mut props: KnotProps) {
        let min_t = self.knots.last().map(|k| k.t + 1e-4).unwrap_or(0.0);
        let t = raw_t.max(min_t);

        // Dynamic `vt_scale` automation scales formants smoothly across time
        let mut eff_inv_vt = self.inv_vt;
        if let Some(vt_lane) = self.automation.and_then(|a| a.vt_scale.as_ref()) {
            let beat = self.beat_at_sec(t);
            if let Some(vt_auto) = eval_automation_lane(vt_lane, beat, t) {
                let vt_clamped = clamp(vt_auto, 0.78, 1.25);
                eff_inv_vt = 1.0 / vt_clamped;
                let ratio = self.vt_scale / vt_clamped;
                if (ratio - 1.0).abs() > 1e-5 {
                    let mut f = [
                        clamp(props.formants[0] * ratio, 175.0, 1250.0),
                        clamp(props.formants[1] * ratio, 520.0, 3200.0),
                        clamp(props.formants[2] * ratio, 1450.0, 4400.0),
                        clamp(props.formants[3] * ratio, 2300.0, 5600.0),
                    ];
                    if f[1] < f[0] + 170.0 {
                        f[1] = f[0] + 170.0;
                    }
                    if f[2] < f[1] + 210.0 {
                        f[2] = f[1] + 210.0;
                    }
                    if f[3] < f[2] + 230.0 {
                        f[3] = f[2] + 230.0;
                    }
                    props.formants = f;
                    if let Some(f5) = props.f5 {
                        props.f5 = Some(clamp(f5 * ratio, f[3] + 220.0, 6800.0));
                    }
                }
            }
        }

        // Gentle breathy release coupling on FallOff / Doit ornament glide window
        if let Some((t_rel0, t_rel1)) = self.active_ornament_release {
            if t >= t_rel0 && t_rel1 > t_rel0 + 1e-4 && props.av > 0.02 {
                let u = cos_smooth(clamp((t - t_rel0) / (t_rel1 - t_rel0), 0.0, 1.0));
                props.rd += 0.20 * u;
                props.breathy_ah += 0.10 * u;
                props.av *= 1.0 - 0.55 * u;
            }
        }

        // Optional humanized phrase-onset subtle breath touch
        if let Some((t_hb0, t_hb1)) = self.active_humanize_breath_window {
            if t >= t_hb0 && t <= t_hb1 && t_hb1 > t_hb0 + 1e-4 && props.av > 0.02 {
                let u = 1.0 - cos_smooth(clamp((t - t_hb0) / (t_hb1 - t_hb0), 0.0, 1.0));
                props.breathy_ah += 0.045 * u;
            }
        }

        let bws = props.bw.unwrap_or(self.bw_base);
        let w_nas_clamped = clamp(props.w_nas, 0.0, 1.0);
        let bah_clamped = clamp(props.breathy_ah, 0.0, 1.0);
        let f5_pair = match (props.f5, props.bw5) {
            (Some(f5), Some(bw5)) => Some((f5, bw5)),
            _ if props.av > 0.08 => {
                compute_singing_f5_cluster(self.gender, self.style, eff_inv_vt, props.formants[3])
            }
            _ => None,
        };
        self.knots.push(SynthesisKnot {
            t,
            f0: Some(props.f0),
            av: Some(clamp(props.av, 0.0, 1.15)),
            rd: Some(clamp(props.rd + self.rd_bias, 0.35, 3.0)),
            ah: Some(clamp(props.ah, 0.0, 1.1)),
            breathy_ah: if bah_clamped > 1e-4 {
                Some(bah_clamped)
            } else {
                None
            },
            tilt_db: props.tilt_db.map(|v| clamp(v, -12.0, 20.0)),
            w_nas: Some(w_nas_clamped),
            nas_zero_hz: Some(props.nas_zero_hz.unwrap_or(self.nas_zero_n)),
            nas_zero_direct: if w_nas_clamped > 1e-4 {
                Some(true)
            } else {
                None
            },
            w_lat: Some(clamp(props.w_lat, 0.0, 1.0)),
            voiced_stop: Some(clamp(props.voiced_stop, 0.0, 1.0)),
            creak: Some(clamp(props.creak, 0.0, 1.0)),
            creak_irregularity: props.creak_irregularity,
            subharmonic_mix: props.subharmonic_mix,
            oq_override: props.oq_override,
            f1: Some(props.formants[0]),
            f2: Some(props.formants[1]),
            f3: Some(props.formants[2]),
            f4: Some(props.formants[3]),
            f5: f5_pair.map(|p| p.0),
            bw1: Some(bws[0]),
            bw2: Some(bws[1]),
            bw3: Some(bws[2]),
            bw4: Some(bws[3]),
            bw5: f5_pair.map(|p| p.1),
            ..Default::default()
        });
    }

    fn add_phone(&mut self, xmin: f64, xmax: f64, text: &str, role: &str) {
        if xmax - xmin < 1e-4 {
            return;
        }
        if let Some(last) = self.phones_gt.last_mut() {
            if xmin > last.xmax + 1e-4 {
                if last.role == "silence" && last.text.is_empty() {
                    last.xmax = xmin;
                } else {
                    let prev_end = last.xmax;
                    self.phones_gt.push(GroundTruthPhone {
                        xmin: prev_end,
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
            self.phones_gt.push(GroundTruthPhone {
                xmin: start,
                xmax,
                text: text.to_string(),
                role: role.to_string(),
            });
        }
    }

    fn emit_japanese_consonant_span(
        &mut self,
        params: JaConsonantSpanParams,
    ) -> JaConsonantSpanResult {
        let pre_dur = (params.t_end - params.t_start).max(0.004);
        let p_cons = self.pitch_contour.sample_at(params.t_start + pre_dur * 0.5);
        let p_end_at = self.pitch_contour.sample_at(params.t_end);
        let spec_key = select_ja_cons_key(&params.cons, &params.vowel);
        let sp = japanese_consonant_spec_female(spec_key)
            .or_else(|| japanese_consonant_spec_female("zero"))
            .unwrap();
        let phone_lbl = sp.phone_label;
        let raw_loc = sp
            .locus
            .map(|l| self.scale_locus(l))
            .unwrap_or(params.target_vowel_form);
        let is_velar_k = sp.kind == JapaneseConsonantType::StopVoiceless
            && (params.cons == "k" || params.cons == "kj");
        let is_ku = spec_key == "k_u";
        let loc: SingingFormantQuad = if is_velar_k {
            [
                raw_loc[0],
                0.66 * raw_loc[1] + 0.34 * params.target_vowel_form[1],
                0.82 * raw_loc[2] + 0.18 * params.target_vowel_form[2],
                raw_loc[3],
            ]
        } else {
            raw_loc
        };

        let mut loc_form_out = Some(loc);
        let loc_weight_out = clamp(sp.locus_weight * 0.72, 0.10, 0.52);
        let trans_sec_out = (params.next_vowel_dur * 0.32).min(sp.trans_sec);
        let mut ah_carry_out = 0.0_f64;
        let mut nasal_onset_out = false;
        let mut nas_zero_out = self.nas_zero_n;
        let is_gem = params.ja_geminate || params.prev_was_gem;

        if matches!(
            sp.kind,
            JapaneseConsonantType::StopVoiceless | JapaneseConsonantType::AffricateVoiceless
        ) {
            let is_aff = sp.kind == JapaneseConsonantType::AffricateVoiceless;
            let vot = if is_aff {
                clamp(pre_dur * 0.64, 0.014_f64.min(pre_dur * 0.70), 0.048)
            } else if is_gem {
                clamp(pre_dur * 0.44, 0.010_f64.min(pre_dur * 0.48), 0.016)
            } else if is_velar_k {
                clamp(pre_dur * 0.46, 0.013_f64.min(pre_dur * 0.52), 0.030)
            } else {
                clamp(pre_dur * 0.42, 0.010_f64.min(pre_dur * 0.46), 0.024)
            };
            let t_rel = (params.t_start + 0.007_f64.min(pre_dur * 0.30)).max(params.t_end - vot);
            self.stop_closures.push(StopClosureInterval {
                start: params.t_start,
                end: t_rel,
                ..Default::default()
            });

            self.push_knot(
                params.t_start + 0.002,
                KnotProps {
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_cons.f0_hz,
                        0.0,
                        self.base_rd + 0.12,
                        blend_formants(self.prev_formants, loc, 0.25),
                    )
                },
            );
            self.push_knot(
                t_rel - 0.002,
                KnotProps {
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.0,
                        self.base_rd + 0.13,
                        blend_formants(loc, params.target_vowel_form, 0.18),
                    )
                },
            );
            let ah_mul = if is_gem {
                0.48
            } else if is_ku {
                0.86
            } else {
                0.70
            };
            let ah_peak = 0.52_f64.min(sp.ah_level.unwrap_or(0.24) * ah_mul * params.fast_gain);
            self.push_knot(
                t_rel + (params.t_end - t_rel) * 0.42,
                KnotProps {
                    ah: ah_peak,
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.0,
                        self.base_rd + 0.14,
                        blend_formants(loc, params.target_vowel_form, 0.36),
                    )
                },
            );
            self.push_knot(
                params.t_end - 0.002,
                KnotProps {
                    ah: ah_peak * 0.36,
                    bw: Some([
                        self.open_glot_bw1 * 0.88,
                        self.open_glot_bw2 * 0.90,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.0,
                        self.base_rd + 0.10,
                        blend_formants(loc, params.target_vowel_form, 0.58),
                    )
                },
            );
            ah_carry_out = ah_peak * 0.14;

            let bp = sp.bp.unwrap_or([1000.0, 4200.0]);
            let peaks = sp.peaks.unwrap_or([1600.0, 2700.0]);
            let bw = sp.bw.unwrap_or([340.0, 560.0]);
            if !is_aff {
                let burst_dur = clamp(
                    sp.burst_sec
                        .unwrap_or(if is_velar_k { 0.008 } else { 0.0065 }),
                    0.005,
                    0.005_f64.max((params.t_end - t_rel) * 0.65),
                );
                let burst_amp_base = sp.burst_amp.unwrap_or(0.26)
                    * if is_gem {
                        1.12
                    } else if is_ku {
                        1.06
                    } else {
                        0.94
                    };
                self.consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel
                        + if is_ku {
                            burst_dur.max(0.0085)
                        } else {
                            burst_dur
                        },
                    kind: Some("burst".to_string()),
                    bp_low: Some((if is_ku { 1220.0 } else { bp[0] }) * self.cons_freq_scale),
                    bp_high: Some((if is_ku { 4650.0 } else { bp[1] }) * self.cons_freq_scale),
                    peak1: Some((if is_ku { 1660.0 } else { peaks[0] }) * self.cons_freq_scale),
                    peak2: Some((if is_ku { 2820.0 } else { peaks[1] }) * self.cons_freq_scale),
                    bw1: Some(bw[0] * self.cons_freq_scale),
                    bw2: Some(bw[1] * self.cons_freq_scale),
                    hp_stages: Some(if is_ku { 2 } else { sp.hp_stages.unwrap_or(1) }),
                    soft_lp_hz: Some(
                        (if is_ku {
                            4950.0
                        } else {
                            sp.soft_lp_hz.unwrap_or(4800.0)
                        }) * self.cons_freq_scale,
                    ),
                    step_mix: Some(if is_velar_k {
                        0.16
                    } else {
                        sp.step_mix.unwrap_or(0.22)
                    }),
                    burst_peak_mul: Some(if is_ku {
                        1.72
                    } else if is_velar_k {
                        1.58
                    } else {
                        1.32
                    }),
                    amp_rel: Some(0.44_f64.min(burst_amp_base * params.fast_gain)),
                    attack_ms: Some(if is_velar_k { 0.60 } else { 0.80 }),
                    ..Default::default()
                });
                if is_velar_k && params.t_end - t_rel >= 0.011 {
                    let vel_tail_amp = sp.fric_tail_amp.unwrap_or(0.11)
                        * (if is_ku { 1.18 } else { 0.96 })
                        * (if is_gem { 0.78 } else { 1.0 });
                    self.consonants.push(ConsonantDescriptor {
                        start: t_rel + burst_dur * 0.42,
                        end: params.t_end + 0.002,
                        kind: Some("affricate".to_string()),
                        use_jet_model: Some(matches!(spec_key, "k_i" | "kj" | "k_e")),
                        manner: Some("affricate_unasp".to_string()),
                        bp_low: Some((if is_ku { 1220.0 } else { bp[0] }) * self.cons_freq_scale),
                        bp_high: Some((if is_ku { 4700.0 } else { bp[1] }) * self.cons_freq_scale),
                        peak1: Some((if is_ku { 1660.0 } else { peaks[0] }) * self.cons_freq_scale),
                        peak2: Some((if is_ku { 2840.0 } else { peaks[1] }) * self.cons_freq_scale),
                        bw1: Some(bw[0] * 1.18 * self.cons_freq_scale),
                        bw2: Some(bw[1] * 1.18 * self.cons_freq_scale),
                        hp_stages: Some(sp.hp_stages.unwrap_or(1)),
                        soft_lp_hz: Some(
                            (if is_ku {
                                5000.0
                            } else {
                                sp.soft_lp_hz.unwrap_or(4800.0)
                            }) * self.cons_freq_scale,
                        ),
                        amp_rel: Some(0.24_f64.min(vel_tail_amp * params.fast_gain)),
                        attack_ms: Some(1.2),
                        crest_frac: Some(0.24),
                        end_floor: Some(0.12),
                        ..Default::default()
                    });
                }
            } else {
                self.consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: params.t_end + 0.003,
                    kind: Some("affricate".to_string()),
                    use_jet_model: Some(true),
                    manner: Some("affricate_asp".to_string()),
                    hold_frac: Some(0.5),
                    bp_low: Some(bp[0] * self.cons_freq_scale),
                    bp_high: Some(bp[1] * self.cons_freq_scale),
                    zero_hz: sp.zero_hz.map(|z| z * self.cons_freq_scale),
                    peak1: Some(peaks[0] * self.cons_freq_scale),
                    peak2: Some(peaks[1] * self.cons_freq_scale),
                    bw1: Some(bw[0] * self.cons_freq_scale),
                    bw2: Some(bw[1] * self.cons_freq_scale),
                    w1: sp.w1,
                    w2: sp.w2,
                    jet_mix: sp.jet_mix,
                    jet_low: sp.jet_low.map(|j| j * self.cons_freq_scale),
                    jet_shelf_db: sp.jet_shelf_db,
                    ear_dip_db: sp.ear_dip_db,
                    hp_stages: sp.hp_stages,
                    lp_stages: sp.lp_stages,
                    soft_lp_hz: sp.soft_lp_hz.map(|s| s * self.cons_freq_scale),
                    amp_rel: Some(0.36_f64.min(
                        sp.fric_amp.unwrap_or(0.26)
                            * (if is_gem { 1.10 } else { 0.90 })
                            * params.fast_gain,
                    )),
                    attack_ms: Some(0.9),
                    end_floor: Some(0.18),
                    ..Default::default()
                });
            }
            self.landmarks
                .extend_from_slice(&[params.t_start, t_rel, params.t_end]);
            self.add_phone(
                t_rel,
                params.t_end,
                phone_lbl,
                if is_aff {
                    "affricate_release"
                } else {
                    "stop_release"
                },
            );
            self.prev_formants = blend_formants(loc, params.target_vowel_form, 0.58);
            self.prev_ended_voiced = false;
            self.prev_end_av = 0.0;
        } else if sp.kind == JapaneseConsonantType::AffricateVoiced {
            let is_alveolar_dz = params.cons == "dz";
            let is_strong_affricate =
                !self.prev_ended_voiced || self.prev_ended_with_nasal || is_gem;
            let min_fric_dur = 0.015_f64.min(pre_dur * 0.72);
            let target_cl_frac = if is_gem && !params.prev_was_gem {
                0.50
            } else if is_strong_affricate {
                0.30
            } else {
                0.20
            };
            let cl_dur = clamp(
                pre_dur * target_cl_frac,
                0.005,
                0.005_f64.max(pre_dur - min_fric_dur),
            );
            let t_rel = params.t_start + cl_dur;

            if is_strong_affricate {
                self.stop_closures.push(StopClosureInterval {
                    start: params.t_start,
                    end: t_rel,
                    ..Default::default()
                });
            }

            let mut tuned_loc = tune_singing_formants(&TuneSingingFormantsOptions {
                base_formants: loc,
                f0_hz: p_cons.f0_hz,
                dynamics: params.dynamics * 0.85,
                gender: self.gender,
                style: self.style,
                f1_tracking: false,
                vib_signal: 0.0,
            });
            tuned_loc[0] = clamp(
                tuned_loc[0],
                if self.gender == VoiceGender::Male {
                    205.0
                } else {
                    235.0
                },
                355.0,
            );

            let g_state = compute_singing_glottal_params(
                p_cons.f0_hz,
                self.f0_ref,
                params.dynamics * 0.86,
                self.gender,
                self.base_rd,
                self.style,
                0.0,
            );
            let v_bar_av = clamp(
                sp.voice_bar_av.unwrap_or(0.46) * clamp(g_state.av / 0.72, 0.85, 1.15),
                0.38,
                0.58,
            );

            self.push_knot(
                params.t_start + 0.0025,
                KnotProps {
                    voiced_stop: if is_strong_affricate {
                        sp.voiced_stop.unwrap_or(0.74)
                    } else {
                        0.36
                    },
                    bw: Some(self.singing_bw(p_cons.f0_hz, false)),
                    ..KnotProps::simple(
                        self.pitch_contour.sample_at(params.t_start + 0.0025).f0_hz,
                        if self.prev_ended_voiced {
                            0.40 * self.prev_end_av + 0.60 * v_bar_av
                        } else {
                            v_bar_av * 0.84
                        },
                        g_state.rd + 0.04,
                        blend_formants(self.prev_formants, tuned_loc, 0.52),
                    )
                },
            );
            if cl_dur >= 0.009 {
                self.push_knot(
                    t_rel - 0.0015,
                    KnotProps {
                        voiced_stop: if is_strong_affricate { 0.68 } else { 0.28 },
                        bw: Some(self.singing_bw(p_cons.f0_hz, false)),
                        ..KnotProps::simple(
                            self.pitch_contour.sample_at(t_rel - 0.0015).f0_hz,
                            v_bar_av * 0.96,
                            g_state.rd + 0.04,
                            tuned_loc,
                        )
                    },
                );
            }
            self.push_knot(
                t_rel + (params.t_end - t_rel) * 0.48,
                KnotProps {
                    ah: 0.022,
                    voiced_stop: 0.14,
                    bw: Some([
                        self.bw_base[0] + 34.0,
                        self.bw_base[1] + 46.0,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        self.pitch_contour
                            .sample_at(t_rel + (params.t_end - t_rel) * 0.48)
                            .f0_hz,
                        v_bar_av * 1.08,
                        g_state.rd + 0.05,
                        blend_formants(tuned_loc, params.target_vowel_form, 0.22),
                    )
                },
            );
            let rel_end_av = clamp(v_bar_av * 1.24, 0.48, 0.76);
            self.push_knot(
                params.t_end - 0.002,
                KnotProps {
                    ah: 0.008,
                    voiced_stop: 0.0,
                    bw: Some(self.singing_bw(p_end_at.f0_hz, false)),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        rel_end_av,
                        sp.onset_rd,
                        blend_formants(tuned_loc, params.target_vowel_form, 0.42),
                    )
                },
            );

            let bp_low_hz = (if is_alveolar_dz { 4750.0 } else { 3350.0 }) * self.cons_freq_scale;
            let bp_high_hz = (if is_alveolar_dz { 10200.0 } else { 9200.0 }) * self.cons_freq_scale;
            let zero_hz_val = (if is_alveolar_dz { 3550.0 } else { 2420.0 }) * self.cons_freq_scale;
            let peak1_hz = (if is_alveolar_dz { 5850.0 } else { 4450.0 }) * self.cons_freq_scale;
            let peak2_hz = (if is_alveolar_dz { 7650.0 } else { 6450.0 }) * self.cons_freq_scale;
            let bw1_hz = (if is_alveolar_dz { 920.0 } else { 840.0 }) * self.cons_freq_scale;
            let bw2_hz = (if is_alveolar_dz { 1280.0 } else { 1220.0 }) * self.cons_freq_scale;
            let jet_low_hz = (if is_alveolar_dz { 5050.0 } else { 3950.0 }) * self.cons_freq_scale;
            let soft_lp_val =
                (if is_alveolar_dz { 10500.0 } else { 9600.0 }) * self.cons_freq_scale;

            if is_strong_affricate {
                self.consonants.push(ConsonantDescriptor {
                    start: t_rel,
                    end: t_rel + 0.004_f64.min((params.t_end - t_rel) * 0.32),
                    kind: Some("burst".to_string()),
                    bp_low: Some(
                        (if is_alveolar_dz { 3200.0 } else { 2600.0 }) * self.cons_freq_scale,
                    ),
                    bp_high: Some(
                        (if is_alveolar_dz { 7600.0 } else { 6800.0 }) * self.cons_freq_scale,
                    ),
                    peak1: Some(peak1_hz * 0.90),
                    peak2: Some(peak2_hz * 0.92),
                    bw1: Some(520.0 * self.cons_freq_scale),
                    bw2: Some(860.0 * self.cons_freq_scale),
                    hp_stages: Some(2),
                    soft_lp_hz: Some(soft_lp_val),
                    step_mix: Some(0.24),
                    burst_peak_mul: Some(1.22),
                    amp_rel: Some(0.14),
                    attack_ms: Some(0.65),
                    ..Default::default()
                });
            }

            let base_aff_amp = sp.fric_amp.unwrap_or(0.25)
                * (if is_strong_affricate { 1.02 } else { 0.88 })
                * (1.0 + 0.55 * (params.fast_gain - 1.0));
            self.consonants.push(ConsonantDescriptor {
                start: t_rel,
                end: params.t_end + 0.003,
                kind: Some("affricate".to_string()),
                use_jet_model: Some(true),
                manner: Some("affricate_asp".to_string()),
                hold_frac: Some(0.56),
                bp_low: Some(bp_low_hz),
                bp_high: Some(bp_high_hz),
                zero_hz: Some(zero_hz_val),
                peak1: Some(peak1_hz),
                peak2: Some(peak2_hz),
                peak1_end: Some(if is_alveolar_dz {
                    peak1_hz * 0.96
                } else {
                    (2800.0 * self.cons_freq_scale).max(params.target_vowel_form[2])
                }),
                peak2_end: Some(peak2_hz * 0.95),
                glide_start: Some(0.52),
                bw1: Some(bw1_hz),
                bw2: Some(bw2_hz),
                w1: Some(sp.w1.unwrap_or(0.42)),
                w2: Some(sp.w2.unwrap_or(0.36)),
                jet_mix: Some(sp.jet_mix.unwrap_or(0.30)),
                jet_low: Some(jet_low_hz),
                jet_shelf_db: Some(if is_alveolar_dz { 3.0 } else { 2.6 }),
                ear_dip_db: Some(sp.ear_dip_db.unwrap_or(-2.4)),
                hp_stages: Some(sp.hp_stages.unwrap_or(2)),
                lp_stages: Some(sp.lp_stages.unwrap_or(1)),
                soft_lp_hz: Some(soft_lp_val),
                voice_mod: Some(sp.voice_mod.unwrap_or(0.62)),
                amp_rel: Some(0.32_f64.min(base_aff_amp)),
                attack_ms: Some(if is_strong_affricate { 1.1 } else { 3.0 }),
                end_floor: Some(0.22),
                ..Default::default()
            });

            self.landmarks
                .extend_from_slice(&[params.t_start, t_rel, params.t_end]);
            self.add_phone(params.t_start, params.t_end, phone_lbl, "voiced_affricate");
            loc_form_out = Some(tuned_loc);
            self.prev_formants = tuned_loc;
            self.prev_ended_voiced = true;
            self.prev_end_av = rel_end_av;
        } else if matches!(
            sp.kind,
            JapaneseConsonantType::FricativeSib
                | JapaneseConsonantType::FricativePalatal
                | JapaneseConsonantType::FricativeBilabial
                | JapaneseConsonantType::FricativeGlottal
        ) {
            let use_jet = matches!(
                sp.kind,
                JapaneseConsonantType::FricativeSib | JapaneseConsonantType::FricativePalatal
            );
            let bp = sp.bp.unwrap_or([900.0, 4400.0]);
            let peaks = sp.peaks.unwrap_or([1550.0, 2900.0]);
            let bw = sp.bw.unwrap_or([600.0, 1000.0]);
            let ah_mid = (if sp.kind == JapaneseConsonantType::FricativeGlottal {
                0.24
            } else {
                0.06
            }) * (1.0 + 0.55 * (params.fast_gain - 1.0));

            self.push_knot(
                params.t_start + 0.005,
                KnotProps {
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_cons.f0_hz,
                        0.0,
                        self.base_rd + 0.12,
                        blend_formants(self.prev_formants, loc, 0.30),
                    )
                },
            );
            self.push_knot(
                params.t_start + pre_dur * 0.50,
                KnotProps {
                    ah: ah_mid,
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.0,
                        self.base_rd + 0.12,
                        blend_formants(loc, params.target_vowel_form, 0.42),
                    )
                },
            );
            self.push_knot(
                params.t_end - 0.002,
                KnotProps {
                    ah: ah_mid * 0.35,
                    bw: Some([
                        self.open_glot_bw1 * 0.88,
                        self.open_glot_bw2 * 0.90,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.0,
                        self.base_rd + 0.09,
                        blend_formants(loc, params.target_vowel_form, 0.68),
                    )
                },
            );

            self.consonants.push(ConsonantDescriptor {
                start: params.t_start,
                end: params.t_end + 0.003,
                kind: Some("fricative".to_string()),
                use_jet_model: Some(use_jet),
                manner: if use_jet {
                    Some("fricative_sib".to_string())
                } else {
                    None
                },
                bp_low: Some(bp[0] * self.cons_freq_scale),
                bp_high: Some(bp[1] * self.cons_freq_scale),
                zero_hz: sp.zero_hz.map(|z| z * self.cons_freq_scale),
                peak1: Some(peaks[0] * self.cons_freq_scale),
                peak2: Some(peaks[1] * self.cons_freq_scale),
                bw1: Some(bw[0] * self.cons_freq_scale),
                bw2: Some(bw[1] * self.cons_freq_scale),
                w1: sp.w1,
                w2: sp.w2,
                jet_mix: sp.jet_mix,
                jet_low: sp.jet_low.map(|j| j * self.cons_freq_scale),
                jet_shelf_db: sp.jet_shelf_db,
                ear_dip_db: sp.ear_dip_db,
                hp_stages: Some(sp.hp_stages.unwrap_or(1)),
                lp_stages: Some(sp.lp_stages.unwrap_or(2)),
                soft_lp_hz: sp.soft_lp_hz.map(|s| s * self.cons_freq_scale),
                amp_rel: Some(0.32_f64.min(sp.fric_amp.unwrap_or(0.14) * 0.90 * params.fast_gain)),
                attack_ms: Some(20.0),
                release_ms: Some(16.0),
                ..Default::default()
            });
            self.landmarks
                .extend_from_slice(&[params.t_start, params.t_end]);
            self.add_phone(params.t_start, params.t_end, phone_lbl, "fricative");
            self.prev_formants = blend_formants(loc, params.target_vowel_form, 0.68);
            self.prev_ended_voiced = false;
            self.prev_end_av = 0.0;
        } else if sp.kind == JapaneseConsonantType::Tap {
            let t_mid = params.t_start + pre_dur * 0.5;
            let tuned_loc = tune_singing_formants(&TuneSingingFormantsOptions {
                base_formants: loc,
                f0_hz: p_cons.f0_hz,
                dynamics: params.dynamics * 0.8,
                gender: self.gender,
                style: self.style,
                f1_tracking: false,
                vib_signal: 0.0,
            });
            self.push_knot(
                params.t_start + 0.002,
                KnotProps {
                    voiced_stop: 0.06,
                    w_lat: 0.06,
                    bw: Some(self.singing_bw(p_cons.f0_hz, self.f1_tracking)),
                    ..KnotProps::simple(
                        p_cons.f0_hz,
                        0.32,
                        self.base_rd + 0.05,
                        blend_formants(self.prev_formants, tuned_loc, 0.42),
                    )
                },
            );
            self.push_knot(
                t_mid,
                KnotProps {
                    voiced_stop: 0.08,
                    w_lat: 0.10,
                    bw: Some([
                        self.bw_base[0] + 34.0,
                        self.bw_base[1] + 42.0,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(p_end_at.f0_hz, 0.16, self.base_rd + 0.07, tuned_loc)
                },
            );
            self.push_knot(
                params.t_end - 0.001,
                KnotProps {
                    bw: Some(self.singing_bw(p_end_at.f0_hz, self.f1_tracking)),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        0.72,
                        self.base_rd + 0.02,
                        blend_formants(tuned_loc, params.target_vowel_form, 0.58),
                    )
                },
            );
            let bp = sp.bp.unwrap_or([2400.0, 6300.0]);
            let peaks = sp.peaks.unwrap_or([3420.0, 4920.0]);
            let bw = sp.bw.unwrap_or([560.0, 900.0]);
            self.consonants.push(ConsonantDescriptor {
                start: params.t_end - 0.002,
                end: params.t_end + 0.004,
                kind: Some("burst".to_string()),
                bp_low: Some(bp[0] * self.cons_freq_scale),
                bp_high: Some(bp[1] * self.cons_freq_scale),
                peak1: Some(peaks[0] * self.cons_freq_scale),
                peak2: Some(peaks[1] * self.cons_freq_scale),
                bw1: Some(bw[0] * self.cons_freq_scale),
                bw2: Some(bw[1] * self.cons_freq_scale),
                hp_stages: Some(2),
                soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(6650.0) * self.cons_freq_scale),
                step_mix: Some(0.02),
                amp_rel: Some(sp.burst_amp.unwrap_or(0.05) * 0.92),
                attack_ms: Some(0.85),
                ..Default::default()
            });
            self.landmarks
                .extend_from_slice(&[params.t_start, t_mid, params.t_end]);
            self.add_phone(params.t_start, params.t_end, phone_lbl, "tap");
            loc_form_out = Some(tuned_loc);
            self.prev_formants = blend_formants(tuned_loc, params.target_vowel_form, 0.58);
            self.prev_ended_voiced = true;
            self.prev_end_av = 0.72;
        } else {
            nasal_onset_out = sp.kind == JapaneseConsonantType::Nasal;
            let w_nas = if nasal_onset_out {
                sp.w_nas.unwrap_or(0.88)
            } else {
                0.0
            };
            nas_zero_out = sp.nas_zero_hz.unwrap_or(1520.0) * self.cons_freq_scale;
            let is_v_stop = sp.kind == JapaneseConsonantType::StopVoiced;
            let is_medial_soft_g = is_v_stop && sp.medial_lenition && self.prev_ended_voiced;
            if is_v_stop && !is_medial_soft_g {
                self.stop_closures.push(StopClosureInterval {
                    start: params.t_start,
                    end: params.t_end - 0.006,
                    ..Default::default()
                });
            }
            let is_ja_glide = sp.kind == JapaneseConsonantType::Glide;
            let mut tuned_loc = tune_singing_formants(&TuneSingingFormantsOptions {
                base_formants: loc,
                f0_hz: p_cons.f0_hz,
                dynamics: params.dynamics * 0.85,
                gender: self.gender,
                style: self.style,
                f1_tracking: if is_ja_glide { self.f1_tracking } else { false },
                vib_signal: 0.0,
            });
            if !is_ja_glide && params.is_intervocalic_internal {
                tuned_loc[0] = clamp(
                    tuned_loc[0],
                    if self.gender == VoiceGender::Male {
                        200.0
                    } else {
                        225.0
                    },
                    365.0,
                );
            }
            let g_state = compute_singing_glottal_params(
                p_cons.f0_hz,
                self.f0_ref,
                params.dynamics * 0.85,
                self.gender,
                self.base_rd,
                self.style,
                0.0,
            );
            let hold_av = if is_medial_soft_g {
                0.36
            } else if is_v_stop {
                0.44
            } else if nasal_onset_out {
                clamp(g_state.av * 0.58, 0.38, 0.58)
            } else {
                clamp(g_state.av * 0.78, 0.50, 0.74)
            };
            let eff_w_nas = if is_medial_soft_g { 0.42 } else { w_nas };
            let eff_nas_z = if is_medial_soft_g {
                2150.0 * self.cons_freq_scale
            } else {
                nas_zero_out
            };

            self.push_knot(
                params.t_start + 0.003,
                KnotProps {
                    w_nas: eff_w_nas,
                    nas_zero_hz: Some(eff_nas_z),
                    voiced_stop: if is_medial_soft_g {
                        0.36
                    } else if is_v_stop {
                        0.68
                    } else {
                        0.0
                    },
                    bw: Some(self.singing_bw(p_cons.f0_hz, false)),
                    ..KnotProps::simple(
                        self.pitch_contour.sample_at(params.t_start + 0.003).f0_hz,
                        if self.prev_ended_voiced {
                            0.38 * self.prev_end_av + 0.62 * hold_av
                        } else {
                            hold_av * 0.75
                        },
                        g_state.rd + 0.05,
                        blend_formants(self.prev_formants, tuned_loc, 0.45),
                    )
                },
            );
            if is_medial_soft_g || (params.is_intervocalic_internal && nasal_onset_out) {
                self.push_knot(
                    params.t_start + pre_dur * 0.52,
                    KnotProps {
                        w_nas: eff_w_nas,
                        nas_zero_hz: Some(eff_nas_z),
                        voiced_stop: if is_medial_soft_g { 0.40 } else { 0.0 },
                        bw: Some(self.singing_bw(p_cons.f0_hz, false)),
                        ..KnotProps::simple(
                            p_cons.f0_hz,
                            hold_av * if is_medial_soft_g { 0.88 } else { 0.98 },
                            g_state.rd + 0.05,
                            tuned_loc,
                        )
                    },
                );
            }
            self.push_knot(
                params.t_end - 0.003,
                KnotProps {
                    w_nas: w_nas * 0.72,
                    nas_zero_hz: Some(nas_zero_out),
                    bw: Some(self.singing_bw(p_end_at.f0_hz, self.f1_tracking)),
                    ..KnotProps::simple(
                        p_end_at.f0_hz,
                        hold_av * 1.06,
                        g_state.rd + 0.02,
                        blend_formants(tuned_loc, params.target_vowel_form, 0.38),
                    )
                },
            );
            self.landmarks.push(params.t_end);
            self.add_phone(
                params.t_start,
                params.t_end,
                phone_lbl,
                if nasal_onset_out {
                    "sonorant_initial"
                } else {
                    "voiced_consonant"
                },
            );
            loc_form_out = Some(tuned_loc);
            self.prev_formants = blend_formants(tuned_loc, params.target_vowel_form, 0.38);
            self.prev_ended_voiced = true;
            self.prev_end_av = hold_av * 1.06;
        }

        JaConsonantSpanResult {
            onset_locus_form: loc_form_out,
            onset_locus_weight: loc_weight_out,
            onset_trans_sec: trans_sec_out,
            onset_ah_carry: ah_carry_out,
            is_nasal_onset: nasal_onset_out,
            ini_nas_zero: nas_zero_out,
        }
    }

    fn emit_zh_or_ja_rime_span(&mut self, cfg: ZhOrJaRimeSpanConfig<'_>) {
        let span_dur = (cfg.t_span_end - cfg.t_span_start).max(1e-4);
        let has_nasal_coda = cfg.has_zh_nasal_coda || cfg.has_ja_trailing_nasal;
        let has_compound_ja_nasal_and_sokuon =
            cfg.has_ja_trailing_nasal && cfg.has_ja_trailing_sokuon;
        let effective_next_is_voiced = cfg.span_next_is_voiced && !cfg.has_ja_trailing_sokuon;

        let ja_nasal_allo = if cfg.has_ja_trailing_nasal {
            Some(resolve_singing_ja_nasal_allophone(cfg.next_ja_syl_for_tail))
        } else {
            None
        };

        let medial_dur = if cfg.has_medial {
            0.052_f64.min(span_dur * 0.22)
        } else {
            0.0
        };

        let (coda_dur, sokuon_tail_dur) = if has_compound_ja_nasal_and_sokuon {
            let min_q = 0.022_f64.min(span_dur * 0.28);
            let max_q = min_q.max(0.095_f64.min(span_dur * 0.22));
            let sq = clamp(span_dur * 0.21, min_q, max_q);
            let min_n = 0.028_f64.min(span_dur * 0.34);
            let max_n = min_n.max(0.125_f64.min(span_dur * 0.28));
            let cd = clamp(span_dur * 0.27, min_n, max_n);
            (cd, sq)
        } else {
            let cd = if cfg.has_zh_nasal_coda {
                let hi = 0.105_f64.min(span_dur * 0.36);
                let lo = 0.052_f64.min(hi);
                clamp(span_dur * 0.16, lo, hi)
            } else if cfg.has_ja_trailing_nasal {
                let lo = 0.038_f64.min(span_dur * 0.44);
                let hi = lo.max(0.120_f64.min(span_dur * 0.34));
                clamp(span_dur * 0.30, lo, hi)
            } else {
                0.0
            };
            let sq = if cfg.has_ja_trailing_sokuon {
                let lo = 0.022_f64.min(span_dur * 0.35);
                let hi = lo.max(0.080_f64.min(span_dur * 0.35));
                clamp(span_dur * 0.30, lo, hi)
            } else {
                0.0
            };
            (cd, sq)
        };

        let t_nasal_end = (cfg.t_span_start + 0.026)
            .max(cfg.t_span_end - sokuon_tail_dur)
            .min(cfg.t_span_end);
        let t_vowel_end = (cfg.t_span_start + 0.020)
            .max(t_nasal_end - coda_dur)
            .min(t_nasal_end);
        let coda_dur = (t_nasal_end - t_vowel_end).max(0.0);
        let vowel_dur = (t_vowel_end - cfg.t_span_start).max(1e-4);

        let has_ja_offglide = cfg.ja_offglide_vowel.is_some() && cfg.ja_offglide_kind.is_some();
        let mut offglide_dur = 0.0_f64;
        let mut ja_offglide_blend_max = 1.0_f64;
        if cfg.has_zh_offglide && (!has_nasal_coda || cfg.zh_is_erhua) {
            offglide_dur = if cfg.zh_is_erhua {
                compute_erhua_singing_split(vowel_dur).erhua_offglide_dur_sec
            } else {
                let hi = 0.105_f64.min(vowel_dur * 0.36);
                let lo = 0.048_f64.min(hi);
                clamp(vowel_dur * 0.15, lo, hi)
            };
        } else if has_ja_offglide {
            if cfg.ja_offglide_kind == Some(JaOffglideKind::Hetero) {
                let max_het = 0.130_f64.min(vowel_dur * 0.32);
                let min_het = 0.032_f64.min(max_het);
                offglide_dur = clamp(vowel_dur * 0.30, min_het, max_het);
                ja_offglide_blend_max = 1.0;
            } else {
                let max_ei = 0.110_f64.min(vowel_dur * 0.20);
                let min_ei = 0.024_f64.min(max_ei);
                offglide_dur = clamp(vowel_dur * 0.18, min_ei, max_ei);
                ja_offglide_blend_max = 0.62;
            }
        }

        let t_medial_end = cfg.t_span_start + medial_dur;
        let t_offglide_start = t_vowel_end - offglide_dur;

        let med_form_base = cfg.medial_key.map(|k| self.get_raw_speech_formants(k));
        let nuc_form_base = self.get_raw_speech_formants(cfg.nucleus_key);
        let off_form_base = if cfg.has_zh_offglide {
            cfg.zh_offglide_key.map(|k| self.get_raw_speech_formants(k))
        } else if has_ja_offglide {
            cfg.ja_offglide_vowel
                .map(|k| self.get_raw_speech_formants(k))
        } else {
            None
        };
        let coda_form_base = if cfg.has_zh_nasal_coda {
            Some(
                self.get_raw_speech_formants(if cfg.zh_coda_kind == Some("ng") {
                    "ng_coda"
                } else {
                    "n_coda"
                }),
            )
        } else {
            ja_nasal_allo
                .as_ref()
                .map(|a| self.get_raw_speech_formants(a.vowel_key))
        };

        let pre_coda_antic_span = 0.042_f64.min(0.016_f64.max(vowel_dur * 0.32));

        let reonset_in_span = if cfg.span_same_pitch_vowel_reonset && self.prev_ended_voiced {
            0.022_f64.min(vowel_dur * 0.28)
        } else {
            0.0
        };
        let reonset_out_span = if !has_nasal_coda
            && !cfg.has_ja_trailing_sokuon
            && cfg.span_next_same_pitch_vowel_reonset
        {
            0.018_f64.min(vowel_dur * 0.26)
        } else {
            0.0
        };
        if reonset_in_span > 0.002 {
            self.landmarks.push(cfg.t_span_start);
        }

        let vowel_directly_hits_sokuon = cfg.has_ja_trailing_sokuon && !has_nasal_coda;
        let release_span = if vowel_directly_hits_sokuon {
            0.014_f64.min(vowel_dur * 0.22)
        } else if !effective_next_is_voiced && !has_nasal_coda {
            if cfg.is_phrase_end_span {
                if cfg.zh_is_erhua {
                    0.036_f64.min(vowel_dur * 0.18)
                } else if cfg.auto_phrase_sigh {
                    0.092_f64.min(vowel_dur * 0.32)
                } else {
                    0.068_f64.min(vowel_dur * 0.30)
                }
            } else {
                0.024_f64.min(vowel_dur * 0.24)
            }
        } else {
            0.0
        };

        let v_step_sec =
            if reonset_in_span > 0.002 || reonset_out_span > 0.002 || release_span > 0.004 {
                0.005
            } else {
                0.010
            };
        let v_steps = ((vowel_dur / v_step_sec).ceil() as usize).max(4);

        let coda_target_nas_z = if let Some(ref allo) = ja_nasal_allo {
            allo.nas_zero_female * self.cons_freq_scale
        } else if cfg.zh_coda_kind == Some("ng") {
            self.nas_zero_ng
        } else {
            self.nas_zero_n
        };

        for k in 0..=v_steps {
            let u = (k as f64) / (v_steps as f64);
            let t_k = cfg.t_span_start + u * vowel_dur;
            let dt_from_beat = t_k - cfg.t_span_start;
            let dt_to_end = t_vowel_end - t_k;
            let p_at = self.pitch_contour.sample_at(t_k);
            let dyn_at = p_at.dynamics;
            let g_at = self.compute_note_expression(
                t_k,
                p_at.f0_hz,
                dyn_at,
                p_at.vib_signal,
                p_at.rd_delta,
                cfg.register,
                cfg.breathiness,
                cfg.tension,
                cfg.growl,
            );

            let mut base_form = nuc_form_base;
            if let Some(med_f) = med_form_base {
                if medial_dur > 0.004 && t_k < t_medial_end + 0.024 {
                    let u_med = clamp((t_k - cfg.t_span_start) / (medial_dur + 0.024), 0.0, 1.0);
                    base_form = blend_formants(med_f, nuc_form_base, cos_smooth(u_med));
                }
            }
            if !(med_form_base.is_some() && medial_dur > 0.004 && t_k < t_medial_end + 0.024) {
                if let Some(off_f) = off_form_base {
                    if offglide_dur > 0.004 && t_k > t_offglide_start {
                        let ramp_denom = if has_ja_offglide
                            && cfg.ja_offglide_kind == Some(JaOffglideKind::Hetero)
                        {
                            (offglide_dur * 0.78).max(1e-4)
                        } else {
                            offglide_dur.max(1e-4)
                        };
                        let raw_u = clamp((t_k - t_offglide_start) / ramp_denom, 0.0, 1.0);
                        let u_off = if cfg.zh_is_erhua {
                            (raw_u * 1.32).min(1.0)
                        } else {
                            raw_u
                        };
                        base_form = blend_formants(
                            nuc_form_base,
                            off_f,
                            ja_offglide_blend_max * cos_smooth(u_off),
                        );
                    }
                }
            }
            if let Some(coda_f) = coda_form_base {
                if t_k > t_vowel_end - pre_coda_antic_span {
                    let u_pre_coda = clamp(
                        (t_k - (t_vowel_end - pre_coda_antic_span)) / pre_coda_antic_span,
                        0.0,
                        1.0,
                    );
                    base_form = blend_formants(base_form, coda_f, 0.38 * cos_smooth(u_pre_coda));
                }
            }

            let vib_lag_f = self
                .pitch_contour
                .sample_at((t_k - 0.022).max(0.0))
                .vib_signal;
            let mut tuned_form = tune_singing_formants(&TuneSingingFormantsOptions {
                base_formants: base_form,
                f0_hz: p_at.f0_hz,
                dynamics: dyn_at,
                gender: self.gender,
                style: self.style,
                f1_tracking: self.f1_tracking,
                vib_signal: vib_lag_f,
            });

            let carry_window = if reonset_in_span > 0.002 {
                0.022
            } else {
                0.036
            };
            if let Some(loc_f) = cfg.onset_loc_form {
                if dt_from_beat < cfg.onset_tr_sec && cfg.onset_loc_weight > 0.01 {
                    let w_loc =
                        cfg.onset_loc_weight * (1.0 - dt_from_beat / cfg.onset_tr_sec).powf(1.5);
                    tuned_form = blend_formants(tuned_form, loc_f, w_loc);
                }
            } else if self.prev_ended_voiced && dt_from_beat < carry_window {
                let w_carry = 0.45 * (1.0 - cos_smooth(dt_from_beat / carry_window));
                tuned_form = blend_formants(tuned_form, self.prev_formants, w_carry);
            }

            let swell = if cfg.is_melisma_span {
                1.0
            } else {
                1.0 - 0.16 * (-dt_from_beat / 0.024).exp()
            };
            let gentle_arch = 1.0 + 0.045 * (PI * u.min(1.0)).sin();
            let mut av_k = g_at.av * swell * gentle_arch;
            let mut rd_k = g_at.rd;
            let mut ah_k = if dt_from_beat < 0.018 {
                cfg.onset_ah * (1.0 - dt_from_beat / 0.018)
            } else {
                0.0
            };
            let mut bah_k = g_at.breathy_ah;
            if dt_from_beat < 0.022 && cfg.onset_ah > 0.04 {
                bah_k = bah_k.max(cfg.onset_ah * 0.32 * (1.0 - dt_from_beat / 0.022));
            }

            let mut reonset_bw_add = 0.0_f64;
            if reonset_in_span > 0.002 && dt_from_beat < reonset_in_span {
                let u_rise = cos_smooth(dt_from_beat / reonset_in_span);
                av_k = g_at.av * (0.16 + 0.84 * u_rise) * gentle_arch;
                rd_k = g_at.rd + 0.14 * (1.0 - u_rise);
                reonset_bw_add = 65.0 * (1.0 - u_rise);
            } else if k == 0 && !cfg.is_melisma_span {
                if cfg.onset_cat == OnsetPitchCategory::Voiceless || !self.prev_ended_voiced {
                    av_k = g_at.av * db_to_gain(-9.5);
                    rd_k = rd_k.max(self.base_rd + 0.10);
                } else if self.prev_ended_voiced {
                    av_k = clamp(0.45 * self.prev_end_av + 0.55 * g_at.av, 0.45, 0.92);
                }
            }

            if !cfg.has_ja_trailing_sokuon && p_at.rd_delta > 0.06 && cfg.t_span_end - t_k < 0.078 {
                let sigh_w = clamp((p_at.rd_delta - 0.05) / 0.09, 0.0, 1.0);
                av_k *= 1.0 - 0.14 * sigh_w;
                ah_k = ah_k.max(0.022 * sigh_w);
                bah_k = bah_k.max(0.095 * sigh_w);
            }

            if reonset_out_span > 0.002 && dt_to_end < reonset_out_span {
                let u_dip = cos_smooth(1.0 - dt_to_end / reonset_out_span);
                av_k *= 1.0 - 0.84 * u_dip;
                rd_k += 0.14 * u_dip;
                reonset_bw_add = reonset_bw_add.max(65.0 * u_dip);
            } else if release_span > 0.004 && dt_to_end < release_span {
                let u_rel = clamp(dt_to_end / release_span, 0.0, 1.0);
                if k == v_steps {
                    av_k = 0.0;
                    ah_k = if vowel_directly_hits_sokuon {
                        0.0
                    } else if cfg.has_next_score_item {
                        if p_at.rd_delta > 0.08 {
                            0.022
                        } else {
                            0.0
                        }
                    } else {
                        0.024
                    };
                    bah_k = if vowel_directly_hits_sokuon {
                        0.0
                    } else if p_at.rd_delta > 0.08 || !cfg.has_next_score_item {
                        bah_k.max(0.065)
                    } else {
                        0.0
                    };
                    rd_k = if vowel_directly_hits_sokuon {
                        (rd_k - 0.04).max(0.60)
                    } else {
                        rd_k + 0.18
                    };
                } else {
                    let atten_db = (if vowel_directly_hits_sokuon {
                        -30.0
                    } else {
                        -26.0
                    }) * (1.0 - u_rel).powf(1.65);
                    av_k *= db_to_gain(atten_db);
                    if !vowel_directly_hits_sokuon {
                        rd_k += 0.14 * (1.0 - u_rel);
                    }
                }
            }

            let carry_nas = if cfg.nasal_onset && dt_from_beat < 0.024 {
                0.48 * (1.0 - dt_from_beat / 0.024).powf(1.6)
            } else {
                0.0
            };
            let pre_coda_nas = if has_nasal_coda && dt_to_end < pre_coda_antic_span {
                (if ja_nasal_allo.is_some() { 0.30 } else { 0.24 })
                    * cos_smooth(1.0 - dt_to_end / pre_coda_antic_span)
            } else {
                0.0
            };
            let erhua_nas = if cfg.zh_is_nasalized_erhua { 0.28 } else { 0.0 };
            let w_nas_k = if av_k > 0.02 {
                carry_nas.max(pre_coda_nas).max(erhua_nas)
            } else {
                0.0
            };
            let nas_z_k = if carry_nas > pre_coda_nas.max(erhua_nas) {
                cfg.nasal_onset_zero_hz
            } else if cfg.zh_is_nasalized_erhua {
                self.nas_zero_ng
            } else {
                coda_target_nas_z
            };

            let base_vowel_bw = self.singing_bw(p_at.f0_hz, self.f1_tracking);
            let eff_vowel_bw = if reonset_bw_add > 0.5 {
                [
                    base_vowel_bw[0] + reonset_bw_add,
                    base_vowel_bw[1] + 0.7 * reonset_bw_add,
                    base_vowel_bw[2],
                    base_vowel_bw[3],
                ]
            } else {
                base_vowel_bw
            };
            self.push_knot(
                t_k,
                KnotProps {
                    ah: ah_k,
                    breathy_ah: if av_k > 0.01 { bah_k } else { 0.0 },
                    tilt_db: Some(g_at.tilt_db),
                    w_nas: w_nas_k,
                    nas_zero_hz: Some(nas_z_k),
                    creak: g_at.creak,
                    creak_irregularity: g_at.creak_irregularity,
                    subharmonic_mix: g_at.subharmonic_mix,
                    oq_override: g_at.oq_override,
                    bw: Some(eff_vowel_bw),
                    ..KnotProps::simple(p_at.f0_hz, av_k, rd_k, tuned_form)
                },
            );

            if k == v_steps {
                self.prev_formants = tuned_form;
                self.prev_end_av = av_k;
            }
        }

        let v_lbl = if cfg.is_melisma_span {
            format!("{}_melisma", cfg.vowel_phone_label)
        } else {
            cfg.vowel_phone_label.to_string()
        };
        if has_ja_offglide && offglide_dur > 0.005 {
            if let Some(off_v) = cfg.ja_offglide_vowel {
                self.add_phone(cfg.t_span_start, t_offglide_start, &v_lbl, "vowel");
                self.add_phone(t_offglide_start, t_vowel_end, off_v, "vowel_offglide");
            } else {
                self.add_phone(cfg.t_span_start, t_vowel_end, &v_lbl, "vowel");
            }
        } else {
            self.add_phone(cfg.t_span_start, t_vowel_end, &v_lbl, "vowel");
        }

        if has_nasal_coda && coda_dur > 0.005 {
            if let Some(coda_f_base) = coda_form_base {
                let coda_ipa = if let Some(ref allo) = ja_nasal_allo {
                    allo.phone_label
                } else if cfg.zh_coda_kind == Some("ng") {
                    "ŋ"
                } else {
                    "n"
                };
                let c_steps = ((coda_dur / 0.010).ceil() as usize).max(4);
                let vowel_tail_form = self.prev_formants;
                let nasal_ends_in_sokuon = cfg.has_ja_trailing_sokuon;
                let nasal_should_mute_end = nasal_ends_in_sokuon || !effective_next_is_voiced;
                let nasal_reonset_dip =
                    if !nasal_should_mute_end && cfg.span_next_same_pitch_vowel_reonset {
                        0.011_f64.min(coda_dur * 0.28)
                    } else {
                        0.0
                    };

                for c in 1..=c_steps {
                    let u_c = (c as f64) / (c_steps as f64);
                    let t_c = t_vowel_end + u_c * coda_dur;
                    let dt_coda_end = t_nasal_end - t_c;
                    let p_at = self.pitch_contour.sample_at(t_c);
                    let dyn_mul = if ja_nasal_allo.is_some() { 0.87 } else { 0.84 };
                    let g_at = self.compute_note_expression(
                        t_c,
                        p_at.f0_hz,
                        p_at.dynamics * dyn_mul,
                        p_at.vib_signal,
                        p_at.rd_delta,
                        cfg.register,
                        cfg.breathiness,
                        cfg.tension,
                        cfg.growl,
                    );
                    let tuned_coda = tune_singing_formants(&TuneSingingFormantsOptions {
                        base_formants: coda_f_base,
                        f0_hz: p_at.f0_hz,
                        dynamics: p_at.dynamics * dyn_mul,
                        gender: self.gender,
                        style: self.style,
                        f1_tracking: false,
                        vib_signal: p_at.vib_signal,
                    });
                    let blend_rate = if ja_nasal_allo.is_some() { 1.45 } else { 1.25 };
                    let blended = blend_formants(
                        vowel_tail_form,
                        tuned_coda,
                        cos_smooth((u_c * blend_rate).min(1.0)),
                    );

                    let mut av_c = g_at.av * if ja_nasal_allo.is_some() { 0.82 } else { 0.74 };
                    let mut w_nas_c = if let Some(ref allo) = ja_nasal_allo {
                        allo.w_nas
                    } else if cfg.zh_coda_kind == Some("ng") {
                        0.72
                    } else {
                        0.68
                    };
                    let fade_start_frac = if nasal_ends_in_sokuon {
                        0.74
                    } else if ja_nasal_allo.is_some() {
                        0.70
                    } else {
                        0.55
                    };
                    if nasal_reonset_dip > 0.002 && dt_coda_end < nasal_reonset_dip {
                        let u_dip = cos_smooth(1.0 - dt_coda_end / nasal_reonset_dip);
                        av_c *= 1.0 - 0.60 * u_dip;
                    } else if nasal_should_mute_end {
                        if c == c_steps {
                            av_c = 0.0;
                            w_nas_c = 0.0;
                        } else if u_c > fade_start_frac {
                            let u_fade = (u_c - fade_start_frac) / (1.0 - fade_start_frac);
                            let atten = if nasal_ends_in_sokuon { -28.0 } else { -22.0 };
                            av_c *= db_to_gain(atten * u_fade.powf(1.5));
                        }
                    }

                    self.push_knot(
                        t_c,
                        KnotProps {
                            breathy_ah: if av_c > 0.01 {
                                g_at.breathy_ah * 0.65
                            } else {
                                0.0
                            },
                            tilt_db: Some(g_at.tilt_db),
                            w_nas: w_nas_c,
                            nas_zero_hz: Some(coda_target_nas_z),
                            bw: Some(self.singing_bw(
                                p_at.f0_hz,
                                if ja_nasal_allo.is_some() {
                                    false
                                } else {
                                    self.f1_tracking
                                },
                            )),
                            ..KnotProps::simple(
                                p_at.f0_hz,
                                av_c,
                                g_at.rd + if ja_nasal_allo.is_some() { 0.04 } else { 0.06 },
                                blended,
                            )
                        },
                    );
                    self.prev_formants = blended;
                    self.prev_end_av = av_c;
                }
                self.add_phone(
                    t_vowel_end,
                    t_nasal_end,
                    coda_ipa,
                    if ja_nasal_allo.is_some() {
                        "moraic_nasal"
                    } else {
                        "coda_nasal"
                    },
                );
                self.prev_ended_voiced = !nasal_should_mute_end;
                self.prev_ended_with_nasal = !nasal_ends_in_sokuon;
            }
        }

        if cfg.has_ja_trailing_sokuon && sokuon_tail_dur > 0.005 {
            let t_q0 = if has_nasal_coda {
                t_nasal_end
            } else {
                t_vowel_end
            };
            self.stop_closures.push(StopClosureInterval {
                start: t_q0,
                end: cfg.t_span_end,
                ..Default::default()
            });
            self.landmarks.extend_from_slice(&[t_q0, cfg.t_span_end]);
            let cur_prev_f = self.prev_formants;
            self.push_knot(
                t_q0 + 0.002,
                KnotProps {
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        self.pitch_contour.sample_at(t_q0).f0_hz,
                        0.0,
                        self.base_rd + 0.12,
                        cur_prev_f,
                    )
                },
            );
            self.push_knot(
                (t_q0 + 0.006).max(cfg.t_span_end - 0.002),
                KnotProps {
                    bw: Some([
                        self.open_glot_bw1,
                        self.open_glot_bw2,
                        self.bw_base[2],
                        self.bw_base[3],
                    ]),
                    ..KnotProps::simple(
                        self.pitch_contour.sample_at(cfg.t_span_end).f0_hz,
                        0.0,
                        self.base_rd + 0.12,
                        cur_prev_f,
                    )
                },
            );
            self.add_phone(t_q0, cfg.t_span_end, "Q", "sokuon_closure");
            self.prev_ended_voiced = false;
            self.prev_ended_with_nasal = false;
            self.prev_end_av = 0.0;
        } else if !has_nasal_coda {
            self.prev_ended_voiced = effective_next_is_voiced;
            self.prev_ended_with_nasal = false;
        }
    }
}

pub fn compile_singing_score(
    score_input: &SingingScoreInput,
    options: Option<&SingOptions>,
) -> Result<CompileSingingResult, String> {
    compile_singing(score_input, options)
}

pub fn compile_singing(
    score_input: &SingingScoreInput,
    options: Option<&SingOptions>,
) -> Result<CompileSingingResult, String> {
    let mut score: VocalScore = match score_input {
        SingingScoreInput::Dsl(dsl) => parse_singing_dsl(
            dsl,
            options.and_then(|o| o.bpm),
            options.and_then(|o| o.lang.as_deref()),
        )?,
        SingingScoreInput::Score(sc) => sc.clone(),
    };

    if score.notes.is_empty() {
        return Err("compile_singing requires at least one note in `score.notes`.".to_string());
    }

    if let Some(opts) = options {
        if opts.voice.is_some() {
            score.voice = opts.voice;
        }
        if opts.style.is_some() {
            score.style = opts.style;
        }
        if opts.bpm.is_some() {
            score.bpm = opts.bpm;
        }
        if opts.lang.is_some() {
            score.lang = opts.lang.clone();
        }
        if opts.f1_tracking.is_some() {
            score.f1_tracking = opts.f1_tracking;
        }
        if opts.auto_dynamics.is_some() {
            score.auto_dynamics = opts.auto_dynamics;
        }
        if opts.transpose_semitones.is_some() {
            score.transpose_semitones = opts.transpose_semitones;
        }
        if opts.tone_mode.is_some() {
            score.tone_mode = opts.tone_mode;
        }
        if opts.vibrato.is_some() {
            score.vibrato = opts.vibrato;
        }
        if opts.vt_scale.is_some() {
            score.vt_scale = opts.vt_scale;
        }
        if opts.rd_bias.is_some() {
            score.rd_bias = opts.rd_bias;
        }
        opts.apply_noise_floor_override(&mut score.noise_floor_db);
        if opts.seed.is_some() {
            score.seed = opts.seed;
        }
        if opts.lead_silence_sec.is_some() {
            score.lead_silence_sec = opts.lead_silence_sec;
        }
        if opts.tail_silence_sec.is_some() {
            score.tail_silence_sec = opts.tail_silence_sec;
        }
    }

    let bpm = clamp(
        score.bpm.filter(|v| v.is_finite()).unwrap_or(92.0),
        24.0,
        300.0,
    );
    let sec_per_beat = 60.0 / bpm;
    let raw_lang = score
        .lang
        .as_deref()
        .unwrap_or("auto")
        .trim()
        .to_ascii_lowercase();
    let lang = if raw_lang == "auto" || raw_lang.is_empty() {
        detect_singing_language(&score.notes)
    } else {
        SingingLanguage::parse_alias(&raw_lang)
            .unwrap_or_else(|| detect_singing_language(&score.notes))
    };

    let voice = score.voice.unwrap_or(PhoneticsVoice::Female);
    let profile = resolve_voice_profile(voice);
    let gender = profile.gender;
    let style = score.style.unwrap_or(SingingStyle::Pop);
    let tone_mode = score.tone_mode.unwrap_or(MandarinSingingToneMode::Neutral);
    let f1_tracking = score.f1_tracking.unwrap_or(true);
    let auto_dynamics = score.auto_dynamics.unwrap_or(true);
    let transpose = sanitize_transpose_semitones(score.transpose_semitones);
    let vt_scale = clamp(
        score.vt_scale.filter(|v| v.is_finite()).unwrap_or(1.0),
        0.82,
        1.18,
    );
    let rd_bias = clamp(
        score.rd_bias.filter(|v| v.is_finite()).unwrap_or(0.0),
        -0.45,
        0.65,
    );
    let noise_floor_db = score.noise_floor_db.filter(|v| v.is_finite());

    let inv_vt = 1.0 / vt_scale;
    let [pf1, pf2, _, _] = profile.formant_scale;
    let [pbw1, pbw2, pbw3, pbw4] = profile.bw_scale;
    // Pass raw `vt_scale` to `SynthesisPlan`: `klatt-dsp` already applies `profile.high_formant_scale`
    // and `profile.formant_scale` internally, so dividing here previously squared `high_formant_scale`.
    let plan_vt_scale = vt_scale;

    let locus_base_scale = (if gender == VoiceGender::Male {
        0.85
    } else {
        1.0
    }) * inv_vt;
    let cons_freq_scale = (if gender == VoiceGender::Male {
        0.90
    } else {
        1.0
    }) * inv_vt
        * profile.high_formant_scale;
    let base_rd = (if gender == VoiceGender::Male {
        0.92
    } else {
        0.96
    }) + profile.rd_offset;

    let bw_base = if gender == VoiceGender::Male {
        [66.0 * pbw1, 90.0 * pbw2, 132.0 * pbw3, 195.0 * pbw4]
    } else {
        [72.0 * pbw1, 100.0 * pbw2, 148.0 * pbw3, 220.0 * pbw4]
    };
    let open_glot_bw1 = (if gender == VoiceGender::Male {
        202.0
    } else {
        222.0
    }) * pbw1;
    let open_glot_bw2 = (if gender == VoiceGender::Male {
        150.0
    } else {
        168.0
    }) * pbw2;

    let nas_zero_n = (if gender == VoiceGender::Male {
        1320.0
    } else {
        1540.0
    }) * inv_vt
        * pf2;
    let nas_zero_ng = (if gender == VoiceGender::Male {
        2450.0
    } else {
        2850.0
    }) * inv_vt
        * pf2;
    let nas_zero_m = (if gender == VoiceGender::Male {
        670.0
    } else {
        780.0
    }) * inv_vt
        * pf1;

    // Pass 1: Build Musical Timeline, Parse Lyrics, Multi-Syllable `+` & Liaison
    let lead_sil = score
        .lead_silence_sec
        .filter(|v| v.is_finite())
        .map(|v| clamp(v, 0.0, 10.0))
        .unwrap_or(0.145);
    let tail_sil = score
        .tail_silence_sec
        .filter(|v| v.is_finite())
        .map(|v| clamp(v, 0.0, 10.0))
        .unwrap_or(0.22);

    let mut parsed_midis: Vec<Option<f64>> = Vec::with_capacity(score.notes.len());
    for n in &score.notes {
        let raw_m = parse_pitch_to_midi(&n.pitch, 60.0)?;
        parsed_midis.push(raw_m.map(|m| m + transpose));
    }
    let legato_flags: Vec<bool> = score
        .notes
        .iter()
        .map(|n| n.legato.unwrap_or(true))
        .collect();

    let note_langs = resolve_score_note_languages(&score.notes, &parsed_midis, lang);
    let has_any_zh = lang == SingingLanguage::Zh || note_langs.contains(&SingingLanguage::Zh);
    let has_any_en = lang == SingingLanguage::En || note_langs.contains(&SingingLanguage::En);
    let has_any_ja = lang == SingingLanguage::Ja || note_langs.contains(&SingingLanguage::Ja);
    let has_any_ko = lang == SingingLanguage::Ko || note_langs.contains(&SingingLanguage::Ko);

    let zh_resolved_lyrics = if has_any_zh {
        let inputs: Vec<String> = score
            .notes
            .iter()
            .enumerate()
            .map(|(idx, nt)| {
                let m = parsed_midis[idx];
                let lyr = nt.lyric.as_deref().unwrap_or("").trim();
                let low = lyr.to_ascii_lowercase();
                if note_langs[idx] != SingingLanguage::Zh
                    || m.is_none()
                    || low == "r"
                    || low == "rest"
                {
                    if nt.breath.unwrap_or(false) {
                        "换气".to_string()
                    } else {
                        String::new()
                    }
                } else if is_melisma_lyric_token(lyr) {
                    "-".to_string()
                } else if is_cross_language_ipa_note_lyric(lyr, SingingLanguage::Zh) {
                    "啊".to_string()
                } else if lyr.is_empty() {
                    "啊".to_string()
                } else {
                    lyr.to_string()
                }
            })
            .collect();
        Some(resolve_mandarin_singing_lyrics(&inputs))
    } else {
        None
    };

    let ipa_resolved_notes = if lang == SingingLanguage::Ipa {
        Some(resolve_ipa_note_lyrics(
            &score.notes,
            &parsed_midis,
            voice,
            vt_scale,
        ))
    } else {
        None
    };

    let mut inline_ipa_resolved: Vec<Option<ResolvedIpaSingingNoteItem>> =
        vec![None; score.notes.len()];
    if lang != SingingLanguage::Ipa {
        let mut idx = 0usize;
        while idx < score.notes.len() {
            if inline_ipa_resolved[idx].is_none()
                && parsed_midis[idx].is_some()
                && note_langs[idx] == SingingLanguage::Ipa
            {
                let span_items = resolve_inline_ipa_with_continuations(
                    &score.notes,
                    &parsed_midis,
                    idx,
                    voice,
                    vt_scale,
                );
                let mut max_i = idx;
                for (k, item) in span_items {
                    if k < inline_ipa_resolved.len() {
                        inline_ipa_resolved[k] = Some(item);
                        if k > max_i {
                            max_i = k;
                        }
                    }
                }
                idx = max_i + 1;
                continue;
            }
            idx += 1;
        }
    }

    let en_resolved_notes = if has_any_en {
        let masked_notes: Vec<SingingNote> = score
            .notes
            .iter()
            .enumerate()
            .map(|(idx, nt)| {
                if note_langs[idx] == SingingLanguage::En {
                    nt.clone()
                } else {
                    let mut rest_n = nt.clone();
                    rest_n.pitch = NotePitchInput::None;
                    rest_n.lyric = Some(String::new());
                    rest_n
                }
            })
            .collect();
        let masked_midis: Vec<Option<f64>> = parsed_midis
            .iter()
            .enumerate()
            .map(|(idx, &m)| {
                if note_langs[idx] == SingingLanguage::En {
                    m
                } else {
                    None
                }
            })
            .collect();
        let mut resolved = resolve_english_note_lyrics(&masked_notes, &masked_midis);
        let en_legato_safe: Vec<bool> = legato_flags
            .iter()
            .enumerate()
            .map(|(idx, &flg)| {
                if note_langs[idx] != SingingLanguage::En
                    || (idx > 0 && note_langs[idx - 1] != SingingLanguage::En)
                {
                    false
                } else {
                    flg
                }
            })
            .collect();
        apply_english_cross_beat_liaison(&mut resolved, &en_legato_safe);
        Some(resolved)
    } else {
        None
    };

    let ja_resolved_notes = if has_any_ja {
        Some(resolve_japanese_singing_phrase(
            &score.notes,
            &parsed_midis,
            Some(&note_langs),
        ))
    } else {
        None
    };

    let ko_resolved_notes = if has_any_ko {
        Some(resolve_korean_note_lyrics(
            &score.notes,
            &parsed_midis,
            voice,
            vt_scale,
        ))
    } else {
        None
    };

    let tempo_resolver = TempoMapResolver::new(bpm, score.tempo_map.as_deref());
    let mut beat_accum = 0.0_f64;
    let mut beat_cursor = lead_sil;
    let mut note_beat_starts: Vec<f64> = Vec::with_capacity(score.notes.len());
    let mut items: Vec<ScheduledSingingItem> = Vec::with_capacity(score.notes.len());
    let mut active_lyric_spec: Option<SubSyllableSpec> = None;

    const MIN_NOTE_DUR_SEC: f64 = 0.05;

    for (i, raw_note) in score.notes.iter().enumerate() {
        let beat_start_i = beat_accum;
        note_beat_starts.push(beat_start_i);
        let (t_beat, t_nom_end, note_beats) = match raw_note.duration_sec {
            Some(ds) if ds.is_finite() && ds > 0.0 => {
                let eff_ds = ds.max(MIN_NOTE_DUR_SEC);
                let tb = beat_cursor;
                let te = tb + eff_ds;
                let next_beat = tempo_resolver.sec_to_beat((te - lead_sil).max(0.0));
                let nb = (next_beat - beat_start_i).max(eff_ds / sec_per_beat.max(1e-4));
                beat_accum = next_beat.max(beat_start_i);
                beat_cursor = te;
                (tb, te, nb)
            }
            _ => {
                let b_len = raw_note
                    .beats
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(1.0);
                if tempo_resolver.is_constant() {
                    let tb = beat_cursor;
                    let te = (tb + b_len * sec_per_beat).max(tb + MIN_NOTE_DUR_SEC);
                    beat_accum = beat_start_i + b_len;
                    beat_cursor = te;
                    (tb, te, b_len)
                } else {
                    let raw_tb = lead_sil + tempo_resolver.beat_to_sec(beat_start_i);
                    let tb = raw_tb.max(beat_cursor);
                    let raw_te = lead_sil + tempo_resolver.beat_to_sec(beat_start_i + b_len);
                    let te = if raw_te > tb {
                        raw_te
                    } else {
                        tb + (raw_te - raw_tb).max(1e-4)
                    };
                    beat_accum = beat_start_i + b_len;
                    beat_cursor = te;
                    (tb, te, b_len)
                }
            }
        };
        let dur_sec = (t_nom_end - t_beat).max(1e-4);
        let midi = parsed_midis[i];
        let raw_lyric = raw_note.lyric.as_deref().unwrap_or("").trim();
        let raw_lower = raw_lyric.to_ascii_lowercase();

        let note_lang = note_langs[i];
        let sub_spec = if lang == SingingLanguage::Ipa && ipa_resolved_notes.is_some() {
            let r = &ipa_resolved_notes.as_ref().unwrap()[i];
            match r.kind {
                IpaNoteKind::Rest => SubSyllableSpec::empty(
                    SingingLanguage::Ipa,
                    SubNoteKind::Rest,
                    if raw_note.breath.unwrap_or(false) {
                        "breath"
                    } else {
                        ""
                    },
                    "",
                ),
                IpaNoteKind::Melisma => {
                    if active_lyric_spec.is_some() {
                        SubSyllableSpec::empty(SingingLanguage::Ipa, SubNoteKind::Melisma, "-", "-")
                    } else {
                        let fallback_ipa = parse_single_ipa_singing_lyric("a", voice, vt_scale);
                        let mut s = SubSyllableSpec::empty(
                            SingingLanguage::Ipa,
                            SubNoteKind::Lyric,
                            "a",
                            fallback_ipa.phonetic_text.clone(),
                        );
                        s.ipa_syl = Some(fallback_ipa);
                        active_lyric_spec = Some(s.clone());
                        s
                    }
                }
                IpaNoteKind::Lyric => {
                    let mut s = SubSyllableSpec::empty(
                        SingingLanguage::Ipa,
                        SubNoteKind::Lyric,
                        r.display_text.clone(),
                        r.phonetic_text.clone(),
                    );
                    s.ipa_syl = r.syllable.clone();
                    active_lyric_spec = Some(s.clone());
                    s
                }
            }
        } else if let Some(ref r) = inline_ipa_resolved[i] {
            match r.kind {
                IpaNoteKind::Rest => SubSyllableSpec::empty(
                    SingingLanguage::Ipa,
                    SubNoteKind::Rest,
                    if raw_note.breath.unwrap_or(false) {
                        "breath"
                    } else {
                        ""
                    },
                    "",
                ),
                IpaNoteKind::Melisma => {
                    if let Some(ref active) = active_lyric_spec {
                        SubSyllableSpec::empty(active.lang, SubNoteKind::Melisma, "-", "-")
                    } else {
                        let fallback_ipa = parse_single_ipa_singing_lyric("a", voice, vt_scale);
                        let mut s = SubSyllableSpec::empty(
                            SingingLanguage::Ipa,
                            SubNoteKind::Lyric,
                            "a",
                            fallback_ipa.phonetic_text.clone(),
                        );
                        s.ipa_syl = Some(fallback_ipa);
                        active_lyric_spec = Some(s.clone());
                        s
                    }
                }
                IpaNoteKind::Lyric => {
                    let mut s = SubSyllableSpec::empty(
                        SingingLanguage::Ipa,
                        SubNoteKind::Lyric,
                        r.display_text.clone(),
                        r.phonetic_text.clone(),
                    );
                    s.ipa_syl = r.syllable.clone();
                    active_lyric_spec = Some(s.clone());
                    s
                }
            }
        } else if midi.is_none()
            || (note_lang != SingingLanguage::Ipa && (raw_lower == "r" || raw_lower == "rest"))
        {
            SubSyllableSpec::empty(
                note_lang,
                SubNoteKind::Rest,
                if raw_note.breath.unwrap_or(false) {
                    "breath"
                } else {
                    ""
                },
                "",
            )
        } else if is_melisma_lyric_token(raw_lyric) && active_lyric_spec.is_some() {
            let active_lang = active_lyric_spec.as_ref().unwrap().lang;
            SubSyllableSpec::empty(active_lang, SubNoteKind::Melisma, "-", "-")
        } else if note_lang == SingingLanguage::Ko && ko_resolved_notes.is_some() {
            let r = &ko_resolved_notes.as_ref().unwrap()[i];
            match r.kind {
                KoreanNoteKind::Rest => SubSyllableSpec::empty(
                    SingingLanguage::Ko,
                    SubNoteKind::Rest,
                    if raw_note.breath.unwrap_or(false) {
                        "breath"
                    } else {
                        ""
                    },
                    "",
                ),
                KoreanNoteKind::Melisma => {
                    if active_lyric_spec.is_some() {
                        SubSyllableSpec::empty(SingingLanguage::Ko, SubNoteKind::Melisma, "-", "-")
                    } else {
                        let fallback_ipa = parse_single_ipa_singing_lyric("a", voice, vt_scale);
                        let mut s = SubSyllableSpec::empty(
                            SingingLanguage::Ko,
                            SubNoteKind::Lyric,
                            "아",
                            fallback_ipa.phonetic_text.clone(),
                        );
                        s.ipa_syl = Some(fallback_ipa);
                        active_lyric_spec = Some(s.clone());
                        s
                    }
                }
                KoreanNoteKind::Lyric => {
                    let mut s = SubSyllableSpec::empty(
                        SingingLanguage::Ko,
                        SubNoteKind::Lyric,
                        r.display_text.clone(),
                        r.phonetic_text.clone(),
                    );
                    s.ipa_syl = r.syllable.clone();
                    s.ko_liaison_label = r.liaison_label.clone();
                    active_lyric_spec = Some(s.clone());
                    s
                }
            }
        } else if note_lang == SingingLanguage::En && en_resolved_notes.is_some() {
            let r = &en_resolved_notes.as_ref().unwrap()[i];
            match r.kind {
                EnglishNoteKind::Rest => SubSyllableSpec::empty(
                    SingingLanguage::En,
                    SubNoteKind::Rest,
                    if raw_note.breath.unwrap_or(false) {
                        "breath"
                    } else {
                        ""
                    },
                    "",
                ),
                EnglishNoteKind::Melisma => {
                    if let Some(ref active) = active_lyric_spec {
                        SubSyllableSpec::empty(active.lang, SubNoteKind::Melisma, "-", "-")
                    } else {
                        let fb_note = SingingNote {
                            pitch: NotePitchInput::Number(midi.unwrap_or(60.0)),
                            lyric: Some("ah".to_string()),
                            ..SingingNote::default()
                        };
                        let fb_en =
                            &resolve_english_note_lyrics(&[fb_note], &[Some(midi.unwrap_or(60.0))])
                                [0];
                        let mut s = SubSyllableSpec::empty(
                            SingingLanguage::En,
                            SubNoteKind::Lyric,
                            "ah",
                            fb_en.phonetic_text.clone(),
                        );
                        s.en_syl = fb_en.syllable.clone();
                        active_lyric_spec = Some(s.clone());
                        s
                    }
                }
                EnglishNoteKind::Lyric => {
                    let mut s = SubSyllableSpec::empty(
                        SingingLanguage::En,
                        SubNoteKind::Lyric,
                        r.display_text.clone(),
                        r.phonetic_text.clone(),
                    );
                    s.en_syl = r.syllable.clone();
                    s.en_liaison_label = r.liaison_event_label.clone();
                    active_lyric_spec = Some(s.clone());
                    s
                }
            }
        } else if note_lang == SingingLanguage::Ja && is_geminate_token(raw_lyric) {
            parse_japanese_lyric_note(raw_lyric)
        } else if note_lang == SingingLanguage::Zh && zh_resolved_lyrics.is_some() {
            let zr = &zh_resolved_lyrics.as_ref().unwrap()[i];
            let mut s = SubSyllableSpec::empty(
                SingingLanguage::Zh,
                SubNoteKind::Lyric,
                zr.display_text.clone(),
                zr.phonetic_text.clone(),
            );
            s.zh_initial = Some(zr.initial.clone());
            s.zh_final = Some(zr.final_str.clone());
            s.zh_lexical_tone = Some(zr.lexical_tone);
            s.zh_medial_key = zr.medial_key.clone();
            s.zh_nucleus_key = Some(zr.nucleus_key.clone());
            s.zh_offglide_key = zr.offglide_key.clone();
            s.zh_coda = zr.coda.clone();
            s.zh_is_erhua = zr.is_erhua;
            s.zh_is_nasalized_erhua = zr.is_nasalized_erhua;
            active_lyric_spec = Some(s.clone());
            s
        } else {
            // Phrase-resolved Japanese (Kanji expansion + `は->wa`/`へ->e` + `+` multi-mora)
            let ja_opt = ja_resolved_notes
                .as_ref()
                .and_then(|v| v.get(i))
                .and_then(|o| o.as_ref());
            let mut s = if let Some(jr) = ja_opt {
                match jr.kind {
                    JapaneseSingingNoteKind::Rest => SubSyllableSpec::empty(
                        SingingLanguage::Ja,
                        SubNoteKind::Rest,
                        if raw_note.breath.unwrap_or(false) {
                            "breath"
                        } else {
                            ""
                        },
                        "",
                    ),
                    JapaneseSingingNoteKind::GeminateBeat => SubSyllableSpec::empty(
                        SingingLanguage::Ja,
                        SubNoteKind::GeminateBeat,
                        "っ",
                        "Q",
                    ),
                    JapaneseSingingNoteKind::Melisma => {
                        if let Some(ref active) = active_lyric_spec {
                            SubSyllableSpec::empty(active.lang, SubNoteKind::Melisma, "-", "-")
                        } else {
                            parse_japanese_lyric_note("あ")
                        }
                    }
                    JapaneseSingingNoteKind::Lyric => {
                        let norm = if jr.normalized_lyric.is_empty() {
                            if raw_lyric.is_empty() {
                                "あ"
                            } else {
                                raw_lyric
                            }
                        } else {
                            jr.normalized_lyric.as_str()
                        };
                        let mut parsed = parse_japanese_lyric_note(norm);
                        if !jr.display_text.is_empty() {
                            parsed.display_text = jr.display_text.clone();
                        }
                        parsed
                    }
                }
            } else {
                parse_japanese_lyric_note(if raw_lyric.is_empty() {
                    "あ"
                } else {
                    raw_lyric
                })
            };
            if s.kind == SubNoteKind::Lyric {
                active_lyric_spec = Some(s.clone());
            }
            s.lang = if s.kind == SubNoteKind::Melisma {
                s.lang
            } else {
                SingingLanguage::Ja
            };
            s
        };

        let has_explicit_dynamics = raw_note.dynamics.is_some_and(|d| d.is_finite());
        let has_explicit_legato = raw_note.legato.is_some();
        let has_explicit_sigh = raw_note.sigh.is_some();
        let _ = dur_sec;

        let mut default_dyn = 0.72_f64;
        if lang == SingingLanguage::En
            && !has_explicit_dynamics
            && sub_spec.kind == SubNoteKind::Lyric
            && sub_spec
                .en_syl
                .as_ref()
                .is_some_and(|es| es.stress == 0 && !es.word_initial)
        {
            default_dyn = 0.67;
        } else if lang == SingingLanguage::Zh
            && !has_explicit_dynamics
            && sub_spec.kind == SubNoteKind::Lyric
            && sub_spec.zh_lexical_tone == Some(5)
            && raw_note
                .ornament
                .unwrap_or(tone_mode == MandarinSingingToneMode::Ornamental)
        {
            default_dyn = 0.63;
        }

        let item_midi = if matches!(sub_spec.kind, SubNoteKind::Rest | SubNoteKind::GeminateBeat) {
            None
        } else {
            midi
        };
        let sustained_spec = match sub_spec.kind {
            SubNoteKind::Lyric => Some(sub_spec.clone()),
            SubNoteKind::Melisma => active_lyric_spec.clone(),
            _ => None,
        };

        items.push(ScheduledSingingItem {
            index: i,
            beat_time: t_beat,
            nominal_end: t_nom_end,
            effective_end: t_nom_end,
            pre_utterance_sec: 0.0,
            midi: item_midi,
            f0_target_hz: item_midi.map_or(0.0, midi_to_hz),
            note_beats,
            dynamics: clamp(
                if has_explicit_dynamics {
                    raw_note.dynamics.unwrap()
                } else {
                    default_dyn
                },
                0.08,
                1.0,
            ),
            has_explicit_dynamics,
            has_explicit_legato,
            has_explicit_sigh,
            legato: raw_note.legato.unwrap_or(true),
            portamento: raw_note.portamento.unwrap_or(false),
            breath: raw_note.breath.unwrap_or(false),
            ornament: raw_note.ornament,
            sigh: raw_note.sigh,
            vibrato: raw_note.vibrato,
            consonant_velocity: clamp(
                raw_note
                    .consonant_velocity
                    .filter(|v| v.is_finite())
                    .unwrap_or(1.0),
                0.5,
                3.2,
            ),
            register: SingingRegister::parse_opt(raw_note.register.as_deref()),
            breathiness: raw_note
                .breathiness
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 1.0)),
            tension: raw_note
                .tension
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, -1.0, 1.0)),
            growl: raw_note
                .growl
                .filter(|v| v.is_finite())
                .map(|v| clamp(v, 0.0, 1.0)),
            ornaments: raw_note.ornaments.clone(),
            pitch_bend_cents: raw_note.pitch_bend_cents.filter(|v| v.is_finite()),
            humanize_pre_breath: false,
            spec: sub_spec,
            sustained_spec,
            defers_tail_to_melisma: false,
            onset_category: OnsetPitchCategory::None,
            same_pitch_vowel_reonset: false,
            auto_phrase_sigh: false,
        });
    }

    // Deterministic FNV-1a seed matching JS `Math.imul(h, 16777619)`
    let seed = match score.seed {
        Some(s) => s,
        None => {
            let mut h: u32 = 2166136261;
            for it in &items {
                let m_val = it.midi.unwrap_or(0.0);
                let m_str = if m_val.fract() == 0.0 {
                    format!("{}", m_val as i64)
                } else {
                    format!("{m_val}")
                };
                let s = format!("{m_str}:{}", it.spec.display_text);
                for code_unit in s.encode_utf16() {
                    h ^= code_unit as u32;
                    h = h.wrapping_mul(16777619);
                }
            }
            h
        }
    };

    // Apply deterministic `HumanizeConfig` timing shifts, pitch drift, and pre-breath before P-Center scheduling
    let humanize_dyn_muls: Option<Vec<f64>> = if let Some(ref h_cfg) = score.humanize {
        let deltas = compute_humanize_deltas_with_tempo(
            &score.notes,
            &note_beat_starts,
            h_cfg,
            seed,
            Some(&tempo_resolver),
        );
        let n_items = items.len();
        for i in 0..n_items {
            let Some(d) = deltas.get(i) else { continue };
            if d.timing_shift_sec.is_finite() && d.timing_shift_sec.abs() > 1e-6 {
                let cur_start = items[i].beat_time;
                let cur_end = if i + 1 < n_items {
                    items[i].nominal_end.min(items[i + 1].beat_time)
                } else {
                    items[i].nominal_end
                };
                let min_start = if i == 0 {
                    0.02_f64.min(cur_start)
                } else {
                    (items[i - 1].beat_time + 0.045).min(cur_start)
                };
                let max_start = if i + 1 < n_items {
                    (cur_end - 0.045).max(cur_start)
                } else {
                    (cur_end - 0.05).max(cur_start)
                };
                let shifted = clamp(cur_start + d.timing_shift_sec, min_start, max_start);
                items[i].beat_time = shifted;
                if i > 0 {
                    items[i - 1].nominal_end = shifted;
                    items[i - 1].effective_end = shifted;
                }
            }
            if d.pitch_drift_cents.is_finite() && d.pitch_drift_cents.abs() > 1e-6 {
                items[i].pitch_bend_cents =
                    Some(items[i].pitch_bend_cents.unwrap_or(0.0) + d.pitch_drift_cents);
            }
            if d.inject_pre_breath && items[i].midi.is_some() {
                if i > 0
                    && items[i - 1].spec.kind == SubNoteKind::Rest
                    && (items[i - 1].nominal_end - items[i - 1].beat_time) >= 0.095
                {
                    items[i - 1].breath = true;
                } else {
                    items[i].humanize_pre_breath = true;
                }
            }
        }
        if let Some(last) = items.last_mut() {
            let last_shift = deltas
                .last()
                .map(|d| d.timing_shift_sec)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            last.nominal_end = (last.nominal_end + last_shift).max(last.beat_time + 0.05);
            last.effective_end = last.nominal_end;
            beat_cursor = last.nominal_end;
        }
        Some(deltas.into_iter().map(|d| d.dynamics_mul).collect())
    } else {
        None
    };

    // Mark `defers_tail_to_melisma` & compute P-Center `pre_utterance_sec`
    for i in 0..items.len() {
        let nxt_is_melisma = items
            .get(i + 1)
            .is_some_and(|nxt| nxt.spec.kind == SubNoteKind::Melisma);
        if nxt_is_melisma && items[i].sustained_spec.is_some() {
            items[i].defers_tail_to_melisma = true;
        }

        let (
            has_prev,
            prev_is_rest_or_gem,
            prev_has_trailing_sokuon,
            prev_was_gem_beat,
            prev_dur,
            prev_ja_trailing_nasal,
            prev_has_en_coda,
            prev_midi_opt,
        ) = if i > 0 {
            let prev = &items[i - 1];
            let p_trail_q = prev
                .sustained_spec
                .as_ref()
                .is_some_and(|ss| ss.lang == SingingLanguage::Ja && ss.ja_trailing_sokuon)
                && !prev.defers_tail_to_melisma;
            let p_gem_beat = prev.spec.kind == SubNoteKind::GeminateBeat || p_trail_q;
            let p_dur = prev.nominal_end - prev.beat_time;
            let p_ja_nas = prev
                .sustained_spec
                .as_ref()
                .is_some_and(|ss| ss.ja_trailing_nasal);
            let p_en_coda = !prev.defers_tail_to_melisma
                && prev.sustained_spec.as_ref().is_some_and(|ss| {
                    (ss.lang == SingingLanguage::En
                        && ss.en_syl.as_ref().is_some_and(|es| !es.coda.is_empty()))
                        || (matches!(ss.lang, SingingLanguage::Ipa | SingingLanguage::Ko)
                            && ss.ipa_syl.as_ref().is_some_and(|is| !is.coda.is_empty()))
                });
            (
                true,
                matches!(
                    prev.spec.kind,
                    SubNoteKind::Rest | SubNoteKind::GeminateBeat
                ),
                p_trail_q,
                p_gem_beat,
                p_dur,
                p_ja_nas,
                p_en_coda,
                prev.midi,
            )
        } else {
            (false, false, false, false, 0.0, false, false, None)
        };

        let cur_nom_dur = items[i].nominal_end - items[i].beat_time;
        let pre_est = estimate_raw_pre_utterance_sec(
            &items[i].spec,
            items[i].consonant_velocity,
            prev_was_gem_beat,
            cur_nom_dur,
        );
        items[i].onset_category = pre_est.category;

        let prev_min_dur = if has_prev {
            min_effective_duration_sec(items[i - 1].spec.kind, prev_dur)
        } else {
            0.0
        };
        let prev_max_borrow = (prev_dur - prev_min_dur).max(0.0);

        let mut computed_pre_sec = 0.0_f64;
        if pre_est.raw_pre_sec > 0.001 {
            let cur_vel_scale = clamp(
                1.0 / clamp(items[i].consonant_velocity, 0.5, 3.2),
                0.35,
                1.65,
            );
            let cur_short_u = clamp((cur_nom_dur - 0.090) / (0.22 - 0.090), 0.0, 1.0);
            let cur_short_cap = if cur_nom_dur < 0.22 {
                0.021_f64.max(
                    cur_nom_dur
                        * (0.24 + 0.34 * cos_smooth(cur_short_u))
                        * 1.0_f64.min(0.65 + 0.35 * cur_vel_scale),
                )
            } else {
                0.135
            };

            let prev_is_breath = has_prev && items[i - 1].breath;
            let max_headroom = if !has_prev {
                0.130_f64
                    .min(cur_short_cap)
                    .min((lead_sil - clamp((lead_sil - 0.045) * 0.5, 0.0, 0.015)).max(0.0))
            } else if prev_is_breath {
                // Preserve >= 95 ms of inhalation space before borrowing consonant pre-utterance
                let breath_headroom = (prev_dur - 0.095).max(0.018_f64.min(prev_dur * 0.35));
                0.135_f64
                    .min(cur_short_cap)
                    .min(breath_headroom)
                    .min(prev_max_borrow)
            } else if prev_is_rest_or_gem {
                0.135_f64.min(cur_short_cap).min(prev_max_borrow)
            } else if prev_has_trailing_sokuon {
                let sokuon_frac = if prev_ja_trailing_nasal { 0.21 } else { 0.30 };
                let sokuon_window = clamp(prev_dur * sokuon_frac, 0.022, 0.080);
                0.065_f64
                    .min(cur_short_cap)
                    .min(0.018_f64.max(sokuon_window * 0.58))
                    .min(prev_max_borrow)
            } else {
                let prev_short_u = clamp((prev_dur - 0.090) / (0.22 - 0.090), 0.0, 1.0);
                let base_borrow_frac = if prev_has_en_coda { 0.38 } else { 0.42 };
                let borrow_frac = if prev_dur < 0.22 {
                    base_borrow_frac * (0.56 + 0.44 * cos_smooth(prev_short_u))
                } else {
                    base_borrow_frac
                };
                0.118_f64
                    .min(cur_short_cap)
                    .min(0.019_f64.max(prev_dur * borrow_frac))
                    .min(prev_max_borrow)
            };
            computed_pre_sec = pre_est.raw_pre_sec.min(max_headroom).max(0.0);
            items[i].pre_utterance_sec = computed_pre_sec;
        }

        if has_prev {
            let cur_beat = items[i].beat_time;
            let cur_detached = !items[i].legato && items[i].midi.is_some();
            let prev = &mut items[i - 1];
            if computed_pre_sec > 0.0 {
                prev.effective_end =
                    (prev.beat_time + prev_min_dur).max(cur_beat - computed_pre_sec);
            }
            // True acoustic detachment gap when `legato: false` on a pitched note following a pitched note
            if cur_detached && prev.midi.is_some() {
                let avail = (prev.effective_end - (prev.beat_time + prev_min_dur)).max(0.0);
                let detach_gap = (prev_dur * 0.18).min(0.030).min(avail);
                prev.effective_end -= detach_gap;
            }
        }

        let cur = &mut items[i];
        if !cur.has_explicit_legato
            && cur.spec.kind == SubNoteKind::Lyric
            && cur.midi.is_some()
            && prev_midi_opt.is_some()
            && (cur.midi.unwrap() - prev_midi_opt.unwrap()).abs() < 0.05
            && cur.pre_utterance_sec <= 0.002
            && !(cur.spec.lang == SingingLanguage::Ja
                && cur.spec.ja_unit_type == Some(JapaneseUnitType::N))
        {
            cur.same_pitch_vowel_reonset = true;
        }
    }

    verify_scheduled_items_invariants(&items)?;

    let total_duration = (beat_cursor + tail_sil).max(0.05);

    let mut pitched_midis: Vec<f64> = items.iter().filter_map(|it| it.midi).collect();
    pitched_midis.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_midi = if !pitched_midis.is_empty() {
        pitched_midis[pitched_midis.len() >> 1]
    } else if gender == VoiceGender::Male {
        55.0
    } else {
        64.0
    };
    let f0_ref = clamp(midi_to_hz(median_midi), 65.0, 780.0);

    // Auto-Dynamics & Phrase-Final Sigh
    if auto_dynamics && !pitched_midis.is_empty() {
        let voice_center_midi = (if gender == VoiceGender::Male {
            52.0
        } else {
            64.0
        }) + 8.0 * clamp(profile.f0_scale, 0.75, 1.30).log2();
        let anchor_midi =
            0.42 * clamp(
                median_midi,
                voice_center_midi - 6.0,
                voice_center_midi + 6.0,
            ) + 0.58 * voice_center_midi;

        let mut phrases: Vec<Vec<usize>> = Vec::new();
        let mut cur_phrase: Vec<usize> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let dur = it.nominal_end - it.beat_time;
            let is_phrase_break = it.spec.kind == SubNoteKind::Rest && (it.breath || dur >= 0.12);
            if is_phrase_break {
                if !cur_phrase.is_empty() {
                    phrases.push(std::mem::take(&mut cur_phrase));
                }
            } else if it.midi.is_some() {
                cur_phrase.push(i);
            }
        }
        if !cur_phrase.is_empty() {
            phrases.push(cur_phrase);
        }

        for p_idxs in phrases {
            if p_idxs.is_empty() {
                continue;
            }
            let mut weighted_midi_sum = 0.0_f64;
            let mut weight_sum = 0.0_f64;
            let mut phrase_max_midi = f64::NEG_INFINITY;
            let mut phrase_min_midi = f64::INFINITY;
            for &idx in &p_idxs {
                let it = &items[idx];
                let m = it.midi.unwrap();
                let w = (it.nominal_end - it.beat_time).max(0.05);
                weighted_midi_sum += m * w;
                weight_sum += w;
                if m > phrase_max_midi {
                    phrase_max_midi = m;
                }
                if m < phrase_min_midi {
                    phrase_min_midi = m;
                }
            }
            let phrase_mean_midi = if weight_sum > 0.0 {
                weighted_midi_sum / weight_sum
            } else {
                anchor_midi
            };
            let phrase_start = items[p_idxs[0]].beat_time;
            let phrase_end = items[*p_idxs.last().unwrap()].nominal_end;
            let phrase_dur = (phrase_end - phrase_start).max(0.08);
            let phrase_span_semis = phrase_max_midi - phrase_min_midi;

            for (m, &idx) in p_idxs.iter().enumerate() {
                if items[idx].has_explicit_dynamics {
                    continue;
                }
                let it_midi = items[idx].midi.unwrap();
                let note_delta = it_midi - anchor_midi;
                let phrase_delta = phrase_mean_midi - anchor_midi;
                let eff_semis = 0.68 * note_delta + 0.32 * phrase_delta;
                let tessitura_dyn = 0.715 + 0.021 * eff_semis;

                let mut arch = 0.0_f64;
                if p_idxs.len() >= 2 {
                    let t_mid = 0.5 * (items[idx].beat_time + items[idx].nominal_end);
                    let u_time = clamp((t_mid - phrase_start) / phrase_dur, 0.0, 1.0);
                    let u_idx = (m as f64) / ((p_idxs.len() - 1).max(1) as f64);
                    let u = 0.65 * u_time + 0.35 * u_idx;
                    let is_high_climax_start =
                        m == 0 && it_midi >= phrase_max_midi - 0.5 && it_midi >= anchor_midi + 5.0;
                    let start_dip = if is_high_climax_start { -0.014 } else { -0.032 };
                    let is_high_climax_tail =
                        it_midi >= phrase_max_midi - 1.0 && it_midi >= anchor_midi + 4.0;
                    let end_target = if is_high_climax_tail { 0.038 } else { -0.040 };
                    let peak_pos = 0.62;
                    let peak_lift = 0.046;
                    arch = if u <= peak_pos {
                        start_dip + (peak_lift - start_dip) * cos_smooth(u / peak_pos)
                    } else {
                        peak_lift
                            + (end_target - peak_lift)
                                * cos_smooth((u - peak_pos) / (1.0 - peak_pos))
                    };
                    if phrase_span_semis >= 2.0 && it_midi >= phrase_max_midi - 1.0 {
                        arch += 0.016 * clamp(1.0 - (phrase_max_midi - it_midi) / 2.0, 0.0, 1.0);
                    }
                }

                let mut prosody_delta = 0.0_f64;
                if lang == SingingLanguage::En
                    && items[idx].spec.kind == SubNoteKind::Lyric
                    && items[idx]
                        .spec
                        .en_syl
                        .as_ref()
                        .is_some_and(|es| es.stress == 0 && !es.word_initial)
                {
                    prosody_delta = -0.035;
                } else if lang == SingingLanguage::Zh
                    && items[idx].spec.kind == SubNoteKind::Lyric
                    && items[idx].spec.zh_lexical_tone == Some(5)
                    && items[idx]
                        .ornament
                        .unwrap_or(tone_mode == MandarinSingingToneMode::Ornamental)
                {
                    prosody_delta = -0.055;
                }

                items[idx].dynamics = clamp(tessitura_dyn + arch + prosody_delta, 0.54, 0.94);
            }
        }

        if matches!(
            style,
            SingingStyle::Pop
                | SingingStyle::Ballad
                | SingingStyle::BreathyBallad
                | SingingStyle::Anime
        ) {
            for i in 0..items.len() {
                let followed_by_rest_or_end = items
                    .get(i + 1)
                    .is_none_or(|nxt| nxt.spec.kind == SubNoteKind::Rest);
                let cur = &items[i];
                if cur.has_explicit_sigh
                    || cur.midi.is_none()
                    || cur.defers_tail_to_melisma
                    || cur.note_beats < 1.8
                    || !followed_by_rest_or_end
                {
                    continue;
                }
                let has_trailing_sokuon = cur
                    .sustained_spec
                    .as_ref()
                    .is_some_and(|ss| ss.lang == SingingLanguage::Ja && ss.ja_trailing_sokuon);
                let has_en_obs_coda = cur.sustained_spec.as_ref().is_some_and(|ss| {
                    (ss.lang == SingingLanguage::En
                        && ss.en_syl.as_ref().is_some_and(|es| {
                            es.coda.iter().any(|c| {
                                !english_consonant_spec(&c.spec_key).is_some_and(|sp| sp.sonorant)
                            })
                        }))
                        || (matches!(ss.lang, SingingLanguage::Ipa | SingingLanguage::Ko)
                            && ss
                                .ipa_syl
                                .as_ref()
                                .is_some_and(|is| is.coda.iter().any(|c| !c.sonorant)))
                });
                if !has_trailing_sokuon && !has_en_obs_coda {
                    items[i].auto_phrase_sigh = true;
                    items[i].sigh = Some(true);
                }
            }
        }
    }

    // Apply `HumanizeConfig` dynamics multipliers after auto_dynamics
    if let Some(ref dyn_muls) = humanize_dyn_muls {
        for (it, &mul) in items.iter_mut().zip(dyn_muls.iter()) {
            if mul.is_finite() && (mul - 1.0).abs() > 1e-6 {
                it.dynamics = clamp(it.dynamics * mul, 0.12, 1.0);
            }
        }
    }

    // Pass 2: Continuous Saitou 2nd-order Pitch & AM-FM Vibrato Curve
    let pitch_specs: Vec<PitchModelNoteSpec> = items
        .iter()
        .map(|it| PitchModelNoteSpec {
            beat_time: it.beat_time,
            end_time: it.effective_end,
            midi: it.midi,
            is_melisma: it.spec.kind == SubNoteKind::Melisma,
            portamento: it.portamento,
            legato: it.legato,
            onset_category: it.onset_category,
            dynamics: Some(it.dynamics),
            lexical_tone: it.spec.zh_lexical_tone,
            ornament: it.ornament,
            sigh: it.sigh,
            vibrato: it.vibrato,
            ornaments: it.ornaments.clone(),
            pitch_bend_cents: it.pitch_bend_cents,
        })
        .collect();

    let pitch_extras = PitchContourExtras {
        automation: score.automation.as_ref(),
        pitch_override: score.pitch_override.as_ref(),
        tempo_map: Some(&tempo_resolver),
        lead_silence_sec: lead_sil,
    };
    let pitch_contour = build_singing_pitch_contour_ext(
        &pitch_specs,
        total_duration,
        style,
        score.vibrato.as_ref(),
        tone_mode,
        seed,
        Some(gender),
        Some(&pitch_extras),
    );

    // Pass 3: Emit Pre-Utterance Consonants, Tuned Vowel Nuclei & Melisma Codas
    let mut b = SingingPlanBuilder {
        lang,
        gender,
        style,
        f1_tracking,
        f0_ref,
        vt_scale,
        inv_vt,
        lead_sil,
        tempo_resolver: &tempo_resolver,
        automation: score.automation.as_ref(),
        active_ornament_release: None,
        active_humanize_breath_window: None,
        profile,
        locus_base_scale,
        cons_freq_scale,
        base_rd,
        rd_bias,
        bw_base,
        open_glot_bw1,
        open_glot_bw2,
        nas_zero_n,
        nas_zero_ng,
        pitch_contour: &pitch_contour,
        knots: Vec::with_capacity(items.len() * 14 + 8),
        landmarks: Vec::with_capacity(items.len() * 3),
        stop_closures: Vec::new(),
        consonants: Vec::new(),
        phones_gt: Vec::with_capacity(items.len() * 3),
        events_gt: Vec::with_capacity(items.len() + 4),
        prev_formants: [500.0, 1500.0, 2500.0, 3500.0],
        prev_ended_voiced: false,
        prev_ended_with_nasal: false,
        prev_end_av: 0.0,
    };

    let first_sustained = items.iter().find_map(|it| it.sustained_spec.as_ref());
    let init_base_form = b.get_primary_speech_formants(first_sustained, false);
    let init_p0 = pitch_contour.sample_at(0.0);
    let init_form = tune_singing_formants(&TuneSingingFormantsOptions {
        base_formants: init_base_form,
        f0_hz: init_p0.f0_hz,
        dynamics: 0.65,
        gender,
        style,
        f1_tracking,
        vib_signal: 0.0,
    });
    b.prev_formants = init_form;
    b.push_knot(
        0.0,
        KnotProps {
            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
            ..KnotProps::simple(init_p0.f0_hz, 0.0, base_rd + 0.18, init_form)
        },
    );

    let mut notes_gt: Vec<SingingNoteGroundTruth> = Vec::with_capacity(items.len());
    let fallback_en_t_unasp = *english_consonant_spec("T_UNASP").unwrap();
    let fallback_en_n = *english_consonant_spec("N").unwrap();

    for i in 0..items.len() {
        let it = &items[i];
        let prev_it = if i > 0 { Some(&items[i - 1]) } else { None };
        let next_it = items.get(i + 1);

        // Configure per-note FallOff/Doit breathy glide release & humanized pre-breath window
        b.active_ornament_release = it.ornaments.as_ref().and_then(|orns| {
            orns.iter().rev().find_map(|orn| match orn {
                PitchOrnament::FallOff { dur_ms, .. } | PitchOrnament::Doit { dur_ms, .. } => {
                    let note_span = (it.effective_end - it.beat_time).max(0.0);
                    if note_span < 0.06 {
                        return None;
                    }
                    let req = dur_ms
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(115.0)
                        * 0.001;
                    let w_dur = clamp(req, 0.04, note_span * 0.55);
                    Some((
                        (it.effective_end - w_dur).max(it.beat_time + 0.02),
                        it.effective_end,
                    ))
                }
                _ => None,
            })
        });
        b.active_humanize_breath_window = if it.humanize_pre_breath && it.midi.is_some() {
            Some((it.beat_time, (it.beat_time + 0.045).min(it.effective_end)))
        } else {
            None
        };

        let prev_has_trailing_sokuon = prev_it.is_some_and(|p| {
            p.sustained_spec
                .as_ref()
                .is_some_and(|ss| ss.lang == SingingLanguage::Ja && ss.ja_trailing_sokuon)
                && !p.defers_tail_to_melisma
        });
        let prev_was_gem_beat = prev_it
            .is_some_and(|p| p.spec.kind == SubNoteKind::GeminateBeat || prev_has_trailing_sokuon);
        let cur_has_trailing_sokuon = it
            .sustained_spec
            .as_ref()
            .is_some_and(|ss| ss.lang == SingingLanguage::Ja && ss.ja_trailing_sokuon)
            && !it.defers_tail_to_melisma;
        let next_same_pitch_vowel_reonset = next_it.is_some_and(|n| n.same_pitch_vowel_reonset);
        let cur_nom_dur = it.nominal_end - it.beat_time;
        let fast_clarity_gain = compute_fast_voiceless_clarity_gain(style, bpm, cur_nom_dur);

        let next_pre_info = match next_it {
            Some(nxt) => estimate_raw_pre_utterance_sec(
                &nxt.spec,
                nxt.consonant_velocity,
                it.spec.kind == SubNoteKind::GeminateBeat || cur_has_trailing_sokuon,
                nxt.nominal_end - nxt.beat_time,
            ),
            None => PreUtteranceEstimate {
                raw_pre_sec: 0.0,
                category: OnsetPitchCategory::None,
                starts_voiceless: true,
            },
        };
        let next_is_voiced_continuation = !cur_has_trailing_sokuon
            && next_it.is_some_and(|nxt| {
                nxt.legato
                    && nxt.midi.is_some()
                    && !next_pre_info.starts_voiceless
                    && !matches!(nxt.spec.kind, SubNoteKind::Rest | SubNoteKind::GeminateBeat)
            });

        // Case A: Musical Rest or Inhalation Breath
        if it.spec.kind == SubNoteKind::Rest {
            let t_start = it.beat_time;
            let t_end = it.effective_end;
            let dur = (t_end - t_start).max(0.01);
            let p_mid = pitch_contour.sample_at(t_start + dur * 0.5);

            if it.breath && dur >= 0.085 {
                let catch_gap = clamp(dur * 0.14, 0.016, 0.026);
                let br_dur = clamp(dur * 0.74, 0.055, 0.28);
                let t_br_end = (t_end - catch_gap).max(t_start + 0.045);
                let t_br_start = (t_start + 0.010).max(t_br_end - br_dur);
                let eff_br_dur = (t_br_end - t_br_start).max(0.040);
                // Scale inhalation vocal-tract formants by voice profile + vt_scale, and shape 35%
                // toward the upcoming note's vowel (anticipatory oral cavity opening).
                let neutral_br: SingingFormantQuad = if gender == VoiceGender::Male {
                    [
                        510.0 * inv_vt * profile.formant_scale[0],
                        1360.0 * inv_vt * profile.formant_scale[1],
                        2480.0 * inv_vt * profile.formant_scale[2],
                        3500.0 * inv_vt * profile.formant_scale[3],
                    ]
                } else {
                    [
                        575.0 * inv_vt * profile.formant_scale[0],
                        1540.0 * inv_vt * profile.formant_scale[1],
                        2860.0 * inv_vt * profile.formant_scale[2],
                        4020.0 * inv_vt * profile.formant_scale[3],
                    ]
                };
                let next_v_form = next_it
                    .and_then(|n| n.sustained_spec.as_ref())
                    .map(|ss| b.get_primary_speech_formants(Some(ss), false));
                let br_form = match next_v_form {
                    Some(nf) => blend_formants(neutral_br, nf, 0.35),
                    None => neutral_br,
                };
                let br_bw_open = [
                    open_glot_bw1 * 1.20,
                    open_glot_bw2 * 1.20,
                    bw_base[2] * 1.15,
                    bw_base[3] * 1.10,
                ];
                // 5-knot asymmetric inhalation contour: slow accelerating draw -> crisp glottal catch
                let knots_br = [
                    (0.00, 0.000),
                    (0.28, 0.115),
                    (0.62, 0.215),
                    (0.86, 0.155),
                    (1.00, 0.000),
                ];
                for &(frac, ah_lvl) in &knots_br {
                    b.push_knot(
                        t_br_start + eff_br_dur * frac,
                        KnotProps {
                            ah: ah_lvl,
                            bw: Some(br_bw_open),
                            ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.62, br_form)
                        },
                    );
                }
                b.consonants.push(ConsonantDescriptor {
                    start: t_br_start,
                    end: t_br_end,
                    kind: Some("fricative".to_string()),
                    use_jet_model: Some(false),
                    bp_low: Some(520.0 * cons_freq_scale),
                    bp_high: Some(4600.0 * cons_freq_scale),
                    peak1: Some(br_form[1]),
                    peak2: Some(br_form[2]),
                    bw1: Some(560.0 * cons_freq_scale),
                    bw2: Some(920.0 * cons_freq_scale),
                    hp_stages: Some(1),
                    lp_stages: Some(2),
                    soft_lp_hz: Some(3600.0 * cons_freq_scale),
                    amp_rel: Some(0.032),
                    attack_ms: Some((eff_br_dur * 580.0).round().max(18.0)),
                    release_ms: Some((eff_br_dur * 220.0).round().max(10.0)),
                    ..Default::default()
                });
                b.add_phone(t_br_start, t_br_end, "h", "breath_inhale");
                b.events_gt.push(GroundTruthEvent {
                    t: t_br_start,
                    kind: "breath".to_string(),
                    label: "phrase_breath".to_string(),
                });
            } else {
                let prev_f = b.prev_formants;
                b.push_knot(
                    (t_start + 0.010).min(t_end),
                    KnotProps {
                        bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                        ..KnotProps::simple(p_mid.f0_hz, 0.0, base_rd + 0.16, prev_f)
                    },
                );
                b.add_phone(t_start, t_end, "", "silence");
            }

            notes_gt.push(SingingNoteGroundTruth {
                index: i,
                xmin: t_start,
                beat_time: t_start,
                xmax: t_end,
                text: it.spec.display_text.clone(),
                phonetic: String::new(),
                midi: None,
                f0_hz: 0.0,
                pre_utterance_sec: 0.0,
                is_melisma: false,
                is_rest: true,
            });
            b.prev_ended_voiced = false;
            b.prev_ended_with_nasal = false;
            b.prev_end_av = 0.0;
            continue;
        }

        // Case B: Standalone Japanese Sokuon Geminate Closure Beat (`っ`)
        if it.spec.kind == SubNoteKind::GeminateBeat {
            let t_start = it.beat_time;
            let t_end = it.effective_end;
            let p_at = pitch_contour.sample_at(t_start);
            let prev_f = b.prev_formants;
            b.stop_closures.push(StopClosureInterval {
                start: t_start,
                end: t_end,
                ..Default::default()
            });
            b.push_knot(
                (t_start + 0.004).min(t_end),
                KnotProps {
                    bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                    ..KnotProps::simple(p_at.f0_hz, 0.0, base_rd + 0.14, prev_f)
                },
            );
            b.push_knot(
                (t_start + 0.010).max(t_end - 0.004).min(t_end),
                KnotProps {
                    bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                    ..KnotProps::simple(p_at.f0_hz, 0.0, base_rd + 0.14, prev_f)
                },
            );
            b.add_phone(t_start, t_end, "Q", "sokuon_closure");
            notes_gt.push(SingingNoteGroundTruth {
                index: i,
                xmin: t_start,
                beat_time: t_start,
                xmax: t_end,
                text: "っ".to_string(),
                phonetic: "Q".to_string(),
                midi: None,
                f0_hz: 0.0,
                pre_utterance_sec: 0.0,
                is_melisma: false,
                is_rest: true,
            });
            b.prev_ended_voiced = false;
            b.prev_ended_with_nasal = false;
            b.prev_end_av = 0.0;
            continue;
        }

        // Case C: Pitched Lyric Note or Melisma Continuation
        let active_sub = it.sustained_spec.as_ref().unwrap();
        let is_melisma = it.spec.kind == SubNoteKind::Melisma;
        let t_beat = it.beat_time;
        let t_cons_start = t_beat - it.pre_utterance_sec;
        let t_rime_end = it.effective_end.max(t_beat);
        let rime_dur = (t_rime_end - t_beat).max(0.0);

        let p_beat = pitch_contour.sample_at(t_beat);
        let first_speech_vowel = b.get_primary_speech_formants(Some(active_sub), is_melisma);
        let tuned_onset_vowel = tune_singing_formants(&TuneSingingFormantsOptions {
            base_formants: first_speech_vowel,
            f0_hz: p_beat.f0_hz,
            dynamics: it.dynamics,
            gender,
            style,
            f1_tracking,
            vib_signal: p_beat.vib_signal,
        });

        // Branch C-IPA & C-KO: Universal IPA & Korean Singing Synthesis
        if matches!(active_sub.lang, SingingLanguage::Ipa | SingingLanguage::Ko) {
            if !is_melisma {
                if let Some(ref lbl) = it.spec.ko_liaison_label {
                    b.events_gt.push(GroundTruthEvent {
                        t: t_cons_start,
                        kind: "liaison".to_string(),
                        label: lbl.clone(),
                    });
                }
            }
            let ipa_syl = active_sub.ipa_syl.as_ref().unwrap();
            let mut onset_locus_form: Option<SingingFormantQuad> = None;
            let mut onset_locus_weight = 0.0_f64;
            let mut onset_trans_sec = 0.0_f64;
            let mut onset_ah_carry = 0.0_f64;
            let mut onset_rd_carry = 0.0_f64;
            let mut is_nasal_onset = false;
            let mut ini_nas_zero = nas_zero_n;

            if !is_melisma && it.pre_utterance_sec > 0.003 && !ipa_syl.onset.is_empty() {
                let pre_dur = it.pre_utterance_sec;
                let cluster_plan = build_ipa_onset_cluster_plan(Some(ipa_syl), 1.0);
                let segs = &cluster_plan.segments;
                let scale_ratio = pre_dur / cluster_plan.raw_pre_sec.max(1e-4);

                let mut seg_cursor = t_cons_start;
                for (c_idx, seg_plan) in segs.iter().enumerate() {
                    let c_item = &seg_plan.item;
                    let c_seg = &c_item.seg;
                    let sp = &c_item.spec;
                    let is_last_in_cluster = c_idx + 1 == segs.len();
                    let t_seg0 = seg_cursor;
                    let t_seg1 = if is_last_in_cluster {
                        t_beat
                    } else {
                        seg_cursor + seg_plan.raw_dur_sec * scale_ratio
                    };
                    let seg_dur = (t_seg1 - t_seg0).max(0.008);
                    seg_cursor = t_seg1;

                    let p_seg_mid = pitch_contour.sample_at(0.5 * (t_seg0 + t_seg1));
                    let p_seg_end = pitch_contour.sample_at(t_seg1);
                    let raw_loc = sp.locus;
                    let closed_loc =
                        b.tune_closed_english_formants(raw_loc, p_seg_mid.f0_hz, it.dynamics, 0.0);
                    let next_target_form = if !is_last_in_cluster {
                        segs[c_idx + 1].item.spec.locus
                    } else {
                        tuned_onset_vowel
                    };

                    if c_seg.base == "ʔ" {
                        b.stop_closures.push(StopClosureInterval {
                            start: t_seg0,
                            end: t_seg1,
                            ..Default::default()
                        });
                        b.push_knot(
                            t_seg0 + 0.002,
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    0.0,
                                    0.62_f64.max(base_rd - 0.10),
                                    tuned_onset_vowel,
                                )
                            },
                        );
                        b.push_knot(
                            (t_seg0 + 0.005).max(t_seg1 - 0.002),
                            KnotProps {
                                bw: Some([
                                    open_glot_bw1 * 0.85,
                                    open_glot_bw2 * 0.85,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.0,
                                    0.62_f64.max(base_rd - 0.12),
                                    tuned_onset_vowel,
                                )
                            },
                        );
                        b.landmarks.extend_from_slice(&[t_seg0, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, "ʔ", "glottal_stop");
                        b.prev_formants = tuned_onset_vowel;
                        b.prev_ended_voiced = false;
                        b.prev_end_av = 0.0;
                    } else if c_seg.category == IpaSegmentCategory::Stop {
                        let is_breathy =
                            c_seg.modifiers.breathy || sp.phonation == IpaPhonationMode::Breathy;
                        let is_asp = c_seg.modifiers.aspirated
                            || sp.phonation == IpaPhonationMode::Aspirated;
                        let is_voiced = sp.voiced || is_breathy;

                        if is_breathy {
                            let vot_dur = clamp(seg_dur * 0.42, 0.012, 0.032);
                            let t_rel = (t_seg0 + 0.010).max(t_seg1 - vot_dur);
                            let burst_dur = clamp(
                                if sp.burst_sec > 0.0 {
                                    sp.burst_sec
                                } else {
                                    0.007
                                },
                                0.005,
                                vot_dur,
                            );
                            let g_state = compute_singing_glottal_params(
                                p_seg_mid.f0_hz,
                                f0_ref,
                                it.dynamics * 0.85,
                                gender,
                                base_rd,
                                style,
                                0.0,
                            );
                            let v_bar_av = clamp(g_state.av * 0.52, 0.32, 0.44);
                            b.stop_closures.push(StopClosureInterval {
                                start: t_seg0,
                                end: t_rel,
                                ..Default::default()
                            });
                            b.push_knot(
                                t_seg0 + 0.003,
                                KnotProps {
                                    ah: 0.18,
                                    breathy_ah: 0.22,
                                    voiced_stop: 0.74,
                                    bw: Some([
                                        open_glot_bw1 * 0.82,
                                        open_glot_bw2 * 0.85,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        if b.prev_ended_voiced {
                                            0.40 * b.prev_end_av + 0.60 * v_bar_av
                                        } else {
                                            v_bar_av * 0.78
                                        },
                                        g_state.rd + 0.28,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel - 0.002,
                                KnotProps {
                                    ah: 0.24,
                                    breathy_ah: 0.28,
                                    voiced_stop: 0.68,
                                    bw: Some([
                                        open_glot_bw1 * 0.85,
                                        open_glot_bw2 * 0.88,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_bar_av * 0.94,
                                        g_state.rd + 0.32,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    ah: 0.38,
                                    breathy_ah: 0.38,
                                    voiced_stop: 0.0,
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_bar_av * 1.18,
                                        g_state.rd + 0.36,
                                        blend_formants(closed_loc, next_target_form, 0.35),
                                    )
                                },
                            );
                            b.consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(sp.bp_low * cons_freq_scale),
                                bp_high: Some(sp.bp_high * cons_freq_scale),
                                peak1: Some(sp.peak1 * cons_freq_scale),
                                peak2: Some(sp.peak2 * cons_freq_scale),
                                bw1: Some(sp.bw1 * cons_freq_scale),
                                bw2: Some(sp.bw2 * cons_freq_scale),
                                hp_stages: Some(sp.hp_stages),
                                soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                                step_mix: Some(sp.step_mix),
                                burst_peak_mul: Some(1.24),
                                amp_rel: Some(0.32_f64.min(0.14_f64.max(sp.burst_amp * 0.85))),
                                attack_ms: Some(0.7),
                                ..Default::default()
                            });
                            b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                            b.add_phone(t_seg0, t_seg1, &c_item.ipa, "voiced_stop");
                            b.prev_formants = closed_loc;
                            b.prev_ended_voiced = true;
                            b.prev_end_av = v_bar_av * 1.18;
                            if is_last_in_cluster {
                                onset_locus_form = Some(closed_loc);
                                onset_locus_weight = 0.48;
                                onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                    sp.trans_sec
                                } else {
                                    0.038
                                });
                                onset_ah_carry = 0.28;
                                onset_rd_carry = 0.26;
                            }
                        } else if is_voiced {
                            let vot_dur = clamp(seg_dur * 0.24, 0.008, 0.013);
                            let t_rel = (t_seg0 + 0.010).max(t_seg1 - vot_dur);
                            let burst_dur = clamp(
                                if sp.burst_sec > 0.0 {
                                    sp.burst_sec
                                } else {
                                    0.007
                                },
                                0.005,
                                vot_dur,
                            );
                            let g_state = compute_singing_glottal_params(
                                p_seg_mid.f0_hz,
                                f0_ref,
                                it.dynamics * 0.85,
                                gender,
                                base_rd,
                                style,
                                0.0,
                            );
                            let v_bar_av = clamp(g_state.av * 0.56, 0.34, 0.46);
                            b.stop_closures.push(StopClosureInterval {
                                start: t_seg0,
                                end: t_rel,
                                ..Default::default()
                            });
                            b.push_knot(
                                t_seg0 + 0.003,
                                KnotProps {
                                    voiced_stop: 0.86,
                                    bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        if b.prev_ended_voiced {
                                            0.40 * b.prev_end_av + 0.60 * v_bar_av
                                        } else {
                                            v_bar_av * 0.80
                                        },
                                        g_state.rd + 0.06,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel - 0.002,
                                KnotProps {
                                    voiced_stop: 0.82,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_bar_av * 0.94,
                                        g_state.rd + 0.05,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    voiced_stop: 0.0,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_bar_av * 1.15,
                                        g_state.rd + 0.02,
                                        closed_loc,
                                    )
                                },
                            );
                            b.consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(sp.bp_low * cons_freq_scale),
                                bp_high: Some(sp.bp_high * cons_freq_scale),
                                peak1: Some(sp.peak1 * cons_freq_scale),
                                peak2: Some(sp.peak2 * cons_freq_scale),
                                bw1: Some(sp.bw1 * cons_freq_scale),
                                bw2: Some(sp.bw2 * cons_freq_scale),
                                hp_stages: Some(sp.hp_stages),
                                soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                                step_mix: Some(sp.step_mix),
                                burst_peak_mul: Some(1.25),
                                amp_rel: Some(0.36_f64.min(0.16_f64.max(sp.burst_amp * 0.92))),
                                attack_ms: Some(0.65),
                                ..Default::default()
                            });
                            b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                            b.add_phone(t_seg0, t_seg1, &c_item.ipa, "voiced_stop");
                            b.prev_formants = closed_loc;
                            b.prev_ended_voiced = true;
                            b.prev_end_av = v_bar_av * 1.15;
                            if is_last_in_cluster {
                                onset_locus_form = Some(closed_loc);
                                onset_locus_weight = 0.50;
                                onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                    sp.trans_sec
                                } else {
                                    0.036
                                });
                            }
                        } else {
                            let vot_max: f64 = if is_asp { 0.048 } else { 0.016 };
                            let vot_min = if is_asp {
                                0.022_f64.min(seg_dur * 0.55)
                            } else {
                                0.009_f64.min(seg_dur * 0.42)
                            };
                            let vot_dur = clamp(
                                seg_dur * (1.0 - seg_plan.closure_frac),
                                vot_min,
                                vot_max.min(seg_dur * 0.64),
                            );
                            let t_rel =
                                (t_seg0 + 0.008_f64.min(seg_dur * 0.34)).max(t_seg1 - vot_dur);
                            let burst_dur = clamp(
                                if sp.burst_sec > 0.0 {
                                    sp.burst_sec
                                } else {
                                    0.007
                                },
                                0.005,
                                0.005_f64.max(vot_dur * 0.65),
                            );

                            b.stop_closures.push(StopClosureInterval {
                                start: t_seg0,
                                end: t_rel,
                                ..Default::default()
                            });
                            let prev_f = b.prev_formants;
                            b.push_knot(
                                t_seg0 + 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        0.0,
                                        base_rd + 0.12,
                                        blend_formants(prev_f, raw_loc, 0.30),
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel - 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        base_rd + 0.14,
                                        blend_formants(raw_loc, next_target_form, 0.18),
                                    )
                                },
                            );
                            let ah_peak = if is_asp {
                                0.46_f64.max(sp.ah_level * 0.82)
                            } else {
                                0.12
                            };
                            b.push_knot(
                                t_rel + (t_seg1 - t_rel) * 0.45,
                                KnotProps {
                                    ah: ah_peak,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        if is_asp { 1.38 } else { base_rd + 0.12 },
                                        blend_formants(
                                            raw_loc,
                                            next_target_form,
                                            if is_asp { 0.44 } else { 0.26 },
                                        ),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    ah: ah_peak * 0.36,
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        if is_asp { 1.22 } else { base_rd + 0.10 },
                                        blend_formants(
                                            raw_loc,
                                            next_target_form,
                                            if is_asp { 0.68 } else { 0.36 },
                                        ),
                                    )
                                },
                            );

                            b.consonants.push(ConsonantDescriptor {
                                start: t_rel,
                                end: t_rel + burst_dur,
                                kind: Some("burst".to_string()),
                                bp_low: Some(sp.bp_low * cons_freq_scale),
                                bp_high: Some(sp.bp_high * cons_freq_scale),
                                peak1: Some(sp.peak1 * cons_freq_scale),
                                peak2: Some(sp.peak2 * cons_freq_scale),
                                bw1: Some(sp.bw1 * cons_freq_scale),
                                bw2: Some(sp.bw2 * cons_freq_scale),
                                hp_stages: Some(sp.hp_stages),
                                soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                                step_mix: Some(sp.step_mix),
                                burst_peak_mul: Some(1.48),
                                amp_rel: Some(
                                    0.44_f64.min(0.20_f64.max(sp.burst_amp) * fast_clarity_gain),
                                ),
                                attack_ms: Some(0.6),
                                ..Default::default()
                            });
                            if is_asp && vot_dur > 0.018 {
                                b.consonants.push(ConsonantDescriptor {
                                    start: t_rel + burst_dur * 0.40,
                                    end: t_seg1 + 0.002,
                                    kind: Some("affricate".to_string()),
                                    bp_low: Some(sp.bp_low * cons_freq_scale),
                                    bp_high: Some(sp.bp_high * cons_freq_scale),
                                    peak1: Some(sp.peak1 * cons_freq_scale),
                                    peak2: Some(sp.peak2 * cons_freq_scale),
                                    bw1: Some(sp.bw1 * cons_freq_scale),
                                    bw2: Some(sp.bw2 * cons_freq_scale),
                                    hp_stages: Some(sp.hp_stages),
                                    soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                                    amp_rel: Some(0.22_f64.min(sp.fric_amp * 0.55)),
                                    attack_ms: Some(1.4),
                                    crest_frac: Some(0.24),
                                    end_floor: Some(0.12),
                                    ..Default::default()
                                });
                            }
                            b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                            b.add_phone(
                                t_rel,
                                t_seg1,
                                &c_item.ipa,
                                if is_asp { "aspiration" } else { "stop_release" },
                            );
                            b.prev_formants = blend_formants(
                                raw_loc,
                                next_target_form,
                                if is_asp { 0.68 } else { 0.36 },
                            );
                            b.prev_ended_voiced = false;
                            b.prev_end_av = 0.0;
                            if is_last_in_cluster {
                                onset_locus_form = Some(raw_loc);
                                onset_locus_weight = if is_asp { 0.28 } else { 0.46 };
                                onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                    sp.trans_sec
                                } else {
                                    0.036
                                });
                                onset_ah_carry = if is_asp { ah_peak * 0.18 } else { 0.02 };
                            }
                        }
                    } else if c_seg.category == IpaSegmentCategory::Affricate {
                        let is_breathy =
                            c_seg.modifiers.breathy || sp.phonation == IpaPhonationMode::Breathy;
                        let is_asp = c_seg.modifiers.aspirated
                            || sp.phonation == IpaPhonationMode::Aspirated;
                        let is_voiced = sp.voiced || is_breathy;
                        let min_aff_fric = 0.015_f64.min(seg_dur * 0.70);
                        let t_rel = t_seg0
                            + clamp(
                                seg_dur * seg_plan.closure_frac,
                                0.006,
                                0.006_f64.max(seg_dur - min_aff_fric),
                            );
                        b.stop_closures.push(StopClosureInterval {
                            start: t_seg0,
                            end: t_rel,
                            ..Default::default()
                        });
                        if is_voiced {
                            let v_av = 0.38;
                            b.push_knot(
                                t_seg0 + 0.003,
                                KnotProps {
                                    ah: if is_breathy { 0.16 } else { 0.0 },
                                    breathy_ah: if is_breathy { 0.20 } else { 0.0 },
                                    voiced_stop: 0.80,
                                    bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        v_av,
                                        base_rd + if is_breathy { 0.28 } else { 0.08 },
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel + (t_seg1 - t_rel) * 0.5,
                                KnotProps {
                                    ah: if is_breathy { 0.28 } else { 0.02 },
                                    breathy_ah: if is_breathy { 0.30 } else { 0.0 },
                                    voiced_stop: 0.32,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.06,
                                        base_rd + if is_breathy { 0.32 } else { 0.08 },
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    ah: if is_breathy { 0.30 } else { 0.01 },
                                    breathy_ah: if is_breathy { 0.32 } else { 0.0 },
                                    voiced_stop: 0.0,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.18,
                                        base_rd + if is_breathy { 0.30 } else { 0.03 },
                                        closed_loc,
                                    )
                                },
                            );
                            if is_breathy && is_last_in_cluster {
                                onset_ah_carry = 0.24;
                                onset_rd_carry = 0.24;
                            }
                        } else {
                            let ah_lvl = if is_asp { 0.52 } else { 0.26 };
                            b.push_knot(
                                t_seg0 + 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        0.0,
                                        base_rd + 0.12,
                                        raw_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel + (t_seg1 - t_rel) * 0.55,
                                KnotProps {
                                    ah: ah_lvl * 0.70,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.36,
                                        blend_formants(raw_loc, next_target_form, 0.36),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    ah: ah_lvl * 0.45,
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.22,
                                        blend_formants(raw_loc, next_target_form, 0.58),
                                    )
                                },
                            );
                            onset_ah_carry = ah_lvl * 0.16;
                        }
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_seg1 + 0.003,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(sp.use_jet_model),
                            manner: Some(
                                (if is_asp {
                                    "affricate_asp"
                                } else {
                                    "affricate_unasp"
                                })
                                .to_string(),
                            ),
                            hold_frac: Some(0.56),
                            bp_low: Some(sp.bp_low * cons_freq_scale),
                            bp_high: Some(sp.bp_high * cons_freq_scale),
                            zero_hz: sp.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(sp.peak1 * cons_freq_scale),
                            peak2: Some(sp.peak2 * cons_freq_scale),
                            bw1: Some(sp.bw1 * cons_freq_scale),
                            bw2: Some(sp.bw2 * cons_freq_scale),
                            w1: Some(sp.w1),
                            w2: Some(sp.w2),
                            jet_mix: Some(sp.jet_mix),
                            hp_stages: Some(sp.hp_stages),
                            lp_stages: Some(sp.lp_stages),
                            soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                0.65_f64.max(sp.voice_mod)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(0.35_f64.min(
                                0.16_f64.max(sp.fric_amp)
                                    * if is_voiced { 1.0 } else { fast_clarity_gain },
                            )),
                            attack_ms: Some(1.2),
                            end_floor: Some(0.16),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                        b.add_phone(
                            if is_voiced { t_seg0 } else { t_rel },
                            t_seg1,
                            &c_item.ipa,
                            if is_voiced {
                                "voiced_affricate"
                            } else {
                                "affricate_release"
                            },
                        );
                        b.prev_formants = if is_voiced { closed_loc } else { raw_loc };
                        b.prev_ended_voiced = is_voiced;
                        b.prev_end_av = if is_voiced { 0.45 } else { 0.0 };
                        if is_last_in_cluster {
                            onset_locus_form = Some(if is_voiced { closed_loc } else { raw_loc });
                            onset_locus_weight = 0.44;
                            onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                sp.trans_sec
                            } else {
                                0.038
                            });
                        }
                    } else if c_seg.category == IpaSegmentCategory::Fricative {
                        let is_glottal = c_seg.base == "h" || c_seg.base == "ɦ";
                        let is_breathy = c_seg.base == "ɦ" || c_seg.modifiers.breathy;
                        let is_voiced = sp.voiced || is_breathy;

                        if is_glottal {
                            let ah_lvl = if is_breathy { 0.38 } else { 0.40 };
                            b.push_knot(
                                t_seg0 + 0.004,
                                KnotProps {
                                    ah: ah_lvl * 0.72,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        if is_voiced {
                                            0.34
                                        } else if b.prev_ended_voiced {
                                            0.14
                                        } else {
                                            0.0
                                        },
                                        base_rd + 0.30,
                                        next_target_form,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    ah: ah_lvl * 0.36,
                                    bw: Some([
                                        open_glot_bw1 * 0.85,
                                        open_glot_bw2 * 0.86,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        if is_voiced { 0.46 } else { 0.16 },
                                        base_rd + if is_breathy { 0.28 } else { 0.14 },
                                        next_target_form,
                                    )
                                },
                            );
                            if is_breathy && is_last_in_cluster {
                                onset_ah_carry = 0.22;
                                onset_rd_carry = 0.22;
                            } else {
                                onset_ah_carry = 0.08;
                            }
                        } else if is_voiced {
                            let v_av = 0.42;
                            b.push_knot(
                                t_seg0 + 0.004,
                                KnotProps {
                                    ah: if is_breathy { 0.22 } else { 0.02 },
                                    voiced_stop: 0.28,
                                    bw: Some([
                                        bw_base[0] + 42.0,
                                        bw_base[1] + 52.0,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        if b.prev_ended_voiced {
                                            0.38 * b.prev_end_av + 0.62 * v_av
                                        } else {
                                            v_av * 0.78
                                        },
                                        base_rd + if is_breathy { 0.26 } else { 0.06 },
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    ah: if is_breathy { 0.24 } else { 0.01 },
                                    breathy_ah: if is_breathy { 0.28 } else { 0.0 },
                                    voiced_stop: 0.0,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.16,
                                        base_rd + if is_breathy { 0.24 } else { 0.03 },
                                        closed_loc,
                                    )
                                },
                            );
                            if is_breathy && is_last_in_cluster {
                                onset_ah_carry = 0.22;
                                onset_rd_carry = 0.22;
                            }
                        } else {
                            let prev_f = b.prev_formants;
                            b.push_knot(
                                t_seg0 + 0.004,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        0.0,
                                        base_rd + 0.12,
                                        blend_formants(prev_f, raw_loc, 0.34),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg0 + seg_dur * 0.52,
                                KnotProps {
                                    ah: 0.06,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.26,
                                        blend_formants(raw_loc, next_target_form, 0.30),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    ah: 0.03,
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        base_rd + 0.10,
                                        blend_formants(raw_loc, next_target_form, 0.54),
                                    )
                                },
                            );
                            onset_ah_carry = 0.03;
                        }

                        b.consonants.push(ConsonantDescriptor {
                            start: t_seg0,
                            end: t_seg1 + 0.003,
                            kind: Some("fricative".to_string()),
                            use_jet_model: Some(sp.use_jet_model),
                            manner: if sp.use_jet_model {
                                Some("fricative_sib".to_string())
                            } else {
                                None
                            },
                            bp_low: Some(sp.bp_low * cons_freq_scale),
                            bp_high: Some(sp.bp_high * cons_freq_scale),
                            zero_hz: sp.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(sp.peak1 * cons_freq_scale),
                            peak2: Some(sp.peak2 * cons_freq_scale),
                            bw1: Some(sp.bw1 * cons_freq_scale),
                            bw2: Some(sp.bw2 * cons_freq_scale),
                            w1: Some(sp.w1),
                            w2: Some(sp.w2),
                            jet_mix: Some(sp.jet_mix),
                            hp_stages: Some(sp.hp_stages),
                            lp_stages: Some(sp.lp_stages),
                            soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                0.72_f64.max(sp.voice_mod)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(0.30_f64.min(
                                0.06_f64.max(sp.fric_amp * 0.82)
                                    * if is_voiced { 1.0 } else { fast_clarity_gain },
                            )),
                            attack_ms: Some(16.0),
                            release_ms: Some(15.0),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_seg1]);
                        b.add_phone(
                            t_seg0,
                            t_seg1,
                            &c_item.ipa,
                            if is_voiced {
                                "voiced_fricative"
                            } else {
                                "fricative"
                            },
                        );
                        b.prev_formants = if is_voiced { closed_loc } else { raw_loc };
                        b.prev_ended_voiced = is_voiced;
                        b.prev_end_av = if is_voiced { 0.48 } else { 0.0 };
                        if is_last_in_cluster && !is_glottal {
                            onset_locus_form = Some(if is_voiced { closed_loc } else { raw_loc });
                            onset_locus_weight = 0.42;
                            onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                sp.trans_sec
                            } else {
                                0.036
                            });
                        }
                    } else if c_seg.category == IpaSegmentCategory::Trill {
                        let rate_hz = 22.0_f64.max(if sp.trill_rate_hz > 0.0 {
                            sp.trill_rate_hz
                        } else {
                            26.0
                        });
                        let steps = ((seg_dur * rate_hz * 2.5).ceil() as usize).max(5);
                        for tr in 0..=steps {
                            let u_tr = (tr as f64) / (steps as f64);
                            let t_tr = t_seg0 + u_tr * seg_dur;
                            let p_tr = pitch_contour.sample_at(t_tr);
                            let mod_v = 0.5 - 0.5 * (2.0 * PI * rate_hz * (t_tr - t_seg0)).cos();
                            let av_tr = 0.24 + 0.38 * mod_v;
                            b.push_knot(
                                t_tr + if tr == 0 { 0.002 } else { 0.0 },
                                KnotProps {
                                    voiced_stop: 0.35 * (1.0 - mod_v),
                                    bw: Some(b.singing_bw(p_tr.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_tr.f0_hz,
                                        av_tr,
                                        base_rd + 0.06,
                                        closed_loc,
                                    )
                                },
                            );
                        }
                        b.landmarks.extend_from_slice(&[t_seg0, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, &c_item.ipa, "trill");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = 0.56;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight = 0.46;
                            onset_trans_sec = (rime_dur * 0.28).min(0.030);
                        }
                    } else if c_seg.category == IpaSegmentCategory::Tap {
                        let t_mid = 0.5 * (t_seg0 + t_seg1);
                        b.stop_closures.push(StopClosureInterval {
                            start: t_mid - 0.004,
                            end: t_mid + 0.003,
                            ..Default::default()
                        });
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.002,
                            KnotProps {
                                voiced_stop: 0.42,
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    0.30,
                                    base_rd + 0.06,
                                    blend_formants(prev_f, closed_loc, 0.75),
                                )
                            },
                        );
                        b.push_knot(
                            t_mid,
                            KnotProps {
                                voiced_stop: 0.82,
                                bw: Some([
                                    bw_base[0] + 34.0,
                                    bw_base[1] + 42.0,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.12,
                                    base_rd + 0.10,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.0015,
                            KnotProps {
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.54,
                                    base_rd + 0.02,
                                    closed_loc,
                                )
                            },
                        );
                        b.consonants.push(ConsonantDescriptor {
                            start: t_mid + 0.002,
                            end: t_mid + 0.008,
                            kind: Some("burst".to_string()),
                            bp_low: Some(sp.bp_low * cons_freq_scale),
                            bp_high: Some(sp.bp_high * cons_freq_scale),
                            peak1: Some(sp.peak1 * cons_freq_scale),
                            peak2: Some(sp.peak2 * cons_freq_scale),
                            bw1: Some(sp.bw1 * cons_freq_scale),
                            bw2: Some(sp.bw2 * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(sp.soft_lp_hz * cons_freq_scale),
                            step_mix: Some(0.16),
                            burst_peak_mul: Some(1.28),
                            amp_rel: Some(0.14),
                            attack_ms: Some(0.6),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_mid, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, &c_item.ipa, "tap");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = 0.54;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight = 0.44;
                            onset_trans_sec = (rime_dur * 0.25).min(0.024);
                        }
                    } else {
                        let g_state = compute_singing_glottal_params(
                            p_seg_mid.f0_hz,
                            f0_ref,
                            it.dynamics * 0.86,
                            gender,
                            base_rd,
                            style,
                            0.0,
                        );
                        let is_nas = c_seg.category == IpaSegmentCategory::Nasal;
                        let is_lat = c_seg.category == IpaSegmentCategory::Liquid
                            && c_seg.base != "ɹ"
                            && c_seg.base != "ɻ";
                        let is_glide = c_seg.category == IpaSegmentCategory::Glide;
                        if is_nas && is_last_in_cluster {
                            is_nasal_onset = true;
                        }
                        let w_nas = if is_nas { 0.84_f64.max(sp.w_nas) } else { 0.0 };
                        let w_lat = if is_lat { 0.78_f64.max(sp.w_lat) } else { 0.0 };
                        let nz = if c_seg.base == "m" || c_seg.base == "ɱ" {
                            nas_zero_m
                        } else if c_seg.base == "ŋ" || c_seg.base == "ɴ" {
                            nas_zero_ng
                        } else {
                            nas_zero_n
                        };
                        if is_nas {
                            ini_nas_zero = nz;
                        }
                        let son_av = if is_glide {
                            clamp(g_state.av * 0.74, 0.46, 0.70)
                        } else if is_lat {
                            clamp(g_state.av * 0.52, 0.34, 0.50)
                        } else {
                            clamp(g_state.av * 0.60, 0.38, 0.56)
                        };
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.003,
                            KnotProps {
                                w_nas,
                                nas_zero_hz: Some(nz),
                                w_lat,
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    pitch_contour.sample_at(t_seg0 + 0.003).f0_hz,
                                    if b.prev_ended_voiced {
                                        clamp(0.42 * b.prev_end_av + 0.58 * son_av, 0.40, 0.72)
                                    } else {
                                        son_av * 0.64
                                    },
                                    g_state.rd + 0.06,
                                    if b.prev_ended_voiced {
                                        blend_formants(prev_f, closed_loc, 0.48)
                                    } else {
                                        closed_loc
                                    },
                                )
                            },
                        );
                        b.push_knot(
                            t_seg0 + seg_dur * 0.54,
                            KnotProps {
                                w_nas,
                                nas_zero_hz: Some(nz),
                                w_lat,
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    son_av,
                                    g_state.rd + 0.04,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.0025,
                            KnotProps {
                                w_nas: w_nas * 0.80,
                                nas_zero_hz: Some(nz),
                                w_lat: w_lat * 0.85,
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    son_av * 1.05,
                                    g_state.rd + 0.02,
                                    closed_loc,
                                )
                            },
                        );
                        if is_lat {
                            b.landmarks.push(t_seg1);
                        }
                        b.add_phone(t_seg0, t_seg1, &c_item.ipa, "sonorant_initial");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = son_av * 1.05;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight = 0.46;
                            onset_trans_sec = (rime_dur * 0.30).min(if sp.trans_sec > 0.0 {
                                sp.trans_sec
                            } else {
                                0.036
                            });
                        }
                    }
                }
            } else if !b.prev_ended_voiced {
                if t_beat >= 0.007 && b.knots.last().is_none_or(|last| t_beat - last.t >= 0.006) {
                    b.push_knot(
                        t_beat - 0.005,
                        KnotProps {
                            bw: Some([
                                open_glot_bw1 * 0.9,
                                open_glot_bw2 * 0.9,
                                bw_base[2],
                                bw_base[3],
                            ]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                base_rd + 0.14,
                                tuned_onset_vowel,
                            )
                        },
                    );
                }
                b.landmarks.push(t_beat);
            }

            b.events_gt.push(GroundTruthEvent {
                t: t_beat,
                kind: (if is_melisma { "melisma" } else { "beat" }).to_string(),
                label: format!("{} ({:.1} Hz)", it.spec.display_text, it.f0_target_hz),
            });

            // 2. Partition IPA Rime
            let effective_codas: &[IpaSingingConsonantItem] = if it.defers_tail_to_melisma {
                &[]
            } else {
                &ipa_syl.coda
            };
            let mut sonorant_codas: Vec<&IpaSingingConsonantItem> = Vec::new();
            let mut obstruent_codas: Vec<&IpaSingingConsonantItem> = Vec::new();
            for c_item in effective_codas {
                if c_item.sonorant && obstruent_codas.is_empty() {
                    sonorant_codas.push(c_item);
                } else {
                    obstruent_codas.push(c_item);
                }
            }

            let is_phrase_end_or_rest =
                next_it.is_none_or(|nxt| nxt.spec.kind == SubNoteKind::Rest);
            let mut son_coda_dur = 0.0_f64;
            let mut obs_coda_dur = 0.0_f64;
            if !sonorant_codas.is_empty() && obstruent_codas.is_empty() {
                let max_s = 0.088_f64.min(rime_dur * 0.125);
                let min_s = 0.044_f64.min(max_s);
                son_coda_dur = clamp(rime_dur * 0.115, min_s, max_s);
            } else if sonorant_codas.is_empty() && !obstruent_codas.is_empty() {
                let is_unrel = obstruent_codas[0].unreleased;
                let max_o = (if is_unrel { 0.048_f64 } else { 0.056_f64 }).min(rime_dur * 0.12);
                let min_o = (if is_unrel { 0.026_f64 } else { 0.034_f64 }).min(max_o);
                obs_coda_dur = clamp(rime_dur * 0.095, min_o, max_o);
            } else if !sonorant_codas.is_empty() && !obstruent_codas.is_empty() {
                son_coda_dur = clamp(
                    rime_dur * 0.08,
                    0.036_f64.min(rime_dur * 0.09),
                    0.056_f64.min(rime_dur * 0.09),
                );
                obs_coda_dur = clamp(
                    rime_dur * 0.05,
                    0.024_f64.min(rime_dur * 0.05),
                    0.038_f64.min(rime_dur * 0.05),
                );
            }

            let t_vowel_end = (t_beat + 0.026)
                .max(t_rime_end - son_coda_dur - obs_coda_dur)
                .min(t_rime_end);
            let avail_coda_ipa = (t_rime_end - t_vowel_end).max(0.0);
            let coda_sum_ipa = son_coda_dur + obs_coda_dur;
            if coda_sum_ipa > avail_coda_ipa && coda_sum_ipa > 1e-6 {
                let s = avail_coda_ipa / coda_sum_ipa;
                son_coda_dur *= s;
                obs_coda_dur *= s;
            }
            let vowel_dur = (t_vowel_end - t_beat).max(1e-4);

            let medial_dur = if !is_melisma && ipa_syl.medial_vowel_target.is_some() {
                0.028_f64.min(vowel_dur * 0.065)
            } else {
                0.0
            };
            let has_offglide =
                !it.defers_tail_to_melisma && ipa_syl.offglide_vowel_target.is_some();
            let offglide_dur = if has_offglide {
                clamp(
                    vowel_dur * 0.105,
                    0.040_f64.min(vowel_dur * 0.12),
                    0.085_f64.min(vowel_dur * 0.125),
                )
            } else {
                0.0
            };

            let t_medial_end = t_beat + medial_dur;
            let t_offglide_start = t_vowel_end - offglide_dur;

            let med_form_base = ipa_syl.medial_vowel_target.as_ref().map(|t| t.formants);
            let nuc_form_base = ipa_syl.primary_vowel_target.formants;
            let off_form_base = if has_offglide {
                ipa_syl.offglide_vowel_target.as_ref().map(|t| t.formants)
            } else {
                None
            };

            let (antic_coda_form, antic_coda_weight) = if let Some(fc) = effective_codas.first() {
                if fc.seg.base != "ʔ" {
                    (Some(fc.spec.locus), if fc.unreleased { 0.56 } else { 0.28 })
                } else {
                    (None, 0.0)
                }
            } else {
                (None, 0.0)
            };
            let antic_span = if antic_coda_form.is_some() {
                0.026_f64.min(vowel_dur * 0.12)
            } else {
                0.0
            };

            let has_any_coda = !effective_codas.is_empty();
            let first_coda_voiceless_or_checked =
                has_any_coda && (!effective_codas[0].spec.voiced || effective_codas[0].unreleased);
            let vowel_needs_taper_end =
                first_coda_voiceless_or_checked || (!has_any_coda && !next_is_voiced_continuation);
            let vowel_release_span = if vowel_needs_taper_end {
                if !has_any_coda && is_phrase_end_or_rest {
                    if it.auto_phrase_sigh {
                        0.088_f64.min(vowel_dur * 0.30)
                    } else {
                        0.065_f64.min(vowel_dur * 0.28)
                    }
                } else {
                    0.024_f64.min(vowel_dur * 0.24)
                }
            } else {
                0.0
            };

            let ipa_reonset_in_span = if it.same_pitch_vowel_reonset && b.prev_ended_voiced {
                0.022_f64.min(vowel_dur * 0.28)
            } else {
                0.0
            };
            let ipa_reonset_out_span = if !has_any_coda && next_same_pitch_vowel_reonset {
                0.018_f64.min(vowel_dur * 0.26)
            } else {
                0.0
            };
            if ipa_reonset_in_span > 0.002 {
                b.landmarks.push(t_beat);
            }

            let v_step_sec = if ipa_reonset_in_span > 0.002
                || ipa_reonset_out_span > 0.002
                || vowel_release_span > 0.004
            {
                0.005
            } else {
                0.010
            };
            let v_steps = ((vowel_dur / v_step_sec).ceil() as usize).max(4);

            let intrinsic_vowel_w_nas = ipa_syl.primary_vowel_target.w_nas;
            let intrinsic_nas_zero = ipa_syl.primary_vowel_target.nas_zero_hz * inv_vt * pf1;
            let first_coda_is_nasal = sonorant_codas
                .first()
                .is_some_and(|sc| sc.seg.category == IpaSegmentCategory::Nasal);
            let coda_nas_z = match sonorant_codas.first().map(|sc| sc.seg.base.as_str()) {
                Some("m") => nas_zero_m,
                Some("ŋ" | "ɴ") => nas_zero_ng,
                _ => nas_zero_n,
            };
            let ends_with_glottal_check =
                obstruent_codas.first().is_some_and(|oc| oc.seg.base == "ʔ");

            for k in 0..=v_steps {
                let u = (k as f64) / (v_steps as f64);
                let t_k = t_beat + u * vowel_dur;
                let dt_from_beat = t_k - t_beat;
                let dt_to_end = t_vowel_end - t_k;
                let p_at = pitch_contour.sample_at(t_k);
                let dyn_at = p_at.dynamics;
                let breathy_decay = if onset_rd_carry > 0.01 && dt_from_beat < 0.042 {
                    1.0 - cos_smooth(dt_from_beat / 0.042)
                } else {
                    0.0
                };
                let g_at = b.compute_note_expression(
                    t_k,
                    p_at.f0_hz,
                    dyn_at,
                    p_at.vib_signal,
                    p_at.rd_delta + onset_rd_carry * breathy_decay,
                    it.register,
                    it.breathiness,
                    it.tension,
                    it.growl,
                );

                let mut base_form = nuc_form_base;
                if let Some(med_f) = med_form_base {
                    if medial_dur > 0.003 && t_k < t_medial_end + 0.016 {
                        let u_med = clamp((t_k - t_beat) / (medial_dur + 0.016), 0.0, 1.0);
                        base_form = blend_formants(med_f, nuc_form_base, cos_smooth(u_med));
                    }
                }
                if !(med_form_base.is_some() && medial_dur > 0.003 && t_k < t_medial_end + 0.016) {
                    if let Some(off_f) = off_form_base {
                        if offglide_dur > 0.004 && t_k > t_offglide_start {
                            let u_off =
                                clamp((t_k - t_offglide_start) / offglide_dur.max(1e-4), 0.0, 1.0);
                            base_form = blend_formants(nuc_form_base, off_f, cos_smooth(u_off));
                        }
                    }
                }
                if let Some(ant_f) = antic_coda_form {
                    if antic_span > 0.003 && t_k > t_vowel_end - antic_span {
                        let u_ant =
                            clamp((t_k - (t_vowel_end - antic_span)) / antic_span, 0.0, 1.0);
                        base_form =
                            blend_formants(base_form, ant_f, antic_coda_weight * cos_smooth(u_ant));
                    }
                }

                let vib_lag_f = pitch_contour.sample_at((t_k - 0.022).max(0.0)).vib_signal;
                let mut tuned_form = tune_singing_formants(&TuneSingingFormantsOptions {
                    base_formants: base_form,
                    f0_hz: p_at.f0_hz,
                    dynamics: dyn_at,
                    gender,
                    style,
                    f1_tracking,
                    vib_signal: vib_lag_f,
                });

                let carry_window = if ipa_reonset_in_span > 0.002 {
                    0.022
                } else {
                    0.034
                };
                if let Some(loc_f) = onset_locus_form {
                    if dt_from_beat < onset_trans_sec && onset_locus_weight > 0.01 {
                        let w_loc =
                            onset_locus_weight * (1.0 - dt_from_beat / onset_trans_sec).powf(1.55);
                        tuned_form = blend_formants(tuned_form, loc_f, w_loc);
                    }
                } else if b.prev_ended_voiced && dt_from_beat < carry_window {
                    let w_carry = 0.46 * (1.0 - cos_smooth(dt_from_beat / carry_window));
                    tuned_form = blend_formants(tuned_form, b.prev_formants, w_carry);
                }

                let swell = if is_melisma {
                    1.0
                } else {
                    1.0 - 0.16 * (-dt_from_beat / 0.024).exp()
                };
                let gentle_arch = 1.0 + 0.045 * (PI * u.min(1.0)).sin();
                let mut av_k = g_at.av * swell * gentle_arch;
                let mut rd_k = g_at.rd + ipa_syl.primary_vowel_target.rd_delta * 0.35;
                let ah_carry_span = if onset_rd_carry > 0.01 { 0.038 } else { 0.018 };
                let mut ah_k = if dt_from_beat < ah_carry_span {
                    onset_ah_carry * (1.0 - dt_from_beat / ah_carry_span)
                } else {
                    ipa_syl.primary_vowel_target.ah_min * 0.25
                };
                let mut bah_k = g_at
                    .breathy_ah
                    .max(ipa_syl.primary_vowel_target.ah_min * 0.85);
                if dt_from_beat < ah_carry_span && onset_ah_carry > 0.02 {
                    bah_k = bah_k.max(onset_ah_carry * 0.72 * (1.0 - dt_from_beat / ah_carry_span));
                }
                if !has_any_coda && p_at.rd_delta > 0.06 && dt_to_end < 0.072 {
                    let sigh_w = clamp((p_at.rd_delta - 0.05) / 0.09, 0.0, 1.0);
                    av_k *= 1.0 - 0.12 * sigh_w;
                    bah_k = bah_k.max(0.090 * sigh_w);
                }
                let ipa_creak = if ipa_syl.nucleus_seg.modifiers.creaky {
                    g_at.creak.max(0.45)
                } else {
                    g_at.creak
                };

                if ends_with_glottal_check && dt_to_end < 0.022 {
                    let u_glot = cos_smooth(1.0 - dt_to_end / 0.022);
                    rd_k = 0.58_f64.max(rd_k - 0.14 * u_glot);
                }

                let mut reonset_bw_add = 0.0_f64;
                if ipa_reonset_in_span > 0.002 && dt_from_beat < ipa_reonset_in_span {
                    let u_rise = cos_smooth(dt_from_beat / ipa_reonset_in_span);
                    av_k = g_at.av * (0.16 + 0.84 * u_rise) * gentle_arch;
                    rd_k += 0.14 * (1.0 - u_rise);
                    reonset_bw_add = 65.0 * (1.0 - u_rise);
                } else if k == 0 && !is_melisma {
                    if it.onset_category == OnsetPitchCategory::Voiceless || !b.prev_ended_voiced {
                        av_k = g_at.av * db_to_gain(-9.5);
                        rd_k = rd_k.max(base_rd + 0.10);
                    } else if b.prev_ended_voiced {
                        av_k = clamp(0.45 * b.prev_end_av + 0.55 * g_at.av, 0.45, 0.92);
                    }
                }

                if ipa_reonset_out_span > 0.002 && dt_to_end < ipa_reonset_out_span {
                    let u_dip = cos_smooth(1.0 - dt_to_end / ipa_reonset_out_span);
                    av_k *= 1.0 - 0.84 * u_dip;
                    rd_k += 0.14 * u_dip;
                    reonset_bw_add = reonset_bw_add.max(65.0 * u_dip);
                } else if vowel_release_span > 0.004 && dt_to_end < vowel_release_span {
                    let u_rel = clamp(dt_to_end / vowel_release_span, 0.0, 1.0);
                    if k == v_steps {
                        av_k = 0.0;
                        ah_k = 0.0;
                        rd_k = if ends_with_glottal_check {
                            0.58_f64.max(rd_k - 0.10)
                        } else {
                            rd_k + 0.16
                        };
                    } else {
                        let atten_db = (if ends_with_glottal_check {
                            -30.0
                        } else {
                            -25.0
                        }) * (1.0 - u_rel).powf(1.6);
                        av_k *= db_to_gain(atten_db);
                    }
                }

                let carry_nas = if is_nasal_onset && dt_from_beat < 0.026 {
                    0.48 * (1.0 - dt_from_beat / 0.026).powf(1.6)
                } else {
                    0.0
                };
                let pre_coda_nas = if first_coda_is_nasal && dt_to_end < 0.040 {
                    0.28 * cos_smooth(1.0 - dt_to_end / 0.040)
                } else {
                    0.0
                };
                let w_nas_k = if av_k > 0.02 {
                    intrinsic_vowel_w_nas.max(carry_nas).max(pre_coda_nas)
                } else {
                    0.0
                };
                let nas_z_k = if intrinsic_vowel_w_nas >= carry_nas.max(pre_coda_nas)
                    && intrinsic_vowel_w_nas > 0.05
                {
                    intrinsic_nas_zero
                } else if carry_nas >= pre_coda_nas {
                    ini_nas_zero
                } else {
                    coda_nas_z
                };

                let base_bws = b.singing_bw(p_at.f0_hz, f1_tracking);
                let eff_bws = if reonset_bw_add > 0.5 {
                    [
                        base_bws[0] + reonset_bw_add,
                        base_bws[1] + 0.7 * reonset_bw_add,
                        base_bws[2],
                        base_bws[3],
                    ]
                } else {
                    base_bws
                };
                b.push_knot(
                    t_k,
                    KnotProps {
                        ah: ah_k,
                        breathy_ah: if av_k > 0.01 { bah_k } else { 0.0 },
                        tilt_db: Some(g_at.tilt_db),
                        w_nas: w_nas_k,
                        nas_zero_hz: Some(nas_z_k),
                        creak: ipa_creak,
                        creak_irregularity: g_at.creak_irregularity,
                        subharmonic_mix: g_at.subharmonic_mix,
                        oq_override: g_at.oq_override,
                        bw: Some(eff_bws),
                        ..KnotProps::simple(p_at.f0_hz, av_k, rd_k, tuned_form)
                    },
                );
                if k == v_steps {
                    b.prev_formants = tuned_form;
                    b.prev_end_av = av_k;
                }
            }

            let nuc_label = if ipa_syl.nucleus_seg.modifiers.nasalized {
                format!("{}\u{0303}", ipa_syl.nucleus_seg.base)
            } else {
                ipa_syl.nucleus_seg.base.clone()
            };
            let nuc_phone_lbl = if is_melisma {
                format!("{nuc_label}_melisma")
            } else {
                nuc_label
            };
            if has_offglide && offglide_dur > 0.005 {
                if let Some(ref off_seg) = ipa_syl.offglide_seg {
                    b.add_phone(t_beat, t_offglide_start, &nuc_phone_lbl, "vowel");
                    b.add_phone(
                        t_offglide_start,
                        t_vowel_end,
                        &off_seg.base,
                        "vowel_offglide",
                    );
                } else {
                    b.add_phone(t_beat, t_vowel_end, &nuc_phone_lbl, "vowel");
                }
            } else {
                b.add_phone(t_beat, t_vowel_end, &nuc_phone_lbl, "vowel");
            }

            // 3. Deferred Sonorant Codas
            let mut coda_cursor = t_vowel_end;
            if !sonorant_codas.is_empty() && son_coda_dur > 0.005 {
                let each_son_dur = son_coda_dur / (sonorant_codas.len() as f64);
                for (s_idx, s_item) in sonorant_codas.iter().enumerate() {
                    let s_seg = &s_item.seg;
                    let s_spec = &s_item.spec;
                    let is_last_coda_overall =
                        s_idx + 1 == sonorant_codas.len() && obstruent_codas.is_empty();
                    let next_coda_voiceless = s_idx + 1 == sonorant_codas.len()
                        && !obstruent_codas.is_empty()
                        && (!obstruent_codas[0].spec.voiced || obstruent_codas[0].unreleased);
                    let needs_mute_tail = if is_last_coda_overall {
                        !next_is_voiced_continuation
                    } else {
                        next_coda_voiceless
                    };

                    let t_s0 = coda_cursor;
                    let t_s1 = if is_last_coda_overall {
                        t_rime_end
                    } else {
                        coda_cursor + each_son_dur
                    };
                    coda_cursor = t_s1;
                    let s_dur = (t_s1 - t_s0).max(0.005);
                    let s_steps = ((s_dur / 0.012).ceil() as usize).max(3);

                    let raw_son_form = s_spec.locus;
                    let is_nas = s_seg.category == IpaSegmentCategory::Nasal;
                    let is_lat = s_seg.category == IpaSegmentCategory::Liquid
                        && s_seg.base != "ɹ"
                        && s_seg.base != "ɻ";
                    let nz = if s_seg.base == "m" || s_seg.base == "ɱ" {
                        nas_zero_m
                    } else if s_seg.base == "ŋ" || s_seg.base == "ɴ" {
                        nas_zero_ng
                    } else {
                        nas_zero_n
                    };

                    for c in 1..=s_steps {
                        let u_c = (c as f64) / (s_steps as f64);
                        let t_c = t_s0 + u_c * s_dur;
                        let p_at = pitch_contour.sample_at(t_c);
                        let g_at = b.compute_note_expression(
                            t_c,
                            p_at.f0_hz,
                            it.dynamics * 0.85,
                            p_at.vib_signal,
                            p_at.rd_delta,
                            it.register,
                            it.breathiness,
                            it.tension,
                            it.growl,
                        );
                        let target_coda_form = b.tune_closed_english_formants(
                            raw_son_form,
                            p_at.f0_hz,
                            it.dynamics,
                            p_at.vib_signal,
                        );
                        let blended = blend_formants(
                            b.prev_formants,
                            target_coda_form,
                            cos_smooth((u_c * 1.25).min(1.0)),
                        );

                        let mut av_c = g_at.av * 0.74;
                        let mut w_nas_c = if is_nas {
                            0.84_f64.max(s_spec.w_nas)
                        } else {
                            0.0
                        };
                        let mut w_lat_c = if is_lat {
                            0.76_f64.max(s_spec.w_lat)
                        } else {
                            0.0
                        };

                        if needs_mute_tail {
                            if c == s_steps {
                                av_c = 0.0;
                                w_nas_c = 0.0;
                                w_lat_c = 0.0;
                            } else if u_c > 0.56 {
                                let u_fade = (u_c - 0.56) / 0.44;
                                av_c *= db_to_gain(-22.0 * u_fade.powf(1.5));
                            }
                        }

                        b.push_knot(
                            t_c,
                            KnotProps {
                                breathy_ah: if av_c > 0.01 {
                                    g_at.breathy_ah * 0.65
                                } else {
                                    0.0
                                },
                                tilt_db: Some(g_at.tilt_db),
                                w_nas: w_nas_c,
                                nas_zero_hz: Some(nz),
                                w_lat: w_lat_c,
                                bw: Some(b.singing_bw(p_at.f0_hz, false)),
                                ..KnotProps::simple(p_at.f0_hz, av_c, g_at.rd + 0.05, blended)
                            },
                        );
                        if c == s_steps {
                            b.prev_formants = blended;
                            b.prev_end_av = av_c;
                        }
                    }

                    let son_role = if is_nas {
                        "coda_nasal"
                    } else if is_lat {
                        "coda_lateral"
                    } else {
                        "coda_approximant"
                    };
                    b.add_phone(t_s0, t_s1, &s_item.ipa, son_role);
                }
            }

            // 4. Deferred Obstruent & Checked Codas
            let mut ended_on_voiceless_obstruent = false;
            if !obstruent_codas.is_empty() && obs_coda_dur > 0.005 {
                let each_obs_dur = obs_coda_dur / (obstruent_codas.len() as f64);
                for (o_idx, o_item) in obstruent_codas.iter().enumerate() {
                    let o_seg = &o_item.seg;
                    let o_spec = &o_item.spec;
                    let is_last_obs = o_idx + 1 == obstruent_codas.len();
                    let t_o0 = coda_cursor;
                    let t_o1 = if is_last_obs {
                        t_rime_end
                    } else {
                        coda_cursor + each_obs_dur
                    };
                    coda_cursor = t_o1;
                    let o_dur = (t_o1 - t_o0).max(0.006);
                    let p_mid = pitch_contour.sample_at(0.5 * (t_o0 + t_o1));
                    let obs_loc = if o_seg.base == "ʔ" {
                        b.prev_formants
                    } else if o_spec.voiced {
                        b.tune_closed_english_formants(o_spec.locus, p_mid.f0_hz, it.dynamics, 0.0)
                    } else {
                        o_spec.locus
                    };

                    if o_item.unreleased || o_seg.base == "ʔ" {
                        b.stop_closures.push(StopClosureInterval {
                            start: t_o0,
                            end: t_o1,
                            ..Default::default()
                        });
                        let prev_f = b.prev_formants;
                        let rd_chk = if o_seg.base == "ʔ" {
                            0.58_f64.max(base_rd - 0.10)
                        } else {
                            1.28
                        };
                        b.push_knot(
                            t_o0 + 0.002,
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_mid.f0_hz,
                                    0.0,
                                    rd_chk,
                                    blend_formants(prev_f, obs_loc, 0.60),
                                )
                            },
                        );
                        b.push_knot(
                            (t_o0 + 0.005).max(t_o1 - 0.002),
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(p_mid.f0_hz, 0.0, rd_chk, obs_loc)
                            },
                        );
                        b.landmarks.extend_from_slice(&[t_o0, t_o1]);
                        let chk_lbl = if o_seg.base == "ʔ" {
                            "ʔ".to_string()
                        } else if o_item.ipa.ends_with('\u{031A}') {
                            o_item.ipa.clone()
                        } else {
                            format!("{}\u{031A}", o_seg.base)
                        };
                        b.add_phone(t_o0, t_o1, &chk_lbl, "coda_stop_unreleased");
                        b.prev_formants = obs_loc;
                        b.prev_end_av = 0.0;
                        ended_on_voiceless_obstruent = true;
                    } else if o_seg.category == IpaSegmentCategory::Stop {
                        let cl_dur = clamp(o_dur * 0.58, 0.016, 0.032);
                        let t_rel = t_o0 + cl_dur;
                        let burst_dur = 0.007_f64.min(0.004_f64.max((t_o1 - t_rel) * 0.55));
                        b.stop_closures.push(StopClosureInterval {
                            start: t_o0,
                            end: t_rel,
                            ..Default::default()
                        });
                        b.push_knot(
                            t_o0 + 0.002,
                            KnotProps {
                                voiced_stop: if o_spec.voiced { 0.82 } else { 0.0 },
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_mid.f0_hz,
                                    if o_spec.voiced { 0.30 } else { 0.0 },
                                    base_rd + 0.14,
                                    obs_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_o1,
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.36, obs_loc)
                            },
                        );
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(o_spec.bp_low * cons_freq_scale),
                            bp_high: Some(o_spec.bp_high * cons_freq_scale),
                            peak1: Some(o_spec.peak1 * cons_freq_scale),
                            peak2: Some(o_spec.peak2 * cons_freq_scale),
                            bw1: Some(o_spec.bw1 * cons_freq_scale),
                            bw2: Some(o_spec.bw2 * cons_freq_scale),
                            hp_stages: Some(o_spec.hp_stages),
                            soft_lp_hz: Some(o_spec.soft_lp_hz * cons_freq_scale),
                            step_mix: Some(o_spec.step_mix * 0.85),
                            amp_rel: Some(0.08_f64.max(o_spec.burst_amp * 0.38)),
                            attack_ms: Some(0.9),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_o0, t_rel]);
                        b.add_phone(
                            if o_spec.voiced { t_o0 } else { t_rel },
                            t_o1,
                            &o_item.ipa,
                            "coda_stop_release",
                        );
                        b.prev_formants = obs_loc;
                        b.prev_end_av = 0.0;
                        ended_on_voiceless_obstruent = true;
                    } else {
                        let is_aff = o_seg.category == IpaSegmentCategory::Affricate;
                        let t_fric0 = if is_aff { t_o0 + o_dur * 0.38 } else { t_o0 };
                        if is_aff {
                            b.stop_closures.push(StopClosureInterval {
                                start: t_o0,
                                end: t_fric0,
                                ..Default::default()
                            });
                        }
                        let keep_voiced =
                            o_spec.voiced && is_last_obs && next_is_voiced_continuation;
                        b.push_knot(
                            t_o0 + 0.003,
                            KnotProps {
                                ah: if o_spec.voiced { 0.02 } else { 0.06 },
                                voiced_stop: if o_spec.voiced { 0.28 } else { 0.0 },
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_mid.f0_hz,
                                    if o_spec.voiced { 0.34 } else { 0.0 },
                                    base_rd + 0.14,
                                    obs_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_o1 - 0.002,
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_mid.f0_hz,
                                    if keep_voiced { 0.26 } else { 0.0 },
                                    base_rd + 0.16,
                                    obs_loc,
                                )
                            },
                        );
                        b.consonants.push(ConsonantDescriptor {
                            start: t_fric0,
                            end: t_o1,
                            kind: Some(
                                (if is_aff { "affricate" } else { "fricative" }).to_string(),
                            ),
                            use_jet_model: Some(o_spec.use_jet_model),
                            bp_low: Some(o_spec.bp_low * cons_freq_scale),
                            bp_high: Some(o_spec.bp_high * cons_freq_scale),
                            peak1: Some(o_spec.peak1 * cons_freq_scale),
                            peak2: Some(o_spec.peak2 * cons_freq_scale),
                            bw1: Some(o_spec.bw1 * cons_freq_scale),
                            bw2: Some(o_spec.bw2 * cons_freq_scale),
                            w1: Some(o_spec.w1),
                            w2: Some(o_spec.w2),
                            jet_mix: Some(o_spec.jet_mix),
                            hp_stages: Some(o_spec.hp_stages),
                            lp_stages: Some(o_spec.lp_stages),
                            soft_lp_hz: Some(o_spec.soft_lp_hz * cons_freq_scale),
                            voice_mod: Some(if o_spec.voiced {
                                0.72_f64.max(o_spec.voice_mod)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(0.05_f64.max(o_spec.fric_amp * 0.65)),
                            attack_ms: Some(12.0),
                            release_ms: Some(18.0),
                            ..Default::default()
                        });
                        b.add_phone(
                            t_o0,
                            t_o1,
                            &o_item.ipa,
                            if is_aff {
                                "coda_affricate"
                            } else {
                                "coda_fricative"
                            },
                        );
                        b.prev_formants = obs_loc;
                        b.prev_end_av = if keep_voiced { 0.26 } else { 0.0 };
                        ended_on_voiceless_obstruent = !keep_voiced;
                    }
                }
            }

            b.prev_ended_voiced = !ended_on_voiceless_obstruent && next_is_voiced_continuation;
            b.prev_ended_with_nasal = b.prev_ended_voiced
                && !sonorant_codas.is_empty()
                && obstruent_codas.is_empty()
                && sonorant_codas.last().unwrap().seg.category == IpaSegmentCategory::Nasal;

            notes_gt.push(SingingNoteGroundTruth {
                index: i,
                xmin: t_cons_start,
                beat_time: t_beat,
                xmax: t_rime_end,
                text: it.spec.display_text.clone(),
                phonetic: active_sub.phonetic_text.clone(),
                midi: it.midi,
                f0_hz: round2(it.f0_target_hz),
                pre_utterance_sec: round4(it.pre_utterance_sec),
                is_melisma,
                is_rest: false,
            });
            continue;
        }

        // Branch C-EN: English Singing Synthesis
        if active_sub.lang == SingingLanguage::En {
            let en_syl = active_sub.en_syl.as_ref().unwrap();
            let mut onset_locus_form: Option<SingingFormantQuad> = None;
            let mut onset_locus_weight = 0.0_f64;
            let mut onset_trans_sec = 0.0_f64;
            let mut onset_ah_carry = 0.0_f64;
            let mut is_nasal_onset = false;
            let mut ini_nas_zero = nas_zero_n;
            let mut breathy_onset_from_h = false;

            if !is_melisma {
                if let Some(ref lbl) = it.spec.en_liaison_label {
                    b.events_gt.push(GroundTruthEvent {
                        t: t_cons_start,
                        kind: "liaison".to_string(),
                        label: lbl.clone(),
                    });
                }
            }

            if !is_melisma && it.pre_utterance_sec > 0.003 && !en_syl.onset.is_empty() {
                let pre_dur = it.pre_utterance_sec;
                let cluster_plan = build_english_onset_cluster_plan(Some(en_syl), 1.0);
                let segs = &cluster_plan.segments;
                let scale_ratio = pre_dur / cluster_plan.raw_pre_sec.max(1e-4);

                let mut seg_cursor = t_cons_start;
                for (c_idx, seg) in segs.iter().enumerate() {
                    let c_item = &seg.item;
                    let sp = &seg.spec;
                    let is_last_in_cluster = c_idx + 1 == segs.len();
                    let t_seg0 = seg_cursor;
                    let t_seg1 = if is_last_in_cluster {
                        t_beat
                    } else {
                        seg_cursor + seg.raw_dur_sec * scale_ratio
                    };
                    let seg_dur = (t_seg1 - t_seg0).max(0.008);
                    seg_cursor = t_seg1;

                    let p_seg_mid = pitch_contour.sample_at(0.5 * (t_seg0 + t_seg1));
                    let p_seg_end = pitch_contour.sample_at(t_seg1);
                    let after_s = c_idx > 0 && segs[c_idx - 1].item.sym == "S";
                    let next_in_cluster = if !is_last_in_cluster {
                        Some(&segs[c_idx + 1])
                    } else {
                        None
                    };

                    let raw_loc = get_english_consonant_locus(
                        sp,
                        first_speech_vowel,
                        gender,
                        inv_vt,
                        profile.formant_scale,
                    );
                    let closed_loc = if is_english_closed_consonant_spec(&c_item.spec_key) {
                        b.tune_closed_english_formants(raw_loc, p_seg_mid.f0_hz, it.dynamics, 0.0)
                    } else {
                        raw_loc
                    };
                    let next_target_form = if let Some(nic) = next_in_cluster {
                        let nxt_raw = get_english_consonant_locus(
                            &nic.spec,
                            first_speech_vowel,
                            gender,
                            inv_vt,
                            profile.formant_scale,
                        );
                        if is_english_closed_consonant_spec(&nic.item.spec_key) {
                            b.tune_closed_english_formants(
                                nxt_raw,
                                p_seg_end.f0_hz,
                                it.dynamics,
                                0.0,
                            )
                        } else {
                            nxt_raw
                        }
                    } else {
                        tuned_onset_vowel
                    };

                    if matches!(
                        sp.kind,
                        EnglishConsonantKind::StopAsp | EnglishConsonantKind::StopUnasp
                    ) {
                        let is_asp = sp.kind == EnglishConsonantKind::StopAsp
                            && !after_s
                            && !c_item.from_liaison;
                        let vot_max: f64 = if after_s {
                            0.014
                        } else if is_asp {
                            0.044
                        } else {
                            0.017
                        };
                        let vot_min = if after_s {
                            0.008
                        } else if is_asp {
                            0.014_f64.min(seg_dur * 0.50)
                        } else {
                            0.009_f64.min(seg_dur * 0.44)
                        };
                        let vot_dur = clamp(
                            seg_dur * (1.0 - seg.closure_frac),
                            vot_min,
                            vot_max.min(seg_dur * 0.58),
                        );
                        let t_rel = (t_seg0 + 0.008_f64.min(seg_dur * 0.36)).max(t_seg1 - vot_dur);
                        let burst_dur = clamp(
                            sp.burst_sec.unwrap_or(0.008),
                            0.005,
                            0.005_f64.max(vot_dur * 0.65),
                        );

                        b.stop_closures.push(StopClosureInterval {
                            start: t_seg0,
                            end: t_rel,
                            ..Default::default()
                        });
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.002,
                            KnotProps {
                                bw: Some([
                                    open_glot_bw1 * 0.88,
                                    open_glot_bw2 * 0.90,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    0.0,
                                    sp.onset_rd,
                                    blend_formants(prev_f, raw_loc, 0.30),
                                )
                            },
                        );
                        b.push_knot(
                            t_rel - 0.002,
                            KnotProps {
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.0,
                                    sp.onset_rd,
                                    blend_formants(raw_loc, next_target_form, 0.16),
                                )
                            },
                        );
                        let ah_peak = if is_asp {
                            sp.ah_level.unwrap_or(0.56) * 0.78
                        } else if after_s {
                            0.10
                        } else {
                            0.14
                        };
                        b.push_knot(
                            t_rel + (t_seg1 - t_rel) * 0.45,
                            KnotProps {
                                ah: ah_peak,
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.0,
                                    if is_asp { 1.38 } else { sp.onset_rd },
                                    blend_formants(
                                        raw_loc,
                                        next_target_form,
                                        if is_asp { 0.44 } else { 0.25 },
                                    ),
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.002,
                            KnotProps {
                                ah: ah_peak * 0.34,
                                bw: Some([
                                    open_glot_bw1 * 0.88,
                                    open_glot_bw2 * 0.90,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.0,
                                    if is_asp { 1.22 } else { sp.onset_rd },
                                    blend_formants(
                                        raw_loc,
                                        next_target_form,
                                        if is_asp { 0.68 } else { 0.34 },
                                    ),
                                )
                            },
                        );

                        let bp = sp.bp.unwrap_or([1000.0, 4400.0]);
                        let peaks = sp.peaks.unwrap_or([1750.0, 3050.0]);
                        let bw = sp.bw.unwrap_or([340.0, 560.0]);
                        let b_peak1 = if sp.velar {
                            clamp(
                                raw_loc[1] * 1.06,
                                1180.0 * cons_freq_scale,
                                2500.0 * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        let b_peak2 = if sp.velar {
                            raw_loc[2]
                        } else {
                            peaks[1] * cons_freq_scale
                        };

                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel
                                + if sp.velar {
                                    burst_dur.max(0.0095)
                                } else {
                                    burst_dur
                                },
                            kind: Some("burst".to_string()),
                            bp_low: Some((if sp.velar { 1150.0 } else { bp[0] }) * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(b_peak2),
                            bw1: Some((if sp.velar { 220.0 } else { bw[0] }) * cons_freq_scale),
                            bw2: Some((if sp.velar { 440.0 } else { bw[1] }) * cons_freq_scale),
                            hp_stages: Some(if sp.velar {
                                2
                            } else {
                                sp.hp_stages.unwrap_or(1)
                            }),
                            soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(4800.0) * cons_freq_scale),
                            step_mix: Some(if sp.velar {
                                0.12
                            } else {
                                sp.step_mix.unwrap_or(0.34)
                            }),
                            burst_peak_mul: Some(if sp.velar { 1.65 } else { 1.50 }),
                            amp_rel: Some(0.46_f64.min(
                                sp.burst_amp.unwrap_or(0.35)
                                    * (if c_item.from_liaison { 0.85 } else { 1.0 })
                                    * fast_clarity_gain,
                            )),
                            attack_ms: Some(0.55),
                            ..Default::default()
                        });

                        if (is_asp && vot_dur > 0.018) || sp.velar {
                            b.consonants.push(ConsonantDescriptor {
                                start: t_rel + burst_dur * 0.40,
                                end: t_seg1 + 0.002,
                                kind: Some("affricate".to_string()),
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(b_peak1),
                                peak2: Some(b_peak2),
                                bw1: Some((if sp.velar { 235.0 } else { bw[0] }) * cons_freq_scale),
                                bw2: Some((if sp.velar { 480.0 } else { bw[1] }) * cons_freq_scale),
                                hp_stages: Some(sp.hp_stages.unwrap_or(1)),
                                soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(4800.0) * cons_freq_scale),
                                amp_rel: Some(if sp.velar && !is_asp {
                                    0.082
                                } else {
                                    sp.fric_amp.unwrap_or(0.085)
                                        * if next_in_cluster.is_some() {
                                            0.95
                                        } else {
                                            0.85
                                        }
                                }),
                                attack_ms: Some(1.4),
                                crest_frac: Some(0.24),
                                end_floor: Some(0.12),
                                ..Default::default()
                            });
                        }

                        b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                        b.add_phone(
                            if c_item.from_liaison { t_seg0 } else { t_rel },
                            t_seg1,
                            &c_item.ipa,
                            if is_asp { "aspiration" } else { "stop_release" },
                        );
                        b.prev_formants = blend_formants(
                            raw_loc,
                            next_target_form,
                            if is_asp { 0.68 } else { 0.34 },
                        );
                        b.prev_ended_voiced = false;
                        if is_last_in_cluster {
                            onset_locus_form = Some(raw_loc);
                            onset_locus_weight = if is_asp { 0.28 } else { 0.48 };
                            onset_trans_sec = (rime_dur * 0.30).min(sp.trans_sec.unwrap_or(0.034));
                            onset_ah_carry = if is_asp { ah_peak * 0.16 } else { 0.02 };
                        }
                    } else if sp.kind == EnglishConsonantKind::StopVoiced {
                        let vot_dur = clamp(seg_dur * 0.24, 0.008, 0.012);
                        let t_rel = (t_seg0 + 0.010).max(t_seg1 - vot_dur);
                        let burst_dur = clamp(sp.burst_sec.unwrap_or(0.007), 0.005, vot_dur);
                        let g_state = compute_singing_glottal_params(
                            p_seg_mid.f0_hz,
                            f0_ref,
                            it.dynamics * 0.85,
                            gender,
                            base_rd,
                            style,
                            0.0,
                        );
                        let v_bar_av = clamp(g_state.av * 0.56, 0.34, 0.46);
                        b.stop_closures.push(StopClosureInterval {
                            start: t_seg0,
                            end: t_rel,
                            ..Default::default()
                        });
                        b.push_knot(
                            t_seg0 + 0.003,
                            KnotProps {
                                voiced_stop: 0.88,
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    if b.prev_ended_voiced {
                                        0.40 * b.prev_end_av + 0.60 * v_bar_av
                                    } else {
                                        v_bar_av * 0.80
                                    },
                                    g_state.rd + 0.06,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_rel - 0.002,
                            KnotProps {
                                voiced_stop: 0.84,
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    v_bar_av * 0.94,
                                    g_state.rd + 0.05,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.002,
                            KnotProps {
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    v_bar_av * 1.15,
                                    g_state.rd + 0.02,
                                    closed_loc,
                                )
                            },
                        );
                        let bp = sp.bp.unwrap_or([900.0, 3950.0]);
                        let peaks = sp.peaks.unwrap_or([1620.0, 2820.0]);
                        let bw = sp.bw.unwrap_or([300.0, 520.0]);
                        let b_peak1 = if sp.velar {
                            clamp(
                                closed_loc[1] * 1.04,
                                1000.0 * cons_freq_scale,
                                2350.0 * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(sp.hp_stages.unwrap_or(1)),
                            soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(4200.0) * cons_freq_scale),
                            step_mix: Some(sp.step_mix.unwrap_or(0.32)),
                            burst_peak_mul: Some(1.25),
                            amp_rel: Some(sp.burst_amp.unwrap_or(0.22) * 0.92),
                            attack_ms: Some(0.65),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, &c_item.ipa, "voiced_stop");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = v_bar_av * 1.15;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight = 0.52;
                            onset_trans_sec = (rime_dur * 0.30).min(sp.trans_sec.unwrap_or(0.036));
                        }
                    } else if matches!(
                        sp.kind,
                        EnglishConsonantKind::AffricateVoiceless
                            | EnglishConsonantKind::AffricateVoiced
                    ) {
                        let is_voiced = sp.voiced;
                        let min_aff_fric = 0.014_f64.min(seg_dur * 0.70);
                        let t_rel = t_seg0
                            + clamp(
                                seg_dur * seg.closure_frac,
                                0.006,
                                0.006_f64.max(seg_dur - min_aff_fric),
                            );
                        let bp = sp.bp.unwrap_or([2050.0, 7000.0]);
                        let peaks = sp.peaks.unwrap_or([2880.0, 4580.0]);
                        let bw = sp.bw.unwrap_or([700.0, 1080.0]);
                        b.stop_closures.push(StopClosureInterval {
                            start: t_seg0,
                            end: t_rel,
                            ..Default::default()
                        });
                        if is_voiced {
                            let v_av = 0.38;
                            b.push_knot(
                                t_seg0 + 0.003,
                                KnotProps {
                                    voiced_stop: 0.86,
                                    bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        v_av,
                                        base_rd + 0.08,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_rel + (t_seg1 - t_rel) * 0.5,
                                KnotProps {
                                    voiced_stop: 0.36,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.05,
                                        base_rd + 0.09,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.18,
                                        sp.onset_rd,
                                        closed_loc,
                                    )
                                },
                            );
                        } else {
                            let ah_lvl = sp.ah_level.unwrap_or(0.38) * 0.75;
                            b.push_knot(
                                t_seg0 + 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_seg_mid.f0_hz, 0.0, sp.onset_rd, raw_loc)
                                },
                            );
                            b.push_knot(
                                t_rel + (t_seg1 - t_rel) * 0.55,
                                KnotProps {
                                    ah: ah_lvl * 0.65,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.38,
                                        blend_formants(raw_loc, next_target_form, 0.34),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    ah: ah_lvl * 0.45,
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.24,
                                        blend_formants(raw_loc, next_target_form, 0.56),
                                    )
                                },
                            );
                            onset_ah_carry = ah_lvl * 0.16;
                        }
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_seg1 + 0.003,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_unasp".to_string()),
                            hold_frac: Some(0.58),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            zero_hz: Some(sp.zero_hz.unwrap_or(1560.0) * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: sp.w1,
                            w2: sp.w2,
                            jet_mix: sp.jet_mix,
                            jet_low: Some(sp.jet_low.unwrap_or(2400.0) * cons_freq_scale),
                            jet_shelf_db: sp.jet_shelf_db,
                            ear_dip_db: sp.ear_dip_db,
                            hp_stages: Some(sp.hp_stages.unwrap_or(2)),
                            lp_stages: Some(sp.lp_stages.unwrap_or(2)),
                            soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(7400.0) * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                sp.voice_mod.unwrap_or(0.84)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(0.35_f64.min(
                                sp.fric_amp.unwrap_or(0.20)
                                    * 0.86
                                    * if is_voiced { 1.0 } else { fast_clarity_gain },
                            )),
                            attack_ms: Some(1.4),
                            end_floor: Some(0.16),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_rel, t_seg1]);
                        b.add_phone(
                            if is_voiced { t_seg0 } else { t_rel },
                            t_seg1,
                            &c_item.ipa,
                            if is_voiced {
                                "voiced_affricate"
                            } else {
                                "affricate_release"
                            },
                        );
                        b.prev_formants = if is_voiced { closed_loc } else { raw_loc };
                        b.prev_ended_voiced = is_voiced;
                        b.prev_end_av = if is_voiced { 0.45 } else { 0.0 };
                        if is_last_in_cluster {
                            onset_locus_form = Some(if is_voiced { closed_loc } else { raw_loc });
                            onset_locus_weight = 0.44;
                            onset_trans_sec = (rime_dur * 0.30).min(sp.trans_sec.unwrap_or(0.038));
                        }
                    } else if sp.kind == EnglishConsonantKind::Fricative {
                        let is_voiced = sp.voiced;
                        let next_is_stop = next_in_cluster.is_some_and(|nic| {
                            matches!(
                                nic.spec.kind,
                                EnglishConsonantKind::StopUnasp
                                    | EnglishConsonantKind::StopAsp
                                    | EnglishConsonantKind::StopVoiced
                            )
                        });
                        let bp = sp.bp.unwrap_or([1500.0, 8000.0]);
                        let peaks = sp.peaks.unwrap_or([3000.0, 6000.0]);
                        let bw = sp.bw.unwrap_or([1100.0, 1600.0]);

                        if is_voiced {
                            let v_av = if sp.ipa == "ð" { 0.40 } else { 0.44 };
                            let v_stop_amt = if sp.ipa == "ð" { 0.24 } else { 0.34 };
                            b.push_knot(
                                t_seg0 + 0.004,
                                KnotProps {
                                    ah: 0.015,
                                    voiced_stop: v_stop_amt,
                                    bw: Some([
                                        bw_base[0] + 44.0,
                                        bw_base[1] + 54.0,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        if b.prev_ended_voiced {
                                            0.35 * b.prev_end_av + 0.65 * v_av
                                        } else {
                                            v_av * 0.78
                                        },
                                        base_rd + 0.06,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg0 + seg_dur * 0.56,
                                KnotProps {
                                    ah: 0.015,
                                    voiced_stop: v_stop_amt * 0.80,
                                    bw: Some([
                                        bw_base[0] + 40.0,
                                        bw_base[1] + 50.0,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.04,
                                        base_rd + 0.05,
                                        closed_loc,
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.0025,
                                KnotProps {
                                    ah: 0.008,
                                    bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        v_av * 1.18,
                                        sp.onset_rd,
                                        closed_loc,
                                    )
                                },
                            );
                        } else {
                            let ah_rel = sp.ah_release.unwrap_or(0.08) * 0.80;
                            let prev_f = b.prev_formants;
                            b.push_knot(
                                t_seg0 + 0.004,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_mid.f0_hz,
                                        0.0,
                                        sp.onset_rd,
                                        blend_formants(prev_f, raw_loc, 0.32),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg0 + seg_dur * 0.52,
                                KnotProps {
                                    ah: ah_rel * 0.65,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        1.24,
                                        blend_formants(raw_loc, next_target_form, 0.24),
                                    )
                                },
                            );
                            b.push_knot(
                                t_seg1 - 0.002,
                                KnotProps {
                                    ah: if next_is_stop { 0.0 } else { ah_rel * 0.50 },
                                    bw: Some([
                                        open_glot_bw1 * 0.88,
                                        open_glot_bw2 * 0.90,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_seg_end.f0_hz,
                                        0.0,
                                        sp.onset_rd,
                                        blend_formants(
                                            raw_loc,
                                            next_target_form,
                                            if next_is_stop { 0.20 } else { 0.46 },
                                        ),
                                    )
                                },
                            );
                            if !next_is_stop {
                                onset_ah_carry = ah_rel * 0.25;
                            }
                        }

                        b.consonants.push(ConsonantDescriptor {
                            start: t_seg0,
                            end: t_seg1 + if next_is_stop { 0.001 } else { 0.004 },
                            kind: Some("fricative".to_string()),
                            use_jet_model: Some(sp.sibilant),
                            manner: if sp.sibilant {
                                Some("fricative_sib".to_string())
                            } else {
                                None
                            },
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            zero_hz: sp.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: sp.w1,
                            w2: sp.w2,
                            jet_mix: sp.jet_mix,
                            jet_low: Some(sp.jet_low.unwrap_or(2200.0) * cons_freq_scale),
                            jet_shelf_db: sp.jet_shelf_db,
                            ear_dip_db: sp.ear_dip_db,
                            hp_stages: Some(sp.hp_stages.unwrap_or(1)),
                            lp_stages: Some(sp.lp_stages.unwrap_or(2)),
                            soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(9000.0) * cons_freq_scale),
                            voice_mod: Some(if is_voiced {
                                sp.voice_mod.unwrap_or(0.84)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(0.32_f64.min(
                                sp.fric_amp.unwrap_or(0.09)
                                    * 0.84
                                    * if is_voiced { 1.0 } else { fast_clarity_gain },
                            )),
                            attack_ms: Some(if sp.ipa == "ð" { 12.0 } else { 18.0 }),
                            release_ms: Some(if next_is_stop { 8.0 } else { 16.0 }),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_seg1]);
                        b.add_phone(
                            t_seg0,
                            t_seg1,
                            &c_item.ipa,
                            if is_voiced {
                                "voiced_fricative"
                            } else {
                                "fricative"
                            },
                        );
                        b.prev_formants = if is_voiced { closed_loc } else { raw_loc };
                        b.prev_ended_voiced = is_voiced;
                        b.prev_end_av = if is_voiced { 0.48 } else { 0.0 };
                        if is_last_in_cluster {
                            onset_locus_form = Some(if is_voiced { closed_loc } else { raw_loc });
                            onset_locus_weight = 0.42;
                            onset_trans_sec = (rime_dur * 0.30).min(sp.trans_sec.unwrap_or(0.036));
                        }
                    } else if sp.kind == EnglishConsonantKind::GlottalFric {
                        let ah_lvl = sp.ah_level.unwrap_or(0.46) * 0.82;
                        let h_form = next_target_form;
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.004,
                            KnotProps {
                                ah: ah_lvl * 0.70,
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    if b.prev_ended_voiced { 0.16 } else { 0.0 },
                                    1.32,
                                    if b.prev_ended_voiced {
                                        blend_formants(prev_f, h_form, 0.72)
                                    } else {
                                        h_form
                                    },
                                )
                            },
                        );
                        b.push_knot(
                            t_seg0 + seg_dur * 0.48,
                            KnotProps {
                                ah: ah_lvl,
                                bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    if b.prev_ended_voiced { 0.20 } else { 0.0 },
                                    1.28,
                                    h_form,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.002,
                            KnotProps {
                                ah: ah_lvl * 0.12,
                                bw: Some([
                                    open_glot_bw1 * 0.82,
                                    open_glot_bw2 * 0.84,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    if b.prev_ended_voiced { 0.34 } else { 0.16 },
                                    1.12,
                                    h_form,
                                )
                            },
                        );
                        b.consonants.push(ConsonantDescriptor {
                            start: t_seg0,
                            end: t_seg1,
                            kind: Some("fricative".to_string()),
                            bp_low: Some(clamp(
                                h_form[1] * 0.52,
                                520.0 * cons_freq_scale,
                                1550.0 * cons_freq_scale,
                            )),
                            bp_high: Some(clamp(
                                h_form[3] * 1.22,
                                3600.0 * cons_freq_scale,
                                6000.0 * cons_freq_scale,
                            )),
                            peak1: Some(clamp(h_form[1], 750.0, 3300.0)),
                            peak2: Some(clamp(h_form[2], 1650.0, 4200.0)),
                            bw1: Some(580.0 * cons_freq_scale),
                            bw2: Some(920.0 * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(5600.0 * cons_freq_scale),
                            amp_rel: Some(sp.fric_amp.unwrap_or(0.046) * 0.85),
                            attack_ms: Some(14.0),
                            release_ms: Some(14.0),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, "h", "fricative");
                        b.prev_formants = h_form;
                        b.prev_ended_voiced = false;
                        breathy_onset_from_h = is_last_in_cluster;
                        onset_ah_carry = ah_lvl * 0.10;
                    } else if sp.kind == EnglishConsonantKind::Tap {
                        let t_mid = 0.5 * (t_seg0 + t_seg1);
                        b.stop_closures.push(StopClosureInterval {
                            start: t_mid - 0.004,
                            end: t_mid + 0.003,
                            ..Default::default()
                        });
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.002,
                            KnotProps {
                                voiced_stop: 0.42,
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    0.30,
                                    base_rd + 0.06,
                                    blend_formants(prev_f, closed_loc, 0.78),
                                )
                            },
                        );
                        b.push_knot(
                            t_mid,
                            KnotProps {
                                voiced_stop: 0.85,
                                bw: Some([
                                    bw_base[0] + 36.0,
                                    bw_base[1] + 44.0,
                                    bw_base[2],
                                    bw_base[3],
                                ]),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.10,
                                    base_rd + 0.10,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.0015,
                            KnotProps {
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    0.52,
                                    base_rd + 0.02,
                                    closed_loc,
                                )
                            },
                        );
                        let bp = sp.bp.unwrap_or([1850.0, 5600.0]);
                        let peaks = sp.peaks.unwrap_or([2750.0, 4200.0]);
                        let bw = sp.bw.unwrap_or([460.0, 760.0]);
                        b.consonants.push(ConsonantDescriptor {
                            start: t_mid + 0.002,
                            end: t_mid + 0.008,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(1),
                            soft_lp_hz: Some(sp.soft_lp_hz.unwrap_or(5800.0) * cons_freq_scale),
                            step_mix: Some(0.18),
                            burst_peak_mul: Some(1.35),
                            amp_rel: Some(0.16),
                            attack_ms: Some(0.6),
                            ..Default::default()
                        });
                        b.landmarks.extend_from_slice(&[t_seg0, t_mid, t_seg1]);
                        b.add_phone(t_seg0, t_seg1, "ɾ", "tap");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = 0.56;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight = 0.45;
                            onset_trans_sec = (rime_dur * 0.25).min(0.024);
                        }
                    } else {
                        let g_state = compute_singing_glottal_params(
                            p_seg_mid.f0_hz,
                            f0_ref,
                            it.dynamics * 0.86,
                            gender,
                            base_rd,
                            style,
                            0.0,
                        );
                        let is_nas = sp.kind == EnglishConsonantKind::Nasal;
                        let is_lat = matches!(
                            sp.kind,
                            EnglishConsonantKind::LateralClear | EnglishConsonantKind::LateralDark
                        );
                        let is_glide = sp.kind == EnglishConsonantKind::Glide;
                        if is_nas && is_last_in_cluster {
                            is_nasal_onset = true;
                        }
                        let w_nas = if is_nas {
                            sp.w_nas.unwrap_or(0.90)
                        } else {
                            0.0
                        };
                        let w_lat = if is_lat {
                            sp.w_lat.unwrap_or(0.84)
                        } else {
                            0.0
                        };
                        let nz = if c_item.sym == "M" {
                            nas_zero_m
                        } else if c_item.sym == "NG" {
                            nas_zero_ng
                        } else {
                            nas_zero_n
                        };
                        if is_nas {
                            ini_nas_zero = nz;
                        }
                        let son_av = if is_glide {
                            clamp(g_state.av * 0.74, 0.46, 0.70)
                        } else if is_lat {
                            clamp(g_state.av * 0.52, 0.34, 0.50)
                        } else {
                            clamp(g_state.av * 0.60, 0.38, 0.56)
                        };
                        let prev_f = b.prev_formants;
                        b.push_knot(
                            t_seg0 + 0.003,
                            KnotProps {
                                w_nas,
                                nas_zero_hz: Some(nz),
                                w_lat,
                                voiced_stop: if sp.kind == EnglishConsonantKind::ApproximantR {
                                    0.14
                                } else {
                                    0.0
                                },
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    pitch_contour.sample_at(t_seg0 + 0.003).f0_hz,
                                    if b.prev_ended_voiced {
                                        clamp(0.42 * b.prev_end_av + 0.58 * son_av, 0.40, 0.72)
                                    } else {
                                        son_av * 0.62
                                    },
                                    g_state.rd + 0.06,
                                    if b.prev_ended_voiced {
                                        blend_formants(prev_f, closed_loc, 0.48)
                                    } else {
                                        closed_loc
                                    },
                                )
                            },
                        );
                        b.push_knot(
                            t_seg0 + seg_dur * 0.54,
                            KnotProps {
                                w_nas,
                                nas_zero_hz: Some(nz),
                                w_lat,
                                voiced_stop: if sp.kind == EnglishConsonantKind::ApproximantR {
                                    0.10
                                } else {
                                    0.0
                                },
                                bw: Some(b.singing_bw(p_seg_mid.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_mid.f0_hz,
                                    son_av,
                                    g_state.rd + 0.04,
                                    closed_loc,
                                )
                            },
                        );
                        b.push_knot(
                            t_seg1 - 0.0025,
                            KnotProps {
                                w_nas: w_nas * 0.80,
                                nas_zero_hz: Some(nz),
                                w_lat: w_lat * 0.85,
                                bw: Some(b.singing_bw(p_seg_end.f0_hz, false)),
                                ..KnotProps::simple(
                                    p_seg_end.f0_hz,
                                    son_av * 1.05,
                                    g_state.rd + 0.02,
                                    closed_loc,
                                )
                            },
                        );
                        if is_lat {
                            b.landmarks.push(t_seg1);
                        }
                        b.add_phone(t_seg0, t_seg1, &c_item.ipa, "sonorant_initial");
                        b.prev_formants = closed_loc;
                        b.prev_ended_voiced = true;
                        b.prev_end_av = son_av * 1.05;
                        if is_last_in_cluster {
                            onset_locus_form = Some(closed_loc);
                            onset_locus_weight =
                                clamp(sp.locus_weight.unwrap_or(0.62) * 0.72, 0.20, 0.58);
                            onset_trans_sec = (rime_dur * 0.30).min(sp.trans_sec.unwrap_or(0.040));
                        }
                    }
                }
            } else if !b.prev_ended_voiced {
                if t_beat >= 0.007 && b.knots.last().is_none_or(|last| t_beat - last.t >= 0.006) {
                    b.push_knot(
                        t_beat - 0.005,
                        KnotProps {
                            bw: Some([
                                open_glot_bw1 * 0.9,
                                open_glot_bw2 * 0.9,
                                bw_base[2],
                                bw_base[3],
                            ]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                base_rd + 0.14,
                                tuned_onset_vowel,
                            )
                        },
                    );
                }
                b.landmarks.push(t_beat);
            }

            b.events_gt.push(GroundTruthEvent {
                t: t_beat,
                kind: (if is_melisma { "melisma" } else { "beat" }).to_string(),
                label: format!("{} ({:.1} Hz)", it.spec.display_text, it.f0_target_hz),
            });

            // 2. Partition English Rime
            let effective_codas: &[EnglishSingingConsonantItem] = if it.defers_tail_to_melisma {
                &[]
            } else {
                &en_syl.coda
            };
            let mut sonorant_codas: Vec<&EnglishSingingConsonantItem> = Vec::new();
            let mut obstruent_codas: Vec<&EnglishSingingConsonantItem> = Vec::new();
            for c_item in effective_codas {
                let c_spec =
                    english_consonant_spec(&c_item.spec_key).unwrap_or(&fallback_en_t_unasp);
                if c_spec.sonorant && obstruent_codas.is_empty() {
                    sonorant_codas.push(c_item);
                } else {
                    obstruent_codas.push(c_item);
                }
            }

            let next_has_consonant_onset = next_it.is_some_and(|nxt| {
                nxt.spec.kind == SubNoteKind::Lyric
                    && nxt.spec.lang == SingingLanguage::En
                    && nxt
                        .spec
                        .en_syl
                        .as_ref()
                        .is_some_and(|es| !es.onset.is_empty())
            });
            let is_phrase_end_or_rest =
                next_it.is_none_or(|nxt| nxt.spec.kind == SubNoteKind::Rest);

            let mut son_coda_dur = 0.0_f64;
            let mut obs_coda_dur = 0.0_f64;
            if !sonorant_codas.is_empty() && obstruent_codas.is_empty() {
                if sonorant_codas[0].sym == "R" {
                    let max_r = 0.110_f64.min(rime_dur * 0.20);
                    let min_r = 0.065_f64.min(max_r);
                    son_coda_dur = clamp(rime_dur * 0.16, min_r, max_r);
                } else {
                    let max_s = 0.105_f64.min(rime_dur * 0.25);
                    let min_s = 0.055_f64.min(max_s);
                    son_coda_dur = clamp(rime_dur * 0.16, min_s, max_s);
                }
            } else if sonorant_codas.is_empty() && !obstruent_codas.is_empty() {
                let first_obs_spec = english_consonant_spec(&obstruent_codas[0].spec_key)
                    .unwrap_or(&fallback_en_t_unasp);
                let is_pre_cons_stop = next_has_consonant_onset
                    && matches!(
                        first_obs_spec.kind,
                        EnglishConsonantKind::StopUnasp | EnglishConsonantKind::StopVoiced
                    );
                if is_pre_cons_stop {
                    obs_coda_dur = clamp(
                        rime_dur * 0.06,
                        0.022_f64.min(rime_dur * 0.14),
                        0.028_f64.min(rime_dur * 0.16),
                    );
                } else {
                    let max_o = 0.058_f64.min(rime_dur * 0.24);
                    let min_o = 0.038_f64.min(max_o);
                    obs_coda_dur = clamp(rime_dur * 0.11, min_o, max_o);
                }
            } else if !sonorant_codas.is_empty() && !obstruent_codas.is_empty() {
                son_coda_dur = clamp(
                    rime_dur * 0.13,
                    0.052_f64.min(rime_dur * 0.20),
                    0.078_f64.min(rime_dur * 0.22),
                );
                obs_coda_dur = clamp(
                    rime_dur * 0.08,
                    0.030_f64.min(rime_dur * 0.14),
                    0.048_f64.min(rime_dur * 0.16),
                );
            }

            let t_vowel_end = (t_beat + 0.026)
                .max(t_rime_end - son_coda_dur - obs_coda_dur)
                .min(t_rime_end);
            let avail_coda_ipa = (t_rime_end - t_vowel_end).max(0.0);
            let coda_sum_ipa = son_coda_dur + obs_coda_dur;
            if coda_sum_ipa > avail_coda_ipa && coda_sum_ipa > 1e-6 {
                let s = avail_coda_ipa / coda_sum_ipa;
                son_coda_dur *= s;
                obs_coda_dur *= s;
            }
            let vowel_dur = (t_vowel_end - t_beat).max(1e-4);

            let has_diphthong_offglide = !it.defers_tail_to_melisma
                && en_syl.is_diphthong
                && en_syl.offglide_vowel_key.is_some();
            let has_rhotic_tail = !it.defers_tail_to_melisma
                && en_syl.is_syllabic_rhotic
                && en_syl.offglide_vowel_key.is_some();

            let offglide_dur = if has_diphthong_offglide {
                let max_off = 0.105_f64.min(vowel_dur * 0.165);
                let min_off = 0.050_f64.min(max_off);
                clamp(vowel_dur * 0.14, min_off, max_off)
            } else if has_rhotic_tail {
                if vowel_dur >= 0.30 {
                    let max_rh = 0.105_f64.min(vowel_dur * 0.19);
                    let min_rh = 0.065_f64.min(max_rh);
                    clamp(vowel_dur * 0.16, min_rh, max_rh)
                } else {
                    vowel_dur * 0.36
                }
            } else {
                0.0
            };

            let t_offglide_start = t_vowel_end - offglide_dur;
            let nuc_form_base =
                b.get_raw_speech_formants_for_lang(SingingLanguage::En, &en_syl.primary_vowel_key);
            let off_form_base = if has_diphthong_offglide || has_rhotic_tail {
                en_syl
                    .offglide_vowel_key
                    .as_ref()
                    .map(|k| b.get_raw_speech_formants_for_lang(SingingLanguage::En, k))
            } else {
                None
            };
            let tense_onglide_base =
                if !is_melisma && (en_syl.nucleus == "IY" || en_syl.nucleus == "UW") {
                    let on_key = format!("{}_on", en_syl.nucleus);
                    Some(b.get_raw_speech_formants_for_lang(SingingLanguage::En, &on_key))
                } else {
                    None
                };

            let (antic_coda_form, antic_coda_weight) =
                if let Some(first_coda) = effective_codas.first() {
                    let first_coda_spec = english_consonant_spec(&first_coda.spec_key)
                        .unwrap_or(&fallback_en_t_unasp);
                    let end_ref_vowel = off_form_base.unwrap_or(nuc_form_base);
                    if first_coda.sym == "R" {
                        (
                            Some(b.get_raw_speech_formants_for_lang(SingingLanguage::En, "R_CODA")),
                            0.28,
                        )
                    } else {
                        let loc = get_english_consonant_locus(
                            first_coda_spec,
                            end_ref_vowel,
                            gender,
                            inv_vt,
                            profile.formant_scale,
                        );
                        let w = if first_coda_spec.kind == EnglishConsonantKind::StopUnasp
                            && next_has_consonant_onset
                        {
                            0.62
                        } else {
                            0.28
                        };
                        (Some(loc), w)
                    }
                } else {
                    (None, 0.0)
                };

            let antic_span = if antic_coda_form.is_some() {
                let cap = if !effective_codas.is_empty()
                    && !en_syl.is_diphthong
                    && next_has_consonant_onset
                {
                    0.038_f64
                } else {
                    0.026_f64
                };
                cap.min(vowel_dur * 0.16)
            } else {
                0.0
            };

            let has_any_coda = !effective_codas.is_empty();
            let has_voiceless_first_coda = has_any_coda
                && !english_consonant_spec(&effective_codas[0].spec_key)
                    .unwrap_or(&fallback_en_t_unasp)
                    .voiced;
            let vowel_needs_taper_end =
                has_voiceless_first_coda || (!has_any_coda && !next_is_voiced_continuation);
            let vowel_release_span = if vowel_needs_taper_end {
                if !has_any_coda && is_phrase_end_or_rest {
                    if it.auto_phrase_sigh {
                        0.088_f64.min(vowel_dur * 0.30)
                    } else {
                        0.065_f64.min(vowel_dur * 0.28)
                    }
                } else {
                    0.024_f64.min(vowel_dur * 0.24)
                }
            } else {
                0.0
            };

            let en_reonset_in_span = if it.same_pitch_vowel_reonset && b.prev_ended_voiced {
                0.022_f64.min(vowel_dur * 0.28)
            } else {
                0.0
            };
            let en_reonset_out_span = if !has_any_coda && next_same_pitch_vowel_reonset {
                0.018_f64.min(vowel_dur * 0.26)
            } else {
                0.0
            };
            if en_reonset_in_span > 0.002 {
                b.landmarks.push(t_beat);
            }

            let v_step_sec = if en_reonset_in_span > 0.002
                || en_reonset_out_span > 0.002
                || vowel_release_span > 0.004
            {
                0.005
            } else {
                0.010
            };
            let v_steps = ((vowel_dur / v_step_sec).ceil() as usize).max(4);
            let first_coda_is_nasal = sonorant_codas.first().is_some_and(|sc| {
                english_consonant_spec(&sc.spec_key)
                    .is_some_and(|sp| sp.kind == EnglishConsonantKind::Nasal)
            });
            let coda_nas_z = match sonorant_codas.first().map(|sc| sc.sym.as_str()) {
                Some("M") => nas_zero_m,
                Some("NG") => nas_zero_ng,
                _ => nas_zero_n,
            };

            for k in 0..=v_steps {
                let u = (k as f64) / (v_steps as f64);
                let t_k = t_beat + u * vowel_dur;
                let dt_from_beat = t_k - t_beat;
                let dt_to_end = t_vowel_end - t_k;
                let p_at = pitch_contour.sample_at(t_k);
                let dyn_at = p_at.dynamics;
                let g_at = b.compute_note_expression(
                    t_k,
                    p_at.f0_hz,
                    dyn_at,
                    p_at.vib_signal,
                    p_at.rd_delta,
                    it.register,
                    it.breathiness,
                    it.tension,
                    it.growl,
                );

                let mut base_form = nuc_form_base;
                if let Some(on_f) = tense_onglide_base {
                    if t_k - t_beat < 0.032 {
                        let u_on = clamp((t_k - t_beat) / 0.032, 0.0, 1.0);
                        base_form = blend_formants(on_f, nuc_form_base, cos_smooth(u_on));
                    }
                }
                if !(tense_onglide_base.is_some() && t_k - t_beat < 0.032) {
                    if let Some(off_f) = off_form_base {
                        if offglide_dur > 0.004 && t_k > t_offglide_start {
                            let u_off =
                                clamp((t_k - t_offglide_start) / offglide_dur.max(1e-4), 0.0, 1.0);
                            base_form = blend_formants(nuc_form_base, off_f, cos_smooth(u_off));
                        }
                    }
                }
                if let Some(ant_f) = antic_coda_form {
                    if antic_span > 0.003 && t_k > t_vowel_end - antic_span {
                        let u_ant =
                            clamp((t_k - (t_vowel_end - antic_span)) / antic_span, 0.0, 1.0);
                        base_form =
                            blend_formants(base_form, ant_f, antic_coda_weight * cos_smooth(u_ant));
                    }
                }

                let vib_lag_f = pitch_contour.sample_at((t_k - 0.022).max(0.0)).vib_signal;
                let mut tuned_form = tune_singing_formants(&TuneSingingFormantsOptions {
                    base_formants: base_form,
                    f0_hz: p_at.f0_hz,
                    dynamics: dyn_at,
                    gender,
                    style,
                    f1_tracking,
                    vib_signal: vib_lag_f,
                });

                let carry_window = if en_reonset_in_span > 0.002 {
                    0.022
                } else {
                    0.034
                };
                if let Some(loc_f) = onset_locus_form {
                    if dt_from_beat < onset_trans_sec && onset_locus_weight > 0.01 {
                        let w_loc =
                            onset_locus_weight * (1.0 - dt_from_beat / onset_trans_sec).powf(1.55);
                        tuned_form = blend_formants(tuned_form, loc_f, w_loc);
                    }
                } else if b.prev_ended_voiced && dt_from_beat < carry_window {
                    let w_carry = 0.46 * (1.0 - cos_smooth(dt_from_beat / carry_window));
                    tuned_form = blend_formants(tuned_form, b.prev_formants, w_carry);
                }

                let swell = if is_melisma {
                    1.0
                } else {
                    1.0 - 0.16 * (-dt_from_beat / 0.024).exp()
                };
                let gentle_arch = 1.0 + 0.045 * (PI * u.min(1.0)).sin();
                let mut av_k = g_at.av * swell * gentle_arch;
                let mut rd_k = g_at.rd;
                let mut ah_k = if dt_from_beat < 0.016 {
                    onset_ah_carry * (1.0 - dt_from_beat / 0.016)
                } else {
                    0.0
                };
                let mut bah_k = g_at.breathy_ah;
                if breathy_onset_from_h && dt_from_beat < 0.034 {
                    bah_k = bah_k.max(0.14 * (1.0 - dt_from_beat / 0.034));
                } else if dt_from_beat < 0.020 && onset_ah_carry > 0.03 {
                    bah_k = bah_k.max(onset_ah_carry * 0.40 * (1.0 - dt_from_beat / 0.020));
                }

                let mut reonset_bw_add = 0.0_f64;
                if en_reonset_in_span > 0.002 && dt_from_beat < en_reonset_in_span {
                    let u_rise = cos_smooth(dt_from_beat / en_reonset_in_span);
                    av_k = g_at.av * (0.16 + 0.84 * u_rise) * gentle_arch;
                    rd_k = g_at.rd + 0.14 * (1.0 - u_rise);
                    reonset_bw_add = 65.0 * (1.0 - u_rise);
                } else if k == 0 && !is_melisma {
                    if breathy_onset_from_h {
                        av_k = g_at.av * 0.66;
                        rd_k += 0.05;
                    } else if it.onset_category == OnsetPitchCategory::Voiceless
                        || !b.prev_ended_voiced
                    {
                        av_k = g_at.av * db_to_gain(-9.5);
                        rd_k = rd_k.max(base_rd + 0.10);
                    } else if b.prev_ended_voiced {
                        av_k = clamp(0.45 * b.prev_end_av + 0.55 * g_at.av, 0.45, 0.92);
                    }
                }

                if !has_any_coda && p_at.rd_delta > 0.06 && dt_to_end < 0.072 {
                    let sigh_w = clamp((p_at.rd_delta - 0.05) / 0.09, 0.0, 1.0);
                    av_k *= 1.0 - 0.12 * sigh_w;
                    ah_k = ah_k.max(0.020 * sigh_w);
                    bah_k = bah_k.max(0.090 * sigh_w);
                }

                if en_reonset_out_span > 0.002 && dt_to_end < en_reonset_out_span {
                    let u_dip = cos_smooth(1.0 - dt_to_end / en_reonset_out_span);
                    av_k *= 1.0 - 0.84 * u_dip;
                    rd_k += 0.14 * u_dip;
                    reonset_bw_add = reonset_bw_add.max(65.0 * u_dip);
                } else if vowel_release_span > 0.004 && dt_to_end < vowel_release_span {
                    let u_rel = clamp(dt_to_end / vowel_release_span, 0.0, 1.0);
                    if k == v_steps {
                        av_k = 0.0;
                        ah_k = if !has_any_coda && (next_it.is_none() || p_at.rd_delta > 0.08) {
                            0.022
                        } else {
                            0.0
                        };
                        bah_k = if !has_any_coda && (next_it.is_none() || p_at.rd_delta > 0.08) {
                            bah_k.max(0.060)
                        } else {
                            0.0
                        };
                        rd_k += 0.16;
                    } else {
                        let atten_db = -25.0 * (1.0 - u_rel).powf(1.6);
                        av_k *= db_to_gain(atten_db);
                        rd_k += 0.12 * (1.0 - u_rel);
                    }
                }

                let carry_nas = if is_nasal_onset && dt_from_beat < 0.026 {
                    0.48 * (1.0 - dt_from_beat / 0.026).powf(1.6)
                } else {
                    0.0
                };
                let pre_coda_nas = if first_coda_is_nasal && dt_to_end < 0.044 {
                    0.28 * cos_smooth(1.0 - dt_to_end / 0.044)
                } else {
                    0.0
                };
                let w_nas_k = if av_k > 0.02 {
                    carry_nas.max(pre_coda_nas)
                } else {
                    0.0
                };
                let nas_z_k = if carry_nas >= pre_coda_nas {
                    ini_nas_zero
                } else {
                    coda_nas_z
                };

                let bw_k = {
                    let b0 = b.singing_bw(p_at.f0_hz, f1_tracking);
                    if reonset_bw_add > 0.5 {
                        [
                            b0[0] + reonset_bw_add,
                            b0[1] + 0.7 * reonset_bw_add,
                            b0[2],
                            b0[3],
                        ]
                    } else {
                        b0
                    }
                };

                b.push_knot(
                    t_k,
                    KnotProps {
                        ah: ah_k,
                        breathy_ah: if av_k > 0.01 { bah_k } else { 0.0 },
                        tilt_db: Some(g_at.tilt_db),
                        w_nas: w_nas_k,
                        nas_zero_hz: Some(nas_z_k),
                        creak: g_at.creak,
                        creak_irregularity: g_at.creak_irregularity,
                        subharmonic_mix: g_at.subharmonic_mix,
                        oq_override: g_at.oq_override,
                        bw: Some(bw_k),
                        ..KnotProps::simple(p_at.f0_hz, av_k, rd_k, tuned_form)
                    },
                );

                if k == v_steps {
                    b.prev_formants = tuned_form;
                    b.prev_end_av = av_k;
                }
            }

            let v_def_ipa = english_vowel_def(&en_syl.nucleus)
                .map(|vd| vd.ipa)
                .unwrap_or("ɑː");
            let v_phone_lbl = if is_melisma {
                format!("{v_def_ipa}_melisma")
            } else {
                v_def_ipa.to_string()
            };
            b.add_phone(t_beat, t_vowel_end, &v_phone_lbl, "vowel");

            // 3. Deferred English Sonorant Codas
            let mut coda_cursor = t_vowel_end;
            if !sonorant_codas.is_empty() && son_coda_dur > 0.005 {
                let each_son_dur = son_coda_dur / (sonorant_codas.len() as f64);
                for (s_idx, s_item) in sonorant_codas.iter().enumerate() {
                    let s_spec = english_consonant_spec(&s_item.spec_key).unwrap_or(&fallback_en_n);
                    let is_last_coda_overall =
                        s_idx + 1 == sonorant_codas.len() && obstruent_codas.is_empty();
                    let next_coda_is_voiceless = s_idx + 1 == sonorant_codas.len()
                        && !obstruent_codas.is_empty()
                        && !english_consonant_spec(&obstruent_codas[0].spec_key)
                            .unwrap_or(&fallback_en_t_unasp)
                            .voiced;
                    let needs_mute_tail = if is_last_coda_overall {
                        !next_is_voiced_continuation
                    } else {
                        next_coda_is_voiceless
                    };

                    let t_s0 = coda_cursor;
                    let t_s1 = if is_last_coda_overall {
                        t_rime_end
                    } else {
                        coda_cursor + each_son_dur
                    };
                    coda_cursor = t_s1;
                    let s_dur = (t_s1 - t_s0).max(0.005);
                    let s_steps = ((s_dur / 0.012).ceil() as usize).max(3);

                    let raw_son_form = match s_item.sym.as_str() {
                        "R" => b.get_raw_speech_formants_for_lang(SingingLanguage::En, "R_CODA"),
                        "L_DARK" => {
                            b.get_raw_speech_formants_for_lang(SingingLanguage::En, "L_DARK")
                        }
                        "M" => b.get_raw_speech_formants_for_lang(SingingLanguage::En, "M_CODA"),
                        "N" => b.get_raw_speech_formants_for_lang(SingingLanguage::En, "N_CODA"),
                        _ => get_english_consonant_locus(
                            s_spec,
                            b.prev_formants,
                            gender,
                            inv_vt,
                            profile.formant_scale,
                        ),
                    };

                    let is_nas = s_spec.kind == EnglishConsonantKind::Nasal;
                    let is_lat = matches!(
                        s_spec.kind,
                        EnglishConsonantKind::LateralDark | EnglishConsonantKind::LateralClear
                    );
                    let nz = if s_item.sym == "M" {
                        nas_zero_m
                    } else if s_item.sym == "NG" {
                        nas_zero_ng
                    } else {
                        nas_zero_n
                    };

                    for c in 1..=s_steps {
                        let u_c = (c as f64) / (s_steps as f64);
                        let t_c = t_s0 + u_c * s_dur;
                        let p_at = pitch_contour.sample_at(t_c);
                        let g_at = b.compute_note_expression(
                            t_c,
                            p_at.f0_hz,
                            it.dynamics * 0.85,
                            p_at.vib_signal,
                            p_at.rd_delta,
                            it.register,
                            it.breathiness,
                            it.tension,
                            it.growl,
                        );
                        let target_coda_form = if s_item.sym == "R" {
                            tune_singing_formants(&TuneSingingFormantsOptions {
                                base_formants: raw_son_form,
                                f0_hz: p_at.f0_hz,
                                dynamics: it.dynamics.min(0.66),
                                gender,
                                style,
                                f1_tracking: false,
                                vib_signal: p_at.vib_signal,
                            })
                        } else {
                            b.tune_closed_english_formants(
                                raw_son_form,
                                p_at.f0_hz,
                                it.dynamics,
                                p_at.vib_signal,
                            )
                        };

                        let blended = blend_formants(
                            b.prev_formants,
                            target_coda_form,
                            cos_smooth((u_c * 1.25).min(1.0)),
                        );

                        let mut av_c = g_at.av * if s_item.sym == "R" { 0.80 } else { 0.72 };
                        let mut w_nas_c = if is_nas {
                            s_spec.w_nas.unwrap_or(0.84)
                        } else {
                            0.0
                        };
                        let mut w_lat_c = if is_lat {
                            s_spec.w_lat.unwrap_or(0.76)
                        } else {
                            0.0
                        };

                        if needs_mute_tail {
                            if c == s_steps {
                                av_c = 0.0;
                                w_nas_c = 0.0;
                                w_lat_c = 0.0;
                            } else if u_c > 0.56 {
                                let u_fade = (u_c - 0.56) / 0.44;
                                av_c *= db_to_gain(-22.0 * u_fade.powf(1.5));
                            }
                        }

                        b.push_knot(
                            t_c,
                            KnotProps {
                                breathy_ah: if av_c > 0.01 {
                                    g_at.breathy_ah * 0.65
                                } else {
                                    0.0
                                },
                                tilt_db: Some(g_at.tilt_db),
                                w_nas: w_nas_c,
                                nas_zero_hz: Some(nz),
                                w_lat: w_lat_c,
                                bw: Some(b.singing_bw(p_at.f0_hz, false)),
                                ..KnotProps::simple(p_at.f0_hz, av_c, g_at.rd + 0.05, blended)
                            },
                        );

                        if c == s_steps {
                            b.prev_formants = blended;
                            b.prev_end_av = av_c;
                        }
                    }

                    let son_role = if is_nas {
                        "coda_nasal"
                    } else if is_lat {
                        "coda_lateral"
                    } else {
                        "coda_approximant"
                    };
                    b.add_phone(t_s0, t_s1, &s_item.ipa, son_role);
                }
            }

            // 4. Deferred English Obstruent Codas
            let mut ended_on_voiceless_obstruent = false;
            if !obstruent_codas.is_empty() && obs_coda_dur > 0.005 {
                let each_obs_dur = obs_coda_dur / (obstruent_codas.len() as f64);
                for (o_idx, o_item) in obstruent_codas.iter().enumerate() {
                    let o_spec =
                        english_consonant_spec(&o_item.spec_key).unwrap_or(&fallback_en_t_unasp);
                    let is_last_obs = o_idx + 1 == obstruent_codas.len();
                    let t_o0 = coda_cursor;
                    let t_o1 = if is_last_obs {
                        t_rime_end
                    } else {
                        coda_cursor + each_obs_dur
                    };
                    coda_cursor = t_o1;
                    let o_dur = (t_o1 - t_o0).max(0.006);
                    let p_mid = pitch_contour.sample_at(0.5 * (t_o0 + t_o1));

                    let raw_obs_loc = get_english_consonant_locus(
                        o_spec,
                        b.prev_formants,
                        gender,
                        inv_vt,
                        profile.formant_scale,
                    );
                    let obs_loc = if o_spec.voiced {
                        b.tune_closed_english_formants(raw_obs_loc, p_mid.f0_hz, it.dynamics, 0.0)
                    } else {
                        raw_obs_loc
                    };

                    let is_stop = matches!(
                        o_spec.kind,
                        EnglishConsonantKind::StopUnasp | EnglishConsonantKind::StopVoiced
                    );
                    let is_pre_consonantal = !is_last_obs || next_has_consonant_onset;

                    if is_stop && is_pre_consonantal {
                        b.stop_closures.push(StopClosureInterval {
                            start: t_o0,
                            end: t_o1,
                            ..Default::default()
                        });
                        let prev_f = b.prev_formants;
                        if o_spec.voiced {
                            let keep_voiced = is_last_obs && next_is_voiced_continuation;
                            b.push_knot(
                                t_o0 + 0.003,
                                KnotProps {
                                    voiced_stop: 0.85,
                                    bw: Some(b.singing_bw(p_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_mid.f0_hz,
                                        0.30,
                                        base_rd + 0.10,
                                        blend_formants(prev_f, obs_loc, 0.65),
                                    )
                                },
                            );
                            b.push_knot(
                                t_o1 - 0.002,
                                KnotProps {
                                    voiced_stop: if keep_voiced { 0.65 } else { 0.0 },
                                    bw: Some(b.singing_bw(p_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_mid.f0_hz,
                                        if keep_voiced { 0.24 } else { 0.0 },
                                        base_rd + 0.14,
                                        obs_loc,
                                    )
                                },
                            );
                            b.prev_end_av = if keep_voiced { 0.24 } else { 0.0 };
                            ended_on_voiceless_obstruent = !keep_voiced;
                        } else {
                            b.push_knot(
                                t_o0 + 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(
                                        p_mid.f0_hz,
                                        0.0,
                                        1.30,
                                        blend_formants(prev_f, obs_loc, 0.55),
                                    )
                                },
                            );
                            b.push_knot(
                                t_o1 - 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.30, obs_loc)
                                },
                            );
                            b.prev_end_av = 0.0;
                            ended_on_voiceless_obstruent = true;
                        }
                        b.landmarks.extend_from_slice(&[t_o0, t_o1]);
                        let unrel_lbl = format!("{}\u{031A}", o_item.ipa);
                        b.add_phone(t_o0, t_o1, &unrel_lbl, "coda_stop_unreleased");
                        b.prev_formants = obs_loc;
                    } else if is_stop {
                        let cl_dur = clamp(o_dur * 0.58, 0.018, 0.034);
                        let t_rel = t_o0 + cl_dur;
                        let burst_dur = 0.0075_f64.min(0.004_f64.max((t_o1 - t_rel) * 0.55));
                        b.stop_closures.push(StopClosureInterval {
                            start: t_o0,
                            end: t_rel,
                            ..Default::default()
                        });
                        if o_spec.voiced {
                            b.push_knot(
                                t_o0 + 0.003,
                                KnotProps {
                                    voiced_stop: 0.86,
                                    bw: Some(b.singing_bw(p_mid.f0_hz, false)),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.34, base_rd + 0.10, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_rel - 0.002,
                                KnotProps {
                                    voiced_stop: 0.80,
                                    bw: Some(b.singing_bw(p_mid.f0_hz, false)),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.24, base_rd + 0.14, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_o1,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.36, obs_loc)
                                },
                            );
                        } else {
                            b.push_knot(
                                t_o0 + 0.002,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.30, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_rel + (t_o1 - t_rel) * 0.35,
                                KnotProps {
                                    ah: 0.14,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.38, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_o1,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.38, obs_loc)
                                },
                            );
                        }
                        let bp = o_spec.bp.unwrap_or([1050.0, 4800.0]);
                        let peaks = o_spec.peaks.unwrap_or([1760.0, 3080.0]);
                        let bw = o_spec.bw.unwrap_or([320.0, 540.0]);
                        let b_peak1 = if o_spec.velar {
                            clamp(
                                obs_loc[1] * 1.04,
                                1050.0 * cons_freq_scale,
                                2400.0 * cons_freq_scale,
                            )
                        } else {
                            peaks[0] * cons_freq_scale
                        };
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel,
                            end: t_rel + burst_dur,
                            kind: Some("burst".to_string()),
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            peak1: Some(b_peak1),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            hp_stages: Some(o_spec.hp_stages.unwrap_or(1)),
                            soft_lp_hz: Some(o_spec.soft_lp_hz.unwrap_or(4800.0) * cons_freq_scale),
                            step_mix: Some(o_spec.step_mix.unwrap_or(0.30) * 0.85),
                            amp_rel: Some(o_spec.burst_amp.unwrap_or(0.28) * 0.38),
                            attack_ms: Some(0.9),
                            ..Default::default()
                        });
                        if !o_spec.voiced && t_o1 - t_rel > 0.010 {
                            b.consonants.push(ConsonantDescriptor {
                                start: t_rel + burst_dur * 0.45,
                                end: t_o1,
                                kind: Some("affricate".to_string()),
                                use_jet_model: Some(true),
                                manner: Some("affricate_unasp".to_string()),
                                bp_low: Some(bp[0] * cons_freq_scale),
                                bp_high: Some(bp[1] * cons_freq_scale),
                                peak1: Some(b_peak1),
                                peak2: Some(peaks[1] * cons_freq_scale),
                                bw1: Some(bw[0] * 1.2 * cons_freq_scale),
                                bw2: Some(bw[1] * 1.2 * cons_freq_scale),
                                hp_stages: Some(o_spec.hp_stages.unwrap_or(1)),
                                lp_stages: Some(2),
                                soft_lp_hz: Some(
                                    o_spec.soft_lp_hz.unwrap_or(5000.0) * cons_freq_scale,
                                ),
                                amp_rel: Some(0.042),
                                attack_ms: Some(1.5),
                                end_floor: Some(0.08),
                                ..Default::default()
                            });
                        }
                        b.landmarks.extend_from_slice(&[t_o0, t_rel]);
                        b.add_phone(
                            if o_spec.voiced { t_o0 } else { t_rel },
                            t_o1,
                            &o_item.ipa,
                            "coda_stop_release",
                        );
                        b.prev_formants = obs_loc;
                        b.prev_end_av = 0.0;
                        ended_on_voiceless_obstruent = true;
                    } else {
                        let is_aff = matches!(
                            o_spec.kind,
                            EnglishConsonantKind::AffricateVoiceless
                                | EnglishConsonantKind::AffricateVoiced
                        );
                        let t_fric0 = if is_aff { t_o0 + o_dur * 0.38 } else { t_o0 };
                        if is_aff {
                            b.stop_closures.push(StopClosureInterval {
                                start: t_o0,
                                end: t_fric0,
                                ..Default::default()
                            });
                        }
                        let keep_voiced =
                            o_spec.voiced && is_last_obs && next_is_voiced_continuation;
                        if o_spec.voiced {
                            b.push_knot(
                                t_o0 + 0.003,
                                KnotProps {
                                    ah: 0.015,
                                    voiced_stop: 0.32,
                                    bw: Some([
                                        bw_base[0] + 44.0,
                                        bw_base[1] + 54.0,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.36, base_rd + 0.08, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_o1 - 0.002,
                                KnotProps {
                                    bw: Some(b.singing_bw(p_mid.f0_hz, false)),
                                    ..KnotProps::simple(
                                        p_mid.f0_hz,
                                        if keep_voiced { 0.28 } else { 0.0 },
                                        base_rd + 0.16,
                                        obs_loc,
                                    )
                                },
                            );
                            b.prev_end_av = if keep_voiced { 0.28 } else { 0.0 };
                            ended_on_voiceless_obstruent = !keep_voiced;
                        } else {
                            b.push_knot(
                                t_o0 + 0.003,
                                KnotProps {
                                    ah: 0.06,
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.28, obs_loc)
                                },
                            );
                            b.push_knot(
                                t_o1,
                                KnotProps {
                                    bw: Some([
                                        open_glot_bw1,
                                        open_glot_bw2,
                                        bw_base[2],
                                        bw_base[3],
                                    ]),
                                    ..KnotProps::simple(p_mid.f0_hz, 0.0, 1.34, obs_loc)
                                },
                            );
                            b.prev_end_av = 0.0;
                            ended_on_voiceless_obstruent = true;
                        }
                        let bp = o_spec.bp.unwrap_or([1200.0, 7200.0]);
                        let peaks = o_spec.peaks.unwrap_or([2600.0, 5200.0]);
                        let bw = o_spec.bw.unwrap_or([1050.0, 1550.0]);
                        b.consonants.push(ConsonantDescriptor {
                            start: t_fric0,
                            end: t_o1,
                            kind: Some(
                                (if is_aff { "affricate" } else { "fricative" }).to_string(),
                            ),
                            use_jet_model: Some(o_spec.sibilant),
                            manner: if o_spec.sibilant {
                                Some("fricative_sib".to_string())
                            } else {
                                None
                            },
                            bp_low: Some(bp[0] * cons_freq_scale),
                            bp_high: Some(bp[1] * cons_freq_scale),
                            zero_hz: o_spec.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(peaks[0] * cons_freq_scale),
                            peak2: Some(peaks[1] * cons_freq_scale),
                            bw1: Some(bw[0] * cons_freq_scale),
                            bw2: Some(bw[1] * cons_freq_scale),
                            w1: o_spec.w1,
                            w2: o_spec.w2,
                            jet_mix: o_spec.jet_mix,
                            jet_low: Some(o_spec.jet_low.unwrap_or(2200.0) * cons_freq_scale),
                            jet_shelf_db: o_spec.jet_shelf_db,
                            ear_dip_db: o_spec.ear_dip_db,
                            hp_stages: Some(o_spec.hp_stages.unwrap_or(1)),
                            lp_stages: Some(o_spec.lp_stages.unwrap_or(2)),
                            soft_lp_hz: Some(o_spec.soft_lp_hz.unwrap_or(8000.0) * cons_freq_scale),
                            voice_mod: Some(if o_spec.voiced {
                                o_spec.voice_mod.unwrap_or(0.84)
                            } else {
                                0.0
                            }),
                            amp_rel: Some(o_spec.fric_amp.unwrap_or(0.08) * 0.68),
                            attack_ms: Some(12.0),
                            release_ms: Some(20.0),
                            ..Default::default()
                        });
                        b.add_phone(
                            t_o0,
                            t_o1,
                            &o_item.ipa,
                            if is_aff {
                                "coda_affricate"
                            } else {
                                "coda_fricative"
                            },
                        );
                        b.prev_formants = obs_loc;
                    }
                }
            }

            b.prev_ended_voiced = !ended_on_voiceless_obstruent && next_is_voiced_continuation;
            b.prev_ended_with_nasal = b.prev_ended_voiced
                && !sonorant_codas.is_empty()
                && obstruent_codas.is_empty()
                && english_consonant_spec(&sonorant_codas.last().unwrap().spec_key)
                    .is_some_and(|sp| sp.kind == EnglishConsonantKind::Nasal);

            notes_gt.push(SingingNoteGroundTruth {
                index: i,
                xmin: t_cons_start,
                beat_time: t_beat,
                xmax: t_rime_end,
                text: it.spec.display_text.clone(),
                phonetic: active_sub.phonetic_text.clone(),
                midi: it.midi,
                f0_hz: round2(it.f0_target_hz),
                pre_utterance_sec: round4(it.pre_utterance_sec),
                is_melisma,
                is_rest: false,
            });
            continue;
        }

        // Branch C-ZH / C-JA: Mandarin & Japanese Singing Synthesis
        let mut onset_locus_form: Option<SingingFormantQuad> = None;
        let mut onset_locus_weight = 0.0_f64;
        let mut onset_trans_sec = 0.0_f64;
        let mut onset_ah_carry = 0.0_f64;
        let mut is_nasal_onset = false;
        let mut ini_nas_zero = nas_zero_n;

        if !is_melisma && it.pre_utterance_sec > 0.003 {
            let pre_dur = it.pre_utterance_sec;
            let p_cons = pitch_contour.sample_at(t_cons_start + pre_dur * 0.5);

            if active_sub.lang == SingingLanguage::Zh {
                let ini = active_sub.zh_initial.as_deref().unwrap_or("");
                let fin = active_sub.zh_final.as_deref().unwrap_or("a");
                let code = select_initial_code(ini, fin);
                let sp = consonant_spec_female(code)
                    .or_else(|| consonant_spec_female("glottal"))
                    .unwrap();
                let phone_lbl = sp.phone_label.unwrap_or(sp.label);
                let raw_loc = sp
                    .locus
                    .map(|l| b.scale_locus(l))
                    .unwrap_or(tuned_onset_vowel);
                let is_velar = code == "g" || code == "k";
                let loc: SingingFormantQuad = if is_velar {
                    [
                        raw_loc[0],
                        0.58 * raw_loc[1] + 0.42 * tuned_onset_vowel[1],
                        0.82 * raw_loc[2] + 0.18 * tuned_onset_vowel[2],
                        raw_loc[3],
                    ]
                } else {
                    raw_loc
                };
                onset_locus_form = Some(loc);
                onset_locus_weight = clamp(sp.locus_weight * 0.75, 0.12, 0.58);
                onset_trans_sec = (rime_dur * 0.34).min(sp.trans_sec);

                let spec_bp = sp.bp.unwrap_or([360.0, 2900.0]);
                let spec_peaks = sp.peaks.unwrap_or([850.0, 1820.0]);

                if matches!(
                    sp.manner,
                    ConsonantMannerType::StopUnasp
                        | ConsonantMannerType::StopAsp
                        | ConsonantMannerType::AffricateUnasp
                        | ConsonantMannerType::AffricateAsp
                ) {
                    let is_asp = matches!(
                        sp.manner,
                        ConsonantMannerType::StopAsp | ConsonantMannerType::AffricateAsp
                    );
                    let is_aff = matches!(
                        sp.manner,
                        ConsonantMannerType::AffricateUnasp | ConsonantMannerType::AffricateAsp
                    );
                    let cl_frac = if is_aff {
                        if is_asp {
                            0.40
                        } else {
                            0.48
                        }
                    } else if is_asp {
                        0.46
                    } else {
                        0.64
                    };
                    let min_post_rel = if is_aff {
                        (if is_asp { 0.016_f64 } else { 0.014_f64 }).min(pre_dur * 0.70)
                    } else {
                        (if is_asp { 0.013_f64 } else { 0.008_f64 }).min(pre_dur * 0.46)
                    };
                    let cl_dur = clamp(
                        pre_dur * cl_frac,
                        0.006,
                        0.006_f64.max(pre_dur - min_post_rel),
                    );
                    let t_rel = t_cons_start + cl_dur;
                    let burst_dur = clamp(
                        sp.burst_sec.unwrap_or(0.007),
                        0.005,
                        0.005_f64.max((t_beat - t_rel) * 0.4),
                    );

                    b.stop_closures.push(StopClosureInterval {
                        start: t_cons_start,
                        end: t_rel,
                        ..Default::default()
                    });
                    let prev_f = b.prev_formants;
                    b.push_knot(
                        t_cons_start + 0.002,
                        KnotProps {
                            bw: Some([
                                open_glot_bw1 * 0.88,
                                open_glot_bw2 * 0.90,
                                bw_base[2],
                                bw_base[3],
                            ]),
                            ..KnotProps::simple(
                                p_cons.f0_hz,
                                0.0,
                                sp.onset_rd,
                                blend_formants(prev_f, loc, 0.28),
                            )
                        },
                    );
                    b.push_knot(
                        t_rel - 0.002,
                        KnotProps {
                            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                sp.onset_rd,
                                blend_formants(loc, tuned_onset_vowel, 0.16),
                            )
                        },
                    );
                    let ah_base = if is_asp {
                        sp.ah_level.unwrap_or(0.64) * 0.85
                    } else {
                        0.14
                    };
                    let ah_peak = 0.66_f64.min(ah_base * (1.0 + 0.65 * (fast_clarity_gain - 1.0)));
                    b.push_knot(
                        t_rel + (t_beat - t_rel) * 0.45,
                        KnotProps {
                            ah: ah_peak,
                            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                if is_asp { 1.38 } else { sp.onset_rd },
                                blend_formants(loc, tuned_onset_vowel, 0.42),
                            )
                        },
                    );
                    b.push_knot(
                        t_beat - 0.002,
                        KnotProps {
                            ah: ah_peak * 0.36,
                            bw: Some([
                                open_glot_bw1 * 0.88,
                                open_glot_bw2 * 0.90,
                                bw_base[2],
                                bw_base[3],
                            ]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                1.18,
                                blend_formants(loc, tuned_onset_vowel, 0.65),
                            )
                        },
                    );
                    onset_ah_carry = if is_asp { ah_peak * 0.16 } else { 0.02 };

                    b.consonants.push(ConsonantDescriptor {
                        start: t_rel,
                        end: t_rel + burst_dur,
                        kind: Some("burst".to_string()),
                        bp_low: Some(spec_bp[0] * cons_freq_scale),
                        bp_high: Some(spec_bp[1] * cons_freq_scale),
                        peak1: Some(spec_peaks[0] * cons_freq_scale),
                        peak2: Some(spec_peaks[1] * cons_freq_scale),
                        bw1: Some(sp.bw.map_or(340.0, |v| v[0]) * cons_freq_scale),
                        bw2: Some(sp.bw.map_or(560.0, |v| v[1]) * cons_freq_scale),
                        hp_stages: Some(if is_aff { 2 } else { sp.hp_stages.unwrap_or(1) }),
                        soft_lp_hz: sp.soft_lp_hz.map(|s| s * cons_freq_scale),
                        step_mix: Some(sp.step_mix.unwrap_or(0.36)),
                        amp_rel: Some(
                            0.46_f64.min(sp.burst_amp.unwrap_or(0.42) * 0.88 * fast_clarity_gain),
                        ),
                        attack_ms: Some(0.8),
                        ..Default::default()
                    });

                    if is_aff {
                        let t_fric_end = if is_asp {
                            t_beat.min(
                                (t_rel + 0.014_f64.min((t_beat - t_rel) * 0.72))
                                    .max(t_rel + (t_beat - t_rel) * 0.54),
                            )
                        } else {
                            t_beat
                        };
                        b.consonants.push(ConsonantDescriptor {
                            start: t_rel + burst_dur * 0.35,
                            end: t_fric_end + 0.003,
                            kind: Some("affricate".to_string()),
                            use_jet_model: Some(true),
                            manner: Some("affricate_unasp".to_string()),
                            bp_low: Some(spec_bp[0] * cons_freq_scale),
                            bp_high: Some(spec_bp[1] * cons_freq_scale),
                            zero_hz: sp.zero_hz.map(|z| z * cons_freq_scale),
                            peak1: Some(spec_peaks[0] * cons_freq_scale),
                            peak2: Some(spec_peaks[1] * cons_freq_scale),
                            bw1: Some(sp.bw.map_or(640.0, |v| v[0]) * cons_freq_scale),
                            bw2: Some(sp.bw.map_or(1020.0, |v| v[1]) * cons_freq_scale),
                            w1: Some(sp.w1.unwrap_or(0.46)),
                            w2: Some(sp.w2.unwrap_or(0.30)),
                            jet_mix: Some(sp.jet_mix.unwrap_or(0.28)),
                            jet_low: sp.jet_low.map(|j| j * cons_freq_scale),
                            jet_shelf_db: Some(sp.jet_shelf_db.unwrap_or(2.0)),
                            ear_dip_db: Some(sp.ear_dip_db.unwrap_or(-2.6)),
                            hp_stages: Some(sp.hp_stages.unwrap_or(2)),
                            lp_stages: Some(sp.lp_stages.unwrap_or(1)),
                            soft_lp_hz: sp.soft_lp_hz.map(|s| s * cons_freq_scale),
                            amp_rel: Some(
                                0.34_f64
                                    .min(sp.fric_amp.unwrap_or(0.15) * 0.86 * fast_clarity_gain),
                            ),
                            attack_ms: Some(0.8),
                            crest_frac: Some(0.22),
                            end_floor: Some(0.08),
                            ..Default::default()
                        });
                    }

                    b.landmarks
                        .extend_from_slice(&[t_cons_start, t_rel, t_beat]);
                    b.add_phone(
                        t_rel,
                        t_beat,
                        phone_lbl,
                        if is_asp { "aspiration" } else { "stop_release" },
                    );
                    b.prev_formants = blend_formants(loc, tuned_onset_vowel, 0.65);
                    b.prev_ended_voiced = false;
                    b.prev_end_av = 0.0;
                } else if matches!(
                    sp.manner,
                    ConsonantMannerType::Fricative | ConsonantMannerType::GlottalFric
                ) {
                    let is_sib = matches!(sp.label, "s" | "sh" | "x");
                    let is_glot_h = sp.manner == ConsonantMannerType::GlottalFric;
                    let ah_lvl = if is_glot_h {
                        sp.ah_level.unwrap_or(0.48) * 0.84
                    } else if is_sib {
                        0.07
                    } else {
                        0.05
                    };
                    let prev_f = b.prev_formants;
                    b.push_knot(
                        t_cons_start + 0.004,
                        KnotProps {
                            ah: if is_glot_h { ah_lvl * 0.65 } else { 0.0 },
                            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                            ..KnotProps::simple(
                                p_cons.f0_hz,
                                if is_glot_h && b.prev_ended_voiced {
                                    0.10
                                } else {
                                    0.0
                                },
                                1.32,
                                blend_formants(prev_f, loc, 0.35),
                            )
                        },
                    );
                    b.push_knot(
                        t_cons_start + pre_dur * 0.52,
                        KnotProps {
                            ah: ah_lvl,
                            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                1.34,
                                blend_formants(loc, tuned_onset_vowel, 0.38),
                            )
                        },
                    );
                    b.push_knot(
                        t_beat - 0.002,
                        KnotProps {
                            ah: ah_lvl * 0.45,
                            bw: Some([
                                open_glot_bw1 * 0.88,
                                open_glot_bw2 * 0.90,
                                bw_base[2],
                                bw_base[3],
                            ]),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                0.0,
                                1.18,
                                blend_formants(loc, tuned_onset_vowel, 0.68),
                            )
                        },
                    );
                    onset_ah_carry = ah_lvl * 0.20;

                    b.consonants.push(ConsonantDescriptor {
                        start: t_cons_start,
                        end: t_beat + 0.005,
                        kind: Some("fricative".to_string()),
                        use_jet_model: Some(is_sib),
                        manner: if is_sib {
                            Some("fricative_sib".to_string())
                        } else {
                            None
                        },
                        bp_low: Some(spec_bp[0] * cons_freq_scale),
                        bp_high: Some(spec_bp[1] * cons_freq_scale),
                        zero_hz: sp.zero_hz.map(|z| z * cons_freq_scale),
                        peak1: Some(spec_peaks[0] * cons_freq_scale),
                        peak2: Some(spec_peaks[1] * cons_freq_scale),
                        peak1_end: if is_glot_h {
                            Some(tuned_onset_vowel[1])
                        } else {
                            None
                        },
                        peak2_end: if is_glot_h {
                            Some(tuned_onset_vowel[2])
                        } else {
                            None
                        },
                        bw1: Some(sp.bw.map_or(420.0, |v| v[0]) * cons_freq_scale),
                        bw2: Some(sp.bw.map_or(720.0, |v| v[1]) * cons_freq_scale),
                        w1: sp.w1,
                        w2: sp.w2,
                        jet_mix: sp.jet_mix,
                        jet_low: sp.jet_low.map(|j| j * cons_freq_scale),
                        jet_shelf_db: sp.jet_shelf_db,
                        ear_dip_db: sp.ear_dip_db,
                        hp_stages: Some(sp.hp_stages.unwrap_or(if is_glot_h { 1 } else { 2 })),
                        lp_stages: Some(sp.lp_stages.unwrap_or(if is_sib { 1 } else { 2 })),
                        soft_lp_hz: sp.soft_lp_hz.map(|s| s * cons_freq_scale),
                        amp_rel: Some(
                            0.32_f64.min(sp.fric_amp.unwrap_or(0.12) * 0.86 * fast_clarity_gain),
                        ),
                        attack_ms: Some(if is_sib { 30.0 } else { 20.0 }),
                        release_ms: Some(18.0),
                        ..Default::default()
                    });
                    b.landmarks.extend_from_slice(&[t_cons_start, t_beat]);
                    b.add_phone(t_cons_start, t_beat, phone_lbl, "fricative");
                    b.prev_formants = blend_formants(loc, tuned_onset_vowel, 0.68);
                    b.prev_ended_voiced = false;
                    b.prev_end_av = 0.0;
                } else {
                    is_nasal_onset = sp.manner == ConsonantMannerType::Nasal;
                    let w_nas = if is_nasal_onset {
                        sp.w_nas.unwrap_or(0.84)
                    } else {
                        0.0
                    };
                    let w_lat = if sp.manner == ConsonantMannerType::Lateral {
                        sp.w_lat.unwrap_or(0.86)
                    } else {
                        0.0
                    };
                    ini_nas_zero = sp.nas_zero_hz.unwrap_or(1480.0) * cons_freq_scale;
                    let g_state = compute_singing_glottal_params(
                        p_cons.f0_hz,
                        f0_ref,
                        it.dynamics * 0.85,
                        gender,
                        base_rd,
                        style,
                        0.0,
                    );
                    let is_glide = sp.manner == ConsonantMannerType::Glide;
                    let son_av = if is_glide {
                        clamp(g_state.av * 0.78, 0.50, 0.76)
                    } else if sp.manner == ConsonantMannerType::Lateral {
                        clamp(g_state.av * 0.50, 0.34, 0.50)
                    } else {
                        clamp(g_state.av * 0.58, 0.38, 0.58)
                    };
                    let tuned_loc = tune_singing_formants(&TuneSingingFormantsOptions {
                        base_formants: loc,
                        f0_hz: p_cons.f0_hz,
                        dynamics: it.dynamics * 0.85,
                        gender,
                        style,
                        f1_tracking: if is_glide { f1_tracking } else { false },
                        vib_signal: 0.0,
                    });
                    let prev_f = b.prev_formants;
                    b.push_knot(
                        t_cons_start + 0.003,
                        KnotProps {
                            w_nas,
                            nas_zero_hz: Some(ini_nas_zero),
                            w_lat,
                            voiced_stop: if sp.manner == ConsonantMannerType::Approximant {
                                0.22
                            } else {
                                0.0
                            },
                            bw: Some(b.singing_bw(p_cons.f0_hz, f1_tracking)),
                            ..KnotProps::simple(
                                pitch_contour.sample_at(t_cons_start + 0.003).f0_hz,
                                if b.prev_ended_voiced {
                                    clamp(0.45 * b.prev_end_av + 0.55 * son_av, 0.48, 0.78)
                                } else {
                                    son_av * 0.65
                                },
                                g_state.rd + 0.06,
                                if b.prev_ended_voiced {
                                    blend_formants(prev_f, tuned_loc, 0.38)
                                } else {
                                    tuned_loc
                                },
                            )
                        },
                    );
                    b.push_knot(
                        t_cons_start + pre_dur * 0.55,
                        KnotProps {
                            w_nas,
                            nas_zero_hz: Some(ini_nas_zero),
                            w_lat,
                            voiced_stop: if sp.manner == ConsonantMannerType::Approximant {
                                0.18
                            } else {
                                0.0
                            },
                            bw: Some(b.singing_bw(p_cons.f0_hz, f1_tracking)),
                            ..KnotProps::simple(p_cons.f0_hz, son_av, g_state.rd + 0.04, tuned_loc)
                        },
                    );
                    b.push_knot(
                        t_beat - 0.0025,
                        KnotProps {
                            w_nas: w_nas * 0.82,
                            nas_zero_hz: Some(ini_nas_zero),
                            w_lat: w_lat * 0.88,
                            bw: Some(b.singing_bw(p_beat.f0_hz, false)),
                            ..KnotProps::simple(
                                p_beat.f0_hz,
                                son_av * 1.02,
                                g_state.rd + 0.03,
                                blend_formants(tuned_loc, tuned_onset_vowel, 0.18),
                            )
                        },
                    );
                    b.landmarks.push(t_beat);
                    b.add_phone(t_cons_start, t_beat, phone_lbl, "sonorant_initial");
                    b.prev_formants = blend_formants(tuned_loc, tuned_onset_vowel, 0.18);
                    b.prev_ended_voiced = true;
                    b.prev_end_av = son_av * 1.02;
                }
            } else {
                let ja_onset_res = b.emit_japanese_consonant_span(JaConsonantSpanParams {
                    cons: active_sub
                        .ja_cons
                        .clone()
                        .unwrap_or_else(|| "zero".to_string()),
                    vowel: active_sub
                        .ja_vowel
                        .clone()
                        .unwrap_or_else(|| "a".to_string()),
                    ja_geminate: active_sub.ja_geminate,
                    prev_was_gem: prev_was_gem_beat,
                    t_start: t_cons_start,
                    t_end: t_beat,
                    dynamics: it.dynamics,
                    target_vowel_form: tuned_onset_vowel,
                    next_vowel_dur: rime_dur,
                    fast_gain: fast_clarity_gain,
                    is_intervocalic_internal: false,
                });
                onset_locus_form = ja_onset_res.onset_locus_form;
                onset_locus_weight = ja_onset_res.onset_locus_weight;
                onset_trans_sec = ja_onset_res.onset_trans_sec;
                onset_ah_carry = ja_onset_res.onset_ah_carry;
                is_nasal_onset = ja_onset_res.is_nasal_onset;
                ini_nas_zero = ja_onset_res.ini_nas_zero;
            }
        } else if !b.prev_ended_voiced {
            if t_beat >= 0.007 && b.knots.last().is_none_or(|last| t_beat - last.t >= 0.006) {
                b.push_knot(
                    t_beat - 0.005,
                    KnotProps {
                        bw: Some([
                            open_glot_bw1 * 0.9,
                            open_glot_bw2 * 0.9,
                            bw_base[2],
                            bw_base[3],
                        ]),
                        ..KnotProps::simple(p_beat.f0_hz, 0.0, base_rd + 0.14, tuned_onset_vowel)
                    },
                );
            }
            b.landmarks.push(t_beat);
        }

        b.events_gt.push(GroundTruthEvent {
            t: t_beat,
            kind: (if is_melisma { "melisma" } else { "beat" }).to_string(),
            label: format!("{} ({:.1} Hz)", it.spec.display_text, it.f0_target_hz),
        });

        // 2. Sustained Vowel / Moraic Nasal / Multi-Mora Rime Synthesis in [t_beat, t_rime_end]
        if active_sub.lang == SingingLanguage::Ja
            && active_sub.ja_unit_type == Some(JapaneseUnitType::N)
        {
            let has_n_sokuon = !it.defers_tail_to_melisma && active_sub.ja_trailing_sokuon;
            let n_sokuon_dur = if has_n_sokuon {
                clamp(
                    rime_dur * 0.25,
                    0.022_f64.min(rime_dur * 0.35),
                    0.080_f64.min(rime_dur * 0.35),
                )
            } else {
                0.0
            };
            let t_n_end = (t_beat + 0.024)
                .max(t_rime_end - n_sokuon_dur)
                .min(t_rime_end);
            let n_dur = (t_n_end - t_beat).max(1e-4);
            let next_ja_syl = next_it
                .and_then(|nxt| nxt.sustained_spec.as_ref())
                .filter(|ss| ss.lang == SingingLanguage::Ja)
                .and_then(|ss| ss.ja_syl_token.as_ref());
            let (nxt_c, nxt_v) = match next_ja_syl {
                Some(s) if s.unit_type == JapaneseUnitType::Cv => {
                    (Some(s.cons.as_str()), Some(s.vowel.as_str()))
                }
                _ => (None, None),
            };
            let nas_allo = resolve_moraic_nasal_allophone(nxt_c, nxt_v);
            let base_nas_form =
                b.get_raw_speech_formants_for_lang(SingingLanguage::Ja, nas_allo.vowel_key);
            let nas_z = nas_allo.nas_zero_female * cons_freq_scale;
            let step_count = ((n_dur / 0.012).ceil() as usize).max(4);

            for k in 0..=step_count {
                let u = (k as f64) / (step_count as f64);
                let t_k = t_beat + u * n_dur;
                let p_at = pitch_contour.sample_at(t_k);
                let g_at = b.compute_note_expression(
                    t_k,
                    p_at.f0_hz,
                    p_at.dynamics * 0.88,
                    p_at.vib_signal,
                    p_at.rd_delta,
                    it.register,
                    it.breathiness,
                    it.tension,
                    it.growl,
                );
                let vib_lag_f = pitch_contour.sample_at((t_k - 0.022).max(0.0)).vib_signal;
                let tuned_form = tune_singing_formants(&TuneSingingFormantsOptions {
                    base_formants: base_nas_form,
                    f0_hz: p_at.f0_hz,
                    dynamics: p_at.dynamics * 0.88,
                    gender,
                    style,
                    f1_tracking: false,
                    vib_signal: vib_lag_f,
                });
                let mut av_k = g_at.av * 0.82;
                if k == 0 && !b.prev_ended_voiced {
                    av_k *= db_to_gain(-9.0);
                }
                if next_same_pitch_vowel_reonset && !has_n_sokuon && t_n_end - t_k < 0.011 {
                    let u_dip = cos_smooth(1.0 - (t_n_end - t_k) / 0.011);
                    av_k *= 1.0 - 0.60 * u_dip;
                } else if (!next_is_voiced_continuation || has_n_sokuon) && t_n_end - t_k < 0.032 {
                    let u_tail = (t_n_end - t_k) / 0.032;
                    av_k = if k == step_count && has_n_sokuon {
                        0.0
                    } else {
                        av_k * clamp(u_tail, 0.0, 1.0).powf(1.6)
                    };
                }
                b.push_knot(
                    t_k,
                    KnotProps {
                        breathy_ah: if av_k > 0.01 {
                            g_at.breathy_ah * 0.65
                        } else {
                            0.0
                        },
                        tilt_db: Some(g_at.tilt_db),
                        w_nas: if av_k > 0.03 { nas_allo.w_nas } else { 0.0 },
                        nas_zero_hz: Some(nas_z),
                        bw: Some(b.singing_bw(p_at.f0_hz, f1_tracking)),
                        ..KnotProps::simple(p_at.f0_hz, av_k, g_at.rd + 0.04, tuned_form)
                    },
                );
                b.prev_formants = tuned_form;
                b.prev_end_av = av_k;
            }

            b.add_phone(t_beat, t_n_end, nas_allo.phone_label, "moraic_nasal");
            if has_n_sokuon && t_rime_end - t_n_end > 0.005 {
                b.stop_closures.push(StopClosureInterval {
                    start: t_n_end,
                    end: t_rime_end,
                    ..Default::default()
                });
                b.landmarks.extend_from_slice(&[t_n_end, t_rime_end]);
                let prev_f = b.prev_formants;
                b.push_knot(
                    (t_n_end + 0.002).min(t_rime_end),
                    KnotProps {
                        bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                        ..KnotProps::simple(
                            pitch_contour.sample_at(t_n_end).f0_hz,
                            0.0,
                            base_rd + 0.12,
                            prev_f,
                        )
                    },
                );
                b.push_knot(
                    (t_n_end + 0.006).max(t_rime_end - 0.002).min(t_rime_end),
                    KnotProps {
                        bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
                        ..KnotProps::simple(
                            pitch_contour.sample_at(t_rime_end).f0_hz,
                            0.0,
                            base_rd + 0.12,
                            prev_f,
                        )
                    },
                );
                b.add_phone(t_n_end, t_rime_end, "Q", "sokuon_closure");
                b.prev_ended_voiced = false;
                b.prev_ended_with_nasal = false;
                b.prev_end_av = 0.0;
            } else {
                b.prev_ended_voiced = next_is_voiced_continuation;
                b.prev_ended_with_nasal = true;
            }
        } else if !is_melisma
            && active_sub.lang == SingingLanguage::Ja
            && active_sub.ja_second_mora.is_some()
        {
            let m2 = active_sub.ja_second_mora.as_ref().unwrap();
            let half_dur = 0.50 * rime_dur;
            let t_mid_beat = t_beat + half_dur;
            let mut m2_dummy =
                SubSyllableSpec::empty(SingingLanguage::Ja, SubNoteKind::Lyric, "", "");
            m2_dummy.ja_unit_type = Some(JapaneseUnitType::Cv);
            m2_dummy.ja_cons = Some(m2.cons.clone());
            m2_dummy.ja_vowel = Some(m2.vowel.clone());
            m2_dummy.ja_geminate = m2.geminate;
            let c2_pre_info =
                estimate_raw_pre_utterance_sec(&m2_dummy, it.consonant_velocity, false, half_dur);
            let max_c2 = if m2.geminate {
                0.092_f64.min(half_dur * 0.52)
            } else {
                0.056_f64.min(half_dur * 0.42)
            };
            let min_c2 = (if m2.cons == "ɾ" {
                0.016_f64
            } else {
                0.020_f64
            })
            .min(max_c2);
            let c2_dur = if c2_pre_info.raw_pre_sec > 0.001 {
                clamp(c2_pre_info.raw_pre_sec * 0.88, min_c2, max_c2)
            } else {
                0.0
            };
            let t_c2_start = (t_beat + 0.022).max(t_mid_beat - c2_dur).min(t_mid_beat);
            let m2_same_vowel_reonset = t_mid_beat - t_c2_start <= 0.001;

            // Mora 1 rime
            b.emit_zh_or_ja_rime_span(ZhOrJaRimeSpanConfig {
                is_melisma_span: false,
                t_span_start: t_beat,
                t_span_end: t_c2_start,
                onset_cat: it.onset_category,
                onset_loc_form: onset_locus_form,
                onset_loc_weight: onset_locus_weight,
                onset_tr_sec: onset_trans_sec,
                onset_ah: onset_ah_carry,
                nasal_onset: is_nasal_onset,
                nasal_onset_zero_hz: ini_nas_zero,
                has_medial: active_sub.ja_palatal_medial,
                medial_key: if active_sub.ja_palatal_medial {
                    Some("i")
                } else {
                    None
                },
                nucleus_key: active_sub.ja_vowel_key.as_deref().unwrap_or("a"),
                vowel_phone_label: active_sub.ja_vowel.as_deref().unwrap_or("a"),
                has_zh_offglide: false,
                zh_offglide_key: None,
                zh_is_erhua: false,
                zh_is_nasalized_erhua: false,
                ja_offglide_vowel: None,
                ja_offglide_kind: None,
                has_zh_nasal_coda: false,
                zh_coda_kind: None,
                has_ja_trailing_nasal: m2.mora1_trailing_nasal,
                has_ja_trailing_sokuon: false,
                next_ja_syl_for_tail: Some(&m2.syl_token),
                span_next_is_voiced: !c2_pre_info.starts_voiceless,
                is_phrase_end_span: false,
                has_next_score_item: true,
                span_same_pitch_vowel_reonset: it.same_pitch_vowel_reonset,
                span_next_same_pitch_vowel_reonset: m2_same_vowel_reonset,
                auto_phrase_sigh: false,
                register: it.register,
                breathiness: it.breathiness,
                tension: it.tension,
                growl: it.growl,
            });

            // Intervocalic consonant C2
            let p_mid2 = pitch_contour.sample_at(t_mid_beat);
            let m2_base_vowel_form =
                b.get_raw_speech_formants_for_lang(SingingLanguage::Ja, &m2.vowel_key);
            let m2_tuned_onset_vowel = tune_singing_formants(&TuneSingingFormantsOptions {
                base_formants: m2_base_vowel_form,
                f0_hz: p_mid2.f0_hz,
                dynamics: p_mid2.dynamics,
                gender,
                style,
                f1_tracking,
                vib_signal: p_mid2.vib_signal,
            });

            let mut m2_onset_loc_form: Option<SingingFormantQuad> = None;
            let mut m2_onset_loc_weight = 0.0_f64;
            let mut m2_onset_tr_sec = 0.0_f64;
            let mut m2_onset_ah = 0.0_f64;
            let mut m2_is_nasal_onset = false;
            let mut m2_ini_nas_zero = nas_zero_n;

            if t_mid_beat - t_c2_start > 0.002 && m2.cons != "zero" {
                let c2_fast_gain = compute_fast_voiceless_clarity_gain(style, bpm, half_dur);
                let c2_res = b.emit_japanese_consonant_span(JaConsonantSpanParams {
                    cons: m2.cons.clone(),
                    vowel: m2.vowel.clone(),
                    ja_geminate: m2.geminate,
                    prev_was_gem: false,
                    t_start: t_c2_start,
                    t_end: t_mid_beat,
                    dynamics: it.dynamics,
                    target_vowel_form: m2_tuned_onset_vowel,
                    next_vowel_dur: t_rime_end - t_mid_beat,
                    fast_gain: c2_fast_gain,
                    is_intervocalic_internal: true,
                });
                m2_onset_loc_form = c2_res.onset_locus_form;
                m2_onset_loc_weight = c2_res.onset_locus_weight;
                m2_onset_tr_sec = c2_res.onset_trans_sec;
                m2_onset_ah = c2_res.onset_ah_carry;
                m2_is_nasal_onset = c2_res.is_nasal_onset;
                m2_ini_nas_zero = c2_res.ini_nas_zero;
            }
            b.landmarks.push(t_mid_beat);

            // Mora 2 rime
            let next_ja_syl_after_m2 = next_it
                .and_then(|nxt| nxt.sustained_spec.as_ref())
                .filter(|ss| ss.lang == SingingLanguage::Ja)
                .and_then(|ss| ss.ja_syl_token.as_ref());
            b.emit_zh_or_ja_rime_span(ZhOrJaRimeSpanConfig {
                is_melisma_span: false,
                t_span_start: t_mid_beat,
                t_span_end: t_rime_end,
                onset_cat: c2_pre_info.category,
                onset_loc_form: m2_onset_loc_form,
                onset_loc_weight: m2_onset_loc_weight,
                onset_tr_sec: m2_onset_tr_sec,
                onset_ah: m2_onset_ah,
                nasal_onset: m2_is_nasal_onset,
                nasal_onset_zero_hz: m2_ini_nas_zero,
                has_medial: m2.palatal_medial,
                medial_key: if m2.palatal_medial { Some("i") } else { None },
                nucleus_key: &m2.vowel_key,
                vowel_phone_label: &m2.vowel,
                has_zh_offglide: false,
                zh_offglide_key: None,
                zh_is_erhua: false,
                zh_is_nasalized_erhua: false,
                ja_offglide_vowel: None,
                ja_offglide_kind: None,
                has_zh_nasal_coda: false,
                zh_coda_kind: None,
                has_ja_trailing_nasal: !it.defers_tail_to_melisma && active_sub.ja_trailing_nasal,
                has_ja_trailing_sokuon: !it.defers_tail_to_melisma && active_sub.ja_trailing_sokuon,
                next_ja_syl_for_tail: next_ja_syl_after_m2,
                span_next_is_voiced: next_is_voiced_continuation,
                is_phrase_end_span: next_it.is_none_or(|nxt| nxt.spec.kind == SubNoteKind::Rest),
                has_next_score_item: next_it.is_some(),
                span_same_pitch_vowel_reonset: m2_same_vowel_reonset,
                span_next_same_pitch_vowel_reonset: next_same_pitch_vowel_reonset,
                auto_phrase_sigh: it.auto_phrase_sigh,
                register: it.register,
                breathiness: it.breathiness,
                tension: it.tension,
                growl: it.growl,
            });
        } else {
            let effective_ja_vowel_key = if is_melisma && active_sub.lang == SingingLanguage::Ja {
                active_sub
                    .ja_second_mora
                    .as_ref()
                    .map(|m2| m2.vowel_key.as_str())
                    .or(active_sub.ja_vowel_key.as_deref())
                    .unwrap_or("a")
            } else {
                active_sub.ja_vowel_key.as_deref().unwrap_or("a")
            };
            let effective_ja_vowel_label = if is_melisma && active_sub.lang == SingingLanguage::Ja {
                active_sub
                    .ja_second_mora
                    .as_ref()
                    .map(|m2| m2.vowel.as_str())
                    .or(active_sub.ja_vowel.as_deref())
                    .unwrap_or("a")
            } else {
                active_sub.ja_vowel.as_deref().unwrap_or("a")
            };
            let next_ja_syl_for_tail = next_it
                .and_then(|nxt| nxt.sustained_spec.as_ref())
                .filter(|ss| ss.lang == SingingLanguage::Ja)
                .and_then(|ss| ss.ja_syl_token.as_ref());

            let vowel_phone_label = if active_sub.lang == SingingLanguage::Zh {
                get_vowel_phone_ipa_for_syllable(
                    active_sub.zh_initial.as_deref().unwrap_or(""),
                    active_sub.zh_final.as_deref().unwrap_or("a"),
                )
            } else {
                effective_ja_vowel_label
            };

            b.emit_zh_or_ja_rime_span(ZhOrJaRimeSpanConfig {
                is_melisma_span: is_melisma,
                t_span_start: t_beat,
                t_span_end: t_rime_end,
                onset_cat: it.onset_category,
                onset_loc_form: onset_locus_form,
                onset_loc_weight: onset_locus_weight,
                onset_tr_sec: onset_trans_sec,
                onset_ah: onset_ah_carry,
                nasal_onset: is_nasal_onset,
                nasal_onset_zero_hz: ini_nas_zero,
                has_medial: !is_melisma
                    && ((active_sub.lang == SingingLanguage::Zh
                        && active_sub.zh_medial_key.is_some())
                        || (active_sub.lang == SingingLanguage::Ja
                            && active_sub.ja_palatal_medial)),
                medial_key: if active_sub.lang == SingingLanguage::Zh {
                    active_sub.zh_medial_key.as_deref()
                } else if active_sub.ja_palatal_medial {
                    Some("i")
                } else {
                    None
                },
                nucleus_key: if active_sub.lang == SingingLanguage::Zh {
                    active_sub.zh_nucleus_key.as_deref().unwrap_or("a_mid")
                } else {
                    effective_ja_vowel_key
                },
                vowel_phone_label,
                has_zh_offglide: active_sub.lang == SingingLanguage::Zh
                    && !it.defers_tail_to_melisma
                    && active_sub.zh_offglide_key.is_some(),
                zh_offglide_key: active_sub.zh_offglide_key.as_deref(),
                zh_is_erhua: active_sub.zh_is_erhua,
                zh_is_nasalized_erhua: active_sub.zh_is_nasalized_erhua,
                ja_offglide_vowel: if active_sub.lang == SingingLanguage::Ja
                    && !it.defers_tail_to_melisma
                {
                    active_sub.ja_offglide_vowel.as_deref()
                } else {
                    None
                },
                ja_offglide_kind: if active_sub.lang == SingingLanguage::Ja
                    && !it.defers_tail_to_melisma
                {
                    active_sub.ja_offglide_kind
                } else {
                    None
                },
                has_zh_nasal_coda: active_sub.lang == SingingLanguage::Zh
                    && !it.defers_tail_to_melisma
                    && active_sub.zh_coda.is_some(),
                zh_coda_kind: active_sub.zh_coda.as_deref(),
                has_ja_trailing_nasal: active_sub.lang == SingingLanguage::Ja
                    && !it.defers_tail_to_melisma
                    && active_sub.ja_trailing_nasal,
                has_ja_trailing_sokuon: active_sub.lang == SingingLanguage::Ja
                    && !it.defers_tail_to_melisma
                    && active_sub.ja_trailing_sokuon,
                next_ja_syl_for_tail,
                span_next_is_voiced: next_is_voiced_continuation,
                is_phrase_end_span: next_it.is_none_or(|nxt| nxt.spec.kind == SubNoteKind::Rest),
                has_next_score_item: next_it.is_some(),
                span_same_pitch_vowel_reonset: it.same_pitch_vowel_reonset,
                span_next_same_pitch_vowel_reonset: next_same_pitch_vowel_reonset,
                auto_phrase_sigh: it.auto_phrase_sigh,
                register: it.register,
                breathiness: it.breathiness,
                tension: it.tension,
                growl: it.growl,
            });
        }

        notes_gt.push(SingingNoteGroundTruth {
            index: i,
            xmin: t_cons_start,
            beat_time: t_beat,
            xmax: t_rime_end,
            text: it.spec.display_text.clone(),
            phonetic: active_sub.phonetic_text.clone(),
            midi: it.midi,
            f0_hz: round2(it.f0_target_hz),
            pre_utterance_sec: round4(it.pre_utterance_sec),
            is_melisma,
            is_rest: false,
        });
    }

    // Final silent tail anchor
    b.active_ornament_release = None;
    b.active_humanize_breath_window = None;
    let p_end = pitch_contour.sample_at(total_duration);
    let end_prev_f = b.prev_formants;
    b.push_knot(
        total_duration,
        KnotProps {
            bw: Some([open_glot_bw1, open_glot_bw2, bw_base[2], bw_base[3]]),
            ..KnotProps::simple(p_end.f0_hz, 0.0, base_rd + 0.20, end_prev_f)
        },
    );
    b.add_phone(beat_cursor, total_duration, "", "silence");

    b.landmarks
        .sort_by(|a, b_val| a.partial_cmp(b_val).unwrap_or(std::cmp::Ordering::Equal));
    b.events_gt.sort_by(|a, b_val| {
        a.t.partial_cmp(&b_val.t)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let resolved_plan_vp = match options.and_then(|o| o.voice_print.clone()) {
        Some(vp) => Some(vp),
        None => options.and_then(|o| o.voice_slice.as_ref()).map(|sl| {
            VoicePrintSetting::Custom(extract_voice_print(&sl.pcm, sl.sample_rate, None))
        }),
    };

    let plan = SynthesisPlan {
        duration: total_duration,
        voice,
        f0_ref,
        vt_scale: plan_vt_scale,
        seed,
        noise_floor_db,
        knots: b.knots,
        landmarks: b.landmarks,
        stop_closures: b.stop_closures,
        consonants: b.consonants,
        pitch_smooth_sec: Some(0.0032),
        disable_larynx_coupling: Some(true),
        voice_print: resolved_plan_vp,
        voice_slice: None,
        is_singing: Some(true),
    };

    verify_ground_truth_invariants(&notes_gt, &b.phones_gt)?;

    let ground_truth = SingingGroundTruth {
        duration: total_duration,
        syllables: notes_gt,
        phones: b.phones_gt,
        events: b.events_gt,
    };

    let out_score = VocalScore {
        bpm: Some(bpm),
        lang: Some(lang.as_str().to_string()),
        voice: Some(voice),
        style: Some(style),
        tone_mode: Some(tone_mode),
        f1_tracking: Some(f1_tracking),
        auto_dynamics: Some(auto_dynamics),
        transpose_semitones: Some(transpose),
        ..score
    };

    let meta = CompileSingingMeta {
        lang,
        voice,
        style,
        bpm,
        f0_ref,
        f1_tracking,
        note_count: items.len(),
        pitched_note_count: pitched_midis.len(),
        tone_mode: if lang == SingingLanguage::Zh {
            Some(tone_mode)
        } else {
            None
        },
    };

    Ok(CompileSingingResult {
        plan,
        ground_truth,
        score: out_score,
        meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        AutomationLane, AutomationPoint, HumanizeConfig, NotePitchInput, SingingNote, TempoCurve,
        TempoEvent, VocalAutomation,
    };

    fn make_note(
        pitch: Option<&str>,
        lyric: &str,
        beats: Option<f64>,
        duration_sec: Option<f64>,
    ) -> SingingNote {
        SingingNote {
            pitch: match pitch {
                Some(p) => NotePitchInput::Text(p.to_string()),
                None => NotePitchInput::None,
            },
            lyric: Some(lyric.to_string()),
            beats,
            duration_sec,
            ..Default::default()
        }
    }

    #[test]
    fn vt_scale_automation_keeps_f5_above_f4_in_opera_classical_rockbelt() {
        let styles = [
            (SingingStyle::Opera, 280.0),
            (SingingStyle::Classical, 310.0),
            (SingingStyle::RockBelt, 340.0),
        ];
        for (style, min_gap) in styles {
            for voice in [PhoneticsVoice::Female, PhoneticsVoice::Male] {
                let score = VocalScore {
                    bpm: Some(100.0),
                    lang: Some("en".to_string()),
                    voice: Some(voice),
                    style: Some(style),
                    vt_scale: Some(1.0),
                    automation: Some(VocalAutomation {
                        vt_scale: Some(AutomationLane {
                            points: vec![
                                AutomationPoint {
                                    beat: Some(0.0),
                                    sec: None,
                                    value: 1.15,
                                    interp: None,
                                },
                                AutomationPoint {
                                    beat: Some(1.0),
                                    sec: None,
                                    value: 0.78,
                                    interp: None,
                                },
                                AutomationPoint {
                                    beat: Some(2.0),
                                    sec: None,
                                    value: 0.78,
                                    interp: None,
                                },
                            ],
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    notes: vec![
                        make_note(Some("A5"), "la", Some(1.0), None),
                        make_note(Some("C6"), "ah", Some(1.0), None),
                    ],
                    ..Default::default()
                };

                let res = compile_singing_score(&SingingScoreInput::Score(score), None)
                    .expect("compile should succeed");
                let mut f5_count = 0usize;
                for k in &res.plan.knots {
                    if let (Some(f4), Some(f5)) = (k.f4, k.f5) {
                        f5_count += 1;
                        assert!(
                            f5 >= f4 + min_gap - 1e-6,
                            "style={style:?} voice={voice:?} t={}: F5 ({f5}) < F4 ({f4}) + {min_gap}",
                            k.t
                        );
                        assert!(
                            f5 < 7072.0,
                            "style={style:?} voice={voice:?} t={}: F5 ({f5}) exceeds Nyquist safety ceiling",
                            k.t
                        );
                    }
                }
                assert!(
                    f5_count > 0,
                    "style={style:?} voice={voice:?} should emit F5 cluster knots"
                );
            }
        }
    }

    #[test]
    fn variable_tempo_map_and_short_duration_sec_stay_non_overlapping_and_monotonic() {
        let score = VocalScore {
            bpm: Some(240.0),
            lang: Some("en".to_string()),
            voice: Some(PhoneticsVoice::Female),
            tempo_map: Some(vec![
                TempoEvent {
                    beat: 0.0,
                    bpm: 240.0,
                    curve: TempoCurve::Step,
                },
                TempoEvent {
                    beat: 0.5,
                    bpm: 360.0,
                    curve: TempoCurve::Linear,
                },
                TempoEvent {
                    beat: 1.5,
                    bpm: 180.0,
                    curve: TempoCurve::Step,
                },
            ]),
            notes: vec![
                make_note(Some("C5"), "la", Some(0.05), None),
                make_note(Some("D5"), "la", Some(0.05), None),
                make_note(Some("E5"), "la", None, Some(0.015)),
                make_note(Some("F5"), "la", Some(0.08), None),
                make_note(Some("G5"), "la", None, Some(0.02)),
                make_note(Some("A5"), "la", Some(0.5), None),
            ],
            ..Default::default()
        };

        let expected_len = score.notes.len();
        let tempo_map = score.tempo_map.clone();
        let res = compile_singing_score(&SingingScoreInput::Score(score), None)
            .expect("compile should succeed");
        let resolver = TempoMapResolver::new(240.0, tempo_map.as_deref());
        let syls = &res.ground_truth.syllables;
        assert_eq!(syls.len(), expected_len);

        // Variable-tempo `beats` notes 0 and 1 stay on the exact analytic beat grid (no 50ms drift)
        let lead_sil = syls[0].beat_time;
        assert!(
            (syls[1].beat_time - (lead_sil + resolver.beat_to_sec(0.05))).abs() < 1e-9,
            "note 1 drifted from analytic beat grid: got {}, expected {}",
            syls[1].beat_time,
            lead_sil + resolver.beat_to_sec(0.05)
        );
        assert!(
            (syls[2].beat_time - (lead_sil + resolver.beat_to_sec(0.10))).abs() < 1e-9,
            "note 2 start drifted from analytic beat grid: got {}, expected {}",
            syls[2].beat_time,
            lead_sil + resolver.beat_to_sec(0.10)
        );
        // Explicit `duration_sec` notes 2 and 4 still observe the 50ms duration floor
        assert!(
            syls[3].beat_time - syls[2].beat_time >= 0.05 - 1e-9,
            "note 2 (duration_sec): span ({}) below 50ms floor",
            syls[3].beat_time - syls[2].beat_time
        );
        assert!(
            syls[5].beat_time - syls[4].beat_time >= 0.05 - 1e-9,
            "note 4 (duration_sec): span ({}) below 50ms floor",
            syls[5].beat_time - syls[4].beat_time
        );

        for (i, s) in syls.iter().enumerate() {
            assert!(
                s.xmin <= s.beat_time + 1e-9 && s.beat_time < s.xmax,
                "note {i}: invalid bounds xmin={}, beat_time={}, xmax={}",
                s.xmin,
                s.beat_time,
                s.xmax
            );
            if i + 1 < syls.len() {
                assert!(
                    s.beat_time <= syls[i + 1].beat_time + 1e-9,
                    "note {i}->{}: beat_time inverted ({} > {})",
                    i + 1,
                    s.beat_time,
                    syls[i + 1].beat_time
                );
                assert!(
                    s.xmax <= syls[i + 1].xmin + 1e-9,
                    "note {i}->{}: intervals overlap (xmax={} > next.xmin={})",
                    i + 1,
                    s.xmax,
                    syls[i + 1].xmin
                );
            }
        }
        for (i, pair) in res.ground_truth.phones.windows(2).enumerate() {
            assert!(
                pair[0].xmax <= pair[1].xmin + 1e-9,
                "phone {i}->{}: overlap ({} > {})",
                i + 1,
                pair[0].xmax,
                pair[1].xmin
            );
        }
    }

    #[test]
    fn humanize_short_notes_before_rests_preserves_positive_duration_and_monotonicity() {
        for seed in [1u32, 7, 42, 1337, 9999] {
            let score = VocalScore {
                bpm: Some(240.0),
                lang: Some("en".to_string()),
                voice: Some(PhoneticsVoice::Female),
                seed: Some(seed),
                humanize: Some(HumanizeConfig {
                    swing_ratio: Some(0.66),
                    swing_grid_beats: Some(0.5),
                    timing_jitter_ms: Some(35.0),
                    pitch_drift_cents: Some(8.0),
                    dynamics_jitter: Some(0.1),
                    onset_breath_prob: Some(0.5),
                }),
                notes: vec![
                    make_note(Some("C5"), "da", None, Some(0.02)),
                    make_note(Some("D5"), "ba", None, Some(0.025)),
                    make_note(Some("E5"), "da", None, Some(0.02)),
                    make_note(None, "rest", Some(0.5), None),
                    make_note(Some("F5"), "la", Some(0.1), None),
                    make_note(Some("G5"), "la", Some(0.1), None),
                    make_note(None, "rest", Some(0.25), None),
                    make_note(Some("A5"), "ah", None, Some(0.03)),
                ],
                ..Default::default()
            };

            let expected_len = score.notes.len();
            let res = compile_singing_score(&SingingScoreInput::Score(score), None)
                .expect("compile should succeed");
            let syls = &res.ground_truth.syllables;
            assert_eq!(syls.len(), expected_len);
            for (i, s) in syls.iter().enumerate() {
                assert!(
                    s.beat_time < s.xmax,
                    "seed={seed} note {i}: beat_time ({}) >= xmax ({})",
                    s.beat_time,
                    s.xmax
                );
                if i + 1 < syls.len() {
                    assert!(
                        s.beat_time <= syls[i + 1].beat_time,
                        "seed={seed} note {i}->{}: beat_time inverted ({} > {})",
                        i + 1,
                        s.beat_time,
                        syls[i + 1].beat_time
                    );
                    assert!(
                        s.xmax <= syls[i + 1].beat_time + 1e-9,
                        "seed={seed} note {i}->{}: overlap (xmax={} > next.beat_time={})",
                        i + 1,
                        s.xmax,
                        syls[i + 1].beat_time
                    );
                }
            }
        }
    }
}
