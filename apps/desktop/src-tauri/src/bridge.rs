//! Adapter between the Tauri shell and the shared core crates.
//!
//! Everything that touches `subtitle-storage`, `subtitle-core` and
//! `subtitle-mt` APIs directly lives here, so the command layer only depends on
//! the stable wrapper types ([`StorageHandle`], [`CoreHandle`]) and on the
//! `subtitle-protocol` contract types.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use subtitle_core::{AppEvent, CoreRuntime};
use subtitle_protocol::{
    AppSettings, CaptureConfig, DetectedLang, EngineState, EngineStatus, HistoryPage, HistoryQuery,
    MetricsSnapshot, ModelInfo, ProviderConfig, Term,
};
use subtitle_storage::{Storage, SubtitleWriteBuffer};
use tauri::{AppHandle, Manager};
use tokio::sync::broadcast;

use crate::errors::{invalid, not_found, ApiResult};
use crate::events;
use crate::state::{now_ms, AppState};

/// Flush pending subtitle rows at least this often (matches the 200 ms budget
/// in the architecture doc; the buffer also flushes when it reaches 50 rows).
const SUBTITLE_FLUSH_INTERVAL_MS: u64 = 200;

// ---------------------------------------------------------------------------
// Storage wrapper
// ---------------------------------------------------------------------------

/// Cloneable handle to the SQLite storage (opened once at startup).
///
/// `subtitle_storage::Storage` is synchronous (rusqlite behind an internal
/// `Mutex<Connection>`) and `Send + Sync`, so it is shared through an `Arc`.
#[derive(Clone)]
pub struct StorageHandle {
    inner: Arc<Storage>,
}

impl StorageHandle {
    /// Open (or create + migrate) the database at `db_path`.
    pub fn open(db_path: &Path) -> ApiResult<Self> {
        let storage = Storage::open(db_path)?;
        Ok(Self {
            inner: Arc::new(storage),
        })
    }

    /// Wrap an already-opened storage (used by unit tests).
    #[cfg(test)]
    pub fn from_storage(storage: Storage) -> Self {
        Self {
            inner: Arc::new(storage),
        }
    }

    /// Cheap health check used by `get_diagnostics`.
    pub fn ping(&self) -> ApiResult<()> {
        self.inner.get_settings().map(|_| ())
    }

    pub fn get_settings(&self) -> ApiResult<AppSettings> {
        self.inner.get_settings()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> ApiResult<()> {
        self.inner.save_settings(settings)
    }

    pub fn list_terms(&self) -> ApiResult<Vec<Term>> {
        self.inner.get_terms()
    }

    pub fn save_terms(&self, terms: &[Term]) -> ApiResult<()> {
        self.inner.save_terms(terms)
    }

    pub fn get_history(&self, query: &HistoryQuery) -> ApiResult<HistoryPage> {
        self.inner.list_history(query)
    }

    pub fn delete_history_record(&self, id: i64) -> ApiResult<()> {
        self.inner.delete_history_record(id).map(|_| ())
    }

    pub fn clear_history(&self) -> ApiResult<()> {
        self.inner.clear_history()
    }

    pub fn list_models(&self) -> ApiResult<Vec<ModelInfo>> {
        self.inner.list_models()
    }

    pub fn get_model(&self, id: &str) -> ApiResult<Option<ModelInfo>> {
        self.inner.get_model(id)
    }

    pub fn upsert_model(&self, model: &ModelInfo) -> ApiResult<()> {
        self.inner.upsert_model(model)
    }

    pub fn delete_model(&self, id: &str) -> ApiResult<()> {
        self.inner.delete_model(id).map(|_| ())
    }

    pub fn list_providers(&self) -> ApiResult<Vec<ProviderConfig>> {
        self.inner.list_providers()
    }

    pub fn save_provider(&self, provider: &ProviderConfig) -> ApiResult<()> {
        self.inner.upsert_provider(provider)
    }

    pub fn export_subtitles(&self, format: &str, out_path: &Path) -> ApiResult<()> {
        self.inner
            .export_subtitles(format, Some(out_path))
            .map(|_| ())
    }

    // -- live-session persistence (used by the event forwarder) -----------

    /// Start a history session row; returns its id.
    pub fn start_session(
        &self,
        target_lang: &str,
        engine: Option<&str>,
        model_id: Option<&str>,
        audio_source: Option<&str>,
        title: Option<&str>,
    ) -> ApiResult<i64> {
        self.inner
            .start_session(target_lang, engine, model_id, audio_source, title)
    }

    /// Mark a session as ended (no-op for already-ended sessions).
    pub fn end_session(&self, session_id: i64) -> ApiResult<()> {
        self.inner.end_session(session_id)
    }

    /// Flush a [`SubtitleWriteBuffer`] into SQLite (single transaction).
    pub fn flush_buffer(&self, buffer: &mut SubtitleWriteBuffer) -> ApiResult<usize> {
        buffer.flush(&self.inner)
    }
}

// ---------------------------------------------------------------------------
// Core runtime wrapper
// ---------------------------------------------------------------------------

/// Cloneable handle to the `subtitle-core` [`CoreRuntime`].
#[derive(Clone)]
pub struct CoreHandle {
    runtime: Arc<CoreRuntime>,
}

impl CoreHandle {
    /// Create the runtime and seed it with persisted language / debounce settings.
    pub fn new(settings: &AppSettings) -> ApiResult<Self> {
        let runtime = CoreRuntime::new();
        if let Err(err) = runtime.set_target_lang(settings.target_lang.trim()) {
            log::warn!(
                "persisted targetLang `{}` rejected by core ({err}); keeping default",
                settings.target_lang
            );
        }
        if let Err(err) = runtime.set_source_lang(settings.source_lang.as_deref()) {
            log::warn!("persisted sourceLang rejected by core: {err}");
        }
        runtime.set_debounce_ms(settings.debounce_ms as u64);
        Ok(Self {
            runtime: Arc::new(runtime),
        })
    }

