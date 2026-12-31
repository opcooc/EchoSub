//! Shared IPC / data contract types for EchoSub.
//!
//! This crate is the single source of truth for the payloads exchanged between
//! `subtitle-core`, the Tauri shell (`apps/desktop/src-tauri`) and the React
//! frontend. It mirrors `docs/ipc-contract.md` §1.
//!
//! Conventions:
//! - All JSON payload keys are **camelCase** (`#[serde(rename_all = "camelCase")]`).
//! - Timestamps are **unix milliseconds** (`i64`).
//! - Event channel names are **snake_case** and live in [`events`].

use serde::{Deserialize, Serialize};

pub mod events;

/// Version of the IPC contract implemented by this crate.
pub const PROTOCOL_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Core live-subtitle types
// ---------------------------------------------------------------------------

/// Who produced an utterance: the remote meeting participants (`Their`, taken
/// from output/loopback audio) or the local user (`Mine`, taken from the mic).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Their,
    Mine,
}

impl Speaker {
    /// `"their"` or `"mine"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Speaker::Their => "their",
            Speaker::Mine => "mine",
        }
    }

    /// Parse the wire representation (`"their"` / `"mine"`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "their" => Some(Speaker::Their),
            "mine" => Some(Speaker::Mine),
            _ => None,
        }
    }

    /// Both speakers, in a stable order.
    pub const ALL: [Speaker; 2] = [Speaker::Their, Speaker::Mine];

    /// Index into two-element per-speaker arrays (`Their` = 0, `Mine` = 1).
    pub const fn index(self) -> usize {
        match self {
            Speaker::Their => 0,
            Speaker::Mine => 1,
        }
    }
}

impl std::fmt::Display for Speaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A live or finalized subtitle line emitted to the UI.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    /// Sentence-level id from the revision chain (unique per speaker).
    pub utterance_id: u64,
    /// ASR original text.
    pub source: String,
    /// Translated text (live revision while `is_final == false`).
    pub text: String,
    /// Whether this is the final revision of the utterance.
    pub is_final: bool,
    /// Speaker that produced the utterance.
    pub speaker: Speaker,
    /// Longest-common-prefix ratio vs the previous translation (`0.0..=1.0`).
    pub lcp: f32,
    /// Detected (or configured) source language code, e.g. `"zh"`, `"en"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Translation latency for this revision in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
}

/// Lifecycle state of the capture/inference pipeline.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum EngineState {
    Idle,
    Loading,
    Running,
    Paused,
    Error,
}

/// Emitted on the `engine_status` channel whenever the engine state changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    /// `"vulkan"` | `"metal"` | `"cpu"` (or `"mock"` in demo mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vram_mb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl EngineStatus {
    /// Convenience constructor for a bare state transition.
    pub fn new(state: EngineState) -> Self {
        Self {
            state,
            backend: None,
            vram_mb: None,
            model_id: None,
            message: None,
        }
    }
}

/// Language detected by `tinylid` (or configured manually) for incoming speech.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedLang {
    pub lang: String,
    pub confidence: f32,
    pub pack_available: bool,
}

/// Audio level meter sample (`level` is RMS in `0.0..=1.0`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelEvent {
    /// `"output"` | `"mic"`.
    pub source: String,
    pub level: f32,
}

/// Download / load progress of a model, language pack or runtime component.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelProgressEvent {
    /// `"mt"` | `"asr"` | `"langpack"` | `"runtime"` | `"font"`.
    pub kind: String,
    pub id: String,
    /// `0.0..=1.0`.
    pub progress: f32,
    /// Bytes per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// `"downloading"` | `"paused"` | `"verifying"` | `"done"` | `"error"`.
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Cloud provider connectivity / test status.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatusEvent {
    pub provider: String,
    /// `"idle"` | `"testing"` | `"ok"` | `"error"`.
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtt_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// One-shot toast notification.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToastEvent {
    /// `"success"` | `"info"` | `"warning"` | `"error"`.
    pub level: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Error returned by every Tauri command / core fallible API.
///
/// Serializes as `{ "kind": "<variant>", "message": "<detail>" }` where
/// `<variant>` is camelCase (`notFound`, `invalid`, `permission`, `io`,
/// `engine`, `network`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum ApiError {
    NotFound(String),
    Invalid(String),
    Permission(String),
    Io(String),
    Engine(String),
    Network(String),
}

