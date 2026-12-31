import { mergeSettings } from "./defaults";
import { api, listen } from "./ipc";
import { notify } from "./notify";
import type { EventChannel, EventMap, UnlistenFn } from "./types";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useProvidersStore } from "@/stores/providers";
import { useSettingsStore } from "@/stores/settings";
import { useSubtitlesStore } from "@/stores/subtitles";

/**
 * Single point where backend events are fanned out into zustand stores and
 * HeroUI toasts. Called once from main.tsx for both the main and overlay windows.
 */
export function initEventBridge(): () => void {
  const unlisteners: UnlistenFn[] = [];
  let disposed = false;

  const bind = async <K extends EventChannel>(channel: K, handler: (payload: EventMap[K]) => void) => {
    try {
      const unlisten = await listen(channel, (payload) => {
        if (disposed) return;
        handler(payload);
      });
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    } catch (error) {
      console.error(`[eventBridge] failed to subscribe to ${channel}`, error);
    }
  };

  void bind("subtitle", (subtitle) => {
    const keepCount = useSettingsStore.getState().settings.keepCount;
    useSubtitlesStore.getState().push(subtitle, keepCount);
  });

  void bind("engine_status", (status) => {
    useEngineStore.getState().handleStatus(status);
  });

  void bind("audio_level", (event) => {
    useEngineStore.getState().handleLevel(event);
  });

  void bind("detected_lang", (detected) => {
    useEngineStore.getState().handleDetected(detected);
  });

  void bind("model_progress", (event) => {
    useModelsStore.getState().handleProgress(event);
  });

  void bind("provider_status", (event) => {
    useProvidersStore.getState().handleStatus(event);
  });

  void bind("toast", (event) => {
    notify(event.level, event.title, event.message);
  });

  void bind("settings_changed", (next) => {
    const store = useSettingsStore.getState();
    // Never clobber local edits that are still waiting for their save to land.
    if (store.saving || store.dirty) return;
    store.replace(mergeSettings(next));
  });

  return () => {
    disposed = true;
    for (const unlisten of unlisteners) {
      try {
        unlisten();
      } catch {
        // ignore
      }
    }
    unlisteners.length = 0;
  };
}
