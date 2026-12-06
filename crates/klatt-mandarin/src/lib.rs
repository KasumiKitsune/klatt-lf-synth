//! `klatt-mandarin` — Mandarin Phonetics Frontend & Zero-Dependency Polyphone Disambiguation Bridge

pub mod acoustic_tables;
pub mod builtin_hanzi;
pub mod compiler;
pub mod hanzi;
pub mod parser;
pub mod presets;
pub mod tone_contour;
pub mod types;

pub use acoustic_tables::{
    blend_formants, consonant_spec_female, consonant_spec_male, vowel_formant,
    vowel_formant_by_gender, vowel_formant_female, vowel_formant_male, CONSONANT_SPECS_FEMALE,
    CONSONANT_SPECS_MALE, VOWEL_FORMANTS_FEMALE, VOWEL_FORMANTS_MALE,
};
pub use builtin_hanzi::{
    apply_contextual_polyphone_rules, get_builtin_hanzi_map, get_builtin_singing_hanzi_map,
    get_builtin_singing_phrase_buckets, get_builtin_singing_polyphone_phrases,
    get_builtin_speech_phrase_keys, get_builtin_speech_phrases, get_polyphone_candidates,
    lookup_neutral_tone_word, MANDARIN_NEUTRAL_TONE_WORDS,
};
pub use compiler::{
    compile_mandarin_from_resolution, compile_mandarin_utterance, eval_mandarin_subglottal_arch,
    try_compile_mandarin_utterance,
};
pub use hanzi::{
    contains_hanzi, convert_arabic_number_to_hanzi, convert_arabic_number_to_mandarin,
    convert_arabic_number_to_syllables, hanzi_to_pinyin, is_hanzi_char,
    resolve_singing_hanzi_sequence, resolve_utterance_input,
};
pub use parser::{
    classify_mandarin_prosodic_syntax, decompose_final, decompose_final_with_context,
    format_marked_pinyin, get_vowel_phone_ipa, get_vowel_phone_ipa_for_syllable,
    parse_pinyin_sequence, parse_tokens_from_resolution, select_initial_code,
};
pub use presets::{mandarin_presets, MANDARIN_PRESETS};
pub use tone_contour::{apply_tone_sandhi, eval_tone_contour};
pub use types::{
    CompileMandarinMeta, CompileMandarinResult, ConsonantMannerType, ConsonantSpec,
    DecomposedFinal, FinalSegmentSpec, FormantTuple, MandarinCompileOverrides,
    MandarinNumberSyllable, MandarinPresetGroup, MandarinPresetItem, MandarinProsodicSyntaxInfo,
    ParsedPinyinToken, PinyinTokenKind, PolyphoneCandidateOption, ResolveUtteranceOptions,
    ToneContourSample, UtteranceItemKind, UtteranceResolution, UtteranceResolvedItem,
};

#[cfg(test)]
mod tests {
    use super::*;
    use klatt_types::{PhoneticsVoice, SUPPORTED_VOICES};
    use std::collections::HashMap;

