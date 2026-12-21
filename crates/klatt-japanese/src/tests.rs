use super::*;
use klatt_types::{PhoneticsVoice, VoiceGender, VowelFormantShift};
use std::sync::Mutex;

static LEXICON_TEST_LOCK: Mutex<()> = Mutex::new(());

fn interp_knot(
    knots: &[klatt_types::SynthesisKnot],
    t: f64,
    f: impl Fn(&klatt_types::SynthesisKnot) -> f64,
) -> f64 {
    if knots.is_empty() {
        return 0.0;
    }
    if t <= knots[0].t {
        return f(&knots[0]);
    }
    for w in knots.windows(2) {
        let a = &w[0];
        let b = &w[1];
        if t >= a.t && t <= b.t {
            let span = (b.t - a.t).max(1e-9);
            let u = (t - a.t) / span;
            return f(a) + (f(b) - f(a)) * u;
        }
    }
    f(knots.last().unwrap())
}

fn assert_strict_ground_truth(gt: &klatt_types::GroundTruth, plan_duration: f64, label: &str) {
    assert!(
        (gt.duration - plan_duration).abs() < 1e-9,
        "{label}: duration mismatch"
    );
    assert!(gt.duration > 0.15, "{label}: duration too short");

    assert!(!gt.syllables.is_empty(), "{label}: syllables empty");
    assert!(gt.syllables[0].xmin.abs() < 1e-9);
    assert!((gt.syllables.last().unwrap().xmax - gt.duration).abs() < 1e-6);
    for (i, cur) in gt.syllables.iter().enumerate() {
        assert!(cur.xmax > cur.xmin && cur.xmin.is_finite() && cur.xmax.is_finite());
        if i > 0 {
            let prev = &gt.syllables[i - 1];
            assert!((cur.xmin - prev.xmax).abs() < 1e-6);
        }
    }

    assert!(!gt.phones.is_empty(), "{label}: phones empty");
    assert!(gt.phones[0].xmin.abs() < 1e-9);
    assert!((gt.phones.last().unwrap().xmax - gt.duration).abs() < 1e-6);
    for (i, p) in gt.phones.iter().enumerate() {
        assert!(p.xmax > p.xmin && p.xmin.is_finite() && p.xmax.is_finite());
        if i > 0 {
            let prev = &gt.phones[i - 1];
            assert!((p.xmin - prev.xmax).abs() < 1e-6);
            assert!(!(p.role == "silence" && prev.role == "silence"));
        }
    }

    for w in gt.events.windows(2) {
        assert!(w[1].t >= w[0].t);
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
    assert_eq!(guide_labels, audible_labels);
}

#[test]
fn test_presets_and_acoustic_tables_completeness() {
    // P3-b AbS calibrated Tokyo Japanese /ɯᵝ/ (female & male)
    let u_fem = japanese_vowel_formant("u").expect("expected female u formant");
    assert!((u_fem[0] - 346.0).abs() < 1e-9 && (u_fem[1] - 1495.0).abs() < 1e-9);
    let u_male =
        japanese_vowel_formant_by_gender(VoiceGender::Male, "u").expect("expected male u formant");
    assert!((u_male[0] - 309.0).abs() < 1e-9 && (u_male[1] - 1280.0).abs() < 1e-9);

    for v in [
        "a",
        "i",
        "u",
        "e",
        "o",
        "u_coronal",
        "u_palatal",
        "N_m",
        "N_n",
        "N_np",
        "N_ng",
        "N_ng_i",
        "N_uvular",
    ] {
        assert!(japanese_vowel_formant(v).is_some());
    }

    assert_eq!(
        japanese_consonant_spec_female("kj").unwrap().phone_label,
        "kʲ"
    );
    assert_eq!(
        japanese_consonant_spec_female("ɕ").unwrap().phone_label,
        "ɕ"
    );
    assert_eq!(
        japanese_consonant_spec_female("tɕ").unwrap().phone_label,
        "tɕ"
    );
    assert_eq!(
        japanese_consonant_spec_female("ɲ").unwrap().phone_label,
        "ɲ"
    );
    assert_eq!(
        japanese_consonant_spec_female("ç").unwrap().phone_label,
        "ç"
    );
    assert_eq!(
        japanese_consonant_spec_female("ɸ").unwrap().phone_label,
        "ɸ"
    );
    assert_eq!(
        japanese_consonant_spec_female("v").unwrap().phone_label,
        "v"
    );
    let tap = japanese_consonant_spec_female("ɾ").unwrap();
    assert_eq!(tap.kind, JapaneseConsonantType::Tap);
    let tap_loc = tap.locus.unwrap();
    assert!(tap_loc[1] >= 1850.0 && tap_loc[2] >= 2800.0);

    assert_eq!(select_consonant_spec_key("k", "u"), "k_u");
    assert_eq!(select_consonant_spec_key("ɾ", "i"), "ɾ_i");
    assert_eq!(select_vowel_key("s", "u"), "u_coronal");
    assert_eq!(select_vowel_key("ɕ", "u"), "u_palatal");
    assert_eq!(select_vowel_key("kj", "a"), "a_palatal");
    assert_eq!(select_vowel_key("tɕ", "o"), "o_palatal");

    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();
    let presets = japanese_presets();
    assert_eq!(presets.len(), 6);
    let mut total_items = 0usize;
    for grp in presets {
        assert!(!grp.group.is_empty());
        assert!(grp.description.is_some());
        assert!(grp.items.len() >= 3);
        for item in grp.items {
            total_items += 1;
            let compiled = compile_japanese_utterance(item.kana, None);
            assert_strict_ground_truth(&compiled.ground_truth, compiled.plan.duration, item.id);
        }
    }
    assert_eq!(total_items, 20);
}

#[test]
fn test_hiragana_katakana_romaji_sokuon_choon_yoon_and_explicit_accents() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let hira = parse_japanese_sequence("さくら");
    let kata = parse_japanese_sequence("サクラ");
    let rom_hira: Vec<&str> = hira
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| s.romaji.as_str())
        .collect();
    let rom_kata: Vec<&str> = kata
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| s.romaji.as_str())
        .collect();
    assert_eq!(rom_hira, vec!["sa", "ku", "ra"]);
    assert_eq!(rom_hira, rom_kata);
    let mora_sum: usize = hira
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| s.mora_count)
        .sum();
    assert_eq!(mora_sum, 3);

    let tokyo = compile_japanese_utterance("とうきょう", None);
    assert_eq!(tokyo.meta.syllable_count, 2);
    assert_eq!(tokyo.meta.mora_count, 4);

    let coffee = compile_japanese_utterance("コーヒー", None);
    assert_eq!(coffee.meta.syllable_count, 2);
    assert_eq!(coffee.meta.mora_count, 4);
    assert_eq!(coffee.tokens[0].as_syllable().unwrap().word_accent, 3);

    let kite = compile_japanese_utterance("来て", None);
    let kitte = compile_japanese_utterance("切手", None);
    assert_eq!(kite.meta.mora_count, 2);
    assert_eq!(kitte.meta.mora_count, 3);
    assert!(kitte.tokens[1].as_syllable().unwrap().geminate);
    let kite_cl = kite.plan.stop_closures[1].end - kite.plan.stop_closures[1].start;
    let kitte_cl = kitte.plan.stop_closures[1].end - kitte.plan.stop_closures[1].start;
    assert!(kitte_cl > kite_cl * 2.4);
    let kitte_releases: Vec<_> = kitte
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "stop_release")
        .collect();
    let vot_ms = (kitte_releases[1].xmax - kitte_releases[1].xmin) * 1000.0;
    assert!((11.5..=17.5).contains(&vot_ms));

    let obasan = compile_japanese_utterance("おばさん", None);
    let obaasan = compile_japanese_utterance("おばあさん", None);
    assert_eq!(obasan.meta.mora_count, 4);
    assert_eq!(obaasan.meta.mora_count, 5);
    let short_a = obasan
        .ground_truth
        .phones
        .iter()
        .find(|p| p.text == "a")
        .unwrap();
    let long_a = obaasan
        .ground_truth
        .phones
        .iter()
        .find(|p| p.text == "aː")
        .unwrap();
    assert!(long_a.xmax - long_a.xmin > (short_a.xmax - short_a.xmin) * 1.65);

    let hepburn = parse_japanese_sequence("sha chi tsu fu tōkyō");
    let kunrei = parse_japanese_sequence("sya ti tu hu toukyou");
    let sig_h: Vec<String> = hepburn
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| format!("{}:{}:{}", s.cons, s.vowel, s.mora_count))
        .collect();
    let sig_k: Vec<String> = kunrei
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| format!("{}:{}:{}", s.cons, s.vowel, s.mora_count))
        .collect();
    assert_eq!(sig_h, sig_k);

    for marker_input in ["は'し", "は↓し", "はꜜし", "ha'shi", "ha↓shi", "haꜜshi"] {
        let moras = parse_word_to_moras(marker_input);
        assert_eq!(moras.len(), 2);
        assert_eq!(moras[0].word_accent, 1);
        assert_eq!(moras[0].mora_pitches, vec![JapanesePitchLabel::HStar]);
        assert_eq!(moras[1].mora_pitches, vec![JapanesePitchLabel::L]);
    }

    let digraphs = [
        "シェ", "ジェ", "チェ", "ツァ", "ツィ", "ツェ", "ツォ", "ティ", "ディ", "トゥ", "ドゥ",
        "ファ", "フィ", "フェ", "フォ", "ウィ", "ウェ", "ウォ",
    ];
    let dg_res = compile_japanese_utterance(&digraphs.join(" "), None);
    let dg_syls: Vec<&str> = dg_res
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.text.is_empty())
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(dg_syls, digraphs);

    let vio = compile_japanese_utterance("ヴァイオリン", None);
    let first_ph = vio
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role != "silence")
        .unwrap();
    assert_eq!(first_ph.text, "v");
    assert_eq!(first_ph.role, "voiced_fricative");
    assert_eq!(vio.plan.stop_closures.len(), 0);
}

