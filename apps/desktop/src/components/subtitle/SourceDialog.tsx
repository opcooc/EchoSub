import {
  Alert,
  Button,
  Checkbox,
  Modal,
  ProgressBar,
  Radio,
  RadioGroup,
  Separator,
  Tabs,
} from "@heroui/react";
import { Info, Laptop, Mic, Smartphone, Volume2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  CheckboxField,
  SelectField,
} from "@/components/common/Controls";
import { captureConfigFromSettings } from "@/lib/defaults";
import { languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { errorText, toApiError } from "@/lib/ipc";
import { notifyError, notifySuccess } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { CaptureConfig } from "@/lib/types";

type DesktopOutputMode = "app" | "system" | "off";
type PlatformTab = "desktop" | "mobile";
type MobileMode = "playback" | "loopback";

const APP_OPTIONS = ["Zoom.exe", "Teams.exe", "chrome.exe", "WeChat.exe"];
const OUTPUT_DEVICES = ["默认输出设备", "扬声器 (Realtek Audio)", "耳机 (AirPods Pro)"];
const MIC_DEVICES = ["默认麦克风", "麦克风阵列 (Realtek Audio)", "USB Condenser Mic"];

export function SourceDialog() {
  const { t, fmt, uiLang } = useI18n();
  const open = useUiStore((s) => s.sourceDialogOpen);
  const close = useUiStore((s) => s.closeSourceDialog);
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.update);
  const startEngine = useEngineStore((s) => s.start);
  const setCaptureConfig = useEngineStore((s) => s.setCaptureConfig);
  const runtime = useEngineStore((s) => s.runtime);
  const languages = useLanguages();

  const isMobilePlatform =
    typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

  const [platformTab, setPlatformTab] = useState<PlatformTab>(isMobilePlatform ? "mobile" : "desktop");
  const [outputMode, setOutputMode] = useState<DesktopOutputMode>("app");
  const [mobileMode, setMobileMode] = useState<MobileMode>("playback");
  const [outputApp, setOutputApp] = useState("Zoom.exe");
  const [outputDevice, setOutputDevice] = useState("默认输出设备");
  const [micEnabled, setMicEnabled] = useState(false);
  const [micDevice, setMicDevice] = useState("默认麦克风");
  const [micLang, setMicLang] = useState("auto");
  const [micTargetLang, setMicTargetLang] = useState("en");
  const [micShowSource, setMicShowSource] = useState(true);
  const [micShowTranslation, setMicShowTranslation] = useState(true);
  const [testing, setTesting] = useState(false);
  const [testLevel, setTestLevel] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [showLearn, setShowLearn] = useState(false);
  const [pending, setPending] = useState(false);

  // Hydrate draft from settings whenever the dialog opens.
  useEffect(() => {
    if (!open) return;
    const cfg = useEngineStore.getState().captureConfig ?? captureConfigFromSettings(settings);
    setPlatformTab(isMobilePlatform ? "mobile" : "desktop");
    setOutputMode(
      !cfg.outputEnabled ? "off" : cfg.outputApp ? "app" : "system",
    );
    setOutputApp(cfg.outputApp ?? "Zoom.exe");
    setOutputDevice(cfg.outputDevice ?? "默认输出设备");
    setMicEnabled(cfg.micEnabled);
    setMicDevice(cfg.micDevice ?? "默认麦克风");
    setMicLang(cfg.micLang ?? "auto");
    setMicTargetLang(
      cfg.micTargetLang ?? (settings.targetLang === "en" ? "zh" : "en"),
    );
    setMicShowSource(settings.micShowSource);
    setMicShowTranslation(settings.micShowTranslation);
    setError(null);
    setShowLearn(false);
    setTesting(false);
    setTestLevel(0);
    setPending(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // Simulated live VU while "Test level" is active and the engine is idle.
  useEffect(() => {
    if (!testing) {
      setTestLevel(0);
      return;
    }
    const tick = setInterval(() => {
      setTestLevel((prev) => {
        const next = prev + (0.45 - prev) * 0.4 + (Math.random() - 0.42) * 0.35;
        return Math.max(0.04, Math.min(0.95, next));
      });
    }, 140);
    const stop = setTimeout(() => setTesting(false), 4000);
    return () => {
      clearInterval(tick);
      clearTimeout(stop);
    };
  }, [testing]);

  const languageOptions = useMemo(
    () => [
      { id: "auto", label: t.sourceDialog.micAuto },
      ...languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
    ],
    [languages, t, uiLang],
  );
  const targetOptions = useMemo(
    () => languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
    [languages, uiLang],
  );

  const supportedMicLang = languages.some((l) => l.code === micLang);
  const resolvedMicLang = micLang !== "auto" && supportedMicLang ? micLang : "auto";

  const outputEnabled = platformTab === "mobile" ? true : outputMode !== "off";

  const confirm = async () => {
    if (!outputEnabled && !micEnabled) {
      setError(t.sourceDialog.atLeastOne);
      return;
    }
    setError(null);
    setPending(true);
    const cfg: CaptureConfig = {
      outputEnabled,
      outputDevice:
        platformTab === "desktop" && outputMode === "system" ? outputDevice : null,
      outputApp:
        platformTab === "desktop" && outputMode === "app"
          ? outputApp
          : platformTab === "mobile" && mobileMode === "loopback"
            ? "loopback"
            : null,
      micEnabled,
      micDevice: micEnabled ? micDevice : null,
      micLang: micEnabled && resolvedMicLang !== "auto" ? resolvedMicLang : null,
      micTargetLang: micEnabled ? micTargetLang : null,
      showMicSource: micShowSource,
      showMicTranslation: micShowTranslation,
    };

    updateSettings({
      captureOutput: outputEnabled,
      captureMic: micEnabled,
      micShowSource,
      micShowTranslation,
    });

    try {
      if (runtime === "idle") {
        await startEngine(cfg);
      } else {
        // Apply the new capture config to the running engine.
        setCaptureConfig(cfg);
        await startEngine(cfg);
      }
      notifySuccess(t.toasts.started);
      close();
    } catch (err) {
      setError(errorText(err));
      notifyError(t.live.startFailedTitle, errorText(toApiError(err)));
    } finally {
      setPending(false);
    }
  };

  return (
    <Modal.Backdrop
      isOpen={open}
      onOpenChange={(next) => {
        if (!next && !pending) close();
      }}
      isDismissable={!pending}
    >
      <Modal.Container size="md" className="sm:p-4">
        <Modal.Dialog className="p-4 sm:max-w-[512px]">
          <Modal.CloseTrigger aria-label={t.common.close} />
          <Modal.Header>
            <Modal.Icon className="size-8 rounded-md bg-default text-foreground">
              <Volume2 className="size-4" aria-hidden="true" />
            </Modal.Icon>
            <Modal.Heading className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
              {t.sourceDialog.title}
            </Modal.Heading>
          </Modal.Header>
          <Modal.Body className="flex flex-col gap-2">
            <section className="flex flex-col gap-2" aria-label={t.sourceDialog.outputTitle}>
              <h3 className="text-sm font-semibold">{t.sourceDialog.outputTitle}</h3>
              <Tabs
                selectedKey={platformTab}
                onSelectionChange={(key) => setPlatformTab(String(key) as PlatformTab)}
                className="w-full"
              >
                <Tabs.ListContainer>
                  <Tabs.List aria-label={t.sourceDialog.outputTitle}>
                    <Tabs.Tab id="desktop" isDisabled={isMobilePlatform} className="gap-1.5">
                      <Laptop className="size-4" aria-hidden="true" />
                      {t.sourceDialog.tabDesktop}
                      <Tabs.Indicator />
                    </Tabs.Tab>
                    <Tabs.Tab id="mobile" isDisabled={!isMobilePlatform} className="gap-1.5">
                      <Smartphone className="size-4" aria-hidden="true" />
                      {t.sourceDialog.tabMobile}
                      <Tabs.Indicator />
                    </Tabs.Tab>
                  </Tabs.List>
                </Tabs.ListContainer>

                <Tabs.Panel id="desktop" className="m-0 flex flex-col gap-2 p-0">
                  <RadioGroup
                    value={outputMode}
                    onChange={(value) => setOutputMode(value as DesktopOutputMode)}
                    aria-label={t.sourceDialog.outputTitle}
                    className="gap-2"
                  >
                    <Radio value="app" className="mt-0">
                      <Radio.Content>
                        <Radio.Control>
                          <Radio.Indicator />
                        </Radio.Control>
                        {t.sourceDialog.specificApp}
                      </Radio.Content>
                    </Radio>
                    <Radio value="system" className="mt-0">
                      <Radio.Content>
                        <Radio.Control>
                          <Radio.Indicator />
                        </Radio.Control>
                        {t.sourceDialog.allSystem}
                      </Radio.Content>
                    </Radio>
                    <Radio value="off" className="mt-0">
                      <Radio.Content>
                        <Radio.Control>
                          <Radio.Indicator />
                        </Radio.Control>
                        {t.sourceDialog.outputOff}
                      </Radio.Content>
                    </Radio>
                  </RadioGroup>

                  {outputMode === "app" ? (
                    <SelectField
                      label={t.sourceDialog.appLabel}
                      value={outputApp}
                      onChange={setOutputApp}
                      options={APP_OPTIONS.map((id) => ({ id, label: id }))}
                    />
                  ) : null}
                  {outputMode === "system" ? (
                    <SelectField
                      label={t.sourceDialog.deviceLabel}
                      value={outputDevice}
                      onChange={setOutputDevice}
                      options={OUTPUT_DEVICES.map((id) => ({ id, label: id }))}
                    />
                  ) : null}
                </Tabs.Panel>

                <Tabs.Panel id="mobile" className="m-0 flex flex-col gap-2 p-0">
                  <RadioGroup
                    value={mobileMode}
                    onChange={(value) => setMobileMode(value as MobileMode)}
                    aria-label={t.sourceDialog.outputTitle}
                    className="gap-3"
                  >
                    <Radio value="playback" className="mt-0">
                      <Radio.Content>
                        <Radio.Control>
                          <Radio.Indicator />
                        </Radio.Control>
                        {t.sourceDialog.mobilePlayback}
                      </Radio.Content>
                    </Radio>
                    <Radio value="loopback" className="mt-0">
                      <Radio.Content>
                        <Radio.Control>
                          <Radio.Indicator />
                        </Radio.Control>
                        {t.sourceDialog.mobileLoopback}
                      </Radio.Content>
                    </Radio>
                  </RadioGroup>
                  <p className="text-xs text-muted">
                    {mobileMode === "playback"
                      ? t.sourceDialog.mobilePlaybackDesc
                      : t.sourceDialog.mobileLoopbackDesc}
                  </p>
                  <p className="text-xs text-muted">{t.sourceDialog.mobileNote}</p>
                </Tabs.Panel>
              </Tabs>
            </section>

            <Separator />

            <section className="flex flex-col gap-2" aria-label={t.sourceDialog.micTitle}>
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-sm font-semibold">{t.sourceDialog.micTitle}</h3>
                <Button
                  size="sm"
                  variant="ghost"
                  className="h-7 px-2 text-xs"
                  aria-expanded={showLearn}
                  onPress={() => setShowLearn((v) => !v)}
                >
                  {t.sourceDialog.learn}
                </Button>
              </div>
              <CheckboxField
                checked={micEnabled}
                onChange={(checked) => setMicEnabled(checked)}
              >
                <span className="font-medium">{t.sourceDialog.captureMic}</span>
              </CheckboxField>

              <div className="flex items-end gap-2">
                <SelectField
                  label={t.sourceDialog.micDevice}
                  value={micDevice}
                  onChange={setMicDevice}
                  isDisabled={!micEnabled}
                  options={MIC_DEVICES.map((id) => ({ id, label: id }))}
                  className="min-w-0 flex-1"
                />
                <Button
                  size="sm"
                  variant="secondary"
                  isDisabled={!micEnabled}
                  onPress={() => setTesting(true)}
                >
                  <Mic className="size-3.5" aria-hidden="true" />
                  {testing ? t.sourceDialog.testingLevel : t.sourceDialog.testLevel}
                </Button>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <ProgressBar
                  aria-label={t.sourceDialog.testLevel}
                  value={Math.round((testing ? testLevel : 0) * 100)}
                  size="sm"
                  color={testing && testLevel > 0.05 ? "success" : "default"}
                  className="w-24"
                >
                  <ProgressBar.Track>
                    <ProgressBar.Fill />
                  </ProgressBar.Track>
                </ProgressBar>
                <span className="text-xs text-muted tabular-nums">
                  {testing
                    ? `${Math.round(testLevel * 100)}%`
                    : t.sourceDialog.testHint}
                </span>
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <SelectField
                  label={t.sourceDialog.micLang}
                  value={resolvedMicLang}
                  onChange={setMicLang}
                  isDisabled={!micEnabled}
                  options={languageOptions}
                />
                <SelectField
                  label={t.sourceDialog.micTargetLang}
                  value={micTargetLang}
                  onChange={setMicTargetLang}
                  isDisabled={!micEnabled}
                  options={targetOptions}
                />
              </div>

              <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                <CheckboxField
                  checked={micShowSource}
                  onChange={setMicShowSource}
                  isDisabled={!micEnabled}
                >
                  {t.sourceDialog.showMicSource}
                </CheckboxField>
                <CheckboxField
                  checked={micShowTranslation}
                  onChange={setMicShowTranslation}
                  isDisabled={!micEnabled}
                >
                  {t.sourceDialog.showMicTranslation}
                </CheckboxField>
              </div>
            </section>

            <Separator />

            <p className="flex items-center gap-2 text-xs text-muted">
              <Info className="size-3.5 shrink-0" aria-hidden="true" />
              {t.sourceDialog.helper}
            </p>

            {showLearn ? (
              <Alert status="accent" className="border border-separator">
                <Alert.Indicator />
                <Alert.Content>
                  <Alert.Title>{t.sourceDialog.learnTitle}</Alert.Title>
                  <Alert.Description>{t.sourceDialog.learnBody}</Alert.Description>
                </Alert.Content>
              </Alert>
            ) : null}

            {error ? (
              <Alert status="danger" className="border border-separator">
                <Alert.Indicator />
                <Alert.Content>
                  <Alert.Title>{error}</Alert.Title>
                </Alert.Content>
              </Alert>
            ) : null}
          </Modal.Body>
          <Modal.Footer>
            <Button variant="secondary" isDisabled={pending} onPress={close}>
              {t.sourceDialog.cancel}
            </Button>
            <Button isPending={pending} onPress={() => void confirm()}>
              {t.sourceDialog.confirm}
            </Button>
          </Modal.Footer>
        </Modal.Dialog>
      </Modal.Container>
    </Modal.Backdrop>
  );
}
