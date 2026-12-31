# EchoSub IPC & Data Contract (v1)

> Single source of truth shared by `crates/subtitle-protocol` (Rust), `apps/desktop/src-tauri` (Tauri commands/events) and `apps/desktop/src/lib/{types,ipc}.ts` (React).
>
> - All JSON payload keys are **camelCase** (`#[serde(rename_all = "camelCase")]`).
> - Timestamps are **unix milliseconds** (`i64` / `number`).
> - Commands return `Result<T, ApiError>`; rejections carry the serialized `ApiError`.
> - Event channel names are **snake_case**.

## 1. Core types

### Rust (`crates/subtitle-protocol`)

```rust
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Speaker { Their, Mine } // "their" | "mine"

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    pub utterance_id: u64,
    pub source: String,          // ASR original text
    pub text: String,            // translated text (live revision when is_final == false)
    pub is_final: bool,
    pub speaker: Speaker,
    pub lcp: f32,                // longest-common-prefix ratio vs previous translation (0.0..=1.0)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,    // detected language code ("zh", "en", ...)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum EngineState { Idle, Loading, Running, Paused, Error }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    #[serde(skip_serializing_if = "Option::is_none")] pub backend: Option<String>, // "vulkan" | "metal" | "cpu"
    #[serde(skip_serializing_if = "Option::is_none")] pub vram_mb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")] pub model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectedLang { pub lang: String, pub confidence: f32, pub pack_available: bool }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelEvent { pub source: String /* "output" | "mic" */, pub level: f32 }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModelProgressEvent {
    pub kind: String,            // "mt" | "asr" | "langpack" | "runtime" | "font"
    pub id: String,
    pub progress: f32,           // 0.0..=1.0
    #[serde(skip_serializing_if = "Option::is_none")] pub speed: Option<f64>, // bytes/s
    pub state: String,           // "downloading" | "paused" | "verifying" | "done" | "error"
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatusEvent {
    pub provider: String,
    pub state: String,           // "idle" | "testing" | "ok" | "error"
    #[serde(skip_serializing_if = "Option::is_none")] pub rtt_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ToastEvent {
    pub level: String,           // "success" | "info" | "warning" | "error"
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum ApiError {
    NotFound(String),
    Invalid(String),
    Permission(String),
    Io(String),
    Engine(String),
    Network(String),
}
```

Event channel constants (exported from `subtitle_protocol::events`):

| channel | payload |
|---|---|
| `subtitle` | `Subtitle` |
| `engine_status` | `EngineStatus` |
| `audio_level` | `AudioLevelEvent` |
| `model_progress` | `ModelProgressEvent` |
| `provider_status` | `ProviderStatusEvent` |
| `detected_lang` | `DetectedLang` |
| `toast` | `ToastEvent` |

### Additional shared structs (`subtitle-protocol`, camelCase)

```rust
#[serde(rename_all = "camelCase")]
pub struct CaptureConfig {
    pub output_enabled: bool,
    pub output_device: Option<String>,
    pub output_app: Option<String>,       // Win11 process loopback target (e.g. "Zoom.exe")
    pub mic_enabled: bool,
    pub mic_device: Option<String>,
    pub mic_lang: Option<String>,         // None = auto
    pub mic_target_lang: Option<String>,  // target language for "my" subtitles
    pub show_mic_source: bool,
    pub show_mic_translation: bool,
}

#[serde(rename_all = "camelCase")]
pub struct LanguageOption { pub code: String, pub zh_name: String, pub en_name: String }

#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String, pub kind: String,      // "mt" | "asr" | "langpack"
    pub name: String, pub size_bytes: u64,
    pub state: String,                     // "downloaded" | "downloading" | "paused" | "not_downloaded" | "verifying" | "error"
    pub progress: f32,
    pub path: Option<String>,
    pub sha256: Option<String>,
    pub is_active: bool,
    pub quantization: Option<String>,
    pub description: Option<String>,
    pub speed: Option<f64>,
}

#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,                        // "openai" | "openrouter" | "siliconflow" | "deepseek" | "custom"
    pub name: String,
    pub base_url: String,
    pub model: Option<String>,
    pub key_ref: String,                   // keyring entry name; API key never crosses IPC in plain text on read
    pub is_active: bool,
    pub has_key: bool,                     // UI hint only
    pub models: Option<Vec<String>>,       // cached /models list from provider
}

#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult { pub ok: bool, pub rtt_ms: Option<u64>, pub message: Option<String> }

#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub latency_p50_ms: f32,
    pub latency_p90_ms: f32,
    pub lcp: f32,
    pub prefix_hit_rate: f32,
    pub vram_mb: Option<u32>,
    pub backend: Option<String>,
}

#[serde(rename_all = "camelCase")]
pub struct SubtitleRecord {
    pub id: i64, pub session_id: i64, pub utterance_id: u64,
    pub speaker: Speaker, pub source_text: String, pub translated_text: String,
    pub is_final: bool, pub lang: Option<String>, pub lcp: Option<f32>,
    pub latency_ms: Option<i64>, pub created_at: i64,
}

#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub range: Option<String>,   // "today" | "7d" | "all" | "custom"
    pub from_ms: Option<i64>,    // inclusive start (unix ms) for "custom"
    pub to_ms: Option<i64>,      // inclusive end (unix ms) for "custom"
    pub finals_only: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}
#[serde(rename_all = "camelCase")]
pub struct HistoryPage { pub items: Vec<SubtitleRecord>, pub total: u32 }

#[serde(rename_all = "camelCase")]
pub struct Term { pub src: String, pub dst: String }

#[serde(rename_all = "camelCase")]
pub struct DiagnosticsItem { pub id: String, pub status: String /* "ok" | "warn" | "fail" | "info" */, pub label: String, pub detail: String }
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport { pub items: Vec<DiagnosticsItem>, pub generated_at: i64 }
```

