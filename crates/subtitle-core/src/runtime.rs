//! [`CoreRuntime`] — async facade for the Tauri shell and other hosts.
//!
//! Owns the event bus, metrics, language settings and the background pipeline
//! task. In production, starting requires real audio capture + ASR + MT engines;
//! until those native bindings are linked, `start()` reports an explicit
//! engine error instead of fabricating subtitle data. The synthetic
//! test pipeline (`DemoDriver`) is compiled only under `cfg(test)` /
//! `test-support`.
//!
//! Typical shell usage:
//! ```ignore
//! let runtime = Arc::new(CoreRuntime::new());
//! let mut rx = runtime.subscribe();          // before start, so nothing is missed
//! runtime.start(capture_cfg).await?;
//! // forward rx events: app.emit(ev.channel(), ev.payload())
//! runtime.set_target_lang("ja")?;
//! let snap = runtime.metrics();
//! runtime.stop().await?;
//! ```

use std::path::PathBuf;
#[cfg(not(any(test, feature = "test-support")))]
use subtitle_asr::AsrEngine;
#[cfg(not(any(test, feature = "test-support")))]
use subtitle_audio::AudioSource;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(any(test, feature = "test-support")))]
use std::sync::mpsc;
use std::sync::{Arc, RwLock};
#[cfg(any(test, feature = "test-support"))]
use std::time::{Duration, Instant};

use subtitle_mt::Lang;
#[cfg(any(test, feature = "test-support"))]
use subtitle_protocol::{AudioLevelEvent, Speaker, ToastEvent};
use subtitle_protocol::{
    ApiError, CaptureConfig, DetectedLang, EngineState, EngineStatus, MetricsSnapshot,
};
use tokio::sync::broadcast;
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

#[cfg(any(test, feature = "test-support"))]
use crate::debounce::SubtitleDebouncer;
#[cfg(any(test, feature = "test-support"))]
use crate::test_support::DemoDriver;
use crate::events::{AppEvent, EventBus};
use crate::metrics::MetricsCollector;
use crate::pipeline::Pipeline;

/// Default partial-subtitle debounce interval (architecture §4.6: 150–250 ms).
pub const DEFAULT_DEBOUNCE_MS: u64 = 200;
/// Minimum accepted debounce interval.
pub const MIN_DEBOUNCE_MS: u64 = 150;
/// Maximum accepted debounce interval.
pub const MAX_DEBOUNCE_MS: u64 = 250;
/// Test-only model id reported while running the mock engines.
#[cfg(any(test, feature = "test-support"))]
pub const MOCK_MODEL_ID: &str = "mock:hy-mt3-streamrevise";
/// Test-only background loop tick (ms).
#[cfg(any(test, feature = "test-support"))]
pub const RUNTIME_TICK_MS: u64 = 100;

/// Native engine configuration resolved by the host shell (model files +
/// runtime executables). Supplied before starting real capture.
#[derive(Clone, Debug)]
pub struct EngineRuntimeConfig {
    /// Directory containing downloaded models (`*.gguf`, `tinylid.bin.gz`).
    pub models_dir: PathBuf,
    /// Selected local MT model file (Hy-MT3 GGUF).
    pub mt_model_path: Option<PathBuf>,
    /// `audio.cpp` CLI executable used for TinyASR GGUF transcription.
    pub audio_cpp_cli: Option<PathBuf>,
    /// `llama-server` executable used for local Hy-MT3 translation.
    pub llama_server: Option<PathBuf>,
    /// Selected local model id reported in engine status.
    pub local_model_id: String,
    /// Worker threads for ASR/MT inference.
    pub threads: usize,
}

struct Shared {
    bus: EventBus,
    metrics: Arc<MetricsCollector>,
    target_lang: RwLock<Lang>,
    source_lang: RwLock<Option<String>>,
    detected_lang: RwLock<Option<DetectedLang>>,
    paused: AtomicBool,
    debounce_ms: RwLock<u64>,
    engine_config: RwLock<Option<EngineRuntimeConfig>>,
}

impl Shared {
    fn emit_status(&self, state: EngineState, message: Option<&str>) {
        #[cfg(any(test, feature = "test-support"))]
        let (backend, model_id) = (Some("mock".to_string()), Some(MOCK_MODEL_ID.to_string()));
        #[cfg(not(any(test, feature = "test-support")))]
        let (backend, model_id) = {
            let cfg = self.engine_config.read().unwrap();
            match cfg.as_ref() {
                Some(c) => (
                    Some("tinyasr+llama.cpp".to_string()),
                    (!c.local_model_id.is_empty()).then(|| c.local_model_id.clone()),
                ),
                None => (None, None),
            }
        };
        self.bus.emit(AppEvent::EngineStatus(EngineStatus {
            state,
            backend,
            vram_mb: None,
            model_id,
            message: message.map(str::to_string),
        }));
    }

    fn idle_status(&self) {
        self.bus
            .emit(AppEvent::EngineStatus(EngineStatus::new(EngineState::Idle)));
    }

