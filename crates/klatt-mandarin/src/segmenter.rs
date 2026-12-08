#[cfg(feature = "zh-jieba")]
use std::sync::OnceLock;

#[cfg(feature = "zh-jieba")]
static JIEBA_INSTANCE: OnceLock<jieba_rs::Jieba> = OnceLock::new();

/// Returns whether the optional `zh-jieba` word segmentation & POS tagger is enabled.
#[inline]
pub const fn has_jieba_segmenter() -> bool {
    cfg!(feature = "zh-jieba")
}

/// Segment a contiguous Hanzi run into `(word, pos_tag)` pairs when `zh-jieba` is enabled.
/// Returns an empty vector when compiled without the `zh-jieba` feature.
#[cfg(feature = "zh-jieba")]
pub fn segment_hanzi_with_pos(text: &str) -> Vec<(String, String)> {
    let jieba = JIEBA_INSTANCE.get_or_init(jieba_rs::Jieba::new);
    jieba
        .tag(text, true)
        .into_iter()
        .map(|t| (t.word.to_string(), t.tag.to_string()))
        .collect()
}

#[cfg(not(feature = "zh-jieba"))]
pub fn segment_hanzi_with_pos(_text: &str) -> Vec<(String, String)> {
    Vec::new()
}
