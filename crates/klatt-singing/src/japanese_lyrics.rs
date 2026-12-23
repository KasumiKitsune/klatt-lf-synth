//! Phrase-Level Japanese Singing Lyric Resolver & Multilingual Code-Switching Router (`japanese_lyrics`).
//!
//! Resolves:
//! - Japanese Kanji readings (via `jpreprocess` when loaded, else `klatt_japanese::parse_japanese_sequence`
//!   zero-dep fallback + curated high-frequency singing Kanji table)
//! - Grammatical particles `は -> wa` and `へ -> e` using phrase context across consecutive notes
//! - Multi-mora `+` continuation (e.g. `桜` `+` `+` -> `さ` `く` `ら`, never silently dropping 3rd+ moras)
//! - Singing-default voiced vowels (`devoiced = false`)
//! - Per-note mixed-language code-switching (`resolve_note_language` / `resolve_score_note_languages`)
//!   for J-Pop/C-Pop songs containing English words (`き み は love you forever`).

use klatt_english::is_known_english_word;
use klatt_japanese::{
    contains_japanese_kanji, has_japanese_dict, is_japanese_kanji, parse_word_to_moras,
    try_parse_japanese_sequence, JapaneseSyllableToken, JapaneseUnitType, ParsedJapaneseToken,
};
use klatt_mandarin::is_hanzi_char;
use serde::{Deserialize, Serialize};

use crate::english_lyrics::{
    is_likely_english_code_switch_lyric, is_melisma_lyric_token, is_syllable_cont_token,
};
use crate::ipa_lyrics::is_cross_language_ipa_note_lyric;
use crate::types::{SingingLanguage, SingingNote};

#[inline]
fn has_kana_char(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{3040}'..='\u{309F}').contains(&c)
            || ('\u{30A0}'..='\u{30FF}').contains(&c)
            || c == 'ー'
    })
}

#[inline]
fn is_ja_geminate_token(s: &str) -> bool {
    matches!(s, "っ" | "ッ" | "Q" | "q")
}

#[inline]
fn is_rest_lyric_token(raw: &str, midi: Option<f64>) -> bool {
    if midi.is_none() {
        return true;
    }
    let low = raw.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "r" | "rest" | "sil" | "br" | "breath" | "inhale" | "换气" | "吸气"
    )
}

/// Curated zero-dep reading supplement for frequent J-Pop / classical Japanese singing Kanji
/// when neither `jpreprocess` nor a custom Japanese lexicon is loaded.
fn lookup_singing_kanji_reading(surface: &str) -> Option<&'static str> {
    match surface {
        // Nature & seasons
        "桜" | "櫻" => Some("さくら"),
        "花" => Some("はな"),
        "春" => Some("はる"),
        "夏" => Some("なつ"),
        "秋" => Some("あき"),
        "冬" => Some("ふゆ"),
        "空" => Some("そら"),
        "海" => Some("うみ"),
        "風" => Some("かぜ"),
        "雨" => Some("あめ"),
        "雪" => Some("ゆき"),
        "雲" => Some("くも"),
        "月" => Some("つき"),
        "星" => Some("ほし"),
        "光" => Some("ひかり"),
        "影" => Some("かげ"),
        "虹" => Some("にじ"),
        "波" => Some("なみ"),
        "炎" => Some("ほのお"),
        "水" => Some("みず"),
        "森" => Some("もり"),
        "山" => Some("やま"),
        "川" => Some("かわ"),
        "小川" => Some("おがわ"),
        "夜" => Some("よる"),
        "朝" => Some("あさ"),
        "夕" => Some("ゆう"),
        "雪解け" => Some("ゆきどけ"),
        // Emotion, people & poetic nouns
        "愛" => Some("あい"),
        "恋" => Some("こい"),
        "夢" => Some("ゆめ"),
        "心" => Some("こころ"),
        "涙" => Some("なみだ"),
        "声" => Some("こえ"),
        "歌" | "唄" => Some("うた"),
        "君" => Some("きみ"),
        "僕" => Some("ぼく"),
        "私" => Some("わたし"),
        "俺" => Some("おれ"),
        "誰" => Some("だれ"),
        "人" => Some("ひと"),
        "今" => Some("いま"),
        "明日" => Some("あした"),
        "昨日" => Some("きのう"),
        "今日" => Some("きょう"),
        "世界" => Some("せかい"),
        "未来" => Some("みらい"),
        "永遠" => Some("えいえん"),
        "約束" => Some("やくそく"),
        "奇跡" => Some("きせき"),
        "季節" => Some("きせつ"),
        "笑顔" => Some("えがお"),
        "記憶" => Some("きおく"),
        "言葉" => Some("ことば"),
        "時間" => Some("じかん"),
        "瞬間" => Some("しゅんかん"),
        "運命" => Some("うんめい"),
        "希望" => Some("きぼう"),
        "孤独" => Some("こどく"),
        "名前" => Some("なまえ"),
        "名" => Some("な"),
        "絹" => Some("きぬ"),
        "赤き" => Some("あかき"),
        "愛しい" => Some("いとしい"),
        "花飾り" => Some("はなかざり"),
        "大路" => Some("おおじ"),
        "一番" => Some("いちばん"),
        "場所" => Some("ばしょ"),
        "道" => Some("みち"),
        "扉" => Some("とびら"),
        "翼" => Some("つばさ"),
        "街" => Some("まち"),
        "家" => Some("いえ"),
        "手" => Some("て"),
        "目" | "瞳" => Some("ひとみ"),
        "息" => Some("いき"),
        "命" => Some("いのち"),
        "音" => Some("おと"),
        "色" => Some("いろ"),
        "白" => Some("しろ"),
        "黒" => Some("くろ"),
        "赤" => Some("あか"),
        "青" | "蒼" => Some("あお"),
        "紅" => Some("くれない"),
        "千本桜" => Some("せんぼんざくら"),
        "弥生" => Some("やよい"),
        _ => None,
    }
}

