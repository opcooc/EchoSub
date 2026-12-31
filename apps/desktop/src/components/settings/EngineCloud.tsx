import { Alert, Button, Chip, Spinner } from "@heroui/react";
import { CheckCircle2, Info, PlugZap, XCircle } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  PasswordInputField,
  SelectField,
  TextInputField,
} from "@/components/common/Controls";
import { DEFAULT_PROVIDERS } from "@/lib/defaults";
import { useI18n } from "@/lib/i18n";
import { errorText } from "@/lib/ipc";
import { notifyError, notifySuccess } from "@/lib/notify";
import { useProvidersStore } from "@/stores/providers";
import { useSettingsStore } from "@/stores/settings";
import type { ProviderConfig, ProviderTestResult } from "@/lib/types";

interface Draft {
  baseUrl: string;
  model: string;
  apiKey: string;
}

export function EngineCloud() {
  const { t, fmt } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const providers = useProvidersStore((s) => s.providers);
  const statuses = useProvidersStore((s) => s.statuses);

  const providerOptions = useMemo(() => {
    const list = providers.length > 0 ? providers : DEFAULT_PROVIDERS;
    return list.map((p) => ({ id: p.id, label: p.name }));
  }, [providers]);

  const providerId = settings.providerId || "openai";
  const provider: ProviderConfig | undefined = useMemo(() => {
    const list = providers.length > 0 ? providers : DEFAULT_PROVIDERS;
    return list.find((p) => p.id === providerId);
  }, [providers, providerId]);

  const [draft, setDraft] = useState<Draft>({ baseUrl: "", model: "", apiKey: "" });
  const [hydratedFor, setHydratedFor] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<ProviderTestResult | null>(null);
  const [saving, setSaving] = useState(false);
  const dirtyRef = useRef(false);

  useEffect(() => {
    if (providers.length === 0) void useProvidersStore.getState().load();
  }, [providers.length]);

  // Hydrate fields when provider changes or provider data first arrives.
  useEffect(() => {
    if (!provider) return;
    if (hydratedFor === provider.id && dirtyRef.current) return;
    setDraft({ baseUrl: provider.baseUrl, model: provider.model ?? "", apiKey: "" });
    setHydratedFor(provider.id);
    setTestResult(null);
    dirtyRef.current = false;
  }, [provider, hydratedFor]);

  const persist = useCallback(
    async (d: Draft, opts?: { silent?: boolean }) => {
      const current = useProvidersStore
        .getState()
        .providers.find((p) => p.id === providerId);
      if (!current) return;
      const key = d.apiKey.trim();
      const cfg: ProviderConfig = {
        ...current,
        baseUrl: d.baseUrl.trim(),
        model: d.model.trim() ? d.model.trim() : null,
        isActive: true,
      };
      setSaving(true);
      try {
        await useProvidersStore.getState().save(cfg, key.length > 0 ? key : undefined);
        if (key.length > 0) {
          setDraft((prev) => ({ ...prev, apiKey: "" }));
          dirtyRef.current = false;
        }
        update({ providerId, cloudModel: cfg.model ?? "" });
        if (!opts?.silent) {
          // Persisted silently; the settings auto-save toast covers user feedback.
        }
      } catch (error) {
        notifyError(t.toasts.settingsSaveFailed, errorText(error));
      } finally {
        setSaving(false);
      }
    },
    [providerId, t, update],
  );

  // Debounced auto-save for Base URL & model.
  useEffect(() => {
    if (hydratedFor !== providerId || !dirtyRef.current) return;
    const handle = setTimeout(() => {
      void persist(draft);
    }, 700);
    return () => clearTimeout(handle);
  }, [draft.baseUrl, draft.model, hydratedFor, providerId, persist]);

  const onProviderChange = (id: string) => {
    const list = providers.length > 0 ? providers : DEFAULT_PROVIDERS;
    const next = list.find((p) => p.id === id);
    dirtyRef.current = false;
    setHydratedFor(null);
    setTestResult(null);
    setDraft({
      baseUrl: next?.baseUrl ?? "",
      model: next?.model ?? "",
      apiKey: "",
    });
    update({ providerId: id, cloudModel: next?.model ?? "" });
  };

  const runTest = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      // Make sure the latest URL / model / key are saved before testing.
      const current = useProvidersStore
        .getState()
        .providers.find((p) => p.id === providerId);
      if (current && (dirtyRef.current || draft.apiKey.trim())) {
        dirtyRef.current = false;
        await persist(draft);
      }
      const result = await useProvidersStore.getState().test(providerId);
      setTestResult(result);
      if (result.ok) {
        notifySuccess(
          fmt(t.toasts.testSuccess, { rtt: result.rttMs ?? 0 }),
        );
      } else {
        notifyError(
          fmt(t.toasts.testFailed, { message: result.message ?? t.common.unknownError }),
        );
      }
    } catch (error) {
      notifyError(t.settings.engine.testFail, errorText(error));
    } finally {
      setTesting(false);
    }
  };

  const modelList = useMemo(() => {
    const base = provider?.models ?? [];
    const set = new Set(base);
    if (draft.model) set.add(draft.model);
    return Array.from(set);
  }, [provider, draft.model]);

  const status = statuses[providerId];
  const testingNow = testing || status?.state === "testing";

  let resultNode: React.ReactNode = null;
  if (testingNow) {
    resultNode = (
      <span className="inline-flex items-center gap-1.5 text-xs text-muted">
        <Spinner size="sm" className="size-3" />
        {t.settings.engine.testing}
      </span>
    );
  } else if (testResult) {
    resultNode = testResult.ok ? (
      <Chip color="success" variant="soft" size="sm">
        <CheckCircle2 className="size-3" aria-hidden="true" />
        <Chip.Label className="tabular-nums">
          {fmt(t.settings.engine.testOk, { rtt: testResult.rttMs ?? 0 })}
        </Chip.Label>
      </Chip>
    ) : (
      <Chip color="danger" variant="soft" size="sm">
        <XCircle className="size-3" aria-hidden="true" />
        <Chip.Label>
          {fmt(t.settings.engine.testFail, { message: testResult.message ?? t.common.unknownError })}
        </Chip.Label>
      </Chip>
    );
  } else if (status?.state === "ok") {
    resultNode = (
      <Chip color="success" variant="soft" size="sm">
        <CheckCircle2 className="size-3" aria-hidden="true" />
        <Chip.Label className="tabular-nums">
          {fmt(t.settings.engine.testOk, { rtt: status.rttMs ?? 0 })}
        </Chip.Label>
      </Chip>
    );
  } else if (status?.state === "error") {
    resultNode = (
      <Chip color="danger" variant="soft" size="sm">
        <XCircle className="size-3" aria-hidden="true" />
        <Chip.Label>
          {fmt(t.settings.engine.testFail, { message: status.message ?? t.common.unknownError })}
        </Chip.Label>
      </Chip>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2.5">
        <span className="text-[13px] leading-[1.35] font-medium text-foreground">
          {t.settings.engine.cloudProvider}
        </span>
        <SelectField
          hideLabel
          ariaLabel={t.settings.engine.cloudProvider}
          value={providerId}
          onChange={onProviderChange}
          options={providerOptions}
          className="w-full sm:w-72"
        />

        <div className="flex flex-col gap-2.5">
          <div className="flex flex-col gap-1">
            <span className="text-[13px] leading-[1.35] font-medium text-foreground">
              {t.settings.engine.baseUrl}
            </span>
            <TextInputField
              hideLabel
              ariaLabel={t.settings.engine.baseUrl}
              value={draft.baseUrl}
              onChange={(value) => {
                dirtyRef.current = true;
                setDraft((prev) => ({ ...prev, baseUrl: value }));
              }}
              placeholder={t.settings.engine.baseUrlPlaceholder}
              type="url"
              inputMode="url"
              className="sm:max-w-lg"
            />
          </div>

          <div className="flex flex-col gap-1">
            <span className="text-[13px] leading-[1.35] font-medium text-foreground">
              {t.settings.engine.cloudModel}
            </span>
            {modelList.length > 0 ? (
              <SelectField
                hideLabel
                ariaLabel={t.settings.engine.cloudModel}
                value={draft.model || null}
                onChange={(value) => {
                  dirtyRef.current = true;
                  setDraft((prev) => ({ ...prev, model: value }));
                }}
                options={modelList.map((id) => ({ id, label: id }))}
                placeholder={t.settings.engine.cloudModel}
                className="sm:w-80"
              />
            ) : (
              <TextInputField
                hideLabel
                ariaLabel={t.settings.engine.cloudModel}
                value={draft.model}
                onChange={(value) => {
                  dirtyRef.current = true;
                  setDraft((prev) => ({ ...prev, model: value }));
                }}
                placeholder={t.models.cloudCustomModelPlaceholder}
                className="sm:max-w-lg"
              />
            )}
          </div>

          <div className="flex flex-col gap-1">
            <span className="text-[13px] leading-[1.35] font-medium text-foreground">
              {t.settings.engine.apiKey}
            </span>
            <PasswordInputField
              hideLabel
              ariaLabel={t.settings.engine.apiKey}
              value={draft.apiKey}
              onChange={(value) => {
                dirtyRef.current = true;
                setDraft((prev) => ({ ...prev, apiKey: value }));
              }}
              onBlur={() => {
                if (draft.apiKey.trim()) void persist(draft);
              }}
              placeholder={t.settings.engine.apiKeyPlaceholder}
              description={provider?.hasKey ? t.settings.engine.apiKeyStored : undefined}
              showLabel={t.settings.engine.showKey}
              hideLabelText={t.settings.engine.hideKey}
              onToggleShow={() => {}}
              className="sm:max-w-lg"
            />
          </div>

          <div className="flex flex-wrap items-center gap-3 pt-1">
            <Button
              size="sm"
              variant="secondary"
              isPending={testingNow}
              onPress={() => void runTest()}
            >
              {({ isPending }) => (
                <>
                  {!isPending ? <PlugZap className="size-4" aria-hidden="true" /> : null}
                  {isPending ? t.settings.engine.testing : t.settings.engine.testConnection}
                </>
              )}
            </Button>
            {saving ? (
              <span className="inline-flex items-center gap-1.5 text-xs text-muted">
                <Spinner size="sm" className="size-3" />
                {t.settings.autosave}
              </span>
            ) : null}
            {resultNode}
          </div>
        </div>
      </div>

      <Alert status="accent">
        <Alert.Indicator>
          <Info className="size-4" aria-hidden="true" />
        </Alert.Indicator>
        <Alert.Content>
          <Alert.Description className="text-[12.5px] leading-[1.45]">
            {t.settings.engine.cloudNote}
          </Alert.Description>
        </Alert.Content>
      </Alert>
    </div>
  );
}
