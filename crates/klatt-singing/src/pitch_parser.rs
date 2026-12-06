//! Scientific Pitch, MIDI, Hz, Slash-DSL & Jianpu / MML Bar-Score Parser (`pitch_parser`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/pitchParser.ts` extended with full Jianpu bar-score
//! (`1=C 4/4 92bpm | 3 3 5 6 | 1' 1' 6 5 |` + lyric-line binding) and MML (`t120 o4 l4 c d e8 f8 g2 r4`) support.

use klatt_types::PhoneticsVoice;

use crate::types::{
    MandarinSingingToneMode, NotePitchInput, SingingLanguage, SingingNote, SingingStyle, VocalScore,
};

const JIANPU_DEGREE_SEMITONES: [f64; 8] = [0.0, 0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0];

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
fn note_class_semitone(ch: char) -> Option<f64> {
    match ch.to_ascii_uppercase() {
        'C' => Some(0.0),
        'D' => Some(2.0),
        'E' => Some(4.0),
        'F' => Some(5.0),
        'G' => Some(7.0),
        'A' => Some(9.0),
        'B' => Some(11.0),
        _ => None,
    }
}

#[inline]
pub fn midi_to_hz(midi: f64) -> f64 {
    440.0 * 2.0_f64.powf((midi - 69.0) / 12.0)
}

#[inline]
pub fn hz_to_midi(hz: f64) -> f64 {
    69.0 + 12.0 * (hz.max(20.0) / 440.0).log2()
}

#[inline]
pub fn midi_to_cents(midi: f64) -> f64 {
    (midi - 69.0) * 100.0
}

#[inline]
pub fn cents_to_hz(cents_from_a4: f64) -> f64 {
    440.0 * 2.0_f64.powf(cents_from_a4 / 1200.0)
}

fn try_parse_scientific_pitch(raw: &str) -> Option<f64> {
    let mut chars = raw.chars().peekable();
    let first = chars.next()?;
    let base = note_class_semitone(first)?;

    let mut acc_offset = 0.0;
    if let Some(&next_ch) = chars.peek() {
        if next_ch == '#' || next_ch == '♯' {
            acc_offset = 1.0;
            chars.next();
        } else if next_ch == 'b' || next_ch == '♭' {
            acc_offset = -1.0;
            chars.next();
        }
    }

    let rest: String = chars.collect();
    if rest.is_empty() {
        return None;
    }
    // Single-digit (optionally negative) octave like -1 .. 9
    let valid_oct = if let Some(after_minus) = rest.strip_prefix('-') {
        after_minus.len() == 1 && after_minus.chars().all(|c| c.is_ascii_digit())
    } else {
        rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit())
    };
    if !valid_oct {
        return None;
    }
    let oct: i32 = rest.parse().ok()?;
    Some(((oct + 1) * 12) as f64 + base + acc_offset)
}

fn try_parse_jianpu_pitch(raw: &str, key_base_midi: f64) -> Option<f64> {
    let mut chars = raw.chars().peekable();
    let mut acc_offset = 0.0;
    if let Some(&ch) = chars.peek() {
        if ch == '#' || ch == '♯' {
            acc_offset = 1.0;
            chars.next();
        } else if ch == 'b' || ch == '♭' {
            acc_offset = -1.0;
            chars.next();
        }
    }
    let deg_ch = chars.next()?;
    if !('1'..='7').contains(&deg_ch) {
        return None;
    }
    let deg = (deg_ch as usize) - ('0' as usize);
    let tail: Vec<char> = chars.collect();
    if !tail.is_empty() {
        let all_up = tail.iter().all(|&c| c == '\'' || c == '’' || c == '+');
        let all_dn = tail.iter().all(|&c| c == ',' || c == '.' || c == '_');
        if !all_up && !all_dn {
            return None;
        }
    }
    let mut oct_shift = 0.0;
    for ch in tail {
        if ch == '\'' || ch == '’' || ch == '+' {
            oct_shift += 12.0;
        } else if ch == ',' || ch == '.' || ch == '_' {
            oct_shift -= 12.0;
        }
    }
    Some(key_base_midi + JIANPU_DEGREE_SEMITONES[deg] + acc_offset + oct_shift)
}

/// Parse scientific pitch (`"C4"`, `"F#4"`, `"Eb5"`), Jianpu degree (`"1"`..`"7"`, `"1'"`, `"5,"`),
/// MIDI number (`"60"`), raw Hz (`"440"`, `"440hz"`), or rest (`""`, `"0"`, `"R"`, `"rest"`, `"sil"`, `"_"`).
pub fn parse_pitch_str_to_midi(raw_in: &str, key_base_midi: f64) -> Result<Option<f64>, String> {
    let raw = raw_in.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let lower = raw.to_ascii_lowercase();
    if matches!(lower.as_str(), "0" | "r" | "rest" | "sil" | "_") {
        return Ok(None);
    }

    if let Some(midi) = try_parse_scientific_pitch(raw) {
        return Ok(Some(midi));
    }

    if let Some(midi) = try_parse_jianpu_pitch(raw, key_base_midi) {
        return Ok(Some(midi));
    }

    if let Some(hz_part) = lower.strip_suffix("hz") {
        if let Ok(hz) = hz_part.trim().parse::<f64>() {
            if hz.is_finite() && hz > 0.0 {
                return Ok(Some(hz_to_midi(hz)));
            }
        }
    }

    if let Ok(as_num) = raw.parse::<f64>() {
        if as_num.is_finite() && as_num > 0.0 {
            if as_num <= 114.0 {
                return Ok(Some(as_num));
            }
            return Ok(Some(hz_to_midi(as_num)));
        }
        if as_num == 0.0 {
            return Ok(None);
        }
    }

    Err(format!(
        "Unable to parse singing pitch \"{raw}\". Expected scientific pitch (e.g. \"G4\", \"Eb5\"), Jianpu (\"5\", \"1'\"), MIDI (60), or \"R\"/\"0\" for rest."
    ))
}

