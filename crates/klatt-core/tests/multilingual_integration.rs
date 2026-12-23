use klatt_core::{
    compile_multilingual_utterance, decode_wav_mono_f32, detect_language,
    extract_preset_display_sub, extract_preset_input, extract_voice_print, get_language_presets,
    get_singing_preset_by_id, get_singing_presets, normalize_language_code,
    segment_code_switched_utterance, sing, sing_to_wav, speak, speak_to_wav, synthesize,
    synthesize_ipa, synthesize_ipa_to_wav, synthesize_to_wav, ExtractVoicePrintOptions,
    IpaInputFormat, PhoneticsLanguage, PhoneticsVoice, SingOptions, SingToWavOptions,
    SingingScoreInput, SynthesizeIpaOptions, SynthesizeIpaToWavOptions, SynthesizeOptions,
    SynthesizeToWavOptions, VoicePrintSetting, VoiceSliceInput,
};

#[test]
fn test_detect_language_100_percent_accuracy_across_4_frontends() {
    let cases: &[(&str, PhoneticsLanguage)] = &[
        // Mandarin (Hanzi, tone-numbered Pinyin, diacritic Pinyin, erhua)
        ("你好世界", PhoneticsLanguage::Zh),
        ("今天天气真好", PhoneticsLanguage::Zh),
        ("ni3 hao3 shi4 jie4", PhoneticsLanguage::Zh),
        ("lv4 se4 nv3 hai2", PhoneticsLanguage::Zh),
        ("lu:4 se4", PhoneticsLanguage::Zh),
        ("nǐ hǎo shì jiè", PhoneticsLanguage::Zh),
        // Japanese (Hiragana, Katakana, Kanji+Kana)
        ("さくら", PhoneticsLanguage::Ja),
        ("こんにちは、世界", PhoneticsLanguage::Ja),
        ("コンピューター", PhoneticsLanguage::Ja),
        ("東京タワーに行く", PhoneticsLanguage::Ja),
        // American English (short ambiguous words that overlap Pinyin stems, prose, ARPAbet, broad IPA)
        ("he is in a red car", PhoneticsLanguage::En),
        ("we can go to me", PhoneticsLanguage::En),
        (
            "The quick brown fox jumps over the lazy dog.",
            PhoneticsLanguage::En,
        ),
        ("SH IY1 P", PhoneticsLanguage::En),
        ("/ˈʃiːp / ˈʃɪp/", PhoneticsLanguage::En),
        // Universal Tonal IPA & X-SAMPA (Cantonese, Shanghainese, narrow brackets, X-SAMPA)
        ("/kʷɔːŋ˧˥ tʊŋ˥ wɐː˧˥/", PhoneticsLanguage::Ipa),
        ("zɑ̃˨˨ hɛ˥˥ ɦo˨˩", PhoneticsLanguage::Ipa),
        ("[sakɯɾa]", PhoneticsLanguage::Ipa),
        ("p_h a_55 t_h a_35", PhoneticsLanguage::Ipa),
    ];

    for &(input, expected) in cases {
        let got = detect_language(input, None);
        assert_eq!(
            got, expected,
            "detect_language({input:?}) expected {expected:?}, got {got:?}"
        );
    }

    assert_eq!(
        normalize_language_code("zh-CN"),
        Some(PhoneticsLanguage::Zh)
    );
    assert_eq!(
        normalize_language_code("ja-JP"),
        Some(PhoneticsLanguage::Ja)
    );
    assert_eq!(
        normalize_language_code("en-US"),
        Some(PhoneticsLanguage::En)
    );
    assert_eq!(
        normalize_language_code("x-sampa"),
        Some(PhoneticsLanguage::Ipa)
    );
    assert_eq!(normalize_language_code("unknown"), None);
}