    fn assert_plan_and_ground_truth_invariants(res: &CompileMandarinResult, label: &str) {
        let plan = &res.plan;
        let gt = &res.ground_truth;

        assert!(
            plan.duration.is_finite() && plan.duration > 0.15,
            "{label}: invalid plan duration {}",
            plan.duration
        );
        assert!(
            (gt.duration - plan.duration).abs() < 1e-9,
            "{label}: gt.duration != plan.duration"
        );
        assert!(
            plan.knots.len() >= 2,
            "{label}: expected >= 2 knots, got {}",
            plan.knots.len()
        );

        for (i, k) in plan.knots.iter().enumerate() {
            assert!(k.t.is_finite() && k.t >= 0.0, "{label}: invalid knot.t at {i}");
            if i > 0 {
                assert!(
                    k.t > plan.knots[i - 1].t,
                    "{label}: non-monotonic knot timestamps at {i}: {} <= {}",
                    k.t,
                    plan.knots[i - 1].t
                );
            }
            for (fname, val_opt) in [
                ("f0", k.f0),
                ("av", k.av),
                ("rd", k.rd),
                ("ah", k.ah),
                ("tilt_db", k.tilt_db),
                ("w_nas", k.w_nas),
                ("nas_zero_hz", k.nas_zero_hz),
                ("w_lat", k.w_lat),
                ("voiced_stop", k.voiced_stop),
                ("creak", k.creak),
                ("f1", k.f1),
                ("f2", k.f2),
                ("f3", k.f3),
                ("f4", k.f4),
                ("bw1", k.bw1),
                ("bw2", k.bw2),
                ("bw3", k.bw3),
                ("bw4", k.bw4),
            ] {
                if let Some(v) = val_opt {
                    assert!(
                        v.is_finite(),
                        "{label}: NaN/Inf in knot[{i}].{fname} = {v}"
                    );
                }
            }
        }

        for (i, sc) in plan.stop_closures.iter().enumerate() {
            assert!(
                sc.start.is_finite() && sc.end.is_finite() && sc.end > sc.start,
                "{label}: invalid stop_closure[{i}]"
            );
        }
        for (i, cd) in plan.consonants.iter().enumerate() {
            assert!(
                cd.start.is_finite() && cd.end.is_finite() && cd.end > cd.start,
                "{label}: invalid consonant[{i}]"
            );
        }

        assert!(!gt.syllables.is_empty(), "{label}: empty gt.syllables");
        assert!(
            gt.syllables[0].xmin.abs() < 1e-9,
            "{label}: syllables[0].xmin != 0"
        );
        assert!(
            (gt.syllables.last().unwrap().xmax - gt.duration).abs() < 1e-6,
            "{label}: final syllable xmax != duration"
        );
        for i in 0..gt.syllables.len() {
            assert!(
                gt.syllables[i].xmax > gt.syllables[i].xmin,
                "{label}: non-positive syllable span at {i}"
            );
            if i > 0 {
                assert!(
                    (gt.syllables[i].xmin - gt.syllables[i - 1].xmax).abs() < 1e-6,
                    "{label}: syllable gap/overlap at {i}"
                );
            }
        }

        assert!(!gt.phones.is_empty(), "{label}: empty gt.phones");
        assert!(
            gt.phones[0].xmin.abs() < 1e-9,
            "{label}: phones[0].xmin != 0"
        );
        assert!(
            (gt.phones.last().unwrap().xmax - gt.duration).abs() < 1e-6,
            "{label}: final phone xmax != duration"
        );
        for i in 0..gt.phones.len() {
            assert!(
                gt.phones[i].xmax > gt.phones[i].xmin,
                "{label}: non-positive phone span at {i}"
            );
            if i > 0 {
                assert!(
                    (gt.phones[i].xmin - gt.phones[i - 1].xmax).abs() < 1e-6,
                    "{label}: phone gap/overlap at {i}"
                );
                assert!(
                    !(gt.phones[i].role == "silence" && gt.phones[i - 1].role == "silence"),
                    "{label}: unmerged adjacent silence phones at {i}"
                );
            }
        }

        for i in 1..gt.events.len() {
            assert!(
                gt.events[i].t >= gt.events[i - 1].t,
                "{label}: unsorted events at {i}"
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
            "{label}: target_guide segments mismatch audible phones"
        );
    }

    fn stats(vals: &[f64]) -> (f64, f64, f64) {
        let n = vals.len().max(1) as f64;
        let mean = vals.iter().sum::<f64>() / n;
        let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
        let std = var.sqrt();
        let cv = std / mean.abs().max(1e-9);
        (mean, std, cv)
    }

    fn syllable_knot_semitones(res: &CompileMandarinResult, syl_idx: usize) -> Vec<f64> {
        let active: Vec<&klatt_types::GroundTruthSyllable> = res
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .collect();
        let syl = active[syl_idx];
        let f0_ref = res.meta.f0_ref;
        res.plan
            .knots
            .iter()
            .filter(|k| {
                k.t >= syl.xmin + 0.014
                    && k.t <= syl.xmax - 0.005
                    && k.av.unwrap_or(0.0) > 0.12
            })
            .map(|k| 12.0 * (k.f0.unwrap_or(f0_ref) / f0_ref).log2())
            .collect()
    }

    #[test]
    fn test_zero_dep_hanzi_and_polyphone_disambiguation() {
        assert_eq!(
            hanzi_to_pinyin("春风拂过江南水乡，今天天气格外晴朗"),
            "chun1 feng1 fu2 guo4 jiang1 nan2 shui3 xiang1 / jin1 tian1 tian1 qi4 ge2 wai4 qing2 lang3"
        );
        assert_eq!(hanzi_to_pinyin("女驸马"), "nv3 fu4 ma3");
        assert_eq!(
            hanzi_to_pinyin("为救李郎离家园"),
            "wei4 jiu4 li3 lang2 li2 jia1 yuan2"
        );
        assert_eq!(
            hanzi_to_pinyin("谁料皇榜中状元，中状元着红袍"),
            "shei2 liao4 huang2 bang3 zhong4 zhuang4 yuan2 / zhong4 zhuang4 yuan2 zhuo2 hong2 pao2"
        );

        let poly_cases = [
            ("银行行长", "yin2 hang2 hang2 zhang3", "yín háng háng zhǎng", 3),
            ("音乐快乐", "yin1 yue4 kuai4 le4", "yīn yuè kuài lè", 2),
            ("重要重来", "zhong4 yao4 chong2 lai2", "zhòng yào chóng lái", 2),
            ("长大长短", "zhang3 da4 chang2 duan3", "zhǎng dà cháng duǎn", 3),
            ("少年多少", "shao4 nian2 duo1 shao3", "shào nián duō shǎo", 2),
            ("苦难难忘", "ku3 nan4 nan2 wang4", "kǔ nàn nán wàng", 2),
            ("归还还是", "gui1 huan2 hai2 shi4", "guī huán hái shì", 2),
            ("着急看着执着", "zhao2 ji2 kan4 zhe5 zhi2 zhuo2", "zháo jí kàn zhe zhí zhuó", 3),
            ("了解了不起好了", "liao3 jie3 liao3 bu5 qi3 hao3 le5", "liǎo jiě liǎo bu qǐ hǎo le", 3),
            ("的确目的我的", "di2 que4 mu4 di4 wo3 de5", "dí què mù dì wǒ de", 3),
            ("大地慢慢地", "da4 di4 man4 man4 de5", "dà dì màn màn de", 2),
            ("得到总得跑得快", "de2 dao4 zong3 dei3 pao3 de5 kuai4", "dé dào zǒng děi pǎo de kuài", 3),
        ];

        for (input, exp_py, exp_marked, min_poly) in poly_cases {
            let res = resolve_utterance_input(input, None, None);
            assert!(res.has_hanzi, "{input}");
            assert_eq!(res.pinyin, exp_py, "{input} pinyin");
            assert_eq!(res.marked_pinyin, exp_marked, "{input} marked");
            assert!(
                res.polyphone_count >= min_poly,
                "{input}: expected >= {min_poly} polyphones, got {}",
                res.polyphone_count
            );
            let comp = compile_mandarin_utterance(input, None);
            assert_plan_and_ground_truth_invariants(&comp, input);
        }

        let mut ov = HashMap::new();
        ov.insert(1, "xing2".to_string());
        let overridden = resolve_utterance_input("银行行长", Some(&ov), None);
        assert_eq!(overridden.pinyin, "yin2 xing2 hang2 zhang3");
        assert!(overridden.items[1].overridden);
        assert!(!overridden.items[2].overridden);
        let comp_ov = compile_mandarin_from_resolution(&overridden, None);
        assert_plan_and_ground_truth_invariants(&comp_ov, "银行行长-overridden");
    }

    #[test]
    fn test_singing_hanzi_sequence_cross_melisma_and_erhua() {
        let to_vec = |arr: &[&str]| -> Vec<String> { arr.iter().map(|s| s.to_string()).collect() };

        assert_eq!(
            resolve_singing_hanzi_sequence(&to_vec(&["长", "-", "~", "亭", "外"])),
            vec![
                Some("chang2".to_string()),
                None,
                None,
                Some("ting2".to_string()),
                Some("wai4".to_string()),
            ]
        );
        assert_eq!(
            resolve_singing_hanzi_sequence(&to_vec(&["长", "-", "大"])),
            vec![Some("zhang3".to_string()), None, Some("da4".to_string())]
        );
        assert_eq!(
            resolve_singing_hanzi_sequence(&to_vec(&[
                "长", "-", "亭", "R", "长", "-", "大", "R", "今", "~", "朝", "R", "还", "-", "乡",
                "R", "还", "是"
            ])),
            vec![
                Some("chang2".to_string()),
                None,
                Some("ting2".to_string()),
                None,
                Some("zhang3".to_string()),
                None,
                Some("da4".to_string()),
                None,
                Some("jin1".to_string()),
                None,
                Some("zhao1".to_string()),
                None,
                Some("huan2".to_string()),
                None,
                Some("xiang1".to_string()),
                None,
                Some("hai2".to_string()),
                Some("shi5".to_string()),
            ]
        );
        assert_eq!(
            resolve_singing_hanzi_sequence(&to_vec(&["女", "驸", "马"])),
            vec![
                Some("nv3".to_string()),
                Some("fu4".to_string()),
                Some("ma3".to_string()),
            ]
        );
        assert_eq!(
            resolve_singing_hanzi_sequence(&to_vec(&["红", "花儿", "-", "鸟儿"])),
            vec![
                Some("hong2".to_string()),
                Some("hua1r".to_string()),
                None,
                Some("niao3r".to_string()),
            ]
        );
    }

    #[test]
    fn test_pinyin_parsing_orthography_erhua_numbers_and_mixed_english() {
        let mixed = resolve_utterance_input("你好，nǐ hǎo lu:4 jü1 qü2 xü3 yü4", None, None);
        assert_eq!(mixed.pinyin, "ni3 hao3 / ni3 hao3 lv4 ju1 qu2 xu3 yu4");
        assert_eq!(mixed.marked_pinyin, "nǐ hǎo / nǐ hǎo lǜ jū qú xǔ yù");

        let ai = resolve_utterance_input("AI很厉害，他去了LA，他说he go", None, None);
        assert_eq!(ai.display_text, "很厉害他去了他说");
        assert!(!ai.pinyin.contains("ai5") && !ai.pinyin.contains("la5") && !ai.pinyin.contains("he5"));

        let huar_toks = parse_pinyin_sequence("花儿 玩儿 一点儿 hua1r diǎnr", true);
        let huar_syls: Vec<&ParsedPinyinToken> = huar_toks
            .iter()
            .filter(|t| t.kind == PinyinTokenKind::Syllable)
            .collect();
        assert_eq!(huar_syls.len(), 6);
        assert_eq!(huar_syls[0].final_str.as_deref(), Some("uar"));
        assert_eq!(huar_syls[1].final_str.as_deref(), Some("uanr"));
        assert_eq!(huar_syls[3].final_str.as_deref(), Some("ianr"));
        assert_eq!(huar_syls[4].final_str.as_deref(), Some("uar"));
        assert_eq!(huar_syls[5].final_str.as_deref(), Some("ianr"));

        let nver_toks = parse_pinyin_sequence("女儿", true);
        assert_eq!(nver_toks.len(), 2);
        assert_eq!(nver_toks[0].final_str.as_deref(), Some("v"));
        assert_eq!(nver_toks[1].final_str.as_deref(), Some("er"));

        let huar_comp = compile_mandarin_utterance("花儿", None);
        assert_plan_and_ground_truth_invariants(&huar_comp, "花儿");
        let min_voiced_f3 = huar_comp
            .plan
            .knots
            .iter()
            .filter(|k| k.av.unwrap_or(0.0) > 0.25)
            .filter_map(|k| k.f3)
            .fold(f64::INFINITY, f64::min);
        assert!(
            min_voiced_f3 < 1900.0,
            "Expected retroflex erhua F3 plunge < 1900 Hz, got {min_voiced_f3}"
        );

        assert_eq!(
            convert_arabic_number_to_mandarin("2026年"),
            "er4 ling2 er4 liu4 nian2"
        );
        assert_eq!(convert_arabic_number_to_mandarin("100"), "yi1 bai3");
        assert_eq!(convert_arabic_number_to_mandarin("3.5"), "san1 dian3 wu3");
        assert_eq!(convert_arabic_number_to_mandarin("-12"), "fu4 shi2 er4");
        assert_eq!(
            convert_arabic_number_to_mandarin("10005"),
            "yi1 wan4 ling2 wu3"
        );
        assert_eq!(
            hanzi_to_pinyin("银行行长2026年3月15日"),
            "yin2 hang2 hang2 zhang3 er4 ling2 er4 liu4 nian2 san1 yue4 shi2 wu3 ri4"
        );

        for phrase in ["嗯，好的", "哼，走吧", "唔，我想想", "欸，你看", "饕餮", "魑魅魍魉"] {
            let comp = compile_mandarin_utterance(phrase, None);
            assert!(comp.meta.syllable_count >= 2, "{phrase}");
            assert_plan_and_ground_truth_invariants(&comp, phrase);
        }
    }

    #[test]
    fn test_tone_sandhi_neutral_tone_and_modal_contour() {
        let zlh = compile_mandarin_utterance("纸老虎", None);
        let zlh_surf: Vec<i32> = zlh.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(zlh_surf, vec![30, 2, 3]);

        let zlg = compile_mandarin_utterance("展览馆", None);
        let zlg_surf: Vec<i32> = zlg.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(zlg_surf, vec![2, 2, 3]);

        let yige = compile_mandarin_utterance("一个 一天 第一 看一看 不去 看不见", None);
        let surf: Vec<i32> = yige
            .tokens
            .iter()
            .filter(|t| t.kind == PinyinTokenKind::Syllable)
            .filter_map(|t| t.surface_tone)
            .collect();
        assert_eq!(surf, vec![2, 4, 4, 1, 4, 1, 4, 5, 4, 2, 4, 4, 5, 4]);
        let yige5 = compile_mandarin_utterance("yi1 ge5", None);
        assert_eq!(
            yige5.tokens.iter().filter_map(|t| t.surface_tone).collect::<Vec<_>>(),
            vec![2, 5]
        );

        let dx_def = compile_mandarin_utterance("东西", None);
        assert_eq!(
            dx_def.tokens.iter().filter_map(|t| t.surface_tone).collect::<Vec<_>>(),
            vec![1, 5]
        );
        let strict_ov = MandarinCompileOverrides {
            lexical_neutral_tone: Some(false),
            ..Default::default()
        };
        let dx_strict = compile_mandarin_utterance("东西", Some(&strict_ov));
        assert_eq!(
            dx_strict
                .tokens
                .iter()
                .filter_map(|t| t.pinyin.as_deref())
                .collect::<Vec<_>>(),
            vec!["dong1", "xi1"]
        );
        assert!(dx_strict.ground_truth.duration > dx_def.ground_truth.duration);

        let ah_strict = parse_pinyin_sequence("你好啊", false);
        assert_eq!(ah_strict[2].tone, Some(1));

        let shijie = compile_mandarin_utterance("世界", None);
        let st1 = syllable_knot_semitones(&shijie, 0);
        let st2 = syllable_knot_semitones(&shijie, 1);
        let span1 = st1.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - st1.iter().cloned().fold(f64::INFINITY, f64::min);
        let span2 = st2.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - st2.iter().cloned().fold(f64::INFINITY, f64::min);
        let end1 = *st1.last().unwrap();
        let end2 = *st2.last().unwrap();
        assert!(end1 > -0.4 && end1 < 1.2, "Expected half-fall T4 end in [-0.4, 1.2], got {end1}");
        assert!(end2 < -2.2, "Expected full-fall T4 end < -2.2, got {end2}");
        assert!(span2 > span1 * 1.45, "Expected span2 ({span2}) > span1 ({span1}) * 1.45");

        let para = compile_mandarin_utterance(
            "你好世界。今天天气真不错，我们一起去公园散步吧。银行行长说，这个问题其实很容易解决。你准备好了吗？",
            None,
        );
        assert_eq!(para.meta.syllable_count, 43);
        assert_plan_and_ground_truth_invariants(&para, "benchmark-43");
        for k in &para.plan.knots {
            assert_eq!(k.creak.unwrap_or(0.0), 0.0);
        }

        let iso_ma3 = compile_mandarin_utterance("ma3", None);
        let max_creak = iso_ma3
            .plan
            .knots
            .iter()
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        assert!(max_creak > 0.0 && max_creak < 0.025);

        for tone in [1, 2, 3, 30, 4, 40, 5] {
            for step in 0..=20 {
                let u = (step as f64) / 20.0;
                let samp = eval_tone_contour(tone, u, 1, 0.5, 0.0, false, None, 4);
                assert!(samp.rd_mod.abs() <= 0.04 + 1e-9);
            }
        }
    }

    #[test]
    fn test_route3_prosody_elasticity_and_subglottal_arch() {
        let text = "春风拂过江南水乡，今天天气格外晴朗。";
        let ov = MandarinCompileOverrides {
            voice: Some(PhoneticsVoice::Female),
            seed: Some(20261205),
            ..Default::default()
        };
        let res = compile_mandarin_utterance(text, Some(&ov));
        assert_plan_and_ground_truth_invariants(&res, "route3-16char");

        let syls: Vec<&klatt_types::GroundTruthSyllable> = res
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .collect();
        assert_eq!(syls.len(), 16);
        let dur_of = |idx: usize| syls[idx].xmax - syls[idx].xmin;

        assert!(dur_of(3) > dur_of(2) * 1.15);
        assert!(dur_of(5) > dur_of(4) * 1.15);
        assert!(dur_of(7) > dur_of(6) * 1.35);
        assert!(dur_of(11) > dur_of(10) * 1.25);
        assert!(dur_of(9) > dur_of(8) * 1.12);
        assert!(dur_of(13) > dur_of(12) * 1.12);
        assert!(dur_of(15) > dur_of(14) * 1.35);

        let centers: Vec<f64> = syls.iter().map(|s| 0.5 * (s.xmin + s.xmax)).collect();
        let iois: Vec<f64> = centers.windows(2).map(|w| w[1] - w[0]).collect();
        let (_, _, syl_rhythm_cv) = stats(&iois);
        assert!(syl_rhythm_cv >= 0.42);

        let c2_start = syls[8].xmin;
        let c2_end = syls[15].xmax;
        let c2_span = c2_end - c2_start;
        let focal_knots: Vec<&klatt_types::SynthesisKnot> = res
            .plan
            .knots
            .iter()
            .filter(|k| {
                k.t >= c2_start + 0.16 * c2_span
                    && k.t <= c2_start + 0.48 * c2_span
                    && k.av.unwrap_or(0.0) > 0.55
            })
            .collect();
        let tail_knots: Vec<&klatt_types::SynthesisKnot> = res
            .plan
            .knots
            .iter()
            .filter(|k| {
                k.t >= c2_start + 0.74 * c2_span
                    && k.t <= c2_end - 0.025
                    && k.av.unwrap_or(0.0) > 0.35
            })
            .collect();
        assert!(!focal_knots.is_empty() && !tail_knots.is_empty());

        let max_focal_av = focal_knots
            .iter()
            .filter_map(|k| k.av)
            .fold(0.0_f64, f64::max);
        let (mean_tail_av, _, _) =
            stats(&tail_knots.iter().filter_map(|k| k.av).collect::<Vec<_>>());
        let min_focal_tilt = focal_knots
            .iter()
            .filter_map(|k| k.tilt_db)
            .fold(f64::INFINITY, f64::min);
        let (mean_tail_tilt, _, _) = stats(
            &tail_knots
                .iter()
                .filter_map(|k| k.tilt_db)
                .collect::<Vec<_>>(),
        );
        let (mean_focal_rd, _, _) =
            stats(&focal_knots.iter().filter_map(|k| k.rd).collect::<Vec<_>>());
        let (mean_tail_rd, _, _) =
            stats(&tail_knots.iter().filter_map(|k| k.rd).collect::<Vec<_>>());

        assert!(20.0 * (max_focal_av / mean_tail_av).log10() >= 1.6);
        assert!(mean_tail_tilt - min_focal_tilt >= 2.2);
        assert!(mean_tail_rd > mean_focal_rd + 0.02);

        let bridge = compile_mandarin_utterance("春风把柳枝吹过河岸，今天真暖和啊！", None);
        let b_syls: Vec<&klatt_types::GroundTruthSyllable> = bridge
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .collect();
        let feng_dur = b_syls[1].xmax - b_syls[1].xmin;
        let ba_dur = b_syls[2].xmax - b_syls[2].xmin;
        assert!(ba_dur < feng_dur * 0.85);
        assert_eq!(b_syls[14].tone, 5);
    }

    #[test]
    fn test_acoustic_tables_voices_and_presets_contract() {
        assert!(vowel_formant("a_mid").is_some());
        assert!(vowel_formant("ɿ").is_some());
        assert!(vowel_formant("ʅ").is_some());
        assert!(vowel_formant("er").is_some());
        assert!(vowel_formant("nonexistent").is_none());

        for code in [
            "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "zh", "ch", "sh",
            "r", "z", "c", "s", "w", "y", "glottal",
        ] {
            let f_spec = consonant_spec_female(code).expect(code);
            let m_spec = consonant_spec_male(code).expect(code);
            if let (Some(fl), Some(ml)) = (f_spec.locus, m_spec.locus) {
                assert!((ml[0] - fl[0] * 0.85).abs() < 1e-6);
            }
        }

        let blended =
            blend_formants([300.0, 2000.0, 3000.0, 4000.0], [700.0, 1200.0, 2600.0, 3600.0], 0.25);
        assert!((blended[0] - 400.0).abs() < 1e-9);
        assert!((blended[1] - 1800.0).abs() < 1e-9);

        assert_eq!(select_initial_code("j", "ve"), "j_v");
        assert_eq!(select_initial_code("j", "ia"), "j_cons");
        assert_eq!(select_initial_code("zh", "ua"), "zh_u");
        assert_eq!(get_vowel_phone_ipa("zhi"), "ʅ");
        assert_eq!(get_vowel_phone_ipa("zi"), "ɿ");
        assert_eq!(get_vowel_phone_ipa("iao"), "iɑʊ");
        assert_eq!(get_vowel_phone_ipa("ianr"), "iɐɚ");
        assert_eq!(format_marked_pinyin("lv", 4), "lǜ");
        assert_eq!(format_marked_pinyin("jv", 1), "jū");
        assert_eq!(decompose_final("iang").coda, Some("ng"));

        for &voice in &SUPPORTED_VOICES {
            let ov = MandarinCompileOverrides {
                voice: Some(voice),
                ..Default::default()
            };
            let comp = compile_mandarin_utterance("你好世界，我们一起去公园吧。", Some(&ov));
            assert_eq!(comp.plan.voice, voice);
            assert_eq!(comp.meta.voice, voice);
            assert_plan_and_ground_truth_invariants(&comp, voice.as_str());
        }

        let groups = mandarin_presets();
        assert_eq!(groups.len(), 5);
        let mut count = 0;
        for g in groups {
            for item in g.items {
                count += 1;
                let comp = compile_mandarin_utterance(item.pinyin, None);
                assert_plan_and_ground_truth_invariants(&comp, item.id);
            }
        }
        assert_eq!(count, 16);

        let empty = compile_mandarin_utterance("   ", None);
        assert_eq!(empty.meta.syllable_count, 0);
        assert_plan_and_ground_truth_invariants(&empty, "empty");
    }

    #[test]
    fn test_exact_ts_compiler_trajectory_parity() {
        struct TsRef {
            s: &'static str,
            dur: f64,
            seed: u32,
            knots: usize,
            stops: usize,
            cons: usize,
            syls: usize,
            phones: usize,
            bounds: usize,
            k_mid_t: f64,
            k_mid_f0: f64,
            k_mid_av: f64,
            k_mid_rd: f64,
            k_mid_tilt: f64,
            k_mid_f1: f64,
            k_mid_f2: f64,
            k_mid_f3: f64,
        }

        let refs = [
            TsRef {
                s: "春风拂过江南水乡，今天天气格外晴朗。",
                dur: 4.488132,
                seed: 14211539,
                knots: 304,
                stops: 9,
                cons: 23,
                syls: 16,
                phones: 52,
                bounds: 51,
                k_mid_t: 2.1965344000000004,
                k_mid_f0: 265.43797869482256,
                k_mid_av: 0.0,
                k_mid_rd: 1.165,
                k_mid_tilt: 1.1928224337596824,
                k_mid_f1: 338.4,
                k_mid_f2: 2059.5,
                k_mid_f3: 3146.75,
            },
            TsRef {
                s: "你好世界。今天天气真不错，我们一起去公园散步吧。银行行长说，这个问题其实很容易解决。你准备好了吗？",
                dur: 10.5891532,
                seed: 1924694113,
                knots: 783,
                stops: 22,
                cons: 53,
                syls: 43,
                phones: 129,
                bounds: 128,
                k_mid_t: 5.1177323999999995,
                k_mid_f0: 197.42319114955848,
                k_mid_av: 0.17664448551161052,
                k_mid_rd: 1.18,
                k_mid_tilt: 5.5475,
                k_mid_f1: 860.0,
                k_mid_f2: 1490.0,
                k_mid_f3: 3000.0,
            },
            TsRef {
                s: "ba1 / pa1",
                dur: 1.1030000000000002,
                seed: 296261909,
                knots: 47,
                stops: 2,
                cons: 3,
                syls: 2,
                phones: 7,
                bounds: 6,
                k_mid_t: 0.495,
                k_mid_f0: 278.2968936414892,
                k_mid_av: 0.0,
                k_mid_rd: 1.24,
                k_mid_tilt: 1.0750000000000002,
                k_mid_f1: 524.5,
                k_mid_f2: 1143.5,
                k_mid_f3: 2747.0,
            },
            TsRef {
                s: "花儿",
                dur: 0.5720000000000001,
                seed: 3927872012,
                knots: 22,
                stops: 0,
                cons: 1,
                syls: 1,
                phones: 4,
                bounds: 3,
                k_mid_t: 0.267,
                k_mid_f0: 280.4313805833648,
                k_mid_av: 0.8777712904881523,
                k_mid_rd: 0.8897954015582957,
                k_mid_tilt: -2.558133742881208,
                k_mid_f1: 682.5563523748338,
                k_mid_f2: 1553.4347056249246,
                k_mid_f3: 2200.8126162183307,
            },
            TsRef {
                s: "银行行长2026年3月15日",
                dur: 2.9419200000000005,
                seed: 1585121420,
                knots: 206,
                stops: 1,
                cons: 7,
                syls: 14,
                phones: 36,
                bounds: 35,
                k_mid_t: 1.39256,
                k_mid_f0: 236.48217419927755,
                k_mid_av: 0.5983109188158342,
                k_mid_rd: 1.02,
                k_mid_tilt: 0.5,
                k_mid_f1: 413.95340799999997,
                k_mid_f2: 1746.22592,
                k_mid_f3: 2408.8768,
            },
        ];

        for r in refs {
            let out = compile_mandarin_utterance(r.s, None);
            assert!((out.plan.duration - r.dur).abs() < 1e-9);
            assert_eq!(out.plan.seed, r.seed);
            assert_eq!(out.plan.knots.len(), r.knots);
            assert_eq!(out.plan.stop_closures.len(), r.stops);
            assert_eq!(out.plan.consonants.len(), r.cons);
            assert_eq!(out.meta.syllable_count, r.syls);
            assert_eq!(out.ground_truth.phones.len(), r.phones);
            assert_eq!(out.ground_truth.target_guide.boundary_count, r.bounds);

            let km = &out.plan.knots[out.plan.knots.len() / 2];
            assert!((km.t - r.k_mid_t).abs() < 1e-9);
            assert!((km.f0.unwrap() - r.k_mid_f0).abs() < 1e-9);
            assert!((km.av.unwrap() - r.k_mid_av).abs() < 1e-9);
            assert!((km.rd.unwrap() - r.k_mid_rd).abs() < 1e-9);
            assert!((km.tilt_db.unwrap() - r.k_mid_tilt).abs() < 1e-9);
            assert!((km.f1.unwrap() - r.k_mid_f1).abs() < 1e-9);
            assert!((km.f2.unwrap() - r.k_mid_f2).abs() < 1e-9);
            assert!((km.f3.unwrap() - r.k_mid_f3).abs() < 1e-9);
        }
    }

    #[test]
    fn test_segmental_liaison_nasal_orality_and_pause_f0_preanchor() {
        let bench = compile_mandarin_utterance(
            "你好世界。今天天气真不错，我们一起去公园散步吧。银行行长说，这个问题其实很容易解决。",
            None,
        );
        let active_syls: Vec<&klatt_types::GroundTruthSyllable> = bench
            .ground_truth
            .syllables
            .iter()
            .filter(|s| !s.text.is_empty())
            .collect();

        for (prev_hz, glide_hz) in [("们", "一"), ("公", "园"), ("个", "问"), ("容", "易")] {
            let idx = active_syls
                .iter()
                .enumerate()
                .position(|(i, s)| i > 0 && active_syls[i - 1].text == prev_hz && s.text == glide_hz)
                .expect("liaison pair");
            let prev_syl = active_syls[idx - 1];
            let cur_syl = active_syls[idx];
            assert!((cur_syl.xmin - prev_syl.xmax).abs() < 1e-5);
            let glide_phone = bench
                .ground_truth
                .phones
                .iter()
                .find(|p| p.role == "sonorant_initial" && (p.xmin - cur_syl.xmin).abs() < 1e-4)
                .expect("glide phone");
            for k in bench.plan.knots.iter().filter(|k| {
                k.t >= glide_phone.xmin - 0.004 && k.t <= glide_phone.xmax + 0.008
            }) {
                let av = k.av.unwrap_or(0.0);
                let rd = k.rd.unwrap_or(1.0);
                assert!(av >= 0.65 && av <= 0.86);
                assert!(rd <= 1.18);
                assert_eq!(k.creak.unwrap_or(0.0), 0.0);
            }
        }

        let nasal = compile_mandarin_utterance("今天 银行行长 公园", None);
        let phones = &nasal.ground_truth.phones;
        for i in 0..phones.len().saturating_sub(1) {
            if phones[i].role == "vowel" && phones[i + 1].role == "coda_nasal" {
                let rhyme_start = phones[i].xmin;
                let rhyme_dur = phones[i + 1].xmax - rhyme_start;
                let cutoff = rhyme_start + 0.58 * rhyme_dur;
                for k in nasal
                    .plan
                    .knots
                    .iter()
                    .filter(|k| k.t >= rhyme_start + 0.002 && k.t <= cutoff)
                {
                    assert!(k.w_nas.unwrap_or(0.0) <= 0.08);
                }
            }
        }

        let punct_toks = parse_pinyin_sequence("苹果、香蕉，橘子 / 葡萄；西瓜。你吃吗？好的！去吧", true);
        let pauses: Vec<f64> = punct_toks
            .iter()
            .filter(|t| t.kind == PinyinTokenKind::Pause)
            .filter_map(|t| t.duration_sec)
            .collect();
        assert_eq!(pauses.len(), 7);
        assert!(pauses[0] < pauses[1] && pauses[1] < pauses[3] && pauses[3] < pauses[4]);

        let q_qu = compile_mandarin_utterance("今天去不去？", None);
        let s_qu = compile_mandarin_utterance("今天不去。", None);
        let q_sts = syllable_knot_semitones(&q_qu, 4);
        let s_sts = syllable_knot_semitones(&s_qu, 3);
        assert!(q_sts[0] > *q_sts.last().unwrap() + 2.0);
        assert!(*q_sts.last().unwrap() > *s_sts.last().unwrap() + 1.8);

        for probe in ["hao3 . ma1", "hao3 , na4", "hao3 . la1"] {
            let out = compile_mandarin_utterance(probe, None);
            let syl2 = out
                .ground_truth
                .syllables
                .iter()
                .filter(|s| s.tone > 0)
                .nth(1)
                .unwrap();
            let pre_sil = out
                .plan
                .knots
                .iter()
                .filter(|k| k.t <= syl2.xmin - 0.025 && k.t >= syl2.xmin - 0.22 && k.av == Some(0.0))
                .last()
                .unwrap();
            let first_voi = out
                .plan
                .knots
                .iter()
                .find(|k| k.t >= syl2.xmin && k.av.unwrap_or(0.0) > 0.2)
                .unwrap();
            let cents = (1200.0 * (first_voi.f0.unwrap() / pre_sil.f0.unwrap()).log2()).abs();
            assert!(cents < 35.0);
        }

        let slow = compile_mandarin_utterance(
            "今天天气真不错。",
            Some(&MandarinCompileOverrides {
                speed: Some(0.5),
                ..Default::default()
            }),
        );
        let fast = compile_mandarin_utterance(
            "今天天气真不错。",
            Some(&MandarinCompileOverrides {
                speed: Some(2.5),
                ..Default::default()
            }),
        );
        assert!(slow.plan.duration > fast.plan.duration * 2.5);
        assert_plan_and_ground_truth_invariants(&slow, "speed-0.5");
        assert_plan_and_ground_truth_invariants(&fast, "speed-2.5");
    }

    #[test]
    fn test_public_api_exact_function_and_type_signatures() {
        let _f1: fn(&str, Option<&MandarinCompileOverrides>) -> CompileMandarinResult =
            compile_mandarin_utterance;
        let _f2: fn(&str, bool) -> Vec<ParsedPinyinToken> = parse_pinyin_sequence;
        let _f3: fn(&str) -> String = hanzi_to_pinyin;
        let _f4: fn(&str) -> String = convert_arabic_number_to_mandarin;
        let _f5: fn(&str) -> Option<[f64; 4]> = vowel_formant;
        let _f6: fn(&str) -> Option<&'static ConsonantSpec> = consonant_spec_female;
        let _f7: fn(&str) -> Option<&'static ConsonantSpec> = consonant_spec_male;
        let _f8: fn([f64; 4], [f64; 4], f64) -> [f64; 4] = blend_formants;
        let _f9: fn(&str) -> DecomposedFinal = decompose_final;
        let _f10: fn(&str, &str) -> &'static str = select_initial_code;
        let _f11: fn(&str) -> &'static str = get_vowel_phone_ipa;
        let _f12: fn(&str, i32) -> String = format_marked_pinyin;
        let _f13: fn(&[String]) -> Vec<Option<String>> = resolve_singing_hanzi_sequence;
        let _f14: fn() -> &'static [MandarinPresetGroup] = mandarin_presets;

        let _manner = ConsonantMannerType::StopUnasp;
        let _seg = FinalSegmentSpec {
            v: "a_mid",
            w: 1.0,
            fixed_sec: None,
        };
        let _preset_item: &MandarinPresetItem = &mandarin_presets()[0].items[0];
        let _meta: CompileMandarinMeta = compile_mandarin_utterance("ma1", None).meta;
        assert_eq!(_meta.lang, "zh");
        assert_eq!(_preset_item.id, "ba-pa");
        assert_eq!(_manner.as_str(), "stop_unasp");
        assert_eq!(_seg.v, "a_mid");
    }
}