/// Classify the effective `SingingLanguage` for a single note given the song's `host_lang`.
///
/// Priority:
/// 1. Explicit per-note `note.lang` override
/// 2. Inline cross-language IPA (`[...]` / `/.../` / IPA symbols)
/// 3. Kana (`Ja`)
/// 4. Hanzi (`Ja` when `host_lang == Ja`, otherwise `Zh`)
/// 5. Unambiguous English words inside `Ja`/`Zh` songs (`En`)
/// 6. Fallback to `host_lang`
pub fn resolve_note_language(note: &SingingNote, host_lang: SingingLanguage) -> SingingLanguage {
    if let Some(explicit) = note.lang {
        return explicit;
    }
    let raw = note.lyric.as_deref().unwrap_or("").trim();
    if raw.is_empty() || is_melisma_lyric_token(raw) || is_syllable_cont_token(raw) {
        return host_lang;
    }
    let low = raw.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "r" | "rest" | "sil" | "br" | "breath" | "inhale" | "换气" | "吸气"
    ) {
        return host_lang;
    }
    if host_lang != SingingLanguage::Ipa && is_cross_language_ipa_note_lyric(raw, host_lang) {
        return SingingLanguage::Ipa;
    }
    if raw.chars().any(klatt_korean::is_korean_char) {
        return SingingLanguage::Ko;
    }
    if has_kana_char(raw) {
        return SingingLanguage::Ja;
    }
    if raw.chars().any(is_hanzi_char) {
        return if host_lang == SingingLanguage::Ja {
            SingingLanguage::Ja
        } else {
            SingingLanguage::Zh
        };
    }
    if matches!(
        host_lang,
        SingingLanguage::Ja | SingingLanguage::Zh | SingingLanguage::Ko
    ) && is_likely_english_code_switch_lyric(raw, host_lang)
    {
        return SingingLanguage::En;
    }
    host_lang
}