#[test]
fn test_four_way_moraic_nasal_allophones() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    assert_eq!(
        resolve_moraic_nasal_allophone(Some("p"), Some("o")).phone_label,
        "m"
    );
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("v"), Some("a")).phone_label,
        "m"
    );
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("n"), Some("a")).phone_label,
        "n"
    );
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("tɕ"), Some("i")).vowel_key,
        "N_np"
    );
    let ng_front = resolve_moraic_nasal_allophone(Some("k"), Some("i"));
    let ng_back = resolve_moraic_nasal_allophone(Some("g"), Some("a"));
    assert_eq!(ng_front.phone_label, "ŋ");
    assert_eq!(ng_front.vowel_key, "N_ng_i");
    assert_eq!(ng_back.phone_label, "ŋ");
    assert_eq!(ng_back.vowel_key, "N_ng");
    assert_eq!(resolve_moraic_nasal_allophone(None, None).phone_label, "ɰ̃");
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("zero"), Some("a")).phone_label,
        "ɰ̃"
    );

    let four_way = compile_japanese_utterance("さんぽ / あんない / てんき / にほん", None);
    assert_strict_ground_truth(&four_way.ground_truth, four_way.plan.duration, "4way-N");
    let nasals: Vec<&str> = four_way
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "moraic_nasal")
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(nasals, vec!["m", "n", "ŋ", "ɰ̃"]);

    let conv = compile_japanese_utterance("コンヴァート", None);
    let n_ph = conv
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "moraic_nasal")
        .unwrap();
    assert_eq!(n_ph.text, "m");
}

#[test]
fn test_high_vowel_devoicing_and_ah_isolation() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    for word in ["すき", "きた", "です", "好きです"] {
        let on_ov = JapaneseCompileOverrides {
            voice: Some(PhoneticsVoice::Female),
            devoicing: Some(true),
            seed: Some(77),
            ..Default::default()
        };
        let off_ov = JapaneseCompileOverrides {
            voice: Some(PhoneticsVoice::Female),
            devoicing: Some(false),
            seed: Some(77),
            ..Default::default()
        };
        let on_res = compile_japanese_utterance(word, Some(&on_ov));
        let off_res = compile_japanese_utterance(word, Some(&off_ov));

        assert!(on_res.meta.devoicing);
        assert!(!off_res.meta.devoicing);

        let dev_on: Vec<_> = on_res
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "devoiced_vowel")
            .collect();
        let dev_off_cnt = off_res
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "devoiced_vowel")
            .count();
        let expected_cnt = if word == "好きです" { 2 } else { 1 };
        assert_eq!(
            dev_on.len(),
            expected_cnt,
            "word={word}, tokens={:?}",
            on_res.tokens
        );
        assert_eq!(dev_off_cnt, 0);
        assert!(on_res
            .ground_truth
            .events
            .iter()
            .any(|e| e.kind == "元音清化"));

        for dp in dev_on {
            let inner_knots: Vec<_> = on_res
                .plan
                .knots
                .iter()
                .filter(|k| k.t >= dp.xmin && k.t <= dp.xmax)
                .collect();
            assert!(!inner_knots.is_empty());
            assert!(inner_knots.iter().all(|k| k.av.unwrap_or(0.0) == 0.0));
            let max_ah = inner_knots
                .iter()
                .map(|k| k.ah.unwrap_or(0.0))
                .fold(0.0_f64, f64::max);
            assert!(max_ah >= 0.14);
        }

        for ph in &on_res.ground_truth.phones {
            if ph.role == "vowel" {
                for k in &on_res.plan.knots {
                    if k.t > ph.xmin - 0.0054 && k.t < ph.xmax + 0.0054 {
                        assert_eq!(k.ah.unwrap_or(0.0), 0.0);
                    }
                }
            }
        }
    }
}

