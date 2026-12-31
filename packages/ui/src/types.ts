// TypeScript mirror of docs/ipc-contract.md §1 (and crates/subtitle-protocol).
// Source of truth: docs/ipc-contract.md. All keys are camelCase; timestamps
// are unix milliseconds. Keep in sync with apps/desktop/src/lib/types.ts and
// apps/mobile/src/lib/ipc.ts. Pure types only — no React / React Native / HeroUI.

export type Speaker = "their" | "mine";

export interface Subtitle {
  utteranceId: number;
  /** ASR original text. */
  source: string;
  /** Translated text (live revision when isFinal == false). */
  text: string;
  isFinal: boolean;
  speaker: Speaker;
  /** Longest-common-prefix ratio vs previous translation (0.0..=1.0). */
  lcp: number;
  /** Detected language code ("zh", "en", ...). */
  lang?: string;
  latencyMs?: number;
}

export type EngineState = "idle" | "loading" | "running" | "paused" | "error";

export interface EngineStatus {
  state: EngineState;
  /** "vulkan" | "metal" | "cpu" */
  backend?: string;
  vramMb?: number;
  modelId?: string;
  message?: string;
}

export interface DetectedLang {
  lang: string;
  confidence: number;
  packAvailable: boolean;
}

export interface AudioLevelEvent {
  source: "output" | "mic";
  level: number;
}

export type ModelProgressState = "downloading" | "paused" | "verifying" | "done" | "error";

export interface ModelProgressEvent {
  /** "mt" | "asr" | "langpack" | "runtime" | "font" */
  kind: string;
  id: string;
  /** 0.0..=1.0 */
  progress: number;
  /** bytes/s */
  speed?: number;
  state: ModelProgressState;
  message?: string;
}

export type ProviderStatusState = "idle" | "testing" | "ok" | "error";

export interface ProviderStatusEvent {
  provider: string;
  state: ProviderStatusState;
  rttMs?: number;
  message?: string;
}

export type ToastLevel = "success" | "info" | "warning" | "error";

export interface ToastEvent {
  level: ToastLevel;
  title: string;
  message?: string;
}

export type ApiErrorKind = "notFound" | "invalid" | "permission" | "io" | "engine" | "network";

/** Serialized form of Rust `ApiError` (`#[serde(tag = "kind", content = "message")]`). */
export interface ApiError {
  kind: ApiErrorKind;
  message: string;
}

export interface CaptureConfig {
  outputEnabled: boolean;
  outputDevice: string | null;
  outputApp: string | null;
  micEnabled: boolean;
  micDevice: string | null;
  micLang: string | null;
  micTargetLang: string | null;
  showMicSource: boolean;
  showMicTranslation: boolean;
}

export const DEFAULT_CAPTURE_CONFIG: CaptureConfig = {
  outputEnabled: true,
  outputDevice: null,
  outputApp: null,
  micEnabled: false,
  micDevice: null,
  micLang: null,
  micTargetLang: null,
  showMicSource: true,
  showMicTranslation: true,
};

export interface LanguageOption {
  code: string;
  zhName: string;
  enName: string;
}

export type ModelKind = "mt" | "asr" | "langpack" | "runtime" | "font";
export type ModelState = "downloaded" | "downloading" | "paused" | "not_downloaded" | "verifying" | "error";

export interface ModelInfo {
  id: string;
  kind: ModelKind | string;
  name: string;
  sizeBytes: number;
  state: ModelState | string;
  progress: number;
  path: string | null;
  sha256: string | null;
  isActive: boolean;
  quantization: string | null;
  description: string | null;
  speed: number | null;
}

export interface ProviderConfig {
  id: string;
  name: string;
  baseUrl: string;
  model: string | null;
  keyRef: string;
  isActive: boolean;
  hasKey: boolean;
  models: string[] | null;
}

export interface ProviderTestResult {
  ok: boolean;
  rttMs: number | null;
  message: string | null;
}

export interface MetricsSnapshot {
  latencyP50Ms: number;
  latencyP90Ms: number;
  lcp: number;
  prefixHitRate: number;
  vramMb: number | null;
  backend: string | null;
}

export interface SubtitleRecord {
  id: number;
  sessionId: number;
  utteranceId: number;
  speaker: Speaker;
  sourceText: string;
  translatedText: string;
  isFinal: boolean;
  lang: string | null;
  lcp: number | null;
  latencyMs: number | null;
  createdAt: number;
}

export type HistoryRange = "today" | "7d" | "all";

export interface HistoryQuery {
  search?: string;
  range?: HistoryRange | string;
  finalsOnly?: boolean;
  limit?: number;
  offset?: number;
}

export interface HistoryPage {
  items: SubtitleRecord[];
  total: number;
}

export interface Term {
  src: string;
  dst: string;
}

export type DiagnosticsStatus = "ok" | "warn" | "fail" | "info";

export interface DiagnosticsItem {
  id: string;
  status: DiagnosticsStatus | string;
  label: string;
  detail: string;
}

export interface DiagnosticsReport {
  items: DiagnosticsItem[];
  generatedAt: number;
}

export type ExportFormat = "txt" | "md" | "srt" | "json";

export type AppearanceTheme = "system" | "dark" | "light";
export type TextAlignOption = "left" | "center" | "right";
export type TextTransformOption = "none" | "uppercase";
export type EngineType = "local" | "cloud";
export type DecodeMode = "greedy" | "sampling";
export type InferenceBackend = "auto" | "vulkan" | "metal" | "cpu";
export type SubtitleContent = "bilingual" | "translation" | "source";
export type ExportSetting = "off" | "txt" | "md" | "srt";
export type OverlayPosition =
  | "top-left"
  | "top-center"
  | "top-right"
  | "middle-left"
  | "middle-center"
  | "middle-right"
  | "bottom-left"
  | "bottom-center"
  | "bottom-right";

