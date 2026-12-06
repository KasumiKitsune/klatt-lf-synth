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
pub mod compiler;
pub mod english_lyrics;
pub mod ipa_lyrics;
pub mod mandarin_singing;
pub mod pitch_model;
pub mod pitch_parser;
pub mod presets;
pub mod types;

use klatt_dsp::synthesize_from_plan;
use klatt_types::{
    encode_wav, singing_ground_truth_to_textgrid, singing_ground_truth_to_tsv, SynthesizePlanOptions,
};

pub use acoustics::{
    compute_singing_bandwidths, compute_singing_glottal_params, smooth_max_hz,
    tune_singing_formants, SingingFormantQuad, SingingGlottalState, TuneSingingFormantsOptions,
};
pub use compiler::{compile_singing, compile_singing_score};
pub use english_lyrics::{
    apply_english_cross_beat_liaison, build_english_onset_cluster_plan, detect_singing_language,
    english_singing_extra_vowel, get_english_consonant_locus, is_english_closed_consonant_spec,
    resolve_english_coda_spec_key, resolve_english_note_lyrics, resolve_english_onset_spec_key,
    EnglishClusterSegmentPlan, EnglishNoteKind, EnglishOnsetClusterPlan,
    EnglishSingingConsonantItem, EnglishSingingSyllableSpec, ResolvedEnglishNoteItem,
};
pub use ipa_lyrics::{
    build_ipa_onset_cluster_plan, is_cross_language_ipa_note_lyric, is_delimited_ipa_lyric,
    is_universal_ipa_singing_lyric, parse_single_ipa_singing_lyric, resolve_ipa_note_lyrics,
    IpaClusterSegmentPlan, IpaNoteKind, IpaOnsetClusterPlan, IpaSingingConsonantItem,
    IpaSingingSyllableSpec, ResolvedIpaSingingNoteItem,
};
pub use mandarin_singing::{
    compute_erhua_singing_split, decompose_mandarin_singing_syllable,
    resolve_mandarin_singing_lyrics, ErhuaSingingDurationSplit, MandarinNoteKind,
    MandarinSingingSyllableDecomp, ResolvedMandarinSingingNote,
};
pub use pitch_model::{
    build_singing_pitch_contour, build_smooth_dynamics_contour, resolve_vibrato_config,
    CompiledPitchContour, OnsetPitchCategory, PitchModelNoteSpec, PitchSampleAtTime,
};
pub use pitch_parser::{
    cents_to_hz, hz_to_midi, midi_to_cents, midi_to_hz, parse_pitch_str_to_midi,
    parse_pitch_to_midi, parse_singing_dsl,
};
pub use presets::{
    get_singing_preset_by_id, get_singing_presets, singing_presets, ENGLISH_SINGING_PRESETS,
    JAPANESE_SINGING_PRESETS, MANDARIN_SINGING_PRESETS, SINGING_PRESETS, SINGING_PRESET_GROUPS,
};
pub use types::{
    CompileSingingMeta, CompileSingingResult, MandarinSingingToneMode, NoteGroundTruth,
    NotePitchInput, SingOptions, SingResult, SingToWavOptions, SingToWavResult,
    SingingGroundTruthExport, SingingLanguage, SingingNote, SingingNoteGroundTruthExport,
    SingingPresetCategory, SingingPresetGroup, SingingPresetItem, SingingScoreInput, SingingStyle,
    VibratoConfig, VibratoConfigPatch, VibratoOverride, VocalScore,
};
pub use klatt_types::{SingingGroundTruth, SingingNoteGroundTruth};

/// Default maximum singing synthesis duration in seconds (automatically extended up to 900s
/// when `compiled.plan.duration` exceeds 600s).
pub const MAX_SING_DURATION_SEC: f64 = 600.0;

/// Synthesize a singing score or DSL string into floating-point mono PCM (`24000 Hz` default),
/// formant/F0 curves, `SynthesisPlan`, and `SingingGroundTruth`.
pub fn sing(
    score_input: &SingingScoreInput,
    options: Option<&SingOptions>,
) -> Result<SingResult, String> {
    let compiled = compile_singing(score_input, options)?;
    let auto_max_dur = MAX_SING_DURATION_SEC
        .max(compiled.plan.duration + 1.0)
        .min(900.0);
    let synth_opts: SynthesizePlanOptions = match options {
        Some(opts) => opts.to_synthesize_plan_options(auto_max_dur),
        None => SynthesizePlanOptions {
            sample_rate: Some(24000),
            max_duration_sec: Some(auto_max_dur),
            is_singing: Some(true),
            ..Default::default()
        },
    };
    let rendered = synthesize_from_plan(&compiled.plan, Some(&synth_opts));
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
