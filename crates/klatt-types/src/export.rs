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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LrcExportOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    pub enhanced_word_tags: bool,
    pub line_gap_sec: f64,
}

impl Default for LrcExportOptions {
    fn default() -> Self {
        Self {
            title: None,
            artist: None,
            enhanced_word_tags: false,
            line_gap_sec: 0.45,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AssExportOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    pub line_gap_sec: f64,
}

impl Default for AssExportOptions {
    fn default() -> Self {
        Self {
            title: None,
            font_name: None,
            font_size: None,
            line_gap_sec: 0.45,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WavHeaderLayout {
    block_align: u16,
    byte_rate: u32,
    data_size: u32,
    riff_chunk_size: u32,
    total_len: usize,
}

fn compute_wav_header_layout(
    num_frames: usize,
    num_channels: u16,
    bytes_per_sample: u16,
    sample_rate: u32,
) -> Result<WavHeaderLayout, String> {
    let block_align = num_channels
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| "WAV blockAlign overflow".to_string())?;
    let data_size_usize = num_frames
        .checked_mul(block_align as usize)
        .ok_or_else(|| "WAV PCM data size overflow".to_string())?;
    let data_size = u32::try_from(data_size_usize)
        .map_err(|_| format!("WAV data chunk exceeds 4 GiB RIFF limit ({data_size_usize} bytes)"))?;
    let riff_chunk_size = 36u32
        .checked_add(data_size)
        .ok_or_else(|| format!("WAV RIFF chunk size overflow (data_size={data_size})"))?;
    let total_len = 44usize
        .checked_add(data_size as usize)
        .ok_or_else(|| "WAV output buffer length overflow".to_string())?;
    let byte_rate = sample_rate
        .checked_mul(block_align as u32)
        .ok_or_else(|| {
            format!(
                "WAV byteRate overflow for sampleRate={sample_rate}, blockAlign={block_align}"
            )
        })?;

    Ok(WavHeaderLayout {
        block_align,
        byte_rate,
        data_size,
        riff_chunk_size,
        total_len,
    })
}

fn max_stereo_16bit_riff_frames() -> usize {
    const BLOCK_ALIGN: usize = 4;
    let max_riff_data = (u32::MAX - 36) as usize;
    let max_buf_data = usize::MAX - 44;
    max_riff_data.min(max_buf_data) / BLOCK_ALIGN
}

#[inline]
fn quantize_pcm_i16(raw: f32, prng: &mut Option<MulberryPrng>) -> i16 {
    let clamped = if !raw.is_finite() {
        0.0
    } else {
        (raw as f64).clamp(-1.0, 1.0)
    };
    let mut scaled = clamped * 32767.0;
    if let Some(ref mut r) = prng {
        scaled += r.next_f64() - r.next_f64();
    }
    let q_f = if scaled >= 0.0 {
        scaled.round()
    } else {
        -((-scaled).round())
    };
    (q_f as i32).clamp(-32768, 32767) as i16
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
    let layout = compute_wav_header_layout(num_samples, num_channels, bytes_per_sample, sample_rate)?;

    let mut buf = Vec::new();
    buf.try_reserve_exact(layout.total_len)
        .map_err(|e| format!("Failed to allocate WAV buffer ({} bytes): {e}", layout.total_len))?;
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&layout.riff_chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&audio_format.to_le_bytes());
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&layout.byte_rate.to_le_bytes());
    buf.extend_from_slice(&layout.block_align.to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&layout.data_size.to_le_bytes());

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
            let q = quantize_pcm_i16(raw, &mut rand);
            buf.extend_from_slice(&q.to_le_bytes());
        }
    }

    Ok(buf)
}

/// Checked stereo 16-bit WAV encoder returning `Err` on invalid sample rate or 32-bit RIFF overflow.
pub fn try_encode_wav_stereo(
    left: &[f32],
    right: &[f32],
    sample_rate: u32,
    dither: bool,
) -> Result<Vec<u8>, String> {
    if sample_rate == 0 {
        return Err("Invalid WAV sampleRate: 0".to_string());
    }
    let num_channels: u16 = 2;
    let bit_depth: u16 = 16;
    let bytes_per_sample: u16 = 2;
    let audio_format: u16 = 1;
    let num_frames = left.len().max(right.len());
    let layout = compute_wav_header_layout(num_frames, num_channels, bytes_per_sample, sample_rate)?;

    let mut buf = Vec::new();
    buf.try_reserve_exact(layout.total_len)
        .map_err(|e| format!("Failed to allocate WAV buffer ({} bytes): {e}", layout.total_len))?;
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&layout.riff_chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&audio_format.to_le_bytes());
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&layout.byte_rate.to_le_bytes());
    buf.extend_from_slice(&layout.block_align.to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&layout.data_size.to_le_bytes());

    let mut rand = if dither {
        Some(MulberryPrng::new(0x243f6a88 ^ (num_frames as u32)))
    } else {
        None
    };

    for i in 0..num_frames {
        let l = left.get(i).copied().unwrap_or(0.0);
        let r = right.get(i).copied().unwrap_or(0.0);
        buf.extend_from_slice(&quantize_pcm_i16(l, &mut rand).to_le_bytes());
        buf.extend_from_slice(&quantize_pcm_i16(r, &mut rand).to_le_bytes());
    }

    Ok(buf)
}

/// Encode stereo floating-point PCM channels into a standard 16-bit 2-channel interleaved RIFF WAVE buffer,
/// with optional deterministic `MulberryPrng` TPDF dithering.
pub fn encode_wav_stereo(left: &[f32], right: &[f32], sample_rate: u32, dither: bool) -> Vec<u8> {
    let sr = if sample_rate == 0 { 24000 } else { sample_rate };
    let num_channels: u16 = 2;
    let bit_depth: u16 = 16;
    let bytes_per_sample: u16 = 2;
    let audio_format: u16 = 1;
    let block_align = num_channels * bytes_per_sample;
    let num_frames = left.len().max(right.len()).min(max_stereo_16bit_riff_frames());
    let data_size = (num_frames as u32)
        .checked_mul(block_align as u32)
        .expect("capped stereo frame count fits in RIFF data chunk");
    let riff_chunk_size = 36u32
        .checked_add(data_size)
        .expect("capped stereo data size fits in RIFF chunk");
    let byte_rate = sr.saturating_mul(block_align as u32);

    let mut buf = Vec::with_capacity(44 + data_size as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&audio_format.to_le_bytes());
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sr.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    let mut rand = if dither {
        Some(MulberryPrng::new(0x243f6a88 ^ (num_frames as u32)))
    } else {
        None
    };

    for i in 0..num_frames {
        let l = left.get(i).copied().unwrap_or(0.0);
        let r = right.get(i).copied().unwrap_or(0.0);
        buf.extend_from_slice(&quantize_pcm_i16(l, &mut rand).to_le_bytes());
        buf.extend_from_slice(&quantize_pcm_i16(r, &mut rand).to_le_bytes());
    }

    buf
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
    let scaled = t * 1e6;
    if !scaled.is_finite() {
        return t;
    }
    let r = scaled.round() / 1e6;
    if !r.is_finite() {
        return t;
    }
    if r == 0.0 { 0.0 } else { r }
}

fn ensure_valid_time_bounds(xmin: f64, xmax: f64) -> (f64, f64) {
    if xmin.is_finite() && xmax.is_finite() && xmin < xmax {
        return (xmin, xmax);
    }
    if xmin.is_finite() {
        let bumped = round_time(xmin + 0.001);
        if bumped.is_finite() && bumped > xmin {
            return (xmin, bumped);
        }
    }
    (0.0, 0.001)
}

fn escape_praat(s: &str) -> String {
    s.replace('\0', "").replace('"', "\"\"")
}

