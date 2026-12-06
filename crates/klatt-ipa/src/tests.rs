use crate::*;

const TS_GOLDEN_CASES: &[(&str, &str, &str, f64, u32, usize, usize, [f64; 7])] = &[
    ("ipa-cmn-jintian", "/t\u{0255}in\u{02E5} t\u{02B0}j\u{025B}n\u{02E5} t\u{02B0}j\u{025B}n\u{02E5} t\u{0255}\u{02B0}i\u{02E5}\u{02E9}/", "{}", 1.56072, 2827993789u32, 159usize, 6usize, [0.7448977777777778, 285.9994728247484, 0.7179234135430176, 0.8004673666391304, 350.65808026367216, 1891.3899279244079, 2941.4268149056547]),
    ("ipa-cmn-ma-4tones", "/ma\u{02E5}\u{02E5} ma\u{02E7}\u{02E5} ma\u{02E8}\u{02E9}\u{02E6} ma\u{02E5}\u{02E9}/", "{}", 1.1707199999999998, 3872641340u32, 150usize, 0usize, [0.58152, 287.54299032894414, 0.9016980672490054, 0.7470986280032611, 768.8767433550635, 1604.5504004935142, 2972.6342861549238]),
    ("ipa-cmn-apical-vowels", "/ts\u{027F}\u{02E5}\u{02E5} | \u{0288}\u{0282}\u{0285}\u{02E5}\u{02E5} | t\u{0255}i\u{02E5}\u{02E5}/", "{}", 1.3980399999999997, 1932466512u32, 112usize, 3usize, [0.7254285714285713, 300.4875309845412, 0.84, 0.7362707914825231, 368.26622812067393, 1930.0, 2470.0]),
    ("ipa-yue-9tones", "/si\u{02E5}\u{02E5} si\u{02E7}\u{02E5} si\u{02E7}\u{02E7} si\u{02E8}\u{02E9} si\u{02E9}\u{02E7} si\u{02E8}\u{02E8} s\u{026A}k\u{02E5} s\u{025B}k\u{02E7} s\u{026A}k\u{02E8}/", "{}", 2.4991776000000008, 137929529u32, 229usize, 9usize, [1.1678600000000001, 151.30661050952577, 0.9027837784429593, 1.3263341466153633, 300.0, 2810.0, 3480.0]),
    ("ipa-yue-kwongtung", "/k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{028A}\u{014B}\u{02E5}\u{02E5} | k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{0361}s\u{0250}u\u{02E5}\u{02E5}/", "{}", 1.83864, 1544207914u32, 194usize, 4usize, [0.8246800000000001, 283.79982718448133, 0.23359999999999995, 0.8588690533700234, 330.0, 1172.0, 2532.8]),
    ("ipa-yue-checked-codas", "/s\u{0250}p\u{02E8} | pa\u{02D0}t\u{02E7} | l\u{028A}k\u{02E8}/", "{}", 1.18922368, 2398891253u32, 82usize, 2usize, [0.6348089745454546, 220.58522263408705, 0.84, 0.9953544033447916, 845.0, 1680.0, 3040.0]),
    ("ipa-wuu-shanghai", "/z\u{0251}\u{0303}\u{02E8}\u{02E8} h\u{025B}\u{02E5}\u{02E5} \u{0266}o\u{02E8}\u{02E9} | n\u{028A}\u{014B}\u{02E8}\u{02E8} h\u{0254}\u{02E7}\u{02E6}/", "{}", 1.6504800000000002, 3425225262u32, 176usize, 1usize, [0.7760342857142857, 155.98400807210223, 0.7347679095216091, 1.3474031140279732, 480.0, 885.0, 2760.0]),
    ("ipa-wuu-slack-glottal-paused", "/p\u{0251}\u{02E5}\u{02E7} | b\u{02B1}\u{0251}\u{02E9}\u{02E7} | t\u{0255}\u{02B0}i\u{0294}\u{02E5}\u{02E5} | d\u{0291}\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.8083824, 221994622u32, 126usize, 4usize, [0.7578028571428572, 206.00629951948815, 0.84, 1.070117928907724, 855.0, 1220.0, 2820.0]),
    ("ipa-wuu-checked-pair", "/p\u{0250}\u{0294}\u{02E5}\u{02E5} b\u{02B1}\u{0250}\u{0294}\u{02E9}\u{02E8} | t\u{02B0}i\u{0294}\u{02E5}\u{02E5} d\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.2125688000000001, 2348666383u32, 88usize, 5usize, [0.6535376, 307.7143380553542, 0.0, 1.1199999999999999, 274.8, 2212.4, 3148.8]),
    ("ipa-wuu-slack-glottal", "/p\u{0251}\u{02E5}\u{02E7} b\u{02B1}\u{0251}\u{02E9}\u{02E7} t\u{0255}\u{02B0}i\u{0294}\u{02E5}\u{02E5} d\u{0291}\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.2206512, 1815791962u32, 109usize, 4usize, [0.53732, 197.41105955377856, 0.9016980672490054, 1.0724970808431242, 855.0, 1220.0, 2820.0]),
    ("ipa-ja-pitch-accent", "/ha\u{A71C}\u{0255}i | ha\u{0255}i\u{A71C} | sak\u{026F}\u{027E}a/", "{}", 2.38816, 2085278028u32, 225usize, 4usize, [1.2442199999999999, 258.29103809474515, 0.84, 0.8659772522383181, 300.0, 2810.0, 3480.0]),
    ("ipa-fr-oxytonic-phrase", "/l\u{0265}i | b\u{0254}\u{0303}.\u{0292}u\u{0281} | m\u{025B}\u{0281}.si/", "{}", 1.99324, 3152473393u32, 197usize, 5usize, [0.9824642857142856, 243.15375003167483, 0.9072, 0.8951041434344933, 335.0, 785.0, 2680.0]),
    ("ipa-es-stressed-tap-trill", "/\u{02C8}pe.\u{027E}o | \u{02C8}pe.ro/", "{}", 1.4337600000000001, 3005745901u32, 145usize, 2usize, [0.7598799999999999, 264.24234589838227, 0.0, 1.14, 327.4, 1849.848, 2952.6]),
    ("ipa-fr-rounded-nasal", "/l\u{0265}i | b\u{0254}\u{0303}\u{0292}u\u{0281}/", "{}", 1.21328, 3200637734u32, 121usize, 3usize, [0.658245, 226.55317859823407, 0.8231999999999999, 0.9464346563429724, 621.1376086365283, 940.8974573532629, 2764.390891542106]),
    ("ipa-es-trill-tap", "/pero | pe\u{027E}o/", "{}", 1.36336, 997842697u32, 135usize, 2usize, [0.62608, 252.32914210406526, 0.344736, 0.8647342882782991, 480.0, 885.0, 2760.0]),
    ("ipa-eu-front-rounded", "/i y | e \u{00F8} | \u{025B} \u{0153}/", "{}", 1.6510399999999994, 2947189464u32, 175usize, 0usize, [0.8120757142857141, 242.37331092790356, 0.6129694786784169, 0.898191840090365, 475.0, 1840.0, 2540.0]),
    ("ipa-vot-bilabial-4way", "/pa\u{02E5} p\u{02B0}a\u{02E5} ba\u{02E5} b\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.23572, 3804551452u32, 128usize, 5usize, [0.6255200000000001, 287.089073270308, 0.25425371351882287, 0.7484416250840412, 740.686783099893, 1560.296308475287, 2951.0772577244993]),
    ("ipa-vot-coronal-4way", "/ta\u{02E5} t\u{02B0}a\u{02E5} da\u{02E5} d\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.2307199999999998, 1122012776u32, 128usize, 5usize, [0.62252, 287.12794335563365, 0.25425371351882287, 0.7483291215096102, 730.5352882212387, 1733.685291956538, 3032.330672577638]),
    ("ipa-vot-velar-4way", "/ka\u{02E5} k\u{02B0}a\u{02E5} \u{0261}a\u{02E5} \u{0261}\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.26272, 1810759728u32, 128usize, 5usize, [0.6455200000000001, 286.82110383725563, 0.25425371351882287, 0.749218653638732, 725.9647836357497, 1684.5269759703892, 2910.7386682740675]),
    ("cantonese-male-fast", "/k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{028A}\u{014B}\u{02E5}\u{02E5} w\u{0250}\u{02D0}\u{02E7}\u{02E5}/", "{\"voice\":\"male\",\"speed\":1.25}", 1.0145472725350642, 2859071648u32, 121usize, 2usize, [0.5341111505710814, 169.92966811220086, 0.8848862341783463, 0.6821030819184621, 393.575, 898.88, 2360.96]),
    ("xsampa-warm", "\"bO~ZuR", "{\"format\":\"xsampa\",\"voice\":\"female_warm\"}", 0.7401599999999998, 3611447710u32, 76usize, 3usize, [0.3872999999999999, 225.886222513176, 0.558, 0.9849999999999999, 301.09855999999996, 1196.2404000000001, 2495.91552]),
    ("sandhi-auto", "/ma\u{02E8}\u{02E9}\u{02E6} ma\u{02E8}\u{02E9}\u{02E6}/", "{\"sandhiMode\":\"auto\",\"voice\":\"male_bright\"}", 0.6676799999999999, 2900041933u32, 79usize, 0usize, [0.3208888888888889, 192.1639369997006, 0.75, 0.6344118163497428, 506.34885599999996, 1246.0091392, 2528.86592]),
    ("pinyin-diacritic", "/l\u{00FC}\u{030C} ma\u{030C}/", "{\"toneDiacriticMode\":\"pinyin\",\"voice\":\"female_bright\"}", 0.6596799999999999, 203982244u32, 78usize, 0usize, [0.3207777777777778, 267.6814531770457, 0.75, 0.8299621598197305, 584.2719999999999, 1488.7936, 2932.8999999999996]),
];

#[test]
fn test_public_api_contract_signatures() {
    let _f1: fn(&str, Option<&IpaCompileOverrides>) -> CompileIpaResult = compile_ipa_utterance;
    let _f2: fn(&[ParsedIpaToken], Option<&IpaCompileOverrides>) -> CompileIpaResult =
        compile_ipa_from_tokens;
    let _f3: fn(&str, Option<&IpaParseOptions>) -> Vec<ParsedIpaToken> = parse_ipa_sequence;
    let _f4: fn(&str) -> String = xsampa_to_ipa;
    let _f5: fn(&str) -> bool = is_universal_ipa_string;
    let _f6: fn(f64, Option<f64>) -> f64 = chao_level_to_semitones;
    let _f7: fn(&ParsedIpaSegment, VoiceGender) -> IpaVowelAcousticTarget =
        resolve_ipa_vowel_target;
    let _f8: fn(&ParsedIpaSegment, VoiceGender) -> IpaConsonantAcousticSpec =
        resolve_ipa_consonant_spec;
    let _f9: fn() -> &'static [IpaPresetGroup] = ipa_presets;

    assert_eq!(ipa_presets().len(), 5);
}

#[test]
fn test_is_universal_ipa_string_routing_guards() {
    assert!(!is_universal_ipa_string(""));
    assert!(!is_universal_ipa_string("Hello world, how are you today?"));
    assert!(!is_universal_ipa_string("ni3 hao3 ma"));
    assert!(!is_universal_ipa_string("zhong1 guo2"));
    assert!(!is_universal_ipa_string("mañana niño"));
    assert!(!is_universal_ipa_string("/ˈʃiːp/"));

    assert!(is_universal_ipa_string("/kʷɔːŋ˧˥ tʊŋ˥˥ wɐː˧˥/"));
    assert!(is_universal_ipa_string("/sɪk˥/"));
    assert!(is_universal_ipa_string("/zɑ̃˨˨ hɛ˥˥ ɦo˨˩/"));
    assert!(is_universal_ipa_string("/tsɿ˥˥ tʂʅ˥˩/"));
    assert!(is_universal_ipa_string("/bɔ̃ʒuʁ/"));
    assert!(is_universal_ipa_string("[maʔ5]"));
    assert!(is_universal_ipa_string("/ly/"));
    assert!(is_universal_ipa_string("sɪk5"));
}

#[test]
fn test_xsampa_to_ipa_conversion() {
    assert_eq!(xsampa_to_ipa(r#""pe.4o | "pe.ro"#), "ˈpe.ɾo | ˈpe.ro");
    assert_eq!(xsampa_to_ipa("t_s_h"), "t͡sʰ");
    assert_eq!(xsampa_to_ipa("bO~ZuR"), "bɔ\u{0303}ʒuʁ");
    assert_eq!(xsampa_to_ipa("p'a 'pa"), "pʲa ˈpa");
    assert_eq!(xsampa_to_ipa("k_wO:N_M_T"), "kʷɔːŋ˧˥");
}

#[test]
fn test_selective_nfd_cedilla_and_diacritics() {
    let toks = parse_ipa_sequence("/ça va/", None);
    let syls: Vec<&ParsedIpaSyllableToken> = toks.iter().filter_map(|t| t.as_syllable()).collect();
    assert_eq!(syls.len(), 2);
    assert_eq!(syls[0].onset[0].base, "ç");
    assert_eq!(syls[0].nucleus.base, "a");

    let t_ipa = parse_ipa_sequence("/á à â a̋ ȁ/", None);
    let s_ipa: Vec<&ParsedIpaSyllableToken> = t_ipa.iter().filter_map(|t| t.as_syllable()).collect();
    assert_eq!(s_ipa.len(), 5);
    assert_eq!(s_ipa[0].tone.targets, vec![4.0, 4.0]);
    assert_eq!(s_ipa[1].tone.targets, vec![2.0, 2.0]);
    assert_eq!(s_ipa[2].tone.targets, vec![5.0, 1.0]);
    assert_eq!(s_ipa[3].tone.targets, vec![5.0, 5.0]);
    assert_eq!(s_ipa[4].tone.targets, vec![1.0, 1.0]);

    let py_opts = IpaParseOptions {
        tone_diacritic_mode: Some(ToneDiacriticMode::Pinyin),
        ..Default::default()
    };
    let t_py = parse_ipa_sequence("/mā má mǎ mà lǚ/", Some(&py_opts));
    let s_py: Vec<&ParsedIpaSyllableToken> = t_py.iter().filter_map(|t| t.as_syllable()).collect();
    assert_eq!(s_py.len(), 5);
    assert_eq!(s_py[0].tone.targets, vec![5.0, 5.0]);
    assert_eq!(s_py[1].tone.targets, vec![3.0, 5.0]);
    assert_eq!(s_py[2].tone.targets, vec![2.0, 1.0, 4.0]);
    assert_eq!(s_py[3].tone.targets, vec![5.0, 1.0]);
    assert_eq!(s_py[4].nucleus.base, "y");
    assert_eq!(s_py[4].tone.targets, vec![2.0, 1.0, 4.0]);
}

#[test]
fn test_cantonese_nine_tones_and_entering_tones() {
    let toks = parse_ipa_sequence("/kʷɔːŋ˧˥ tʊŋ˥˥ wɐː˧˥/", None);
    assert_eq!(toks.len(), 3);
    let s0 = toks[0].as_syllable().unwrap();
    assert_eq!(s0.onset[0].base, "k");
    assert!(s0.onset[0].modifiers.labialized);
    assert_eq!(s0.nucleus.base, "ɔ");
    assert!((s0.nucleus.modifiers.length_mul - 1.65).abs() < 1e-9);
    assert_eq!(s0.coda[0].base, "ŋ");
    assert_eq!(s0.tone.targets, vec![3.0, 5.0]);

    let nine = compile_ipa_utterance(
        "/si˥˥ si˧˥ si˧˧ si˨˩ si˩˧ si˨˨ sɪk˥ sɛk˧ sɪk˨/",
        None,
    );
    assert_eq!(nine.meta.syllable_count, 9);
    assert!(nine.meta.has_lexical_tone);

    let open_res = compile_ipa_utterance("/si˥˥/", None);
    let chk_res = compile_ipa_utterance("/sɪk˥/", None);
    let chk_syl = chk_res.tokens[0].as_syllable().unwrap();
    assert!(chk_syl.tone.is_checked);
    assert_eq!(chk_syl.tone.kind, IpaToneKind::Checked);
    assert_eq!(chk_syl.tone.targets, vec![5.0]);
    let open_v_dur: f64 = open_res
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "vowel")
        .map(|p| p.xmax - p.xmin)
        .sum();
    let chk_v_dur: f64 = chk_res
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "vowel")
        .map(|p| p.xmax - p.xmin)
        .sum();
    assert!(chk_v_dur < open_v_dur * 0.65);
    assert!(
        chk_res
            .plan
            .consonants
            .iter()
            .all(|c| c.kind.as_deref() != Some("burst")),
        "Checked coda [-k] must be unreleased with zero burst"
    );
}

#[test]
fn test_shanghai_wu_slack_voice_and_mandarin_apical_vowels() {
    let wu = compile_ipa_utterance("/zɑ̃˨˨ hɛ˥˥ ɦo˨˩/", None);
    assert_eq!(wu.meta.syllable_count, 3);
    let s0 = wu.tokens[0].as_syllable().unwrap();
    assert_eq!(s0.onset[0].base, "z");
    assert!(s0.nucleus.modifiers.nasalized);
    let s2 = wu.tokens[2].as_syllable().unwrap();
    assert_eq!(s2.onset[0].base, "ɦ");

    let p_plain = parse_ipa_sequence("/pa/", None)[0].as_syllable().unwrap().onset[0].clone();
    let p_asp = parse_ipa_sequence("/pʰa/", None)[0].as_syllable().unwrap().onset[0].clone();
    let b_voiced = parse_ipa_sequence("/ba/", None)[0].as_syllable().unwrap().onset[0].clone();
    let b_slack = parse_ipa_sequence("/bʱa/", None)[0].as_syllable().unwrap().onset[0].clone();

    let sp_plain = resolve_ipa_consonant_spec(&p_plain, VoiceGender::Female);
    let sp_asp = resolve_ipa_consonant_spec(&p_asp, VoiceGender::Female);
    let sp_voiced = resolve_ipa_consonant_spec(&b_voiced, VoiceGender::Female);
    let sp_slack = resolve_ipa_consonant_spec(&b_slack, VoiceGender::Female);

    assert_eq!(sp_plain.phonation, IpaPhonationMode::Modal);
    assert_eq!(sp_asp.phonation, IpaPhonationMode::Aspirated);
    assert!(sp_asp.vot_sec > sp_plain.vot_sec * 3.0);
    assert_eq!(sp_voiced.phonation, IpaPhonationMode::Voiced);
    assert!(sp_voiced.voiced_stop > 0.8);
    assert_eq!(sp_slack.phonation, IpaPhonationMode::Breathy);
    assert!(sp_slack.onset_rd_delta > 0.30);

    let ap = parse_ipa_sequence("/tsɿ˥˥ tʂʅ˥˩ tɕi˥˥/", None);
    assert_eq!(ap.len(), 3);
    let v_dent = resolve_ipa_vowel_target(&ap[0].as_syllable().unwrap().nucleus, VoiceGender::Female);
    let v_retro = resolve_ipa_vowel_target(&ap[1].as_syllable().unwrap().nucleus, VoiceGender::Female);
    let v_pal = resolve_ipa_vowel_target(&ap[2].as_syllable().unwrap().nucleus, VoiceGender::Female);
    assert!(v_pal.formants[1] > v_retro.formants[1]);
    assert!(v_dent.formants[2] > v_retro.formants[2] + 500.0);
}

#[test]
fn test_french_nasal_spanish_trill_and_mop_syllabification() {
    let fr = compile_ipa_utterance("/lɥi | bɔ̃ʒuʁ/", None);
    assert_eq!(fr.meta.syllable_count, 3);
    let bon = fr.tokens[2].as_syllable().unwrap();
    assert_eq!(bon.onset[0].base, "b");
    assert_eq!(bon.nucleus.base, "ɔ");
    assert!(bon.nucleus.modifiers.nasalized);
    let v_nas = resolve_ipa_vowel_target(&bon.nucleus, VoiceGender::Female);
    assert!((v_nas.w_nas - 0.28).abs() < 1e-9);

    let tap_res = compile_ipa_utterance("/ˈpe.ɾo/", None);
    let trl_res = compile_ipa_utterance("/ˈpe.ro/", None);
    assert!(trl_res.plan.stop_closures.len() >= tap_res.plan.stop_closures.len() + 2);

    let coda_trill = compile_ipa_utterance("/a.ˈmar/", None);
    let phones = &coda_trill.ground_truth.phones;
    assert!(!phones.is_empty());
    for w in phones.windows(2) {
        assert!((w[1].xmin - w[0].xmax).abs() < 1e-9);
    }
    assert!((phones.last().unwrap().xmax - coda_trill.plan.duration).abs() < 1e-9);
}

#[test]
fn test_chao_semitones_and_route3_breath_arch() {
    assert!((chao_level_to_semitones(5.0, None) - 5.0).abs() < 1e-9);
    assert!((chao_level_to_semitones(4.0, None) - 2.325).abs() < 1e-9);
    assert!((chao_level_to_semitones(3.0, None) - (-0.35)).abs() < 1e-9);
    assert!((chao_level_to_semitones(2.0, None) - (-3.175)).abs() < 1e-9);
    assert!((chao_level_to_semitones(1.0, None) - (-6.0)).abs() < 1e-9);

    let left_toks = parse_ipa_sequence("/ma˨˩˦꜔꜒/", None);
    let ls = left_toks[0].as_syllable().unwrap();
    assert_eq!(ls.tone.targets, vec![2.0, 1.0, 4.0]);
    assert_eq!(ls.tone.sandhi_targets, Some(vec![3.0, 5.0]));

    let r3 = compile_ipa_utterance("/ma.ma.ma.ma/", None);
    assert_eq!(r3.meta.syllable_count, 4);
    assert!(r3.plan.knots.windows(2).all(|w| w[1].t > w[0].t));
}

#[test]
fn test_typescript_golden_numerical_parity() {
    for &(id, ipa, ov_json, exp_dur, exp_seed, exp_knots, exp_cons, exp_mid) in TS_GOLDEN_CASES {
        let ov: IpaCompileOverrides = serde_json::from_str(ov_json).unwrap();
        let res = compile_ipa_utterance(ipa, Some(&ov));
        assert!(
            (res.plan.duration - exp_dur).abs() < 1e-11,
            "duration mismatch on {}: got {} vs {}",
            id,
            res.plan.duration,
            exp_dur
        );
        assert_eq!(res.plan.seed, exp_seed, "seed mismatch on {}", id);
        assert_eq!(res.plan.knots.len(), exp_knots, "knots.len mismatch on {}", id);
        assert_eq!(
            res.plan.consonants.len(),
            exp_cons,
            "consonants.len mismatch on {}",
            id
        );

        let mid = &res.plan.knots[res.plan.knots.len() / 2];
        let got = [
            mid.t,
            mid.f0.unwrap(),
            mid.av.unwrap(),
            mid.rd.unwrap(),
            mid.f1.unwrap(),
            mid.f2.unwrap(),
            mid.f3.unwrap(),
        ];
        for (idx, (&g, &e)) in got.iter().zip(exp_mid.iter()).enumerate() {
            assert!(
                (g - e).abs() < 1e-9,
                "midKnot[{}] mismatch on {}: got {} vs {}",
                idx,
                id,
                g,
                e
            );
        }
    }
}