    /// Subscribe to the core broadcast bus (call before `start`).
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.runtime.subscribe()
    }

    /// Supply the native engine configuration (model files + runtime binaries).
    pub fn set_engine_config(&self, cfg: subtitle_core::EngineRuntimeConfig) {
        self.runtime.set_engine_config(cfg);
    }

    pub async fn start(&self, cfg: &CaptureConfig) -> ApiResult<()> {
        self.runtime.start(cfg.clone()).await
    }

    pub async fn stop(&self) -> ApiResult<()> {
        self.runtime.stop().await
    }

    pub async fn pause(&self) -> ApiResult<()> {
        self.runtime.pause().await
    }

    pub async fn resume(&self) -> ApiResult<()> {
        self.runtime.resume().await
    }

    pub async fn set_target_lang(&self, lang: &str) -> ApiResult<()> {
        self.runtime.set_target_lang(lang)
    }

    pub async fn set_source_lang(&self, lang: Option<&str>) -> ApiResult<()> {
        self.runtime.set_source_lang(lang)
    }

    /// Validate a local model file. The native engines (llama-server for
    /// Hy-MT3, audio.cpp for TinyASR) are loaded when capture starts.
    pub async fn load_model(&self, path: &Path) -> ApiResult<()> {
        if !path.is_file() {
            return Err(not_found(format!("模型文件不存在：{}", path.display())));
        }
        if self.runtime.is_running() {
            return Err(invalid("请先停止字幕，再加载模型"));
        }
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        let size_mb = std::fs::metadata(path).map(|m| m.len() as f64 / 1048576.0).unwrap_or(0.0);
        self.runtime.event_bus().emit(AppEvent::EngineStatus(EngineStatus {
            state: EngineState::Idle,
            backend: Some("tinyasr+llama.cpp".to_string()),
            vram_mb: None,
            model_id: Some(file_name.to_string()),
            message: Some(format!("模型已就绪（{size_mb:.0} MiB），开始字幕后加载推理")),
        }));
        Ok(())
    }

    /// Unload the active model (emits `idle`; no model is loaded until the native engine is linked).
    pub async fn unload_model(&self) -> ApiResult<()> {
        if self.runtime.is_running() {
            return Err(invalid("请先停止字幕，再卸载模型"));
        }
        let _ = self.runtime.event_bus().emit(AppEvent::EngineStatus(EngineStatus {
            state: EngineState::Idle,
            backend: None,
            vram_mb: None,
            model_id: None,
            message: Some("模型已卸载".to_string()),
        }));
        Ok(())
    }

    /// Glossary terms are persisted by storage; the engine layer does not
    /// consume them yet, so this is a no-op for now.
    pub fn set_terms(&self, _terms: &[Term]) -> ApiResult<()> {
        Ok(())
    }

    pub fn set_debounce_ms(&self, ms: u64) {
        self.runtime.set_debounce_ms(ms);
    }

    pub fn metrics(&self) -> MetricsSnapshot {
        self.runtime.metrics()
    }

    pub fn state(&self) -> EngineState {
        self.runtime.state()
    }

