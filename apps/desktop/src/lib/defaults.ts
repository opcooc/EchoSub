import { APPEARANCE_DEFAULTS } from "./appearanceDefaults";
import type {
  AppSettings,
  CaptureConfig,
  LanguageOption,
  ProviderConfig,
  Term,
} from "./types";

export function createDefaultSettings(): AppSettings {
  return {
    // general
    launchOnStartup: false,
    autoStartSubtitles: false,
    minimizeToTray: true,
    uiLang: "zh",
    telemetry: false,

    // engine
    engineType: "local",
    localModelId: "hy-mt3-streamrevise-q4_k_m",
    nCtx: 2048,
    gpuLayers: -1,
    decodeMode: "greedy",
    repeatPenalty: 1.0,
    nPredict: 160,
    cachePrompt: true,
    speculativeDecoding: false,
    inferenceBackend: "auto",
    asrEngine: "tinyasr",
    sourceLang: null,
    targetLang: "zh",
    autoDownloadLangPacks: true,
    vadThreshold: 0.5,
    silenceMs: 500,
    maxSentenceMs: 12000,
    cloudAsrBaseUrl: "",
    cloudAsrModel: "",
    cloudAsrKeyRef: "",
    providerId: "openai",
    cloudModel: "gpt-4o-mini",
    downloadRegion: "auto",

    // subtitle
    captureOutput: true,
    captureMic: false,
    subtitleContent: "bilingual",
    showSource: true,
    keepCount: 200,
    debounceMs: 200,
    exportFormat: "off",
    exportDir: "",
    punctuationPost: true,
    micShowSource: true,
    micShowTranslation: true,

    // appearance
    ...APPEARANCE_DEFAULTS,
  };
}

/**
 * Forgiving merge of persisted/bridged settings (e.g. an older Rust build)
 * with current defaults, keeping only known keys and preserving types.
 */
export function mergeSettings(raw: unknown): AppSettings {
  const base = createDefaultSettings();
  if (!raw || typeof raw !== "object") return base;
  const obj = raw as Record<string, unknown>;
  const out: Record<string, unknown> = { ...base };
  for (const [key, fallback] of Object.entries(base)) {
    const value = obj[key];
    if (value === undefined) continue;
    if (fallback === null) {
      out[key] = typeof value === "string" && value.length > 0 ? value : null;
    } else if (typeof fallback === "number") {
      if (typeof value === "number" && Number.isFinite(value)) out[key] = value;
    } else if (typeof fallback === "boolean") {
      if (typeof value === "boolean") out[key] = value;
    } else if (typeof fallback === "string") {
      if (typeof value === "string") out[key] = value;
    }
  }
  return out as unknown as AppSettings;
}

/** Build the CaptureConfig sent to `start_capture` from persisted settings. */
export function captureConfigFromSettings(
  settings: AppSettings,
  overrides: Partial<CaptureConfig> = {},
): CaptureConfig {
  return {
    outputEnabled: settings.captureOutput,
    outputDevice: null,
    outputApp: null,
    micEnabled: settings.captureMic,
    micDevice: null,
    micLang: null,
    micTargetLang: settings.targetLang === "en" ? "zh" : "en",
    showMicSource: settings.micShowSource,
    showMicTranslation: settings.micShowTranslation,
    ...overrides,
  };
}

export const FALLBACK_LANGUAGES: LanguageOption[] = [
  { code: "zh", zhName: "中文（简体）", enName: "Chinese (Simplified)" },
  { code: "zh-TW", zhName: "中文（繁体）", enName: "Chinese (Traditional)" },
  { code: "en", zhName: "英语", enName: "English" },
  { code: "ja", zhName: "日语", enName: "Japanese" },
  { code: "ko", zhName: "韩语", enName: "Korean" },
  { code: "fr", zhName: "法语", enName: "French" },
  { code: "de", zhName: "德语", enName: "German" },
  { code: "es", zhName: "西班牙语", enName: "Spanish" },
  { code: "ru", zhName: "俄语", enName: "Russian" },
  { code: "pt", zhName: "葡萄牙语", enName: "Portuguese" },
  { code: "it", zhName: "意大利语", enName: "Italian" },
  { code: "ar", zhName: "阿拉伯语", enName: "Arabic" },
  { code: "hi", zhName: "印地语", enName: "Hindi" },
  { code: "th", zhName: "泰语", enName: "Thai" },
  { code: "vi", zhName: "越南语", enName: "Vietnamese" },
  { code: "id", zhName: "印尼语", enName: "Indonesian" },
  { code: "tr", zhName: "土耳其语", enName: "Turkish" },
  { code: "nl", zhName: "荷兰语", enName: "Dutch" },
  { code: "pl", zhName: "波兰语", enName: "Polish" },
  { code: "uk", zhName: "乌克兰语", enName: "Ukrainian" },
];

export const DEFAULT_TERMS: Term[] = [];

export const DEFAULT_PROVIDERS: ProviderConfig[] = [
  {
    id: "openai",
    name: "OpenAI 兼容",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    keyRef: "provider:openai",
    isActive: false,
    hasKey: false,
    models: ["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini", "gpt-4.1"],
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    model: "openai/gpt-4o-mini",
    keyRef: "provider:openrouter",
    isActive: false,
    hasKey: false,
    models: ["openai/gpt-4o-mini", "google/gemini-2.5-flash", "anthropic/claude-haiku-4.5"],
  },
  {
    id: "siliconflow",
    name: "SiliconFlow",
    baseUrl: "https://api.siliconflow.cn/v1",
    model: "Qwen/Qwen2.5-7B-Instruct",
    keyRef: "provider:siliconflow",
    isActive: false,
    hasKey: false,
    models: ["Qwen/Qwen2.5-7B-Instruct", "Qwen/Qwen3-8B", "deepseek-ai/DeepSeek-V3"],
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    keyRef: "provider:deepseek",
    isActive: false,
    hasKey: false,
    models: ["deepseek-chat", "deepseek-reasoner"],
  },
  {
    id: "custom",
    name: "自定义",
    baseUrl: "",
    model: null,
    keyRef: "provider:custom",
    isActive: false,
    hasKey: false,
    models: [],
  },
];

export const PROVIDER_PRESETS: Record<string, { baseUrl: string; model: string; models: string[] }> = {
  openai: {
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    models: ["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini", "gpt-4.1"],
  },
  openrouter: {
    baseUrl: "https://openrouter.ai/api/v1",
    model: "openai/gpt-4o-mini",
    models: ["openai/gpt-4o-mini", "google/gemini-2.5-flash", "anthropic/claude-haiku-4.5"],
  },
  siliconflow: {
    baseUrl: "https://api.siliconflow.cn/v1",
    model: "Qwen/Qwen2.5-7B-Instruct",
    models: ["Qwen/Qwen2.5-7B-Instruct", "Qwen/Qwen3-8B", "deepseek-ai/DeepSeek-V3"],
  },
  deepseek: {
    baseUrl: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    models: ["deepseek-chat", "deepseek-reasoner"],
  },
  custom: { baseUrl: "", model: "", models: [] },
};