pub fn parse_pitch_to_midi(
    pitch: &NotePitchInput,
    key_base_midi: f64,
) -> Result<Option<f64>, String> {
    match pitch {
        NotePitchInput::None => Ok(None),
        NotePitchInput::Number(n) => {
            if !n.is_finite() || *n <= 0.0 {
                Ok(None)
            } else if *n <= 114.0 {
                Ok(Some(*n))
            } else {
                Ok(Some(hz_to_midi(*n)))
            }
        }
        NotePitchInput::Text(s) => parse_pitch_str_to_midi(s, key_base_midi),
    }
}

#[inline]
fn is_breath_lyric(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "breath" | "br" | "inhale" | "换气" | "吸气" | "^"
    )
}

fn strip_dsl_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        if bytes[i] == b'#' {
            let at_start_or_ws = i == 0 || (bytes[i - 1] as char).is_whitespace();
            if at_start_or_ws {
                let next_is_jianpu_deg =
                    i + 1 < bytes.len() && (b'1'..=b'7').contains(&bytes[i + 1]);
                if !next_is_jianpu_deg {
                    return &line[..i];
                }
            }
        }
        i += 1;
    }
    line
}

#[derive(Default)]
struct ParsedInlineBracketAttrs {
    portamento: Option<bool>,
    ornament: Option<bool>,
    sigh: Option<bool>,
    legato: Option<bool>,
    dynamics: Option<f64>,
}