#[test]
fn test_lexicon_kanji_particles_catathesis_and_custom_extension() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let get_pitches = |text: &str| -> Vec<String> {
        compile_japanese_utterance(text, None)
            .ground_truth
            .syllables
            .into_iter()
            .filter(|s| !s.text.is_empty())
            .map(|s| s.pitch.unwrap_or_default())
            .collect()
    };
    assert_eq!(get_pitches("箸が"), vec!["H*", "L", "L"]);
    assert_eq!(get_pitches("橋が"), vec!["L", "H*", "L"]);
    assert_eq!(get_pitches("端が"), vec!["L", "H", "H"]);
    assert_eq!(get_pitches("桜が"), vec!["L", "H", "H", "H"]);

    let kon = compile_japanese_utterance("こんにちは", None);
    let kon_rom: Vec<String> = kon
        .ground_truth
        .syllables
        .into_iter()
        .filter(|s| !s.text.is_empty())
        .map(|s| s.romaji.unwrap_or_default())
        .collect();
    assert_eq!(kon_rom, vec!["ko", "n", "ni", "chi", "wa"]);

    let multi_ap = compile_japanese_utterance("富士山と東京の天気はいいです", None);
    let ds_levels: Vec<f64> = multi_ap
        .tokens
        .iter()
        .filter_map(|t| t.as_syllable())
        .filter(|s| s.is_ap_initial)
        .map(|s| s.downstep_level)
        .collect();
    #[cfg(not(feature = "jpreprocess-embedded"))]
    assert_eq!(ds_levels, vec![0.0, 1.0, 1.0, 2.0]);
    #[cfg(feature = "jpreprocess-embedded")]
    {
        assert!(ds_levels.len() >= 3);
        assert_eq!(ds_levels[0], 0.0);
        assert!(ds_levels.iter().all(|&d| (d - d.round()).abs() < 1e-9));
    }

    #[cfg(not(feature = "jpreprocess-embedded"))]
    {
        let err = try_compile_japanese_utterance("音声学", None).unwrap_err();
        assert!(err.contains("暂不支持该日语汉字"));
    }
    #[cfg(feature = "jpreprocess-embedded")]
    {
        let ok = try_compile_japanese_utterance("音声学", None).unwrap();
        assert_eq!(ok.meta.mora_count, 6);
    }

    register_japanese_lexicon(|surface| match surface {
        "音声学" => Some(("おんせいがく", 3).into()),
        "音響" => Some(("オンキョウ", 0).into()),
        "京都" => Some(("きょうと", 1).into()),
        "図書館" => Some("としょかん".into()),
        _ => None,
    });
    let onseigaku = compile_japanese_utterance("音声学", None);
    assert_eq!(onseigaku.meta.mora_count, 6);
    assert_eq!(onseigaku.tokens[0].as_syllable().unwrap().word_accent, 3);
    let mixed = compile_japanese_utterance("図書館に行きます", None);
    assert_eq!(mixed.meta.mora_count, 9);

    clear_japanese_lexicon();
    assert!(!has_japanese_lexicon());

    register_japanese_lexicon_entry("音声学", ("おんせいがく", 3));
    let both = compile_japanese_utterance("千本桜と音声学", None);
    assert!(both.meta.mora_count >= 12);
    clear_japanese_lexicon();
}

#[test]
fn test_route3_accentual_phrase_breath_arch_and_post_nuclear_softening() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let ov = JapaneseCompileOverrides {
        voice: Some(PhoneticsVoice::Female),
        seed: Some(20_261_205),
        ..Default::default()
    };
    let ja_res = compile_japanese_utterance("千本桜の夜に、いのちが静かにひかる。", Some(&ov));
    assert_strict_ground_truth(&ja_res.ground_truth, ja_res.plan.duration, "route3-ja");

    for (i, k) in ja_res.plan.knots.iter().enumerate() {
        if i > 0 {
            assert!(k.t > ja_res.plan.knots[i - 1].t);
        }
        assert_eq!(k.creak.unwrap_or(0.0), 0.0);
    }

    let syls: Vec<_> = ja_res
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .collect();
    let max_av_in = |s: &klatt_types::GroundTruthSyllable| -> f64 {
        ja_res
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= s.xmin && k.t <= s.xmax && k.av.unwrap_or(0.0) > 0.2)
            .map(|k| k.av.unwrap_or(0.0))
            .fold(0.0_f64, f64::max)
    };
    let mean_tilt_in = |s: &klatt_types::GroundTruthSyllable| -> f64 {
        let vals: Vec<f64> = ja_res
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= s.xmin && k.t <= s.xmax && k.av.unwrap_or(0.0) > 0.2)
            .map(|k| k.tilt_db.unwrap_or(0.0))
            .collect();
        vals.iter().sum::<f64>() / (vals.len().max(1) as f64)
    };

    let za_star = syls[4];
    let ra_post = syls[6];
    let no_post = syls[7];
    assert_eq!(za_star.pitch.as_deref(), Some("H*"));
    assert_eq!(ra_post.pitch.as_deref(), Some("L"));

    let za_to_ra_drop_db = 20.0 * (max_av_in(za_star) / max_av_in(ra_post)).log10();
    let za_to_no_drop_db = 20.0 * (max_av_in(za_star) / max_av_in(no_post)).log10();
    assert!((1.2..=3.2).contains(&za_to_ra_drop_db) && za_to_no_drop_db >= 1.2);
    assert!(mean_tilt_in(za_star) <= -1.4 && mean_tilt_in(ra_post) - mean_tilt_in(syls[0]) >= 1.1);

    let i_star = syls[11];
    let ga_post = syls[14];
    assert_eq!(i_star.pitch.as_deref(), Some("H*"));
    assert!(20.0 * (max_av_in(i_star) / max_av_in(ga_post)).log10() >= 1.2);
    assert!(mean_tilt_in(ga_post) >= mean_tilt_in(i_star) + 3.5);

    let pre_pos = compile_japanese_utterance("きょうは、な'みだ", None);
    let pause_syl = pre_pos
        .ground_truth
        .syllables
        .iter()
        .enumerate()
        .find(|&(i, s)| i > 0 && s.text.is_empty() && s.xmax - s.xmin >= 0.12)
        .unwrap();
    let next_syl = &pre_pos.ground_truth.syllables[pause_syl.0 + 1];
    let f0_pre25 = interp_knot(&pre_pos.plan.knots, pause_syl.1.xmax - 0.025, |k| {
        k.f0.unwrap_or(0.0)
    });
    let f0_onset = interp_knot(&pre_pos.plan.knots, next_syl.xmin + 0.005, |k| {
        k.f0.unwrap_or(0.0)
    });
    let diff_cents = (1200.0 * (f0_onset / f0_pre25).log2()).abs();
    assert!(diff_cents <= 30.0);
    assert!(f0_pre25 > pre_pos.meta.f0_ref * 1.08);
}

