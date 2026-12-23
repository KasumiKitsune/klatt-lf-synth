//! `klatt-korean` — Korean Phonetics Frontend for `klatt-lf-synth`.

pub mod acoustic_tables;
pub mod compiler;
pub mod parser;
pub mod phonology;
pub mod presets;
pub mod types;

pub use acoustic_tables::{
    decompose_jungseong, glide_onset_formants, korean_coda_spec, korean_onset_spec,
    korean_vowel_bandwidths, korean_vowel_formant_by_gender, korean_vowel_formant_female,
    korean_vowel_formant_male, KoreanCodaSpec, KoreanConsonantManner, KoreanGlideKind,
    KoreanMonophthong, KoreanOnsetSpec, KoreanVowelDecomposition, FEMALE_VOWEL_FORMANTS,
    MALE_VOWEL_FORMANTS,
};
pub use compiler::{compile_korean_utterance, compile_utterance, try_compile_korean_utterance};
pub use parser::{
    int_to_native_korean, int_to_sino_korean, is_hangul_jamo, is_hangul_syllable, is_korean_char,
    normalize_korean_text, parse_korean_sequence, try_parse_korean_sequence,
};
pub use phonology::{apply_korean_phonology, phonologize_korean_word, RawHangulSyl};
pub use presets::{korean_presets, KOREAN_PRESETS};
pub use types::{
    compose_hangul, decompose_hangul, BoundaryTone, Choseong, CompileKoreanMeta,
    CompileKoreanResult, FormantQuad, Jongseong, Jungseong, KoreanCompileOverrides,
    KoreanPauseToken, KoreanPresetGroup, KoreanPresetItem, KoreanSyllableToken, ParsedKoreanToken,
};

#[cfg(test)]
mod tests {
    use super::*;
    use klatt_types::VoiceGender;

    #[test]
    fn hangul_decompose_and_compose_roundtrip() {
        for ch in ['가', '한', '닭', '삶', '힣'] {
            let (cho, jung, jong) = decompose_hangul(ch).expect("valid Hangul");
            assert_eq!(compose_hangul(cho, jung, jong), ch);
        }
        assert!(decompose_hangul('A').is_none());
    }

    #[test]
    fn korean_phonology_six_core_rules() {
        // 1. 연음 (Liaison) + 겹받침 split
        assert_eq!(phonologize_korean_word("한국어"), "한구거");
        assert_eq!(phonologize_korean_word("닭이"), "달기");
        assert_eq!(phonologize_korean_word("삶을"), "살믈");
        assert_eq!(phonologize_korean_word("옷을"), "오슬");
        assert_eq!(phonologize_korean_word("값을"), "갑쓸");

        // 2. 음절의 끝소리 규칙 & 겹받침 reduction
        assert_eq!(phonologize_korean_word("꽃"), "꼳");
        assert_eq!(phonologize_korean_word("부엌"), "부억");
        assert_eq!(phonologize_korean_word("없다"), "업따");
        assert_eq!(phonologize_korean_word("맑고"), "말꼬");

        // 3. 비음화 & 유음화
        assert_eq!(phonologize_korean_word("한국말"), "한궁말");
        assert_eq!(phonologize_korean_word("합니다"), "함니다");
        assert_eq!(phonologize_korean_word("종로"), "종노");
        assert_eq!(phonologize_korean_word("국립"), "궁닙");
        assert_eq!(phonologize_korean_word("신라"), "실라");
        assert_eq!(phonologize_korean_word("칼날"), "칼랄");

        // 4. 경음화
        assert_eq!(phonologize_korean_word("학교"), "학꾜");
        assert_eq!(phonologize_korean_word("국밥"), "국빱");

        // 5. 거센소리되기 & ㅎ deletion
        assert_eq!(phonologize_korean_word("좋다"), "조타");
        assert_eq!(phonologize_korean_word("축하"), "추카");
        assert_eq!(phonologize_korean_word("좋아"), "조아");
        assert_eq!(phonologize_korean_word("많다"), "만타");
        assert_eq!(phonologize_korean_word("많아"), "마나");
        assert_eq!(phonologize_korean_word("싫어"), "시러");

        // 6. 구개음화
        assert_eq!(phonologize_korean_word("같이"), "가치");
        assert_eq!(phonologize_korean_word("굳이"), "구지");
    }

    #[test]
    fn numeral_and_jamo_preprocessing() {
        assert_eq!(int_to_sino_korean(0), "영");
        assert_eq!(int_to_sino_korean(15), "십오");
        assert_eq!(int_to_sino_korean(120), "백이십");
        assert_eq!(int_to_sino_korean(2026), "이천이십육");
        assert_eq!(normalize_korean_text("3개"), "세개");
        assert_eq!(normalize_korean_text("2026년"), "이천이십육년");
        // Standalone compatibility Jamo should compile without error
        let res = try_compile_korean_utterance("ㄱ ㅏ 123", None).expect("compile numerals + jamo");
        assert!(res.meta.syllable_count >= 4);
    }

