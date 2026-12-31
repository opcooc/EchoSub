import { Button, Tooltip } from "@heroui/react";
import {
  Minus,
  MousePointerClick,
  Pin,
  PinOff,
  Plus,
  Settings as SettingsIcon,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { mergeSettings } from "@/lib/defaults";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo } from "@/lib/notify";
import { subtitleColorWithAlpha } from "@/lib/subtitleStyle";
import { useSettingsStore } from "@/stores/settings";
import { useSubtitlesStore } from "@/stores/subtitles";
import { OverlayBar } from "./OverlayBar";

function alignClasses(position: string): { items: string; justify: string } {
  const [vertical = "bottom", horizontal = "center"] = position.split("-");
  return {
    items:
      vertical === "top"
        ? "items-start"
        : vertical === "middle"
          ? "items-center"
          : "items-end",
    justify:
      horizontal === "left"
        ? "justify-start"
        : horizontal === "right"
          ? "justify-end"
          : "justify-center",
  };
}

/**
 * Standalone overlay window UI (transparent, borderless). Picks up the same
 * subtitle stream and appearance settings as the main window.
 */
export function OverlayApp() {
  const { t } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const loaded = useSettingsStore((s) => s.loaded);
  const items = useSubtitlesStore((s) => s.items);

  const [now, setNow] = useState(() => Date.now());
  const [hovered, setHovered] = useState(false);
  const [startedAt] = useState(() => Date.now());

  // Transparent window root: strip the page canvas background.
  useEffect(() => {
    const html = document.documentElement;
    const body = document.body;
    const prevHtmlBg = html.style.background;
    const prevBodyBg = body.style.background;
    const prevBodyClass = body.className;
    html.style.background = "transparent";
    body.style.background = "transparent";
    body.classList.remove("bg-background", "text-foreground", "antialiased");
    return () => {
      html.style.background = prevHtmlBg;
      body.style.background = prevBodyBg;
      body.className = prevBodyClass;
    };
  }, []);

  // Load settings + keep them in sync with the main window.
  useEffect(() => {
    const store = useSettingsStore.getState();
    if (!store.loadedFromBackend) void store.load();
  }, []);

  useEffect(() => {
    const timer = setInterval(async () => {
      try {
        const raw = await api.getSettings();
        const next = mergeSettings(raw);
        const store = useSettingsStore.getState();
        if (store.saving || store.dirty) return;
        const current = store.settings;
        if (JSON.stringify(next) !== JSON.stringify(current)) {
          store.replace(next);
        }
      } catch {
        // Ignore transient polling errors.
      }
    }, 1000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);

  const maxLines = Math.max(1, Math.min(3, Math.round(settings.overlayMaxLines)));
  const entries = useMemo(() => items.slice(-maxLines), [items, maxLines]);
  const lastActivity = entries.length > 0 ? entries[entries.length - 1].updatedAt : startedAt;
  const idle = settings.overlayIdleFade && entries.length > 0 && !hovered && now - lastActivity > 8000;

  const changeFontSize = (delta: number) => {
    const next = Math.max(12, Math.min(64, settings.fontSize + delta));
    if (next === settings.fontSize) return;
    update({ fontSize: next });
    void useSettingsStore.getState().saveNow();
  };

  const toggleAlwaysOnTop = async () => {
    const next = !settings.overlayAlwaysOnTop;
    update({ overlayAlwaysOnTop: next });
    // Persist right away: the 1s settings poll must not read the stale value and
    // revert the toggle before the debounced save fires.
    void useSettingsStore.getState().saveNow();
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().setAlwaysOnTop(next);
    } catch {
      // Window capability may be unavailable; setting is still persisted.
    }
    notifyInfo(next ? t.overlay.alwaysOnTopOn : t.overlay.alwaysOnTopOff);
  };

  const toggleClickThrough = async () => {
    const next = !settings.overlayClickThrough;
    update({ overlayClickThrough: next });
    try {
      await api.setClickThrough(next);
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().setIgnoreCursorEvents(next);
      } catch {
        // Backend command already requested click-through.
      }
      notifyInfo(next ? t.overlay.clickThroughOn : t.overlay.clickThroughOff);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const openSettings = async () => {
    try {
      const { WebviewWindow } = await import("@tauri-apps/api/webviewWindow");
      const main = await WebviewWindow.getByLabel("main");
      if (main) {
        await main.show();
        await main.setFocus();
        await main.emit("navigate", { page: "settings", tab: "appearance" });
      }
    } catch {
      // Fall through to toast.
    }
    notifyInfo(t.overlay.settingsOpened);
  };

  const hideOverlay = useCallback(async () => {
    try {
      await api.hideOverlay();
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().hide();
    } catch (error) {
      notifyError(errorText(error));
    }
  }, []);

  if (!loaded) {
    return <div className="h-screen w-screen bg-transparent" />;
  }

  const alignment = alignClasses(settings.overlayPosition);

  return (
    <div
      className="group relative h-screen w-screen overflow-hidden bg-transparent"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      data-tauri-drag-region
    >
      <div
        className={["flex h-full w-full p-3", alignment.items, alignment.justify].join(" ")}
        data-tauri-drag-region
      >
        {entries.length > 0 ? (
          <OverlayBar entries={entries} settings={settings} idle={idle} />
        ) : (
          <div
            data-tauri-drag-region
            className={[
              "dark max-w-full rounded-lg border border-separator px-3.5 py-1.5 text-[13px] leading-[1.4] text-foreground shadow-sm",
              settings.overlayBlur ? "backdrop-blur-md" : "",
            ].join(" ")}
            style={{
              backgroundColor: subtitleColorWithAlpha(settings.bgColor, settings.bgOpacity),
              opacity: settings.overlayOpacity,
            }}
          >
            {t.overlay.emptyListening}
          </div>
        )}
      </div>

      {settings.overlayShowToolbar ? (
        <div
          role="toolbar"
          aria-label={t.overlay.toolbarAria}
          data-tauri-drag-region
          className="bg-overlay text-overlay-foreground shadow-overlay absolute top-2.5 right-2.5 z-10 flex items-center gap-1 rounded-lg border border-separator p-1 opacity-0 transition-opacity duration-150 group-focus-within:opacity-100 group-hover:opacity-100"
        >
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant="ghost"
              className="size-7"
              aria-label={t.overlay.resizeSmaller}
              onPress={() => changeFontSize(-2)}
            >
              <Minus className="size-3.5" aria-hidden="true" />
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.resizeSmaller}</p>
            </Tooltip.Content>
          </Tooltip>
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant="ghost"
              className="size-7"
              aria-label={t.overlay.resizeLarger}
              onPress={() => changeFontSize(2)}
            >
              <Plus className="size-3.5" aria-hidden="true" />
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.resizeLarger}</p>
            </Tooltip.Content>
          </Tooltip>
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant={settings.overlayAlwaysOnTop ? "secondary" : "ghost"}
              className="size-7"
              aria-label={t.overlay.alwaysOnTop}
              aria-pressed={settings.overlayAlwaysOnTop}
              onPress={() => void toggleAlwaysOnTop()}
            >
              {settings.overlayAlwaysOnTop ? (
                <Pin className="size-3.5" aria-hidden="true" />
              ) : (
                <PinOff className="size-3.5" aria-hidden="true" />
              )}
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.alwaysOnTop}</p>
            </Tooltip.Content>
          </Tooltip>
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant={settings.overlayClickThrough ? "secondary" : "ghost"}
              className="size-7"
              aria-label={t.overlay.clickThrough}
              aria-pressed={settings.overlayClickThrough}
              onPress={() => void toggleClickThrough()}
            >
              <MousePointerClick className="size-3.5" aria-hidden="true" />
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.clickThrough}</p>
            </Tooltip.Content>
          </Tooltip>
          <span className="h-4 w-px shrink-0 bg-separator" aria-hidden="true" />
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant="ghost"
              className="size-7"
              aria-label={t.overlay.settings}
              onPress={() => void openSettings()}
            >
              <SettingsIcon className="size-3.5" aria-hidden="true" />
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.settings}</p>
            </Tooltip.Content>
          </Tooltip>
          <Tooltip delay={150}>
            <Button
              isIconOnly
              size="sm"
              variant="ghost"
              className="size-7"
              aria-label={t.overlay.close}
              onPress={() => void hideOverlay()}
            >
              <X className="size-3.5" aria-hidden="true" />
            </Button>
            <Tooltip.Content placement="bottom">
              <p className="text-xs">{t.overlay.close}</p>
            </Tooltip.Content>
          </Tooltip>
        </div>
      ) : null}
    </div>
  );
}
