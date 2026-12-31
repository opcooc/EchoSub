//! Remote-only model manifest + region-aware downloader.
//!
//! Every model / language pack / TinyLID model is downloaded at runtime from
//! the network (nothing is bundled in the installer). Two download regions
//! are supported:
//!
//! - **global**: HuggingFace (`https://huggingface.co/...`) first, then
//!   ModelScope (if mirrored there), then the HF mirror.
//! - **cn**: ModelScope (`https://modelscope.cn/...`) first, then the HF
//!   mirror (`https://hf-mirror.com/...`, derived from the HuggingFace URL),
//!   then HuggingFace direct.
//!
//! The manifest lives at `models/models.json` (schema v2) and can be
//! overridden at runtime with the `ECHOSUB_MODELS_MANIFEST` environment
//! variable (used by tests and for manifest hot-updates).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use subtitle_protocol::{ApiError, ModelInfo, ModelProgressEvent};

use crate::errors::{invalid, not_found, ApiResult};
use crate::events;
use crate::state::AppState;

/// Embedded copy of `models/models.json` (schema v2).
pub const EMBEDDED_MANIFEST: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../models/models.json"
));

/// One model's source URLs. `modelscope` is optional (some upstreams are only
/// on HuggingFace; in China those fall back to the HF mirror).
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelSources {
    #[serde(default)]
    pub huggingface: Option<String>,
    #[serde(default)]
    pub modelscope: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestModel {
    pub id: String,
    /// `"mt"` | `"asr"` | `"langpack"` | `"langid"`.
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub quantization: Option<String>,
    pub file_name: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub runtime: String,
    #[serde(default)]
    pub license: String,
    /// Default *selected* model (download is still required remotely).
    #[serde(default)]
    pub default_active: bool,
    pub sources: ModelSources,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestFile {
    models: Vec<ManifestModel>,
}

/// Parse a manifest JSON document (schema v2).
pub fn parse_manifest(json: &str) -> Result<Vec<ManifestModel>, ApiError> {
    let file: ManifestFile = serde_json::from_str(json)
        .map_err(|e| ApiError::Invalid(format!("invalid models manifest: {e}")))?;
    Ok(file.models)
}

/// The active manifest: `ECHOSUB_MODELS_MANIFEST` (path) if set, otherwise the
/// embedded `models/models.json`.
pub fn manifest() -> &'static [ManifestModel] {
    static MANIFEST: OnceLock<Vec<ManifestModel>> = OnceLock::new();
    MANIFEST.get_or_init(|| {
        let override_raw = std::env::var("ECHOSUB_MODELS_MANIFEST")
            .ok()
            .and_then(|p| std::fs::read_to_string(&p).ok());
        let raw = override_raw.as_deref().unwrap_or(EMBEDDED_MANIFEST);
        match parse_manifest(raw) {
            Ok(models) => models,
            Err(err) => {
                log::error!("failed to parse models manifest: {err}");
                Vec::new()
            }
        }
    })
}

pub fn find(id: &str) -> Option<&'static ManifestModel> {
    manifest().iter().find(|m| m.id == id)
}

pub fn all() -> &'static [ManifestModel] {
    manifest()
}

/// Local destination for a manifest model: `<models_dir>/<fileName>`.
pub fn target_path(models_dir: &Path, m: &ManifestModel) -> PathBuf {
    models_dir.join(&m.file_name)
}

