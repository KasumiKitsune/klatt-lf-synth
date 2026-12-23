use crate::acoustic_tables::consonant_spec_female;
use crate::builtin_hanzi::trad_to_simp_str;
use crate::hanzi::{
    contains_hanzi, convert_arabic_number_to_syllables,
    convert_arabic_number_to_syllables_with_next, is_hanzi_char, is_non_erhua_context,
    resolve_contiguous_hanzi_run_with_boundaries,
};
use crate::types::{
    DecomposedFinal, FinalSegmentSpec, MandarinProsodicSyntaxInfo, ParsedPinyinToken,
    PinyinTokenKind, UtteranceItemKind, UtteranceResolution,
};

pub const INITIALS_ORDERED: &[&str] = &[
    "zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "r",
    "z", "c", "s", "y", "w",
];

pub const NON_ERHUA_DISYLLABLES: &[&str] = &[
    "女儿", "婴儿", "幼儿", "孤儿", "胎儿", "少儿", "健儿", "宠儿", "男儿", "产儿", "患儿", "弃儿",
    "生儿", "血儿", "儿女", "儿子", "儿童", "小儿", "一儿", "老儿", "孩儿", "骄儿", "爱儿", "娇儿",
    "徒儿", "吾儿", "我儿",
];

pub const MANDARIN_BRIDGE_FUNC_HANZI: &[&str] = &[
    "的", "了", "着", "过", "在", "和", "与", "把", "被", "给", "向", "往", "于",
];

pub const MANDARIN_MODAL_PARTICLE_HANZI: &[&str] = &["呀", "啊", "吧", "呢", "吗", "啦", "嘛"];

pub const RESULTATIVE_VERBS_BEFORE_GUO: &[char] = &[
    '拂', '吹', '走', '穿', '跨', '越', '掠', '飞', '流', '飘', '路', '度', '迈', '划', '擦', '漫',
    '淌', '闪',
];

pub(crate) fn diacritic_lookup(ch: char) -> Option<(char, i32)> {
    match ch {
        'ā' => Some(('a', 1)),
        'á' => Some(('a', 2)),
        'ǎ' => Some(('a', 3)),
        'à' => Some(('a', 4)),
        'ō' => Some(('o', 1)),
        'ó' => Some(('o', 2)),
        'ǒ' => Some(('o', 3)),
        'ò' => Some(('o', 4)),
        'ē' => Some(('e', 1)),
        'é' => Some(('e', 2)),
        'ě' => Some(('e', 3)),
        'è' => Some(('e', 4)),
        'ī' => Some(('i', 1)),
        'í' => Some(('i', 2)),
        'ǐ' => Some(('i', 3)),
        'ì' => Some(('i', 4)),
        'ū' => Some(('u', 1)),
        'ú' => Some(('u', 2)),
        'ǔ' => Some(('u', 3)),
        'ù' => Some(('u', 4)),
        'ǖ' => Some(('v', 1)),
        'ǘ' => Some(('v', 2)),
        'ǚ' => Some(('v', 3)),
        'ǜ' => Some(('v', 4)),
        'ü' => Some(('v', 0)),
        'ń' => Some(('n', 2)),
        'ň' => Some(('n', 3)),
        'ǹ' => Some(('n', 4)),
        'ḿ' => Some(('m', 2)),
        _ => None,
    }
}

pub(crate) fn fold_nfd_pinyin(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(&prev) = out.last() {
            let low = prev.to_lowercase().next().unwrap_or(prev);
            let folded = match (low, ch) {
                ('u', '\u{0308}') => Some('ü'),
                ('a', '\u{0304}') => Some('ā'),
                ('a', '\u{0301}') => Some('á'),
                ('a', '\u{030C}') => Some('ǎ'),
                ('a', '\u{0300}') => Some('à'),
                ('o', '\u{0304}') => Some('ō'),
                ('o', '\u{0301}') => Some('ó'),
                ('o', '\u{030C}') => Some('ǒ'),
                ('o', '\u{0300}') => Some('ò'),
                ('e', '\u{0304}') => Some('ē'),
                ('e', '\u{0301}') => Some('é'),
                ('e', '\u{030C}') => Some('ě'),
                ('e', '\u{0300}') => Some('è'),
                ('i', '\u{0304}') => Some('ī'),
                ('i', '\u{0301}') => Some('í'),
                ('i', '\u{030C}') => Some('ǐ'),
                ('i', '\u{0300}') => Some('ì'),
                ('u', '\u{0304}') => Some('ū'),
                ('u', '\u{0301}') => Some('ú'),
                ('u', '\u{030C}') => Some('ǔ'),
                ('u', '\u{0300}') => Some('ù'),
                ('ü', '\u{0304}') => Some('ǖ'),
                ('ü', '\u{0301}') => Some('ǘ'),
                ('ü', '\u{030C}') => Some('ǚ'),
                ('ü', '\u{0300}') => Some('ǜ'),
                ('n', '\u{0301}') => Some('ń'),
                ('n', '\u{030C}') => Some('ň'),
                ('n', '\u{0300}') => Some('ǹ'),
                ('m', '\u{0301}') => Some('ḿ'),
                _ => None,
            };
            if let Some(rep) = folded {
                *out.last_mut().unwrap() = rep;
                continue;
            }
        }
        out.push(ch);
    }
    out.into_iter().collect()
}

fn tone_mark_char(ch: char, tone: usize) -> char {
    match ch {
        'a' => ['a', 'ā', 'á', 'ǎ', 'à', 'a'][tone],
        'o' => ['o', 'ō', 'ó', 'ǒ', 'ò', 'o'][tone],
        'e' => ['e', 'ē', 'é', 'ě', 'è', 'e'][tone],
        'i' => ['i', 'ī', 'í', 'ǐ', 'ì', 'i'][tone],
        'u' => ['u', 'ū', 'ú', 'ǔ', 'ù', 'u'][tone],
        'v' => ['ü', 'ǖ', 'ǘ', 'ǚ', 'ǜ', 'ü'][tone],
        'n' => ['n', 'n', 'ń', 'ň', 'ǹ', 'n'][tone],
        'm' => ['m', 'm', 'ḿ', 'm', 'm', 'm'][tone],
        _ => ch,
    }
}

pub fn format_marked_pinyin(syl_base: &str, tone: i32) -> String {
    let t = tone.clamp(1, 5) as usize;
    let ortho_base = if syl_base.len() >= 2
        && matches!(syl_base.as_bytes()[0], b'j' | b'q' | b'x' | b'y')
        && syl_base.as_bytes()[1] == b'v'
    {
        format!("{}u{}", &syl_base[..1], &syl_base[2..])
    } else {
        syl_base.to_string()
    };

    if t == 5 {
        return ortho_base.replace('v', "ü");
    }

    let chars: Vec<char> = ortho_base.chars().collect();
    let mut idx: Option<usize> = None;

    for v in ['a', 'o', 'e'] {
        if let Some(pos) = chars.iter().position(|&c| c == v) {
            idx = Some(pos);
            break;
        }
    }
    if idx.is_none() {
        for i in (0..chars.len()).rev() {
            if matches!(chars[i], 'a' | 'o' | 'e' | 'i' | 'u' | 'v') {
                idx = Some(i);
                break;
            }
        }
    }
    if idx.is_none() {
        for ch in ['n', 'm'] {
            if let Some(pos) = chars.iter().position(|&c| c == ch) {
                idx = Some(pos);
                break;
            }
        }
    }

    let Some(mark_idx) = idx else {
        return ortho_base.replace('v', "ü");
    };

    let mut out = String::with_capacity(ortho_base.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if i == mark_idx {
            out.push(tone_mark_char(c, t));
        } else if c == 'v' {
            out.push('ü');
        } else {
            out.push(c);
        }
    }
    out
}