fn parse_bracket_note_attrs(attr_text: &str) -> ParsedInlineBracketAttrs {
    let mut out = ParsedInlineBracketAttrs::default();
    for raw_part in attr_text.split(',') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, val) = if let Some(eq_idx) = part.find('=') {
            (
                part[..eq_idx].trim().to_ascii_lowercase(),
                part[eq_idx + 1..].trim().to_ascii_lowercase(),
            )
        } else {
            (part.to_ascii_lowercase(), String::new())
        };
        let bool_val = val.is_empty() || !matches!(val.as_str(), "false" | "0" | "off" | "no");
        match key.as_str() {
            "sigh" => out.sigh = Some(bool_val),
            "no-sigh" | "nosigh" => out.sigh = Some(false),
            "ornament" | "orn" => out.ornament = Some(bool_val),
            "no-ornament" | "noornament" | "neutral" => out.ornament = Some(false),
            "portamento" | "port" => out.portamento = Some(bool_val),
            "legato" => out.legato = Some(bool_val),
            "staccato" | "nonlegato" => out.legato = Some(false),
            "dyn" | "dynamics" if !val.is_empty() => {
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() {
                        out.dynamics = Some(clamp(n, 0.08, 1.0));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

struct SlashRestParsed<'a> {
    beats: f64,
    mod_flags: &'a str,
    bracket_raw: Option<&'a str>,
    inline_lyric: Option<&'a str>,
}

fn parse_slash_rest_part(rest: &str) -> Option<SlashRestParsed<'_>> {
    let bytes = rest.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && (bytes[pos].is_ascii_digit() || bytes[pos] == b'.') {
        pos += 1;
    }
    if pos == 0 {
        return None;
    }
    let beats_str = &rest[..pos];
    let beats: f64 = beats_str.parse().ok()?;

    let flags_start = pos;
    while pos < bytes.len() && matches!(bytes[pos], b'~' | b'^' | b'*' | b'!') {
        pos += 1;
    }
    let mod_flags = &rest[flags_start..pos];

    let mut bracket_raw: Option<&str> = None;
    if pos < bytes.len() && bytes[pos] == b'[' {
        let close_rel = rest[pos + 1..].find(']')?;
        bracket_raw = Some(&rest[pos + 1..pos + 1 + close_rel]);
        pos += 1 + close_rel + 1;
    }

    let inline_lyric = if pos == bytes.len() {
        None
    } else if bytes[pos] == b'=' || bytes[pos] == b':' {
        Some(&rest[pos + 1..])
    } else {
        return None;
    };

    Some(SlashRestParsed {
        beats,
        mod_flags,
        bracket_raw,
        inline_lyric,
    })
}

fn is_note_duration_token(tok: &str) -> bool {
    let Some(slash_idx) = tok.find('/') else {
        return false;
    };
    if slash_idx == 0 || tok.ends_with('/') {
        return false;
    }
    let head = &tok[..slash_idx];
    if head.is_empty() || head.chars().any(|c| c.is_whitespace() || c == '/') {
        return false;
    }
    parse_slash_rest_part(&tok[slash_idx + 1..]).is_some()
}

fn normalize_lang_directive(raw: &str) -> Option<String> {
    let l = raw.trim().to_ascii_lowercase();
    if l.is_empty() {
        return None;
    }
    if l == "auto" {
        return Some("auto".to_string());
    }
    if let Some(parsed) = SingingLanguage::parse_alias(&l) {
        return Some(parsed.as_str().to_string());
    }
    None
}

fn parse_key_signature_midi(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(Some(m)) = parse_pitch_str_to_midi(s, 60.0) {
        return Some(m);
    }
    // Support Jianpu key header like "C", "Eb", "#F", "F#", "Bb", "bE"
    let mut chars = s.chars();
    let c0 = chars.next()?;
    if c0 == '#' || c0 == '♯' || c0 == 'b' || c0 == '♭' {
        let letter = chars.next()?;
        if chars.next().is_none() && note_class_semitone(letter).is_some() {
            let candidate = format!("{letter}{c0}4");
            return try_parse_scientific_pitch(&candidate);
        }
    } else if note_class_semitone(c0).is_some() {
        let rest: String = chars.collect();
        if rest.is_empty() || matches!(rest.as_str(), "#" | "♯" | "b" | "♭") {
            let candidate = format!("{c0}{rest}4");
            return try_parse_scientific_pitch(&candidate);
        }
    }
    None
}

fn is_time_sig_token(tok: &str) -> bool {
    let Some((num_s, den_s)) = tok.split_once('/') else {
        return false;
    };
    let Ok(num) = num_s.parse::<u32>() else {
        return false;
    };
    let Ok(den) = den_s.parse::<u32>() else {
        return false;
    };
    (1..=16).contains(&num) && matches!(den, 2 | 4 | 8 | 16)
}

fn looks_like_bar_or_mml_dsl(cleaned_lines: &[String]) -> bool {
    let mut has_at_directive = false;
    let mut slash_note_count = 0usize;
    let mut has_key_eq = false;
    let mut has_bpm_suffix = false;
    let mut has_lyric_prefix = false;
    let mut has_pipe = false;
    let mut mml_header_hits = 0usize;

    let lyric_prefixes = [
        "歌词:", "歌词：", "歌詞:", "歌詞：", "词:", "词：", "詞:", "詞：", "lyrics:", "lyric:",
        "L:", "l:", "w:", "W:",
    ];

    for line in cleaned_lines {
        let trimmed = line.trim();
        if lyric_prefixes.iter().any(|p| trimmed.starts_with(p)) {
            has_lyric_prefix = true;
            continue;
        }
        for tok in trimmed.split_whitespace() {
            if tok.starts_with('@') {
                has_at_directive = true;
            } else if tok == "|" || (tok.contains('|') && tok != "|") {
                has_pipe = true;
            } else if tok.starts_with("1=") && tok.len() >= 3 {
                has_key_eq = true;
            } else if tok.to_ascii_lowercase().ends_with("bpm")
                && tok.len() > 3
                && tok[..tok.len() - 3].parse::<f64>().is_ok()
            {
                has_bpm_suffix = true;
            } else if is_note_duration_token(tok) && !is_time_sig_token(tok) {
                slash_note_count += 1;
            } else {
                let low = tok.to_ascii_lowercase();
                if (low.starts_with('t')
                    && low.len() >= 3
                    && low[1..].parse::<u32>().map_or(false, |v| (24..=320).contains(&v)))
                    || (low.starts_with('o')
                        && low.len() == 2
                        && low.as_bytes()[1].is_ascii_digit())
                    || (low.starts_with('l')
                        && low[1..].parse::<u32>().map_or(false, |v| matches!(v, 1 | 2 | 4 | 8 | 16 | 32)))
                {
                    mml_header_hits += 1;
                }
            }
        }
    }

    if has_key_eq || has_lyric_prefix || mml_header_hits >= 2 {
        return true;
    }
    if has_at_directive || slash_note_count >= 2 {
        return false;
    }
    if has_bpm_suffix || (has_pipe && slash_note_count == 0) {
        return true;
    }
    slash_note_count == 0
}

fn split_lyric_units(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() || ch == '|' {
            i += 1;
            continue;
        }
        // Bracketed phonetic token [...] or /.../
        if ch == '[' || ch == '/' {
            let close_ch = if ch == '[' { ']' } else { '/' };
            let mut j = i + 1;
            while j < chars.len() && chars[j] != close_ch {
                j += 1;
            }
            if j < chars.len() {
                let s: String = chars[i..=j].iter().collect();
                out.push(s);
                i = j + 1;
                continue;
            }
        }
        if ch == '-' || ch == '~' || ch == 'ー' || ch == '+' {
            out.push(ch.to_string());
            i += 1;
            continue;
        }
        // CJK Hanzi character (optionally with trailing 儿 or (pinyin) annotation)
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
            let mut s = ch.to_string();
            i += 1;
            if i < chars.len() && chars[i] == '儿' {
                // Keep 儿 attached to stem Hanzi if tokens are whitespace-separated or compact?
                // Wait: in compact Chinese lyrics "花儿", only merge if followed by space or if explicit?
                // In compact lyrics like "好一朵美丽的茉莉花", each char is 1 note unless space-separated.
            }
            if i < chars.len() && chars[i] == '(' {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != ')' {
                    j += 1;
                }
                if j < chars.len() {
                    for &c in &chars[i..=j] {
                        s.push(c);
                    }
                    i = j + 1;
                }
            }
            out.push(s);
            continue;
        }
        // Kana character (+ optional small combining kana ゃゅょぁぃぅぇぉ or ー)
        if ('\u{3040}'..='\u{30FF}').contains(&ch) {
            let mut s = ch.to_string();
            i += 1;
            while i < chars.len()
                && matches!(
                    chars[i],
                    'ゃ' | 'ゅ' | 'ょ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ'
                        | 'ャ' | 'ュ' | 'ョ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ'
                )
            {
                s.push(chars[i]);
                i += 1;
            }
            out.push(s);
            continue;
        }
        // ASCII / Latin word token
        if ch.is_alphanumeric() || ch == '\'' || ch == '_' {
            let mut s = String::new();
            while i < chars.len()
                && !chars[i].is_whitespace()
                && chars[i] != '|'
                && !('\u{4E00}'..='\u{9FFF}').contains(&chars[i])
            {
                s.push(chars[i]);
                i += 1;
            }
            out.push(s);
            continue;
        }
        i += 1;
    }
    out
}

