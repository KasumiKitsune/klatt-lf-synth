//! Compact zero-dependency block-indexed front-coded CMUdict binary reader (`KED1`).
//!
//! Layout (`KED1`, little-endian):
//! - `[0..4]`:   magic `"KED1"`
//! - `[4..8]`:   `num_entries: u32`
//! - `[8..12]`:  `block_size: u32` (32)
//! - `[12..16]`: `num_blocks: u32`
//! - `[16 .. 16 + num_blocks * 4]`: `block_offsets: [u32; num_blocks]`
//! - Blocks: up to `block_size` front-coded ASCII lowercase entries + 6-bit (escaped 10-bit) ARPAbet phones.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

#[cfg(feature = "en-cmudict-full")]
use std::path::Path;
#[cfg(feature = "en-cmudict-full")]
use std::str::FromStr;

const PHONES: [&str; 69] = [
    // 0..23: 23 frequent consonants
    "B", "CH", "D", "DH", "F", "G", "HH", "JH", "K", "L", "M", "N", "NG", "P", "R", "S", "SH",
    "T", "TH", "V", "W", "Y", "Z",
    // 23..63: 40 frequent stressed/unstressed vowels
    "AA0", "AA1", "AA2", "AE0", "AE1", "AE2", "AX0", "AH1", "AH2", "AO0", "AO1", "AO2", "AW1",
    "AW2", "AY0", "AY1", "AY2", "EH0", "EH1", "EH2", "AXR0", "ER1", "ER2", "EY0", "EY1", "EY2",
    "IH0", "IH1", "IH2", "IY0", "IY1", "IY2", "OW0", "OW1", "OW2", "OY1", "UH1", "UW0", "UW1",
    "UW2",
    // 63..69: 6 rarest phones (escaped 6+4 bits)
    "ZH", "AW0", "OY0", "OY2", "UH0", "UH2",
];

static TOP25K_BYTES: &[u8] = include_bytes!("../data/cmudict_top25k.bin");

#[cfg(feature = "en-cmudict-full")]
static FULL_EXT_BYTES: &[u8] = include_bytes!("../data/cmudict_full_ext.bin");

pub struct CompactDict {
    data: &'static [u8],
}

impl CompactDict {
    pub const fn new(data: &'static [u8]) -> Self {
        Self { data }
    }

    #[inline]
    fn read_u32(&self, off: usize) -> u32 {
        u32::from_le_bytes([
            self.data[off],
            self.data[off + 1],
            self.data[off + 2],
            self.data[off + 3],
        ])
    }

    pub fn len(&self) -> usize {
        if self.data.len() < 16 || &self.data[0..4] != b"KED1" {
            return 0;
        }
        self.read_u32(4) as usize
    }

    pub fn byte_size(&self) -> usize {
        self.data.len()
    }

    #[inline]
    fn block_offset(&self, b_idx: usize) -> usize {
        self.read_u32(16 + b_idx * 4) as usize
    }