fn split_annotated_token(body: &str) -> Option<(&str, &str)> {
    let (head, rest, close) = if let Some((h, r)) = body.split_once('(') {
        (h, r, ')')
    } else if let Some((h, r)) = body.split_once('[') {
        (h, r, ']')
    } else {
        return None;
    };
    let py = rest.strip_suffix(close)?;
    if head.is_empty() || head.chars().any(|c| c.is_ascii()) || py.is_empty() {
        return None;
    }
    Some((head, py))
}

pub(crate) fn normalize_syllable_token(raw_token: &str) -> Option<ParsedPinyinToken> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (hanzi_opt, hanzi_simplified_opt, body) =
        if let Some((hz, py)) = split_annotated_token(trimmed) {
            (Some(hz.to_string()), Some(trad_to_simp_str(hz)), py)
        } else {
            (None, None, trimmed)
        };

    let mut tone = 0;
    let mut ascii = String::new();
    let normalized_body = fold_nfd_pinyin(body).to_lowercase().replace("u:", "v");

    for ch in normalized_body.chars() {
        if let Some((base_ch, t)) = diacritic_lookup(ch) {
            ascii.push(base_ch);
            if t > 0 {
                tone = t;
            }
        } else if ch.is_ascii_lowercase() {
            ascii.push(ch);
        } else if ('1'..='5').contains(&ch) {
            tone = (ch as i32) - ('0' as i32);
        } else if ch == '0' {
            tone = 5;
        }
    }

    if ascii.is_empty() {
        return None;
    }
    if tone == 0 {
        tone = 5;
    }

    let mut initial = String::new();
    let mut fin = ascii.clone();
    for &ini in INITIALS_ORDERED {
        if ascii.starts_with(ini) && ascii.len() > ini.len() {
            initial = ini.to_string();
            fin = ascii[ini.len()..].to_string();
            break;
        }
    }

    if initial == "y" {
        if let Some(rest) = fin.strip_prefix('u') {
            fin = format!("v{rest}");
        } else if fin == "i" || fin == "in" || fin == "ing" {
            // yi -> i, yin -> in, ying -> ing
        } else if !fin.starts_with('i') {
            fin = format!("i{fin}");
        }
    } else if initial == "w" {
        if fin == "u" {
            // wu -> u
        } else if !fin.starts_with('u') {
            fin = format!("u{fin}");
        }
    } else if initial == "j" || initial == "q" || initial == "x" {
        if let Some(rest) = fin.strip_prefix('u') {
            fin = format!("v{rest}");
        }
    }

    let marked = format_marked_pinyin(&ascii, tone);
    Some(ParsedPinyinToken {
        kind: PinyinTokenKind::Syllable,
        raw: Some(raw_token.to_string()),
        hanzi: hanzi_opt,
        pinyin: Some(format!("{ascii}{tone}")),
        marked: Some(marked),
        initial: Some(initial),
        final_str: Some(fin),
        tone: Some(tone),
        surface_tone: Some(tone),
        foot_role: None,
        text: None,
        duration_sec: None,
        is_phrase_initial: None,
        is_phrase_final: None,
        phrase_len: None,
        phrase_pos: None,
        downstep_level: None,
        overridden: false,
        word_final: false,
        hanzi_simplified: hanzi_simplified_opt,
    })
}

#[inline]
pub(crate) fn is_punct_char(ch: char) -> bool {
    matches!(
        ch,
        '/' | ','
            | '，'
            | '、'
            | ';'
            | '；'
            | ':'
            | '：'
            | '|'
            | '。'
            | '.'
            | '?'
            | '!'
            | '？'
            | '！'
            | '\n'
    )
}

pub(crate) fn resolve_punct_pause_sec(punct: &str) -> f64 {
    if punct
        .chars()
        .any(|c| matches!(c, '。' | '.' | '?' | '!' | '？' | '！' | '\n'))
    {
        0.34
    } else if punct.chars().any(|c| matches!(c, ';' | '；')) {
        0.28
    } else if punct
        .chars()
        .any(|c| matches!(c, ',' | '，' | '/' | ':' | '：'))
    {
        0.24
    } else if punct.contains('、') {
        0.16
    } else {
        0.14
    }
}

