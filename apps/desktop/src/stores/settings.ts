import { create } from "zustand";
import { APPEARANCE_DEFAULTS } from "@/lib/appearanceDefaults";
import { createDefaultSettings, mergeSettings } from "@/lib/defaults";
import { api, errorText } from "@/lib/ipc";
import type { AppSettings, AppearanceTheme } from "@/lib/types";

export function resolveTheme(theme: AppearanceTheme): "dark" | "light" {
  if (theme === "dark" || theme === "light") return theme;
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "dark";
}

export function applyThemeToDocument(theme: AppearanceTheme): void {
  if (typeof document === "undefined") return;
  const resolved = resolveTheme(theme);
  const root = document.documentElement;
  root.classList.remove("dark", "light");
  root.classList.add(resolved);
  root.setAttribute("data-theme", resolved);
  root.style.colorScheme = resolved;
}

interface SettingsState {
  settings: AppSettings;
  loaded: boolean;
  loadedFromBackend: boolean;
  saving: boolean;
  /** True while local edits are waiting for the debounced save. */
  dirty: boolean;
  lastSavedAt: number | null;
  saveError: string | null;
  load: () => Promise<void>;
  update: (patch: Partial<AppSettings>) => void;
  replace: (next: AppSettings) => void;
  resetAppearance: () => void;
  saveNow: () => Promise<void>;
}

let saveTimer: ReturnType<typeof setTimeout> | null = null;
let mediaBound = false;

function bindSystemThemeListener() {
  if (mediaBound || typeof window === "undefined" || typeof window.matchMedia !== "function") return;
  mediaBound = true;
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  const onChange = () => {
    const current = useSettingsStore.getState().settings.theme;
    if (current === "system") applyThemeToDocument("system");
  };
  if (typeof mq.addEventListener === "function") mq.addEventListener("change", onChange);
  else if (typeof mq.addListener === "function") mq.addListener(onChange);
}

export const useSettingsStore = create<SettingsState>((set, get) => {
  const scheduleSave = () => {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      void get().saveNow();
    }, 350);
  };

  return {
    settings: createDefaultSettings(),
    loaded: false,
    loadedFromBackend: false,
    saving: false,
    dirty: false,
    lastSavedAt: null,
    saveError: null,

    load: async () => {
      bindSystemThemeListener();
      try {
        const raw = await api.getSettings();
        const next = mergeSettings(raw);
        set({ settings: next, loaded: true, loadedFromBackend: true });
        applyThemeToDocument(next.theme);
      } catch (error) {
        set({ loaded: true, saveError: errorText(error) });
        applyThemeToDocument(get().settings.theme);
      }
    },

    update: (patch) => {
      const prev = get().settings;
      const next = { ...prev, ...patch };
      set({ settings: next, dirty: true });
      if (patch.theme !== undefined && patch.theme !== prev.theme) {
        applyThemeToDocument(next.theme);
      }
      scheduleSave();
    },

    replace: (next) => {
      set({ settings: next, dirty: false });
      applyThemeToDocument(next.theme);
    },

    resetAppearance: () => {
      const { theme: _theme, ...rest } = APPEARANCE_DEFAULTS;
      get().update(rest);
    },

    saveNow: async () => {
      if (saveTimer) {
        clearTimeout(saveTimer);
        saveTimer = null;
      }
      if (!get().loaded) return;
      set({ saving: true, saveError: null });
      try {
        await api.saveSettings(get().settings);
        // Keep dirty if another local edit landed while the save was in flight.
        set((s) => ({ saving: false, dirty: s.dirty && saveTimer !== null, lastSavedAt: Date.now() }));
      } catch (error) {
        set({ saving: false, saveError: errorText(error) });
      }
    },
  };
});
