//! `klatt-mandarin` — Mandarin Phonetics Frontend & Zero-Dependency Polyphone Disambiguation Bridge

pub mod acoustic_tables;
pub mod builtin_hanzi;
pub mod builtin_hanzi_data;
pub mod compiler;
pub mod hanzi;
pub mod parser;
pub mod presets;
pub mod segmenter;
pub mod tone_contour;
pub mod types;

pub use acoustic_tables::{
    blend_formants, consonant_spec_by_gender, consonant_spec_female, consonant_spec_male,
    vowel_formant, vowel_formant_by_gender, vowel_formant_female, vowel_formant_male,
    CONSONANT_SPECS_FEMALE, CONSONANT_SPECS_MALE, VOWEL_FORMANTS_FEMALE, VOWEL_FORMANTS_MALE,
};
pub use builtin_hanzi::{
    apply_contextual_polyphone_rules, get_builtin_hanzi_map, get_builtin_singing_hanzi_map,
    get_builtin_singing_phrase_buckets, get_builtin_singing_polyphone_phrases,
    get_builtin_speech_phrase_keys, get_builtin_speech_phrases, get_polyphone_candidates,
    lookup_builtin_hanzi_char, lookup_neutral_tone_word, trad_to_simp_char, trad_to_simp_str,
    MANDARIN_NEUTRAL_TONE_WORDS,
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
pub use segmenter::{has_jieba_segmenter, segment_hanzi_with_pos};
pub use tone_contour::{apply_tone_sandhi, apply_tone_sandhi_with_context, eval_tone_contour};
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
            assert!(
                k.t.is_finite() && k.t >= 0.0,
                "{label}: invalid knot.t at {i}"
            );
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
                    assert!(v.is_finite(), "{label}: NaN/Inf in knot[{i}].{fname} = {v}");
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
                k.t >= syl.xmin + 0.014 && k.t <= syl.xmax - 0.005 && k.av.unwrap_or(0.0) > 0.12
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
            (
                "银行行长",
                "yin2 hang2 hang2 zhang3",
                "yín háng háng zhǎng",
                3,
            ),
            ("音乐快乐", "yin1 yue4 kuai4 le4", "yīn yuè kuài lè", 2),
            (
                "重要重来",
                "zhong4 yao4 chong2 lai2",
                "zhòng yào chóng lái",
                2,
            ),
            (
                "长大长短",
                "zhang3 da4 chang2 duan3",
                "zhǎng dà cháng duǎn",
                3,
            ),
            (
                "少年多少",
                "shao4 nian2 duo1 shao3",
                "shào nián duō shǎo",
                2,
            ),
            ("苦难难忘", "ku3 nan4 nan2 wang4", "kǔ nàn nán wàng", 2),
            ("归还还是", "gui1 huan2 hai2 shi4", "guī huán hái shì", 2),
            (
                "着急看着执着",
                "zhao2 ji2 kan4 zhe5 zhi2 zhuo2",
                "zháo jí kàn zhe zhí zhuó",
                3,
            ),
            (
                "了解了不起好了",
                "liao3 jie3 liao3 bu5 qi3 hao3 le5",
                "liǎo jiě liǎo bu qǐ hǎo le",
                3,
            ),
            (
                "的确目的我的",
                "di2 que4 mu4 di4 wo3 de5",
                "dí què mù dì wǒ de",
                3,
            ),
            ("大地慢慢地", "da4 di4 man4 man4 de5", "dà dì màn màn de", 2),
            (
                "得到总得跑得快",
                "de2 dao4 zong3 dei3 pao3 de5 kuai4",
                "dé dào zǒng děi pǎo de kuài",
                3,
            ),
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
        assert!(
            !ai.pinyin.contains("ai5") && !ai.pinyin.contains("la5") && !ai.pinyin.contains("he5")
        );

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

        for phrase in [
            "嗯，好的",
            "哼，走吧",
            "唔，我想想",
            "欸，你看",
            "饕餮",
            "魑魅魍魉",
        ] {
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
            yige5
                .tokens
                .iter()
                .filter_map(|t| t.surface_tone)
                .collect::<Vec<_>>(),
            vec![2, 5]
        );

        let dx_def = compile_mandarin_utterance("东西", None);
        assert_eq!(
            dx_def
                .tokens
                .iter()
                .filter_map(|t| t.surface_tone)
                .collect::<Vec<_>>(),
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
        assert!(
            end1 > -0.4 && end1 < 1.2,
            "Expected half-fall T4 end in [-0.4, 1.2], got {end1}"
        );
        assert!(end2 < -2.2, "Expected full-fall T4 end < -2.2, got {end2}");
        assert!(
            span2 > span1 * 1.45,
            "Expected span2 ({span2}) > span1 ({span1}) * 1.45"
        );

        let para = compile_mandarin_utterance(
            "你好世界。今天天气真不错，我们一起去公园散步吧。银行行长说，这个问题其实很容易解决。你准备好了吗？",
            None,
        );
        assert_eq!(para.meta.syllable_count, 43);
        assert_plan_and_ground_truth_invariants(&para, "benchmark-43");
        // Connected speech restricts gentle creak strictly to prepausal/isolated full-T3 troughs (0.0 on internal half-T3)
        let para_max_creak = para
            .plan
            .knots
            .iter()
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        assert!(
            para_max_creak <= 0.12,
            "Expected gentle connected creak <= 0.12, got {para_max_creak}"
        );

        let iso_ma3 = compile_mandarin_utterance("ma3", None);
        let max_creak = iso_ma3
            .plan
            .knots
            .iter()
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        assert!(
            (0.06..=0.12).contains(&max_creak),
            "Expected isolated T3 creak in [0.06, 0.12], got {max_creak}"
        );

        for tone in [1, 2, 3, 30, 4, 40, 5] {
            for step in 0..=20 {
                let u = (step as f64) / 20.0;
                let samp = eval_tone_contour(tone, u, 1, 0.5, 0.0, false, None, 4);
                let rd_cap = if matches!(tone, 3 | 30) { 0.12 } else { 0.06 };
                assert!(
                    samp.rd_mod.abs() <= rd_cap + 1e-9,
                    "tone {tone} u={u} rd_mod={} exceeded {rd_cap}",
                    samp.rd_mod
                );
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

        let blended = blend_formants(
            [300.0, 2000.0, 3000.0, 4000.0],
            [700.0, 1200.0, 2600.0, 3600.0],
            0.25,
        );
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
    fn test_compiler_determinism_and_acoustic_invariants() {
        let cases = [
            ("春风拂过江南水乡，今天天气格外晴朗。", 16usize, 14211539u32),
            (
                "你好世界。今天天气真不错，我们一起去公园散步吧。银行行长说，这个问题其实很容易解决。你准备好了吗？",
                43,
                1924694113,
            ),
            ("ba1 / pa1", 2, 296261909),
            ("花儿", 1, 3927872012),
            ("银行行长2026年3月15日", 14, 1585121420),
        ];

        for (text, exp_syls, exp_seed) in cases {
            let out1 = compile_mandarin_utterance(text, None);
            let out2 = compile_mandarin_utterance(text, None);
            assert_plan_and_ground_truth_invariants(&out1, text);
            assert_eq!(out1.meta.syllable_count, exp_syls, "{text}");
            assert_eq!(out1.plan.seed, exp_seed, "{text}");
            assert_eq!(out1.plan.knots.len(), out2.plan.knots.len(), "{text}");
            assert!(
                (out1.plan.duration - out2.plan.duration).abs() < 1e-12,
                "{text}"
            );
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

        for (prev_hz, glide_hz) in [("们", "一"), ("公", "园"), ("个", "问"), ("容", "易")]
        {
            let idx = active_syls
                .iter()
                .enumerate()
                .position(|(i, s)| {
                    i > 0 && active_syls[i - 1].text == prev_hz && s.text == glide_hz
                })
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
            for k in bench
                .plan
                .knots
                .iter()
                .filter(|k| k.t >= glide_phone.xmin - 0.004 && k.t <= glide_phone.xmax + 0.008)
            {
                let av = k.av.unwrap_or(0.0);
                let rd = k.rd.unwrap_or(1.0);
                assert!((0.65..=0.86).contains(&av));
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

        let punct_toks =
            parse_pinyin_sequence("苹果、香蕉，橘子 / 葡萄；西瓜。你吃吗？好的！去吧", true);
        let pauses: Vec<f64> = punct_toks
            .iter()
            .filter(|t| t.kind == PinyinTokenKind::Pause)
            .filter_map(|t| t.duration_sec)
            .collect();
        assert_eq!(pauses.len(), 7);
        assert!(pauses[0] < pauses[1] && pauses[1] < pauses[3] && pauses[3] < pauses[4]);

        // Yes-No question gets final pitch lift vs declarative; A-not-A & Wh get narrow focus instead of +2st tail lift
        let q_yn = compile_mandarin_utterance("今天去？", None);
        let s_qu = compile_mandarin_utterance("今天不去。", None);
        let q_yn_sts = syllable_knot_semitones(&q_yn, 2);
        let s_sts = syllable_knot_semitones(&s_qu, 3);
        assert!(q_yn_sts[0] > *q_yn_sts.last().unwrap() + 1.5);
        assert!(
            *q_yn_sts.last().unwrap() > *s_sts.last().unwrap() + 1.5,
            "Yes-No final T4 ({}) should lift over declarative ({})",
            q_yn_sts.last().unwrap(),
            s_sts.last().unwrap()
        );
        let q_ana = compile_mandarin_utterance("今天去不去？", None);
        let q_ana_final = syllable_knot_semitones(&q_ana, 4);
        assert!(
            *q_ana_final.last().unwrap() < *q_yn_sts.last().unwrap() - 0.8,
            "A-not-A question tail ({}) should stay below Yes-No rising tail ({})",
            q_ana_final.last().unwrap(),
            q_yn_sts.last().unwrap()
        );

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
                .rfind(|k| k.t <= syl2.xmin - 0.025 && k.t >= syl2.xmin - 0.22 && k.av == Some(0.0))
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

    #[test]
    fn test_p0_p1_mandarin_g2p_sandhi_erhua_numbers_and_traditional() {
        // 1. 结果 bug fix
        assert_eq!(hanzi_to_pinyin("结果"), "jie2 guo3");

        // 2. 一 sandhi ordinal/date/serial guards: 十一点, 一月, 周一上午, 一二三, 初一
        for (phrase, yi_idx) in [
            ("十一点", 1usize),
            ("一月", 0),
            ("周一上午", 1),
            ("一二三", 0),
            ("初一", 1),
        ] {
            let comp = compile_mandarin_utterance(phrase, None);
            let syls: Vec<&ParsedPinyinToken> = comp
                .tokens
                .iter()
                .filter(|t| t.kind == PinyinTokenKind::Syllable)
                .collect();
            assert_eq!(
                syls[yi_idx].surface_tone,
                Some(1),
                "{phrase}: expected yi1 preserved at idx {yi_idx}, got {:?}",
                syls[yi_idx].surface_tone
            );
        }

        // 3. Productive V不C potential complements -> bu5
        for phrase in ["吃不完", "打不开", "听不懂", "做不到"] {
            let comp = compile_mandarin_utterance(phrase, None);
            let syls: Vec<&ParsedPinyinToken> = comp
                .tokens
                .iter()
                .filter(|t| t.kind == PinyinTokenKind::Syllable)
                .collect();
            assert_eq!(
                syls[1].surface_tone,
                Some(5),
                "{phrase}: expected bu5, got {:?}",
                syls[1].surface_tone
            );
        }

        // 4. T3 before T3-derived T0 -> T2 (小姐, 老虎, 打点), while 椅子 stays half-T3
        for phrase in ["小姐", "老虎", "打点"] {
            let comp = compile_mandarin_utterance(phrase, None);
            let surf: Vec<i32> = comp.tokens.iter().filter_map(|t| t.surface_tone).collect();
            assert_eq!(surf, vec![2, 5], "{phrase}: expected [2, 5], got {surf:?}");
        }
        let yizi = compile_mandarin_utterance("椅子", None);
        assert_eq!(
            yizi.tokens
                .iter()
                .filter_map(|t| t.surface_tone)
                .collect::<Vec<_>>(),
            vec![30, 5]
        );

        // 5. Consecutive T0 chains (买了的 / 好了吗) stay smooth instead of plummeting like post-T4
        let mld = compile_mandarin_utterance("买了的", None);
        assert_plan_and_ground_truth_invariants(&mld, "买了的");
        let st_le = syllable_knot_semitones(&mld, 1);
        let st_de = syllable_knot_semitones(&mld, 2);
        assert!(
            st_de[0] > *st_le.last().unwrap() - 1.5,
            "Consecutive T0 买了的 should stay smooth: le_end={}, de_start={}",
            st_le.last().unwrap(),
            st_de[0]
        );
        let hlm = compile_mandarin_utterance("好了吗？", None);
        assert_plan_and_ground_truth_invariants(&hlm, "好了吗？");

        // 6. Erhua exclusions (小儿科, 一儿一女), nasalized -ng+r (帮忙儿/电影儿/空儿), iong+r, select_initial_code
        let xek = parse_pinyin_sequence("小儿科", true);
        assert_eq!(xek.len(), 3, "小儿科 must NOT coalesce erhua");
        let yeyn = parse_pinyin_sequence("一儿一女", true);
        assert_eq!(yeyn.len(), 4, "一儿一女 must NOT coalesce erhua");

        for phrase in ["帮忙儿", "电影儿", "空儿"] {
            let comp = compile_mandarin_utterance(phrase, None);
            assert_plan_and_ground_truth_invariants(&comp, phrase);
            let max_nas = comp
                .plan
                .knots
                .iter()
                .filter_map(|k| k.w_nas)
                .fold(0.0_f64, f64::max);
            assert!(
                max_nas > 0.25,
                "{phrase}: expected nasalization preserved on -ng+r erhua, got max_nas={max_nas}"
            );
        }
        let iongr = decompose_final_with_context("x", "iongr", 2);
        assert_eq!(iongr.segments[0].v, "v", "iongr must keep palatal medial v");
        assert_eq!(select_initial_code("h", "enr"), "h_e");
        assert_eq!(select_initial_code("h", "engr"), "h_e");
        assert_eq!(select_initial_code("d", "ongr"), "d_u");
        assert_eq!(select_initial_code("n", "u"), "n_u");
        assert_eq!(select_initial_code("l", "u"), "l_u");
        assert_eq!(select_initial_code("g", "e"), "g_e");
        assert_eq!(select_initial_code("k", "e"), "k_e");

        // 7. Numbers: -5度, 50%, 3:30, 1/3, 一亿, 两
        assert_eq!(hanzi_to_pinyin("-5度"), "fu4 wu3 du4");
        assert_eq!(hanzi_to_pinyin("50%"), "bai3 fen1 zhi1 wu3 shi2");
        assert_eq!(hanzi_to_pinyin("3:30"), "san1 dian3 san1 shi2 fen1");
        assert_eq!(hanzi_to_pinyin("1/3"), "san1 fen1 zhi1 yi1");
        assert_eq!(convert_arabic_number_to_mandarin("100000000"), "yi1 yi4");
        assert_eq!(hanzi_to_pinyin("2个人"), "liang3 ge4 ren2");

        // 8. Traditional Chinese coverage + polyphone disambiguation
        assert!(get_builtin_hanzi_map(true).len() >= 8100);
        assert_eq!(hanzi_to_pinyin("音樂"), "yin1 yue4");
        assert_eq!(hanzi_to_pinyin("銀行行長"), "yin2 hang2 hang2 zhang3");
        assert_eq!(hanzi_to_pinyin("臺灣臺北"), "tai2 wan1 tai2 bei3");
        assert_eq!(hanzi_to_pinyin("喜歡學習"), "xi3 huan5 xue2 xi2");
        assert_eq!(hanzi_to_pinyin("白髮"), "bai2 fa4");
        assert_eq!(hanzi_to_pinyin("幹活"), "gan4 huo2");
        assert_eq!(hanzi_to_pinyin("人参"), "ren2 shen1");
        assert_eq!(hanzi_to_pinyin("出差"), "chu1 chai1");
        assert_eq!(hanzi_to_pinyin("会计"), "kuai4 ji4");
        assert_eq!(hanzi_to_pinyin("系鞋带"), "ji4 xie2 dai4");
    }

    #[test]
    fn test_p0_mandarin_acoustics_and_span_prosody_context() {
        // 1. 西安 (xi1 an1) has subtle intervocalic glottal dip vs 先 (xian1)
        let xian_city = compile_mandarin_utterance("西安", None);
        let xian_one = compile_mandarin_utterance("先", None);
        assert_plan_and_ground_truth_invariants(&xian_city, "西安");
        assert_plan_and_ground_truth_invariants(&xian_one, "先");
        let city_syls: Vec<&klatt_types::GroundTruthSyllable> = xian_city
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .collect();
        let boundary_t = city_syls[1].xmin;
        let has_glottal_dip = xian_city.plan.knots.iter().any(|k| {
            (k.t - boundary_t).abs() < 0.025
                && k.av.unwrap_or(1.0) <= 0.35
                && k.creak.unwrap_or(0.0) >= 0.05
        });
        assert!(
            has_glottal_dip,
            "Expected intervocalic glottal dip at 西安 boundary"
        );

        // 2. in vs ing: ing_tr segment wired + nas_zero_ng high bypass (>2500 Hz) + nas_zero_direct
        let ing_decomp = decompose_final("ing");
        assert_eq!(ing_decomp.segments.len(), 2);
        assert_eq!(ing_decomp.segments[1].v, "ing_tr");
        let xing = compile_mandarin_utterance("行", None);
        let has_high_ng_zero = xing.plan.knots.iter().any(|k| {
            k.w_nas.unwrap_or(0.0) > 0.4
                && k.nas_zero_hz.unwrap_or(0.0) > 2500.0
                && k.nas_zero_direct == Some(true)
        });
        assert!(
            has_high_ng_zero,
            "Expected velar high bypass nas_zero_ng > 2500 Hz with nas_zero_direct"
        );

        // 3. Intervocalic /r/ approximant (自然) vs utterance-initial (然)
        let ziran = compile_mandarin_utterance("自然", None);
        assert_plan_and_ground_truth_invariants(&ziran, "自然");
        let ran_syl = ziran
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .nth(1)
            .unwrap();
        let max_vstop_intervoc_r = ziran
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= ran_syl.xmin && k.t <= ran_syl.xmin + 0.06)
            .filter_map(|k| k.voiced_stop)
            .fold(0.0_f64, f64::max);
        assert!(
            max_vstop_intervoc_r <= 0.12,
            "Intervocalic /r/ should lenite to approximant (voiced_stop <= 0.12), got {max_vstop_intervoc_r}"
        );

        // 4. Apical retroflex ʅ has lowered F3 and homorganic frication descriptor
        assert!(vowel_formant_female("zhi_ir").unwrap()[2] < 2250.0);
        let zhi = compile_mandarin_utterance("知", None);
        assert!(
            zhi.plan
                .consonants
                .iter()
                .any(|c| c.manner.as_deref() == Some("apical_retroflex")),
            "Expected subtle apical_retroflex frication on zhi"
        );

        // 5. Wh-question vs Yes-No question intonation
        let wh_q = compile_mandarin_utterance("你今天去哪里？", None);
        let yn_q = compile_mandarin_utterance("你今天去吗？", None);
        assert_plan_and_ground_truth_invariants(&wh_q, "你今天去哪里？");
        assert_plan_and_ground_truth_invariants(&yn_q, "你今天去吗？");
        let wh_end = *syllable_knot_semitones(&wh_q, 5).last().unwrap();
        let yn_end = *syllable_knot_semitones(&yn_q, 4).last().unwrap();
        assert!(
            yn_end > wh_end + 1.0,
            "Yes-No tail ({yn_end}) should be higher than Wh-question tail ({wh_end})"
        );

        // 6. SpanProsodyContext honors non-clause-final & declination_offset_st
        let standalone = compile_mandarin_utterance("今天天气真不错", None);
        let medial_ov = MandarinCompileOverrides {
            prosody_context: Some(klatt_types::SpanProsodyContext {
                is_clause_initial: false,
                is_clause_final: false,
                declination_offset_st: -1.5,
                in_question: false,
                is_wh_question: false,
            }),
            ..Default::default()
        };
        let medial = compile_mandarin_utterance("今天天气真不错", Some(&medial_ov));
        assert_plan_and_ground_truth_invariants(&medial, "span-medial");
        assert!(
            medial.plan.duration < standalone.plan.duration,
            "Non-clause-final span ({}) should be shorter than standalone ({})",
            medial.plan.duration,
            standalone.plan.duration
        );
        let st_standalone = syllable_knot_semitones(&standalone, 0)[0];
        let st_medial = syllable_knot_semitones(&medial, 0)[0];
        assert!(
            st_medial < st_standalone - 0.8,
            "declination_offset_st=-1.5 should shift F0 down: medial={st_medial}, standalone={st_standalone}"
        );
    }

    #[cfg(feature = "zh-jieba")]
    #[test]
    fn test_zh_jieba_syntactic_t3_sandhi_grouping() {
        assert!(has_jieba_segmenter());

        let wxs = compile_mandarin_utterance("我想买水果", None);
        let wxs_surf: Vec<i32> = wxs.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(
            wxs_surf,
            vec![30, 2, 30, 2, 3],
            "我想买水果 should group syntactically as [我][想买][水果] -> [30, 2, 30, 2, 3], got {wxs_surf:?}"
        );

        let llx = compile_mandarin_utterance("老李想买雨伞", None);
        let llx_surf: Vec<i32> = llx.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(
            llx_surf,
            vec![2, 30, 2, 30, 2, 3],
            "老李想买雨伞 should group syntactically as [老李][想买][雨伞] -> [2, 30, 2, 30, 2, 3], got {llx_surf:?}"
        );
    }

    #[test]
    fn test_p2_audio_critic_fixes_nasal_ng_creak_sandhi_r_e_h_hiatus_and_intrinsic_dur() {
        // 1. -ng velar nasal: ing keeps high F2 (>1650 M / >1950 F), abrupt <=8ms closure, wide nasal BW
        let male_ov = MandarinCompileOverrides {
            voice: Some(PhoneticsVoice::Male),
            ..Default::default()
        };
        let bbsx = compile_mandarin_utterance("宾兵辛星", Some(&male_ov));
        assert_plan_and_ground_truth_invariants(&bbsx, "宾兵辛星-male");
        let bing_coda = bbsx
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "coda_nasal" && p.text == "ŋ")
            .expect("expected ŋ coda on 兵");
        let bing_coda_knots: Vec<&klatt_types::SynthesisKnot> = bbsx
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= bing_coda.xmin + 0.002 && k.t <= bing_coda.xmax - 0.002)
            .collect();
        assert!(!bing_coda_knots.is_empty());
        assert!(
            bing_coda_knots.iter().any(|k| {
                k.w_nas.unwrap_or(0.0) >= 0.85
                    && k.av.unwrap_or(0.0) >= 0.55
                    && k.bw1.unwrap_or(999.0) <= 130.0
                    && k.f2.unwrap_or(0.0) >= 1650.0
                    && k.bw2.unwrap_or(0.0) >= 200.0
                    && k.nas_zero_direct == Some(true)
                    && k.nas_pole_hz.is_some()
            }),
            "Male 兵 (-ing) coda must stay sonorant high-F2 palato-velar nasal (not [u] or unreleased [ɡ])"
        );
        // 1b. Initial /m, n/ must stay sonorant (no stuffy-nose /b, d/ denasalization)
        let mn_ut = compile_mandarin_utterance("买你", Some(&male_ov));
        assert_plan_and_ground_truth_invariants(&mn_ut, "买你-male");
        let m_phone = mn_ut
            .ground_truth
            .phones
            .iter()
            .find(|p| p.role == "sonorant_initial" && p.text == "m")
            .expect("expected initial m on 买");
        let m_murmur_ok = mn_ut.plan.knots.iter().any(|k| {
            k.t >= m_phone.xmin + 0.005
                && k.t <= m_phone.xmax - 0.004
                && k.w_nas.unwrap_or(0.0) >= 0.82
                && k.av.unwrap_or(0.0) >= 0.78
                && k.bw1.unwrap_or(999.0) <= 130.0
                && k.bw2.unwrap_or(0.0) >= 200.0
        });
        assert!(
            m_murmur_ok,
            "Initial /m/ must have rich sonorant nasal murmur (av>=0.78, bw1<=130)"
        );
        let m_carry_ok = mn_ut.plan.knots.iter().any(|k| {
            k.t >= m_phone.xmax + 0.008
                && k.t <= m_phone.xmax + 0.025
                && k.w_nas.unwrap_or(0.0) >= 0.10
        });
        assert!(
            m_carry_ok,
            "Initial /m/ must retain smooth 26-30 ms velic carry-over into vowel"
        );

        // 2. Cross-boundary T3 sandhi barrier + zero mid-sentence half-T3 creak
        let jg = compile_mandarin_utterance("结果我想买水果", None);
        assert_plan_and_ground_truth_invariants(&jg, "结果我想买水果");
        let jg_surf: Vec<i32> = jg.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(
            jg_surf[0..2],
            [2, 30],
            "结果 must NOT raise to 杰国 [2, 2] before 我: got {jg_surf:?}"
        );
        // Internal half-T3 syllables (果, 我, 买) must have ZERO creak
        let jg_syls: Vec<&klatt_types::GroundTruthSyllable> = jg
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .collect();
        for idx in [1usize, 2, 4] {
            let s = jg_syls[idx];
            let max_c = jg
                .plan
                .knots
                .iter()
                .filter(|k| k.t >= s.xmin && k.t <= s.xmax)
                .filter_map(|k| k.creak)
                .fold(0.0_f64, f64::max);
            assert_eq!(
                max_c, 0.0,
                "Sentence-internal half-T3 at idx {idx} must have 0.0 creak, got {max_c}"
            );
        }
        // Prepausal full-T3 (final 果) has gentle creak <= 0.12
        let last_s = jg_syls.last().unwrap();
        let last_creak = jg
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= last_s.xmin && k.t <= last_s.xmax)
            .filter_map(|k| k.creak)
            .fold(0.0_f64, f64::max);
        assert!(
            (0.05..=0.12).contains(&last_creak),
            "Prepausal full-T3 creak should be gentle [0.05, 0.12], got {last_creak}"
        );

        // 听不懂也没关系: 懂 must NOT raise to T2 before 也
        let tbd = compile_mandarin_utterance("听不懂也没关系", None);
        let tbd_surf: Vec<i32> = tbd.tokens.iter().filter_map(|t| t.surface_tone).collect();
        assert_eq!(
            tbd_surf[2], 30,
            "懂 in 听不懂也没关系 must stay half-T3 (30), got {tbd_surf:?}"
        );

        // 3. Intervocalic /r/ deep retroflex F3 (自然而然 -> never lateral [l])
        let zrer = compile_mandarin_utterance("自然而然", Some(&male_ov));
        assert_plan_and_ground_truth_invariants(&zrer, "自然而然-male");
        let ran1 = zrer
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .nth(1)
            .unwrap();
        let min_r_f3 = zrer
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= ran1.xmin && k.t <= ran1.xmin + 0.07 && k.av.unwrap_or(0.0) > 0.2)
            .filter_map(|k| k.f3)
            .fold(f64::INFINITY, f64::min);
        assert!(
            min_r_f3 < 1550.0,
            "Male intervocalic /r/ must plunge F3 < 1550 Hz (retroflex, not [l]), got {min_r_f3}"
        );

        // 4. Unrounded e (喝) higher F2 + crisp velar /h/ in 喜欢 + 负五 glide hiatus
        assert!(vowel_formant_male("e_mid").unwrap()[1] >= 1320.0);
        assert!(vowel_formant_female("e_mid").unwrap()[1] >= 1480.0);
        let xh = compile_mandarin_utterance("喜欢", Some(&male_ov));
        assert!(
            xh.plan
                .consonants
                .iter()
                .any(|c| c.kind.as_deref() == Some("fricative") && c.amp_rel.unwrap_or(0.0) >= 0.11),
            "喜欢 must retain clear velar /x/ friction"
        );
        let fuwu = compile_mandarin_utterance("负五度", None);
        let wu_syl = fuwu
            .ground_truth
            .syllables
            .iter()
            .filter(|s| s.tone > 0)
            .nth(1)
            .unwrap();
        let min_wu_onset_av = fuwu
            .plan
            .knots
            .iter()
            .filter(|k| k.t >= wu_syl.xmin && k.t <= wu_syl.xmin + 0.035)
            .filter_map(|k| k.av)
            .fold(f64::INFINITY, f64::min);
        assert!(
            min_wu_onset_av <= 0.50,
            "负五 (u + w) must dip AV <= 0.50 at syllable boundary to prevent slurring, got {min_wu_onset_av}"
        );

        // 5. P2 intrinsic vowel duration scaling: diphthong (kai1) > open /a/ (ka1) > high /i/ (ti1)
        let d_kai = compile_mandarin_utterance("开", None).plan.duration;
        let d_ka = compile_mandarin_utterance("咖", None).plan.duration;
        let d_ti = compile_mandarin_utterance("梯", None).plan.duration;
        assert!(
            d_kai > d_ka && d_ka > d_ti,
            "Expected intrinsic duration kai ({d_kai}) > ka ({d_ka}) > ti ({d_ti})"
        );
    }

    #[test]
    fn test_traditional_simplified_compile_parity_and_display_preservation() {
        let pairs: &[(&str, &str, &[&str])] = &[
            ("花兒", "花儿", &["花兒"]),
            ("女兒", "女儿", &["女", "兒"]),
            ("選雨傘", "选雨伞", &["選", "雨", "傘"]),
            ("展覽館", "展览馆", &["展", "覽", "館"]),
            ("一個", "一个", &["一", "個"]),
            ("你好嗎", "你好吗", &["你", "好", "嗎"]),
        ];

        for &(trad, simp, expected_trad_gt) in pairs {
            let res_t = compile_mandarin_utterance(trad, None);
            let res_s = compile_mandarin_utterance(simp, None);
            assert_plan_and_ground_truth_invariants(&res_t, trad);
            assert_plan_and_ground_truth_invariants(&res_s, simp);

            assert_eq!(
                res_t.tokens.len(),
                res_s.tokens.len(),
                "{trad} vs {simp}: token count mismatch"
            );
            for (idx, (tt, ts)) in res_t.tokens.iter().zip(res_s.tokens.iter()).enumerate() {
                assert_eq!(
                    tt.surface_tone, ts.surface_tone,
                    "{trad} vs {simp} tok[{idx}]: surface_tone mismatch"
                );
                assert_eq!(
                    tt.foot_role, ts.foot_role,
                    "{trad} vs {simp} tok[{idx}]: foot_role mismatch"
                );
                assert_eq!(
                    tt.final_str, ts.final_str,
                    "{trad} vs {simp} tok[{idx}]: final_str mismatch"
                );
                assert_eq!(
                    tt.pinyin, ts.pinyin,
                    "{trad} vs {simp} tok[{idx}]: pinyin mismatch"
                );
                assert_eq!(
                    tt.downstep_level, ts.downstep_level,
                    "{trad} vs {simp} tok[{idx}]: downstep_level/prosody flags mismatch"
                );
            }

            let syntax_t = classify_mandarin_prosodic_syntax(&res_t.tokens);
            let syntax_s = classify_mandarin_prosodic_syntax(&res_s.tokens);
            assert_eq!(
                syntax_t, syntax_s,
                "{trad} vs {simp}: prosodic syntax mismatch"
            );

            let gt_texts: Vec<&str> = res_t
                .ground_truth
                .syllables
                .iter()
                .filter(|s| s.tone > 0)
                .map(|s| s.text.as_str())
                .collect();
            assert_eq!(
                gt_texts, expected_trad_gt,
                "{trad}: GroundTruthSyllable.text must preserve original Traditional characters"
            );
        }

        // Spot-check specific linguistic behaviors on Traditional inputs
        let huar = compile_mandarin_utterance("花兒", None);
        assert_eq!(
            huar.tokens.len(),
            1,
            "花兒 must coalesce into one erhua syllable"
        );
        assert_eq!(huar.tokens[0].final_str.as_deref(), Some("uar"));
        assert_eq!(huar.tokens[0].hanzi.as_deref(), Some("花兒"));
        assert_eq!(huar.tokens[0].simplified_hanzi(), "花儿");

        let nver = compile_mandarin_utterance("女兒", None);
        assert_eq!(nver.tokens.len(), 2, "女兒 must NOT coalesce as erhua");
        assert_eq!(nver.tokens[1].final_str.as_deref(), Some("er"));

        let xys = compile_mandarin_utterance("選雨傘", None);
        let xys_roles: Vec<Option<&str>> =
            xys.tokens.iter().map(|t| t.foot_role.as_deref()).collect();
        assert_eq!(
            xys_roles,
            vec![Some("foot_mono"), Some("foot_ini"), Some("foot_fin")],
            "選雨傘 must group as 1+2"
        );

        let zlg = compile_mandarin_utterance("展覽館", None);
        let zlg_roles: Vec<Option<&str>> =
            zlg.tokens.iter().map(|t| t.foot_role.as_deref()).collect();
        assert_eq!(
            zlg_roles,
            vec![Some("foot_ini"), Some("foot_fin"), Some("foot_mono")],
            "展覽館 must group as 2+1"
        );

        let yige = compile_mandarin_utterance("一個", None);
        assert_eq!(
            yige.tokens[0].surface_tone,
            Some(2),
            "一個 must raise 一 to T2 before post-T4 clitic 個"
        );

        let nhm = compile_mandarin_utterance("你好嗎", None);
        let nhm_simp = compile_mandarin_utterance("你好吗", None);
        let nh_decl = compile_mandarin_utterance("你好啊", None);
        let nhm_last = nhm.tokens.last().unwrap();
        assert_eq!(nhm_last.surface_tone, Some(5));
        assert_eq!(
            nhm_last.downstep_level,
            nhm_simp.tokens.last().unwrap().downstep_level,
            "你好嗎 must match 你好吗 question prosody flags"
        );
        assert_ne!(
            nhm_last.downstep_level,
            nh_decl.tokens.last().unwrap().downstep_level,
            "你好嗎 must differ from declarative 你好啊 in question prosody flags"
        );
    }

    #[test]
    fn test_deserialized_traditional_tokens_without_internal_field_fallback() {
        // 1. Serialized JSON schema must omit internal hanziSimplified field and keep raw Traditional hanzi
        let parsed = parse_pinyin_sequence("你好嗎", true);
        let serialized = serde_json::to_string(&parsed).expect("serialize tokens");
        assert!(
            !serialized.contains("hanziSimplified") && !serialized.contains("hanzi_simplified"),
            "Serialized ParsedPinyinToken JSON must not expose internal simplified field: {serialized}"
        );
        assert!(
            serialized.contains("\"hanzi\":\"嗎\""),
            "Serialized ParsedPinyinToken JSON must preserve raw Traditional hanzi: {serialized}"
        );

        // 2. Deserialized tokens without hanziSimplified must still trigger Simplified rule lookups
        let json_nhm = r#"[
            {"kind":"syllable","hanzi":"你","pinyin":"ni3","initial":"n","final":"i","tone":3},
            {"kind":"syllable","hanzi":"好","pinyin":"hao3","initial":"h","final":"ao","tone":3},
            {"kind":"syllable","hanzi":"嗎","pinyin":"ma5","initial":"m","final":"a","tone":5}
        ]"#;
        let mut toks_nhm: Vec<ParsedPinyinToken> =
            serde_json::from_str(json_nhm).expect("deserialize 你好嗎");
        assert!(toks_nhm.iter().all(|t| t.hanzi_simplified.is_none()));
        assert_eq!(toks_nhm[2].simplified_hanzi(), "吗");

        apply_tone_sandhi(&mut toks_nhm, true, true);
        let nhm_simp = compile_mandarin_utterance("你好吗", None);
        assert_eq!(
            toks_nhm[2].downstep_level, nhm_simp.tokens[2].downstep_level,
            "Deserialized Traditional 你好嗎 must trigger question prosody via fallback accessor"
        );
        let syntax = classify_mandarin_prosodic_syntax(&toks_nhm);
        assert!(
            syntax[2].is_some_and(|s| s.is_final_modal_particle),
            "Deserialized Traditional 嗎 must be recognized as final modal particle"
        );

        // 3. Deserialized Traditional 選雨傘 and 一個 without hanziSimplified
        let json_xys = r#"[
            {"kind":"syllable","hanzi":"選","pinyin":"xuan3","initial":"x","final":"van","tone":3},
            {"kind":"syllable","hanzi":"雨","pinyin":"yu3","initial":"y","final":"v","tone":3},
            {"kind":"syllable","hanzi":"傘","pinyin":"san3","initial":"s","final":"an","tone":3}
        ]"#;
        let mut toks_xys: Vec<ParsedPinyinToken> =
            serde_json::from_str(json_xys).expect("deserialize 選雨傘");
        apply_tone_sandhi(&mut toks_xys, true, true);
        assert_eq!(toks_xys[0].foot_role.as_deref(), Some("foot_mono"));
        assert_eq!(toks_xys[1].foot_role.as_deref(), Some("foot_ini"));
        assert_eq!(toks_xys[2].foot_role.as_deref(), Some("foot_fin"));

        let json_yige = r#"[
            {"kind":"syllable","hanzi":"一","pinyin":"yi1","initial":"y","final":"i","tone":1},
            {"kind":"syllable","hanzi":"個","pinyin":"ge5","initial":"g","final":"e","tone":5}
        ]"#;
        let mut toks_yige: Vec<ParsedPinyinToken> =
            serde_json::from_str(json_yige).expect("deserialize 一個");
        apply_tone_sandhi(&mut toks_yige, true, true);
        assert_eq!(
            toks_yige[0].surface_tone,
            Some(2),
            "Deserialized Traditional 一個 must trigger post-T4 clitic sandhi via fallback accessor"
        );
    }

    #[test]
    fn test_pre_resolved_utterance_word_final_parity_and_serde() {
        // 1. Parity between compile_mandarin_utterance and compile_mandarin_from_resolution
        // on multi-character T3 sandhi barrier phrases
        let jg_direct = compile_mandarin_utterance("结果我想买水果", None);
        let jg_res = resolve_utterance_input("结果我想买水果", None, None);
        let jg_from_res = compile_mandarin_from_resolution(&jg_res, None);
        assert_plan_and_ground_truth_invariants(&jg_from_res, "结果我想买水果-from-resolution");

        let jg_direct_surf: Vec<i32> = jg_direct
            .tokens
            .iter()
            .filter_map(|t| t.surface_tone)
            .collect();
        let jg_res_surf: Vec<i32> = jg_from_res
            .tokens
            .iter()
            .filter_map(|t| t.surface_tone)
            .collect();
        assert_eq!(
            jg_res_surf[0..2],
            [2, 30],
            "Pre-resolved 结果 must keep surface tones [2, 30], got {jg_res_surf:?}"
        );
        assert_eq!(
            jg_res_surf, jg_direct_surf,
            "Pre-resolved 结果我想买水果 surface tones must match direct compilation"
        );
        assert_eq!(
            classify_mandarin_prosodic_syntax(&jg_from_res.tokens),
            classify_mandarin_prosodic_syntax(&jg_direct.tokens),
            "Pre-resolved 结果我想买水果 prosodic boundaries must match direct compilation"
        );

        let tbd_direct = compile_mandarin_utterance("听不懂也没关系", None);
        let tbd_res = resolve_utterance_input("听不懂也没关系", None, None);
        let tbd_from_res = compile_mandarin_from_resolution(&tbd_res, None);
        assert_plan_and_ground_truth_invariants(&tbd_from_res, "听不懂也没关系-from-resolution");

        let tbd_direct_surf: Vec<i32> = tbd_direct
            .tokens
            .iter()
            .filter_map(|t| t.surface_tone)
            .collect();
        let tbd_res_surf: Vec<i32> = tbd_from_res
            .tokens
            .iter()
            .filter_map(|t| t.surface_tone)
            .collect();
        assert_eq!(
            tbd_res_surf[2], 30,
            "Pre-resolved 懂 in 听不懂也没关系 must stay half-T3 (30), got {tbd_res_surf:?}"
        );
        assert_eq!(
            tbd_res_surf, tbd_direct_surf,
            "Pre-resolved 听不懂也没关系 surface tones must match direct compilation"
        );
        assert_eq!(
            classify_mandarin_prosodic_syntax(&tbd_from_res.tokens),
            classify_mandarin_prosodic_syntax(&tbd_direct.tokens),
            "Pre-resolved 听不懂也没关系 prosodic boundaries must match direct compilation"
        );

        // 2. Polyphone override on 银行行长 preserves both overridden reading and word_final boundaries
        let direct_yh_tokens = parse_pinyin_sequence("银行行长", true);
        let direct_yh_word_finals: Vec<bool> =
            direct_yh_tokens.iter().map(|t| t.word_final).collect();
        assert!(
            direct_yh_word_finals.iter().any(|&wf| wf),
            "银行行长 should carry word_final boundary markers"
        );
        let base_yh = resolve_utterance_input("银行行长", None, None);
        let base_word_finals: Vec<bool> = base_yh.items.iter().map(|it| it.word_final).collect();
        assert_eq!(
            base_word_finals, direct_yh_word_finals,
            "resolve_utterance_input word_final boundaries must match parse_pinyin_sequence"
        );
        let mut ov = HashMap::new();
        ov.insert(1, "xing2".to_string());
        let ov_yh = resolve_utterance_input("银行行长", Some(&ov), None);
        assert_eq!(ov_yh.pinyin, "yin2 xing2 hang2 zhang3");
        assert!(ov_yh.items[1].overridden);
        let ov_word_finals: Vec<bool> = ov_yh.items.iter().map(|it| it.word_final).collect();
        assert_eq!(
            ov_word_finals, direct_yh_word_finals,
            "Polyphone override must preserve word_final boundaries on UtteranceResolvedItem"
        );
        let ov_tokens = parse_tokens_from_resolution(&ov_yh, true);
        assert_eq!(ov_tokens[1].pinyin.as_deref(), Some("xing2"));
        assert!(ov_tokens[1].overridden);
        assert_eq!(
            ov_tokens.iter().map(|t| t.word_final).collect::<Vec<bool>>(),
            direct_yh_word_finals,
            "parse_tokens_from_resolution must preserve word_final boundaries with polyphone overrides"
        );
        let comp_ov = compile_mandarin_from_resolution(&ov_yh, None);
        assert_plan_and_ground_truth_invariants(&comp_ov, "银行行长-overridden-word-final");
        assert_eq!(comp_ov.tokens[1].pinyin.as_deref(), Some("xing2"));

        // 3. Serde backward compatibility: legacy JSON without wordFinal defaults to false
        let legacy_json = r#"{
            "index": 0,
            "kind": "hanzi",
            "char": "结",
            "pinyinNum": "jie2",
            "pinyinMarked": "jié",
            "defaultNum": "jie2",
            "candidates": [{"num": "jie2", "marked": "jié"}],
            "isPolyphone": false,
            "overridden": false
        }"#;
        let legacy_item: UtteranceResolvedItem = serde_json::from_str(legacy_json)
            .expect("deserialize legacy UtteranceResolvedItem without wordFinal");
        assert!(!legacy_item.word_final);

        // Round-trip serialization preserves wordFinal: true
        let mut roundtrip_item = legacy_item;
        roundtrip_item.word_final = true;
        let serialized =
            serde_json::to_string(&roundtrip_item).expect("serialize UtteranceResolvedItem");
        assert!(
            serialized.contains("\"wordFinal\":true"),
            "Serialized UtteranceResolvedItem must contain camelCase wordFinal: {serialized}"
        );
        let deserialized: UtteranceResolvedItem = serde_json::from_str(&serialized)
            .expect("deserialize UtteranceResolvedItem with wordFinal");
        assert!(deserialized.word_final);
    }
}