    fn emit_detected_lang(&self, code: &str, confidence: f32, pack_available: bool) {
        let mut guard = self.detected_lang.write().unwrap();
        let changed = guard
            .as_ref()
            .map(|d| d.lang != code || d.pack_available != pack_available)
            .unwrap_or(true);
        if changed {
            let ev = DetectedLang {
                lang: code.to_string(),
                confidence,
                pack_available,
            };
            *guard = Some(ev.clone());
            drop(guard);
            self.bus.emit(AppEvent::DetectedLang(ev));
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    fn update_detected_lang(&self, code: &str, confidence: f32) {
        self.emit_detected_lang(code, confidence, true);
    }
}

#[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
enum RuntimeJoin {
    Tokio(JoinHandle<()>),
    Thread(std::thread::JoinHandle<()>),
}

struct RuntimeHandle {
    cancel: CancellationToken,
    join: RuntimeJoin,
}

/// UI-independent runtime facade. Cloneable handles are not needed: wrap in
/// `Arc` (Tauri `State<Arc<CoreRuntime>>`).
pub struct CoreRuntime {
    shared: Arc<Shared>,
    handle: AsyncMutex<Option<RuntimeHandle>>,
    running: AtomicBool,
    cfg: RwLock<Option<CaptureConfig>>,
}

impl Default for CoreRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CoreRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreRuntime")
            .field("running", &self.is_running())
            .field("paused", &self.is_paused())
            .field("target_lang", &self.target_lang().code)
            .finish()
    }
}

impl CoreRuntime {
    /// Runtime with a fresh metrics collector.
    pub fn new() -> Self {
        Self::with_metrics(Arc::new(MetricsCollector::new()))
    }

    /// Runtime recording into an existing metrics collector.
    pub fn with_metrics(metrics: Arc<MetricsCollector>) -> Self {
        Self {
            shared: Arc::new(Shared {
                bus: EventBus::default(),
                metrics,
                target_lang: RwLock::new(Lang::default()),
                source_lang: RwLock::new(None),
                detected_lang: RwLock::new(None),
                paused: AtomicBool::new(false),
                debounce_ms: RwLock::new(DEFAULT_DEBOUNCE_MS),
                engine_config: RwLock::new(None),
            }),
            handle: AsyncMutex::new(None),
            running: AtomicBool::new(false),
            cfg: RwLock::new(None),
        }
    }

    // -- state getters ----------------------------------------------------