#[test]
fn test_code_switched_trilingual_and_inline_ipa_continuity() {
    let mixed_trilingual = "今天用 Klatt 模型合成 hello world 和 さくら";
    let spans = segment_code_switched_utterance(mixed_trilingual);
    let langs: Vec<PhoneticsLanguage> = spans.iter().map(|s| s.lang).collect();
    assert!(langs.contains(&PhoneticsLanguage::Zh));
    assert!(langs.contains(&PhoneticsLanguage::En));
    assert!(langs.contains(&PhoneticsLanguage::Ja));

    let res =
        synthesize(mixed_trilingual, None).expect("mixed trilingual synthesis should succeed");
    assert!(!res.pcm.is_empty());
    assert!(res.duration > 1.2);
    assert!(res.pcm.iter().all(|s| s.is_finite()));

    // Verify absence of impulsive boundary clicks (max sample-to-sample step well bounded)
    let max_diff = res
        .pcm
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 0.85,
        "unexpected boundary click / discontinuity: max_diff={max_diff}"
    );

    // Verify GroundTruth phones & syllables form a gapless, strictly monotonic partition [0, duration]
    let gt = &res.ground_truth;
    assert!((gt.phones.first().unwrap().xmin - 0.0).abs() < 1e-6);
    assert!((gt.phones.last().unwrap().xmax - gt.duration).abs() < 1e-6);
    for pair in gt.phones.windows(2) {
        assert!(pair[0].xmax > pair[0].xmin);
        assert!((pair[1].xmin - pair[0].xmax).abs() < 1e-6);
    }
    for pair in gt.syllables.windows(2) {
        assert!(pair[0].xmax > pair[0].xmin);
        assert!((pair[1].xmin - pair[0].xmax).abs() < 1e-6);
    }

    // Inline /IPA/ inside English prose
    let inline_ipa = "We say /tɕin˥tʰjɛn˥/ in Mandarin";
    let inline_spans = segment_code_switched_utterance(inline_ipa);
    assert_eq!(inline_spans.len(), 3);
    assert_eq!(inline_spans[0].lang, PhoneticsLanguage::En);
    assert_eq!(inline_spans[1].lang, PhoneticsLanguage::Ipa);
    assert_eq!(inline_spans[2].lang, PhoneticsLanguage::En);

    let inline_res = speak(inline_ipa, None).expect("inline IPA speak() should succeed");
    assert!(!inline_res.pcm.is_empty());
    assert!(inline_res.meta.syllable_count >= 5);

    // Post-English Japanese particle `は` -> `わ` before Kanji / Katakana
    let en_ja = "Klatt は最高です";
    let en_ja_spans = segment_code_switched_utterance(en_ja);
    assert_eq!(en_ja_spans.len(), 2);
    assert_eq!(en_ja_spans[0].lang, PhoneticsLanguage::En);
    assert_eq!(en_ja_spans[1].lang, PhoneticsLanguage::Ja);
    assert!(en_ja_spans[1].text.starts_with('わ'));
}

#[test]
fn test_synthesize_to_wav_and_ipa_to_wav_exports() {
    let wav_opts = SynthesizeToWavOptions {
        sample_rate: Some(24000),
        bit_depth: Some(16),
        dither: Some(true),
        ..Default::default()
    };
    let out =
        synthesize_to_wav("你好 Klatt", Some(&wav_opts)).expect("synthesize_to_wav should succeed");
    let out_alias =
        speak_to_wav("你好 Klatt", Some(&wav_opts)).expect("speak_to_wav should succeed");
    assert_eq!(out.wav, out_alias.wav);
    assert_eq!(&out.wav[0..4], b"RIFF");
    assert_eq!(&out.wav[8..12], b"WAVE");
    assert_eq!(out.wav.len(), 44 + out.pcm.len() * 2);
    assert!(out.text_grid.contains("File type = \"ooTextFile\""));
    assert!(out.text_grid.contains("Object class = \"TextGrid\""));
    assert!(!out.tsv.trim().is_empty());

    let (decoded_pcm, sr) =
        decode_wav_mono_f32(&out.wav).expect("decode_wav_mono_f32 should succeed");
    assert_eq!(sr, 24000);
    assert_eq!(decoded_pcm.len(), out.pcm.len());

    let ipa_wav = synthesize_ipa_to_wav(
        "p_h a_T_T",
        Some(&SynthesizeIpaToWavOptions {
            format: Some(IpaInputFormat::Xsampa),
            bit_depth: Some(32),
            sample_rate: Some(24000),
            ..Default::default()
        }),
    )
    .expect("synthesize_ipa_to_wav should succeed");
    assert_eq!(&ipa_wav.wav[0..4], b"RIFF");
    assert_eq!(ipa_wav.wav.len(), 44 + ipa_wav.pcm.len() * 4);
    assert!(ipa_wav.text_grid.contains("TextGrid"));
}

