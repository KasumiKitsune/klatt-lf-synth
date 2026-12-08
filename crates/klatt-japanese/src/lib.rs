//! `klatt-japanese` — Japanese Phonetics Frontend for `klatt-lf-synth`.

pub mod acoustic_tables;
pub mod analyzer;
pub mod compiler;
pub mod lexicon;
pub(crate) mod lexicon_tables;
pub mod parser;
pub mod presets;
pub mod types;

pub use acoustic_tables::{
    japanese_consonant_spec_female, japanese_vowel_formant, japanese_vowel_formant_by_gender,
    japanese_vowel_formant_male, select_consonant_spec_key, select_vowel_key,
    CONSONANT_SPECS_FEMALE_ENTRIES, FEMALE_VOWEL_FORMANTS, MALE_VOWEL_FORMANTS,
};
pub use analyzer::{
    clear_japanese_dict, has_japanese_dict, is_jpreprocess_enabled, load_japanese_dict_bytes,
    load_japanese_dict_dir, pack_japanese_dict_dir,
};
pub use compiler::{
    compile_japanese_utterance, compile_utterance, try_compile_japanese_utterance,
};
pub use lexicon::{
    check_no_unsupported_kanji, clear_japanese_lexicon, contains_japanese_kanji, count_kana_moras,
    expand_known_connected_phrases, format_japanese_lexicon_result, get_japanese_lexicon,
    has_japanese_lexicon, is_accent_char, is_explicit_accent_marker, is_japanese_kanji,
    katakana_to_hiragana_preserve_choon, lookup_extended_kana_digraph,
    lookup_extended_kana_monograph, lookup_fallback_stem_accent, lookup_kana_digraph,
    lookup_kana_monograph, lookup_tokyo_accent_lexicon, preprocess_kanji_and_splits,
    register_japanese_lexicon, register_japanese_lexicon_entry, register_japanese_lexicon_map,
    resolve_bunsetsu_stem_and_particle, resolve_extended_bunsetsu,
    resolve_surface_chunk_to_sub_words, BunsetsuResolution, EncliticParticleSpec,
    JapaneseLexiconResolver, KanaTuple, RomajiTuple, TokyoAccentLexiconEntry,
    BUILTIN_HIGH_FREQ_KANJI_FALLBACK, COMBINED_KANJI_FALLBACK_SORTED, ENCLITIC_PARTICLES_SORTED,
    EXTENDED_ROMAJI_CV_TABLE, KANJI_PHRASE_REPLACEMENTS, ROMAJI_CV_TABLE,
    TOKYO_ACCENT_LEXICON_ENTRIES,
};
pub use parser::{
    annotate_phrase_prosody_and_devoicing, int_to_japanese_kana, is_japanese_pause_token,
    is_japanese_syllable_token, is_voiceless_obstruent, normalize_decomposed_vu,
    parse_japanese_sequence, parse_word_to_moras, resolve_moraic_nasal_allophone,
    try_parse_japanese_sequence, VOICELESS_OBSTRUENTS,
};
pub use presets::{japanese_presets, JAPANESE_PRESETS};
pub use types::{
    CompileJapaneseMeta, CompileJapaneseResult, FormantQuad, JapaneseCompileOverrides,
    JapaneseConsonantSpec, JapaneseConsonantType, JapaneseLexiconEntry, JapaneseLexiconResult,
    JapanesePauseToken, JapanesePitchLabel, JapanesePresetGroup, JapanesePresetItem,
    JapaneseSyllableToken, JapaneseUnitType, MoraicNasalAllophone, ParsedJapaneseToken,
};

#[cfg(test)]
mod tests;