pub fn classify_mandarin_prosodic_syntax(
    tokens: &[ParsedPinyinToken],
) -> Vec<Option<MandarinProsodicSyntaxInfo>> {
    let mut out = vec![None; tokens.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();

    for (idx, tk) in tokens.iter().enumerate() {
        if tk.kind == PinyinTokenKind::Pause {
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

    for grp in groups {
        let len = grp.len();
        let mut boundary_strengths = vec![0u8; len];
        if len >= 6 {
            let has_word_bounds = grp.iter().any(|&idx| tokens[idx].word_final);
            let mut since_last_break = 0usize;
            for i in 0..len {
                since_last_break += 1;
                let tok = &tokens[grp[i]];
                let next_tok = if i + 1 < len {
                    Some(&tokens[grp[i + 1]])
                } else {
                    None
                };
                let rem = len - 1 - i;
                let next_is_clitic = next_tok.is_some_and(|nt| nt.surface_tone == Some(5));
                if rem < 2 || next_is_clitic {
                    continue;
                }
                let fire_boundary = if has_word_bounds {
                    // Prefer breaking at true word boundaries near 3-5 syl cadence;
                    // never split mid-word when word boundaries exist!
                    if tok.word_final {
                        since_last_break >= 4
                            || (since_last_break == 3 && !next_tok.is_some_and(|nt| nt.word_final))
                    } else {
                        // Fallback only if a single unbroken span exceeded 5 syllables
                        since_last_break >= 5 && tok.foot_role.as_deref() == Some("foot_fin")
                    }
                } else {
                    tok.foot_role.as_deref() == Some("foot_fin") && (i + 1) % 4 == 0
                };
                if fire_boundary {
                    if len >= 8
                        && (i == 3
                            || (has_word_bounds && since_last_break >= 4 && (3..=4).contains(&i)))
                        && (next_tok.and_then(|nt| nt.foot_role.as_deref()) == Some("foot_ini")
                            || has_word_bounds)
                    {
                        boundary_strengths[i] = 2;
                    } else {
                        boundary_strengths[i] = 1;
                    }
                    since_last_break = 0;
                }
            }
        }

        for i in 0..len {
            let tok_idx = grp[i];
            let tok = &tokens[tok_idx];
            let hz = tok.simplified_hanzi();
            let sb = boundary_strengths[i];
            let is_verb_bridge_before_boundary = len >= 6
                && i + 1 < len
                && boundary_strengths[i + 1] >= 1
                && tok.surface_tone != Some(5);
            let is_light_bridge_func = len >= 4
                && i > 0
                && i < len - 1
                && sb == 0
                && !hz.is_empty()
                && MANDARIN_BRIDGE_FUNC_HANZI.contains(&hz.as_ref());
            let is_final_modal_particle = len >= 2
                && i + 1 == len
                && !hz.is_empty()
                && MANDARIN_MODAL_PARTICLE_HANZI.contains(&hz.as_ref());

            out[tok_idx] = Some(MandarinProsodicSyntaxInfo {
                syl_idx_in_phrase: i,
                phrase_syl_count: len,
                sense_boundary_strength: sb,
                is_verb_bridge_before_boundary,
                is_light_bridge_func,
                is_final_modal_particle,
            });
        }
    }

    out
}

fn coalesce_erhua_tokens(tokens: Vec<ParsedPinyinToken>) -> Vec<ParsedPinyinToken> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let cur = &tokens[i];
        let nxt = tokens.get(i + 1);
        if let Some(nxt_tok) = nxt {
            let cur_fin = cur.final_str.as_deref().unwrap_or("");
            let nxt_fin = nxt_tok.final_str.as_deref().unwrap_or("");
            let nxt_ini = nxt_tok.initial.as_deref().unwrap_or("");
            if cur.kind == PinyinTokenKind::Syllable
                && nxt_tok.kind == PinyinTokenKind::Syllable
                && cur_fin != "er"
                && !cur_fin.ends_with('r')
                && nxt_fin == "er"
                && nxt_ini.is_empty()
                && (nxt_tok.simplified_hanzi() == "儿"
                    || nxt_tok.tone == Some(5)
                    || nxt_tok.raw.as_deref() == Some("er5"))
            {
                let cur_hz_simp = cur.simplified_hanzi();
                let nxt_hz_simp = nxt_tok.simplified_hanzi();
                let pair_hz_simp = format!("{cur_hz_simp}{nxt_hz_simp}");
                let mut blocked_non_erhua = pair_hz_simp.chars().count() == 2
                    && NON_ERHUA_DISYLLABLES.contains(&pair_hz_simp.as_str());
                if !blocked_non_erhua && nxt_hz_simp == "儿" && !cur_hz_simp.is_empty() {
                    let mut ctx_chars: Vec<char> = Vec::with_capacity(4);
                    if let Some(c0) = cur_hz_simp.chars().next() {
                        ctx_chars.push(c0);
                    }
                    ctx_chars.push('儿');
                    if let Some(t2) = tokens.get(i + 2) {
                        if let Some(c2) = t2.simplified_hanzi().chars().next() {
                            ctx_chars.push(c2);
                        }
                    }
                    if let Some(t3) = tokens.get(i + 3) {
                        if let Some(c3) = t3.simplified_hanzi().chars().next() {
                            ctx_chars.push(c3);
                        }
                    }
                    if ctx_chars.len() >= 2 && is_non_erhua_context(&ctx_chars, 1) {
                        blocked_non_erhua = true;
                    }
                }
                if !blocked_non_erhua {
                    let stem_tone = cur.tone.unwrap_or(1);
                    let base_no_tone = cur
                        .pinyin
                        .as_deref()
                        .unwrap_or("")
                        .trim_end_matches(|c: char| ('0'..='5').contains(&c));
                    let cur_hz_raw = cur.hanzi.as_deref().unwrap_or("");
                    let nxt_hz_raw = nxt_tok.hanzi.as_deref().unwrap_or("");
                    let merged_hz = if !cur_hz_raw.is_empty() && !nxt_hz_raw.is_empty() {
                        Some(format!("{cur_hz_raw}{nxt_hz_raw}"))
                    } else {
                        cur.hanzi.clone()
                    };
                    let merged_hz_simp = if !cur_hz_simp.is_empty() && !nxt_hz_simp.is_empty() {
                        Some(pair_hz_simp)
                    } else if !cur_hz_simp.is_empty() {
                        Some(cur_hz_simp.into_owned())
                    } else {
                        None
                    };
                    let cur_fin_safe = if cur_fin.is_empty() { "a" } else { cur_fin };
                    let cur_marked = cur.marked.as_deref().unwrap_or(base_no_tone);
                    let mut merged = cur.clone();
                    merged.hanzi = merged_hz;
                    merged.hanzi_simplified = merged_hz_simp;
                    merged.final_str = Some(format!("{cur_fin_safe}r"));
                    merged.pinyin = Some(format!("{base_no_tone}r{stem_tone}"));
                    merged.marked = Some(format!("{cur_marked}r"));
                    merged.text = nxt_tok.text.clone().or_else(|| cur.text.clone());
                    out.push(merged);
                    i += 2;
                    continue;
                }
            }
        }
        out.push(cur.clone());
        i += 1;
    }
    out
}

fn extract_context_punct_runs(raw_context_text: &str) -> (Vec<String>, bool, Option<String>) {
    if raw_context_text.is_empty() {
        return (Vec::new(), false, None);
    }
    let chars: Vec<char> = raw_context_text.chars().collect();
    let mut runs = Vec::new();
    let mut i = 0;
    let mut seen_non_space_non_punct = false;
    let mut had_leading_run = false;

    while i < chars.len() {
        let ch = chars[i];
        let is_decimal_dot = ch == '.'
            && i > 0
            && i + 1 < chars.len()
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit();
        let is_u_colon = ch == ':' && i > 0 && matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü');
        if is_punct_char(ch) && !is_decimal_dot && !is_u_colon {
            let start = i;
            while i < chars.len() {
                let c2 = chars[i];
                let dec2 = c2 == '.'
                    && i > 0
                    && i + 1 < chars.len()
                    && chars[i - 1].is_ascii_digit()
                    && chars[i + 1].is_ascii_digit();
                let uc2 = c2 == ':' && i > 0 && matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü');
                if is_punct_char(c2) && !dec2 && !uc2 {
                    i += 1;
                } else {
                    break;
                }
            }
            let run: String = chars[start..i].iter().collect();
            if !seen_non_space_non_punct && runs.is_empty() {
                had_leading_run = true;
            }
            runs.push(run);
            continue;
        }
        if !ch.is_whitespace() {
            seen_non_space_non_punct = true;
        }
        i += 1;
    }

    let trimmed_end = raw_context_text.trim_end_matches(|c: char| c.is_whitespace());
    let trail_chars: Vec<char> = trimmed_end.chars().collect();
    let mut t_start = trail_chars.len();
    while t_start > 0 {
        let c = trail_chars[t_start - 1];
        if is_punct_char(c) && c != '\n' {
            t_start -= 1;
        } else {
            break;
        }
    }
    let trail_punct = if t_start < trail_chars.len() {
        Some(trail_chars[t_start..].iter().collect::<String>())
    } else {
        None
    };

    (runs, had_leading_run, trail_punct)
}

pub(crate) fn finalize_clause_boundaries(
    mut tokens: Vec<ParsedPinyinToken>,
    raw_context_text: &str,
    lexical_neutral_tone: bool,
) -> Vec<ParsedPinyinToken> {
    let (raw_punct_runs, had_leading_run, trail_punct) =
        extract_context_punct_runs(raw_context_text);
    let effective_runs: &[String] = if had_leading_run && !raw_punct_runs.is_empty() {
        &raw_punct_runs[1..]
    } else {
        &raw_punct_runs[..]
    };

    let mut pause_idx = 0;
    for i in 0..tokens.len() {
        if tokens[i].kind != PinyinTokenKind::Pause {
            continue;
        }
        let raw_run = effective_runs
            .get(pause_idx)
            .map(|s| s.as_str())
            .unwrap_or("");
        pause_idx += 1;
        let cur_len = tokens[i].text.as_deref().map_or(0, |s| s.len());
        let punct = if raw_run.len() > cur_len {
            raw_run.to_string()
        } else {
            tokens[i]
                .text
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/".to_string())
        };
        let dur = resolve_punct_pause_sec(&punct);
        tokens[i].text = Some(punct.clone());
        tokens[i].duration_sec = Some(dur);
        if i > 0 && tokens[i - 1].kind == PinyinTokenKind::Syllable {
            tokens[i - 1].text = Some(punct);
        }
    }

    while tokens
        .last()
        .is_some_and(|t| t.kind == PinyinTokenKind::Pause)
    {
        let popped = tokens.pop();
        if let Some(p_txt) = popped.and_then(|p| p.text) {
            if let Some(last_tok) = tokens.last_mut() {
                if last_tok.kind == PinyinTokenKind::Syllable {
                    last_tok.text = Some(p_txt);
                }
            }
        }
    }

    if !tokens.is_empty() {
        if let Some(tp) = trail_punct {
            for tok in tokens.iter_mut().rev() {
                if tok.kind == PinyinTokenKind::Syllable {
                    tok.text = Some(tp);
                    break;
                }
            }
        }
    }

    let mut merged = coalesce_erhua_tokens(tokens);
    if lexical_neutral_tone {
        let mut grp_start = 0;
        let m_len = merged.len();
        for i in 0..=m_len {
            let is_end = i == m_len || merged[i].kind == PinyinTokenKind::Pause;
            if is_end {
                let span_len = i - grp_start;
                if span_len >= 2 {
                    let last_tok = &mut merged[i - 1];
                    let is_modal_particle = {
                        let hz = last_tok.simplified_hanzi();
                        !hz.is_empty() && MANDARIN_MODAL_PARTICLE_HANZI.contains(&hz.as_ref())
                    };
                    if last_tok.kind == PinyinTokenKind::Syllable
                        && !last_tok.overridden
                        && last_tok.tone != Some(5)
                        && is_modal_particle
                    {
                        let stem = last_tok
                            .pinyin
                            .as_deref()
                            .unwrap_or("")
                            .trim_end_matches(|c: char| ('0'..='5').contains(&c))
                            .to_string();
                        if !stem.is_empty() {
                            last_tok.tone = Some(5);
                            last_tok.surface_tone = Some(5);
                            last_tok.pinyin = Some(format!("{stem}5"));
                            last_tok.marked = Some(format_marked_pinyin(&stem, 5));
                        }
                    }
                }
                grp_start = i + 1;
            }
        }
    }
    merged
}

fn resolve_citation_pinyin_num(item: &crate::types::UtteranceResolvedItem) -> String {
    let cur = item.pinyin_num.trim();
    if cur.is_empty() || !cur.ends_with('5') || item.overridden {
        return cur.to_string();
    }
    let stem = &cur[..cur.len() - 1];
    if let Some(cit) = item.candidates.iter().find(|c| {
        c.num.len() > 1
            && &c.num[..c.num.len() - 1] == stem
            && matches!(c.num.as_bytes().last(), Some(b'1'..=b'4'))
    }) {
        return cit.num.clone();
    }
    if let Some(ch) = item.char_str.chars().next() {
        let cit_chars = crate::builtin_hanzi::get_builtin_hanzi_map(false);
        if let Some(&fb) = cit_chars.get(&ch) {
            if fb.len() > 1
                && &fb[..fb.len() - 1] == stem
                && matches!(fb.as_bytes().last(), Some(b'1'..=b'4'))
            {
                return fb.to_string();
            }
        }
    }
    cur.to_string()
}

pub fn parse_tokens_from_resolution(
    res: &UtteranceResolution,
    lexical_neutral_tone: bool,
) -> Vec<ParsedPinyinToken> {
    if !res.has_hanzi || res.items.is_empty() {
        return parse_pinyin_sequence(&res.raw, lexical_neutral_tone);
    }
    let mut tokens = Vec::new();
    for it in &res.items {
        if it.kind == UtteranceItemKind::Pause {
            if !tokens.is_empty()
                && tokens
                    .last()
                    .is_some_and(|t: &ParsedPinyinToken| t.kind != PinyinTokenKind::Pause)
            {
                let ch = if it.char_str.is_empty() {
                    "/"
                } else {
                    it.char_str.as_str()
                };
                tokens.push(ParsedPinyinToken::new_pause(
                    ch,
                    resolve_punct_pause_sec(ch),
                ));
            }
            continue;
        }
        let raw_py = if !lexical_neutral_tone && it.kind == UtteranceItemKind::Hanzi {
            resolve_citation_pinyin_num(it)
        } else {
            it.pinyin_num.clone()
        };
        let start_len = tokens.len();
        for (k, part) in raw_py.split_whitespace().enumerate() {
            if let Some(mut parsed) = normalize_syllable_token(part) {
                if matches!(
                    it.kind,
                    UtteranceItemKind::Hanzi | UtteranceItemKind::Number
                ) && k == 0
                    && !it.char_str.is_empty()
                {
                    parsed.set_hanzi(it.char_str.clone());
                }
                if it.overridden {
                    parsed.overridden = true;
                }
                tokens.push(parsed);
            }
        }
        if it.word_final && tokens.len() > start_len {
            if let Some(last) = tokens.last_mut() {
                last.word_final = true;
            }
        }
    }
    finalize_clause_boundaries(tokens, &res.raw, lexical_neutral_tone)
}

fn is_latin_pinyin_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            ':' | '-'
                | 'ü'
                | 'Ü'
                | 'ā'
                | 'á'
                | 'ǎ'
                | 'à'
                | 'ō'
                | 'ó'
                | 'ǒ'
                | 'ò'
                | 'ē'
                | 'é'
                | 'ě'
                | 'è'
                | 'ī'
                | 'í'
                | 'ǐ'
                | 'ì'
                | 'ū'
                | 'ú'
                | 'ǔ'
                | 'ù'
                | 'ǖ'
                | 'ǘ'
                | 'ǚ'
                | 'ǜ'
                | 'ń'
                | 'ň'
                | 'ǹ'
                | 'ḿ'
                | '\u{0300}'
                | '\u{0301}'
                | '\u{0304}'
                | '\u{0308}'
                | '\u{030C}'
        )
}

