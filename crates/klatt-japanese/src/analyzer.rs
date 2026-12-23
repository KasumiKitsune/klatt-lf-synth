//! Optional pure-Rust `jpreprocess` (OpenJTalk) morphological, reading,
//! particle (`は/へ/を`), counter/digit, and Tokyo pitch-accent frontend bridge.
//!
//! - Default (`default = []`): zero external NLP dependencies; runtime dict loader APIs
//!   remain exported and return clean errors / `false` so downstream crates (`klatt-core`,
//!   `klatt-py`, `klatt-wasm`) compile uniformly regardless of enabled features.
//! - `feature = "jpreprocess"`: pure-Rust OpenJTalk NJD engine with ZERO build-time downloads;
//!   call `load_japanese_dict_bytes` (works in WASM & native) or `load_japanese_dict_dir`.
//! - `feature = "jpreprocess-embedded"`: statically embeds NAIST-JDIC and lazily initializes
//!   on first use (zero external files required at runtime).

use crate::types::ParsedJapaneseToken;

/// Returns `true` if this build was compiled with the `jpreprocess` engine feature.
#[inline]
pub const fn is_jpreprocess_enabled() -> bool {
    cfg!(feature = "jpreprocess")
}

#[cfg(not(feature = "jpreprocess"))]
mod imp {
    use crate::types::ParsedJapaneseToken;

    pub fn has_japanese_dict() -> bool {
        false
    }

    pub fn load_japanese_dict_bytes(_bytes: &[u8]) -> Result<(), String> {
        Err("klatt-japanese was built without the `jpreprocess` feature".to_string())
    }

    pub fn load_japanese_dict_dir(_path: &str) -> Result<(), String> {
        Err("klatt-japanese was built without the `jpreprocess` feature".to_string())
    }

    pub fn clear_japanese_dict() {}

    pub fn pack_japanese_dict_dir(_path: &str) -> Result<Vec<u8>, String> {
        Err("klatt-japanese was built without the `jpreprocess` feature".to_string())
    }

    pub(crate) fn analyze_sequence_with_jpreprocess(
        _input: &str,
    ) -> Option<Result<Vec<ParsedJapaneseToken>, String>> {
        None
    }
}

#[cfg(feature = "jpreprocess")]
mod imp {
    use std::path::Path;
    use std::sync::{Arc, OnceLock, RwLock};

    use jpreprocess::{DefaultTokenizer, JPreprocess, SystemDictionaryConfig};
    use jpreprocess_core::pos::{Kigou, POS};
    use jpreprocess_core::pronunciation::phoneme::{Consonant, Vowel};
    use jpreprocess_core::pronunciation::MoraEnum;
    use jpreprocess_njd::NJDNode;
    use lindera_dictionary::dictionary::character_definition::CharacterDefinition;
    use lindera_dictionary::dictionary::connection_cost_matrix::ConnectionCostMatrix;
    use lindera_dictionary::dictionary::metadata::Metadata;
    use lindera_dictionary::dictionary::prefix_dictionary::PrefixDictionary;
    use lindera_dictionary::dictionary::unknown_dictionary::UnknownDictionary;
    use lindera_dictionary::dictionary::Dictionary;

    use crate::lexicon::{
        katakana_to_hiragana_preserve_choon, lookup_extended_kana_digraph,
        lookup_extended_kana_monograph,
    };
    use crate::types::{
        JapanesePauseToken, JapanesePitchLabel, JapaneseSyllableToken, JapaneseUnitType,
        ParsedJapaneseToken,
    };

    const KJPD_MAGIC: &[u8; 4] = b"KJPD";
    const KJPD_VERSION: u32 = 1;
    const DICT_FILE_NAMES: [&str; 8] = [
        "metadata.json",
        "char_def.bin",
        "matrix.mtx",
        "unk.bin",
        "dict.da",
        "dict.vals",
        "dict.wordsidx",
        "dict.words",
    ];

