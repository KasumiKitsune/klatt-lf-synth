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
    let u_fem = japanese_vowel_formant("u").expect("expected female u formant");
    assert!((u_fem[0] - 338.0).abs() < 1e-9 && (u_fem[1] - 1445.0).abs() < 1e-9);
    let u_male =
        japanese_vowel_formant_by_gender(VoiceGender::Male, "u").expect("expected male u formant");
    assert!((u_male[0] - 302.0).abs() < 1e-9 && (u_male[1] - 1235.0).abs() < 1e-9);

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

    assert_eq!(japanese_consonant_spec_female("kj").unwrap().phone_label, "kʲ");
    assert_eq!(japanese_consonant_spec_female("ɕ").unwrap().phone_label, "ɕ");
    assert_eq!(japanese_consonant_spec_female("tɕ").unwrap().phone_label, "tɕ");
    assert_eq!(japanese_consonant_spec_female("ɲ").unwrap().phone_label, "ɲ");
    assert_eq!(japanese_consonant_spec_female("ç").unwrap().phone_label, "ç");
    assert_eq!(japanese_consonant_spec_female("ɸ").unwrap().phone_label, "ɸ");
    assert_eq!(japanese_consonant_spec_female("v").unwrap().phone_label, "v");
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
        assert_eq!(dev_on.len(), expected_cnt);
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
    assert_eq!(ds_levels, vec![0.0, 1.0, 1.25, 2.25]);

    let err = try_compile_japanese_utterance("音声学", None).unwrap_err();
    assert!(err.contains("暂不支持该日语汉字"));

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
    assert_eq!((te_cut[0].cons.as_str(), te_cut[0].vowel.as_str()), ("t", "e"));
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
