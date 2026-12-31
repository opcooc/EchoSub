import { Toast } from "@heroui/react";
import { useCallback, useEffect } from "react";
import { Onboarding } from "@/components/Onboarding";
import { Sidebar } from "@/components/layout/Sidebar";
import { Topbar } from "@/components/layout/Topbar";
import { ModelLibraryDialog } from "@/components/subtitle/ModelLibraryDialog";
import { TermsDialog } from "@/components/subtitle/TermsDialog";
import { captureConfigFromSettings } from "@/lib/defaults";
import { getRequiredModelStatus, missingRequirementLabels } from "@/lib/requirements";
import { useI18n } from "@/lib/i18n";
import { api, detectTauri, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess, notifyWarning } from "@/lib/notify";
import { HistoryPage } from "@/pages/History";
import { LivePage } from "@/pages/Live";
import { SettingsPage } from "@/pages/Settings";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useProvidersStore } from "@/stores/providers";
import { useSettingsStore } from "@/stores/settings";
import { isOnboarded, useUiStore, type SettingsTab } from "@/stores/ui";

const SETTINGS_TABS: SettingsTab[] = ["general", "engine", "subtitle", "appearance", "about"];

export default function App() {
  const { t, fmt } = useI18n();
  const page = useUiStore((s) => s.page);

  // One-time startup loads and URL-driven navigation.
  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const pageParam = params.get("page");
    if (pageParam === "live" || pageParam === "history" || pageParam === "settings") {
      useUiStore.getState().navigate(pageParam);
    }
    const tabParam = params.get("tab");
    if (tabParam && (SETTINGS_TABS as string[]).includes(tabParam)) {
      useUiStore.getState().setSettingsTab(tabParam as SettingsTab);
    }

    const settingsStore = useSettingsStore.getState();
    if (!settingsStore.loadedFromBackend) void settingsStore.load();
    void useEngineStore.getState().init();
    void useModelsStore.getState().load();
    void useProvidersStore.getState().load();
  }, []);

  // Tauri custom "navigate" event (e.g. from overlay toolbar / tray).
  useEffect(() => {
    if (!detectTauri()) return undefined;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<{ page?: string; tab?: string }>("navigate", (event) => {
          const payload = event.payload;
          if (!payload) return;
          if (payload.page === "live" || payload.page === "history" || payload.page === "settings") {
            useUiStore.getState().navigate(payload.page);
          }
          if (payload.tab && (SETTINGS_TABS as string[]).includes(payload.tab)) {
            useUiStore.getState().setSettingsTab(payload.tab as SettingsTab);
          }
        }),
      )
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // First-run onboarding + mandatory remote-model gate: the installer has no
  // models, so the download guide stays open until the required models exist.
  useEffect(() => {
    const check = () => {
      const settingsLoaded = useSettingsStore.getState().loaded;
      const models = useModelsStore.getState().models;
      if (!settingsLoaded || models.length === 0) return;
      const status = getRequiredModelStatus(models, useSettingsStore.getState().settings);
      if (!isOnboarded() || !status.ready) {
        useUiStore.getState().openOnboarding();
      }
    };
    check();
    const unsubSettings = useSettingsStore.subscribe(check);
    const unsubModels = useModelsStore.subscribe(check);
    return () => {
      unsubSettings();
      unsubModels();
    };
  }, []);

  const quickToggle = useCallback(async () => {
    const engine = useEngineStore.getState();
    if (engine.runtime !== "idle") {
      useUiStore.getState().setStopConfirmOpen(true);
      return;
    }
    const currentSettings = useSettingsStore.getState().settings;
    const reqStatus = getRequiredModelStatus(useModelsStore.getState().models, currentSettings);
    if (!reqStatus.ready) {
      notifyWarning(
        t.live.startFailedTitle,
        fmt(t.onboarding.mustDownloadHint, {}),
      );
      useUiStore.getState().openOnboarding();
      return;
    }
    const cfg = engine.captureConfig ?? captureConfigFromSettings(currentSettings);
    if (!cfg.outputEnabled && !cfg.micEnabled) {
      notifyWarning(t.live.startFailedTitle, t.sourceDialog.atLeastOne);
      return;
    }
    try {
      await engine.start(cfg);
      notifySuccess(t.toasts.started);
    } catch (error) {
      notifyError(t.live.startFailedTitle, errorText(error));
    }
  }, [t]);

  const quickPause = useCallback(async () => {
    const engine = useEngineStore.getState();
    try {
      if (engine.status.state === "running") {
        await engine.pause();
        notifyInfo(t.toasts.paused);
      } else if (engine.status.state === "paused") {
        await engine.resume();
        notifyInfo(t.toasts.resumed);
      }
    } catch (error) {
      notifyError(errorText(error));
    }
  }, [t]);

  const quickOverlay = useCallback(async () => {
    try {
      await useUiStore.getState().toggleOverlay();
    } catch (error) {
      notifyError(errorText(error));
    }
  }, []);

  // Global keyboard shortcuts (design §7.5).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      if (!mod || event.altKey) return;
      const key = event.key.toLowerCase();
      if (!event.shiftKey) {
        if (key === "1") {
          event.preventDefault();
          useUiStore.getState().navigate("live");
        } else if (key === "2") {
          event.preventDefault();
          useUiStore.getState().navigate("history");
        } else if (key === "3") {
          event.preventDefault();
          useUiStore.getState().navigate("settings");
        } else if (key === ",") {
          event.preventDefault();
          useUiStore.getState().openSettings();
        }
      } else {
        if (key === "t") {
          event.preventDefault();
          void quickToggle();
        } else if (key === "p") {
          event.preventDefault();
          void quickPause();
        } else if (key === "l") {
          event.preventDefault();
          void quickOverlay();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [quickToggle, quickPause, quickOverlay]);

  return (
    <>
      <div className="flex h-screen w-screen overflow-hidden bg-background font-sans text-[13px] leading-normal tracking-[0.01em] text-foreground antialiased">
        <Sidebar />
        <div className="flex min-w-0 flex-1 flex-col">
          <Topbar />
          <main className="min-h-0 flex-1 overflow-hidden">
            {page === "live" ? <LivePage /> : null}
            {page === "history" ? <HistoryPage /> : null}
            {page === "settings" ? <SettingsPage /> : null}
          </main>
        </div>
      </div>

      <ModelLibraryDialog />
      <TermsDialog />
      <Onboarding />
      <Toast.Provider
        placement="bottom end"
        maxVisibleToasts={3}
        className={page === "live" ? "toast-region--raised" : undefined}
      />
    </>
  );
}
