//! Pure-Rust Standard MIDI File (SMF 0/1) Vocal Importer (`midi_import`).
//!
//! Zero external dependencies: parses SMF headers (`MThd`), tracks (`MTrk`), VLQ delta times,
//! running status, meta events (tempo, time signature, lyrics, text), SysEx skips, and
//! channel voice events (NoteOn/NoteOff, PitchBend, CC11 Expression, CC1 ModWheel) directly
//! into a `VocalScore`.

use crate::types::{
    AutomationInterp, AutomationLane, AutomationPoint, MidiImportOptions, MidiOverlapPolicy,
    NotePitchInput, SingingLanguage, SingingNote, TempoCurve, TempoEvent, VocalAutomation,
    VocalScore,
};

/// Maximum alignment distance (in MIDI ticks) between a Lyric/Text meta-event and a note onset.
const LYRIC_ALIGN_TOLERANCE_TICKS: i64 = 5;

/// Default MIDI tempo when no Set Tempo meta-event (`0xFF 0x51`) is present.
const DEFAULT_MIDI_BPM: f64 = 120.0;

/// Default MIDI Pitch Bend range in cents (±2 semitones).
const DEFAULT_PITCH_BEND_RANGE_CENTS: f64 = 200.0;

#[derive(Debug, Clone)]
struct RawNoteEvent {
    tick: u64,
    channel: u8,
    note: u8,
    velocity: u8, // 0 => NoteOff, 1..=127 => NoteOn
    seq: usize,
}

#[derive(Debug, Clone)]
struct RawLyricEvent {
    tick: u64,
    text: String,
    is_lyric: bool, // true => 0xFF 0x05 Lyric, false => 0xFF 0x01 Text
    seq: usize,
}

#[derive(Debug, Clone)]
struct RawPitchBendEvent {
    tick: u64,
    channel: u8,
    value: i16, // -8192..=8191
}

#[derive(Debug, Clone)]
struct RawCcEvent {
    tick: u64,
    channel: u8,
    value: u8, // 0..=127
}

#[derive(Debug, Default)]
struct ParsedTrack {
    note_events: Vec<RawNoteEvent>,
    lyric_events: Vec<RawLyricEvent>,
    pitch_bends: Vec<RawPitchBendEvent>,
    cc11_expression: Vec<RawCcEvent>,
    cc1_mod_wheel: Vec<RawCcEvent>,
    tempo_events: Vec<(u64, f64, usize)>,
    time_sigs: Vec<(u64, String, usize)>,
    end_tick: u64,
}

#[derive(Debug, Clone)]
struct PairedNote {
    start_tick: u64,
    end_tick: u64,
    midi_note: u8,
    velocity: u8,
    seq: usize,
    truncated_legato: bool,
}

/// Read a MIDI Variable-Length Quantity (1–4 bytes, 7 bits per byte).
fn read_vlq(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    let mut value: u32 = 0;
    for i in 0..4 {
        if *pos >= data.len() {
            return Err("Unexpected EOF while reading MIDI VLQ".to_string());
        }
        let byte = data[*pos];
        *pos += 1;
        value = (value << 7) | ((byte & 0x7F) as u32);
        if (byte & 0x80) == 0 {
            return Ok(value);
        }
        if i == 3 {
            return Err("Invalid MIDI VLQ: exceeds 4 bytes".to_string());
        }
    }
    Err("Invalid MIDI VLQ".to_string())
}

fn read_u8(data: &[u8], pos: &mut usize) -> Result<u8, String> {
    if *pos >= data.len() {
        return Err("Unexpected EOF while reading MIDI byte".to_string());
    }
    let b = data[*pos];
    *pos += 1;
    Ok(b)
}

