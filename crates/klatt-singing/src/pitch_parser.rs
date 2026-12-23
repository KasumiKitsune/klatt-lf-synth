//! Scientific Pitch, MIDI, Hz, Slash-DSL & Jianpu / MML Bar-Score Parser (`pitch_parser`).
//!
//! 1:1 port of `klatt-lf-synth/src/singing/pitchParser.ts` extended with full Jianpu bar-score
//! (`1=C 4/4 92bpm | 3 3 5 6 | 1' 1' 6 5 |` + lyric-line binding) and MML (`t120 o4 l4 c d e8 f8 g2 r4`) support.

use klatt_types::PhoneticsVoice;

use crate::types::{
    MandarinSingingToneMode, NotePitchInput, PitchOrnament, SingingLanguage, SingingNote,
    SingingStyle, TempoCurve, TempoEvent, VocalScore,
};

const JIANPU_DEGREE_SEMITONES: [f64; 8] = [0.0, 0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0];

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
    let mut acc_count = 0usize;
    while let Some(&next_ch) = chars.peek() {
        if next_ch == '#' || next_ch == '♯' {
            if acc_count >= 2 {
                break;
            }
            acc_offset += 1.0;
            acc_count += 1;
            chars.next();
        } else if next_ch == 'b' || next_ch == '♭' {
            if acc_count >= 2 {
                break;
            }
            acc_offset -= 1.0;
            acc_count += 1;
            chars.next();
        } else if (next_ch == 'x' || next_ch == '𝄪') && acc_count == 0 {
            acc_offset += 2.0;
            acc_count = 2;
            chars.next();
        } else if next_ch == '𝄫' && acc_count == 0 {
            acc_offset -= 2.0;
            acc_count = 2;
            chars.next();
        } else if next_ch == '♮' && acc_count == 0 {
            acc_count = 1;
            chars.next();
        } else {
            break;
        }
    }

    let rest: String = chars.collect();
    if rest.is_empty() {
        return None;
    }
    // 1- or 2-digit (optionally negative) octave like -1 .. 10
    let valid_oct = if let Some(after_minus) = rest.strip_prefix('-') {
        (1..=2).contains(&after_minus.len()) && after_minus.chars().all(|c| c.is_ascii_digit())
    } else {
        (1..=2).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_digit())
    };
    if !valid_oct {
        return None;
    }
    let oct: i32 = rest.parse().ok()?;
    if !(-1..=10).contains(&oct) {
        return None;
    }
    let midi = ((oct + 1) * 12) as f64 + base + acc_offset;
    if (0.0..=132.0).contains(&midi) {
        Some(midi)
    } else {
        None
    }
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
                let next_is_musical_sharp = if i + 1 < bytes.len() {
                    let nxt = bytes[i + 1];
                    (b'1'..=b'7').contains(&nxt)
                        || (matches!(nxt.to_ascii_uppercase(), b'A'..=b'G')
                            && (i + 2 == bytes.len()
                                || (bytes[i + 2] as char).is_whitespace()
                                || matches!(bytes[i + 2], b'0'..=b'9' | b'-' | b'/' | b'm' | b'M')))
                } else {
                    false
                };
                if !next_is_musical_sharp {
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
    lang: Option<SingingLanguage>,
    register: Option<String>,
    breathiness: Option<f64>,
    tension: Option<f64>,
    growl: Option<f64>,
    ornaments: Vec<PitchOrnament>,
    pitch_bend_cents: Option<f64>,
}

