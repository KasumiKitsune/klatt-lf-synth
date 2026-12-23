//! `klatt-core` — Unified Multilingual Phonetics, Code-Switching Coarticulation,
//! Physical Singing Voice Synthesis, and One-Call Speech/WAV Facade for `klatt-lf-synth`.

pub mod code_switch;
pub mod detect;
pub mod presets;
pub mod types;

pub use klatt_dsp::*;
pub use klatt_types::*;

pub use klatt_english as english;
pub use klatt_korean as korean;
pub use klatt_ipa as ipa;
pub use klatt_japanese as japanese;
pub use klatt_mandarin as mandarin;
pub use klatt_singing as singing;

// Convenience frontend & IPA re-exports expected by top-level Rust / Python / WASM consumers
pub use klatt_english::{
    compile_english_structured, compile_english_utterance, parse_arpabet_string,
    parse_arpabet_tokens, parse_english_sequence, try_compile_english_structured,
    try_compile_english_utterance, CompileEnglishMeta, CompileEnglishResult,
    EnglishCompileOverrides, EnglishPresetGroup, EnglishPresetItem, EnglishStructuredInput,
    ParsedEnglishToken, ENGLISH_PRESETS,
};
pub use klatt_ipa::{
    build_ipa_prosody_plan, compile_ipa_from_tokens, compile_ipa_utterance,
    is_universal_ipa_string, normalize_ipa_string, parse_ipa_sequence, try_compile_ipa_from_tokens,
    try_compile_ipa_utterance, try_parse_ipa_sequence, xsampa_to_ipa, CompileIpaMeta,
    CompileIpaResult, ConcaveCircumflexMode, IpaBoundaryKind, IpaCompileOverrides,
    IpaConsonantAcousticSpec, IpaFormantQuad, IpaInputFormat, IpaParseOptions, IpaPhonationMode,
    IpaPresetGroup, IpaPresetItem, IpaProsodyOptions, IpaProsodyPlan, IpaProsodySample,
    IpaSandhiMode, IpaScheduledItem, IpaSegmentCategory, IpaSegmentModifiers,
    IpaSyllableProsodySpan, IpaVowelAcousticTarget, NormalizedToneSpec, ParsedIpaPauseToken,
    ParsedIpaSegment, ParsedIpaSyllableToken, ParsedIpaToken, ToneDiacriticMode, ToneNumberMode,
    DEFAULT_IPA_MODIFIERS, IPA_CONSONANT_TABLE_FEMALE, IPA_PRESETS, IPA_VOWEL_TABLE_FEMALE,
};
pub use klatt_korean::{
    compile_korean_utterance, korean_presets, try_compile_korean_utterance,
    CompileKoreanMeta, CompileKoreanResult, KoreanCompileOverrides, KoreanPauseToken,
    KoreanPresetGroup, KoreanPresetItem, KoreanSyllableToken, ParsedKoreanToken, KOREAN_PRESETS,
};
pub use klatt_japanese::{
    clear_japanese_dict, clear_japanese_lexicon, compile_japanese_utterance, has_japanese_dict,
    has_japanese_lexicon, is_jpreprocess_enabled, load_japanese_dict_bytes, load_japanese_dict_dir,
    pack_japanese_dict_dir, parse_japanese_sequence, register_japanese_lexicon,
    register_japanese_lexicon_entry, register_japanese_lexicon_map, try_compile_japanese_utterance,
    try_parse_japanese_sequence, CompileJapaneseMeta, CompileJapaneseResult,
    JapaneseCompileOverrides, JapaneseLexiconEntry, JapaneseLexiconResult, JapanesePauseToken,
    JapanesePresetGroup, JapanesePresetItem, JapaneseSyllableToken, ParsedJapaneseToken,
    JAPANESE_PRESETS,
};
pub use klatt_mandarin::{
    compile_mandarin_utterance, convert_arabic_number_to_mandarin, format_marked_pinyin,
    hanzi_to_pinyin, parse_pinyin_sequence, try_compile_mandarin_utterance, CompileMandarinMeta,
    CompileMandarinResult, MandarinCompileOverrides, MandarinPresetGroup, MandarinPresetItem,
    ParsedPinyinToken, PinyinTokenKind, MANDARIN_PRESETS,
};