impl ApiError {
    /// The camelCase `kind` discriminator used on the wire.
    pub fn kind(&self) -> &'static str {
        match self {
            ApiError::NotFound(_) => "notFound",
            ApiError::Invalid(_) => "invalid",
            ApiError::Permission(_) => "permission",
            ApiError::Io(_) => "io",
            ApiError::Engine(_) => "engine",
            ApiError::Network(_) => "network",
        }
    }

    /// The human-readable message carried by the error.
    pub fn message(&self) -> &str {
        match self {
            ApiError::NotFound(m)
            | ApiError::Invalid(m)
            | ApiError::Permission(m)
            | ApiError::Io(m)
            | ApiError::Engine(m)
            | ApiError::Network(m) => m,
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::NotFound(m) => write!(f, "not found: {m}"),
            ApiError::Invalid(m) => write!(f, "invalid input: {m}"),
            ApiError::Permission(m) => write!(f, "permission denied: {m}"),
            ApiError::Io(m) => write!(f, "io error: {m}"),
            ApiError::Engine(m) => write!(f, "engine error: {m}"),
            ApiError::Network(m) => write!(f, "network error: {m}"),
        }
    }
}

impl std::error::Error for ApiError {}

// ---------------------------------------------------------------------------
// Configuration & catalog structs
// ---------------------------------------------------------------------------

/// Which capture sources are active for a `start_capture` call.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptureConfig {
    pub output_enabled: bool,
    pub output_device: Option<String>,
    /// Win11 process loopback target (e.g. `"Zoom.exe"`).
    pub output_app: Option<String>,
    pub mic_enabled: bool,
    pub mic_device: Option<String>,
    /// `None` = auto detect.
    pub mic_lang: Option<String>,
    /// Target language for `"mine"` subtitles.
    pub mic_target_lang: Option<String>,
    pub show_mic_source: bool,
    pub show_mic_translation: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            output_enabled: true,
            output_device: None,
            output_app: None,
            mic_enabled: false,
            mic_device: None,
            mic_lang: None,
            mic_target_lang: None,
            show_mic_source: true,
            show_mic_translation: true,
        }
    }
}

/// One entry of the supported-language table (`get_languages`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanguageOption {
    pub code: String,
    pub zh_name: String,
    pub en_name: String,
}

/// A model / language pack shown in the model library.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    /// `"mt"` | `"asr"` | `"langpack"`.
    pub kind: String,
    pub name: String,
    pub size_bytes: u64,
    /// `"downloaded"` | `"downloading"` | `"paused"` | `"not_downloaded"` |
    /// `"verifying"` | `"error"`.
    pub state: String,
    pub progress: f32,
    pub path: Option<String>,
    pub sha256: Option<String>,
    pub is_active: bool,
    pub quantization: Option<String>,
    pub description: Option<String>,
    pub speed: Option<f64>,
}

/// Cloud translation/ASR provider configuration (API key stays in keyring).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    /// `"openai"` | `"openrouter"` | `"siliconflow"` | `"deepseek"` | `"custom"`.
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: Option<String>,
    /// Keyring entry name; the API key itself never crosses IPC on read.
    pub key_ref: String,
    pub is_active: bool,
    /// UI hint only: whether a key is stored for `key_ref`.
    pub has_key: bool,
    /// Cached `/models` list fetched from the provider.
    pub models: Option<Vec<String>>,
}

/// Result of `test_connection`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub ok: bool,
    pub rtt_ms: Option<u64>,
    pub message: Option<String>,
}

/// Rolling runtime metrics (`get_metrics`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub latency_p50_ms: f32,
    pub latency_p90_ms: f32,
    pub lcp: f32,
    pub prefix_hit_rate: f32,
    pub vram_mb: Option<u32>,
    pub backend: Option<String>,
}