export interface AppSettings {
  // general
  launchOnStartup: boolean;
  autoStartSubtitles: boolean;
  minimizeToTray: boolean;
  uiLang: string;
  telemetry: boolean;

  // engine
  engineType: EngineType;
  localModelId: string;
  nCtx: number;
  gpuLayers: number;
  decodeMode: DecodeMode;
  repeatPenalty: number;
  nPredict: number;
  cachePrompt: boolean;
  speculativeDecoding: boolean;
  inferenceBackend: InferenceBackend;
  asrEngine: string;
  sourceLang: string | null;
  targetLang: string;
  autoDownloadLangPacks: boolean;
  vadThreshold: number;
  silenceMs: number;
  maxSentenceMs: number;
  cloudAsrBaseUrl: string;
  cloudAsrModel: string;
  cloudAsrKeyRef: string;
  providerId: string;
  cloudModel: string;

  // subtitle
  captureOutput: boolean;
  captureMic: boolean;
  subtitleContent: SubtitleContent;
  showSource: boolean;
  keepCount: number;
  debounceMs: number;
  exportFormat: ExportSetting;
  exportDir: string;
  punctuationPost: boolean;
  micShowSource: boolean;
  micShowTranslation: boolean;

  // appearance (subtitle character appearance — user preference, not UI theme)
  theme: AppearanceTheme;
  fontFamily: string;
  fontSize: number;
  fontWeight: number;
  letterSpacing: number;
  lineHeight: number;
  textAlign: TextAlignOption;
  textTransform: TextTransformOption;
  fullwidthNormalize: boolean;
  outlineWidth: number;
  outlineColor: string;
  shadowEnabled: boolean;
  shadowBlur: number;
  shadowOffset: number;
  bgColor: string;
  bgOpacity: number;
  bgRadius: number;
  overlayOpacity: number;
  overlayPosition: string;
  overlayClickThrough: boolean;
  overlayAlwaysOnTop: boolean;
  overlayShowToolbar: boolean;
  overlayMaxLines: number;
  overlayBlur: boolean;
  overlayIdleFade: boolean;
}

export interface AppInfo {
  version: string;
  build: string;
  identifier: string;
}

export type UnlistenFn = () => void;

/** Event channels are snake_case (docs/ipc-contract.md §1). */
export interface EventMap {
  subtitle: Subtitle;
  engine_status: EngineStatus;
  audio_level: AudioLevelEvent;
  model_progress: ModelProgressEvent;
  provider_status: ProviderStatusEvent;
  detected_lang: DetectedLang;
  toast: ToastEvent;
}

export type EventChannel = keyof EventMap;

/** Event channel constants, mirroring `subtitle_protocol::events`. */
export const EVENT_CHANNELS = [
  "subtitle",
  "engine_status",
  "audio_level",
  "model_progress",
  "provider_status",
  "detected_lang",
  "toast",
] as const satisfies readonly EventChannel[];

/** Tauri command names (invoke), mirroring docs/ipc-contract.md §2. */
export interface CommandMap {
  start_capture: { args: { cfg: CaptureConfig }; result: null };
  stop_capture: { args: Record<string, never>; result: null };
  pause: { args: Record<string, never>; result: null };
  resume: { args: Record<string, never>; result: null };
  set_target_lang: { args: { lang: string }; result: null };
  set_source_lang: { args: { lang: string | null }; result: null };
  get_detected_lang: { args: Record<string, never>; result: DetectedLang | null };
  ensure_lang_pack: { args: { lang: string }; result: null };
  load_model: { args: { path: string }; result: null };
  unload_model: { args: Record<string, never>; result: null };
  list_models: { args: Record<string, never>; result: ModelInfo[] };
  activate_model: { args: { id: string }; result: null };
  import_model: { args: { path: string }; result: ModelInfo };
  download_model: { args: { kind: string; id: string }; result: null };
  pause_download: { args: { id: string }; result: null };
  delete_model: { args: { id: string }; result: null };
  get_providers: { args: Record<string, never>; result: ProviderConfig[] };
  save_provider: { args: { cfg: ProviderConfig; apiKey?: string }; result: null };
  test_connection: { args: { provider: string }; result: ProviderTestResult };
  get_metrics: { args: Record<string, never>; result: MetricsSnapshot };
  export_subtitles: { args: { format: ExportFormat; path?: string }; result: string };
  get_settings: { args: Record<string, never>; result: AppSettings };
  save_settings: { args: { cfg: AppSettings }; result: null };
  show_overlay: { args: Record<string, never>; result: null };
  hide_overlay: { args: Record<string, never>; result: null };
  set_click_through: { args: { enabled: boolean }; result: null };
  set_overlay_bounds: { args: { x: number; y: number; width?: number; height?: number }; result: null };
  get_history: { args: { query: HistoryQuery }; result: HistoryPage };
  delete_history_record: { args: { id: number }; result: null };
  clear_history: { args: Record<string, never>; result: null };
  get_terms: { args: Record<string, never>; result: Term[] };
  save_terms: { args: { terms: Term[] }; result: null };
  get_languages: { args: Record<string, never>; result: LanguageOption[] };
  get_diagnostics: { args: Record<string, never>; result: DiagnosticsReport };
  get_app_info: { args: Record<string, never>; result: AppInfo };
}

export type CommandName = keyof CommandMap;
