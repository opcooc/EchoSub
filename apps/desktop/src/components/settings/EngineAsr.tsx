import { Button, Chip, ProgressBar, Spinner } from "@heroui/react";
import {
  CheckCircle2,
  CircleDashed,
  Download,
  PauseCircle,
  TriangleAlert,
} from "lucide-react";
import { useEffect, useMemo } from "react";
import {
  NumberInputField,
  RadioGroupField,
  SelectField,
  SliderField,
  SwitchField,
  TextInputField,
} from "@/components/common/Controls";
import { formatBytes, languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import { RowDivider, SettingRow, SettingsCard } from "./SettingRow";

const ASR_ENGINES = [
  "tinyasr",
  "qwen3-asr-1.7b",
  "qwen3-asr-0.6b",
  "whisper.cpp",
  "system",
  "cloud",
];

export function EngineAsr() {
  const { t, fmt, uiLang } = useI18n();
  const languages = useLanguages();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const models = useModelsStore((s) => s.models);
  const openModelLibrary = useUiStore((s) => s.openModelLibrary);
  const metrics = useEngineStore((s) => s.metrics);
  const runtime = useEngineStore((s) => s.runtime);

  useEffect(() => {
    if (models.length === 0) void useModelsStore.getState().load();
  }, [models.length]);

  const sourceLangOptions = useMemo(
    () => [
      { id: "auto", label: t.topbar.sourceAuto },
      ...languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
    ],
    [languages, t, uiLang],
  );

  const asrOptions = [
    { value: "tinyasr", label: t.settings.engine.asrTinyAsr, description: t.settings.engine.asrTinyAsrDesc },
    { value: "qwen3-asr-1.7b", label: t.settings.engine.asrQwen17, description: t.settings.engine.asrQwen17Desc },
    { value: "qwen3-asr-0.6b", label: t.settings.engine.asrQwen06, description: t.settings.engine.asrQwen06Desc },
    { value: "whisper.cpp", label: t.settings.engine.asrWhisper, description: t.settings.engine.asrWhisperDesc },
    { value: "system", label: t.settings.engine.asrSystem, description: t.settings.engine.asrSystemDesc },
    { value: "cloud", label: t.settings.engine.asrCloud, description: t.settings.engine.asrCloudDesc },
  ];

  const langPacks = models.filter((m) => m.kind === "langpack");
  const firstMissing = langPacks.find(
    (m) => m.state !== "downloaded" && m.state !== "downloading" && m.state !== "verifying",
  );
  const anyDownloading = langPacks.find(
    (m) => m.state === "downloading" || m.state === "verifying",
  );

  const packLangCode = (id: string) => id.replace(/^tinyasr-lang-/, "");
  const packStateLabel = (state: string) => {
    if (state === "downloaded") return t.settings.engine.langPackDownloaded;
    if (state === "downloading" || state === "verifying") {
      const m = models.find((x) => x.state === state);
      const pct = m ? Math.round(m.progress * 100) : 0;
      return fmt(t.settings.engine.langPackDownloading, { percent: pct });
    }
    if (state === "paused") return t.models.statePaused;
    if (state === "error") return t.models.stateError;
    return t.settings.engine.langPackMissing;
  };

  const downloadPack = async (lang: string) => {
    try {
      await api.ensureLangPack(lang);
      await useModelsStore.getState().load();
      notifyInfo(
        fmt(t.toasts.langPackStarted, {
          lang: languageLabel(lang, languages, uiLang),
        }),
      );
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const vramTotalMb = 12288;
  const vramUsedMb = runtime !== "idle" && metrics.vramMb !== null ? metrics.vramMb : 0;
  const vramPct = Math.min(100, Math.round((vramUsedMb / vramTotalMb) * 100));
  const vramUsedLabel = formatBytes(vramUsedMb * 1024 * 1024);
  const vramFreeLabel = formatBytes((vramTotalMb - vramUsedMb) * 1024 * 1024);

  return (
    <div className="flex flex-col gap-4">
      <SettingsCard title={t.settings.engine.asrTitle}>
        <SettingRow label={t.settings.engine.asrEngine} align="start">
          <RadioGroupField
            hideLabel
            ariaLabel={t.settings.engine.asrEngine}
            value={settings.asrEngine}
            onChange={(value) => update({ asrEngine: value })}
            options={asrOptions}
            className="w-full sm:w-[420px]"
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.sourceLang}
          description={t.settings.engine.sourceLangDesc}
          controlClassName="sm:w-64"
        >
          <SelectField
            hideLabel
            ariaLabel={t.settings.engine.sourceLang}
            value={settings.sourceLang ?? "auto"}
            onChange={(value) => {
              const next = value === "auto" ? null : value;
              update({ sourceLang: next });
              void api.setSourceLang(next).catch(() => {});
            }}
            options={sourceLangOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.langPacks}
          description={t.settings.engine.autoDownloadPacksDesc}
          align="start"
          controlClassName="w-full flex-col items-start gap-2 sm:w-[420px] sm:items-end"
        >
          <div className="flex flex-wrap justify-end gap-2">
            {langPacks.length === 0 ? (
              <span className="inline-flex items-center gap-1.5 text-xs text-muted">
                <Spinner size="sm" className="size-3" />
                {t.common.loading}
              </span>
            ) : (
              langPacks.map((pack) => {
                const langCode = packLangCode(pack.id);
                const label = languageLabel(langCode, languages, uiLang);
                const downloaded = pack.state === "downloaded";
                const active = pack.state === "downloading" || pack.state === "verifying";
                const color = downloaded ? "success" : active ? "accent" : pack.state === "error" ? "danger" : "default";
                return (
                  <Chip key={pack.id} color={color} variant="soft" size="sm">
                    {downloaded ? (
                      <CheckCircle2 className="size-3" aria-hidden="true" />
                    ) : active ? (
                      <Spinner size="sm" className="size-3" />
                    ) : pack.state === "paused" ? (
                      <PauseCircle className="size-3" aria-hidden="true" />
                    ) : pack.state === "error" ? (
                      <TriangleAlert className="size-3" aria-hidden="true" />
                    ) : (
                      <CircleDashed className="size-3" aria-hidden="true" />
                    )}
                    <Chip.Label>
                      {label} · {packStateLabel(pack.state)}
                    </Chip.Label>
                  </Chip>
                );
              })
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {firstMissing ? (
              <Button
                size="sm"
                variant="secondary"
                onPress={() => void downloadPack(packLangCode(firstMissing.id))}
              >
                <Download className="size-3.5" aria-hidden="true" />
                {t.settings.engine.langPackDownload}
                <span className="text-muted tabular-nums">({formatBytes(firstMissing.sizeBytes)})</span>
              </Button>
            ) : anyDownloading ? (
              <span className="inline-flex items-center gap-2 text-xs text-muted tabular-nums">
                <Spinner size="sm" className="size-3" />
                {fmt(t.settings.engine.langPackDownloading, {
                  percent: Math.round(anyDownloading.progress * 100),
                })}
              </span>
            ) : null}
            <Button size="sm" variant="ghost" onPress={openModelLibrary}>
              {t.settings.engine.langPackAll}
            </Button>
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.autoDownloadPacks}
          description={t.settings.engine.autoDownloadPacksDesc}
        >
          <SwitchField
            checked={settings.autoDownloadLangPacks}
            onChange={(checked) => update({ autoDownloadLangPacks: checked })}
            ariaLabel={t.settings.engine.autoDownloadPacks}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.vadThreshold}
          description={t.settings.engine.vadThresholdDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.engine.vadThreshold}
            value={settings.vadThreshold}
            onChange={(value) => update({ vadThreshold: value })}
            minValue={0.1}
            maxValue={0.9}
            step={0.05}
            formatValue={(v) => v.toFixed(2)}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.silenceMs}
          description={t.settings.engine.silenceMsDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.engine.silenceMs}
            value={settings.silenceMs}
            onChange={(value) => update({ silenceMs: value })}
            minValue={100}
            maxValue={2000}
            step={50}
            formatValue={(v) => `${v} ms`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.engine.maxSentenceMs}
          description={t.settings.engine.maxSentenceMsDesc}
          controlClassName="sm:w-64"
        >
          <NumberInputField
            hideLabel
            ariaLabel={t.settings.engine.maxSentenceMs}
            value={settings.maxSentenceMs}
            onChange={(value) => update({ maxSentenceMs: Math.round(value) })}
            minValue={2000}
            maxValue={60000}
            step={500}
            className="w-44"
          />
        </SettingRow>

        {settings.asrEngine === "cloud" ? (
          <>
            <RowDivider />
            <SettingRow label={t.settings.engine.cloudAsrBaseUrl} controlClassName="sm:w-80">
              <TextInputField
                hideLabel
                ariaLabel={t.settings.engine.cloudAsrBaseUrl}
                value={settings.cloudAsrBaseUrl}
                onChange={(value) => update({ cloudAsrBaseUrl: value })}
                placeholder={t.settings.engine.cloudAsrBaseUrlPlaceholder}
                type="url"
                inputMode="url"
              />
            </SettingRow>
            <RowDivider />
            <SettingRow label={t.settings.engine.cloudAsrModel} controlClassName="sm:w-64">
              <TextInputField
                hideLabel
                ariaLabel={t.settings.engine.cloudAsrModel}
                value={settings.cloudAsrModel}
                onChange={(value) => update({ cloudAsrModel: value })}
                placeholder={t.settings.engine.cloudAsrModelPlaceholder}
              />
            </SettingRow>
            <RowDivider />
            <SettingRow label={t.settings.engine.cloudAsrKeyRef} description={t.settings.engine.cloudAsrNote} controlClassName="sm:w-80">
              <TextInputField
                hideLabel
                ariaLabel={t.settings.engine.cloudAsrKeyRef}
                value={settings.cloudAsrKeyRef}
                onChange={(value) => update({ cloudAsrKeyRef: value })}
                placeholder={t.settings.engine.cloudAsrKeyRefPlaceholder}
              />
            </SettingRow>
          </>
        ) : null}
      </SettingsCard>

      <SettingsCard title={t.settings.engine.vramTitle} description={t.settings.engine.vramDesc}>
        <div className="flex flex-col gap-3 py-3">
          <ProgressBar
            aria-label={t.settings.engine.vramTitle}
            value={vramPct}
            color={vramPct > 85 ? "danger" : vramPct > 65 ? "warning" : "accent"}
            className="w-full"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-[13px] leading-[1.35] font-medium text-foreground">
                {vramUsedMb > 0
                  ? fmt(t.settings.engine.vramUsed, { used: vramUsedLabel })
                  : t.settings.engine.vramUnavailable}
              </span>
              <ProgressBar.Output />
            </div>
            <ProgressBar.Track>
              <ProgressBar.Fill />
            </ProgressBar.Track>
          </ProgressBar>
          <p className="text-xs leading-[1.4] text-muted tabular-nums">
            {vramUsedMb > 0
              ? fmt(t.settings.engine.vramFree, { free: vramFreeLabel })
              : t.settings.engine.vramDesc}
          </p>
        </div>
      </SettingsCard>
    </div>
  );
}
