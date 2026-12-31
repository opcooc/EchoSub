//! EchoSub desktop shell (Tauri v2).
//!
//! Responsibilities:
//! - register plugins (single-instance, log, dialog, fs, notification,
//!   clipboard-manager, http, deep-link; desktop-only: global-shortcut,
//!   autostart, window-state),
//! - open storage + core runtime and manage the shared [`state::AppState`],
//! - forward the core event bus to Tauri events (`subtitle`, `engine_status`,
//!   `audio_level`, `model_progress`, `provider_status`, `detected_lang`,
//!   `toast`),
//! - set up the tray icon, tray menu, global shortcuts and close-to-tray,
//! - expose every command from `docs/ipc-contract.md` §2.

pub mod bridge;
pub mod commands;
pub mod errors;
pub mod events;
pub mod icons;
pub mod models;
pub mod state;
pub mod windows;
// Desktop-only modules (depend on desktop-only crates / APIs).
#[cfg(desktop)]
pub mod hotkeys;
#[cfg(desktop)]
pub mod tray;

#[cfg(desktop)]
use std::time::Duration;

use subtitle_protocol::AppSettings;
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_log::{Target, TargetKind};

use crate::state::{AppPaths, AppState};

/// Entry point called from `main.rs` (and from the mobile entry point).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // NOTE: plugins are registered in order. single-instance must come first
    // so that a second launch transfers its arguments and exits before any
    // other plugin initializes.
    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        log::info!("second instance launched — focusing the main window");
        windows::show_main_window(app);

        // Forward `echosub://...` arguments to the running instance.
        let urls: Vec<String> = argv
            .into_iter()
            .filter(|arg| arg.starts_with("echosub://"))
            .collect();
        if !urls.is_empty() {
            events::emit(app, events::DEEP_LINK, serde_json::json!({ "urls": urls }));
        }
    }));

    let builder = builder
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("tao", log::LevelFilter::Warn)
                .level_for("wry", log::LevelFilter::Warn)
                .level_for("reqwest", log::LevelFilter::Warn)
                .level_for("hyper_util", log::LevelFilter::Warn)
                // Replace the defaults (Stdout + LogDir) so each record is
                // emitted exactly once.
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir {
                        file_name: Some("echosub".to_string()),
                    }),
                ])
                .max_file_size(5_000_000)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_deep_link::init());

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Launched at login with `--minimized`: start in the tray (handled in setup_app).
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--minimized")
                .build(),
        )
        .plugin(
            tauri_plugin_window_state::Builder::new()
                // Persist geometry only: the overlay window must stay hidden
                // on startup until `show_overlay` is called.
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        );

    let builder = builder
        .setup(|app| {
            let handle = app.handle().clone();
            setup_app(&handle)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Close-to-tray: the main window hides instead of exiting.
                // The app exits only via the tray 「退出」 item (or Cmd+Q).
                if window.label() == windows::MAIN_WINDOW {
                    #[cfg(desktop)]
                    {
                        api.prevent_close();
                        if let Err(err) = window.hide() {
                            log::warn!("failed to hide main window on close: {err}");
                        }
                    }
                    #[cfg(not(desktop))]
                    let _ = api;
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            // capture / engine
            commands::start_capture,
            commands::stop_capture,
            commands::pause,
            commands::resume,
            commands::set_target_lang,
            commands::set_source_lang,
            commands::get_detected_lang,
            commands::ensure_lang_pack,
            commands::load_model,
            commands::unload_model,
            // models
            commands::list_models,
            commands::activate_model,
            commands::import_model,
            commands::download_model,
            commands::pause_download,
            commands::delete_model,
            // providers
            commands::get_providers,
            commands::save_provider,
            commands::test_connection,
            // metrics / export / settings
            commands::get_metrics,
            commands::export_subtitles,
            commands::get_settings,
            commands::save_settings,
            // overlay window
            commands::show_overlay,
            commands::hide_overlay,
            commands::set_click_through,
            commands::set_overlay_bounds,
            // history
            commands::get_history,
            commands::delete_history_record,
            commands::clear_history,
            // glossary / languages / diagnostics / info
            commands::get_terms,
            commands::save_terms,
            commands::get_languages,
            commands::get_diagnostics,
            commands::get_app_info,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        log::error!("EchoSub failed to start: {err}");
        eprintln!("EchoSub failed to start: {err}");
        std::process::exit(1);
    }
}

/// Resolve the app directories from Tauri's path resolver.
fn resolve_paths(app: &AppHandle) -> Result<AppPaths, Box<dyn std::error::Error>> {
    let resolver = app.path();
    let app_data = resolver.app_data_dir()?.to_path_buf();
    let app_local = resolver.app_local_data_dir()?.to_path_buf();
    let db = app_data.join("data").join("app.db");
    let models = app_local.join("models");
    let exports = app_data.join("exports");
    let logs = app_local.join("logs");
    let resources = resolver
        .resource_dir()
        .unwrap_or_else(|_| app_local.clone());
    Ok(AppPaths {
        app_data,
        app_local,
        db,
        models,
        exports,
        logs,
        resources,
    })
}

/// Everything that needs the running Tauri app: paths, storage, core runtime,
/// event forwarding, tray, shortcuts, deep links.
fn setup_app(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Directories -----------------------------------------------------
    let paths = resolve_paths(app)?;
    let mut dirs: Vec<&std::path::Path> = vec![
        &paths.app_data,
        &paths.app_local,
        &paths.models,
        &paths.exports,
        &paths.logs,
    ];
    if let Some(parent) = paths.db.parent() {
        dirs.push(parent);
    }
    for dir in dirs {
        if let Err(err) = std::fs::create_dir_all(dir) {
            log::error!("failed to create directory {}: {err}", dir.display());
        }
    }

    // 2. Storage ---------------------------------------------------------
    let storage = bridge::StorageHandle::open(&paths.db)?;
    let settings = match storage.get_settings() {
        Ok(s) => s,
        Err(err) => {
            log::warn!("failed to read settings ({err}); falling back to defaults");
            AppSettings::default()
        }
    };

    // 3. Core runtime ----------------------------------------------------
    let core = bridge::CoreHandle::new(&settings)?;

    // 4. Shared state ----------------------------------------------------
    let state = AppState::new(paths, storage, core, settings.clone(), state::now_ms());
    app.manage(state);

    // All models are remote-only; reset any stale/legacy placeholder rows from
    // older builds and mark interrupted downloads as paused.
    if let Err(err) = models::reconcile_stored_models(app.state::<AppState>().inner()) {
        log::warn!("model reconciliation failed: {err}");
    }

    // 5. Forward the core event bus to Tauri events ----------------------
    let receiver = app.state::<AppState>().core.subscribe();
    let forward_app = app.clone();
    tauri::async_runtime::spawn(async move {
        bridge::forward_core_events(forward_app, receiver).await;
    });

    // 6. Tray + global shortcuts + deep links (desktop) ------------------
    #[cfg(desktop)]
    {
        if let Err(err) = tray::setup_tray(app) {
            log::error!("failed to create the tray icon: {err}");
        }

        let hotkey_errors = hotkeys::register(app);
        app.state::<AppState>().set_hotkey_errors(hotkey_errors.clone());
        if !hotkey_errors.is_empty() {
            // The webview may not have subscribed to `toast` yet during setup.
            let toast_app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                hotkeys::report_registration_errors(&toast_app, &hotkey_errors);
            });
        }

        use tauri_plugin_deep_link::DeepLinkExt;
        if let Err(err) = app.deep_link().register_all() {
            log::warn!("deep link scheme registration failed: {err}");
        }
        let deep_link_app = app.clone();
        let _ = app.deep_link().on_open_url(move |event| {
            let urls: Vec<String> = event.urls().iter().map(|u| u.to_string()).collect();
            log::info!("deep link received: {urls:?}");
            events::emit(&deep_link_app, events::DEEP_LINK, serde_json::json!({ "urls": urls }));
            windows::show_main_window(&deep_link_app);
        });
        // Cold start via a deep link (URL passed on the command line).
        if let Ok(Some(urls)) = app.deep_link().get_current() {
            let urls: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
            if !urls.is_empty() {
                log::info!("started via deep link: {urls:?}");
                let start_app = app.clone();
                tauri::async_runtime::spawn(async move {
                    // Give the webview a moment to attach its listeners.
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    events::emit(&start_app, events::DEEP_LINK, serde_json::json!({ "urls": urls }));
                });
            }
        }
    }

    // Launched at login (autostart `--minimized`): stay in the tray.
    if std::env::args().any(|a| a == "--minimized") {
        if let Some(main) = app.get_webview_window(windows::MAIN_WINDOW) {
            let _ = main.hide();
        }
    }

    // 7. Apply startup settings (theme, overlay flags, autostart sync) ---
    apply_startup_settings(app);

    // 8. Optional auto-start subtitles -----------------------------------
    if settings.auto_start_subtitles {
        let start_app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            let state = start_app.state::<AppState>();
            let cfg = commands::capture_config_from_settings(&state.settings_snapshot());
            if cfg.output_enabled || cfg.mic_enabled {
                if let Err(err) = state.core.start(&cfg).await {
                    log::warn!("auto-start subtitles failed: {err}");
                }
            }
        });
    }

    log::info!("EchoSub shell initialized");
    Ok(())
}

/// Apply persisted settings that affect native windows / OS state at startup.
fn apply_startup_settings(app: &AppHandle) {
    let settings = app.state::<AppState>().settings_snapshot();

    let theme = match settings.theme.as_str() {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    };
    for label in [windows::MAIN_WINDOW, windows::OVERLAY_WINDOW] {
        if let Some(win) = app.get_webview_window(label) {
            if let Err(err) = win.set_theme(theme) {
                log::warn!("failed to apply theme to {label}: {err}");
            }
        }
    }

    windows::apply_overlay_settings(app, &settings);

    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        match manager.is_enabled() {
            Ok(current) if current != settings.launch_on_startup => {
                let result = if settings.launch_on_startup {
                    manager.enable()
                } else {
                    manager.disable()
                };
                if let Err(err) = result {
                    log::warn!("failed to sync autostart state: {err}");
                }
            }
            Ok(_) => {}
            Err(err) => log::warn!("failed to read autostart state: {err}"),
        }
    }
}
