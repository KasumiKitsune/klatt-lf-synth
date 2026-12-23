//! Comprehensive Korean speech, code-switching, and singing integration tests.

use klatt_core::{
    compile_multilingual_utterance, detect_language, detect_singing_language, get_language_presets,
    get_singing_preset_by_id, get_singing_presets, normalize_language_code,
    segment_code_switched_utterance, sing, synthesize, MultilingualCompileOverrides,
    PhoneticsLanguage, SingingLanguage, SingingScoreInput, SynthesizeOptions,
    ALL_PHONETICS_LANGUAGES, SUPPORTED_LANGUAGES,
};

fn assert_pcm_healthy(pcm: &[f32], label: &str) {
    assert!(!pcm.is_empty(), "{label}: PCM must not be empty");
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    let mut clipped = 0usize;
    for &s in pcm {
        assert!(s.is_finite(), "{label}: PCM contains NaN/Inf");
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        if a >= 0.999 {
            clipped += 1;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / pcm.len() as f64).sqrt();
    assert!(rms > 0.01, "{label}: RMS too low ({rms:.5})");
    assert!(peak <= 1.01, "{label}: peak out of bounds ({peak:.4})");
    let clip_ratio = clipped as f64 / pcm.len() as f64;
    assert!(
        clip_ratio < 0.01,
        "{label}: excessive clipping ratio ({clip_ratio:.4})"
    );
}

#[test]
fn language_constants_detection_and_aliases() {
    assert_eq!(
        SUPPORTED_LANGUAGES,
        [
            PhoneticsLanguage::Zh,
            PhoneticsLanguage::Ja,
            PhoneticsLanguage::En,
            PhoneticsLanguage::Ko,
        ]
    );
    assert_eq!(
        ALL_PHONETICS_LANGUAGES,
        [
            PhoneticsLanguage::Zh,
            PhoneticsLanguage::Ja,
            PhoneticsLanguage::En,
            PhoneticsLanguage::Ko,
            PhoneticsLanguage::Ipa,
        ]
    );
    assert_eq!(PhoneticsLanguage::Ko.as_str(), "ko");
    assert_eq!(PhoneticsLanguage::Ko.name_zh(), "韩语");
    assert_eq!(PhoneticsLanguage::Ko.short_label(), "韩语");

    for alias in [
        "ko",
        "ko-KR",
        "kor",
        "korean",
        "kr",
        "한국어",
        "韩语",
        "朝鲜语",
    ] {
        assert_eq!(
            normalize_language_code(alias),
            Some(PhoneticsLanguage::Ko),
            "alias {alias} should normalize to Ko"
        );
    }

    assert_eq!(detect_language("안녕하세요", None), PhoneticsLanguage::Ko);
    assert_eq!(
        detect_language("한국어 발음 테스트", None),
        PhoneticsLanguage::Ko
    );
    assert_eq!(detect_language("ㄱ ㄴ ㄷ", None), PhoneticsLanguage::Ko);

    let pack = get_language_presets(Some("ko"));
    assert_eq!(pack.lang, PhoneticsLanguage::Ko);
    assert!(!pack.presets.is_empty());
}

#[test]
fn korean_speech_synthesis_pcm_and_ground_truth() {
    let text = "안녕하세요! 한국어 발음, 학교, 국밥, 신라, 같이, 좋아 테스트입니다.";
    let res = synthesize(
        text,
        Some(&SynthesizeOptions {
            lang: Some("ko".to_string()),
            ..Default::default()
        }),
    )
    .expect("Korean speech synthesis should succeed");

    assert_pcm_healthy(&res.pcm, "korean_speech");
    assert!(res.ground_truth.duration > 1.0);
    assert!(res.ground_truth.syllables.len() >= 15);
    for syl in &res.ground_truth.syllables {
        assert!(syl.xmin >= 0.0 && syl.xmax > syl.xmin);
        assert!(syl.xmax <= res.ground_truth.duration + 1e-3);
    }
}

#[test]
fn multilingual_code_switch_with_korean() {
    let mixed = "안녕하세요, 今天是 Friday!";
    let spans = segment_code_switched_utterance(mixed);
    let langs: Vec<PhoneticsLanguage> = spans.iter().map(|s| s.lang).collect();
    assert!(
        langs.contains(&PhoneticsLanguage::Ko),
        "missing Ko span: {spans:?}"
    );
    assert!(
        langs.contains(&PhoneticsLanguage::Zh),
        "missing Zh span: {spans:?}"
    );
    assert!(
        langs.contains(&PhoneticsLanguage::En),
        "missing En span: {spans:?}"
    );

    let compiled = compile_multilingual_utterance(
        mixed,
        Some(&MultilingualCompileOverrides {
            lang: Some("auto".to_string()),
            ..Default::default()
        }),
    )
    .expect("code-switched ko+zh+en compile should succeed");
    assert!(compiled.plan.duration > 1.0);

    let synth = synthesize(mixed, None).expect("code-switched ko+zh+en synth should succeed");
    assert_pcm_healthy(&synth.pcm, "code_switch_ko_zh_en");
}

#[test]
fn korean_singing_liaison_double_batchim_melisma_and_arirang() {
    // 1. Preset lookup & Arirang synthesis
    let ko_presets = get_singing_presets(Some("ko"));
    assert_eq!(ko_presets.len(), 1);
    let arirang = get_singing_preset_by_id("ko_arirang").expect("ko_arirang preset must exist");
    assert_eq!(arirang.lang, SingingLanguage::Ko);

    let arirang_res = sing(&SingingScoreInput::Dsl(arirang.dsl.to_string()), None)
        .expect("Arirang singing synthesis should succeed");
    assert_pcm_healthy(&arirang_res.pcm, "arirang_singing");
    assert!(arirang_res.ground_truth.duration > 5.0);
    assert!(
        arirang_res
            .ground_truth
            .events
            .iter()
            .any(|e| e.kind == "liaison"),
        "expected cross-note liaison event (넘어 -> 너머) in Arirang"
    );

    // 2. Explicit double-batchim liaison (닭이 -> 달기, 삶을 -> 살믈) + melisma (-)
    let dsl = "@bpm 90 @lang ko @voice female @style pop\nC4/1 닭 | D4/1 이 | E4/1 - | F4/1 삶 | G4/1 을 | A4/1 -";
    let parsed = klatt_core::parse_singing_dsl(dsl, None, None).expect("parse Korean singing DSL");
    assert_eq!(detect_singing_language(&parsed.notes), SingingLanguage::Ko);

    let res = sing(&SingingScoreInput::Dsl(dsl.to_string()), None)
        .expect("Korean double-batchim + melisma singing should succeed");
    assert_pcm_healthy(&res.pcm, "ko_double_batchim_melisma");
    assert!(
        res.ground_truth.syllables.iter().any(|s| s.is_melisma),
        "expected melisma note in ground truth"
    );
}