    /// Read the first word of block `b_idx` into `buf` and return its length.
    #[inline]
    fn read_block_first_word<'a>(&self, b_idx: usize, buf: &'a mut [u8; 64]) -> &'a [u8] {
        let mut pos = self.block_offset(b_idx);
        let hdr = self.data[pos];
        pos += 1;
        let shared = (hdr >> 4) & 0x0F;
        let mut suf_len = (hdr & 0x0F) as usize;
        if shared == 15 {
            pos += 1;
        }
        if suf_len == 15 {
            suf_len = self.data[pos] as usize;
            pos += 1;
        }
        let n = suf_len.min(buf.len());
        buf[..n].copy_from_slice(&self.data[pos..pos + n]);
        &buf[..n]
    }

    /// Decode `phone_count` 6-bit (or 6+4-bit escaped) phoneme symbols starting at `data[pos..]`.
    /// Returns `(decoded_arpabet, bytes_consumed)`.
    fn decode_phones(&self, pos: usize, phone_count: usize, decode_text: bool) -> (String, usize) {
        let mut bit_pos = 0usize;
        let mut out = if decode_text {
            String::with_capacity(phone_count * 4)
        } else {
            String::new()
        };
        for idx in 0..phone_count {
            let mut val = 0usize;
            for b in 0..6 {
                let bp = bit_pos + b;
                let bit = ((self.data[pos + (bp >> 3)] >> (bp & 7)) & 1) as usize;
                val |= bit << b;
            }
            bit_pos += 6;
            if val == 63 {
                let mut ext = 0usize;
                for b in 0..4 {
                    let bp = bit_pos + b;
                    let bit = ((self.data[pos + (bp >> 3)] >> (bp & 7)) & 1) as usize;
                    ext |= bit << b;
                }
                bit_pos += 4;
                val = 63 + ext;
            }
            if decode_text {
                if idx > 0 {
                    out.push(' ');
                }
                if let Some(&sym) = PHONES.get(val) {
                    out.push_str(sym);
                }
            }
        }
        (out, (bit_pos + 7) >> 3)
    }

    fn search_inner(&self, target: &[u8], decode_text: bool) -> Option<(u32, String)> {
        if self.data.len() < 16 || &self.data[0..4] != b"KED1" || target.is_empty() || target.len() > 64 {
            return None;
        }
        let num_entries = self.read_u32(4) as usize;
        let block_size = self.read_u32(8) as usize;
        let num_blocks = self.read_u32(12) as usize;
        if num_entries == 0 || num_blocks == 0 {
            return None;
        }

        // Binary search blocks by each block's first word
        let mut lo = 0usize;
        let mut hi = num_blocks;
        let mut first_buf = [0u8; 64];
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            let w = self.read_block_first_word(mid, &mut first_buf);
            match w.cmp(target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Equal => {
                    // Exact match on block start
                    lo = mid + 1;
                    break;
                }
                Ordering::Greater => hi = mid,
            }
        }
        if lo == 0 {
            return None;
        }
        let b_idx = lo - 1;
        let mut pos = self.block_offset(b_idx);
        let count = block_size.min(num_entries - b_idx * block_size);
        let mut word_buf = [0u8; 64];
        let mut word_len;

        for j in 0..count {
            let hdr = self.data[pos];
            pos += 1;
            let mut shared = ((hdr >> 4) & 0x0F) as usize;
            let mut suf_len = (hdr & 0x0F) as usize;
            if shared == 15 {
                shared = self.data[pos] as usize;
                pos += 1;
            }
            if suf_len == 15 {
                suf_len = self.data[pos] as usize;
                pos += 1;
            }
            let new_len = (shared + suf_len).min(word_buf.len());
            let copy_len = new_len.saturating_sub(shared);
            word_buf[shared..shared + copy_len].copy_from_slice(&self.data[pos..pos + copy_len]);
            pos += suf_len;
            word_len = new_len;

            let p_cnt = self.data[pos] as usize;
            pos += 1;

            match word_buf[..word_len].cmp(target) {
                Ordering::Equal => {
                    let (decoded, _) = self.decode_phones(pos, p_cnt, decode_text);
                    let entry_id = (b_idx * block_size + j) as u32;
                    return Some((entry_id, decoded));
                }
                Ordering::Greater => return None,
                Ordering::Less => {
                    let (_, consumed) = self.decode_phones(pos, p_cnt, false);
                    pos += consumed;
                }
            }
        }
        None
    }

    pub fn lookup(&self, word: &str) -> Option<(u32, String)> {
        self.search_inner(word.as_bytes(), true)
    }

    pub fn contains(&self, word: &str) -> bool {
        self.search_inner(word.as_bytes(), false).is_some()
    }
}

pub static CMUDICT_TOP25K: CompactDict = CompactDict::new(TOP25K_BYTES);

#[cfg(feature = "en-cmudict-full")]
pub static CMUDICT_FULL_EXT: CompactDict = CompactDict::new(FULL_EXT_BYTES);