#[test]
fn test_custom_voice_print_and_voice_slice_end_to_end() {
    let male_ref = synthesize(
        "ni3 hao3 shi4 jie4",
        Some(&SynthesizeOptions {
            voice: Some(PhoneticsVoice::MaleDeep),
            sample_rate: Some(24000),
            ..Default::default()
        }),
    )
    .expect("male reference synthesis should succeed");

    let custom_vp = extract_voice_print(
        &male_ref.pcm,
        male_ref.sample_rate,
        Some(&ExtractVoicePrintOptions {
            id: Some("custom_male_ref".to_string()),
            ..Default::default()
        }),
    );
    assert!(custom_vp.f0_median_hz < 165.0);

    let cloned_res = synthesize(
        "Today is a sunny day",
        Some(&SynthesizeOptions {
            voice_print: Some(VoicePrintSetting::Custom(custom_vp.clone())),
            sample_rate: Some(24000),
            ..Default::default()
        }),
    )
    .expect("custom VoicePrint synthesis should succeed");
    assert_eq!(cloned_res.meta.voice, PhoneticsVoice::Male);
    assert!(cloned_res.meta.f0_ref < 175.0);

    let slice_res = synthesize_ipa(
        "/kʷɔːŋ˧˥/",
        Some(&SynthesizeIpaOptions {
            voice_slice: Some(VoiceSliceInput {
                pcm: male_ref.pcm.clone(),
                sample_rate: male_ref.sample_rate,
            }),
            sample_rate: Some(24000),
            ..Default::default()
        }),
    )
    .expect("VoiceSliceInput IPA synthesis should succeed");
    assert_eq!(slice_res.meta.voice, PhoneticsVoice::Male);
    assert!(!slice_res.pcm.is_empty());
}

#[test]
fn test_presets_and_singing_forwarding_integration() {
    for code in ["zh", "ja", "en", "ipa"] {
        let pack = get_language_presets(Some(code));
        assert_eq!(pack.lang.as_str(), code);
        assert!(!pack.presets.is_empty());
        let first_item = &pack.presets[0].items[0];
        let inp = extract_preset_input(first_item, Some(code));
        assert!(!inp.is_empty());
        let sub = extract_preset_display_sub(first_item, Some(code));
        assert!(!sub.is_empty());
    }

    let compiled = compile_multilingual_utterance("hello 世界", None).unwrap();
    assert!(!compiled.tokens.is_empty());

    // Verify klatt-singing forwarding (`get_singing_presets`, `sing`, `sing_to_wav`)
    let singing_all = get_singing_presets(None);
    assert!(!singing_all.is_empty());
    let molihua = get_singing_preset_by_id("zh_molihua").expect("zh_molihua preset should exist");

    let dsl_input = SingingScoreInput::Dsl(molihua.dsl.to_string());
    let sing_res = sing(&dsl_input, Some(&SingOptions::default())).expect("sing() should succeed");
    assert!(!sing_res.pcm.is_empty());
    assert!(sing_res.duration > 0.5);

    let sing_wav = sing_to_wav(&dsl_input, Some(&SingToWavOptions::default()))
        .expect("sing_to_wav() should succeed");
    assert_eq!(&sing_wav.wav[0..4], b"RIFF");
    assert!(sing_wav.text_grid.contains("TextGrid"));
    assert!(!sing_wav.tsv.trim().is_empty());
}