    struct AnalyzerState {
        engine: Option<Arc<JPreprocess<DefaultTokenizer>>>,
        embedded_disabled: bool,
    }

    impl Default for AnalyzerState {
        fn default() -> Self {
            Self {
                engine: None,
                embedded_disabled: false,
            }
        }
    }

    fn analyzer_state() -> &'static RwLock<AnalyzerState> {
        static STATE: OnceLock<RwLock<AnalyzerState>> = OnceLock::new();
        STATE.get_or_init(|| RwLock::new(AnalyzerState::default()))
    }

    #[cfg(feature = "jpreprocess-embedded")]
    fn embedded_engine() -> Option<Arc<JPreprocess<DefaultTokenizer>>> {
        static EMBEDDED: OnceLock<Option<Arc<JPreprocess<DefaultTokenizer>>>> = OnceLock::new();
        EMBEDDED
            .get_or_init(|| {
                let cfg = SystemDictionaryConfig::Bundled(
                    jpreprocess::kind::JPreprocessDictionaryKind::NaistJdic,
                );
                cfg.load()
                    .ok()
                    .map(|dict| Arc::new(JPreprocess::with_dictionaries(dict, None)))
            })
            .clone()
    }

    #[cfg(not(feature = "jpreprocess-embedded"))]
    fn embedded_engine() -> Option<Arc<JPreprocess<DefaultTokenizer>>> {
        None
    }

    fn active_engine() -> Option<Arc<JPreprocess<DefaultTokenizer>>> {
        let guard = analyzer_state().read().ok()?;
        if let Some(ref eng) = guard.engine {
            return Some(Arc::clone(eng));
        }
        if !guard.embedded_disabled {
            return embedded_engine();
        }
        None
    }

    pub fn has_japanese_dict() -> bool {
        active_engine().is_some()
    }

    pub fn clear_japanese_dict() {
        if let Ok(mut guard) = analyzer_state().write() {
            guard.engine = None;
            guard.embedded_disabled = true;
        }
    }

    fn parse_kjpd_bundle(bytes: &[u8]) -> Result<[&[u8]; 8], String> {
        if bytes.len() < 8 || &bytes[0..4] != KJPD_MAGIC {
            return Err("Not a KJPD bundle".to_string());
        }
        let ver = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if ver != KJPD_VERSION {
            return Err(format!("Unsupported KJPD dictionary bundle version: {ver}"));
        }
        let mut cursor = 8usize;
        let mut slices: [&[u8]; 8] = [&[]; 8];
        for (i, slot) in slices.iter_mut().enumerate() {
            if cursor + 4 > bytes.len() {
                return Err(format!("Truncated KJPD bundle at section {i}"));
            }
            let len = u32::from_le_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            cursor += 4;
            if cursor + len > bytes.len() {
                return Err(format!(
                    "Truncated KJPD payload for {} (need {len} bytes)",
                    DICT_FILE_NAMES[i]
                ));
            }
            *slot = &bytes[cursor..cursor + len];
            cursor += len;
        }
        Ok(slices)
    }

    fn parse_tar_bundle(bytes: &[u8]) -> Result<[&[u8]; 8], String> {
        if bytes.len() < 512 {
            return Err(
                "Dictionary buffer too small (expected KJPD bundle or POSIX tar)".to_string(),
            );
        }
        let mut slices: [Option<&[u8]>; 8] = [None; 8];
        let mut pos = 0usize;
        while pos + 512 <= bytes.len() {
            let header = &bytes[pos..pos + 512];
            if header.iter().all(|&b| b == 0) {
                break;
            }
            let name_raw = &header[0..100];
            let name_end = name_raw.iter().position(|&b| b == 0).unwrap_or(100);
            let name_str = std::str::from_utf8(&name_raw[..name_end]).unwrap_or("");
            let size_raw = &header[124..136];
            let size_str = std::str::from_utf8(size_raw)
                .unwrap_or("")
                .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
            let file_size = usize::from_str_radix(size_str, 8)
                .map_err(|_| format!("Invalid tar octal size header for `{name_str}`"))?;
            pos += 512;
            if pos + file_size > bytes.len() {
                return Err(format!("Truncated tar entry `{name_str}`"));
            }
            let data = &bytes[pos..pos + file_size];
            let base = name_str.rsplit('/').next().unwrap_or(name_str);
            for (idx, expected) in DICT_FILE_NAMES.iter().enumerate() {
                if base == *expected {
                    slices[idx] = Some(data);
                }
            }
            let padded = (file_size + 511) & !511;
            pos = pos.saturating_add(padded);
        }

        let mut out: [&[u8]; 8] = [&[]; 8];
        for i in 0..8 {
            out[i] = slices[i].ok_or_else(|| {
                format!(
                    "Dictionary archive is missing required file `{}`",
                    DICT_FILE_NAMES[i]
                )
            })?;
        }
        Ok(out)
    }

    fn build_dictionary_from_parts(parts: [&[u8]; 8]) -> Result<Dictionary, String> {
        let metadata: Metadata = serde_json::from_slice(parts[0])
            .map_err(|e| format!("Failed to parse dictionary metadata.json: {e}"))?;

        let mut char_aligned = rkyv::util::AlignedVec::<16>::new();
        char_aligned.extend_from_slice(parts[1]);
        let character_definition = CharacterDefinition::load(&char_aligned)
            .map_err(|e| format!("Failed to load char_def.bin: {e}"))?;

        let connection_cost_matrix = ConnectionCostMatrix::load(parts[2].to_vec())
            .map_err(|e| format!("Failed to load matrix.mtx: {e}"))?;

        let mut unk_aligned = rkyv::util::AlignedVec::<16>::new();
        unk_aligned.extend_from_slice(parts[3]);
        let unknown_dictionary = UnknownDictionary::load(&unk_aligned)
            .map_err(|e| format!("Failed to load unk.bin: {e}"))?;

        let prefix_dictionary = PrefixDictionary::load(
            parts[4].to_vec(),
            parts[5].to_vec(),
            parts[6].to_vec(),
            parts[7].to_vec(),
            true,
        )
        .map_err(|e| format!("Failed to load prefix dictionary: {e}"))?;

        Ok(Dictionary {
            prefix_dictionary,
            connection_cost_matrix,
            character_definition,
            unknown_dictionary,
            metadata,
        })
    }

    /// Load a compiled `jpreprocess` / `naist-jdic` dictionary from an in-memory byte buffer
    /// (either a `KJPD` v1 packed bundle or an uncompressed POSIX `.tar` archive).
    /// Works identically in native Rust, PyO3, and WebAssembly (`wasm32-unknown-unknown`).
    pub fn load_japanese_dict_bytes(bytes: &[u8]) -> Result<(), String> {
        let parts = if bytes.len() >= 4 && &bytes[0..4] == KJPD_MAGIC {
            parse_kjpd_bundle(bytes)?
        } else {
            parse_tar_bundle(bytes)?
        };
        let dict = build_dictionary_from_parts(parts)?;
        let engine = Arc::new(JPreprocess::with_dictionaries(dict, None));
        let mut guard = analyzer_state()
            .write()
            .map_err(|_| "Failed to acquire Japanese analyzer write lock".to_string())?;
        guard.engine = Some(engine);
        guard.embedded_disabled = false;
        Ok(())
    }

    /// Load a compiled `jpreprocess` / `naist-jdic` dictionary directory from disk.
    pub fn load_japanese_dict_dir(path: &str) -> Result<(), String> {
        let p = Path::new(path);
        let dict = SystemDictionaryConfig::File(p.to_path_buf())
            .load()
            .map_err(|e| format!("Failed to load Japanese dictionary from `{path}`: {e}"))?;
        let engine = Arc::new(JPreprocess::with_dictionaries(dict, None));
        let mut guard = analyzer_state()
            .write()
            .map_err(|_| "Failed to acquire Japanese analyzer write lock".to_string())?;
        guard.engine = Some(engine);
        guard.embedded_disabled = false;
        Ok(())
    }

    /// Pack a compiled `jpreprocess` dictionary directory into a single `KJPD` v1 byte buffer
    /// suitable for `load_japanese_dict_bytes` (e.g. for WASM or in-memory distribution).
    pub fn pack_japanese_dict_dir(path: &str) -> Result<Vec<u8>, String> {
        let dir = Path::new(path);
        let mut out = Vec::new();
        out.extend_from_slice(KJPD_MAGIC);
        out.extend_from_slice(&KJPD_VERSION.to_le_bytes());
        for fname in DICT_FILE_NAMES {
            let fpath = dir.join(fname);
            let data = std::fs::read(&fpath)
                .map_err(|e| format!("Failed to read `{}`: {e}", fpath.display()))?;
            let len_u32 = u32::try_from(data.len())
                .map_err(|_| format!("Dictionary file `{fname}` exceeds 4 GiB"))?;
            out.extend_from_slice(&len_u32.to_le_bytes());
            out.extend_from_slice(&data);
        }
        Ok(out)
    }

    #[derive(Debug, Clone)]
    enum NjdRawMoraKind {
        Cv {
            cons: String,
            vowel: String,
            kana: String,
            romaji: String,
        },
        Q {
            kana: String,
        },
        N {
            kana: String,
        },
        R,
    }

    #[derive(Debug, Clone)]
    struct NjdAp {
        accent: usize,
        moras: Vec<NjdRawMoraKind>,
        is_question: bool,
        ends_with_ka_question: bool,
        has_wh_word: bool,
    }

    fn is_wh_surface(s: &str) -> bool {
        matches!(
            s,
            "何" | "なに"
                | "なん"
                | "誰"
                | "だれ"
                | "どなた"
                | "どこ"
                | "何処"
                | "いつ"
                | "何時"
                | "どう"
                | "なぜ"
                | "何故"
                | "どうして"
                | "どれ"
                | "どの"
                | "どちら"
                | "どっち"
                | "いくら"
                | "いくつ"
                | "どんな"
        )
    }

    fn is_major_punct_str(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c,
                '。' | '．' | '.' | '?' | '？' | '!' | '！' | '\n' | ';' | '；'
            )
        })
    }

    fn is_minor_punct_str(s: &str) -> bool {
        s.chars()
            .any(|c| matches!(c, '、' | '，' | ',' | '/' | '|' | '・'))
    }

    fn map_jpreprocess_mora(
        mora: &jpreprocess_core::pronunciation::Mora,
    ) -> Option<NjdRawMoraKind> {
        match mora.mora_enum {
            MoraEnum::Touten | MoraEnum::Question => None,
            MoraEnum::Long => Some(NjdRawMoraKind::R),
            MoraEnum::Xtsu => Some(NjdRawMoraKind::Q {
                kana: "っ".to_string(),
            }),
            MoraEnum::N => Some(NjdRawMoraKind::N {
                kana: "ん".to_string(),
            }),
            _ => {
                // Convert katakana pronunciation mora to hiragana (strip any OpenJTalk devoicing quote `’`).
                let raw_kata = mora.to_string().replace('’', "");
                let hira = katakana_to_hiragana_preserve_choon(&raw_kata);
                if let Some((cons, vowel, rom)) = lookup_extended_kana_digraph(&hira) {
                    return Some(NjdRawMoraKind::Cv {
                        cons: cons.to_string(),
                        vowel: vowel.to_string(),
                        kana: hira,
                        romaji: rom.to_string(),
                    });
                }
                if let Some((cons, vowel, rom)) = lookup_extended_kana_monograph(&hira) {
                    return Some(NjdRawMoraKind::Cv {
                        cons: cons.to_string(),
                        vowel: vowel.to_string(),
                        kana: hira,
                        romaji: rom.to_string(),
                    });
                }
                // Fallback via jpreprocess phoneme decomposition for rare loanword moras
                // (e.g. `ヴャ/スィ/ズィ/ティェ/クヮ`).
                let (c_opt, v_opt) = mora.phonemes();
                let vowel = match v_opt {
                    Some(Vowel::A) => "a",
                    Some(Vowel::I) => "i",
                    Some(Vowel::U) => "u",
                    Some(Vowel::E) => "e",
                    Some(Vowel::O) => "o",
                    _ => "a",
                };
                let cons = match c_opt {
                    None => "zero",
                    Some(Consonant::K) => "k",
                    Some(Consonant::Ky) => "kj",
                    Some(Consonant::G) => "g",
                    Some(Consonant::Gy) => "gj",
                    Some(Consonant::S) => "s",
                    Some(Consonant::Sh) => "ɕ",
                    Some(Consonant::Z) => "dz",
                    Some(Consonant::J) => "dʑ",
                    Some(Consonant::T) => "t",
                    Some(Consonant::Ty) => "tɕ",
                    Some(Consonant::Ch) => "tɕ",
                    Some(Consonant::Ts) => "ts",
                    Some(Consonant::D) => "d",
                    Some(Consonant::Dy) => "dʑ",
                    Some(Consonant::N) => "n",
                    Some(Consonant::Ny) => "ɲ",
                    Some(Consonant::H) => "h",
                    Some(Consonant::Hy) => "ç",
                    Some(Consonant::F) => "ɸ",
                    Some(Consonant::B) => "b",
                    Some(Consonant::By) => "bj",
                    Some(Consonant::P) => "p",
                    Some(Consonant::Py) => "pj",
                    Some(Consonant::M) => "m",
                    Some(Consonant::My) => "mj",
                    Some(Consonant::Y) => "j",
                    Some(Consonant::R) => "ɾ",
                    Some(Consonant::Ry) => "ɾj",
                    Some(Consonant::W) => "w",
                    Some(Consonant::V) => "v",
                    Some(_) => "zero",
                };
                let rom = if cons == "zero" {
                    vowel.to_string()
                } else {
                    format!("{cons}{vowel}")
                };
                Some(NjdRawMoraKind::Cv {
                    cons: cons.to_string(),
                    vowel: vowel.to_string(),
                    kana: hira,
                    romaji: rom,
                })
            }
        }
    }

    fn build_ap_syllables(ap: &NjdAp) -> Vec<JapaneseSyllableToken> {
        let total_moras = ap.moras.len();
        if total_moras == 0 {
            return Vec::new();
        }
        let accent_kernel = if ap.accent > total_moras {
            total_moras
        } else {
            ap.accent
        };

        let mut mora_pitches = Vec::with_capacity(total_moras);
        for m_idx in 0..total_moras {
            let pos = m_idx + 1;
            let lbl = if total_moras == 1 {
                if accent_kernel == 1 {
                    JapanesePitchLabel::HStar
                } else {
                    JapanesePitchLabel::H
                }
            } else if accent_kernel == 1 {
                if pos == 1 {
                    JapanesePitchLabel::HStar
                } else {
                    JapanesePitchLabel::L
                }
            } else if accent_kernel == 0 {
                if pos == 1 {
                    JapanesePitchLabel::L
                } else {
                    JapanesePitchLabel::H
                }
            } else if pos == 1 {
                JapanesePitchLabel::L
            } else if pos < accent_kernel {
                JapanesePitchLabel::H
            } else if pos == accent_kernel {
                JapanesePitchLabel::HStar
            } else {
                JapanesePitchLabel::L
            };
            mora_pitches.push(lbl);
        }

        let mut syllables: Vec<JapaneseSyllableToken> = Vec::new();
        let mut pending_geminate = false;
        let mut pending_gem_pitch: Option<JapanesePitchLabel> = None;
        let mut pending_gem_kana = String::new();

        for (idx, rm) in ap.moras.iter().enumerate() {
            let m_pitch = mora_pitches[idx];
            match rm {
                NjdRawMoraKind::Q { kana } => {
                    pending_geminate = true;
                    pending_gem_pitch = Some(m_pitch);
                    pending_gem_kana.push_str(kana);
                }
                NjdRawMoraKind::R => {
                    // Explicit long-vowel mora `ー` from NJD pronunciation!
                    // Unlike the fallback parser, we NEVER blindly merge `o+u` or `e+i` here
                    // because NJD already distinguished true long vowels (`ー`) from morpheme
                    // boundaries (`オモウ`, `ケイト`, `リンゴオ`).
                    if let Some(prev) = syllables.last_mut() {
                        if prev.unit_type == JapaneseUnitType::Cv {
                            prev.long = true;
                            prev.mora_count += 1;
                            prev.mora_pitches.push(m_pitch);
                            prev.kana.push('ー');
                            let v = prev.vowel.clone();
                            prev.romaji.push_str(&v);
                            if m_pitch == JapanesePitchLabel::HStar {
                                prev.accented_mora_offset = (prev.mora_pitches.len() - 1) as i32;
                            }
                        }
                    }
                }
                NjdRawMoraKind::N { kana } => {
                    syllables.push(JapaneseSyllableToken {
                        unit_type: JapaneseUnitType::N,
                        cons: "N".to_string(),
                        vowel: String::new(),
                        kana: kana.clone(),
                        romaji: "n".to_string(),
                        geminate: false,
                        long: false,
                        glottal_cut: false,
                        mora_count: 1,
                        word_moras: total_moras,
                        word_accent: accent_kernel,
                        mora_pitches: vec![m_pitch],
                        accented_mora_offset: if m_pitch == JapanesePitchLabel::HStar {
                            0
                        } else {
                            -1
                        },
                        ..Default::default()
                    });
                }
                NjdRawMoraKind::Cv {
                    cons,
                    vowel,
                    kana,
                    romaji,
                } => {
                    let gem_cons_rom = if pending_geminate {
                        if romaji.starts_with("ch") {
                            format!("t{romaji}")
                        } else if let Some(first_c) = romaji.chars().next() {
                            format!("{first_c}{romaji}")
                        } else {
                            romaji.clone()
                        }
                    } else {
                        romaji.clone()
                    };

                    let pitches = if pending_geminate {
                        if let Some(gp) = pending_gem_pitch {
                            vec![gp, m_pitch]
                        } else {
                            vec![m_pitch]
                        }
                    } else {
                        vec![m_pitch]
                    };
                    let acc_offset = pitches
                        .iter()
                        .position(|&p| p == JapanesePitchLabel::HStar)
                        .map(|p| p as i32)
                        .unwrap_or(-1);

                    syllables.push(JapaneseSyllableToken {
                        unit_type: JapaneseUnitType::Cv,
                        cons: cons.clone(),
                        vowel: vowel.clone(),
                        kana: format!("{pending_gem_kana}{kana}"),
                        romaji: gem_cons_rom,
                        geminate: pending_geminate,
                        long: false,
                        glottal_cut: false,
                        mora_count: if pending_geminate { 2 } else { 1 },
                        word_moras: total_moras,
                        word_accent: accent_kernel,
                        mora_pitches: pitches,
                        accented_mora_offset: acc_offset,
                        ..Default::default()
                    });
                    pending_geminate = false;
                    pending_gem_pitch = None;
                    pending_gem_kana.clear();
                }
            }
        }

        if pending_geminate {
            if let Some(last) = syllables.last_mut() {
                last.glottal_cut = true;
                last.kana.push_str(&pending_gem_kana);
            }
        }

        let syl_len = syllables.len();
        for (k, sy) in syllables.iter_mut().enumerate() {
            sy.is_ap_initial = k == 0;
            sy.is_ap_final = k + 1 == syl_len;
        }
        syllables
    }

    fn flush_aps_into_tokens(
        aps: &mut Vec<NjdAp>,
        tokens: &mut Vec<ParsedJapaneseToken>,
        clause_is_question: bool,
        clause_is_major: bool,
    ) {
        if aps.is_empty() {
            return;
        }
        let clause_has_wh = aps.iter().any(|a| a.has_wh_word);
        let any_question = clause_is_question
            || aps
                .last()
                .map(|a| a.is_question || a.ends_with_ka_question)
                .unwrap_or(false);

        for ap in aps.drain(..) {
            for sy in build_ap_syllables(&ap) {
                tokens.push(ParsedJapaneseToken::Syllable(sy));
            }
        }

        if let Some(ParsedJapaneseToken::Syllable(last_sy)) = tokens.last_mut() {
            if any_question {
                last_sy.is_question_final = true;
                last_sy.is_wh_question = clause_has_wh;
            }
            if clause_is_major {
                last_sy.is_major_phrase_final = true;
            } else {
                last_sy.is_continuation_final = true;
            }
        }
    }

    fn is_small_combining_kana(c: char) -> bool {
        matches!(
            c,
            'ァ' | 'ィ'
                | 'ゥ'
                | 'ェ'
                | 'ォ'
                | 'ャ'
                | 'ュ'
                | 'ョ'
                | 'ヮ'
                | 'ぁ'
                | 'ぃ'
                | 'ぅ'
                | 'ぇ'
                | 'ぉ'
                | 'ゃ'
                | 'ゅ'
                | 'ょ'
                | 'ゎ'
        )
    }

    pub(crate) fn surface_vu_mora_mask(surf: &str) -> Vec<bool> {
        let mut mask = Vec::new();
        for ch in surf.chars() {
            if is_small_combining_kana(ch) && !mask.is_empty() {
                continue;
            }
            mask.push(matches!(ch, 'ヴ' | 'ゔ'));
        }
        mask
    }

    pub(crate) fn aligned_surface_is_vu(
        vu_mask: &[bool],
        mora_idx: usize,
        pron_len: usize,
    ) -> bool {
        if vu_mask.len() == pron_len {
            return vu_mask.get(mora_idx).copied().unwrap_or(false);
        }
        let Some(from_end) = pron_len.checked_sub(mora_idx + 1) else {
            return false;
        };
        vu_mask
            .len()
            .checked_sub(from_end + 1)
            .and_then(|idx| vu_mask.get(idx))
            .copied()
            .unwrap_or(false)
    }

    fn njd_to_tokens(nodes: &[NJDNode]) -> Vec<ParsedJapaneseToken> {
        let mut tokens: Vec<ParsedJapaneseToken> = Vec::new();
        let mut current_aps: Vec<NjdAp> = Vec::new();

        for (n_idx, node) in nodes.iter().enumerate() {
            let pron = node.get_pron();
            let surf = node.get_string();
            let pos = *node.get_pos();

            let is_q_node = pron.is_question() || surf.contains('?') || surf.contains('？');
            let is_touten_node = pron.is_touten()
                || matches!(pos, POS::Kigou(Kigou::Touten | Kigou::Kuten))
                || (pron.is_empty() && (is_major_punct_str(surf) || is_minor_punct_str(surf)));

            if is_q_node || is_touten_node {
                let is_major = is_q_node
                    || is_major_punct_str(surf)
                    || matches!(pos, POS::Kigou(Kigou::Kuten));
                if is_q_node {
                    if let Some(last_ap) = current_aps.last_mut() {
                        last_ap.is_question = true;
                    }
                }
                flush_aps_into_tokens(&mut current_aps, &mut tokens, is_q_node, is_major);

                if let Some(last_tok) = tokens.last() {
                    if !last_tok.is_pause() {
                        let duration_sec = if is_major {
                            0.34
                        } else if is_minor_punct_str(surf)
                            || matches!(pos, POS::Kigou(Kigou::Touten))
                        {
                            0.24
                        } else {
                            0.16
                        };
                        tokens.push(ParsedJapaneseToken::Pause(JapanesePauseToken {
                            duration_sec,
                            is_major,
                        }));
                    }
                }
                continue;
            }

            if pron.is_empty() {
                continue;
            }

            let pron_moras = pron.moras();
            let pron_len = pron_moras.len();
            let mut mapped_moras = Vec::with_capacity(pron_len);
            let surf_has_vu = surf.contains('ヴ') || surf.contains('ゔ');
            let vu_mask = surf_has_vu.then(|| surface_vu_mora_mask(surf));
            for (m_i, m) in pron_moras.iter().enumerate() {
                if let Some(mut rm) = map_jpreprocess_mora(m) {
                    // NAIST-JDIC normalizes Katakana `ヴ` (`ヴァ/ヴィ/ヴェ/ヴォ/ヴ/ヴュ`) to `b`/`bj`,
                    // whereas `klatt-japanese` has a dedicated voiced labiodental `v` spec.
                    if let Some(ref mask) = vu_mask {
                        if let NjdRawMoraKind::Cv {
                            ref mut cons,
                            ref mut romaji,
                            ref vowel,
                            ..
                        } = rm
                        {
                            if (cons == "b" || cons == "bj")
                                && aligned_surface_is_vu(mask, m_i, pron_len)
                            {
                                let is_palatal = cons == "bj";
                                *cons = "v".to_string();
                                *romaji = if is_palatal {
                                    format!("vy{vowel}")
                                } else {
                                    format!("v{vowel}")
                                };
                            }
                        }
                    }
                    mapped_moras.push(rm);
                }
            }
            if mapped_moras.is_empty() {
                continue;
            }

            let prev_surf = if n_idx > 0 {
                nodes[n_idx - 1].get_string()
            } else {
                ""
            };
            let is_ka_question = matches!(pos, POS::Joshi(_))
                && surf == "か"
                && !matches!(prev_surf, "なん" | "なに" | "だれ" | "どこ" | "いつ");
            let wh_hit = is_wh_surface(surf);

            let chained = matches!(node.get_chain_flag(), Some(true));
            if chained {
                if let Some(last_ap) = current_aps.last_mut() {
                    last_ap.moras.extend(mapped_moras);
                    last_ap.ends_with_ka_question = is_ka_question;
                    if wh_hit {
                        last_ap.has_wh_word = true;
                    }
                    continue;
                }
            }

            current_aps.push(NjdAp {
                accent: pron.accent(),
                moras: mapped_moras,
                is_question: false,
                ends_with_ka_question: is_ka_question,
                has_wh_word: wh_hit,
            });
        }

        flush_aps_into_tokens(&mut current_aps, &mut tokens, false, true);

        while matches!(tokens.last(), Some(ParsedJapaneseToken::Pause(_))) {
            tokens.pop();
        }
        if let Some(ParsedJapaneseToken::Syllable(last_sy)) = tokens.last_mut() {
            last_sy.is_major_phrase_final = true;
            last_sy.is_continuation_final = false;
        }

        tokens
    }

    pub(crate) fn analyze_sequence_with_jpreprocess(
        input: &str,
    ) -> Option<Result<Vec<ParsedJapaneseToken>, String>> {
        let engine = active_engine()?;
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Some(Ok(Vec::new()));
        }
        match engine.text_to_njd(trimmed) {
            Ok(mut njd) => {
                njd.preprocess();
                let tokens = njd_to_tokens(&njd.nodes);
                Some(Ok(tokens))
            }
            Err(e) => Some(Err(format!("jpreprocess analysis failed: {e}"))),
        }
    }
}

pub use imp::{
    clear_japanese_dict, has_japanese_dict, load_japanese_dict_bytes, load_japanese_dict_dir,
    pack_japanese_dict_dir,
};

pub(crate) fn analyze_sequence_with_jpreprocess(
    input: &str,
) -> Option<Result<Vec<ParsedJapaneseToken>, String>> {
    imp::analyze_sequence_with_jpreprocess(input)
}

#[cfg(all(test, feature = "jpreprocess"))]
pub(crate) use imp::{aligned_surface_is_vu, surface_vu_mora_mask};
