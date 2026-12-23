use crate::detect::{
    contains_hangul, contains_kana, contains_script_han, is_universal_ipa_text_candidate,
    normalize_language_code_opt,
};
use crate::types::PhoneticsLanguage;
use klatt_english::{parse_english_sequence, ENGLISH_PRESETS};
use klatt_ipa::IPA_PRESETS;
use klatt_japanese::JAPANESE_PRESETS;
use klatt_korean::KOREAN_PRESETS;
use klatt_mandarin::{
    format_marked_pinyin, parse_pinyin_sequence, PinyinTokenKind, MANDARIN_PRESETS,
};
use serde::{Deserialize, Serialize};

/// Flexible preset item struct able to deserialize / represent Mandarin, Japanese, English, and IPA preset items.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PresetLikeObject {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinyin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kana: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub romaji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hangul: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub romanized: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipa: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xsampa: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arpabet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

/// Normalized pedagogical preset group (`{ group, desc, description, items }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedPresetGroup {
    pub group: String,
    pub desc: String,
    pub description: String,
    pub items: Vec<PresetLikeObject>,
}

/// Language preset pack returned by [`get_language_presets`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguagePresetPack {
    pub lang: PhoneticsLanguage,
    pub name: String,
    pub short_label: String,
    pub presets: Vec<NormalizedPresetGroup>,
}