/// Resolve per-note `SingingLanguage` across the full score, propagating language context:
/// - Melisma (`-`, `~`, `ー`) and continuation (`+`) notes inherit their head note's language.
/// - Ambiguous English function/pronoun words (`you`, `me`, `to`, `so`, `no`, `go`, `in`, `on`, `I`, `a`)
///   adjacent to unambiguous English code-switch words in J-Pop/C-Pop (`き み は love you`) promote to `En`.
pub fn resolve_score_note_languages(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
    host_lang: SingingLanguage,
) -> Vec<SingingLanguage> {
    let n = notes.len();
    let mut langs: Vec<SingingLanguage> = Vec::with_capacity(n);
    for (i, nt) in notes.iter().enumerate() {
        let midi = parsed_midis.get(i).copied().flatten();
        let raw = nt.lyric.as_deref().unwrap_or("").trim();
        if is_rest_lyric_token(raw, midi) {
            langs.push(nt.lang.unwrap_or(host_lang));
        } else {
            langs.push(resolve_note_language(nt, host_lang));
        }
    }

    // Pass 2: promote ambiguous ASCII English words adjacent to an `En` code-switch note
    if matches!(
        host_lang,
        SingingLanguage::Ja | SingingLanguage::Zh | SingingLanguage::Ko
    ) {
        let is_ascii_en_candidate = |idx: usize| -> bool {
            if notes[idx].lang.is_some() {
                return false;
            }
            let midi = parsed_midis.get(idx).copied().flatten();
            let raw = notes[idx].lyric.as_deref().unwrap_or("").trim();
            if is_rest_lyric_token(raw, midi)
                || is_melisma_lyric_token(raw)
                || is_syllable_cont_token(raw)
            {
                return false;
            }
            let clean = raw.trim_matches(|c: char| !c.is_ascii_alphabetic() && c != '\'');
            if clean.is_empty() || !clean.is_ascii() {
                return false;
            }
            let lower = clean.to_ascii_lowercase();
            is_known_english_word(&lower)
        };

        // Forward + backward propagation across contiguous ASCII English spans (e.g. `I love you so`)
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..n {
                if langs[i] == SingingLanguage::En || !is_ascii_en_candidate(i) {
                    continue;
                }
                let prev_en = i > 0
                    && parsed_midis.get(i - 1).copied().flatten().is_some()
                    && langs[i - 1] == SingingLanguage::En;
                let next_en = i + 1 < n
                    && parsed_midis.get(i + 1).copied().flatten().is_some()
                    && langs[i + 1] == SingingLanguage::En;
                if prev_en || next_en {
                    langs[i] = SingingLanguage::En;
                    changed = true;
                }
            }
        }
    }

    // Pass 3: melisma & `+` continuation notes inherit their preceding active note's language
    let mut last_active = host_lang;
    for i in 0..n {
        let midi = parsed_midis.get(i).copied().flatten();
        let raw = notes[i].lyric.as_deref().unwrap_or("").trim();
        if is_rest_lyric_token(raw, midi) {
            continue;
        }
        if notes[i].lang.is_none() && (is_melisma_lyric_token(raw) || is_syllable_cont_token(raw)) {
            langs[i] = last_active;
        } else {
            last_active = langs[i];
        }
    }

    langs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JapaneseSingingNoteKind {
    Lyric,
    Melisma,
    Rest,
    GeminateBeat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedJapaneseSingingNote {
    pub index: usize,
    pub kind: JapaneseSingingNoteKind,
    pub display_text: String,
    /// Particle-resolved & Kanji-expanded Kana/Romaji string ready for `parse_japanese_lyric_note`.
    pub normalized_lyric: String,
    /// Resolved moras assigned to this note (`devoiced` forced to `false` for singing).
    pub moras: Vec<JapaneseSyllableToken>,
    pub is_continuation_plus: bool,
}

fn expand_single_ja_surface_to_moras(raw: &str) -> Vec<JapaneseSyllableToken> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut moras: Vec<JapaneseSyllableToken> = if contains_japanese_kanji(trimmed) {
        // When `jpreprocess` dictionary is active, prefer it first so per-word mora segmentation
        // matches Pass 1's phrase-level morphological analysis 1:1 (including long-vowel tokens).
        let jpre_moras: Vec<JapaneseSyllableToken> = if has_japanese_dict() {
            try_parse_japanese_sequence(trimmed)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|t| match t {
                    ParsedJapaneseToken::Syllable(s) => Some(s),
                    ParsedJapaneseToken::Pause(_) => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        if !jpre_moras.is_empty() {
            jpre_moras
        } else if let Some(reading) = lookup_singing_kanji_reading(trimmed) {
            parse_word_to_moras(reading)
        } else {
            // Zero-dep Kanji fallback
            let seq_moras: Vec<JapaneseSyllableToken> = try_parse_japanese_sequence(trimmed)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|t| match t {
                    ParsedJapaneseToken::Syllable(s) => Some(s),
                    ParsedJapaneseToken::Pause(_) => None,
                })
                .collect();
            if !seq_moras.is_empty() {
                seq_moras
            } else {
                // Character-by-character singing Kanji supplement fallback (e.g. `桜花`, `春風`)
                let mut expanded = String::new();
                for ch in trimmed.chars() {
                    let s = ch.to_string();
                    if let Some(r) = lookup_singing_kanji_reading(&s) {
                        expanded.push_str(r);
                    } else if has_kana_char(&s) {
                        expanded.push(ch);
                    }
                }
                if !expanded.is_empty() {
                    parse_word_to_moras(&expanded)
                } else {
                    Vec::new()
                }
            }
        }
    } else {
        parse_word_to_moras(trimmed)
    };

    // Singing vowels are voiced by default (override Tokyo speech high-vowel devoicing)
    for m in &mut moras {
        m.devoiced = false;
    }
    moras
}

fn moras_to_kana_lyric(moras: &[JapaneseSyllableToken]) -> String {
    let mut out = String::new();
    for m in moras {
        if m.geminate && !m.kana.starts_with('っ') && !m.kana.starts_with('ッ') {
            out.push('っ');
        }
        if m.unit_type == JapaneseUnitType::Cv && m.cons == "w" && m.vowel == "a" && m.kana == "は"
        {
            out.push('わ');
        } else if m.unit_type == JapaneseUnitType::Cv
            && m.cons == "zero"
            && m.vowel == "e"
            && m.kana == "へ"
        {
            out.push('え');
        } else if !m.kana.is_empty() {
            out.push_str(&m.kana);
        } else if !m.romaji.is_empty() {
            out.push_str(&m.romaji);
        }
        if m.glottal_cut && !out.ends_with('っ') && !out.ends_with('ッ') {
            out.push('っ');
        }
    }
    out
}

/// Apply phrase-level Japanese singing particle (`は -> wa`, `へ -> e`) and Kanji reading resolution
/// across a contiguous Japanese phrase of `(note_indices, raw_lyric)` groups.
struct JaPhraseGroup {
    slot_indices: Vec<usize>,
    raw_lyric: String,
    moras: Vec<JapaneseSyllableToken>,
    mora_offset_in_phrase: usize,
}

/// Returns `true` if mora `mi` (out of `mora_count`) inside `raw_lyric` can represent a
/// literal grammatical particle (`'は'` or `'へ'`) rather than a Kanji reading.
///
/// In Japanese orthography, the particles `は` (`wa`) and `へ` (`e`) are always written in
/// Hiragana — never as the reading of a Kanji (e.g. `花` -> `はな`, `花飾り` -> `はなかざり`).
/// When `raw_lyric` contains Kanji (e.g. `"名は"`, `"大路へ"`, `"花は"`), only moras belonging
/// to a trailing non-Kanji suffix that literally contains `particle_ch` are eligible.
fn is_literal_particle_mora(
    raw_lyric: &str,
    mi: usize,
    mora_count: usize,
    particle_ch: char,
) -> bool {
    if !contains_japanese_kanji(raw_lyric) {
        return true;
    }
    let last_kanji_end = raw_lyric
        .char_indices()
        .rev()
        .find(|&(_, ch)| is_japanese_kanji(ch))
        .map(|(idx, ch)| idx + ch.len_utf8())
        .unwrap_or(0);
    let kana_tail = &raw_lyric[last_kanji_end..];
    if !kana_tail.contains(particle_ch) {
        return false;
    }
    let tail_moras = parse_word_to_moras(kana_tail);
    let tail_len = tail_moras.len();
    tail_len > 0 && mi >= mora_count.saturating_sub(tail_len)
}

fn apply_phrase_particle_and_kanji_resolution(groups: &mut [JaPhraseGroup]) {
    if groups.is_empty() {
        return;
    }

    // 1. Join full surface phrase and run `try_parse_japanese_sequence` so `jpreprocess` / bunsetsu
    //    particle analysis sees full multi-note words (e.g. `そ` + `ら` + `は` -> `そらは`) without panicking.
    let joined_surface: String = groups.iter().map(|g| g.raw_lyric.as_str()).collect();
    let phrase_syls: Vec<JapaneseSyllableToken> = try_parse_japanese_sequence(&joined_surface)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|t| match t {
            ParsedJapaneseToken::Syllable(s) => Some(s),
            ParsedJapaneseToken::Pause(_) => None,
        })
        .collect();

    let total_group_moras: usize = groups.iter().map(|g| g.moras.len()).sum();
    let jpreprocess_active = has_japanese_dict();
    if phrase_syls.len() == total_group_moras {
        // Exact 1:1 mora alignment with phrase-level analyzer: propagate particle `wa`/`e` & readings
        for g in groups.iter_mut() {
            for (local_i, m) in g.moras.iter_mut().enumerate() {
                let p_mora = &phrase_syls[g.mora_offset_in_phrase + local_i];
                if m.unit_type == JapaneseUnitType::Cv
                    && m.cons == "h"
                    && m.vowel == "a"
                    && p_mora.cons == "w"
                    && p_mora.vowel == "a"
                {
                    m.cons = "w".to_string();
                    m.romaji = "wa".to_string();
                } else if m.unit_type == JapaneseUnitType::Cv
                    && m.cons == "h"
                    && m.vowel == "e"
                    && p_mora.cons == "zero"
                    && p_mora.vowel == "e"
                {
                    m.cons = "zero".to_string();
                    m.romaji = "e".to_string();
                }
            }
        }
        // When `jpreprocess` morphological analysis already resolved the entire phrase cleanly,
        // skip the zero-dep surface heuristic so lexical `は/へ` (e.g. `花` after `と`) is never clobbered.
        if jpreprocess_active {
            return;
        }
    }

    // 2. Singing-aware contextual particle pass for zero-dep mode (handles phrases like
    //    `は る の お が わ は`, `き み へ`, `ぼ く の ゆ め は`, `み ら い へ の`)
    let g_count = groups.len();
    let mut flat_kana: Vec<(usize, usize, String)> = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for (mi, m) in g.moras.iter().enumerate() {
            let k = if m.kana.is_empty() {
                m.romaji.clone()
            } else {
                m.kana.clone()
            };
            flat_kana.push((gi, mi, k));
        }
    }

    let f_len = flat_kana.len();
    for fi in 0..f_len {
        let (gi, mi, ref k) = flat_kana[fi];
        if k == "は" {
            if !is_literal_particle_mora(&groups[gi].raw_lyric, mi, groups[gi].moras.len(), 'は') {
                continue;
            }
            let prev_k = if fi > 0 {
                Some(flat_kana[fi - 1].2.as_str())
            } else {
                None
            };
            let next_k = if fi + 1 < f_len {
                Some(flat_kana[fi + 1].2.as_str())
            } else {
                None
            };
            let is_compound_after_particle =
                matches!(prev_k, Some("に" | "で" | "と" | "へ" | "も"));
            let is_dewa_pattern =
                prev_k == Some("で") && matches!(next_k, Some("な" | "あ" | "い"));
            let is_lexical_ha_word = matches!(prev_k, Some("は" | "あ" | "わ" | "お" | "や"));
            let is_phrase_final_topic = fi >= 2 && fi + 1 == f_len && !is_lexical_ha_word;
            let is_mid_phrase_topic_after_pronoun_or_kanji = fi >= 1
                && !is_lexical_ha_word
                && (gi > 0 && contains_japanese_kanji(&groups[gi - 1].raw_lyric)
                    || (fi >= 2
                        && matches!(
                            (flat_kana[fi - 2].2.as_str(), flat_kana[fi - 1].2.as_str()),
                            ("そ", "ら")
                                | ("き", "み")
                                | ("ぼ", "く")
                                | ("ゆ", "め")
                                | ("は", "な")
                                | ("か", "ぜ")
                                | ("う", "み")
                                | ("ほ", "し")
                                | ("つ", "き")
                                | ("あ", "い")
                                | ("こ", "い")
                                | ("い", "ま")
                                | ("が", "わ")
                                | ("た", "し")
                                | ("な", "た")
                                | ("こ", "ろ")
                                | ("か", "い")
                                | ("ら", "い")
                                | ("そ", "れ")
                                | ("こ", "れ")
                                | ("あ", "れ")
                                | ("だ", "れ")
                        )));
            if is_compound_after_particle
                || is_dewa_pattern
                || is_phrase_final_topic
                || is_mid_phrase_topic_after_pronoun_or_kanji
            {
                let m = &mut groups[gi].moras[mi];
                if m.unit_type == JapaneseUnitType::Cv && m.cons == "h" && m.vowel == "a" {
                    m.cons = "w".to_string();
                    m.romaji = "wa".to_string();
                }
            }
        } else if k == "へ" && fi > 0 {
            if !is_literal_particle_mora(&groups[gi].raw_lyric, mi, groups[gi].moras.len(), 'へ') {
                continue;
            }
            let prev_k = flat_kana[fi - 1].2.as_str();
            let next_k = if fi + 1 < f_len {
                Some(flat_kana[fi + 1].2.as_str())
            } else {
                None
            };
            let is_lexical_he = matches!(prev_k, "え" | "へ");
            let followed_by_particle = matches!(next_k, Some("と" | "の" | "は" | "も"));
            let is_phrase_final = fi + 1 == f_len;
            let after_multi_mora_or_kanji =
                fi >= 2 || (gi > 0 && contains_japanese_kanji(&groups[gi - 1].raw_lyric));
            if !is_lexical_he
                && (is_phrase_final
                    || followed_by_particle
                    || (after_multi_mora_or_kanji && g_count >= 2))
            {
                let m = &mut groups[gi].moras[mi];
                if m.unit_type == JapaneseUnitType::Cv && m.cons == "h" && m.vowel == "e" {
                    m.cons = "zero".to_string();
                    m.romaji = "e".to_string();
                }
            }
        }
    }
}

