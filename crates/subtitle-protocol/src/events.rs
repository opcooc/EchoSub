//! Event channel names (snake_case) shared between the Rust core, the Tauri
//! shell and the React frontend. Mirrors `docs/ipc-contract.md` §1.

/// Payload: [`crate::Subtitle`]
pub const SUBTITLE: &str = "subtitle";
/// Payload: [`crate::EngineStatus`]
pub const ENGINE_STATUS: &str = "engine_status";
/// Payload: [`crate::AudioLevelEvent`]
pub const AUDIO_LEVEL: &str = "audio_level";
/// Payload: [`crate::ModelProgressEvent`]
pub const MODEL_PROGRESS: &str = "model_progress";
/// Payload: [`crate::ProviderStatusEvent`]
pub const PROVIDER_STATUS: &str = "provider_status";
/// Payload: [`crate::DetectedLang`]
pub const DETECTED_LANG: &str = "detected_lang";
/// Payload: [`crate::ToastEvent`]
pub const TOAST: &str = "toast";

/// All event channel names, in the order they appear in the IPC contract.
pub const ALL: [&str; 7] = [
    SUBTITLE,
    ENGINE_STATUS,
    AUDIO_LEVEL,
    MODEL_PROGRESS,
    PROVIDER_STATUS,
    DETECTED_LANG,
    TOAST,
];
