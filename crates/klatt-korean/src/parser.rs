//! Hangul text preprocessing, Unicode Jamo normalization, numeral expansion, and token parsing.

use crate::phonology::{apply_korean_phonology, RawHangulSyl};
use crate::types::{
    compose_hangul, decompose_hangul, BoundaryTone, Choseong, Jongseong, Jungseong,
    KoreanPauseToken, KoreanSyllableToken, ParsedKoreanToken,
};

/// Native Korean counters that trigger native numeral readings (1..=99).
const NATIVE_COUNTERS: &[&str] = &[
    "개", "명", "마리", "시", "살", "번", "잔", "권", "병", "대", "장", "벌", "송이", "그루",
    "채", "척", "켤레", "자루", "사람", "분", "달", "시간",
];

pub fn is_hangul_syllable(ch: char) -> bool {
    ('\u{AC00}'..='\u{D7A3}').contains(&ch)
}

pub fn is_hangul_jamo(ch: char) -> bool {
    ('\u{1100}'..='\u{11FF}').contains(&ch)
        || ('\u{3130}'..='\u{318F}').contains(&ch)
        || ('\u{A960}'..='\u{A97F}').contains(&ch)
        || ('\u{D7B0}'..='\u{D7FF}').contains(&ch)
}

pub fn is_korean_char(ch: char) -> bool {
    is_hangul_syllable(ch) || is_hangul_jamo(ch)
}