/// Bounded intern table for returning `&'static str` from `lookup_english_lexicon`
/// for entries decoded from the static `CompactDict` tables.
fn intern_cache() -> &'static RwLock<HashMap<u32, &'static str>> {
    static CACHE: OnceLock<RwLock<HashMap<u32, &'static str>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn intern_static_entry(cache_key: u32, arpa: String) -> &'static str {
    if let Ok(guard) = intern_cache().read() {
        if let Some(&s) = guard.get(&cache_key) {
            return s;
        }
    }
    if let Ok(mut guard) = intern_cache().write() {
        if let Some(&s) = guard.get(&cache_key) {
            return s;
        }
        let leaked: &'static str = Box::leak(arpa.into_boxed_str());
        guard.insert(cache_key, leaked);
        return leaked;
    }
    Box::leak(arpa.into_boxed_str())
}

#[cfg(feature = "en-cmudict-full")]
fn runtime_cmudict_slot() -> &'static RwLock<Option<HashMap<String, String>>> {
    static SLOT: OnceLock<RwLock<Option<HashMap<String, String>>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

#[cfg(feature = "en-cmudict-full")]
fn normalize_cmudict_rule(rule: &cmudict_fast::Rule) -> String {
    rule.pronunciation()
        .iter()
        .map(|sym| {
            let s = sym.to_string();
            match s.as_str() {
                "AH0" => "AX0".to_string(),
                "ER0" => "AXR0".to_string(),
                _ => s,
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Load a CMUdict text buffer at runtime using `cmudict-fast` (feature `en-cmudict-full`).
#[cfg(feature = "en-cmudict-full")]
pub fn load_cmudict_str(content: &str) -> Result<usize, String> {
    let dict = cmudict_fast::Cmudict::from_str(content)
        .map_err(|e| format!("Failed to parse CMUdict string: {e}"))?;
    // Build normalized lookup map from all parsed lines
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(";;") {
            continue;
        }
        if let Some(raw_label) = trimmed.split_whitespace().next() {
            let clean_label = raw_label.split('(').next().unwrap_or(raw_label).to_ascii_lowercase();
            if !map.contains_key(&clean_label) {
                if let Some(rules) = dict.get(&clean_label) {
                    if let Some(first) = rules.first() {
                        map.insert(clean_label, normalize_cmudict_rule(first));
                    }
                }
            }
        }
    }
    let count = map.len();
    if let Ok(mut guard) = runtime_cmudict_slot().write() {
        *guard = Some(map);
    }
    Ok(count)
}

/// Load a CMUdict file from disk at runtime using `cmudict-fast` (feature `en-cmudict-full`).
#[cfg(feature = "en-cmudict-full")]
pub fn load_cmudict_file<P: AsRef<Path>>(path: P) -> Result<usize, String> {
    let content = std::fs::read_to_string(path.as_ref())
        .map_err(|e| format!("Failed to read CMUdict file: {e}"))?;
    load_cmudict_str(&content)
}

/// Clear any runtime-loaded `cmudict-fast` dictionary (feature `en-cmudict-full`).
#[cfg(feature = "en-cmudict-full")]
pub fn clear_runtime_cmudict() {
    if let Ok(mut guard) = runtime_cmudict_slot().write() {
        *guard = None;
    }
}

/// Lookup an exact lowercase word in the embedded compact CMUdict layers (owned, zero-leak).
pub fn lookup_compact_owned(lower_word: &str) -> Option<String> {
    #[cfg(feature = "en-cmudict-full")]
    if let Ok(guard) = runtime_cmudict_slot().read() {
        if let Some(map) = guard.as_ref() {
            if let Some(hit) = map.get(lower_word) {
                return Some(hit.clone());
            }
        }
    }
    if let Some((_, arpa)) = CMUDICT_TOP25K.lookup(lower_word) {
        return Some(arpa);
    }
    #[cfg(feature = "en-cmudict-full")]
    if let Some((_, arpa)) = CMUDICT_FULL_EXT.lookup(lower_word) {
        return Some(arpa);
    }
    None
}

/// Lookup an exact lowercase word in the embedded compact CMUdict layers returning `&'static str`.
pub fn lookup_compact_static(lower_word: &str) -> Option<&'static str> {
    if let Some((idx, arpa)) = CMUDICT_TOP25K.lookup(lower_word) {
        return Some(intern_static_entry(idx, arpa));
    }
    #[cfg(feature = "en-cmudict-full")]
    if let Some((idx, arpa)) = CMUDICT_FULL_EXT.lookup(lower_word) {
        return Some(intern_static_entry(0x8000_0000 | idx, arpa));
    }
    None
}

/// Fast zero-allocation membership check in embedded compact CMUdict layers.
pub fn contains_compact(lower_word: &str) -> bool {
    #[cfg(feature = "en-cmudict-full")]
    if let Ok(guard) = runtime_cmudict_slot().read() {
        if let Some(map) = guard.as_ref() {
            if map.contains_key(lower_word) {
                return true;
            }
        }
    }
    if CMUDICT_TOP25K.contains(lower_word) {
        return true;
    }
    #[cfg(feature = "en-cmudict-full")]
    if CMUDICT_FULL_EXT.contains(lower_word) {
        return true;
    }
    false
}

/// Returns `(core_count, top25k_count, full_ext_count)` of compiled-in dictionary layers.
pub fn embedded_lexicon_stats() -> (usize, usize, usize) {
    let core = crate::lexicon_data::ENGLISH_LEXICON.len();
    let top = CMUDICT_TOP25K.len();
    #[cfg(feature = "en-cmudict-full")]
    let ext = CMUDICT_FULL_EXT.len();
    #[cfg(not(feature = "en-cmudict-full"))]
    let ext = 0usize;
    (core, top, ext)
}