/// Partial file used for resumable downloads: `<target>.part`.
pub fn part_path(target: &Path) -> PathBuf {
    let mut os = target.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn is_legacy_id(id: &str) -> bool {
    id.starts_with("tinyasr-langpack-")
        || matches!(
            id,
            "hy-mt3-streamrevise-q8_0"
                | "qwen3-asr-0.6b-q4_k_m"
                | "qwen3-asr-1.7b-q4_k_m"
                | "qwen2.5-1.5b-instruct-q4_k_m"
        )
}

fn manifest_info(m: &ManifestModel) -> ModelInfo {
    ModelInfo {
        id: m.id.clone(),
        kind: m.kind.clone(),
        name: m.name.clone(),
        size_bytes: m.size_bytes,
        state: "not_downloaded".to_string(),
        progress: 0.0,
        path: None,
        sha256: if m.sha256.is_empty() {
            None
        } else {
            Some(m.sha256.clone())
        },
        is_active: false,
        quantization: m.quantization.clone(),
        description: if m.description.is_empty() {
            None
        } else {
            Some(m.description.clone())
        },
        speed: None,
    }
}

/// SHA256 of a local file (streaming, 64 KiB buffer).
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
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

/// Verify a downloaded manifest model file: exact size and (when present)
/// upstream SHA256. Used before a model is activated / loaded so a download
/// is genuinely usable only when intact.
pub fn verify_model_file(models_dir: &Path, m: &ManifestModel) -> Result<(), String> {
    let target = target_path(models_dir, m);
    let md = std::fs::metadata(&target)
        .map_err(|_| format!("模型文件不存在：{}", target.display()))?;
    if !md.is_file() {
        return Err(format!("模型路径不是文件：{}", target.display()));
    }
    if m.size_bytes > 0 && md.len() != m.size_bytes {
        return Err(format!(
            "模型文件大小不符（{} != {}），请重新下载",
            md.len(),
            m.size_bytes
        ));
    }
    if !m.sha256.trim().is_empty() {
        let digest = sha256_file(&target).map_err(|e| format!("无法校验模型文件：{e}"))?;
        if !digest.eq_ignore_ascii_case(m.sha256.trim()) {
            return Err("模型文件 SHA256 校验失败，请重新下载".to_string());
        }
    }
    Ok(())
}

fn file_matches_size(path: &Path, m: &ManifestModel) -> bool {
    std::fs::metadata(path)
        .map(|md| md.is_file() && m.size_bytes > 0 && md.len() == m.size_bytes)
        .unwrap_or(false)
}

/// Region for model downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Cn,
    Global,
}

/// Pure auto-detection helper: Chinese locale or UTC+5..+9 → China region.
pub fn auto_region(offset_minutes: i32, locale: Option<&str>) -> Region {
    if let Some(loc) = locale {
        let l = loc.to_ascii_lowercase();
        if l.starts_with("zh-cn")
            || l.starts_with("zh_cn")
            || l.starts_with("zh-hans")
            || l.starts_with("zh-sg")
        {
            return Region::Cn;
        }
    }
    if (300..=540).contains(&offset_minutes) {
        Region::Cn
    } else {
        Region::Global
    }
}

fn detect_auto_region() -> Region {
    for key in ["ECHOSUB_DOWNLOAD_REGION", "ECHOSUB_REGION"] {
        if let Ok(v) = std::env::var(key) {
            match v.trim().to_ascii_lowercase().as_str() {
                "cn" | "china" | "domestic" => return Region::Cn,
                "global" | "intl" | "international" | "overseas" => return Region::Global,
                _ => {}
            }
        }
    }
    let locale = std::env::var("LC_ALL")
        .ok()
        .or_else(|| std::env::var("LC_MESSAGES").ok())
        .or_else(|| std::env::var("LANG").ok());
    let offset_minutes = chrono::Local::now().offset().local_minus_utc() / 60;
    auto_region(offset_minutes, locale.as_deref())
}

/// Resolve the effective region from the `downloadRegion` setting.
pub fn resolve_region(setting: &str) -> Region {
    match setting.trim().to_ascii_lowercase().as_str() {
        "cn" | "china" | "domestic" => Region::Cn,
        "global" | "intl" | "international" | "overseas" => Region::Global,
        _ => detect_auto_region(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadCandidate {
    /// `"huggingface"` | `"modelscope"` | `"hf-mirror"`
    pub source: &'static str,
    pub url: String,
}

/// Derive the China HuggingFace mirror URL from an `huggingface.co` URL.
pub fn hf_mirror_url(url: &str) -> Option<String> {
    url.strip_prefix("https://huggingface.co/")
        .map(|rest| format!("https://hf-mirror.com/{rest}"))
}

/// Ordered download candidates for a model in a region.
///
/// - global: huggingface → modelscope → hf-mirror
/// - cn:     modelscope → hf-mirror → huggingface
pub fn candidates(m: &ManifestModel, region: Region) -> Vec<DownloadCandidate> {
    let hf = m
        .sources
        .huggingface
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|u| DownloadCandidate {
            source: "huggingface",
            url: u.to_string(),
        });
    let ms = m
        .sources
        .modelscope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|u| DownloadCandidate {
            source: "modelscope",
            url: u.to_string(),
        });
    let mirror = m
        .sources
        .huggingface
        .as_deref()
        .and_then(hf_mirror_url)
        .map(|u| DownloadCandidate {
            source: "hf-mirror",
            url: u,
        });
    let order: &[&str] = match region {
        Region::Global => &["huggingface", "modelscope", "hf-mirror"],
        Region::Cn => &["modelscope", "hf-mirror", "huggingface"],
    };
    let mut out: Vec<DownloadCandidate> = Vec::new();
    for source in order {
        let cand = match *source {
            "huggingface" => hf.clone(),
            "modelscope" => ms.clone(),
            "hf-mirror" => mirror.clone(),
            _ => None,
        };
        if let Some(c) = cand {
            if !out.iter().any(|x| x.url == c.url) {
                out.push(c);
            }
        }
    }
    out
}

fn source_label(source: &str) -> &'static str {
    match source {
        "huggingface" => "Hugging Face",
        "modelscope" => "ModelScope",
        "hf-mirror" => "HF 镜像",
        _ => "其他",
    }
}

