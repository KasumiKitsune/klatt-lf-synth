use crate::builtin_hanzi::{lookup_neutral_tone_word, trad_to_simp_char};
use crate::hanzi::is_potential_bu_complement;
use crate::types::{ParsedPinyinToken, PinyinTokenKind, ToneContourSample};
use klatt_types::SpanProsodyContext;
use std::collections::HashSet;
use std::f64::consts::PI;

const FOOT_1_PLUS_2_LEAD_HANZI: &[&str] = &[
    "我", "你", "他", "她", "它", "很", "也", "只", "纸", "买", "打", "小", "老", "好", "有", "给",
    "想", "请", "找", "写", "讲", "洗", "养", "选", "管", "满", "总", "挺",
];

const FOOT_1_PLUS_2_LEAD_PINYIN: &[&str] = &[
    "wo3", "ni3", "hen3", "ye3", "zhi3", "mai3", "da3", "xiao3", "lao3", "hao3", "you3", "gei3",
    "xiang3", "qing3", "zhao3", "xie3", "jiang3", "xi3", "yang3",
];

const FOOT_2_PLUS_1_COMPOUNDS_HANZI: &[&str] = &[
    "展览馆", "演讲稿", "选举法", "管理法", "手写体", "水果摊", "五百五", "总统府", "总理府",
    "辅导员", "保管员", "表演者", "洗脸水",
];

const FOOT_2_PLUS_1_COMPOUNDS_PINYIN: &[&str] = &[
    "zhan3 lan3 guan3",
    "yan3 jiang3 gao3",
    "xuan3 ju3 fa3",
    "guan3 li3 fa3",
    "shou3 xie3 ti3",
    "shui3 guo3 tan1",
    "wu3 bai3 wu3",
    "zong3 tong3 fu3",
    "zong3 li3 fu3",
    "xi3 lian3 shui3",
];

const BU_NEUTRAL_COMPLEMENTS_PINYIN: &[&str] = &[
    "kan4 bu4 jian4",
    "kan4 bu5 jian4",
    "ting1 bu4 jian4",
    "ting1 bu5 jian4",
    "dui4 bu4 qi3",
    "dui4 bu5 qi3",
    "lai2 bu4 ji2",
    "lai2 bu5 ji2",
    "cha4 bu4 duo1",
    "cha4 bu5 duo1",
    "liao3 bu4 qi3",
    "liao3 bu5 qi3",
    "shuo1 bu4 ding4",
    "shuo1 bu5 ding4",
    "mai3 bu4 qi3",
    "mai3 bu5 qi3",
    "ji4 bu4 de2",
    "ji4 bu5 de2",
    "she3 bu4 de2",
    "she3 bu5 de2",
    "chi1 bu4 xia4",
    "chi1 bu5 xia4",
    "shou4 bu4 liao3",
    "shou4 bu5 liao3",
];

const NEUTRAL_TONE_PINYIN_PAIRS: &[&str] = &[
    "dong1 xi1",
    "zhi1 dao4",
    "xian1 sheng1",
    "peng2 you3",
    "di4 fang1",
    "bo1 li2",
    "pu2 tao2",
    "shi2 hou4",
    "shen2 me5",
    "zen3 me5",
    "xi3 huan1",
    "ming2 bai2",
    "wo3 men2",
    "wo3 men5",
    "ni3 men2",
    "ni3 men5",
    "ta1 men2",
    "ta1 men5",
    "zan2 men2",
    "zan2 men5",
    "zhe4 ge4",
    "zhe4 ge5",
    "na4 ge4",
    "na4 ge5",
    "zhe4 me5",
    "na4 me5",
    "jue2 de2",
    "jue2 de5",
    "gu1 niang2",
    "gu1 niang5",
    "qun2 zi3",
    "qun2 zi5",
    "shi4 zi3",
    "shi4 zi5",
];

const WEAK_FUNC_DISYLLABIC_HANZI: &[&str] = &[
    "我们", "你们", "他们", "她们", "它们", "咱们", "这个", "那个", "什么", "怎么", "这么", "那么",
    "这些", "那些", "这里", "那里", "哪里", "其实", "已经", "可以", "因为", "所以", "如果", "虽然",
    "但是", "觉得",
];

const WEAK_FUNC_DISYLLABIC_PINYIN: &[&str] = &[
    "wo3 men5", "ni3 men5", "ta1 men5", "zan2 men5", "zhe4 ge5", "na4 ge5", "shen2 me5",
    "zen3 me5", "zhe4 me5", "na4 me5",
];

const MONO_FUNC_HANZI: &[&str] = &[
    "去", "在", "到", "给", "把", "被", "让", "从", "向", "跟", "和", "真", "很", "太", "更", "最",
    "都", "也", "还", "就", "才", "又", "再", "说", "是",
];

const SINGULAR_PRONOUN_HANZI: &[&str] = &["我", "你", "他", "她", "它"];

const GRAMMATICAL_PARTICLE_HANZI: &[&str] = &[
    "吧", "吗", "呢", "了", "的", "着", "啊", "呀", "哇", "啦", "们", "么",
];

pub const PROSODY_PACK_MAGIC: i32 = 64;
pub const FLAG_HALF_T4: i32 = 128;
pub const FLAG_WEAK_FUNC: i32 = 256;
pub const FLAG_IN_QUESTION: i32 = 512;
pub const FLAG_QUESTION_TAIL: i32 = 1024;
pub const FLAG_COMMA_CONT: i32 = 2048;
pub const FLAG_PRE_CLITIC: i32 = 4096;
pub const FLAG_TONE_DRILL: i32 = 8192;
pub const FLAG_NUCLEAR_FINAL_HEAD: i32 = 16384;
pub const FLAG_WH_OR_ANA_QUESTION: i32 = 32768;
pub const FLAG_FOCUS_PROMINENCE: i32 = 65536;
pub const FLAG_PRE_LOW_T3: i32 = 131072;
pub const FLAG_NON_CLAUSE_FINAL: i32 = 262144;

const T3_BEFORE_T3_DERIVED_T0_WORDS: &[&str] = &[
    "小姐", "老虎", "打点", "手脚", "打扮", "马虎", "可以", "讲究", "打听", "指望", "打算",
    "委屈", "稳当", "妥当",
];

