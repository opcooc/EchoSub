// Mobile IPC bridge for EchoSub.
//
// Mirrors docs/ipc-contract.md (the Rust `subtitle-protocol` crate is the
// source of truth). On a Tauri v2 mobile build, `window.__TAURI_INTERNALS__.invoke`
// calls the Rust commands. Until the Tauri mobile shell + Kotlin plugin are
// wired (roadmap M3), commands that require native support return explicit
// "not wired" errors and read-only queries return empty data — no synthetic
// subtitle stream or sample history is generated.
//
// TODO(M3): wire `@tauri-apps/api/event` listeners (`subtitle`, `engine_status`,
// ...) and forward capture config to the Kotlin AudioRecord /
// AudioPlaybackCapture plugin.

// ---------------------------------------------------------------------------
// Types (mirror of docs/ipc-contract.md §1; keep in sync with packages/ui)
// ---------------------------------------------------------------------------

export type Speaker = 'their' | 'mine';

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
  lang?: string;
  latencyMs?: number;
}

export type EngineState = 'idle' | 'loading' | 'running' | 'paused' | 'error';

export interface EngineStatus {
  state: EngineState;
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
  source: 'output' | 'mic';
  level: number;
}

export interface ModelProgressEvent {
  kind: string; // "mt" | "asr" | "langpack" | "runtime" | "font"
  id: string;
  progress: number;
  speed?: number;
  state: 'downloading' | 'paused' | 'verifying' | 'done' | 'error';
  message?: string;
}

export interface ProviderStatusEvent {
  provider: string;
  state: 'idle' | 'testing' | 'ok' | 'error';
  rttMs?: number;
  message?: string;
}

export interface ToastEvent {
  level: 'success' | 'info' | 'warning' | 'error';
  title: string;
  message?: string;
}

export type ApiErrorKind = 'notFound' | 'invalid' | 'permission' | 'io' | 'engine' | 'network';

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

export type ModelKind = 'mt' | 'asr' | 'langpack' | 'runtime' | 'font';
export type ModelState =
  | 'downloaded'
  | 'downloading'
  | 'paused'
  | 'not_downloaded'
  | 'verifying'
  | 'error';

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

export interface HistoryQuery {
  search?: string;
  range?: 'today' | '7d' | 'all' | string;
  finalsOnly?: boolean;
  limit?: number;
  offset?: number;
}

export interface HistoryPage {
  items: SubtitleRecord[];
  total: number;
}

export interface DiagnosticsItem {
  id: string;
  status: 'ok' | 'warn' | 'fail' | 'info' | string;
  label: string;
  detail: string;
}

export interface DiagnosticsReport {
  items: DiagnosticsItem[];
  generatedAt: number;
}

export type AppearanceTheme = 'system' | 'dark' | 'light';

export interface AppSettings {
  // general
  launchOnStartup: boolean;
  autoStartSubtitles: boolean;
  minimizeToTray: boolean;
  uiLang: string;
  telemetry: boolean;