fn has_annotated_hanzi(s: &str) -> bool {
    for tok in s.split_whitespace() {
        if split_annotated_token(tok).is_some() {
            return true;
        }
    }
    false
}

fn resolve_hanzi_mixed_to_tokens(
    raw_str: &str,
    lexical_neutral_tone: bool,
) -> Vec<ParsedPinyinToken> {
    let chars: Vec<char> = raw_str.chars().collect();
    let n = chars.len();
    let mut tokens: Vec<ParsedPinyinToken> = Vec::new();
    let mut i = 0;

    let push_pause = |toks: &mut Vec<ParsedPinyinToken>, punct_run: String| {
        if !toks.is_empty()
            && toks
                .last()
                .is_some_and(|t| t.kind != PinyinTokenKind::Pause)
        {
            let dur = resolve_punct_pause_sec(&punct_run);
            toks.push(ParsedPinyinToken::new_pause(punct_run, dur));
        }
    };

    while i < n {
        let ch = chars[i];
        if ch.is_whitespace() && ch != '\n' {
            i += 1;
            continue;
        }

        if is_punct_char(ch) {
            let start = i;
            while i < n && is_punct_char(chars[i]) {
                i += 1;
            }
            let run: String = chars[start..i].iter().collect();
            push_pause(&mut tokens, run);
            continue;
        }

        // Numeric expressions: optional sign, decimals, percentages, fractions (1/3), times (3:30), years (2026年)
        let is_signed_num_start = matches!(ch, '-' | '−')
            && i + 1 < n
            && chars[i + 1].is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric());
        if ch.is_ascii_digit() || is_signed_num_start {
            let start = i;
            if is_signed_num_start {
                i += 1;
            }
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && chars[i].is_ascii_digit() {
                    i += 1;
                }
            } else if i + 2 < n
                && chars[i] == ':'
                && !is_signed_num_start
                && (i - start) <= 2
                && chars[i + 1].is_ascii_digit()
                && chars[i + 2].is_ascii_digit()
                && !chars.get(i + 3).is_some_and(|c| c.is_ascii_digit())
            {
                i += 3;
            } else if i + 1 < n && chars[i] == '/' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < n && matches!(chars[i], '%' | '％') {
                i += 1;
            }
            let num_text: String = chars[start..i].iter().collect();
            let next_ch = chars.get(i).copied();
            let is_year = num_text.len() == 4
                && num_text.bytes().all(|b| b.is_ascii_digit())
                && next_ch == Some('年');
            let num_syls =
                convert_arabic_number_to_syllables_with_next(&num_text, is_year, next_ch);
            for ns in num_syls {
                if let Some(mut parsed) = normalize_syllable_token(&ns.pinyin_num) {
                    parsed.set_hanzi(ns.char_str);
                    tokens.push(parsed);
                }
            }
            continue;
        }

        if is_hanzi_char(ch) {
            let start = i;
            while i < n && is_hanzi_char(chars[i]) {
                i += 1;
            }
            let run_chars = &chars[start..i];
            let (pinyins, word_finals) =
                resolve_contiguous_hanzi_run_with_boundaries(run_chars, lexical_neutral_tone);

            for (k, py) in pinyins.into_iter().enumerate() {
                if py.is_empty() {
                    continue;
                }
                if let Some(mut parsed) = normalize_syllable_token(&py) {
                    parsed.set_hanzi(run_chars[k].to_string());
                    parsed.word_final = word_finals[k];
                    tokens.push(parsed);
                }
            }
            continue;
        }

        if is_latin_pinyin_char(ch) {
            let start = i;
            while i < n && is_latin_pinyin_char(chars[i]) {
                if chars[i] == ':' && i > start && !matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü')
                {
                    break;
                }
                i += 1;
            }
            let span: String = chars[start..i].iter().collect();
            for sp in span.split('-').filter(|s| !s.is_empty()) {
                if sp.bytes().all(|b| b.is_ascii_uppercase()) {
                    continue;
                }
                let folded_sp = fold_nfd_pinyin(sp);
                let ends_with_tone = folded_sp
                    .as_bytes()
                    .last()
                    .is_some_and(|b| (b'0'..=b'5').contains(b))
                    || (folded_sp.ends_with('r')
                        && folded_sp.len() >= 3
                        && (b'0'..=b'5').contains(&folded_sp.as_bytes()[folded_sp.len() - 2]));
                let has_diacritic = folded_sp.chars().any(|c| {
                    let lc = c.to_lowercase().next().unwrap_or(c);
                    diacritic_lookup(lc).is_some_and(|(_, t)| t > 0)
                });
                if !ends_with_tone && !has_diacritic {
                    continue;
                }
                if let Some(parsed) = normalize_syllable_token(&folded_sp) {
                    tokens.push(parsed);
                }
            }
            continue;
        }

        i += 1;
    }

    finalize_clause_boundaries(tokens, raw_str, lexical_neutral_tone)
}