fn split_lyric_line(raw_line: &str) -> Vec<String> {
    // If space-separated tokens exist and contain multi-char tokens like "花儿" or "せん", honor whitespace first
    let ws_parts: Vec<&str> = raw_line
        .split(|c: char| c.is_whitespace() || c == '|')
        .filter(|s| !s.is_empty())
        .collect();
    if ws_parts.len() >= 2 {
        let all_reasonable = ws_parts.iter().all(|p| p.chars().count() <= 12);
        if all_reasonable {
            // Check if any CJK chunk is >2 chars without parens (meaning compact unspaced clause)
            let has_compact_clause = ws_parts.iter().any(|p| {
                let hz_cnt = p
                    .chars()
                    .filter(|&c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
                    .count();
                hz_cnt >= 3 && !p.contains('(') && !p.contains('[')
            });
            if !has_compact_clause {
                return ws_parts.into_iter().map(|s| s.to_string()).collect();
            }
        }
    }
    split_lyric_units(raw_line)
}

#[derive(Debug, Clone)]
enum BarTokenItem {
    Note {
        midi: Option<f64>,
        beats: f64,
        slurred: bool,
        inline_lyric: Option<String>,
    },
    DashSustain {
        beats: f64,
    },
}

fn try_parse_mml_token(
    tok: &str,
    octave: &mut i32,
    default_len: &mut f64,
    bpm: &mut f64,
    beat_unit_den: f64,
) -> Option<Option<BarTokenItem>> {
    let s = tok.trim();
    if s.is_empty() {
        return None;
    }
    let low = s.to_ascii_lowercase();
    if low == ">" {
        *octave = (*octave + 1).clamp(1, 7);
        return Some(None);
    }
    if low == "<" {
        *octave = (*octave - 1).clamp(1, 7);
        return Some(None);
    }
    if let Some(rest) = low.strip_prefix('t') {
        if let Ok(t_val) = rest.parse::<f64>() {
            if (24.0..=320.0).contains(&t_val) {
                *bpm = t_val;
                return Some(None);
            }
        }
    }
    if let Some(rest) = low.strip_prefix('o') {
        if rest.len() == 1 {
            if let Ok(o_val) = rest.parse::<i32>() {
                if (1..=7).contains(&o_val) {
                    *octave = o_val;
                    return Some(None);
                }
            }
        }
    }
    if let Some(rest) = low.strip_prefix('l') {
        if let Ok(l_val) = rest.parse::<f64>() {
            if matches!(l_val as u32, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
                *default_len = l_val;
                return Some(None);
            }
        }
    }
    if let Some(rest) = low.strip_prefix('v') {
        if rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
            return Some(None);
        }
    }

    let mut chars = low.chars().peekable();
    let first = chars.next()?;
    let is_rest = first == 'r' || first == 'p';
    if !is_rest && !('a'..='g').contains(&first) {
        return None;
    }

    let mut acc = 0.0;
    if !is_rest {
        if let Some(&ch) = chars.peek() {
            if ch == '#' || ch == '+' {
                acc = 1.0;
                chars.next();
            } else if ch == '-' {
                acc = -1.0;
                chars.next();
            }
        }
    }

    let mut num_str = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            num_str.push(ch);
            chars.next();
        } else {
            break;
        }
    }

    let mut dots = 0usize;
    let mut slurred = false;
    while let Some(&ch) = chars.peek() {
        if ch == '.' {
            dots += 1;
            chars.next();
        } else if ch == '&' || ch == '~' {
            slurred = true;
            chars.next();
        } else {
            return None;
        }
    }

    let note_len = if num_str.is_empty() {
        *default_len
    } else {
        let parsed_len: f64 = num_str.parse().ok()?;
        if parsed_len <= 0.0 || parsed_len > 64.0 {
            return None;
        }
        parsed_len
    };

    let mut beats = beat_unit_den / note_len;
    let mut dot_add = beats * 0.5;
    for _ in 0..dots {
        beats += dot_add;
        dot_add *= 0.5;
    }

    let midi = if is_rest {
        None
    } else {
        let semi = note_class_semitone(first)?;
        Some(((*octave + 1) * 12) as f64 + semi + acc)
    };

    Some(Some(BarTokenItem::Note {
        midi,
        beats,
        slurred,
        inline_lyric: None,
    }))
}

