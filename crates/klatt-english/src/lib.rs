//! `klatt-english` — General American English Phonetics & Prosody Frontend for `klatt-lf-synth`.
//!
//! Zero external crate dependencies beyond `std`, `klatt-types`, `serde`, and `serde_json`.

pub mod acoustic_tables;
pub mod compact_dict;
pub mod compiler;
pub mod lexicon;
pub mod lexicon_data;
pub mod parser;
pub mod presets;
pub mod prosody;
pub mod types;

pub use acoustic_tables::{
    clamp_f64, db_to_lin, english_consonant_spec, english_vowel_def, english_vowel_formant,
    english_vowel_formant_for_gender, ENGLISH_CONSONANT_SPECS, ENGLISH_VOWEL_DEFS,
    ENGLISH_VOWEL_FORMANTS_FEMALE, ENGLISH_VOWEL_FORMANTS_MALE,
};
pub use compact_dict::embedded_lexicon_stats;
#[cfg(feature = "en-cmudict-full")]
pub use compact_dict::{clear_runtime_cmudict, load_cmudict_file, load_cmudict_str};
pub use compiler::{
    compile_english_structured, compile_english_utterance, compile_from_parsed_tokens,
    resolve_coda_spec_key, resolve_onset_spec_key, try_compile_english_structured,
    try_compile_english_utterance,
};
pub use lexicon::{
    clear_english_g2p, english_number_to_arpabet, fallback_english_word_to_arpabet,
    has_english_g2p, is_arpabet_consonant, is_arpabet_vowel, is_known_english_word,
    lookup_english_lexicon, lookup_english_lexicon_owned, register_english_g2p,
    resolve_external_english_g2p, EnglishG2PResolver,
};
pub use lexicon_data::{
    ARPABET_CONSONANTS, ARPABET_VOWELS, CLAUSE_FINAL_ENCLITIC_PRONOUNS,
    CONNECTED_LEXICAL_REDUCTIONS, ENGLISH_LETTER_NAMES, ENGLISH_LEXICON, FUNCTION_WEAK_FORMS,
    IRREGULAR_CONTRACTIONS, KNOWN_ACRONYMS, PRONOUNCEABLE_ACRONYMS,
};
pub use parser::{
    format_phone_ipa, format_phone_ipa_positional, has_ipa_special, is_aspirated_onset_stop,
    is_aspirated_onset_stop_ext, is_ipa_special_char, is_valid_english_onset,
    is_valid_english_onset_strs, parse_arpabet_string, parse_arpabet_tokens,
    parse_english_sequence, parse_english_structured, parse_ipa_word, syllabify_word_phones,
    PhoneItem,
};
pub use presets::{english_presets, ENGLISH_PRESETS};
pub use prosody::{
    annotate_english_prosody, eval_english_pitch_contour, eval_english_subglottal_arch,
};
pub use types::{
    CompileEnglishMeta, CompileEnglishResult, EnglishCompileOverrides, EnglishConsonantKind,
    EnglishConsonantSpec, EnglishG2PResult, EnglishPitchSample, EnglishPresetGroup,
    EnglishPresetItem, EnglishStructuredInput, EnglishSubglottalSample, EnglishVowelDef,
    EnglishVowelSegmentWeight, FormantQuad, ParsedEnglishToken,
};

#[cfg(test)]
mod tests {
    use super::*;
    use klatt_types::{GroundTruth, PhoneticsVoice, SynthesisKnot, VoiceGender, SUPPORTED_VOICES};

    fn interp_knot_field<F: Fn(&SynthesisKnot) -> f64>(
        knots: &[SynthesisKnot],
        t: f64,
        getter: F,
    ) -> f64 {
        if knots.is_empty() {
            return 0.0;
        }
        if t <= knots[0].t {
            return getter(&knots[0]);
        }
        for w in knots.windows(2) {
            let a = &w[0];
            let b = &w[1];
            if t >= a.t && t <= b.t {
                let span = (b.t - a.t).max(1e-9);
                let u = (t - a.t) / span;
                return getter(a) + (getter(b) - getter(a)) * u;
            }
        }
        getter(knots.last().unwrap())
    }

    fn assert_strict_ground_truth(gt: &GroundTruth, plan_dur: f64, label: &str) {
        assert!(
            (gt.duration - plan_dur).abs() < 1e-9,
            "{label}: duration mismatch"
        );
        assert!(gt.duration > 0.15, "{label}: duration too short");

        assert!(!gt.syllables.is_empty(), "{label}: empty syllables");
        assert!(
            gt.syllables[0].xmin.abs() < 1e-6,
            "{label}: syllables[0].xmin != 0"
        );
        assert!(
            (gt.syllables.last().unwrap().xmax - gt.duration).abs() < 1e-6,
            "{label}: syllables end != duration"
        );
        for i in 0..gt.syllables.len() {
            let s = &gt.syllables[i];
            assert!(
                s.xmax > s.xmin,
                "{label}: syllable {i} non-monotonic ({}..{})",
                s.xmin,
                s.xmax
            );
            if i > 0 {
                assert!(
                    (s.xmin - gt.syllables[i - 1].xmax).abs() < 1e-6,
                    "{label}: syllable gap at {i}"
                );
            }
        }

        assert!(!gt.phones.is_empty(), "{label}: empty phones");
        assert!(
            gt.phones[0].xmin.abs() < 1e-6,
            "{label}: phones[0].xmin != 0"
        );
        assert!(
            (gt.phones.last().unwrap().xmax - gt.duration).abs() < 1e-6,
            "{label}: phones end != duration"
        );
        for i in 0..gt.phones.len() {
            let p = &gt.phones[i];
            assert!(p.xmax > p.xmin, "{label}: phone {i} non-monotonic");
            if i > 0 {
                assert!(
                    (p.xmin - gt.phones[i - 1].xmax).abs() < 1e-6,
                    "{label}: phone gap at {i}"
                );
                assert!(
                    !(p.role == "silence" && gt.phones[i - 1].role == "silence"),
                    "{label}: unmerged adjacent silence at {i}"
                );
            }
        }

        for w in gt.events.windows(2) {
            assert!(
                w[1].t >= w[0].t,
                "{label}: events out of chronological order"
            );
        }

        let audible_labels: Vec<&str> = gt
            .phones
            .iter()
            .filter(|p| p.role != "silence")
            .map(|p| p.text.as_str())
            .collect();
        let guide_labels: Vec<&str> = gt
            .target_guide
            .segments
            .iter()
            .map(|s| s.label.as_str())
            .collect();
        assert_eq!(
            guide_labels, audible_labels,
            "{label}: target_guide.segments mismatch"
        );

        let mut interior_bounds: Vec<f64> = Vec::new();
        for i in 0..gt.phones.len().saturating_sub(1) {
            let t = gt.phones[i].xmax;
            if t > 0.002
                && t < gt.duration - 0.002
                && interior_bounds
                    .last()
                    .map(|&prev| t - prev > 0.001)
                    .unwrap_or(true)
            {
                interior_bounds.push(t);
            }
        }
        assert_eq!(
            gt.target_guide.boundary_count,
            interior_bounds.len(),
            "{label}: boundary_count mismatch"
        );
    }

