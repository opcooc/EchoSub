import { Button, Chip, Radio, RadioGroup, Spinner } from "@heroui/react";
import { LibraryBig, RefreshCw } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  choiceControlClass,
  NumberInputField,
  RadioGroupField,
  SelectField,
  SwitchField,
} from "@/components/common/Controls";
import { captureConfigFromSettings } from "@/lib/defaults";
import { formatBytes } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess, notifyWarning } from "@/lib/notify";
import { useEngineStore } from "@/stores/engine";
import { useModelsStore } from "@/stores/models";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { DownloadRegion, EngineType, InferenceBackend } from "@/lib/types";
import { EngineAsr } from "./EngineAsr";
import { EngineCloud } from "./EngineCloud";
import { RowDivider, SettingRow, SettingsCard, SettingsSection } from "./SettingRow";

function detectPlatform(): { isMac: boolean; vulkanAvailable: boolean; metalAvailable: boolean } {
  const ua = typeof navigator !== "undefined" ? navigator.userAgent : "";
  const isMac = /Mac/i.test(ua) && !/iPhone|iPad/i.test(ua);
  return { isMac, vulkanAvailable: !isMac, metalAvailable: isMac };
}

export function SettingsEngine() {
  const { t, fmt } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const models = useModelsStore((s) => s.models);
  const openModelLibrary = useUiStore((s) => s.openModelLibrary);
  const status = useEngineStore((s) => s.status);
  const runtime = useEngineStore((s) => s.runtime);

  const [selectedModel, setSelectedModel] = useState(settings.localModelId);
  const [switching, setSwitching] = useState(false);
  const [reloading, setReloading] = useState(false);

  useEffect(() => {
    setSelectedModel(settings.localModelId);
  }, [settings.localModelId]);

  useEffect(() => {
    if (models.length === 0) void useModelsStore.getState().load();
  }, [models.length]);

  const platform = useMemo(detectPlatform, []);

  const regionOptions = [
    { id: "auto", label: t.settings.engine.regionAuto },
    { id: "cn", label: t.settings.engine.regionCn },
    { id: "global", label: t.settings.engine.regionGlobal },
  ];

  const downloadedMt = models.filter((m) => m.kind === "mt" && m.state === "downloaded");
  const modelOptions = useMemo(() => {
    const options = downloadedMt.map((m) => ({
      id: m.id,
      label: m.quantization ? `${m.name} · ${m.quantization}` : m.name,
      description: formatBytes(m.sizeBytes),
    }));
    if (!options.some((o) => o.id === settings.localModelId)) {
      options.unshift({
        id: settings.localModelId,
        label: settings.localModelId,
        description: t.settings.engine.noModels,
      });
    }
    return options;
  }, [downloadedMt, settings.localModelId, t.settings.engine.noModels]);

  const activeSession = runtime !== "idle";
  let modelState: "loaded" | "loading" | "unloaded" = "unloaded";
  if (status.state === "loading") modelState = "loading";
  else if (activeSession && status.modelId === settings.localModelId) modelState = "loaded";

  const handleSwitch = async () => {
    const targetId = selectedModel;
    if (targetId === settings.localModelId && modelState === "loaded") {
      notifyInfo(t.settings.engine.sameModel);
      return;
    }
    if (targetId === settings.localModelId && !activeSession) {
      // Same model, engine idle: start/load it.
    }
    const target = useModelsStore.getState().models.find((m) => m.id === targetId);
    if (!target || target.state !== "downloaded") {
      notifyWarning(t.settings.engine.notDownloaded);
      return;
    }
    setSwitching(true);
    try {
      await useModelsStore.getState().activate(targetId);
      update({ localModelId: targetId });
      if (targetId === settings.localModelId && activeSession) {
        notifyInfo(t.settings.engine.sameModel);
        return;
      }
      if (useEngineStore.getState().runtime !== "idle") {
        const cfg =
          useEngineStore.getState().captureConfig ??
          captureConfigFromSettings(useSettingsStore.getState().settings);
        await useEngineStore.getState().start(cfg);
      }
      notifySuccess(fmt(t.settings.engine.switchSuccess, { name: target.name }));
    } catch (error) {
      notifyError(fmt(t.toasts.modelActivateFailed, { message: errorText(error) }));
    } finally {
      setSwitching(false);
    }
  };

  const handleReload = async () => {
    setReloading(true);
    try {
      const engine = useEngineStore.getState();
      if (engine.runtime !== "idle") {
        const cfg =
          engine.captureConfig ??
          captureConfigFromSettings(useSettingsStore.getState().settings);
        await engine.stop();
        await engine.start(cfg);
      } else {
        const active = useModelsStore
          .getState()
          .models.find((m) => m.id === useSettingsStore.getState().settings.localModelId);
        if (active?.path) {
          await api.loadModel(active.path).catch(() => {});
        }
      }
      notifyInfo(t.settings.engine.reloadDone);
    } catch (error) {
      notifyError(errorText(error));
    } finally {
      setReloading(false);
    }
  };

  const decodeOptions = [
    { value: "greedy", label: t.settings.engine.greedy },
    { value: "sampling", label: t.settings.engine.sampling },
  ];

  const backendOptions = [
    {
      value: "auto",
      label: t.settings.engine.backendAuto,
      description: t.settings.engine.backendAutoDesc,
    },
    {
      value: "vulkan",
      label: t.settings.engine.backendVulkan,
      description: platform.vulkanAvailable
        ? t.settings.engine.backendVulkanHint
        : t.settings.engine.backendUnsupported,
      disabled: !platform.vulkanAvailable,
    },
    {
      value: "metal",
      label: t.settings.engine.backendMetal,
      description: platform.metalAvailable
        ? t.settings.engine.backendMetalHint
        : t.settings.engine.backendUnsupported,
      disabled: !platform.metalAvailable,
    },
    {
      value: "cpu",
      label: t.settings.engine.backendCpu,
      description: t.settings.engine.backendCpuHint,
    },
  ];

  return (
    <SettingsSection title={t.settings.engine.title} description={t.settings.engine.engineSectionDesc}>

      <SettingsCard title={t.settings.engine.translationTitle}>
        <SettingRow
          label={t.settings.engine.engineType}
          description={
            settings.engineType === "local"
              ? t.settings.engine.localDesc
              : t.settings.engine.cloudDesc
          }
        >
          <RadioGroup
            value={settings.engineType}
            onChange={(value) => update({ engineType: value as EngineType })}
            orientation="horizontal"
            aria-label={t.settings.engine.engineType}
            className="gap-x-4 gap-y-2"
          >
            <Radio value="local">
              <Radio.Content className="group gap-2 text-[13px] leading-[1.35] font-medium">
                <Radio.Control
                  className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.engineType === "local")}`}
                >
                  <Radio.Indicator />
                </Radio.Control>
                {t.settings.engine.local}
              </Radio.Content>
            </Radio>
            <Radio value="cloud">
              <Radio.Content className="group gap-2 text-[13px] leading-[1.35] font-medium">
                <Radio.Control
                  className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.engineType === "cloud")}`}
                >
                  <Radio.Indicator />
                </Radio.Control>
                {t.settings.engine.cloud}
              </Radio.Content>
            </Radio>
          </RadioGroup>
        </SettingRow>

        {settings.engineType === "local" ? (
          <>
            <RowDivider />
            <SettingRow
              label={t.settings.engine.currentModel}
              controlClassName="flex-wrap"
            >
              <SelectField
                hideLabel
                ariaLabel={t.settings.engine.currentModel}
                value={selectedModel}
                onChange={setSelectedModel}
                options={modelOptions}
                placeholder={t.settings.engine.noModels}
                className="w-full sm:w-72"
                isDisabled={switching || reloading}
              />
              {modelState === "loading" ? (
                <Chip color="default" variant="soft" size="sm">
                  <Spinner size="sm" className="size-3" />
                  <Chip.Label>{t.settings.engine.loadingModel}</Chip.Label>
                </Chip>
              ) : modelState === "loaded" ? (
                <Chip color="success" variant="soft" size="sm">
                  <span aria-hidden="true" className="size-1.5 rounded-full bg-success" />
                  <Chip.Label>{t.settings.engine.loaded}</Chip.Label>
                </Chip>
              ) : (
                <Chip color="default" variant="soft" size="sm">
                  <Chip.Label>{t.settings.engine.notLoaded}</Chip.Label>
                </Chip>
              )}
              <Button
                size="sm"
                variant="secondary"
                isPending={switching}
                onPress={() => void handleSwitch()}
                aria-label={t.settings.engine.switchAria}
              >
                {t.settings.engine.switchModel}
              </Button>
            </SettingRow>
            <RowDivider />
            <SettingRow
              label={t.settings.engine.manageLibrary}
              description={t.settings.engine.manageLibraryDesc}
            >
              <Button size="sm" variant="secondary" onPress={openModelLibrary}>
                <LibraryBig className="size-4" aria-hidden="true" />
                {t.settings.engine.libraryButton}
              </Button>
            </SettingRow>
          </>
        ) : (
          <>
            <RowDivider />
            <div className="py-3">
              <EngineCloud />
            </div>
          </>
        )}
      </SettingsCard>

      <SettingsCard title={t.settings.engine.downloadTitle}>
        <SettingRow
          label={t.settings.engine.downloadRegion}
          description={t.settings.engine.downloadRegionDesc}
          controlClassName="sm:w-72"
        >
          <SelectField
            hideLabel
            ariaLabel={t.settings.engine.downloadRegion}
            value={settings.downloadRegion}
            onChange={(value) => update({ downloadRegion: value as DownloadRegion })}
            options={regionOptions}
          />
        </SettingRow>
      </SettingsCard>

      {settings.engineType === "local" ? (
        <SettingsCard title={t.settings.engine.ggufTitle}>
          <SettingRow label={t.settings.engine.nCtx} description={t.settings.engine.nCtxDesc} controlClassName="sm:w-40">
            <SelectField
              hideLabel
              ariaLabel={t.settings.engine.nCtx}
              value={String(settings.nCtx)}
              onChange={(value) => update({ nCtx: Number(value) })}
              options={[
                { id: "1024", label: "1024" },
                { id: "2048", label: "2048" },
                { id: "4096", label: "4096" },
              ]}
            />
          </SettingRow>
          <RowDivider />
          <SettingRow
            label={t.settings.engine.gpuLayers}
            description={t.settings.engine.gpuLayersDesc}
            controlClassName="sm:w-40"
          >
            <NumberInputField
              hideLabel
              ariaLabel={t.settings.engine.gpuLayers}
              value={settings.gpuLayers}
              onChange={(value) => update({ gpuLayers: Math.round(value) })}
              minValue={-1}
              maxValue={128}
              step={1}
              className="w-40"
            />
          </SettingRow>
          <RowDivider />
          <SettingRow
            label={t.settings.engine.decodeMode}
            description={`${t.settings.engine.greedyDesc} · ${t.settings.engine.samplingDesc}`}
          >
            <RadioGroupField
              hideLabel
              ariaLabel={t.settings.engine.decodeMode}
              value={settings.decodeMode}
              onChange={(value) => update({ decodeMode: value as "greedy" | "sampling" })}
              options={decodeOptions}
              orientation="horizontal"
            />
          </SettingRow>
          <RowDivider />
          <SettingRow label={t.settings.engine.repeatPenalty} controlClassName="sm:w-40">
            <NumberInputField
              hideLabel
              ariaLabel={t.settings.engine.repeatPenalty}
              value={settings.repeatPenalty}
              onChange={(value) => update({ repeatPenalty: value })}
              minValue={0.5}
              maxValue={2}
              step={0.05}
              formatOptions={{ minimumFractionDigits: 2, maximumFractionDigits: 2 }}
              className="w-40"
            />
          </SettingRow>
          <RowDivider />
          <SettingRow label={t.settings.engine.nPredict} controlClassName="sm:w-40">
            <NumberInputField
              hideLabel
              ariaLabel={t.settings.engine.nPredict}
              value={settings.nPredict}
              onChange={(value) => update({ nPredict: Math.round(value) })}
              minValue={16}
              maxValue={4096}
              step={16}
              className="w-40"
            />
          </SettingRow>
          <RowDivider />
          <SettingRow
            label={t.settings.engine.cachePrompt}
            description={t.settings.engine.cachePromptDesc}
          >
            <SwitchField
              checked={settings.cachePrompt}
              onChange={(checked) => update({ cachePrompt: checked })}
              ariaLabel={t.settings.engine.cachePrompt}
            />
          </SettingRow>
          <RowDivider />
          <SettingRow
            label={t.settings.engine.speculative}
            description={t.settings.engine.speculativeDesc}
          >
            <SwitchField
              checked={settings.speculativeDecoding}
              onChange={(checked) => update({ speculativeDecoding: checked })}
              ariaLabel={t.settings.engine.speculative}
            />
          </SettingRow>
          <RowDivider />
          <SettingRow label={t.settings.engine.backend} align="start" controlClassName="w-full flex-col items-start sm:w-[420px]">
            <RadioGroupField
              hideLabel
              ariaLabel={t.settings.engine.backend}
              value={settings.inferenceBackend}
              onChange={(value) => update({ inferenceBackend: value as InferenceBackend })}
              options={backendOptions}
              className="w-full"
            />
          </SettingRow>
          <RowDivider />
          <SettingRow
            label={t.settings.engine.reloadModel}
            description={t.settings.engine.reloadDesc}
          >
            <Button
              size="sm"
              variant="secondary"
              isPending={reloading}
              onPress={() => void handleReload()}
            >
              {({ isPending }) => (
                <>
                  {!isPending ? <RefreshCw className="size-4" aria-hidden="true" /> : null}
                  {isPending ? t.settings.engine.reloading : t.settings.engine.reloadModel}
                </>
              )}
            </Button>
          </SettingRow>
        </SettingsCard>
      ) : null}

      <EngineAsr />
    </SettingsSection>
  );
}
