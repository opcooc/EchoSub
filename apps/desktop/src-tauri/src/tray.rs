//! System tray icon + menu (desktop only).
//!
//! Menu items (design doc §5 / §14.8):
//! - 开始 / 停止字幕  -> toggles capture through the core runtime
//! - 显示 / 隐藏悬浮窗 -> toggles the overlay window (or unlocks click-through)
//! - 解锁悬浮窗 -> turns off overlay click-through so its toolbar is clickable again
//! - 暂停 / 继续      -> pauses/resumes the pipeline
//! - 设置            -> shows the main window and navigates to settings
//! - 退出            -> exits the app (closing the main window only hides it)
//!
//! Left click on the tray icon shows + focuses the main window. Every menu
//! action also emits a `tray_action` event so the frontend can react (e.g.
//! show a toast or switch pages).

use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use crate::events;
use crate::windows;

pub const TRAY_ID: &str = "echosub-tray";

pub const MENU_TOGGLE_CAPTURE: &str = "tray-toggle-capture";
pub const MENU_TOGGLE_OVERLAY: &str = "tray-toggle-overlay";
pub const MENU_UNLOCK_OVERLAY: &str = "tray-unlock-overlay";
pub const MENU_TOGGLE_PAUSE: &str = "tray-toggle-pause";
pub const MENU_SETTINGS: &str = "tray-settings";
pub const MENU_QUIT: &str = "tray-quit";

/// Build the tray icon and attach its menu. Fails soft: if this returns an
/// error the app still runs (logged by the caller), it just has no tray icon.
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let toggle_capture = MenuItemBuilder::with_id(MENU_TOGGLE_CAPTURE, "开始 / 停止字幕").build(app)?;
    let toggle_overlay = MenuItemBuilder::with_id(MENU_TOGGLE_OVERLAY, "显示 / 隐藏悬浮窗").build(app)?;
    let unlock_overlay = MenuItemBuilder::with_id(MENU_UNLOCK_OVERLAY, "解锁悬浮窗（关闭点击穿透）").build(app)?;
    let toggle_pause = MenuItemBuilder::with_id(MENU_TOGGLE_PAUSE, "暂停 / 继续").build(app)?;
    let settings = MenuItemBuilder::with_id(MENU_SETTINGS, "设置").build(app)?;
    let quit = MenuItemBuilder::with_id(MENU_QUIT, "退出").build(app)?;
    let separator = PredefinedMenuItem::separator(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[
            &toggle_capture,
            &toggle_overlay,
            &unlock_overlay,
            &toggle_pause,
            &separator,
            &settings,
            &quit,
        ])
        .build()?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("EchoSub")
        // Right click opens the menu; left click shows the main window.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                windows::show_main_window(tray.app_handle());
            }
        });

    // Prefer the embedded 32x32 PNG; fall back to the app icon bundled in the
    // binary by tauri-codegen.
    if let Some(icon) = crate::icons::tray_icon() {
        builder = builder.icon(icon);
    } else if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    #[cfg(target_os = "macos")]
    {
        // Full-colour icon; the default window icon reads better than a
        // template silhouette on the macOS menu bar.
        builder = builder.icon_as_template(false);
    }

    builder.build(app)?;
    log::info!("tray icon created");
    Ok(())
}

/// Handle a tray menu item click.
pub fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        MENU_TOGGLE_CAPTURE => dispatch_action(app, "toggle-capture"),
        MENU_TOGGLE_OVERLAY => dispatch_action(app, "toggle-overlay"),
        MENU_UNLOCK_OVERLAY => dispatch_action(app, "unlock-overlay"),
        MENU_TOGGLE_PAUSE => dispatch_action(app, "toggle-pause"),
        MENU_SETTINGS => dispatch_action(app, "settings"),
        MENU_QUIT => {
            log::info!("tray: quit requested");
            app.exit(0);
        }
        other => log::debug!("tray: ignoring unknown menu id `{other}`"),
    }
}

/// Turn off overlay click-through if it is currently enabled.
/// Returns `true` when click-through was on and has just been cleared.
///
/// While click-through is active the overlay window ignores all cursor events, so
/// its toolbar buttons (pin / resize / settings / close) cannot be clicked at all.
/// This is the escape hatch used by the tray menu and `Ctrl/Cmd+Shift+L`.
pub fn unlock_overlay_click_through<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return false;
    };
    let was_click_through = state.settings_snapshot().overlay_click_through;
    if !was_click_through {
        return false;
    }
    match state.update_settings(|s| s.overlay_click_through = false) {
        Ok(updated) => events::settings_changed(app, &updated),
        Err(err) => log::warn!("persist click-through unlock failed: {err}"),
    }
    if let Err(err) = windows::set_click_through(app, false) {
        log::warn!("clear overlay click-through failed: {err}");
    }
    true
}

/// Shared action dispatcher used by both tray menu items and global shortcuts.
/// Actions:
/// - `"toggle-capture"`: start capture with current settings, or stop if running
/// - `"toggle-pause"`: pause if running, resume if paused
/// - `"toggle-overlay"`: show/hide the overlay window (unlocks click-through first if needed)
/// - `"unlock-overlay"`: disable click-through and make sure the overlay is visible
/// - `"settings"`: show + focus the main window and navigate to settings
pub fn dispatch_action<R: Runtime>(app: &AppHandle<R>, action: &str) {
    match action {
        "toggle-overlay" => {
            if unlock_overlay_click_through(app) {
                if let Err(err) = windows::show_overlay(app) {
                    log::warn!("show overlay after unlock failed: {err}");
                }
                events::toast_msg(
                    app,
                    "info",
                    "已关闭点击穿透",
                    Some("悬浮窗按钮已恢复，可继续操作".into()),
                );
            } else {
                windows::toggle_overlay(app);
            }
            events::tray_action(app, "toggle-overlay");
        }
        "unlock-overlay" => {
            let unlocked = unlock_overlay_click_through(app);
            if let Err(err) = windows::show_overlay(app) {
                log::warn!("show overlay on unlock failed: {err}");
            }
            if unlocked {
                events::toast_msg(
                    app,
                    "info",
                    "已关闭点击穿透",
                    Some("悬浮窗按钮已恢复，可继续操作".into()),
                );
            }
            events::tray_action(app, "unlock-overlay");
        }
        "toggle-capture" => {
            events::tray_action(app, "toggle-capture");
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::commands::toggle_capture_action(&app).await;
            });
        }
        "toggle-pause" => {
            events::tray_action(app, "toggle-pause");
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::commands::toggle_pause_action(&app).await;
            });
        }
        "settings" => {
            windows::focus_main_and_navigate(app, "settings");
            events::tray_action(app, "settings");
        }
        other => log::warn!("unknown tray action `{other}`"),
    }
}