// Full physical singing voice synthesis (`klatt-singing`) direct forwarding & re-exports
pub use klatt_singing::{
    cents_to_hz, compile_singing, compile_singing_score, detect_singing_language,
    eval_automation_lane, get_singing_preset_by_id, get_singing_presets, hz_to_midi,
    import_midi_vocal, midi_to_cents, midi_to_hz, parse_pitch_str_to_midi, parse_pitch_to_midi,
    parse_singing_dsl, preview_japanese_singing_moras, sing, sing_auto_double_track,
    sing_ensemble, sing_to_wav, singing_presets, AutoDoubleTrackOptions, AutomationInterp,
    AutomationLane, AutomationPoint, ChoirPart, CompileSingingMeta, CompileSingingResult,
    EnsembleOptions, ExternalPitchCurve, HumanizeConfig, JapaneseLyricMoraPreview,
    MandarinSingingToneMode, MidiImportOptions, MidiOverlapPolicy, NoteGroundTruth, NotePitchInput,
    PitchOrnament, PitchOverrideMode, SingOptions, SingResult, SingToWavOptions, SingToWavResult,
    SingingLanguage, SingingNote, SingingPresetCategory, SingingPresetGroup, SingingPresetItem,
    SingingScoreInput, SingingStyle, StereoSingResult, TempoCurve, TempoEvent, TempoMapResolver,
    VibratoConfig, VibratoConfigPatch, VibratoOverride, VocalAutomation, VocalScore,
    CANTONESE_SINGING_PRESETS, ENGLISH_SINGING_PRESETS, JAPANESE_SINGING_PRESETS,
    KOREAN_SINGING_PRESETS,
    MANDARIN_SINGING_PRESETS, MAX_SING_DURATION_SEC, SINGING_PRESETS, SINGING_PRESET_GROUPS,
};

pub use code_switch::{
    compile_multilingual_utterance, segment_code_switched_utterance,
    should_segment_as_mixed_string,
};
pub use detect::{detect_language, normalize_language_code, normalize_language_code_opt};
pub use presets::{
    extract_preset_display_sub, extract_preset_input, get_language_presets, LanguagePresetPack,
    NormalizedPresetGroup, PresetLikeObject,
};
pub use types::{
    CodeSwitchSpan, CompileMultilingualMeta, CompileMultilingualResult,
    MultilingualCompileOverrides, MultilingualToken, PhoneticsLanguage, SynthesizeIpaOptions,
    SynthesizeIpaResult, SynthesizeIpaToWavOptions, SynthesizeIpaToWavResult, SynthesizeOptions,
    SynthesizeResult, SynthesizeToWavOptions, SynthesizeToWavResult, ALL_PHONETICS_LANGUAGES,
    MAX_SPEECH_DURATION_SEC, SUPPORTED_LANGUAGES,
};

/// Compile and synthesize speech from Mandarin Hanzi/Pinyin, Japanese Kana/Romaji/Kanji,
/// American English text/ARPAbet, universal tonal IPA/X-SAMPA, or inline code-switched text.
///
/// Defaults to `lang: "auto"` script/phonetic detection when `options.lang` is `None`.
pub fn synthesize(
    input: &str,
    options: Option<&SynthesizeOptions>,
) -> Result<SynthesizeResult, String> {
    let default_opts = SynthesizeOptions::default();
    let opts = options.unwrap_or(&default_opts);

    let adapted = adapt_voice_print_compile_overrides(
        opts.voice,
        opts.f0_scale,
        opts.vt_scale,
        opts.voice_print.as_ref(),
        opts.voice_slice.as_ref(),
    );

    let mut compile_overrides = opts.to_compile_overrides();
    if compile_overrides
        .lang
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        compile_overrides.lang = Some("auto".to_string());
    }
    if let Some(v) = adapted.voice {
        compile_overrides.voice = Some(v);
    }
    if let Some(f0s) = adapted.f0_scale {
        compile_overrides.f0_scale = Some(f0s);
    }
    if let Some(vts) = adapted.vt_scale {
        compile_overrides.vt_scale = Some(vts);
    }

    let compiled = compile_multilingual_utterance(input, Some(&compile_overrides))?;

    let mut plan_opts = opts.to_plan_options();
    if let Some(vp) = adapted.resolved_voice_print {
        plan_opts.voice_print = Some(VoicePrintSetting::Custom(vp));
        plan_opts.voice_slice = None;
    }

    let rendered = synthesize_from_plan(&compiled.plan, Some(&plan_opts));

    Ok(SynthesizeResult {
        pcm: rendered.pcm,
        sample_rate: rendered.sample_rate,
        duration: rendered.duration,
        curves: rendered.curves,
        plan: compiled.plan,
        ground_truth: compiled.ground_truth,
        tokens: compiled.tokens,
        meta: compiled.meta,
    })
}

/// Synonym alias for [`synthesize`].
#[inline]
pub fn speak(
    input: &str,
    options: Option<&SynthesizeOptions>,
) -> Result<SynthesizeResult, String> {
    synthesize(input, options)
}

