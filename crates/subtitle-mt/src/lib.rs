//! Translation layer for EchoSub: the StreamRevise prompt renderer, the target
//! language table, greedy decode configuration, and [`TranslationEngine`]
//! implementations (mock, OpenAI-compatible cloud, llama.cpp stub).
//!
//! Hard constraints from architecture doc §4.5:
//! - The prompt must be rendered **exactly** by [`render_streaming_prompt`]
//!   (`【背景信息】/【待翻译文本】` + `状态：进行中|本句结束`); deviations break
//!   prefix stability and punctuation control.
//! - Greedy decoding by default ([`DecodeConfig::greedy`]):
//!   `temperature = 0`, `top_k = 1`, `repeat_penalty = 1.0`, `n_predict <= 160`,
//!   `cache_prompt = true`.
//! - Chat template constants for Hy-MT3 live in [`prompt`]; stop token `120020`.
//! - Target languages are always referred to by their **Chinese name**
//!   (`中文/英语/日语`...), looked up from the 102-language table via
//!   [`languages::zh_name`].

use serde::{Deserialize, Serialize};
use subtitle_protocol::ApiError;

pub mod cloud;
pub mod decode;
pub mod languages;
pub mod llama;
#[cfg(any(test, feature = "test-support"))]
pub mod mock;
pub mod prompt;

pub use cloud::{CloudConfig, CloudTranslator, CloudTranslatorConfig};
pub use decode::{DecodeConfig, MAX_N_PREDICT};
pub use languages::{languages, zh_name, Lang, LANGUAGE_COUNT};
pub use llama::{llama_not_linked_error, LlamaCppConfig, LlamaCppTranslator};
#[cfg(any(test, feature = "test-support"))]
pub use mock::{pseudo_translate, MockTranslator};
pub use prompt::{
    apply_chat_template, render_streaming_prompt, HY_ASSISTANT, HY_BEGIN_OF_SENTENCE,
    HY_STOP_TOKEN, HY_STOP_TOKEN_ID, HY_STOP_TOKEN_TEXT, HY_USER, STREAM_INSTRUCTION,
};

/// A single translation request (architecture doc §4.1 / §4.5).
///
/// `history` holds the most recent committed **source** sentences oldest ->
/// newest (at most 5 are rendered); `previous_translation` is the live
/// translation of the same utterance from the previous revision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslateReq {
    /// ASR text to translate (partial or final).
    pub source: String,
    /// Whether the sentence is finished (`状态：本句结束`).
    pub is_final: bool,
    /// Target language; the prompt uses `target.zh_name()`.
    pub target: Lang,
    /// Committed source sentences, oldest -> newest (last 5 are used).
    pub history: Vec<String>,
    /// Translation of the previous revision of this utterance, if any.
    pub previous_translation: Option<String>,
}

impl TranslateReq {
    /// Request with empty history and no previous translation.
    pub fn new(source: impl Into<String>, is_final: bool, target: Lang) -> Self {
        Self {
            source: source.into(),
            is_final,
            target,
            history: Vec::new(),
            previous_translation: None,
        }
    }

    pub fn with_history(mut self, history: Vec<String>) -> Self {
        self.history = history;
        self
    }

    pub fn with_previous(mut self, previous: Option<String>) -> Self {
        self.previous_translation = previous;
        self
    }

    /// Render the exact StreamRevise prompt for this request.
    pub fn prompt(&self) -> String {
        render_streaming_prompt(
            &self.target,
            &self.source,
            self.is_final,
            &self.history,
            self.previous_translation.as_deref(),
        )
    }
}

/// Unified translation engine trait (architecture doc §4.1 `Translator`).
///
/// Also exported under the architecture-doc alias [`Translator`].
pub trait TranslationEngine: Send {
    /// Short engine identifier (`"mock"`, `"cloud"`, `"llama.cpp"`).
    fn name(&self) -> &str;

    /// Translate one request. Blocking (call from `spawn_blocking` in async code).
    fn translate(&mut self, req: TranslateReq) -> Result<String, ApiError>;

    /// Whether the engine is loaded and ready to translate.
    fn is_ready(&self) -> bool {
        true
    }
}

/// Alias matching the name used in architecture doc §4.1.
pub use TranslationEngine as Translator;

/// Character-based length of the longest common prefix of `a` and `b`.
pub fn longest_common_prefix_len(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// Longest-common-prefix ratio of the new translation vs the previous one:
/// `lcp_len(prev, next) / prev.chars().count()`, clamped to `0.0..=1.0`.
///
/// * `1.0` — the whole previous translation is still a prefix (pure append).
/// * `0.0` — no shared prefix, or `prev` is empty (first revision).
///
/// Char-based so CJK text is measured in characters, not UTF-8 bytes.
pub fn lcp_ratio(prev: &str, next: &str) -> f32 {
    let prev_len = prev.chars().count();
    if prev_len == 0 {
        return 0.0;
    }
    let lcp = longest_common_prefix_len(prev, next);
    (lcp as f32 / prev_len as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lcp_ratio_cases() {
        // No previous translation -> 0.0.
        assert_eq!(lcp_ratio("", "anything"), 0.0);
        // Previous fully preserved as prefix (pure append) -> 1.0.
        assert_eq!(lcp_ratio("你好世界", "你好世界啊"), 1.0);
        assert_eq!(lcp_ratio("abc", "abcdef"), 1.0);
        // Identical -> 1.0.
        assert_eq!(lcp_ratio("same", "same"), 1.0);
        // Partial rewrite: 4 of 6 chars kept.
        let r = lcp_ratio("今天天气很好", "今天天气不错");
        assert!((r - 4.0 / 6.0).abs() < 1e-6, "r={r}");
        // First char differs -> 0.0.
        assert_eq!(lcp_ratio("你好世界", "您好世界"), 0.0);
        // New translation shorter than the shared prefix.
        assert_eq!(lcp_ratio("abcdef", "abc"), 0.5);
        assert_eq!(lcp_ratio("abc", ""), 0.0);
        // Char-based, not byte-based: 3 of 4 Chinese chars.
        let r = lcp_ratio("今天我们开会", "今天我们工作");
        assert!((r - 4.0 / 6.0).abs() < 1e-6, "r={r}");
    }

    #[test]
    fn longest_common_prefix_is_char_based() {
        assert_eq!(longest_common_prefix_len("日本語テスト", "日本語です"), 3);
        assert_eq!(longest_common_prefix_len("", "x"), 0);
        assert_eq!(longest_common_prefix_len("abc", "abc"), 3);
    }

    #[test]
    fn translate_req_roundtrip_and_prompt() {
        let lang = Lang::from_code("ja").unwrap();
        let req = TranslateReq::new("hello", false, lang)
            .with_history(vec!["prev source".into()])
            .with_previous(Some("前版译文".into()));
        let v = serde_json::to_value(&req).unwrap();
        assert_eq!(v["isFinal"], serde_json::json!(false));
        assert_eq!(v["previousTranslation"], serde_json::json!("前版译文"));
        assert_eq!(v["target"]["zhName"], serde_json::json!("日语"));
        let back: TranslateReq = serde_json::from_value(v).unwrap();
        assert_eq!(back, req);
        assert_eq!(
            req.prompt(),
            render_streaming_prompt(
                &req.target,
                &req.source,
                req.is_final,
                &req.history,
                req.previous_translation.as_deref()
            )
        );
    }
}
