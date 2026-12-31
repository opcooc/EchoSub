import { create } from "zustand";
import { api } from "@/lib/ipc";

export type Page = "live" | "history" | "settings";
export type SettingsTab = "general" | "engine" | "subtitle" | "appearance" | "about";

const ONBOARDED_KEY = "echosub.onboarded";

export function isOnboarded(): boolean {
  try {
    return localStorage.getItem(ONBOARDED_KEY) === "1";
  } catch {
    return true;
  }
}

export function markOnboarded(): void {
  try {
    localStorage.setItem(ONBOARDED_KEY, "1");
  } catch {
    // ignore storage errors
  }
}

interface UiState {
  page: Page;
  settingsTab: SettingsTab;
  sourceDialogOpen: boolean;
  modelLibraryOpen: boolean;
  termsOpen: boolean;
  onboardingOpen: boolean;
  stopConfirmOpen: boolean;
  clearHistoryConfirmOpen: boolean;
  overlayVisible: boolean;
  mainAlwaysOnTop: boolean;
  navigate: (page: Page) => void;
  openSettings: (tab?: SettingsTab) => void;
  setSettingsTab: (tab: SettingsTab) => void;
  openSourceDialog: () => void;
  closeSourceDialog: () => void;
  openModelLibrary: () => void;
  closeModelLibrary: () => void;
  openTerms: () => void;
  closeTerms: () => void;
  openOnboarding: () => void;
  closeOnboarding: () => void;
  setStopConfirmOpen: (open: boolean) => void;
  setClearHistoryConfirmOpen: (open: boolean) => void;
  setOverlayVisible: (visible: boolean) => void;
  toggleOverlay: () => Promise<boolean>;
  setMainAlwaysOnTop: (value: boolean) => Promise<void>;
}

export const useUiStore = create<UiState>((set, get) => ({
  page: "live",
  settingsTab: "general",
  sourceDialogOpen: false,
  modelLibraryOpen: false,
  termsOpen: false,
  onboardingOpen: false,
  stopConfirmOpen: false,
  clearHistoryConfirmOpen: false,
  overlayVisible: false,
  mainAlwaysOnTop: false,

  navigate: (page) => set({ page }),
  openSettings: (tab) => set({ page: "settings", settingsTab: tab ?? get().settingsTab }),
  setSettingsTab: (tab) => set({ settingsTab: tab }),
  openSourceDialog: () => set({ sourceDialogOpen: true }),
  closeSourceDialog: () => set({ sourceDialogOpen: false }),
  openModelLibrary: () => set({ modelLibraryOpen: true }),
  closeModelLibrary: () => set({ modelLibraryOpen: false }),
  openTerms: () => set({ termsOpen: true }),
  closeTerms: () => set({ termsOpen: false }),
  openOnboarding: () => set({ onboardingOpen: true }),
  closeOnboarding: () => {
    markOnboarded();
    set({ onboardingOpen: false });
  },
  setStopConfirmOpen: (open) => set({ stopConfirmOpen: open }),
  setClearHistoryConfirmOpen: (open) => set({ clearHistoryConfirmOpen: open }),
  setOverlayVisible: (visible) => set({ overlayVisible: visible }),

  toggleOverlay: async () => {
    const next = !get().overlayVisible;
    try {
      if (next) {
        await api.showOverlay();
      } else {
        await api.hideOverlay();
      }
      set({ overlayVisible: next });
      return next;
    } catch {
      return get().overlayVisible;
    }
  },

  setMainAlwaysOnTop: async (value) => {
    set({ mainAlwaysOnTop: value });
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().setAlwaysOnTop(value);
    } catch {
      // Window API may be unavailable in restricted capabilities; keep UI state.
    }
  },
}));