pub fn parse_pinyin_sequence(
    raw_input: &str,
    lexical_neutral_tone: bool,
) -> Vec<ParsedPinyinToken> {
    if contains_hanzi(raw_input) && !has_annotated_hanzi(raw_input) {
        return resolve_hanzi_mixed_to_tokens(raw_input, lexical_neutral_tone);
    }

    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch.is_whitespace() && ch != '\n' {
            while i < n && chars[i].is_whitespace() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let is_dec_dot = ch == '.'
            && i > 0
            && i + 1 < n
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit();
        let is_u_colon = ch == ':' && i > 0 && matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü');

        if is_punct_char(ch) && !is_dec_dot && !is_u_colon {
            let start = i;
            while i < n {
                let c2 = chars[i];
                let d2 = c2 == '.'
                    && i > 0
                    && i + 1 < n
                    && chars[i - 1].is_ascii_digit()
                    && chars[i + 1].is_ascii_digit();
                let u2 = c2 == ':' && i > 0 && matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü');
                if is_punct_char(c2) && !d2 && !u2 {
                    i += 1;
                } else {
                    break;
                }
            }
            parts.push(chars[start..i].iter().collect());
            continue;
        }

        let start = i;
        while i < n {
            let c2 = chars[i];
            if c2.is_whitespace() && c2 != '\n' {
                break;
            }
            let d2 = c2 == '.'
                && i > 0
                && i + 1 < n
                && chars[i - 1].is_ascii_digit()
                && chars[i + 1].is_ascii_digit();
            let u2 = c2 == ':' && i > 0 && matches!(chars[i - 1], 'u' | 'U' | 'ü' | 'Ü');
            if is_punct_char(c2) && !d2 && !u2 {
                break;
            }
            i += 1;
        }
        parts.push(chars[start..i].iter().collect());
    }

    let mut tokens: Vec<ParsedPinyinToken> = Vec::new();
    for part in parts {
        if part.chars().all(is_punct_char) {
            if !tokens.is_empty()
                && tokens
                    .last()
                    .is_some_and(|t| t.kind != PinyinTokenKind::Pause)
            {
                let dur = resolve_punct_pause_sec(&part);
                tokens.push(ParsedPinyinToken::new_pause(part, dur));
            }
            continue;
        }

        let is_num = if let Some((ip, fp)) = part.split_once('.') {
            !ip.is_empty()
                && !fp.is_empty()
                && ip.bytes().all(|b| b.is_ascii_digit())
                && fp.bytes().all(|b| b.is_ascii_digit())
        } else {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
        };

        if is_num {
            let num_syls = convert_arabic_number_to_syllables(&part, false);
            for ns in num_syls {
                if let Some(mut parsed) = normalize_syllable_token(&ns.pinyin_num) {
                    parsed.set_hanzi(ns.char_str);
                    tokens.push(parsed);
                }
            }
            continue;
        }

        for sp in part.split('-').filter(|s| !s.is_empty()) {
            if let Some(parsed) = normalize_syllable_token(sp) {
                tokens.push(parsed);
            }
        }
    }

    finalize_clause_boundaries(tokens, raw_input, lexical_neutral_tone)
}