/// Convert a non-negative integer to Sino-Korean Hangul reading (일, 이, 삼, 십, 백, 천, 만, 억).
pub fn int_to_sino_korean(n: u64) -> String {
    if n == 0 {
        return "영".to_string();
    }
    const DIGITS: [&str; 10] = ["", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"];
    const SMALL_UNITS: [&str; 4] = ["", "십", "백", "천"];
    const BIG_UNITS: [&str; 4] = ["", "만", "억", "조"];

    let mut groups = Vec::new();
    let mut rem = n;
    let mut big_idx = 0usize;
    while rem > 0 && big_idx < BIG_UNITS.len() {
        let chunk = (rem % 10_000) as usize;
        rem /= 10_000;
        if chunk > 0 {
            let mut part = String::new();
            let d = [
                (chunk / 1000) % 10,
                (chunk / 100) % 10,
                (chunk / 10) % 10,
                chunk % 10,
            ];
            for (i, &val) in d.iter().enumerate() {
                if val == 0 {
                    continue;
                }
                let unit_idx = 3 - i;
                // Omit leading "일" before 십/백/천, and before standalone 만 (e.g. 10000 -> 만).
                let omit_il = val == 1
                    && (unit_idx > 0 || (big_idx == 1 && chunk == 1));
                if !omit_il {
                    part.push_str(DIGITS[val]);
                }
                part.push_str(SMALL_UNITS[unit_idx]);
            }
            part.push_str(BIG_UNITS[big_idx]);
            groups.push(part);
        }
        big_idx += 1;
    }
    groups.reverse();
    groups.concat()
}

/// Convert an integer in `1..=99` to Native Korean Hangul reading.
/// When `determiner` is true (before a counter), applies 한/두/세/네/스무 shortening.
pub fn int_to_native_korean(n: u64, determiner: bool) -> Option<String> {
    if n == 0 || n > 99 {
        return None;
    }
    const TENS: [&str; 10] = [
        "", "열", "스물", "서른", "마흔", "쉰", "예순", "일흔", "여든", "아흔",
    ];
    const ONES: [&str; 10] = [
        "", "하나", "둘", "셋", "넷", "다섯", "여섯", "일곱", "여덟", "아홉",
    ];
    const ONES_DET: [&str; 10] = [
        "", "한", "두", "세", "네", "다섯", "여섯", "일곱", "여덟", "아홉",
    ];

    let tens = (n / 10) as usize;
    let ones = (n % 10) as usize;
    if determiner && n == 20 {
        return Some("스무".to_string());
    }
    let mut out = String::new();
    out.push_str(TENS[tens]);
    if determiner {
        out.push_str(ONES_DET[ones]);
    } else {
        out.push_str(ONES[ones]);
    }
    Some(out)
}

/// Recompose NFD Hangul Jamo sequences (`U+1100..=U+11FF`) into precomposed syllables,
/// convert standalone Compatibility Jamo (`U+3131..=U+3163`) into pronounceable Hangul syllables,
/// and expand Arabic numerals into Sino-Korean or Native Korean Hangul.
pub fn normalize_korean_text(input: &str) -> String {
    // Pass 1: NFD Jamo composition
    let chars: Vec<char> = input.chars().collect();
    let mut recomposed = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let u = ch as u32;
        if (0x1100..=0x1112).contains(&u) {
            if let Some(&next) = chars.get(i + 1) {
                let nu = next as u32;
                if (0x1161..=0x1175).contains(&nu) {
                    let cho = Choseong::from_index((u - 0x1100) as usize).unwrap();
                    let jung = Jungseong::from_index((nu - 0x1161) as usize).unwrap();
                    let mut jong = Jongseong::None;
                    let mut step = 2;
                    if let Some(&third) = chars.get(i + 2) {
                        let tu = third as u32;
                        if (0x11A8..=0x11C2).contains(&tu) {
                            jong = Jongseong::from_index((tu - 0x11A7) as usize)
                                .unwrap_or(Jongseong::None);
                            step = 3;
                        }
                    }
                    recomposed.push(compose_hangul(cho, jung, jong));
                    i += step;
                    continue;
                }
            }
        }
        // Compatibility Jamo standalone handling
        if let Some(cho) = Choseong::from_compat_jamo(ch) {
            if cho == Choseong::Ieung {
                recomposed.push('응');
            } else {
                recomposed.push(compose_hangul(cho, Jungseong::Eu, Jongseong::None));
            }
            i += 1;
            continue;
        }
        if let Some(jung) = Jungseong::from_compat_jamo(ch) {
            recomposed.push(compose_hangul(Choseong::Ieung, jung, Jongseong::None));
            i += 1;
            continue;
        }
        recomposed.push(ch);
        i += 1;
    }

    // Pass 2: Expand ASCII digits (with basic native-counter detection)
    let rchars: Vec<char> = recomposed.chars().collect();
    let mut out = String::with_capacity(recomposed.len() + 16);
    let mut idx = 0;
    while idx < rchars.len() {
        if rchars[idx].is_ascii_digit() {
            let start = idx;
            while idx < rchars.len() && rchars[idx].is_ascii_digit() {
                idx += 1;
            }
            let num_str: String = rchars[start..idx].iter().collect();
            // Check decimal point (e.g. 3.14 -> 삼 점 일사)
            let has_decimal = idx + 1 < rchars.len()
                && rchars[idx] == '.'
                && rchars[idx + 1].is_ascii_digit();
            if has_decimal {
                if let Ok(int_val) = num_str.parse::<u64>() {
                    out.push_str(&int_to_sino_korean(int_val));
                }
                out.push_str(" 점 ");
                idx += 1; // skip '.'
                while idx < rchars.len() && rchars[idx].is_ascii_digit() {
                    let d = rchars[idx].to_digit(10).unwrap_or(0) as u64;
                    out.push_str(&int_to_sino_korean(d));
                    idx += 1;
                }
                continue;
            }
            // Peek ahead (skip optional spaces) for a native Korean counter
            let mut look = idx;
            while look < rchars.len() && rchars[look].is_whitespace() {
                look += 1;
            }
            let rest: String = rchars[look..].iter().take(4).collect();
            let followed_by_native_counter = NATIVE_COUNTERS.iter().any(|c| rest.starts_with(c));

            if let Ok(val) = num_str.parse::<u64>() {
                if followed_by_native_counter && (1..=99).contains(&val) {
                    if let Some(native) = int_to_native_korean(val, true) {
                        out.push_str(&native);
                        continue;
                    }
                }
                out.push_str(&int_to_sino_korean(val));
            } else {
                // Very large digit string: read digit by digit
                for ch in num_str.chars() {
                    let d = ch.to_digit(10).unwrap_or(0) as u64;
                    out.push_str(&int_to_sino_korean(d));
                }
            }
            continue;
        }
        out.push(rchars[idx]);
        idx += 1;
    }

    out
}

