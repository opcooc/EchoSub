//! Tauri commands — the complete `docs/ipc-contract.md` §2 surface.
//!
//! Every command returns `Result<T, ApiError>`; JS argument names are the
//! camelCase forms of the Rust parameter names (Tauri's default renaming):
//! `apiKey`, `cfg`, `query`, `enabled`, `width`, `height`, `kind`, `lang`, ...
//!
//! All access to the core crates goes through [`crate::bridge`]; this module
//! only orchestrates storage, the core runtime, the keyring, filesystem and
//! window operations.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};

use subtitle_protocol::{
    ApiError, AppSettings, CaptureConfig, DetectedLang, DiagnosticsItem, DiagnosticsReport,
    EngineState, HistoryPage, HistoryQuery, LanguageOption, MetricsSnapshot, ModelInfo,
    ModelProgressEvent, ProviderConfig, ProviderStatusEvent, ProviderTestResult, Term,
};

use crate::errors::{self, invalid, not_found, ApiResult};
use crate::events;
use crate::state::{now_ms, AppState};
use crate::windows;

// ---------------------------------------------------------------------------
// Small shared types
// ---------------------------------------------------------------------------

/// Result of `get_app_info`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub build: String,
    pub identifier: String,
}

const KEYRING_SERVICE: &str = "com.echosub.app";
const GIB: u64 = 1024 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Model manifest / remote downloader (see crate::models)
// ---------------------------------------------------------------------------

/// All models are remote-only; effective_models merges models/models.json with
/// the state persisted in SQLite (nothing is pre-bundled or pre-downloaded).
pub fn effective_models(state: &AppState) -> ApiResult<Vec<ModelInfo>> {
    crate::models::effective_models(state)
}

fn find_effective_model(state: &AppState, id: &str) -> ApiResult<ModelInfo> {
    crate::models::find_effective_model(state, id)
}

/// `AppSettings` -> `CaptureConfig` (used when the tray / shortcut starts capture).
pub(crate) fn capture_config_from_settings(s: &AppSettings) -> CaptureConfig {
    CaptureConfig {
        output_enabled: s.capture_output,
        output_device: None,
        output_app: None,
        mic_enabled: s.capture_mic,
        mic_device: None,
        mic_lang: None,
        mic_target_lang: Some(s.target_lang.clone()),
        show_mic_source: s.mic_show_source,
        show_mic_translation: s.mic_show_translation,
    }
}

// ---------------------------------------------------------------------------
// Keyring helpers (API keys never touch SQLite)
// ---------------------------------------------------------------------------

fn keyring_entry(key_ref: &str) -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(KEYRING_SERVICE, key_ref)
}

fn keyring_store(key_ref: &str, secret: &str) -> ApiResult<()> {
    if key_ref.trim().is_empty() {
        return Err(errors::permission("key_ref 不能为空"));
    }
    let entry = keyring_entry(key_ref).map_err(|e| {
        ApiError::Permission(format!("系统钥匙串不可用，无法保存 API Key：{e}"))
    })?;
    entry.set_password(secret).map_err(|e| {
        ApiError::Permission(format!("无法写入系统钥匙串（{key_ref}）：{e}"))
    })
}

fn keyring_get(key_ref: &str) -> Option<String> {
    if key_ref.trim().is_empty() {
        return None;
    }
    keyring_entry(key_ref)
        .ok()
        .and_then(|entry| entry.get_password().ok())
}