#[inline]
const fn seg(v: &'static str, w: f64) -> FinalSegmentSpec {
    FinalSegmentSpec {
        v,
        w,
        fixed_sec: None,
    }
}

#[inline]
const fn seg_fixed(v: &'static str, w: f64, fixed_sec: f64) -> FinalSegmentSpec {
    FinalSegmentSpec {
        v,
        w,
        fixed_sec: Some(fixed_sec),
    }
}

pub fn decompose_final_with_context(
    initial: &str,
    fin: &str,
    surface_tone: i32,
) -> DecomposedFinal {
    let is_labial = matches!(initial, "b" | "p" | "m" | "f" | "w");
    let is_retroflex = matches!(initial, "zh" | "ch" | "sh" | "r");
    let is_alveolar_sib = matches!(initial, "z" | "c" | "s");
    let is_dip_tone34 = matches!(surface_tone, 3 | 30 | 4 | 40);
    let med_sec = if initial.is_empty() {
        0.068
    } else if initial == "y" || initial == "w" {
        0.022
    } else {
        0.050
    };

    if fin == "ʅ" || (fin == "i" && is_retroflex) {
        return DecomposedFinal {
            segments: vec![seg("zhi_ir", 1.0)],
            coda: None,
        };
    }
    if fin == "ɿ" || (fin == "i" && is_alveolar_sib) {
        return DecomposedFinal {
            segments: vec![seg("zi_i", 1.0)],
            coda: None,
        };
    }
    if fin == "er" {
        return DecomposedFinal {
            segments: vec![seg("er_onset", 0.34), seg("er_r", 0.66)],
            coda: None,
        };
    }
    if fin == "o" {
        if is_labial {
            return DecomposedFinal {
                segments: vec![seg_fixed("u", 0.24, 0.050), seg("uo_o", 0.76)],
                coda: None,
            };
        }
        return DecomposedFinal {
            segments: vec![seg_fixed("u_off", 0.22, 0.042), seg("o_round", 0.78)],
            coda: None,
        };
    }
    if fin == "e" {
        return DecomposedFinal {
            segments: vec![seg("e_onset", 0.36), seg("e_mid", 0.64)],
            coda: None,
        };
    }

    match fin {
        "a" => DecomposedFinal {
            segments: vec![seg("a_mid", 1.0)],
            coda: None,
        },
        "i" => DecomposedFinal {
            segments: vec![seg("i", 1.0)],
            coda: None,
        },
        "u" => DecomposedFinal {
            segments: vec![seg("u", 1.0)],
            coda: None,
        },
        "v" | "ü" => DecomposedFinal {
            segments: vec![seg("v", 1.0)],
            coda: None,
        },
        "ai" => DecomposedFinal {
            segments: vec![seg("a_front", 0.56), seg("i_off", 0.44)],
            coda: None,
        },
        "ei" => DecomposedFinal {
            segments: vec![seg("ei_e", 0.54), seg("i", 0.46)],
            coda: None,
        },
        "ao" => DecomposedFinal {
            segments: vec![seg("a_back", 0.56), seg("u_off", 0.44)],
            coda: None,
        },
        "ou" => DecomposedFinal {
            segments: vec![seg("ou_o", 0.52), seg("ou_u", 0.48)],
            coda: None,
        },
        "an" => DecomposedFinal {
            segments: vec![seg("a_front", 1.0)],
            coda: Some("n"),
        },
        "en" => DecomposedFinal {
            segments: vec![seg("en_e", 1.0)],
            coda: Some("n"),
        },
        "ang" => DecomposedFinal {
            segments: vec![seg("a_back", 1.0)],
            coda: Some("ng"),
        },
        "eng" => DecomposedFinal {
            segments: vec![seg(if is_labial { "eng_lab" } else { "eng_e" }, 1.0)],
            coda: Some("ng"),
        },
        "ong" => DecomposedFinal {
            segments: vec![seg("ong_u", 1.0)],
            coda: Some("ng"),
        },
        "ia" => DecomposedFinal {
            segments: vec![seg_fixed("i", 0.26, med_sec), seg("a_mid", 0.74)],
            coda: None,
        },
        "ie" => DecomposedFinal {
            segments: vec![seg_fixed("i", 0.26, med_sec), seg("ie_e", 0.74)],
            coda: None,
        },
        "io" => DecomposedFinal {
            segments: vec![seg_fixed("i", 0.22, med_sec), seg("o_round", 0.78)],
            coda: None,
        },
        "iao" => DecomposedFinal {
            segments: vec![
                seg_fixed("i", 0.22, med_sec * 0.92),
                seg("a_back", 0.46),
                seg("u_off", 0.32),
            ],
            coda: None,
        },
        "iu" | "iou" => {
            if is_dip_tone34 {
                DecomposedFinal {
                    segments: vec![
                        seg_fixed("i", 0.25, med_sec * 0.92),
                        seg("ou_o", 0.34),
                        seg("ou_u", 0.41),
                    ],
                    coda: None,
                }
            } else {
                DecomposedFinal {
                    segments: vec![
                        seg_fixed("i", 0.30, med_sec),
                        seg("iu_o", 0.26),
                        seg("ou_u", 0.44),
                    ],
                    coda: None,
                }
            }
        }
        "ian" => DecomposedFinal {
            segments: vec![seg_fixed("i", 0.18, med_sec * 0.56), seg("ian_e", 0.82)],
            coda: Some("n"),
        },
        "in" => DecomposedFinal {
            segments: vec![seg("i", 1.0)],
            coda: Some("n"),
        },
        "iang" => DecomposedFinal {
            segments: vec![seg_fixed("i", 0.22, med_sec * 0.78), seg("a_back", 0.78)],
            coda: Some("ng"),
        },
        "ing" => DecomposedFinal {
            segments: vec![seg("i", 0.84), seg("ing_tr", 0.16)],
            coda: Some("ng"),
        },
        "iong" => DecomposedFinal {
            segments: vec![seg_fixed("v", 0.25, med_sec * 0.92), seg("ong_u", 0.75)],
            coda: Some("ng"),
        },
        "ua" => DecomposedFinal {
            segments: vec![seg_fixed("u", 0.26, med_sec), seg("a_mid", 0.74)],
            coda: None,
        },
        "uo" => DecomposedFinal {
            segments: vec![seg_fixed("u", 0.26, med_sec), seg("uo_o", 0.74)],
            coda: None,
        },
        "uai" => DecomposedFinal {
            segments: vec![
                seg_fixed("u", 0.22, med_sec * 0.92),
                seg("a_front", 0.46),
                seg("i_off", 0.32),
            ],
            coda: None,
        },
        "ui" | "uei" => {
            if is_dip_tone34 {
                DecomposedFinal {
                    segments: vec![
                        seg_fixed("u", 0.24, med_sec * 0.92),
                        seg("ei_e", 0.40),
                        seg("i_off", 0.36),
                    ],
                    coda: None,
                }
            } else {
                DecomposedFinal {
                    segments: vec![
                        seg_fixed("u", 0.28, med_sec),
                        seg("ui_e", 0.30),
                        seg("i", 0.42),
                    ],
                    coda: None,
                }
            }
        }
        "uan" => DecomposedFinal {
            segments: vec![seg_fixed("u", 0.25, med_sec), seg("a_front", 0.75)],
            coda: Some("n"),
        },
        "un" | "uen" => {
            if is_dip_tone34 {
                DecomposedFinal {
                    segments: vec![seg_fixed("u", 0.30, 0.050), seg("en_e", 0.70)],
                    coda: Some("n"),
                }
            } else {
                DecomposedFinal {
                    segments: vec![seg_fixed("u", 0.38, 0.054), seg("en_e", 0.62)],
                    coda: Some("n"),
                }
            }
        }
        "uang" => DecomposedFinal {
            segments: vec![seg_fixed("u", 0.25, med_sec), seg("a_back", 0.75)],
            coda: Some("ng"),
        },
        "ueng" => DecomposedFinal {
            segments: vec![seg_fixed("u", 0.26, 0.052), seg("eng_lab", 0.74)],
            coda: Some("ng"),
        },
        "ve" | "üe" => DecomposedFinal {
            segments: vec![seg_fixed("v", 0.28, med_sec), seg("ve_e", 0.72)],
            coda: None,
        },
        "van" | "üan" => DecomposedFinal {
            segments: vec![seg_fixed("v", 0.28, med_sec), seg("yuan_e", 0.72)],
            coda: Some("n"),
        },
        "vn" | "ün" => DecomposedFinal {
            segments: vec![seg("v", 1.0)],
            coda: Some("n"),
        },
        _ => {
            if fin.len() >= 2 && fin.ends_with('r') && fin != "er" {
                let stem = &fin[..fin.len() - 1];
                let fast_med = med_sec * 0.52;
                let segments = match stem {
                    "ian" => vec![
                        seg_fixed("i", 0.16, fast_med),
                        seg("ian_e", 0.38),
                        seg("er_r", 0.46),
                    ],
                    "van" | "üan" => vec![
                        seg_fixed("v", 0.18, fast_med),
                        seg("yuan_e", 0.38),
                        seg("er_r", 0.44),
                    ],
                    "uan" | "uai" | "ua" => vec![
                        seg_fixed("u", 0.18, fast_med),
                        seg("er_a", 0.38),
                        seg("er_r", 0.44),
                    ],
                    "ia" => vec![
                        seg_fixed("i", 0.18, fast_med),
                        seg("er_a", 0.38),
                        seg("er_r", 0.44),
                    ],
                    "an" | "ai" | "a" => vec![seg("er_a", 0.52), seg("er_r", 0.48)],
                    "ao" => vec![seg("a_back", 0.44), seg("u_off", 0.18), seg("er_r", 0.38)],
                    "iao" => vec![
                        seg_fixed("i", 0.16, fast_med),
                        seg("a_back", 0.38),
                        seg("er_r", 0.46),
                    ],
                    "ou" => vec![seg("ou_o", 0.48), seg("er_r", 0.52)],
                    "iu" | "iou" => vec![
                        seg_fixed("i", 0.18, fast_med),
                        seg("ou_o", 0.36),
                        seg("er_r", 0.46),
                    ],
                    "i" | "in" => {
                        if is_retroflex || is_alveolar_sib {
                            vec![seg("er_e", 0.46), seg("er_r", 0.54)]
                        } else {
                            vec![
                                seg_fixed("i", 0.30, fast_med),
                                seg("er_e", 0.24),
                                seg("er_r", 0.46),
                            ]
                        }
                    }
                    "v" | "vn" | "ve" | "ü" | "ün" | "üe" => vec![
                        seg_fixed("v", 0.28, fast_med),
                        seg("er_e", 0.26),
                        seg("er_r", 0.46),
                    ],
                    "ie" => vec![
                        seg_fixed("i", 0.20, fast_med),
                        seg("ie_e", 0.34),
                        seg("er_r", 0.46),
                    ],
                    "un" | "uen" | "ui" | "uei" => vec![
                        seg_fixed("u", 0.24, fast_med),
                        seg("er_e", 0.30),
                        seg("er_r", 0.46),
                    ],
                    "u" => vec![seg("u", 0.54), seg("er_r", 0.46)],
                    "uo" | "o" => vec![seg("uo_o", 0.52), seg("er_r", 0.48)],
                    "ang" => vec![seg("er_a", 0.54), seg("er_r", 0.46)],
                    "iang" => vec![
                        seg_fixed("i", 0.18, fast_med),
                        seg("er_a", 0.38),
                        seg("er_r", 0.44),
                    ],
                    "uang" => vec![
                        seg_fixed("u", 0.18, fast_med),
                        seg("er_a", 0.38),
                        seg("er_r", 0.44),
                    ],
                    "ing" => vec![
                        seg_fixed("i", 0.32, fast_med),
                        seg("er_e", 0.22),
                        seg("er_r", 0.46),
                    ],
                    "ong" => vec![seg("ong_u", 0.50), seg("er_r", 0.50)],
                    "iong" => vec![
                        seg_fixed("v", 0.22, fast_med),
                        seg("ong_u", 0.32),
                        seg("er_r", 0.46),
                    ],
                    _ => vec![seg("er_e", 0.50), seg("er_r", 0.50)],
                };
                return DecomposedFinal {
                    segments,
                    coda: None,
                };
            }

            DecomposedFinal {
                segments: vec![seg("a_mid", 1.0)],
                coda: None,
            }
        }
    }
}