#[test]
fn test_senbonzakura_singing_lyric_mora_splitting_and_overrides() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let sen = parse_word_to_moras("せん");
    assert_eq!(sen.len(), 2);
    assert_eq!(sen[0].unit_type, JapaneseUnitType::Cv);
    assert_eq!((sen[0].cons.as_str(), sen[0].vowel.as_str()), ("s", "e"));
    assert_eq!(sen[1].unit_type, JapaneseUnitType::N);

    let bon = parse_word_to_moras("ぼん");
    assert_eq!(bon.len(), 2);
    assert_eq!((bon[0].cons.as_str(), bon[0].vowel.as_str()), ("b", "o"));
    assert_eq!(bon[1].unit_type, JapaneseUnitType::N);

    let za = parse_word_to_moras("ざ");
    assert_eq!(za.len(), 1);
    assert_eq!((za[0].cons.as_str(), za[0].vowel.as_str()), ("dz", "a"));

    let ku = parse_word_to_moras("く");
    assert_eq!(ku.len(), 1);
    assert_eq!((ku[0].cons.as_str(), ku[0].vowel.as_str()), ("k", "u"));

    let ra = parse_word_to_moras("ら");
    assert_eq!(ra.len(), 1);
    assert_eq!((ra[0].cons.as_str(), ra[0].vowel.as_str()), ("ɾ", "a"));

    let dai = parse_word_to_moras("だい");
    assert_eq!(dai.len(), 2);
    assert_eq!((dai[0].cons.as_str(), dai[0].vowel.as_str()), ("d", "a"));
    assert_eq!((dai[1].cons.as_str(), dai[1].vowel.as_str()), ("zero", "i"));
    assert!(!dai[0].long);

    let tan = parse_word_to_moras("たん");
    assert_eq!(tan.len(), 2);
    assert_eq!((tan[0].cons.as_str(), tan[0].vowel.as_str()), ("t", "a"));
    assert_eq!(tan[1].unit_type, JapaneseUnitType::N);

    let fu = parse_word_to_moras("ふ");
    assert_eq!(fu.len(), 1);
    assert_eq!((fu[0].cons.as_str(), fu[0].vowel.as_str()), ("ɸ", "u"));

    let te_cut = parse_word_to_moras("てっ");
    assert_eq!(te_cut.len(), 1);
    assert_eq!(
        (te_cut[0].cons.as_str(), te_cut[0].vowel.as_str()),
        ("t", "e")
    );
    assert!(te_cut[0].glottal_cut);
    assert_eq!(te_cut[0].kana, "てっ");

    let ki = parse_word_to_moras("き");
    assert_eq!(ki.len(), 1);
    assert_eq!((ki[0].cons.as_str(), ki[0].vowel.as_str()), ("k", "i"));

    let slow = compile_japanese_utterance(
        "千本桜の夜に、切手を買って東京へ行く。",
        Some(&JapaneseCompileOverrides {
            speed: Some(0.5),
            voice: Some(PhoneticsVoice::Male),
            vowel_formant_shift: Some(VowelFormantShift {
                f1_scale: Some(1.05),
                f2_scale: Some(0.98),
                f3_scale: Some(1.02),
            }),
            ..Default::default()
        }),
    );
    let fast = compile_japanese_utterance(
        "千本桜の夜に、切手を買って東京へ行く。",
        Some(&JapaneseCompileOverrides {
            speed: Some(2.5),
            voice: Some(PhoneticsVoice::Male),
            ..Default::default()
        }),
    );
    assert!(slow.plan.duration > fast.plan.duration * 3.0);
    assert_strict_ground_truth(&slow.ground_truth, slow.plan.duration, "senbon-0.5x");
    assert_strict_ground_truth(&fast.ground_truth, fast.plan.duration, "senbon-2.5x");
}

#[test]
fn test_public_api_contract_signatures() {
    let f_compile: fn(&str, Option<&JapaneseCompileOverrides>) -> CompileJapaneseResult =
        compile_japanese_utterance;
    let f_parse_seq: fn(&str) -> Vec<ParsedJapaneseToken> = parse_japanese_sequence;
    let f_parse_moras: fn(&str) -> Vec<JapaneseSyllableToken> = parse_word_to_moras;
    let f_nasal: fn(Option<&str>, Option<&str>) -> MoraicNasalAllophone =
        resolve_moraic_nasal_allophone;
    let f_vf: fn(&str) -> Option<[f64; 4]> = japanese_vowel_formant;
    let f_cs: fn(&str) -> Option<&'static JapaneseConsonantSpec> = japanese_consonant_spec_female;
    let f_c_key: fn(&str, &str) -> &'static str = select_consonant_spec_key;
    let f_v_key: fn(&str, &str) -> &'static str = select_vowel_key;
    let f_presets: fn() -> &'static [JapanesePresetGroup] = japanese_presets;

    let res = f_compile("さくら", None);
    let _: &CompileJapaneseMeta = &res.meta;
    let _: JapanesePitchLabel = JapanesePitchLabel::HStar;
    let _: JapaneseConsonantType = JapaneseConsonantType::Tap;
    let _: &JapanesePresetItem = &f_presets()[0].items[0];
    assert_eq!(f_parse_seq("さくら").len(), 3);
    assert_eq!(f_parse_moras("せん").len(), 2);
    assert_eq!(f_nasal(Some("b"), Some("o")).phone_label, "m");
    assert!(f_vf("u").is_some());
    assert!(f_cs("ɸ").is_some());
    assert_eq!(f_c_key("k", "u"), "k_u");
    assert_eq!(f_v_key("ɕ", "a"), "a_palatal");
}

#[test]
fn test_p0_particles_ha_he_compound_and_false_positive_guard() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let romajis = |text: &str| -> Vec<String> {
        parse_japanese_sequence(text)
            .into_iter()
            .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
            .collect()
    };

    // 1-mora stems + は/へ
    assert_eq!(romajis("木は"), vec!["ki", "wa"]);
    assert_eq!(romajis("手は"), vec!["te", "wa"]);
    assert_eq!(romajis("目は"), vec!["me", "wa"]);
    assert_eq!(romajis("葉は"), vec!["ha", "wa"]);

    // Common & Katakana nouns + は/へ
    assert_eq!(romajis("ねこは"), vec!["ne", "ko", "wa"]);
    assert_eq!(romajis("パソコンは"), vec!["pa", "so", "ko", "n", "wa"]);
    assert_eq!(romajis("コーヒーへ"), vec!["koo", "hii", "e"]);

    // Lexical は vs particle は
    let haha = romajis("母は花が好きです");
    assert_eq!(&haha[0..3], &["ha", "ha", "wa"]);
    assert_eq!(&haha[3..5], &["ha", "na"]);

    // Compound particle `へは` -> `e-wa`
    let hewa = romajis("東京へは新幹線で行きます");
    let e_wa_found = hewa.windows(2).any(|w| w[0] == "e" && w[1] == "wa");
    assert!(e_wa_found, "expected e-wa in {hewa:?}");

    // Sentence-medial `ではありません` -> `de-wa-...`
    let dewa = romajis("ではありません");
    assert_eq!(&dewa[0..2], &["de", "wa"], "expected de-wa in {dewa:?}");

    // False-positive guard: explicit accent earlier in word (`い'ろは`) stays lexical `ha`
    assert_eq!(romajis("い'ろは"), vec!["i", "ro", "ha"]);
}