fn classify_punctuation(ch: char) -> Option<(f64, bool, BoundaryTone)> {
    match ch {
        '.' | '。' | '!' | '！' => Some((0.38, true, BoundaryTone::DeclarativeL)),
        '?' | '？' => Some((0.40, true, BoundaryTone::InterrogativeH)),
        ',' | '，' | '、' | ';' | '；' | ':' | '：' | '·' => {
            Some((0.20, false, BoundaryTone::ContinuationLH))
        }
        '/' | '|' => Some((0.26, false, BoundaryTone::DeclarativeL)),
        '—' | '–' => Some((0.22, false, BoundaryTone::ContinuationLH)),
        _ => None,
    }
}

#[derive(Debug, Clone)]
enum RawItem {
    Word(Vec<RawHangulSyl>),
    Pause {
        punct: String,
        duration_sec: f64,
        is_major: bool,
        boundary_tone: BoundaryTone,
    },
}

/// Parse Korean text into phonologically realized syllable and pause tokens with AP/prosody annotations.
pub fn try_parse_korean_sequence(input: &str) -> Result<Vec<ParsedKoreanToken>, String> {
    let normalized = normalize_korean_text(input);
    let mut raw_items: Vec<RawItem> = Vec::new();
    let mut current_word: Vec<RawHangulSyl> = Vec::new();

    for ch in normalized.chars() {
        if let Some((cho, jung, jong)) = decompose_hangul(ch) {
            current_word.push(RawHangulSyl {
                original: ch,
                cho,
                jung,
                jong,
            });
        } else if ch.is_whitespace() {
            if !current_word.is_empty() {
                raw_items.push(RawItem::Word(std::mem::take(&mut current_word)));
            }
        } else if let Some((dur, is_major, btone)) = classify_punctuation(ch) {
            if !current_word.is_empty() {
                raw_items.push(RawItem::Word(std::mem::take(&mut current_word)));
            }
            // Merge adjacent punctuation pauses cleanly
            if let Some(RawItem::Pause {
                punct,
                duration_sec,
                is_major: prev_major,
                boundary_tone: prev_bt,
            }) = raw_items.last_mut()
            {
                punct.push(ch);
                if dur > *duration_sec {
                    *duration_sec = dur;
                }
                *prev_major = *prev_major || is_major;
                if matches!(btone, BoundaryTone::InterrogativeH) {
                    *prev_bt = btone;
                }
            } else {
                raw_items.push(RawItem::Pause {
                    punct: ch.to_string(),
                    duration_sec: dur,
                    is_major,
                    boundary_tone: btone,
                });
            }
        }
    }
    if !current_word.is_empty() {
        raw_items.push(RawItem::Word(current_word));
    }

    // Apply Korean phonology to each word/eojeol and build final tokens
    let mut tokens: Vec<ParsedKoreanToken> = Vec::new();
    let mut ap_index: usize = 0;

    for item in raw_items {
        match item {
            RawItem::Word(mut syls) => {
                apply_korean_phonology(&mut syls);
                let ap_len = syls.len();
                let high_ap = syls
                    .first()
                    .map(|s| s.cho.triggers_high_ap_tone())
                    .unwrap_or(false);

                for (pos, s) in syls.iter().enumerate() {
                    let preceded_by_sonorant = if pos == 0 {
                        false
                    } else {
                        let prev = &syls[pos - 1];
                        prev.jong.is_none() || prev.jong.is_sonorant_coda()
                    };
                    let surface_char = compose_hangul(s.cho, s.jung, s.jong);
                    let mut rom = String::new();
                    rom.push_str(s.cho.romanize(preceded_by_sonorant));
                    rom.push_str(s.jung.romanize());
                    rom.push_str(s.jong.romanize());

                    let pitch_label = assign_ap_pitch_label(high_ap, pos, ap_len);

                    tokens.push(ParsedKoreanToken::Syllable(KoreanSyllableToken {
                        original: s.original.to_string(),
                        surface: surface_char.to_string(),
                        choseong: s.cho,
                        jungseong: s.jung,
                        jongseong: s.jong,
                        romanized: rom,
                        ap_index,
                        pos_in_ap: pos,
                        ap_len,
                        is_ap_initial: pos == 0,
                        is_ap_final: pos + 1 == ap_len,
                        is_word_initial: pos == 0,
                        is_word_final: pos + 1 == ap_len,
                        preceded_by_sonorant,
                        followed_in_ap: pos + 1 < ap_len,
                        boundary_tone: BoundaryTone::None,
                        pitch_label,
                    }));
                }
                ap_index += 1;
            }
            RawItem::Pause {
                punct,
                duration_sec,
                is_major,
                boundary_tone,
            } => {
                // Attach boundary tone to the immediately preceding syllable
                if let Some(ParsedKoreanToken::Syllable(last_syl)) = tokens.last_mut() {
                    last_syl.boundary_tone = boundary_tone;
                    last_syl.pitch_label = match boundary_tone {
                        BoundaryTone::DeclarativeL => "L%".to_string(),
                        BoundaryTone::InterrogativeH => "H%".to_string(),
                        BoundaryTone::ContinuationLH => "LH%".to_string(),
                        BoundaryTone::None => last_syl.pitch_label.clone(),
                    };
                }
                tokens.push(ParsedKoreanToken::Pause(KoreanPauseToken {
                    punctuation: punct,
                    duration_sec,
                    is_major,
                    boundary_tone,
                }));
            }
        }
    }

    // Ensure utterance-final syllable has a default declarative L% boundary tone if none set
    if let Some(ParsedKoreanToken::Syllable(last_syl)) = tokens.last_mut() {
        if last_syl.boundary_tone == BoundaryTone::None {
            last_syl.boundary_tone = BoundaryTone::DeclarativeL;
            last_syl.pitch_label = "L%".to_string();
        }
    }

    let has_syl = tokens.iter().any(|t| t.is_syllable());
    if !has_syl {
        return Err(format!(
            "No pronounceable Korean Hangul syllables found in input: {:?}",
            input
        ));
    }

    Ok(tokens)
}

fn assign_ap_pitch_label(high_ap: bool, pos: usize, ap_len: usize) -> String {
    if ap_len <= 1 {
        return if high_ap { "H" } else { "L" }.to_string();
    }
    if ap_len == 2 {
        return match (high_ap, pos) {
            (false, 0) => "L",
            (true, 0) => "H",
            (_, _) => "H",
        }
        .to_string();
    }
    if ap_len == 3 {
        return match (high_ap, pos) {
            (false, 0) => "L",
            (true, 0) => "H",
            (_, 1) => "H",
            (_, _) => "H",
        }
        .to_string();
    }
    // 4+ syllables: (L/H) - H - ... - L - H
    if pos == 0 {
        if high_ap { "H" } else { "L" }.to_string()
    } else if pos == 1 {
        "H".to_string()
    } else if pos + 2 == ap_len {
        "L".to_string()
    } else if pos + 1 == ap_len {
        "H".to_string()
    } else {
        "M".to_string()
    }
}

pub fn parse_korean_sequence(input: &str) -> Vec<ParsedKoreanToken> {
    try_parse_korean_sequence(input).unwrap_or_else(|e| panic!("{e}"))
}