/// Persisted subtitle row returned by history queries.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleRecord {
    pub id: i64,
    pub session_id: i64,
    pub utterance_id: u64,
    pub speaker: Speaker,
    pub source_text: String,
    pub translated_text: String,
    pub is_final: bool,
    pub lang: Option<String>,
    pub lcp: Option<f32>,
    pub latency_ms: Option<i64>,
    pub created_at: i64,
}

/// Query for `get_history`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryQuery {
    pub search: Option<String>,
    /// `"today"` | `"7d"` | `"all"` | `"custom"`.
    pub range: Option<String>,
    /// Inclusive start timestamp (unix ms) for a custom date range.
    pub from_ms: Option<i64>,
    /// Inclusive end timestamp (unix ms) for a custom date range.
    pub to_ms: Option<i64>,
    pub finals_only: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// Paged history result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<SubtitleRecord>,
    pub total: u32,
}

/// Glossary term (source -> target), kept verbatim during translation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    pub src: String,
    pub dst: String,
}

/// One row of the diagnostics report.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsItem {
    pub id: String,
    /// `"ok"` | `"warn"` | `"fail"` | `"info"`.
    pub status: String,
    pub label: String,
    pub detail: String,
}

/// Result of `get_diagnostics`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    pub items: Vec<DiagnosticsItem>,
    pub generated_at: i64,
}

// ---------------------------------------------------------------------------
// AppSettings
// ---------------------------------------------------------------------------