#[test]
fn test_p0_kanji_compounds_long_vowels_hiatus_and_numbers() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    // Known Kanji compounds resolve even in zero-dep mode
    for compound in ["東京駅", "桜花", "秋風"] {
        let res = compile_japanese_utterance(compound, None);
        assert_strict_ground_truth(&res.ground_truth, res.plan.duration, compound);
    }

    // `そう思います` / `思う`: `思う` must NOT merge `o+u` into `oː`
    let omou = parse_japanese_sequence("思う");
    let omou_rom: Vec<&str> = omou
        .iter()
        .filter_map(|t| t.as_syllable().map(|s| s.romaji.as_str()))
        .collect();
    assert_eq!(omou_rom, vec!["o", "mo", "u"]);

    // `毛糸`: `e+i` must NOT merge into `eː`
    let keito = parse_japanese_sequence("毛糸");
    let keito_rom: Vec<&str> = keito
        .iter()
        .filter_map(|t| t.as_syllable().map(|s| s.romaji.as_str()))
        .collect();
    assert_eq!(keito_rom, vec!["ke", "i", "to"]);

    // `りんごを食べる`: particle `を` must NOT merge into preceding `ご`
    let ringo = parse_japanese_sequence("りんごを食べる");
    let ringo_rom: Vec<&str> = ringo
        .iter()
        .filter_map(|t| t.as_syllable().map(|s| s.romaji.as_str()))
        .collect();
    assert!(
        ringo_rom.windows(2).any(|w| w[0] == "go" && w[1] == "o"),
        "expected go + o hiatus in {ringo_rom:?}"
    );

    // Numbers > 9999, decimals, counters with rendaku/sokuon
    let n10000 = compile_japanese_utterance("10000円", None);
    assert_strict_ground_truth(&n10000.ground_truth, n10000.plan.duration, "10000円");
    assert!(n10000.meta.mora_count >= 6);

    let dec = compile_japanese_utterance("3.14", None);
    assert_strict_ground_truth(&dec.ground_truth, dec.plan.duration, "3.14");
    assert!(dec.meta.mora_count >= 6);

    for expr in ["1本", "3本", "6本", "4時", "7時"] {
        let r = compile_japanese_utterance(expr, None);
        assert_strict_ground_truth(&r.ground_truth, r.plan.duration, expr);
    }
    let ippon_rom: Vec<String> = parse_japanese_sequence("1本")
        .into_iter()
        .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
        .collect();
    assert!(
        ippon_rom.iter().any(|r| r.contains("ppo")),
        "expected geminate ppo in 1本: {ippon_rom:?}"
    );

    let sanbon_rom: Vec<String> = parse_japanese_sequence("3本")
        .into_iter()
        .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
        .collect();
    assert!(
        sanbon_rom.iter().any(|r| r == "bo"),
        "expected rendaku bo in 3本: {sanbon_rom:?}"
    );

    // Compound number `11` has clean single accent (no double `'` artifact)
    let k11 = int_to_japanese_kana(11);
    assert_eq!(k11.chars().filter(|&c| c == '\'').count(), 1);

    // Katakana -3 antepenultimate default accent rule
    let telebi = parse_word_to_moras("テレビ");
    assert_eq!(telebi[0].word_accent, 1);
    let choco = parse_word_to_moras("チョコレート");
    assert_eq!(choco[0].word_accent, 3);
}

#[test]
fn test_p0_devoicing_high_mora_pre_geminate_and_segmental_acoustics() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    // Unaccented H-mora devoicing: `あした`, `がくせい`, `タクシー`
    for word in ["あした", "がくせい", "タクシー"] {
        let res = compile_japanese_utterance(word, None);
        assert_strict_ground_truth(&res.ground_truth, res.plan.duration, word);
        let dev_cnt = res
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "devoiced_vowel")
            .count();
        assert!(
            dev_cnt >= 1,
            "expected high-mora devoicing in `{word}`, got 0"
        );
    }

    // Pre-geminate devoicing: `切手` / `切符`
    for word in ["切手", "切符"] {
        let res = compile_japanese_utterance(word, None);
        assert_strict_ground_truth(&res.ground_truth, res.plan.duration, word);
        let dev_cnt = res
            .ground_truth
            .phones
            .iter()
            .filter(|p| p.role == "devoiced_vowel")
            .count();
        assert!(
            dev_cnt >= 1,
            "expected pre-geminate devoicing in `{word}`, got 0"
        );
    }

    // `medial_lenition: true` active on `g*` (`ありがとう` medial が produces soft velar event)
    assert!(japanese_consonant_spec_female("g").unwrap().medial_lenition);
    let ari = compile_japanese_utterance("ありがとう", None);
    assert!(
        ari.ground_truth
            .events
            .iter()
            .any(|e| e.label.contains("軟腭") || e.label.contains("软腭通音")),
        "expected medial soft-g lenition event in ありがとう"
    );

    // Balanced voice_bar_av across b/d/g
    let vb_b = japanese_consonant_spec_female("b")
        .unwrap()
        .voice_bar_av
        .unwrap();
    let vb_d = japanese_consonant_spec_female("d")
        .unwrap()
        .voice_bar_av
        .unwrap();
    let vb_g = japanese_consonant_spec_female("g")
        .unwrap()
        .voice_bar_av
        .unwrap();
    assert!((vb_d / vb_b) < 1.35 && (vb_d / vb_g) < 1.35);

    // Vowel-colored `/h/` and back-vowel `/ɾ/`
    assert_eq!(select_consonant_spec_key("h", "e"), "h_e");
    assert_eq!(select_consonant_spec_key("h", "o"), "h_o");
    assert_eq!(select_consonant_spec_key("ɾ", "u"), "ɾ_u");
    assert_eq!(select_consonant_spec_key("ɾ", "o"), "ɾ_o");
    assert_eq!(select_vowel_key("p", "u"), "u_labial");

    // Vowel-assimilated moraic nasal before glides/vowels/fricatives
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("j"), Some("a")).vowel_key,
        "N_i"
    );
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("zero"), Some("e")).vowel_key,
        "N_e"
    );
    assert_eq!(
        resolve_moraic_nasal_allophone(Some("s"), Some("a")).vowel_key,
        "N_a"
    );

    // Pre-geminate vowel lengthening (not shortened below singleton)
    let saka = compile_japanese_utterance("さか", None);
    let sakka = compile_japanese_utterance("さっか", None);
    let v_saka = saka
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "vowel")
        .unwrap();
    let v_sakka = sakka
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "vowel")
        .unwrap();
    assert!(
        (v_sakka.xmax - v_sakka.xmin) >= (v_saka.xmax - v_saka.xmin) * 0.98,
        "pre-geminate vowel should not be clipped shorter than singleton"
    );

    // Geminate on Nasal/Tap/Glide/Zero adds mora duration cleanly
    for gword in ["っな", "っら", "っや", "あっあ"] {
        let r = compile_japanese_utterance(gword, None);
        assert_strict_ground_truth(&r.ground_truth, r.plan.duration, gword);
    }

    // Intervocalic `[ɦ]` voicing in `おはよう`
    let ohayo = compile_japanese_utterance("おはよう", None);
    assert_strict_ground_truth(&ohayo.ground_truth, ohayo.plan.duration, "おはよう");
}