fn try_parse_bare_jianpu_or_sci_note(tok: &str, key_base_midi: f64) -> Option<BarTokenItem> {
    let raw = tok.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.chars().all(|c| c == '-') {
        return Some(BarTokenItem::DashSustain {
            beats: raw.chars().count() as f64,
        });
    }

    // Optional inline =lyric or :lyric
    let (pitch_rhythm, inline_lyric) = if let Some(idx) = raw.find(|c| c == '=' || c == ':') {
        if idx > 0 {
            (&raw[..idx], Some(raw[idx + 1..].to_string()))
        } else {
            (raw, None)
        }
    } else {
        (raw, None)
    };

    let mut s = pitch_rhythm;
    let mut slurred = false;
    while s.ends_with('~') {
        slurred = true;
        s = &s[..s.len() - 1];
    }

    // Extract rhythm suffixes on Jianpu / rest tokens: `_` (/2), `=` (/4), `.` (*1.5 when after _/= or on scientific/rest)
    // Wait: in Jianpu, `5.` can mean low-octave 5 OR dotted 5 depending on convention;
    // in `1=C` Jianpu with `1'`/`6,`, `,` is low octave and `.` after digit/underscore is dotted!
    // Let's check: if token is scientific pitch like `C4.`, strip trailing `.`/`_`/`=` first.
    let mut div_mul = 1.0_f64;
    let mut dots = 0usize;
    loop {
        if let Some(stripped) = s.strip_suffix('_') {
            if !stripped.is_empty() {
                div_mul *= 0.5;
                s = stripped;
                continue;
            }
        }
        if let Some(stripped) = s.strip_suffix('=') {
            if !stripped.is_empty() {
                div_mul *= 0.25;
                s = stripped;
                continue;
            }
        }
        if let Some(stripped) = s.strip_suffix('.') {
            // Treat trailing '.' as rhythmic dot when preceded by `'`, `,`, `_`, `=`, scientific octave, or `0`/`R`
            let treat_as_dot = stripped.ends_with('\'')
                || stripped.ends_with('’')
                || stripped.ends_with(',')
                || div_mul < 1.0
                || try_parse_scientific_pitch(stripped).is_some()
                || matches!(stripped.to_ascii_lowercase().as_str(), "0" | "r" | "rest");
            if treat_as_dot && !stripped.is_empty() {
                dots += 1;
                s = stripped;
                continue;
            }
        }
        break;
    }

    let midi = parse_pitch_str_to_midi(s, key_base_midi).ok()?;
    let mut beats = div_mul;
    let mut add = beats * 0.5;
    for _ in 0..dots {
        beats += add;
        add *= 0.5;
    }

    Some(BarTokenItem::Note {
        midi,
        beats,
        slurred,
        inline_lyric,
    })
}