fn read_u16_be(data: &[u8], pos: &mut usize) -> Result<u16, String> {
    if *pos + 2 > data.len() {
        return Err("Unexpected EOF while reading MIDI u16".to_string());
    }
    let v = u16::from_be_bytes([data[*pos], data[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_u32_be(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > data.len() {
        return Err("Unexpected EOF while reading MIDI u32".to_string());
    }
    let v = u32::from_be_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn decode_utf8_lossy_clean(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn parse_track(track_data: &[u8], global_seq: &mut usize) -> Result<ParsedTrack, String> {
    let mut track = ParsedTrack::default();
    let mut pos: usize = 0;
    let mut abs_tick: u64 = 0;
    let mut running_status: Option<u8> = None;

    while pos < track_data.len() {
        let delta = read_vlq(track_data, &mut pos)?;
        abs_tick = abs_tick.saturating_add(delta as u64);

        if pos >= track_data.len() {
            break;
        }
        let peek = track_data[pos];

        if peek == 0xFF {
            // Meta event cancels running status per SMF specification.
            running_status = None;
            pos += 1;
            let meta_type = read_u8(track_data, &mut pos)?;
            let meta_len = read_vlq(track_data, &mut pos)? as usize;
            if pos + meta_len > track_data.len() {
                return Err(format!(
                    "Truncated MIDI meta event 0x{meta_type:02X} (declared {meta_len} bytes)"
                ));
            }
            let payload = &track_data[pos..pos + meta_len];
            pos += meta_len;

            match meta_type {
                0x51 => {
                    // Set Tempo: 3-byte big-endian microseconds per quarter note.
                    if payload.len() == 3 {
                        let us_per_quarter = ((payload[0] as u32) << 16)
                            | ((payload[1] as u32) << 8)
                            | (payload[2] as u32);
                        if us_per_quarter > 0 {
                            let bpm = 60_000_000.0 / (us_per_quarter as f64);
                            let seq = *global_seq;
                            *global_seq += 1;
                            track.tempo_events.push((abs_tick, bpm, seq));
                        }
                    }
                }
                0x58 => {
                    // Time Signature: nn dd cc bb -> nn / (2^dd)
                    if payload.len() >= 2 && payload[0] > 0 {
                        let num = payload[0];
                        let denom_pow = payload[1].min(16);
                        let den = 1u32 << denom_pow;
                        let seq = *global_seq;
                        *global_seq += 1;
                        track
                            .time_sigs
                            .push((abs_tick, format!("{num}/{den}"), seq));
                    }
                }
                0x05 | 0x01 => {
                    // Lyric (0x05) or Text (0x01)
                    let text = decode_utf8_lossy_clean(payload);
                    let seq = *global_seq;
                    *global_seq += 1;
                    track.lyric_events.push(RawLyricEvent {
                        tick: abs_tick,
                        text,
                        is_lyric: meta_type == 0x05,
                        seq,
                    });
                }
                0x2F => {
                    // End of Track
                    track.end_tick = abs_tick;
                    break;
                }
                _ => {}
            }
            continue;
        }

        if peek == 0xF0 || peek == 0xF7 {
            // SysEx event cancels running status.
            running_status = None;
            pos += 1;
            let sysex_len = read_vlq(track_data, &mut pos)? as usize;
            if pos + sysex_len > track_data.len() {
                return Err(format!(
                    "Truncated MIDI SysEx event (declared {sysex_len} bytes)"
                ));
            }
            pos += sysex_len;
            continue;
        }

        let status = if peek >= 0x80 {
            pos += 1;
            if peek < 0xF0 {
                running_status = Some(peek);
            } else {
                running_status = None;
            }
            peek
        } else {
            match running_status {
                Some(rs) => rs,
                None => {
                    return Err(format!(
                        "MIDI data byte 0x{peek:02X} encountered without prior running status at tick {abs_tick}"
                    ));
                }
            }
        };

        let event_type = status & 0xF0;
        let channel = status & 0x0F;

        match event_type {
            0x80 => {
                // Note Off
                let note = read_u8(track_data, &mut pos)? & 0x7F;
                let _vel = read_u8(track_data, &mut pos)?;
                let seq = *global_seq;
                *global_seq += 1;
                track.note_events.push(RawNoteEvent {
                    tick: abs_tick,
                    channel,
                    note,
                    velocity: 0,
                    seq,
                });
            }
            0x90 => {
                // Note On (velocity == 0 acts as Note Off)
                let note = read_u8(track_data, &mut pos)? & 0x7F;
                let vel = read_u8(track_data, &mut pos)? & 0x7F;
                let seq = *global_seq;
                *global_seq += 1;
                track.note_events.push(RawNoteEvent {
                    tick: abs_tick,
                    channel,
                    note,
                    velocity: vel,
                    seq,
                });
            }
            0xA0 => {
                // Polyphonic Key Pressure (2 data bytes)
                let _ = read_u8(track_data, &mut pos)?;
                let _ = read_u8(track_data, &mut pos)?;
            }
            0xB0 => {
                // Control Change (2 data bytes)
                let cc = read_u8(track_data, &mut pos)? & 0x7F;
                let val = read_u8(track_data, &mut pos)? & 0x7F;
                match cc {
                    0x0B => {
                        track.cc11_expression.push(RawCcEvent {
                            tick: abs_tick,
                            channel,
                            value: val,
                        });
                    }
                    0x01 => {
                        track.cc1_mod_wheel.push(RawCcEvent {
                            tick: abs_tick,
                            channel,
                            value: val,
                        });
                    }
                    _ => {}
                }
            }
            0xC0 | 0xD0 => {
                // Program Change / Channel Pressure (1 data byte)
                let _ = read_u8(track_data, &mut pos)?;
            }
            0xE0 => {
                // Pitch Bend (LSB, MSB => 14-bit signed -8192..=8191)
                let lsb = read_u8(track_data, &mut pos)? & 0x7F;
                let msb = read_u8(track_data, &mut pos)? & 0x7F;
                let raw14 = ((msb as i32) << 7) | (lsb as i32);
                let signed = (raw14 - 8192).clamp(-8192, 8191) as i16;
                track.pitch_bends.push(RawPitchBendEvent {
                    tick: abs_tick,
                    channel,
                    value: signed,
                });
            }
            0xF0 => {
                // System common / realtime bytes that may occasionally appear in SMF
                match status {
                    0xF1 | 0xF3 => {
                        let _ = read_u8(track_data, &mut pos)?;
                    }
                    0xF2 => {
                        let _ = read_u8(track_data, &mut pos)?;
                        let _ = read_u8(track_data, &mut pos)?;
                    }
                    _ => {}
                }
            }
            _ => {
                return Err(format!("Unsupported MIDI status byte 0x{status:02X}"));
            }
        }
    }

    if track.end_tick < abs_tick {
        track.end_tick = abs_tick;
    }

    Ok(track)
}

fn select_track_and_channel(
    tracks: &[ParsedTrack],
    opts: &MidiImportOptions,
) -> Result<(usize, u8), String> {
    if let Some(ch) = opts.channel {
        if ch >= 16 {
            return Err(format!("Invalid MIDI channel {ch}: must be in 0..=15"));
        }
    }

    let count_channel_notes = |track: &ParsedTrack, filter_ch: Option<u8>| -> (usize, usize) {
        let mut non_drum = 0usize;
        let mut all = 0usize;
        for ev in &track.note_events {
            if ev.velocity == 0 {
                continue;
            }
            if let Some(ch) = filter_ch {
                if ev.channel != ch {
                    continue;
                }
            }
            all += 1;
            if ev.channel != 9 {
                non_drum += 1;
            }
        }
        (non_drum, all)
    };

    let track_idx = if let Some(idx) = opts.track {
        if idx >= tracks.len() {
            return Err(format!(
                "Requested MIDI track index {idx} is out of range (file has {} track(s))",
                tracks.len()
            ));
        }
        let (_, all_notes) = count_channel_notes(&tracks[idx], opts.channel);
        if all_notes == 0 {
            return Err(format!(
                "Selected MIDI track {idx} contains no notes matching channel filter"
            ));
        }
        idx
    } else {
        // Auto-select: prefer tracks with Lyric (0x05) events + melody notes, then Text (0x01) + melody notes,
        // then highest non-percussion note count, then fallback to highest note count overall.
        let mut best: Option<(usize, (u8, usize, usize, usize))> = None;
        for (idx, track) in tracks.iter().enumerate() {
            let (non_drum, all) = count_channel_notes(track, opts.channel);
            if all == 0 {
                continue;
            }
            let lyric_count = track
                .lyric_events
                .iter()
                .filter(|e| e.is_lyric && !e.text.trim().is_empty())
                .count();
            let text_count = track
                .lyric_events
                .iter()
                .filter(|e| !e.is_lyric && !e.text.trim().is_empty())
                .count();
            let tier = if lyric_count > 0 && non_drum > 0 {
                4
            } else if lyric_count > 0 {
                3
            } else if text_count > 0 && non_drum > 0 {
                2
            } else if non_drum > 0 {
                1
            } else {
                0
            };
            let score = (tier, lyric_count, non_drum, all);
            if best.is_none_or(|(_, best_score)| score > best_score) {
                best = Some((idx, score));
            }
        }
        best.map(|(idx, _)| idx)
            .ok_or_else(|| "No vocal/melody notes found in MIDI file".to_string())?
    };

    let channel = if let Some(ch) = opts.channel {
        ch
    } else {
        let mut per_ch = [0usize; 16];
        for ev in &tracks[track_idx].note_events {
            if ev.velocity > 0 {
                per_ch[(ev.channel & 0x0F) as usize] += 1;
            }
        }
        // Prefer non-percussion channels (ch != 9) with most NoteOn events.
        let best_melodic = (0u8..16)
            .filter(|&ch| ch != 9 && per_ch[ch as usize] > 0)
            .max_by_key(|&ch| (per_ch[ch as usize], std::cmp::Reverse(ch)));
        match best_melodic {
            Some(ch) => ch,
            None => (0u8..16)
                .filter(|&ch| per_ch[ch as usize] > 0)
                .max_by_key(|&ch| per_ch[ch as usize])
                .ok_or_else(|| "No active MIDI channel found on selected track".to_string())?,
        }
    };

    Ok((track_idx, channel))
}

fn pair_notes(track: &ParsedTrack, channel: u8, ppq: u16) -> Vec<PairedNote> {
    let mut filtered: Vec<&RawNoteEvent> = track
        .note_events
        .iter()
        .filter(|e| e.channel == channel)
        .collect();
    // Sort by tick, processing NoteOff (velocity == 0) before NoteOn (velocity > 0) at equal ticks
    // so abutting notes on the same or adjacent pitches do not falsely trigger overlaps.
    filtered.sort_by_key(|e| (e.tick, e.velocity > 0, e.seq));

    let mut active: [Vec<(u64, u8, usize)>; 128] = std::array::from_fn(|_| Vec::new());
    let mut paired: Vec<PairedNote> = Vec::new();

    for ev in filtered {
        let pitch = (ev.note & 0x7F) as usize;
        if ev.velocity > 0 {
            active[pitch].push((ev.tick, ev.velocity, ev.seq));
        } else if !active[pitch].is_empty() {
            let (start_tick, velocity, seq) = active[pitch].remove(0);
            if ev.tick > start_tick {
                paired.push(PairedNote {
                    start_tick,
                    end_tick: ev.tick,
                    midi_note: pitch as u8,
                    velocity,
                    seq,
                    truncated_legato: false,
                });
            }
        }
    }

    // Close any dangling NoteOn events cleanly at track end (or +1 quarter note fallback).
    for (pitch, queue) in active.into_iter().enumerate() {
        for (start_tick, velocity, seq) in queue {
            let end_tick = if track.end_tick > start_tick {
                track.end_tick
            } else {
                start_tick.saturating_add(ppq as u64)
            };
            paired.push(PairedNote {
                start_tick,
                end_tick,
                midi_note: pitch as u8,
                velocity,
                seq,
                truncated_legato: false,
            });
        }
    }

    // Primary order: start tick ascending, then highest pitch first for simultaneous onsets.
    paired.sort_by(|a, b| {
        a.start_tick
            .cmp(&b.start_tick)
            .then_with(|| b.midi_note.cmp(&a.midi_note))
            .then_with(|| a.seq.cmp(&b.seq))
    });

    paired
}

fn resolve_overlaps(
    notes: Vec<PairedNote>,
    policy: MidiOverlapPolicy,
) -> Result<Vec<PairedNote>, String> {
    if notes.is_empty() {
        return Ok(notes);
    }

    match policy {
        MidiOverlapPolicy::Error => {
            let mut out: Vec<PairedNote> = Vec::with_capacity(notes.len());
            for note in notes {
                if let Some(prev) = out.last() {
                    if note.start_tick < prev.end_tick {
                        return Err(format!(
                            "Overlapping MIDI notes detected: MIDI {} ({}..{}) overlaps MIDI {} ({}..{})",
                            prev.midi_note,
                            prev.start_tick,
                            prev.end_tick,
                            note.midi_note,
                            note.start_tick,
                            note.end_tick
                        ));
                    }
                }
                out.push(note);
            }
            Ok(out)
        }
        MidiOverlapPolicy::TruncatePrev => {
            let mut out: Vec<PairedNote> = Vec::with_capacity(notes.len());
            for mut note in notes {
                if let Some(prev) = out.last_mut() {
                    if note.start_tick == prev.start_tick {
                        // Simultaneous chord onset: notes are sorted highest-pitch first, so keep `prev`.
                        continue;
                    }
                    if note.start_tick < prev.end_tick {
                        prev.end_tick = note.start_tick;
                        note.truncated_legato = true;
                    }
                }
                if note.end_tick > note.start_tick {
                    out.push(note);
                }
            }
            Ok(out)
        }
        MidiOverlapPolicy::SplitVoice => {
            // Greedy interval-lane voice splitting: Voice 0 receives the topmost non-overlapping melody
            // without truncating sustained notes when lower harmony voices enter underneath.
            let mut voice_ends: Vec<u64> = Vec::new();
            let mut voice0: Vec<PairedNote> = Vec::new();
            for note in notes {
                let mut assigned_voice: Option<usize> = None;
                for (v_idx, v_end) in voice_ends.iter_mut().enumerate() {
                    if note.start_tick >= *v_end {
                        *v_end = note.end_tick;
                        assigned_voice = Some(v_idx);
                        break;
                    }
                }
                let v_idx = match assigned_voice {
                    Some(v) => v,
                    None => {
                        let idx = voice_ends.len();
                        voice_ends.push(note.end_tick);
                        idx
                    }
                };
                if v_idx == 0 {
                    voice0.push(note);
                }
            }
            Ok(voice0)
        }
    }
}

fn clean_raw_lyric_text(raw: &str) -> Option<String> {
    let mut trimmed = raw.trim_matches(|c: char| c.is_control() || c.is_whitespace());
    // Strip MIDI karaoke line-break prefixes (`/` or `\`) without breaking IPA `/a/` delimiters.
    if (trimmed.starts_with('/') && !trimmed.ends_with('/')) || trimmed.starts_with('\\') {
        trimmed = trimmed[1..].trim();
    }
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

fn default_singable_syllable(lang: Option<SingingLanguage>) -> &'static str {
    match lang {
        Some(SingingLanguage::Ja) => "あ",
        Some(SingingLanguage::En) => "la",
        Some(SingingLanguage::Ko) => "아",
        Some(SingingLanguage::Ipa) => "/a/",
        Some(SingingLanguage::Zh) | None => "a",
    }
}

/// Align Lyric (0xFF 0x05) and Text (0xFF 0x01) events to nearest note onset within ±5 ticks,
/// and normalize hyphenated multi-syllable continuations (`"hel-"` + `"lo"` -> `"hello"`, `"+"`).
fn align_and_normalize_lyrics(
    notes: &[PairedNote],
    lyric_events: &[RawLyricEvent],
    default_lang: Option<SingingLanguage>,
) -> Vec<String> {
    let mut aligned: Vec<Option<String>> = vec![None; notes.len()];

    // Process Lyric (0x05) events first, then Text (0x01) events so Lyric takes priority.
    let mut ordered_events: Vec<&RawLyricEvent> = lyric_events.iter().collect();
    ordered_events.sort_by_key(|e| (!e.is_lyric, e.tick, e.seq));

    for ev in ordered_events {
        let Some(cleaned) = clean_raw_lyric_text(&ev.text) else {
            continue;
        };
        // Find nearest unassigned note onset within ±LYRIC_ALIGN_TOLERANCE_TICKS
        let mut best_idx: Option<(usize, i64)> = None;
        for (i, n) in notes.iter().enumerate() {
            let dist = (n.start_tick as i64 - ev.tick as i64).abs();
            if dist <= LYRIC_ALIGN_TOLERANCE_TICKS {
                if aligned[i].is_some() {
                    continue;
                }
                if best_idx.is_none_or(|(_, best_dist)| dist < best_dist) {
                    best_idx = Some((i, dist));
                }
            }
        }
        if let Some((idx, _)) = best_idx {
            aligned[idx] = Some(cleaned);
        }
    }

    let any_lyrics = aligned.iter().any(|x| x.is_some());
    let mut raw_tokens = aligned;

    // Normalize hyphenated multi-syllable chains:
    //   1. Trailing `-` on note i (e.g. "twin-" + "kle" or "di-" + "a-" + "mond")
    //      -> merge full word on note i ("twinkle" / "diamond") and set subsequent notes to "+".
    //   2. Leading `-` on note j (e.g. "hel" + "-lo") without trailing `-` on note i
    //      -> merge onto note i ("hello") and set note j to "+".
    //   3. Standalone "-" or "+" are preserved verbatim as melisma / continuation markers.
    let mut i = 0;
    while i < raw_tokens.len() {
        let is_trailing_hyphen = raw_tokens[i]
            .as_deref()
            .map(|s| s.len() > 1 && s.ends_with('-'))
            .unwrap_or(false);

        if is_trailing_hyphen {
            let mut merged = raw_tokens[i]
                .as_deref()
                .unwrap_or("")
                .trim_end_matches('-')
                .to_string();
            let mut j = i + 1;
            while j < raw_tokens.len() {
                // Stop if there is a rest gap between note j-1 and note j
                if notes[j].start_tick > notes[j - 1].end_tick {
                    break;
                }
                let Some(next_tok) = raw_tokens[j].clone() else {
                    break;
                };
                if next_tok == "-" || next_tok == "+" {
                    break;
                }
                let continues = next_tok.len() > 1 && next_tok.ends_with('-');
                let piece = next_tok.trim_start_matches('-').trim_end_matches('-');
                merged.push_str(piece);
                raw_tokens[j] = Some("+".to_string());
                j += 1;
                if !continues {
                    break;
                }
            }
            raw_tokens[i] = Some(merged);
            i = j;
            continue;
        }

        // Case 2: leading '-' (e.g. "-lo") attached to previous contiguous syllable
        let is_leading_hyphen = raw_tokens[i]
            .as_deref()
            .map(|s| s.len() > 1 && s.starts_with('-'))
            .unwrap_or(false);
        if is_leading_hyphen && i > 0 && notes[i].start_tick == notes[i - 1].end_tick {
            let piece = raw_tokens[i]
                .as_deref()
                .unwrap_or("")
                .trim_start_matches('-')
                .trim_end_matches('-')
                .to_string();
            // Walk back to the word head if previous notes were already "+"
            let mut head = i - 1;
            while head > 0 && raw_tokens[head].as_deref() == Some("+") {
                head -= 1;
            }
            let merged_into_head = if let Some(head_tok) = raw_tokens[head].as_mut() {
                if head_tok != "-" && head_tok != "+" {
                    head_tok.push_str(&piece);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            raw_tokens[i] = Some(if merged_into_head {
                "+".to_string()
            } else {
                piece
            });
        }
        i += 1;
    }

    // Fill missing lyrics:
    // - If track has lyrics and a note immediately follows another note with no rest, use "-" (melisma).
    // - Otherwise use a singable default syllable matching `default_lang`.
    let fallback = default_singable_syllable(default_lang);
    let mut out = Vec::with_capacity(notes.len());
    for idx in 0..notes.len() {
        if let Some(tok) = &raw_tokens[idx] {
            out.push(tok.clone());
        } else if any_lyrics && idx > 0 && notes[idx].start_tick == notes[idx - 1].end_tick {
            out.push("-".to_string());
        } else {
            out.push(fallback.to_string());
        }
    }
    out
}

fn build_automation_lane_from_tick_values(
    mut pairs: Vec<(u64, f64)>,
    ppq: f64,
) -> Option<AutomationLane> {
    if pairs.is_empty() {
        return None;
    }
    // Stable sort by tick; keep last value if multiple events share the same tick.
    pairs.sort_by_key(|(tick, _)| *tick);
    let mut deduped: Vec<(u64, f64)> = Vec::with_capacity(pairs.len());
    for (tick, val) in pairs {
        if let Some(last) = deduped.last_mut() {
            if last.0 == tick {
                last.1 = val;
                continue;
            }
        }
        deduped.push((tick, val));
    }

    let points = deduped
        .into_iter()
        .map(|(tick, value)| AutomationPoint {
            beat: Some((tick as f64) / ppq),
            sec: None,
            value,
            interp: Some(AutomationInterp::Linear),
        })
        .collect();

    Some(AutomationLane {
        points,
        dt_sec: None,
        start_sec: None,
        values: None,
    })
}

/// Import a Standard MIDI File (SMF format 0 or 1) into a `VocalScore`.
///
/// Extracts tempo map (`0xFF 0x51`), time signature (`0xFF 0x58`), vocal melody notes with
/// exact rest gaps and velocity-to-dynamics mapping (`1..=127` -> `0.25..=1.0`), aligned
/// Lyric/Text meta-events with hyphenation continuation handling (`-` / `+`), PitchBend
/// (`±pitch_bend_range_cents`), CC11 Expression (`dynamics`), and CC1 ModWheel (`vibrato_depth_cents`).
pub fn import_midi_vocal(
    smf_bytes: &[u8],
    opts: Option<MidiImportOptions>,
) -> Result<VocalScore, String> {
    let opts = opts.unwrap_or_default();

    if smf_bytes.len() < 14 {
        return Err("Invalid SMF: input is shorter than 14-byte MThd header".to_string());
    }
    if &smf_bytes[0..4] != b"MThd" {
        return Err("Invalid SMF: missing 'MThd' header chunk".to_string());
    }

    let mut pos = 4usize;
    let header_len = read_u32_be(smf_bytes, &mut pos)? as usize;
    if header_len < 6 {
        return Err(format!(
            "Invalid SMF: MThd chunk length {header_len} is smaller than 6"
        ));
    }
    if 8 + header_len > smf_bytes.len() {
        return Err("Invalid SMF: truncated MThd header payload".to_string());
    }

    let format = read_u16_be(smf_bytes, &mut pos)?;
    if format != 0 && format != 1 {
        return Err(format!(
            "Unsupported SMF format {format}: only format 0 and format 1 are supported"
        ));
    }
    let _declared_tracks = read_u16_be(smf_bytes, &mut pos)?;
    let division = read_u16_be(smf_bytes, &mut pos)?;

    if (division & 0x8000) != 0 {
        return Err(
            "SMPTE timecode division is not supported; use ticks-per-quarter-note (PPQ) SMF"
                .to_string(),
        );
    }
    let ppq = division & 0x7FFF;
    if ppq == 0 {
        return Err("Invalid SMF division: ticks-per-quarter-note cannot be 0".to_string());
    }

    // Advance past any extra MThd header bytes
    pos = 8 + header_len;

    let mut tracks: Vec<ParsedTrack> = Vec::new();
    let mut global_seq: usize = 0;

    while pos + 8 <= smf_bytes.len() {
        let chunk_id = &smf_bytes[pos..pos + 4];
        pos += 4;
        let chunk_len = read_u32_be(smf_bytes, &mut pos)? as usize;
        if pos + chunk_len > smf_bytes.len() {
            return Err(format!(
                "Truncated SMF chunk '{}' (declared {chunk_len} bytes, {} remaining)",
                String::from_utf8_lossy(chunk_id),
                smf_bytes.len() - pos
            ));
        }
        let chunk_data = &smf_bytes[pos..pos + chunk_len];
        pos += chunk_len;

        if chunk_id == b"MTrk" {
            tracks.push(parse_track(chunk_data, &mut global_seq)?);
        }
    }

    if tracks.is_empty() {
        return Err("SMF contains no MTrk chunks".to_string());
    }

    let ppq_f64 = ppq as f64;

    // Collect global tempo events across all tracks (SMF 1 conductor track is typically Track 0).
    let mut raw_tempos: Vec<(u64, f64, usize)> = Vec::new();
    let mut raw_time_sigs: Vec<(u64, String, usize)> = Vec::new();
    for trk in &tracks {
        raw_tempos.extend_from_slice(&trk.tempo_events);
        raw_time_sigs.extend(trk.time_sigs.iter().cloned());
    }
    raw_tempos.sort_by_key(|(tick, _, seq)| (*tick, *seq));

    let mut dedup_tempos: Vec<(u64, f64)> = Vec::new();
    for (tick, bpm, _) in raw_tempos {
        if let Some(last) = dedup_tempos.last_mut() {
            if last.0 == tick {
                last.1 = bpm;
                continue;
            }
        }
        dedup_tempos.push((tick, bpm));
    }

    let initial_bpm = match dedup_tempos.first() {
        Some(&(0, bpm)) => bpm,
        _ => DEFAULT_MIDI_BPM,
    };

    let tempo_map = if dedup_tempos.is_empty() {
        None
    } else {
        let mut events = Vec::with_capacity(dedup_tempos.len() + 1);
        if dedup_tempos[0].0 > 0 {
            events.push(TempoEvent {
                beat: 0.0,
                bpm: DEFAULT_MIDI_BPM,
                curve: TempoCurve::Step,
            });
        }
        for (tick, bpm) in dedup_tempos {
            events.push(TempoEvent {
                beat: (tick as f64) / ppq_f64,
                bpm,
                curve: TempoCurve::Step,
            });
        }
        Some(events)
    };

    raw_time_sigs.sort_by_key(|(tick, _, seq)| (*tick, *seq));
    let time_sig = raw_time_sigs.into_iter().next().map(|(_, ts, _)| ts);

    // Select target vocal track & channel
    let (track_idx, channel) = select_track_and_channel(&tracks, &opts)?;
    let selected_track = &tracks[track_idx];

    // Pair NoteOn/NoteOff and resolve overlaps
    let paired_notes = pair_notes(selected_track, channel, ppq);
    if paired_notes.is_empty() {
        return Err(
            "No valid non-zero-duration notes found on selected MIDI track/channel".to_string(),
        );
    }
    let overlap_policy = opts.overlap_policy.unwrap_or_default();
    let resolved_notes = resolve_overlaps(paired_notes, overlap_policy)?;
    if resolved_notes.is_empty() {
        return Err("No notes remained after overlap resolution".to_string());
    }

    // Gather lyrics from selected track (with fallback to a dedicated lyric-only track if none)
    let lyric_source: Vec<RawLyricEvent> = if !selected_track.lyric_events.is_empty() {
        selected_track.lyric_events.clone()
    } else {
        tracks
            .iter()
            .find(|t| {
                t.note_events.iter().all(|e| e.velocity == 0)
                    && t.lyric_events.iter().any(|e| e.is_lyric)
            })
            .map(|t| t.lyric_events.clone())
            .unwrap_or_default()
    };

    let lyrics = align_and_normalize_lyrics(&resolved_notes, &lyric_source, opts.default_lang);

    // Emit sequential SingingNotes with accurate rest gaps
    let mut score_notes: Vec<SingingNote> = Vec::with_capacity(resolved_notes.len() * 2);
    let mut cursor_tick: u64 = 0;

    for (note, lyric) in resolved_notes.iter().zip(lyrics) {
        if note.start_tick > cursor_tick {
            let gap_beats = ((note.start_tick - cursor_tick) as f64) / ppq_f64;
            if gap_beats >= 1e-4 {
                score_notes.push(SingingNote::rest(gap_beats));
            }
        }

        let beats = ((note.end_tick - note.start_tick) as f64) / ppq_f64;
        // Map velocity 1..=127 -> dynamics 0.25..=1.0
        let vel_norm = ((note.velocity.clamp(1, 127) - 1) as f64) / 126.0;
        let dynamics = 0.25 + 0.75 * vel_norm;

        score_notes.push(SingingNote {
            pitch: NotePitchInput::Number(note.midi_note as f64),
            beats: Some(beats),
            lyric: Some(lyric),
            dynamics: Some(dynamics),
            legato: if note.truncated_legato {
                Some(true)
            } else {
                None
            },
            ..SingingNote::default()
        });

        cursor_tick = note.end_tick;
    }

    // Extract continuous automation lanes on selected track & channel
    let pb_range = opts
        .pitch_bend_range_cents
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(DEFAULT_PITCH_BEND_RANGE_CENTS);

    let pb_pairs: Vec<(u64, f64)> = selected_track
        .pitch_bends
        .iter()
        .filter(|e| e.channel == channel)
        .map(|e| {
            let norm = if e.value >= 0 {
                (e.value as f64) / 8191.0
            } else {
                (e.value as f64) / 8192.0
            };
            (e.tick, norm * pb_range)
        })
        .collect();

    let cc11_pairs: Vec<(u64, f64)> = selected_track
        .cc11_expression
        .iter()
        .filter(|e| e.channel == channel)
        .map(|e| (e.tick, (e.value as f64) / 127.0))
        .collect();

    let cc1_pairs: Vec<(u64, f64)> = selected_track
        .cc1_mod_wheel
        .iter()
        .filter(|e| e.channel == channel)
        .map(|e| (e.tick, ((e.value as f64) / 127.0) * 60.0))
        .collect();

    let pitch_bend_cents = build_automation_lane_from_tick_values(pb_pairs, ppq_f64);
    let dynamics_lane = build_automation_lane_from_tick_values(cc11_pairs, ppq_f64);
    let vibrato_depth_cents = build_automation_lane_from_tick_values(cc1_pairs, ppq_f64);

    let automation =
        if pitch_bend_cents.is_some() || dynamics_lane.is_some() || vibrato_depth_cents.is_some() {
            Some(VocalAutomation {
                dynamics: dynamics_lane,
                vibrato_depth_cents,
                pitch_bend_cents,
                ..VocalAutomation::default()
            })
        } else {
            None
        };

    Ok(VocalScore {
        bpm: Some(initial_bpm),
        lang: opts.default_lang.map(|l| l.as_str().to_string()),
        voice: opts.default_voice,
        style: opts.default_style,
        time_sig,
        tempo_map,
        automation,
        notes: score_notes,
        ..VocalScore::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SingingStyle;
    use klatt_types::PhoneticsVoice;

    fn push_vlq(buf: &mut Vec<u8>, mut v: u32) {
        let mut tmp = [0u8; 4];
        let mut n = 0;
        tmp[n] = (v & 0x7F) as u8;
        n += 1;
        v >>= 7;
        while v > 0 {
            tmp[n] = ((v & 0x7F) as u8) | 0x80;
            n += 1;
            v >>= 7;
        }
        for i in (0..n).rev() {
            buf.push(tmp[i]);
        }
    }

    fn build_smf(format: u16, division: u16, tracks: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MThd");
        out.extend_from_slice(&6u32.to_be_bytes());
        out.extend_from_slice(&format.to_be_bytes());
        out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
        out.extend_from_slice(&division.to_be_bytes());
        for trk in tracks {
            out.extend_from_slice(b"MTrk");
            out.extend_from_slice(&(trk.len() as u32).to_be_bytes());
            out.extend_from_slice(trk);
        }
        out
    }

    fn push_meta_tempo(trk: &mut Vec<u8>, delta: u32, bpm: f64) {
        let us = (60_000_000.0 / bpm).round() as u32;
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xFF, 0x51, 0x03]);
        trk.push(((us >> 16) & 0xFF) as u8);
        trk.push(((us >> 8) & 0xFF) as u8);
        trk.push((us & 0xFF) as u8);
    }

    fn push_meta_timesig(trk: &mut Vec<u8>, delta: u32, num: u8, denom_pow: u8) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xFF, 0x58, 0x04, num, denom_pow, 24, 8]);
    }

    fn push_meta_lyric(trk: &mut Vec<u8>, delta: u32, text: &[u8]) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xFF, 0x05]);
        push_vlq(trk, text.len() as u32);
        trk.extend_from_slice(text);
    }

    fn push_meta_text(trk: &mut Vec<u8>, delta: u32, text: &[u8]) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xFF, 0x01]);
        push_vlq(trk, text.len() as u32);
        trk.extend_from_slice(text);
    }

    fn push_note_on(trk: &mut Vec<u8>, delta: u32, ch: u8, note: u8, vel: u8) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0x90 | (ch & 0x0F), note & 0x7F, vel & 0x7F]);
    }

    fn push_note_off(trk: &mut Vec<u8>, delta: u32, ch: u8, note: u8) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0x80 | (ch & 0x0F), note & 0x7F, 0]);
    }

    fn push_cc(trk: &mut Vec<u8>, delta: u32, ch: u8, cc: u8, val: u8) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xB0 | (ch & 0x0F), cc & 0x7F, val & 0x7F]);
    }

    fn push_pitch_bend(trk: &mut Vec<u8>, delta: u32, ch: u8, signed_val: i16) {
        let raw = (signed_val as i32 + 8192).clamp(0, 16383) as u16;
        let lsb = (raw & 0x7F) as u8;
        let msb = ((raw >> 7) & 0x7F) as u8;
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xE0 | (ch & 0x0F), lsb, msb]);
    }

    fn push_eot(trk: &mut Vec<u8>, delta: u32) {
        push_vlq(trk, delta);
        trk.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    }

    #[test]
    fn test_smf1_tempo_timesig_lyrics_rests_and_automation() {
        let ppq = 480u16;

        // Track 0: Conductor track with initial 100 BPM, 3/4 time sig, and tempo change to 125 BPM at beat 2
        let mut trk0 = Vec::new();
        push_meta_tempo(&mut trk0, 0, 100.0);
        push_meta_timesig(&mut trk0, 0, 3, 2); // 3/4
        push_meta_tempo(&mut trk0, 960, 125.0);
        push_eot(&mut trk0, 0);

        // Track 1: Background accompaniment (no lyrics, channel 1)
        let mut trk1 = Vec::new();
        push_note_on(&mut trk1, 0, 1, 48, 80);
        push_note_off(&mut trk1, 480, 1, 48);
        push_eot(&mut trk1, 0);

        // Track 2: Vocal melody with lyrics (hyphenated + melisma), rest gap, CC11, CC1, PitchBend, SysEx
        let mut trk2 = Vec::new();
        // SysEx skip test
        push_vlq(&mut trk2, 0);
        trk2.extend_from_slice(&[0xF0, 0x03, 0x7E, 0x7F, 0xF7]);
        // CC11 = 127 at tick 0, CC1 = 64 at tick 0, PitchBend = +4096 at tick 240
        push_cc(&mut trk2, 0, 0, 11, 127);
        push_cc(&mut trk2, 0, 0, 1, 64);
        // Note 1 at tick 0..480 (C4, vel 1 -> dynamics 0.25), lyric "twin-" at tick 2 (within ±5 ticks!)
        push_note_on(&mut trk2, 0, 0, 60, 1);
        push_meta_lyric(&mut trk2, 2, b"twin-");
        push_pitch_bend(&mut trk2, 238, 0, 4096); // tick 240 (beat 0.5)
        push_note_off(&mut trk2, 240, 0, 60); // tick 480
                                              // Note 2 at tick 480..960 (D4, vel 127 -> dynamics 1.0), lyric "kle"
        push_meta_lyric(&mut trk2, 0, b"kle");
        push_note_on(&mut trk2, 0, 0, 62, 127);
        push_cc(&mut trk2, 240, 0, 11, 64); // tick 720 (beat 1.5)
        push_note_off(&mut trk2, 240, 0, 62); // tick 960
                                              // Rest gap: 480 ticks (1 beat) -> tick 960..1440
                                              // Note 3 at tick 1440..1920 (E4, vel 64), lyric "star"
        push_meta_lyric(&mut trk2, 480, b"star");
        push_note_on(&mut trk2, 0, 0, 64, 64);
        push_note_off(&mut trk2, 480, 0, 64);
        push_eot(&mut trk2, 0);

        let smf = build_smf(1, ppq, &[trk0, trk1, trk2]);
        let opts = MidiImportOptions {
            default_lang: Some(SingingLanguage::En),
            default_voice: Some(PhoneticsVoice::FemaleBright),
            default_style: Some(SingingStyle::Pop),
            pitch_bend_range_cents: Some(200.0),
            ..MidiImportOptions::default()
        };
        let score = import_midi_vocal(&smf, Some(opts)).expect("SMF import should succeed");

        assert!((score.bpm.unwrap() - 100.0).abs() < 0.05);
        assert_eq!(score.time_sig.as_deref(), Some("3/4"));
        assert_eq!(score.lang.as_deref(), Some("en"));
        assert_eq!(score.voice, Some(PhoneticsVoice::FemaleBright));
        assert_eq!(score.style, Some(SingingStyle::Pop));

        let tmap = score.tempo_map.as_ref().expect("tempo_map expected");
        assert_eq!(tmap.len(), 2);
        assert!((tmap[0].beat - 0.0).abs() < 1e-6);
        assert!((tmap[0].bpm - 100.0).abs() < 0.05);
        assert!((tmap[1].beat - 2.0).abs() < 1e-6);
        assert!((tmap[1].bpm - 125.0).abs() < 0.05);

        // Expect: Note(C4, "twinkle"), Note(D4, "+"), Rest(1.0), Note(E4, "star")
        assert_eq!(score.notes.len(), 4);
        assert_eq!(score.notes[0].pitch, NotePitchInput::Number(60.0));
        assert_eq!(score.notes[0].lyric.as_deref(), Some("twinkle"));
        assert!((score.notes[0].beats.unwrap() - 1.0).abs() < 1e-6);
        assert!((score.notes[0].dynamics.unwrap() - 0.25).abs() < 1e-6);

        assert_eq!(score.notes[1].pitch, NotePitchInput::Number(62.0));
        assert_eq!(score.notes[1].lyric.as_deref(), Some("+"));
        assert!((score.notes[1].dynamics.unwrap() - 1.0).abs() < 1e-6);

        assert!(score.notes[2].pitch.is_none());
        assert!((score.notes[2].beats.unwrap() - 1.0).abs() < 1e-6);

        assert_eq!(score.notes[3].pitch, NotePitchInput::Number(64.0));
        assert_eq!(score.notes[3].lyric.as_deref(), Some("star"));

        // Verify automation lanes
        let auto = score.automation.as_ref().expect("automation expected");
        let pb = auto
            .pitch_bend_cents
            .as_ref()
            .expect("pitch_bend_cents expected");
        assert_eq!(pb.points.len(), 1);
        assert!((pb.points[0].beat.unwrap() - 0.5).abs() < 1e-6);
        assert!((pb.points[0].value - 100.0).abs() < 0.2);

        let dyn_lane = auto.dynamics.as_ref().expect("CC11 dynamics expected");
        assert_eq!(dyn_lane.points.len(), 2);
        assert!((dyn_lane.points[0].value - 1.0).abs() < 1e-6);
        assert!((dyn_lane.points[1].beat.unwrap() - 1.5).abs() < 1e-6);
        assert!((dyn_lane.points[1].value - (64.0 / 127.0)).abs() < 1e-6);

        let vib = auto
            .vibrato_depth_cents
            .as_ref()
            .expect("CC1 vibrato expected");
        assert_eq!(vib.points.len(), 1);
        assert!((vib.points[0].value - (64.0 / 127.0) * 60.0).abs() < 1e-6);
    }

    #[test]
    fn test_overlap_policies_truncate_error_and_split_voice() {
        let ppq = 480u16;
        let mut trk = Vec::new();
        // Note 1: E4 from tick 0..960 (2 beats)
        // Note 2: C4 from tick 480..960 (starts halfway through Note 1)
        push_note_on(&mut trk, 0, 0, 64, 100);
        push_note_on(&mut trk, 480, 0, 60, 90);
        push_note_off(&mut trk, 480, 0, 64);
        push_note_off(&mut trk, 0, 0, 60);
        push_eot(&mut trk, 0);

        let smf = build_smf(0, ppq, &[trk]);

        // 1. Default TruncatePrev: E4 truncated to 1 beat, C4 plays 1 beat with legato=true
        let trunc = import_midi_vocal(&smf, None).expect("TruncatePrev should succeed");
        assert_eq!(trunc.notes.len(), 2);
        assert_eq!(trunc.notes[0].pitch, NotePitchInput::Number(64.0));
        assert!((trunc.notes[0].beats.unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(trunc.notes[1].pitch, NotePitchInput::Number(60.0));
        assert!((trunc.notes[1].beats.unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(trunc.notes[1].legato, Some(true));

        // 2. Error policy rejects overlap
        let err = import_midi_vocal(
            &smf,
            Some(MidiImportOptions {
                overlap_policy: Some(MidiOverlapPolicy::Error),
                ..MidiImportOptions::default()
            }),
        );
        assert!(err.is_err());

        // 3. SplitVoice keeps Voice 0 (E4 unbroken for 2 beats) while splitting lower C4 to Voice 1
        let split = import_midi_vocal(
            &smf,
            Some(MidiImportOptions {
                overlap_policy: Some(MidiOverlapPolicy::SplitVoice),
                ..MidiImportOptions::default()
            }),
        )
        .expect("SplitVoice should succeed");
        assert_eq!(split.notes.len(), 1);
        assert_eq!(split.notes[0].pitch, NotePitchInput::Number(64.0));
        assert!((split.notes[0].beats.unwrap() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn test_running_status_noteon_vel0_and_lossy_utf8_text() {
        let ppq = 480u16;
        let mut trk = Vec::new();
        // Text meta-event with invalid UTF-8 byte sequence + ASCII
        push_meta_text(&mut trk, 0, &[b'l', b'a', 0xFF]);
        // NoteOn C4 vel 100
        push_note_on(&mut trk, 0, 0, 60, 100);
        // Running status: NoteOn C4 vel 0 (= NoteOff) without repeating 0x90
        push_vlq(&mut trk, 480);
        trk.extend_from_slice(&[60, 0]);
        // Running status: NoteOn D4 vel 80 without repeating 0x90
        push_vlq(&mut trk, 0);
        trk.extend_from_slice(&[62, 80]);
        // Running status: NoteOn D4 vel 0 (= NoteOff)
        push_vlq(&mut trk, 480);
        trk.extend_from_slice(&[62, 0]);
        push_eot(&mut trk, 0);

        let smf = build_smf(0, ppq, &[trk]);
        let score = import_midi_vocal(&smf, None).expect("running status SMF should parse");
        assert_eq!(score.notes.len(), 2);
        assert!(score.notes[0].lyric.as_deref().unwrap().starts_with("la"));
        // Second contiguous note without lyric defaults to melisma "-"
        assert_eq!(score.notes[1].lyric.as_deref(), Some("-"));
    }

    #[test]
    fn test_rejects_smpte_division_and_bad_headers() {
        // SMPTE division has bit 15 set (e.g. 0xE728 = -25 fps, 40 ticks/frame)
        let mut trk = Vec::new();
        push_note_on(&mut trk, 0, 0, 60, 100);
        push_note_off(&mut trk, 480, 0, 60);
        push_eot(&mut trk, 0);

        let smpte_smf = build_smf(0, 0xE728, &[trk]);
        let err = import_midi_vocal(&smpte_smf, None).unwrap_err();
        assert!(err.contains("SMPTE"));

        assert!(import_midi_vocal(b"NOT_MIDI_BYTES", None).is_err());
    }
}
