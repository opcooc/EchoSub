//! Deterministic mock translator.
//!
//! Used by `subtitle-core` tests and the desktop demo. The pseudo translation
//! is prefix-preserving so partial revisions behave like StreamRevise:
//!
//! * `source` is copied verbatim after a target tag: `〔中文〕hello world`.
//! * Final translations get sentence punctuation appended (`。` for
//!   zh/zh-TW/yue/ja, `.` otherwise) unless already punctuated.
//! * When the previous translation is still a prefix of the new body (pure
//!   append), it is preserved verbatim — so `lcp_ratio` is `1.0`.
//! * When ASR corrects the source (prefix no longer matches), the body is
//!   rewritten from scratch and `lcp_ratio` drops accordingly.

use subtitle_protocol::ApiError;

use crate::{TranslateReq, TranslationEngine};

fn final_punct(lang_code: &str) -> &'static str {
    match lang_code {
        "zh" | "zh-TW" | "yue" | "ja" => "。",
        _ => ".",
    }
}

fn has_sentence_punct(s: &str) -> bool {
    matches!(
        s.chars().last(),
        Some('.' | '。' | '!' | '！' | '?' | '？' | '…' | ';' | '；' | ':' | '：')
    )
}

/// Deterministic pseudo translation for `source` in `target`.
///
/// See the module docs for the exact rules.
pub fn pseudo_translate(
    target: &crate::Lang,
    source: &str,
    is_final: bool,
    previous_translation: Option<&str>,
) -> String {
    let src = source.trim();
    if src.is_empty() {
        return String::new();
    }
    let mut body = format!("〔{}〕{}", target.zh_name(), src);
    if is_final && !has_sentence_punct(&body) {
        body.push_str(final_punct(&target.code));
    }
    // Revision behaviour: if the previous translation is still a prefix of the
    // new body, keep it verbatim. Otherwise the fresh body replaces it.
    if let Some(prev) = previous_translation {
        let prev = prev.trim();
        if !prev.is_empty() && body.starts_with(prev) {
            return body;
        }
    }
    body
}

/// Mock [`TranslationEngine`]: always succeeds, deterministic output, records
/// the call log for assertions.
#[derive(Clone, Debug, Default)]
pub struct MockTranslator {
    calls: usize,
    last_request: Option<TranslateReq>,
}

impl MockTranslator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of `translate` calls made so far.
    pub fn calls(&self) -> usize {
        self.calls
    }

    /// The most recent request passed to `translate`.
    pub fn last_request(&self) -> Option<&TranslateReq> {
        self.last_request.as_ref()
    }

    /// Clear the call log (does not affect output).
    pub fn reset_log(&mut self) {
        self.calls = 0;
        self.last_request = None;
    }
}

impl TranslationEngine for MockTranslator {
    fn name(&self) -> &str {
        "mock"
    }

    fn translate(&mut self, req: TranslateReq) -> Result<String, ApiError> {
        let out = pseudo_translate(
            &req.target,
            &req.source,
            req.is_final,
            req.previous_translation.as_deref(),
        );
        self.calls += 1;
        self.last_request = Some(req);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lcp_ratio, Lang};

    fn req(source: &str, is_final: bool, target: &str, prev: Option<&str>) -> TranslateReq {
        TranslateReq::new(source, is_final, Lang::from_code(target).unwrap())
            .with_previous(prev.map(str::to_string))
    }

    #[test]
    fn pseudo_translation_is_deterministic_and_tagged() {
        let zh = Lang::zh();
        let a = pseudo_translate(&zh, "hello world", false, None);
        let b = pseudo_translate(&zh, "hello world", false, None);
        assert_eq!(a, b);
        assert_eq!(a, "〔中文〕hello world");
        let en = Lang::en();
        assert_eq!(pseudo_translate(&en, "hello", false, None), "〔英语〕hello");
        // Whitespace-only source -> empty.
        assert_eq!(pseudo_translate(&zh, "   ", true, None), "");
    }

    #[test]
    fn final_adds_target_punctuation_once() {
        let zh = Lang::zh();
        assert_eq!(pseudo_translate(&zh, "你好", true, None), "〔中文〕你好。");
        assert_eq!(
            pseudo_translate(&zh, "你好。", true, None),
            "〔中文〕你好。"
        );
        assert_eq!(pseudo_translate(&zh, "你好!", true, None), "〔中文〕你好!");
        let en = Lang::en();
        assert_eq!(pseudo_translate(&en, "hello", true, None), "〔英语〕hello.");
        assert_eq!(
            pseudo_translate(&en, "hello.", true, None),
            "〔英语〕hello."
        );
        assert_eq!(
            pseudo_translate(&en, "hello?", true, None),
            "〔英语〕hello?"
        );
        // Partial never adds punctuation.
        assert_eq!(pseudo_translate(&zh, "你好", false, None), "〔中文〕你好");
    }

    #[test]
    fn partial_to_partial_is_prefix_preserving() {
        let zh = Lang::zh();
        let p1 = pseudo_translate(&zh, "hello", false, None);
        let p2 = pseudo_translate(&zh, "hello world", false, Some(&p1));
        assert_eq!(p2, "〔中文〕hello world");
        assert!(p2.starts_with(&p1));
        assert_eq!(lcp_ratio(&p1, &p2), 1.0);
    }

    #[test]
    fn partial_to_final_preserves_prefix_and_completes_punctuation() {
        let zh = Lang::zh();
        let p1 = pseudo_translate(&zh, "hello wor", false, None);
        let f = pseudo_translate(&zh, "hello world", true, Some(&p1));
        assert_eq!(f, "〔中文〕hello world。");
        assert_eq!(lcp_ratio(&p1, &f), 1.0);
    }

    #[test]
    fn asr_correction_rewrites_suffix_and_lowers_lcp() {
        let zh = Lang::zh();
        let p1 = pseudo_translate(&zh, "I scream for ice", false, None);
        let p2 = pseudo_translate(&zh, "I scream for ice cream", false, Some(&p1));
        assert_eq!(p2, "〔中文〕I scream for ice cream");
        // Fixing an earlier word breaks the prefix.
        let fixed = pseudo_translate(&zh, "Ice cream for everyone", true, Some(&p2));
        assert_eq!(fixed, "〔中文〕Ice cream for everyone。");
        let ratio = lcp_ratio(&p2, &fixed);
        assert!(ratio < 0.5, "ratio={ratio}");
        assert!(ratio >= 0.0);
    }

    #[test]
    fn engine_records_requests() {
        let mut mt = MockTranslator::new();
        assert_eq!(mt.name(), "mock");
        assert!(mt.is_ready());
        assert_eq!(mt.calls(), 0);
        let out = mt.translate(req("hello", false, "zh", None)).unwrap();
        assert_eq!(out, "〔中文〕hello");
        let out = mt
            .translate(req("hello world", true, "zh", Some("〔中文〕hello")))
            .unwrap();
        assert_eq!(out, "〔中文〕hello world。");
        assert_eq!(mt.calls(), 2);
        let last = mt.last_request().unwrap();
        assert!(last.is_final);
        assert_eq!(last.previous_translation.as_deref(), Some("〔中文〕hello"));
        assert_eq!(last.target.code, "zh");
        mt.reset_log();
        assert_eq!(mt.calls(), 0);
        assert!(mt.last_request().is_none());
    }

    #[test]
    fn empty_source_yields_empty_output() {
        let mut mt = MockTranslator::new();
        assert_eq!(
            mt.translate(req("   ", true, "zh", Some("〔中文〕x")))
                .unwrap(),
            ""
        );
    }
}