    /// Whether the pipeline is running (not stopped).
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Whether the running pipeline is paused.
    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::SeqCst)
    }

    /// Current engine state (`Idle` / `Running` / `Paused`).
    pub fn state(&self) -> EngineState {
        if !self.is_running() {
            EngineState::Idle
        } else if self.is_paused() {
            EngineState::Paused
        } else {
            EngineState::Running
        }
    }

    /// Test-only capture config enabling both lanes.
    #[cfg(any(test, feature = "test-support"))]
    pub fn demo_config() -> CaptureConfig {
        CaptureConfig {
            output_enabled: true,
            mic_enabled: true,
            ..CaptureConfig::default()
        }
    }

    /// Capture config passed to the last successful `start`.
    pub fn capture_config(&self) -> Option<CaptureConfig> {
        self.cfg.read().unwrap().clone()
    }

    /// Current target language.
    pub fn target_lang(&self) -> Lang {
        self.shared.target_lang.read().unwrap().clone()
    }

    /// Forced source language code, or `None` when auto-detecting.
    pub fn source_lang(&self) -> Option<String> {
        self.shared.source_lang.read().unwrap().clone()
    }

    /// Most recently detected (or forced) source language.
    pub fn detected_lang(&self) -> Option<DetectedLang> {
        self.shared.detected_lang.read().unwrap().clone()
    }

    /// Current debounce interval in milliseconds.
    pub fn debounce_ms(&self) -> u64 {
        *self.shared.debounce_ms.read().unwrap()
    }

    /// Set the subtitle debounce interval; clamped to 150–250 ms.
    pub fn set_debounce_ms(&self, ms: u64) {
        *self.shared.debounce_ms.write().unwrap() = ms.clamp(MIN_DEBOUNCE_MS, MAX_DEBOUNCE_MS);
    }

    /// Snapshot of rolling metrics (`get_metrics`).
    pub fn metrics(&self) -> MetricsSnapshot {
        self.shared.metrics.snapshot()
    }

    /// Shared metrics collector (for advanced use / tests).
    pub fn metrics_collector(&self) -> Arc<MetricsCollector> {
        self.shared.metrics.clone()
    }

    /// Configure the native inference engines used by production `start()`.
    pub fn set_engine_config(&self, cfg: EngineRuntimeConfig) {
        *self.shared.engine_config.write().unwrap() = Some(cfg);
    }

    /// Subscribe to the broadcast event bus. Subscribe before [`start`](Self::start)
    /// to receive the initial `engine_status` events.
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.shared.bus.subscribe()
    }

    /// Clone of the underlying event bus.
    pub fn event_bus(&self) -> EventBus {
        self.shared.bus.clone()
    }

    // -- control ----------------------------------------------------------

    /// Start capture/translation.
    ///
    /// Emits `engine_status` `loading` then `running`, spawns the background
    /// pipeline task and returns immediately. Errors:
    /// * [`ApiError::Invalid`] if already running;
    /// * [`ApiError::Invalid`] if neither output nor mic capture is enabled.
    ///
    /// Production builds require real platform audio capture + native ASR/MT
    /// engines. Those bindings are not linked yet, so `start()` returns an
    /// explicit `ApiError::Engine` and emits an `error` status instead of
    /// producing fabricated subtitle data. Unit tests exercise the synthetic
    /// pipeline through the `test-support` feature.
    pub async fn start(&self, cfg: CaptureConfig) -> Result<(), ApiError> {
        if self.running.load(Ordering::SeqCst) {
            return Err(ApiError::Invalid("capture is already running".into()));
        }
        if !cfg.output_enabled && !cfg.mic_enabled {
            return Err(ApiError::Invalid(
                "at least one capture source must be enabled (output or mic)".into(),
            ));
        }

        #[cfg(not(any(test, feature = "test-support")))]
        {
            let mut guard = self.handle.lock().await;
            if self.running.load(Ordering::SeqCst) {
                return Err(ApiError::Invalid("capture is already running".into()));
            }
            let engine_cfg = self
                .shared
                .engine_config
                .read()
                .unwrap()
                .clone()
                .ok_or_else(|| ApiError::Engine("未配置本地推理引擎（模型与运行时库缺失）".into()))?;
            let target = self.target_lang();
            let source_lang = self.source_lang();

            self.shared
                .emit_status(EngineState::Loading, Some("加载 TinyLID / TinyASR / Hy-MT3 模型"));

            let build = {
                let engine_cfg = engine_cfg.clone();
                let source_lang = source_lang.clone();
                let target = target.clone();
                let metrics = self.shared.metrics.clone();
                tokio::task::spawn_blocking(move || -> Result<Pipeline, ApiError> {
                    let cli = engine_cfg
                        .audio_cpp_cli
                        .clone()
                        .filter(|p| p.is_file())
                        .ok_or_else(|| ApiError::Engine("未找到 audio.cpp 运行时 audiocpp_cli.exe（请检查 runtime/audiocpp）".to_string()))?;
                    let models_dir = engine_cfg.models_dir.clone();
                    if !models_dir.is_dir() {
                        return Err(ApiError::Engine(format!("模型目录不存在：{}", models_dir.display())));
                    }
                    let mt_path = engine_cfg
                        .mt_model_path
                        .clone()
                        .filter(|p| p.is_file())
                        .ok_or_else(|| ApiError::Engine("未找到已激活的本地翻译模型文件（请先下载并激活 Hy-MT3）".to_string()))?;
                    let llama_server = engine_cfg
                        .llama_server
                        .clone()
                        .filter(|p| p.is_file())
                        .ok_or_else(|| ApiError::Engine("未找到 llama-server 运行时（请检查 runtime/llama）".to_string()))?;
                    let threads = engine_cfg.threads.max(1);
                    let translator = subtitle_mt::LlamaCppTranslator::load(
                        subtitle_mt::LlamaCppConfig {
                            model_path: mt_path,
                            server_exe: llama_server,
                            threads,
                            backend: "cpu".to_string(),
                            ..Default::default()
                        },
                    )?;
                    let asr_cfg = subtitle_asr::AsrConfig {
                        engine: "tinyasr".to_string(),
                        source_lang: source_lang.clone(),
                        model_id: None,
                        model_path: Some(models_dir.to_string_lossy().to_string()),
                        sample_rate: 16_000,
                    };
                    let mut their = subtitle_asr::TinyAsrEngine::from_paths(
                        cli.clone(),
                        models_dir.clone(),
                        source_lang.clone(),
                        threads,
                    )?;
                    their.load(&asr_cfg)?;
                    let mut mine = subtitle_asr::TinyAsrEngine::from_paths(
                        cli,
                        models_dir,
                        source_lang.clone(),
                        threads,
                    )?;
                    mine.load(&asr_cfg)?;
                    let mut pipeline = Pipeline::with_engines(
                        target,
                        Box::new(their),
                        Box::new(mine),
                        Box::new(translator),
                        metrics,
                    );
                    pipeline.set_source_lang(source_lang);
                    Ok(pipeline)
                })
            };

            let pipeline = match build.await {
                Ok(Ok(p)) => p,
                Ok(Err(e)) => {
                    let msg = e.to_string();
                    self.shared.emit_status(EngineState::Error, Some(&msg));
                    return Err(e);
                }
                Err(e) => {
                    let msg = format!("推理引擎初始化失败：{e}");
                    self.shared.emit_status(EngineState::Error, Some(&msg));
                    return Err(ApiError::Engine(msg));
                }
            };

            let (tx_out, rx_out) = mpsc::channel::<subtitle_audio::AudioChunk>();
            let (tx_mic, rx_mic) = mpsc::channel::<subtitle_audio::AudioChunk>();
            let mut captures: Vec<Box<dyn subtitle_audio::AudioSource>> = Vec::new();
            let mut out_rx = None;
            let mut mic_rx = None;

            if cfg.output_enabled {
                let started = if let Some(path) = std::env::var_os("ECHOSUB_AUDIO_FILE") {
                    let mut cap = subtitle_audio::WavFileAudioSource::new(PathBuf::from(path));
                    cap.start(tx_out).map(|()| {
                        captures.push(Box::new(cap));
                        out_rx = Some(rx_out);
                    })
                } else {
                    let mut cap = subtitle_audio::WasapiLoopbackCapture::new(
                        cfg.output_device.clone(),
                        cfg.output_app.clone(),
                    );
                    cap.start(tx_out).map(|()| {
                        captures.push(Box::new(cap));
                        out_rx = Some(rx_out);
                    })
                };
                if let Err(e) = started {
                    let msg = e.to_string();
                    self.shared.emit_status(EngineState::Error, Some(&msg));
                    return Err(e);
                }
            }
            if cfg.mic_enabled {
                let mut cap = subtitle_audio::WasapiMicCapture::new(cfg.mic_device.clone());
                if let Err(e) = cap.start(tx_mic).map(|()| {
                    captures.push(Box::new(cap));
                    mic_rx = Some(rx_mic);
                }) {
                    for c in captures.iter_mut() {
                        c.stop();
                    }
                    let msg = e.to_string();
                    self.shared.emit_status(EngineState::Error, Some(&msg));
                    return Err(e);
                }
            }

            self.shared.paused.store(false, Ordering::SeqCst);
            *self.shared.detected_lang.write().unwrap() = None;
            self.shared.metrics.set_backend(Some("tinyasr+llama.cpp"));
            self.shared.metrics.set_vram_mb(None);
            *self.cfg.write().unwrap() = Some(cfg.clone());

            let cancel = CancellationToken::new();
            let token = cancel.clone();
            let shared = self.shared.clone();
            let join = std::thread::Builder::new()
                .name("echosub-pipeline".to_string())
                .spawn(move || {
                    run_real_pipeline(shared, pipeline, captures, out_rx, mic_rx, target, source_lang, token);
                })
                .map_err(|e| ApiError::Engine(format!("启动字幕管线线程失败：{e}")))?;
            *guard = Some(RuntimeHandle {
                cancel,
                join: RuntimeJoin::Thread(join),
            });
            self.running.store(true, Ordering::SeqCst);
            self.shared.emit_status(EngineState::Running, None);
            Ok(())
        }

        #[cfg(any(test, feature = "test-support"))]
        {
        let mut guard = self.handle.lock().await;
        if self.running.load(Ordering::SeqCst) {
            return Err(ApiError::Invalid("capture is already running".into()));
        }

        let target = self.target_lang();
        let source_lang = self.source_lang();
        let debounce_ms = self.debounce_ms();

        self.shared.paused.store(false, Ordering::SeqCst);
        *self.shared.detected_lang.write().unwrap() = None;
        self.shared.metrics.set_backend(Some("mock"));
        self.shared.metrics.set_vram_mb(None);
        *self.cfg.write().unwrap() = Some(cfg.clone());

        // Emit Loading before spawning so subscribers see the full transition.
        self.shared.emit_status(
            EngineState::Loading,
            Some("initializing mock engines (MockAsr + MockTranslator)"),
        );

        let cancel = CancellationToken::new();
        let token = cancel.clone();
        let shared = self.shared.clone();
        let join = tokio::spawn(async move {
            run_pipeline(shared, cfg, target, source_lang, debounce_ms, token).await;
        });
        *guard = Some(RuntimeHandle {
            cancel,
            join: RuntimeJoin::Tokio(join),
        });
        self.running.store(true, Ordering::SeqCst);
        self.shared.emit_status(EngineState::Running, None);
        Ok(())
        }
    }

    /// Stop the pipeline, cancel the background task and wait for it to exit.
    /// Idempotent: stopping an idle runtime returns `Ok(())`.
    pub async fn stop(&self) -> Result<(), ApiError> {
        let handle = self.handle.lock().await.take();
        if let Some(handle) = handle {
            handle.cancel.cancel();
            match handle.join {
                RuntimeJoin::Tokio(join) => {
                    let _ = join.await;
                }
                RuntimeJoin::Thread(join) => {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = join.join();
                    })
                    .await;
                }
            }
            self.running.store(false, Ordering::SeqCst);
            self.shared.paused.store(false, Ordering::SeqCst);
            self.shared.metrics.set_backend(None);
            *self.cfg.write().unwrap() = None;
            self.shared.idle_status();
        } else {
            self.running.store(false, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Pause processing. Errors with [`ApiError::Invalid`] when not running.
    pub async fn pause(&self) -> Result<(), ApiError> {
        if !self.is_running() {
            return Err(ApiError::Invalid("capture is not running".into()));
        }
        if self.shared.paused.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        self.shared.emit_status(EngineState::Paused, None);
        Ok(())
    }

    /// Resume a paused pipeline. Errors with [`ApiError::Invalid`] when not running.
    pub async fn resume(&self) -> Result<(), ApiError> {
        if !self.is_running() {
            return Err(ApiError::Invalid("capture is not running".into()));
        }
        if !self.shared.paused.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        self.shared.emit_status(EngineState::Running, None);
        Ok(())
    }

    /// Set the target language by code (e.g. `"zh"`, `"en"`, `"ja"`).
    /// Returns [`ApiError::Invalid`] for unknown codes.
    pub fn set_target_lang(&self, lang: &str) -> Result<(), ApiError> {
        let resolved = Lang::from_code(lang)
            .ok_or_else(|| ApiError::Invalid(format!("unknown target language: {lang}")))?;
        *self.shared.target_lang.write().unwrap() = resolved;
        Ok(())
    }

    /// Set the source language (`None` / `"auto"` = auto detect). Unknown codes
    /// return [`ApiError::Invalid`] and leave the previous value untouched.
    pub fn set_source_lang(&self, lang: Option<&str>) -> Result<(), ApiError> {
        let normalized = match lang.map(str::trim) {
            None | Some("") => None,
            Some(code) if code.eq_ignore_ascii_case("auto") => None,
            Some(code) => {
                let resolved = Lang::from_code(code)
                    .ok_or_else(|| ApiError::Invalid(format!("unknown source language: {code}")))?;
                Some(resolved.code)
            }
        };
        *self.shared.source_lang.write().unwrap() = normalized;
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
async fn run_pipeline(
    shared: Arc<Shared>,
    cfg: CaptureConfig,
    mut target: Lang,
    mut source_lang: Option<String>,
    mut debounce_ms: u64,
    token: CancellationToken,
) {
    let mut pipeline = Pipeline::with_metrics(target.clone(), shared.metrics.clone());
    pipeline.set_source_lang(source_lang.clone());
    let mut debouncer = SubtitleDebouncer::new(debounce_ms);
    let mut driver = DemoDriver::new();
    let enabled = [cfg.output_enabled, cfg.mic_enabled];
    let started = Instant::now();

    let mut ticker = tokio::time::interval(Duration::from_millis(RUNTIME_TICK_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker.tick().await; // consume the immediate first tick

    loop {
        tokio::select! {
            _ = token.cancelled() => break,
            _ = ticker.tick() => {
                if shared.paused.load(Ordering::SeqCst) {
                    continue;
                }

                // Pick up runtime setting changes (cheap, lock held briefly).
                let latest_target = shared.target_lang.read().unwrap().clone();
                if latest_target != target {
                    target = latest_target;
                    pipeline.set_target_lang(target.clone());
                }
                let latest_source = shared.source_lang.read().unwrap().clone();
                if latest_source != source_lang {
                    source_lang = latest_source;
                    pipeline.set_source_lang(source_lang.clone());
                }
                let latest_debounce = *shared.debounce_ms.read().unwrap();
                if latest_debounce != debounce_ms {
                    debounce_ms = latest_debounce;
                    debouncer.set_interval_ms(debounce_ms);
                }

                let now_ms = started.elapsed().as_millis() as u64;
                for sub in debouncer.flush_due(now_ms) {
                    shared.bus.emit(AppEvent::Subtitle(sub));
                }

                // Demo audio source: one synthetic chunk per tick.
                let (speaker, samples, _ts_ms) = driver.next_chunk();
                if !enabled[speaker.index()] {
                    continue;
                }

                let level = subtitle_audio::rms(&samples).clamp(0.0, 1.0);
                let source = match speaker {
                    Speaker::Their => "output",
                    Speaker::Mine => "mic",
                };
                shared.bus.emit(AppEvent::AudioLevel(AudioLevelEvent {
                    source: source.to_string(),
                    level,
                }));

                match pipeline.feed(speaker, &samples, Instant::now()) {
                    Ok(subs) => {
                        for sub in subs {
                            let lang_code = sub.lang.clone();
                            for ready in debouncer.push(sub, now_ms) {
                                shared.bus.emit(AppEvent::Subtitle(ready));
                            }
                            if let Some(code) = lang_code {
                                let confidence = if source_lang.is_some() { 1.0 } else { 0.9 };
                                shared.update_detected_lang(&code, confidence);
                            }
                        }
                    }
                    Err(err) => {
                        shared.bus.emit(AppEvent::Toast(ToastEvent {
                            level: "error".into(),
                            title: "翻译失败".into(),
                            message: Some(err.to_string()),
                        }));
                    }
                }
            }
        }
    }
}


#[cfg(not(any(test, feature = "test-support")))]
fn speaker_source(speaker: subtitle_protocol::Speaker) -> &'static str {
    match speaker {
        subtitle_protocol::Speaker::Their => "output",
        subtitle_protocol::Speaker::Mine => "mic",
    }
}

#[cfg(not(any(test, feature = "test-support")))]
#[allow(clippy::too_many_arguments)]
fn run_real_pipeline(
    shared: Arc<Shared>,
    mut pipeline: Pipeline,
    mut captures: Vec<Box<dyn subtitle_audio::AudioSource>>,
    out_rx: Option<mpsc::Receiver<subtitle_audio::AudioChunk>>,
    mic_rx: Option<mpsc::Receiver<subtitle_audio::AudioChunk>>,
    mut target: Lang,
    mut source_lang: Option<String>,
    token: CancellationToken,
) {
    use std::time::{Duration, Instant};
    use subtitle_protocol::{AudioLevelEvent, Speaker, ToastEvent};

    let mut last_level_emit = Instant::now();
    let mut last_lang: Option<(String, bool)> = None;

    loop {
        if token.is_cancelled() {
            break;
        }
        if shared.paused.load(Ordering::SeqCst) {
            if let Some(rx) = &out_rx {
                while rx.try_recv().is_ok() {}
            }
            if let Some(rx) = &mic_rx {
                while rx.try_recv().is_ok() {}
            }
            std::thread::sleep(Duration::from_millis(15));
            continue;
        }

        let latest_target = shared.target_lang.read().unwrap().clone();
        if latest_target != target {
            target = latest_target;
            pipeline.set_target_lang(target.clone());
        }
        let latest_source = shared.source_lang.read().unwrap().clone();
        if latest_source != source_lang {
            source_lang = latest_source;
            pipeline.set_source_lang(source_lang.clone());
        }

        let mut any = false;
        let lanes: [(Speaker, &Option<mpsc::Receiver<subtitle_audio::AudioChunk>>); 2] = [
            (Speaker::Their, &out_rx),
            (Speaker::Mine, &mic_rx),
        ];
        for (speaker, rx_opt) in lanes {
            let Some(rx) = rx_opt else { continue };
            // Drain queued chunks. Keep up to 5 s of audio so a blocking partial
            // inference never drops the tail of a short utterance; only an
            // extreme backlog is trimmed.
            let mut queued = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(chunk) => queued.push(chunk),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
            if queued.len() > 250 {
                queued.drain(..queued.len() - 250);
            }
            for chunk in queued {
                if token.is_cancelled() || shared.paused.load(Ordering::SeqCst) {
                    break;
                }
                any = true;
                if last_level_emit.elapsed() >= Duration::from_millis(50) {
                    last_level_emit = Instant::now();
                    let level = subtitle_audio::rms(&chunk.samples).clamp(0.0, 1.0);
                    shared.bus.emit(AppEvent::AudioLevel(AudioLevelEvent {
                        source: speaker_source(speaker).to_string(),
                        level,
                    }));
                }
                match pipeline.feed(speaker, &chunk.samples, Instant::now()) {
                    Ok(subs) => {
                        for sub in subs {
                            shared.bus.emit(AppEvent::Subtitle(sub));
                        }
                    }
                    Err(err) => {
                        shared.bus.emit(AppEvent::Toast(ToastEvent {
                            level: "error".into(),
                            title: "字幕翻译失败".into(),
                            message: Some(err.to_string()),
                        }));
                    }
                }
            }
        }

        if let Some((code, conf, pack_available)) = pipeline.detected_language() {
            let key = (code.clone(), pack_available);
            if last_lang.as_ref() != Some(&key) {
                last_lang = Some(key);
                shared.emit_detected_lang(&code, conf, pack_available);
            }
        }

        if !any {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    for speaker in [Speaker::Their, Speaker::Mine] {
        if let Ok(subs) = pipeline.finish(speaker) {
            for sub in subs {
                shared.bus.emit(AppEvent::Subtitle(sub));
            }
        }
    }
    for c in captures.iter_mut() {
        c.stop();
    }
    shared.metrics.set_backend(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use subtitle_protocol::Subtitle;

    async fn wait_for_status(
        rx: &mut broadcast::Receiver<AppEvent>,
        want: EngineState,
    ) -> EngineStatus {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let ev = tokio::time::timeout(remaining, rx.recv())
                .await
                .unwrap_or_else(|_| panic!("timed out waiting for {want:?}"))
                .expect("bus open");
            if let AppEvent::EngineStatus(s) = ev {
                if s.state == want {
                    return s;
                }
            }
        }
    }

    async fn wait_for_subtitle(
        rx: &mut broadcast::Receiver<AppEvent>,
        total: Duration,
    ) -> Subtitle {
        crate::test_support::next_subtitle(rx, total)
            .await
            .expect("timed out waiting for a subtitle")
    }

    #[tokio::test]
    async fn start_stop_lifecycle_emits_engine_status() {
        let rt = CoreRuntime::new();
        let mut rx = rt.subscribe();
        assert!(!rt.is_running());
        assert_eq!(rt.state(), EngineState::Idle);

        let cfg = CaptureConfig::default(); // output only
        rt.start(cfg.clone()).await.unwrap();
        assert!(rt.is_running());
        assert_eq!(rt.state(), EngineState::Running);
        assert_eq!(rt.capture_config(), Some(cfg.clone()));

        // Loading then Running are emitted synchronously by start().
        let loading = rx.try_recv().expect("loading event");
        assert!(
            matches!(&loading, AppEvent::EngineStatus(s) if s.state == EngineState::Loading && s.backend.as_deref() == Some("mock") && s.model_id.as_deref() == Some(MOCK_MODEL_ID))
        );
        let running = rx.try_recv().expect("running event");
        assert!(matches!(&running, AppEvent::EngineStatus(s) if s.state == EngineState::Running));
        assert_eq!(rt.metrics().backend.as_deref(), Some("mock"));

        // Starting twice is rejected.
        assert!(matches!(rt.start(cfg).await, Err(ApiError::Invalid(_))));

        rt.stop().await.unwrap();
        assert!(!rt.is_running());
        assert_eq!(rt.state(), EngineState::Idle);
        assert_eq!(rt.capture_config(), None);
        assert_eq!(rt.metrics().backend, None);

        // Idle event was emitted on stop.
        let mut saw_idle = false;
        while let Ok(ev) = rx.try_recv() {
            if let AppEvent::EngineStatus(s) = ev {
                if s.state == EngineState::Idle {
                    saw_idle = true;
                }
            }
        }
        assert!(saw_idle, "stop must emit engine_status idle");

        // Stopping again is idempotent.
        rt.stop().await.unwrap();
        assert!(!rt.is_running());
    }

    #[tokio::test]
    async fn start_rejects_no_sources_and_idle_controls_error() {
        let rt = CoreRuntime::new();
        let cfg = CaptureConfig {
            output_enabled: false,
            mic_enabled: false,
            ..CaptureConfig::default()
        };
        assert!(matches!(rt.start(cfg).await, Err(ApiError::Invalid(_))));
        assert!(!rt.is_running());
        assert!(matches!(rt.pause().await, Err(ApiError::Invalid(_))));
        assert!(matches!(rt.resume().await, Err(ApiError::Invalid(_))));
        // Stop on idle is fine.
        rt.stop().await.unwrap();
    }

    #[tokio::test]
    async fn pause_and_resume_toggle_engine_status() {
        let rt = CoreRuntime::new();
        let mut rx = rt.subscribe();
        rt.start(CaptureConfig::default()).await.unwrap();

        rt.pause().await.unwrap();
        assert!(rt.is_paused());
        assert_eq!(rt.state(), EngineState::Paused);
        let paused = wait_for_status(&mut rx, EngineState::Paused).await;
        assert_eq!(paused.state, EngineState::Paused);
        // Pausing twice is a no-op.
        rt.pause().await.unwrap();
        rt.resume().await.unwrap();
        assert!(!rt.is_paused());
        assert_eq!(rt.state(), EngineState::Running);
        let running = wait_for_status(&mut rx, EngineState::Running).await;
        assert_eq!(running.state, EngineState::Running);
        // Resuming when not paused is a no-op.
        rt.resume().await.unwrap();

        rt.stop().await.unwrap();
    }

    #[test]
    fn language_setters_validate_and_normalize() {
        let rt = CoreRuntime::new();
        assert_eq!(rt.target_lang().code, "zh");
        rt.set_target_lang("ja").unwrap();
        assert_eq!(rt.target_lang().code, "ja");
        assert_eq!(rt.target_lang().zh_name(), "日语");
        rt.set_target_lang("zh_tw").unwrap();
        assert_eq!(rt.target_lang().code, "zh-TW");
        assert!(matches!(
            rt.set_target_lang("xx"),
            Err(ApiError::Invalid(_))
        ));
        assert_eq!(
            rt.target_lang().code,
            "zh-TW",
            "invalid input leaves state unchanged"
        );

        assert_eq!(rt.source_lang(), None);
        rt.set_source_lang(Some("en")).unwrap();
        assert_eq!(rt.source_lang().as_deref(), Some("en"));
        rt.set_source_lang(Some("EN")).unwrap();
        assert_eq!(rt.source_lang().as_deref(), Some("en"));
        rt.set_source_lang(Some("auto")).unwrap();
        assert_eq!(rt.source_lang(), None);
        rt.set_target_lang("ja").unwrap();
        rt.set_source_lang(Some("fr")).unwrap();
        assert!(matches!(
            rt.set_source_lang(Some("zz")),
            Err(ApiError::Invalid(_))
        ));
        assert_eq!(
            rt.source_lang().as_deref(),
            Some("fr"),
            "invalid input leaves state unchanged"
        );
        rt.set_source_lang(None).unwrap();
        assert_eq!(rt.source_lang(), None);
        rt.set_source_lang(Some("")).unwrap();
        assert_eq!(rt.source_lang(), None);
    }

    #[test]
    fn debounce_is_clamped_to_architecture_range() {
        let rt = CoreRuntime::new();
        assert_eq!(rt.debounce_ms(), 200);
        rt.set_debounce_ms(10);
        assert_eq!(rt.debounce_ms(), 150);
        rt.set_debounce_ms(999);
        assert_eq!(rt.debounce_ms(), 250);
        rt.set_debounce_ms(180);
        assert_eq!(rt.debounce_ms(), 180);
    }

    #[test]
    fn runtime_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<CoreRuntime>();
        assert_eq!(CoreRuntime::demo_config().mic_enabled, true);
    }

    #[tokio::test]
    async fn runtime_streams_demo_subtitles_for_both_speakers() {
        let rt = CoreRuntime::new();
        let mut rx = rt.subscribe();
        rt.start(CoreRuntime::demo_config()).await.unwrap();

        let mut their_partial = false;
        let mut their_final = false;
        let mut mine_partial = false;
        let mut mine_final = false;
        let mut audio_output = false;
        let mut audio_mic = false;
        let mut detected = false;
        let mut max_utterance = 0u64;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !(their_partial && their_final && mine_partial && mine_final) {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "timed out: their=({their_partial},{their_final}) mine=({mine_partial},{mine_final})"
            );
            let ev = tokio::time::timeout(remaining, rx.recv())
                .await
                .expect("timed out waiting for events")
                .expect("bus open");
            match ev {
                AppEvent::Subtitle(s) => {
                    max_utterance = max_utterance.max(s.utterance_id);
                    assert!(
                        s.text.starts_with("〔中文〕"),
                        "unexpected text: {}",
                        s.text
                    );
                    assert!(s.latency_ms.is_some(), "latency must be filled");
                    assert!(s.lang.is_some(), "lang must be filled");
                    match (s.speaker, s.is_final) {
                        (Speaker::Their, false) => their_partial = true,
                        (Speaker::Their, true) => {
                            their_final = true;
                            assert!(
                                s.text.ends_with('.') || s.text.ends_with('。'),
                                "final text is punctuated: {}",
                                s.text
                            );
                            assert!(s.lcp >= 0.99, "final keeps the partial prefix: {}", s.lcp);
                        }
                        (Speaker::Mine, false) => mine_partial = true,
                        (Speaker::Mine, true) => {
                            mine_final = true;
                            assert!(
                                s.text.ends_with('。'),
                                "final zh text is punctuated: {}",
                                s.text
                            );
                        }
                    }
                }
                AppEvent::AudioLevel(l) => {
                    assert!(l.level >= 0.0 && l.level <= 1.0);
                    if l.source == "output" {
                        audio_output = true;
                    } else if l.source == "mic" {
                        audio_mic = true;
                    }
                }
                AppEvent::DetectedLang(d) => {
                    assert!(!d.lang.is_empty());
                    detected = true;
                }
                _ => {}
            }
        }

        let snap = rt.metrics();
        assert!(audio_output, "output audio level events expected");
        assert!(audio_mic, "mic audio level events expected");
        assert!(detected, "detected_lang event expected");
        assert!(max_utterance >= 1);
        assert!(snap.lcp > 0.0, "lcp stats recorded: {snap:?}");
        assert!(snap.prefix_hit_rate > 0.0, "prefix hits recorded: {snap:?}");
        assert_eq!(snap.backend.as_deref(), Some("mock"));
        assert_eq!(snap.vram_mb, None);

        rt.stop().await.unwrap();
        assert!(!rt.is_running());
    }

    #[tokio::test]
    async fn pause_suspends_subtitles_and_resume_continues() {
        let rt = CoreRuntime::new();
        let mut rx = rt.subscribe();
        rt.start(CaptureConfig::default()).await.unwrap(); // output only

        let first = wait_for_subtitle(&mut rx, Duration::from_secs(5)).await;
        assert_eq!(first.speaker, Speaker::Their);
        assert!(!first.is_final);

        rt.pause().await.unwrap();
        // Let any in-flight tick finish, then drain everything buffered.
        tokio::time::sleep(Duration::from_millis(150)).await;
        while rx.try_recv().is_ok() {}

        // While paused (> 3 ticks) no subtitles must be emitted.
        tokio::time::sleep(Duration::from_millis(350)).await;
        let mut subs_while_paused = 0;
        while let Ok(ev) = rx.try_recv() {
            if let AppEvent::Subtitle(_) = ev {
                subs_while_paused += 1;
            }
        }
        assert_eq!(subs_while_paused, 0, "no subtitles while paused");

        rt.resume().await.unwrap();
        let next = wait_for_subtitle(&mut rx, Duration::from_secs(4)).await;
        assert_eq!(next.speaker, Speaker::Their);
        rt.stop().await.unwrap();
    }

    #[tokio::test]
    async fn changing_target_lang_mid_run_affects_next_subtitles() {
        let rt = CoreRuntime::new();
        let mut rx = rt.subscribe();
        rt.start(CaptureConfig::default()).await.unwrap();
        let first = wait_for_subtitle(&mut rx, Duration::from_secs(5)).await;
        assert!(first.text.starts_with("〔中文〕"));

        rt.set_target_lang("en").unwrap();
        // The currently open utterance keeps its previous translation as
        // `previous_translation`; after its final, the next utterances use the
        // new target. Collect until we see a text tagged with the new language
        // in a fresh utterance.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        let mut saw_en = false;
        while tokio::time::Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(remaining, rx.recv()).await {
                Ok(Ok(AppEvent::Subtitle(s))) => {
                    if s.text.starts_with("〔英语〕") {
                        saw_en = true;
                        break;
                    }
                }
                Ok(Ok(_)) => {}
                _ => break,
            }
        }
        assert!(
            saw_en,
            "subtitles after switching target must use the new language"
        );
        assert_eq!(rt.target_lang().code, "en");
        rt.stop().await.unwrap();
    }
}
