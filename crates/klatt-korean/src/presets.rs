//! Korean acoustic contrast & pedagogical presets (`korean_presets()`).

use crate::types::{KoreanPresetGroup, KoreanPresetItem};

pub const KOREAN_PRESETS: &[KoreanPresetGroup] = &[
    KoreanPresetGroup {
        group: "单元音 8 个与后元音对立",
        description: Some(
            "检验韩语 8 个单元音共振峰格局，重点对比 ㅓ[ʌ]/ㅗ[o] 与 ㅡ[ɯ]/ㅜ[u] 的 F1/F2 空间分离",
        ),
        items: &[
            KoreanPresetItem {
                id: "ko-8vowels",
                title: "아 어 오 우 으 이 애 에（8 单元音）",
                text: "아 / 어 / 오 / 우 / 으 / 이 / 애 / 에",
                hangul: "아 / 어 / 오 / 우 / 으 / 이 / 애 / 에",
                romanized: "a / eo / o / u / eu / i / ae / e",
            },
            KoreanPresetItem {
                id: "ko-back-vowels",
                title: "어 / 오 / 으 / 우（不圆唇与圆唇后元音对照）",
                text: "어 / 오 / 으 / 우",
                hangul: "어 / 오 / 으 / 우",
                romanized: "eo / o / eu / u",
            },
        ],
    },
    KoreanPresetGroup {
        group: "松音・送气音・紧音三向对立",
        description: Some(
            "对比韩语标志性的三向喉音对立：VOT、闭塞时长、声门开商与首尔短语首 F0 起步差异",
        ),
        items: &[
            KoreanPresetItem {
                id: "ko-3way-k",
                title: "가 / 카 / 까（软腭塞音三向对立）",
                text: "가 / 카 / 까",
                hangul: "가 / 카 / 까",
                romanized: "ga / ka / kka",
            },
            KoreanPresetItem {
                id: "ko-3way-dal",
                title: "달 / 탈 / 딸（月・面具・女儿：齿龈三向对立）",
                text: "달 / 탈 / 딸",
                hangul: "달 / 탈 / 딸",
                romanized: "dal / tal / ttal",
            },
            KoreanPresetItem {
                id: "ko-3way-bul",
                title: "불 / 풀 / 뿔（火・草・角：双唇三向对立）",
                text: "불 / 풀 / 뿔",
                hangul: "불 / 풀 / 뿔",
                romanized: "bul / pul / ppul",
            },
            KoreanPresetItem {
                id: "ko-3way-ja",
                title: "자 / 차 / 짜（塞擦音三向对立）",
                text: "자 / 차 / 짜",
                hangul: "자 / 차 / 짜",
                romanized: "ja / cha / jja",
            },
        ],
    },
    KoreanPresetGroup {
        group: "标准韩语语流音变（표준발음법）",
        description: Some("验证连音、双收音拆分、鼻音化、流音化、紧音化、送气音化与腭化规则"),
        items: &[
            KoreanPresetItem {
                id: "ko-liaison",
                title: "한국어 / 닭이 / 삶을 / 옷을（连音与双收音拆分）",
                text: "한국어 / 닭이 / 삶을 / 옷을",
                hangul: "한구거 / 달기 / 살믈 / 오슬",
                romanized: "hangugeo / dalgi / salmeul / oseul",
            },
            KoreanPresetItem {
                id: "ko-nasal-liquid",
                title: "한국말 / 합니다 / 종로 / 신라 / 칼날（鼻音化与流音化）",
                text: "한국말 / 합니다 / 종로 / 신라 / 칼날",
                hangul: "한궁말 / 함니다 / 종노 / 실라 / 칼랄",
                romanized: "hangungmal / hamnida / jongno / silla / kallal",
            },
            KoreanPresetItem {
                id: "ko-tense-asp-pal",
                title: "학교 / 국밥 / 좋다 / 좋아 / 같이（紧音・送气・腭化）",
                text: "학교 / 국밥 / 좋다 / 좋아 / 같이",
                hangul: "학꾜 / 국빱 / 조타 / 조아 / 가치",
                romanized: "hakkyo / gukppap / jota / joa / gachi",
            },
        ],
    },
    KoreanPresetGroup {
        group: "日常问候与首尔 AP 语调",
        description: Some("观察首尔韩语 (L)H-L-H / H-H-L-H 短语语调、疑问升调 H% 与陈述降调 L%"),
        items: &[
            KoreanPresetItem {
                id: "ko-greeting",
                title: "안녕하세요, 만나서 반갑습니다（日常礼貌问候）",
                text: "안녕하세요, 만나서 반갑습니다.",
                hangul: "안영하세요, 만나서 반갑씀니다.",
                romanized: "annyeonghaseyo, mannaseo bangapseumnida.",
            },
            KoreanPresetItem {
                id: "ko-question",
                title: "오늘 날씨가 정말 좋지 않아요?（疑问升调 H%）",
                text: "오늘 날씨가 정말 좋지 않아요?",
                hangul: "오늘 날씨가 정말 조치 아나요?",
                romanized: "oneul nalssiga jeongmal jochi anayo?",
            },
        ],
    },
];

pub const fn korean_presets() -> &'static [KoreanPresetGroup] {
    KOREAN_PRESETS
}
