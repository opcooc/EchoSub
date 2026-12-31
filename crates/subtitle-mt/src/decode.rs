//! Decode configuration for the local Hy-MT3 (llama.cpp) engine.
//!
//! The model card requires **greedy** decoding: `temperature = 0`, `top_k = 1`,
//! `repeat_penalty = 1.0`, `n_predict <= 160`, `cache_prompt = true`.
//! Sampling makes live subtitles flicker because every revision would sample a
//! different continuation. [`DecodeConfig::greedy`] (also `Default`) encodes
//! those values.

use serde::{Deserialize, Serialize};
use subtitle_protocol::ApiError;

/// Hard upper bound for generated tokens (`n_predict <= 160`).
pub const MAX_N_PREDICT: u32 = 160;
/// Default upper bound for generated tokens.
pub const DEFAULT_N_PREDICT: u32 = 160;
/// Default context window (`n_ctx = 2048` is enough for stream-revise prompts).
pub const DEFAULT_N_CTX: u32 = 2048;

/// Sampling parameters passed to the llama.cpp sampler chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DecodeConfig {
    /// `temperature = 0` for greedy decoding.
    pub temperature: f32,
    /// `top_k = 1` for greedy decoding.
    pub top_k: u32,
    /// `repeat_penalty = 1.0` (no penalty) as required by the model.
    pub repeat_penalty: f32,
    /// Maximum tokens to generate (`<= 160`).
    pub n_predict: u32,
    /// Reuse the KV cache of the shared prompt prefix (`cache_prompt = true`).
    pub cache_prompt: bool,
    /// Optional speculative decoding with the previous translation as draft.
    pub speculative_decoding: bool,
}

impl DecodeConfig {
    /// The recommended greedy configuration from architecture doc §4.5.
    pub fn greedy() -> Self {
        Self {
            temperature: 0.0,
            top_k: 1,
            repeat_penalty: 1.0,
            n_predict: DEFAULT_N_PREDICT,
            cache_prompt: true,
            speculative_decoding: false,
        }
    }

    /// Whether this config is pure greedy decoding.
    pub fn is_greedy(&self) -> bool {
        self.temperature == 0.0 && self.top_k == 1 && self.repeat_penalty == 1.0
    }

    /// Clamp fields into the supported ranges: `temperature >= 0`,
    /// `repeat_penalty >= 0`, `1 <= n_predict <= 160`, `top_k >= 1`.
    pub fn clamped(mut self) -> Self {
        self.temperature = self.temperature.max(0.0);
        self.top_k = self.top_k.max(1);
        self.repeat_penalty = self.repeat_penalty.max(0.0);
        self.n_predict = self.n_predict.clamp(1, MAX_N_PREDICT);
        self
    }

    /// Validate the config, rejecting values the model card forbids.
    pub fn validate(&self) -> Result<(), ApiError> {
        if !self.temperature.is_finite() || self.temperature < 0.0 {
            return Err(ApiError::Invalid(format!(
                "temperature must be finite and >= 0, got {}",
                self.temperature
            )));
        }
        if self.top_k == 0 {
            return Err(ApiError::Invalid("top_k must be >= 1".to_string()));
        }
        if !self.repeat_penalty.is_finite() || self.repeat_penalty < 0.0 {
            return Err(ApiError::Invalid(format!(
                "repeat_penalty must be finite and >= 0, got {}",
                self.repeat_penalty
            )));
        }
        if self.n_predict == 0 || self.n_predict > MAX_N_PREDICT {
            return Err(ApiError::Invalid(format!(
                "n_predict must be in 1..={MAX_N_PREDICT}, got {}",
                self.n_predict
            )));
        }
        Ok(())
    }
}

impl Default for DecodeConfig {
    fn default() -> Self {
        Self::greedy()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greedy_defaults() {
        let d = DecodeConfig::default();
        assert_eq!(d, DecodeConfig::greedy());
        assert_eq!(d.temperature, 0.0);
        assert_eq!(d.top_k, 1);
        assert_eq!(d.repeat_penalty, 1.0);
        assert_eq!(d.n_predict, 160);
        assert!(d.n_predict <= MAX_N_PREDICT);
        assert!(d.cache_prompt);
        assert!(!d.speculative_decoding);
        assert!(d.is_greedy());
        assert!(d.validate().is_ok());
    }

    #[test]
    fn validate_rejects_bad_values() {
        let mut d = DecodeConfig::greedy();
        d.n_predict = 161;
        assert!(matches!(d.validate(), Err(ApiError::Invalid(_))));
        d.n_predict = 0;
        assert!(matches!(d.validate(), Err(ApiError::Invalid(_))));
        let mut d = DecodeConfig::greedy();
        d.top_k = 0;
        assert!(matches!(d.validate(), Err(ApiError::Invalid(_))));
        let mut d = DecodeConfig::greedy();
        d.temperature = -0.1;
        assert!(matches!(d.validate(), Err(ApiError::Invalid(_))));
        let mut d = DecodeConfig::greedy();
        d.repeat_penalty = f32::NAN;
        assert!(matches!(d.validate(), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn clamped_bounds_fields() {
        let d = DecodeConfig {
            temperature: -1.0,
            top_k: 0,
            repeat_penalty: -2.0,
            n_predict: 999,
            cache_prompt: true,
            speculative_decoding: true,
        }
        .clamped();
        assert_eq!(d.temperature, 0.0);
        assert_eq!(d.top_k, 1);
        assert_eq!(d.repeat_penalty, 0.0);
        assert_eq!(d.n_predict, 160);
        assert!(d.validate().is_ok());

        let low = DecodeConfig {
            n_predict: 0,
            ..DecodeConfig::greedy()
        }
        .clamped();
        assert_eq!(low.n_predict, 1);
    }

    #[test]
    fn json_shape_is_camel_case() {
        let v = serde_json::to_value(DecodeConfig::greedy()).unwrap();
        assert_eq!(v["repeatPenalty"], serde_json::json!(1.0));
        assert_eq!(v["nPredict"], serde_json::json!(160));
        assert_eq!(v["cachePrompt"], serde_json::json!(true));
        assert_eq!(v["topK"], serde_json::json!(1));
        let back: DecodeConfig =
            serde_json::from_value(serde_json::json!({"temperature": 0.0})).unwrap();
        assert_eq!(back, DecodeConfig::greedy());
    }
}