#[test]
fn test_p0_routing_code_switching_and_preset_display_fixes() {
    // Strictly Japan-exclusive Shinjitai / Kokuji -> Ja (even without Kana)
    assert_eq!(detect_language("東京駅", None), PhoneticsLanguage::Ja);
    assert_eq!(detect_language("桜", None), PhoneticsLanguage::Ja);
    assert_eq!(detect_language("労働", None), PhoneticsLanguage::Ja);
    // Simplified Chinese chars that were risky false positives must stay Zh
    assert_eq!(detect_language("请安静", None), PhoneticsLanguage::Zh);
    assert_eq!(detect_language("小麦", None), PhoneticsLanguage::Zh);
    assert_eq!(detect_language("随便", None), PhoneticsLanguage::Zh);
    // Traditional Chinese chars must NOT be misrouted to Ja
    assert_eq!(detect_language("響亮", None), PhoneticsLanguage::Zh);
    assert_eq!(detect_language("飲料", None), PhoneticsLanguage::Zh);

    // Bare English words overlapping Pinyin must route to En; tone 0 works as Zh
    for en_w in [
        "man", "sun", "run", "song", "long", "ring", "king", "tie", "pie",
    ] {
        assert_eq!(
            detect_language(en_w, None),
            PhoneticsLanguage::En,
            "expected En for {en_w:?}"
        );
    }
    assert_eq!(detect_language("ni3 hao3 ma0", None), PhoneticsLanguage::Zh);

    // Utterance-level Japanese dominance vs high-confidence clause-initial ZH peeling
    assert!(!klatt_core::should_segment_as_mixed_string(
        "東京、大阪へ行きます"
    ));
    assert!(klatt_core::should_segment_as_mixed_string(
        "今天去東京タワー"
    ));
    let zh_ja = segment_code_switched_utterance("今天去東京タワー");
    assert_eq!(zh_ja.len(), 2);
    assert_eq!(zh_ja[0].lang, PhoneticsLanguage::Zh);
    assert_eq!(zh_ja[0].text, "今天去");
    assert_eq!(zh_ja[1].lang, PhoneticsLanguage::Ja);
    assert_eq!(zh_ja[1].text, "東京タワー");

    // "2026年" spacing preservation & "Python 3.12 版本" version attachment
    let yr = segment_code_switched_utterance("2026年 Hello");
    assert_eq!(yr[0].lang, PhoneticsLanguage::Zh);
    assert_eq!(yr[0].text, "2026年");

    let ver = segment_code_switched_utterance("Python 3.12 版本");
    assert_eq!(ver.len(), 2);
    assert_eq!(ver[0].lang, PhoneticsLanguage::En);
    assert_eq!(ver[0].text, "Python 3.12");
    assert_eq!(ver[1].lang, PhoneticsLanguage::Zh);
    assert_eq!(ver[1].text, "版本");

    // Unspaced period boundary "Hello.你好"
    let unspaced = segment_code_switched_utterance("Hello.你好");
    assert_eq!(unspaced.len(), 2);
    assert_eq!(unspaced[0].lang, PhoneticsLanguage::En);
    assert_eq!(unspaced[0].text, "Hello");
    assert!(unspaced[0].pause_after_sec >= 0.30);
    assert_eq!(unspaced[1].lang, PhoneticsLanguage::Zh);
    assert_eq!(unspaced[1].text, "你好");

    // EN + Japanese は / へ / へは
    let py_ha = segment_code_switched_utterance("Python はすごい");
    assert_eq!(py_ha.len(), 2);
    assert_eq!(py_ha[1].lang, PhoneticsLanguage::Ja);
    assert!(py_ha[1].text.starts_with('わ'), "got {:?}", py_ha[1].text);

    let tk_he = segment_code_switched_utterance("Tokyo へ行く");
    assert_eq!(tk_he.len(), 2);
    assert_eq!(tk_he[1].lang, PhoneticsLanguage::Ja);
    assert!(tk_he[1].text.starts_with('え'), "got {:?}", tk_he[1].text);

    let tk_hewa = segment_code_switched_utterance("Tokyo へは行く");
    assert_eq!(tk_hewa.len(), 2);
    assert!(
        tk_hewa[1].text.starts_with("えわ"),
        "got {:?}",
        tk_hewa[1].text
    );

    // Mandarin preset display subtitle must NOT append trailing tone digit ("bā1" bug)
    let zh_pack = get_language_presets(Some("zh"));
    let sub = extract_preset_display_sub(&zh_pack.presets[0].items[0], Some("zh"));
    assert!(
        !sub.chars().any(|c| c.is_ascii_digit()),
        "Mandarin preset subtitle should not contain raw tone digits: {sub:?}"
    );

    // Code-switched question propagation & voiced/smooth bridge synthesis ("Do you like 北京？")
    let cs_q = speak("Do you like 北京？", None).expect("code-switched question should synthesize");
    assert!(!cs_q.pcm.is_empty());
    assert!(cs_q.pcm.iter().all(|s| s.is_finite()));
    let max_diff = cs_q
        .pcm
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 0.85,
        "unexpected discontinuity in CS question: {max_diff}"
    );

    // Cross-script stop onset cushion ("Python 3.12 调用"): silence gap >= 34 ms before ZH stop
    let cs_stop = klatt_core::compile_multilingual_utterance("Python 3.12 调用", None)
        .expect("Python 3.12 调用 should compile");
    let inter_sil_stop = cs_stop
        .ground_truth
        .phones
        .iter()
        .skip(1)
        .take(cs_stop.ground_truth.phones.len().saturating_sub(2))
        .find(|p| p.role == "silence" && (p.xmax - p.xmin) >= 0.034);
    assert!(
        inter_sil_stop.is_some(),
        "expected >= 34 ms silent occlusion cushion before span-initial ZH stop in 'Python 3.12 调用'"
    );

    // Cross-script vowel hiatus ("Tokyo へ行く"): must NOT voice-bridge EN oʊ into JA e
    let cs_tk = klatt_core::compile_multilingual_utterance("Tokyo へ行く", None)
        .expect("Tokyo へ行く should compile");
    let inter_sil_tk = cs_tk
        .ground_truth
        .phones
        .iter()
        .skip(1)
        .take(cs_tk.ground_truth.phones.len().saturating_sub(2))
        .find(|p| p.role == "silence" && (p.xmax - p.xmin) >= 0.025);
    assert!(
        inter_sil_tk.is_some(),
        "expected >= 25 ms cross-script vowel hiatus cushion in 'Tokyo へ行く'"
    );
}

