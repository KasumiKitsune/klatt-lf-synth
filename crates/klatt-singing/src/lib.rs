//! `klatt-singing` — Physical Multilingual Singing Voice Synthesis (SVS) Engine for `klatt-lf-synth`.
//!
//! Zero-third-party-dependency Rust port of `klatt-lf-synth/src/singing`:
//! - Scientific pitch, MIDI, Hz, Slash-DSL & Jianpu / MML bar-score parser (`pitch_parser`)
//! - Saitou 2nd-order spring-damper pitch trajectory, legato/portamento, sigh & AM-FM vibrato (`pitch_model`)
//! - Cantor Digitalis / Sundberg open-jaw F1–F0 tracking, Singer's Formant Cluster & M1/M2 passaggio (`acoustics`)
//! - Mandarin Hanzi/Pinyin cross-melisma polyphone disambiguation, ornamental "依字行腔" & deferred erhua (`mandarin_singing`)
//! - Japanese 1-mora-per-beat & fast-tempo compound kana alignment, 4-way moraic nasal `ん` & sokuon `っ` (`compiler`)
//! - English `+` multi-syllable continuation, cross-beat liaison, post-`/s/` de-aspiration & 86/14 diphthongs (`english_lyrics`)
//! - Universal IPA singing across 32+ vowels, nasalized vowels, 4-way VOT & checked unreleased codas (`ipa_lyrics`)
//! - Curated trilingual public-domain presets (`presets`)

pub mod acoustics;
pub mod automation;
pub mod compiler;
pub mod english_lyrics;
pub mod ensemble;
pub mod ipa_lyrics;
pub mod japanese_lyrics;
pub mod korean_lyrics;
pub mod mandarin_singing;
pub mod midi_import;
pub mod pitch_model;
pub mod pitch_parser;
pub mod presets;
pub mod sanitize;
pub mod types;

use klatt_dsp::{adapt_voice_print_compile_overrides, synthesize_from_plan};
use klatt_types::{
    encode_wav, singing_ground_truth_to_textgrid, singing_ground_truth_to_tsv,
    SynthesizePlanOptions, VoicePrintSetting,
};

pub use acoustics::{
    compute_singing_bandwidths, compute_singing_bandwidths_for_style, compute_singing_expression,
    compute_singing_f5_cluster, compute_singing_glottal_params, smooth_max_hz,
    tune_singing_formants, SingingExpressionParams, SingingExpressionState, SingingFormantQuad,
    SingingGlottalState, SingingRegister, TuneSingingFormantsOptions,
};
pub use automation::{
    compute_humanize_deltas, compute_humanize_deltas_with_tempo, eval_automation_lane,
    eval_automation_lane_clamped, HumanizedNoteDelta, TempoMapResolver,
};
pub use compiler::{compile_singing, compile_singing_score};
pub use english_lyrics::{
    apply_english_cross_beat_liaison, build_english_onset_cluster_plan, detect_singing_language,
    english_singing_extra_vowel, get_english_consonant_locus, is_english_closed_consonant_spec,
    is_likely_english_code_switch_lyric, resolve_english_coda_spec_key,
    resolve_english_note_lyrics, resolve_english_onset_spec_key, EnglishClusterSegmentPlan,
    EnglishNoteKind, EnglishOnsetClusterPlan, EnglishSingingConsonantItem,
    EnglishSingingSyllableSpec, ResolvedEnglishNoteItem,
};
pub use ensemble::{sing_auto_double_track, sing_ensemble};
pub use ipa_lyrics::{
    build_ipa_onset_cluster_plan, is_cross_language_ipa_note_lyric, is_delimited_ipa_lyric,
    is_universal_ipa_singing_lyric, parse_ipa_singing_syllables, parse_single_ipa_singing_lyric,
    resolve_inline_ipa_with_continuations, resolve_ipa_note_lyrics, IpaClusterSegmentPlan,
    IpaNoteKind, IpaOnsetClusterPlan, IpaSingingConsonantItem, IpaSingingSyllableSpec,
    ResolvedIpaSingingNoteItem,
};
pub use japanese_lyrics::{
    preview_japanese_singing_moras, resolve_japanese_singing_phrase, resolve_note_language,
    resolve_score_note_languages, JapaneseLyricMoraPreview, JapaneseSingingNoteKind,
    ResolvedJapaneseSingingNote,
};
pub use klatt_types::{
    encode_wav_stereo, singing_ground_truth_to_ass, singing_ground_truth_to_lrc, AssExportOptions,
    LrcExportOptions, SingingGroundTruth, SingingNoteGroundTruth,
};
pub use korean_lyrics::{
    korean_syllable_to_singing_ipa, resolve_korean_note_lyrics, KoreanNoteKind,
    ResolvedKoreanNoteItem,
};
pub use mandarin_singing::{
    compute_erhua_singing_split, decompose_mandarin_singing_syllable,
    resolve_mandarin_singing_lyrics, ErhuaSingingDurationSplit, MandarinNoteKind,
    MandarinSingingSyllableDecomp, ResolvedMandarinSingingNote,
};
pub use midi_import::import_midi_vocal;
pub use pitch_model::{
    build_singing_pitch_contour, build_singing_pitch_contour_ext, build_smooth_dynamics_contour,
    evaluate_singing_pitch_curve, resolve_vibrato_config, CompiledPitchContour, OnsetPitchCategory,
    PitchContourExtras, PitchModelNoteSpec, PitchSampleAtTime,
};
pub use pitch_parser::{
    cents_to_hz, hz_to_midi, midi_to_cents, midi_to_hz, parse_pitch_str_to_midi,
    parse_pitch_to_midi, parse_singing_dsl,
};
pub use presets::{
    get_singing_preset_by_id, get_singing_presets, singing_presets, CANTONESE_SINGING_PRESETS,
    ENGLISH_SINGING_PRESETS, JAPANESE_SINGING_PRESETS, KOREAN_SINGING_PRESETS,
    MANDARIN_SINGING_PRESETS, SINGING_PRESETS, SINGING_PRESET_GROUPS,
};
pub use types::{
    AutoDoubleTrackOptions, AutomationInterp, AutomationLane, AutomationPoint, ChoirPart,
    CompileSingingMeta, CompileSingingResult, EnsembleOptions, ExternalPitchCurve, HumanizeConfig,
    MandarinSingingToneMode, MidiImportOptions, MidiOverlapPolicy, NoteGroundTruth, NotePitchInput,
    PitchOrnament, PitchOverrideMode, SingOptions, SingResult, SingToWavOptions, SingToWavResult,
    SingingGroundTruthExport, SingingLanguage, SingingNote, SingingNoteGroundTruthExport,
    SingingPresetCategory, SingingPresetGroup, SingingPresetItem, SingingScoreInput, SingingStyle,
    StereoSingResult, TempoCurve, TempoEvent, VibratoConfig, VibratoConfigPatch, VibratoOverride,
    VocalAutomation, VocalScore,
};

