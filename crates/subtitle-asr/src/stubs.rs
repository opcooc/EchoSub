//! Stub ASR engines. None of the native backends are linked in this build;
//! each stub implements [`AsrEngine`] and returns a clear
//! [`ApiError::Engine`] from `load()` (and from [`create_asr_engine`]) until
//! the corresponding runtime library is wired.

use std::time::Instant;

use subtitle_protocol::ApiError;

#[cfg(any(test, feature = "test-support"))]
use crate::MockAsrEngine;
use crate::{AsrConfig, AsrEngine, AsrHypothesis};

fn not_wired(message: &str) -> ApiError {
    ApiError::Engine(format!(
        "{message} not wired: see docs/realtime-subtitle-rust-architecture.md"
    ))
}

/// `tinyasr` — the default streaming ASR engine (tinyasr GGUF packs, 78-language
/// automatic identification via built-in `tinylid` — 4-bit Whisper-tiny
/// encoder ~4 MiB, C API `include/tinylid.h`, only listens to Silero VAD
/// speech via `tinylid_set_vad` / `tinylid_speech`).
///
/// **TODO**: link `libtinyasr.a` (or the `tinyasr` crate) built with
/// `--features c-api`, read `include/tinyasr.h` / `include/tinylid.h` (see
/// [`crate::tinylid`]), and adapt
/// "open sentence incremental text + sentence-end second pass" into
/// [`AsrHypothesis`] (partial updates share one `utterance_id`; the endpoint
/// emits `is_final = true`).
#[derive(Clone, Debug, Default)]
pub struct TinyAsrEngine {
    _private: (),
}

impl TinyAsrEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fallible constructor: fails in this build because the backend is not linked.
    pub fn try_load(_cfg: &AsrConfig) -> Result<Self, ApiError> {
        Err(Self::not_wired_error())
    }

    pub fn not_wired_error() -> ApiError {
        not_wired(
            "tinyasr backend (link libtinyasr via `cargo build --release --features c-api` and \
             implement the tinyasr -> AsrHypothesis adapter)",
        )
    }
}

impl AsrEngine for TinyAsrEngine {
    fn name(&self) -> &str {
        "tinyasr"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn feed(&mut self, _pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        Vec::new()
    }
}

/// `Qwen3-ASR 1.7B / 0.6B` GGUF — desktop high-accuracy tier on llama.cpp.
///
/// **TODO**: load the GGUF through the same llama.cpp binding as the MT
/// engine, run the streaming audio encoder window (2–4 s) and map decoded
/// tokens to partial/final [`AsrHypothesis`].
#[derive(Clone, Debug, Default)]
pub struct Qwen3AsrEngine {
    _private: (),
}

impl Qwen3AsrEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_load(_cfg: &AsrConfig) -> Result<Self, ApiError> {
        Err(Self::not_wired_error())
    }

    pub fn not_wired_error() -> ApiError {
        not_wired(
            "Qwen3-ASR GGUF backend (load Qwen3-ASR-1.7B/0.6B via llama.cpp multimodal and \
             adapt streaming decoding)",
        )
    }
}

impl AsrEngine for Qwen3AsrEngine {
    fn name(&self) -> &str {
        "qwen3-asr"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn feed(&mut self, _pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        Vec::new()
    }
}

/// `whisper.cpp` fallback (`ggml-*-q5_0` tiny/base/turbo).
///
/// **TODO**: link whisper.cpp (`whisper-rs` or a C ABI wrapper), feed 2–4 s
/// windows from [`subtitle_audio::EnergyVad`] segments and emit window-level
/// finals (whisper is not natively streaming; 1–2 s latency).
#[derive(Clone, Debug, Default)]
pub struct WhisperAsrEngine {
    _private: (),
}

impl WhisperAsrEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_load(_cfg: &AsrConfig) -> Result<Self, ApiError> {
        Err(Self::not_wired_error())
    }

    pub fn not_wired_error() -> ApiError {
        not_wired("whisper.cpp backend (link whisper.cpp / whisper-rs and run windowed decoding)")
    }
}

impl AsrEngine for WhisperAsrEngine {
    fn name(&self) -> &str {
        "whisper.cpp"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn feed(&mut self, _pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        Vec::new()
    }
}

/// Platform-native ASR (Android `SpeechRecognizer`).
///
/// **TODO**: bridge the Kotlin Tauri plugin's `SpeechRecognizer` callbacks
/// (partial results + final results + language detection) over JNI into
/// [`AsrEngine`].
#[derive(Clone, Debug, Default)]
pub struct PlatformAsrEngine {
    _private: (),
}

impl PlatformAsrEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_load(_cfg: &AsrConfig) -> Result<Self, ApiError> {
        Err(Self::not_wired_error())
    }

