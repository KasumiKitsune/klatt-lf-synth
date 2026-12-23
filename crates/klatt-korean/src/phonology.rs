//! Standard Korean phonological rules (표준발음법 G2P).
//!
//! Applies the 6 core Korean phonological processes in exact feeding/bleeding order:
//! 1. 거센소리되기 (Aspiration coalescence with ㅎ) & ㅎ deletion before vowels
//! 2. 구개음화 (Palatalization: ㄷ/ㅌ/ㄾ + 이 -> 지/치)
//! 3. 연음 (Liaison / resyllabification before vowel onset ㅇ, including 겹받침 splitting)
//! 4. 음절의 끝소리 규칙 (7-coda neutralization) & 겹받침 reduction
//! 5. 비음화 (Nasalization) & 유음화 (Liquidization)
//! 6. 경음화 (Post-obstruent tensification)

use crate::types::{compose_hangul, Choseong, Jongseong, Jungseong};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawHangulSyl {
    pub original: char,
    pub cho: Choseong,
    pub jung: Jungseong,
    pub jong: Jongseong,
}

/// Apply standard Korean phonological rules in place to a slice of syllables within a word/eojeol.
pub fn apply_korean_phonology(syls: &mut [RawHangulSyl]) {
    let n = syls.len();
    if n == 0 {
        return;
    }

    // -------------------------------------------------------------------------
    // Step 1: 거센소리되기 (Aspiration coalescence) & ㅎ deletion before vowels
    // -------------------------------------------------------------------------
    for i in 0..n.saturating_sub(1) {
        let coda = syls[i].jong;
        let next_cho = syls[i + 1].cho;

        // 1a. Coda contains ㅎ (ㅎ, ㄶ, ㅀ)
        match coda {
            Jongseong::Hieut | Jongseong::NieunHieut | Jongseong::RieulHieut => {
                let residual = match coda {
                    Jongseong::Hieut => Jongseong::None,
                    Jongseong::NieunHieut => Jongseong::Nieun,
                    Jongseong::RieulHieut => Jongseong::Rieul,
                    _ => unreachable!(),
                };
                if let Some(asp) = next_cho.aspirate() {
                    // 좋다 -> 조타, 많다 -> 만타, 옳지 -> 올치
                    syls[i].jong = residual;
                    syls[i + 1].cho = asp;
                } else if next_cho == Choseong::Siot {
                    // 좋소 -> 조쏘, 많소 -> 만쏘
                    syls[i].jong = residual;
                    syls[i + 1].cho = Choseong::SsangSiot;
                } else if next_cho == Choseong::Ieung {
                    // 좋아 -> 조아, 많아 -> 마나 (ㄴ liaises in step 3), 싫어 -> 시러
                    syls[i].jong = residual;
                }
            }
            _ => {}
        }

        // 1b. Following onset is ㅎ (e.g., 축하 -> 추카, 입학 -> 이팍, 맏형 -> 마텽, 밝히다 -> 발키다)
        if syls[i + 1].cho == Choseong::Hieut && !syls[i].jong.is_none() {
            match syls[i].jong {
                Jongseong::Giyeok | Jongseong::SsangGiyeok | Jongseong::Kieuk => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Kieuk;
                }
                Jongseong::RieulGiyeok => {
                    syls[i].jong = Jongseong::Rieul;
                    syls[i + 1].cho = Choseong::Kieuk;
                }
                Jongseong::Digeut
                | Jongseong::Tieut
                | Jongseong::Siot
                | Jongseong::SsangSiot => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Tieut;
                }
                Jongseong::RieulTieut => {
                    syls[i].jong = Jongseong::Rieul;
                    syls[i + 1].cho = Choseong::Tieut;
                }
                Jongseong::Bieup | Jongseong::Pieup => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Pieup;
                }
                Jongseong::RieulBieup | Jongseong::RieulPieup => {
                    syls[i].jong = Jongseong::Rieul;
                    syls[i + 1].cho = Choseong::Pieup;
                }
                Jongseong::Jieut | Jongseong::Chieut => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Chieut;
                }
                Jongseong::NieunJieut => {
                    syls[i].jong = Jongseong::Nieun;
                    syls[i + 1].cho = Choseong::Chieut;
                }
                _ => {}
            }
        }
    }

    // -------------------------------------------------------------------------
    // Step 2: 구개음화 (Palatalization: ㄷ/ㅌ/ㄾ + 이/여 -> 지/치)
    // Runs BEFORE general liaison so 같이 -> 가치, 굳이 -> 구지, 훑이다 -> 훌치다.
    // -------------------------------------------------------------------------
    for i in 0..n.saturating_sub(1) {
        if syls[i + 1].cho == Choseong::Ieung && syls[i + 1].jung.is_palatal_trigger() {
            match syls[i].jong {
                Jongseong::Digeut => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Jieut;
                }
                Jongseong::Tieut => {
                    syls[i].jong = Jongseong::None;
                    syls[i + 1].cho = Choseong::Chieut;
                }
                Jongseong::RieulTieut => {
                    syls[i].jong = Jongseong::Rieul;
                    syls[i + 1].cho = Choseong::Chieut;
                }
                _ => {}
            }
        }
        // Also handle ㄷ + 히 -> ㅌ + 이 (from Step 1) -> 치 (e.g., 묻히다 -> 무티다 -> 무치다)
        if syls[i].jong == Jongseong::None
            && syls[i + 1].cho == Choseong::Tieut
            && syls[i + 1].jung == Jungseong::I
            && i < n - 1
        {
            // Check if original was ㄷ/ㅌ + ㅎ + ㅣ
            let orig_prev = crate::types::decompose_hangul(syls[i].original);
            let orig_next = crate::types::decompose_hangul(syls[i + 1].original);
            if let (Some((_, _, Jongseong::Digeut | Jongseong::Tieut)), Some((Choseong::Hieut, Jungseong::I, _))) =
                (orig_prev, orig_next)
            {
                syls[i + 1].cho = Choseong::Chieut;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Step 3: 연음 (Liaison / Resyllabification before vowel onset ㅇ)
    // -------------------------------------------------------------------------
    for i in 0..n.saturating_sub(1) {
        if syls[i + 1].cho == Choseong::Ieung && !syls[i].jong.is_none() {
            if let Some((kept, moved)) = syls[i].jong.split_double_for_liaison() {
                // 닭이 -> 달기, 삶을 -> 살믈, 값을 -> 갑쓸
                syls[i].jong = kept;
                syls[i + 1].cho = moved;
            } else if let Some(moved) = syls[i].jong.to_liaison_choseong() {
                // 한국어 -> 한구거, 옷을 -> 오슬, 밥이 -> 바비 (ㅇ[ŋ] stays in coda)
                syls[i].jong = Jongseong::None;
                syls[i + 1].cho = moved;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Step 4: 음절의 끝소리 규칙 (7-coda neutralization) & 겹받침 reduction
    // -------------------------------------------------------------------------
    for i in 0..n {
        let next_cho = syls.get(i + 1).map(|s| s.cho);
        // Special standard exception: ㄺ before ㄱ keeps ㄹ (e.g., 맑고 -> 말꼬)
        if syls[i].jong == Jongseong::RieulGiyeok && next_cho == Some(Choseong::Giyeok) {
            syls[i].jong = Jongseong::Rieul;
        } else {
            syls[i].jong = syls[i].jong.neutralize();
        }
    }

    // -------------------------------------------------------------------------
    // Step 5: 비음화 (Nasalization) & 유음화 (Liquidization)
    // -------------------------------------------------------------------------
    for i in 0..n.saturating_sub(1) {
        // 5a. ㄹ nasalization after non-coronal/obstruent codas:
        // ㅁ/ㅇ + ㄹ -> ㅁ/ㅇ + ㄴ (종로 -> 종노, 심리 -> 심니)
        // ㄱ/ㄷ/ㅂ + ㄹ -> ㄱ/ㄷ/ㅂ + ㄴ -> (step 5b) ㅇ/ㄴ/ㅁ + ㄴ (백리 -> 뱅니, 국립 -> 궁닙)
        if syls[i + 1].cho == Choseong::Rieul
            && matches!(
                syls[i].jong,
                Jongseong::Giyeok
                    | Jongseong::Digeut
                    | Jongseong::Bieup
                    | Jongseong::Mieum
                    | Jongseong::Ieung
            )
        {
            syls[i + 1].cho = Choseong::Nieun;
        }

        // 5b. Obstruent nasalization before ㄴ/ㅁ:
        // ㄱ/ㄷ/ㅂ + ㄴ/ㅁ -> ㅇ/ㄴ/ㅁ + ㄴ/ㅁ (한국말 -> 한궁말, 합니다 -> 함니다)
        if matches!(syls[i + 1].cho, Choseong::Nieun | Choseong::Mieum) {
            syls[i].jong = match syls[i].jong {
                Jongseong::Giyeok => Jongseong::Ieung,
                Jongseong::Digeut => Jongseong::Nieun,
                Jongseong::Bieup => Jongseong::Mieum,
                other => other,
            };
        }

        // 5c. 유음화 (Liquidization): ㄴ+ㄹ -> ㄹ+ㄹ (신라 -> 실라), ㄹ+ㄴ -> ㄹ+ㄹ (칼날 -> 칼랄)
        if syls[i].jong == Jongseong::Nieun && syls[i + 1].cho == Choseong::Rieul {
            syls[i].jong = Jongseong::Rieul;
        } else if syls[i].jong == Jongseong::Rieul && syls[i + 1].cho == Choseong::Nieun {
            syls[i + 1].cho = Choseong::Rieul;
        }
    }

    // -------------------------------------------------------------------------
    // Step 6: 경음화 (Post-obstruent tensification)
    // Neutralized obstruent coda (ㄱ/ㄷ/ㅂ) + lenis onset (ㄱ/ㄷ/ㅂ/ㅅ/ㅈ) -> tense
    // (학교 -> 학꾜, 국밥 -> 국빱, 없다 -> 업따)
    // Also handles 맑고 -> 말꼬 where original ㄺ kept ㄹ before ㄱ.
    // -------------------------------------------------------------------------
    for i in 0..n.saturating_sub(1) {
        let triggers_tense = syls[i].jong.is_neutralized_obstruent()
            || (syls[i].jong == Jongseong::Rieul
                && syls[i + 1].cho == Choseong::Giyeok
                && matches!(
                    crate::types::decompose_hangul(syls[i].original),
                    Some((_, _, Jongseong::RieulGiyeok))
                )
                && matches!(
                    crate::types::decompose_hangul(syls[i + 1].original),
                    Some((Choseong::Giyeok, _, _))
                ));
        if triggers_tense {
            syls[i + 1].cho = syls[i + 1].cho.tensify();
        }
    }
}

/// Convenience helper: apply Korean phonology to a Hangul word and return its surface Hangul string.
pub fn phonologize_korean_word(word: &str) -> String {
    let mut syls: Vec<RawHangulSyl> = word
        .chars()
        .filter_map(|ch| {
            crate::types::decompose_hangul(ch).map(|(cho, jung, jong)| RawHangulSyl {
                original: ch,
                cho,
                jung,
                jong,
            })
        })
        .collect();
    apply_korean_phonology(&mut syls);
    syls.into_iter()
        .map(|s| compose_hangul(s.cho, s.jung, s.jong))
        .collect()
}