#[derive(Debug, Clone, Copy)]
struct DecodedProsodyState {
    step: f64,
    is_half_t4: bool,
    is_weak_func: bool,
    in_question: bool,
    is_question_tail: bool,
    is_comma_cont: bool,
    is_pre_clitic: bool,
    is_tone_drill: bool,
    is_nuclear_final_head: bool,
    is_wh_or_ana_question: bool,
    is_focus_prominence: bool,
    is_pre_low_t3: bool,
    is_non_clause_final: bool,
}

fn encode_prosody_state(state: DecodedProsodyState) -> i32 {
    let quant_step = ((state.step / 0.05).round() as i32).clamp(0, 63);
    let mut bits = PROSODY_PACK_MAGIC | quant_step;
    if state.is_half_t4 {
        bits |= FLAG_HALF_T4;
    }
    if state.is_weak_func {
        bits |= FLAG_WEAK_FUNC;
    }
    if state.in_question {
        bits |= FLAG_IN_QUESTION;
    }
    if state.is_question_tail {
        bits |= FLAG_QUESTION_TAIL;
    }
    if state.is_comma_cont {
        bits |= FLAG_COMMA_CONT;
    }
    if state.is_pre_clitic {
        bits |= FLAG_PRE_CLITIC;
    }
    if state.is_tone_drill {
        bits |= FLAG_TONE_DRILL;
    }
    if state.is_nuclear_final_head {
        bits |= FLAG_NUCLEAR_FINAL_HEAD;
    }
    if state.is_wh_or_ana_question {
        bits |= FLAG_WH_OR_ANA_QUESTION;
    }
    if state.is_focus_prominence {
        bits |= FLAG_FOCUS_PROMINENCE;
    }
    if state.is_pre_low_t3 {
        bits |= FLAG_PRE_LOW_T3;
    }
    if state.is_non_clause_final {
        bits |= FLAG_NON_CLAUSE_FINAL;
    }
    bits
}

fn decode_prosody_state(raw_downstep: f64, surface_tone: i32) -> DecodedProsodyState {
    if raw_downstep.is_finite()
        && raw_downstep >= (PROSODY_PACK_MAGIC as f64)
        && (raw_downstep - raw_downstep.round()).abs() < 1e-6
    {
        let bits = raw_downstep.round() as i32;
        return DecodedProsodyState {
            step: ((bits & 63) as f64) * 0.05,
            is_half_t4: (bits & FLAG_HALF_T4) != 0 || surface_tone == 40,
            is_weak_func: (bits & FLAG_WEAK_FUNC) != 0,
            in_question: (bits & FLAG_IN_QUESTION) != 0,
            is_question_tail: (bits & FLAG_QUESTION_TAIL) != 0,
            is_comma_cont: (bits & FLAG_COMMA_CONT) != 0,
            is_pre_clitic: (bits & FLAG_PRE_CLITIC) != 0,
            is_tone_drill: (bits & FLAG_TONE_DRILL) != 0,
            is_nuclear_final_head: (bits & FLAG_NUCLEAR_FINAL_HEAD) != 0,
            is_wh_or_ana_question: (bits & FLAG_WH_OR_ANA_QUESTION) != 0,
            is_focus_prominence: (bits & FLAG_FOCUS_PROMINENCE) != 0,
            is_pre_low_t3: (bits & FLAG_PRE_LOW_T3) != 0,
            is_non_clause_final: (bits & FLAG_NON_CLAUSE_FINAL) != 0,
        };
    }
    DecodedProsodyState {
        step: if raw_downstep.is_finite() {
            raw_downstep.max(0.0)
        } else {
            0.0
        },
        is_half_t4: surface_tone == 40,
        is_weak_func: false,
        in_question: false,
        is_question_tail: false,
        is_comma_cont: false,
        is_pre_clitic: false,
        is_tone_drill: false,
        is_nuclear_final_head: false,
        is_wh_or_ana_question: false,
        is_focus_prominence: false,
        is_pre_low_t3: false,
        is_non_clause_final: false,
    }
}