/// Merge the manifest with models persisted in SQLite. All manifest models
/// default to `not_downloaded` — nothing is pre-installed.
pub fn effective_models(state: &AppState) -> ApiResult<Vec<ModelInfo>> {
    let stored = state.storage.list_models()?;
    let models_dir = &state.paths.models;
    let settings = state.settings_snapshot();

    let live: HashSet<String> = state.downloads().keys().cloned().collect();

    let mut normalized: Vec<ModelInfo> = stored
        .into_iter()
        .map(|mut m| {
            if (m.state == "downloading" || m.state == "verifying") && !live.contains(&m.id) {
                m.state = "paused".to_string();
                m.speed = None;
            }
            m
        })
        .collect();

    // Validate stored "downloaded" rows against the actual files on disk.
    for s in normalized.iter_mut() {
        if let Some(m) = find(&s.id) {
            if s.state == "downloaded" {
                let target = target_path(models_dir, m);
                if !file_matches_size(&target, m) {
                    s.state = "not_downloaded".to_string();
                    s.progress = 0.0;
                    s.path = None;
                    s.speed = None;
                    s.is_active = false;
                } else {
                    s.path = Some(target.to_string_lossy().to_string());
                }
            }
        }
    }

    let active_by_kind: std::collections::HashMap<String, String> = normalized
        .iter()
        .filter(|m| m.is_active && m.state == "downloaded")
        .map(|m| (m.kind.clone(), m.id.clone()))
        .collect();

    let mut out: Vec<ModelInfo> = Vec::with_capacity(manifest().len() + normalized.len());
    let mut seen: HashSet<String> = HashSet::new();

    for m in manifest() {
        seen.insert(m.id.clone());
        let mut info = manifest_info(m);
        if let Some(s) = normalized.iter().find(|x| x.id == m.id) {
            info.state = s.state.clone();
            info.progress = s.progress;
            info.speed = s.speed;
            info.is_active = s.is_active;
            info.path = s.path.clone();
            if !s.name.is_empty() && s.name != m.id {
                info.name = s.name.clone();
            }
        }
        if info.state == "downloaded" {
            let target = target_path(models_dir, m);
            info.path = Some(target.to_string_lossy().to_string());
        } else {
            // A file placed in the app models dir (e.g. by scripts/bootstrap or
            // a previous manual download) is adopted automatically when its
            // exact size matches the manifest. Activation/load verifies SHA256.
            let target = target_path(models_dir, m);
            if file_matches_size(&target, m) {
                info.state = "downloaded".to_string();
                info.progress = 1.0;
                info.speed = None;
                info.path = Some(target.to_string_lossy().to_string());
            }
        }
        // Activation rules: at most one active model per functional kind.
        if matches!(m.kind.as_str(), "mt" | "asr") {
            if let Some(active_id) = active_by_kind.get(&m.kind) {
                info.is_active = active_id == &m.id;
            } else if m.kind == "mt"
                && info.state == "downloaded"
                && m.id == settings.local_model_id
            {
                info.is_active = true;
            } else {
                info.is_active = false;
            }
        } else {
            info.is_active = false;
        }
        out.push(info);
    }

    for s in normalized {
        if !seen.contains(&s.id) && !is_legacy_id(&s.id) {
            // Only real imported models (valid non-empty local file) are listed;
            // stale non-manifest rows / tombstones are ignored.
            if s.state != "downloaded" {
                continue;
            }
            let valid = s
                .path
                .as_deref()
                .map(|p| std::fs::metadata(p).map(|md| md.is_file() && md.len() > 0).unwrap_or(false))
                .unwrap_or(false);
            if !valid {
                continue;
            }
            out.push(s);
        }
    }
    Ok(out)
}