fn keyring_has(key_ref: &str) -> bool {
    keyring_get(key_ref).is_some()
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> ApiResult<AppSettings> {
    Ok(state.settings_snapshot())
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    cfg: AppSettings,
) -> ApiResult<()> {
    validate_settings(&cfg)?;
    let old = state.settings_snapshot();
    state.storage.save_settings(&cfg)?;
    state.set_settings_cache(cfg.clone());
    apply_settings_side_effects(&app, &state, &old, &cfg).await;
    events::settings_changed(&app, &cfg);
    Ok(())
}

fn validate_settings(cfg: &AppSettings) -> ApiResult<()> {
    if !matches!(cfg.theme.as_str(), "system" | "dark" | "light") {
        return Err(invalid(format!("无效的 theme：{}", cfg.theme)));
    }
    if !matches!(cfg.engine_type.as_str(), "local" | "cloud") {
        return Err(invalid(format!("无效的 engineType：{}", cfg.engine_type)));
    }
    if !matches!(cfg.download_region.as_str(), "auto" | "cn" | "global") {
        return Err(invalid(format!(
            "无效的 downloadRegion：{}",
            cfg.download_region
        )));
    }
    if !matches!(cfg.export_format.as_str(), "off" | "txt" | "md" | "srt") {
        return Err(invalid(format!(
            "无效的 exportFormat：{}",
            cfg.export_format
        )));
    }
    if subtitle_mt::zh_name(cfg.target_lang.trim()).is_none() {
        return Err(invalid(format!("不支持的目标语言：{}", cfg.target_lang)));
    }
    Ok(())
}

/// Apply settings that have a direct effect on native windows / OS state.
async fn apply_settings_side_effects(
    app: &AppHandle,
    state: &AppState,
    old: &AppSettings,
    new: &AppSettings,
) {
    // Window theme (main + overlay).
    let theme = match new.theme.as_str() {
        "dark" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    };
    for label in [windows::MAIN_WINDOW, windows::OVERLAY_WINDOW] {
        if let Some(win) = app.get_webview_window(label) {
            if let Err(err) = win.set_theme(theme) {
                log::warn!("set_theme({label}) failed: {err}");
            }
        }
    }

    // Overlay always-on-top / click-through.
    windows::apply_overlay_settings(app, new);

    // Subtitle debounce window (clamped to 150–250 ms by the core).
    state.core.set_debounce_ms(new.debounce_ms as u64);

    // Language switches made from the settings page also reach the runtime.
    if old.target_lang != new.target_lang {
        if let Err(err) = state.core.set_target_lang(new.target_lang.trim()).await {
            log::warn!("core.set_target_lang failed: {err}");
        }
    }
    if old.source_lang != new.source_lang {
        if let Err(err) = state
            .core
            .set_source_lang(new.source_lang.as_deref())
            .await
        {
            log::warn!("core.set_source_lang failed: {err}");
        }
    }

    // Launch on startup.
    #[cfg(desktop)]
    if old.launch_on_startup != new.launch_on_startup {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        let result = if new.launch_on_startup {
            manager.enable()
        } else {
            manager.disable()
        };
        if let Err(err) = result {
            log::warn!("autostart update failed: {err}");
            events::toast_msg(
                app,
                "warning",
                "开机自启设置失败",
                Some(err.to_string()),
            );
        }
    }
    #[cfg(not(desktop))]
    let _ = (old, app);
}

// ---------------------------------------------------------------------------
// Capture / engine control
// ---------------------------------------------------------------------------

/// Locate a native runtime executable in the repository/runtime directories or
/// the app-local runtime directory.
fn resolve_runtime_tool(state: &AppState, subdir: &str, file: &str) -> Option<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("ECHOSUB_RUNTIME_DIR") {
        bases.push(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd.join("runtime"));
        if let Some(parent) = cwd.parent() {
            bases.push(parent.join("runtime"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        for _ in 0..8 {
            let Some(d) = dir else { break };
            bases.push(d.join("runtime"));
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    bases.push(state.paths.app_local.join("runtime"));
    bases.push(state.paths.resources.join("runtime"));
    for base in bases {
        let with_sub = base.join(subdir).join(file);
        if with_sub.is_file() {
            return Some(with_sub);
        }
        let flat = base.join(file);
        if flat.is_file() {
            return Some(flat);
        }
    }
    None
}

/// Build the native engine configuration for the next capture start.
fn resolve_engine_config(state: &AppState) -> subtitle_core::EngineRuntimeConfig {
    let settings = state.settings_snapshot();
    let models_dir = state.paths.models.clone();
    let mt_model_path = crate::models::find(&settings.local_model_id)
        .map(|m| crate::models::target_path(&models_dir, m))
        .filter(|p| p.is_file());
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4);
    subtitle_core::EngineRuntimeConfig {
        models_dir,
        mt_model_path,
        audio_cpp_cli: resolve_runtime_tool(state, "audiocpp", "audiocpp_cli.exe"),
        llama_server: resolve_runtime_tool(state, "llama", "llama-server.exe"),
        local_model_id: settings.local_model_id.clone(),
        threads,
    }
}

#[tauri::command]
pub async fn start_capture(
    state: State<'_, AppState>,
    cfg: CaptureConfig,
) -> ApiResult<()> {
    if !cfg.output_enabled && !cfg.mic_enabled {
        return Err(invalid("至少需要启用一个音频源（输出音频或麦克风）"));
    }
    // The installer ships without models: block capture until the required
    // remote models (MT model, TinyASR GGUF pack, TinyLID) are downloaded.
    let missing = crate::models::missing_required(&state);
    if !missing.is_empty() {
        return Err(invalid(format!(
            "请先下载必需模型（{}）后再开始使用",
            missing.join("、")
        )));
    }
    // Apply the persisted target language (topbar / settings) to the core.
    let target_lang = state.settings_snapshot().target_lang;
    if subtitle_mt::zh_name(&target_lang).is_some() {
        if let Err(err) = state.core.set_target_lang(&target_lang).await {
            log::warn!("apply targetLang failed: {err}");
        }
    }
    // Resolve native engines (TinyASR via audio.cpp, Hy-MT3 via llama-server)
    // right before start so model changes are picked up.
    state.core.set_engine_config(resolve_engine_config(&state));
    state.core.start(&cfg).await?;

    // Persist the capture choices so the tray / shortcut can restart with the
    // same configuration and the settings page stays in sync.
    if let Err(err) = state.update_settings(|s| {
        s.capture_output = cfg.output_enabled;
        s.capture_mic = cfg.mic_enabled;
        s.mic_show_source = cfg.show_mic_source;
        s.mic_show_translation = cfg.show_mic_translation;
    }) {
        log::warn!("persist capture settings failed: {err}");
    }
    Ok(())
}

#[tauri::command]
pub async fn stop_capture(state: State<'_, AppState>) -> ApiResult<()> {
    state.core.stop().await
}

#[tauri::command]
pub async fn pause(state: State<'_, AppState>) -> ApiResult<()> {
    state.core.pause().await
}

#[tauri::command]
pub async fn resume(state: State<'_, AppState>) -> ApiResult<()> {
    state.core.resume().await
}

#[tauri::command]
pub async fn set_target_lang(state: State<'_, AppState>, lang: String) -> ApiResult<()> {
    let lang = lang.trim().to_string();
    if subtitle_mt::zh_name(&lang).is_none() {
        return Err(invalid(format!("不支持的目标语言：{lang}")));
    }
    state.core.set_target_lang(&lang).await?;
    state.update_settings(|s| s.target_lang = lang)?;
    Ok(())
}

#[tauri::command]
pub async fn set_source_lang(state: State<'_, AppState>, lang: Option<String>) -> ApiResult<()> {
    let lang = lang
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && l != "auto");
    if let Some(code) = &lang {
        if subtitle_mt::zh_name(code).is_none() {
            return Err(invalid(format!("不支持的源语言：{code}")));
        }
    }
    state.core.set_source_lang(lang.as_deref()).await?;
    state.update_settings(|s| s.source_lang = lang)?;
    Ok(())
}

#[tauri::command]
pub fn get_detected_lang(state: State<'_, AppState>) -> ApiResult<Option<DetectedLang>> {
    Ok(state.detected_lang().or_else(|| state.core.last_detected_lang()))
}

#[tauri::command]
pub async fn ensure_lang_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> ApiResult<()> {
    let lang = lang.trim().to_lowercase();
    if lang.is_empty() {
        return Err(invalid("语言代码不能为空"));
    }
    // TinyASR GGUF language packs are remote-only; ids follow `tinyasr-lang-<lang>`.
    let id = format!("tinyasr-lang-{lang}");
    let entry = crate::models::find(&id)
        .ok_or_else(|| not_found(format!("当前清单没有 {lang} 的 TinyASR GGUF 语言包")))?;
    if let Some(m) = effective_models(&state)?.into_iter().find(|m| m.id == id) {
        if m.state == "downloaded" || m.state == "downloading" {
            return Ok(());
        }
    }
    events::toast_msg(
        &app,
        "info",
        "正在下载语言包",
        Some(entry.name.clone()),
    );
    crate::models::start_download(&app, &state, "langpack", &id)
}

#[tauri::command]
pub async fn load_model(state: State<'_, AppState>, path: String) -> ApiResult<()> {
    let path = path.trim().to_string();
    if path.is_empty() {
        return Err(invalid("模型路径不能为空"));
    }
    let resolved: PathBuf = if Path::new(&path).exists() {
        PathBuf::from(&path)
    } else {
        // Also accept a model id for convenience.
        let model = find_effective_model(&state, &path)?;
        match model.state.as_str() {
            "downloaded" => model
                .path
                .map(PathBuf::from)
                .ok_or_else(|| not_found(format!("模型 {path} 没有本地文件路径")))?,
            _ => return Err(invalid(format!("模型 {path} 尚未下载"))),
        }
    };
    // If the file belongs to a manifest model, verify size + SHA256 before load.
    if let Some(file_name) = resolved.file_name().and_then(|n| n.to_str()) {
        if let Some(meta) = crate::models::all().iter().find(|m| m.file_name == file_name) {
            if let Err(reason) = crate::models::verify_model_file(&state.paths.models, meta) {
                let via_id = resolved == crate::models::target_path(&state.paths.models, meta);
                if via_id {
                    return Err(invalid(format!("模型 {file_name} 文件校验失败：{reason}")));
                }
            }
        }
    }
    state.core.set_engine_config(resolve_engine_config(&state));
    state.core.load_model(&resolved).await
}

#[tauri::command]
pub async fn unload_model(state: State<'_, AppState>) -> ApiResult<()> {
    state.core.unload_model().await
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_models(state: State<'_, AppState>) -> ApiResult<Vec<ModelInfo>> {
    effective_models(&state)
}

#[tauri::command]
pub async fn activate_model(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    let model = find_effective_model(&state, &id)?;
    if model.state != "downloaded" {
        return Err(invalid(format!("模型 {id} 尚未下载，无法激活")));
    }
    if let Some(meta) = crate::models::find(&id) {
        if let Err(reason) = crate::models::verify_model_file(&state.paths.models, meta) {
            return Err(invalid(format!("模型 {id} 文件校验失败：{reason}")));
        }
    }

    if matches!(model.kind.as_str(), "mt" | "asr") {
        // Deactivate any other active model of the same kind.
        for other in effective_models(&state)? {
            if other.kind == model.kind && other.id != model.id && other.is_active {
                let mut off = other.clone();
                off.is_active = false;
                state.storage.upsert_model(&off)?;
            }
        }
    }

    let mut on = model.clone();
    on.is_active = true;
    on.speed = None;
    state.storage.upsert_model(&on)?;

    if model.kind == "mt" {
        state.update_settings(|s| s.local_model_id = model.id.clone())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn import_model(state: State<'_, AppState>, path: String) -> ApiResult<ModelInfo> {
    let src = PathBuf::from(path.trim());
    if path.trim().is_empty() {
        return Err(invalid("模型文件路径不能为空"));
    }
    let models_dir = state.paths.models.clone();
    let storage = state.storage.clone();

    let info = tauri::async_runtime::spawn_blocking(move || import_model_blocking(&src, &models_dir))
        .await
        .map_err(|e| ApiError::Io(format!("导入模型任务失败：{e}")))??;

    storage.upsert_model(&info)?;
    Ok(info)
}

fn import_model_blocking(src: &Path, models_dir: &Path) -> ApiResult<ModelInfo> {
    let meta = std::fs::metadata(src)
        .map_err(|e| ApiError::NotFound(format!("模型文件不存在：{}（{e}）", src.display())))?;
    if !meta.is_file() {
        return Err(invalid("导入路径不是文件"));
    }
    let size = meta.len();
    if size == 0 {
        return Err(invalid("模型文件为空"));
    }

    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let file_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("无法解析模型文件名"))?
        .to_string();
    let stem = src
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("imported-model");

    match ext.as_str() {
        "gguf" => {
            use std::io::Read;
            let mut f = std::fs::File::open(src)
                .map_err(|e| ApiError::Io(format!("无法读取模型文件：{e}")))?;
            let mut magic = [0u8; 4];
            f.read_exact(&mut magic)
                .map_err(|e| ApiError::Io(format!("无法读取模型文件头：{e}")))?;
            if &magic != b"GGUF" {
                return Err(invalid("不是有效的 GGUF 文件（缺少 GGUF 魔数）"));
            }
        }
        "bin" | "ggml" => {}
        _ => return Err(invalid("仅支持导入 .gguf 或 .bin 模型文件")),
    }

    // Copy into the app data models directory (skip when already there).
    let target_dir = models_dir.join("imported");
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| ApiError::Io(format!("无法创建模型目录：{e}")))?;
    let target = target_dir.join(&file_name);
    let same_file = match (std::fs::canonicalize(src), std::fs::canonicalize(&target)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same_file {
        std::fs::copy(src, &target).map_err(|e| ApiError::Io(format!("复制模型文件失败：{e}")))?;
    }

    let sha256 = sha256_file(&target).map_err(|e| ApiError::Io(format!("计算 SHA256 失败：{e}")))?;
    let lower = stem.to_lowercase();
    let kind = if lower.contains("langpack") {
        "langpack"
    } else if lower.contains("asr") || lower.contains("whisper") {
        "asr"
    } else {
        "mt"
    };

    // Sanitize the id derived from the file stem.
    let id: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let id = if id.is_empty() {
        "imported-model".to_string()
    } else {
        id
    };

    let quantization = infer_quantization(&stem);
    let info = ModelInfo {
        id,
        kind: kind.to_string(),
        name: stem.to_string(),
        size_bytes: size,
        state: "downloaded".to_string(),
        progress: 1.0,
        path: Some(target.to_string_lossy().to_string()),
        sha256: Some(sha256),
        is_active: false,
        quantization,
        description: Some("导入的本地模型".to_string()),
        speed: None,
    };
    Ok(info)
}

fn infer_quantization(name: &str) -> Option<String> {
    let upper = name.to_uppercase();
    for q in [
        "Q8_0", "Q6_K", "Q5_K_M", "Q5_0", "Q4_K_M", "Q4_K_S", "Q4_0", "Q3_K_M", "Q2_K", "IQ4_XS",
        "F16", "FP16",
    ] {
        if upper.contains(q) {
            return Some(q.to_string());
        }
    }
    None
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[tauri::command]
pub async fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    id: String,
) -> ApiResult<()> {
    let id = id.trim().to_string();
    if id.is_empty() {
        return Err(invalid("模型 id 不能为空"));
    }
    crate::models::start_download(&app, &state, kind.trim(), &id)
}

#[tauri::command]
pub async fn pause_download(app: AppHandle, state: State<'_, AppState>, id: String) -> ApiResult<()> {
    let id = id.trim().to_string();
    // Cancel the running task; it writes the paused state itself.
    let token = state.downloads().get(&id).cloned();
    if let Some(token) = token {
        token.cancel();
        return Ok(());
    }
    // No live task (e.g. state left "downloading" from a previous run).
    if let Ok(model) = find_effective_model(&state, &id) {
        if model.state == "downloading" || model.state == "verifying" {
            let mut paused = model;
            paused.state = "paused".to_string();
            paused.speed = None;
            state.storage.upsert_model(&paused)?;
            events::model_progress(
                &app,
                &ModelProgressEvent {
                    kind: paused.kind.clone(),
                    id: paused.id.clone(),
                    progress: paused.progress,
                    speed: None,
                    state: "paused".to_string(),
                    message: None,
                },
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> ApiResult<()> {
    let id = id.trim().to_string();
    if id.is_empty() {
        return Err(invalid("模型 id 不能为空"));
    }
    let model = find_effective_model(&state, &id)?;

    // Cancel an in-flight download and untrack it so the task exits silently.
    if let Some(token) = state.downloads().remove(&id) {
        token.cancel();
    }

    // Clean up the downloaded payload + any resumable .part file.
    if let Some(m) = crate::models::find(&id) {
        let target = crate::models::target_path(&state.paths.models, m);
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(crate::models::part_path(&target));
    }
    if let Some(path) = model.path.as_deref() {
        let p = Path::new(path);
        if p.starts_with(&state.paths.models) {
            let _ = std::fs::remove_file(p);
        }
    }

    if crate::models::find(&id).is_some() {
        // Tombstone so the manifest default does not reappear as downloaded.
        let mut tomb = model.clone();
        tomb.state = "not_downloaded".to_string();
        tomb.progress = 0.0;
        tomb.path = None;
        tomb.sha256 = None;
        tomb.is_active = false;
        tomb.speed = None;
        state.storage.upsert_model(&tomb)?;
    } else {
        state.storage.delete_model(&id)?;
    }

    events::toast_msg(&app, "success", "模型已删除", Some(model.name));
    Ok(())
}

// ---------------------------------------------------------------------------
// Cloud providers
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_providers(state: State<'_, AppState>) -> ApiResult<Vec<ProviderConfig>> {
    let mut providers = state.storage.list_providers()?;
    for p in providers.iter_mut() {
        p.has_key = keyring_has(&p.key_ref);
    }
    Ok(providers)
}

#[tauri::command]
pub fn save_provider(
    state: State<'_, AppState>,
    cfg: ProviderConfig,
    api_key: Option<String>,
) -> ApiResult<()> {
    let mut cfg = cfg;
    let id = cfg.id.trim().to_string();
    if id.is_empty() {
        return Err(invalid("provider id 不能为空"));
    }
    cfg.id = id;
    let base = cfg.base_url.trim().trim_end_matches('/').to_string();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err(invalid("Base URL 必须以 http:// 或 https:// 开头"));
    }
    cfg.base_url = base;
    if cfg.name.trim().is_empty() {
        cfg.name = cfg.id.clone();
    }
    if cfg.key_ref.trim().is_empty() {
        cfg.key_ref = format!("provider.{}", cfg.id);
    }
    cfg.key_ref = cfg.key_ref.trim().to_string();

    // Store the API key in the OS keychain (never in SQLite).
    if let Some(key) = api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        keyring_store(&cfg.key_ref, key)?;
    }
    cfg.has_key = keyring_has(&cfg.key_ref);

    if cfg.is_active {
        let mut others = state.storage.list_providers()?;
        for other in others.iter_mut() {
            if other.id != cfg.id && other.is_active {
                other.is_active = false;
                state.storage.save_provider(other)?;
            }
        }
    }
    state.storage.save_provider(&cfg)?;
    Ok(())
}

#[tauri::command]
pub async fn test_connection(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: String,
) -> ApiResult<ProviderTestResult> {
    let provider_id = provider.trim().to_string();
    let emit_status = |state_name: &str, rtt_ms: Option<u64>, message: Option<String>| {
        events::provider_status(
            &app,
            &ProviderStatusEvent {
                provider: provider_id.clone(),
                state: state_name.to_string(),
                rtt_ms,
                message,
            },
        );
    };

    let mut cfg = match state
        .storage
        .list_providers()?
        .into_iter()
        .find(|p| p.id == provider_id)
    {
        Some(c) => c,
        None => {
            let message = format!("未找到提供商配置：{provider_id}");
            emit_status("error", None, Some(message.clone()));
            return Ok(ProviderTestResult {
                ok: false,
                rtt_ms: None,
                message: Some(message),
            });
        }
    };

    emit_status("testing", None, None);

    if cfg.base_url.trim().is_empty() {
        let message = "Base URL 为空".to_string();
        emit_status("error", None, Some(message.clone()));
        return Ok(ProviderTestResult {
            ok: false,
            rtt_ms: None,
            message: Some(message),
        });
    }
    let api_key = keyring_get(&cfg.key_ref);
    if api_key.is_none() {
        let message = "尚未配置 API Key".to_string();
        emit_status("error", None, Some(message.clone()));
        return Ok(ProviderTestResult {
            ok: false,
            rtt_ms: None,
            message: Some(message),
        });
    }

    let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent(format!("EchoSub/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            let message = format!("无法创建 HTTP 客户端：{err}");
            emit_status("error", None, Some(message.clone()));
            return Ok(ProviderTestResult {
                ok: false,
                rtt_ms: None,
                message: Some(message),
            });
        }
    };

    let started = Instant::now();
    let request = client
        .get(&url)
        .bearer_auth(api_key.unwrap_or_default())
        .header(reqwest::header::ACCEPT, "application/json")
        .send();
    let response = match tokio::time::timeout(Duration::from_secs(5), request).await {
        Err(_) => {
            let message = "请求超时（5 秒）".to_string();
            emit_status("error", None, Some(message.clone()));
            return Ok(ProviderTestResult {
                ok: false,
                rtt_ms: None,
                message: Some(message),
            });
        }
        Ok(Err(err)) => {
            let message = format!("连接失败：{err}");
            emit_status("error", None, Some(message.clone()));
            return Ok(ProviderTestResult {
                ok: false,
                rtt_ms: None,
                message: Some(message),
            });
        }
        Ok(Ok(resp)) => resp,
    };
    let rtt_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let status = response.status();

    if !status.is_success() {
        let message = format!("HTTP {}", status.as_u16());
        emit_status("error", Some(rtt_ms), Some(message.clone()));
        return Ok(ProviderTestResult {
            ok: false,
            rtt_ms: Some(rtt_ms),
            message: Some(message),
        });
    }

    // Cache the /models list when the response is OpenAI-compatible.
    if let Ok(body) = response.json::<serde_json::Value>().await {
        if let Some(models) = parse_model_ids(&body) {
            if !models.is_empty() {
                cfg.models = Some(models);
                cfg.has_key = true;
                if let Err(err) = state.storage.save_provider(&cfg) {
                    log::warn!("cache provider models failed: {err}");
                }
            }
        }
    }

    let message = format!("连接成功（HTTP {}，{rtt_ms} ms）", status.as_u16());
    emit_status("ok", Some(rtt_ms), Some(message.clone()));
    Ok(ProviderTestResult {
        ok: true,
        rtt_ms: Some(rtt_ms),
        message: Some(message),
    })
}

fn parse_model_ids(body: &serde_json::Value) -> Option<Vec<String>> {
    // OpenAI: { data: [ { id: "..." }, ... ] }
    if let Some(arr) = body.get("data").and_then(|d| d.as_array()) {
        let ids: Vec<String> = arr
            .iter()
            .filter_map(|m| m.get("id").and_then(|id| id.as_str()).map(str::to_string))
            .collect();
        return Some(ids);
    }
    // Some providers: { models: ["..."] }
    if let Some(arr) = body.get("models").and_then(|m| m.as_array()) {
        let ids: Vec<String> = arr
            .iter()
            .filter_map(|m| m.as_str().map(str::to_string))
            .collect();
        return Some(ids);
    }
    None
}

// ---------------------------------------------------------------------------
// Metrics / export
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_metrics(state: State<'_, AppState>) -> ApiResult<MetricsSnapshot> {
    Ok(state.core.metrics())
}

#[tauri::command]
pub async fn export_subtitles(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
    path: Option<String>,
) -> ApiResult<String> {
    let fmt = format.trim().to_lowercase();
    if !matches!(fmt.as_str(), "txt" | "md" | "srt" | "json") {
        return Err(invalid(format!("不支持的导出格式：{format}")));
    }

    let out_path = resolve_export_path(&state, &fmt, path.as_deref())?;
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| ApiError::Io(format!("无法创建导出目录 {}：{e}", parent.display())))?;
        }
    }
    state.storage.export_subtitles(&fmt, &out_path)?;
    let written = out_path.to_string_lossy().to_string();
    events::toast_msg(&app, "success", "导出完成", Some(written.clone()));
    Ok(written)
}

fn resolve_export_path(state: &AppState, fmt: &str, path: Option<&str>) -> ApiResult<PathBuf> {
    let filename = default_export_filename(fmt);
    match path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            let pb = PathBuf::from(p);
            if pb.is_dir() || pb.extension().is_none() {
                Ok(pb.join(filename))
            } else {
                Ok(pb)
            }
        }
        None => {
            let settings = state.settings_snapshot();
            let dir = if settings.export_dir.trim().is_empty() {
                state.paths.exports.clone()
            } else {
                PathBuf::from(settings.export_dir.trim())
            };
            Ok(dir.join(filename))
        }
    }
}

fn default_export_filename(fmt: &str) -> String {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    format!("echosub-{stamp}.{fmt}")
}

// ---------------------------------------------------------------------------
// Overlay window
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn show_overlay(app: AppHandle) -> ApiResult<()> {
    windows::show_overlay(&app)
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) -> ApiResult<()> {
    windows::hide_overlay(&app)
}

#[tauri::command]
pub fn set_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> ApiResult<()> {
    windows::set_click_through(&app, enabled)?;
    let updated = state.update_settings(|s| s.overlay_click_through = enabled)?;
    events::settings_changed(&app, &updated);
    Ok(())
}

#[tauri::command]
pub fn set_overlay_bounds(
    app: AppHandle,
    x: f64,
    y: f64,
    width: Option<f64>,
    height: Option<f64>,
) -> ApiResult<()> {
    windows::set_overlay_bounds(&app, x, y, width, height)
}

// ---------------------------------------------------------------------------
// History / glossary
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_history(state: State<'_, AppState>, query: HistoryQuery) -> ApiResult<HistoryPage> {
    state.storage.get_history(&query)
}

#[tauri::command]
pub fn delete_history_record(state: State<'_, AppState>, id: i64) -> ApiResult<()> {
    state.storage.delete_history_record(id)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> ApiResult<()> {
    state.storage.clear_history()
}

#[tauri::command]
pub fn get_terms(state: State<'_, AppState>) -> ApiResult<Vec<Term>> {
    state.storage.list_terms()
}

#[tauri::command]
pub fn save_terms(state: State<'_, AppState>, terms: Vec<Term>) -> ApiResult<()> {
    for (i, t) in terms.iter().enumerate() {
        if t.src.trim().is_empty() {
            return Err(invalid(format!("第 {} 条术语的源词为空", i + 1)));
        }
    }
    state.storage.save_terms(&terms)?;
    let _ = state.core.set_terms(&terms);
    Ok(())
}

// ---------------------------------------------------------------------------
// Languages / diagnostics / app info
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_languages() -> ApiResult<Vec<LanguageOption>> {
    Ok(subtitle_mt::languages())
}

#[tauri::command]
pub fn get_app_info(app: AppHandle) -> ApiResult<AppInfo> {
    let pkg = app.package_info();
    Ok(AppInfo {
        version: pkg.version.to_string(),
        build: if cfg!(debug_assertions) {
            "debug".to_string()
        } else {
            "release".to_string()
        },
        identifier: app.config().identifier.clone(),
    })
}

#[tauri::command]
pub fn get_diagnostics(_app: AppHandle, state: State<'_, AppState>) -> ApiResult<DiagnosticsReport> {
    let settings = state.settings_snapshot();
    let mut items: Vec<DiagnosticsItem> = Vec::new();

    // 1. Rust runtime
    items.push(DiagnosticsItem {
        id: "runtime".into(),
        status: "ok".into(),
        label: "Rust 运行时".into(),
        detail: format!(
            "内置运行时已就绪 · EchoSub {} · Tauri {}",
            env!("CARGO_PKG_VERSION"),
            tauri::VERSION
        ),
    });

    // 2. WebView
    items.push(DiagnosticsItem {
        id: "webview".into(),
        status: "ok".into(),
        label: "WebView".into(),
        detail: if cfg!(target_os = "windows") {
            "由系统 WebView2 运行时托管".into()
        } else if cfg!(target_os = "macos") {
            "由系统 WKWebView 托管".into()
        } else {
            "由系统 WebView 托管".into()
        },
    });

    // 3. Native inference runtime (llama.cpp llama-server + audio.cpp TinyASR)
    let metrics = state.core.metrics();
    let llama_exe = resolve_runtime_tool(&state, "llama", "llama-server.exe");
    let audiocpp_exe = resolve_runtime_tool(&state, "audiocpp", "audiocpp_cli.exe");
    let has_runtime = llama_exe.is_some() && audiocpp_exe.is_some();
    let backend = metrics
        .backend
        .clone()
        .unwrap_or_else(|| "idle".to_string());
    items.push(DiagnosticsItem {
        id: "gpu".into(),
        status: if has_runtime { "ok".into() } else { "warn".into() },
        label: "推理运行时".into(),
        detail: match (has_runtime, &llama_exe, &audiocpp_exe) {
            (true, Some(llama), Some(audio)) => format!(
                "llama.cpp + audio.cpp (TinyASR) 已就绪 · {} · {} · 当前后端：{backend}",
                llama.display(),
                audio.display()
            ),
            _ => format!(
                "缺少原生推理运行时（llama-server: {} / audiocpp_cli: {}），请运行 scripts/bootstrap 安装",
                llama_exe.map(|p| p.display().to_string()).unwrap_or_else(|| "未找到".into()),
                audiocpp_exe.map(|p| p.display().to_string()).unwrap_or_else(|| "未找到".into()),
            ),
        },
    });

    // 4./5. Models & language packs
    let models = effective_models(&state).unwrap_or_default();
    let active_mt = models
        .iter()
        .find(|m| m.kind == "mt" && m.is_active)
        .or_else(|| models.iter().find(|m| m.id == settings.local_model_id));
    let mt_ok = active_mt
        .map(|m| m.state == "downloaded")
        .unwrap_or(false);
    items.push(DiagnosticsItem {
        id: "model".into(),
        status: if mt_ok { "ok".into() } else { "warn".into() },
        label: "翻译模型".into(),
        detail: match active_mt {
            Some(m) if mt_ok => format!("{} · 已从远端下载并通过 SHA256 校验", m.name),
            Some(m) => format!("{} 尚未下载（请在模型库中联网下载）", m.name),
            None => format!("未找到翻译模型，已配置：{}", settings.local_model_id),
        },
    });

    let pack_installed = |lang: &str| -> bool {
        let id = format!("tinyasr-lang-{lang}");
        models
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.state == "downloaded")
            .unwrap_or(false)
    };
    let zh = pack_installed("zh");
    let en = pack_installed("en");
    items.push(DiagnosticsItem {
        id: "langpacks".into(),
        status: if zh || en { "ok".into() } else { "warn".into() },
        label: "语言包".into(),
        detail: format!(
            "TinyASR GGUF 语言包 — 中文：{} / 英语：{}（未安装时需联网下载）",
            if zh { "已安装" } else { "未安装" },
            if en { "已安装" } else { "未安装" }
        ),
    });

    // TinyLID automatic language identification model (78 languages, INT4
    // Whisper-tiny encoder, ~3.7 MiB; only fed speech from Silero VAD via
    // include/tinylid.h: tinylid_set_vad / tinylid_speech).
    let tinylid_ok = models
        .iter()
        .find(|m| m.id == "tinyasr-tinylid")
        .map(|m| m.state == "downloaded")
        .unwrap_or(false);
    items.push(DiagnosticsItem {
        id: "langid".into(),
        status: if tinylid_ok { "ok".into() } else { "warn".into() },
        label: "TinyLID 语种识别".into(),
        detail: if tinylid_ok {
            "tinylid 模型已下载（78 语种 · INT4 Whisper-tiny 编码器 · 仅对 Silero VAD 检出的语音段生效）".into()
        } else {
            "tinylid 模型未下载（78 语种 · 约 3.7 MiB，需联网下载后启用自动语种识别）".into()
        },
    });

    // 6./7. Audio permissions
    items.push(DiagnosticsItem {
        id: "output_permission".into(),
        status: "info".into(),
        label: "输出音频权限".into(),
        detail: if cfg!(target_os = "windows") {
            "Windows 系统音频回环采集无需单独授权".into()
        } else if cfg!(target_os = "macos") {
            "macOS 需在「系统设置 → 隐私与安全性 → 屏幕录制」授权".into()
        } else {
            "由系统音频权限控制".into()
        },
    });
    items.push(DiagnosticsItem {
        id: "mic_permission".into(),
        status: "info".into(),
        label: "麦克风权限".into(),
        detail: "麦克风由系统隐私设置控制，首次启用时授权".into(),
    });

    // 8. Global hotkeys
    let hotkey_errors = state.hotkey_errors();
    items.push(DiagnosticsItem {
        id: "hotkeys".into(),
        status: if hotkey_errors.is_empty() { "ok".into() } else { "warn".into() },
        label: "全局热键".into(),
        detail: if hotkey_errors.is_empty() {
            "Ctrl+Shift+L / Ctrl+Shift+T / Ctrl+Shift+P / Ctrl+, 注册成功".into()
        } else {
            format!("部分热键注册失败：{}", hotkey_errors.join("；"))
        },
    });

    // 9. Disk space
    items.push(disk_diagnostics(&state.paths.models));

    // 10. Database
    items.push(match state.storage.ping() {
        Ok(()) => DiagnosticsItem {
            id: "database".into(),
            status: "ok".into(),
            label: "数据库".into(),
            detail: format!("SQLite 可写（{}）", state.paths.db.display()),
        },
        Err(err) => DiagnosticsItem {
            id: "database".into(),
            status: "fail".into(),
            label: "数据库".into(),
            detail: format!("SQLite 不可用：{err}"),
        },
    });

    // 11. Settings
    items.push(DiagnosticsItem {
        id: "settings".into(),
        status: "ok".into(),
        label: "配置".into(),
        detail: format!(
            "引擎：{} · 目标语言：{} · 源语言：{}",
            settings.engine_type,
            settings.target_lang,
            settings.source_lang.as_deref().unwrap_or("auto")
        ),
    });

    Ok(DiagnosticsReport {
        items,
        generated_at: now_ms(),
    })
}

fn disk_diagnostics(models_dir: &Path) -> DiagnosticsItem {
    let label = "磁盘空间".to_string();
    let _ = std::fs::create_dir_all(models_dir);
    match (
        fs2::available_space(models_dir),
        fs2::total_space(models_dir),
    ) {
        (Ok(avail), Ok(total)) => DiagnosticsItem {
            id: "disk".into(),
            status: if avail >= 2 * GIB { "ok".into() } else { "warn".into() },
            label,
            detail: format!(
                "模型目录 {} 可用 {:.1} GiB / 共 {:.1} GiB",
                models_dir.display(),
                avail as f64 / GIB as f64,
                total as f64 / GIB as f64
            ),
        },
        (Err(err), _) | (_, Err(err)) => DiagnosticsItem {
            id: "disk".into(),
            status: "warn".into(),
            label,
            detail: format!("无法读取磁盘空间（{}）：{err}", models_dir.display()),
        },
    }
}

// ---------------------------------------------------------------------------
// Tray / global-shortcut actions (called from tray.rs -> spawn)
// ---------------------------------------------------------------------------

/// Start capture with the current settings, or stop if the engine is active.
pub async fn toggle_capture_action<R: tauri::Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let current = state.core.state();
    let result = match current {
        EngineState::Running | EngineState::Paused | EngineState::Loading => {
            state.core.stop().await
        }
        _ => {
            let cfg = capture_config_from_settings(&state.settings_snapshot());
            if !cfg.output_enabled && !cfg.mic_enabled {
                events::toast_msg(
                    app,
                    "warning",
                    "无法开始字幕",
                    Some("请先在「音源」中选择输出音频或麦克风".to_string()),
                );
                return;
            }
            let missing = crate::models::missing_required(&state);
            if !missing.is_empty() {
                events::toast_msg(
                    app,
                    "warning",
                    "请先下载必需模型",
                    Some(format!("缺少：{}（安装包不包含模型，请在首次引导中下载）", missing.join("、"))),
                );
                return;
            }
            state.core.start(&cfg).await
        }
    };
    if let Err(err) = result {
        events::toast_msg(app, "error", "字幕控制失败", Some(err.to_string()));
    }
}

/// Pause a running engine, or resume a paused one.
pub async fn toggle_pause_action<R: tauri::Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let result = match state.core.state() {
        EngineState::Running => state.core.pause().await,
        EngineState::Paused => state.core.resume().await,
        _ => return,
    };
    if let Err(err) = result {
        events::toast_msg(app, "warning", "暂停 / 继续失败", Some(err.to_string()));
    }
}