/// Resolve a full score's Japanese note lyrics using phrase-level Kanji expansion,
/// `は -> wa` / `へ -> e` particle resolution, and `+` multi-mora continuation.
///
/// Only notes where `note_langs[i] == SingingLanguage::Ja` (or all notes if `note_langs` is `None`)
/// are grouped into Japanese phrases; non-Japanese notes flush the current phrase cleanly.
pub fn resolve_japanese_singing_phrase(
    notes: &[SingingNote],
    parsed_midis: &[Option<f64>],
    note_langs: Option<&[SingingLanguage]>,
) -> Vec<Option<ResolvedJapaneseSingingNote>> {
    let n = notes.len();
    let mut out: Vec<Option<ResolvedJapaneseSingingNote>> = vec![None; n];
    let mut phrase_groups: Vec<JaPhraseGroup> = Vec::new();
    let mut phrase_mora_cursor = 0usize;

    let flush_phrase = |groups: &mut Vec<JaPhraseGroup>,
                        mora_cursor: &mut usize,
                        out: &mut [Option<ResolvedJapaneseSingingNote>]| {
        if groups.is_empty() {
            return;
        }
        apply_phrase_particle_and_kanji_resolution(groups);
        for g in groups.drain(..) {
            let slot_count = g.slot_indices.len();
            if slot_count == 1 {
                let ni = g.slot_indices[0];
                let norm = moras_to_kana_lyric(&g.moras);
                let normalized_lyric = if norm.is_empty() {
                    g.raw_lyric.clone()
                } else {
                    norm
                };
                out[ni] = Some(ResolvedJapaneseSingingNote {
                    index: ni,
                    kind: JapaneseSingingNoteKind::Lyric,
                    display_text: g.raw_lyric,
                    normalized_lyric,
                    moras: g.moras,
                    is_continuation_plus: false,
                });
            } else {
                // Distribute expanded moras across `slot_indices` (e.g. `桜` `+` `+` -> `さ`, `く`, `ら`)
                let total_moras = g.moras.len();
                for (s_idx, &ni) in g.slot_indices.iter().enumerate() {
                    if s_idx < total_moras {
                        let assigned = if s_idx + 1 == slot_count && total_moras > slot_count {
                            g.moras[s_idx..].to_vec()
                        } else {
                            vec![g.moras[s_idx].clone()]
                        };
                        let norm = moras_to_kana_lyric(&assigned);
                        let disp = if s_idx == 0 {
                            g.raw_lyric.clone()
                        } else if !norm.is_empty() {
                            norm.clone()
                        } else {
                            format!("{}({})", g.raw_lyric, s_idx + 1)
                        };
                        let normalized_lyric = if norm.is_empty() {
                            "あ".to_string()
                        } else {
                            norm
                        };
                        out[ni] = Some(ResolvedJapaneseSingingNote {
                            index: ni,
                            kind: JapaneseSingingNoteKind::Lyric,
                            display_text: disp,
                            normalized_lyric,
                            moras: assigned,
                            is_continuation_plus: s_idx > 0,
                        });
                    } else {
                        out[ni] = Some(ResolvedJapaneseSingingNote {
                            index: ni,
                            kind: JapaneseSingingNoteKind::Melisma,
                            display_text: "-".to_string(),
                            normalized_lyric: "-".to_string(),
                            moras: Vec::new(),
                            is_continuation_plus: true,
                        });
                    }
                }
            }
        }
        *mora_cursor = 0;
    };

    let is_ja_idx = |idx: usize| -> bool {
        note_langs
            .and_then(|arr| arr.get(idx).copied())
            .is_none_or(|l| l == SingingLanguage::Ja)
    };

    let mut i = 0usize;
    while i < n {
        if !is_ja_idx(i) {
            flush_phrase(&mut phrase_groups, &mut phrase_mora_cursor, &mut out);
            i += 1;
            continue;
        }
        let midi = parsed_midis.get(i).copied().flatten();
        let raw = notes[i].lyric.as_deref().unwrap_or("").trim();

        if is_rest_lyric_token(raw, midi) {
            flush_phrase(&mut phrase_groups, &mut phrase_mora_cursor, &mut out);
            out[i] = Some(ResolvedJapaneseSingingNote {
                index: i,
                kind: JapaneseSingingNoteKind::Rest,
                display_text: if notes[i].breath.unwrap_or(false) {
                    "breath".to_string()
                } else {
                    String::new()
                },
                normalized_lyric: String::new(),
                moras: Vec::new(),
                is_continuation_plus: false,
            });
            i += 1;
            continue;
        }

        if is_melisma_lyric_token(raw) {
            // Do NOT flush phrase on melisma so `そ` `-` `ら` `は` still sees `そらは`!
            out[i] = Some(ResolvedJapaneseSingingNote {
                index: i,
                kind: JapaneseSingingNoteKind::Melisma,
                display_text: "-".to_string(),
                normalized_lyric: "-".to_string(),
                moras: Vec::new(),
                is_continuation_plus: false,
            });
            i += 1;
            continue;
        }

        if is_ja_geminate_token(raw) {
            out[i] = Some(ResolvedJapaneseSingingNote {
                index: i,
                kind: JapaneseSingingNoteKind::GeminateBeat,
                display_text: "っ".to_string(),
                normalized_lyric: "っ".to_string(),
                moras: Vec::new(),
                is_continuation_plus: false,
            });
            i += 1;
            continue;
        }

        if is_syllable_cont_token(raw) {
            // Orphan `+` without preceding lyric -> treat as melisma
            out[i] = Some(ResolvedJapaneseSingingNote {
                index: i,
                kind: JapaneseSingingNoteKind::Melisma,
                display_text: "-".to_string(),
                normalized_lyric: "-".to_string(),
                moras: Vec::new(),
                is_continuation_plus: true,
            });
            i += 1;
            continue;
        }

        // Collect `+` continuation notes belonging to this lyric head (e.g. `桜` `+` `+`)
        let mut slot_indices = vec![i];
        let mut scan = i + 1;
        while scan < n && is_ja_idx(scan) {
            let s_midi = parsed_midis.get(scan).copied().flatten();
            let s_raw = notes[scan].lyric.as_deref().unwrap_or("").trim();
            if is_rest_lyric_token(s_raw, s_midi) {
                break;
            }
            if is_syllable_cont_token(s_raw) {
                slot_indices.push(scan);
                scan += 1;
            } else if is_melisma_lyric_token(s_raw) {
                out[scan] = Some(ResolvedJapaneseSingingNote {
                    index: scan,
                    kind: JapaneseSingingNoteKind::Melisma,
                    display_text: "-".to_string(),
                    normalized_lyric: "-".to_string(),
                    moras: Vec::new(),
                    is_continuation_plus: false,
                });
                scan += 1;
            } else {
                break;
            }
        }

        let eff_raw = if raw.is_empty() { "あ" } else { raw };
        let moras = expand_single_ja_surface_to_moras(eff_raw);
        let offset = phrase_mora_cursor;
        phrase_mora_cursor += moras.len();
        phrase_groups.push(JaPhraseGroup {
            slot_indices,
            raw_lyric: eff_raw.to_string(),
            moras,
            mora_offset_in_phrase: offset,
        });

        i = scan;
    }

    flush_phrase(&mut phrase_groups, &mut phrase_mora_cursor, &mut out);
    out
}

