import {
  Alert,
  Button,
  Chip,
  ProgressBar,
  ScrollShadow,
  Separator,
  Spinner,
  Switch,
  Tooltip,
} from "@heroui/react";
import {
  ArrowDown,
  AudioLines,
  Download,
  Globe,
  Mic,
  Monitor,
  MonitorOff,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  Square,
  TriangleAlert,
  Volume2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { SourceBar } from "@/components/subtitle/SourceBar";
import { ConfirmDialog } from "@/components/subtitle/ConfirmDialog";
import { SubtitleLine } from "@/components/subtitle/SubtitleLine";
import { SourceDialog } from "@/components/subtitle/SourceDialog";
import { captureConfigFromSettings } from "@/lib/defaults";
import { getRequiredModelStatus } from "@/lib/requirements";
import { formatBytes, formatPercent, languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api, errorText, toApiError } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess, notifyWarning } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useSettingsStore } from "@/stores/settings";
import { useSubtitlesStore } from "@/stores/subtitles";
import { useUiStore } from "@/stores/ui";
import type { CaptureConfig, EngineStatus } from "@/lib/types";

function engineStateText(state: EngineStatus["state"], t: { idle: string; loading: string; running: string; paused: string; error: string }) {
  if (state === "loading") return t.loading;
  if (state === "running") return t.running;
  if (state === "paused") return t.paused;
  if (state === "error") return t.error;
  return t.idle;
}