/// Required remote models that are still missing. The installer bundles no
/// models, so capture cannot start until the user downloads them:
/// TinyLID (langid), at least one TinyASR GGUF language pack, and the
/// selected local MT model (when the local engine is active).
pub fn missing_required(state: &AppState) -> Vec<String> {
    let settings = state.settings_snapshot();
    let models = effective_models(state).unwrap_or_default();
    let downloaded = |pred: &dyn Fn(&ModelInfo) -> bool| {
        models.iter().any(|m| m.state == "downloaded" && pred(m))
    };
    let mut missing: Vec<String> = Vec::new();
    if manifest().iter().any(|m| m.kind == "langid") && !downloaded(&|m| m.kind == "langid") {
        missing.push("TinyLID 语种识别模型（78 语种）".to_string());
    }
    if manifest().iter().any(|m| m.kind == "langpack") && !downloaded(&|m| m.kind == "langpack") {
        missing.push("TinyASR GGUF 语言包".to_string());
    }
    if settings.engine_type == "local" && manifest().iter().any(|m| m.kind == "mt") {
        let selected = models
            .iter()
            .find(|m| m.kind == "mt" && m.id == settings.local_model_id)
            .or_else(|| models.iter().find(|m| m.kind == "mt"));
        if selected.map(|m| m.state != "downloaded").unwrap_or(true) {
            missing.push("翻译模型".to_string());
        }
    }
    missing
}

pub fn find_effective_model(state: &AppState, id: &str) -> ApiResult<ModelInfo> {
    effective_models(state)?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| not_found(format!("未找到模型：{id}")))
}

/// Startup reconciliation:
/// - reset manifest rows whose `downloaded` state has no matching file,
/// - mark interrupted `downloading` rows as `paused`,
/// - drop legacy demo rows from earlier builds (zero-byte placeholders etc.).
pub fn reconcile_stored_models(state: &AppState) -> ApiResult<()> {
    let models_dir = &state.paths.models;
    let rows = state.storage.list_models()?;
    for row in rows {
        if let Some(m) = find(&row.id) {
            match row.state.as_str() {
                "downloaded" => {
                    let target = target_path(models_dir, m);
                    if !file_matches_size(&target, m) {
                        let mut reset = row.clone();
                        reset.state = "not_downloaded".to_string();
                        reset.progress = 0.0;
                        reset.path = None;
                        reset.sha256 = None;
                        reset.is_active = false;
                        reset.speed = None;
                        let _ = state.storage.upsert_model(&reset);
                        if let Ok(md) = std::fs::metadata(&target) {
                            if md.len() == 0 {
                                let _ = std::fs::remove_file(&target);
                            }
                        }
                    }
                }
                "downloading" | "verifying" => {
                    let mut paused = row.clone();
                    paused.state = "paused".to_string();
                    paused.speed = None;
                    let _ = state.storage.upsert_model(&paused);
                }
                _ => {}
            }
        } else if is_legacy_id(&row.id) {
            let _ = state.storage.delete_model(&row.id);
        } else if row.state != "downloaded" {
            // Stale non-manifest row / tombstone from an older manifest.
            let _ = state.storage.delete_model(&row.id);
        } else {
            let valid = row
                .path
                .as_deref()
                .map(|p| std::fs::metadata(p).map(|md| md.is_file() && md.len() > 0).unwrap_or(false))
                .unwrap_or(false);
            if !valid {
                let _ = state.storage.delete_model(&row.id);
            }
        }
    }
    // Auto-adopt files placed directly into the models dir (size-verified).
    for m in manifest() {
        let target = target_path(models_dir, m);
        if !file_matches_size(&target, m) {
            continue;
        }
        let already = state
            .storage
            .get_model(&m.id)
            .ok()
            .flatten()
            .map(|r| r.state == "downloaded")
            .unwrap_or(false);
        if !already {
            let mut rec = manifest_info(m);
            rec.state = "downloaded".to_string();
            rec.progress = 1.0;
            rec.path = Some(target.to_string_lossy().to_string());
            let _ = state.storage.upsert_model(&rec);
        }
    }
    Ok(())
}

