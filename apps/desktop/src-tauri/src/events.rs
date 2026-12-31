//! Rust -> frontend event helpers.
//!
//! Channel names come from `subtitle_protocol::events` (`subtitle`,
//! `engine_status`, `audio_level`, `model_progress`, `provider_status`,
//! `detected_lang`, `toast`). The Tauri shell additionally emits a few
//! shell-only channels used by the tray / global shortcuts / deep links:
//! - `navigate`         payload `{ "page": "live" | "history" | "settings", "tab"?: string }`
//!   (same channel the overlay toolbar emits via `WebviewWindow.emit("navigate", ...)`)
//! - `tray_action`      payload `{ "action": "toggle-capture" | "toggle-pause" | "toggle-overlay" | "settings" | "navigate", "page"?: "live" | "history" | "settings" }`
//! - `settings_changed` payload `AppSettings` (after `save_settings`)
//! - `deep_link`        payload `{ "urls": string[] }`
//!
//! The frontend can ignore the shell-only channels safely; the tray/shortcut
//! handlers already perform the corresponding side effects in Rust.

use serde::Serialize;
use subtitle_protocol::events as ch;
use subtitle_protocol::{
    AudioLevelEvent, DetectedLang, EngineStatus, ModelProgressEvent, ProviderStatusEvent,
    Subtitle, ToastEvent,
};
use tauri::{AppHandle, Emitter, Runtime};

/// Shell-only channel consumed by the main window: `{ "page"?, "tab"? }`.
pub const NAVIGATE: &str = "navigate";
/// Shell-only channel: tray / global shortcut / menu actions.
pub const TRAY_ACTION: &str = "tray_action";
/// Shell-only channel: deep link URLs received while running.
pub const DEEP_LINK: &str = "deep_link";
/// Shell-only channel: the full `AppSettings` after `save_settings` succeeded
/// (lets the overlay window react to appearance changes without polling).
pub const SETTINGS_CHANGED: &str = "settings_changed";

/// Low-level emit: logs on failure instead of propagating.
pub fn emit<R: Runtime, T: Serialize + Clone>(app: &AppHandle<R>, channel: &str, payload: T) {
    if let Err(err) = app.emit(channel, payload) {
        log::warn!("failed to emit `{channel}` event: {err}");
    }
}

pub fn subtitle<R: Runtime>(app: &AppHandle<R>, ev: &Subtitle) {
    emit(app, ch::SUBTITLE, ev.clone());
}

pub fn engine_status<R: Runtime>(app: &AppHandle<R>, ev: &EngineStatus) {
    emit(app, ch::ENGINE_STATUS, ev.clone());
}

pub fn audio_level<R: Runtime>(app: &AppHandle<R>, ev: &AudioLevelEvent) {
    emit(app, ch::AUDIO_LEVEL, ev.clone());
}

pub fn model_progress<R: Runtime>(app: &AppHandle<R>, ev: &ModelProgressEvent) {
    emit(app, ch::MODEL_PROGRESS, ev.clone());
}

pub fn provider_status<R: Runtime>(app: &AppHandle<R>, ev: &ProviderStatusEvent) {
    emit(app, ch::PROVIDER_STATUS, ev.clone());
}

pub fn detected_lang<R: Runtime>(app: &AppHandle<R>, ev: &DetectedLang) {
    emit(app, ch::DETECTED_LANG, ev.clone());
}

pub fn toast<R: Runtime>(app: &AppHandle<R>, ev: &ToastEvent) {
    emit(app, ch::TOAST, ev.clone());

    // Key events (model load failures, permission denials, pipeline errors…)
    // are also surfaced as native system notifications (design doc §5).
    if matches!(ev.level.as_str(), "warning" | "error") {
        use tauri_plugin_notification::NotificationExt;
        let mut builder = app.notification().builder().title(&ev.title);
        if let Some(message) = ev.message.as_deref().filter(|m| !m.is_empty()) {
            builder = builder.body(message);
        }
        if let Err(err) = builder.show() {
            log::warn!("failed to show system notification: {err}");
        }
    }
}

/// Convenience: build and emit a [`ToastEvent`].
/// `level` is one of `"success" | "info" | "warning" | "error"`.
pub fn toast_msg<R: Runtime>(
    app: &AppHandle<R>,
    level: &str,
    title: impl Into<String>,
    message: Option<String>,
) {
    toast(
        app,
        &ToastEvent {
            level: level.to_string(),
            title: title.into(),
            message,
        },
    );
}

/// Notify the frontend that a tray menu item or global shortcut triggered an
/// action. Payload: `{ "action": action }`.
pub fn tray_action<R: Runtime>(app: &AppHandle<R>, action: &str) {
    emit(app, TRAY_ACTION, serde_json::json!({ "action": action }));
}

/// Ask the main window to navigate to `page` (`live` | `history` | `settings`),
/// optionally selecting a settings tab. Payload shape matches what the overlay
/// toolbar emits: `{ "page": ..., "tab"?: ... }`.
pub fn navigate<R: Runtime>(app: &AppHandle<R>, page: &str, tab: Option<&str>) {
    let mut payload = serde_json::Map::new();
    payload.insert(
        "page".to_string(),
        serde_json::Value::String(page.to_string()),
    );
    if let Some(tab) = tab {
        payload.insert(
            "tab".to_string(),
            serde_json::Value::String(tab.to_string()),
        );
    }
    emit(app, NAVIGATE, serde_json::Value::Object(payload));
}

/// Broadcast the newly saved settings (payload: `AppSettings`).
pub fn settings_changed<R: Runtime>(app: &AppHandle<R>, settings: &subtitle_protocol::AppSettings) {
    emit(app, SETTINGS_CHANGED, settings.clone());
}