    #[test]
    fn three_way_laryngeal_stop_contrast_acoustics() {
        // Test 가 / 카 / 까, 달 / 탈 / 딸, 불 / 풀 / 뿔
        let pairs = [
            (Choseong::Giyeok, Choseong::Kieuk, Choseong::SsangGiyeok),
            (Choseong::Digeut, Choseong::Tieut, Choseong::SsangDigeut),
            (Choseong::Bieup, Choseong::Pieup, Choseong::SsangBieup),
        ];
        for (lenis, asp, tense) in pairs {
            let s_len = korean_onset_spec(lenis, Jungseong::A, false, false);
            let s_asp = korean_onset_spec(asp, Jungseong::A, false, false);
            let s_ten = korean_onset_spec(tense, Jungseong::A, false, false);

            // VOT ordering: tense < lenis < aspirated
            assert!(s_ten.vot_sec < s_len.vot_sec, "tense VOT < lenis VOT");
            assert!(s_len.vot_sec < s_asp.vot_sec, "lenis VOT < aspirated VOT");

            // Closure ordering: tense > lenis
            assert!(
                s_ten.closure_sec > s_len.closure_sec,
                "tense closure > lenis closure"
            );

            // Aspiration noise: aspirated > lenis > tense
            assert!(s_asp.ah_level > s_len.ah_level && s_len.ah_level > s_ten.ah_level);

            // Glottal tension: tense has lower oq_override and negative tilt_db
            assert!(s_ten.oq_override.unwrap() < s_len.oq_override.unwrap());
            assert!(s_ten.tilt_db_offset < 0.0 && s_len.tilt_db_offset > 0.0);

            // Phrase-initial F0: aspirated & tense high, lenis low
            assert!(s_len.f0_onset_st < 0.0);
            assert!(s_asp.f0_onset_st > 0.0 && s_ten.f0_onset_st > 0.0);

            // Intervocalic lenis voices
            let s_len_iv = korean_onset_spec(lenis, Jungseong::A, true, false);
            assert!(s_len_iv.voiced_intervocalic);
            assert!(s_len_iv.vot_sec < s_len.vot_sec);
        }

        // Verify compiled F0 onset contrast in actual SynthesisPlans for 달 / 탈 / 딸
        let p_dal = compile_korean_utterance("달", None);
        let p_tal = compile_korean_utterance("탈", None);
        let p_ttal = compile_korean_utterance("딸", None);

        let f0_first_voiced = |res: &CompileKoreanResult| -> f64 {
            res.plan
                .knots
                .iter()
                .find(|k| k.av.unwrap_or(0.0) > 0.5 && k.f0.is_some())
                .and_then(|k| k.f0)
                .expect("voiced knot")
        };
        let f0_dal = f0_first_voiced(&p_dal);
        let f0_tal = f0_first_voiced(&p_tal);
        let f0_ttal = f0_first_voiced(&p_ttal);
        assert!(
            f0_tal > f0_dal + 15.0,
            "탈 F0 ({f0_tal}) > 달 F0 ({f0_dal})"
        );
        assert!(
            f0_ttal > f0_dal + 15.0,
            "딸 F0 ({f0_ttal}) > 달 F0 ({f0_dal})"
        );
    }

    #[test]
    fn vowel_formant_separation_and_unreleased_coda() {
        for gender in [VoiceGender::Female, VoiceGender::Male] {
            let eo = korean_vowel_formant_by_gender(gender, "eo").unwrap();
            let o = korean_vowel_formant_by_gender(gender, "o").unwrap();
            let eu = korean_vowel_formant_by_gender(gender, "eu").unwrap();
            let u = korean_vowel_formant_by_gender(gender, "u").unwrap();
            assert!(eo[0] - o[0] >= 150.0, "ㅓ F1 > ㅗ F1");
            assert!(eo[1] - o[1] >= 180.0, "ㅓ F2 > ㅗ F2");
            assert!(eu[1] - u[1] >= 550.0, "ㅡ F2 > ㅜ F2");
        }

        // Unreleased coda stop in 악 produces StopClosureInterval with zero release burst
        let res = compile_korean_utterance("악", None);
        assert!(
            !res.plan.stop_closures.is_empty(),
            "coda stop closure expected"
        );
        assert!(
            res.plan.consonants.is_empty(),
            "unreleased coda must not emit burst"
        );
        assert!(res
            .ground_truth
            .phones
            .iter()
            .any(|p| p.text == "k̚" && p.role == "coda"));
    }

    #[test]
    fn presets_compile_cleanly() {
        for group in KOREAN_PRESETS {
            for item in group.items {
                let res = try_compile_korean_utterance(item.text, None)
                    .unwrap_or_else(|e| panic!("preset {} failed: {}", item.id, e));
                assert!(res.plan.duration > 0.1);
                assert!(!res.ground_truth.syllables.is_empty());
            }
        }
    }
}