fn emit_progress(
    app: &AppHandle,
    kind: &str,
    id: &str,
    state_name: &str,
    progress: f32,
    speed: Option<f64>,
    message: Option<String>,
) {
    events::model_progress(
        app,
        &ModelProgressEvent {
            kind: kind.to_string(),
            id: id.to_string(),
            progress,
            speed,
            state: state_name.to_string(),
            message,
        },
    );
}

/// Start (or resume) a real remote download for a manifest model.
pub fn start_download(app: &AppHandle, state: &AppState, kind: &str, id: &str) -> ApiResult<()> {
    let m = find(id).ok_or_else(|| not_found(format!("未找到模型：{id}")))?;
    let requested_kind = kind.trim();
    if !requested_kind.is_empty() && requested_kind != m.kind {
        return Err(invalid(format!(
            "模型 {id} 的类型是 {}，与请求的 {requested_kind} 不一致",
            m.kind
        )));
    }
    if state.downloads().contains_key(id) {
        return Ok(());
    }

    let target = target_path(&state.paths.models, m);
    if let Some(stored) = state.storage.get_model(id)? {
        if stored.state == "downloaded" && file_matches_size(&target, m) {
            emit_progress(app, &m.kind, &m.id, "done", 1.0, None, None);
            return Ok(());
        }
    }

    let token = CancellationToken::new();
    state.downloads().insert(id.to_string(), token.clone());

    let mut record = manifest_info(m);
    record.state = "downloading".to_string();
    record.progress = 0.0;
    record.path = None;
    record.speed = None;
    let _ = state.storage.upsert_model(&record);

    let app_handle = app.clone();
    let model = m.clone();
    tauri::async_runtime::spawn(async move {
        run_download(app_handle, model, token).await;
    });
    Ok(())
}

