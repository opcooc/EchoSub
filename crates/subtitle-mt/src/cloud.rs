//! OpenAI-compatible cloud translation engine.
//!
//! [`CloudConfig`] holds everything needed to talk to an OpenAI-compatible
//! `/chat/completions` endpoint (OpenAI, OpenRouter, SiliconFlow, DeepSeek,
//! custom relays). The request/response shaping lives in pure functions
//! ([`CloudConfig::build_chat_body`], [`parse_chat_response`]) so tests never
//! touch the network.
//!
//! The actual HTTP call is implemented with `reqwest::blocking` behind the
//! crate feature **`cloud`** (enabled by default). Without the feature,
//! [`CloudTranslator::translate`] returns [`ApiError::Engine`] and `reqwest`
//! is not compiled at all.
//!
//! API keys are supplied by the caller (resolved from the system keyring via
//! `key_ref` in the Tauri shell); they are never logged or serialized in
//! diagnostics.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use subtitle_protocol::ApiError;

use crate::{render_streaming_prompt, TranslateReq, TranslationEngine};

/// Default HTTP timeout (architecture §14.5 recommends ~10 s for cloud calls).
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
/// Default output cap (`n_predict <= 160`).
pub const DEFAULT_MAX_TOKENS: u32 = 160;

/// Configuration of an OpenAI-compatible cloud provider.
///
/// `base_url` must include the version prefix, e.g.
/// `https://api.openai.com/v1`; `/chat/completions` is appended automatically.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudConfig {
    pub base_url: String,
    pub model: String,
    /// Plain API key. Kept out of IPC / DB by the shell (stored in keyring).
    pub api_key: String,
    pub timeout_ms: u64,
    pub temperature: f32,
    pub max_tokens: u32,
    /// Optional provider id (`"openai"`, `"openrouter"`, ...) for diagnostics.
    pub provider_id: Option<String>,
}

/// Alias for callers that prefer the longer name.
pub type CloudTranslatorConfig = CloudConfig;

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            model: String::new(),
            api_key: String::new(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            temperature: 0.0,
            max_tokens: DEFAULT_MAX_TOKENS,
            provider_id: None,
        }
    }
}

impl CloudConfig {
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            model: model.into(),
            api_key: api_key.into(),
            ..Self::default()
        }
    }

    /// Validate the config. `api_key` may be empty (local OpenAI-compatible
    /// servers such as Ollama / LM Studio do not need one).
    pub fn validate(&self) -> Result<(), ApiError> {
        let base = self.base_url.trim();
        let lower = base.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) || base.len() <= 8 {
            return Err(ApiError::Invalid(format!(
                "base_url must start with http:// or https:// (got {:?})",
                self.base_url
            )));
        }
        if self.model.trim().is_empty() {
            return Err(ApiError::Invalid("model must not be empty".to_string()));
        }
        if self.max_tokens == 0 {
            return Err(ApiError::Invalid("max_tokens must be >= 1".to_string()));
        }
        if !self.temperature.is_finite() || self.temperature < 0.0 {
            return Err(ApiError::Invalid(format!(
                "temperature must be finite and >= 0 (got {})",
                self.temperature
            )));
        }
        Ok(())
    }

    /// `POST` target for chat completions. Appends `/chat/completions` unless
    /// the URL already ends with it. Trailing slashes are normalized.
    pub fn chat_completions_url(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        }
    }

    /// `GET` target for the provider's model list (`/models`).
    pub fn models_url(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.ends_with("/models") {
            base.to_string()
        } else {
            format!("{base}/models")
        }
    }

    /// Build the OpenAI chat-completions request body for a translation request.
    pub fn build_chat_body(&self, req: &TranslateReq) -> Value {
        let prompt = render_streaming_prompt(
            &req.target,
            &req.source,
            req.is_final,
            &req.history,
            req.previous_translation.as_deref(),
        );
        self.build_chat_body_for_prompt(&prompt)
    }

    /// Build the request body for an already-rendered prompt.
    pub fn build_chat_body_for_prompt(&self, prompt: &str) -> Value {
        json!({
            "model": self.model.trim(),
            "messages": [
                { "role": "user", "content": prompt }
            ],
            "temperature": self.temperature,
            "max_tokens": self.max_tokens,
            "stream": false
        })
    }
}

/// Extract the assistant text from an OpenAI-compatible chat-completions
/// response body. Pure function, unit tested without network.
pub fn parse_chat_response(body: &str) -> Result<String, ApiError> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| ApiError::Network(format!("provider returned invalid JSON: {e}")))?;
    if let Some(err) = v.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| err.to_string());
        return Err(ApiError::Network(format!("provider error: {msg}")));
    }
    let content = v
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .or_else(|| v.pointer("/choices/0/text").and_then(Value::as_str))
        .ok_or_else(|| {
            ApiError::Network("provider response missing choices[0].message.content".to_string())
        })?;
    Ok(content.trim().to_string())
}