#[test]
fn test_p0_prosody_context_continuation_and_questions() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    // `SpanProsodyContext`: medial (`is_clause_final: false`) suppresses full terminal plunge
    let standalone = compile_japanese_utterance("さくらが", None);
    let medial = compile_japanese_utterance(
        "さくらが",
        Some(&JapaneseCompileOverrides {
            prosody_context: Some(klatt_types::SpanProsodyContext {
                is_clause_initial: true,
                is_clause_final: false,
                declination_offset_st: 0.0,
                in_question: false,
                is_wh_question: false,
            }),
            ..Default::default()
        }),
    );
    assert_strict_ground_truth(&medial.ground_truth, medial.plan.duration, "medial-ja");
    assert!(medial.plan.duration <= standalone.plan.duration + 1e-6);

    // `SpanProsodyContext` question propagation
    let q_ctx = compile_japanese_utterance(
        "さくらが",
        Some(&JapaneseCompileOverrides {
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
    let last_q = q_ctx
        .tokens
        .iter()
        .rev()
        .find_map(|t| t.as_syllable())
        .unwrap();
    assert!(last_q.is_question_final);

    // Polite `ですか。` / `ますか。` question detection without `?`
    let ka_q = compile_japanese_utterance("行きますか。", None);
    let last_ka = ka_q
        .tokens
        .iter()
        .rev()
        .find_map(|t| t.as_syllable())
        .unwrap();
    assert!(last_ka.is_question_final);

    // Minor pause continuation flag (`、`)
    let cont = compile_japanese_utterance("東京へ行く、友達と。", None);
    assert_strict_ground_truth(&cont.ground_truth, cont.plan.duration, "cont");
    assert!(cont
        .tokens
        .iter()
        .filter_map(|t| t.as_syllable())
        .any(|s| s.is_continuation_final));
}

#[test]
fn test_p1_jpreprocess_runtime_dict_api_and_embedded() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    assert_eq!(is_jpreprocess_enabled(), cfg!(feature = "jpreprocess"));
    // Invalid bytes must cleanly return Err regardless of feature
    assert!(load_japanese_dict_bytes(b"invalid").is_err());

    #[cfg(feature = "jpreprocess-embedded")]
    {
        assert!(has_japanese_dict());
        for sent in [
            "音声学を勉強します。",
            "図書館に行きます。",
            "母は花が好きです。",
            "東京へは新幹線で行きます。",
            "そう思います。",
            "これはペンではありません。",
            "1本と3本で10000円です。",
            "何ですか？",
        ] {
            let res = try_compile_japanese_utterance(sent, None)
                .unwrap_or_else(|e| panic!("jpreprocess failed on `{sent}`: {e}"));
            assert_strict_ground_truth(&res.ground_truth, res.plan.duration, sent);
            assert!(res.meta.mora_count >= 4);
        }

        // Verify exact `は -> wa`, `へは -> e-wa`, `ではありません -> de-wa` via jpreprocess NJD
        let haha_rom: Vec<String> = parse_japanese_sequence("母は花が好きです")
            .into_iter()
            .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
            .collect();
        assert_eq!(&haha_rom[0..3], &["ha", "ha", "wa"]);

        let hewa_rom: Vec<String> = parse_japanese_sequence("東京へは新幹線で行きます")
            .into_iter()
            .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
            .collect();
        assert!(
            hewa_rom.windows(2).any(|w| w[0] == "e" && w[1] == "wa"),
            "jpreprocess expected e-wa in {hewa_rom:?}"
        );

        let omou_rom: Vec<String> = parse_japanese_sequence("そう思います")
            .into_iter()
            .filter_map(|t| t.as_syllable().map(|s| s.romaji.clone()))
            .collect();
        assert!(
            omou_rom.windows(2).any(|w| w[0] == "mo" && w[1] == "i")
                || omou_rom.windows(2).any(|w| w[0] == "mo" && w[1] == "u"),
            "jpreprocess expected non-merged 思い in {omou_rom:?}"
        );
    }
}

#[test]
fn test_p2_velar_g_tap_r_nasal_mn_and_voiceless_stop_bursts() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    // 1. Word/AP-initial `/ɡ/` after a vowel-final word (`これは がっこう ではありません`, `あした がくせい が きます`)
    // MUST stay a full voiced velar stop `[ɡ]` (full stop_closure + strong velar burst), never soft glide.
    #[cfg(not(feature = "jpreprocess-embedded"))]
    let ap_init_g_cases = [
        "これは がっこう ではありません",
        "あした がくせい が きます",
    ];
    #[cfg(feature = "jpreprocess-embedded")]
    let ap_init_g_cases = ["これは学校ではありません", "あした学生が来ます"];
    for sent in ap_init_g_cases {
        let res = compile_japanese_utterance(sent, None);
        assert_strict_ground_truth(&res.ground_truth, res.plan.duration, sent);
        let g_phone = res
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "g" && p.role == "voiced_stop")
            .unwrap_or_else(|| panic!("expected voiced_stop `g` in `{sent}`"));
        let full_cl = res
            .plan
            .stop_closures
            .iter()
            .any(|cl| (cl.start - g_phone.xmin).abs() < 0.005 && cl.atten_db.is_none());
        assert!(
            full_cl,
            "AP-initial `/ɡ/` in `{sent}` must use full stop closure, closures={:?}",
            res.plan.stop_closures
        );
        let g_burst = res.plan.consonants.iter().find(|c| {
            c.kind.as_deref() == Some("burst")
                && c.start >= g_phone.xmin
                && c.start <= g_phone.xmax + 0.005
        });
        let b = g_burst.unwrap_or_else(|| panic!("expected `/ɡ/` release burst in `{sent}`"));
        assert!(b.amp_rel.unwrap_or(0.0) >= 0.24);
        assert!(b.burst_peak_mul.unwrap_or(1.0) >= 1.5);
    }

    // 2. AP-internal intervocalic `/ɡ/` (`ありがとう`, `花が`, `すごい`) MUST have soft partial
    // occlusion + compact light velar burst so it never collapses into a vowel glide `[j/w]`.
    for word in ["ありがとう", "花が", "すごい"] {
        let res = compile_japanese_utterance(word, None);
        assert_strict_ground_truth(&res.ground_truth, res.plan.duration, word);
        let g_phone = res
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "g" && p.role == "voiced_stop")
            .unwrap_or_else(|| panic!("expected medial voiced_stop `g` in `{word}`"));
        let soft_cl = res
            .plan
            .stop_closures
            .iter()
            .any(|cl| (cl.start - g_phone.xmin).abs() < 0.005 && cl.atten_db == Some(-24.0));
        assert!(soft_cl, "expected soft -24 dB velar occlusion in `{word}`");
        let g_burst = res.plan.consonants.iter().find(|c| {
            c.kind.as_deref() == Some("burst")
                && c.start >= g_phone.xmin
                && c.start <= g_phone.xmax + 0.005
        });
        let b = g_burst.unwrap_or_else(|| panic!("expected light velar burst in `{word}`"));
        assert!(b.amp_rel.unwrap_or(0.0) >= 0.18);
    }

    // 3. Intervocalic `/ɾ/` (`ありがとう`, `ではありません`) MUST have a crisp AV/voiced_stop tap dip + release burst.
    for word in ["ありがとう", "ではありません"] {
        let res = compile_japanese_utterance(word, None);
        let r_phone = res
            .ground_truth
            .phones
            .iter()
            .find(|p| p.text == "ɾ" && p.role == "tap")
            .unwrap_or_else(|| panic!("expected tap `ɾ` in `{word}`"));
        let inner: Vec<_> = res
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= r_phone.xmin && k.t <= r_phone.xmax)
            .collect();
        let min_av = inner
            .iter()
            .map(|k| k.av.unwrap_or(1.0))
            .fold(1.0_f64, f64::min);
        let max_vs = inner
            .iter()
            .map(|k| k.voiced_stop.unwrap_or(0.0))
            .fold(0.0_f64, f64::max);
        assert!(
            min_av <= 0.10,
            "tap AV dip too shallow in `{word}`: {min_av}"
        );
        assert!(
            max_vs >= 0.50,
            "tap voiced_stop too weak in `{word}`: {max_vs}"
        );
        let r_burst =
            res.plan.consonants.iter().find(|c| {
                c.kind.as_deref() == Some("burst") && (c.start - r_phone.xmax).abs() < 0.006
            });
        assert!(
            r_burst.and_then(|b| b.amp_rel).unwrap_or(0.0) >= 0.11,
            "tap release burst too weak in `{word}`"
        );
    }

    // 4. Abrupt `/m/` and `/n/` closures (`そう思います`, `とても`, `花が`):
    // both `t_start` and `t_end` landmarks present, `nas_zero_direct: Some(true)`, low oral `av`, distinct FNZ.
    let m_res = compile_japanese_utterance("とても", None);
    let m_phone = m_res
        .ground_truth
        .phones
        .iter()
        .find(|p| p.text == "m" && p.role == "sonorant_initial")
        .unwrap();
    assert!(
        m_res
            .plan
            .landmarks
            .iter()
            .any(|&lm| (lm - m_phone.xmin).abs() < 0.002),
        "intervocalic `/m/` must have closure landmark at t_start"
    );
    assert!(
        m_res
            .plan
            .landmarks
            .iter()
            .any(|&lm| (lm - m_phone.xmax).abs() < 0.002),
        "intervocalic `/m/` must have release landmark at t_end"
    );
    let m_mid = m_res
        .plan
        .knots
        .iter()
        .find(|k| k.t > m_phone.xmin + 0.002 && k.t < m_phone.xmax - 0.002)
        .unwrap();
    assert_eq!(m_mid.nas_zero_direct, Some(true));
    assert!(m_mid.w_nas.unwrap_or(0.0) >= 0.92);
    assert!(
        (0.74..=0.88).contains(&m_mid.av.unwrap_or(0.0)),
        "nasal murmur AV must stay rich/sonorant (0.74..=0.88), got {:?}",
        m_mid.av
    );
    assert!((850.0..=1150.0).contains(&m_mid.nas_zero_hz.unwrap_or(0.0)));
    // Smooth post-release velic decay (decoupled from abrupt oral F1/F2 release landmark)
    let m_post_wnas = interp_knot(&m_res.plan.knots, m_phone.xmax + 0.010, |k| {
        k.w_nas.unwrap_or(0.0)
    });
    assert!(
        m_post_wnas >= 0.15,
        "expected smooth velic carry-over nasality after `/m/` release, got {m_post_wnas}"
    );

    let n_res = compile_japanese_utterance("花が", None);
    let n_phone = n_res
        .ground_truth
        .phones
        .iter()
        .find(|p| p.text == "n" && p.role == "sonorant_initial")
        .unwrap();
    assert!(
        n_res
            .plan
            .landmarks
            .iter()
            .any(|&lm| (lm - n_phone.xmin).abs() < 0.002),
        "intervocalic `/n/` must have closure landmark at t_start"
    );
    let n_mid = n_res
        .plan
        .knots
        .iter()
        .find(|k| k.t > n_phone.xmin + 0.002 && k.t < n_phone.xmax - 0.002)
        .unwrap();
    assert_eq!(n_mid.nas_zero_direct, Some(true));
    assert!((1650.0..=1950.0).contains(&n_mid.nas_zero_hz.unwrap_or(0.0)));

    // 5. Voiceless stop bursts: `/kʲ/` in `今日は` & `/t/` in `東京`
    let kyou = compile_japanese_utterance("今日は", None);
    let kj_burst = kyou
        .plan
        .consonants
        .iter()
        .find(|c| c.kind.as_deref() == Some("burst"))
        .unwrap();
    assert!(kj_burst.amp_rel.unwrap_or(0.0) >= 0.34);
    assert!(kj_burst.burst_peak_mul.unwrap_or(1.0) >= 1.7);

    let tokyo = compile_japanese_utterance("東京", None);
    let t_rel = tokyo
        .ground_truth
        .phones
        .iter()
        .find(|p| p.text == "t" && p.role == "stop_release")
        .unwrap();
    assert!((t_rel.xmax - t_rel.xmin) >= 0.022);
    let t_burst = tokyo
        .plan
        .consonants
        .iter()
        .find(|c| c.kind.as_deref() == Some("burst") && (c.start - t_rel.xmin).abs() < 0.003)
        .unwrap();
    assert!(t_burst.amp_rel.unwrap_or(0.0) >= 0.34);
    assert!(t_burst.burst_peak_mul.unwrap_or(1.0) >= 1.55);

    // 6. Audible devoiced high vowels (`切手` pre-geminate `ki`, `東京へ行く` final `ku`)
    let kitte = compile_japanese_utterance("切手", None);
    let dev_ki = kitte
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "devoiced_vowel")
        .unwrap();
    assert!(dev_ki.xmax - dev_ki.xmin >= 0.042);

    let iku = compile_japanese_utterance("へ い'く", None);
    let dev_ku = iku
        .ground_truth
        .phones
        .iter()
        .rfind(|p| p.role == "devoiced_vowel")
        .unwrap();
    assert!(dev_ku.xmax - dev_ku.xmin >= 0.050);

    // 7. Phrase-final `ん` in `ではありません`: clean fade with no low-F0 buzzy fry
    let dewa = compile_japanese_utterance("ではありません", None);
    let final_n = dewa
        .ground_truth
        .phones
        .iter()
        .rfind(|p| p.role == "moraic_nasal")
        .unwrap();
    assert!(final_n.xmax - final_n.xmin <= 0.145);
    for k in dewa
        .plan
        .knots
        .iter()
        .filter(|k| k.t >= final_n.xmin && k.t <= final_n.xmax)
    {
        assert_eq!(k.creak.unwrap_or(0.0), 0.0);
        assert!(k.f0.unwrap_or(0.0) >= dewa.meta.f0_ref * 0.76);
        assert!(k.tilt_db.unwrap_or(0.0) <= 3.6);
    }
}