fn parse_named_pitch_ornament(name: &str) -> Option<PitchOrnament> {
    match name {
        "shakuri" => Some(PitchOrnament::Shakuri {
            depth_cents: None,
            dur_ms: None,
        }),
        "scoop" => Some(PitchOrnament::Scoop {
            depth_cents: None,
            dur_ms: None,
        }),
        "kobushi" => Some(PitchOrnament::Kobushi {
            depth_cents: None,
            dur_ms: None,
            cycles: None,
        }),
        "falloff" | "fall-off" | "fall" => Some(PitchOrnament::FallOff {
            depth_cents: None,
            dur_ms: None,
        }),
        "doit" => Some(PitchOrnament::Doit {
            depth_cents: None,
            dur_ms: None,
        }),
        _ => None,
    }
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
            "ornament" | "orn" => {
                if let Some(named) = parse_named_pitch_ornament(&val) {
                    out.ornaments.push(named);
                } else {
                    out.ornament = Some(bool_val);
                }
            }
            "shakuri" | "scoop" | "kobushi" | "falloff" | "fall-off" | "doit" => {
                if let Some(named) = parse_named_pitch_ornament(key.as_str()) {
                    out.ornaments.push(named);
                }
            }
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
            "bend" | "pitchbend" | "pitch-bend" if !val.is_empty() => {
                let clean = val.trim_end_matches(['c', 'C']);
                if let Ok(n) = clean.parse::<f64>() {
                    if n.is_finite() {
                        out.pitch_bend_cents = Some(clamp(n, -2400.0, 2400.0));
                    }
                }
            }
            "lang" if !val.is_empty() => {
                out.lang = SingingLanguage::parse_alias(&val);
            }
            "reg" | "register" if !val.is_empty() => {
                out.register = Some(val);
            }
            "breathiness" | "breathy" if !val.is_empty() => {
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() {
                        out.breathiness = Some(clamp(n, 0.0, 1.0));
                    }
                }
            }
            "tension" if !val.is_empty() => {
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() {
                        out.tension = Some(clamp(n, -1.0, 1.0));
                    }
                }
            }
            "growl" | "fry" if !val.is_empty() => {
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() {
                        out.growl = Some(clamp(n, 0.0, 1.0));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Extract optional leading grace-note prefix `(F4)` and/or trailing microtonal cent bend
/// (`E4-30c`, `E4+25c`) from a raw pitch token.
fn extract_pitch_ornaments(
    raw_pitch: &str,
    key_base_midi: f64,
) -> Result<(&str, Vec<PitchOrnament>), String> {
    let mut s = raw_pitch.trim();
    let mut ornaments: Vec<PitchOrnament> = Vec::new();

    if let Some(after_open) = s.strip_prefix('(') {
        if let Some(close_idx) = after_open.find(')') {
            let grace_raw = after_open[..close_idx].trim();
            let rest = after_open[close_idx + 1..].trim();
            if !grace_raw.is_empty() && !rest.is_empty() {
                if let Some(grace_midi) = parse_pitch_str_to_midi(grace_raw, key_base_midi)? {
                    ornaments.push(PitchOrnament::GraceNote {
                        midi: grace_midi,
                        dur_ms: None,
                    });
                    s = rest;
                }
            }
        }
    }

    if s.len() >= 4 && (s.ends_with('c') || s.ends_with('C')) {
        let without_c = &s[..s.len() - 1];
        if let Some(sign_idx) = without_c.rfind(['+', '-']) {
            if sign_idx > 0 {
                let head = &without_c[..sign_idx];
                let num_part = &without_c[sign_idx..];
                if let Ok(cents) = num_part.parse::<f64>() {
                    if cents.is_finite() && parse_pitch_str_to_midi(head, key_base_midi).is_ok() {
                        ornaments.push(PitchOrnament::BlueNoteBend {
                            cents: clamp(cents, -600.0, 600.0),
                            dur_ms: None,
                        });
                        s = head;
                    }
                }
            }
        }
    }

    Ok((s, ornaments))
}

/// Parse `@rit 120->80 /4` or `@accel 90->130 /4` (also accepts `120->80/4` or `→`).
/// Returns `(start_bpm, end_bpm, span_beats, tokens_consumed)`.
fn parse_tempo_ramp_directive(tokens: &[&str], idx: usize) -> Option<(f64, f64, f64, usize)> {
    let range_tok = *tokens.get(idx + 1)?;
    let (range_part, attached_span) = if let Some((l, r)) = range_tok.split_once('/') {
        (l, Some(r))
    } else {
        (range_tok, None)
    };
    let (start_s, end_s) = range_part
        .split_once("->")
        .or_else(|| range_part.split_once('→'))?;
    let start_bpm: f64 = start_s.trim().parse().ok()?;
    let end_bpm: f64 = end_s.trim().parse().ok()?;
    if !start_bpm.is_finite()
        || !end_bpm.is_finite()
        || !(20.0..=360.0).contains(&start_bpm)
        || !(20.0..=360.0).contains(&end_bpm)
    {
        return None;
    }

    if let Some(sp_str) = attached_span {
        let span: f64 = sp_str.trim().parse().ok()?;
        if span.is_finite() && span > 0.0 {
            return Some((start_bpm, end_bpm, span, 2));
        }
    }
    if let Some(&next_tok) = tokens.get(idx + 2) {
        if let Some(sp_str) = next_tok.strip_prefix('/') {
            if let Ok(span) = sp_str.trim().parse::<f64>() {
                if span.is_finite() && span > 0.0 {
                    return Some((start_bpm, end_bpm, span, 3));
                }
            }
        }
    }
    Some((start_bpm, end_bpm, 4.0, 2))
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
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Strip minor/major mode suffixes (`Am`, `F#m`, `Bbm`, `Cmin`, `Amaj`, `Dminor`, `Dmajor`)
    for suf in ["minor", "major", "min", "maj", "m", "M"] {
        if let Some(stripped) = s.strip_suffix(suf) {
            if !stripped.is_empty() {
                s = stripped;
                break;
            }
        }
    }
    if let Ok(Some(m)) = parse_pitch_str_to_midi(s, 60.0) {
        return Some(m);
    }
    // Support Jianpu key header like "C", "b", "Eb", "#F", "#F3", "F#", "Bb", "bE", "bE5"
    let mut chars = s.chars().peekable();
    let c0 = chars.next()?;
    let has_prefix_acc = matches!(c0, '#' | '♯' | 'b' | '♭')
        && chars
            .peek()
            .is_some_and(|&nxt| note_class_semitone(nxt).is_some());
    if has_prefix_acc {
        let letter = chars.next()?;
        let oct_rest: String = chars.collect();
        let candidate = if oct_rest.is_empty() {
            format!("{letter}{c0}4")
        } else {
            format!("{letter}{c0}{oct_rest}")
        };
        return try_parse_scientific_pitch(&candidate);
    }
    if note_class_semitone(c0).is_some() {
        let rest: String = chars.collect();
        if rest.is_empty()
            || matches!(
                rest.as_str(),
                "#" | "♯" | "##" | "♯♯" | "b" | "♭" | "bb" | "♭♭" | "♮"
            )
        {
            let candidate = format!("{c0}{rest}4");
            return try_parse_scientific_pitch(&candidate);
        }
        return try_parse_scientific_pitch(s);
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

/// Tokenize a Slash-DSL line by splitting on whitespace and expanding `|` barlines
/// into standalone `"|"` tokens, while keeping bracketed `[...]` and standalone IPA
/// `/.../` spans intact (even when they contain spaces or internal `|`).
fn tokenize_slash_dsl_line(line: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];
        if ch.is_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        if ch == '|' {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push("|".to_string());
            i += 1;
            continue;
        }
        // Bracketed `[...]` span (either standalone lyric `[a | b]` or attached `C4/1[dyn=0.8]`)
        if ch == '[' {
            if let Some(close_rel) = chars[i + 1..].iter().position(|&c| c == ']') {
                let end = i + 1 + close_rel;
                for &c in &chars[i..=end] {
                    cur.push(c);
                }
                i = end + 1;
                continue;
            }
        }
        // Standalone IPA `/.../` span at token start (do not confuse with `/4` tempo ramp spans
        // or interior `/` in note tokens like `C4/1`).
        if ch == '/' && cur.is_empty() {
            if let Some(&next_ch) = chars.get(i + 1) {
                if !next_ch.is_ascii_digit()
                    && !next_ch.is_whitespace()
                    && next_ch != '|'
                    && next_ch != '/'
                {
                    let mut close_idx: Option<usize> = None;
                    for j in (i + 2)..len {
                        if chars[j] == '/' {
                            let after_ok = chars
                                .get(j + 1)
                                .is_none_or(|&nxt| nxt.is_whitespace() || nxt == '|');
                            if after_ok {
                                close_idx = Some(j);
                                break;
                            }
                        }
                    }
                    if let Some(end) = close_idx {
                        for &c in &chars[i..=end] {
                            cur.push(c);
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        cur.push(ch);
        i += 1;
    }

    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

struct DslDirectiveState {
    bpm: f64,
    initial_bpm: Option<f64>,
    cur_beat_pos: f64,
    tempo_events: Vec<TempoEvent>,
    lang: String,
    voice: Option<PhoneticsVoice>,
    style: SingingStyle,
    tone_mode: MandarinSingingToneMode,
    f1_tracking: bool,
    auto_dynamics: Option<bool>,
    transpose_semitones: f64,
    key_base_midi: f64,
    lead_silence_sec: Option<f64>,
    tail_silence_sec: Option<f64>,
}

impl DslDirectiveState {
    fn new(default_bpm: Option<f64>, default_lang: Option<&str>) -> Self {
        Self {
            bpm: default_bpm.unwrap_or(92.0),
            initial_bpm: None,
            cur_beat_pos: 0.0,
            tempo_events: Vec::new(),
            lang: default_lang
                .and_then(normalize_lang_directive)
                .unwrap_or_else(|| "auto".to_string()),
            voice: None,
            style: SingingStyle::Pop,
            tone_mode: MandarinSingingToneMode::Neutral,
            f1_tracking: true,
            auto_dynamics: None,
            transpose_semitones: 0.0,
            key_base_midi: 60.0,
            lead_silence_sec: None,
            tail_silence_sec: None,
        }
    }

    /// Parse and apply an `@` directive starting at `tokens[idx]`.
    /// Returns `Ok(tokens_consumed)` on success, or a descriptive `Err` for unknown directives
    /// or missing/invalid directive arguments.
    fn apply_at_directive(&mut self, tokens: &[&str], idx: usize) -> Result<usize, String> {
        let tok = tokens[idx];
        let directive_raw = tok.strip_prefix('@').unwrap_or(tok);
        let directive = directive_raw.to_ascii_lowercase();

        let next_val = || -> Result<&str, String> {
            match tokens.get(idx + 1).copied() {
                Some(v) if !v.is_empty() && v != "|" && !v.starts_with('@') => Ok(v),
                _ => Err(format!(
                    "Missing value for singing DSL directive \"@{directive_raw}\""
                )),
            }
        };

        match directive.as_str() {
            "bpm" => {
                let val = next_val()?;
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() && n > 20.0 && n <= 320.0 {
                        if self.cur_beat_pos > 1e-9 && (n - self.bpm).abs() > 1e-6 {
                            self.tempo_events.push(TempoEvent {
                                beat: self.cur_beat_pos,
                                bpm: n,
                                curve: TempoCurve::Step,
                            });
                        }
                        self.bpm = n;
                    }
                }
                Ok(2)
            }
            "rit" | "ritardando" | "accel" | "accelerando" => {
                let Some((start_b, end_b, span_b, consumed)) =
                    parse_tempo_ramp_directive(tokens, idx)
                else {
                    return Err(format!(
                        "Invalid or missing tempo ramp value for singing DSL directive \"@{directive_raw}\""
                    ));
                };
                if self.initial_bpm.is_none() && self.cur_beat_pos <= 1e-9 {
                    self.initial_bpm = Some(start_b);
                }
                self.tempo_events.push(TempoEvent {
                    beat: self.cur_beat_pos,
                    bpm: start_b,
                    curve: TempoCurve::Linear,
                });
                self.tempo_events.push(TempoEvent {
                    beat: self.cur_beat_pos + span_b,
                    bpm: end_b,
                    curve: TempoCurve::Step,
                });
                self.bpm = end_b;
                Ok(consumed)
            }
            "lang" => {
                let val = next_val()?;
                if let Some(norm) = normalize_lang_directive(val) {
                    self.lang = norm;
                }
                Ok(2)
            }
            "voice" => {
                let val = next_val()?;
                if let Ok(v) = val.parse::<PhoneticsVoice>() {
                    self.voice = Some(v);
                }
                Ok(2)
            }
            "style" => {
                let val = next_val()?;
                if let Ok(st) = val.parse::<SingingStyle>() {
                    self.style = st;
                }
                Ok(2)
            }
            "tone" | "tonemode" => {
                let val = next_val()?;
                if let Ok(tm) = val.parse::<MandarinSingingToneMode>() {
                    self.tone_mode = tm;
                }
                Ok(2)
            }
            "key" => {
                let val = next_val()?;
                if let Some(km) = parse_key_signature_midi(val) {
                    self.key_base_midi = km;
                }
                Ok(2)
            }
            "transpose" | "transposesemitones" => {
                let val = next_val()?;
                if let Ok(tr) = val.parse::<f64>() {
                    if tr.is_finite() {
                        self.transpose_semitones = tr;
                    }
                }
                Ok(2)
            }
            "f1track" | "f1tracking" => {
                let val = next_val()?;
                let vlow = val.to_ascii_lowercase();
                self.f1_tracking = !matches!(vlow.as_str(), "false" | "off" | "0");
                Ok(2)
            }
            "autodynamics" | "auto-dynamics" | "autodyn" => {
                let val = next_val()?;
                let vlow = val.to_ascii_lowercase();
                self.auto_dynamics = Some(!matches!(vlow.as_str(), "false" | "off" | "0" | "no"));
                Ok(2)
            }
            "leadsilence" | "lead-silence" | "leadsilencesec" => {
                let val = next_val()?;
                if let Ok(ls) = val.parse::<f64>() {
                    if ls.is_finite() && (0.0..=10.0).contains(&ls) {
                        self.lead_silence_sec = Some(ls);
                    }
                }
                Ok(2)
            }
            "tailsilence" | "tail-silence" | "tailsilencesec" => {
                let val = next_val()?;
                if let Ok(ts) = val.parse::<f64>() {
                    if ts.is_finite() && (0.0..=10.0).contains(&ts) {
                        self.tail_silence_sec = Some(ts);
                    }
                }
                Ok(2)
            }
            _ => Err(format!(
                "Unknown singing DSL directive \"@{directive_raw}\""
            )),
        }
    }

    fn into_vocal_score(self, notes: Vec<SingingNote>) -> VocalScore {
        let report_bpm = self.initial_bpm.unwrap_or(self.bpm);
        VocalScore {
            bpm: Some(report_bpm),
            lang: Some(self.lang),
            voice: self.voice,
            style: Some(self.style),
            tone_mode: Some(self.tone_mode),
            f1_tracking: Some(self.f1_tracking),
            auto_dynamics: self.auto_dynamics,
            transpose_semitones: Some(self.transpose_semitones),
            lead_silence_sec: self.lead_silence_sec,
            tail_silence_sec: self.tail_silence_sec,
            tempo_map: if self.tempo_events.is_empty() {
                None
            } else {
                Some(self.tempo_events)
            },
            notes,
            ..VocalScore::default()
        }
    }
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
        "歌词:",
        "歌词：",
        "歌詞:",
        "歌詞：",
        "词:",
        "词：",
        "詞:",
        "詞：",
        "lyrics:",
        "lyric:",
        "L:",
        "l:",
        "w:",
        "W:",
    ];

    for line in cleaned_lines {
        let trimmed = line.trim();
        if lyric_prefixes.iter().any(|p| trimmed.starts_with(p)) {
            has_lyric_prefix = true;
            continue;
        }
        for tok_owned in tokenize_slash_dsl_line(trimmed) {
            let tok = tok_owned.as_str();
            if tok.starts_with('@') {
                has_at_directive = true;
            } else if tok == "|" {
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
                    && low[1..]
                        .parse::<u32>()
                        .is_ok_and(|v| (24..=320).contains(&v)))
                    || (low.starts_with('o')
                        && low.len() == 2
                        && low.as_bytes()[1].is_ascii_digit())
                    || (low.starts_with('l')
                        && low[1..]
                            .parse::<u32>()
                            .is_ok_and(|v| matches!(v, 1 | 2 | 4 | 8 | 16 | 32)))
                {
                    mml_header_hits += 1;
                }
            }
        }
    }

    if slash_note_count >= 2 {
        return false;
    }
    if has_key_eq || has_lyric_prefix || mml_header_hits >= 2 {
        return true;
    }
    if has_bpm_suffix || (has_pipe && slash_note_count == 0) {
        return true;
    }
    if has_at_directive {
        return false;
    }
    slash_note_count == 0
}

fn is_non_erhua_stem_hanzi(ch: char) -> bool {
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
            | '童'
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

fn is_er_word_follower_hanzi(ch: char) -> bool {
    matches!(
        ch,
        '童' | '子' | '女' | '歌' | '戏' | '科' | '媳' | '郎' | '孙' | '时' | '话' | '茶'
    )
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
        // CJK Hanzi character (optionally with trailing erhua 儿 or (pinyin) annotation)
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
            let mut s = ch.to_string();
            i += 1;
            if i < chars.len()
                && chars[i] == '儿'
                && !is_non_erhua_stem_hanzi(ch)
                && !chars
                    .get(i + 1)
                    .is_some_and(|&nxt| is_er_word_follower_hanzi(nxt))
            {
                s.push('儿');
                i += 1;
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
        // Kana character (+ optional small combining kana ゃゅょぁぃぅぇぉ)
        if ('\u{3040}'..='\u{30FF}').contains(&ch) {
            let mut s = ch.to_string();
            i += 1;
            while i < chars.len()
                && matches!(
                    chars[i],
                    'ゃ' | 'ゅ'
                        | 'ょ'
                        | 'ぁ'
                        | 'ぃ'
                        | 'ぅ'
                        | 'ぇ'
                        | 'ぉ'
                        | 'ャ'
                        | 'ュ'
                        | 'ョ'
                        | 'ァ'
                        | 'ィ'
                        | 'ゥ'
                        | 'ェ'
                        | 'ォ'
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
                && !('\u{3040}'..='\u{30FF}').contains(&chars[i])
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
            // Check if any CJK or Kana chunk is >=3 full syllables/moras without parens (compact unspaced phrase)
            let has_compact_clause = ws_parts.iter().any(|p| {
                if p.contains('(') || p.contains('[') || p.starts_with('/') {
                    return false;
                }
                let hz_cnt = p
                    .chars()
                    .filter(|&c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
                    .count();
                let kana_mora_cnt = p
                    .chars()
                    .filter(|&c| {
                        ('\u{3040}'..='\u{30FF}').contains(&c)
                            && !matches!(
                                c,
                                'ゃ' | 'ゅ'
                                    | 'ょ'
                                    | 'ぁ'
                                    | 'ぃ'
                                    | 'ぅ'
                                    | 'ぇ'
                                    | 'ぉ'
                                    | 'ャ'
                                    | 'ュ'
                                    | 'ョ'
                                    | 'ァ'
                                    | 'ィ'
                                    | 'ゥ'
                                    | 'ェ'
                                    | 'ォ'
                                    | 'っ'
                                    | 'ッ'
                                    | 'ん'
                                    | 'ン'
                                    | 'ー'
                            )
                    })
                    .count();
                hz_cnt >= 3 || kana_mora_cnt >= 3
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
        dynamics: Option<f64>,
        ornaments: Vec<PitchOrnament>,
    },
    DashSustain {
        beats: f64,
    },
}

fn split_compact_mml_token(tok: &str) -> Option<Vec<String>> {
    let s = tok.trim();
    if s.len() <= 2 || !s.is_ascii() || s.contains(':') || s.contains('=') || s.contains('/') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i].to_ascii_lowercase();
        if b == b'>' || b == b'<' {
            parts.push((b as char).to_string());
            i += 1;
            continue;
        }
        if matches!(b, b't' | b'o' | b'l' | b'v') {
            let start = i;
            i += 1;
            let num_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == num_start {
                return None;
            }
            parts.push(s[start..i].to_string());
            continue;
        }
        if matches!(b, b'a'..=b'g' | b'r' | b'p') {
            let start = i;
            i += 1;
            if b != b'r' && b != b'p' && i < bytes.len() && matches!(bytes[i], b'#' | b'+' | b'-') {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            while i < bytes.len() && matches!(bytes[i], b'.' | b'&' | b'~') {
                i += 1;
            }
            parts.push(s[start..i].to_string());
            continue;
        }
        return None;
    }
    if parts.len() >= 2 {
        Some(parts)
    } else {
        None
    }
}

fn try_parse_mml_token(
    tok: &str,
    octave: &mut i32,
    default_len: &mut f64,
    bpm: &mut f64,
    mml_dynamics: &mut Option<f64>,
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
            if let Ok(v_num) = rest.parse::<f64>() {
                let norm = if v_num <= 15.0 {
                    0.22 + 0.78 * (v_num / 15.0)
                } else {
                    0.15 + 0.85 * (v_num.min(127.0) / 127.0)
                };
                *mml_dynamics = Some(clamp(norm, 0.12, 1.0));
            }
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
        dynamics: *mml_dynamics,
        ornaments: Vec::new(),
    }))
}

fn split_bare_note_inline_lyric(raw: &str) -> (&str, Option<String>) {
    // Prefer `:` delimiter unambiguously when present (e.g. `5=:la`, `5:la`)
    if let Some(colon_idx) = raw.find(':') {
        if colon_idx > 0 {
            return (&raw[..colon_idx], Some(raw[colon_idx + 1..].to_string()));
        }
    }
    // For `=`, distinguish Jianpu 16th-note suffix (`5=`, `1'=.`, `5_=~`) from inline lyric (`5=la`, `5==la`)
    let bytes = raw.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'=' && idx > 0 {
            let after = &raw[idx + 1..];
            if after.is_empty() {
                // Trailing `=` is always Jianpu 16th-note suffix
                return (raw, None);
            }
            let after_is_rhythm_only = after.chars().all(|c| matches!(c, '_' | '=' | '.' | '~'));
            if after_is_rhythm_only {
                continue;
            }
            // If followed by another `=` and then a lyric (`5==la`), keep first `=` as 16th-note suffix
            if let Some(after_second) = after.strip_prefix('=') {
                if !after_second.is_empty()
                    && !after_second
                        .chars()
                        .all(|c| matches!(c, '_' | '=' | '.' | '~'))
                {
                    return (&raw[..idx + 1], Some(after_second.to_string()));
                }
            }
            return (&raw[..idx], Some(after.to_string()));
        }
    }
    (raw, None)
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

    let (pitch_rhythm, inline_lyric) = split_bare_note_inline_lyric(raw);

    let mut s = pitch_rhythm;
    let mut slurred = false;
    while s.ends_with('~') {
        slurred = true;
        s = &s[..s.len() - 1];
    }

    // Extract rhythm suffixes on Jianpu / rest tokens: `_` (/2), `=` (/4), `.` (*1.5)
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
        if s.ends_with('.') {
            // In Jianpu bar scores, `,` denotes low octave while consecutive trailing `.`
            // denote rhythmic dots (e.g. `5.` = 1.5 beats, `5..` = 1.75 beats, `1'..`, `5,..`,
            // `5_..`, `5=..`, `C4..`, `0..`).
            let dot_count = s.bytes().rev().take_while(|&b| b == b'.').count();
            let stripped = &s[..s.len() - dot_count];
            let base_for_dot = stripped.trim_end_matches(['_', '=']);
            let treat_as_dot = !base_for_dot.is_empty()
                && (base_for_dot.ends_with('\'')
                    || base_for_dot.ends_with('’')
                    || base_for_dot.ends_with(',')
                    || div_mul < 1.0
                    || try_parse_scientific_pitch(base_for_dot).is_some()
                    || try_parse_jianpu_pitch(base_for_dot, key_base_midi).is_some()
                    || extract_pitch_ornaments(base_for_dot, key_base_midi)
                        .ok()
                        .is_some_and(|(p, _)| {
                            try_parse_scientific_pitch(p).is_some()
                                || try_parse_jianpu_pitch(p, key_base_midi).is_some()
                        })
                    || matches!(
                        base_for_dot.to_ascii_lowercase().as_str(),
                        "0" | "r" | "rest"
                    ));
            if treat_as_dot {
                dots += dot_count;
                s = stripped;
                continue;
            }
        }
        break;
    }

    let (clean_pitch, ornaments) = extract_pitch_ornaments(s, key_base_midi).ok()?;
    let midi = parse_pitch_str_to_midi(clean_pitch, key_base_midi).ok()?;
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
        dynamics: None,
        ornaments,
    })
}

fn parse_bar_or_mml_dsl(
    cleaned_lines: &[String],
    default_bpm: Option<f64>,
    default_lang: Option<&str>,
) -> Result<VocalScore, String> {
    let mut state = DslDirectiveState::new(default_bpm, default_lang);
    let mut beat_unit_den = 4.0;
    let mut mml_mode = false;
    let mut mml_octave = 4i32;
    let mut mml_default_len = 4.0_f64;
    let mut mml_dynamics: Option<f64> = None;

    let lyric_prefixes = [
        "歌词:",
        "歌词：",
        "歌詞:",
        "歌詞：",
        "词:",
        "词：",
        "詞:",
        "詞：",
        "lyrics:",
        "lyric:",
        "L:",
        "l:",
        "w:",
        "W:",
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
            && trimmed.chars().any(|c| {
                ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c)
            })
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
                let consumed = state.apply_at_directive(&line_tokens, idx)?;
                idx += consumed;
                continue;
            }

            if let Some(key_rhs) = tok.strip_prefix("1=") {
                if let Some(km) = parse_key_signature_midi(key_rhs) {
                    state.key_base_midi = km;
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
                        if state.cur_beat_pos > 1e-9 && (n - state.bpm).abs() > 1e-6 {
                            state.tempo_events.push(TempoEvent {
                                beat: state.cur_beat_pos,
                                bpm: n,
                                curve: TempoCurve::Step,
                            });
                        }
                        state.bpm = n;
                        idx += 1;
                        continue;
                    }
                }
            }

            if (low.starts_with('t')
                && low.len() >= 3
                && low[1..]
                    .parse::<u32>()
                    .is_ok_and(|v| (24..=320).contains(&v)))
                || (low.starts_with('o') && low.len() == 2 && low.as_bytes()[1].is_ascii_digit())
                || (low.starts_with('l')
                    && low[1..]
                        .parse::<u32>()
                        .is_ok_and(|v| matches!(v, 1 | 2 | 4 | 8 | 16 | 32)))
            {
                mml_mode = true;
            }

            if mml_mode {
                let prev_bpm = state.bpm;
                if let Some(mml_res) = try_parse_mml_token(
                    tok,
                    &mut mml_octave,
                    &mut mml_default_len,
                    &mut state.bpm,
                    &mut mml_dynamics,
                    beat_unit_den,
                ) {
                    if state.cur_beat_pos > 1e-9 && (state.bpm - prev_bpm).abs() > 1e-6 {
                        state.tempo_events.push(TempoEvent {
                            beat: state.cur_beat_pos,
                            bpm: state.bpm,
                            curve: TempoCurve::Step,
                        });
                    }
                    if let Some(item) = mml_res {
                        if state.initial_bpm.is_none() {
                            state.initial_bpm = Some(state.bpm);
                        }
                        match item {
                            BarTokenItem::Note { beats, .. }
                            | BarTokenItem::DashSustain { beats } => state.cur_beat_pos += beats,
                        }
                        raw_items.push(item);
                    }
                    idx += 1;
                    continue;
                }
            }

            if let Some(item) = try_parse_bare_jianpu_or_sci_note(tok, state.key_base_midi) {
                if state.initial_bpm.is_none() {
                    state.initial_bpm = Some(state.bpm);
                }
                match item {
                    BarTokenItem::Note { beats, .. } | BarTokenItem::DashSustain { beats } => {
                        state.cur_beat_pos += beats
                    }
                }
                raw_items.push(item);
                idx += 1;
                continue;
            }

            {
                let prev_bpm = state.bpm;
                if let Some(mml_res) = try_parse_mml_token(
                    tok,
                    &mut mml_octave,
                    &mut mml_default_len,
                    &mut state.bpm,
                    &mut mml_dynamics,
                    beat_unit_den,
                ) {
                    mml_mode = true;
                    if state.cur_beat_pos > 1e-9 && (state.bpm - prev_bpm).abs() > 1e-6 {
                        state.tempo_events.push(TempoEvent {
                            beat: state.cur_beat_pos,
                            bpm: state.bpm,
                            curve: TempoCurve::Step,
                        });
                    }
                    if let Some(item) = mml_res {
                        if state.initial_bpm.is_none() {
                            state.initial_bpm = Some(state.bpm);
                        }
                        match item {
                            BarTokenItem::Note { beats, .. }
                            | BarTokenItem::DashSustain { beats } => state.cur_beat_pos += beats,
                        }
                        raw_items.push(item);
                    }
                    idx += 1;
                    continue;
                }
            }

            if let Some(compact_parts) = split_compact_mml_token(tok) {
                let mut ok_all = true;
                let mut tmp_oct = mml_octave;
                let mut tmp_len = mml_default_len;
                let mut tmp_bpm = state.bpm;
                let mut tmp_dyn = mml_dynamics;
                let mut tmp_beat = state.cur_beat_pos;
                let mut tmp_items = Vec::new();
                let mut tmp_tempo_events = Vec::new();
                for p in &compact_parts {
                    let b_before = tmp_bpm;
                    if let Some(res_opt) = try_parse_mml_token(
                        p,
                        &mut tmp_oct,
                        &mut tmp_len,
                        &mut tmp_bpm,
                        &mut tmp_dyn,
                        beat_unit_den,
                    ) {
                        if tmp_beat > 1e-9 && (tmp_bpm - b_before).abs() > 1e-6 {
                            tmp_tempo_events.push(TempoEvent {
                                beat: tmp_beat,
                                bpm: tmp_bpm,
                                curve: TempoCurve::Step,
                            });
                        }
                        if let Some(it) = res_opt {
                            match it {
                                BarTokenItem::Note { beats, .. }
                                | BarTokenItem::DashSustain { beats } => tmp_beat += beats,
                            }
                            tmp_items.push(it);
                        }
                    } else {
                        ok_all = false;
                        break;
                    }
                }
                if ok_all {
                    mml_mode = true;
                    mml_octave = tmp_oct;
                    mml_default_len = tmp_len;
                    state.bpm = tmp_bpm;
                    mml_dynamics = tmp_dyn;
                    state.cur_beat_pos = tmp_beat;
                    state.tempo_events.extend(tmp_tempo_events);
                    if state.initial_bpm.is_none() && !tmp_items.is_empty() {
                        state.initial_bpm = Some(state.bpm);
                    }
                    raw_items.extend(tmp_items);
                    idx += 1;
                    continue;
                }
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
                let prev_is_rest = notes.last().is_some_and(|n| n.pitch.is_none());
                if merge_dashes || prev_is_rest {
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
                dynamics,
                ornaments,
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
                        dynamics,
                        portamento: Some(portamento),
                        ornaments: if ornaments.is_empty() {
                            None
                        } else {
                            Some(ornaments)
                        },
                        ..SingingNote::default()
                    });
                    prev_slurred_to_cur = slurred;
                } else {
                    let inline_br = inline_lyric.as_deref().is_some_and(is_breath_lyric);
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

    Ok(state.into_vocal_score(notes))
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

    let mut state = DslDirectiveState::new(default_bpm, default_lang);

    let mut owned_tokens: Vec<String> = Vec::new();
    for line in &cleaned_lines {
        owned_tokens.extend(tokenize_slash_dsl_line(line));
    }
    let tokens: Vec<&str> = owned_tokens.iter().map(String::as_str).collect();

    let mut notes: Vec<SingingNote> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        if tok == "|" {
            i += 1;
            continue;
        }

        if let Some(key_rhs) = tok.strip_prefix("1=") {
            if let Some(km) = parse_key_signature_midi(key_rhs) {
                state.key_base_midi = km;
            }
            i += 1;
            continue;
        }

        if tok.starts_with('@') {
            let consumed = state.apply_at_directive(&tokens, i)?;
            i += consumed;
            continue;
        }

        if let Some(slash_idx) = tok.find('/') {
            if slash_idx > 0 && !tok.starts_with('/') {
                let raw_pitch_part = &tok[..slash_idx];
                let rest_part = &tok[slash_idx + 1..];
                let parsed_rest = parse_slash_rest_part(rest_part).ok_or_else(|| {
                    format!("Invalid note duration token \"{tok}\" in singing DSL")
                })?;
                if !parsed_rest.beats.is_finite() || parsed_rest.beats <= 0.0 {
                    return Err(format!("Invalid beat duration in \"{tok}\""));
                }

                let mut inline_lyric: Option<String> =
                    parsed_rest.inline_lyric.map(|s| s.to_string());
                if inline_lyric.is_none() && i + 1 < tokens.len() {
                    let peek = tokens[i + 1];
                    let looks_like_malformed_slash_note =
                        !peek.starts_with('/') && !peek.starts_with('[') && peek.contains('/');
                    if !peek.starts_with('@')
                        && peek != "|"
                        && !is_note_duration_token(peek)
                        && !looks_like_malformed_slash_note
                    {
                        let mut acc_lyr = peek.to_string();
                        i += 1;
                        let close_delim = if acc_lyr.starts_with('[') && !acc_lyr.contains(']') {
                            Some(']')
                        } else if acc_lyr.starts_with('/') && !acc_lyr[1..].contains('/') {
                            Some('/')
                        } else {
                            None
                        };
                        if let Some(cd) = close_delim {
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
                                if nxt_tok.contains(cd) {
                                    break;
                                }
                            }
                        }
                        inline_lyric = Some(acc_lyr);
                    }
                }

                let (clean_pitch_part, mut ornaments_vec) =
                    extract_pitch_ornaments(raw_pitch_part, state.key_base_midi)?;
                let midi = parse_pitch_str_to_midi(clean_pitch_part, state.key_base_midi)?;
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
                let mut lang_attr: Option<SingingLanguage> = None;
                let mut register_attr: Option<String> = None;
                let mut breathiness_attr: Option<f64> = None;
                let mut tension_attr: Option<f64> = None;
                let mut growl_attr: Option<f64> = None;
                let mut pitch_bend_attr: Option<f64> = None;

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
                    lang_attr = attrs.lang;
                    register_attr = attrs.register;
                    breathiness_attr = attrs.breathiness;
                    tension_attr = attrs.tension;
                    growl_attr = attrs.growl;
                    pitch_bend_attr = attrs.pitch_bend_cents;
                    ornaments_vec.extend(attrs.ornaments);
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

                if state.initial_bpm.is_none() {
                    state.initial_bpm = Some(state.bpm);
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
                        lang: lang_attr,
                        register: register_attr,
                        breathiness: breathiness_attr,
                        tension: tension_attr,
                        growl: growl_attr,
                        ornaments: if ornaments_vec.is_empty() {
                            None
                        } else {
                            Some(ornaments_vec)
                        },
                        pitch_bend_cents: pitch_bend_attr,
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
                state.cur_beat_pos += parsed_rest.beats;

                i += 1;
                continue;
            }
        }

        return Err(format!("Unrecognized token \"{tok}\" in singing DSL"));
    }

    Ok(state.into_vocal_score(notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dsl_rit_accel_mid_song_bpm_and_tempo_map() {
        let dsl = "@bpm 120 @lang en\nC4/2 hello D4/2 world\n@rit 120->80 /4\nE4/2 slow F4/2 down\n@accel 80->140 /4\nG4/4 fast";
        let score = parse_singing_dsl(dsl, None, None).expect("parse tempo map DSL");
        assert_eq!(score.bpm, Some(120.0));
        let tm = score.tempo_map.expect("tempo_map should be populated");
        assert_eq!(tm.len(), 4);
        assert!(
            (tm[0].beat - 4.0).abs() < 1e-9
                && tm[0].bpm == 120.0
                && tm[0].curve == TempoCurve::Linear
        );
        assert!(
            (tm[1].beat - 8.0).abs() < 1e-9 && tm[1].bpm == 80.0 && tm[1].curve == TempoCurve::Step
        );
        assert!(
            (tm[2].beat - 8.0).abs() < 1e-9
                && tm[2].bpm == 80.0
                && tm[2].curve == TempoCurve::Linear
        );
        assert!(
            (tm[3].beat - 12.0).abs() < 1e-9
                && tm[3].bpm == 140.0
                && tm[3].curve == TempoCurve::Step
        );

        let mml =
            parse_singing_dsl("t100 o4 l4 c d t140 e f", None, Some("en")).expect("mml tempo");
        assert_eq!(mml.bpm, Some(100.0));
        let mml_tm = mml.tempo_map.expect("mml tempo_map");
        assert_eq!(mml_tm.len(), 1);
        assert!((mml_tm[0].beat - 2.0).abs() < 1e-9 && mml_tm[0].bpm == 140.0);
    }

    #[test]
    fn test_dsl_grace_note_blue_note_and_ornament_bracket_attrs() {
        let dsl = "@bpm 96 @lang ja\n(F4)G4/1 さ E4-30c/1 く G4/1[ornament=shakuri,bend=-25] ら A4/1[kobushi,falloff] は";
        let score = parse_singing_dsl(dsl, None, None).expect("parse ornament DSL");
        assert_eq!(score.notes.len(), 4);

        // Note 0: GraceNote F4 (65) -> G4 (67)
        assert_eq!(score.notes[0].pitch, NotePitchInput::Number(67.0));
        assert_eq!(
            score.notes[0].ornaments.as_deref(),
            Some(
                &[PitchOrnament::GraceNote {
                    midi: 65.0,
                    dur_ms: None
                }][..]
            )
        );

        // Note 1: BlueNoteBend -30c on E4 (64)
        assert_eq!(score.notes[1].pitch, NotePitchInput::Number(64.0));
        assert_eq!(
            score.notes[1].ornaments.as_deref(),
            Some(
                &[PitchOrnament::BlueNoteBend {
                    cents: -30.0,
                    dur_ms: None
                }][..]
            )
        );

        // Note 2: Shakuri + bend=-25
        assert_eq!(score.notes[2].pitch_bend_cents, Some(-25.0));
        assert_eq!(
            score.notes[2].ornaments.as_deref(),
            Some(
                &[PitchOrnament::Shakuri {
                    depth_cents: None,
                    dur_ms: None
                }][..]
            )
        );

        // Note 3: Kobushi + FallOff
        assert_eq!(
            score.notes[3].ornaments.as_deref(),
            Some(
                &[
                    PitchOrnament::Kobushi {
                        depth_cents: None,
                        dur_ms: None,
                        cycles: None
                    },
                    PitchOrnament::FallOff {
                        depth_cents: None,
                        dur_ms: None
                    }
                ][..]
            )
        );
    }

    #[test]
    fn test_jianpu_16th_key_signatures_and_accidentals() {
        // Jianpu 16th note `5=` and dotted quarter `5.`
        let bar =
            parse_singing_dsl("1=C 4/4 92bpm | 5. 3_ 5= 6= |", None, Some("zh")).expect("jianpu");
        assert_eq!(bar.notes.len(), 4);
        assert!((bar.notes[0].beats.unwrap() - 1.5).abs() < 1e-9);
        assert!((bar.notes[1].beats.unwrap() - 0.5).abs() < 1e-9);
        assert!((bar.notes[2].beats.unwrap() - 0.25).abs() < 1e-9);
        assert!((bar.notes[3].beats.unwrap() - 0.25).abs() < 1e-9);

        // Key signatures: `#F` not stripped as comment, minor `Am`, lowercase `b`
        let kf = parse_singing_dsl("@key #F\n1/1 a", None, Some("zh")).expect("@key #F");
        assert_eq!(kf.notes[0].pitch, NotePitchInput::Number(66.0));
        let kam = parse_singing_dsl("@key Am\n1/1 a", None, Some("ja")).expect("@key Am");
        assert_eq!(kam.notes[0].pitch, NotePitchInput::Number(69.0));
        assert_eq!(parse_pitch_str_to_midi("F##4", 60.0).unwrap(), Some(67.0));
        assert_eq!(parse_pitch_str_to_midi("Bbb4", 60.0).unwrap(), Some(69.0));
    }

    #[test]
    fn test_bar_and_mml_silence_directives_parity() {
        let bar = parse_singing_dsl("@leadsilence 0.5 @tailsilence 0.25 | 1 2 3 4 |", None, None)
            .expect("bar silence directives");
        assert_eq!(bar.lead_silence_sec, Some(0.5));
        assert_eq!(bar.tail_silence_sec, Some(0.25));
        assert_eq!(bar.notes.len(), 4);
        assert_eq!(bar.notes[0].pitch, NotePitchInput::Number(60.0));
        assert_eq!(bar.notes[3].pitch, NotePitchInput::Number(65.0));

        // Alias forms in MML mode
        let mml = parse_singing_dsl(
            "@lead-silence 0.4 @tail-silence 0.6\nt120 o4 l4 c d e f",
            None,
            Some("en"),
        )
        .expect("mml silence alias directives");
        assert_eq!(mml.lead_silence_sec, Some(0.4));
        assert_eq!(mml.tail_silence_sec, Some(0.6));
        assert_eq!(mml.notes.len(), 4);

        // Sec-suffix aliases in Bar mode
        let bar_sec = parse_singing_dsl(
            "@leadsilencesec 0.3 @tailsilencesec 0.7 | 1 2 |",
            None,
            None,
        )
        .expect("bar silencesec aliases");
        assert_eq!(bar_sec.lead_silence_sec, Some(0.3));
        assert_eq!(bar_sec.tail_silence_sec, Some(0.7));
        assert_eq!(bar_sec.notes.len(), 2);
    }

    #[test]
    fn test_unknown_and_missing_value_directives_return_err() {
        // Unknown directive in Bar/MML mode must error instead of leaving 0.5 as MIDI 0.5
        let err_bar = parse_singing_dsl("@unknown 0.5 | 1 2 |", None, None)
            .expect_err("unknown directive in bar mode should error");
        assert!(
            err_bar.contains("@unknown"),
            "error should name unknown directive: {err_bar}"
        );

        // Unknown directive in Slash-DSL mode
        let err_slash = parse_singing_dsl("@unknown 0.5 C4/1 a", None, None)
            .expect_err("unknown directive in slash mode should error");
        assert!(
            err_slash.contains("@unknown"),
            "error should name unknown directive: {err_slash}"
        );

        // Missing value before barline or another directive
        let err_missing_bar = parse_singing_dsl("@leadsilence | 1 2 |", None, None)
            .expect_err("missing directive value in bar mode should error");
        assert!(err_missing_bar.contains("@leadsilence"));

        let err_missing_slash = parse_singing_dsl("@bpm @lang en C4/1 a", None, None)
            .expect_err("missing directive value before next directive should error");
        assert!(err_missing_slash.contains("@bpm"));

        let err_missing_eof = parse_singing_dsl("C4/1 a @tailsilence", None, None)
            .expect_err("missing directive value at EOF should error");
        assert!(err_missing_eof.contains("@tailsilence"));

        let err_bad_rit = parse_singing_dsl("@rit bad C4/1 a", None, None)
            .expect_err("invalid @rit ramp should error");
        assert!(err_bad_rit.contains("@rit"));
    }

    #[test]
    fn test_double_dotted_jianpu_preserves_pitch_and_low_octave_comma() {
        let score = parse_singing_dsl("1=C 4/4 | 5.. 3= |", None, Some("zh"))
            .expect("double-dotted jianpu");
        assert_eq!(score.notes.len(), 2);
        assert_eq!(score.notes[0].pitch, NotePitchInput::Number(67.0));
        assert!((score.notes[0].beats.unwrap() - 1.75).abs() < 1e-9);
        assert_eq!(score.notes[1].pitch, NotePitchInput::Number(64.0));
        assert!((score.notes[1].beats.unwrap() - 0.25).abs() < 1e-9);

        // Low-octave `,`, high-octave `'`, eighth `_`, sixteenth `=`, scientific pitch, and rest with double dots
        let complex =
            parse_singing_dsl("1=C 4/4 | 5,.. 1'.. 5_.. 5=.. C4.. 0.. |", None, Some("zh"))
                .expect("complex double-dotted bar");
        assert_eq!(complex.notes.len(), 6);
        assert_eq!(complex.notes[0].pitch, NotePitchInput::Number(55.0)); // G3 (low octave `,`)
        assert!((complex.notes[0].beats.unwrap() - 1.75).abs() < 1e-9);
        assert_eq!(complex.notes[1].pitch, NotePitchInput::Number(72.0)); // C5 (high octave `'`)
        assert!((complex.notes[1].beats.unwrap() - 1.75).abs() < 1e-9);
        assert_eq!(complex.notes[2].pitch, NotePitchInput::Number(67.0)); // G4 double-dotted 8th
        assert!((complex.notes[2].beats.unwrap() - 0.875).abs() < 1e-9);
        assert_eq!(complex.notes[3].pitch, NotePitchInput::Number(67.0)); // G4 double-dotted 16th
        assert!((complex.notes[3].beats.unwrap() - 0.4375).abs() < 1e-9);
        assert_eq!(complex.notes[4].pitch, NotePitchInput::Number(60.0)); // C4 double-dotted quarter
        assert!((complex.notes[4].beats.unwrap() - 1.75).abs() < 1e-9);
        assert!(complex.notes[5].pitch.is_none()); // rest double-dotted quarter
        assert!((complex.notes[5].beats.unwrap() - 1.75).abs() < 1e-9);
    }

    #[test]
    fn test_slash_dsl_attached_barlines_and_strict_unrecognized_tokens() {
        let attached = parse_singing_dsl("C4/1| D4/1", None, None).expect("attached barline");
        assert_eq!(attached.notes.len(), 2);
        assert_eq!(attached.notes[0].pitch, NotePitchInput::Number(60.0));
        assert_eq!(attached.notes[1].pitch, NotePitchInput::Number(62.0));

        // Attached barlines with bracketed/IPA multi-word lyrics containing spaces or `|`
        let lyrics_bar = parse_singing_dsl(
            "C4/1 [a | b]| D4/1 /tʰ aɪ m/| E4/1[dyn=0.8]|",
            None,
            Some("ipa"),
        )
        .expect("attached barlines with bracket and IPA lyrics");
        assert_eq!(lyrics_bar.notes.len(), 3);
        assert_eq!(lyrics_bar.notes[0].lyric.as_deref(), Some("[a | b]"));
        assert_eq!(lyrics_bar.notes[1].lyric.as_deref(), Some("/tʰ aɪ m/"));
        assert_eq!(lyrics_bar.notes[2].pitch, NotePitchInput::Number(64.0));
        assert_eq!(lyrics_bar.notes[2].dynamics, Some(0.8));

        // Unrecognized tokens in Slash-DSL must return Err naming the token
        for bad_dsl in [
            "C4/1 a BADTOKEN D4/1 b",
            "C4/1 | BADTOKEN D4/1",
            "BADTOKEN C4/1 D4/1",
            "C4/1=a BADTOKEN D4/1=b",
        ] {
            let err = parse_singing_dsl(bad_dsl, None, None)
                .expect_err(&format!("expected error for `{bad_dsl}`"));
            assert!(
                err.contains("BADTOKEN"),
                "error for `{bad_dsl}` should name BADTOKEN: {err}"
            );
        }

        // Malformed slash note right after a note without lyric should error, not become a lyric
        let err_malformed = parse_singing_dsl("C4/1 C4/bad D4/1", None, None)
            .expect_err("malformed slash note should error");
        assert!(
            err_malformed.contains("C4/bad"),
            "error should name C4/bad: {err_malformed}"
        );
    }

    #[test]
    fn test_all_builtin_presets_parse_cleanly() {
        for preset in crate::presets::SINGING_PRESETS {
            let score = parse_singing_dsl(preset.dsl, Some(preset.bpm), None)
                .unwrap_or_else(|e| panic!("preset {} failed to parse: {e}", preset.id));
            assert!(
                !score.notes.is_empty(),
                "preset {} should produce non-empty notes",
                preset.id
            );
        }
    }
}