fn parse_bar_or_mml_dsl(
    cleaned_lines: &[String],
    default_bpm: Option<f64>,
    default_lang: Option<&str>,
) -> Result<VocalScore, String> {
    let mut bpm = default_bpm.unwrap_or(92.0);
    let mut lang = default_lang
        .and_then(normalize_lang_directive)
        .unwrap_or_else(|| "auto".to_string());
    let mut voice: Option<PhoneticsVoice> = None;
    let mut style = SingingStyle::Pop;
    let mut tone_mode = MandarinSingingToneMode::Neutral;
    let mut f1_tracking = true;
    let mut auto_dynamics: Option<bool> = None;
    let mut transpose_semitones = 0.0;
    let mut key_base_midi = 60.0;
    let mut beat_unit_den = 4.0;
    let mut mml_mode = false;
    let mut mml_octave = 4i32;
    let mut mml_default_len = 4.0_f64;

    let lyric_prefixes = [
        "歌词:", "歌词：", "歌詞:", "歌詞：", "词:", "词：", "詞:", "詞：", "lyrics:", "lyric:",
        "L:", "l:", "w:", "W:",
    ];

    let mut raw_items: Vec<BarTokenItem> = Vec::new();
    let mut collected_lyrics: Vec<String> = Vec::new();

    for line in cleaned_lines {
        let trimmed = line.trim();
        if let Some(prefix) = lyric_prefixes.iter().find(|&&p| trimmed.starts_with(p)) {
            let body = trimmed[prefix.len()..].trim();
            collected_lyrics.extend(split_lyric_line(body));
            continue;
        }

        // Check if an unlabeled line is purely non-musical lyrics (e.g. Chinese/Kana characters after score bars)
        if !raw_items.is_empty()
            && !trimmed.contains('|')
            && !trimmed.starts_with('@')
            && trimmed
                .chars()
                .any(|c| ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c))
            && !trimmed.chars().any(|c| ('1'..='7').contains(&c))
        {
            collected_lyrics.extend(split_lyric_line(trimmed));
            continue;
        }

        // Expand `|` into standalone tokens so `|3` or `5|` works cleanly
        let spaced = trimmed.replace('|', " | ");
        let line_tokens: Vec<&str> = spaced.split_whitespace().collect();
        let mut idx = 0usize;
        while idx < line_tokens.len() {
            let tok = line_tokens[idx];
            if tok == "|" {
                idx += 1;
                continue;
            }
            if tok.starts_with('@') {
                let dir = tok[1..].to_ascii_lowercase();
                let val = line_tokens.get(idx + 1).copied().unwrap_or("");
                match dir.as_str() {
                    "bpm" if !val.is_empty() => {
                        if let Ok(n) = val.parse::<f64>() {
                            if n.is_finite() && n > 20.0 && n <= 320.0 {
                                bpm = n;
                            }
                        }
                        idx += 2;
                        continue;
                    }
                    "lang" if !val.is_empty() => {
                        if let Some(norm) = normalize_lang_directive(val) {
                            lang = norm;
                        }
                        idx += 2;
                        continue;
                    }
                    "voice" if !val.is_empty() => {
                        if let Ok(v) = val.parse::<PhoneticsVoice>() {
                            voice = Some(v);
                        }
                        idx += 2;
                        continue;
                    }
                    "style" if !val.is_empty() => {
                        if let Ok(st) = val.parse::<SingingStyle>() {
                            style = st;
                        }
                        idx += 2;
                        continue;
                    }
                    "tone" | "tonemode" if !val.is_empty() => {
                        if let Ok(tm) = val.parse::<MandarinSingingToneMode>() {
                            tone_mode = tm;
                        }
                        idx += 2;
                        continue;
                    }
                    "key" if !val.is_empty() => {
                        if let Some(km) = parse_key_signature_midi(val) {
                            key_base_midi = km;
                        }
                        idx += 2;
                        continue;
                    }
                    "transpose" | "transposesemitones" if !val.is_empty() => {
                        if let Ok(tr) = val.parse::<f64>() {
                            if tr.is_finite() {
                                transpose_semitones = tr;
                            }
                        }
                        idx += 2;
                        continue;
                    }
                    "autodynamics" | "auto-dynamics" | "autodyn" if !val.is_empty() => {
                        let vlow = val.to_ascii_lowercase();
                        auto_dynamics = Some(!matches!(vlow.as_str(), "false" | "off" | "0" | "no"));
                        idx += 2;
                        continue;
                    }
                    "f1track" | "f1tracking" if !val.is_empty() => {
                        let vlow = val.to_ascii_lowercase();
                        f1_tracking = !matches!(vlow.as_str(), "false" | "off" | "0");
                        idx += 2;
                        continue;
                    }
                    _ => {
                        idx += 1;
                        continue;
                    }
                }
            }

            if let Some(key_rhs) = tok.strip_prefix("1=") {
                if let Some(km) = parse_key_signature_midi(key_rhs) {
                    key_base_midi = km;
                }
                idx += 1;
                continue;
            }

            if is_time_sig_token(tok) && raw_items.is_empty() {
                if let Some((_, den_s)) = tok.split_once('/') {
                    if let Ok(den) = den_s.parse::<f64>() {
                        beat_unit_den = den;
                    }
                }
                idx += 1;
                continue;
            }

            let low = tok.to_ascii_lowercase();
            if let Some(num_part) = low.strip_suffix("bpm") {
                if let Ok(n) = num_part.parse::<f64>() {
                    if n.is_finite() && (20.0..=320.0).contains(&n) {
                        bpm = n;
                        idx += 1;
                        continue;
                    }
                }
            }

            if (low.starts_with('t')
                && low.len() >= 3
                && low[1..].parse::<u32>().map_or(false, |v| (24..=320).contains(&v)))
                || (low.starts_with('o') && low.len() == 2 && low.as_bytes()[1].is_ascii_digit())
                || (low.starts_with('l')
                    && low[1..].parse::<u32>().map_or(false, |v| matches!(v, 1 | 2 | 4 | 8 | 16 | 32)))
            {
                mml_mode = true;
            }

            if mml_mode {
                if let Some(mml_res) = try_parse_mml_token(
                    tok,
                    &mut mml_octave,
                    &mut mml_default_len,
                    &mut bpm,
                    beat_unit_den,
                ) {
                    if let Some(item) = mml_res {
                        raw_items.push(item);
                    }
                    idx += 1;
                    continue;
                }
            }

            if let Some(item) = try_parse_bare_jianpu_or_sci_note(tok, key_base_midi) {
                raw_items.push(item);
                idx += 1;
                continue;
            }

            if let Some(mml_res) = try_parse_mml_token(
                tok,
                &mut mml_octave,
                &mut mml_default_len,
                &mut bpm,
                beat_unit_den,
            ) {
                mml_mode = true;
                if let Some(item) = mml_res {
                    raw_items.push(item);
                }
                idx += 1;
                continue;
            }

            return Err(format!("Unable to parse token \"{tok}\" in singing DSL"));
        }
    }

    // Decide whether standalone `-` items extend the preceding note's beats or act as melisma notes
    let non_dash_pitched_count = raw_items
        .iter()
        .filter(|it| matches!(it, BarTokenItem::Note { midi: Some(_), .. }))
        .count();
    let lyrics_have_explicit_dash = collected_lyrics.iter().any(|l| l == "-");
    let merge_dashes = !lyrics_have_explicit_dash
        && (collected_lyrics.is_empty() || collected_lyrics.len() <= non_dash_pitched_count);

    let mut notes: Vec<SingingNote> = Vec::new();
    let mut lyric_cursor = 0usize;
    let mut prev_slurred_to_cur = false;

    for item in raw_items {
        match item {
            BarTokenItem::DashSustain { beats } => {
                if merge_dashes {
                    if let Some(last) = notes.last_mut() {
                        last.beats = Some(last.beats.unwrap_or(1.0) + beats);
                    }
                } else if let Some(last_midi) = notes.iter().rev().find_map(|n| match n.pitch {
                    NotePitchInput::Number(m) => Some(m),
                    _ => None,
                }) {
                    let lyr = if lyric_cursor < collected_lyrics.len() {
                        let s = collected_lyrics[lyric_cursor].clone();
                        lyric_cursor += 1;
                        s
                    } else {
                        "-".to_string()
                    };
                    notes.push(SingingNote {
                        pitch: NotePitchInput::Number(last_midi),
                        beats: Some(beats),
                        lyric: Some(lyr),
                        legato: Some(true),
                        ..SingingNote::default()
                    });
                }
            }
            BarTokenItem::Note {
                midi,
                beats,
                slurred,
                inline_lyric,
            } => {
                if let Some(m) = midi {
                    let mut portamento = false;
                    let lyric = if let Some(inl) = inline_lyric {
                        inl
                    } else if prev_slurred_to_cur
                        && (lyric_cursor >= collected_lyrics.len()
                            || collected_lyrics[lyric_cursor] != "-")
                        && collected_lyrics.len() < non_dash_pitched_count
                    {
                        portamento = true;
                        "-".to_string()
                    } else if lyric_cursor < collected_lyrics.len() {
                        let s = collected_lyrics[lyric_cursor].clone();
                        lyric_cursor += 1;
                        s
                    } else {
                        "a".to_string()
                    };
                    if prev_slurred_to_cur {
                        portamento = true;
                    }
                    notes.push(SingingNote {
                        pitch: NotePitchInput::Number(m),
                        beats: Some(beats),
                        lyric: Some(lyric),
                        portamento: Some(portamento),
                        ..SingingNote::default()
                    });
                    prev_slurred_to_cur = slurred;
                } else {
                    let inline_br = inline_lyric
                        .as_deref()
                        .map_or(false, is_breath_lyric);
                    notes.push(SingingNote {
                        pitch: NotePitchInput::None,
                        beats: Some(beats),
                        lyric: Some(String::new()),
                        breath: Some(inline_br),
                        ..SingingNote::default()
                    });
                    prev_slurred_to_cur = false;
                }
            }
        }
    }

    Ok(VocalScore {
        bpm: Some(bpm),
        lang: Some(lang),
        voice,
        style: Some(style),
        tone_mode: Some(tone_mode),
        f1_tracking: Some(f1_tracking),
        auto_dynamics,
        transpose_semitones: Some(transpose_semitones),
        notes,
        ..VocalScore::default()
    })
}