#[test]
fn test_p2_mora_timing_intrinsic_vowels_and_auto_breath_phrasing() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    // 1. Utterance-initial `ha` in `箸と` / `橋と` must stay close to 1 mora (no ~1.5-mora drag)
    let hashi = compile_japanese_utterance("箸と", None);
    assert_strict_ground_truth(&hashi.ground_truth, hashi.plan.duration, "箸と");
    let syls: Vec<_> = hashi
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.text.is_empty())
        .collect();
    let ha_dur = syls[0].xmax - syls[0].xmin;
    assert!(
        ha_dur <= 0.165,
        "initial `ha` in `箸と` too long (>1.12x 148ms mora): ha={ha_dur:.4}s"
    );
    let bridge = compile_japanese_utterance("橋と", None);
    let b_syls: Vec<_> = bridge
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.text.is_empty())
        .collect();
    let b_ha = b_syls[0].xmax - b_syls[0].xmin;
    let b_shi = b_syls[1].xmax - b_syls[1].xmin;
    assert!(
        b_ha <= b_shi * 1.15,
        "initial `ha` too long relative to voiced `shi` in `橋と`: ha={b_ha:.4}s, shi={b_shi:.4}s"
    );

    // 2. Intrinsic vowel duration ordering: `/a/` > `/o/` > `/i/` (with devoicing off)
    let no_dev = JapaneseCompileOverrides {
        devoicing: Some(false),
        ..Default::default()
    };
    let v_dur_of = |w: &str| -> f64 {
        let r = compile_japanese_utterance(w, Some(&no_dev));
        let vp = r
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "vowel")
            .unwrap();
        vp.xmax - vp.xmin
    };
    let dur_a = v_dur_of("かか");
    let dur_o = v_dur_of("ここ");
    let dur_i = v_dur_of("きき");
    assert!(
        dur_a > dur_o && dur_o > dur_i,
        "expected intrinsic vowel duration a > o > i: a={dur_a:.4}, o={dur_o:.4}, i={dur_i:.4}"
    );

    // 3. Automatic breath phrasing on long unpunctuated utterance (>= 18 moras)
    let long_unpunct = "東京へは新幹線で行きますが今日はとてもいい天気です";
    let long_res = compile_japanese_utterance(long_unpunct, None);
    assert_strict_ground_truth(
        &long_res.ground_truth,
        long_res.plan.duration,
        "long-breath",
    );
    let breath_pauses: Vec<_> = long_res
        .tokens
        .iter()
        .filter_map(|t| t.as_pause())
        .filter(|p| !p.is_major && (0.12..=0.22).contains(&p.duration_sec))
        .collect();
    assert!(
        !breath_pauses.is_empty(),
        "expected automatic breath pause in >=18-mora unpunctuated utterance"
    );

    // 4. Male voice clarity: lower base Rd and brighter F4 than prior dark setting
    let male_res = compile_japanese_utterance(
        "今日はとてもいい天気ですね。",
        Some(&JapaneseCompileOverrides {
            voice: Some(PhoneticsVoice::Male),
            ..Default::default()
        }),
    );
    assert_strict_ground_truth(&male_res.ground_truth, male_res.plan.duration, "male-p2");
    assert!(japanese_vowel_formant_by_gender(VoiceGender::Male, "a").unwrap()[3] >= 3650.0);

    // 5. NJD compound & particle accent sandhi verification under jpreprocess-embedded
    #[cfg(feature = "jpreprocess-embedded")]
    {
        for (word, expected_pitches) in [
            ("箸と", vec!["H*", "L", "L"]),
            ("橋と", vec!["L", "H*", "L"]),
            ("端と", vec!["L", "H", "H"]),
        ] {
            let r = compile_japanese_utterance(word, None);
            let pitches: Vec<String> = r
                .ground_truth
                .syllables
                .into_iter()
                .filter(|s| !s.text.is_empty())
                .map(|s| s.pitch.unwrap_or_default())
                .collect();
            assert_eq!(pitches, expected_pitches, "NJD sandhi mismatch on `{word}`");
        }
        let teki = compile_japanese_utterance("東京駅", None);
        assert_eq!(teki.meta.mora_count, 6);
        let shink = compile_japanese_utterance("新幹線", None);
        assert_eq!(shink.meta.mora_count, 6);
    }
}