/// OpenAI-compatible cloud translator.
pub struct CloudTranslator {
    cfg: CloudConfig,
    #[cfg(feature = "cloud")]
    client: reqwest::blocking::Client,
}

impl std::fmt::Debug for CloudTranslator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudTranslator")
            .field("cfg", &self.cfg)
            .finish()
    }
}

impl CloudTranslator {
    /// Build a translator from `cfg`. Validates URLs/model and (with feature
    /// `cloud`) creates the blocking HTTP client. Never performs network I/O.
    pub fn new(cfg: CloudConfig) -> Result<Self, ApiError> {
        cfg.validate()?;
        #[cfg(feature = "cloud")]
        {
            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_millis(cfg.timeout_ms.max(1_000)))
                .build()
                .map_err(|e| ApiError::Network(format!("failed to build HTTP client: {e}")))?;
            Ok(Self { cfg, client })
        }
        #[cfg(not(feature = "cloud"))]
        {
            Ok(Self { cfg })
        }
    }

    pub fn config(&self) -> &CloudConfig {
        &self.cfg
    }

    /// `POST` endpoint for chat completions.
    pub fn chat_completions_url(&self) -> String {
        self.cfg.chat_completions_url()
    }

    /// Request body that would be sent for `req`.
    pub fn build_chat_body(&self, req: &TranslateReq) -> Value {
        self.cfg.build_chat_body(req)
    }

    #[cfg(feature = "cloud")]
    fn translate_http(&self, req: &TranslateReq) -> Result<String, ApiError> {
        let body = self.cfg.build_chat_body(req);
        let mut builder = self
            .client
            .post(self.cfg.chat_completions_url())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&body);
        let key = self.cfg.api_key.trim();
        if !key.is_empty() {
            builder = builder.bearer_auth(key);
        }
        let resp = builder
            .send()
            .map_err(|e| ApiError::Network(format!("request failed: {e}")))?;
        let status = resp.status();
        let text = resp
            .text()
            .map_err(|e| ApiError::Network(format!("failed to read response: {e}")))?;
        if !status.is_success() {
            let snippet: String = text.chars().take(300).collect();
            return Err(ApiError::Network(format!(
                "provider returned HTTP {status}: {snippet}"
            )));
        }
        parse_chat_response(&text)
    }
}

impl TranslationEngine for CloudTranslator {
    fn name(&self) -> &str {
        "cloud"
    }