#[cfg(feature = "ja-jpreprocess-embedded")]
#[test]
fn test_p1_embedded_japanese_jpreprocess_end_to_end() {
    assert!(klatt_core::is_jpreprocess_enabled());
    assert!(klatt_core::has_japanese_dict());

    for sent in [
        "東京、大阪へ行きます",
        "東京へは新幹線で行きます",
        "母は花が好きです",
        "Python はすごい",
        "Tokyo へ行く",
    ] {
        let res = speak(sent, None).unwrap_or_else(|e| panic!("failed to speak {sent:?}: {e}"));
        assert!(!res.pcm.is_empty(), "{sent:?}: empty PCM");
        assert!(
            res.pcm.iter().all(|s| s.is_finite()),
            "{sent:?}: non-finite PCM"
        );
    }
}

#[test]
fn test_v070_japanese_singing_kanji_ha_not_rewritten_and_tempo_midi_sync() {
    // 1) Regression: `愛しい君と 花も月も` and `赤き絹 花飾り` MUST sing `ha-na`, never `wa-na`
    let sabi = klatt_core::preview_japanese_singing_moras("愛しい 君 と 花 も 月 も");
    assert_eq!(sabi[3].surface, "花");
    assert_eq!(
        sabi[3].moras_romaji.first().map(String::as_str),
        Some("ha"),
        "花 in 愛しい君と 花も月も must start with 'ha', got {:?}",
        sabi[3]
    );

    let kaza = klatt_core::preview_japanese_singing_moras("赤き 絹 花飾り");
    assert_eq!(
        kaza[2].moras_romaji.first().map(String::as_str),
        Some("ha"),
        "花飾り in 赤き絹 花飾り must start with 'ha', got {:?}",
        kaza[2]
    );

    // 2) Genuine particles `名は一番` (`wa`) and `大路へ` (`e`) MUST still resolve
    let na_wa = klatt_core::preview_japanese_singing_moras("名 は 一番");
    assert_eq!(na_wa[1].moras_romaji, vec!["wa"]);
    assert_eq!(na_wa[2].slot_count, 4); // い・ち・ば・ん
    assert_eq!(na_wa[2].plus_slots_needed, 3);

    let oji_e = klatt_core::preview_japanese_singing_moras("大路 へ");
    assert_eq!(oji_e[1].moras_romaji, vec!["e"]);

    // 3) TempoMapResolver::to_midi_tempo_events locks 138->94 BPM linear ritardando to < 0.1 ms
    let events = [
        klatt_core::TempoEvent {
            beat: 0.0,
            bpm: 138.0,
            curve: klatt_core::TempoCurve::Step,
        },
        klatt_core::TempoEvent {
            beat: 8.0,
            bpm: 138.0,
            curve: klatt_core::TempoCurve::Linear,
        },
        klatt_core::TempoEvent {
            beat: 20.0,
            bpm: 94.0,
            curve: klatt_core::TempoCurve::Step,
        },
    ];
    let tm = klatt_core::TempoMapResolver::new(138.0, Some(&events));
    let midi_evs = tm.to_midi_tempo_events(24.0, 4);
    let mut midi_sec = 0.0_f64;
    for w in midi_evs.windows(2) {
        midi_sec += (w[1].0 - w[0].0) * (w[0].1 as f64) * 1e-6;
    }
    if let Some(&(last_b, last_us)) = midi_evs.last() {
        midi_sec += (24.0 - last_b) * (last_us as f64) * 1e-6;
    }
    assert!((midi_sec - tm.beat_to_sec(24.0)).abs() < 1e-4);
}
