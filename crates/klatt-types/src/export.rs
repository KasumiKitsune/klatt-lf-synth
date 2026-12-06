use crate::ground_truth::{GroundTruth, GroundTruthEvent, GroundTruthPhone, SingingGroundTruth};
use crate::prng::MulberryPrng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WavEncodeOptions {
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u16>,
    pub dither: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextGridExportOptions {
    pub xmin: Option<f64>,
    pub xmax: Option<f64>,
    pub include_events_tier: Option<bool>,
    pub syllable_tier_name: Option<String>,
    pub phone_tier_name: Option<String>,
    pub event_tier_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TsvExportOptions {
    pub tier: Option<String>,
    pub include_empty: Option<bool>,
}

pub fn encode_wav(pcm: &[f32], options: WavEncodeOptions) -> Result<Vec<u8>, String> {
    let sample_rate = options.sample_rate.unwrap_or(44100);
    if sample_rate == 0 {
        return Err("Invalid WAV sampleRate: 0".to_string());
    }
    let bit_depth = options.bit_depth.unwrap_or(16);
    if bit_depth != 16 && bit_depth != 32 {
        return Err(format!(
            "Unsupported WAV bitDepth: {} (expected 16 or 32)",
            bit_depth
        ));
    }

    let num_channels: u16 = 1;
    let bytes_per_sample: u16 = if bit_depth == 32 { 4 } else { 2 };
    let audio_format: u16 = if bit_depth == 32 { 3 } else { 1 };
    let num_samples = pcm.len();
    let data_size = (num_samples * (bytes_per_sample as usize)) as u32;
    let block_align = num_channels * bytes_per_sample;
    let byte_rate = sample_rate * (block_align as u32);

    let mut buf = Vec::with_capacity(44 + data_size as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36u32.saturating_add(data_size)).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&audio_format.to_le_bytes());
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    if bit_depth == 32 {
        for &s in pcm {
            let v = if s.is_finite() { s } else { 0.0 };
            buf.extend_from_slice(&v.to_le_bytes());
        }
    } else {
        let mut rand = if options.dither.unwrap_or(false) {
            Some(MulberryPrng::new(0x243f6a88 ^ (num_samples as u32)))
        } else {
            None
        };
        for &raw in pcm {
            let clamped = if raw.is_nan() {
                0.0
            } else {
                (raw as f64).clamp(-1.0, 1.0)
            };
            let mut scaled = clamped * 32767.0;
            if let Some(ref mut r) = rand {
                scaled += (r.next_f64() - r.next_f64()) * 0.5;
            }
            let q_f = if scaled >= 0.0 {
                scaled.round()
            } else {
                -((-scaled).round())
            };
            let q = (q_f as i32).clamp(-32768, 32767) as i16;
            buf.extend_from_slice(&q.to_le_bytes());
        }
    }

    Ok(buf)
}

pub fn decode_wav_mono_f32(wav_bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if wav_bytes.len() < 44 {
        return Err("WAV buffer too short (< 44 bytes)".to_string());
    }
    if &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err("Invalid RIFF/WAVE header".to_string());
    }

    let mut pos = 12usize;
    let mut fmt_code: Option<u16> = None;
    let mut channels: u16 = 1;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            wav_bytes[pos + 4],
            wav_bytes[pos + 5],
            wav_bytes[pos + 6],
            wav_bytes[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(chunk_len).min(wav_bytes.len());

        if chunk_id == b"fmt " {
            if body_end - body_start < 16 {
                return Err("Malformed WAV fmt chunk".to_string());
            }
            let b = &wav_bytes[body_start..body_end];
            let raw_fmt = u16::from_le_bytes([b[0], b[1]]);
            channels = u16::from_le_bytes([b[2], b[3]]);
            sample_rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            bits_per_sample = u16::from_le_bytes([b[14], b[15]]);
            if raw_fmt == 0xFFFE && b.len() >= 40 {
                fmt_code = Some(u16::from_le_bytes([b[24], b[25]]));
            } else {
                fmt_code = Some(raw_fmt);
            }
        } else if chunk_id == b"data" {
            data_slice = Some(&wav_bytes[body_start..body_end]);
            break;
        }

        let padded = if chunk_len % 2 == 1 {
            chunk_len.saturating_add(1)
        } else {
            chunk_len
        };
        pos = body_start.saturating_add(padded);
    }

    let fmt = fmt_code.ok_or_else(|| "Missing WAV fmt chunk".to_string())?;
    let data = data_slice.ok_or_else(|| "Missing WAV data chunk".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("Invalid WAV channel count or sample rate".to_string());
    }
    let ch = channels as usize;
    let bytes_per_sample = (bits_per_sample as usize) / 8;
    if bytes_per_sample == 0 {
        return Err(format!("Unsupported WAV bitsPerSample: {}", bits_per_sample));
    }
    let frame_bytes = ch * bytes_per_sample;
    let num_frames = data.len() / frame_bytes;
    let mut out = Vec::with_capacity(num_frames);
    let inv_ch = 1.0f32 / (ch as f32);

    for f in 0..num_frames {
        let base = f * frame_bytes;
        let mut acc = 0.0f32;
        for c in 0..ch {
            let off = base + c * bytes_per_sample;
            let sample = match (fmt, bits_per_sample) {
                (1, 8) => ((data[off] as f32) - 128.0) / 128.0,
                (1, 16) => {
                    let v = i16::from_le_bytes([data[off], data[off + 1]]);
                    (v as f32) / 32768.0
                }
                (1, 24) => {
                    let b0 = data[off] as i32;
                    let b1 = (data[off + 1] as i32) << 8;
                    let b2 = ((data[off + 2] as i8) as i32) << 16;
                    ((b0 | b1 | b2) as f32) / 8388608.0
                }
                (1, 32) => {
                    let v = i32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                    (v as f32) / 2147483648.0
                }
                (3, 32) => {
                    let v = f32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                    if v.is_finite() { v } else { 0.0 }
                }
                (3, 64) => {
                    if off + 8 <= data.len() {
                        let v = f64::from_le_bytes([
                            data[off],
                            data[off + 1],
                            data[off + 2],
                            data[off + 3],
                            data[off + 4],
                            data[off + 5],
                            data[off + 6],
                            data[off + 7],
                        ]);
                        if v.is_finite() { v as f32 } else { 0.0 }
                    } else {
                        0.0
                    }
                }
                _ => {
                    return Err(format!(
                        "Unsupported WAV format={} bits={}",
                        fmt, bits_per_sample
                    ));
                }
            };
            acc += sample;
        }
        out.push(acc * inv_ch);
    }

    Ok((out, sample_rate))
}