    #[test]
    fn test_lexicon_completeness_morphology_and_oov_g2p() {
        assert_eq!(ENGLISH_LEXICON.len(), 1249);
        assert_eq!(lookup_english_lexicon("hello"), Some("HH EH0 L OW1"));
        assert_eq!(lookup_english_lexicon("Hello"), Some("HH EH0 L OW1"));
        assert_eq!(lookup_english_lexicon("water"), Some("W AO1 DX AXR0"));
        assert_eq!(lookup_english_lexicon("butter"), Some("B AH1 DX AXR0"));
        assert_eq!(lookup_english_lexicon("nonexistent_word_xyz"), None);

        let required_words = [
            "people",
            "water",
            "little",
            "better",
            "city",
            "nature",
            "future",
            "question",
            "language",
            "science",
            "beautiful",
            "comfortable",
            "system",
            "problem",
            "different",
            "important",
            "family",
            "music",
            "idea",
            "really",
            "actually",
            "usually",
            "rhythm",
            "choir",
            "colonel",
        ];
        for w in required_words {
            assert!(
                lookup_english_lexicon(w).is_some(),
                "Missing {w} in ENGLISH_LEXICON"
            );
            let res = compile_english_utterance(w, None);
            assert_strict_ground_truth(&res.ground_truth, res.plan.duration, w);
        }

        for flap_word in ["water", "butter", "better", "little", "city"] {
            let comp = compile_english_utterance(
                flap_word,
                Some(&EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Male),
                    ..Default::default()
                }),
            );
            assert!(
                comp.ground_truth
                    .phones
                    .iter()
                    .any(|p| p.role == "tap" && p.text == "ɾ"),
                "Expected alveolar flap [ɾ] in {flap_word}"
            );
        }

        let word_arpa = |w: &str| -> String {
            parse_english_sequence(w)
                .into_iter()
                .filter(|t| t.is_syllable())
                .map(|t| t.arpabet)
                .collect::<Vec<_>>()
                .join(" ")
        };

        assert!(word_arpa("capture").contains("CH AXR0"));
        assert!(word_arpa("composure").contains("ZH AXR0"));
        assert_eq!(parse_english_sequence("spacious")[0].arpabet, "S P EY1");
        assert_eq!(parse_english_sequence("ambitious")[1].stress, 1);
        assert_eq!(parse_english_sequence("thigh")[0].arpabet, "TH AY1");
        assert!(
            matches!(
                parse_english_sequence("chalk")[0].arpabet.as_str(),
                "CH AA1 K" | "CH AO1 K"
            ),
            "chalk should resolve to CH AA1 K or CH AO1 K"
        );
        assert!(word_arpa("magic").contains("JH"));
        assert!(word_arpa("bigger").contains("G AXR0"));
        assert!(word_arpa("biggest").contains("G AX0 S T"));
        assert!(word_arpa("nicer").starts_with("N AY1"));
        assert!(word_arpa("happier").starts_with("HH AE1 P IY0"));
        assert_eq!(parse_english_sequence("scene")[0].arpabet, "S IY1 N");
        assert_eq!(parse_english_sequence("3")[0].arpabet, "TH R IY1");
        assert_eq!(word_arpa("25"), "T W EH1 N T IY0 F AY1 V");
        assert_eq!(word_arpa("wished"), "W IH1 SH T");
        assert!(
            matches!(
                word_arpa("oranges").as_str(),
                "AO1 R AX0 N JH AX0 Z" | "AO1 R AX0 N JH IH0 Z"
            ),
            "oranges arpabet mismatch: {}",
            word_arpa("oranges")
        );
        assert_eq!(word_arpa("lilies"), "L IH1 L IY0 Z");
        assert_eq!(word_arpa("truly"), "T R UW1 L IY0");
        assert_eq!(word_arpa("amazing"), "AX0 M EY1 Z IH0 NG");

        for oov in ["fable", "riddle", "maple", "plunge"] {
            let toks = parse_english_sequence(oov);
            assert!(
                !toks.iter().any(|t| t.nucleus == "EH"),
                "{oov} must not read silent-e as EH"
            );
        }
        let rot = parse_english_sequence("rotation");
        assert_eq!(rot[rot.len() - 2].stress, 1);
    }

    #[test]
    fn test_acoustic_tables_and_presets_integrity() {
        assert_eq!(
            english_vowel_formant("IY"),
            Some([286.0, 2860.0, 3510.0, 4230.0])
        );
        assert_eq!(
            english_vowel_formant_for_gender(VoiceGender::Male, "IY"),
            Some([256.0, 2385.0, 3110.0, 3710.0])
        );
        assert!(english_vowel_formant("AY_raise").is_some());
        assert!(english_vowel_formant("AW_raise").is_some());
        assert!(english_vowel_formant("NONEXISTENT").is_none());

        let ay_def = english_vowel_def("AY").expect("AY vowel def");
        assert_eq!(ay_def.ipa, "aɪ");
        assert!(ay_def.diphthong);
        assert!(ay_def.tense);

        let er_def = english_vowel_def("ER").expect("ER vowel def");
        assert_eq!(er_def.ipa, "ɜ˞");
        assert!(er_def.rhotic);

        let dx_spec = english_consonant_spec("DX").expect("DX spec");
        assert_eq!(dx_spec.kind, EnglishConsonantKind::Tap);
        assert_eq!(dx_spec.ipa, "ɾ");

        let l_clear = english_consonant_spec("L_CLEAR").expect("L_CLEAR");
        let l_dark = english_consonant_spec("L_DARK").expect("L_DARK");
        assert_eq!(l_clear.ipa, "l");
        assert_eq!(l_dark.ipa, "ɫ");

        let presets = english_presets();
        assert_eq!(presets.len(), 6);
        for grp in presets {
            assert!(!grp.group.is_empty());
            assert!(grp.items.len() >= 3);
            for item in grp.items {
                let src = item.ipa.unwrap_or(item.text);
                let comp = compile_english_utterance(src, None);
                assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, item.id);
            }
        }
    }

    #[test]
    fn test_ipa_and_arpabet_passthrough_and_pluggable_g2p() {
        clear_english_g2p();

        let ipa_pair = compile_english_utterance("/ˈʃiːp / ˈʃɪp/", None);
        assert_strict_ground_truth(
            &ipa_pair.ground_truth,
            ipa_pair.plan.duration,
            "ipa:sheep-ship",
        );
        let audible_ipa: Vec<&str> = ipa_pair
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role != "silence")
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(audible_ipa, vec!["ʃ", "iː", "p", "ʃ", "ɪ", "p"]);

        let multi_syl_ipa: Vec<String> = parse_english_sequence("/fəˈnɛtɪks/")
            .into_iter()
            .map(|t| t.arpabet)
            .collect();
        assert_eq!(multi_syl_ipa, vec!["F AX0", "N EH1", "T IH0 K S"]);

        let hello_arpa = parse_arpabet_string("HH AH0 L OW1", Some("hello"));
        assert_eq!(hello_arpa.len(), 2);
        assert_eq!(hello_arpa[0].arpabet, "HH AX0");
        assert_eq!(hello_arpa[1].arpabet, "L OW1");
        assert_eq!(hello_arpa[0].syllable_text, "hello");
        assert_eq!(hello_arpa[1].syllable_text, "hello(2)");

        let seq_hello_arpa = parse_english_sequence("HH AH0 L OW1");
        assert_eq!(
            seq_hello_arpa
                .iter()
                .map(|t| t.arpabet.as_str())
                .collect::<Vec<_>>(),
            vec!["HH AX0", "L OW1"]
        );

        let arpa_seq = compile_english_utterance(
            "SH IY1 P / W AO1 DX AXR0",
            Some(&EnglishCompileOverrides {
                voice: Some(PhoneticsVoice::Male),
                ..Default::default()
            }),
        );
        assert_strict_ground_truth(
            &arpa_seq.ground_truth,
            arpa_seq.plan.duration,
            "arpa:sheep-water",
        );
        let audible_arpa: Vec<&str> = arpa_seq
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role != "silence")
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(audible_arpa, vec!["ʃ", "iː", "p", "w", "ɔː", "ɾ", "ɚ"]);

        register_english_g2p(|w| match w {
            "klatt" => Some(EnglishG2PResult::Tokens(vec![
                "K".into(),
                "L".into(),
                "AE1".into(),
                "T".into(),
            ])),
            "US" => Some(EnglishG2PResult::Text("Y UW1 EH1 S".into())),
            _ => None,
        });
        assert!(has_english_g2p());
        let mixed = parse_english_sequence("US Klatt");
        assert_eq!(
            mixed.iter().map(|t| t.arpabet.as_str()).collect::<Vec<_>>(),
            vec!["Y UW1", "EH1 S", "K L AE1 T"]
        );
        clear_english_g2p();
        assert!(!has_english_g2p());
    }

    #[test]
    fn test_arpabet_span_validation_and_alphanumeric_english_clauses() {
        clear_english_g2p();

        // English sentences containing alphanumeric tokens that end in 0/1/2 must parse as English
        // and compile cleanly without panicking or dropping clauses.
        for (label, sentence) in [
            ("co2", "Check CO2 levels"),
            ("ec2", "We use EC2 today"),
            ("gpt2", "GPT2 generates text"),
            ("sha1", "Verify the SHA1 hash"),
            ("ps2", "Classic PS2 games"),
            ("rc1", "Deploy rc1 tonight"),
        ] {
            let tokens = parse_english_sequence(sentence);
            let syl_count = tokens.iter().filter(|t| t.is_syllable()).count();
            assert!(
                syl_count >= 3,
                "expected English syllables for `{sentence}`, got {tokens:?}"
            );
            let comp = compile_english_utterance(sentence, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, label);
        }

        // Multi-clause sentence: trailing clause with alphanumeric token must not be dropped.
        let multi = parse_english_sequence("Hello, we use EC2 today.");
        let multi_words: Vec<&str> = multi
            .iter()
            .filter(|t| t.is_syllable() && t.word_initial)
            .map(|t| t.word.as_str())
            .collect();
        assert!(
            multi_words.iter().any(|w| w.eq_ignore_ascii_case("hello")),
            "expected first clause word in {multi_words:?}"
        );
        assert!(
            multi_words.iter().any(|w| w.eq_ignore_ascii_case("today")),
            "expected trailing clause word in {multi_words:?}"
        );

        // Sentence with both alphanumeric token and incidental ARPAbet-like word ("ER")
        // must parse all English words rather than only synthesizing "ER".
        let co2_or_er = parse_english_sequence("Check CO2 or ER");
        let co2_or_er_words: Vec<&str> = co2_or_er
            .iter()
            .filter(|t| t.is_syllable() && t.word_initial)
            .map(|t| t.word.as_str())
            .collect();
        assert!(
            co2_or_er_words
                .iter()
                .any(|w| w.eq_ignore_ascii_case("check")),
            "expected `Check` to be parsed as English in {co2_or_er_words:?}"
        );

        // Mixed/partial ARPAbet spans must parse as English, not ARPAbet.
        let mixed_run = parse_english_sequence("Run AA1 now");
        let mixed_words: Vec<&str> = mixed_run
            .iter()
            .filter(|t| t.is_syllable() && t.word_initial)
            .map(|t| t.word.as_str())
            .collect();
        assert!(
            mixed_words.iter().any(|w| w.eq_ignore_ascii_case("run"))
                && mixed_words.iter().any(|w| w.eq_ignore_ascii_case("now")),
            "expected mixed clause `Run AA1 now` to parse as English, got {mixed_words:?}"
        );

        // Consonant-plus-digit tokens like K1 or S2 must not be classified as ARPAbet.
        let cons_digit = parse_english_sequence("K1 S2");
        assert!(
            cons_digit.iter().all(|t| !t.word.is_empty()),
            "expected consonant-plus-digit tokens to parse as English, got {cons_digit:?}"
        );
        let cons_digit_comp = compile_english_utterance("K1 S2", None);
        assert_strict_ground_truth(
            &cons_digit_comp.ground_truth,
            cons_digit_comp.plan.duration,
            "k1-s2",
        );

        // Lowercase stressed vowel must not be classified as ARPAbet.
        let lower_arpa = parse_english_sequence("aa1");
        assert!(
            lower_arpa
                .iter()
                .any(|t| t.is_syllable() && !t.word.is_empty()),
            "expected lowercase `aa1` to parse as English, got {lower_arpa:?}"
        );

        // Pure ARPAbet spans must still pass through as ARPAbet:
        // 1. Stressed multi-phone span
        let pure_stressed: Vec<String> = parse_english_sequence("HH AH0 L OW1")
            .into_iter()
            .map(|t| t.arpabet)
            .collect();
        assert_eq!(pure_stressed, vec!["HH AX0", "L OW1"]);

        // 2. Slash-separated stressed ARPAbet span
        let slash_arpa: Vec<String> = parse_english_sequence("SH IY1 P / W AO1 DX AXR0")
            .into_iter()
            .filter(|t| t.is_syllable())
            .map(|t| t.arpabet)
            .collect();
        assert_eq!(slash_arpa, vec!["SH IY1 P", "W AO1", "DX AXR0"]);

        // 3. Unstressed multi-phone ARPAbet span
        let pure_unstressed: Vec<String> = parse_english_sequence("HH AH L OW")
            .into_iter()
            .map(|t| t.arpabet)
            .collect();
        assert_eq!(pure_unstressed, vec!["HH AH1", "L OW1"]);

        // 4. Standalone uppercase stressed vowel
        let standalone_vowel = parse_english_sequence("AA1");
        assert_eq!(standalone_vowel.len(), 1);
        assert_eq!(standalone_vowel[0].arpabet, "AA1");
        assert_eq!(standalone_vowel[0].word, "");
    }

    #[test]
    fn test_spy_vs_pie_aspiration_and_phone_ipa_formatting() {
        assert!(is_aspirated_onset_stop(&["P".to_string()], 0, 1));
        assert!(is_aspirated_onset_stop(&["T".to_string()], 0, 1));
        assert!(is_aspirated_onset_stop(&["K".to_string()], 0, 1));
        assert!(!is_aspirated_onset_stop(
            &["S".to_string(), "P".to_string()],
            1,
            1
        ));
        assert!(!is_aspirated_onset_stop(
            &["S".to_string(), "T".to_string()],
            1,
            1
        ));
        assert!(!is_aspirated_onset_stop(
            &["S".to_string(), "K".to_string()],
            1,
            1
        ));

        assert_eq!(format_phone_ipa("P", None), "pʰ");
        assert_eq!(format_phone_ipa("P", Some("onset")), "pʰ");
        assert_eq!(format_phone_ipa("P", Some("stop_release")), "p");
        assert_eq!(format_phone_ipa("P", Some("coda")), "p");
        assert_eq!(format_phone_ipa("P", Some("coda_stop_unreleased")), "p̚");
        assert_eq!(format_phone_ipa("T", Some("coda_stop_unreleased")), "t̚");
        assert_eq!(format_phone_ipa("K", Some("coda_stop_unreleased")), "k̚");
        assert_eq!(format_phone_ipa("L", Some("onset")), "l");
        assert_eq!(format_phone_ipa("L", Some("coda")), "ɫ");
        assert_eq!(format_phone_ipa("DX", Some("tap")), "ɾ");

        let pie_spy_buy = compile_english_utterance(
            "pie / spy / buy",
            Some(&EnglishCompileOverrides {
                voice: Some(PhoneticsVoice::Male),
                ..Default::default()
            }),
        );
        assert_strict_ground_truth(
            &pie_spy_buy.ground_truth,
            pie_spy_buy.plan.duration,
            "pie-spy-buy",
        );

        let p_asp = pie_spy_buy
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "pʰ" && p.role == "aspiration")
            .expect("aspirated [pʰ] in pie");
        let p_unasp = pie_spy_buy
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "p" && p.role == "stop_release")
            .expect("de-aspirated [p] in spy");
        let b_voiced = pie_spy_buy
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "b" && p.role == "voiced_stop")
            .expect("voiced [b] in buy");
        assert!(b_voiced.xmax > b_voiced.xmin);

        let vot_asp = p_asp.xmax - p_asp.xmin;
        let vot_unasp = p_unasp.xmax - p_unasp.xmin;
        assert!(vot_asp > 0.055);
        assert!(vot_unasp < 0.025);
        assert!(vot_asp > vot_unasp * 2.8);

        let tie_stay_key_sky = parse_english_sequence("tie / stay / key / sky");
        let ipas: Vec<&str> = tie_stay_key_sky
            .iter()
            .filter(|t| t.is_syllable())
            .map(|t| t.ipa.as_str())
            .collect();
        assert_eq!(ipas, vec!["ˈtʰaɪ", "ˈsteɪ", "ˈkʰiː", "ˈskaɪ"]);
    }

    #[test]
    fn test_coda_unreleased_stops_vs_phrase_final_release_and_palatalization() {
        for (word, expected_unrel) in [("apt", "p̚"), ("act", "k̚"), ("kept", "p̚"), ("football", "t̚")]
        {
            let comp = compile_english_utterance(word, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, word);
            let unrel = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "coda_stop_unreleased")
                .unwrap_or_else(|| panic!("{word}: missing coda_stop_unreleased phone"));
            assert_eq!(unrel.text, expected_unrel);
            assert!(unrel.text.ends_with('\u{031A}'));

            let mid_t = 0.5 * (unrel.xmin + unrel.xmax);
            assert_eq!(
                interp_knot_field(&comp.plan.knots, mid_t, |k| k.av.unwrap_or(0.0)),
                0.0
            );
            assert_eq!(
                interp_knot_field(&comp.plan.knots, mid_t, |k| k.ah.unwrap_or(0.0)),
                0.0
            );
        }

        for word in ["light", "meet", "sheep", "milk"] {
            let comp = compile_english_utterance(word, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, word);
            let rel = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "coda_stop_release")
                .unwrap_or_else(|| panic!("{word}: expected phrase-final coda_stop_release"));
            assert!(!rel.text.ends_with('\u{031A}'));
            assert!((rel.xmax - rel.xmin) * 1000.0 >= 42.0);
        }

        let meet_you = compile_english_utterance("nice to meet you", None);
        assert_strict_ground_truth(&meet_you.ground_truth, meet_you.plan.duration, "meet-you");
        let t_meet = meet_you
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "coda_stop_release" && p.text == "t");
        assert!(t_meet.is_some());

        let would_you = compile_english_utterance("would you", None);
        assert_strict_ground_truth(
            &would_you.ground_truth,
            would_you.plan.duration,
            "would-you",
        );
        assert!(would_you
            .plan
            .consonants
            .iter()
            .any(|c| c.kind.as_deref() == Some("affricate")));

        let heat = compile_english_utterance("/ˈhiːt/", None);
        let who = compile_english_utterance("/ˈhuː/", None);
        let house = compile_english_utterance("house", None);
        let h_heat = heat
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "h")
            .unwrap();
        let h_who = who
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "h")
            .unwrap();
        let h_house = house
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "h")
            .unwrap();

        let f2_heat = interp_knot_field(&heat.plan.knots, 0.5 * (h_heat.xmin + h_heat.xmax), |k| {
            k.f2.unwrap()
        });
        let f2_who = interp_knot_field(&who.plan.knots, 0.5 * (h_who.xmin + h_who.xmax), |k| {
            k.f2.unwrap()
        });
        let f1_house = interp_knot_field(
            &house.plan.knots,
            0.5 * (h_house.xmin + h_house.xmax),
            |k| k.f1.unwrap(),
        );
        let f1_heat = interp_knot_field(&heat.plan.knots, 0.5 * (h_heat.xmin + h_heat.xmax), |k| {
            k.f1.unwrap()
        });
        assert!(f2_heat - f2_who > 1200.0);
        assert!(f1_house - f1_heat > 360.0);

        let beat_bead = compile_english_utterance("beat / bead", None);
        let bb_vowels: Vec<_> = beat_bead
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "vowel")
            .collect();
        assert_eq!(bb_vowels.len(), 2);
        let beat_dur = bb_vowels[0].xmax - bb_vowels[0].xmin;
        let bead_dur = bb_vowels[1].xmax - bb_vowels[1].xmin;
        assert!(bead_dur > beat_dur * 1.35);

        let light_spy = compile_english_utterance("light / spy", None);
        let ay_vowels: Vec<_> = light_spy
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "vowel" && p.text == "aɪ")
            .collect();
        let f1_light = interp_knot_field(
            &light_spy.plan.knots,
            ay_vowels[0].xmin + 0.20 * (ay_vowels[0].xmax - ay_vowels[0].xmin),
            |k| k.f1.unwrap(),
        );
        let f1_spy = interp_knot_field(
            &light_spy.plan.knots,
            ay_vowels[1].xmin + 0.20 * (ay_vowels[1].xmax - ay_vowels[1].xmin),
            |k| k.f1.unwrap(),
        );
        assert!(f1_spy - f1_light > 65.0);
    }

    #[test]
    fn test_prosody_tobi_function_word_reduction_and_breath_group_arch() {
        assert_eq!(parse_english_sequence("to")[0].arpabet, "T UW1");
        assert_eq!(parse_english_sequence("the")[0].arpabet, "DH IY1");
        let to_forms: Vec<String> = parse_english_sequence("to go to apple to university to hour")
            .into_iter()
            .filter(|t| t.word == "to")
            .map(|t| t.arpabet)
            .collect();
        assert_eq!(to_forms, vec!["T AX0", "T UW0", "T AX0", "T UW0"]);

        let the_forms: Vec<String> =
            parse_english_sequence("the book the apple the university the hour")
                .into_iter()
                .filter(|t| t.word == "the")
                .map(|t| t.arpabet)
                .collect();
        assert_eq!(the_forms, vec!["DH AX0", "DH IY0", "DH AX0", "DH IY0"]);

        let mut hello_toks = parse_english_sequence("Hello world, nice to meet you.");
        annotate_english_prosody(&mut hello_toks);
        let syls: Vec<&ParsedEnglishToken> =
            hello_toks.iter().filter(|t| t.is_syllable()).collect();
        assert_eq!(syls.len(), 7);

        let he_mid = eval_english_pitch_contour(syls[0], 0.5, None).st;
        assert!((-1.2..=-0.25).contains(&he_mid));

        let lo_start = eval_english_pitch_contour(syls[1], 0.0, Some(he_mid)).st;
        let lo_peak = eval_english_pitch_contour(syls[1], 0.38, Some(he_mid)).st;
        let lo_end = eval_english_pitch_contour(syls[1], 1.0, Some(he_mid)).st;
        assert!(lo_peak > lo_start + 0.8 && lo_peak > lo_end + 0.6);

        let world_dip = eval_english_pitch_contour(syls[2], 0.56, Some(lo_end)).st;
        let world_comma_end = eval_english_pitch_contour(syls[2], 0.92, Some(lo_end)).st;
        assert!(world_comma_end > world_dip + 0.6 && world_comma_end > 0.2);

        assert!(syls[5].is_nuclear);
        assert!(syls[6].is_post_nuclear);
        let you_end = eval_english_pitch_contour(syls[6], 0.90, Some(-0.5));
        assert!(you_end.st < -2.2);
        assert!(
            (0.08..=0.18).contains(&you_end.creak),
            "Expected L-L% phrase-final declarative creak in 0.08..=0.18, got {}",
            you_end.creak
        );

        let yn_comp = compile_english_utterance("Are you ready?", None);
        assert!(yn_comp
            .tokens
            .iter()
            .filter(|t| t.is_syllable())
            .all(|t| t.in_question_phrase));
        let wh_comp = compile_english_utterance("Where are you going?", None);
        assert!(wh_comp
            .tokens
            .iter()
            .filter(|t| t.is_syllable())
            .all(|t| !t.in_question_phrase && t.is_wh_question));

        let mut short_toks = parse_english_sequence("hold on now");
        annotate_english_prosody(&mut short_toks);
        assert_eq!(
            eval_english_subglottal_arch(&short_toks[0], 0.5).gain_mul,
            1.0
        );

        let sentence = "Calm morning light shines across the clear blue water.";
        let en_res = compile_english_utterance(
            sentence,
            Some(&EnglishCompileOverrides {
                voice: Some(PhoneticsVoice::Female),
                seed: Some(20261205),
                ..Default::default()
            }),
        );
        assert_strict_ground_truth(&en_res.ground_truth, en_res.plan.duration, "route3-en");

        let syl_toks: Vec<&ParsedEnglishToken> =
            en_res.tokens.iter().filter(|t| t.is_syllable()).collect();
        let calm_subg = eval_english_subglottal_arch(syl_toks[0], 0.4);
        let light_subg = eval_english_subglottal_arch(syl_toks[3], 0.4);
        let across_subg = eval_english_subglottal_arch(syl_toks[6], 0.4);
        let water_tail_subg = eval_english_subglottal_arch(syl_toks[syl_toks.len() - 1], 0.85);

        assert!(light_subg.gain_mul > calm_subg.gain_mul);
        assert!(20.0 * (light_subg.gain_mul / water_tail_subg.gain_mul).log10() >= 1.6);
        assert!(across_subg.gain_mul < 0.88 && across_subg.dur_mul < 0.85);

        for voice in SUPPORTED_VOICES {
            let comp = compile_english_utterance(
                "Hello world, nice to meet you. Think about this.",
                Some(&EnglishCompileOverrides {
                    voice: Some(voice),
                    ..Default::default()
                }),
            );
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, voice.as_str());
            let active_syls: Vec<_> = comp
                .ground_truth
                .syllables
                .iter()
                .filter(|s| !s.text.is_empty())
                .collect();
            let mut st1_durs = Vec::new();
            let mut st0_durs = Vec::new();
            let mut st1_avs = Vec::new();
            let mut st0_avs = Vec::new();

            for p in comp
                .ground_truth
                .phones
                .iter()
                .filter(|p| p.role == "vowel")
            {
                let mid = 0.5 * (p.xmin + p.xmax);
                if let Some(enc) = active_syls
                    .iter()
                    .find(|s| mid >= s.xmin - 1e-4 && mid <= s.xmax + 1e-4)
                {
                    let dur = p.xmax - p.xmin;
                    let av_mid = interp_knot_field(&comp.plan.knots, mid, |k| k.av.unwrap_or(0.0));
                    if enc.stress == Some(1) {
                        st1_durs.push(dur);
                        st1_avs.push(av_mid);
                    } else if enc.stress == Some(0) {
                        st0_durs.push(dur);
                        st0_avs.push(av_mid);
                    }
                }
            }
            let mean_st1_dur = st1_durs.iter().sum::<f64>() / (st1_durs.len() as f64);
            let mean_st0_dur = st0_durs.iter().sum::<f64>() / (st0_durs.len() as f64);
            let mean_st1_av = st1_avs.iter().sum::<f64>() / (st1_avs.len() as f64);
            let mean_st0_av = st0_avs.iter().sum::<f64>() / (st0_avs.len() as f64);
            assert!(mean_st1_dur / mean_st0_dur >= 2.8);
            assert!(mean_st1_av > mean_st0_av * 1.45);
        }
    }

    #[test]
    fn test_cross_word_liaison_flapping_and_diagnostic_probes() {
        let cio = compile_english_utterance("check it out", None);
        assert_strict_ground_truth(&cio.ground_truth, cio.plan.duration, "check-it-out");
        let flap_idx = cio
            .ground_truth
            .phones
            .iter()
            .position(|p| p.text == "ɾ" && p.role == "tap")
            .expect("Expected cross-word alveolar tap [ɾ] in 'check it out'");
        assert_eq!(cio.ground_truth.phones[flap_idx - 1].text, "ɪ");
        assert_eq!(cio.ground_truth.phones[flap_idx + 1].text, "aʊ");

        let paused = compile_english_utterance("check it, out", None);
        assert!(!paused.ground_truth.phones.iter().any(|p| p.text == "ɾ"));

        let en1 =
            "We were away a year ago, watching the yellow lilies glow in the warm rural valley.";
        let en2 = "Thirty-three brave scientists strictly analyzed the sixth strange phenomenon's complex texts.";
        let en3 = "It's truly amazing how photography and photographic memory can record every tiny detail without noisy distortion.";
        for (id, probe) in [("EN1", en1), ("EN2", en2), ("EN3", en3)] {
            let res = compile_english_utterance(probe, None);
            assert_strict_ground_truth(&res.ground_truth, res.plan.duration, id);
        }

        let en3_rec: String = parse_english_sequence(en3)
            .into_iter()
            .filter(|t| t.is_syllable() && t.word.eq_ignore_ascii_case("record"))
            .map(|t| t.arpabet)
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(en3_rec, "R IH0 K AO1 R D");

        let noun_rec: String = parse_english_sequence("Play the record now.")
            .into_iter()
            .filter(|t| t.is_syllable() && t.word.eq_ignore_ascii_case("record"))
            .map(|t| t.arpabet)
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(noun_rec, "R EH1 K AXR0 D");

        let cpp = compile_english_utterance("C++ TTS engine 100% pass", None);
        assert_strict_ground_truth(&cpp.ground_truth, cpp.plan.duration, "cpp-tts");
        let syl_texts: Vec<&str> = cpp
            .ground_truth
            .syllables
            .iter()
            .filter(|s| !s.text.is_empty())
            .map(|s| s.text.as_str())
            .collect();
        assert!(syl_texts.contains(&"C"));
        assert_eq!(syl_texts.iter().filter(|&&t| t == "plus").count(), 2);
    }

    #[test]
    #[should_panic(expected = "无法解析英语输入")]
    fn test_unparseable_input_panics_cleanly() {
        let _ = compile_english_utterance("???", None);
    }

    #[test]
    fn test_exact_ts_golden_parity_speed_and_pause_prepositioning() {
        let cases: &[(&str, EnglishCompileOverrides)] = &[
            (
                "Hello world, nice to meet you.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
            ),
            (
                "Are you ready? Where are you going?",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Male),
                    ..Default::default()
                },
            ),
            (
                "pie / spy / buy / apt / act / kept / football",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
            ),
            (
                "/ˈʃiːp / ˈʃɪp / ˈpuːɫ / ˈpʊɫ/",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::MaleDeep),
                    ..Default::default()
                },
            ),
            (
                "SH IY1 P / W AO1 DX AXR0",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::FemaleBright),
                    ..Default::default()
                },
            ),
            (
                "Calm morning light shines across the clear blue water.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    seed: Some(20261205),
                    ..Default::default()
                },
            ),
            (
                "Show me the bright light right away, please.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    speed: Some(2.5),
                    ..Default::default()
                },
            ),
            (
                "check it out / hold on / far away / in a moment",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Male),
                    ..Default::default()
                },
            ),
            (
                "We were away a year ago, watching the yellow lilies glow in the warm rural valley.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
            ),
            (
                "Thirty-three brave scientists strictly analyzed the sixth strange phenomenon's complex texts.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::MaleBright),
                    ..Default::default()
                },
            ),
            (
                "It's truly amazing how photography and photographic memory can record every tiny detail without noisy distortion.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::FemaleWarm),
                    ..Default::default()
                },
            ),
        ];

        for (txt, ov) in cases {
            let res = compile_english_utterance(txt, Some(ov));
            let res2 = compile_english_utterance(txt, Some(ov));
            assert_strict_ground_truth(&res.ground_truth, res.plan.duration, txt);
            assert_eq!(
                res.plan.seed, res2.plan.seed,
                "{txt}: non-deterministic seed"
            );
            assert!(
                (res.plan.duration - res2.plan.duration).abs() < 1e-12,
                "{txt}: non-deterministic duration"
            );
            assert_eq!(res.plan.knots.len(), res2.plan.knots.len());

            let json_str = serde_json::to_string(&res).expect("serialize CompileEnglishResult");
            let roundtrip: CompileEnglishResult =
                serde_json::from_str(&json_str).expect("deserialize CompileEnglishResult");
            assert!((roundtrip.plan.duration - res.plan.duration).abs() < 1e-12);
        }

        // Speed monotonicity check
        let slow = compile_english_utterance(
            "Show me the bright light right away, please.",
            Some(&EnglishCompileOverrides {
                speed: Some(0.8),
                ..Default::default()
            }),
        );
        let fast = compile_english_utterance(
            "Show me the bright light right away, please.",
            Some(&EnglishCompileOverrides {
                speed: Some(2.0),
                ..Default::default()
            }),
        );
        assert!(slow.plan.duration > fast.plan.duration * 1.8);

        for probe in [
            "Hello. Many people agree.",
            "Wait. Really?",
            "Stop, never give up.",
            "Listen. Where are you going?",
        ] {
            let res = compile_english_utterance(probe, None);
            let syls = &res.ground_truth.syllables;
            let p_idx = syls
                .iter()
                .enumerate()
                .position(|(i, s)| {
                    i > 0 && i + 1 < syls.len() && s.text.is_empty() && s.xmax - s.xmin >= 0.10
                })
                .expect("expected medial pause");
            let pause = &syls[p_idx];
            let next_syl = &syls[p_idx + 1];

            let f0_pre25 =
                interp_knot_field(&res.plan.knots, pause.xmax - 0.025, |k| k.f0.unwrap());
            let f0_onset =
                interp_knot_field(&res.plan.knots, next_syl.xmin + 0.005, |k| k.f0.unwrap());
            let av_pre12 =
                interp_knot_field(&res.plan.knots, pause.xmax - 0.012, |k| k.av.unwrap());
            assert_eq!(av_pre12, 0.0);
            let diff_cents = (1200.0 * (f0_onset / f0_pre25).log2()).abs();
            assert!(
                diff_cents <= 25.0,
                "{probe}: expected |dF0| <= 25c, got {diff_cents:.2}c"
            );
        }
    }

    #[test]
    fn test_p0_text_normalization_numbers_currency_time_contractions_acronyms() {
        let arpa_of = |s: &str| -> String {
            parse_english_sequence(s)
                .into_iter()
                .filter(|t| t.is_syllable())
                .map(|t| t.arpabet)
                .collect::<Vec<_>>()
                .join(" ")
        };

        // Decimals, percents, negatives, currency, time, ordinals, years, large numbers
        assert!(arpa_of("3.14").contains("TH R IY1 P OY1 N T W AH1 N F AO1 R"));
        assert!(arpa_of("98.6%").contains("P OY1 N T S IH1 K S P AXR0 S EH1 N T"));
        assert_eq!(arpa_of("3:30"), "TH R IY1 TH ER1 T IY0");
        assert!(arpa_of("3:05").contains("TH R IY1 OW1 F AY1 V"));
        assert!(arpa_of("3:00").contains("TH R IY1 AX0 K L AA1 K"));
        assert!(arpa_of("$50").contains("F IH1 F T IY0 D AA1 L AXR0 Z"));
        assert!(arpa_of("$12.50").contains("T W EH1 L V D AA1 L AXR0 Z"));
        assert!(arpa_of("$12.50").contains("F IH1 F T IY0 S EH1 N T S"));
        assert!(arpa_of("-5").contains("M AY1 N AX0 S F AY1 V"));
        assert_eq!(arpa_of("1st"), "F ER1 S T");
        assert_eq!(arpa_of("2nd"), "S EH1 K AX0 N D");
        assert_eq!(arpa_of("3rd"), "TH ER1 D");
        assert_eq!(arpa_of("21st"), "T W EH1 N T IY0 F ER1 S T");
        assert!(arpa_of("1999").starts_with("N AY0 N T IY1 N N AY1 N T IY0 N AY1 N"));
        assert!(arpa_of("2026").starts_with("T W EH1 N T IY0 T W EH1 N T IY0 S IH1 K S"));
        assert!(arpa_of("10000").contains("T EH1 N TH AW1 Z AX0 N D"));
        assert!(arpa_of("10,000").contains("T EH1 N TH AW1 Z AX0 N D"));

        for text in [
            "Pi is 3.14 and temp is 98.6%.",
            "Meet at 3:30 with $50 or -$5.",
            "In 1999 and 2026, the 1st, 2nd, and 3rd place won 10,000 dollars.",
        ] {
            let comp = compile_english_utterance(text, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, text);
        }

        // Contractions (irregular + productive + curly apostrophe)
        assert_eq!(arpa_of("they'd"), "DH EY1 D");
        assert_eq!(arpa_of("we've"), "W IY1 V");
        assert_eq!(arpa_of("we’ve"), "W IY1 V");
        assert_eq!(arpa_of("won't"), "W OW1 N T");
        assert_eq!(arpa_of("shouldn't"), "SH UH1 D AX0 N T");
        assert_eq!(arpa_of("couldn't"), "K UH1 D AX0 N T");
        assert!(arpa_of("Bob'll").ends_with("AX0 L"));
        assert!(arpa_of("could've").ends_with("AX0 V"));

        // Acronyms: alphanumeric, pronounceable, final-letter primary stress
        let api_toks = parse_english_sequence("API");
        assert_eq!(api_toks.len(), 3);
        assert_eq!(api_toks[0].stress, 2);
        assert_eq!(api_toks[1].stress, 2);
        assert_eq!(api_toks[2].stress, 1);

        let f0_arpa = arpa_of("f0");
        assert!(
            f0_arpa.contains("EH2 F") && f0_arpa.contains("Z IH1 R OW0"),
            "f0: {f0_arpa}"
        );
        let g2p_arpa = arpa_of("g2p");
        assert!(
            g2p_arpa.contains("JH IY2") && g2p_arpa.contains("T UW2") && g2p_arpa.contains("P IY1"),
            "g2p: {g2p_arpa}"
        );
        assert_eq!(arpa_of("RAM"), "R AE1 M");
        assert_eq!(arpa_of("ROM"), "R AA1 M");
        assert_eq!(arpa_of("JSON"), "JH EY1 S AA2 N");
        assert_eq!(arpa_of("YAML"), "Y AE1 M AX0 L");
        assert_eq!(arpa_of("OAUTH"), "OW1 AO2 TH");
    }

    #[test]
    fn test_p0_compound_guard_heteronyms_weak_forms_g2p_order_and_wh_questions() {
        let arpa_of = |s: &str| -> String {
            parse_english_sequence(s)
                .into_iter()
                .filter(|t| t.is_syllable())
                .map(|t| t.arpabet)
                .collect::<Vec<_>>()
                .join(" ")
        };

        // Anti-false-positive compound splitter: notice/target/manage/damage/parent/reduce
        assert!(
            !arpa_of("notice").contains("AY1 S"),
            "notice split as not+ice!"
        );
        assert!(
            !arpa_of("target").contains("G EH2 T"),
            "target split as tar+get!"
        );
        assert!(
            !arpa_of("manage").contains("EY2 JH"),
            "manage split as man+age!"
        );
        assert!(
            !arpa_of("damage").contains("EY2 JH"),
            "damage split as dam+age!"
        );
        assert!(
            arpa_of("parent").starts_with("P EH1 R"),
            "parent: {}",
            arpa_of("parent")
        );
        assert!(
            !arpa_of("reduce").starts_with("R EH1 D"),
            "reduce split as red+uce!"
        );
        // Genuine compounds still work
        assert!(arpa_of("sunlight").contains("S AH1 N L AY"));

        // Weak forms: demonstrative vs complementizer `that`, `and` before cons vs vowel, no over-reduction on this/some/on
        let demo_that = parse_english_sequence("That book is good");
        assert_eq!(demo_that[0].arpabet, "DH AE1 T");
        let comp_that: Vec<_> = parse_english_sequence("I know that he came")
            .into_iter()
            .filter(|t| t.word.eq_ignore_ascii_case("that"))
            .collect();
        assert_eq!(comp_that[0].arpabet, "DH AX0 T");

        let and_cons: Vec<_> = parse_english_sequence("black and white")
            .into_iter()
            .filter(|t| t.word.eq_ignore_ascii_case("and"))
            .collect();
        assert_eq!(and_cons[0].arpabet, "AX0 N");
        let and_vowel: Vec<_> = parse_english_sequence("black and orange")
            .into_iter()
            .filter(|t| t.word.eq_ignore_ascii_case("and"))
            .collect();
        assert_eq!(and_vowel[0].arpabet, "AX0 N D");

        // `this` / `some` / `on` keep full vowels in connected clauses
        let this_tok: Vec<_> = parse_english_sequence("see this book")
            .into_iter()
            .filter(|t| t.word.eq_ignore_ascii_case("this"))
            .collect();
        assert_eq!(this_tok[0].stress, 1);

        // Heteronyms + subject pronouns
        let word_in = |sent: &str, target: &str| -> String {
            parse_english_sequence(sent)
                .into_iter()
                .filter(|t| t.is_syllable() && t.word.eq_ignore_ascii_case(target))
                .map(|t| t.arpabet)
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(word_in("I will read the book", "read"), "R IY1 D");
        assert_eq!(word_in("He read the book yesterday", "read"), "R EH1 D");
        assert_eq!(word_in("We live here", "live"), "L IH1 V");
        assert_eq!(word_in("Watch the live concert", "live"), "L AY1 V");
        assert_eq!(word_in("We lead the team", "lead"), "L IY1 D");
        assert_eq!(word_in("The heavy lead pipe", "lead"), "L EH1 D");
        assert_eq!(word_in("The wind blows", "wind"), "W IH1 N D");
        assert_eq!(word_in("Please wind up the clock", "wind"), "W AY1 N D");
        assert_eq!(word_in("She is very close", "close"), "K L OW1 S");
        assert_eq!(word_in("Close the door", "close"), "K L OW1 Z");
        assert_eq!(word_in("We use tools", "use"), "Y UW1 Z");
        assert_eq!(word_in("It has good use", "use"), "Y UW1 S");
        assert_eq!(word_in("A single tear fell", "tear"), "T IH1 R");
        assert_eq!(word_in("Do not tear the page", "tear"), "T EH1 R");
        assert_eq!(word_in("Take a bow", "bow"), "B AW1");
        assert_eq!(word_in("A bow and arrow", "bow"), "B OW1");
        assert_eq!(word_in("Wait one minute", "minute"), "M IH1 N AX0 T");
        assert_eq!(word_in("In minute detail", "minute"), "M AY0 N UW1 T");
        assert_eq!(word_in("My house is big", "house"), "HH AW1 S");
        assert_eq!(word_in("They house the archive", "house"), "HH AW1 Z");
        assert_eq!(word_in("No good excuse", "excuse"), "IH0 K S K Y UW1 S");
        assert_eq!(word_in("Excuse me please", "excuse"), "IH0 K S K Y UW1 Z");
        assert_eq!(
            word_in("The content is great", "content"),
            "K AA1 N T EH2 N T"
        );
        assert_eq!(
            word_in("I am content with it", "content"),
            "K AX0 N T EH1 N T"
        );
        assert_eq!(
            word_in("Two separate rooms", "separate"),
            "S EH1 P AXR0 AX0 T"
        );
        assert_eq!(
            word_in("We separate the parts", "separate"),
            "S EH1 P AXR0 EY2 T"
        );
        assert_eq!(
            word_in("A rough estimate", "estimate"),
            "EH1 S T AX0 M AX0 T"
        );
        assert_eq!(
            word_in("We estimate the cost", "estimate"),
            "EH1 S T AX0 M EY2 T"
        );
        assert_eq!(
            word_in("A college graduate", "graduate"),
            "G R AE1 JH UW0 AX0 T"
        );
        assert_eq!(
            word_in("They graduate from school", "graduate"),
            "G R AE1 JH UW0 EY2 T"
        );
        assert_eq!(word_in("I record music", "record"), "R IH0 K AO1 R D");

        // External G2P ordering: weak forms & heteronyms still run when custom G2P is registered
        clear_english_g2p();
        register_english_g2p(|w| match w.to_ascii_lowercase().as_str() {
            "the" => Some(EnglishG2PResult::Text("DH IY1".into())),
            "record" => Some(EnglishG2PResult::Text("R EH1 K AXR0 D".into())),
            "klattword" => Some(EnglishG2PResult::Text("K L AE1 T W ER2 D".into())),
            _ => None,
        });
        let g2p_toks = parse_english_sequence("We record the klattword");
        let the_arpa: String = g2p_toks
            .iter()
            .filter(|t| t.word.eq_ignore_ascii_case("the"))
            .map(|t| t.arpabet.clone())
            .collect();
        let rec_arpa: String = g2p_toks
            .iter()
            .filter(|t| t.word.eq_ignore_ascii_case("record"))
            .map(|t| t.arpabet.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            the_arpa, "DH AX0",
            "weak form `the` must still apply with custom G2P"
        );
        assert_eq!(
            rec_arpa, "R IH0 K AO1 R D",
            "verb heteronym `record` must still apply"
        );
        assert!(g2p_toks.iter().any(|t| t.word == "klattword"));
        clear_english_g2p();

        // Wh-question detection with leading conjunctions/fillers
        for wh_q in [
            "And what do you think?",
            "So how does it work?",
            "But where are you going?",
            "In which city do you live?",
        ] {
            let toks = parse_english_sequence(wh_q);
            assert!(
                toks.iter()
                    .filter(|t| t.is_syllable())
                    .all(|t| t.is_wh_question && !t.in_question_phrase),
                "{wh_q}: expected Wh-question classification"
            );
        }
        for yn_q in ["And are you ready?", "Do you know what it is?"] {
            let toks = parse_english_sequence(yn_q);
            assert!(
                toks.iter()
                    .filter(|t| t.is_syllable())
                    .all(|t| t.in_question_phrase && !t.is_wh_question),
                "{yn_q}: expected Yes-No question classification"
            );
        }
    }

    #[test]
    fn test_p0_flapping_vt_scale_acoustics_and_span_prosody_context() {
        // 1. Expanded DX flapping: word-internal D, cross-word D, post-R T, N+T+V
        for phrase in [
            "ladder",
            "ready",
            "good idea",
            "made it",
            "party",
            "forty",
            "want it",
        ] {
            let comp = compile_english_utterance(phrase, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, phrase);
            let tap = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "tap" && p.text == "ɾ")
                .unwrap_or_else(|| panic!("Expected alveolar tap [ɾ] in '{phrase}'"));
            let tap_ms = (tap.xmax - tap.xmin) * 1000.0;
            assert!(
                (16.0..=32.0).contains(&tap_ms),
                "{phrase}: tap duration {tap_ms:.1}ms out of 16..32ms"
            );
            // Tap must NOT overlap a StopClosureInterval
            assert!(
                !comp
                    .plan
                    .stop_closures
                    .iter()
                    .any(|sc| sc.start < tap.xmax - 0.002 && sc.end > tap.xmin + 0.002),
                "{phrase}: tap must not write StopClosureInterval"
            );
        }

        // 2. plan.vt_scale divided by profile.high_formant_scale for non-base voices
        for voice in [
            PhoneticsVoice::FemaleBright,
            PhoneticsVoice::FemaleWarm,
            PhoneticsVoice::MaleDeep,
            PhoneticsVoice::MaleBright,
        ] {
            let profile = klatt_types::resolve_voice_profile(voice);
            let comp = compile_english_utterance(
                "Hello world.",
                Some(&EnglishCompileOverrides {
                    voice: Some(voice),
                    vt_scale: Some(1.0),
                    ..Default::default()
                }),
            );
            let expected = (1.0 / profile.high_formant_scale).clamp(0.76, 1.28);
            assert!(
                (comp.plan.vt_scale - expected).abs() < 1e-9,
                "{}: plan.vt_scale {} != expected {}",
                voice.as_str(),
                comp.plan.vt_scale,
                expected
            );
        }

        // 3. Acoustic refinements: /θ/ flat broadband dental, L_CLEAR front coarticulation, T+S smooth, big dog no burst, pre-fortis clipping
        let th_spec = english_consonant_spec("TH").unwrap();
        assert!(th_spec.soft_lp_hz.unwrap() >= 8500.0);
        assert!((0.045..=0.058).contains(&th_spec.fric_amp.unwrap()));
        assert_eq!(th_spec.jet_mix, Some(0.0));
        assert!(th_spec.bw.unwrap()[0] >= 2400.0);
        assert!(th_spec.locus_f.unwrap()[1] >= 1850.0);

        let leaf = compile_english_utterance("leaf", None);
        let law = compile_english_utterance("law", None);
        let l_leaf = leaf
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "l")
            .unwrap();
        let l_law = law
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "l")
            .unwrap();
        let f2_leaf = interp_knot_field(&leaf.plan.knots, 0.5 * (l_leaf.xmin + l_leaf.xmax), |k| {
            k.f2.unwrap()
        });
        let f2_law = interp_knot_field(&law.plan.knots, 0.5 * (l_law.xmin + l_law.xmax), |k| {
            k.f2.unwrap()
        });
        assert!(
            f2_leaf > f2_law + 180.0,
            "Expected brighter clear-L F2 before front vowel: leaf={f2_leaf:.0} vs law={f2_law:.0}"
        );

        let cats = compile_english_utterance("cats", None);
        assert!(cats
            .plan
            .stop_closures
            .iter()
            .any(|sc| sc.fade_out_ms == Some(2.0)));
        assert!(cats
            .plan
            .consonants
            .iter()
            .any(|c| c.kind.as_deref() == Some("fricative") && c.attack_ms.unwrap_or(99.0) <= 5.0));

        let big_dog = compile_english_utterance("big dog", None);
        let g_phone = big_dog
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "coda_voiced_stop" && p.text == "ɡ")
            .expect("coda g in big dog");
        assert!(
            !big_dog
                .plan
                .consonants
                .iter()
                .any(|c| c.kind.as_deref() == Some("burst")
                    && c.start >= g_phone.xmin - 0.002
                    && c.start <= g_phone.xmax + 0.002),
            "big dog: pre-consonantal coda /g/ should suppress burst"
        );

        let beat_bead = compile_english_utterance("beat / bead", None);
        let v_durs: Vec<f64> = beat_bead
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "vowel")
            .map(|p| p.xmax - p.xmin)
            .collect();
        let ratio = v_durs[1] / v_durs[0];
        assert!(
            (1.50..=1.85).contains(&ratio),
            "Expected AmE pre-fortis clipping ratio 1.50..1.85, got {ratio:.2}"
        );

        // 4. SpanProsodyContext: !is_clause_final suppresses L-L% drop, creak, and stretch
        let standalone = compile_english_utterance("Hello world", None);
        let medial = compile_english_utterance(
            "Hello world",
            Some(&EnglishCompileOverrides {
                prosody_context: Some(klatt_types::SpanProsodyContext {
                    is_clause_initial: false,
                    is_clause_final: false,
                    declination_offset_st: -1.0,
                    in_question: false,
                    is_wh_question: false,
                }),
                ..Default::default()
            }),
        );
        assert_strict_ground_truth(&medial.ground_truth, medial.plan.duration, "span-medial");
        assert!(
            medial.plan.duration < standalone.plan.duration,
            "Medial span should suppress phrase-final lengthening ({} vs {})",
            medial.plan.duration,
            standalone.plan.duration
        );
        let max_creak_standalone = standalone
            .plan
            .knots
            .iter()
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        let max_creak_medial = medial
            .plan
            .knots
            .iter()
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        assert!(
            max_creak_standalone >= 0.08,
            "Standalone declarative should have L-L% creak"
        );
        assert_eq!(
            max_creak_medial, 0.0,
            "Non-final code-switch span must have 0 creak"
        );
    }

    #[test]
    fn test_p1_compact_cmudict_and_improved_lts() {
        let (core_n, top_n, ext_n) = embedded_lexicon_stats();
        assert_eq!(core_n, 1249);
        assert!(
            top_n >= 24_000,
            "Expected >=24k top CMUdict entries, got {top_n}"
        );
        assert!(
            compact_dict::CMUDICT_TOP25K.byte_size() <= 250 * 1024,
            "Top-25k binary {} exceeds 250 KB budget",
            compact_dict::CMUDICT_TOP25K.byte_size()
        );

        // High-frequency words absent from old 1,249 lexicon are now direct hits
        for w in [
            "notice",
            "target",
            "manage",
            "damage",
            "parent",
            "reduce",
            "man",
            "sun",
            "song",
            "ring",
            "king",
            "python",
            "calendar",
            "algorithm",
        ] {
            assert!(is_known_english_word(w), "Expected {w} in embedded lexicon");
            assert!(
                lookup_english_lexicon(w).is_some(),
                "lookup_english_lexicon({w})"
            );
        }

        // Improved LTS rules on true OOV words
        let lts_plasticity = fallback_english_word_to_arpabet("zyloplasticity");
        assert!(
            lts_plasticity.ends_with("IH0 DX IY0"),
            "lts -ity: {lts_plasticity}"
        );
        let lts_logy = fallback_english_word_to_arpabet("zylophonology");
        assert!(lts_logy.ends_with("L AX0 JH IY0"), "lts -logy: {lts_logy}");
        let lts_ee = fallback_english_word_to_arpabet("klattrainee");
        assert!(lts_ee.ends_with("IY1"), "lts -ee: {lts_ee}");
        let lts_ps = fallback_english_word_to_arpabet("psyloklatt");
        assert!(lts_ps.starts_with("S "), "lts silent ps-: {lts_ps}");

        #[cfg(feature = "en-cmudict-full")]
        {
            assert!(
                ext_n >= 90_000,
                "Expected >=90k ext CMUdict entries, got {ext_n}"
            );
            // Rare CMUdict words present only in full extended dictionary
            assert!(!compact_dict::CMUDICT_TOP25K.contains("zydeco"));
            assert_eq!(lookup_english_lexicon("zydeco"), Some("Z AY1 D AX0 K OW2"));
            assert_eq!(
                lookup_english_lexicon("abalone"),
                Some("AE2 B AX0 L OW1 N IY0")
            );
            assert_eq!(
                lookup_english_lexicon("quixotic"),
                Some("K W IH0 K S AA1 T IH0 K")
            );

            // Runtime cmudict-fast loader test
            let loaded = load_cmudict_str("klattcustom K L AE1 T K AH2 S T AH0 M\n")
                .expect("load_cmudict_str");
            assert_eq!(loaded, 1);
            assert_eq!(
                lookup_english_lexicon_owned("klattcustom").as_deref(),
                Some("K L AE1 T K AH2 S T AX0 M")
            );
            clear_runtime_cmudict();
            assert!(lookup_english_lexicon_owned("klattcustom").is_none());
        }
        #[cfg(not(feature = "en-cmudict-full"))]
        {
            assert_eq!(ext_n, 0);
        }
    }

    #[test]
    fn test_audio_critic_p2_velar_g_number_boundaries_jh_clearly_nasals_and_final_stops() {
        // 1. /g/ velar pinch & compact burst (`target`, `get`, `good`, `again`) — never /b/-like rising F2!
        for word in ["get", "again"] {
            let comp = compile_english_utterance(word, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, word);
            let g_ph = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.text == "ɡ" && p.role == "voiced_stop")
                .unwrap_or_else(|| panic!("{word}: missing voiced_stop ɡ"));
            let v_ph = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "vowel" && p.xmin >= g_ph.xmax - 0.005)
                .unwrap_or_else(|| panic!("{word}: missing vowel after ɡ"));
            let g_f2 = interp_knot_field(&comp.plan.knots, g_ph.xmax - 0.003, |k| k.f2.unwrap());
            let g_f3 = interp_knot_field(&comp.plan.knots, g_ph.xmax - 0.003, |k| k.f3.unwrap());
            let v_f2 = interp_knot_field(&comp.plan.knots, 0.5 * (v_ph.xmin + v_ph.xmax), |k| {
                k.f2.unwrap()
            });
            assert!(
                g_f2 > v_f2 + 80.0,
                "{word}: front /g/ F2 ({g_f2:.0}) must exceed following vowel F2 ({v_f2:.0}) so F2 falls (velar, not labial /b/!)"
            );
            assert!(
                (g_f3 - g_f2) <= 420.0,
                "{word}: expected F2-F3 velar pinch <= 420 Hz, got {:.0} Hz",
                g_f3 - g_f2
            );
            assert!(
                comp.plan.consonants.iter().any(|c| {
                    c.kind.as_deref() == Some("burst")
                        && c.start >= g_ph.xmin
                        && c.start <= g_ph.xmax
                        && c.amp_rel.unwrap_or(0.0) >= 0.28
                }),
                "{word}: expected crisp velar burst on /g/"
            );
        }
        for word in ["target", "good"] {
            let comp = compile_english_utterance(word, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, word);
            let g_ph = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.text == "ɡ" && p.role == "voiced_stop")
                .unwrap_or_else(|| panic!("{word}: missing voiced_stop ɡ"));
            let g_f2 = interp_knot_field(&comp.plan.knots, g_ph.xmax - 0.003, |k| k.f2.unwrap());
            let g_f3 = interp_knot_field(&comp.plan.knots, g_ph.xmax - 0.003, |k| k.f3.unwrap());
            assert!(
                g_f2 >= 1200.0,
                "{word}: back/central /g/ F2 too low ({g_f2:.0})"
            );
            assert!(
                (g_f3 - g_f2) <= 680.0,
                "{word}: expected F2-F3 velar pinch <= 680 Hz, got {:.0} Hz",
                g_f3 - g_f2
            );
        }

        // 2. Cross-word /t/ + /w/ resyllabification bug (`3.14`, `Python 3.12`)
        for txt in ["3.14", "Python 3.12"] {
            let toks = parse_english_sequence(txt);
            assert!(
                !toks.iter().any(|t| t.onset == vec!["T", "W"]),
                "{txt}: must NEVER resyllabify point+one into 'poin-TWUN'!"
            );
            let pt = toks
                .iter()
                .find(|t| t.word == "point")
                .expect("point token");
            assert_eq!(pt.coda, vec!["N", "T"]);
            let one = toks.iter().find(|t| t.word == "one").expect("one token");
            assert_eq!(one.onset, vec!["W"]);
            assert!(one.word_initial);

            let comp = compile_english_utterance(txt, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, txt);
            assert!(
                comp.ground_truth
                    .phones
                    .iter()
                    .any(|p| p.role == "coda_stop_unreleased" && p.text == "t\u{031A}"),
                "{txt}: expected unreleased/glottalized coda /t/ on 'point' before 'one'"
            );
        }

        // 3. JH before IY (`g2p`) — firm closure + postalveolar burst, never alveolar /z/!
        let g2p_comp = compile_english_utterance(
            "g2p",
            Some(&EnglishCompileOverrides {
                voice: Some(PhoneticsVoice::Male),
                ..Default::default()
            }),
        );
        assert_strict_ground_truth(&g2p_comp.ground_truth, g2p_comp.plan.duration, "g2p");
        let jh_ph = g2p_comp
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "dʒ" && p.role == "voiced_affricate")
            .expect("voiced_affricate dʒ in g2p");
        assert!(
            g2p_comp.plan.consonants.iter().any(|c| {
                c.kind.as_deref() == Some("burst")
                    && c.start >= jh_ph.xmin
                    && c.start <= jh_ph.xmax
                    && c.peak1.unwrap_or(9999.0) <= 2650.0
                    && c.amp_rel.unwrap_or(0.0) >= 0.34
            }),
            "g2p: expected crisp postalveolar burst on dʒ"
        );

        // 4. `clearly` keeps high-front [ɪ̝ɹ], `Notice` sharp initial /n/, phrase-final /k, t/ audible release
        let clearly = compile_english_utterance("clearly", None);
        assert_strict_ground_truth(&clearly.ground_truth, clearly.plan.duration, "clearly");
        let ih_ph = clearly
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel" && p.text == "ɪ")
            .expect("IH in clearly");
        let ih_f1 = interp_knot_field(
            &clearly.plan.knots,
            ih_ph.xmin + 0.35 * (ih_ph.xmax - ih_ph.xmin),
            |k| k.f1.unwrap(),
        );
        let ih_f2 = interp_knot_field(
            &clearly.plan.knots,
            ih_ph.xmin + 0.35 * (ih_ph.xmax - ih_ph.xmin),
            |k| k.f2.unwrap(),
        );
        assert!(
            ih_f2 >= 2100.0 && ih_f1 <= 440.0,
            "clearly /ɪɹ/ lowered: F1={ih_f1:.0}, F2={ih_f2:.0}"
        );

        let notice = compile_english_utterance("Notice", None);
        let n_ph = notice
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "n" && p.role == "sonorant_initial")
            .expect("initial n in Notice");
        let n_knots: Vec<_> = notice
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= n_ph.xmin + 0.001 && k.t <= n_ph.xmax - 0.001)
            .collect();
        assert!(!n_knots.is_empty());
        assert!(n_knots.iter().any(|k| {
            k.nas_zero_direct == Some(true)
                && k.w_nas.unwrap_or(0.0) >= 0.90
                && k.av.unwrap_or(0.0) >= 0.80
                && k.bw1.unwrap_or(999.0) <= 130.0
        }));
        assert!(n_knots.iter().all(|k| k.f1.unwrap_or(999.0) <= 320.0));
        let w_nas_rel_0 = interp_knot_field(&notice.plan.knots, n_ph.xmax + 0.002, |k| {
            k.w_nas.unwrap_or(0.0)
        });
        let w_nas_rel_35 = interp_knot_field(&notice.plan.knots, n_ph.xmax + 0.035, |k| {
            k.w_nas.unwrap_or(0.0)
        });
        assert!(
            w_nas_rel_0 >= 0.35 && w_nas_rel_35 <= 0.08,
            "Notice post-release velic decay expected smooth 24-30ms taper: +2ms={w_nas_rel_0:.3}, +35ms={w_nas_rel_35:.3}"
        );

        for fin_word in ["think?", "right."] {
            let comp = compile_english_utterance(fin_word, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, fin_word);
            assert!(
                comp.plan.consonants.iter().any(|c| {
                    c.kind.as_deref() == Some("burst")
                        && c.burst_peak_mul.unwrap_or(1.0) >= 1.30
                        && c.amp_rel.unwrap_or(0.0) >= 0.40
                }),
                "{fin_word}: expected audible phrase-final stop release burst"
            );
        }
    }

    #[test]
    fn test_p2_phonetics_and_prosody_features() {
        // B.1 Earlier pre-R F3 anticipation (`car` vs `cot`)
        let car = compile_english_utterance("car", None);
        let cot = compile_english_utterance("cot", None);
        let car_v = car
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel")
            .unwrap();
        let cot_v = cot
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel")
            .unwrap();
        let car_f3_65 = interp_knot_field(
            &car.plan.knots,
            car_v.xmin + 0.65 * (car_v.xmax - car_v.xmin),
            |k| k.f3.unwrap(),
        );
        let cot_f3_65 = interp_knot_field(
            &cot.plan.knots,
            cot_v.xmin + 0.65 * (cot_v.xmax - cot_v.xmin),
            |k| k.f3.unwrap(),
        );
        assert!(
            car_f3_65 < cot_f3_65 - 250.0,
            "Expected earlier F3 rhotic dip in 'car' ({car_f3_65:.0}) vs 'cot' ({cot_f3_65:.0})"
        );

        // B.2 TR/DR affrication (`tree`, `drive`) & post-stop liquid devoicing (`play/pray/clean/cry` vs `spray`)
        let tree = compile_english_utterance("tree", None);
        let drive = compile_english_utterance("drive", None);
        assert_strict_ground_truth(&tree.ground_truth, tree.plan.duration, "tree");
        assert_strict_ground_truth(&drive.ground_truth, drive.plan.duration, "drive");
        assert!(tree.plan.consonants.iter().any(|c| {
            c.kind.as_deref() == Some("affricate") && c.peak1.unwrap_or(9999.0) <= 2800.0
        }));
        assert!(drive.plan.consonants.iter().any(|c| {
            c.kind.as_deref() == Some("affricate") && c.peak1.unwrap_or(9999.0) <= 2650.0
        }));

        for w in ["play", "pray", "clean", "cry"] {
            let comp = compile_english_utterance(w, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, w);
            assert!(
                comp.plan
                    .knots
                    .iter()
                    .any(|k| k.breathy_ah.unwrap_or(0.0) >= 0.25),
                "{w}: expected devoiced/breathy liquid onset after aspirated stop"
            );
        }
        let spray = compile_english_utterance("spray", None);
        assert!(
            spray.plan.knots.iter().all(|k| k.breathy_ah.is_none()),
            "spray: post-/s/ unaspirated stop must NOT devoice /r/"
        );

        // B.3 AmE pre-nasal /æ/ raising (`man`/`hand` vs `cat`)
        let man = compile_english_utterance("man", None);
        let cat = compile_english_utterance("cat", None);
        let man_v = man
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel")
            .unwrap();
        let cat_v = cat
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel")
            .unwrap();
        let man_f1 = interp_knot_field(
            &man.plan.knots,
            man_v.xmin + 0.30 * (man_v.xmax - man_v.xmin),
            |k| k.f1.unwrap(),
        );
        let man_f2 = interp_knot_field(
            &man.plan.knots,
            man_v.xmin + 0.30 * (man_v.xmax - man_v.xmin),
            |k| k.f2.unwrap(),
        );
        let cat_f1 = interp_knot_field(
            &cat.plan.knots,
            cat_v.xmin + 0.30 * (cat_v.xmax - cat_v.xmin),
            |k| k.f1.unwrap(),
        );
        let cat_f2 = interp_knot_field(
            &cat.plan.knots,
            cat_v.xmin + 0.30 * (cat_v.xmax - cat_v.xmin),
            |k| k.f2.unwrap(),
        );
        assert!(
            man_f1 < cat_f1 - 100.0 && man_f2 > cat_f2 + 120.0,
            "Expected pre-nasal /æ/ raising in 'man' (F1={man_f1:.0}, F2={man_f2:.0}) vs 'cat' (F1={cat_f1:.0}, F2={cat_f2:.0})"
        );

        // B.4 Pre-nasal /t/ glottalization [ʔn̩] (`button/mountain/certain`) & syllabic [n̩, l̩] (`bottle/listen`)
        for w in ["button", "mountain", "certain"] {
            let comp = compile_english_utterance(w, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, w);
            assert!(
                comp.ground_truth
                    .phones
                    .iter()
                    .any(|p| p.text == "ʔ" && p.role == "glottal_stop"),
                "{w}: expected glottal stop [ʔ] before syllabic [n̩]"
            );
        }
        for w in ["bottle", "listen"] {
            let comp = compile_english_utterance(w, None);
            assert_strict_ground_truth(&comp.ground_truth, comp.plan.duration, w);
            let schwa = comp
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "vowel" && p.text == "ə")
                .unwrap_or_else(|| panic!("{w}: missing compressed syllabic transition"));
            assert!(
                (schwa.xmax - schwa.xmin) * 1000.0 <= 28.0,
                "{w}: syllabic consonant transition schwa too long ({:.1}ms)",
                (schwa.xmax - schwa.xmin) * 1000.0
            );
        }

        // B.5 N+N compound stress (`COFFEE shop` vs `hot COFFEE`) & alternative/tag questions
        let mut cs = parse_english_sequence("coffee shop");
        annotate_english_prosody(&mut cs);
        assert_eq!(
            cs[0].stress, 1,
            "COFFEE in 'coffee shop' should have primary stress"
        );
        assert_eq!(
            cs.last().unwrap().stress,
            2,
            "shop in 'coffee shop' should be demoted to secondary stress"
        );
        assert!(
            cs[0].is_nuclear,
            "Nuclear accent in 'coffee shop' must fall on COFFEE"
        );

        let mut hc = parse_english_sequence("hot coffee");
        annotate_english_prosody(&mut hc);
        assert_eq!(
            hc[1].stress, 1,
            "COFFEE in 'hot coffee' should keep primary stress"
        );
        assert!(
            hc[1].is_nuclear,
            "Nuclear accent in 'hot coffee' must fall on COFFEE"
        );

        let mut alt = parse_english_sequence("Coffee or tea?");
        annotate_english_prosody(&mut alt);
        let alt_syls: Vec<&ParsedEnglishToken> = alt.iter().filter(|t| t.is_syllable()).collect();
        assert!(
            alt_syls[0].is_alt_choice_rise,
            "Coffee should carry rising alternative pitch"
        );
        let cof_start = eval_english_pitch_contour(alt_syls[0], 0.05, None).st;
        let cof_end = eval_english_pitch_contour(alt_syls[0], 0.95, None).st;
        assert!(
            cof_end > cof_start + 1.5,
            "Alternative choice 'Coffee' should rise: {cof_start:.2} -> {cof_end:.2}"
        );
        let tea_end = eval_english_pitch_contour(alt_syls.last().unwrap(), 0.92, None).st;
        assert!(
            tea_end < -1.5,
            "Final alternative 'tea' should fall: {tea_end:.2}"
        );

        let tag = parse_english_sequence("It's nice, isn't it?");
        let tag_tail: Vec<&ParsedEnglishToken> =
            tag.iter().rev().take_while(|t| !t.is_pause()).collect();
        assert!(
            tag_tail.iter().all(|t| t.in_question_phrase),
            "Tag question 'isn't it?' should rise"
        );
    }
}
