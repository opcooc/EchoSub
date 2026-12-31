//! Global keyboard shortcuts (desktop only).
//!
//! Registered at startup with `tauri-plugin-global-shortcut`:
//! - `Ctrl/Cmd+Shift+L` — show/hide overlay
//! - `Ctrl/Cmd+Shift+T` — start/stop subtitles
//! - `Ctrl/Cmd+Shift+P` — pause/resume
//! - `Ctrl/Cmd+,`       — open settings (show main window + navigate)
//!
//! Per the design doc, a shortcut that cannot be registered (usually because
//! another app already owns it) must never crash the app: the failure is
//! returned to the caller, which surfaces it as a `toast` event.
//!
//! Page switching (`Ctrl/Cmd+1/2/3`) is intentionally left to the frontend as
//! a regular in-window key handler.

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::tray;

/// `(accelerator, tray action)` pairs registered at startup.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("CommandOrControl+Shift+L", "toggle-overlay"),
    ("CommandOrControl+Shift+T", "toggle-capture"),
    ("CommandOrControl+Shift+P", "toggle-pause"),
    ("CommandOrControl+Comma", "settings"),
];

/// Register all global shortcuts.
///
/// Returns a list of `"<accelerator>: <error>"` strings for every shortcut
/// that could not be registered. Never panics and never fails hard.
pub fn register<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let global_shortcut = app.global_shortcut();
    let mut errors = Vec::new();

    for (accelerator, action) in SHORTCUTS {
        let shortcut: Shortcut = match accelerator.parse() {
            Ok(s) => s,
            Err(err) => {
                errors.push(format!("{accelerator}: {err}"));
                continue;
            }
        };
        let action = (*action).to_string();
        let result = global_shortcut.on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                tray::dispatch_action(app, &action);
            }
        });
        match result {
            Ok(()) => log::info!("global shortcut registered: {accelerator}"),
            Err(err) => {
                log::warn!("global shortcut `{accelerator}` registration failed: {err}");
                errors.push(format!("{accelerator}: {err}"));
            }
        }
    }

    errors
}

/// Emit one `toast` event per registration failure. Called after the webview
/// has had time to attach its listeners (failures during setup would otherwise
/// be emitted before the frontend subscribes).
pub fn report_registration_errors<R: Runtime>(app: &AppHandle<R>, errors: &[String]) {
    if errors.is_empty() {
        return;
    }
    crate::events::toast_msg(
        app,
        "warning",
        "全局快捷键注册失败",
        Some(format!(
            "以下快捷键可能已被其他程序占用：{}",
            errors.join("；")
        )),
    );
}