    pub fn last_detected_lang(&self) -> Option<DetectedLang> {
        self.runtime.detected_lang()
    }
}

/// Forward every event from the core broadcast bus to the matching Tauri event
/// channel (`subtitle`, `engine_status`, `audio_level`, `model_progress`,
/// `provider_status`, `detected_lang`, `toast`), mirror `detected_lang` into
/// [`AppState`] for `get_detected_lang`, and persist live subtitles into
/// SQLite (one session per capture run, revisions batched via
/// [`SubtitleWriteBuffer`]: flushed every 200 ms or 50 rows).
pub async fn forward_core_events(app: AppHandle, mut receiver: broadcast::Receiver<AppEvent>) {
    let mut buffer = SubtitleWriteBuffer::with_defaults();
    let mut session_id: Option<i64> = None;
    let mut ticker = tokio::time::interval(Duration::from_millis(SUBTITLE_FLUSH_INTERVAL_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            biased;
            // Periodic flush so the tail of a burst reaches SQLite promptly.
            _ = ticker.tick() => {
                if buffer.should_flush(now_ms(), SUBTITLE_FLUSH_INTERVAL_MS) {
                    flush_subtitles(&app, &mut buffer);
                }
            }
            received = receiver.recv() => match received {
                Ok(event) => {
                    handle_forwarded_event(&app, &event, &mut session_id, &mut buffer);
                    events::emit(&app, event.channel(), event.payload());
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    log::warn!("core event bus lagged: skipped {skipped} events");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    flush_subtitles(&app, &mut buffer);
                    if let Some(sid) = session_id.take() {
                        end_session(&app, sid);
                    }
                    log::info!("core event bus closed");
                    break;
                }
            },
        }
    }
}

fn handle_forwarded_event(
    app: &AppHandle,
    event: &AppEvent,
    session_id: &mut Option<i64>,
    buffer: &mut SubtitleWriteBuffer,
) {
    match event {
        AppEvent::Subtitle(sub) => {
            // Lazily open a session if a subtitle arrives without a `Running`
            // status (e.g. the status was emitted before the forwarder started).
            if session_id.is_none() {
                *session_id = start_session(app, None);
            }
            if let Some(sid) = *session_id {
                let full = buffer.push(sid, sub.clone(), now_ms());
                if full {
                    flush_subtitles(app, buffer);
                }
            }
        }
        AppEvent::EngineStatus(status) => match status.state {
            EngineState::Running => {
                // A new capture run: open a session unless one is already open
                // (resume emits `Running` again for the same session).
                if session_id.is_none() {
                    *session_id = start_session(app, Some(status));
                }
            }
            EngineState::Idle | EngineState::Error => {
                if let Some(sid) = session_id.take() {
                    flush_subtitles(app, buffer);
                    end_session(app, sid);
                }
            }
            _ => {}
        },
        AppEvent::DetectedLang(detected) => {
            let state = app.state::<AppState>();
            state.set_detected_lang(detected.clone());
        }
        _ => {}
    }
}

/// Open a session row using the current settings (and optional engine status).
fn start_session(app: &AppHandle, status: Option<&EngineStatus>) -> Option<i64> {
    let state = app.state::<AppState>();
    let settings = state.settings_snapshot();
    let engine = if settings.engine_type == "cloud" {
        format!("cloud:{}", settings.provider_id)
    } else {
        format!("local:{}", settings.local_model_id)
    };
    let model_id = status
        .and_then(|s| s.model_id.clone())
        .unwrap_or_else(|| settings.local_model_id.clone());
    let audio_source = match (settings.capture_output, settings.capture_mic) {
        (true, true) => "capture",
        (true, false) => "output",
        (false, true) => "mic",
        (false, false) => "output",
    };
    match state.storage.start_session(
        &settings.target_lang,
        Some(&engine),
        Some(&model_id),
        Some(audio_source),
        None,
    ) {
        Ok(id) => Some(id),
        Err(err) => {
            log::warn!("failed to open history session: {err}");
            None
        }
    }
}

fn end_session(app: &AppHandle, session_id: i64) {
    let state = app.state::<AppState>();
    if let Err(err) = state.storage.end_session(session_id) {
        log::warn!("failed to close history session {session_id}: {err}");
    }
}

fn flush_subtitles(app: &AppHandle, buffer: &mut SubtitleWriteBuffer) {
    if buffer.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    if let Err(err) = state.storage.flush_buffer(buffer) {
        log::warn!("failed to persist subtitles: {err}");
    }
}
