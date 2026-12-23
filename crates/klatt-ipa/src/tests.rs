use crate::*;

const TS_GOLDEN_CASES: &[(&str, &str, &str, f64, u32, usize, usize, [f64; 7])] = &[
    // P2 hotfix + P3-b AbS vowel calibration (ɛ, o, ɑ, e, ɔ, ø, ʊ)
    ("ipa-cmn-jintian", "/t\u{0255}in\u{02E5} t\u{02B0}j\u{025B}n\u{02E5} t\u{02B0}j\u{025B}n\u{02E5} t\u{0255}\u{02B0}i\u{02E5}\u{02E9}/", "{}", 1.56072, 2827993789u32, 159usize, 6usize, [0.7448977777777778, 285.9994728247484, 0.8176349987573256, 0.8004673666391304, 352.79830105594885, 1903.5178546224747, 2954.9815565093763]),
    ("ipa-cmn-ma-4tones", "/ma\u{02E5}\u{02E5} ma\u{02E7}\u{02E5} ma\u{02E8}\u{02E9}\u{02E6} ma\u{02E5}\u{02E9}/", "{}", 1.1707199999999998, 3872641340u32, 150usize, 0usize, [0.58152, 287.54299032894414, 0.9016980672490054, 0.7470986280032611, 768.8767433550635, 1604.5504004935142, 2972.6342861549238]),
    ("ipa-cmn-apical-vowels", "/ts\u{027F}\u{02E5}\u{02E5} | \u{0288}\u{0282}\u{0285}\u{02E5}\u{02E5} | t\u{0255}i\u{02E5}\u{02E5}/", "{}", 1.3980399999999997, 1932466512u32, 112usize, 3usize, [0.7254285714285713, 300.4875309845412, 0.84, 0.7362707914825231, 368.26622812067393, 1930.0, 2470.0]),
    ("ipa-yue-9tones", "/si\u{02E5}\u{02E5} si\u{02E7}\u{02E5} si\u{02E7}\u{02E7} si\u{02E8}\u{02E9} si\u{02E9}\u{02E7} si\u{02E8}\u{02E8} s\u{026A}k\u{02E5} s\u{025B}k\u{02E7} s\u{026A}k\u{02E8}/", "{}", 2.4991776000000008, 137929529u32, 229usize, 9usize, [1.1678600000000001, 151.30661050952577, 0.9027837784429593, 1.3263341466153633, 300.0, 2810.0, 3480.0]),
    // P2 velar nasal anti-[w] + hotfix + P3-b AbS vowel calibration
    ("ipa-yue-kwongtung", "/k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{028A}\u{014B}\u{02E5}\u{02E5} | k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{0361}s\u{0250}u\u{02E5}\u{02E5}/", "{}", 1.83864, 1544207914u32, 194usize, 4usize, [0.8246800000000001, 283.79982718448133, 0.26239999999999997, 0.8588690533700234, 310.0, 1480.0, 2465.5]),
    ("ipa-yue-checked-codas", "/s\u{0250}p\u{02E8} | pa\u{02D0}t\u{02E7} | l\u{028A}k\u{02E8}/", "{}", 1.18922368, 2398891253u32, 82usize, 2usize, [0.6348089745454546, 220.58522263408705, 0.84, 0.9953544033447916, 845.0, 1680.0, 3040.0]),
    ("ipa-wuu-shanghai", "/z\u{0251}\u{0303}\u{02E8}\u{02E8} h\u{025B}\u{02E5}\u{02E5} \u{0266}o\u{02E8}\u{02E9} | n\u{028A}\u{014B}\u{02E8}\u{02E8} h\u{0254}\u{02E7}\u{02E6}/", "{}", 1.6504800000000002, 3425225262u32, 176usize, 1usize, [0.7760342857142857, 155.98400807210223, 0.7347679095216091, 1.3474031140279732, 448.0, 825.0, 2865.0]),
    ("ipa-wuu-slack-glottal-paused", "/p\u{0251}\u{02E5}\u{02E7} | b\u{02B1}\u{0251}\u{02E9}\u{02E7} | t\u{0255}\u{02B0}i\u{0294}\u{02E5}\u{02E5} | d\u{0291}\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.8083824, 221994622u32, 126usize, 4usize, [0.7578028571428572, 206.00629951948815, 0.84, 1.070117928907724, 815.0, 1225.0, 2835.0]),
    ("ipa-wuu-checked-pair", "/p\u{0250}\u{0294}\u{02E5}\u{02E5} b\u{02B1}\u{0250}\u{0294}\u{02E9}\u{02E8} | t\u{02B0}i\u{0294}\u{02E5}\u{02E5} d\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.2125688000000001, 2348666383u32, 88usize, 5usize, [0.6535376, 307.7143380553542, 0.0, 1.1199999999999999, 274.8, 2212.4, 3148.8]),
    ("ipa-wuu-slack-glottal", "/p\u{0251}\u{02E5}\u{02E7} b\u{02B1}\u{0251}\u{02E9}\u{02E7} t\u{0255}\u{02B0}i\u{0294}\u{02E5}\u{02E5} d\u{0291}\u{02B1}i\u{0294}\u{02E9}\u{02E8}/", "{}", 1.2206512, 1815791962u32, 109usize, 4usize, [0.53732, 197.41105955377856, 0.9016980672490054, 1.0724970808431242, 815.0, 1225.0, 2835.0]),
    // P1 trill/tap release bursts: +1 tap burst on sakɯɾa (4 -> 5)
    ("ipa-ja-pitch-accent", "/ha\u{A71C}\u{0255}i | ha\u{0255}i\u{A71C} | sak\u{026F}\u{027E}a/", "{}", 2.38816, 2085278028u32, 225usize, 5usize, [1.2442199999999999, 258.29103809474515, 0.84, 0.8659772522383181, 300.0, 2810.0, 3480.0]),
    ("ipa-fr-oxytonic-phrase", "/l\u{0265}i | b\u{0254}\u{0303}.\u{0292}u\u{0281} | m\u{025B}\u{0281}.si/", "{}", 1.99324, 3152473393u32, 197usize, 5usize, [0.9824642857142856, 243.15375003167483, 0.9072, 0.8951041434344933, 335.0, 785.0, 2680.0]),
    // P1 trill/tap release bursts + P3-b AbS vowel calibration
    ("ipa-es-stressed-tap-trill", "/\u{02C8}pe.\u{027E}o | \u{02C8}pe.ro/", "{}", 1.4337600000000001, 3005745901u32, 145usize, 6usize, [0.7598799999999999, 264.24234589838227, 0.0, 1.14, 315.24, 1941.576, 2920.1549999999997]),
    ("ipa-fr-rounded-nasal", "/l\u{0265}i | b\u{0254}\u{0303}\u{0292}u\u{0281}/", "{}", 1.21328, 3200637734u32, 121usize, 3usize, [0.658245, 226.55317859823407, 0.8231999999999999, 0.9464346563429724, 611.3619729748441, 931.1218216915787, 2867.0350659897913]),
    // P1 trill/tap release bursts + P3-b AbS vowel calibration
    ("ipa-es-trill-tap", "/pero | pe\u{027E}o/", "{}", 1.36336, 997842697u32, 135usize, 6usize, [0.62608, 252.32914210406526, 0.344736, 0.8647342882782991, 448.0, 825.0, 2865.0]),
    // P2 isolated vowel V#V hiatus dip + P3-b AbS vowel calibration
    ("ipa-eu-front-rounded", "/i y | e \u{00F8} | \u{025B} \u{0153}/", "{}", 1.6510399999999994, 2947189464u32, 175usize, 0usize, [0.8120757142857141, 242.37331092790356, 0.23743309967720688, 0.898191840090365, 442.0, 1820.0, 2645.0]),
    ("ipa-vot-bilabial-4way", "/pa\u{02E5} p\u{02B0}a\u{02E5} ba\u{02E5} b\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.23572, 3804551452u32, 128usize, 5usize, [0.6255200000000001, 287.089073270308, 0.25425371351882287, 0.7484416250840412, 740.686783099893, 1560.296308475287, 2951.0772577244993]),
    ("ipa-vot-coronal-4way", "/ta\u{02E5} t\u{02B0}a\u{02E5} da\u{02E5} d\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.2307199999999998, 1122012776u32, 128usize, 5usize, [0.62252, 287.12794335563365, 0.25425371351882287, 0.7483291215096102, 730.5352882212387, 1733.685291956538, 3032.330672577638]),
    ("ipa-vot-velar-4way", "/ka\u{02E5} k\u{02B0}a\u{02E5} \u{0261}a\u{02E5} \u{0261}\u{02B1}a\u{02E7}\u{02E5}/", "{}", 1.26272, 1810759728u32, 128usize, 5usize, [0.6455200000000001, 286.82110383725563, 0.25425371351882287, 0.749218653638732, 725.9647836357497, 1684.5269759703892, 2910.7386682740675]),
    ("cantonese-male-fast", "/k\u{02B7}\u{0254}\u{02D0}\u{014B}\u{02E7}\u{02E5} t\u{028A}\u{014B}\u{02E5}\u{02E5} w\u{0250}\u{02D0}\u{02E7}\u{02E5}/", "{\"voice\":\"male\",\"speed\":1.25}", 1.0145472725350642, 2859071648u32, 121usize, 2usize, [0.5341111505710814, 169.92966811220086, 0.8848862341783463, 0.6821030819184621, 404.82, 945.52, 2439.08]),
    // P2 Sussman postalveolar coarticulation of ʒ before rounded u (F2 1196->1092 Hz)
    ("xsampa-warm", "\"bO~ZuR", "{\"format\":\"xsampa\",\"voice\":\"female_warm\"}", 0.7401599999999998, 3611447710u32, 76usize, 3usize, [0.3872999999999999, 225.886222513176, 0.558, 0.9849999999999999, 301.09855999999996, 1092.2103024, 2495.91552]),
    // P2 hotfix: raised nasal m hold_av 0.75->0.80 to prevent stuffy-nose [b] denasalization
    ("sandhi-auto", "/ma\u{02E8}\u{02E9}\u{02E6} ma\u{02E8}\u{02E9}\u{02E6}/", "{\"sandhiMode\":\"auto\",\"voice\":\"male_bright\"}", 0.6676799999999999, 2900041933u32, 79usize, 0usize, [0.3208888888888889, 192.1639369997006, 0.8, 0.6344118163497428, 506.34885599999996, 1246.0091392, 2528.86592]),
    ("pinyin-diacritic", "/l\u{00FC}\u{030C} ma\u{030C}/", "{\"toneDiacriticMode\":\"pinyin\",\"voice\":\"female_bright\"}", 0.6596799999999999, 203982244u32, 78usize, 0usize, [0.3207777777777778, 267.6814531770457, 0.8, 0.8299621598197305, 584.2719999999999, 1488.7936, 2932.8999999999996]),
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
    let s_ipa: Vec<&ParsedIpaSyllableToken> =
        t_ipa.iter().filter_map(|t| t.as_syllable()).collect();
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

    let nine = compile_ipa_utterance("/si˥˥ si˧˥ si˧˧ si˨˩ si˩˧ si˨˨ sɪk˥ sɛk˧ sɪk˨/", None);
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

    let p_plain = parse_ipa_sequence("/pa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    let p_asp = parse_ipa_sequence("/pʰa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    let b_voiced = parse_ipa_sequence("/ba/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    let b_slack = parse_ipa_sequence("/bʱa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();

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
    let v_dent =
        resolve_ipa_vowel_target(&ap[0].as_syllable().unwrap().nucleus, VoiceGender::Female);
    let v_retro =
        resolve_ipa_vowel_target(&ap[1].as_syllable().unwrap().nucleus, VoiceGender::Female);
    let v_pal =
        resolve_ipa_vowel_target(&ap[2].as_syllable().unwrap().nucleus, VoiceGender::Female);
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
    assert!((v_nas.w_nas - 0.46).abs() < 1e-9);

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
    let mut diffs = Vec::new();
    for &(id, ipa, ov_json, exp_dur, exp_seed, exp_knots, exp_cons, exp_mid) in TS_GOLDEN_CASES {
        let ov: IpaCompileOverrides = serde_json::from_str(ov_json).unwrap();
        let res = compile_ipa_utterance(ipa, Some(&ov));
        if (res.plan.duration - exp_dur).abs() >= 1e-11 {
            diffs.push(format!("{id}: dur {} vs {exp_dur}", res.plan.duration));
        }
        if res.plan.seed != exp_seed {
            diffs.push(format!("{id}: seed {} vs {exp_seed}", res.plan.seed));
        }
        if res.plan.knots.len() != exp_knots {
            diffs.push(format!(
                "{id}: knots {} vs {exp_knots}",
                res.plan.knots.len()
            ));
        }
        if res.plan.consonants.len() != exp_cons {
            diffs.push(format!(
                "{id}: cons {} vs {exp_cons}",
                res.plan.consonants.len()
            ));
        }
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
        if got
            .iter()
            .zip(exp_mid.iter())
            .any(|(g, e)| (g - e).abs() >= 1e-9)
        {
            diffs.push(format!("{id}: mid={got:?} vs {exp_mid:?}"));
        }
    }
    assert!(diffs.is_empty(), "Golden diffs:\n{}", diffs.join("\n"));
}

#[test]
fn test_p0_zero_fallback_inventory_bijection() {
    // Every consonant in CONSONANT_INVENTORY MUST resolve without falling back to "t"
    // (except "t" itself).
    for &(sym, cat, voiced) in crate::tokenizer_tables::CONSONANT_INVENTORY {
        let seg = ParsedIpaSegment {
            raw: sym.to_string(),
            base: sym.to_string(),
            category: cat,
            voiced,
            modifiers: DEFAULT_IPA_MODIFIERS,
        };
        let spec = resolve_ipa_consonant_spec(&seg, VoiceGender::Female);
        if sym != "t" {
            assert_ne!(
                spec.base, "t",
                "Consonant '{}' in CONSONANT_INVENTORY silently fell back to 't'!",
                sym
            );
        }
    }

    // Every vowel in VOWEL_OPENNESS MUST exist in IPA_VOWEL_TABLE_FEMALE or VOWEL_ALIASES.
    for &(v_sym, _) in crate::tokenizer_tables::VOWEL_OPENNESS {
        let seg = ParsedIpaSegment {
            raw: v_sym.to_string(),
            base: v_sym.to_string(),
            category: IpaSegmentCategory::Vowel,
            voiced: true,
            modifiers: DEFAULT_IPA_MODIFIERS,
        };
        let target = resolve_ipa_vowel_target(&seg, VoiceGender::Female);
        let schwa = resolve_ipa_vowel_target(
            &ParsedIpaSegment {
                raw: "ə".to_string(),
                base: "ə".to_string(),
                category: IpaSegmentCategory::Vowel,
                voiced: true,
                modifiers: DEFAULT_IPA_MODIFIERS,
            },
            VoiceGender::Female,
        );
        if v_sym != "ə" && v_sym != "ɚ" {
            assert!(
                (target.formants[0] - schwa.formants[0]).abs() > 1.0
                    || (target.formants[1] - schwa.formants[1]).abs() > 1.0
                    || (target.formants[2] - schwa.formants[2]).abs() > 1.0,
                "Vowel '{}' fell back to schwa!",
                v_sym
            );
        }
    }
}

#[test]
fn test_p0_ejectives_clicks_implosives_epiglottals_and_affricates() {
    // 1. Ejectives: pʼ, tʼ, kʼ, qʼ, t͡sʼ, t͡ɬʼ must parse as ejective with ZERO spurious [t]
    for ej_ipa in ["/pʼa/", "/tʼa/", "/kʼa/", "/qʼa/", "/t͡sʼa/", "/t͡ɬʼa/"] {
        let res = compile_ipa_utterance(ej_ipa, None);
        assert_eq!(res.meta.syllable_count, 1, "ejective {}", ej_ipa);
        let syl = res.tokens[0].as_syllable().unwrap();
        assert_eq!(
            syl.onset.len(),
            1,
            "ejective {} must not split into bogus extra onset segment",
            ej_ipa
        );
        assert!(
            syl.onset[0].modifiers.ejective,
            "ejective flag on {}",
            ej_ipa
        );
        let sp = resolve_ipa_consonant_spec(&syl.onset[0], VoiceGender::Female);
        assert!(sp.ejective);
        assert_eq!(sp.transient_mode.as_deref(), Some("ejective"));
        assert_eq!(sp.ah_level, 0.0, "ejective must have silent glottalic lag");
        assert!(sp.vot_sec >= 0.030);
        // Should have silent lag closure after release
        assert!(
            res.plan.stop_closures.len() >= 2,
            "ejective lag closure on {}",
            ej_ipa
        );
    }

    // 2. All 5 clicks + click accompaniments + X-SAMPA conversion
    assert_eq!(xsampa_to_ipa(r"O\a |\a !\a =\a |\|\a"), "ʘa ǀa ǃa ǂa ǁa");
    for click_ipa in [
        "/ʘa/",
        "/ǀa/",
        "/ǃa/",
        "/ǂa/",
        "/ǁa/",
        "/k͡ǃa/",
        "/ɡ͡ǃa/",
        "/ŋ͡ǃa/",
        "/q͡ǃa/",
        "/ɡǃa/",
        "/ŋǃa/",
    ] {
        let res = compile_ipa_utterance(click_ipa, None);
        assert_eq!(res.meta.syllable_count, 1, "click {}", click_ipa);
        let syl = res.tokens[0].as_syllable().unwrap();
        assert_eq!(syl.onset.len(), 1, "click {} onset fused", click_ipa);
        let sp = resolve_ipa_consonant_spec(&syl.onset[0], VoiceGender::Female);
        assert_eq!(
            sp.transient_mode.as_deref(),
            Some("click"),
            "click mode on {}",
            click_ipa
        );
        assert!(sp.peak3.is_some(), "click 3rd peak on {}", click_ipa);
        assert!(
            res.plan
                .consonants
                .iter()
                .any(|c| c.transient_mode.as_deref() == Some("click")),
            "click descriptor emitted for {}",
            click_ipa
        );
    }
    let nas_click = parse_ipa_sequence("/ŋ͡ǃa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    let nas_click_sp = resolve_ipa_consonant_spec(&nas_click, VoiceGender::Female);
    assert!(nas_click_sp.voiced);
    assert!(nas_click_sp.w_nas >= 0.80);
    assert!(nas_click_sp.nas_zero_hz >= 3500.0);

    // 3. All 6 implosives with larynx-lowering crescendo murmur
    for imp in ["ɓ", "ɗ", "ᶑ", "ʄ", "ɠ", "ʛ"] {
        let s = format!("/{imp}a/");
        let res = compile_ipa_utterance(&s, None);
        let syl = res.tokens[0].as_syllable().unwrap();
        let sp = resolve_ipa_consonant_spec(&syl.onset[0], VoiceGender::Female);
        assert_eq!(sp.base, imp);
        assert!(sp.voiced);
        assert_eq!(sp.transient_mode.as_deref(), Some("implosive"));
        assert!(sp.implosive_crescendo_db.unwrap_or(0.0) >= 5.0);
        assert!(sp.f0_perturb_st > 0.0, "implosive {} raises onset F0", imp);
    }

    // 4. Epiglottals, labial-velars, missing pulmonics, and all 12 new affricates
    for exotic in [
        "/ʡa/",
        "/ʜa/",
        "/ʢa/",
        "/k͡pa/",
        "/ɡ͡ba/",
        "/ŋ͡ma/",
        "/ɱa/",
        "/ⱱa/",
        "/ɺa/",
        "/ɭa/",
        "/ʟa/",
        "/ʍa/",
        "/ɧa/",
        "/pfa/",
        "/bva/",
        "/ɖ͡ʐa/",
        "/t͡ɬa/",
        "/d͡ɮa/",
        "/c͡ça/",
        "/ɟ͡ʝa/",
        "/k͡xa/",
        "/ɡ͡ɣa/",
        "/t͡θa/",
        "/d͡ða/",
        "/q͡χa/",
    ] {
        let res = compile_ipa_utterance(exotic, None);
        assert_eq!(res.meta.syllable_count, 1, "exotic {}", exotic);
        assert!(res.plan.duration > 0.1);
        assert!(res.plan.knots.windows(2).all(|w| w[1].t > w[0].t));
    }
}

#[test]
fn test_p1_acoustics_nasals_laterals_diacritics_trills_geminates_and_prosody() {
    // 1. Velar & uvular nasal antiformants >= 3500 Hz (no longer collapsed to 720/640 Hz)
    for (sym, min_hz) in [("ŋ", 3500.0), ("ɴ", 3800.0)] {
        let seg = parse_ipa_sequence(&format!("/{sym}a/"), None)[0]
            .as_syllable()
            .unwrap()
            .onset[0]
            .clone();
        let sp = resolve_ipa_consonant_spec(&seg, VoiceGender::Female);
        assert!(
            sp.nas_zero_hz >= min_hz,
            "{} nas_zero_hz {} < {}",
            sym,
            sp.nas_zero_hz,
            min_hz
        );
    }

    // 2. Rhotic ɝ vs ɚ separation
    let er_open = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/ɝ/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    let er_mid = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/ɚ/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    assert!(
        er_open.formants[0] > er_mid.formants[0] + 40.0,
        "ɝ F1 ({}) should be lower/more open than ɚ F1 ({})",
        er_open.formants[0],
        er_mid.formants[0]
    );

    // 3. Nasalized vowel uses direct pole-zero + FN2
    let nas_v = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/bɔ̃/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    assert!(nas_v.nas_zero_direct);
    assert!(nas_v.nas_pole2_hz.is_some());
    assert!(nas_v.nas_zero2_hz.is_some());

    // 4. Place-specific lateral antiformant zeros (ɫ < l < ʎ)
    let lat_dark = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/ɫa/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    let lat_clear = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/la/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    let lat_pal = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/ʎa/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    assert!(lat_dark.lat_zero_hz.unwrap() < lat_clear.lat_zero_hz.unwrap());
    assert!(lat_clear.lat_zero_hz.unwrap() < lat_pal.lat_zero_hz.unwrap());

    // 5. Vowel & consonant diacritics (raised/lowered/more_rounded/ATR/RTR/voiced_override/nasal+lateral release)
    let a_plain = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/a/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    let a_raised = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/a\u{031D}/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    assert!(a_raised.formants[0] < a_plain.formants[0] - 40.0);

    let s_voiced = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/s\u{032C}a/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    assert!(s_voiced.voiced && s_voiced.hold_av >= 0.50);

    let d_nas_rel = parse_ipa_sequence("/dⁿa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    assert!(d_nas_rel.modifiers.nasal_release);
    let t_lat_rel = parse_ipa_sequence("/tˡa/", None)[0]
        .as_syllable()
        .unwrap()
        .onset[0]
        .clone();
    assert!(t_lat_rel.modifiers.lateral_release);

    // 6. Voiceless trill /r̥a/, geminate trill /rːa/, raised trill /r̝a/
    let vl_trill = compile_ipa_utterance("/r\u{0325}a/", None);
    let onset_end = vl_trill
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "onset")
        .unwrap()
        .xmax;
    assert!(
        vl_trill
            .plan
            .knots
            .iter()
            .filter(|k| k.t < onset_end - 0.002)
            .all(|k| k.av.unwrap_or(0.0) == 0.0),
        "Voiceless trill r̥ must have av == 0"
    );
    let gem_trill = compile_ipa_utterance("/rːa/", None);
    assert!(
        gem_trill.plan.stop_closures.len() >= 4,
        "Geminate trill rː should have >= 4 taps, got {}",
        gem_trill.plan.stop_closures.len()
    );
    let czech_r = compile_ipa_utterance("/r\u{031D}a/", None);
    assert!(
        czech_r
            .plan
            .consonants
            .iter()
            .any(|c| c.trill_mod_hz.is_some()),
        "Czech raised trill r̝ must emit trill-modulated frication"
    );

    // 7. Cross-syllable geminate CC merging (/ˈfat.to/ -> 1 burst, not 2)
    let gem_cc = compile_ipa_utterance("/ˈfat.to/", None);
    let t_bursts = gem_cc
        .plan
        .consonants
        .iter()
        .filter(|c| c.kind.as_deref() == Some("burst"))
        .count();
    assert_eq!(
        t_bursts, 1,
        "/ˈfat.to/ should merge coda-t + onset-t into a single burst"
    );

    // 8. SpanProsodyContext propagation (question rise + declination offset)
    let base_res = compile_ipa_utterance("/ba.na.na/", None);
    let q_res = compile_ipa_utterance(
        "/ba.na.na/",
        Some(&IpaCompileOverrides {
            prosody_context: Some(klatt_types::SpanProsodyContext {
                is_clause_initial: true,
                is_clause_final: true,
                declination_offset_st: 0.0,
                in_question: true,
                is_wh_question: false,
            }),
            ..Default::default()
        }),
    );
    let last_voiced_f0 = |r: &CompileIpaResult| {
        r.plan
            .knots
            .iter()
            .rev()
            .find(|k| k.av.unwrap_or(0.0) > 0.2)
            .and_then(|k| k.f0)
            .unwrap()
    };
    assert!(
        last_voiced_f0(&q_res) > last_voiced_f0(&base_res) + 15.0,
        "SpanProsodyContext in_question=true should raise clause-final F0"
    );
}

#[test]
fn test_p2_audio_critic_fixes_and_sussman_coarticulation() {
    // 1. Nasals: sharp place-specific zeros (/m/ ~1000, /n/ ~1800, /ŋ/ >= 3500 + high F2, /ɴ/ >= 3800)
    let nas_res = compile_ipa_utterance("/ma na ŋa ɴa/", None);
    assert_eq!(nas_res.meta.syllable_count, 4);
    assert!(
        nas_res
            .plan
            .knots
            .iter()
            .any(|k| k.nas_zero_direct == Some(true) && k.w_nas.unwrap_or(0.0) >= 0.85),
        "Nasal consonants must emit direct antiformants"
    );
    let ng_before_i = resolve_ipa_consonant_spec_for_voice(
        &parse_ipa_sequence("/ŋi/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        klatt_types::PhoneticsVoice::Female,
        1.0,
        Some([300.0, 2810.0, 3480.0, 4215.0]),
    );
    assert!(
        ng_before_i.locus[1] >= 1950.0,
        "Velar /ŋ/ before /i/ must keep high F2 (>= 1950 Hz), got {}",
        ng_before_i.locus[1]
    );

    // 2. Clicks: all 5 (including affricated ǀ and ǁ) emit high-crest click bursts + place separation
    for click_s in ["/k͡ʘa/", "/k͡ǀa/", "/k͡ǃa/", "/k͡ǂa/", "/k͡ǁa/"] {
        let r = compile_ipa_utterance(click_s, None);
        let click_burst = r.plan.consonants.iter().find(|c| {
            c.kind.as_deref() == Some("burst") && c.transient_mode.as_deref() == Some("click")
        });
        assert!(click_burst.is_some(), "Click burst missing on {}", click_s);
        assert!(
            click_burst.unwrap().burst_peak_mul.unwrap_or(0.0) >= 4.0,
            "Click burst_peak_mul should be >= 4.0 on {}",
            click_s
        );
    }

    // 3. Ejectives: dead-silent glottalic lag (-54 dB) + high burst_peak_mul + 3-way p/pʰ/pʼ contrast
    let ej = compile_ipa_utterance("/pʼa/", None);
    assert!(
        ej.plan
            .stop_closures
            .iter()
            .any(|c| c.atten_db == Some(-54.0)),
        "Ejective must emit dead-silent -54 dB glottalic lag closure"
    );

    // 4. Implosives: strong crescendo (>= 12 dB) + positive F0 jump >= 1.2 st
    let imp = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/ɓa/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    assert!(imp.implosive_crescendo_db.unwrap_or(0.0) >= 12.0);
    assert!(imp.f0_perturb_st >= 1.2);

    // 5. Pharyngeals / Epiglottals: high F1 constriction (>= 800 Hz female) + ~48-52 Hz aryepiglottic trill
    for ph in ["ʕ", "ʢ"] {
        let sp = resolve_ipa_consonant_spec(
            &parse_ipa_sequence(&format!("/{ph}a/"), None)[0]
                .as_syllable()
                .unwrap()
                .onset[0],
            VoiceGender::Female,
        );
        assert!(
            sp.locus[0] >= 800.0,
            "{ph} must have high F1 constriction, got {}",
            sp.locus[0]
        );
        if ph == "ʕ" {
            assert!(
                sp.locus[1] >= 1400.0,
                "ʕ F2 must be >= 1400 Hz to avoid [wa], got {}",
                sp.locus[1]
            );
        }
        assert!(
            sp.trill_mod_hz.unwrap_or(0.0) >= 45.0,
            "{ph} must have ~45-55 Hz aryepiglottic trill"
        );
    }

    // 6. Lateral fricatives/affricates: deep zero_depth_db (-18.5 dB) + [l] lateral release glide
    let lat_f = compile_ipa_utterance("/ɬa/", None);
    assert!(lat_f
        .plan
        .consonants
        .iter()
        .any(|c| c.zero_depth_db == Some(-18.5)));
    assert!(lat_f
        .plan
        .knots
        .iter()
        .any(|k| k.w_lat.unwrap_or(0.0) >= 0.80));

    // 7. Labial-velars k͡p/ɡ͡b emit dual bursts; retroflex ʈ has deep F3 dip (< 1900 Hz)
    let kp_res = compile_ipa_utterance("/k͡pa/", None);
    assert!(
        kp_res
            .plan
            .consonants
            .iter()
            .filter(|c| c.kind.as_deref() == Some("burst"))
            .count()
            >= 2,
        "k͡p must emit dual velar+labial bursts"
    );
    let retro_t = resolve_ipa_consonant_spec(
        &parse_ipa_sequence("/ʈa/", None)[0]
            .as_syllable()
            .unwrap()
            .onset[0],
        VoiceGender::Female,
    );
    assert!(retro_t.locus[2] <= 1900.0, "ʈ F3 dip should be <= 1900 Hz");

    // 8. Isolated vowel hiatus V#V dips AV cleanly + vowel separation (y F2 > 2200, ɯ/ɤ unrounded F2 >= 1500)
    let vow_res = compile_ipa_utterance("/a i u/", None);
    let min_mid_av = vow_res
        .plan
        .knots
        .iter()
        .filter(|k| k.t > 0.15 && k.t < vow_res.plan.duration - 0.15)
        .map(|k| k.av.unwrap_or(1.0))
        .fold(1.0_f64, f64::min);
    assert!(
        min_mid_av < 0.20,
        "Space-separated isolated vowels must have hiatus AV dip"
    );
    let vy = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/y/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    let vw = resolve_ipa_vowel_target(
        &parse_ipa_sequence("/ɯ/", None)[0]
            .as_syllable()
            .unwrap()
            .nucleus,
        VoiceGender::Female,
    );
    assert!(vy.formants[1] >= 2250.0);
    assert!(vw.formants[1] >= 1500.0);

    // 9. P2 Dynamic peak1_end/peak2_end coarticulation + CˤV vowel-spanning pharyngealization spread
    let su = compile_ipa_utterance("/su/", None);
    assert!(
        su.plan
            .consonants
            .iter()
            .any(|c| c.peak1_end.is_some() && c.peak1_end.unwrap() < c.peak1.unwrap()),
        "Fricative /s/ before rounded /u/ must lower peak1_end"
    );
    let plain_ta = compile_ipa_utterance("/ta/", None);
    let emph_ta = compile_ipa_utterance("/tˤa/", None);
    let mid_f2 = |r: &CompileIpaResult| r.plan.knots[r.plan.knots.len() / 2].f2.unwrap();
    assert!(
        mid_f2(&emph_ta) < mid_f2(&plain_ta) - 100.0,
        "Pharyngealized /tˤa/ must spread emphatic F2 lowering across the vowel"
    );
}

#[test]
fn test_reject_unknown_ipa_symbols_in_tokenizer_and_compiler() {
    // 1. Digits '6'..='9' are not valid Chao tone digits and must be rejected instead of becoming phantom [t]
    for bad in ["/ma6/", "/ma7/", "/ma8/", "/ma9/"] {
        let err = try_parse_ipa_sequence(bad, None)
            .expect_err(&format!("Expected Err for invalid digit in {bad}"));
        assert!(
            err.contains("Unknown IPA symbol"),
            "Unexpected error message for {bad}: {err}"
        );
        assert!(
            try_compile_ipa_utterance(bad, None).is_err(),
            "Expected try_compile_ipa_utterance Err for {bad}"
        );
        // Infallible wrappers stay panic-free
        assert!(parse_ipa_sequence(bad, None).is_empty());
        let fallback = compile_ipa_utterance(bad, None);
        assert!(fallback.tokens.is_empty());
    }

    // 2. Optional-segment parentheses '(' and ')' must be rejected
    for bad in ["/p(h)a/", "/(t)a/", "/ma)/"] {
        let err = try_parse_ipa_sequence(bad, None)
            .expect_err(&format!("Expected Err for parentheses in {bad}"));
        assert!(
            err.contains('(') || err.contains(')'),
            "Error should name the offending parenthesis for {bad}: {err}"
        );
        assert!(try_compile_ipa_utterance(bad, None).is_err());
    }

    // 3. Stray punctuation/symbols must be rejected
    for (bad, sym) in [
        ("/ma@/", "@"),
        ("/ma#/", "#"),
        ("/ma$/", "$"),
        ("/ma%/", "%"),
    ] {
        let err = try_parse_ipa_sequence(bad, None)
            .expect_err(&format!("Expected Err for stray symbol in {bad}"));
        assert!(
            err.contains(sym),
            "Error should name offending symbol '{sym}' for {bad}: {err}"
        );
        assert!(try_compile_ipa_utterance(bad, None).is_err());
    }

    // 4. Uppercase X-SAMPA letters under default Auto format must be rejected with an X-SAMPA hint,
    //    while explicit IpaInputFormat::Xsampa must continue to parse and compile normally.
    let err_xsampa_auto = try_parse_ipa_sequence("bO~ZuR", None)
        .expect_err("Expected Err for uppercase X-SAMPA under Auto format");
    assert!(
        err_xsampa_auto.contains("'O'"),
        "Error should name offending uppercase letter 'O': {err_xsampa_auto}"
    );
    assert!(
        err_xsampa_auto.contains("xsampa"),
        "Error should suggest format: \"xsampa\": {err_xsampa_auto}"
    );
    assert!(try_compile_ipa_utterance("bO~ZuR", None).is_err());

    let xsampa_opts = IpaParseOptions {
        format: Some(IpaInputFormat::Xsampa),
        ..IpaParseOptions::default()
    };
    let xsampa_toks = try_parse_ipa_sequence("bO~ZuR", Some(&xsampa_opts))
        .expect("Explicit IpaInputFormat::Xsampa should parse bO~ZuR");
    assert!(!xsampa_toks.is_empty());
    let xsampa_ov = IpaCompileOverrides {
        format: Some(IpaInputFormat::Xsampa),
        ..IpaCompileOverrides::default()
    };
    assert!(try_compile_ipa_utterance("bO~ZuR", Some(&xsampa_ov)).is_ok());

    // 5. Tie-bar fusion (e.g. t͡s, ŋ͡ǃ) must remain valid
    for valid in ["/t͡sa/", "/ŋ͡ǃa/"] {
        let toks = try_parse_ipa_sequence(valid, None)
            .unwrap_or_else(|e| panic!("Expected {valid} to parse cleanly, got Err: {e}"));
        assert_eq!(toks.len(), 1);
        assert!(try_compile_ipa_utterance(valid, None).is_ok());
    }

    // 6. Pre-built tokens with unknown consonant bases must be rejected by try_compile_ipa_from_tokens,
    //    while compile_ipa_from_tokens remains panic-free.
    assert!(acoustic_map::try_normalize_consonant_base("6").is_none());
    assert!(acoustic_map::try_normalize_consonant_base("(").is_none());
    assert!(acoustic_map::try_normalize_consonant_base("X").is_none());
    assert_eq!(
        acoustic_map::try_normalize_consonant_base("t").as_deref(),
        Some("t")
    );
    assert_eq!(
        acoustic_map::try_normalize_consonant_base("t͡s").as_deref(),
        Some("ts")
    );
    assert_eq!(
        acoustic_map::try_normalize_consonant_base("ŋ͡ǃ").as_deref(),
        Some("ǃ")
    );

    let mut bad_tokens = try_parse_ipa_sequence("/pa/", None).expect("valid /pa/");
    if let ParsedIpaToken::Syllable(ref mut syl) = bad_tokens[0] {
        syl.onset[0].base = "6".to_string();
        syl.onset[0].raw = "6".to_string();
    }
    let err_prebuilt = try_compile_ipa_from_tokens(&bad_tokens, None)
        .expect_err("Expected Err for pre-built token with unknown consonant base '6'");
    assert!(
        err_prebuilt.contains("'6'"),
        "Error should name unknown consonant base '6': {err_prebuilt}"
    );
    // Infallible wrapper stays panic-free
    let _silent = compile_ipa_from_tokens(&bad_tokens, None);
}