fn normalize_intervals(raw: &[RawInterval], xmin: f64, xmax: f64) -> Vec<RawInterval> {
    let (xmin, xmax) = ensure_valid_time_bounds(xmin, xmax);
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
    let safe_duration = if duration.is_finite() && duration > 0.0 {
        duration
    } else {
        0.0
    };
    let mut max_obs = xmin.max(safe_duration);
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
    let xmax = round_time(options.xmax.unwrap_or(max_obs));
    let (xmin, xmax) = ensure_valid_time_bounds(xmin, xmax);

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
    let include_empty = options.include_empty.unwrap_or(false);
    let phones_to_raw = |phones: &[GroundTruthPhone]| -> Vec<RawInterval> {
        phones
            .iter()
            .map(|p| RawInterval {
                start: p.xmin,
                end: p.xmax,
                text: p.text.clone(),
            })
            .collect()
    };
    let raw: Vec<RawInterval> = match options.tier.as_deref() {
        Some(tier) => match tier.trim().to_ascii_lowercase().as_str() {
            "phones" => phones_to_raw(phones),
            "units" | "syllables" | "notes" | "moras" | "words" => units.to_vec(),
            _ => return String::new(),
        },
        None => {
            if !phones.is_empty() {
                phones_to_raw(phones)
            } else {
                units.to_vec()
            }
        }
    };

    let mut extracted: Vec<RawInterval> = raw
        .into_iter()
        .filter_map(|b| {
            if !b.start.is_finite() || !b.end.is_finite() {
                return None;
            }
            let s = round_time(b.start.max(0.0));
            let e = round_time(b.end.max(0.0));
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

fn speech_syllable_label(s: &crate::ground_truth::GroundTruthSyllable) -> String {
    if !s.text.is_empty() {
        s.text.clone()
    } else if !s.pinyin.is_empty() {
        s.pinyin.clone()
    } else if let Some(ph) = s.phonetic.as_deref().filter(|v| !v.is_empty()) {
        ph.to_string()
    } else if let Some(rom) = s.romaji.as_deref().filter(|v| !v.is_empty()) {
        rom.to_string()
    } else if let Some(w) = s.word.as_deref().filter(|v| !v.is_empty()) {
        w.to_string()
    } else {
        String::new()
    }
}

pub fn ground_truth_to_textgrid(gt: &GroundTruth, options: TextGridExportOptions) -> String {
    let units: Vec<RawInterval> = gt
        .syllables
        .iter()
        .map(|s| RawInterval {
            start: s.xmin,
            end: s.xmax,
            text: speech_syllable_label(s),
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
            text: speech_syllable_label(s),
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

#[derive(Clone)]
struct RawKaraokeSyllable {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Clone)]
struct KaraokeSyllable {
    start_cs: u64,
    end_cs: u64,
    text: String,
}

#[derive(Clone)]
struct KaraokeLine {
    start_cs: u64,
    end_cs: u64,
    syllables: Vec<KaraokeSyllable>,
}

fn sanitize_karaoke_text(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_ass_font_name(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() || c == ',' { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sanitize_lrc_metadata(raw: &str) -> String {
    sanitize_karaoke_text(raw)
        .replace('[', "(")
        .replace(']', ")")
}

fn sanitize_lrc_lyric(raw: &str) -> String {
    raw.replace('[', "(")
        .replace(']', ")")
        .replace('<', "(")
        .replace('>', ")")
}

fn sec_to_cs(sec: f64) -> u64 {
    let clamped = if sec.is_finite() && sec > 0.0 { sec } else { 0.0 };
    (clamped * 100.0).round() as u64
}

fn is_cjk_or_kana(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0xAC00..=0xD7AF
    )
}

fn needs_word_space(prev: &str, next: &str) -> bool {
    let Some(last_ch) = prev.chars().last() else {
        return false;
    };
    let Some(first_ch) = next.chars().next() else {
        return false;
    };
    if last_ch.is_whitespace() || first_ch.is_whitespace() {
        return false;
    }
    if matches!(first_ch, ',' | '.' | '!' | '?' | ';' | ':' | ')' | ']' | '，' | '。' | '！' | '？') {
        return false;
    }
    if last_ch == '-' || first_ch == '-' {
        return false;
    }
    !(is_cjk_or_kana(last_ch) && is_cjk_or_kana(first_ch))
}

fn quantize_karaoke_line(raw_line: Vec<RawKaraokeSyllable>) -> Option<KaraokeLine> {
    let first = raw_line.first()?;
    let line_start_cs = sec_to_cs(first.start);
    let mut cursor_cs = line_start_cs;
    let mut max_end_cs = line_start_cs;
    let mut syllables = Vec::with_capacity(raw_line.len());

    for syl in raw_line {
        let raw_start_cs = sec_to_cs(syl.start);
        let raw_end_cs = sec_to_cs(syl.end).max(raw_start_cs);
        let start_cs = raw_start_cs.max(cursor_cs);
        let end_cs = raw_end_cs.max(start_cs);
        cursor_cs = end_cs;
        if end_cs > max_end_cs {
            max_end_cs = end_cs;
        }
        syllables.push(KaraokeSyllable {
            start_cs,
            end_cs,
            text: syl.text,
        });
    }

    Some(KaraokeLine {
        start_cs: line_start_cs,
        end_cs: max_end_cs,
        syllables,
    })
}

fn group_karaoke_lines(gt: &SingingGroundTruth, line_gap_sec: f64) -> Vec<KaraokeLine> {
    let gap_threshold = if line_gap_sec.is_finite() && line_gap_sec > 0.0 {
        line_gap_sec
    } else {
        0.45
    };

    let mut ordered: Vec<(f64, f64, &crate::ground_truth::SingingNoteGroundTruth)> = gt
        .syllables
        .iter()
        .map(|note| {
            let start = if note.beat_time.is_finite() && note.beat_time >= 0.0 {
                note.beat_time
            } else if note.xmin.is_finite() && note.xmin >= 0.0 {
                note.xmin
            } else {
                0.0
            };
            let end = if note.xmax.is_finite() && note.xmax > start {
                note.xmax
            } else {
                start + 0.05
            };
            (start, end, note)
        })
        .collect();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut raw_lines: Vec<Vec<RawKaraokeSyllable>> = Vec::new();
    let mut cur_line: Vec<RawKaraokeSyllable> = Vec::new();
    let mut last_end: Option<f64> = None;

    for (start, end, note) in ordered {
        if note.is_rest {
            let rest_dur = (end - start).max(0.0);
            let t_low = note.text.trim().to_ascii_lowercase();
            let is_breath_rest = matches!(t_low.as_str(), "breath" | "br" | "inhale" | "换气" | "吸气");
            if !cur_line.is_empty() && (rest_dur >= gap_threshold || is_breath_rest) {
                raw_lines.push(std::mem::take(&mut cur_line));
                last_end = None;
            }
            continue;
        }

        if let Some(prev_e) = last_end {
            if !cur_line.is_empty() && (start - prev_e) >= gap_threshold {
                raw_lines.push(std::mem::take(&mut cur_line));
                last_end = None;
            }
        }

        let raw_text = if !note.text.trim().is_empty() {
            note.text.as_str()
        } else {
            note.phonetic.as_str()
        };
        let clean = sanitize_karaoke_text(raw_text);

        if note.is_melisma || matches!(clean.as_str(), "-" | "~" | "_slur_") {
            if let Some(prev) = cur_line.last_mut() {
                if end > prev.end {
                    prev.end = end;
                }
                last_end = Some(last_end.map_or(prev.end, |le| le.max(prev.end)));
            }
            continue;
        }

        if clean.is_empty() {
            continue;
        }

        cur_line.push(RawKaraokeSyllable {
            start,
            end,
            text: clean,
        });
        last_end = Some(last_end.map_or(end, |le| le.max(end)));
    }

    if !cur_line.is_empty() {
        raw_lines.push(cur_line);
    }

    raw_lines
        .into_iter()
        .filter_map(quantize_karaoke_line)
        .collect()
}

fn format_lrc_timestamp_cs(total_cs: u64) -> String {
    let mins = total_cs / 6000;
    let secs = (total_cs % 6000) / 100;
    let cs = total_cs % 100;
    format!("{:02}:{:02}.{:02}", mins, secs, cs)
}

fn format_ass_timestamp_cs(total_cs: u64) -> String {
    let hours = total_cs / 360000;
    let mins = (total_cs % 360000) / 6000;
    let secs = (total_cs % 6000) / 100;
    let cs = total_cs % 100;
    format!("{}:{:02}:{:02}.{:02}", hours, mins, secs, cs)
}

fn escape_ass_text(s: &str) -> String {
    s.replace('\\', "\\\u{200B}")
        .replace('{', "(")
        .replace('}', ")")
}

/// Export `SingingGroundTruth` into standard (`[mm:ss.xx]`) or enhanced karaoke
/// (`[mm:ss.xx] <mm:ss.xx>word`) LRC lyrics format.
pub fn singing_ground_truth_to_lrc(
    gt: &SingingGroundTruth,
    opts: Option<&LrcExportOptions>,
) -> String {
    let default_opts = LrcExportOptions::default();
    let cfg = opts.unwrap_or(&default_opts);
    let mut out: Vec<String> = Vec::new();

    if let Some(title) = cfg
        .title
        .as_deref()
        .map(sanitize_lrc_metadata)
        .filter(|s| !s.is_empty())
    {
        out.push(format!("[ti:{title}]"));
    }
    if let Some(artist) = cfg
        .artist
        .as_deref()
        .map(sanitize_lrc_metadata)
        .filter(|s| !s.is_empty())
    {
        out.push(format!("[ar:{artist}]"));
    }

    let lines = group_karaoke_lines(gt, cfg.line_gap_sec);
    for line in lines {
        if line.syllables.is_empty() {
            continue;
        }
        let line_ts = format_lrc_timestamp_cs(line.start_cs);
        if cfg.enhanced_word_tags {
            let mut body = String::new();
            let mut prev_text: Option<String> = None;
            let mut prev_end_cs: Option<u64> = None;
            for syl in &line.syllables {
                let lyric = sanitize_lrc_lyric(&syl.text);
                if let Some(pe) = prev_end_cs {
                    if syl.start_cs > pe {
                        body.push('<');
                        body.push_str(&format_lrc_timestamp_cs(pe));
                        body.push('>');
                    }
                }
                if let Some(pt) = prev_text.as_deref() {
                    if needs_word_space(pt, &lyric) {
                        body.push(' ');
                    }
                }
                body.push('<');
                body.push_str(&format_lrc_timestamp_cs(syl.start_cs));
                body.push('>');
                body.push_str(&lyric);
                prev_text = Some(lyric);
                prev_end_cs = Some(syl.end_cs);
            }
            body.push('<');
            body.push_str(&format_lrc_timestamp_cs(line.end_cs));
            body.push('>');
            out.push(format!("[{line_ts}] {body}"));
        } else {
            let mut body = String::new();
            let mut prev_text: Option<String> = None;
            for syl in &line.syllables {
                let lyric = sanitize_lrc_lyric(&syl.text);
                if let Some(pt) = prev_text.as_deref() {
                    if needs_word_space(pt, &lyric) {
                        body.push(' ');
                    }
                }
                body.push_str(&lyric);
                prev_text = Some(lyric);
            }
            out.push(format!("[{line_ts}]{body}"));
        }
    }

    if out.is_empty() {
        String::new()
    } else {
        format!("{}\n", out.join("\n"))
    }
}

/// Export `SingingGroundTruth` into Advanced SubStation Alpha (`.ass`) karaoke subtitles
/// with exact centisecond `{\k<cs>}` syllable timing tags.
pub fn singing_ground_truth_to_ass(
    gt: &SingingGroundTruth,
    opts: Option<&AssExportOptions>,
) -> String {
    let default_opts = AssExportOptions::default();
    let cfg = opts.unwrap_or(&default_opts);
    let title = cfg
        .title
        .as_deref()
        .map(sanitize_karaoke_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "klatt-lf-synth Karaoke".to_string());
    let font_name = cfg
        .font_name
        .as_deref()
        .map(sanitize_ass_font_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Noto Sans CJK SC".to_string());
    let font_size = cfg.font_size.unwrap_or(56).clamp(12, 240);

    let mut out = vec![
        "[Script Info]".to_string(),
        format!("Title: {title}"),
        "ScriptType: v4.00+".to_string(),
        "WrapStyle: 0".to_string(),
        "ScaledBorderAndShadow: yes".to_string(),
        "PlayResX: 1920".to_string(),
        "PlayResY: 1080".to_string(),
        String::new(),
        "[V4+ Styles]".to_string(),
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding".to_string(),
        format!(
            "Style: Default,{font_name},{font_size},&H00FFFFFF,&H0000FFFF,&H00000000,&H64000000,-1,0,0,0,100,100,0,0,1,2,1,2,40,40,48,1"
        ),
        String::new(),
        "[Events]".to_string(),
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text".to_string(),
    ];

    let lines = group_karaoke_lines(gt, cfg.line_gap_sec);
    for line in lines {
        if line.syllables.is_empty() {
            continue;
        }
        let mut text = String::new();
        let mut cursor_cs = line.start_cs;

        for (idx, syl) in line.syllables.iter().enumerate() {
            if syl.start_cs > cursor_cs {
                let gap_cs = syl.start_cs - cursor_cs;
                text.push_str(&format!("{{\\k{gap_cs}}}"));
                cursor_cs = syl.start_cs;
            }
            let dur_cs = syl.end_cs.saturating_sub(cursor_cs);
            let prefix = if idx > 0 && needs_word_space(&line.syllables[idx - 1].text, &syl.text) {
                " "
            } else {
                ""
            };
            text.push_str(&format!("{{\\k{dur_cs}}}{prefix}{}", escape_ass_text(&syl.text)));
            cursor_cs = syl.end_cs;
        }

        out.push(format!(
            "Dialogue: 0,{},{},Default,,0,0,0,karaoke,{}",
            format_ass_timestamp_cs(line.start_cs),
            format_ass_timestamp_cs(line.end_cs),
            text
        ));
    }

    format!("{}\n", out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_truth::{GroundTruthSyllable, SingingNoteGroundTruth};

    #[test]
    fn test_tsv_tier_aliases_and_empty_text_fallback() {
        let sgt = SingingGroundTruth {
            duration: 1.0,
            syllables: vec![SingingNoteGroundTruth {
                index: 0,
                xmin: 0.0,
                beat_time: 0.0,
                xmax: 1.0,
                text: String::new(),
                phonetic: "la".to_string(),
                midi: Some(69.0),
                f0_hz: 440.0,
                pre_utterance_sec: 0.0,
                is_melisma: false,
                is_rest: false,
            }],
            phones: vec![GroundTruthPhone {
                xmin: 0.0,
                xmax: 1.0,
                text: "a".to_string(),
                role: "vowel".to_string(),
            }],
            events: vec![],
        };

        let tg = singing_ground_truth_to_textgrid(&sgt, TextGridExportOptions::default());
        assert!(tg.contains("text = \"la\""), "TextGrid should fall back to phonetic when text is empty");

        for alias in ["units", "syllables", "notes"] {
            let tsv = singing_ground_truth_to_tsv(
                &sgt,
                TsvExportOptions {
                    tier: Some(alias.to_string()),
                    include_empty: Some(false),
                },
            );
            assert!(
                tsv.contains("\tla\n"),
                "TSV tier={alias} should export unit tier with phonetic fallback, got: {tsv}"
            );
        }

        let gt = GroundTruth {
            duration: 0.5,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: 0.5,
                text: String::new(),
                pinyin: String::new(),
                phonetic: Some("sa".to_string()),
                ..Default::default()
            }],
            phones: vec![],
            events: vec![],
            target_guide: Default::default(),
        };
        let gt_tg = ground_truth_to_textgrid(&gt, TextGridExportOptions::default());
        assert!(gt_tg.contains("text = \"sa\""));
    }

    #[test]
    fn test_encode_wav_stereo_header_and_channels() {
        let left = vec![0.0f32, 0.5, -0.5, 0.25];
        let right = vec![0.25f32, -0.25, 0.5];
        let wav = encode_wav_stereo(&left, &right, 44100, false);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2); // 2 channels
        assert_eq!(u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]), 44100);
        assert_eq!(u16::from_le_bytes([wav[32], wav[33]]), 4); // block_align = 2 * 2
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16); // bit_depth = 16
        assert_eq!(wav.len(), 44 + 4 * 4);

        // Verify deterministic TPDF dither
        let wav_d1 = encode_wav_stereo(&left, &right, 44100, true);
        let wav_d2 = encode_wav_stereo(&left, &right, 44100, true);
        assert_eq!(wav_d1, wav_d2);
    }

    #[test]
    fn test_singing_ground_truth_to_lrc_and_ass() {
        let sgt = SingingGroundTruth {
            duration: 3.0,
            syllables: vec![
                SingingNoteGroundTruth {
                    index: 0,
                    xmin: 0.10,
                    beat_time: 0.15,
                    xmax: 0.65,
                    text: "好".to_string(),
                    phonetic: "hao3".to_string(),
                    midi: Some(64.0),
                    f0_hz: 329.63,
                    pre_utterance_sec: 0.05,
                    is_melisma: false,
                    is_rest: false,
                },
                SingingNoteGroundTruth {
                    index: 1,
                    xmin: 0.65,
                    beat_time: 0.65,
                    xmax: 1.15,
                    text: "-".to_string(),
                    phonetic: "hao3".to_string(),
                    midi: Some(67.0),
                    f0_hz: 392.0,
                    pre_utterance_sec: 0.0,
                    is_melisma: true,
                    is_rest: false,
                },
                SingingNoteGroundTruth {
                    index: 2,
                    xmin: 1.15,
                    beat_time: 1.15,
                    xmax: 1.65,
                    text: "花".to_string(),
                    phonetic: "hua1".to_string(),
                    midi: Some(69.0),
                    f0_hz: 440.0,
                    pre_utterance_sec: 0.0,
                    is_melisma: false,
                    is_rest: false,
                },
                SingingNoteGroundTruth {
                    index: 3,
                    xmin: 1.65,
                    beat_time: 1.65,
                    xmax: 2.20,
                    text: "breath".to_string(),
                    phonetic: String::new(),
                    midi: None,
                    f0_hz: 0.0,
                    pre_utterance_sec: 0.0,
                    is_melisma: false,
                    is_rest: true,
                },
                SingingNoteGroundTruth {
                    index: 4,
                    xmin: 2.20,
                    beat_time: 2.20,
                    xmax: 2.80,
                    text: "star".to_string(),
                    phonetic: "stɑɹ".to_string(),
                    midi: Some(67.0),
                    f0_hz: 392.0,
                    pre_utterance_sec: 0.0,
                    is_melisma: false,
                    is_rest: false,
                },
            ],
            phones: vec![],
            events: vec![],
        };

        let lrc_std = singing_ground_truth_to_lrc(
            &sgt,
            Some(&LrcExportOptions {
                title: Some("Jasmine".to_string()),
                artist: Some("Klatt".to_string()),
                enhanced_word_tags: false,
                line_gap_sec: 0.45,
            }),
        );
        assert!(lrc_std.contains("[ti:Jasmine]"));
        assert!(lrc_std.contains("[ar:Klatt]"));
        assert!(lrc_std.contains("[00:00.15]好花"));
        assert!(lrc_std.contains("[00:02.20]star"));

        let lrc_enh = singing_ground_truth_to_lrc(
            &sgt,
            Some(&LrcExportOptions {
                enhanced_word_tags: true,
                ..Default::default()
            }),
        );
        assert!(lrc_enh.contains("[00:00.15] <00:00.15>好<00:01.15>花<00:01.65>"));

        let ass = singing_ground_truth_to_ass(
            &sgt,
            Some(&AssExportOptions {
                title: Some("Jasmine".to_string()),
                font_name: Some("Arial".to_string()),
                font_size: Some(60),
                line_gap_sec: 0.45,
            }),
        );
        assert!(ass.contains("[Script Info]"));
        assert!(ass.contains("Title: Jasmine"));
        assert!(ass.contains("[V4+ Styles]"));
        assert!(ass.contains("Style: Default,Arial,60,"));
        assert!(ass.contains("[Events]"));
        assert!(ass.contains("Dialogue: 0,0:00:00.15,0:00:01.65,Default,,0,0,0,karaoke,{\\k100}好{\\k50}花"));
        assert!(ass.contains("Dialogue: 0,0:00:02.20,0:00:02.80,Default,,0,0,0,karaoke,{\\k60}star"));
    }

    #[test]
    fn test_encode_wav_sample_rate_overflow_returns_err() {
        let pcm = [0.0f32, 0.25, -0.25];
        let err16 = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some(u32::MAX),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .expect_err("sample_rate = u32::MAX with 16-bit WAV should overflow byte_rate");
        assert!(err16.contains("byteRate overflow"), "unexpected error: {err16}");

        let err16_edge = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some((u32::MAX / 2) + 1),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .expect_err("sample_rate = u32::MAX/2 + 1 with 16-bit WAV should overflow byte_rate");
        assert!(err16_edge.contains("byteRate overflow"));

        let err32 = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some((u32::MAX / 4) + 1),
                bit_depth: Some(32),
                dither: Some(false),
            },
        )
        .expect_err("sample_rate = u32::MAX/4 + 1 with 32-bit WAV should overflow byte_rate");
        assert!(err32.contains("byteRate overflow"));

        let max_valid_16 = u32::MAX / 2;
        let ok_wav = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some(max_valid_16),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .expect("max non-overflowing 16-bit sample_rate should succeed");
        let byte_rate = u32::from_le_bytes([ok_wav[28], ok_wav[29], ok_wav[30], ok_wav[31]]);
        assert_eq!(byte_rate, max_valid_16 * 2);
    }

    #[test]
    fn test_wav_16bit_tpdf_dither_full_2lsb_amplitude_and_clamping() {
        let silence = vec![0.0f32; 4096];

        // Mono 16-bit dithered silence must cross rounding thresholds to +1 and -1 LSB
        let mono_wav = encode_wav(
            &silence,
            WavEncodeOptions {
                sample_rate: Some(44100),
                bit_depth: Some(16),
                dither: Some(true),
            },
        )
        .expect("mono dithered silence should encode");
        assert_eq!(mono_wav.len(), 44 + silence.len() * 2);
        let mono_samples: Vec<i16> = mono_wav[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let pos_count = mono_samples.iter().filter(|&&v| v == 1).count();
        let neg_count = mono_samples.iter().filter(|&&v| v == -1).count();
        assert!(pos_count > 100, "expected substantial +1 LSB samples, got {pos_count}");
        assert!(neg_count > 100, "expected substantial -1 LSB samples, got {neg_count}");
        assert!(
            mono_samples.iter().all(|&v| (-1..=1).contains(&v)),
            "dithered silence samples must remain in [-1, 1]"
        );

        // Deterministic seeding produces identical bytes
        let mono_wav_repeat = encode_wav(
            &silence,
            WavEncodeOptions {
                sample_rate: Some(44100),
                bit_depth: Some(16),
                dither: Some(true),
            },
        )
        .expect("mono dithered silence repeat should encode");
        assert_eq!(mono_wav, mono_wav_repeat);

        // Stereo 16-bit dithered silence must also produce +1 and -1 LSB samples
        let stereo_wav = encode_wav_stereo(&silence, &silence, 44100, true);
        let try_stereo_wav =
            try_encode_wav_stereo(&silence, &silence, 44100, true).expect("stereo should encode");
        assert_eq!(stereo_wav, try_stereo_wav);
        assert_eq!(stereo_wav.len(), 44 + silence.len() * 4);
        let stereo_samples: Vec<i16> = stereo_wav[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let stereo_pos = stereo_samples.iter().filter(|&&v| v == 1).count();
        let stereo_neg = stereo_samples.iter().filter(|&&v| v == -1).count();
        assert!(stereo_pos > 200, "expected substantial stereo +1 LSB samples, got {stereo_pos}");
        assert!(stereo_neg > 200, "expected substantial stereo -1 LSB samples, got {stereo_neg}");
        assert!(
            stereo_samples.iter().all(|&v| (-1..=1).contains(&v)),
            "stereo dithered silence samples must remain in [-1, 1]"
        );

        // Full-scale +/-1.0 with full 2 LSB dither must stay clamped to [-32768, 32767] without wrap
        let full_scale: Vec<f32> = (0..1024)
            .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let fs_wav = encode_wav(
            &full_scale,
            WavEncodeOptions {
                sample_rate: Some(44100),
                bit_depth: Some(16),
                dither: Some(true),
            },
        )
        .expect("full-scale dithered WAV should encode");
        for (i, chunk) in fs_wav[44..].chunks_exact(2).enumerate() {
            let v = i16::from_le_bytes([chunk[0], chunk[1]]);
            if i % 2 == 0 {
                assert!(v >= 32766, "positive full-scale sample wrapped or drifted: {v}");
            } else {
                assert!(v <= -32766, "negative full-scale sample wrapped or drifted: {v}");
            }
        }
    }

    #[test]
    fn test_wav_non_finite_pcm_sanitized_consistently() {
        let pcm = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5, -0.5];

        // 16-bit mono (undithered)
        let wav16 = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some(24000),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .expect("16-bit mono WAV with non-finite samples should encode");
        let s16: Vec<i16> = wav16[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(s16[0], 0, "NaN must map to 0 in 16-bit mono");
        assert_eq!(s16[1], 0, "+Inf must map to 0 in 16-bit mono");
        assert_eq!(s16[2], 0, "-Inf must map to 0 in 16-bit mono");
        assert_eq!(s16[3], 16384);
        assert_eq!(s16[4], -16384);

        // 32-bit float mono
        let wav32 = encode_wav(
            &pcm,
            WavEncodeOptions {
                sample_rate: Some(24000),
                bit_depth: Some(32),
                dither: Some(false),
            },
        )
        .expect("32-bit float mono WAV with non-finite samples should encode");
        let s32: Vec<f32> = wav32[44..]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(s32, vec![0.0, 0.0, 0.0, 0.5, -0.5]);

        // 16-bit stereo (undithered)
        let left = [f32::INFINITY, f32::NAN, 0.5];
        let right = [f32::NEG_INFINITY, -0.5, f32::INFINITY];
        let stereo = encode_wav_stereo(&left, &right, 24000, false);
        let stereo_s: Vec<i16> = stereo[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(stereo_s, vec![0, 0, 0, -16384, 16384, 0]);
    }

    #[test]
    fn test_wav_riff_chunk_sizes_and_overflow_guards() {
        // Matching RIFF and data chunk sizes for mono and stereo
        let mono = encode_wav(
            &[0.0, 0.25, -0.25, 0.5],
            WavEncodeOptions {
                sample_rate: Some(48000),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .expect("mono WAV should encode");
        let mono_riff = u32::from_le_bytes([mono[4], mono[5], mono[6], mono[7]]);
        let mono_data = u32::from_le_bytes([mono[40], mono[41], mono[42], mono[43]]);
        assert_eq!(mono_data as usize, mono.len() - 44);
        assert_eq!(mono_riff as usize, mono.len() - 8);
        assert_eq!(mono_riff, 36 + mono_data);

        let stereo = encode_wav_stereo(&[0.0, 0.5, -0.5], &[0.25, -0.25], 48000, false);
        let stereo_riff = u32::from_le_bytes([stereo[4], stereo[5], stereo[6], stereo[7]]);
        let stereo_data = u32::from_le_bytes([stereo[40], stereo[41], stereo[42], stereo[43]]);
        assert_eq!(stereo_data as usize, stereo.len() - 44);
        assert_eq!(stereo_riff as usize, stereo.len() - 8);
        assert_eq!(stereo_riff, 36 + stereo_data);

        // Checked stereo helper rejects sample_rate == 0 and byteRate overflow
        let err_zero = try_encode_wav_stereo(&[0.0], &[0.0], 0, false)
            .expect_err("sample_rate == 0 must fail");
        assert!(err_zero.contains("sampleRate: 0"));

        let err_sr = try_encode_wav_stereo(&[0.0], &[0.0], (u32::MAX / 4) + 1, false)
            .expect_err("stereo byteRate overflow must fail");
        assert!(err_sr.contains("byteRate overflow"));

        // Oversized payload overflow checks via compute_wav_header_layout
        let max_stereo_frames = max_stereo_16bit_riff_frames();
        let ok_max = compute_wav_header_layout(max_stereo_frames, 2, 2, 44100)
            .expect("max stereo RIFF frame count must fit in 32-bit RIFF header");
        assert_eq!(ok_max.riff_chunk_size, 36 + ok_max.data_size);
        assert_eq!(ok_max.total_len, 44 + ok_max.data_size as usize);

        let err_riff = compute_wav_header_layout(max_stereo_frames + 1, 2, 2, 44100)
            .expect_err("frame count past RIFF limit must error");
        assert!(
            err_riff.contains("RIFF chunk size overflow") || err_riff.contains("4 GiB RIFF limit"),
            "unexpected error: {err_riff}"
        );

        let err_4gib = compute_wav_header_layout((u32::MAX as usize / 2) + 1, 1, 2, 44100)
            .expect_err("mono payload > 4 GiB must error");
        assert!(
            err_4gib.contains("4 GiB RIFF limit") || err_4gib.contains("data size overflow"),
            "unexpected error: {err_4gib}"
        );

        let err_mul = compute_wav_header_layout(usize::MAX, 1, 2, 44100)
            .expect_err("usize::MAX frames must overflow data size");
        assert!(err_mul.contains("data size overflow"));
    }

    #[test]
    fn test_round_time_and_render_textgrid_extreme_bounds() {
        assert_eq!(round_time(1e305), 1e305);
        assert!(round_time(1e305).is_finite());
        assert_eq!(round_time(-1e305), -1e305);
        assert_eq!(round_time(f64::NAN), 0.0);
        assert_eq!(round_time(f64::INFINITY), 0.0);

        let gt = GroundTruth {
            duration: 1.0,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: 0.5,
                text: "a".to_string(),
                pinyin: String::new(),
                ..Default::default()
            }],
            phones: vec![GroundTruthPhone {
                xmin: 0.0,
                xmax: 0.5,
                text: "a".to_string(),
                role: "vowel".to_string(),
            }],
            events: vec![GroundTruthEvent {
                t: 0.25,
                kind: "plosive".to_string(),
                label: "burst".to_string(),
            }],
            target_guide: Default::default(),
        };

        for opts in [
            TextGridExportOptions {
                xmin: Some(1e305),
                include_events_tier: Some(true),
                ..Default::default()
            },
            TextGridExportOptions {
                xmin: Some(f64::MAX),
                include_events_tier: Some(true),
                ..Default::default()
            },
            TextGridExportOptions {
                xmin: Some(f64::NAN),
                xmax: Some(f64::INFINITY),
                include_events_tier: Some(true),
                ..Default::default()
            },
            TextGridExportOptions {
                xmin: Some(10.0),
                xmax: Some(5.0),
                include_events_tier: Some(true),
                ..Default::default()
            },
        ] {
            let tg = ground_truth_to_textgrid(&gt, opts);
            assert!(tg.contains("Object class = \"TextGrid\""));
            assert!(!tg.contains("inf"));
            assert!(!tg.contains("NaN"));
        }

        // Direct normalize_intervals guard with inverted/non-finite bounds
        let ivs = normalize_intervals(
            &[RawInterval {
                start: 0.0,
                end: 0.5,
                text: "x".to_string(),
            }],
            f64::INFINITY,
            0.0,
        );
        assert_eq!(ivs.len(), 1);
        assert!(ivs[0].start.is_finite() && ivs[0].end.is_finite() && ivs[0].start < ivs[0].end);
    }

    #[test]
    fn test_normalize_intervals_gaps_overlaps_snapping_and_filtering() {
        // Empty input produces a single silent interval spanning [xmin, xmax]
        let empty = normalize_intervals(&[], 0.25, 1.25);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].start, 0.25);
        assert_eq!(empty[0].end, 1.25);
        assert_eq!(empty[0].text, "");

        // Unsorted, non-finite, zero-length, overlapping, and near-boundary intervals
        let raw = vec![
            RawInterval {
                start: f64::NAN,
                end: 0.5,
                text: "nan".to_string(),
            },
            RawInterval {
                start: 0.1,
                end: f64::INFINITY,
                text: "inf".to_string(),
            },
            RawInterval {
                start: 0.5,
                end: 0.5,
                text: "zero".to_string(),
            },
            RawInterval {
                start: 0.6,
                end: 0.4,
                text: "reversed".to_string(),
            },
            // Second valid interval placed before first to verify sorting; also overlaps with next
            RawInterval {
                start: 0.5,
                end: 0.8,
                text: "b".to_string(),
            },
            RawInterval {
                start: 0.2,
                end: 0.6,
                text: "a".to_string(),
            },
            // Within snap_eps (1e-5) of xmax = 1.0
            RawInterval {
                start: 0.800005,
                end: 0.999995,
                text: "c".to_string(),
            },
        ];

        let ivs = normalize_intervals(&raw, 0.0, 1.0);
        // Expected contiguous partition:
        // [0.0, 0.2] "" (leading gap)
        // [0.2, 0.6] "a"
        // [0.6, 0.8] "b" (overlap clamped to cursor = 0.6)
        // [0.8, 1.0] "c" (start snapped to 0.8, end snapped to 1.0)
        assert_eq!(ivs.len(), 4);
        assert_eq!((ivs[0].start, ivs[0].end, ivs[0].text.as_str()), (0.0, 0.2, ""));
        assert_eq!((ivs[1].start, ivs[1].end, ivs[1].text.as_str()), (0.2, 0.6, "a"));
        assert_eq!((ivs[2].start, ivs[2].end, ivs[2].text.as_str()), (0.6, 0.8, "b"));
        assert_eq!((ivs[3].start, ivs[3].end, ivs[3].text.as_str()), (0.8, 1.0, "c"));

        // Verify contiguity invariant
        for w in ivs.windows(2) {
            assert_eq!(w[0].end, w[1].start);
        }
    }

    #[test]
    fn test_escape_praat_and_textgrid_escaping() {
        assert_eq!(escape_praat("hello"), "hello");
        assert_eq!(escape_praat("say \"hi\""), "say \"\"hi\"\"");
        assert_eq!(escape_praat("a\0b\"c\0"), "ab\"\"c");

        let gt = GroundTruth {
            duration: 1.0,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: 1.0,
                text: "say \"yo\"\0".to_string(),
                pinyin: String::new(),
                ..Default::default()
            }],
            phones: vec![GroundTruthPhone {
                xmin: 0.0,
                xmax: 1.0,
                text: "\"a\"".to_string(),
                role: "vowel".to_string(),
            }],
            events: vec![GroundTruthEvent {
                t: 0.5,
                kind: "mark".to_string(),
                label: "ev\"1\"\0".to_string(),
            }],
            target_guide: Default::default(),
        };

        let tg = ground_truth_to_textgrid(
            &gt,
            TextGridExportOptions {
                include_events_tier: Some(true),
                syllable_tier_name: Some("tier\"1\"".to_string()),
                ..Default::default()
            },
        );
        assert!(tg.contains("name = \"tier\"\"1\"\"\""));
        assert!(tg.contains("text = \"say \"\"yo\"\"\""));
        assert!(tg.contains("text = \"\"\"a\"\"\""));
        assert!(tg.contains("mark = \"ev\"\"1\"\"\""));
        assert!(!tg.contains('\0'));
    }

    #[test]
    fn test_render_textgrid_cropping_bounds() {
        let gt = GroundTruth {
            duration: 2.0,
            syllables: vec![
                GroundTruthSyllable {
                    xmin: 0.0,
                    xmax: 0.4,
                    text: "pre".to_string(),
                    pinyin: String::new(),
                    ..Default::default()
                },
                GroundTruthSyllable {
                    xmin: 0.4,
                    xmax: 1.2,
                    text: "mid".to_string(),
                    pinyin: String::new(),
                    ..Default::default()
                },
                GroundTruthSyllable {
                    xmin: 1.2,
                    xmax: 2.0,
                    text: "end".to_string(),
                    pinyin: String::new(),
                    ..Default::default()
                },
            ],
            phones: vec![
                GroundTruthPhone {
                    xmin: 0.0,
                    xmax: 1.0,
                    text: "p1".to_string(),
                    role: "vowel".to_string(),
                },
                GroundTruthPhone {
                    xmin: 1.0,
                    xmax: 2.0,
                    text: "p2".to_string(),
                    role: "vowel".to_string(),
                },
            ],
            events: vec![],
            target_guide: Default::default(),
        };

        // Cropping with xmin = 0.5 and xmax = None must keep xmax = 2 (no phantom trailing silence)
        let cropped = ground_truth_to_textgrid(
            &gt,
            TextGridExportOptions {
                xmin: Some(0.5),
                xmax: None,
                ..Default::default()
            },
        );
        assert!(cropped.contains("xmin = 0.5\nxmax = 2\n"), "got:\n{cropped}");
        assert!(!cropped.contains("xmax = 2.5"), "must not add xmin to duration:\n{cropped}");
        assert!(!cropped.contains("text = \"pre\""), "interval before xmin must be excluded");
        assert!(cropped.contains("xmin = 0.5\n            xmax = 1.2\n            text = \"mid\""));
        assert!(cropped.contains("xmin = 1.2\n            xmax = 2\n            text = \"end\""));
        assert!(cropped.contains("xmin = 0.5\n            xmax = 1\n            text = \"p1\""));
        assert!(cropped.contains("xmin = 1\n            xmax = 2\n            text = \"p2\""));

        // Explicit xmax crops the right boundary as well
        let both_cropped = ground_truth_to_textgrid(
            &gt,
            TextGridExportOptions {
                xmin: Some(0.5),
                xmax: Some(1.5),
                ..Default::default()
            },
        );
        assert!(both_cropped.contains("xmin = 0.5\nxmax = 1.5\n"));
        assert!(both_cropped.contains("xmin = 1.2\n            xmax = 1.5\n            text = \"end\""));

        // xmin past duration safely bumps xmax via ensure_valid_time_bounds
        let past_end = ground_truth_to_textgrid(
            &gt,
            TextGridExportOptions {
                xmin: Some(2.5),
                xmax: None,
                ..Default::default()
            },
        );
        assert!(past_end.contains("xmin = 2.5\nxmax = 2.501\n"), "got:\n{past_end}");
    }

    #[test]
    fn test_render_textgrid_include_events_tier_point_merging() {
        let gt = GroundTruth {
            duration: 1.0,
            syllables: vec![GroundTruthSyllable {
                xmin: 0.0,
                xmax: 1.0,
                text: "a".to_string(),
                pinyin: String::new(),
                ..Default::default()
            }],
            phones: vec![],
            events: vec![
                GroundTruthEvent {
                    t: f64::NAN,
                    kind: "bad".to_string(),
                    label: "nan".to_string(),
                },
                GroundTruthEvent {
                    t: f64::INFINITY,
                    kind: "bad".to_string(),
                    label: "inf".to_string(),
                },
                GroundTruthEvent {
                    t: 0.5,
                    kind: "k".to_string(),
                    label: String::new(),
                },
                GroundTruthEvent {
                    t: 0.5,
                    kind: "k".to_string(),
                    label: "burst".to_string(),
                },
                GroundTruthEvent {
                    t: 0.5,
                    kind: "k".to_string(),
                    label: "burst".to_string(),
                },
                GroundTruthEvent {
                    t: 0.5,
                    kind: "k".to_string(),
                    label: "release".to_string(),
                },
                GroundTruthEvent {
                    t: -0.2,
                    kind: "k".to_string(),
                    label: "early".to_string(),
                },
                GroundTruthEvent {
                    t: 0.25,
                    kind: "k".to_string(),
                    label: "mid".to_string(),
                },
            ],
            target_guide: Default::default(),
        };

        // Omitted by default
        let tg_default = ground_truth_to_textgrid(&gt, TextGridExportOptions::default());
        assert!(tg_default.contains("size = 2\n"));
        assert!(!tg_default.contains("class = \"TextTier\""));

        // Enabled merges coincident points, deduplicates identical labels, and clamps bounds
        let tg_events = ground_truth_to_textgrid(
            &gt,
            TextGridExportOptions {
                include_events_tier: Some(true),
                event_tier_name: Some("landmarks".to_string()),
                ..Default::default()
            },
        );
        assert!(tg_events.contains("size = 3\n"));
        assert!(tg_events.contains("    item [3]:\n        class = \"TextTier\"\n        name = \"landmarks\""));
        assert!(tg_events.contains("        points: size = 3\n"), "got:\n{tg_events}");
        assert!(tg_events.contains("        points [1]:\n            number = 0\n            mark = \"early\""));
        assert!(tg_events.contains("        points [2]:\n            number = 0.25\n            mark = \"mid\""));
        assert!(tg_events.contains("        points [3]:\n            number = 0.5\n            mark = \"burst / release\""));
        assert!(!tg_events.contains("nan"));
        assert!(!tg_events.contains("inf"));
    }

    #[test]
    fn test_render_tsv_control_characters_and_include_empty() {
        let gt = GroundTruth {
            duration: 1.5,
            syllables: vec![],
            phones: vec![
                GroundTruthPhone {
                    xmin: 0.5,
                    xmax: 1.0,
                    text: "a\tb\rc\nd\0".to_string(),
                    role: "vowel".to_string(),
                },
                GroundTruthPhone {
                    xmin: 0.0,
                    xmax: 0.5,
                    text: " \t\r\n\0 ".to_string(),
                    role: "silence".to_string(),
                },
                GroundTruthPhone {
                    xmin: 1.0,
                    xmax: 1.5,
                    text: String::new(),
                    role: "silence".to_string(),
                },
            ],
            events: vec![],
            target_guide: Default::default(),
        };

        // Default (include_empty = false): empty/whitespace-only rows are omitted and control chars become spaces
        let tsv_no_empty = ground_truth_to_tsv(&gt, TsvExportOptions::default());
        assert_eq!(tsv_no_empty, "0.500000\t1.000000\ta b c d\n");

        // include_empty = true: empty rows are preserved and sorted by (start, end)
        let tsv_with_empty = ground_truth_to_tsv(
            &gt,
            TsvExportOptions {
                tier: Some("phones".to_string()),
                include_empty: Some(true),
            },
        );
        assert_eq!(
            tsv_with_empty,
            "0.000000\t0.500000\t\n0.500000\t1.000000\ta b c d\n1.000000\t1.500000\t\n"
        );
    }

    #[test]
    fn test_render_tsv_non_finite_and_negative_timestamps() {
        let units = vec![
            RawInterval {
                start: f64::NAN,
                end: 0.5,
                text: "nan_start".to_string(),
            },
            RawInterval {
                start: 0.0,
                end: f64::NAN,
                text: "nan_end".to_string(),
            },
            RawInterval {
                start: f64::INFINITY,
                end: 1.0,
                text: "inf_start".to_string(),
            },
            RawInterval {
                start: 0.0,
                end: f64::INFINITY,
                text: "inf_end".to_string(),
            },
            RawInterval {
                start: f64::NEG_INFINITY,
                end: 0.5,
                text: "neg_inf".to_string(),
            },
            RawInterval {
                start: -0.5,
                end: -0.1,
                text: "both_neg".to_string(),
            },
            RawInterval {
                start: -0.2,
                end: 0.5,
                text: "a".to_string(),
            },
            RawInterval {
                start: 0.5,
                end: 0.5 + 1e-8,
                text: "tiny".to_string(),
            },
            RawInterval {
                start: 0.8,
                end: 0.6,
                text: "inverted".to_string(),
            },
        ];

        let tsv = render_tsv(
            &units,
            &[],
            &TsvExportOptions {
                tier: Some("units".to_string()),
                include_empty: Some(false),
            },
        );
        assert_eq!(tsv, "0.000000\t0.500000\ta\n");
    }

    #[test]
    fn test_render_tsv_strict_tier_matching_and_default_fallback() {
        let units = vec![RawInterval {
            start: 0.0,
            end: 0.5,
            text: "u1".to_string(),
        }];
        let phones = vec![GroundTruthPhone {
            xmin: 0.0,
            xmax: 0.5,
            text: "p1".to_string(),
            role: "vowel".to_string(),
        }];

        // Explicit "phones" reads only phones, never falls back to units
        assert_eq!(
            render_tsv(
                &units,
                &phones,
                &TsvExportOptions {
                    tier: Some(" PHONES ".to_string()),
                    include_empty: Some(false),
                },
            ),
            "0.000000\t0.500000\tp1\n"
        );
        assert_eq!(
            render_tsv(
                &units,
                &[],
                &TsvExportOptions {
                    tier: Some("phones".to_string()),
                    include_empty: Some(false),
                },
            ),
            ""
        );

        // Explicit unit aliases read only units, never fall back to phones
        for alias in ["units", "syllables", "notes", "moras", "words", " Units "] {
            assert_eq!(
                render_tsv(
                    &units,
                    &phones,
                    &TsvExportOptions {
                        tier: Some(alias.to_string()),
                        include_empty: Some(false),
                    },
                ),
                "0.000000\t0.500000\tu1\n",
                "tier={alias} should export units"
            );
            assert_eq!(
                render_tsv(
                    &[],
                    &phones,
                    &TsvExportOptions {
                        tier: Some(alias.to_string()),
                        include_empty: Some(false),
                    },
                ),
                "",
                "tier={alias} with empty units must return empty string"
            );
        }

        // Unrecognized explicit tier names return empty string
        for unknown in ["events", "unknown", ""] {
            assert_eq!(
                render_tsv(
                    &units,
                    &phones,
                    &TsvExportOptions {
                        tier: Some(unknown.to_string()),
                        include_empty: Some(false),
                    },
                ),
                "",
                "unrecognized tier={unknown:?} must return empty string"
            );
        }

        // tier = None keeps default behavior: phones when non-empty, else units
        assert_eq!(
            render_tsv(&units, &phones, &TsvExportOptions::default()),
            "0.000000\t0.500000\tp1\n"
        );
        assert_eq!(
            render_tsv(&units, &[], &TsvExportOptions::default()),
            "0.000000\t0.500000\tu1\n"
        );
    }

    fn make_karaoke_note(index: usize, start: f64, end: f64, text: &str) -> SingingNoteGroundTruth {
        SingingNoteGroundTruth {
            index,
            xmin: start,
            beat_time: start,
            xmax: end,
            text: text.to_string(),
            phonetic: text.to_string(),
            midi: Some(69.0),
            f0_hz: 440.0,
            pre_utterance_sec: 0.0,
            is_melisma: false,
            is_rest: false,
        }
    }

    fn parse_ass_ts_to_cs(ts: &str) -> u64 {
        let mut parts = ts.split(':');
        let hours: u64 = parts.next().unwrap().parse().unwrap();
        let mins: u64 = parts.next().unwrap().parse().unwrap();
        let sec_part = parts.next().unwrap();
        let (secs_s, cs_s) = sec_part.split_once('.').unwrap();
        let secs: u64 = secs_s.parse().unwrap();
        let cs: u64 = cs_s.parse().unwrap();
        hours * 360000 + mins * 6000 + secs * 100 + cs
    }

    fn sum_ass_k_durations(dialogue_text: &str) -> u64 {
        let mut sum = 0u64;
        let mut rest = dialogue_text;
        while let Some(idx) = rest.find("{\\k") {
            let after = &rest[idx + 3..];
            let end = after.find('}').expect("closing brace for \\k tag");
            let dur: u64 = after[..end].parse().expect("numeric \\k duration");
            sum += dur;
            rest = &after[end + 1..];
        }
        sum
    }

    fn extract_lrc_angle_timestamps_cs(line: &str) -> Vec<u64> {
        let mut out = Vec::new();
        let mut rest = line;
        while let Some(start) = rest.find('<') {
            let after = &rest[start + 1..];
            let end = after.find('>').expect("closing '>' for LRC word tag");
            let ts = &after[..end];
            let (m_s, rest_s) = ts.split_once(':').expect("mm:ss.xx");
            let (s_s, cs_s) = rest_s.split_once('.').expect("ss.xx");
            let m: u64 = m_s.parse().unwrap();
            let s: u64 = s_s.parse().unwrap();
            let cs: u64 = cs_s.parse().unwrap();
            out.push(m * 6000 + s * 100 + cs);
            rest = &after[end + 1..];
        }
        out
    }

    #[test]
    fn test_ass_karaoke_zero_drift_on_sixteenth_notes() {
        for &(note_dur, expected_end_cs) in &[(0.1153846_f64, 185_u64), (0.114_f64, 182_u64)] {
            let syllables: Vec<SingingNoteGroundTruth> = (0..16)
                .map(|i| {
                    let s = i as f64 * note_dur;
                    let e = (i + 1) as f64 * note_dur;
                    make_karaoke_note(i, s, e, "la")
                })
                .collect();
            let sgt = SingingGroundTruth {
                duration: 16.0 * note_dur,
                syllables,
                phones: vec![],
                events: vec![],
            };
            let ass = singing_ground_truth_to_ass(&sgt, None);
            let dialogues: Vec<&str> = ass
                .lines()
                .filter(|l| l.starts_with("Dialogue:"))
                .collect();
            assert_eq!(dialogues.len(), 1, "expected 1 Dialogue line, got: {ass}");

            let fields: Vec<&str> = dialogues[0].splitn(10, ',').collect();
            assert_eq!(fields.len(), 10);
            let start_cs = parse_ass_ts_to_cs(fields[1]);
            let end_cs = parse_ass_ts_to_cs(fields[2]);
            let k_sum = sum_ass_k_durations(fields[9]);

            assert_eq!(start_cs, 0);
            assert_eq!(end_cs, expected_end_cs);
            assert_eq!(
                k_sum,
                end_cs - start_cs,
                "sum of \\k durations ({k_sum}) must equal line_end_cs - line_start_cs ({}) for note_dur={note_dur}: {}",
                end_cs - start_cs,
                dialogues[0]
            );
        }
    }

    #[test]
    fn test_ass_sanitizers_escape_control_codes_braces_and_font_commas() {
        let sgt = SingingGroundTruth {
            duration: 1.5,
            syllables: vec![
                make_karaoke_note(0, 0.0, 0.5, r"a\Nb\nc\hd"),
                make_karaoke_note(1, 0.5, 1.0, "{tag}"),
            ],
            phones: vec![],
            events: vec![],
        };
        let ass = singing_ground_truth_to_ass(
            &sgt,
            Some(&AssExportOptions {
                title: Some("Line1\nLine2".to_string()),
                font_name: Some("Noto Sans, Arial\r\n, Bold".to_string()),
                font_size: Some(48),
                line_gap_sec: 0.45,
            }),
        );

        let style_line = ass
            .lines()
            .find(|l| l.starts_with("Style: "))
            .expect("Style line must exist");
        let style_cols: Vec<&str> = style_line["Style: ".len()..].split(',').collect();
        assert_eq!(
            style_cols.len(),
            23,
            "ASS Style row must have exactly 23 columns, got {}: {style_line}",
            style_cols.len()
        );
        assert_eq!(style_cols[1], "Noto Sans Arial Bold");

        let dialogue = ass
            .lines()
            .find(|l| l.starts_with("Dialogue:"))
            .expect("Dialogue line must exist");
        let text_field = dialogue.splitn(10, ',').nth(9).unwrap();
        assert!(
            !text_field.contains("\\\\"),
            "ASS dialogue must not emit doubled backslashes: {text_field}"
        );
        assert!(
            !text_field.contains("\\N")
                && !text_field.contains("\\n")
                && !text_field.contains("\\h"),
            "ASS dialogue must not allow libass \\N/\\n/\\h control sequences: {text_field}"
        );
        assert!(
            !text_field.contains("{tag}") && text_field.contains("(tag)"),
            "ASS dialogue must sanitize braces in lyrics: {text_field}"
        );

        // Comma- and control-only font_name must fall back to default font
        let ass_fallback = singing_ground_truth_to_ass(
            &sgt,
            Some(&AssExportOptions {
                font_name: Some(" , , \r\n\t ".to_string()),
                ..Default::default()
            }),
        );
        let fallback_style = ass_fallback
            .lines()
            .find(|l| l.starts_with("Style: "))
            .expect("Style line must exist");
        let fallback_cols: Vec<&str> = fallback_style["Style: ".len()..].split(',').collect();
        assert_eq!(fallback_cols.len(), 23);
        assert_eq!(fallback_cols[1], "Noto Sans CJK SC");
    }

    #[test]
    fn test_lrc_sanitizers_metadata_and_lyric_brackets() {
        let sgt = SingingGroundTruth {
            duration: 1.0,
            syllables: vec![
                make_karaoke_note(0, 0.0, 0.5, "<hello>"),
                make_karaoke_note(1, 0.5, 1.0, "[world]"),
            ],
            phones: vec![],
            events: vec![],
        };

        let opts_enh = LrcExportOptions {
            title: Some("Song [Remix] ]End".to_string()),
            artist: Some("Art]ist [1]".to_string()),
            enhanced_word_tags: true,
            line_gap_sec: 0.45,
        };
        let lrc_enh = singing_ground_truth_to_lrc(&sgt, Some(&opts_enh));
        let lines: Vec<&str> = lrc_enh.lines().collect();
        assert_eq!(lines[0], "[ti:Song (Remix) )End]");
        assert_eq!(lines[1], "[ar:Art)ist (1)]");
        // Metadata lines must have exactly one '[' and one ']'
        for meta in &lines[0..2] {
            assert_eq!(meta.matches('[').count(), 1, "malformed LRC metadata: {meta}");
            assert_eq!(meta.matches(']').count(), 1, "malformed LRC metadata: {meta}");
        }
        // Enhanced lyric line must have only valid <mm:ss.xx> tags and no stray brackets
        let lyric_line = lines[2];
        assert_eq!(
            lyric_line,
            "[00:00.00] <00:00.00>(hello) <00:00.50>(world)<00:01.00>"
        );
        assert_eq!(extract_lrc_angle_timestamps_cs(lyric_line), vec![0, 50, 100]);

        let opts_std = LrcExportOptions {
            enhanced_word_tags: false,
            ..opts_enh
        };
        let lrc_std = singing_ground_truth_to_lrc(&sgt, Some(&opts_std));
        assert!(lrc_std.contains("[00:00.00](hello) (world)"));
    }

    #[test]
    fn test_lrc_enhanced_emits_closing_tag_before_intra_line_rest() {
        // Explicit short rest (0.20s < 0.45s line_gap_sec) plus implicit short gap (0.15s < 0.45s)
        let mut short_rest = make_karaoke_note(1, 0.50, 0.70, "");
        short_rest.is_rest = true;
        short_rest.midi = None;
        short_rest.f0_hz = 0.0;

        let sgt = SingingGroundTruth {
            duration: 2.0,
            syllables: vec![
                make_karaoke_note(0, 0.00, 0.50, "la"),
                short_rest,
                make_karaoke_note(2, 0.70, 1.10, "mi"),
                make_karaoke_note(3, 1.25, 1.60, "so"),
            ],
            phones: vec![],
            events: vec![],
        };

        let lrc_enh = singing_ground_truth_to_lrc(
            &sgt,
            Some(&LrcExportOptions {
                enhanced_word_tags: true,
                line_gap_sec: 0.45,
                ..Default::default()
            }),
        );
        assert_eq!(
            lrc_enh.trim(),
            "[00:00.00] <00:00.00>la<00:00.50> <00:00.70>mi<00:01.10> <00:01.25>so<00:01.60>"
        );

        // ASS should also reflect the gaps with exact \k sum == line_end_cs - line_start_cs
        let ass = singing_ground_truth_to_ass(&sgt, None);
        let dialogue = ass.lines().find(|l| l.starts_with("Dialogue:")).unwrap();
        let fields: Vec<&str> = dialogue.splitn(10, ',').collect();
        let start_cs = parse_ass_ts_to_cs(fields[1]);
        let end_cs = parse_ass_ts_to_cs(fields[2]);
        assert_eq!(start_cs, 0);
        assert_eq!(end_cs, 160);
        assert_eq!(sum_ass_k_durations(fields[9]), end_cs - start_cs);
    }

    #[test]
    fn test_karaoke_out_of_order_and_overlapping_notes() {
        // Notes supplied out of chronological order, including a long note [0.20, 1.80]
        // that completely encloses a shorter note [0.60, 1.00], plus a partial overlap [1.50, 2.10]
        let sgt = SingingGroundTruth {
            duration: 2.5,
            syllables: vec![
                make_karaoke_note(0, 1.50, 2.10, "three"),
                make_karaoke_note(1, 0.60, 1.00, "two"),
                make_karaoke_note(2, 0.20, 1.80, "one"),
            ],
            phones: vec![],
            events: vec![],
        };

        // Also test a line where the earliest note has the largest end time (must not truncate Dialogue End)
        let sgt_nested = SingingGroundTruth {
            duration: 2.5,
            syllables: vec![
                make_karaoke_note(0, 0.50, 0.90, "inner"),
                make_karaoke_note(1, 0.10, 2.00, "outer"),
            ],
            phones: vec![],
            events: vec![],
        };

        for (case_name, gt, expected_start_cs, expected_end_cs) in [
            ("out_of_order_overlap", &sgt, 20_u64, 210_u64),
            ("nested_non_truncated_end", &sgt_nested, 10_u64, 200_u64),
        ] {
            let ass = singing_ground_truth_to_ass(gt, None);
            let dialogue = ass.lines().find(|l| l.starts_with("Dialogue:")).unwrap();
            let fields: Vec<&str> = dialogue.splitn(10, ',').collect();
            let start_cs = parse_ass_ts_to_cs(fields[1]);
            let end_cs = parse_ass_ts_to_cs(fields[2]);
            let k_sum = sum_ass_k_durations(fields[9]);

            assert_eq!(start_cs, expected_start_cs, "{case_name}: start_cs");
            assert_eq!(end_cs, expected_end_cs, "{case_name}: end_cs must not be truncated");
            assert_eq!(
                k_sum,
                end_cs - start_cs,
                "{case_name}: \\k sum ({k_sum}) must match span ({})",
                end_cs - start_cs
            );

            let lrc_enh = singing_ground_truth_to_lrc(
                gt,
                Some(&LrcExportOptions {
                    enhanced_word_tags: true,
                    ..Default::default()
                }),
            );
            let lrc_line = lrc_enh.lines().next().unwrap();
            let ts = extract_lrc_angle_timestamps_cs(lrc_line);
            assert!(
                ts.windows(2).all(|w| w[0] <= w[1]),
                "{case_name}: enhanced LRC timestamps must be monotonic, got {ts:?} in {lrc_line}"
            );
            assert_eq!(*ts.first().unwrap(), expected_start_cs, "{case_name}: LRC first ts");
            assert_eq!(*ts.last().unwrap(), expected_end_cs, "{case_name}: LRC last ts");
        }
    }
}