export function LivePage() {
  const { t, fmt, uiLang } = useI18n();
  const languages = useLanguages();
  const settings = useSettingsStore((s) => s.settings);
  const settingsLoaded = useSettingsStore((s) => s.loaded);
  const updateSettings = useSettingsStore((s) => s.update);

  const status = useEngineStore((s) => s.status);
  const runtime = useEngineStore((s) => s.runtime);
  const starting = useEngineStore((s) => s.starting);
  const engineError = useEngineStore((s) => s.lastError);
  const metrics = useEngineStore((s) => s.metrics);
  const detected = useEngineStore((s) => s.detectedLang);
  const captureConfig = useEngineStore((s) => s.captureConfig);
  const setCaptureConfig = useEngineStore((s) => s.setCaptureConfig);
  const clearEngineError = useEngineStore((s) => s.clearError);

  const items = useSubtitlesStore((s) => s.items);
  const autoScroll = useSubtitlesStore((s) => s.autoScroll);
  const unread = useSubtitlesStore((s) => s.unread);
  const setAutoScroll = useSubtitlesStore((s) => s.setAutoScroll);
  const markRead = useSubtitlesStore((s) => s.markRead);

  const models = useModelsStore((s) => s.models);

  const overlayVisible = useUiStore((s) => s.overlayVisible);
  const toggleOverlay = useUiStore((s) => s.toggleOverlay);
  const mainPinned = useUiStore((s) => s.mainAlwaysOnTop);
  const setMainAlwaysOnTop = useUiStore((s) => s.setMainAlwaysOnTop);
  const stopConfirmOpen = useUiStore((s) => s.stopConfirmOpen);
  const setStopConfirmOpen = useUiStore((s) => s.setStopConfirmOpen);
  const onboardingOpen = useUiStore((s) => s.onboardingOpen);

  const [startError, setStartError] = useState<string | null>(null);

  const scrollRef = useRef<HTMLDivElement>(null);
  const programmaticRef = useRef(false);
  const programmaticTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const autoStartedRef = useRef(false);

  const active = runtime !== "idle";
  const isRunning = status.state === "running";
  const isPaused = status.state === "paused" || runtime === "paused";
  const isLoading = status.state === "loading";

  // Ensure we always have a capture config to display and restart from.
  useEffect(() => {
    if (!settingsLoaded) return;
    if (!useEngineStore.getState().captureConfig) {
      setCaptureConfig(captureConfigFromSettings(useSettingsStore.getState().settings));
    }
  }, [settingsLoaded, setCaptureConfig]);

  useEffect(() => {
    useSubtitlesStore.getState().setKeepCount(settings.keepCount);
  }, [settings.keepCount]);

  const scrollToBottom = useCallback((smooth: boolean) => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTo({ top: el.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  }, []);

  useEffect(() => {
    if (autoScroll) {
      const id = requestAnimationFrame(() => scrollToBottom(false));
      return () => cancelAnimationFrame(id);
    }
    return undefined;
  }, [items, autoScroll, scrollToBottom]);

  const markProgrammatic = () => {
    programmaticRef.current = true;
    if (programmaticTimer.current) clearTimeout(programmaticTimer.current);
    programmaticTimer.current = setTimeout(() => {
      programmaticRef.current = false;
    }, 600);
  };

  useEffect(() => {
    return () => {
      if (programmaticTimer.current) clearTimeout(programmaticTimer.current);
    };
  }, []);

  const jumpToLatest = useCallback(() => {
    markProgrammatic();
    setAutoScroll(true);
    markRead();
    scrollToBottom(true);
  }, [scrollToBottom, setAutoScroll, markRead]);

  const handleStreamScroll = () => {
    if (programmaticRef.current) return;
    const el = scrollRef.current;
    if (!el) return;
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    if (distance <= 32) {
      if (!autoScroll) {
        setAutoScroll(true);
        markRead();
      }
    } else if (autoScroll && distance > 80) {
      setAutoScroll(false);
    }
  };

  const begin = useCallback(
    async (cfgOverride?: CaptureConfig) => {
      const currentSettings = useSettingsStore.getState().settings;
      const reqStatus = getRequiredModelStatus(
        useModelsStore.getState().models,
        currentSettings,
      );
      if (!reqStatus.ready) {
        setStartError(t.onboarding.mustDownloadHint);
        notifyWarning(t.live.startFailedTitle, t.onboarding.mustDownloadHint);
        useUiStore.getState().openOnboarding();
        return;
      }
      const base =
        useEngineStore.getState().captureConfig ?? captureConfigFromSettings(currentSettings);
      const cfg = cfgOverride ?? base;
      if (!cfg.outputEnabled && !cfg.micEnabled) {
        setStartError(t.sourceDialog.atLeastOne);
        notifyWarning(t.live.startFailedTitle, t.sourceDialog.atLeastOne);
        return;
      }
      setStartError(null);
      clearEngineError();
      try {
        await useEngineStore.getState().start(cfg);
        notifySuccess(t.toasts.started);
      } catch (error) {
        const message = errorText(error);
        setStartError(message);
        notifyError(t.live.startFailedTitle, message);
      }
    },
    [clearEngineError, t],
  );

  // Auto-start once after settings load (but not underneath the onboarding modal).
  useEffect(() => {
    if (!settingsLoaded || onboardingOpen || autoStartedRef.current) return;
    autoStartedRef.current = true;
    if (settings.autoStartSubtitles && useEngineStore.getState().runtime === "idle") {
      const timer = setTimeout(() => {
        if (useEngineStore.getState().runtime === "idle" && !useUiStore.getState().onboardingOpen) {
          void begin();
        }
      }, 350);
      return () => clearTimeout(timer);
    }
    return undefined;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settingsLoaded, onboardingOpen]);

  const errorMessage = startError ?? engineError ?? (status.state === "error" ? status.message : null);

  const togglePause = async () => {
    try {
      if (isPaused) {
        await useEngineStore.getState().resume();
        notifyInfo(t.toasts.resumed);
      } else {
        await useEngineStore.getState().pause();
        notifyInfo(t.toasts.paused);
      }
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const confirmStop = async () => {
    try {
      await useEngineStore.getState().stop();
      useSubtitlesStore.getState().clear();
      setStartError(null);
      notifyInfo(t.toasts.stopped);
    } catch (error) {
      notifyError(errorText(toApiError(error)));
    }
  };

  const currentCfg = captureConfig ?? captureConfigFromSettings(settings);
  const micOn = active ? Boolean(captureConfig?.micEnabled) : settings.captureMic;

  const toggleMic = async (next: boolean) => {
    const cfg = useEngineStore.getState().captureConfig ?? captureConfigFromSettings(settings);
    const nextCfg: CaptureConfig = {
      ...cfg,
      micEnabled: next,
      showMicSource: settings.micShowSource,
      showMicTranslation: settings.micShowTranslation,
    };
    if (!nextCfg.outputEnabled && !nextCfg.micEnabled) {
      notifyWarning(t.sourceDialog.atLeastOne);
      return;
    }
    updateSettings({ captureMic: next });
    setCaptureConfig(nextCfg);
    if (useEngineStore.getState().runtime !== "idle") {
      try {
        await useEngineStore.getState().start(nextCfg);
      } catch (error) {
        notifyError(t.live.startFailedTitle, errorText(error));
      }
    }
  };

  const onToggleOverlay = async () => {
    await toggleOverlay();
  };

  const onTogglePin = async () => {
    await setMainAlwaysOnTop(!mainPinned);
  };

  const unlockOverlayClickThrough = async () => {
    try {
      await api.setClickThrough(false);
      updateSettings({ overlayClickThrough: false });
      notifyInfo(t.overlay.clickThroughOff);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  // Language pack helpers
  const langName = detected ? languageLabel(detected.lang, languages, uiLang) : "";
  const packModel = detected
    ? models.find(
        (m) =>
          m.kind === "langpack" &&
          m.id === `tinyasr-lang-${detected.lang}`,
      )
    : undefined;
  const packDownloading =
    packModel?.state === "downloading" || packModel?.state === "verifying";
  const packMissing =
    Boolean(detected) &&
    active &&
    !detected?.packAvailable &&
    Boolean(packModel) &&
    packModel?.state !== "downloaded";

  const downloadLangPack = async () => {
    if (!detected) return;
    try {
      await api.ensureLangPack(detected.lang);
      await useModelsStore.getState().load();
      notifyInfo(
        fmt(t.toasts.langPackStarted, {
          lang: languageLabel(detected.lang, languages, uiLang),
        }),
      );
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const metricsText = useMemo(() => {
    if (metrics.latencyP50Ms > 0 || metrics.prefixHitRate > 0) {
      return fmt(t.live.latencyFull, {
        p50: Math.round(metrics.latencyP50Ms),
        hit: formatPercent(metrics.prefixHitRate),
      });
    }
    return t.live.noMetrics;
  }, [metrics, fmt, t]);

  const outputAppLabel = currentCfg.outputApp;

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 p-6">
      <div className="flex min-h-0 flex-1 flex-col gap-3">
        {errorMessage ? (
          <Alert status="danger" className="border border-separator">
            <Alert.Indicator />
            <Alert.Content>
              <Alert.Title>{t.live.startFailedTitle}</Alert.Title>
              <Alert.Description>{errorMessage}</Alert.Description>
            </Alert.Content>
            <div className="flex items-center gap-2">
              <Button size="sm" variant="secondary" onPress={() => void begin()}>
                <RotateCcw className="size-3.5" aria-hidden="true" />
                {t.live.errorRetry}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onPress={() => useUiStore.getState().openSourceDialog()}
              >
                {t.live.changeSource}
              </Button>
            </div>
          </Alert>
        ) : null}

        {isPaused && active ? (
          <Alert status="warning" className="border border-separator">
            <Alert.Indicator />
            <Alert.Content>
              <Alert.Title>{t.live.pausedBanner}</Alert.Title>
            </Alert.Content>
            <Button size="sm" variant="secondary" onPress={() => void togglePause()}>
              <Play className="size-3.5" aria-hidden="true" />
              {t.live.resume}
            </Button>
          </Alert>
        ) : null}

        {packMissing && detected ? (
          <Alert status="warning" className="border border-separator">
            <Alert.Indicator />
            <Alert.Content>
              <Alert.Title>{fmt(t.live.langPackMissingTitle, { lang: langName })}</Alert.Title>
              <Alert.Description>
                {fmt(t.live.langPackMissingBody, {
                  lang: langName,
                  size: formatBytes(packModel?.sizeBytes ?? Math.round(35.5 * 1024 * 1024)),
                })}
              </Alert.Description>
            </Alert.Content>
            {packDownloading ? (
              <div className="flex items-center gap-2">
                <ProgressBar
                  aria-label={t.live.langPackDownload}
                  value={Math.round((packModel?.progress ?? 0) * 100)}
                  size="sm"
                  color="warning"
                  className="w-24"
                >
                  <ProgressBar.Track>
                    <ProgressBar.Fill />
                  </ProgressBar.Track>
                </ProgressBar>
                <span className="text-xs text-muted tabular-nums">
                  {fmt(t.live.langPackDownloading, {
                    percent: Math.round((packModel?.progress ?? 0) * 100),
                  })}
                </span>
              </div>
            ) : (
              <Button size="sm" variant="secondary" onPress={() => void downloadLangPack()}>
                <Download className="size-3.5" aria-hidden="true" />
                {t.live.langPackDownload}
              </Button>
            )}
          </Alert>
        ) : null}

        {settings.overlayClickThrough ? (
          <Alert status="warning" className="border border-separator">
            <Alert.Indicator />
            <Alert.Content>
              <Alert.Title>{t.live.clickThroughLockedTitle}</Alert.Title>
              <Alert.Description>{t.live.clickThroughLockedBody}</Alert.Description>
            </Alert.Content>
            <Button size="sm" variant="secondary" onPress={() => void unlockOverlayClickThrough()}>
              {t.live.unlockOverlay}
            </Button>
          </Alert>
        ) : null}

        <div className="relative flex min-h-0 flex-1 flex-col">
          {active && detected ? (
            <div className="flex items-center gap-2 pb-2">
              <Tooltip delay={150}>
                <span className="inline-flex">
                  <Chip color="accent" variant="soft" size="sm">
                    <Globe className="size-3" aria-hidden="true" />
                    <Chip.Label>
                      {fmt(t.live.detectedBadge, { lang: langName })}
                    </Chip.Label>
                  </Chip>
                </span>
                <Tooltip.Content>
                  <p className="text-xs">
                    {fmt(t.live.detectedConfidence, {
                      conf: Math.round(detected.confidence * 100),
                    })}
                  </p>
                </Tooltip.Content>
              </Tooltip>
              {isLoading ? (
                <span className="inline-flex items-center gap-1.5 text-xs text-muted">
                  <Spinner size="sm" className="size-3" />
                  {t.status.loadingShort}
                </span>
              ) : null}
            </div>
          ) : null}

          {items.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-4 px-4 text-center">
              {active ? (
                <>
                  {isLoading ? (
                    <Spinner size="md" />
                  ) : isPaused ? (
                    <Pause className="size-6 text-muted" aria-hidden="true" />
                  ) : (
                    <AudioLines className="size-6 text-muted" aria-hidden="true" />
                  )}
                  <div className="flex max-w-sm flex-col gap-2">
                    <p className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
                      {isPaused
                        ? t.live.pausedBanner
                        : isLoading
                          ? t.status.loading
                          : t.live.listeningHint}
                    </p>
                    {!isPaused && !isLoading ? (
                      <p className="text-[12.5px] leading-[1.35] text-muted tabular-nums">
                        {engineStateText(status.state, t.status)}
                      </p>
                    ) : null}
                  </div>
                </>
              ) : (
                <>
                  <AudioLines className="size-6 text-muted" aria-hidden="true" />
                  <div className="flex max-w-sm flex-col gap-2">
                    <h2 className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
                      {t.live.emptyTitle}
                    </h2>
                    <p className="text-[12.5px] leading-[1.35] text-muted">{t.live.emptyBody}</p>
                  </div>
                  <div className="flex items-center gap-2">
                    <Button
                      variant="primary"
                      isPending={starting || isLoading}
                      onPress={() => void begin()}
                    >
                      {({ isPending }) => (
                        <>
                          {!isPending ? <Play className="size-4" aria-hidden="true" /> : null}
                          {t.live.start}
                        </>
                      )}
                    </Button>
                    <Button variant="secondary" onPress={() => useUiStore.getState().openSourceDialog()}>
                      <Volume2 className="size-4" aria-hidden="true" />
                      {outputAppLabel
                        ? t.live.outputAppLabel.replace("{app}", outputAppLabel)
                        : t.live.changeSource}
                    </Button>
                  </div>
                </>
              )}
            </div>
          ) : (
            <ScrollShadow
              ref={scrollRef}
              onScroll={handleStreamScroll}
              className="min-h-0 flex-1 overflow-y-auto pr-1"
              aria-label={t.live.transcriptAria}
              role="log"
              aria-live="polite"
            >
              <ul className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-1 pt-1 pb-16">
                {items.map((entry) => (
                  <SubtitleLine
                    key={`${entry.utteranceId}-${entry.speaker}`}
                    entry={entry}
                    settings={settings}
                  />
                ))}
              </ul>
            </ScrollShadow>
          )}

          {!autoScroll && items.length > 0 ? (
            <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center">
              <div className="pointer-events-auto">
                <Button
                  size="sm"
                  variant="secondary"
                  className="shadow-overlay"
                  onPress={jumpToLatest}
                >
                  <ArrowDown className="size-3.5" aria-hidden="true" />
                  {t.live.backToLatest}
                  {unread > 0 ? (
                    <Chip size="sm" color="accent" variant="soft">
                      <Chip.Label className="tabular-nums">+{unread}</Chip.Label>
                    </Chip>
                  ) : null}
                </Button>
              </div>
            </div>
          ) : null}
        </div>
      </div>

      <SourceBar />

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-separator bg-surface px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2">
          {active ? (
            <Button variant="danger" onPress={() => setStopConfirmOpen(true)}>
              <Square className="size-4" aria-hidden="true" />
              {t.live.stop}
            </Button>
          ) : (
            <Button
              variant="primary"
              isPending={starting || isLoading}
              onPress={() => void begin()}
            >
              {({ isPending }) => (
                <>
                  {!isPending ? <Play className="size-4" aria-hidden="true" /> : null}
                  {t.live.start}
                </>
              )}
            </Button>
          )}

          {active ? (
            <Button
              variant="secondary"
              isDisabled={isLoading}
              onPress={() => void togglePause()}
            >
              {isPaused ? (
                <Play className="size-4" aria-hidden="true" />
              ) : (
                <Pause className="size-4" aria-hidden="true" />
              )}
              {isPaused ? t.live.resume : t.live.pause}
            </Button>
          ) : null}

          <Separator orientation="vertical" className="mx-1 hidden h-7 sm:block" />

          <Switch
            isSelected={micOn}
            onChange={(checked) => void toggleMic(checked)}
            aria-label={t.live.iSpeak}
            className="shrink-0"
          >
            <Switch.Content>
              <Switch.Control>
                <Switch.Thumb />
              </Switch.Control>
              <span className="inline-flex items-center gap-1.5">
                <Mic className="size-4" aria-hidden="true" />
                {t.live.iSpeak}
              </span>
            </Switch.Content>
          </Switch>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <span className="text-xs text-muted tabular-nums">{metricsText}</span>
          <div className="flex items-center gap-1">
            <Tooltip delay={150}>
              <Button
                isIconOnly
                aria-label={overlayVisible ? t.live.overlayHide : t.live.overlayShow}
                aria-pressed={overlayVisible}
                variant={overlayVisible ? "secondary" : "ghost"}
                onPress={() => void onToggleOverlay()}
              >
                {overlayVisible ? (
                  <MonitorOff className="size-4" aria-hidden="true" />
                ) : (
                  <Monitor className="size-4" aria-hidden="true" />
                )}
              </Button>
              <Tooltip.Content>
                <p className="text-xs">{overlayVisible ? t.live.overlayHide : t.live.overlayShow}</p>
              </Tooltip.Content>
            </Tooltip>

            <Tooltip delay={150}>
              <Button
                isIconOnly
                aria-label={mainPinned ? t.live.alwaysOnTopOn : t.live.alwaysOnTopOff}
                aria-pressed={mainPinned}
                variant={mainPinned ? "secondary" : "ghost"}
                onPress={() => void onTogglePin()}
              >
                {mainPinned ? (
                  <PinOff className="size-4" aria-hidden="true" />
                ) : (
                  <Pin className="size-4" aria-hidden="true" />
                )}
              </Button>
              <Tooltip.Content>
                <p className="text-xs">
                  {mainPinned ? t.live.alwaysOnTopOn : t.live.alwaysOnTopOff}
                </p>
              </Tooltip.Content>
            </Tooltip>
          </div>
        </div>
      </div>

      <SourceDialog />

      <ConfirmDialog
        isOpen={stopConfirmOpen}
        onOpenChange={setStopConfirmOpen}
        title={t.live.stopTitle}
        description={t.live.stopBody}
        confirmLabel={t.live.stopConfirm}
        cancelLabel={t.live.stopCancel}
        tone="danger"
        icon={<TriangleAlert className="size-4" aria-hidden="true" />}
        onConfirm={confirmStop}
      />
    </div>
  );
}
