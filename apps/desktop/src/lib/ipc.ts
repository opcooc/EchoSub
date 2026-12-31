import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import type {
  ApiError,
  AppInfo,
  AppSettings,
  CaptureConfig,
  DetectedLang,
  DiagnosticsReport,
  EventChannel,
  EventMap,
  ExportFormat,
  HistoryPage,
  HistoryQuery,
  LanguageOption,
  MetricsSnapshot,
  ModelInfo,
  ProviderConfig,
  ProviderTestResult,
  SubtitleRecord,
  Term,
  UnlistenFn,
} from "./types";

/** Tauri v2 exposes `__TAURI_INTERNALS__` on window; a plain browser does not. */
export function detectTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const isTauri: boolean = detectTauri();

/** Raw command invocation — always through the Tauri desktop backend. */
export async function invoke<T = unknown>(
  command: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  if (!isTauri) {
    throw new Error("EchoSub 需要运行在 Tauri 桌面端（cd apps/desktop && pnpm tauri dev）");
  }
  return tauriInvoke<T>(command, args);
}

/** Raw event subscription — always through the Tauri event bus. */
export async function listen<K extends EventChannel>(
  channel: K,
  handler: (payload: EventMap[K]) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => {};
  const unlisten = await tauriListen<EventMap[K]>(channel, (event) => handler(event.payload));
  return () => {
    unlisten();
  };
}

/**
 * Typed command helpers — one function per command in docs/ipc-contract.md §2.
 */
export const api = {
  // Capture / engine
  startCapture: (cfg: CaptureConfig) => invoke<null>("start_capture", { cfg }),
  stopCapture: () => invoke<null>("stop_capture"),
  pause: () => invoke<null>("pause"),
  resume: () => invoke<null>("resume"),
  setTargetLang: (lang: string) => invoke<null>("set_target_lang", { lang }),
  setSourceLang: (lang: string | null) => invoke<null>("set_source_lang", { lang }),
  getDetectedLang: () => invoke<DetectedLang | null>("get_detected_lang"),
  ensureLangPack: (lang: string) => invoke<null>("ensure_lang_pack", { lang }),

  // Models
  loadModel: (path: string) => invoke<null>("load_model", { path }),
  unloadModel: () => invoke<null>("unload_model"),
  listModels: () => invoke<ModelInfo[]>("list_models"),
  activateModel: (id: string) => invoke<null>("activate_model", { id }),
  importModel: (path: string) => invoke<ModelInfo>("import_model", { path }),
  downloadModel: (kind: string, id: string) => invoke<null>("download_model", { kind, id }),
  pauseDownload: (id: string) => invoke<null>("pause_download", { id }),
  deleteModel: (id: string) => invoke<null>("delete_model", { id }),

  // Cloud providers
  getProviders: () => invoke<ProviderConfig[]>("get_providers"),
  saveProvider: (cfg: ProviderConfig, apiKey?: string) =>
    invoke<null>("save_provider", apiKey !== undefined ? { cfg, apiKey } : { cfg }),
  testConnection: (provider: string) =>
    invoke<ProviderTestResult>("test_connection", { provider }),

  // Metrics / export / settings
  getMetrics: () => invoke<MetricsSnapshot>("get_metrics"),
  exportSubtitles: (format: ExportFormat, path?: string) =>
    invoke<string>("export_subtitles", path ? { format, path } : { format }),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (cfg: AppSettings) => invoke<null>("save_settings", { cfg }),

  // Overlay window
  showOverlay: () => invoke<null>("show_overlay"),
  hideOverlay: () => invoke<null>("hide_overlay"),
  setClickThrough: (enabled: boolean) => invoke<null>("set_click_through", { enabled }),
  setOverlayBounds: (x: number, y: number, width?: number, height?: number) =>
    invoke<null>(
      "set_overlay_bounds",
      width !== undefined && height !== undefined ? { x, y, width, height } : { x, y },
    ),

  // History
  getHistory: (query: HistoryQuery) => invoke<HistoryPage>("get_history", { query }),
  deleteHistoryRecord: (id: number) => invoke<null>("delete_history_record", { id }),
  clearHistory: () => invoke<null>("clear_history"),

  // Terms / languages / diagnostics / info
  getTerms: () => invoke<Term[]>("get_terms"),
  saveTerms: (terms: Term[]) => invoke<null>("save_terms", { terms }),
  getLanguages: () => invoke<LanguageOption[]>("get_languages"),
  getDiagnostics: () => invoke<DiagnosticsReport>("get_diagnostics"),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
};

/** Directory picker backed by the native Tauri dialog. */
export async function chooseDirectory(current?: string): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const dialog = await import("@tauri-apps/plugin-dialog");
    const selected = await dialog.open({
      directory: true,
      multiple: false,
      defaultPath: current || undefined,
    });
    return typeof selected === "string" ? selected : null;
  } catch {
    return null;
  }
}

/** Format any thrown value (ApiError object, Tauri string, Error) for display. */
export function errorText(error: unknown, fallback = "Unknown error"): string {
  if (!error) return fallback;
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message || fallback;
  if (typeof error === "object") {
    const maybe = error as Partial<ApiError> & { message?: unknown };
    if (typeof maybe.message === "string") return maybe.message;
    try {
      return JSON.stringify(error);
    } catch {
      return fallback;
    }
  }
  return String(error);
}

export function toApiError(error: unknown): ApiError {
  if (error && typeof error === "object" && "kind" in error) {
    const candidate = error as ApiError;
    if (typeof candidate.kind === "string") return candidate;
  }
  return { kind: "engine", message: errorText(error) };
}

export type { SubtitleRecord };
