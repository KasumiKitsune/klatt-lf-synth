//! `klatt-english` — General American English Phonetics & Prosody Frontend for `klatt-lf-synth`.
//!
//! Zero external crate dependencies beyond `std`, `klatt-types`, `serde`, and `serde_json`.

pub mod acoustic_tables;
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
pub use compiler::{
    compile_english_structured, compile_english_utterance, compile_from_parsed_tokens,
    resolve_coda_spec_key, resolve_onset_spec_key, try_compile_english_structured,
    try_compile_english_utterance,
};
pub use lexicon::{
    clear_english_g2p, english_number_to_arpabet, fallback_english_word_to_arpabet,
    has_english_g2p, is_arpabet_consonant, is_arpabet_vowel, lookup_english_lexicon,
    register_english_g2p, resolve_external_english_g2p, EnglishG2PResolver,
};
pub use lexicon_data::{
    ARPABET_CONSONANTS, ARPABET_VOWELS, CLAUSE_FINAL_ENCLITIC_PRONOUNS,
    CONNECTED_LEXICAL_REDUCTIONS, ENGLISH_LETTER_NAMES, ENGLISH_LEXICON, FUNCTION_WEAK_FORMS,
    KNOWN_ACRONYMS,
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
            assert!(w[1].t >= w[0].t, "{label}: events out of chronological order");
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
            if t > 0.002 && t < gt.duration - 0.002 {
                if interior_bounds
                    .last()
                    .map(|&prev| t - prev > 0.001)
                    .unwrap_or(true)
                {
                    interior_bounds.push(t);
                }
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
        assert_eq!(parse_english_sequence("chalk")[0].arpabet, "CH AO1 K");
        assert!(word_arpa("magic").contains("JH"));
        assert!(word_arpa("bigger").contains("G AXR0"));
        assert!(word_arpa("biggest").contains("G AX0 S T"));
        assert!(word_arpa("nicer").starts_with("N AY1"));
        assert!(word_arpa("happier").starts_with("HH AE1 P IY0"));
        assert_eq!(parse_english_sequence("scene")[0].arpabet, "S IY1 N");
        assert_eq!(parse_english_sequence("3")[0].arpabet, "TH R IY1");
        assert_eq!(word_arpa("25"), "T W EH1 N T IY0 F AY1 V");
        assert_eq!(word_arpa("wished"), "W IH1 SH T");
        assert_eq!(word_arpa("oranges"), "AO1 R AX0 N JH IH0 Z");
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
        assert_strict_ground_truth(&ipa_pair.ground_truth, ipa_pair.plan.duration, "ipa:sheep-ship");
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
        for (word, expected_unrel) in [
            ("apt", "p̚"),
            ("act", "k̚"),
            ("kept", "p̚"),
            ("football", "t̚"),
        ] {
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
        assert_strict_ground_truth(&would_you.ground_truth, would_you.plan.duration, "would-you");
        assert!(would_you
            .plan
            .consonants
            .iter()
            .any(|c| c.kind.as_deref() == Some("affricate")));

        let heat = compile_english_utterance("/ˈhiːt/", None);
        let who = compile_english_utterance("/ˈhuː/", None);
        let house = compile_english_utterance("house", None);
        let h_heat = heat.ground_truth.phones.iter().find(|p| p.text == "h").unwrap();
        let h_who = who.ground_truth.phones.iter().find(|p| p.text == "h").unwrap();
        let h_house = house.ground_truth.phones.iter().find(|p| p.text == "h").unwrap();

        let f2_heat = interp_knot_field(
            &heat.plan.knots,
            0.5 * (h_heat.xmin + h_heat.xmax),
            |k| k.f2.unwrap(),
        );
        let f2_who = interp_knot_field(
            &who.plan.knots,
            0.5 * (h_who.xmin + h_who.xmax),
            |k| k.f2.unwrap(),
        );
        let f1_house = interp_knot_field(
            &house.plan.knots,
            0.5 * (h_house.xmin + h_house.xmax),
            |k| k.f1.unwrap(),
        );
        let f1_heat = interp_knot_field(
            &heat.plan.knots,
            0.5 * (h_heat.xmin + h_heat.xmax),
            |k| k.f1.unwrap(),
        );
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
        assert_eq!(you_end.creak, 0.0);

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
        assert_eq!(eval_english_subglottal_arch(&short_toks[0], 0.5).gain_mul, 1.0);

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

            for p in comp.ground_truth.phones.iter().filter(|p| p.role == "vowel") {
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
        let cases: &[(
            &str,
            EnglishCompileOverrides,
            f64,
            u32,
            usize,
            usize,
            usize,
            usize,
            usize,
        )] = &[
            (
                "Hello world, nice to meet you.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
                2.0969865260000002,
                1206629372,
                113,
                7,
                3,
                23,
                11,
            ),
            (
                "Are you ready? Where are you going?",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Male),
                    ..Default::default()
                },
                1.9416744999999997,
                228796662,
                123,
                2,
                2,
                22,
                12,
            ),
            (
                "pie / spy / buy / apt / act / kept / football",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
                4.47448872,
                1856427571,
                185,
                15,
                12,
                35,
                16,
            ),
            (
                "/ˈʃiːp / ˈʃɪp / ˈpuːɫ / ˈpʊɫ/",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::MaleDeep),
                    ..Default::default()
                },
                2.5277705599999996,
                3739285505,
                104,
                10,
                4,
                19,
                9,
            ),
            (
                "SH IY1 P / W AO1 DX AXR0",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::FemaleBright),
                    ..Default::default()
                },
                1.2222724,
                2293247686,
                56,
                4,
                1,
                11,
                6,
            ),
            (
                "Calm morning light shines across the clear blue water.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    seed: Some(20261205),
                    ..Default::default()
                },
                3.220293592000001,
                20261205,
                189,
                12,
                5,
                38,
                16,
            ),
            (
                "Show me the bright light right away, please.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    speed: Some(2.5),
                    ..Default::default()
                },
                1.2137972575083629,
                2944935974,
                140,
                7,
                4,
                26,
                12,
            ),
            (
                "check it out / hold on / far away / in a moment",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Male),
                    ..Default::default()
                },
                3.7065179200000005,
                1137337475,
                193,
                12,
                4,
                36,
                17,
            ),
            (
                "We were away a year ago, watching the yellow lilies glow in the warm rural valley.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::Female),
                    ..Default::default()
                },
                4.451569872000001,
                2929147694,
                301,
                8,
                3,
                54,
                27,
            ),
            (
                "Thirty-three brave scientists strictly analyzed the sixth strange phenomenon's complex texts.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::MaleBright),
                    ..Default::default()
                },
                5.643579671799999,
                1339225090,
                378,
                30,
                16,
                80,
                28,
            ),
            (
                "It's truly amazing how photography and photographic memory can record every tiny detail without noisy distortion.",
                EnglishCompileOverrides {
                    voice: Some(PhoneticsVoice::FemaleWarm),
                    ..Default::default()
                },
                7.304883699999999,
                1408969397,
                532,
                32,
                15,
                94,
                45,
            ),
        ];

        for &(
            txt,
            ref ov,
            exp_dur,
            exp_seed,
            exp_knots,
            exp_cons,
            exp_stops,
            exp_phones,
            exp_syls,
        ) in cases
        {
            let res = compile_english_utterance(txt, Some(ov));
            assert!(
                (res.plan.duration - exp_dur).abs() < 1e-12,
                "{txt}: dur {} vs {exp_dur}",
                res.plan.duration
            );
            assert_eq!(res.plan.seed, exp_seed, "{txt}: seed mismatch");
            assert_eq!(res.plan.knots.len(), exp_knots, "{txt}: knots count mismatch");
            assert_eq!(
                res.plan.consonants.len(),
                exp_cons,
                "{txt}: consonants count mismatch"
            );
            assert_eq!(
                res.plan.stop_closures.len(),
                exp_stops,
                "{txt}: stop_closures count mismatch"
            );
            assert_eq!(
                res.ground_truth.phones.len(),
                exp_phones,
                "{txt}: phones count mismatch"
            );
            assert_eq!(
                res.ground_truth.syllables.len(),
                exp_syls,
                "{txt}: syllables count mismatch"
            );

            let json_str = serde_json::to_string(&res).expect("serialize CompileEnglishResult");
            let roundtrip: CompileEnglishResult =
                serde_json::from_str(&json_str).expect("deserialize CompileEnglishResult");
            assert!((roundtrip.plan.duration - exp_dur).abs() < 1e-12);
        }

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

            let f0_pre25 = interp_knot_field(&res.plan.knots, pause.xmax - 0.025, |k| k.f0.unwrap());
            let f0_onset =
                interp_knot_field(&res.plan.knots, next_syl.xmin + 0.005, |k| k.f0.unwrap());
            let av_pre12 = interp_knot_field(&res.plan.knots, pause.xmax - 0.012, |k| k.av.unwrap());
            assert_eq!(av_pre12, 0.0);
            let diff_cents = (1200.0 * (f0_onset / f0_pre25).log2()).abs();
            assert!(
                diff_cents <= 25.0,
                "{probe}: expected |dF0| <= 25c, got {diff_cents:.2}c"
            );
        }
    }
}
