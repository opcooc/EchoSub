import { create } from "zustand";
import { api, errorText } from "@/lib/ipc";
import type { ModelInfo, ModelProgressEvent } from "@/lib/types";

interface ModelsState {
  models: ModelInfo[];
  loading: boolean;
  refreshing: boolean;
  error: string | null;
  selectedIds: string[];
  load: () => Promise<void>;
  refreshCatalog: () => Promise<void>;
  download: (kind: string, id: string) => Promise<void>;
  pause: (id: string) => Promise<void>;
  resume: (kind: string, id: string) => Promise<void>;
  activate: (id: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  importModel: (path: string) => Promise<ModelInfo>;
  pauseAll: () => Promise<void>;
  cleanupUnused: () => Promise<number>;
  handleProgress: (event: ModelProgressEvent) => void;
  toggleSelect: (id: string, selected: boolean) => void;
  setSelectedIds: (ids: string[]) => void;
  clearSelection: () => void;
}

export const useModelsStore = create<ModelsState>((set, get) => ({
  models: [],
  loading: false,
  refreshing: false,
  error: null,
  selectedIds: [],

  load: async () => {
    set({ loading: true, error: null });
    try {
      const models = await api.listModels();
      set({ models, loading: false });
    } catch (error) {
      set({ loading: false, error: errorText(error) });
    }
  },

  refreshCatalog: async () => {
    set({ refreshing: true, error: null });
    try {
      await new Promise((resolve) => setTimeout(resolve, 450));
      const models = await api.listModels();
      set({ models, refreshing: false });
    } catch (error) {
      set({ refreshing: false, error: errorText(error) });
      throw error;
    }
  },

  download: async (kind, id) => {
    try {
      await api.downloadModel(kind, id);
      set((s) => ({
        models: s.models.map((m) =>
          m.id === id && m.state !== "downloaded" ? { ...m, state: "downloading", speed: null } : m,
        ),
      }));
      void get().load();
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  pause: async (id) => {
    try {
      await api.pauseDownload(id);
      set((s) => ({
        models: s.models.map((m) =>
          m.id === id ? { ...m, state: "paused", speed: null } : m,
        ),
      }));
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  resume: async (kind, id) => {
    await get().download(kind, id);
  },

  activate: async (id) => {
    try {
      await api.activateModel(id);
      await get().load();
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  remove: async (id) => {
    try {
      await api.deleteModel(id);
      set((s) => ({
        models: s.models.map((m) =>
          m.id === id
            ? { ...m, state: "not_downloaded", progress: 0, path: null, speed: null, isActive: false }
            : m,
        ),
        selectedIds: s.selectedIds.filter((x) => x !== id),
      }));
      void get().load();
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  importModel: async (path) => {
    const model = await api.importModel(path);
    await get().load();
    return model;
  },

  pauseAll: async () => {
    const downloading = get().models.filter((m) => m.state === "downloading" || m.state === "verifying");
    for (const model of downloading) {
      try {
        await api.pauseDownload(model.id);
      } catch {
        // Best-effort: continue pausing the rest.
      }
    }
    await get().load();
  },

  cleanupUnused: async () => {
    const candidates = get().models.filter(
      (m) => m.state === "downloaded" && !m.isActive && m.kind !== "langpack",
    );
    let count = 0;
    for (const model of candidates) {
      try {
        await api.deleteModel(model.id);
        count += 1;
      } catch {
        // Keep going; partial cleanup is still useful.
      }
    }
    if (count > 0) await get().load();
    return count;
  },

  handleProgress: (event) => {
    set((s) => {
      let found = false;
      const models = s.models.map((m) => {
        if (m.id !== event.id) return m;
        found = true;
        let state = m.state;
        let progress = event.progress;
        if (event.state === "downloading") state = "downloading";
        else if (event.state === "paused") state = "paused";
        else if (event.state === "verifying") state = "verifying";
        else if (event.state === "done") {
          // A "done" progress event with zero progress comes from deletion in the mock.
          if (event.progress <= 0) return m;
          state = "downloaded";
          progress = 1;
        } else if (event.state === "error") state = "error";
        return {
          ...m,
          state,
          progress: Math.max(0, Math.min(1, progress)),
          speed: event.speed ?? null,
        };
      });
      return { models };
    });
  },

  toggleSelect: (id, selected) => {
    set((s) => ({
      selectedIds: selected ? [...new Set([...s.selectedIds, id])] : s.selectedIds.filter((x) => x !== id),
    }));
  },

  setSelectedIds: (ids) => set({ selectedIds: [...new Set(ids)] }),

  clearSelection: () => set({ selectedIds: [] }),
}));