/// Preview entry describing how a Japanese lyric word/token expands into singing moras and
/// how many trailing `+` continuation note slots are needed in a score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseLyricMoraPreview {
    /// Original surface lyric token (e.g. `"大路"`, `"一番"`, `"花飾り"`, `"名は"`).
    pub surface: String,
    /// Particle-resolved singing kana string (e.g. `"なは"` -> `"なわ"`, `"花"` -> `"はな"`).
    pub kana: String,
    /// Per-mora romaji labels that will be distributed across note slots (`head` + `+` continuations).
    pub moras_romaji: Vec<String>,
    /// Total mora count (`moras_romaji.len()`).
    pub slot_count: usize,
    /// Number of `+` continuation notes required after the head note (`slot_count.saturating_sub(1)`).
    pub plus_slots_needed: usize,
}

/// Inspect a whitespace-separated Japanese lyric phrase (e.g. `"愛しい 君 と 花 も 月 も"` or
/// `"大路 一番 栄華"`) ahead of synthesis to see exact singing mora readings, particle resolutions
/// (`は -> wa`, `へ -> e`), and exact `+` continuation slot counts (`大路` vs `一番`).
pub fn preview_japanese_singing_moras(phrase: &str) -> Vec<JapaneseLyricMoraPreview> {
    let tokens: Vec<&str> = phrase
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<JaPhraseGroup> = Vec::with_capacity(tokens.len());
    let mut cursor = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        let moras = expand_single_ja_surface_to_moras(tok);
        let offset = cursor;
        cursor += moras.len();
        groups.push(JaPhraseGroup {
            slot_indices: vec![idx],
            raw_lyric: (*tok).to_string(),
            moras,
            mora_offset_in_phrase: offset,
        });
    }
    apply_phrase_particle_and_kanji_resolution(&mut groups);
    groups
        .into_iter()
        .map(|g| {
            let kana = moras_to_kana_lyric(&g.moras);
            let moras_romaji: Vec<String> = g
                .moras
                .iter()
                .map(|m| {
                    if !m.romaji.is_empty() {
                        m.romaji.clone()
                    } else {
                        m.kana.clone()
                    }
                })
                .collect();
            let slot_count = moras_romaji.len();
            JapaneseLyricMoraPreview {
                surface: g.raw_lyric,
                kana,
                moras_romaji,
                slot_count,
                plus_slots_needed: slot_count.saturating_sub(1),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ja_notes(lyrics: &[&str]) -> (Vec<SingingNote>, Vec<Option<f64>>) {
        let notes: Vec<SingingNote> = lyrics
            .iter()
            .map(|l| SingingNote::new("C4", 1.0, *l))
            .collect();
        let midis = vec![Some(60.0); notes.len()];
        (notes, midis)
    }

    #[test]
    fn test_kanji_ha_not_rewritten_to_wa_while_particles_still_resolve() {
        // 1) `愛しい君と 花も月も`: `花` after particle `と` MUST sing `ha-na`, NEVER `wa-na`!
        let (notes, midis) =
            make_ja_notes(&["いとし", "きみ", "と", "花", "+", "も", "月", "+", "も"]);
        let resolved = resolve_japanese_singing_phrase(&notes, &midis, None);
        let hana_head = resolved[3].as_ref().expect("花 head");
        assert_eq!(
            hana_head.moras[0].cons, "h",
            "花 after と must stay 'ha', got {:?}",
            hana_head.moras[0]
        );
        assert_eq!(hana_head.moras[0].romaji, "ha");
        assert_eq!(hana_head.normalized_lyric, "は");

        // 2) `赤き絹 花飾り`: `花` after Kanji `絹` MUST sing `ha-na`, NEVER `wa-na`!
        let (notes2, midis2) = make_ja_notes(&["赤", "+", "き", "絹", "+", "花", "+", "かざり"]);
        let resolved2 = resolve_japanese_singing_phrase(&notes2, &midis2, None);
        let hana2 = resolved2[5].as_ref().expect("花 after 絹");
        assert_eq!(
            hana2.moras[0].cons, "h",
            "花 after 絹 must stay 'ha', got {:?}",
            hana2.moras[0]
        );
        assert_eq!(hana2.moras[0].romaji, "ha");

        // Also test single-token `花飾り` (with Kanji `花` at mora 0) directly via preview helper
        let prev_kaza = preview_japanese_singing_moras("赤き 絹 花飾り");
        assert_eq!(prev_kaza.len(), 3);
        if let Some(first_romaji) = prev_kaza[2].moras_romaji.first() {
            assert_eq!(
                first_romaji, "ha",
                "花飾り must start with 'ha', got {:?}",
                prev_kaza[2]
            );
        }

        // 3) `愛しい君と 花も月も` directly via preview helper
        let prev_sabi = preview_japanese_singing_moras("愛しい 君 と 花 も 月 も");
        assert_eq!(prev_sabi[3].surface, "花");
        assert_eq!(prev_sabi[3].moras_romaji, vec!["ha", "na"]);
        assert_eq!(prev_sabi[3].slot_count, 2);
        assert_eq!(prev_sabi[3].plus_slots_needed, 1);

        // 4) `花は` (Kanji `花` + literal trailing particle `は`): mora 0 stays `ha`, mora 2 becomes `wa`
        let prev_hanawa = preview_japanese_singing_moras("花は さく");
        assert_eq!(prev_hanawa[0].moras_romaji, vec!["ha", "na", "wa"]);

        // 5) Genuine grammatical particles `名は一番` (`wa`) and `大路へ` (`e`) MUST still resolve!
        let (notes_wa, midis_wa) = make_ja_notes(&["名", "は", "いち", "ばん"]);
        let res_wa = resolve_japanese_singing_phrase(&notes_wa, &midis_wa, None);
        let wa_tok = res_wa[1].as_ref().expect("は after 名");
        assert_eq!(
            wa_tok.moras[0].cons, "w",
            "particle は in 名は must be 'wa', got {:?}",
            wa_tok.moras[0]
        );
        assert_eq!(wa_tok.moras[0].romaji, "wa");

        let (notes_he, midis_he) = make_ja_notes(&["おおじ", "へ"]);
        let res_he = resolve_japanese_singing_phrase(&notes_he, &midis_he, None);
        let e_tok = res_he[1].as_ref().expect("へ after おおじ");
        assert_eq!(
            e_tok.moras[0].cons, "zero",
            "particle へ in 大路へ must be 'e', got {:?}",
            e_tok.moras[0]
        );
        assert_eq!(e_tok.moras[0].romaji, "e");

        // Also check combined Kanji+particle tokens `名は` and `大路へ`
        let prev_na_wa = preview_japanese_singing_moras("名は いちばん");
        assert_eq!(
            prev_na_wa[0].moras_romaji.last().map(String::as_str),
            Some("wa"),
            "名は must end with 'wa', got {:?}",
            prev_na_wa[0]
        );
        let prev_oji_e = preview_japanese_singing_moras("おおじ へ");
        assert_eq!(prev_oji_e[1].moras_romaji, vec!["e"]);
    }

    #[test]
    fn test_preview_japanese_singing_moras_counts() {
        let preview = preview_japanese_singing_moras("桜 は さく");
        assert_eq!(preview.len(), 3);
        assert_eq!(preview[0].surface, "桜");
        assert_eq!(preview[0].slot_count, 3);
        assert_eq!(preview[0].plus_slots_needed, 2);
        assert_eq!(preview[0].moras_romaji, vec!["sa", "ku", "ra"]);
        assert_eq!(preview[1].moras_romaji, vec!["wa"]);
        assert_eq!(preview[1].slot_count, 1);
        assert_eq!(preview[1].plus_slots_needed, 0);
    }
}