fn is_three_syl_one_plus_two(grp: &[&ParsedPinyinToken]) -> bool {
    let hz_str: String = grp
        .iter()
        .map(|t| t.hanzi.as_deref().unwrap_or(""))
        .collect();
    let py_str: String = grp
        .iter()
        .map(|t| t.pinyin.as_deref().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ");
    let lead_hz = grp.first().and_then(|t| t.hanzi.as_deref()).unwrap_or("");
    let lead_py = grp.first().and_then(|t| t.pinyin.as_deref()).unwrap_or("");

    if hz_str.chars().count() == 3 {
        if FOOT_2_PLUS_1_COMPOUNDS_HANZI.contains(&hz_str.as_str()) {
            return false;
        }
        if !lead_hz.is_empty() && FOOT_1_PLUS_2_LEAD_HANZI.contains(&lead_hz) {
            return true;
        }
    }
    if FOOT_2_PLUS_1_COMPOUNDS_PINYIN.contains(&py_str.as_str()) {
        return false;
    }
    if !lead_py.is_empty() && FOOT_1_PLUS_2_LEAD_PINYIN.contains(&lead_py) {
        return true;
    }
    false
}

fn is_pedagogical_tone_drill(tokens: &[ParsedPinyinToken], idxs: &[usize]) -> bool {
    if idxs.len() < 3 || idxs.len() > 4 {
        return false;
    }
    let t0 = &tokens[idxs[0]];
    let ini0 = t0.initial.as_deref().unwrap_or("");
    let fin0 = t0.final_str.as_deref().unwrap_or("");
    for &idx in &idxs[1..] {
        let tk = &tokens[idx];
        if tk.initial.as_deref().unwrap_or("") != ini0
            || tk.final_str.as_deref().unwrap_or("") != fin0
        {
            return false;
        }
    }
    let mut tones = HashSet::new();
    for &idx in idxs {
        tones.insert(tokens[idx].tone.unwrap_or(5));
    }
    tones.len() >= 3
}

fn count_contiguous_full_toned(tokens: &[ParsedPinyinToken], idxs: &[usize], start_idx: usize) -> usize {
    let mut n = 0;
    for &ti in &idxs[start_idx..] {
        let tk = &tokens[ti];
        if tk.surface_tone == Some(5) || tk.tone == Some(5) {
            break;
        }
        n += 1;
    }
    n
}

pub fn apply_tone_sandhi(
    tokens: &mut [ParsedPinyinToken],
    enabled: bool,
    lexical_neutral_tone: bool,
) {
    apply_tone_sandhi_with_context(tokens, enabled, lexical_neutral_tone, None);
}

#[inline]
fn simp_single_char(s: &str) -> Option<char> {
    s.chars().next().map(trad_to_simp_char)
}

#[inline]
fn simp_pair(a: &str, b: &str) -> String {
    let mut s = String::with_capacity(6);
    if let Some(ca) = simp_single_char(a) {
        s.push(ca);
    }
    if let Some(cb) = simp_single_char(b) {
        s.push(cb);
    }
    s
}

pub fn apply_tone_sandhi_with_context(
    tokens: &mut [ParsedPinyinToken],
    enabled: bool,
    lexical_neutral_tone: bool,
    prosody_context: Option<SpanProsodyContext>,
) {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind == PinyinTokenKind::Pause {
            if !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(idx);
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }

    let num_groups = groups.len();
    for (grp_idx, grp) in groups.into_iter().enumerate() {
        let is_last_group = grp_idx + 1 == num_groups;
        let len = grp.len();
        for (i, &ti) in grp.iter().enumerate() {
            let tk = &mut tokens[ti];
            tk.surface_tone = Some(tk.tone.unwrap_or(5));
            tk.is_phrase_initial = Some(i == 0);
            tk.is_phrase_final = Some(i + 1 == len);
            tk.phrase_len = Some(len);
            tk.phrase_pos = Some(if len > 1 {
                (i as f64) / ((len - 1) as f64)
            } else {
                0.0
            });
            tk.downstep_level = Some(0);
            tk.foot_role = Some("medial".to_string());
        }

        let is_tone_drill = is_pedagogical_tone_drill(tokens, &grp);

        if enabled && lexical_neutral_tone {
            for i in 0..len.saturating_sub(1) {
                let a = &tokens[grp[i]];
                let b = &tokens[grp[i + 1]];
                let hz_a = a.hanzi.as_deref().unwrap_or("");
                let hz_b = b.hanzi.as_deref().unwrap_or("");
                let pair_hz = simp_pair(hz_a, hz_b);
                let is_zhi_lao_hu = pair_hz == "老虎"
                    && i > 0
                    && tokens[grp[i - 1]]
                        .hanzi
                        .as_deref()
                        .and_then(simp_single_char)
                        == Some('纸');
                let pair_py = format!(
                    "{} {}",
                    a.pinyin.as_deref().unwrap_or(""),
                    b.pinyin.as_deref().unwrap_or("")
                );
                let hit = (!is_zhi_lao_hu
                    && pair_hz.chars().count() == 2
                    && lookup_neutral_tone_word(&pair_hz).is_some())
                    || (hz_a.is_empty()
                        && hz_b.is_empty()
                        && NEUTRAL_TONE_PINYIN_PAIRS.contains(&pair_py.as_str()));
                if hit {
                    tokens[grp[i + 1]].surface_tone = Some(5);
                }
            }
            for &ti in &grp {
                if tokens[ti].tone == Some(5)
                    && tokens[ti]
                        .hanzi
                        .as_deref()
                        .map_or(false, |hz| GRAMMATICAL_PARTICLE_HANZI.contains(&hz))
                {
                    tokens[ti].surface_tone = Some(5);
                }
            }
        }

        let is_clitic_at = |toks: &[ParsedPinyinToken], idx: usize| -> bool {
            let tk = &toks[grp[idx]];
            tk.surface_tone == Some(5) || tk.tone == Some(5)
        };

        if len == 1 {
            let role = if is_clitic_at(tokens, 0) {
                "clitic"
            } else {
                "mono"
            };
            tokens[grp[0]].foot_role = Some(role.to_string());
        } else if len == 2 {
            let r0 = if is_clitic_at(tokens, 0) {
                "clitic"
            } else {
                "foot_ini"
            };
            let r1 = if is_clitic_at(tokens, 1) {
                "clitic"
            } else {
                "foot_fin"
            };
            tokens[grp[0]].foot_role = Some(r0.to_string());
            tokens[grp[1]].foot_role = Some(r1.to_string());
        } else if len == 3 {
            let refs = [&tokens[grp[0]], &tokens[grp[1]], &tokens[grp[2]]];
            let one_plus_two = is_three_syl_one_plus_two(&refs);
            let c1 = is_clitic_at(tokens, 1);
            let c2 = is_clitic_at(tokens, 2);
            if one_plus_two {
                tokens[grp[0]].foot_role = Some("foot_mono".to_string());
                tokens[grp[1]].foot_role = Some((if c1 { "clitic" } else { "foot_ini" }).to_string());
                tokens[grp[2]].foot_role = Some((if c2 { "clitic" } else { "foot_fin" }).to_string());
            } else {
                tokens[grp[0]].foot_role = Some("foot_ini".to_string());
                tokens[grp[1]].foot_role = Some((if c1 { "clitic" } else { "foot_fin" }).to_string());
                tokens[grp[2]].foot_role = Some((if c2 { "clitic" } else { "foot_mono" }).to_string());
            }
        } else {
            let mut k = 0;
            while k < len {
                if is_clitic_at(tokens, k) {
                    tokens[grp[k]].foot_role = Some("clitic".to_string());
                    k += 1;
                    continue;
                }
                if k + 1 < len && is_clitic_at(tokens, k + 1) {
                    tokens[grp[k]].foot_role = Some("foot_ini".to_string());
                    tokens[grp[k + 1]].foot_role = Some("clitic".to_string());
                    k += 2;
                    while k < len && is_clitic_at(tokens, k) {
                        tokens[grp[k]].foot_role = Some("clitic".to_string());
                        k += 1;
                    }
                    continue;
                }

                let run_len = count_contiguous_full_toned(tokens, &grp, k);
                let hz = tokens[grp[k]].hanzi.as_deref().unwrap_or("");
                let aligns_odd_run =
                    run_len >= 3 && run_len % 2 == 1 && !hz.is_empty() && MONO_FUNC_HANZI.contains(&hz);
                let aligns_lead_pronoun_before_clitic = k == 0
                    && run_len == 4
                    && k + 4 < len
                    && is_clitic_at(tokens, k + 4)
                    && !hz.is_empty()
                    && SINGULAR_PRONOUN_HANZI.contains(&hz);

                if aligns_odd_run || aligns_lead_pronoun_before_clitic {
                    tokens[grp[k]].foot_role = Some("foot_mono".to_string());
                    k += 1;
                } else if run_len == 3 {
                    let refs = [&tokens[grp[k]], &tokens[grp[k + 1]], &tokens[grp[k + 2]]];
                    if is_three_syl_one_plus_two(&refs) {
                        tokens[grp[k]].foot_role = Some("foot_mono".to_string());
                        tokens[grp[k + 1]].foot_role = Some("foot_ini".to_string());
                        tokens[grp[k + 2]].foot_role = Some("foot_fin".to_string());
                    } else {
                        tokens[grp[k]].foot_role = Some("foot_ini".to_string());
                        tokens[grp[k + 1]].foot_role = Some("foot_fin".to_string());
                        tokens[grp[k + 2]].foot_role = Some("foot_mono".to_string());
                    }
                    k += 3;
                } else if k + 1 < len && !is_clitic_at(tokens, k + 1) {
                    tokens[grp[k]].foot_role = Some("foot_ini".to_string());
                    tokens[grp[k + 1]].foot_role = Some("foot_fin".to_string());
                    k += 2;
                } else {
                    tokens[grp[k]].foot_role = Some("foot_mono".to_string());
                    k += 1;
                }
            }
        }

        if enabled {
            if lexical_neutral_tone {
                for i in 0..len.saturating_sub(1) {
                    let hz_a = tokens[grp[i]].hanzi.as_deref().unwrap_or("");
                    let hz_b = tokens[grp[i + 1]].hanzi.as_deref().unwrap_or("");
                    let pair_hz = simp_pair(hz_a, hz_b);
                    let is_zhi_lao_hu = pair_hz == "老虎"
                        && i > 0
                        && tokens[grp[i - 1]]
                            .hanzi
                            .as_deref()
                            .and_then(simp_single_char)
                            == Some('纸');
                    let pair_py = format!(
                        "{} {}",
                        tokens[grp[i]].pinyin.as_deref().unwrap_or(""),
                        tokens[grp[i + 1]].pinyin.as_deref().unwrap_or("")
                    );
                    let hit = (!is_zhi_lao_hu
                        && pair_hz.chars().count() == 2
                        && lookup_neutral_tone_word(&pair_hz).is_some())
                        || (hz_a.is_empty()
                            && hz_b.is_empty()
                            && NEUTRAL_TONE_PINYIN_PAIRS.contains(&pair_py.as_str()));
                    if hit {
                        tokens[grp[i + 1]].surface_tone = Some(5);
                        tokens[grp[i + 1]].foot_role = Some("clitic".to_string());
                    }
                }
            }

            // 不 sandhi: V不C potential complements + V不V -> bu5; before T4 -> bu2
            for i in 0..len {
                let ti = grp[i];
                let py = tokens[ti].pinyin.as_deref().unwrap_or("");
                let hz = tokens[ti].hanzi.as_deref().unwrap_or("");
                let is_bu = (py == "bu4" || py == "bu5") && (hz.is_empty() || hz == "不");
                if !is_bu {
                    continue;
                }
                if lexical_neutral_tone && i > 0 && i + 1 < len {
                    let prev_py = tokens[grp[i - 1]].pinyin.as_deref().unwrap_or("");
                    let next_py = tokens[grp[i + 1]].pinyin.as_deref().unwrap_or("");
                    let tri_py = format!("{prev_py} {py} {next_py}");
                    let hz_potential = match (
                        tokens[grp[i - 1]].hanzi.as_deref().and_then(simp_single_char),
                        tokens[grp[i + 1]].hanzi.as_deref().and_then(simp_single_char),
                    ) {
                        (Some(pv), Some(nx)) => is_potential_bu_complement(pv, nx),
                        _ => false,
                    };
                    if prev_py == next_py
                        || BU_NEUTRAL_COMPLEMENTS_PINYIN.contains(&tri_py.as_str())
                        || hz_potential
                    {
                        tokens[ti].surface_tone = Some(5);
                        tokens[ti].foot_role = Some("clitic".to_string());
                        continue;
                    }
                }
                if tokens[ti].tone == Some(4)
                    && tokens[ti].surface_tone != Some(5)
                    && i + 1 < len
                    && tokens[grp[i + 1]].surface_tone == Some(4)
                {
                    tokens[ti].surface_tone = Some(2);
                }
            }

            // 一 sandhi: guard ordinals, dates, weekdays, serial digits (十一点/一月/周一/一二三/初一/第一)
            for i in 0..len.saturating_sub(1) {
                let ti = grp[i];
                let is_yi = tokens[ti].pinyin.as_deref() == Some("yi1")
                    && tokens[ti].tone == Some(1)
                    && tokens[ti]
                        .hanzi
                        .as_deref()
                        .map_or(true, |hz| hz == "一");
                if !is_yi {
                    continue;
                }
                let prev_ch = if i > 0 {
                    tokens[grp[i - 1]]
                        .hanzi
                        .as_deref()
                        .and_then(simp_single_char)
                } else {
                    None
                };
                let prev_py = if i > 0 {
                    tokens[grp[i - 1]].pinyin.as_deref().unwrap_or("")
                } else {
                    ""
                };
                let next_ch = tokens[grp[i + 1]]
                    .hanzi
                    .as_deref()
                    .and_then(simp_single_char);
                let next_py = tokens[grp[i + 1]].pinyin.as_deref().unwrap_or("");

                // Ordinal / date / weekday / compound-number / serial guards -> preserve yi1
                let prev_ordinal_or_serial = matches!(
                    prev_ch,
                    Some('第' | '初' | '周' | '期' | '十' | '零' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '一')
                ) || matches!(prev_py, "di4" | "chu1" | "zhou1" | "shi2");
                if prev_ordinal_or_serial {
                    continue;
                }
                // Month/day/floor/class/grade ordinals: 一月, 一号, 一楼, 一班, 一级
                if matches!(next_ch, Some('月' | '号' | '楼' | '班' | '级' | '路' | '线')) {
                    continue;
                }
                // Serial / year digits starting with 一: 一二三, 一九九九, 一零一
                let next_is_digit_char = matches!(
                    next_ch,
                    Some('零' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九')
                ) || next_py == "er4";
                if next_is_digit_char {
                    let next2_is_digit = grp.get(i + 2).and_then(|&idx| {
                        tokens[idx].hanzi.as_deref().and_then(simp_single_char)
                    }).map_or(false, |c| "零一二三四五六七八九".contains(c));
                    if next_ch == Some('二') || next_py == "er4" || next2_is_digit {
                        continue;
                    }
                }

                let v_yi_v = lexical_neutral_tone
                    && i > 0
                    && tokens[grp[i - 1]].pinyin == tokens[grp[i + 1]].pinyin;
                if v_yi_v {
                    tokens[ti].surface_tone = Some(5);
                    tokens[ti].foot_role = Some("clitic".to_string());
                } else {
                    let next = &tokens[grp[i + 1]];
                    let next_surf = next.surface_tone.unwrap_or(5);
                    let next_hz = next.hanzi.as_deref().unwrap_or("");
                    let is_post_t4_clitic = next_surf == 5
                        && (next.tone == Some(4)
                            || (!next_hz.is_empty()
                                && "个下样块次会面半步件句岁阵辈串片".contains(next_hz))
                            || matches!(
                                next_py,
                                "ge5" | "xia5" | "yang5" | "kuai5" | "kuair5" | "huir5"
                            ));
                    if next_surf == 4 || is_post_t4_clitic {
                        tokens[ti].surface_tone = Some(2);
                    } else if matches!(next_surf, 1 | 2 | 3) {
                        tokens[ti].surface_tone = Some(4);
                    }
                }
            }

            // T3 before T3-derived T0 (e.g. 小姐/老虎/打点 & T3 AA verb reduplication 想想/走走)
            for i in 0..len.saturating_sub(1) {
                if tokens[grp[i]].surface_tone == Some(3)
                    && tokens[grp[i + 1]].surface_tone == Some(5)
                {
                    let hz_a = tokens[grp[i]].hanzi.as_deref().unwrap_or("");
                    let hz_b = tokens[grp[i + 1]].hanzi.as_deref().unwrap_or("");
                    let pair_hz = simp_pair(hz_a, hz_b);
                    let is_t3_aa_redup = !hz_a.is_empty()
                        && simp_single_char(hz_a) == simp_single_char(hz_b);
                    if is_t3_aa_redup || T3_BEFORE_T3_DERIVED_T0_WORDS.contains(&pair_hz.as_str())
                    {
                        tokens[grp[i]].surface_tone = Some(2);
                    }
                }
            }

            // Identify major syntactic / prosodic-word T3 sandhi barriers:
            // Prevent cross-constituent T3 raising across discourse/topic/VP boundaries
            // (e.g. "结果 | 我想买水果" -> jié guǒ wǒ..., NOT "杰国"; "听不懂 | 也" -> dǒng yě, NOT dóng yě).
            let mut sandhi_barrier = vec![false; len];
            for i in 0..len.saturating_sub(1) {
                let nxt_ch = tokens[grp[i + 1]]
                    .hanzi
                    .as_deref()
                    .and_then(simp_single_char);
                let nxt_starts_new_constituent = nxt_ch.map_or(false, |c| {
                    "我你他她它这那也都还就总只却又再才很真太更最".contains(c)
                });
                let is_potential_vc_end = i >= 1
                    && tokens[grp[i - 1]]
                        .hanzi
                        .as_deref()
                        .and_then(simp_single_char)
                        == Some('不')
                    && tokens[grp[i - 1]].surface_tone == Some(5);
                let is_discourse_topic_end = i >= 1 && {
                    let prev_hz = tokens[grp[i - 1]].hanzi.as_deref().unwrap_or("");
                    let cur_hz = tokens[grp[i]].hanzi.as_deref().unwrap_or("");
                    let w2 = simp_pair(prev_hz, cur_hz);
                    matches!(
                        w2.as_str(),
                        "结果"
                            | "其实"
                            | "后来"
                            | "然后"
                            | "如果"
                            | "所以"
                            | "但是"
                            | "不过"
                            | "而且"
                            | "虽然"
                            | "并且"
                            | "否则"
                            | "总之"
                            | "原来"
                            | "本来"
                            | "居然"
                            | "竟然"
                            | "突然"
                            | "果然"
                            | "显然"
                            | "当然"
                            | "以后"
                            | "以前"
                            | "刚才"
                            | "现在"
                            | "今天"
                            | "明天"
                            | "昨天"
                            | "上午"
                            | "下午"
                            | "晚上"
                            | "早上"
                            | "这里"
                            | "那里"
                    )
                };
                let is_multi_char_word_end = tokens[grp[i]].word_final
                    && i >= 1
                    && !tokens[grp[i - 1]].word_final;
                if is_discourse_topic_end
                    || (is_potential_vc_end && nxt_starts_new_constituent)
                    || (is_multi_char_word_end && nxt_starts_new_constituent)
                {
                    sandhi_barrier[i] = true;
                }
            }

            // Pass 1: Intra-word (when word boundaries exist) or intra-foot T3+T3 sandhi (left-to-right)
            // Respecting 1+2 foot_mono boundaries (e.g. 纸老虎 -> [纸][老虎] -> 30 2 3; 展览馆 -> [[展览]馆] -> 2 2 3)
            let has_word_bounds = grp.iter().any(|&idx| tokens[idx].word_final);
            if has_word_bounds {
                for i in 0..len.saturating_sub(1) {
                    let r_cur = tokens[grp[i]].foot_role.as_deref().unwrap_or("");
                    if !sandhi_barrier[i]
                        && !tokens[grp[i]].word_final
                        && r_cur != "foot_mono"
                        && tokens[grp[i]].surface_tone == Some(3)
                        && tokens[grp[i + 1]].surface_tone == Some(3)
                    {
                        tokens[grp[i]].surface_tone = Some(2);
                    }
                }
            } else {
                for i in 0..len.saturating_sub(1) {
                    let r_cur = tokens[grp[i]].foot_role.as_deref().unwrap_or("");
                    let r_nxt = tokens[grp[i + 1]].foot_role.as_deref().unwrap_or("");
                    let same_foot =
                        r_cur != "foot_fin" && r_cur != "foot_mono" && r_nxt != "foot_ini";
                    if !sandhi_barrier[i]
                        && same_foot
                        && tokens[grp[i]].surface_tone == Some(3)
                        && tokens[grp[i + 1]].surface_tone == Some(3)
                    {
                        tokens[grp[i]].surface_tone = Some(2);
                    }
                }
            }
            // Pass 2: Cross-word remaining adjacent T3+T3 sandhi (right-to-left, respecting syntactic sandhi barriers)
            for i in (0..len.saturating_sub(1)).rev() {
                if !sandhi_barrier[i]
                    && tokens[grp[i]].surface_tone == Some(3)
                    && tokens[grp[i + 1]].surface_tone == Some(3)
                {
                    tokens[grp[i]].surface_tone = Some(2);
                }
            }
            // Pass 3: Non-final T3 becomes half-T3 (30)
            for i in 0..len.saturating_sub(1) {
                if tokens[grp[i]].surface_tone == Some(3) {
                    tokens[grp[i]].surface_tone = Some(30);
                }
            }

            let mut last_full_toned_idx: Option<usize> = None;
            for i in (0..len).rev() {
                if tokens[grp[i]].surface_tone != Some(5) {
                    last_full_toned_idx = Some(i);
                    break;
                }
            }

            let mut weak_flags = vec![false; len];
            if len >= 3 && !is_tone_drill {
                for i in 0..len.saturating_sub(1) {
                    let hz_a = tokens[grp[i]].hanzi.as_deref().unwrap_or("");
                    let hz_b = tokens[grp[i + 1]].hanzi.as_deref().unwrap_or("");
                    let pair_hz = simp_pair(hz_a, hz_b);
                    let pair_py = format!(
                        "{} {}",
                        tokens[grp[i]].pinyin.as_deref().unwrap_or(""),
                        tokens[grp[i + 1]].pinyin.as_deref().unwrap_or("")
                    );
                    if (pair_hz.chars().count() == 2
                        && WEAK_FUNC_DISYLLABIC_HANZI.contains(&pair_hz.as_str()))
                        || WEAK_FUNC_DISYLLABIC_PINYIN.contains(&pair_py.as_str())
                    {
                        if last_full_toned_idx != Some(i) {
                            weak_flags[i] = true;
                            if tokens[grp[i]].foot_role.as_deref() == Some("foot_ini") {
                                tokens[grp[i]].foot_role = Some("weak_ini".to_string());
                            }
                        }
                    }
                }
                for i in 0..len.saturating_sub(1) {
                    let hz = tokens[grp[i]].hanzi.as_deref().unwrap_or("");
                    if last_full_toned_idx != Some(i)
                        && !hz.is_empty()
                        && (MONO_FUNC_HANZI.contains(&hz)
                            || (SINGULAR_PRONOUN_HANZI.contains(&hz)
                                && tokens[grp[i]].foot_role.as_deref() == Some("foot_mono")))
                    {
                        weak_flags[i] = true;
                    }
                }
            }

            let last_tok = &tokens[grp[len - 1]];
            let end_punct = last_tok.text.as_deref().unwrap_or("");
            let has_question_mark = end_punct.contains('?') || end_punct.contains('？');
            let ends_with_ma = last_tok.hanzi.as_deref() == Some("吗")
                && last_tok.surface_tone == Some(5);
            let ends_with_ne = last_tok.hanzi.as_deref() == Some("呢")
                && last_tok.surface_tone == Some(5)
                && (has_question_mark || end_punct.is_empty());
            let ctx_in_question = is_last_group
                && prosody_context.map_or(false, |c| c.in_question);
            let ctx_is_wh = is_last_group
                && prosody_context.map_or(false, |c| c.is_wh_question);
            let ctx_non_final = is_last_group
                && prosody_context.map_or(false, |c| !c.is_clause_final);

            // Detect Wh-question words & A-not-A constructions for narrow-focus intonation
            let mut focus_flags = vec![false; len];
            let mut has_wh_word = ctx_is_wh;
            let mut has_ana = false;
            for i in 0..len {
                let ch = tokens[grp[i]]
                    .hanzi
                    .as_deref()
                    .and_then(simp_single_char);
                let nxt_ch = grp
                    .get(i + 1)
                    .and_then(|&idx| tokens[idx].hanzi.as_deref().and_then(simp_single_char));
                let nxt2_ch = grp
                    .get(i + 2)
                    .and_then(|&idx| tokens[idx].hanzi.as_deref().and_then(simp_single_char));
                if matches!(ch, Some('谁' | '哪' | '咋')) {
                    has_wh_word = true;
                    focus_flags[i] = true;
                } else if let (Some(c0), Some(c1)) = (ch, nxt_ch) {
                    if matches!(
                        (c0, c1),
                        ('什', '么')
                            | ('怎', '么')
                            | ('怎', '样')
                            | ('为', '什')
                            | ('为', '何')
                            | ('何', '时')
                            | ('何', '地')
                            | ('何', '处')
                            | ('多', '少')
                            | ('干', '嘛')
                            | ('干', '吗')
                    ) {
                        has_wh_word = true;
                        focus_flags[i] = true;
                    }
                    if let Some(c2) = nxt2_ch {
                        if c0 == c2 && matches!(c1, '不' | '没') {
                            has_ana = true;
                            focus_flags[i] = true;
                        }
                    }
                }
            }

            let in_question = has_question_mark || ends_with_ma || ends_with_ne || ctx_in_question;
            let is_wh_or_ana_question = in_question && !ends_with_ma && (has_wh_word || has_ana);
            let is_yes_no_question = in_question && !is_wh_or_ana_question;
            let is_comma_cont = !in_question
                && end_punct
                    .chars()
                    .any(|c| matches!(c, ',' | '，' | '、' | '/' | ';' | '；' | ':' | '：'));

            let mut question_tail_flags = vec![false; len];
            if is_yes_no_question {
                question_tail_flags[len - 1] = true;
                if last_tok.surface_tone == Some(5)
                    && len >= 2
                    && tokens[grp[len - 2]].surface_tone == Some(5)
                {
                    question_tail_flags[len - 2] = true;
                }
            }

            let mut t4_run = 0.0_f64;
            let mut prev_was_half_t4 = false;
            for i in 0..len {
                let fr = tokens[grp[i]].foot_role.as_deref().unwrap_or("");
                if !prev_was_half_t4
                    && matches!(fr, "foot_ini" | "weak_ini" | "foot_mono")
                    && t4_run > 0.0
                {
                    t4_run *= 0.45;
                }

                let cur_surf = tokens[grp[i]].surface_tone.unwrap_or(5);
                let nxt_surf = if i + 1 < len {
                    tokens[grp[i + 1]].surface_tone.unwrap_or(5)
                } else {
                    0
                };
                let is_half_t4 = !is_tone_drill && i + 1 < len && cur_surf == 4 && nxt_surf == 4;
                let is_pre_clitic = i + 1 < len && cur_surf != 5 && nxt_surf == 5;
                let is_nuclear_final_head = last_full_toned_idx == Some(i) && i + 1 < len;
                // Anticipatory pre-low raising before T3/30 (suppressed across major syntactic boundaries)
                let is_pre_low_t3 = !is_tone_drill
                    && i + 1 < len
                    && !sandhi_barrier[i]
                    && matches!(cur_surf, 1 | 2 | 4)
                    && matches!(nxt_surf, 3 | 30);

                let mut step_for_syl = 0.0;
                if cur_surf == 4 {
                    step_for_syl = t4_run;
                    t4_run = (t4_run + if is_half_t4 { 0.25 } else { 0.65 }).min(1.45);
                    prev_was_half_t4 = is_half_t4;
                } else if cur_surf == 5 {
                    t4_run *= 0.5;
                    prev_was_half_t4 = false;
                } else {
                    t4_run = 0.0;
                    prev_was_half_t4 = false;
                }

                let packed = encode_prosody_state(DecodedProsodyState {
                    step: step_for_syl,
                    is_half_t4,
                    is_weak_func: weak_flags[i],
                    in_question: is_yes_no_question,
                    is_question_tail: question_tail_flags[i],
                    is_comma_cont,
                    is_pre_clitic,
                    is_tone_drill,
                    is_nuclear_final_head,
                    is_wh_or_ana_question,
                    is_focus_prominence: focus_flags[i],
                    is_pre_low_t3,
                    is_non_clause_final: ctx_non_final,
                });
                tokens[grp[i]].downstep_level = Some(packed);
            }
        }
    }
}

pub fn eval_tone_contour(
    surface_tone: i32,
    u: f64,
    prev_tone: i32,
    phrase_pos: f64,
    downstep_level: f64,
    is_phrase_final: bool,
    prev_end_st: Option<f64>,
    phrase_len: usize,
) -> ToneContourSample {
    let u_clamped = u.clamp(0.0, 1.0);
    let prosody = decode_prosody_state(downstep_level, surface_tone);
    let eff_tone = if surface_tone == 40 { 4 } else { surface_tone };

    let is_conn = phrase_len >= 3 && !prosody.is_tone_drill;
    let acts_as_nuclear_final = is_phrase_final || prosody.is_nuclear_final_head;

    let span_scale: f64 = if is_conn {
        if acts_as_nuclear_final && !prosody.is_half_t4 {
            if eff_tone == 5 {
                0.78
            } else {
                0.82
            }
        } else if prosody.is_weak_func {
            0.60
        } else {
            0.74
        }
    } else {
        1.0
    };

    let mut phrase_baseline;
    if prosody.in_question {
        let gentle_decl = -0.18 * phrase_pos;
        let global_question_lift = 0.95 * (((phrase_pos - 0.30) / 0.70).max(0.0)).powf(1.28);
        phrase_baseline = gentle_decl + global_question_lift;
        if is_phrase_final && eff_tone != 5 && !prosody.is_non_clause_final {
            phrase_baseline += if eff_tone == 4 {
                1.55
            } else {
                1.05 + 1.05 * u_clamped.powf(1.10)
            };
        }
    } else if prosody.is_wh_or_ana_question {
        // Wh-questions & A-not-A questions use narrow focus on the interrogative head
        // instead of the Yes-No final tail lift.
        phrase_baseline = -0.52 * phrase_pos;
        if prosody.is_focus_prominence {
            phrase_baseline += 0.85 * (PI * u_clamped).sin().max(0.35);
        }
    } else if prosody.is_comma_cont || prosody.is_non_clause_final {
        phrase_baseline = (if is_conn { -0.58 } else { -0.32 }) * phrase_pos;
        if is_phrase_final && prosody.is_comma_cont && !prosody.is_non_clause_final && eff_tone != 5 && eff_tone != 3 {
            phrase_baseline += 0.36 * u_clamped.powf(1.35);
        }
    } else {
        phrase_baseline = (if is_conn { -1.00 } else { -0.52 }) * phrase_pos;
    }

    let st: f64;
    let rd_mod: f64;
    let mut creak = 0.0_f64;

    match eff_tone {
        1 => {
            st = 3.15 + 0.20 * (PI * u_clamped).sin() - 0.14 * u_clamped;
            rd_mod = -0.025;
        }
        2 => {
            if is_conn && prev_tone == 2 {
                st = -0.55 - 0.16 * (PI * (u_clamped * 1.60).min(1.0)).sin()
                    + 3.62 * u_clamped.powf(1.24);
            } else {
                st = -1.08 - 0.34 * (PI * (u_clamped * 1.55).min(1.0)).sin()
                    + 4.32 * u_clamped.powf(1.16);
            }
            rd_mod = 0.020 - 0.040 * u_clamped;
        }
        30 => {
            // Sentence-internal half-T3 [21]: smooth relaxed low pitch, ZERO synthetic buzz-creak
            st = -1.85 - 2.20 * (0.5 * PI * u_clamped.powf(0.80)).sin();
            rd_mod = 0.022 + 0.036 * u_clamped;
            creak = 0.0;
        }
        3 => {
            if u_clamped < 0.54 {
                let p = u_clamped / 0.54;
                st = -1.40 - 2.85 * (0.5 * PI * p).sin();
            } else {
                let p = (u_clamped - 0.54) / 0.46;
                let rebound = if is_phrase_final {
                    if prosody.is_non_clause_final {
                        1.25
                    } else if prosody.is_comma_cont {
                        1.45
                    } else {
                        2.05
                    }
                } else {
                    1.65
                };
                st = -4.25 + rebound * p.powf(1.28);
            }
            let trough_env = (PI * ((u_clamped - 0.18) / 0.62).clamp(0.0, 1.0)).sin();
            rd_mod = 0.024 + 0.056 * trough_env;
            // Restrict creak strictly to prepausal / isolated full-T3 troughs (gentle 0.06–0.11)
            if !prosody.in_question
                && !prosody.is_non_clause_final
                && (phrase_len == 1 || is_phrase_final)
                && u_clamped > 0.24
                && u_clamped < 0.72
            {
                let creak_peak = if phrase_len == 1 { 0.105 } else { 0.082 };
                creak = creak_peak * (PI * ((u_clamped - 0.24) / 0.48)).sin();
            }
        }
        4 => {
            let step_drop = (prosody.step * 0.90).min(1.50);
            if prosody.is_half_t4 {
                let onset_peak = 3.55 - step_drop * 0.50;
                let convex_arch = 0.28 * (PI * (u_clamped / 0.28).min(1.0)).sin();
                let half_fall = 3.16 * (((u_clamped - 0.06).max(0.0)) / 0.94).powf(1.05);
                st = onset_peak + convex_arch - half_fall;
                rd_mod = -0.025 + 0.035 * u_clamped;
            } else if is_conn && !acts_as_nuclear_final {
                let onset_peak =
                    (if prosody.is_pre_clitic { 3.12 } else { 3.32 }) - step_drop * 0.75;
                let convex_arch = 0.26 * (PI * (u_clamped / 0.28).min(1.0)).sin();
                let medial_fall_amp = if prosody.is_pre_clitic { 4.35 } else { 4.75 };
                let fall = medial_fall_amp * (((u_clamped - 0.06).max(0.0)) / 0.94).powf(1.08);
                st = onset_peak + convex_arch - fall;
                rd_mod = -0.025 + 0.045 * u_clamped;
            } else {
                let onset_peak = 3.72 - step_drop;
                let peak_width = if prev_tone == 4 { 0.32 } else { 0.25 };
                let fall_start = if prev_tone == 4 { 0.08 } else { 0.05 };
                let convex_arch = 0.46 * (PI * (u_clamped / peak_width).min(1.0)).sin();
                let question_soft_mul = if prosody.in_question && is_phrase_final {
                    0.84
                } else {
                    1.0
                };
                let full_fall = 6.25
                    * question_soft_mul
                    * (((u_clamped - fall_start).max(0.0)) / (1.0 - fall_start)).powf(1.14);
                st = onset_peak + convex_arch - full_fall;
                rd_mod = -0.030 + 0.060 * u_clamped;
            }
        }
        _ => {
            if prosody.in_question && prosody.is_question_tail {
                if is_phrase_final {
                    st = 1.00 + 2.10 * u_clamped.powf(0.88);
                } else if prev_tone == 1 || prev_tone == 2 {
                    st = 0.65 + 0.90 * u_clamped;
                } else {
                    st = -0.30 + 1.35 * u_clamped;
                }
            } else if prev_tone == 3 || prev_tone == 30 {
                if is_conn && !is_phrase_final {
                    st = -0.65 + 0.55 * (0.5 * PI * u_clamped).sin();
                } else {
                    st = 0.20 + 0.95 * (0.5 * PI * u_clamped).sin();
                }
            } else if prev_tone == 5 {
                // Consecutive neutral-tone chain (e.g. 买了的, 好了吗): smooth gentle drift
                // from previous neutral pitch instead of dropping into post-T4 low.
                let anchor: f64 = prev_end_st
                    .map_or(-0.55_f64, |ps| (ps - phrase_baseline) / span_scale.max(0.4_f64))
                    .clamp(-1.35, 0.75);
                st = anchor - 0.42 * u_clamped;
            } else if prev_tone == 1 {
                st = 0.30 - 1.85 * u_clamped;
            } else if prev_tone == 2 {
                st = 0.50 - 1.95 * u_clamped;
            } else {
                st = -1.25 - 1.05 * u_clamped;
            }
            rd_mod = 0.034;
        }
    }

    let pre_low_lift = if prosody.is_pre_low_t3 && matches!(eff_tone, 1 | 2 | 4) {
        let lift_scale = if prosody.is_weak_func { 0.50 } else { 1.0 };
        0.32 * lift_scale * u_clamped.powf(1.25)
    } else {
        0.0
    };
    let focus_span_mul = if prosody.is_focus_prominence { 1.10 } else { 1.0 };
    let mut out_st = st * span_scale * focus_span_mul + phrase_baseline + pre_low_lift;

    if let Some(prev_st) = prev_end_st {
        let is_low_target = eff_tone == 3 || eff_tone == 30;
        let is_high_after_low_or_clitic =
            matches!(prev_tone, 3 | 30 | 5) && (eff_tone == 1 || eff_tone == 4);
        let is_second_of_double_t4 = prev_tone == 4 && eff_tone == 4;

        let (carry_span, carry_w0) = if prosody.is_tone_drill {
            (
                if is_low_target { 0.18 } else { 0.24 },
                if is_low_target { 0.25 } else { 0.42 },
            )
        } else if is_low_target {
            (
                if is_conn { 0.30 } else { 0.22 },
                if is_conn { 0.56 } else { 0.36 },
            )
        } else if is_high_after_low_or_clitic {
            (0.22, 0.24)
        } else if is_second_of_double_t4 {
            (0.24, 0.44)
        } else if eff_tone == 5 {
            if prosody.in_question && prosody.is_question_tail {
                (0.34, 0.65)
            } else {
                (0.44, 0.76)
            }
        } else {
            let cs = if is_conn { 0.37 } else { 0.33 };
            let is_arc_pair =
                (prev_tone == 2 && eff_tone == 4) || (prev_tone == 4 && eff_tone == 2);
            let cw = if is_arc_pair {
                if is_conn {
                    0.86
                } else {
                    0.80
                }
            } else if is_conn {
                0.78
            } else {
                0.68
            };
            (cs, cw)
        };

        if u_clamped < carry_span {
            let x = u_clamped / carry_span;
            let hermite_decay = (1.0 - x) * (1.0 - x) * (1.0 + 2.0 * x);
            let w_carry = carry_w0 * hermite_decay;
            out_st = out_st * (1.0 - w_carry) + prev_st * w_carry;
        }
    }

    let clamped_rd_mod = rd_mod.clamp(-0.04, 0.04);
    ToneContourSample {
        st: out_st,
        rd_mod: clamped_rd_mod,
        creak,
    }
}