#[cfg(feature = "jpreprocess")]
#[test]
fn test_surface_vu_mora_mask_and_alignment() {
    // Digraph collapsing, geminates, long vowels, and Hiragana ゔ.
    assert_eq!(
        analyzer::surface_vu_mora_mask("ヴァイオリン"),
        vec![true, false, false, false, false]
    );
    assert_eq!(
        analyzer::surface_vu_mora_mask("ヴェルヴェット"),
        vec![true, false, true, false, false]
    );
    assert_eq!(
        analyzer::surface_vu_mora_mask("オーバーヴュー"),
        vec![false, false, false, false, true, false]
    );
    assert_eq!(
        analyzer::surface_vu_mora_mask("びゔぁーと"),
        vec![false, true, false, false]
    );
    // Mixed kanji + trailing ヴ where pron_len (5: ボ ウ エ イ ブ) > surf_len (3: 防 衛 ヴ):
    // right-aligned suffix fallback keeps earlier kanji-derived `b` as false and flags trailing `ヴ`.
    let kanji_vu_mask = analyzer::surface_vu_mora_mask("防衛ヴ");
    assert_eq!(kanji_vu_mask, vec![false, false, true]);
    assert!(!analyzer::aligned_surface_is_vu(&kanji_vu_mask, 0, 5));
    assert!(!analyzer::aligned_surface_is_vu(&kanji_vu_mask, 1, 5));
    assert!(!analyzer::aligned_surface_is_vu(&kanji_vu_mask, 2, 5));
    assert!(!analyzer::aligned_surface_is_vu(&kanji_vu_mask, 3, 5));
    assert!(analyzer::aligned_surface_is_vu(&kanji_vu_mask, 4, 5));
}

#[cfg(feature = "jpreprocess-embedded")]
#[test]
fn test_jpreprocess_vu_surface_mora_alignment() {
    let _guard = LEXICON_TEST_LOCK.lock().unwrap();
    clear_japanese_lexicon();

    let bv_consonants = |word: &str| -> Vec<String> {
        let tokens = parse_japanese_sequence(word);
        tokens
            .iter()
            .filter_map(|t| t.as_syllable())
            .filter(|s| matches!(s.cons.as_str(), "b" | "bj" | "v"))
            .map(|s| s.cons.clone())
            .collect()
    };

    // Mixed b-row and ヴ words: genuine b-row moras must stay `b` while ヴ moras map to `v`.
    for (word, expected_bv) in [
        ("ビヴラート", vec!["b", "v"]),
        ("リボルヴァー", vec!["b", "v"]),
        ("オーバーヴュー", vec!["b", "v"]),
    ] {
        assert_eq!(
            bv_consonants(word),
            expected_bv,
            "mixed b/vu consonant mismatch on `{word}`"
        );
        let compiled = compile_japanese_utterance(word, None);
        assert_strict_ground_truth(&compiled.ground_truth, compiled.plan.duration, word);
    }

    // Verify `オーバーヴュー` preserves `vyu` romaji for `ヴュー`.
    let overview_tokens = parse_japanese_sequence("オーバーヴュー");
    let overview_romaji: Vec<&str> = overview_tokens
        .iter()
        .filter_map(|t| t.as_syllable())
        .map(|s| s.romaji.as_str())
        .collect();
    assert!(
        overview_romaji.iter().any(|r| r.starts_with("ba")),
        "expected `ba` in `オーバーヴュー`, got {overview_romaji:?}"
    );
    assert!(
        overview_romaji.iter().any(|r| r.starts_with("vyu")),
        "expected `vyu` in `オーバーヴュー`, got {overview_romaji:?}"
    );

    // Repeated ヴ words: every ヴ mora must map to `v`.
    for (word, expected_bv) in [
        ("ヴェルヴェット", vec!["v", "v"]),
        ("ヴォルヴォ", vec!["v", "v"]),
    ] {
        assert_eq!(
            bv_consonants(word),
            expected_bv,
            "repeated vu consonant mismatch on `{word}`"
        );
        let compiled = compile_japanese_utterance(word, None);
        assert_strict_ground_truth(&compiled.ground_truth, compiled.plan.duration, word);
        assert_eq!(
            compiled
                .ground_truth
                .phones
                .iter()
                .filter(|p| p.text == "v" && p.role == "voiced_fricative")
                .count(),
            2,
            "expected two voiced_fricative `v` phones in `{word}`"
        );
    }

    // Single-ヴ words: keep existing `v` behavior and labial nasal assimilation.
    assert_eq!(bv_consonants("ヴァイオリン"), vec!["v"]);
    let vio = compile_japanese_utterance("ヴァイオリン", None);
    assert_strict_ground_truth(&vio.ground_truth, vio.plan.duration, "ヴァイオリン");
    assert_eq!(
        vio.ground_truth
            .phones
            .iter()
            .filter(|p| p.text == "v" && p.role == "voiced_fricative")
            .count(),
        1
    );

    assert_eq!(bv_consonants("コンヴァート"), vec!["v"]);
    let conv = compile_japanese_utterance("コンヴァート", None);
    assert_strict_ground_truth(&conv.ground_truth, conv.plan.duration, "コンヴァート");
    let conv_nasal = conv
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "moraic_nasal")
        .unwrap();
    assert_eq!(conv_nasal.text, "m");
}