### `AppSettings` (persisted as JSON in `settings` table; defaults in Rust `AppSettings::default()`)

camelCase fields, grouped:

- general: `launchOnStartup: bool=false`, `autoStartSubtitles: bool=false`, `minimizeToTray: bool=true`, `uiLang: string="zh"`, `telemetry: bool=false`
- engine: `engineType: "local"|"cloud"="local"`, `localModelId: string="hy-mt3-streamrevise-q4_k_m"`, `nCtx: number=2048`, `gpuLayers: number=-1`, `decodeMode: "greedy"|"sampling"="greedy"`, `repeatPenalty: number=1.0`, `nPredict: number=160`, `cachePrompt: bool=true`, `speculativeDecoding: bool=false`, `inferenceBackend: "auto"|"vulkan"|"metal"|"cpu"="auto"`, `asrEngine: string="tinyasr"`, `sourceLang: string|null=null` (null=auto), `targetLang: string="zh"`, `autoDownloadLangPacks: bool=true`, `vadThreshold: number=0.5`, `silenceMs: number=500`, `maxSentenceMs: number=12000`, `cloudAsrBaseUrl: string=""`, `cloudAsrModel: string=""`, `cloudAsrKeyRef: string=""`, `providerId: string=""`, `cloudModel: string=""`, `downloadRegion: "auto"|"cn"|"global"="auto"` (model download region: auto detect / China ModelScope+Hf-mirror / Global HuggingFace)
- subtitle: `captureOutput: bool=true`, `captureMic: bool=false`, `subtitleContent: "bilingual"|"translation"|"source"="bilingual"`, `showSource: bool=true`, `keepCount: number=200`, `debounceMs: number=200`, `exportFormat: "off"|"txt"|"md"|"srt"="off"`, `exportDir: string=""`, `punctuationPost: bool=true`, `micShowSource: bool=true`, `micShowTranslation: bool=true`
- appearance (字幕字符外观 — the ONLY user-driven "style" allowed; applies only to subtitle text inline style / CSS vars): `theme: "system"|"dark"|"light"="system"`, `fontFamily: string="Noto Sans CJK"`, `fontSize: number=28`, `fontWeight: number=500`, `letterSpacing: number=0`, `lineHeight: number=1.35`, `textAlign: "left"|"center"|"right"="center"`, `textTransform: "none"|"uppercase"="none"`, `fullwidthNormalize: bool=false`, `outlineWidth: number=2`, `outlineColor: string="#000000"`, `shadowEnabled: bool=true`, `shadowBlur: number=4`, `shadowOffset: number=1`, `bgColor: string="#000000"`, `bgOpacity: number=0.45`, `bgRadius: number=8`, `overlayOpacity: number=0.95`, `overlayPosition: string="bottom-center"`, `overlayClickThrough: bool=false`, `overlayAlwaysOnTop: bool=true`, `overlayShowToolbar: bool=true`, `overlayMaxLines: number=2`, `overlayBlur: bool=false`, `overlayIdleFade: bool=true`