enum CandidateOutcome {
    Done(&'static str),
    Paused,
    Failed(String),
}

async fn run_download(app: AppHandle, m: ManifestModel, token: CancellationToken) {
    let state = app.state::<AppState>();
    let models_dir = state.paths.models.clone();
    let target = target_path(&models_dir, &m);
    let part = part_path(&target);
    if let Err(err) = tokio::fs::create_dir_all(&models_dir).await {
        finish_error(&app, &m, &part, format!("无法创建模型目录：{err}")).await;
        return;
    }

    let region = resolve_region(&state.settings_snapshot().download_region);
    let candidates = candidates(&m, region);
    if candidates.is_empty() {
        finish_error(&app, &m, &part, "清单中没有可用的下载地址".to_string()).await;
        return;
    }
    log::info!(
        "downloading {} from {:?} (region {:?})",
        m.id,
        candidates.iter().map(|c| (c.source, &c.url)).collect::<Vec<_>>(),
        region
    );

    let client = match reqwest::Client::builder()
        .user_agent(format!("EchoSub/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            finish_error(&app, &m, &part, format!("HTTP 客户端初始化失败：{err}")).await;
            return;
        }
    };

    let mut last_err = String::from("下载失败");
    for cand in &candidates {
        if token.is_cancelled() {
            handle_pause(&app, &m, &part).await;
            return;
        }
        // Announce which source is being tried (visible in the model library).
        let existing = tokio::fs::metadata(&part).await.map(|md| md.len()).unwrap_or(0);
        let start_progress = if m.size_bytes > 0 {
            (existing.min(m.size_bytes) as f32 / m.size_bytes as f32).clamp(0.0, 0.999)
        } else {
            0.0
        };
        emit_progress(
            &app,
            &m.kind,
            &m.id,
            "downloading",
            start_progress,
            None,
            Some(format!("下载源：{}", source_label(cand.source))),
        );
        match try_candidate(&app, &state, &m, &part, &client, cand, &token).await {
            CandidateOutcome::Done(source) => {
                finalize_download(&app, &state, &m, &part, &target, source).await;
                return;
            }
            CandidateOutcome::Paused => {
                handle_pause(&app, &m, &part).await;
                return;
            }
            CandidateOutcome::Failed(msg) => {
                log::warn!("download {} from {} failed: {msg}", m.id, cand.source);
                last_err = format!("{}：{msg}", source_label(cand.source));
                // Try the next source in the region chain.
            }
        }
    }
    finish_error(&app, &m, &part, last_err).await;
}

async fn handle_pause(app: &AppHandle, m: &ManifestModel, part: &Path) {
    let state = app.state::<AppState>();
    // If the id was removed from the map, the model was deleted while
    // downloading — exit silently instead of resurrecting a tombstone.
    let still_tracked = {
        let mut map = state.downloads();
        if map.contains_key(&m.id) {
            map.remove(&m.id);
            true
        } else {
            false
        }
    };
    if !still_tracked {
        return;
    }
    let existing = tokio::fs::metadata(part).await.map(|md| md.len()).unwrap_or(0);
    let progress = if m.size_bytes > 0 {
        (existing as f32 / m.size_bytes as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut record = manifest_info(m);
    record.state = "paused".to_string();
    record.progress = progress;
    record.speed = None;
    record.path = None;
    if let Err(err) = state.storage.upsert_model(&record) {
        log::warn!("persist paused model failed: {err}");
    }
    emit_progress(app, &m.kind, &m.id, "paused", progress, None, None);
    events::toast_msg(app, "info", "下载已暂停", Some(m.name.clone()));
}

async fn finish_error(app: &AppHandle, m: &ManifestModel, part: &Path, message: String) {
    let state = app.state::<AppState>();
    let existing = tokio::fs::metadata(part).await.map(|md| md.len()).unwrap_or(0);
    let progress = if m.size_bytes > 0 {
        (existing as f32 / m.size_bytes as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut record = manifest_info(m);
    record.state = "error".to_string();
    record.progress = progress;
    record.speed = None;
    record.path = None;
    let _ = state.storage.upsert_model(&record);
    state.downloads().remove(&m.id);
    emit_progress(app, &m.kind, &m.id, "error", progress, None, Some(message.clone()));
    events::toast_msg(
        app,
        "error",
        "模型下载失败",
        Some(format!("{} · {message}", m.name)),
    );
}

async fn finalize_download(
    app: &AppHandle,
    state: &AppState,
    m: &ManifestModel,
    part: &Path,
    target: &Path,
    source: &'static str,
) {
    emit_progress(app, &m.kind, &m.id, "verifying", 1.0, None, Some("校验 SHA256".to_string()));
    let mut record = manifest_info(m);
    record.state = "verifying".to_string();
    record.progress = 1.0;
    let _ = state.storage.upsert_model(&record);

    if let Err(err) = tokio::fs::remove_file(target).await {
        if err.kind() != std::io::ErrorKind::NotFound {
            log::warn!("remove old model file failed: {err}");
        }
    }
    if let Err(err) = tokio::fs::rename(part, target).await {
        finish_error(app, m, part, format!("无法写入模型文件：{err}")).await;
        return;
    }

    record.state = "downloaded".to_string();
    record.progress = 1.0;
    record.speed = None;
    record.path = Some(target.to_string_lossy().to_string());
    record.sha256 = if m.sha256.is_empty() {
        None
    } else {
        Some(m.sha256.clone())
    };
    // The configured default MT model becomes active as soon as it is ready.
    if m.kind == "mt" && m.id == state.settings_snapshot().local_model_id {
        record.is_active = true;
        if let Ok(others) = effective_models(state) {
            for other in others {
                if other.kind == "mt" && other.id != m.id && other.is_active {
                    let mut off = other.clone();
                    off.is_active = false;
                    if state.storage.get_model(&off.id).ok().flatten().is_some() {
                        let _ = state.storage.upsert_model(&off);
                    }
                }
            }
        }
    }
    if let Err(err) = state.storage.upsert_model(&record) {
        log::warn!("persist downloaded model failed: {err}");
        emit_progress(app, &m.kind, &m.id, "error", 0.0, None, Some(err.to_string()));
        state.downloads().remove(&m.id);
        return;
    }
    state.downloads().remove(&m.id);
    emit_progress(
        app,
        &m.kind,
        &m.id,
        "done",
        1.0,
        None,
        Some(format!("下载源：{}", source_label(source))),
    );
    events::toast_msg(
        app,
        "success",
        "模型下载完成",
        Some(format!("{} · {}", m.name, source_label(source))),
    );
}

async fn try_candidate(
    app: &AppHandle,
    state: &AppState,
    m: &ManifestModel,
    part: &Path,
    client: &reqwest::Client,
    cand: &DownloadCandidate,
    token: &CancellationToken,
) -> CandidateOutcome {
    let mut existing = tokio::fs::metadata(part).await.map(|md| md.len()).unwrap_or(0);
    if m.size_bytes > 0 && existing > m.size_bytes {
        let _ = tokio::fs::remove_file(part).await;
        existing = 0;
    }

    let mut req = client.get(&cand.url);
    if existing > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing}-"));
    }
    let mut resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return CandidateOutcome::Failed(format!("请求失败：{e}")),
    };
    let status = resp.status();
    if status.as_u16() != 200 && status.as_u16() != 206 {
        return CandidateOutcome::Failed(format!("HTTP {}", status.as_u16()));
    }

    // A server that ignores Range replies 200 with the full body: restart.
    if status.as_u16() == 200 && existing > 0 {
        existing = 0;
    }
    let total_size = if m.size_bytes > 0 {
        m.size_bytes
    } else if status.as_u16() == 200 {
        resp.content_length().unwrap_or(0)
    } else {
        existing + resp.content_length().unwrap_or(0)
    };
    if total_size == 0 {
        return CandidateOutcome::Failed("无法确定文件大小".to_string());
    }

    // Resume: hash the bytes already on disk before appending new chunks.
    let mut hasher = Sha256::new();
    if existing > 0 {
        match tokio::fs::File::open(part).await {
            Ok(mut f) => {
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match f.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => hasher.update(&buf[..n]),
                        Err(e) => return CandidateOutcome::Failed(format!("读取续传文件失败：{e}")),
                    }
                }
            }
            Err(e) => return CandidateOutcome::Failed(format!("读取续传文件失败：{e}")),
        }
    }

