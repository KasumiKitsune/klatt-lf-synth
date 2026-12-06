//! `klatt-ipa` — Universal Tonal IPA & X-SAMPA Direct Phonetics Frontend for `klatt-lf-synth`.
//!
//! Zero-third-party-dependency implementation providing:
//! - X-SAMPA to Unicode IPA conversion (`xsampa_to_ipa`), selective NFD + homoglyph normalization,
//!   SSP + MOP syllabification (`parse_ipa_sequence`), and `is_universal_ipa_string` routing.
//! - 36-vowel & 74-consonant acoustic maps (`resolve_ipa_vowel_target`, `resolve_ipa_consonant_spec`)
//!   with Fant speaker scaling, 4-way laryngeal VOT, and 12 diacritic operators.
//! - Causal 2nd-order critically damped qTA tonal prosody (`chao_level_to_semitones`,
//!   `build_ipa_prosody_plan`) with Route 3 subglottal breath-group arches.
//! - Continuous Klatt-LF trajectory & gapless Praat GroundTruth compilation (`compile_ipa_utterance`,
//!   `compile_ipa_from_tokens`) and curated pedagogical presets (`ipa_presets`).

pub mod acoustic_map;
pub mod acoustic_tables;
pub mod compiler;
pub mod presets;
pub mod prosody;
pub mod tokenizer;
mod tokenizer_tables;
pub mod types;
mod unicode_tables;

#[cfg(test)]
mod tests;

pub use klatt_types::{
    resolve_voice_profile, ConsonantDescriptor, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, PhoneticsVoice, StopClosureInterval, SynthesisKnot, SynthesisPlan,
    TargetGuide, TargetGuideSegment, VoiceGender, VowelFormantShift,
};

pub use acoustic_map::{
    blend_ipa_formants, is_known_ipa_vowel_base, lookup_ipa_consonant_female,
    lookup_ipa_vowel_female, resolve_ipa_consonant_spec, resolve_ipa_consonant_spec_for_voice,
    resolve_ipa_vowel_target, resolve_ipa_vowel_target_for_voice, resolve_syllabic_sonorant_target,
};
pub use acoustic_tables::{
    StaticConsonantEntry, StaticVowelEntry, IPA_CONSONANT_TABLE_FEMALE, IPA_VOWEL_TABLE_FEMALE,
};
pub use compiler::{
    compile_ipa_from_tokens, compile_ipa_utterance, try_compile_ipa_from_tokens,
    try_compile_ipa_utterance,
};
pub use presets::{ipa_presets, IPA_PRESETS};
pub use prosody::{build_ipa_prosody_plan, chao_level_to_semitones};
pub use tokenizer::{
    is_universal_ipa_string, normalize_ipa_string, parse_ipa_sequence, try_parse_ipa_sequence,
    xsampa_to_ipa,
};
pub use types::*;