pub fn decompose_final(fin: &str) -> DecomposedFinal {
    decompose_final_with_context("", fin, 1)
}

pub fn get_vowel_phone_ipa(v: &str) -> &'static str {
    match v {
        "zhi" | "chi" | "shi" | "ri" | "zhi_ir" | "ʅ" => "ʅ",
        "zi" | "ci" | "si" | "zi_i" | "ɿ" => "ɿ",
        "bo" | "po" | "mo" | "fo" => "uo",
        "i_off" => "ɪ",
        "u_off" => "ʊ",
        "a_back" => "ɑ",
        "a_mid" | "a_front" => "a",
        "o_round" | "uo_o" | "ou_o" | "iu_o" => "o",
        "e_onset" | "e_mid" => "ɤ",
        "en_e" | "eng_e" | "eng_lab" | "ing_tr" | "er_e" | "er_onset" => "ə",
        "ei_e" | "ui_e" => "e",
        "ie_e" | "ve_e" | "ian_e" | "yuan_e" => "ɛ",
        "er_a" => "ɐ",
        "er_r" | "ɚ" => "ɚ",
        "ou_u" | "ong_u" => "ʊ",
        "n_coda" => "n",
        "ng_coda" => "ŋ",
        "a" | "an" => "a",
        "o" | "io" => "o",
        "e" => "ɤ",
        "i" | "in" | "ing" => "i",
        "u" => "u",
        "v" | "ü" | "vn" | "ün" | "y" => "y",
        "er" => "ɚ",
        "ê" => "ɛ",
        "m" => "m̩",
        "n" => "n̩",
        "ng" => "ŋ̍",
        "ai" => "aɪ",
        "ei" => "eɪ",
        "ao" => "ɑʊ",
        "ou" => "oʊ",
        "ia" => "ia",
        "ie" | "ian" => "iɛ",
        "iao" => "iɑʊ",
        "iu" | "iou" => "ioʊ",
        "ua" | "uan" => "ua",
        "uo" => "uo",
        "uai" => "uaɪ",
        "ui" | "uei" => "ueɪ",
        "ve" | "üe" | "van" | "üan" => "yɛ",
        "en" | "eng" => "ə",
        "ang" => "ɑ",
        "ong" => "ʊ",
        "iang" => "iɑ",
        "iong" => "iʊ",
        "un" | "uen" | "ueng" => "uə",
        "uang" => "uɑ",
        _ => {
            if v.len() >= 2 && v.ends_with('r') && v != "er" {
                let stem = &v[..v.len() - 1];
                if stem == "ian" || stem == "ia" {
                    return "iɐɚ";
                }
                if stem == "uan" || stem == "ua" || stem == "uai" {
                    return "uɐɚ";
                }
                if stem == "van" || stem == "üan" {
                    return "yɐɚ";
                }
                if matches!(stem, "an" | "ai" | "a" | "ang") {
                    return "ɐɚ";
                }
                if stem.starts_with('i') {
                    return "iɚ";
                }
                if stem.starts_with('u') {
                    return "uɚ";
                }
                if stem.starts_with('v') || stem.starts_with('ü') {
                    return "yɚ";
                }
                return "ɚ";
            }
            "a"
        }
    }
}