    let mut file = if existing > 0 {
        match tokio::fs::OpenOptions::new().append(true).open(part).await {
            Ok(f) => f,
            Err(e) => return CandidateOutcome::Failed(format!("打开续传文件失败：{e}")),
        }
    } else {
        match tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part)
            .await
        {
            Ok(f) => f,
            Err(e) => return CandidateOutcome::Failed(format!("创建下载文件失败：{e}")),
        }
    };

    let mut downloaded = existing;
    let mut last_emit = Instant::now();
    let mut last_persist = Instant::now();
    let mut last_bytes = downloaded;
    let mut record = manifest_info(m);
    record.state = "downloading".to_string();

    loop {
        let chunk = tokio::select! {
            _ = token.cancelled() => {
                let _ = file.flush().await;
                return CandidateOutcome::Paused;
            }
            next = resp.chunk() => match next {
                Ok(Some(b)) => b,
                Ok(None) => break,
                Err(e) => {
                    let _ = file.flush().await;
                    return CandidateOutcome::Failed(format!("网络中断：{e}"));
                }
            },
        };
        if chunk.is_empty() {
            continue;
        }
        if let Err(e) = file.write_all(&chunk).await {
            return CandidateOutcome::Failed(format!("写入失败：{e}"));
        }
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        if downloaded > total_size {
            let _ = file.flush().await;
            drop(file);
            let _ = tokio::fs::remove_file(part).await;
            return CandidateOutcome::Failed("下载内容超过预期大小".to_string());
        }

        let progress = (downloaded as f32 / total_size as f32).clamp(0.0, 0.999);
        let now = Instant::now();
        let emit_due = now.duration_since(last_emit) >= Duration::from_millis(200)
            || downloaded == total_size;
        if emit_due {
            let elapsed = now.duration_since(last_emit).as_secs_f64().max(0.001);
            let speed = (downloaded.saturating_sub(last_bytes)) as f64 / elapsed;
            emit_progress(app, &m.kind, &m.id, "downloading", progress, Some(speed), None);
            last_emit = now;
            last_bytes = downloaded;
        }
        if now.duration_since(last_persist) >= Duration::from_secs(1) {
            record.progress = progress;
            record.speed = None;
            let _ = state.storage.upsert_model(&record);
            last_persist = now;
        }
    }
    if let Err(e) = file.flush().await {
        return CandidateOutcome::Failed(format!("刷新文件失败：{e}"));
    }
    drop(file);

    if downloaded != total_size {
        return CandidateOutcome::Failed(format!(
            "文件大小不符：已下载 {downloaded} / 预期 {total_size}"
        ));
    }
    if !m.sha256.is_empty() {
        let digest = hex::encode(hasher.finalize());
        if !digest.eq_ignore_ascii_case(m.sha256.trim()) {
            let _ = tokio::fs::remove_file(part).await;
            return CandidateOutcome::Failed("SHA256 校验失败".to_string());
        }
    }
    CandidateOutcome::Done(cand.source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_valid_and_remote_only() {
        let models = parse_manifest(EMBEDDED_MANIFEST).expect("manifest parses");
        assert!(models.len() >= 9);
        let mut seen = HashSet::new();
        for m in &models {
            assert!(seen.insert(m.id.clone()), "duplicate id {}", m.id);
            assert!(
                matches!(m.kind.as_str(), "mt" | "asr" | "langpack" | "langid"),
                "unexpected kind {}",
                m.kind
            );
            assert!(m.size_bytes > 0, "{} needs exact size", m.id);
            assert_eq!(m.sha256.len(), 64, "{} needs sha256", m.id);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(!m.file_name.is_empty());
            let hf = m.sources.huggingface.as_deref().unwrap_or("");
            assert!(
                hf.starts_with("https://huggingface.co/"),
                "{} needs a huggingface source",
                m.id
            );
            if let Some(ms) = m.sources.modelscope.as_deref() {
                assert!(
                    ms.starts_with("https://modelscope.cn/"),
                    "{} modelscope source must use modelscope.cn",
                    m.id
                );
            }
        }
    }

    #[test]
    fn tinyasr_uses_gguf_repo_and_tinylid_is_present() {
        let en = find("tinyasr-lang-en").expect("en pack");
        assert!(en.sources.huggingface.as_deref().unwrap().contains("TinyASR-GGUF"));
        assert!(en.file_name.ends_with(".gguf"));
        let zh = find("tinyasr-lang-zh").expect("zh pack");
        assert!(zh.sources.huggingface.as_deref().unwrap().contains("TinyASR-GGUF"));
        assert!(zh.file_name.ends_with(".gguf"));
        let lid = find("tinyasr-tinylid").expect("tinylid entry");
        assert_eq!(lid.kind, "langid");
        assert!(lid.sources.huggingface.as_deref().unwrap().contains("TelegramMessenger/TinyASR"));
        assert!(lid.sources.modelscope.as_deref().unwrap().contains("TelegramMessenger/TinyASR"));
        assert!(lid.description.contains("78"));
        let hy = find("hy-mt3-streamrevise-q4_k_m").expect("hy model");
        assert!(hy.sources.huggingface.as_deref().unwrap().contains("febilly/Hy-MT3-1.8B-StreamRevise-GGUF"));
    }

    #[test]
    fn candidate_order_differs_by_region() {
        let qwen = find("qwen3-1.7b-q4_k_m").expect("qwen");
        let global = candidates(qwen, Region::Global);
        assert_eq!(global.first().unwrap().source, "huggingface");
        assert_eq!(global[1].source, "modelscope");
        assert_eq!(global[2].source, "hf-mirror");
        assert!(global[2].url.starts_with("https://hf-mirror.com/"));

        let cn = candidates(qwen, Region::Cn);
        assert_eq!(cn.first().unwrap().source, "modelscope");
        assert!(cn[0].url.starts_with("https://modelscope.cn/"));
        assert_eq!(cn[1].source, "hf-mirror");
        assert_eq!(cn[2].source, "huggingface");

        // Models without a ModelScope mirror: CN falls back to the HF mirror first.
        let hy = find("hy-mt3-streamrevise-q4_k_m").expect("hy");
        let hy_cn = candidates(hy, Region::Cn);
        assert_eq!(hy_cn[0].source, "hf-mirror");
        assert_eq!(hy_cn[1].source, "huggingface");
        assert!(!hy_cn.iter().any(|c| c.source == "modelscope"));
    }

    #[test]
    fn auto_region_detection() {
        assert_eq!(auto_region(480, Some("zh_CN.UTF-8")), Region::Cn);
        assert_eq!(auto_region(480, None), Region::Cn);
        assert_eq!(auto_region(0, Some("en_US.UTF-8")), Region::Global);
        assert_eq!(auto_region(-300, None), Region::Global);
        assert_eq!(resolve_region("cn"), Region::Cn);
        assert_eq!(resolve_region("global"), Region::Global);
    }

    #[test]
    fn hf_mirror_derivation() {
        assert_eq!(
            hf_mirror_url("https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/x.gguf"),
            Some("https://hf-mirror.com/unsloth/Qwen3-1.7B-GGUF/resolve/main/x.gguf".to_string())
        );
        assert_eq!(hf_mirror_url("https://modelscope.cn/x"), None);
    }
}