> Note: appearance colors above are **user preference data** (subtitle character appearance exception §0.3/§2.6), not theme tokens. UI chrome must never use them. Rust defaults for these values are the design doc's defaults.

## 2. Tauri commands (invoke)

JS arguments are camelCase; each Rust command takes a single `payload`/`cfg` argument where noted.

| command | args | returns |
|---|---|---|
| `start_capture` | `cfg: CaptureConfig` | `null` |
| `stop_capture` | — | `null` |
| `pause` | — | `null` |
| `resume` | — | `null` |
| `set_target_lang` | `lang: string` | `null` |
| `set_source_lang` | `lang: string \| null` | `null` |
| `get_detected_lang` | — | `DetectedLang \| null` |
| `ensure_lang_pack` | `lang: string` | `null` |
| `load_model` | `path: string` | `null` |
| `unload_model` | — | `null` |
| `list_models` | — | `ModelInfo[]` |
| `activate_model` | `id: string` | `null` |
| `import_model` | `path: string` | `ModelInfo` |
| `download_model` | `kind: string, id: string` | `null` (progress via `model_progress`) |
| `pause_download` | `id: string` | `null` |
| `delete_model` | `id: string` | `null` |
| `get_providers` | — | `ProviderConfig[]` |
| `save_provider` | `cfg: ProviderConfig, apiKey?: string` | `null` |
| `test_connection` | `provider: string` | `ProviderTestResult` |
| `get_metrics` | — | `MetricsSnapshot` |
| `export_subtitles` | `format: "txt"\|"md"\|"srt"\|"json", path?: string` | `string` (written file path) |
| `get_settings` | — | `AppSettings` |
| `save_settings` | `cfg: AppSettings` | `null` |
| `show_overlay` / `hide_overlay` | — | `null` |
| `set_click_through` | `enabled: boolean` | `null` |
| `set_overlay_bounds` | `x: number, y: number, width?: number, height?: number` | `null` |
| `get_history` | `query: HistoryQuery` | `HistoryPage` |
| `delete_history_record` | `id: number` | `null` |
| `clear_history` | — | `null` |
| `get_terms` | — | `Term[]` |
| `save_terms` | `terms: Term[]` | `null` |
| `get_languages` | — | `LanguageOption[]` |
| `get_diagnostics` | — | `DiagnosticsReport` |
| `get_app_info` | — | `{ version: string, build: string, identifier: string }` |

## 3. Frontend structure (apps/desktop/src)

- `lib/types.ts` — TS mirror of §1.
- `lib/ipc.ts` — `invoke` wrappers + `listen` helpers; detects Tauri (`window.__TAURI_INTERNALS__`) and otherwise uses an in-memory mock runtime with demo subtitles so `vite` browser preview works.
- `stores/` — zustand stores: `settings.ts`, `subtitles.ts`, `engine.ts`, `models.ts`, `providers.ts`, `history.ts`, `ui.ts` (toast/route/dialog state).
- `pages/Live.tsx`, `pages/History.tsx`, `pages/Settings.tsx` (+ settings tab components), `overlay/OverlayApp.tsx`.
- `components/layout/{Sidebar,Topbar,StatusChip}.tsx`, `components/subtitle/{SubtitleLine,SourceBar,OverlayBar,ModelTable}.tsx`, dialogs (`SourceDialog`, `ModelLibraryDialog`, `TermsDialog`, `Onboarding`, `ConfirmDialog`).
- `i18n/{zh,en,ja}.ts` + `i18n/index.ts`.
- **HeroUI v3 rules**: read `.heroui-docs/react` and `.claude/skills/heroui-react/SKILL.md`; no custom colors/tokens/CSS overrides; no `HeroUIProvider` needed in v3; CSS entry is `@import "tailwindcss"; @import "@heroui/styles";`; use `onPress` not `onClick` for HeroUI buttons where applicable; icons `lucide-react`.

## 4. Frontend ↔ window routing

- `src/main.tsx` picks `<OverlayApp/>` when `getCurrentWindow().label === "overlay"` (import from `@tauri-apps/api/window`) or `location.search` contains `window=overlay`; otherwise `<App/>`.
- Main window: sidebar (216px) + topbar + content; routes: `live` | `history` | `settings`.
