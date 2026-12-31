import { Alert, Button, Checkbox, Chip, Modal, ProgressBar, Spinner } from "@heroui/react";
import {
  AudioLines,
  Check,
  CheckCircle2,
  Download,
  Languages,
  PauseCircle,
  TriangleAlert,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { SelectField } from "@/components/common/Controls";
import { captureConfigFromSettings } from "@/lib/defaults";
import { formatBytes, languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { CaptureConfig, ModelInfo } from "@/lib/types";

type SourceMode = "both" | "output" | "mic";

/** Full-contrast checked square shown once a required download is done/in flight. */
function DoneCheck() {
  return (
    <span
      aria-hidden="true"
      className="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-[4px] bg-foreground text-background"
    >
      <Check className="size-3" strokeWidth={3} />
    </span>
  );
}

function StepBadge({ n }: { n: number }) {
  return (
    <span
      className="flex size-5 shrink-0 items-center justify-center rounded-md bg-default text-caption leading-none font-semibold text-default-foreground tabular-nums"
      aria-hidden="true"
    >
      {n}
    </span>
  );
}

function StepHeader({ n, title, description }: { n: number; title: string; description: string }) {
  return (
    <div className="flex items-start gap-2">
      <StepBadge n={n} />
      <div className="flex min-w-0 flex-col gap-0.5">
        <h3 className="text-body leading-ui font-semibold tracking-[-0.01em] text-foreground">
          {title}
        </h3>
        <p className="text-detail leading-detail text-muted">{description}</p>
      </div>
    </div>
  );
}

/** Semantic status chip for the three mandatory downloads. */
function DownloadStatusChip({
  state,
  progress,
}: {
  state: string | undefined;
  progress: number | undefined;
}) {
  const { t } = useI18n();
  if (state === "downloaded") {
    return (
      <Chip color="success" variant="soft" size="sm">
        <CheckCircle2 className="size-3" aria-hidden="true" />
        <Chip.Label>{t.onboarding.downloaded}</Chip.Label>
      </Chip>
    );
  }
  if (state === "downloading" || state === "verifying") {
    return (
      <Chip color="default" variant="soft" size="sm">
        <Spinner size="sm" className="size-3" />
        <Chip.Label>
          {state === "verifying" ? t.models.stateVerifying : t.models.stateDownloading}
        </Chip.Label>
      </Chip>
    );
  }
  if (state === "paused") {
    return (
      <Chip color="warning" variant="soft" size="sm">
        <PauseCircle className="size-3" aria-hidden="true" />
        <Chip.Label className="tabular-nums">
          {t.models.statePaused} {Math.round((progress ?? 0) * 100)}%
        </Chip.Label>
      </Chip>
    );
  }
  if (state === "error") {
    return (
      <Chip color="danger" variant="soft" size="sm">
        <TriangleAlert className="size-3" aria-hidden="true" />
        <Chip.Label>{t.models.stateError}</Chip.Label>
      </Chip>
    );
  }
  return null;
}

/** 4px neutral progress track with a tabular percent readout. */
function DownloadProgress({ label, progress }: { label: string; progress: number }) {
  const pct = Math.round(Math.max(0, Math.min(1, progress)) * 100);
  return (
    <div className="flex items-center gap-2">
      <ProgressBar aria-label={label} value={pct} size="sm" color="accent" className="min-w-0 flex-1">
        <ProgressBar.Track>
          <ProgressBar.Fill />
        </ProgressBar.Track>
      </ProgressBar>
      <span className="w-9 shrink-0 text-right text-caption leading-none text-muted tabular-nums">
        {pct}%
      </span>
    </div>
  );
}

export function Onboarding() {
  const { t, fmt, uiLang } = useI18n();
  const languages = useLanguages();
  const open = useUiStore((s) => s.onboardingOpen);
  const closeOnboarding = useUiStore((s) => s.closeOnboarding);
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const models = useModelsStore((s) => s.models);

  const [targetLang, setTargetLang] = useState(settings.targetLang);
  const [sourceMode, setSourceMode] = useState<SourceMode>(() =>
    settings.captureOutput && settings.captureMic
      ? "both"
      : settings.captureMic
        ? "mic"
        : "output",
  );
  const [modelSelected, setModelSelected] = useState(true);
  const [packSelected, setPackSelected] = useState(true);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setTargetLang(useSettingsStore.getState().settings.targetLang);
    const s = useSettingsStore.getState().settings;
    setSourceMode(s.captureOutput && s.captureMic ? "both" : s.captureMic ? "mic" : "output");
    setModelSelected(true);
    setPackSelected(true);
    setStarting(false);
    setError(null);
    void useModelsStore.getState().load();
  }, [open]);

  useEffect(() => {
    const handle = setTimeout(() => {
      if (models.length === 0) void useModelsStore.getState().load();
    }, 150);
    return () => clearTimeout(handle);
  }, [models.length]);

  const targetOptions = useMemo(
    () => languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
    [languages, uiLang],
  );

  const model: ModelInfo | undefined = useMemo(() => {
    const id = settings.localModelId;
    return (
      models.find((m) => m.id === id) ??
      models.find((m) => m.kind === "mt" && m.isActive) ??
      models.find((m) => m.kind === "mt")
    );
  }, [models, settings.localModelId]);

  const packLang = targetLang === "zh" || targetLang === "zh-TW" ? "en" : "zh";
  const packModel: ModelInfo | undefined = useMemo(() => {
    return (
      models.find(
        (m) => m.kind === "langpack" && m.id === `tinyasr-lang-${packLang}`,
      )
    );
  }, [models, packLang]);

  const langidModel: ModelInfo | undefined = useMemo(
    () => models.find((m) => m.kind === "langid"),
    [models],
  );
  const modelDownloading = model?.state === "downloading" || model?.state === "verifying";
  const modelDownloaded = model?.state === "downloaded";
  const packDownloading = packModel?.state === "downloading" || packModel?.state === "verifying";
  const packDownloaded = packModel?.state === "downloaded";
  const langidDownloading = langidModel?.state === "downloading" || langidModel?.state === "verifying";
  const langidDownloaded = langidModel?.state === "downloaded";
  // The installer contains no models: all three downloads are mandatory.
  const requiredReady = modelDownloaded && packDownloaded && langidDownloaded;

  const downloadModel = async () => {
    if (!model) {
      // Ask the main window's model library to refresh; the model list may not be loaded yet.
      await useModelsStore.getState().load();
      return;
    }
    setModelSelected(true);
    try {
      await useModelsStore.getState().download(model.kind, model.id);
      notifyInfo(fmt(t.toasts.downloadStarted, { name: model.name }));
    } catch (err) {
      notifyError(errorText(err));
    }
  };

  const downloadPack = async () => {
    setPackSelected(true);
    try {
      await api.ensureLangPack(packLang);
      await useModelsStore.getState().load();
      notifyInfo(
        fmt(t.toasts.langPackStarted, {
          lang: languageLabel(packLang, languages, uiLang),
        }),
      );
    } catch (err) {
      notifyError(errorText(err));
    }
  };

  const downloadLangid = async () => {
    if (!langidModel) {
      await useModelsStore.getState().load();
      return;
    }
    try {
      await useModelsStore.getState().download(langidModel.kind, langidModel.id);
      notifyInfo(fmt(t.toasts.downloadStarted, { name: langidModel.name }));
    } catch (err) {
      notifyError(errorText(err));
    }
  };

  const changeTarget = (value: string) => {
    setTargetLang(value);
    update({ targetLang: value });
    void api.setTargetLang(value).catch(() => {});
  };

  const finish = async () => {
    if (!requiredReady) {
      setError(t.onboarding.mustDownloadHint);
      return;
    }
    setStarting(true);
    setError(null);
    update({
      targetLang,
      captureOutput: sourceMode !== "mic",
      captureMic: sourceMode !== "output",
    });
    void api.setTargetLang(targetLang).catch(() => {});
    const nextSettings = useSettingsStore.getState().settings;
    const cfg: CaptureConfig = captureConfigFromSettings(nextSettings);
    // Required models are downloaded — onboarding is complete. Any engine
    // start failure is reported in the main window, not by trapping the modal.
    closeOnboarding();
    try {
      await useEngineStore.getState().start(cfg);
      notifySuccess(t.onboarding.completed);
    } catch {
      // The main window surfaces the engine error inline and via the status chip.
    } finally {
      setStarting(false);
    }
  };

  const sourceOptions = [
    { id: "output", label: t.onboarding.sourceOutput, description: t.onboarding.sourceOutputDesc },
    { id: "mic", label: t.onboarding.sourceMic, description: t.onboarding.sourceMicDesc },
    { id: "both", label: t.onboarding.sourceBoth, description: t.onboarding.sourceBothDesc },
  ];

  const modelSize = model?.sizeBytes ?? Math.round(1.13 * 1024 * 1024 * 1024);
  const packSize = packModel?.sizeBytes ?? Math.round(35.5 * 1024 * 1024);
  const modelTitle = model?.name ?? t.onboarding.modelName;
  const packTitle = fmt(t.onboarding.langPackName, {
    lang: languageLabel(packLang, languages, uiLang),
  });
  const langidTitle = langidModel?.name ?? t.onboarding.tinylidName;

  return (
    <Modal.Backdrop
      isOpen={open}
      onOpenChange={(next) => {
        if (!next && !starting && requiredReady) closeOnboarding();
      }}
      isDismissable={!starting && requiredReady}
      isKeyboardDismissDisabled={starting || !requiredReady}
    >
      <Modal.Container size="md" className="sm:p-4">
        <Modal.Dialog className="p-3 sm:max-w-[640px]">
          <Modal.Header className="flex-row items-center gap-2.5">
            <Modal.Icon className="es-icon-tile">
              <AudioLines className="size-4" aria-hidden="true" />
            </Modal.Icon>
            <div className="flex min-w-0 flex-col gap-0.5">
              <Modal.Heading className="text-section leading-ui font-semibold tracking-[-0.01em]">
                {t.onboarding.title}
              </Modal.Heading>
              <p className="text-detail leading-detail text-muted">{t.onboarding.subtitle}</p>
            </div>
          </Modal.Header>
          <Modal.Body className="mt-1.5 flex flex-col gap-2.5">
            {error ? (
              <Alert status="danger" className="gap-2.5 px-3 py-2 shadow-none">
                <Alert.Indicator />
                <Alert.Content>
                  <Alert.Title className="text-body leading-ui">{error}</Alert.Title>
                </Alert.Content>
              </Alert>
            ) : null}

            {/* Step 1: target language */}
            <section className="flex flex-col gap-2" aria-label={t.onboarding.step1}>
              <StepHeader n={1} title={t.onboarding.step1} description={t.onboarding.step1Desc} />
              <div className="pl-7">
                <SelectField
                  hideLabel
                  ariaLabel={t.onboarding.targetLanguage}
                  placeholder={t.onboarding.targetLanguage}
                  value={targetLang}
                  onChange={changeTarget}
                  options={targetOptions}
                  className="sm:w-64"
                  isDisabled={starting}
                />
              </div>
            </section>

            {/* Step 2: model download */}
            <section
              className="flex flex-col gap-2 border-t border-separator pt-2.5"
              aria-label={t.onboarding.step2}
            >
              <StepHeader n={2} title={t.onboarding.step2} description={t.onboarding.step2Desc} />

              <div className="flex flex-col pl-7">
                <div className="es-surface flex flex-col divide-y divide-separator overflow-hidden">
                  <div className="flex flex-col gap-1 px-3 py-1.5">
                    <div className="flex items-start justify-between gap-3">
                      {modelDownloaded || modelDownloading ? (
                        <div className="flex min-w-0 flex-1 items-start gap-2">
                          <DoneCheck />
                          <span className="min-w-0 flex-1 text-body leading-ui font-medium break-words text-foreground">
                            {modelTitle}
                          </span>
                        </div>
                      ) : (
                        <Checkbox
                          isSelected={modelSelected}
                          onChange={setModelSelected}
                          isDisabled={starting || !model}
                          aria-label={t.onboarding.modelName}
                          className="min-w-0 flex-1"
                        >
                          <Checkbox.Content className="w-full min-w-0 items-start gap-2">
                            <Checkbox.Control className="mt-0.5 shrink-0">
                              <Checkbox.Indicator />
                            </Checkbox.Control>
                            <span className="min-w-0 flex-1 text-body leading-ui font-medium break-words text-foreground">
                              {modelTitle}
                            </span>
                          </Checkbox.Content>
                        </Checkbox>
                      )}
                      <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                        <DownloadStatusChip state={model?.state} progress={model?.progress} />
                        {modelDownloaded || modelDownloading ? null : (
                          <Button
                            size="sm"
                            variant="secondary"
                            isDisabled={!modelSelected || starting}
                            onPress={() => void downloadModel()}
                          >
                            <Download className="size-3.5" aria-hidden="true" />
                            {t.onboarding.download}
                          </Button>
                        )}
                      </div>
                    </div>
                    <p className="text-caption leading-ui text-muted">
                      {fmt(t.onboarding.modelNote, { size: formatBytes(modelSize) })}
                    </p>
                    {modelDownloading ? (
                      <DownloadProgress label={t.onboarding.modelName} progress={model?.progress ?? 0} />
                    ) : null}
                  </div>

                  <div className="flex flex-col gap-1 px-3 py-1.5">
                    <div className="flex items-start justify-between gap-3">
                      {packDownloaded || packDownloading ? (
                        <div className="flex min-w-0 flex-1 items-start gap-2">
                          <DoneCheck />
                          <span className="min-w-0 flex-1 text-body leading-ui font-medium break-words text-foreground">
                            {packTitle}
                          </span>
                        </div>
                      ) : (
                        <Checkbox
                          isSelected={packSelected}
                          onChange={setPackSelected}
                          isDisabled={starting}
                          aria-label={packTitle}
                          className="min-w-0 flex-1"
                        >
                          <Checkbox.Content className="w-full min-w-0 items-start gap-2">
                            <Checkbox.Control className="mt-0.5 shrink-0">
                              <Checkbox.Indicator />
                            </Checkbox.Control>
                            <span className="min-w-0 flex-1 text-body leading-ui font-medium break-words text-foreground">
                              {packTitle}
                            </span>
                          </Checkbox.Content>
                        </Checkbox>
                      )}
                      <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                        <DownloadStatusChip state={packModel?.state} progress={packModel?.progress} />
                        {packDownloaded || packDownloading ? null : (
                          <Button
                            size="sm"
                            variant="secondary"
                            isDisabled={!packSelected || starting}
                            onPress={() => void downloadPack()}
                          >
                            <Download className="size-3.5" aria-hidden="true" />
                            {t.onboarding.download}
                          </Button>
                        )}
                      </div>
                    </div>
                    <p className="text-caption leading-ui text-muted">
                      {fmt(t.onboarding.langPackNote, { size: formatBytes(packSize) })}
                    </p>
                    {packDownloading ? (
                      <DownloadProgress
                        label={t.onboarding.langPackName}
                        progress={packModel?.progress ?? 0}
                      />
                    ) : null}
                  </div>

                  <div className="flex flex-col gap-1 px-3 py-1.5">
                    <div className="flex items-start justify-between gap-3">
                      <div className="flex min-w-0 flex-1 items-start gap-2">
                        {langidDownloaded || langidDownloading ? (
                          <DoneCheck />
                        ) : (
                          <Languages className="mt-0.5 size-4 shrink-0 text-muted" aria-hidden="true" />
                        )}
                        <span className="min-w-0 flex-1 text-body leading-ui font-medium break-words text-foreground">
                          {langidTitle}
                        </span>
                      </div>
                      <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                        <DownloadStatusChip state={langidModel?.state} progress={langidModel?.progress} />
                        {langidDownloaded || langidDownloading ? null : (
                          <Button
                            size="sm"
                            variant="secondary"
                            isDisabled={starting || !langidModel}
                            onPress={() => void downloadLangid()}
                          >
                            <Download className="size-3.5" aria-hidden="true" />
                            {t.onboarding.download}
                          </Button>
                        )}
                      </div>
                    </div>
                    <p className="text-caption leading-ui text-muted">
                      {fmt(t.onboarding.tinylidNote, {
                        size: formatBytes(langidModel?.sizeBytes ?? 3877996),
                      })}
                    </p>
                    {langidDownloading ? (
                      <DownloadProgress
                        label={t.onboarding.tinylidName}
                        progress={langidModel?.progress ?? 0}
                      />
                    ) : null}
                  </div>
                </div>
              </div>
            </section>

            {/* Step 3: audio source */}
            <section
              className="flex flex-col gap-2 border-t border-separator pt-2.5"
              aria-label={t.onboarding.step3}
            >
              <StepHeader n={3} title={t.onboarding.step3} description={t.onboarding.step3Desc} />
              <div className="pl-7">
                <SelectField
                  hideLabel
                  ariaLabel={t.onboarding.sourceLabel}
                  placeholder={t.onboarding.sourceLabel}
                  value={sourceMode}
                  onChange={(value) => setSourceMode(value as SourceMode)}
                  options={sourceOptions}
                  className="sm:w-80"
                  isDisabled={starting}
                />
              </div>
            </section>
          </Modal.Body>
          <Modal.Footer className="mt-2">
            {!requiredReady ? (
              <span className="mr-auto self-center text-xs leading-detail text-muted">
                {t.onboarding.finishDisabled}
              </span>
            ) : null}
            <Button isDisabled={!requiredReady} isPending={starting} onPress={() => void finish()}>
              {({ isPending }) => (isPending ? t.onboarding.finishing : t.onboarding.finish)}
            </Button>
          </Modal.Footer>
        </Modal.Dialog>
      </Modal.Container>
    </Modal.Backdrop>
  );
}
