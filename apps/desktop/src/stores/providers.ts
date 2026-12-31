import { create } from "zustand";
import { api, errorText } from "@/lib/ipc";
import type { ProviderConfig, ProviderStatusEvent, ProviderTestResult } from "@/lib/types";

interface ProvidersState {
  providers: ProviderConfig[];
  loading: boolean;
  error: string | null;
  statuses: Record<string, ProviderStatusEvent>;
  load: () => Promise<void>;
  save: (cfg: ProviderConfig, apiKey?: string) => Promise<void>;
  test: (providerId: string) => Promise<ProviderTestResult>;
  handleStatus: (event: ProviderStatusEvent) => void;
  clearStatus: (providerId: string) => void;
}

export const useProvidersStore = create<ProvidersState>((set, get) => ({
  providers: [],
  loading: false,
  error: null,
  statuses: {},

  load: async () => {
    set({ loading: true, error: null });
    try {
      const providers = await api.getProviders();
      set({ providers, loading: false });
    } catch (error) {
      set({ loading: false, error: errorText(error) });
    }
  },

  save: async (cfg, apiKey) => {
    try {
      await api.saveProvider(cfg, apiKey);
      set((s) => ({
        providers: s.providers.map((p) => {
          if (p.id === cfg.id) {
            return { ...cfg, hasKey: apiKey ? true : cfg.hasKey };
          }
          return cfg.isActive ? { ...p, isActive: false } : p;
        }),
      }));
      await get().load();
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  test: async (providerId) => {
    set((s) => ({
      statuses: { ...s.statuses, [providerId]: { provider: providerId, state: "testing" } },
    }));
    try {
      const result = await api.testConnection(providerId);
      set((s) => ({
        statuses: {
          ...s.statuses,
          [providerId]: {
            provider: providerId,
            state: result.ok ? "ok" : "error",
            rttMs: result.rttMs ?? undefined,
            message: result.message ?? undefined,
          },
        },
      }));
      return result;
    } catch (error) {
      const message = errorText(error);
      set((s) => ({
        statuses: {
          ...s.statuses,
          [providerId]: { provider: providerId, state: "error", message },
        },
      }));
      return { ok: false, rttMs: null, message };
    }
  },

  handleStatus: (event) => {
    set((s) => ({ statuses: { ...s.statuses, [event.provider]: event } }));
  },

  clearStatus: (providerId) => {
    set((s) => {
      const next = { ...s.statuses };
      delete next[providerId];
      return { statuses: next };
    });
  },
}));
