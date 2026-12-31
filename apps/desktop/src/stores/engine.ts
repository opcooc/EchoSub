import { create } from "zustand";
import { api, errorText } from "@/lib/ipc";
import type {
  AudioLevelEvent,
  CaptureConfig,
  DetectedLang,
  EngineStatus,
  MetricsSnapshot,
} from "@/lib/types";

export type RuntimeMode = "idle" | "running" | "paused";

const EMPTY_METRICS: MetricsSnapshot = {
  latencyP50Ms: 0,
  latencyP90Ms: 0,
  lcp: 0,
  prefixHitRate: 0,
  vramMb: null,
  backend: null,
};

interface EngineStoreState {
  status: EngineStatus;
  runtime: RuntimeMode;
  metrics: MetricsSnapshot;
  levels: { output: number; mic: number };
  detectedLang: DetectedLang | null;
  captureConfig: CaptureConfig | null;
  lastError: string | null;
  starting: boolean;
  metricsTimer: ReturnType<typeof setInterval> | null;
  init: () => Promise<void>;
  handleStatus: (status: EngineStatus) => void;
  handleLevel: (event: AudioLevelEvent) => void;
  handleDetected: (detected: DetectedLang | null) => void;
  setCaptureConfig: (cfg: CaptureConfig | null) => void;
  start: (cfg: CaptureConfig) => Promise<void>;
  stop: () => Promise<void>;
  pause: () => Promise<void>;
  resume: () => Promise<void>;
  togglePause: () => Promise<void>;
  refreshMetrics: () => Promise<void>;
  clearError: () => void;
}

export const useEngineStore = create<EngineStoreState>((set, get) => ({
  status: { state: "idle" },
  runtime: "idle",
  metrics: EMPTY_METRICS,
  levels: { output: 0, mic: 0 },
  detectedLang: null,
  captureConfig: null,
  lastError: null,
  starting: false,
  metricsTimer: null,

  init: async () => {
    try {
      const [detected] = await Promise.all([api.getDetectedLang(), get().refreshMetrics()]);
      if (detected) set({ detectedLang: detected });
    } catch {
      // Metrics/detection are best-effort at startup.
    }
    if (!get().metricsTimer) {
      const timer = setInterval(() => {
        void get().refreshMetrics();
      }, 2000);
      set({ metricsTimer: timer });
    }
  },

  handleStatus: (status) => {
    const runtime: RuntimeMode =
      status.state === "running" || status.state === "loading"
        ? "running"
        : status.state === "paused"
          ? "paused"
          : "idle";
    set((s) => ({
      status,
      runtime,
      starting: status.state === "loading" ? true : false,
      lastError: status.state === "error" ? status.message ?? s.lastError : status.state === "idle" ? null : s.lastError,
      levels:
        status.state === "idle"
          ? { output: 0, mic: 0 }
          : s.levels,
    }));
  },

  handleLevel: (event) => {
    set((s) => ({
      levels: { ...s.levels, [event.source]: Math.max(0, Math.min(1, event.level)) },
    }));
  },

  handleDetected: (detected) => {
    set({ detectedLang: detected });
  },

  setCaptureConfig: (cfg) => set({ captureConfig: cfg }),

  start: async (cfg) => {
    set({ lastError: null, starting: true, captureConfig: cfg });
    try {
      await api.startCapture(cfg);
    } catch (error) {
      set({ starting: false, runtime: "idle", lastError: errorText(error) });
      throw error;
    }
  },

  stop: async () => {
    try {
      await api.stopCapture();
    } catch (error) {
      set({ lastError: errorText(error) });
      throw error;
    } finally {
      set({
        runtime: "idle",
        status: { state: "idle" },
        starting: false,
        levels: { output: 0, mic: 0 },
        // Keep the last captureConfig so "Change source" and restart remember devices.
      });
    }
  },

  pause: async () => {
    try {
      await api.pause();
    } catch (error) {
      set({ lastError: errorText(error) });
      throw error;
    }
  },

  resume: async () => {
    try {
      await api.resume();
    } catch (error) {
      set({ lastError: errorText(error) });
      throw error;
    }
  },

  togglePause: async () => {
    if (get().runtime === "paused") await get().resume();
    else if (get().runtime === "running" && get().status.state === "running") await get().pause();
  },

  refreshMetrics: async () => {
    try {
      const metrics = await api.getMetrics();
      set({ metrics });
    } catch {
      // Keep the last metrics snapshot when polling fails transiently.
    }
  },

  clearError: () => set({ lastError: null }),
}));