/// Parse a human-readable singing DSL string (Slash-DSL, Jianpu bar-score with lyrics, or MML)
/// into a structured `VocalScore`.
pub fn parse_singing_dsl(
    dsl: &str,
    default_bpm: Option<f64>,
    default_lang: Option<&str>,
) -> Result<VocalScore, String> {
    let cleaned_lines: Vec<String> = dsl
        .lines()
        .map(|line| strip_dsl_line_comment(line).trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();

    if cleaned_lines.is_empty() {
        return Ok(VocalScore {
            bpm: Some(default_bpm.unwrap_or(92.0)),
            lang: Some(
                default_lang
                    .and_then(normalize_lang_directive)
                    .unwrap_or_else(|| "auto".to_string()),
            ),
            style: Some(SingingStyle::Pop),
            tone_mode: Some(MandarinSingingToneMode::Neutral),
            f1_tracking: Some(true),
            transpose_semitones: Some(0.0),
            notes: Vec::new(),
            ..VocalScore::default()
        });
    }

    if looks_like_bar_or_mml_dsl(&cleaned_lines) {
        return parse_bar_or_mml_dsl(&cleaned_lines, default_bpm, default_lang);
    }

    let mut bpm = default_bpm.unwrap_or(92.0);
    let mut lang = default_lang
        .and_then(normalize_lang_directive)
        .unwrap_or_else(|| "auto".to_string());
    let mut voice: Option<PhoneticsVoice> = None;
    let mut style = SingingStyle::Pop;
    let mut tone_mode = MandarinSingingToneMode::Neutral;
    let mut f1_tracking = true;
    let mut auto_dynamics: Option<bool> = None;
    let mut transpose_semitones = 0.0;
    let mut key_base_midi = 60.0;
    let mut lead_silence_sec: Option<f64> = None;
    let mut tail_silence_sec: Option<f64> = None;

    let mut tokens: Vec<&str> = Vec::new();
    for line in &cleaned_lines {
        tokens.extend(line.split_whitespace());
    }

    let mut notes: Vec<SingingNote> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        if tok == "|" {
            i += 1;
            continue;
        }

        if let Some(directive_raw) = tok.strip_prefix('@') {
            let directive = directive_raw.to_ascii_lowercase();
            let val = tokens.get(i + 1).copied().unwrap_or("");
            match directive.as_str() {
                "bpm" if !val.is_empty() => {
                    if let Ok(n) = val.parse::<f64>() {
                        if n.is_finite() && n > 20.0 && n <= 320.0 {
                            bpm = n;
                        }
                    }
                    i += 2;
                    continue;
                }
                "lang" if !val.is_empty() => {
                    if let Some(norm) = normalize_lang_directive(val) {
                        lang = norm;
                    }
                    i += 2;
                    continue;
                }
                "voice" if !val.is_empty() => {
                    if let Ok(v) = val.parse::<PhoneticsVoice>() {
                        voice = Some(v);
                    }
                    i += 2;
                    continue;
                }
                "style" if !val.is_empty() => {
                    if let Ok(st) = val.parse::<SingingStyle>() {
                        style = st;
                    }
                    i += 2;
                    continue;
                }
                "tone" | "tonemode" if !val.is_empty() => {
                    if let Ok(tm) = val.parse::<MandarinSingingToneMode>() {
                        tone_mode = tm;
                    }
                    i += 2;
                    continue;
                }
                "key" if !val.is_empty() => {
                    if let Some(km) = parse_key_signature_midi(val) {
                        key_base_midi = km;
                    }
                    i += 2;
                    continue;
                }
                "transpose" | "transposesemitones" if !val.is_empty() => {
                    if let Ok(tr) = val.parse::<f64>() {
                        if tr.is_finite() {
                            transpose_semitones = tr;
                        }
                    }
                    i += 2;
                    continue;
                }
                "f1track" | "f1tracking" => {
                    let vlow = val.to_ascii_lowercase();
                    f1_tracking = !matches!(vlow.as_str(), "false" | "off" | "0");
                    i += 2;
                    continue;
                }
                "autodynamics" | "auto-dynamics" | "autodyn" if !val.is_empty() => {
                    let vlow = val.to_ascii_lowercase();
                    auto_dynamics = Some(!matches!(vlow.as_str(), "false" | "off" | "0" | "no"));
                    i += 2;
                    continue;
                }
                "leadsilence" | "lead-silence" | "leadsilencesec" if !val.is_empty() => {
                    if let Ok(ls) = val.parse::<f64>() {
                        if ls.is_finite() && (0.0..=10.0).contains(&ls) {
                            lead_silence_sec = Some(ls);
                        }
                    }
                    i += 2;
                    continue;
                }
                "tailsilence" | "tail-silence" | "tailsilencesec" if !val.is_empty() => {
                    if let Ok(ts) = val.parse::<f64>() {
                        if ts.is_finite() && (0.0..=10.0).contains(&ts) {
                            tail_silence_sec = Some(ts);
                        }
                    }
                    i += 2;
                    continue;
                }
                _ => {
                    i += 1;
                    continue;
                }
            }
        }

        if let Some(slash_idx) = tok.find('/') {
            if slash_idx > 0 && !tok.starts_with('/') {
                let raw_pitch_part = &tok[..slash_idx];
                let rest_part = &tok[slash_idx + 1..];
                let parsed_rest = parse_slash_rest_part(rest_part)
                    .ok_or_else(|| format!("Invalid note duration token \"{tok}\" in singing DSL"))?;
                if !parsed_rest.beats.is_finite() || parsed_rest.beats <= 0.0 {
                    return Err(format!("Invalid beat duration in \"{tok}\""));
                }

                let mut inline_lyric: Option<String> = parsed_rest.inline_lyric.map(|s| s.to_string());
                if inline_lyric.is_none() && i + 1 < tokens.len() {
                    let peek = tokens[i + 1];
                    if !peek.starts_with('@') && peek != "|" && !is_note_duration_token(peek) {
                        let mut acc_lyr = peek.to_string();
                        i += 1;
                        if acc_lyr.starts_with('[') && !acc_lyr.contains(']') {
                            while i + 1 < tokens.len() {
                                let nxt_tok = tokens[i + 1];
                                if nxt_tok.starts_with('@')
                                    || nxt_tok == "|"
                                    || is_note_duration_token(nxt_tok)
                                {
                                    break;
                                }
                                acc_lyr.push(' ');
                                acc_lyr.push_str(nxt_tok);
                                i += 1;
                                if nxt_tok.contains(']') {
                                    break;
                                }
                            }
                        }
                        inline_lyric = Some(acc_lyr);
                    }
                }

                let midi = parse_pitch_str_to_midi(raw_pitch_part, key_base_midi)?;
                let mut portamento = parsed_rest.mod_flags.contains('~');
                let has_caret_flag = parsed_rest.mod_flags.contains('^');
                let mut ornament = if parsed_rest.mod_flags.contains('*') {
                    Some(true)
                } else if parsed_rest.mod_flags.contains('!') {
                    Some(false)
                } else {
                    None
                };
                let mut sigh = if midi.is_some() && has_caret_flag {
                    Some(true)
                } else {
                    None
                };
                let mut breath = midi.is_none() && has_caret_flag;
                let mut legato_attr: Option<bool> = None;
                let mut dynamics_attr: Option<f64> = None;

                if let Some(bracket_raw) = parsed_rest.bracket_raw {
                    let attrs = parse_bracket_note_attrs(bracket_raw);
                    if let Some(p) = attrs.portamento {
                        portamento = p;
                    }
                    if attrs.ornament.is_some() {
                        ornament = attrs.ornament;
                    }
                    if attrs.sigh.is_some() {
                        sigh = attrs.sigh;
                    }
                    legato_attr = attrs.legato;
                    dynamics_attr = attrs.dynamics;
                }

                let mut lyric = inline_lyric.unwrap_or_default().trim().to_string();
                if !lyric.starts_with('/') && !lyric.starts_with('[') {
                    while lyric.chars().count() > 1 {
                        if lyric.ends_with('~') {
                            portamento = true;
                            lyric.pop();
                        } else if lyric.ends_with('*') {
                            ornament = Some(true);
                            lyric.pop();
                        } else if lyric.ends_with('^') {
                            if midi.is_none() {
                                breath = true;
                            } else {
                                sigh = Some(true);
                            }
                            lyric.pop();
                        } else {
                            break;
                        }
                    }
                }

                if let Some(m) = midi {
                    notes.push(SingingNote {
                        pitch: NotePitchInput::Number(m),
                        beats: Some(parsed_rest.beats),
                        lyric: Some(if lyric.is_empty() {
                            "a".to_string()
                        } else {
                            lyric
                        }),
                        portamento: Some(portamento),
                        ornament,
                        sigh,
                        legato: legato_attr,
                        dynamics: dynamics_attr,
                        ..SingingNote::default()
                    });
                } else {
                    if is_breath_lyric(&lyric) {
                        breath = true;
                    }
                    notes.push(SingingNote {
                        pitch: NotePitchInput::None,
                        beats: Some(parsed_rest.beats),
                        lyric: Some(String::new()),
                        breath: Some(breath),
                        ..SingingNote::default()
                    });
                }

                i += 1;
                continue;
            }
        }

        i += 1;
    }

    Ok(VocalScore {
        bpm: Some(bpm),
        lang: Some(lang),
        voice,
        style: Some(style),
        tone_mode: Some(tone_mode),
        f1_tracking: Some(f1_tracking),
        auto_dynamics,
        transpose_semitones: Some(transpose_semitones),
        lead_silence_sec,
        tail_silence_sec,
        notes,
        ..VocalScore::default()
    })
}
