import { Button } from "@heroui/react";
import { BookOpen, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  CheckboxField,
  NumberInputField,
  RadioGroupField,
  SelectField,
  SliderField,
  SwitchField,
  TextInputField,
} from "@/components/common/Controls";
import { captureConfigFromSettings } from "@/lib/defaults";
import { languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { chooseDirectory } from "@/lib/ipc";
import { notifyInfo, notifyWarning } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { AppSettings, SubtitleContent } from "@/lib/types";
import { RowDivider, SettingRow, SettingsCard, SettingsSection } from "./SettingRow";

const MIC_DEVICES = ["默认麦克风", "麦克风阵列 (Realtek Audio)", "USB Condenser Mic"];

const PROCESS_LOOPBACK_KEY = "echosub.capture.processLoopback";
const MIC_DEVICE_KEY = "echosub.capture.micDevice";

function readBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    return raw === null ? fallback : raw === "1";
  } catch {
    return fallback;
  }
}

function writeLocal(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // ignore
  }
}

export function SettingsSubtitle() {
  const { t, fmt, uiLang } = useI18n();
  const languages = useLanguages();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const captureConfig = useEngineStore((s) => s.captureConfig);
  const runtime = useEngineStore((s) => s.runtime);
  const setCaptureConfig = useEngineStore((s) => s.setCaptureConfig);
  const openTerms = useUiStore((s) => s.openTerms);

  const isWindows = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
  const [processLoopback, setProcessLoopback] = useState<boolean>(() =>
    readBool(PROCESS_LOOPBACK_KEY, isWindows),
  );
  const [micDevice, setMicDevice] = useState<string>(() => {
    try {
      return localStorage.getItem(MIC_DEVICE_KEY) ?? "默认麦克风";
    } catch {
      return "默认麦克风";
    }
  });

  const baseCfg = useMemo(
    () => captureConfig ?? captureConfigFromSettings(settings),
    [captureConfig, settings],
  );

  const syncIdleCaptureConfig = (nextSettings: AppSettings, overrides: Partial<ReturnType<typeof captureConfigFromSettings>> = {}) => {
    if (runtime !== "idle") return;
    setCaptureConfig({
      ...captureConfigFromSettings(nextSettings),
      outputApp: baseCfg.outputApp,
      outputDevice: baseCfg.outputDevice,
      micDevice,
      micLang: baseCfg.micLang,
      micTargetLang: baseCfg.micTargetLang,
      ...overrides,
    });
  };

  const updateCapture = (patch: Partial<ReturnType<typeof captureConfigFromSettings>>) => {
    setCaptureConfig({ ...baseCfg, ...patch });
  };

  useEffect(() => {
    // Keep idle capture config in sync when settings change here.
    if (runtime === "idle") {
      syncIdleCaptureConfig(settings);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settings.captureOutput, settings.captureMic, settings.micShowSource, settings.micShowTranslation]);

  const myLangValue = baseCfg.micLang ?? "auto";
  const myTargetValue =
    baseCfg.micTargetLang ?? (settings.targetLang === "en" ? "zh" : "en");

  const sourceOptions = [
    { id: "auto", label: t.sourceDialog.micAuto },
    ...languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
  ];
  const targetOptions = languages.map((l) => ({
    id: l.code,
    label: languageLabel(l.code, languages, uiLang),
  }));

  const defaultSourceValue =
    settings.captureOutput && settings.captureMic
      ? "both"
      : settings.captureMic
        ? "mic"
        : "output";

  const applyDefaultSource = (value: string) => {
    const patch: Partial<AppSettings> =
      value === "both"
        ? { captureOutput: true, captureMic: true }
        : value === "mic"
          ? { captureOutput: false, captureMic: true }
          : { captureOutput: true, captureMic: false };
    update(patch);
    syncIdleCaptureConfig({ ...settings, ...patch });
  };

  const applyCaptureMode = (key: "captureOutput" | "captureMic", checked: boolean) => {
    const next = { ...settings, [key]: checked };
    if (!next.captureOutput && !next.captureMic) {
      notifyWarning(t.sourceDialog.atLeastOne);
    }
    update({ [key]: checked });
    syncIdleCaptureConfig(next);
  };

  const chooseExportDir = async () => {
    const dir = await chooseDirectory(settings.exportDir || undefined);
    if (dir) {
      update({ exportDir: dir });
      writeLocal("echosub.exportDir", dir);
      notifyInfo(fmt(t.toasts.dirChosen, { dir }));
    }
  };

  const contentOptions = [
    { value: "bilingual", label: t.settings.subtitle.bilingual },
    { value: "translation", label: t.settings.subtitle.translationOnly },
    { value: "source", label: t.settings.subtitle.sourceOnly },
  ];

  const exportOptions = [
    { id: "off", label: t.settings.subtitle.exportOff },
    { id: "txt", label: t.settings.subtitle.exportTxt },
    { id: "md", label: t.settings.subtitle.exportMd },
    { id: "srt", label: t.settings.subtitle.exportSrt },
  ];

  return (
    <SettingsSection title={t.settings.subtitle.title} description={t.settings.desc}>

      <SettingsCard title={t.settings.subtitle.captureSection}>
        <SettingRow
          label={t.settings.subtitle.defaultSource}
          description={t.settings.subtitle.defaultSourceDesc}
          controlClassName="sm:w-64"
        >
          <SelectField
            hideLabel
            ariaLabel={t.settings.subtitle.defaultSource}
            value={defaultSourceValue}
            onChange={applyDefaultSource}
            options={[
              { id: "both", label: t.settings.subtitle.sourceBoth },
              { id: "output", label: t.settings.subtitle.sourceAll },
              { id: "mic", label: t.settings.subtitle.sourceMic },
            ]}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.captureModesTitle}
          description={t.settings.subtitle.captureModesDesc}
        >
          <div className="flex flex-wrap items-center gap-x-5 gap-y-2">
            <CheckboxField
              checked={settings.captureOutput}
              onChange={(checked) => applyCaptureMode("captureOutput", checked)}
            >
              {t.settings.subtitle.captureOutput}
            </CheckboxField>
            <CheckboxField
              checked={settings.captureMic}
              onChange={(checked) => applyCaptureMode("captureMic", checked)}
            >
              {t.settings.subtitle.captureMicMode}
            </CheckboxField>
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.processLoopback}
          description={`${t.settings.subtitle.processLoopbackDesc}${isWindows ? "" : ` · ${t.settings.subtitle.processLoopbackWinOnly}`}`}
        >
          <SwitchField
            checked={processLoopback}
            onChange={(checked) => {
              setProcessLoopback(checked);
              writeLocal(PROCESS_LOOPBACK_KEY, checked ? "1" : "0");
            }}
            isDisabled={!isWindows}
            ariaLabel={t.settings.subtitle.processLoopback}
          />
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.subtitle.micTitle} description={t.settings.subtitle.micDesc}>
        <SettingRow
          label={t.settings.subtitle.captureMic}
          description={t.settings.subtitle.captureMicDesc}
        >
          <SwitchField
            checked={settings.captureMic}
            onChange={(checked) => {
              applyCaptureMode("captureMic", checked);
            }}
            ariaLabel={t.settings.subtitle.captureMic}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.micDevice} controlClassName="sm:w-64">
          <SelectField
            hideLabel
            ariaLabel={t.settings.subtitle.micDevice}
            value={micDevice}
            onChange={(value) => {
              setMicDevice(value);
              writeLocal(MIC_DEVICE_KEY, value);
              updateCapture({ micDevice: value });
            }}
            options={MIC_DEVICES.map((id) => ({ id, label: id }))}
            placeholder={t.settings.subtitle.micDeviceDefault}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.myLang} controlClassName="sm:w-64">
          <SelectField
            hideLabel
            ariaLabel={t.settings.subtitle.myLang}
            value={myLangValue}
            onChange={(value) => updateCapture({ micLang: value === "auto" ? null : value })}
            options={sourceOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.myTargetLang} controlClassName="sm:w-64">
          <SelectField
            hideLabel
            ariaLabel={t.settings.subtitle.myTargetLang}
            value={myTargetValue}
            onChange={(value) => updateCapture({ micTargetLang: value })}
            options={targetOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.showMicSource}>
          <SwitchField
            checked={settings.micShowSource}
            onChange={(checked) => {
              update({ micShowSource: checked });
              syncIdleCaptureConfig({ ...settings, micShowSource: checked });
            }}
            ariaLabel={t.settings.subtitle.showMicSource}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.showMicTranslation}>
          <SwitchField
            checked={settings.micShowTranslation}
            onChange={(checked) => {
              update({ micShowTranslation: checked });
              syncIdleCaptureConfig({ ...settings, micShowTranslation: checked });
            }}
            ariaLabel={t.settings.subtitle.showMicTranslation}
          />
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.subtitle.contentTitle}>
        <SettingRow
          label={t.settings.subtitle.subtitleContent}
          description={t.settings.subtitle.subtitleContentDesc}
        >
          <RadioGroupField
            hideLabel
            ariaLabel={t.settings.subtitle.subtitleContent}
            value={settings.subtitleContent}
            onChange={(value) => update({ subtitleContent: value as SubtitleContent })}
            options={contentOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.showSource}
          description={t.settings.subtitle.showSourceDesc}
        >
          <SwitchField
            checked={settings.showSource}
            onChange={(checked) => update({ showSource: checked })}
            isDisabled={settings.subtitleContent !== "bilingual"}
            ariaLabel={t.settings.subtitle.showSource}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.keepCount}
          description={t.settings.subtitle.keepCountDesc}
          controlClassName="sm:w-40"
        >
          <NumberInputField
            hideLabel
            ariaLabel={t.settings.subtitle.keepCount}
            value={settings.keepCount}
            onChange={(value) => update({ keepCount: Math.round(value) })}
            minValue={20}
            maxValue={500}
            step={10}
            className="w-40"
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.debounce}
          description={t.settings.subtitle.debounceDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.subtitle.debounce}
            value={settings.debounceMs}
            onChange={(value) => update({ debounceMs: value })}
            minValue={150}
            maxValue={250}
            step={5}
            formatValue={(v) => `${v} ms`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.exportFormat}
          description={t.settings.subtitle.exportFormatDesc}
          controlClassName="sm:w-52"
        >
          <SelectField
            hideLabel
            ariaLabel={t.settings.subtitle.exportFormat}
            value={settings.exportFormat}
            onChange={(value) => update({ exportFormat: value as AppSettings["exportFormat"] })}
            options={exportOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.exportDir} controlClassName="w-full sm:w-auto">
          <div className="flex w-full items-center gap-2 sm:w-[380px]">
            <TextInputField
              hideLabel
              ariaLabel={t.settings.subtitle.exportDir}
              value={settings.exportDir}
              onChange={(value) => update({ exportDir: value })}
              placeholder={t.settings.subtitle.exportDirPlaceholder}
              className="flex-1"
            />
            <Button size="sm" variant="secondary" onPress={() => void chooseExportDir()}>
              <FolderOpen className="size-4" aria-hidden="true" />
              {t.settings.subtitle.chooseDir}
            </Button>
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.subtitle.terms} description={t.settings.subtitle.termsDesc}>
          <Button size="sm" variant="secondary" onPress={openTerms}>
            <BookOpen className="size-4" aria-hidden="true" />
            {t.settings.subtitle.termsButton}
          </Button>
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.subtitle.punctuation}
          description={t.settings.subtitle.punctuationDesc}
        >
          <SwitchField
            checked={settings.punctuationPost}
            onChange={(checked) => update({ punctuationPost: checked })}
            ariaLabel={t.settings.subtitle.punctuation}
          />
        </SettingRow>
      </SettingsCard>
    </SettingsSection>
  );
}