    fn translate(&mut self, req: TranslateReq) -> Result<String, ApiError> {
        #[cfg(feature = "cloud")]
        {
            self.translate_http(&req)
        }
        #[cfg(not(feature = "cloud"))]
        {
            let _ = req;
            Err(ApiError::Engine(
                "cloud translator backend not enabled in this build; enable feature `cloud`"
                    .to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lang;

    fn sample_req() -> TranslateReq {
        TranslateReq::new("hello", false, Lang::from_code("ja").unwrap())
            .with_history(vec!["prev".into()])
            .with_previous(Some("前版".into()))
    }

    #[test]
    fn config_validation() {
        let ok = CloudConfig::new("https://api.openai.com/v1", "gpt-4o-mini", "sk-test");
        assert!(ok.validate().is_ok());
        // API key may be empty for local OpenAI-compatible servers.
        assert!(CloudConfig::new("http://localhost:11434/v1", "qwen", "")
            .validate()
            .is_ok());

        for bad in [
            CloudConfig::new("api.openai.com/v1", "m", ""),
            CloudConfig::new("ftp://x/v1", "m", ""),
            CloudConfig::new("https://", "m", ""),
            CloudConfig::new("https://api.openai.com/v1", "  ", ""),
        ] {
            assert!(
                matches!(bad.validate(), Err(ApiError::Invalid(_))),
                "{bad:?}"
            );
        }
        let mut c = CloudConfig::new("https://x/v1", "m", "");
        c.max_tokens = 0;
        assert!(matches!(c.validate(), Err(ApiError::Invalid(_))));
        let mut c = CloudConfig::new("https://x/v1", "m", "");
        c.temperature = -0.5;
        assert!(matches!(c.validate(), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn endpoint_builders() {
        let c = CloudConfig::new("https://api.openai.com/v1", "m", "");
        assert_eq!(
            c.chat_completions_url(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(c.models_url(), "https://api.openai.com/v1/models");

        let c = CloudConfig::new("https://api.openai.com/v1/", "m", "");
        assert_eq!(
            c.chat_completions_url(),
            "https://api.openai.com/v1/chat/completions"
        );

        let c = CloudConfig::new("https://host/v1/chat/completions", "m", "");
        assert_eq!(c.chat_completions_url(), "https://host/v1/chat/completions");
        assert_eq!(c.models_url(), "https://host/v1/chat/completions/models");

        let c = CloudConfig::new("https://host/v1/models", "m", "");
        assert_eq!(c.models_url(), "https://host/v1/models");
        assert_eq!(
            c.chat_completions_url(),
            "https://host/v1/models/chat/completions"
        );
    }

    #[test]
    fn chat_body_contains_prompt_and_greedy_params() {
        let c = CloudConfig::new("https://api.openai.com/v1", "gpt-4o-mini", "sk");
        let req = sample_req();
        let body = c.build_chat_body(&req);
        assert_eq!(body["model"], json!("gpt-4o-mini"));
        assert_eq!(body["temperature"], json!(0.0));
        assert_eq!(body["max_tokens"], json!(160));
        assert_eq!(body["stream"], json!(false));
        assert_eq!(body["messages"][0]["role"], json!("user"));
        let expected_prompt = render_streaming_prompt(
            &req.target,
            &req.source,
            req.is_final,
            &req.history,
            req.previous_translation.as_deref(),
        );
        assert_eq!(body["messages"][0]["content"], json!(expected_prompt));
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn parse_success_and_error_responses() {
        let body = r#"{"id":"x","choices":[{"index":0,"message":{"role":"assistant","content":"  你好世界  "}}]}"#;
        assert_eq!(parse_chat_response(body).unwrap(), "你好世界");

        // Legacy completions shape.
        assert_eq!(
            parse_chat_response(r#"{"choices":[{"text":"ok"}]}"#).unwrap(),
            "ok"
        );

        // Provider error object.
        let err = parse_chat_response(r#"{"error":{"message":"invalid api key"}}"#).unwrap_err();
        assert!(matches!(err, ApiError::Network(ref m) if m.contains("invalid api key")));

        // Missing choices.
        let err = parse_chat_response(r#"{"choices":[]}"#).unwrap_err();
        assert!(matches!(err, ApiError::Network(_)));

        // Not JSON.
        let err = parse_chat_response("<html>bad gateway</html>").unwrap_err();
        assert!(matches!(err, ApiError::Network(_)));
    }

    #[test]
    fn config_json_is_camel_case_and_roundtrips() {
        let c = CloudConfig {
            provider_id: Some("openai".into()),
            ..CloudConfig::new("https://api.openai.com/v1", "gpt-4o-mini", "sk-test")
        };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["baseUrl"], json!("https://api.openai.com/v1"));
        assert_eq!(v["apiKey"], json!("sk-test"));
        assert_eq!(v["timeoutMs"], json!(10_000));
        assert_eq!(v["maxTokens"], json!(160));
        assert_eq!(v["providerId"], json!("openai"));
        let back: CloudConfig = serde_json::from_value(v).unwrap();
        assert_eq!(back, c);
        // Missing keys fall back to defaults.
        let partial: CloudConfig =
            serde_json::from_value(json!({"baseUrl": "https://x/v1", "model": "m"})).unwrap();
        assert_eq!(partial.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert_eq!(partial.temperature, 0.0);
        assert_eq!(partial.max_tokens, DEFAULT_MAX_TOKENS);
    }

    #[test]
    fn translator_construction_and_body_builder() {
        let cfg = CloudConfig::new("https://api.example.com/v1", "model-x", "sk");
        let mt = CloudTranslator::new(cfg.clone()).expect("valid config");
        assert_eq!(mt.name(), "cloud");
        assert_eq!(mt.config(), &cfg);
        assert_eq!(
            mt.chat_completions_url(),
            "https://api.example.com/v1/chat/completions"
        );
        let req = sample_req();
        let body = mt.build_chat_body(&req);
        assert_eq!(body["model"], json!("model-x"));

        let bad = CloudConfig::new("not a url", "m", "");
        assert!(matches!(
            CloudTranslator::new(bad),
            Err(ApiError::Invalid(_))
        ));
    }

    #[cfg(not(feature = "cloud"))]
    #[test]
    fn translate_without_cloud_feature_returns_engine_error() {
        let cfg = CloudConfig::new("https://api.example.com/v1", "model-x", "");
        let mut mt = CloudTranslator::new(cfg).unwrap();
        let err = mt.translate(sample_req()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(ref m) if m.contains("not enabled")));
    }
}