pub fn get_vowel_phone_ipa_for_syllable(initial: &str, fin: &str) -> &'static str {
    if fin.len() >= 2 && fin.ends_with('r') && fin != "er" {
        return get_vowel_phone_ipa(fin);
    }
    if fin == "i" {
        if matches!(initial, "z" | "c" | "s") {
            return "ɿ";
        }
        if matches!(initial, "zh" | "ch" | "sh" | "r") {
            return "ʅ";
        }
    }
    if fin == "o" && matches!(initial, "b" | "p" | "m" | "f") {
        return "uo";
    }
    if initial == "y" || initial == "w" {
        let glide_ipa = match fin {
            "i" | "in" | "ing" => Some("i"),
            "ia" | "ua" | "uan" => Some("a"),
            "ie" | "ian" | "ve" | "van" => Some("ɛ"),
            "io" | "uo" => Some("o"),
            "iao" => Some("ɑʊ"),
            "iu" | "iou" => Some("oʊ"),
            "iang" | "uang" => Some("ɑ"),
            "iong" => Some("ʊ"),
            "v" | "vn" => Some("y"),
            "u" => Some("u"),
            "uai" => Some("aɪ"),
            "ui" | "uei" => Some("eɪ"),
            "un" | "uen" | "ueng" => Some("ə"),
            _ => None,
        };
        if let Some(g) = glide_ipa {
            return g;
        }
    }
    get_vowel_phone_ipa(fin)
}

pub fn select_initial_code(initial: &str, final_str: &str) -> &'static str {
    if initial.is_empty() {
        return "glottal";
    }
    let base_fin = if final_str.len() >= 2 && final_str != "er" && final_str.ends_with('r') {
        &final_str[..final_str.len() - 1]
    } else {
        final_str
    };
    let starts_with_u = base_fin.starts_with('u') || base_fin == "ong";
    let starts_with_i = base_fin.starts_with('i');
    let starts_with_v = base_fin.starts_with('v') || base_fin.starts_with('ü');
    let starts_with_e = matches!(base_fin, "e" | "en" | "eng" | "ei");

    match initial {
        "b" => {
            if starts_with_i {
                "b_i"
            } else if starts_with_u {
                "b_u"
            } else {
                "b"
            }
        }
        "p" => {
            if starts_with_i {
                "p_i"
            } else if starts_with_u {
                "p_u"
            } else {
                "p"
            }
        }
        "m" => {
            if starts_with_i {
                "m_i"
            } else if starts_with_u {
                "m_u"
            } else {
                "m"
            }
        }
        "f" => {
            if starts_with_u {
                "f_u"
            } else {
                "f"
            }
        }
        "d" => {
            if starts_with_i {
                "d_i"
            } else if starts_with_u {
                "d_u"
            } else {
                "d"
            }
        }
        "t" => {
            if starts_with_i {
                "t_i"
            } else if starts_with_u {
                "t_u"
            } else {
                "t"
            }
        }
        "n" => {
            if starts_with_i || starts_with_v {
                "n_i"
            } else if starts_with_u {
                "n_u"
            } else {
                "n"
            }
        }
        "l" => {
            if starts_with_v {
                "l_v"
            } else if starts_with_i {
                "l_i"
            } else if starts_with_u {
                "l_u"
            } else {
                "l"
            }
        }
        "g" => {
            if starts_with_u {
                "g_u"
            } else if starts_with_e {
                "g_e"
            } else {
                "g"
            }
        }
        "k" => {
            if starts_with_u {
                "k_u"
            } else if starts_with_e {
                "k_e"
            } else {
                "k"
            }
        }
        "zh" => {
            if starts_with_u {
                "zh_u"
            } else {
                "zh"
            }
        }
        "ch" => {
            if starts_with_u {
                "ch_u"
            } else {
                "ch"
            }
        }
        "sh" => {
            if starts_with_u {
                "sh_u"
            } else {
                "sh"
            }
        }
        "r" => {
            if starts_with_u {
                "r_u"
            } else {
                "r"
            }
        }
        "z" => {
            if starts_with_u {
                "z_u"
            } else {
                "z"
            }
        }
        "c" => {
            if starts_with_u {
                "c_u"
            } else {
                "c"
            }
        }
        "s" => {
            if starts_with_u {
                "s_u"
            } else {
                "s"
            }
        }
        "j" => {
            if starts_with_v {
                "j_v"
            } else {
                "j_cons"
            }
        }
        "q" => {
            if starts_with_v {
                "q_v"
            } else {
                "q"
            }
        }
        "x" => {
            if starts_with_v {
                "x_v"
            } else {
                "x"
            }
        }
        "y" => {
            if starts_with_v {
                "y_v"
            } else if base_fin == "iong" {
                "y_iong"
            } else {
                "y"
            }
        }
        "h" => {
            if starts_with_u {
                "h_u"
            } else if starts_with_e {
                "h_e"
            } else {
                "h_a"
            }
        }
        other => {
            for &(k, _) in crate::acoustic_tables::CONSONANT_SPECS_FEMALE {
                if k == other {
                    return k;
                }
            }
            let _ = consonant_spec_female(other);
            "glottal"
        }
    }
}
