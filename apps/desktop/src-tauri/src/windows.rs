//! Window helpers shared by commands, the tray menu and global shortcuts.
//!
//! Two windows are declared in `tauri.conf.json`: `main` (settings / live /
//! history UI) and `overlay` (transparent, frameless, always-on-top subtitle
//! bar). Everything here is desktop-oriented; on mobile the overlay is a
//! separate native view and these helpers are no-ops.

use subtitle_protocol::AppSettings;
use tauri::{AppHandle, Manager, Runtime};

use crate::errors::{not_found, ApiResult, ResultExt};

pub const MAIN_WINDOW: &str = "main";
pub const OVERLAY_WINDOW: &str = "overlay";

/// Show, unminimize and focus the main window (tray left-click, second
/// instance launch, Ctrl/Cmd+, shortcut, ...).
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    } else {
        log::warn!("main window is not available");
    }
}

/// Focus the main window and ask the frontend to navigate to `page`
/// (`live` | `history` | `settings`) via the `navigate` event.
pub fn focus_main_and_navigate<R: Runtime>(app: &AppHandle<R>, page: &str) {
    show_main_window(app);
    crate::events::navigate(app, page, None);
}

/// Whether the overlay window is currently visible.
pub fn overlay_visible<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(OVERLAY_WINDOW)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn overlay_window<R: Runtime>(app: &AppHandle<R>) -> ApiResult<tauri::WebviewWindow<R>> {
    app.get_webview_window(OVERLAY_WINDOW)
        .ok_or_else(|| not_found("overlay window is not configured"))
}

/// Show the overlay window. It is created with `focus: false`, so showing it
/// does not steal keyboard focus from the meeting application.
pub fn show_overlay<R: Runtime>(app: &AppHandle<R>) -> ApiResult<()> {
    let win = overlay_window(app)?;
    win.show().io_ctx("show overlay window")?;
    Ok(())
}

/// Hide the overlay window.
pub fn hide_overlay<R: Runtime>(app: &AppHandle<R>) -> ApiResult<()> {
    let win = overlay_window(app)?;
    win.hide().io_ctx("hide overlay window")?;
    Ok(())
}

/// Toggle overlay visibility (tray menu / global shortcut).
pub fn toggle_overlay<R: Runtime>(app: &AppHandle<R>) {
    let res = if overlay_visible(app) {
        hide_overlay(app)
    } else {
        show_overlay(app)
    };
    if let Err(err) = res {
        log::warn!("toggle overlay failed: {err}");
    }
}

/// Enable/disable mouse click-through on the overlay (`set_ignore_cursor_events`).
pub fn set_click_through<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> ApiResult<()> {
    let win = overlay_window(app)?;
    win.set_ignore_cursor_events(enabled)
        .io_ctx("set overlay click-through")?;
    Ok(())
}

/// Apply the overlay-related settings (always-on-top, click-through) to the
/// live overlay window. Errors are logged, never fatal.
pub fn apply_overlay_settings<R: Runtime>(app: &AppHandle<R>, settings: &AppSettings) {
    let Some(win) = app.get_webview_window(OVERLAY_WINDOW) else {
        return;
    };
    if let Err(err) = win.set_always_on_top(settings.overlay_always_on_top) {
        log::warn!("apply overlay always-on-top failed: {err}");
    }
    if let Err(err) = win.set_ignore_cursor_events(settings.overlay_click_through) {
        log::warn!("apply overlay click-through failed: {err}");
    }
}

/// Move (and optionally resize) the overlay window. Coordinates are logical
/// pixels; Tauri converts them using the target monitor's scale factor.
pub fn set_overlay_bounds<R: Runtime>(
    app: &AppHandle<R>,
    x: f64,
    y: f64,
    width: Option<f64>,
    height: Option<f64>,
) -> ApiResult<()> {
    use tauri::{LogicalPosition, LogicalSize};

    let win = overlay_window(app)?;
    win.set_position(LogicalPosition::new(x, y))
        .io_ctx("position overlay window")?;
    if let (Some(w), Some(h)) = (width, height) {
        // Keep a sane minimum so the bar never collapses to nothing.
        let w = w.max(200.0);
        let h = h.max(60.0);
        win.set_size(LogicalSize::new(w, h))
            .io_ctx("resize overlay window")?;
    }
    Ok(())
}