/// User preferences persisted as a single JSON document in the `settings`
/// table. Defaults mirror `docs/ipc-contract.md` §1 (`AppSettings`).
///
/// `#[serde(default)]` makes older / partial JSON load cleanly (missing keys
/// fall back to [`AppSettings::default`]).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    // -- general ---------------------------------------------------------
    pub launch_on_startup: bool,
    pub auto_start_subtitles: bool,
    pub minimize_to_tray: bool,
    pub ui_lang: String,
    pub telemetry: bool,

    // -- engine ----------------------------------------------------------
    /// `"local"` | `"cloud"`.
    pub engine_type: String,
    pub local_model_id: String,
    pub n_ctx: u32,
    pub gpu_layers: i32,
    /// `"greedy"` | `"sampling"`.
    pub decode_mode: String,
    pub repeat_penalty: f32,
    pub n_predict: u32,
    pub cache_prompt: bool,
    pub speculative_decoding: bool,
    /// `"auto"` | `"vulkan"` | `"metal"` | `"cpu"`.
    pub inference_backend: String,
    pub asr_engine: String,
    /// `None` = auto detect.
    pub source_lang: Option<String>,
    pub target_lang: String,
    pub auto_download_lang_packs: bool,
    pub vad_threshold: f32,
    pub silence_ms: u32,
    pub max_sentence_ms: u32,
    pub cloud_asr_base_url: String,
    pub cloud_asr_model: String,
    pub cloud_asr_key_ref: String,
    pub provider_id: String,
    pub cloud_model: String,
    /// Model download region: `"auto"` (detect) | `"cn"` (ModelScope first,
    /// then HF mirror) | `"global"` (HuggingFace first).
    pub download_region: String,

    // -- subtitle --------------------------------------------------------
    pub capture_output: bool,
    pub capture_mic: bool,
    /// `"bilingual"` | `"translation"` | `"source"`.
    pub subtitle_content: String,
    pub show_source: bool,
    pub keep_count: u32,
    pub debounce_ms: u32,
    /// `"off"` | `"txt"` | `"md"` | `"srt"`.
    pub export_format: String,
    pub export_dir: String,
    pub punctuation_post: bool,
    pub mic_show_source: bool,
    pub mic_show_translation: bool,

    // -- appearance (subtitle text styling — user preference data only) --
    /// `"system"` | `"dark"` | `"light"`.
    pub theme: String,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u32,
    pub letter_spacing: f32,
    pub line_height: f32,
    /// `"left"` | `"center"` | `"right"`.
    pub text_align: String,
    /// `"none"` | `"uppercase"`.
    pub text_transform: String,
    pub fullwidth_normalize: bool,
    pub outline_width: f32,
    pub outline_color: String,
    pub shadow_enabled: bool,
    pub shadow_blur: f32,
    pub shadow_offset: f32,
    pub bg_color: String,
    pub bg_opacity: f32,
    pub bg_radius: f32,
    pub overlay_opacity: f32,
    pub overlay_position: String,
    pub overlay_click_through: bool,
    pub overlay_always_on_top: bool,
    pub overlay_show_toolbar: bool,
    pub overlay_max_lines: u32,
    pub overlay_blur: bool,
    pub overlay_idle_fade: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            // general
            launch_on_startup: false,
            auto_start_subtitles: false,
            minimize_to_tray: true,
            ui_lang: "zh".into(),
            telemetry: false,
            // engine
            engine_type: "local".into(),
            local_model_id: "hy-mt3-streamrevise-q4_k_m".into(),
            n_ctx: 2048,
            gpu_layers: -1,
            decode_mode: "greedy".into(),
            repeat_penalty: 1.0,
            n_predict: 160,
            cache_prompt: true,
            speculative_decoding: false,
            inference_backend: "auto".into(),
            asr_engine: "tinyasr".into(),
            source_lang: None,
            target_lang: "zh".into(),
            auto_download_lang_packs: true,
            vad_threshold: 0.5,
            silence_ms: 500,
            max_sentence_ms: 12000,
            cloud_asr_base_url: String::new(),
            cloud_asr_model: String::new(),
            cloud_asr_key_ref: String::new(),
            provider_id: String::new(),
            cloud_model: String::new(),
            download_region: "auto".into(),
            // subtitle
            capture_output: true,
            capture_mic: false,
            subtitle_content: "bilingual".into(),
            show_source: true,
            keep_count: 200,
            debounce_ms: 200,
            export_format: "off".into(),
            export_dir: String::new(),
            punctuation_post: true,
            mic_show_source: true,
            mic_show_translation: true,
            // appearance
            theme: "system".into(),
            font_family: "Noto Sans CJK".into(),
            font_size: 28.0,
            font_weight: 500,
            letter_spacing: 0.0,
            line_height: 1.35,
            text_align: "center".into(),
            text_transform: "none".into(),
            fullwidth_normalize: false,
            outline_width: 2.0,
            outline_color: "#000000".into(),
            shadow_enabled: true,
            shadow_blur: 4.0,
            shadow_offset: 1.0,
            bg_color: "#000000".into(),
            bg_opacity: 0.45,
            bg_radius: 8.0,
            overlay_opacity: 0.95,
            overlay_position: "bottom-center".into(),
            overlay_click_through: false,
            overlay_always_on_top: true,
            overlay_show_toolbar: true,
            overlay_max_lines: 2,
            overlay_blur: false,
            overlay_idle_fade: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn to_value<T: Serialize>(v: &T) -> Value {
        serde_json::to_value(v).expect("serialize")
    }

    #[test]
    fn speaker_serializes_lowercase() {
        assert_eq!(to_value(&Speaker::Their), json!("their"));
        assert_eq!(to_value(&Speaker::Mine), json!("mine"));
        assert_eq!(
            serde_json::from_value::<Speaker>(json!("their")).unwrap(),
            Speaker::Their
        );
        assert_eq!(
            serde_json::from_value::<Speaker>(json!("mine")).unwrap(),
            Speaker::Mine
        );
        assert!(serde_json::from_value::<Speaker>(json!("Their")).is_err());
    }

    #[test]
    fn engine_state_serializes_lowercase() {
        for (state, s) in [
            (EngineState::Idle, "idle"),
            (EngineState::Loading, "loading"),
            (EngineState::Running, "running"),
            (EngineState::Paused, "paused"),
            (EngineState::Error, "error"),
        ] {
            assert_eq!(to_value(&state), json!(s));
            let back: EngineState = serde_json::from_value(json!(s)).unwrap();
            assert_eq!(back, state);
        }
    }

    #[test]
    fn subtitle_json_shape_is_camel_case_and_skips_none() {
        let s = Subtitle {
            utterance_id: 7,
            source: "hello".into(),
            text: "你好".into(),
            is_final: false,
            speaker: Speaker::Their,
            lcp: 0.5,
            lang: None,
            latency_ms: None,
        };
        let v = to_value(&s);
        assert_eq!(
            v,
            json!({
                "utteranceId": 7,
                "source": "hello",
                "text": "你好",
                "isFinal": false,
                "speaker": "their",
                "lcp": 0.5
            })
        );
        // Optional fields are omitted when None ...
        let obj = v.as_object().unwrap();
        assert!(!obj.contains_key("lang"));
        assert!(!obj.contains_key("latencyMs"));
        assert!(!obj.contains_key("utterance_id"));

        // ... and present when Some.
        let s2 = Subtitle {
            lang: Some("en".into()),
            latency_ms: Some(87),
            speaker: Speaker::Mine,
            is_final: true,
            ..s
        };
        let v2 = to_value(&s2);
        assert_eq!(v2["lang"], json!("en"));
        assert_eq!(v2["latencyMs"], json!(87));
        assert_eq!(v2["isFinal"], json!(true));
        assert_eq!(v2["speaker"], json!("mine"));

        let back: Subtitle = serde_json::from_value(v2).unwrap();
        assert_eq!(back.utterance_id, 7);
        assert_eq!(back.speaker, Speaker::Mine);
        assert_eq!(back.latency_ms, Some(87));
    }

    #[test]
    fn api_error_is_tagged_kind_message_camel_case() {
        let cases = [
            (ApiError::NotFound("x".into()), "notFound"),
            (ApiError::Invalid("x".into()), "invalid"),
            (ApiError::Permission("x".into()), "permission"),
            (ApiError::Io("x".into()), "io"),
            (ApiError::Engine("x".into()), "engine"),
            (ApiError::Network("x".into()), "network"),
        ];
        for (err, kind) in cases {
            let v = to_value(&err);
            assert_eq!(v, json!({ "kind": kind, "message": "x" }));
            assert_eq!(err.kind(), kind);
            let back: ApiError = serde_json::from_value(v).unwrap();
            assert_eq!(back, err);
        }
        // Display is human readable and includes the message.
        let e = ApiError::Engine("boom".into());
        assert!(e.to_string().contains("boom"));
    }

    #[test]
    fn engine_status_and_events_json_shape() {
        let st = EngineStatus {
            state: EngineState::Running,
            backend: Some("vulkan".into()),
            vram_mb: Some(1240),
            model_id: None,
            message: None,
        };
        assert_eq!(
            to_value(&st),
            json!({
                "state": "running",
                "backend": "vulkan",
                "vramMb": 1240
            })
        );

        let lang = DetectedLang {
            lang: "ja".into(),
            confidence: 0.91,
            pack_available: true,
        };
        assert_eq!(
            to_value(&lang),
            json!({ "lang": "ja", "confidence": 0.91f32, "packAvailable": true })
        );

        let level = AudioLevelEvent {
            source: "output".into(),
            level: 0.25,
        };
        assert_eq!(
            to_value(&level),
            json!({ "source": "output", "level": 0.25 })
        );

        let progress = ModelProgressEvent {
            kind: "mt".into(),
            id: "hy-mt3".into(),
            progress: 0.5,
            speed: Some(1024.0),
            state: "downloading".into(),
            message: None,
        };
        let pv = to_value(&progress);
        assert_eq!(pv["speed"], json!(1024.0));
        assert!(pv.get("message").is_none());

        let provider = ProviderStatusEvent {
            provider: "openai".into(),
            state: "ok".into(),
            rtt_ms: Some(120),
            message: Some("pong".into()),
        };
        assert_eq!(
            to_value(&provider),
            json!({
                "provider": "openai",
                "state": "ok",
                "rttMs": 120,
                "message": "pong"
            })
        );

        let toast = ToastEvent {
            level: "success".into(),
            title: "Saved".into(),
            message: None,
        };
        assert_eq!(
            to_value(&toast),
            json!({ "level": "success", "title": "Saved" })
        );
    }

    #[test]
    fn capture_config_shape_and_default() {
        let c = CaptureConfig::default();
        assert!(c.output_enabled);
        assert!(!c.mic_enabled);
        let v = to_value(&c);
        for key in [
            "outputEnabled",
            "outputDevice",
            "outputApp",
            "micEnabled",
            "micDevice",
            "micLang",
            "micTargetLang",
            "showMicSource",
            "showMicTranslation",
        ] {
            assert!(v.as_object().unwrap().contains_key(key), "missing {key}");
        }
        let back: CaptureConfig = serde_json::from_value(v).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn catalog_and_history_structs_camel_case() {
        let m = ModelInfo {
            id: "hy-mt3".into(),
            kind: "mt".into(),
            name: "Hy-MT3".into(),
            size_bytes: 1_130_000_000,
            state: "downloaded".into(),
            progress: 1.0,
            path: None,
            sha256: Some("abc".into()),
            is_active: true,
            quantization: Some("Q4_K_M".into()),
            description: None,
            speed: None,
        };
        let mv = to_value(&m);
        assert_eq!(
            mv["sizeBytes"],
            json!(1_130_000_000u64),
            "sizeBytes key expected"
        );
        assert_eq!(mv["isActive"], json!(true));
        assert_eq!(mv["quantization"], json!("Q4_K_M"));
        assert_eq!(mv["description"], Value::Null);
        assert_eq!(mv["path"], Value::Null);

        let p = ProviderConfig {
            id: "openai".into(),
            name: "OpenAI".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: Some("gpt-4o-mini".into()),
            key_ref: "provider.openai".into(),
            is_active: false,
            has_key: true,
            models: Some(vec!["gpt-4o-mini".into()]),
        };
        let pv = to_value(&p);
        assert_eq!(pv["baseUrl"], json!("https://api.openai.com/v1"));
        assert_eq!(pv["keyRef"], json!("provider.openai"));
        assert_eq!(pv["hasKey"], json!(true));
        assert_eq!(pv["models"], json!(["gpt-4o-mini"]));

        let r = SubtitleRecord {
            id: 1,
            session_id: 2,
            utterance_id: 3,
            speaker: Speaker::Mine,
            source_text: "s".into(),
            translated_text: "t".into(),
            is_final: true,
            lang: None,
            lcp: Some(0.9),
            latency_ms: Some(90),
            created_at: 1_700_000_000_000,
        };
        let rv = to_value(&r);
        assert_eq!(rv["sessionId"], json!(2));
        assert_eq!(rv["utteranceId"], json!(3));
        assert_eq!(rv["sourceText"], json!("s"));
        assert_eq!(rv["translatedText"], json!("t"));
        assert_eq!(rv["isFinal"], json!(true));
        assert_eq!(rv["latencyMs"], json!(90));
        assert_eq!(rv["createdAt"], json!(1_700_000_000_000i64));

        let q = HistoryQuery {
            search: Some("hello".into()),
            range: Some("custom".into()),
            from_ms: Some(1_700_000_000_000),
            to_ms: Some(1_700_000_100_000),
            finals_only: Some(true),
            limit: Some(20),
            offset: Some(40),
        };
        assert_eq!(
            to_value(&q),
            json!({
                "search": "hello",
                "range": "custom",
                "fromMs": 1_700_000_000_000i64,
                "toMs": 1_700_000_100_000i64,
                "finalsOnly": true,
                "limit": 20,
                "offset": 40
            })
        );
        let page = HistoryPage {
            items: vec![r],
            total: 1,
        };
        assert_eq!(to_value(&page)["total"], json!(1));
        let dq: HistoryQuery = serde_json::from_value(json!({})).unwrap();
        assert_eq!(dq, HistoryQuery::default());

        assert_eq!(
            to_value(&Term {
                src: "API".into(),
                dst: "接口".into()
            }),
            json!({"src":"API","dst":"接口"})
        );

        let report = DiagnosticsReport {
            items: vec![DiagnosticsItem {
                id: "vulkan".into(),
                status: "ok".into(),
                label: "Vulkan".into(),
                detail: "detected".into(),
            }],
            generated_at: 123,
        };
        let dv = to_value(&report);
        assert_eq!(dv["generatedAt"], json!(123));
        assert_eq!(dv["items"][0]["status"], json!("ok"));
    }

    #[test]
    fn app_settings_defaults_match_contract() {
        let s = AppSettings::default();
        let v = to_value(&s);
        let expect = [
            ("launchOnStartup", json!(false)),
            ("autoStartSubtitles", json!(false)),
            ("minimizeToTray", json!(true)),
            ("uiLang", json!("zh")),
            ("telemetry", json!(false)),
            ("engineType", json!("local")),
            ("localModelId", json!("hy-mt3-streamrevise-q4_k_m")),
            ("nCtx", json!(2048)),
            ("gpuLayers", json!(-1)),
            ("decodeMode", json!("greedy")),
            ("repeatPenalty", json!(1.0)),
            ("nPredict", json!(160)),
            ("cachePrompt", json!(true)),
            ("speculativeDecoding", json!(false)),
            ("inferenceBackend", json!("auto")),
            ("asrEngine", json!("tinyasr")),
            ("sourceLang", Value::Null),
            ("targetLang", json!("zh")),
            ("autoDownloadLangPacks", json!(true)),
            ("vadThreshold", json!(0.5)),
            ("silenceMs", json!(500)),
            ("maxSentenceMs", json!(12000)),
            ("cloudAsrBaseUrl", json!("")),
            ("cloudAsrModel", json!("")),
            ("cloudAsrKeyRef", json!("")),
            ("providerId", json!("")),
            ("cloudModel", json!("")),
            ("downloadRegion", json!("auto")),
            ("captureOutput", json!(true)),
            ("captureMic", json!(false)),
            ("subtitleContent", json!("bilingual")),
            ("showSource", json!(true)),
            ("keepCount", json!(200)),
            ("debounceMs", json!(200)),
            ("exportFormat", json!("off")),
            ("exportDir", json!("")),
            ("punctuationPost", json!(true)),
            ("micShowSource", json!(true)),
            ("micShowTranslation", json!(true)),
            ("theme", json!("system")),
            ("fontFamily", json!("Noto Sans CJK")),
            ("fontSize", json!(28.0)),
            ("fontWeight", json!(500)),
            ("letterSpacing", json!(0.0)),
            ("lineHeight", json!(1.35f32)),
            ("textAlign", json!("center")),
            ("textTransform", json!("none")),
            ("fullwidthNormalize", json!(false)),
            ("outlineWidth", json!(2.0)),
            ("outlineColor", json!("#000000")),
            ("shadowEnabled", json!(true)),
            ("shadowBlur", json!(4.0)),
            ("shadowOffset", json!(1.0)),
            ("bgColor", json!("#000000")),
            ("bgOpacity", json!(0.45f32)),
            ("bgRadius", json!(8.0)),
            ("overlayOpacity", json!(0.95f32)),
            ("overlayPosition", json!("bottom-center")),
            ("overlayClickThrough", json!(false)),
            ("overlayAlwaysOnTop", json!(true)),
            ("overlayShowToolbar", json!(true)),
            ("overlayMaxLines", json!(2)),
            ("overlayBlur", json!(false)),
            ("overlayIdleFade", json!(true)),
        ];
        let obj = v.as_object().unwrap();
        assert_eq!(
            obj.len(),
            expect.len(),
            "unexpected number of settings fields"
        );
        for (key, want) in expect {
            assert_eq!(obj.get(key), Some(&want), "field {key}");
        }

        // Roundtrip.
        let back: AppSettings = serde_json::from_value(v).unwrap();
        assert_eq!(back, s);

        // Partial / legacy JSON fills in defaults.
        let partial: AppSettings =
            serde_json::from_value(json!({ "targetLang": "ja", "fontSize": 32.0 })).unwrap();
        assert_eq!(partial.target_lang, "ja");
        assert_eq!(partial.font_size, 32.0);
        assert_eq!(partial.minimize_to_tray, true);
    }

    #[test]
    fn event_channel_constants() {
        assert_eq!(events::SUBTITLE, "subtitle");
        assert_eq!(events::ENGINE_STATUS, "engine_status");
        assert_eq!(events::AUDIO_LEVEL, "audio_level");
        assert_eq!(events::MODEL_PROGRESS, "model_progress");
        assert_eq!(events::PROVIDER_STATUS, "provider_status");
        assert_eq!(events::DETECTED_LANG, "detected_lang");
        assert_eq!(events::TOAST, "toast");
        assert_eq!(events::ALL.len(), 7);
        assert!(events::ALL
            .iter()
            .all(|c| c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_')));
    }
}