#[inline]
fn non_empty_trimmed(opt: Option<&String>) -> Option<&str> {
    opt.map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn convert_groups_via_json<T: Serialize>(raw_groups: &[T]) -> Vec<NormalizedPresetGroup> {
    let Ok(val) = serde_json::to_value(raw_groups) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for grp_val in arr {
        let Some(obj) = grp_val.as_object() else {
            continue;
        };
        let group = obj
            .get("group")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let raw_desc = obj.get("desc").and_then(|v| v.as_str());
        let raw_description = obj.get("description").and_then(|v| v.as_str());
        let desc = raw_desc.or(raw_description).unwrap_or("").to_string();
        let description = raw_description.or(raw_desc).unwrap_or("").to_string();
        let items: Vec<PresetLikeObject> = obj
            .get("items")
            .cloned()
            .and_then(|it| serde_json::from_value(it).ok())
            .unwrap_or_default();
        out.push(NormalizedPresetGroup {
            group,
            desc,
            description,
            items,
        });
    }
    out
}

/// Retrieve normalized pedagogical preset groups for `'zh'`, `'ja'`, `'en'`, or `'ipa'` (defaults to `'zh'`).
pub fn get_language_presets(lang: Option<&str>) -> LanguagePresetPack {
    let code = normalize_language_code_opt(lang).unwrap_or(PhoneticsLanguage::Zh);
    let presets = match code {
        PhoneticsLanguage::Zh => convert_groups_via_json(MANDARIN_PRESETS),
        PhoneticsLanguage::Ja => convert_groups_via_json(JAPANESE_PRESETS),
        PhoneticsLanguage::En => convert_groups_via_json(ENGLISH_PRESETS),
        PhoneticsLanguage::Ko => convert_groups_via_json(KOREAN_PRESETS),
        PhoneticsLanguage::Ipa => convert_groups_via_json(IPA_PRESETS),
    };
    LanguagePresetPack {
        lang: code,
        name: code.name_zh().to_string(),
        short_label: code.short_label().to_string(),
        presets,
    }
}

/// Extract canonical compilable text from a [`PresetLikeObject`], mirroring `extractPresetInput` in `presets.ts`.
pub fn extract_preset_input(item: &PresetLikeObject, lang: Option<&str>) -> String {
    if let Some(inp) = non_empty_trimmed(item.input.as_ref()) {
        return inp.to_string();
    }

    let code = normalize_language_code_opt(lang)
        .or_else(|| normalize_language_code_opt(item.lang.as_deref()));

    match code {
        Some(PhoneticsLanguage::Zh) => non_empty_trimmed(item.pinyin.as_ref())
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .unwrap_or("")
            .to_string(),
        Some(PhoneticsLanguage::Ja) => non_empty_trimmed(item.kana.as_ref())
            .or_else(|| non_empty_trimmed(item.romaji.as_ref()))
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .unwrap_or("")
            .to_string(),
        Some(PhoneticsLanguage::En) => {
            let raw_text = non_empty_trimmed(item.text.as_ref()).unwrap_or("");
            if !raw_text.is_empty() && !contains_script_han(raw_text) && !contains_kana(raw_text) {
                raw_text.to_string()
            } else {
                non_empty_trimmed(item.ipa.as_ref())
                    .or_else(|| non_empty_trimmed(item.arpabet.as_ref()))
                    .unwrap_or(raw_text)
                    .to_string()
            }
        }
        Some(PhoneticsLanguage::Ko) => non_empty_trimmed(item.text.as_ref())
            .or_else(|| non_empty_trimmed(item.hangul.as_ref()))
            .unwrap_or("")
            .to_string(),
        Some(PhoneticsLanguage::Ipa) => non_empty_trimmed(item.ipa.as_ref())
            .or_else(|| non_empty_trimmed(item.xsampa.as_ref()))
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .unwrap_or("")
            .to_string(),
        None => non_empty_trimmed(item.pinyin.as_ref())
            .or_else(|| non_empty_trimmed(item.kana.as_ref()))
            .or_else(|| non_empty_trimmed(item.romaji.as_ref()))
            .or_else(|| non_empty_trimmed(item.xsampa.as_ref()))
            .or_else(|| non_empty_trimmed(item.ipa.as_ref()))
            .or_else(|| non_empty_trimmed(item.arpabet.as_ref()))
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .unwrap_or("")
            .to_string(),
    }
}

fn format_mandarin_sub(pinyin_str: &str) -> String {
    let raw = pinyin_str.trim();
    if raw.is_empty() {
        return String::new();
    }
    let toks = parse_pinyin_sequence(raw, true);
    let mut parts = Vec::new();
    for tk in toks {
        if tk.kind == PinyinTokenKind::Pause {
            parts.push("/".to_string());
        } else if let Some(ref marked) = tk.marked {
            if !marked.is_empty() {
                parts.push(marked.clone());
            }
        } else if let Some(ref py) = tk.pinyin {
            if !py.is_empty() {
                let base = py.trim_end_matches(|c: char| c.is_ascii_digit());
                let marked = format_marked_pinyin(base, tk.tone.unwrap_or(0));
                if !marked.is_empty() {
                    parts.push(marked);
                }
            }
        }
    }
    if parts.is_empty() {
        raw.to_string()
    } else {
        parts.join(" ")
    }
}

fn format_english_ipa_sub(text_str: &str) -> String {
    let raw = text_str.trim();
    if raw.is_empty() {
        return String::new();
    }
    let toks = parse_english_sequence(raw);
    if toks.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    let mut cur_word = String::new();
    let mut last_word_key: Option<String> = None;

    for tk in toks {
        if tk.is_pause() {
            if !cur_word.is_empty() {
                parts.push(std::mem::take(&mut cur_word));
            }
            last_word_key = None;
            parts.push("/".to_string());
            continue;
        }
        let val = serde_json::to_value(&tk).unwrap_or(serde_json::Value::Null);
        let obj = val.as_object();
        let word = obj
            .and_then(|o| o.get("word"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let word_syl_count = obj
            .and_then(|o| o.get("wordSylCount"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1);
        let word_initial = obj
            .and_then(|o| o.get("wordInitial"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let syllable_index = obj
            .and_then(|o| o.get("syllableIndex"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let ipa_piece = obj
            .and_then(|o| o.get("ipa"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let w_key = format!("{word}:{word_syl_count}");
        let is_new_word =
            word_initial || syllable_index == 0 || last_word_key.as_deref() != Some(w_key.as_str());
        if is_new_word && !cur_word.is_empty() {
            parts.push(std::mem::take(&mut cur_word));
        }
        cur_word.push_str(ipa_piece);
        last_word_key = Some(w_key);
    }
    if !cur_word.is_empty() {
        parts.push(cur_word);
    }
    let body = parts.join(" ").trim().to_string();
    if body.is_empty() {
        String::new()
    } else {
        format!("/{body}/")
    }
}

/// Extract formatted phonetic display subtitle (`nǐ hǎo`, Romaji, or `/IPA/`) from a [`PresetLikeObject`].
pub fn extract_preset_display_sub(item: &PresetLikeObject, lang: Option<&str>) -> String {
    let code = normalize_language_code_opt(lang)
        .or_else(|| normalize_language_code_opt(item.lang.as_deref()))
        .unwrap_or_else(|| {
            if non_empty_trimmed(item.pinyin.as_ref()).is_some() {
                PhoneticsLanguage::Zh
            } else if non_empty_trimmed(item.hangul.as_ref()).is_some()
                || non_empty_trimmed(item.romanized.as_ref()).is_some()
                || item.text.as_deref().is_some_and(contains_hangul)
            {
                PhoneticsLanguage::Ko
            } else if non_empty_trimmed(item.kana.as_ref()).is_some()
                || non_empty_trimmed(item.romaji.as_ref()).is_some()
            {
                PhoneticsLanguage::Ja
            } else if non_empty_trimmed(item.xsampa.as_ref()).is_some() {
                PhoneticsLanguage::Ipa
            } else if let Some(ipa_s) = non_empty_trimmed(item.ipa.as_ref()) {
                if is_universal_ipa_text_candidate(ipa_s) {
                    PhoneticsLanguage::Ipa
                } else {
                    PhoneticsLanguage::En
                }
            } else if non_empty_trimmed(item.arpabet.as_ref()).is_some() {
                PhoneticsLanguage::En
            } else {
                PhoneticsLanguage::Zh
            }
        });

    match code {
        PhoneticsLanguage::Zh => {
            let py = non_empty_trimmed(item.pinyin.as_ref())
                .or_else(|| non_empty_trimmed(item.input.as_ref()))
                .unwrap_or("");
            format_mandarin_sub(py)
        }
        PhoneticsLanguage::Ja => non_empty_trimmed(item.romaji.as_ref())
            .or_else(|| non_empty_trimmed(item.kana.as_ref()))
            .or_else(|| non_empty_trimmed(item.input.as_ref()))
            .unwrap_or("")
            .to_string(),
        PhoneticsLanguage::En => {
            if let Some(ipa_s) = non_empty_trimmed(item.ipa.as_ref()) {
                return ipa_s.to_string();
            }
            if let Some(arpa_s) = non_empty_trimmed(item.arpabet.as_ref()) {
                return arpa_s.to_string();
            }
            let txt = non_empty_trimmed(item.text.as_ref())
                .or_else(|| non_empty_trimmed(item.input.as_ref()))
                .unwrap_or("");
            format_english_ipa_sub(txt)
        }
        PhoneticsLanguage::Ko => non_empty_trimmed(item.romanized.as_ref())
            .or_else(|| non_empty_trimmed(item.hangul.as_ref()))
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .unwrap_or("")
            .to_string(),
        PhoneticsLanguage::Ipa => non_empty_trimmed(item.ipa.as_ref())
            .or_else(|| non_empty_trimmed(item.xsampa.as_ref()))
            .or_else(|| non_empty_trimmed(item.text.as_ref()))
            .or_else(|| non_empty_trimmed(item.input.as_ref()))
            .unwrap_or("")
            .to_string(),
    }
}