#[derive(Clone)]
struct RawInterval {
    start: f64,
    end: f64,
    text: String,
}

fn round_time(t: f64) -> f64 {
    if !t.is_finite() {
        return 0.0;
    }
    let r = (t * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

fn escape_praat(s: &str) -> String {
    s.replace('\0', "").replace('"', "\"\"")
}

fn normalize_intervals(raw: &[RawInterval], xmin: f64, xmax: f64) -> Vec<RawInterval> {
    let mut candidates: Vec<RawInterval> = raw
        .iter()
        .filter_map(|b| {
            if !b.start.is_finite() || !b.end.is_finite() {
                return None;
            }
            let s = round_time(b.start.clamp(xmin, xmax));
            let e = round_time(b.end.clamp(xmin, xmax));
            if e > s + 1e-7 {
                Some(RawInterval {
                    start: s,
                    end: e,
                    text: b.text.clone(),
                })
            } else {
                None
            }
        })
        .collect();

    candidates.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.end.partial_cmp(&b.end).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut out: Vec<RawInterval> = Vec::new();
    let mut cursor = xmin;
    let snap_eps = 1e-5;

    for item in candidates {
        let mut s = item.start;
        let mut e = item.end;
        if (s - cursor).abs() <= snap_eps {
            s = cursor;
        } else if s > cursor {
            out.push(RawInterval {
                start: cursor,
                end: s,
                text: String::new(),
            });
            cursor = s;
        } else {
            s = cursor;
        }
        if (xmax - e).abs() <= snap_eps {
            e = xmax;
        }
        if e > s + 1e-7 {
            out.push(RawInterval {
                start: s,
                end: e,
                text: item.text,
            });
            cursor = e;
        }
    }

    if out.is_empty() {
        return vec![RawInterval {
            start: xmin,
            end: xmax,
            text: String::new(),
        }];
    }

    if cursor < xmax {
        if xmax - cursor <= snap_eps {
            if let Some(last) = out.last_mut() {
                last.end = xmax;
            }
        } else {
            out.push(RawInterval {
                start: cursor,
                end: xmax,
                text: String::new(),
            });
        }
    }

    out[0].start = xmin;
    for i in 1..out.len() {
        out[i].start = out[i - 1].end;
    }
    if let Some(last) = out.last_mut() {
        last.end = xmax;
    }
    out
}

fn render_textgrid(
    duration: f64,
    units: &[RawInterval],
    phones: &[GroundTruthPhone],
    events: &[GroundTruthEvent],
    options: &TextGridExportOptions,
) -> String {
    let xmin = round_time(options.xmin.unwrap_or(0.0));
    let mut max_obs = xmin.max(xmin + duration.max(0.0));
    for u in units {
        if u.end.is_finite() && u.end > max_obs {
            max_obs = u.end;
        }
    }
    let raw_phones: Vec<RawInterval> = phones
        .iter()
        .map(|p| RawInterval {
            start: p.xmin,
            end: p.xmax,
            text: p.text.clone(),
        })
        .collect();
    for p in &raw_phones {
        if p.end.is_finite() && p.end > max_obs {
            max_obs = p.end;
        }
    }
    for ev in events {
        if ev.t.is_finite() && ev.t > max_obs {
            max_obs = ev.t;
        }
    }
    let mut xmax = round_time(options.xmax.unwrap_or(max_obs));
    if xmax <= xmin {
        xmax = round_time(xmin + 0.001);
    }

    let syl_name = options.syllable_tier_name.as_deref().unwrap_or("syllables");
    let phone_name = options.phone_tier_name.as_deref().unwrap_or("phones");
    let event_name = options.event_tier_name.as_deref().unwrap_or("events");

    let unit_ivs = normalize_intervals(units, xmin, xmax);
    let phone_ivs = normalize_intervals(&raw_phones, xmin, xmax);

    let include_events = options.include_events_tier.unwrap_or(false) && !events.is_empty();
    let mut pts: Vec<(f64, String)> = Vec::new();
    if include_events {
        let mut raw_pts: Vec<(f64, String)> = events
            .iter()
            .filter(|e| e.t.is_finite())
            .map(|e| (round_time(e.t.clamp(xmin, xmax)), e.label.clone()))
            .collect();
        raw_pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (t, mark) in raw_pts {
            if let Some(last) = pts.last_mut() {
                if (t - last.0).abs() <= 1e-7 {
                    if !mark.is_empty() && mark != last.1 {
                        if last.1.is_empty() {
                            last.1 = mark;
                        } else {
                            last.1 = format!("{} / {}", last.1, mark);
                        }
                    }
                    continue;
                }
            }
            pts.push((t, mark));
        }
    }

    let tier_count = if include_events { 3 } else { 2 };
    let mut lines = vec![
        "File type = \"ooTextFile\"".to_string(),
        "Object class = \"TextGrid\"".to_string(),
        String::new(),
        format!("xmin = {}", xmin),
        format!("xmax = {}", xmax),
        "tiers? <exists>".to_string(),
        format!("size = {}", tier_count),
        "item []:".to_string(),
    ];

    let mut push_tier = |idx: usize, name: &str, ivs: &[RawInterval]| {
        lines.push(format!("    item [{}]:", idx));
        lines.push("        class = \"IntervalTier\"".to_string());
        lines.push(format!("        name = \"{}\"", escape_praat(name)));
        lines.push(format!("        xmin = {}", xmin));
        lines.push(format!("        xmax = {}", xmax));
        lines.push(format!("        intervals: size = {}", ivs.len()));
        for (i, iv) in ivs.iter().enumerate() {
            lines.push(format!("        intervals [{}]:", i + 1));
            lines.push(format!("            xmin = {}", iv.start));
            lines.push(format!("            xmax = {}", iv.end));
            lines.push(format!("            text = \"{}\"", escape_praat(&iv.text)));
        }
    };

    push_tier(1, syl_name, &unit_ivs);
    push_tier(2, phone_name, &phone_ivs);

    if include_events {
        lines.push("    item [3]:".to_string());
        lines.push("        class = \"TextTier\"".to_string());
        lines.push(format!("        name = \"{}\"", escape_praat(event_name)));
        lines.push(format!("        xmin = {}", xmin));
        lines.push(format!("        xmax = {}", xmax));
        lines.push(format!("        points: size = {}", pts.len()));
        for (i, (num, mark)) in pts.iter().enumerate() {
            lines.push(format!("        points [{}]:", i + 1));
            lines.push(format!("            number = {}", num));
            lines.push(format!("            mark = \"{}\"", escape_praat(mark)));
        }
    }

    format!("{}\n", lines.join("\n"))
}

fn render_tsv(units: &[RawInterval], phones: &[GroundTruthPhone], options: &TsvExportOptions) -> String {
    let use_units = options.tier.as_deref() == Some("units");
    let include_empty = options.include_empty.unwrap_or(false);
    let raw: Vec<RawInterval> = if use_units {
        units.to_vec()
    } else if !phones.is_empty() {
        phones
            .iter()
            .map(|p| RawInterval {
                start: p.xmin,
                end: p.xmax,
                text: p.text.clone(),
            })
            .collect()
    } else {
        units.to_vec()
    };

    let mut extracted: Vec<RawInterval> = raw
        .into_iter()
        .filter_map(|b| {
            let s = round_time(b.start);
            let e = round_time(b.end);
            if e <= s + 1e-7 {
                return None;
            }
            let clean: String = b
                .text
                .chars()
                .map(|c| {
                    if matches!(c, '\t' | '\r' | '\n' | '\0') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect::<String>()
                .trim()
                .to_string();
            if !include_empty && clean.is_empty() {
                return None;
            }
            Some(RawInterval {
                start: s,
                end: e,
                text: clean,
            })
        })
        .collect();

    extracted.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.end.partial_cmp(&b.end).unwrap_or(std::cmp::Ordering::Equal))
    });

    if extracted.is_empty() {
        return String::new();
    }
    let rows: Vec<String> = extracted
        .into_iter()
        .map(|iv| format!("{:.6}\t{:.6}\t{}", iv.start, iv.end, iv.text))
        .collect();
    format!("{}\n", rows.join("\n"))
}

pub fn ground_truth_to_textgrid(gt: &GroundTruth, options: TextGridExportOptions) -> String {
    let units: Vec<RawInterval> = gt
        .syllables
        .iter()
        .map(|s| RawInterval {
            start: s.xmin,
            end: s.xmax,
            text: if !s.text.is_empty() {
                s.text.clone()
            } else {
                s.pinyin.clone()
            },
        })
        .collect();
    render_textgrid(gt.duration, &units, &gt.phones, &gt.events, &options)
}

pub fn singing_ground_truth_to_textgrid(
    gt: &SingingGroundTruth,
    options: TextGridExportOptions,
) -> String {
    let units: Vec<RawInterval> = gt
        .syllables
        .iter()
        .map(|s| RawInterval {
            start: s.xmin,
            end: s.xmax,
            text: if !s.text.is_empty() {
                s.text.clone()
            } else {
                s.phonetic.clone()
            },
        })
        .collect();
    render_textgrid(gt.duration, &units, &gt.phones, &gt.events, &options)
}

pub fn ground_truth_to_tsv(gt: &GroundTruth, options: TsvExportOptions) -> String {
    let units: Vec<RawInterval> = gt
        .syllables
        .iter()
        .map(|s| RawInterval {
            start: s.xmin,
            end: s.xmax,
            text: if !s.text.is_empty() {
                s.text.clone()
            } else {
                s.pinyin.clone()
            },
        })
        .collect();
    render_tsv(&units, &gt.phones, &options)
}

pub fn singing_ground_truth_to_tsv(gt: &SingingGroundTruth, options: TsvExportOptions) -> String {
    let units: Vec<RawInterval> = gt
        .syllables
        .iter()
        .map(|s| RawInterval {
            start: s.xmin,
            end: s.xmax,
            text: if !s.text.is_empty() {
                s.text.clone()
            } else {
                s.phonetic.clone()
            },
        })
        .collect();
    render_tsv(&units, &gt.phones, &options)
}