// ---------------------------------------------------------------------------
// Tests (pure helpers only)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantization_inference() {
        assert_eq!(
            infer_quantization("Hy-MT3-StreamRevise-Q4_K_M"),
            Some("Q4_K_M".to_string())
        );
        assert_eq!(
            infer_quantization("whisper-large-v3-turbo-q5_0"),
            Some("Q5_0".to_string())
        );
        assert_eq!(infer_quantization("plain-model"), None);
    }

    #[test]
    fn parse_model_ids_openai_shape() {
        let v = serde_json::json!({"data": [{"id": "gpt-4o-mini"}, {"id": "gpt-4o"}]});
        assert_eq!(
            parse_model_ids(&v),
            Some(vec!["gpt-4o-mini".to_string(), "gpt-4o".to_string()])
        );
        let v = serde_json::json!({"models": ["a", "b"]});
        assert_eq!(parse_model_ids(&v), Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(parse_model_ids(&serde_json::json!({})), None);
    }

    #[test]
    fn default_export_filename_has_format_extension() {
        let name = default_export_filename("srt");
        assert!(name.starts_with("echosub-"));
        assert!(name.ends_with(".srt"));
    }

    #[test]
    fn sha256_file_known_vector() {
        let dir = std::env::temp_dir().join(format!("echosub-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("abc.txt");
        std::fs::write(&p, b"abc").unwrap();
        let digest = sha256_file(&p).unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_state() -> AppState {
        use crate::bridge::{CoreHandle, StorageHandle};
        use crate::state::AppPaths;
        let storage = subtitle_storage::Storage::open_in_memory().unwrap();
        let tmp = std::env::temp_dir().join(format!("echosub-test-models-{}", std::process::id()));
        let paths = AppPaths {
            app_data: tmp.clone(),
            app_local: tmp.clone(),
            db: tmp.join("app.db"),
            models: tmp.join("models"),
            exports: tmp.join("exports"),
            logs: tmp.join("logs"),
            resources: tmp.clone(),
        };
        let settings = AppSettings::default();
        let core = CoreHandle::new(&settings).unwrap();
        AppState::new(
            paths,
            StorageHandle::from_storage(storage),
            core,
            settings,
            now_ms(),
        )
    }

    #[test]
    fn effective_models_start_remote_only_and_merge_stored_state() {
        let state = test_state();
        let manifest_len = crate::models::all().len();
        assert!(manifest_len >= 9);

        // Fresh install: nothing is pre-downloaded or pre-bundled.
        let models = effective_models(&state).unwrap();
        assert_eq!(models.len(), manifest_len);
        let hy = models
            .iter()
            .find(|m| m.id == "hy-mt3-streamrevise-q4_k_m")
            .unwrap();
        assert_eq!(hy.state, "not_downloaded");
        assert!(!hy.is_active);
        assert!(hy.path.is_none());
        let tinylid = models.iter().find(|m| m.id == "tinyasr-tinylid").unwrap();
        assert_eq!(tinylid.kind, "langid");
        assert_eq!(tinylid.state, "not_downloaded");

        // A stored "downloaded" row is accepted only when the real file has the
        // manifest size; tinylid is small enough for a sparse test file.
        let lid = crate::models::find("tinyasr-tinylid").unwrap();
        let lid_target = crate::models::target_path(&state.paths.models, lid);
        std::fs::create_dir_all(&state.paths.models).unwrap();
        {
            let f = std::fs::File::create(&lid_target).unwrap();
            f.set_len(lid.size_bytes).unwrap();
        }
        let mut row = tinylid.clone();
        row.state = "downloaded".into();
        row.progress = 1.0;
        row.path = Some(lid_target.to_string_lossy().into());
        state.storage.upsert_model(&row).unwrap();
        let models = effective_models(&state).unwrap();
        let lid_now = models.iter().find(|m| m.id == "tinyasr-tinylid").unwrap();
        assert_eq!(lid_now.state, "downloaded");
        assert_eq!(
            lid_now.path.as_deref(),
            Some(lid_target.to_string_lossy().as_ref())
        );

        // A stale "downloading" row without a live task is shown as paused.
        let mut stale = models
            .iter()
            .find(|m| m.id == "qwen3-1.7b-q4_k_m")
            .unwrap()
            .clone();
        stale.state = "downloading".into();
        stale.progress = 0.4;
        state.storage.upsert_model(&stale).unwrap();
        let models = effective_models(&state).unwrap();
        let stale = models
            .iter()
            .find(|m| m.id == "qwen3-1.7b-q4_k_m")
            .unwrap();
        assert_eq!(stale.state, "paused");
        assert!((stale.progress - 0.4).abs() < 1e-6);

        // A "downloaded" row whose file is missing is reset to not_downloaded.
        let mut ghost = stale.clone();
        ghost.state = "downloaded".into();
        ghost.path = Some("/nonexistent/missing.gguf".into());
        state.storage.upsert_model(&ghost).unwrap();
        let models = effective_models(&state).unwrap();
        let ghost_now = models
            .iter()
            .find(|m| m.id == "qwen3-1.7b-q4_k_m")
            .unwrap();
        assert_eq!(ghost_now.state, "not_downloaded");

        // Imported (non-manifest) models with a real file are appended; legacy
        // placeholder ids from the old demo build are hidden.
        let imported_file = state.paths.models.join("my-custom.gguf");
        std::fs::write(&imported_file, b"GGUF").unwrap();
        let imported = ModelInfo {
            id: "my-custom".into(),
            kind: "mt".into(),
            name: "My Custom".into(),
            size_bytes: 4,
            state: "downloaded".into(),
            progress: 1.0,
            path: Some(imported_file.to_string_lossy().into()),
            sha256: Some("abc".into()),
            is_active: false,
            quantization: Some("Q4_K_M".into()),
            description: Some("导入的本地模型".into()),
            speed: None,
        };
        state.storage.upsert_model(&imported).unwrap();
        let legacy = ModelInfo {
            id: "tinyasr-langpack-zh".into(),
            kind: "langpack".into(),
            name: "legacy".into(),
            size_bytes: 1,
            state: "not_downloaded".into(),
            progress: 0.0,
            path: None,
            sha256: None,
            is_active: false,
            quantization: None,
            description: None,
            speed: None,
        };
        state.storage.upsert_model(&legacy).unwrap();
        let models = effective_models(&state).unwrap();
        assert!(models.iter().any(|m| m.id == "my-custom"));
        assert!(!models.iter().any(|m| m.id == "tinyasr-langpack-zh"));
    }

    #[test]
    fn import_model_blocking_validates_and_hashes() {
        let root = std::env::temp_dir().join(format!("echosub-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("src");
        let models_dir = root.join("models");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&models_dir).unwrap();

        // Missing file -> NotFound.
        let err = import_model_blocking(&src_dir.join("nope.gguf"), &models_dir).unwrap_err();
        assert_eq!(err.kind(), "notFound");

        // Wrong magic -> Invalid.
        let bad = src_dir.join("bad-Q4_K_M.gguf");
        std::fs::write(&bad, b"not a gguf file").unwrap();
        let err = import_model_blocking(&bad, &models_dir).unwrap_err();
        assert_eq!(err.kind(), "invalid");

        // Unsupported extension -> Invalid.
        let txt = src_dir.join("model.txt");
        std::fs::write(&txt, b"GGUF").unwrap();
        let err = import_model_blocking(&txt, &models_dir).unwrap_err();
        assert_eq!(err.kind(), "invalid");

        // Valid GGUF -> copied, hashed, returned as downloaded.
        let good = src_dir.join("My-Model-Q4_K_M.gguf");
        std::fs::write(&good, b"GGUF\x03\x00\x00\x00payload").unwrap();
        let info = import_model_blocking(&good, &models_dir).unwrap();
        assert_eq!(info.id, "my-model-q4_k_m");
        assert_eq!(info.kind, "mt");
        assert_eq!(info.state, "downloaded");
        assert_eq!(info.quantization.as_deref(), Some("Q4_K_M"));
        let path = PathBuf::from(info.path.clone().unwrap());
        assert!(path.is_file());
        assert!(path.starts_with(models_dir.join("imported")));
        assert_eq!(info.sha256.as_deref(), Some(sha256_file(&good).unwrap().as_str()));
        assert_eq!(info.size_bytes, 15);

        let _ = std::fs::remove_dir_all(&root);
    }
}
