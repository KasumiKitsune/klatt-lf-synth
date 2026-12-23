//! Mandarin Lyric Polyphone Disambiguation & Erhua Singing Decomposition (`mandarin_singing`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/mandarinSinging.ts`.

use klatt_mandarin::{
    apply_contextual_polyphone_rules, decompose_final_with_context, format_marked_pinyin,
    get_builtin_singing_hanzi_map, get_builtin_singing_phrase_buckets,
    get_builtin_singing_polyphone_phrases, get_vowel_phone_ipa_for_syllable, is_hanzi_char,
    parse_pinyin_sequence, PinyinTokenKind,
};
use serde::{Deserialize, Serialize};

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if !v.is_finite() {
        lo
    } else if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MandarinNoteKind {
    Lyric,
    Melisma,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MandarinSingingSyllableDecomp {
    pub initial: String,
    #[serde(rename = "final")]
    pub final_str: String,
    pub stem_final: String,
    pub lexical_tone: i32,
    pub pinyin: String,
    pub marked: String,
    pub ipa: String,
    pub medial_key: Option<String>,
    pub nucleus_key: String,
    pub offglide_key: Option<String>,
    pub coda: Option<String>,
    pub is_erhua: bool,
    #[serde(default)]
    pub is_nasalized_erhua: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMandarinSingingNote {
    pub index: usize,
    pub kind: MandarinNoteKind,
    pub raw_lyric: String,
    pub display_text: String,
    pub phonetic_text: String,
    pub pinyin: String,
    pub marked: String,
    pub initial: String,
    #[serde(rename = "final")]
    pub final_str: String,
    pub stem_final: String,
    pub lexical_tone: i32,
    pub medial_key: Option<String>,
    pub nucleus_key: String,
    pub offglide_key: Option<String>,
    pub coda: Option<String>,
    pub is_erhua: bool,
    #[serde(default)]
    pub is_nasalized_erhua: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErhuaSingingDurationSplit {
    pub main_vowel_dur_sec: f64,
    pub erhua_offglide_dur_sec: f64,
    pub non_retroflex_ratio: f64,
}

#[inline]
fn is_melisma_token(s: &str) -> bool {
    matches!(s, "-" | "~" | "ー" | "_slur_")
}

#[inline]
fn is_rest_token(lower: &str) -> bool {
    matches!(
        lower,
        "" | "r" | "rest" | "sil" | "_" | "0" | "breath" | "br" | "inhale" | "换气" | "吸气" | "^"
    )
}

#[inline]
fn is_breath_token(lower: &str) -> bool {
    matches!(lower, "换气" | "吸气" | "breath" | "br" | "inhale" | "^")
}

/// Compute the singing duration split for an erhua (`儿化韵`) note so that:
/// - The first 82%–88%+ of the note sustains a pure non-retroflex main vowel nucleus.
/// - Only the final 60–100 ms (on standard notes >= 360 ms) glides smoothly into `er_r` `[ɚ]`.
pub fn compute_erhua_singing_split(rime_dur_sec: f64) -> ErhuaSingingDurationSplit {
    let safe_dur = if rime_dur_sec.is_finite() && rime_dur_sec > 0.0 {
        rime_dur_sec.max(0.04)
    } else {
        0.5
    };
    let erhua_offglide_dur_sec = if safe_dur >= 0.36 {
        clamp(safe_dur * 0.15, 0.060, 0.100_f64.min(safe_dur * 0.178))
    } else {
        clamp(
            safe_dur * 0.15,
            0.024_f64.min(safe_dur * 0.18),
            safe_dur * 0.18,
        )
    };
    let main_vowel_dur_sec = (safe_dur - erhua_offglide_dur_sec).max(0.02);
    let non_retroflex_ratio = main_vowel_dur_sec / safe_dur;
    ErhuaSingingDurationSplit {
        main_vowel_dur_sec,
        erhua_offglide_dur_sec,
        non_retroflex_ratio,
    }
}

struct StemVowelKeys {
    medial_key: Option<String>,
    nucleus_key: String,
    offglide_key: Option<String>,
    coda: Option<String>,
}

fn is_non_erhua_hanzi_stem(ch: char) -> bool {
    matches!(
        ch,
        '女' | '男'
            | '孤'
            | '婴'
            | '幼'
            | '胎'
            | '少'
            | '健'
            | '宠'
            | '小'
            | '儿'
            | '育'
            | '托'
            | '妻'
            | '孙'
            | '孩'
            | '徒'
            | '乞'
            | '爱'
            | '亲'
            | '养'
            | '干'
            | '义'
    )
}

fn pinyin_already_has_erhua(py: &str) -> bool {
    let trimmed = py.trim();
    if trimmed.len() >= 2
        && (trimmed.ends_with('r') || trimmed.ends_with('R'))
        && !trimmed.eq_ignore_ascii_case("er")
    {
        return true;
    }
    let no_tone = trimmed.trim_end_matches(|c: char| ('0'..='5').contains(&c));
    no_tone.len() >= 2
        && (no_tone.ends_with('r') || no_tone.ends_with('R'))
        && !no_tone.eq_ignore_ascii_case("er")
}

fn resolve_stem_singing_vowel_keys(
    initial: &str,
    stem_final: &str,
    surface_tone: i32,
) -> StemVowelKeys {
    let tone_arg = if (1..=5).contains(&surface_tone) {
        surface_tone
    } else {
        1
    };
    let decomp = decompose_final_with_context(initial, stem_final, tone_arg);
    let segs = &decomp.segments;
    let mut medial_key: Option<String> = None;
    let mut nucleus_key = "a_mid".to_string();
    let mut offglide_key: Option<String> = None;

    if segs.len() == 1 {
        nucleus_key = segs[0].v.to_string();
    } else if segs.len() == 2 {
        if segs[0].fixed_sec.is_some() {
            medial_key = Some(segs[0].v.to_string());
            nucleus_key = segs[1].v.to_string();
        } else if stem_final == "e" {
            nucleus_key = "e_mid".to_string();
            offglide_key = None;
        } else if stem_final == "er" {
            // Standalone `er` (儿/二/耳): hold open non-retroflex belly (`e_mid`) and curl into `er_r` at tail
            nucleus_key = "e_mid".to_string();
            offglide_key = Some("er_r".to_string());
        } else {
            nucleus_key = segs[0].v.to_string();
            offglide_key = Some(segs[1].v.to_string());
        }
    } else if segs.len() >= 3 {
        medial_key = Some(segs[0].v.to_string());
        nucleus_key = segs[1].v.to_string();
        offglide_key = Some(segs[segs.len() - 1].v.to_string());
    }

    StemVowelKeys {
        medial_key,
        nucleus_key,
        offglide_key,
        coda: decomp.coda.map(|s| s.to_string()),
    }
}

fn lookup_single_hanzi_pinyin(ch: char) -> String {
    let singing_map = get_builtin_singing_hanzi_map();
    if let Some(&py) = singing_map.get(&ch) {
        return py.to_string();
    }
    let s = ch.to_string();
    let parsed = parse_pinyin_sequence(&s, false);
    if let Some(syl) = parsed.iter().find(|t| t.kind == PinyinTokenKind::Syllable) {
        if let Some(ref py) = syl.pinyin {
            return py.clone();
        }
    }
    "a1".to_string()
}

fn is_valid_pinyin_annotation_char(c: char) -> bool {
    c.is_ascii_alphabetic()
        || ('0'..='5').contains(&c)
        || c == ':'
        || "üÜāáǎàōóǒòēéěèīíǐìūúǔùǖǘǚǜńňǹḿ".contains(c)
}

fn parse_annotated_hanzi_pinyin(s: &str) -> Option<(&str, &str)> {
    let (open_idx, close_ch) = if let Some(idx) = s.find('(') {
        (idx, ')')
    } else {
        let idx = s.find('[')?;
        (idx, ']')
    };
    if open_idx == 0 || !s.ends_with(close_ch) {
        return None;
    }
    let head = &s[..open_idx];
    let inner = &s[open_idx + 1..s.len() - 1];
    if inner.is_empty() || head.chars().any(|c| c.is_ascii()) {
        return None;
    }
    if inner.chars().all(is_valid_pinyin_annotation_char) {
        Some((head, inner))
    } else {
        None
    }
}

fn format_singing_pinyin_labels(
    initial: &str,
    stem_final: &str,
    tone: i32,
    is_erhua: bool,
) -> (String, String) {
    let ortho_stem = if initial == "y" {
        if stem_final == "v" {
            "yu".to_string()
        } else if let Some(rest) = stem_final.strip_prefix('v') {
            format!("yu{rest}")
        } else if matches!(stem_final, "i" | "in" | "ing") {
            format!("y{stem_final}")
        } else if let Some(rest) = stem_final.strip_prefix('i') {
            format!("y{rest}")
        } else {
            format!("y{stem_final}")
        }
    } else if initial == "w" {
        if stem_final == "u" {
            "wu".to_string()
        } else if let Some(rest) = stem_final.strip_prefix('u') {
            format!("w{rest}")
        } else {
            format!("w{stem_final}")
        }
    } else if matches!(initial, "j" | "q" | "x") && stem_final.starts_with('v') {
        format!("{initial}u{}", &stem_final[1..])
    } else {
        format!("{initial}{stem_final}")
    };

    let marked_stem = format_marked_pinyin(&ortho_stem, tone);
    let pinyin = if is_erhua {
        format!("{ortho_stem}{tone}r")
    } else {
        format!("{ortho_stem}{tone}")
    };
    let marked = if is_erhua {
        format!("{marked_stem}r")
    } else {
        marked_stem
    };
    (pinyin, marked)
}

pub fn decompose_mandarin_singing_syllable(lyric_or_pinyin: &str) -> MandarinSingingSyllableDecomp {
    let trimmed = lyric_or_pinyin.trim();
    let mut py_input = trimmed.to_string();

    if let Some((_, exp_py)) = parse_annotated_hanzi_pinyin(trimmed) {
        py_input = exp_py.to_string();
    } else if trimmed.chars().any(is_hanzi_char) {
        let hanzi_only: Vec<char> = trimmed.chars().filter(|&c| is_hanzi_char(c)).collect();
        if hanzi_only.len() >= 2
            && hanzi_only[hanzi_only.len() - 1] == '儿'
            && !is_non_erhua_hanzi_stem(hanzi_only[hanzi_only.len() - 2])
        {
            let stem_char = hanzi_only[hanzi_only.len() - 2];
            let stem_py = lookup_single_hanzi_pinyin(stem_char);
            let tone_digit = stem_py
                .chars()
                .last()
                .filter(|c| ('1'..='5').contains(c))
                .unwrap_or('1');
            let stem_base = stem_py.trim_end_matches(|c: char| ('0'..='5').contains(&c));
            py_input = format!("{stem_base}r{tone_digit}");
        } else if let Some(&ch0) = hanzi_only.first() {
            py_input = lookup_single_hanzi_pinyin(ch0);
        }
    }

    let parsed = parse_pinyin_sequence(&py_input, false);
    let syl = parsed.iter().find(|t| t.kind == PinyinTokenKind::Syllable);
    let initial = syl.and_then(|t| t.initial.clone()).unwrap_or_default();
    let final_str = syl
        .and_then(|t| t.final_str.clone())
        .unwrap_or_else(|| "a".to_string());
    let lexical_tone = syl.and_then(|t| t.tone).unwrap_or(1);

    let is_erhua = final_str.len() >= 2 && final_str.ends_with('r') && final_str != "er";
    let stem_final = if is_erhua {
        final_str[..final_str.len() - 1].to_string()
    } else {
        final_str.clone()
    };
    let stem_keys = resolve_stem_singing_vowel_keys(&initial, &stem_final, lexical_tone);

    let (pinyin, marked) =
        format_singing_pinyin_labels(&initial, &stem_final, lexical_tone, is_erhua);
    let ipa = get_vowel_phone_ipa_for_syllable(&initial, &final_str).to_string();

    if is_erhua {
        // Remap apical `zhi_ir`/`zi_i` (事儿/字儿/词儿) to open `e_mid` [ə] before tail retroflex curl,
        // and flag `-ng` erhua (影儿/瓶儿) so singing synthesis preserves vowel nasalization.
        let erhua_nucleus = match stem_keys.nucleus_key.as_str() {
            "er_a" => "a_mid".to_string(),
            "er_e" | "er_onset" | "zhi_ir" | "zi_i" => "e_mid".to_string(),
            _ => stem_keys.nucleus_key,
        };
        let is_nasalized_erhua = stem_keys.coda.as_deref() == Some("ng");
        return MandarinSingingSyllableDecomp {
            initial,
            final_str,
            stem_final,
            lexical_tone,
            pinyin,
            marked,
            ipa,
            medial_key: stem_keys.medial_key,
            nucleus_key: erhua_nucleus,
            offglide_key: Some("er_r".to_string()),
            coda: None,
            is_erhua: true,
            is_nasalized_erhua,
        };
    }

    MandarinSingingSyllableDecomp {
        initial,
        final_str,
        stem_final,
        lexical_tone,
        pinyin,
        marked,
        ipa,
        medial_key: stem_keys.medial_key,
        nucleus_key: stem_keys.nucleus_key,
        offglide_key: stem_keys.offglide_key,
        coda: stem_keys.coda,
        is_erhua: false,
        is_nasalized_erhua: false,
    }
}

fn extract_pinyin_tone(py: &str) -> i32 {
    for c in py.chars().rev() {
        if let Some(d) = c.to_digit(10) {
            if (1..=5).contains(&d) {
                return d as i32;
            }
        }
    }
    1
}

/// Extended singing-lyric polyphone disambiguation covering frequent poetic/vocal polyphones
/// (`了/着/觉/藏/露/传/弹/散/似/应/当/没/曾/只/看/落`) beyond base speech rules.
fn apply_singing_lyric_polyphone_extensions(
    chars: &[char],
    pinyins: &mut [String],
    locked: &[bool],
) {
    let n = chars.len();
    for i in 0..n {
        if locked[i] {
            continue;
        }
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = if i + 1 < n { Some(chars[i + 1]) } else { None };
        match chars[i] {
            '了' => {
                let is_liao = next.is_some_and(|nx| "解却结断然无望尘".contains(nx))
                    || prev.is_some_and(|pv| "明未不终一知".contains(pv))
                    || (i + 2 < n && chars[i + 1] == '不' && chars[i + 2] == '起');
                pinyins[i] = if is_liao {
                    "liao3".to_string()
                } else {
                    "le5".to_string()
                };
            }
            '着' => {
                let is_zhao = next.is_some_and(|nx| "急火迷凉忙魔道".contains(nx))
                    || prev.is_some_and(|pv| "睡点找摸碰燃".contains(pv));
                let is_zhuo = prev.is_some_and(|pv| "执沉附穿衣身显".contains(pv))
                    || next.is_some_and(|nx| "装陆落重手眼红袍色实".contains(nx));
                if is_zhao {
                    pinyins[i] = "zhao2".to_string();
                } else if is_zhuo {
                    pinyins[i] = "zhuo2".to_string();
                } else {
                    pinyins[i] = "zhe5".to_string();
                }
            }
            '觉' => {
                if prev.is_some_and(|pv| "睡午大一懒补".contains(pv)) {
                    pinyins[i] = "jiao4".to_string();
                } else {
                    pinyins[i] = "jue2".to_string();
                }
            }
            '藏' => {
                let is_zang = prev.is_some_and(|pv| "西宝地矿油佛".contains(pv))
                    || next.is_some_and(|nx| "族语经歌民胞".contains(nx));
                pinyins[i] = if is_zang {
                    "zang4".to_string()
                } else {
                    "cang2".to_string()
                };
            }
            '露' => {
                if next.is_some_and(|nx| "面脸馅头脚怯齿".contains(nx)) {
                    pinyins[i] = "lou4".to_string();
                } else {
                    pinyins[i] = "lu4".to_string();
                }
            }
            '传' => {
                if prev.is_some_and(|pv| "自列外小正别水".contains(pv))
                    || next.is_some_and(|nx| "记略".contains(nx))
                {
                    pinyins[i] = "zhuan4".to_string();
                } else {
                    pinyins[i] = "chuan2".to_string();
                }
            }
            '弹' => {
                if prev.is_some_and(|pv| "子炸炮导枪核手".contains(pv))
                    || next.is_some_and(|nx| "药头丸珠壳".contains(nx))
                {
                    pinyins[i] = "dan4".to_string();
                } else {
                    pinyins[i] = "tan2".to_string();
                }
            }
            '散' => {
                if prev.is_some_and(|pv| "松懒闲零披".contains(pv))
                    || next.is_some_and(|nx| "文漫居装".contains(nx))
                {
                    pinyins[i] = "san3".to_string();
                } else {
                    pinyins[i] = "san4".to_string();
                }
            }
            '似' => {
                if next == Some('的') {
                    pinyins[i] = "shi4".to_string();
                } else {
                    pinyins[i] = "si4".to_string();
                }
            }
            '应' => {
                if prev.is_some_and(|pv| "答回呼适反报相照感".contains(pv))
                    || next.is_some_and(|nx| "对和付用变急酬声".contains(nx))
                {
                    pinyins[i] = "ying4".to_string();
                } else {
                    pinyins[i] = "ying1".to_string();
                }
            }
            '当' => {
                if prev.is_some_and(|pv| "恰妥上正典每".contains(pv))
                    || next.is_some_and(|nx| "作铺真成".contains(nx))
                {
                    pinyins[i] = "dang4".to_string();
                } else {
                    pinyins[i] = "dang1".to_string();
                }
            }
            '没' => {
                if prev.is_some_and(|pv| "淹沉出埋吞隐湮泯".contains(pv))
                    || next.is_some_and(|nx| "落收".contains(nx))
                {
                    pinyins[i] = "mo4".to_string();
                } else {
                    pinyins[i] = "mei2".to_string();
                }
            }
            '曾' => {
                if next.is_some_and(|nx| "祖孙".contains(nx)) {
                    pinyins[i] = "zeng1".to_string();
                } else {
                    pinyins[i] = "ceng2".to_string();
                }
            }
            '只' => {
                let prev_num =
                    prev.is_some_and(|pv| "一两三四五六七八九十几半单孤双每".contains(pv));
                let next_obj = next.is_some_and(|nx| "鸟手眼船蝶燕鹤鸥猫狗鹿".contains(nx));
                if prev_num || next_obj {
                    pinyins[i] = "zhi1".to_string();
                } else {
                    pinyins[i] = "zhi3".to_string();
                }
            }
            '看' => {
                if next.is_some_and(|nx| "守护管家门押".contains(nx)) {
                    pinyins[i] = "kan1".to_string();
                } else {
                    pinyins[i] = "kan4".to_string();
                }
            }
            '落' => {
                if (prev == Some('三') && next == Some('四'))
                    || (prev.is_some_and(|pv| "丢遗".contains(pv)) && next == Some('下'))
                {
                    pinyins[i] = "la4".to_string();
                } else {
                    pinyins[i] = "luo4".to_string();
                }
            }
            _ => {}
        }
    }
}

/// Compute surface singing tones for Mandarin `Ornamental` tone-contour hints (`一/不` + T3+T3 sandhi).
fn compute_singing_surface_tones(chars: &[char], pinyins: &[String]) -> Vec<i32> {
    let n = chars.len();
    let mut tones: Vec<i32> = pinyins.iter().map(|py| extract_pinyin_tone(py)).collect();
    if n < 2 {
        return tones;
    }

    // 1. `一` / `不` tone sandhi
    for i in 0..(n - 1) {
        let next_tone = tones[i + 1];
        if chars[i] == '不' && tones[i] == 4 && next_tone == 4 {
            tones[i] = 2;
        } else if chars[i] == '一' && tones[i] == 1 {
            let prev_is_ordinal =
                i > 0 && "第初十百千万零一二三四五六七八九".contains(chars[i - 1]);
            if !prev_is_ordinal {
                if next_tone == 4 {
                    tones[i] = 2;
                } else if matches!(next_tone, 1..=3) {
                    tones[i] = 4;
                }
            }
        }
    }

    // 2. Tone 3 + Tone 3 sandhi (right-to-left pairing within clause)
    for i in (0..(n - 1)).rev() {
        if tones[i] == 3 && tones[i + 1] == 3 {
            tones[i] = 2;
        }
    }

    tones
}
struct ClauseCharSlot {
    ch: char,
    note_index: Option<usize>,
    explicit_pinyin: Option<String>,
}

pub fn resolve_mandarin_singing_lyrics<S>(raw_note_lyrics: &[S]) -> Vec<ResolvedMandarinSingingNote>
where
    S: AsRef<str>,
{
    let count = raw_note_lyrics.len();
    let mut results: Vec<Option<ResolvedMandarinSingingNote>> = vec![None; count];
    let mut clause_slots: Vec<ClauseCharSlot> = Vec::new();
    let mut note_erhua_flags = vec![false; count];
    let mut note_display_texts = vec![String::new(); count];
    let mut seen_any_lyric = false;

    let singing_phrases = get_builtin_singing_polyphone_phrases();
    let phrase_buckets = get_builtin_singing_phrase_buckets();

    let flush_clause = |clause_slots: &mut Vec<ClauseCharSlot>,
                        results: &mut [Option<ResolvedMandarinSingingNote>],
                        note_erhua_flags: &[bool],
                        note_display_texts: &[String]| {
        if clause_slots.is_empty() {
            return;
        }
        let chars: Vec<char> = clause_slots.iter().map(|s| s.ch).collect();
        let mut pinyins: Vec<String> = Vec::with_capacity(chars.len());
        let mut user_locked = vec![false; chars.len()];
        let mut polyphone_locked = vec![false; chars.len()];

        for (k, slot) in clause_slots.iter().enumerate() {
            if let Some(ref exp_py) = slot.explicit_pinyin {
                pinyins.push(exp_py.clone());
                user_locked[k] = true;
                polyphone_locked[k] = true;
            } else {
                pinyins.push(lookup_single_hanzi_pinyin(chars[k]));
            }
        }

        // Longest-match singing polyphone phrase scan (4 -> 3 -> 2 chars)
        let mut pos = 0usize;
        while pos < chars.len() {
            if polyphone_locked[pos] {
                pos += 1;
                continue;
            }
            let mut matched_len = 0usize;
            for bucket in phrase_buckets {
                if bucket.is_empty() {
                    continue;
                }
                let len = bucket[0].chars().count();
                if pos + len > chars.len() {
                    continue;
                }
                if (0..len).any(|m| polyphone_locked[pos + m]) {
                    continue;
                }
                let sub: String = chars[pos..pos + len].iter().collect();
                if let Some(py_seq) = singing_phrases.get(&sub) {
                    if py_seq.len() == len {
                        for m in 0..len {
                            pinyins[pos + m] = py_seq[m].clone();
                            polyphone_locked[pos + m] = true;
                        }
                        matched_len = len;
                        break;
                    }
                }
            }
            pos += if matched_len > 0 { matched_len } else { 1 };
        }

        apply_contextual_polyphone_rules(&chars, &mut pinyins, &polyphone_locked);
        apply_singing_lyric_polyphone_extensions(&chars, &mut pinyins, &polyphone_locked);
        let surface_tones = compute_singing_surface_tones(&chars, &pinyins);

        for (k, slot) in clause_slots.iter().enumerate() {
            let Some(ni) = slot.note_index else { continue };
            let mut py = pinyins[k].clone();
            if note_erhua_flags[ni] && !pinyin_already_has_erhua(&py) {
                let last_ch = py.chars().last();
                if let Some(td) = last_ch.filter(|c| ('0'..='5').contains(c)) {
                    let stem = &py[..py.len() - 1];
                    py = format!("{stem}r{td}");
                } else {
                    py.push('r');
                }
            }
            let mut decomp = decompose_mandarin_singing_syllable(&py);
            // Apply sandhi surface tone for ornamental pitch-contour hints unless user explicitly locked pinyin
            if !user_locked[k] && surface_tones[k] != decomp.lexical_tone {
                decomp.lexical_tone = surface_tones[k];
                let (pinyin, marked) = format_singing_pinyin_labels(
                    &decomp.initial,
                    &decomp.stem_final,
                    decomp.lexical_tone,
                    decomp.is_erhua,
                );
                decomp.pinyin = pinyin;
                decomp.marked = marked;
                let refreshed = resolve_stem_singing_vowel_keys(
                    &decomp.initial,
                    &decomp.stem_final,
                    decomp.lexical_tone,
                );
                if !decomp.is_erhua {
                    decomp.medial_key = refreshed.medial_key;
                    decomp.nucleus_key = refreshed.nucleus_key;
                    decomp.offglide_key = refreshed.offglide_key;
                }
            }
            let disp = if note_display_texts[ni].is_empty() {
                slot.ch.to_string()
            } else {
                note_display_texts[ni].clone()
            };
            results[ni] = Some(ResolvedMandarinSingingNote {
                index: ni,
                kind: MandarinNoteKind::Lyric,
                raw_lyric: raw_note_lyrics[ni].as_ref().to_string(),
                display_text: disp,
                phonetic_text: decomp.marked.clone(),
                pinyin: decomp.pinyin,
                marked: decomp.marked,
                initial: decomp.initial,
                final_str: decomp.final_str,
                stem_final: decomp.stem_final,
                lexical_tone: decomp.lexical_tone,
                medial_key: decomp.medial_key,
                nucleus_key: decomp.nucleus_key,
                offglide_key: decomp.offglide_key,
                coda: decomp.coda,
                is_erhua: decomp.is_erhua,
                is_nasalized_erhua: decomp.is_nasalized_erhua,
            });
        }

        clause_slots.clear();
    };

    for i in 0..count {
        let raw_orig = raw_note_lyrics[i].as_ref();
        let raw = raw_orig.trim();
        let lower = raw.to_ascii_lowercase();

        if is_rest_token(&lower) {
            flush_clause(
                &mut clause_slots,
                &mut results,
                &note_erhua_flags,
                &note_display_texts,
            );
            let is_br = is_breath_token(&lower);
            results[i] = Some(ResolvedMandarinSingingNote {
                index: i,
                kind: MandarinNoteKind::Rest,
                raw_lyric: raw_orig.to_string(),
                display_text: if is_br {
                    "换气".to_string()
                } else {
                    String::new()
                },
                phonetic_text: String::new(),
                pinyin: String::new(),
                marked: String::new(),
                initial: String::new(),
                final_str: String::new(),
                stem_final: String::new(),
                lexical_tone: 0,
                medial_key: None,
                nucleus_key: "a_mid".to_string(),
                offglide_key: None,
                coda: None,
                is_erhua: false,
                is_nasalized_erhua: false,
            });
            continue;
        }

        if is_melisma_token(raw) && seen_any_lyric {
            results[i] = Some(ResolvedMandarinSingingNote {
                index: i,
                kind: MandarinNoteKind::Melisma,
                raw_lyric: raw_orig.to_string(),
                display_text: "-".to_string(),
                phonetic_text: "-".to_string(),
                pinyin: String::new(),
                marked: "-".to_string(),
                initial: String::new(),
                final_str: String::new(),
                stem_final: String::new(),
                lexical_tone: 0,
                medial_key: None,
                nucleus_key: "a_mid".to_string(),
                offglide_key: None,
                coda: None,
                is_erhua: false,
                is_nasalized_erhua: false,
            });
            continue;
        }

        seen_any_lyric = true;

        if let Some((hz_part, exp_py)) = parse_annotated_hanzi_pinyin(raw) {
            let hz_chars: Vec<char> = hz_part.chars().filter(|&c| is_hanzi_char(c)).collect();
            let is_er = hz_chars.len() >= 2
                && hz_chars[hz_chars.len() - 1] == '儿'
                && !is_non_erhua_hanzi_stem(hz_chars[hz_chars.len() - 2]);
            let main_char = if is_er {
                hz_chars[hz_chars.len() - 2]
            } else {
                hz_chars.first().copied().unwrap_or('啊')
            };
            note_display_texts[i] = if hz_chars.is_empty() {
                main_char.to_string()
            } else {
                hz_chars.iter().collect()
            };
            note_erhua_flags[i] = is_er || pinyin_already_has_erhua(exp_py);
            clause_slots.push(ClauseCharSlot {
                ch: main_char,
                note_index: Some(i),
                explicit_pinyin: Some(exp_py.to_string()),
            });
            continue;
        }

        if raw.chars().any(is_hanzi_char) {
            let hz_chars: Vec<char> = raw.chars().filter(|&c| is_hanzi_char(c)).collect();
            if hz_chars.len() >= 2
                && hz_chars[hz_chars.len() - 1] == '儿'
                && !is_non_erhua_hanzi_stem(hz_chars[hz_chars.len() - 2])
            {
                for &prefix_ch in &hz_chars[..hz_chars.len() - 2] {
                    clause_slots.push(ClauseCharSlot {
                        ch: prefix_ch,
                        note_index: None,
                        explicit_pinyin: None,
                    });
                }
                let stem_char = hz_chars[hz_chars.len() - 2];
                note_display_texts[i] = hz_chars.iter().collect();
                note_erhua_flags[i] = true;
                clause_slots.push(ClauseCharSlot {
                    ch: stem_char,
                    note_index: Some(i),
                    explicit_pinyin: None,
                });
            } else {
                let ch = hz_chars.first().copied().unwrap_or('啊');
                note_display_texts[i] = ch.to_string();
                clause_slots.push(ClauseCharSlot {
                    ch,
                    note_index: Some(i),
                    explicit_pinyin: None,
                });
            }
            continue;
        }

        // Pure Pinyin or Latin note token
        flush_clause(
            &mut clause_slots,
            &mut results,
            &note_erhua_flags,
            &note_display_texts,
        );
        let decomp = decompose_mandarin_singing_syllable(if raw.is_empty() { "a1" } else { raw });
        let disp = if !decomp.marked.is_empty() {
            decomp.marked.clone()
        } else if !raw.is_empty() {
            raw.to_string()
        } else {
            "a".to_string()
        };
        let phon = if !decomp.marked.is_empty() {
            decomp.marked.clone()
        } else {
            decomp.ipa.clone()
        };
        results[i] = Some(ResolvedMandarinSingingNote {
            index: i,
            kind: MandarinNoteKind::Lyric,
            raw_lyric: raw_orig.to_string(),
            display_text: disp,
            phonetic_text: phon,
            pinyin: decomp.pinyin,
            marked: decomp.marked,
            initial: decomp.initial,
            final_str: decomp.final_str,
            stem_final: decomp.stem_final,
            lexical_tone: decomp.lexical_tone,
            medial_key: decomp.medial_key,
            nucleus_key: decomp.nucleus_key,
            offglide_key: decomp.offglide_key,
            coda: decomp.coda,
            is_erhua: decomp.is_erhua,
            is_nasalized_erhua: decomp.is_nasalized_erhua,
        });
    }

    flush_clause(
        &mut clause_slots,
        &mut results,
        &note_erhua_flags,
        &note_display_texts,
    );

    let fallback = decompose_mandarin_singing_syllable("a1");
    results
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.unwrap_or_else(|| ResolvedMandarinSingingNote {
                index: idx,
                kind: MandarinNoteKind::Lyric,
                raw_lyric: raw_note_lyrics[idx].as_ref().to_string(),
                display_text: "啊".to_string(),
                phonetic_text: fallback.marked.clone(),
                pinyin: fallback.pinyin.clone(),
                marked: fallback.marked.clone(),
                initial: fallback.initial.clone(),
                final_str: fallback.final_str.clone(),
                stem_final: fallback.stem_final.clone(),
                lexical_tone: fallback.lexical_tone,
                medial_key: fallback.medial_key.clone(),
                nucleus_key: fallback.nucleus_key.clone(),
                offglide_key: fallback.offglide_key.clone(),
                coda: fallback.coda.clone(),
                is_erhua: false,
                is_nasalized_erhua: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_phrase_sandhi_preserves_polyphone_stems_and_syncs_labels() {
        // `一只`: `一` before T1 (`zhi1`) -> T4 (`yi4` / `yì`)
        let yizhi = resolve_mandarin_singing_lyrics(&["一", "只"]);
        assert_eq!(yizhi[0].lexical_tone, 4);
        assert_eq!(yizhi[0].pinyin, "yi4");
        assert_eq!(yizhi[0].marked, "yì");
        assert_eq!(yizhi[0].phonetic_text, "yì");
        assert_eq!(yizhi[1].pinyin, "zhi1");
        assert_eq!(yizhi[1].marked, "zhī");

        // `一行泪`: phrase locks `行 -> hang2`, while `一` before T2 -> T4 (`yi4` / `yì`)
        let yihanglei = resolve_mandarin_singing_lyrics(&["一", "行", "泪"]);
        assert_eq!(yihanglei[0].lexical_tone, 4);
        assert_eq!(yihanglei[0].pinyin, "yi4");
        assert_eq!(yihanglei[0].marked, "yì");
        assert_eq!(yihanglei[0].phonetic_text, "yì");
        assert_eq!(yihanglei[1].pinyin, "hang2");
        assert_eq!(yihanglei[1].marked, "háng");
        assert_eq!(yihanglei[2].pinyin, "lei4");

        // `一目了然`: phrase locks `了 -> liao3`, while `一` before T4 (`mu4`) -> T2 (`yi2` / `yí`)
        let yimuliaoran = resolve_mandarin_singing_lyrics(&["一", "目", "了", "然"]);
        assert_eq!(yimuliaoran[0].lexical_tone, 2);
        assert_eq!(yimuliaoran[0].pinyin, "yi2");
        assert_eq!(yimuliaoran[0].marked, "yí");
        assert_eq!(yimuliaoran[0].phonetic_text, "yí");
        assert_eq!(yimuliaoran[1].pinyin, "mu4");
        assert_eq!(yimuliaoran[2].pinyin, "liao3");
        assert_eq!(yimuliaoran[2].marked, "liǎo");
        assert_eq!(yimuliaoran[3].pinyin, "ran2");

        // T3+T3 built-in phrases: `只好`, `只有`, `少许`
        let zhihao = resolve_mandarin_singing_lyrics(&["只", "好"]);
        assert_eq!(zhihao[0].lexical_tone, 2);
        assert_eq!(zhihao[0].pinyin, "zhi2");
        assert_eq!(zhihao[0].marked, "zhí");
        assert_eq!(zhihao[0].phonetic_text, "zhí");
        assert_eq!(zhihao[1].lexical_tone, 3);
        assert_eq!(zhihao[1].pinyin, "hao3");

        let zhiyou = resolve_mandarin_singing_lyrics(&["只", "有"]);
        assert_eq!(zhiyou[0].lexical_tone, 2);
        assert_eq!(zhiyou[0].pinyin, "zhi2");
        assert_eq!(zhiyou[0].marked, "zhí");
        assert_eq!(zhiyou[0].phonetic_text, "zhí");
        assert_eq!(zhiyou[1].lexical_tone, 3);
        assert_eq!(zhiyou[1].pinyin, "you3");

        let shaoxu = resolve_mandarin_singing_lyrics(&["少", "许"]);
        assert_eq!(shaoxu[0].lexical_tone, 2);
        assert_eq!(shaoxu[0].pinyin, "shao2");
        assert_eq!(shaoxu[0].marked, "sháo");
        assert_eq!(shaoxu[0].phonetic_text, "sháo");
        assert_eq!(shaoxu[1].lexical_tone, 3);
        assert_eq!(shaoxu[1].pinyin, "xu3");

        // `不` + T4 sandhi: `不会` -> `bu2 hui4`
        let buhui = resolve_mandarin_singing_lyrics(&["不", "会"]);
        assert_eq!(buhui[0].lexical_tone, 2);
        assert_eq!(buhui[0].pinyin, "bu2");
        assert_eq!(buhui[0].marked, "bú");
        assert_eq!(buhui[0].phonetic_text, "bú");
        assert_eq!(buhui[1].lexical_tone, 4);
    }

    #[test]
    fn test_builtin_phrase_neutral_tone_bu5_preserved() {
        let liaobuqi = resolve_mandarin_singing_lyrics(&["了", "不", "起"]);
        assert_eq!(liaobuqi[0].pinyin, "liao3");
        assert_eq!(liaobuqi[1].lexical_tone, 5);
        assert_eq!(liaobuqi[1].pinyin, "bu5");
        assert_eq!(liaobuqi[1].marked, "bu");
        assert_eq!(liaobuqi[2].pinyin, "qi3");

        let shebude = resolve_mandarin_singing_lyrics(&["舍", "不", "得"]);
        assert_eq!(shebude[0].pinyin, "she3");
        assert_eq!(shebude[1].lexical_tone, 5);
        assert_eq!(shebude[1].pinyin, "bu5");
        assert_eq!(shebude[1].marked, "bu");
    }

    #[test]
    fn test_explicit_user_pinyin_override_skips_sandhi_and_preserves_labels() {
        let yi_override = resolve_mandarin_singing_lyrics(&["一(yi1)", "只"]);
        assert_eq!(yi_override[0].lexical_tone, 1);
        assert_eq!(yi_override[0].pinyin, "yi1");
        assert_eq!(yi_override[0].marked, "yī");
        assert_eq!(yi_override[0].phonetic_text, "yī");
        assert_eq!(yi_override[1].pinyin, "zhi1");

        let t3_override = resolve_mandarin_singing_lyrics(&["好(hao3)", "好"]);
        assert_eq!(t3_override[0].lexical_tone, 3);
        assert_eq!(t3_override[0].pinyin, "hao3");
        assert_eq!(t3_override[0].marked, "hǎo");
        assert_eq!(t3_override[0].phonetic_text, "hǎo");
        assert_eq!(t3_override[1].lexical_tone, 3);
    }

    #[test]
    fn test_erhua_sandhi_preserves_r_suffix_and_syncs_labels() {
        let erhua = resolve_mandarin_singing_lyrics(&["点儿", "好"]);
        assert!(erhua[0].is_erhua);
        assert_eq!(erhua[0].lexical_tone, 2);
        assert_eq!(erhua[0].pinyin, "dian2r");
        assert_eq!(erhua[0].marked, "diánr");
        assert_eq!(erhua[0].phonetic_text, "diánr");
        assert_eq!(erhua[1].lexical_tone, 3);
        assert_eq!(erhua[1].pinyin, "hao3");
    }

    #[test]
    fn test_right_to_left_t3_sandhi_chains() {
        let three_chars = vec!['我', '很', '好'];
        let three_py = vec!["wo3".to_string(), "hen3".to_string(), "hao3".to_string()];
        assert_eq!(
            compute_singing_surface_tones(&three_chars, &three_py),
            vec![3, 2, 3]
        );

        let four_chars = vec!['我', '也', '很', '好'];
        let four_py = vec![
            "wo3".to_string(),
            "ye3".to_string(),
            "hen3".to_string(),
            "hao3".to_string(),
        ];
        assert_eq!(
            compute_singing_surface_tones(&four_chars, &four_py),
            vec![2, 3, 2, 3]
        );

        let resolved3 = resolve_mandarin_singing_lyrics(&["我", "很", "好"]);
        let tones3: Vec<i32> = resolved3.iter().map(|n| n.lexical_tone).collect();
        let marked3: Vec<&str> = resolved3.iter().map(|n| n.phonetic_text.as_str()).collect();
        assert_eq!(tones3, vec![3, 2, 3]);
        assert_eq!(marked3, vec!["wǒ", "hén", "hǎo"]);

        let resolved4 = resolve_mandarin_singing_lyrics(&["我", "也", "很", "好"]);
        let tones4: Vec<i32> = resolved4.iter().map(|n| n.lexical_tone).collect();
        let marked4: Vec<&str> = resolved4.iter().map(|n| n.phonetic_text.as_str()).collect();
        assert_eq!(tones4, vec![2, 3, 2, 3]);
        assert_eq!(marked4, vec!["wó", "yě", "hén", "hǎo"]);
    }
}