/// Default maximum singing synthesis duration in seconds (automatically extended up to 900s
/// when `compiled.plan.duration` exceeds 600s).
pub const MAX_SING_DURATION_SEC: f64 = 600.0;

/// Synthesize a singing score or DSL string into floating-point mono PCM (`24000 Hz` default),
/// formant/F0 curves, `SynthesisPlan`, and `SingingGroundTruth`.
pub fn sing(
    score_input: &SingingScoreInput,
    options: Option<&SingOptions>,
) -> Result<SingResult, String> {
    // Adapt voice gender/timbre & vt_scale from custom `voice_print` / `voice_slice` once before
    // compiling, avoiding both female-formant/male-voiceprint mismatches and raw PCM cloning in plan.
    let mut effective_opts = options.cloned().unwrap_or_default();
    let score_voice_hint = match score_input {
        SingingScoreInput::Score(sc) => sc.voice,
        SingingScoreInput::Dsl(_) => None,
    };
    let score_vt_hint = match score_input {
        SingingScoreInput::Score(sc) => sc.vt_scale,
        SingingScoreInput::Dsl(_) => None,
    };
    let adapted = adapt_voice_print_compile_overrides(
        effective_opts.voice.or(score_voice_hint),
        None,
        effective_opts.vt_scale.or(score_vt_hint),
        effective_opts.voice_print.as_ref(),
        effective_opts.voice_slice.as_ref(),
    );
    if effective_opts.voice.is_none() && score_voice_hint.is_none() {
        if let Some(v) = adapted.voice {
            effective_opts.voice = Some(v);
        }
    }
    if effective_opts.vt_scale.is_none() && score_vt_hint.is_none() {
        if let Some(vt) = adapted.vt_scale {
            effective_opts.vt_scale = Some(vt);
        }
    }
    if let Some(vp) = adapted.resolved_voice_print {
        effective_opts.voice_print = Some(VoicePrintSetting::Custom(vp));
        effective_opts.voice_slice = None;
    }

    let mut compiled = compile_singing(score_input, Some(&effective_opts))?;
    let auto_max_dur = MAX_SING_DURATION_SEC
        .max(compiled.plan.duration + 1.0)
        .min(900.0);
    let synth_opts: SynthesizePlanOptions = effective_opts.to_synthesize_plan_options(auto_max_dur);
    let rendered = synthesize_from_plan(&compiled.plan, Some(&synth_opts));

    // Align plan & ground_truth durations when `max_duration_sec` clamped rendered audio.
    if (compiled.plan.duration - rendered.duration).abs() > 0.02 {
        compiled.plan.duration = rendered.duration;
        compiled.ground_truth.duration = rendered.duration;
    }

    Ok(SingResult::from_parts(compiled, rendered))
}

/// Synthesize a singing score or DSL string and export RIFF WAVE bytes, Praat TextGrid,
/// and Audacity TSV alongside full `SingResult` fields.
pub fn sing_to_wav(
    score_input: &SingingScoreInput,
    options: Option<&SingToWavOptions>,
) -> Result<SingToWavResult, String> {
    let sing_opts = options.map(|o| &o.sing);
    let result = sing(score_input, sing_opts)?;
    let wav_opts = match options {
        Some(o) => o.to_wav_encode_options(result.sample_rate),
        None => klatt_types::WavEncodeOptions {
            sample_rate: Some(result.sample_rate),
            bit_depth: Some(16),
            dither: None,
        },
    };
    let wav = encode_wav(&result.pcm, wav_opts)?;
    let tg_opts = options
        .and_then(|o| o.text_grid_options.clone())
        .unwrap_or_default();
    let tsv_opts = options
        .and_then(|o| o.tsv_options.clone())
        .unwrap_or_default();
    let text_grid = singing_ground_truth_to_textgrid(&result.ground_truth, tg_opts);
    let tsv = singing_ground_truth_to_tsv(&result.ground_truth, tsv_opts);

    Ok(SingToWavResult {
        pcm: result.pcm,
        sample_rate: result.sample_rate,
        duration: result.duration,
        curves: result.curves,
        plan: result.plan,
        ground_truth: result.ground_truth,
        score: result.score,
        meta: result.meta,
        wav,
        text_grid,
        tsv,
    })
}