  // engine
  engineType: 'local' | 'cloud';
  localModelId: string;
  nCtx: number;
  gpuLayers: number;
  decodeMode: 'greedy' | 'sampling';
  repeatPenalty: number;
  nPredict: number;
  cachePrompt: boolean;
  speculativeDecoding: boolean;
  inferenceBackend: 'auto' | 'vulkan' | 'metal' | 'cpu';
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
  subtitleContent: 'bilingual' | 'translation' | 'source';
  showSource: boolean;
  keepCount: number;
  debounceMs: number;
  exportFormat: 'off' | 'txt' | 'md' | 'srt';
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
  textAlign: 'left' | 'center' | 'right';
  textTransform: 'none' | 'uppercase';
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

/** Contract defaults (Rust `AppSettings::default()`). */
export const DEFAULT_APP_SETTINGS: AppSettings = {
  launchOnStartup: false,
  autoStartSubtitles: false,
  minimizeToTray: true,
  uiLang: 'zh',
  telemetry: false,
  engineType: 'local',
  localModelId: 'hy-mt3-streamrevise-q4_k_m',
  nCtx: 2048,
  gpuLayers: -1,
  decodeMode: 'greedy',
  repeatPenalty: 1.0,
  nPredict: 160,
  cachePrompt: true,
  speculativeDecoding: false,
  inferenceBackend: 'auto',
  asrEngine: 'tinyasr',
  sourceLang: null,
  targetLang: 'zh',
  autoDownloadLangPacks: true,
  vadThreshold: 0.5,
  silenceMs: 500,
  maxSentenceMs: 12000,
  cloudAsrBaseUrl: '',
  cloudAsrModel: '',
  cloudAsrKeyRef: '',
  providerId: '',
  cloudModel: '',
  captureOutput: true,
  captureMic: false,
  subtitleContent: 'bilingual',
  showSource: true,
  keepCount: 200,
  debounceMs: 200,
  exportFormat: 'off',
  exportDir: '',
  punctuationPost: true,
  micShowSource: true,
  micShowTranslation: true,
  theme: 'system',
  fontFamily: 'Noto Sans CJK',
  fontSize: 28,
  fontWeight: 500,
  letterSpacing: 0,
  lineHeight: 1.35,
  textAlign: 'center',
  textTransform: 'none',
  fullwidthNormalize: false,
  outlineWidth: 2,
  outlineColor: '#000000',
  shadowEnabled: true,
  shadowBlur: 4,
  shadowOffset: 1,
  bgColor: '#000000',
  bgOpacity: 0.45,
  bgRadius: 8,
  overlayOpacity: 0.95,
  overlayPosition: 'bottom-center',
  overlayClickThrough: false,
  overlayAlwaysOnTop: true,
  overlayShowToolbar: true,
  overlayMaxLines: 2,
  overlayBlur: false,
  overlayIdleFade: true,
};

export type UnlistenFn = () => void;

// ---------------------------------------------------------------------------
// Tauri runtime detection
// ---------------------------------------------------------------------------

interface TauriInternals {
  invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
}

function getTauriInvoke(): TauriInternals['invoke'] | null {
  const g = globalThis as { __TAURI_INTERNALS__?: TauriInternals };
  const internals = g.__TAURI_INTERNALS__;
  if (internals && typeof internals.invoke === 'function') {
    return internals.invoke.bind(internals);
  }
  return null;
}

/** True when running inside a Tauri shell (desktop or mobile). */
export function isTauriRuntime(): boolean {
  return getTauriInvoke() !== null;
}

// ---------------------------------------------------------------------------
// Fallback language table (static data shared with the desktop language list)
// ---------------------------------------------------------------------------

export const FALLBACK_LANGUAGES: LanguageOption[] = [
  { code: 'zh', zhName: '中文', enName: 'Chinese' },
  { code: 'en', zhName: '英语', enName: 'English' },
  { code: 'ja', zhName: '日语', enName: 'Japanese' },
  { code: 'ko', zhName: '韩语', enName: 'Korean' },
  { code: 'fr', zhName: '法语', enName: 'French' },
  { code: 'de', zhName: '德语', enName: 'German' },
  { code: 'es', zhName: '西班牙语', enName: 'Spanish' },
  { code: 'ru', zhName: '俄语', enName: 'Russian' },
];

// No local model catalogue: the mobile shell obtains models from the Rust
// backend once the Tauri mobile bridge is wired (M3).
function emptyModels(): ModelInfo[] {
  return [];
}

function emptyHistory(): SubtitleRecord[] {
  return [];
}

function localDiagnostics(): DiagnosticsReport {
  return {
    generatedAt: Date.now(),
    items: [
      {
        id: 'engine',
        status: 'warn',
        label: '本地引擎',
        detail: '移动端原生壳尚未接入（Tauri 移动端 + Kotlin 插件未构建），无法开始采集与识别。',
      },
      {
        id: 'mic_permission',
        status: 'warn',
        label: '麦克风权限（RECORD_AUDIO）',
        detail: '需在运行时向系统申请。',
      },
      {
        id: 'overlay_permission',
        status: 'warn',
        label: '悬浮窗权限（SYSTEM_ALERT_WINDOW）',
        detail: '需用户在系统设置中手动授予「显示在其他应用上层」。',
      },
      {
        id: 'notification_permission',
        status: 'warn',
        label: '通知（POST_NOTIFICATIONS）',
        detail: 'Android 13+ 需运行时申请；用于前台服务常驻通知（停止 / 暂停）。',
      },
      {
        id: 'audio_capture',
        status: 'info',
        label: '输出音频采集（AudioPlaybackCapture）',
        detail:
          '仅对 allowAudioPlaybackCapture=true 的应用生效；多数会议 App 不开放，需外放回采。',
      },
    ],
  };
}

// ---------------------------------------------------------------------------
// In-memory state used only when no Tauri mobile shell is present
// ---------------------------------------------------------------------------

let localSettings: AppSettings = { ...DEFAULT_APP_SETTINGS };

async function invokeOrLocal<T>(
  cmd: string,
  args: Record<string, unknown>, local: () => T | Promise<T>,
): Promise<T> {
  const invoke = getTauriInvoke();
  if (!invoke) return local();
  const result = await invoke(cmd, args);
  return result as T;
}

// ---------------------------------------------------------------------------
// Public bridge
// ---------------------------------------------------------------------------

export const mobileIpc = {
  startCapture(cfg: CaptureConfig): Promise<void> {
    return invokeOrLocal('start_capture', { cfg }, () => {
      throw new Error('移动端原生音频采集与推理引擎尚未接入（M3）');
    });
  },

  stopCapture(): Promise<void> {
    return invokeOrLocal('stop_capture', {}, () => undefined);
  },

  pause(): Promise<void> {
    return invokeOrLocal('pause', {}, () => undefined);
  },

  resume(): Promise<void> {
    return invokeOrLocal('resume', {}, () => undefined);
  },

  getSettings(): Promise<AppSettings> {
    return invokeOrLocal('get_settings', {}, () => ({ ...localSettings }));
  },

  saveSettings(cfg: AppSettings): Promise<void> {
    return invokeOrLocal('save_settings', { cfg }, () => {
      localSettings = { ...cfg };
    });
  },

  listModels(): Promise<ModelInfo[]> {
    return invokeOrLocal('list_models', {}, () => [] as ModelInfo[]);
  },

  activateModel(id: string): Promise<void> {
    return invokeOrLocal('activate_model', { id }, () => {
      throw new Error('移动端原生模型管理尚未接入（M3）');
    });
  },

  getHistory(_query: HistoryQuery = {}): Promise<HistoryPage> {
    return invokeOrLocal('get_history', { query: _query }, () => ({ items: [], total: 0 }));
  },

  getLanguages(): Promise<LanguageOption[]> {
    return invokeOrLocal('get_languages', {}, () => FALLBACK_LANGUAGES);
  },

  ensureLangPack(_lang: string): Promise<void> {
    return invokeOrLocal('ensure_lang_pack', { lang: _lang }, () => {
      throw new Error('移动端模型下载尚未接入（M3）');
    });
  },

  getDiagnostics(): Promise<DiagnosticsReport> {
    return invokeOrLocal('get_diagnostics', {}, () => localDiagnostics());
  },

  /**
   * Subscribe to live subtitle events.
   * TODO(M3): listen to the Tauri `subtitle` event channel once the mobile
   * shell is wired; no synthetic subtitle stream is emitted before that.
   */
  subscribeSubtitles(_listener: (subtitle: Subtitle) => void): UnlistenFn {
    return () => undefined;
  },

  /** Subscribe to engine status (TODO M3: Tauri `engine_status` channel). */
  subscribeEngineStatus(_listener: (status: EngineStatus) => void): UnlistenFn {
    return () => undefined;
  },
};
