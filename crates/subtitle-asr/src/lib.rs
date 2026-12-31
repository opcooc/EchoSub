//! ASR abstraction for EchoSub and the engines available in this build.
//!
//! Architecture doc §4.4: a unified [`AsrEngine`] trait with one hypothesis
//! type, [`AsrHypothesis`], carrying `utterance_id` and `is_final`. Engines
//! **must** emit multiple partial hypotheses per utterance (streaming updates)
//! followed by a final one, otherwise the StreamRevise translation flow cannot
//! work.
//!
//! Engine matrix:
//! | engine | status in this build |
//! |---|---|
//! | `mock` | fully working, deterministic — used by `subtitle-core` tests/demo |
//! | `tinyasr` (default) | stub — returns [`ApiError::Engine`] until linked; includes TinyLID (78-language auto identification, VAD-gated, `include/tinylid.h`) |
//! | `Qwen3-ASR 1.7B / 0.6B` | stub — returns [`ApiError::Engine`] until linked |
//! | `whisper.cpp` | stub — returns [`ApiError::Engine`] until linked |
//! | platform ASR (Android `SpeechRecognizer`) | stub — returns [`ApiError::Engine`] |

use std::time::Instant;

use serde::{Deserialize, Serialize};
use subtitle_protocol::ApiError;

#[cfg(any(test, feature = "test-support"))]
pub mod mock;
pub mod native;
pub mod stubs;
pub mod tinylid;

#[cfg(any(test, feature = "test-support"))]
pub use mock::{
    default_script, silence, speech_tone, MockAsrConfig, MockAsrEngine, DEFAULT_PARTIAL_FRACTIONS,
};
pub use native::TinyAsrEngine;
pub use stubs::{
    create_asr_engine, PlatformAsrEngine, Qwen3AsrEngine, WhisperAsrEngine,
};
pub use tinylid::{
    TinyLidEngine, TinyLidProcessor, TinyLidResult, TINYLID_LANGUAGE_COUNT, TINYLID_MODEL_FILE,
    TINYLID_SAMPLE_RATE,
};

/// Configuration for creating / loading an ASR engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AsrConfig {
    /// `"tinyasr"` (default) | `"qwen3-asr"` | `"whisper"` | `"platform"` | `"mock"`.
    pub engine: String,
    /// Manual source language code, or `None` for auto-detection (tinylid).
    pub source_lang: Option<String>,
    /// Model / language-pack id, e.g. `"en"` or `"qwen3-asr-1.7b"`.
    pub model_id: Option<String>,
    /// Local path of the model / runtime library.
    pub model_path: Option<String>,
    /// Input PCM sample rate expected by the engine (16 kHz).
    pub sample_rate: u32,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            engine: "tinyasr".into(),
            source_lang: None,
            model_id: None,
            model_path: None,
            sample_rate: 16_000,
        }
    }
}

/// A single ASR hypothesis for one utterance (architecture doc §4.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsrHypothesis {
    /// Recognized text (partial prefix while `is_final == false`).
    pub text: String,
    /// `true` once the utterance is endpointed / complete.
    pub is_final: bool,
    /// Monotonic sentence id, assigned by the engine.
    pub utterance_id: u64,
    /// Utterance start on the engine timeline (milliseconds).
    pub start_ms: u32,
    /// Utterance end on the engine timeline (milliseconds).
    pub end_ms: u32,
}

/// Streaming speech recognizer.
///
/// Mirrors architecture doc §4.1:
/// ```ignore
/// pub trait AsrEngine: Send {
///     fn feed(&mut self, pcm: &[f32], now: Instant) -> Vec<AsrHypothesis>;
/// }
/// ```
/// The extra `name`, `load`, `finish` and `reset` hooks have default
/// implementations so simple engines only need `feed`.
pub trait AsrEngine: Send {
    /// Short engine identifier (`"mock"`, `"tinyasr"`, ...).
    fn name(&self) -> &str;

    /// Load / initialize model resources. Default is a no-op.
    ///
    /// Stub engines return [`ApiError::Engine`] explaining what is missing.
    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Ok(())
    }

    /// Feed 16 kHz mono f32 PCM; returns `0..N` hypotheses (partial or final).
    fn feed(&mut self, pcm: &[f32], now: Instant) -> Vec<AsrHypothesis>;

    /// End-of-stream flush: emit a final hypothesis for an open utterance.
    fn finish(&mut self) -> Vec<AsrHypothesis> {
        Vec::new()
    }

    /// Drop any in-progress utterance state.
    fn reset(&mut self) {}

    /// Latest VAD-gated language detection result: (code, confidence, pack_available).
    fn detected_language(&self) -> Option<(String, f32, bool)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asr_config_defaults_and_json_shape() {
        let cfg = AsrConfig::default();
        assert_eq!(cfg.engine, "tinyasr");
        assert_eq!(cfg.source_lang, None);
        assert_eq!(cfg.sample_rate, 16_000);
        let v = serde_json::to_value(&cfg).unwrap();
        assert_eq!(v["engine"], "tinyasr");
        assert_eq!(v["sourceLang"], serde_json::Value::Null);
        assert_eq!(v["sampleRate"], 16_000);
        let back: AsrConfig =
            serde_json::from_value(serde_json::json!({"engine": "mock"})).unwrap();
        assert_eq!(back.engine, "mock");
        assert_eq!(back.sample_rate, 16_000);
    }

    #[test]
    fn hypothesis_json_is_camel_case() {
        let h = AsrHypothesis {
            text: "hello".into(),
            is_final: false,
            utterance_id: 3,
            start_ms: 100,
            end_ms: 400,
        };
        let v = serde_json::to_value(&h).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "text": "hello",
                "isFinal": false,
                "utteranceId": 3,
                "startMs": 100,
                "endMs": 400
            })
        );
    }
}