    pub fn not_wired_error() -> ApiError {
        not_wired(
            "platform ASR backend (bridge Android SpeechRecognizer via the Kotlin Tauri plugin \
             over JNI)",
        )
    }
}

impl AsrEngine for PlatformAsrEngine {
    fn name(&self) -> &str {
        "platform"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn feed(&mut self, _pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        Vec::new()
    }
}

/// Factory selecting an ASR engine from `cfg.engine`.
///
/// Only `"mock"` succeeds in this build; native backends return
/// [`ApiError::Engine`] from `load()`. Unknown names return
/// [`ApiError::Invalid`].
pub fn create_asr_engine(cfg: &AsrConfig) -> Result<Box<dyn AsrEngine>, ApiError> {
    let name = cfg.engine.trim().to_ascii_lowercase();
    if name == "mock" {
        #[cfg(any(test, feature = "test-support"))]
        {
            let mut engine = MockAsrEngine::new();
            engine.load(cfg)?;
            return Ok(Box::new(engine));
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            return Err(ApiError::Engine(
                "mock ASR engine is only available in tests; configure a real engine (tinyasr / qwen3-asr / whisper)".to_string(),
            ));
        }
    }
    match name.as_str() {
        "tinyasr" | "tiny" => {
            let mut engine = TinyAsrEngine::new();
            engine.load(cfg)?;
            Ok(Box::new(engine))
        }
        "qwen3-asr" | "qwen3" | "qwen3-asr-1.7b" | "qwen3-asr-0.6b" => {
            let mut engine = Qwen3AsrEngine::new();
            engine.load(cfg)?;
            Ok(Box::new(engine))
        }
        "whisper" | "whisper.cpp" | "whispercpp" => {
            let mut engine = WhisperAsrEngine::new();
            engine.load(cfg)?;
            Ok(Box::new(engine))
        }
        "platform" | "system" | "android" => {
            let mut engine = PlatformAsrEngine::new();
            engine.load(cfg)?;
            Ok(Box::new(engine))
        }
        other => Err(ApiError::Invalid(format!(
            "unknown ASR engine: {other} (expected tinyasr | qwen3-asr | whisper | platform)"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_not_wired(err: ApiError) {
        match err {
            ApiError::Engine(msg) => {
                assert!(msg.contains("not wired"), "unexpected message: {msg}");
            }
            other => panic!("expected ApiError::Engine, got {other:?}"),
        }
    }

    #[test]
    fn stubs_report_not_wired_errors() {
        let cfg = AsrConfig::default();
        assert_not_wired(TinyAsrEngine::try_load(&cfg).unwrap_err());
        assert_not_wired(Qwen3AsrEngine::try_load(&cfg).unwrap_err());
        assert_not_wired(WhisperAsrEngine::try_load(&cfg).unwrap_err());
        assert_not_wired(PlatformAsrEngine::try_load(&cfg).unwrap_err());

        let mut tiny = TinyAsrEngine::new();
        assert_eq!(tiny.name(), "tinyasr");
        assert_not_wired(tiny.load(&cfg).unwrap_err());
        assert!(tiny.feed(&[0.1; 160], Instant::now()).is_empty());
        assert_eq!(Qwen3AsrEngine::new().name(), "qwen3-asr");
        assert_eq!(WhisperAsrEngine::new().name(), "whisper.cpp");
        assert_eq!(PlatformAsrEngine::new().name(), "platform");
    }

    #[test]
    fn factory_selects_mock_and_reports_native_errors() {
        let cfg = AsrConfig {
            engine: "mock".into(),
            ..AsrConfig::default()
        };
        let eng = create_asr_engine(&cfg).expect("mock engine");
        assert_eq!(eng.name(), "mock");

        let cfg = AsrConfig::default(); // tinyasr
        assert_not_wired(create_asr_engine(&cfg).err().unwrap());

        let cfg = AsrConfig {
            engine: "does-not-exist".into(),
            ..AsrConfig::default()
        };
        assert!(matches!(create_asr_engine(&cfg), Err(ApiError::Invalid(_))));
    }
}