/// Compile, synthesize, and serialize paired RIFF WAVE audio bytes + Praat `.TextGrid`
/// + `.tsv` alignment labels in a single synchronous call.
pub fn synthesize_to_wav(
    input: &str,
    options: Option<&SynthesizeToWavOptions>,
) -> Result<SynthesizeToWavResult, String> {
    let default_opts = SynthesizeToWavOptions::default();
    let opts = options.unwrap_or(&default_opts);
    let synth_opts = opts.to_synthesize_options();
    let result = synthesize(input, Some(&synth_opts))?;

    let wav_opts = opts.to_wav_encode_options(result.sample_rate);
    let wav = encode_wav(&result.pcm, wav_opts)?;
    let tg_opts = opts.text_grid_options.clone().unwrap_or_default();
    let tsv_opts = opts.tsv_options.clone().unwrap_or_default();
    let text_grid = ground_truth_to_textgrid(&result.ground_truth, tg_opts);
    let tsv = ground_truth_to_tsv(&result.ground_truth, tsv_opts);

    Ok(SynthesizeToWavResult {
        pcm: result.pcm,
        sample_rate: result.sample_rate,
        duration: result.duration,
        curves: result.curves,
        plan: result.plan,
        ground_truth: result.ground_truth,
        tokens: result.tokens,
        meta: result.meta,
        wav,
        text_grid,
        tsv,
    })
}

/// Synonym alias for [`synthesize_to_wav`].
#[inline]
pub fn speak_to_wav(
    input: &str,
    options: Option<&SynthesizeToWavOptions>,
) -> Result<SynthesizeToWavResult, String> {
    synthesize_to_wav(input, options)
}

/// Compile and synthesize speech directly from universal tonal IPA or ASCII X-SAMPA input.
pub fn synthesize_ipa(
    input: &str,
    options: Option<&SynthesizeIpaOptions>,
) -> Result<SynthesizeIpaResult, String> {
    let default_opts = SynthesizeIpaOptions::default();
    let opts = options.unwrap_or(&default_opts);

    let adapted = adapt_voice_print_compile_overrides(
        opts.voice,
        None,
        opts.vt_scale,
        opts.voice_print.as_ref(),
        opts.voice_slice.as_ref(),
    );

    let mut compile_opts = opts.to_ipa_overrides();
    if let Some(v) = adapted.voice {
        compile_opts.voice = Some(v);
    }
    if opts.f0.is_none() {
        if let Some(ref vp) = adapted.resolved_voice_print {
            if adapted.f0_scale.is_some() && vp.f0_median_hz.is_finite() && vp.f0_median_hz > 40.0 {
                compile_opts.f0 = Some(vp.f0_median_hz);
            }
        }
    }
    if let Some(vts) = adapted.vt_scale {
        compile_opts.vt_scale = Some(vts);
    }

    let compiled = try_compile_ipa_utterance(input, Some(&compile_opts))?;

    let mut plan_opts = opts.to_plan_options();
    if let Some(vp) = adapted.resolved_voice_print {
        plan_opts.voice_print = Some(VoicePrintSetting::Custom(vp));
        plan_opts.voice_slice = None;
    }

    let rendered = synthesize_from_plan(&compiled.plan, Some(&plan_opts));

    Ok(SynthesizeIpaResult {
        pcm: rendered.pcm,
        sample_rate: rendered.sample_rate,
        duration: rendered.duration,
        curves: rendered.curves,
        plan: compiled.plan,
        ground_truth: compiled.ground_truth,
        tokens: compiled.tokens,
        meta: compiled.meta,
    })
}

/// Compile, synthesize, and serialize paired RIFF WAVE bytes + Praat `.TextGrid`
/// + `.tsv` alignment labels directly from universal tonal IPA or ASCII X-SAMPA input.
pub fn synthesize_ipa_to_wav(
    input: &str,
    options: Option<&SynthesizeIpaToWavOptions>,
) -> Result<SynthesizeIpaToWavResult, String> {
    let default_opts = SynthesizeIpaToWavOptions::default();
    let opts = options.unwrap_or(&default_opts);
    let synth_opts = opts.to_synthesize_ipa_options();
    let result = synthesize_ipa(input, Some(&synth_opts))?;

    let wav_opts = opts.to_wav_encode_options(result.sample_rate);
    let wav = encode_wav(&result.pcm, wav_opts)?;
    let tg_opts = opts.text_grid_options.clone().unwrap_or_default();
    let tsv_opts = opts.tsv_options.clone().unwrap_or_default();
    let text_grid = ground_truth_to_textgrid(&result.ground_truth, tg_opts);
    let tsv = ground_truth_to_tsv(&result.ground_truth, tsv_opts);

    Ok(SynthesizeIpaToWavResult {
        pcm: result.pcm,
        sample_rate: result.sample_rate,
        duration: result.duration,
        curves: result.curves,
        plan: result.plan,
        ground_truth: result.ground_truth,
        tokens: result.tokens,
        meta: result.meta,
        wav,
        text_grid,
        tsv,
    })
}
