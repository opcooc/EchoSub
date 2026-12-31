import { Accordion, Alert, Button, Chip, Spinner } from "@heroui/react";
import {
  CheckCircle2,
  ChevronDown,
  CircleDashed,
  Download,
  ExternalLink,
  Info,
  RefreshCw,
  Sparkles,
  TriangleAlert,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { downloadTextFile } from "@/lib/download";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifySuccess } from "@/lib/notify";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { AppInfo, DiagnosticsReport } from "@/lib/types";
import { RowDivider, SettingRow, SettingsCard, SettingsSection } from "./SettingRow";

function statusMeta(status: string): {
  color: "success" | "warning" | "danger" | "default";
  icon: React.ReactNode;
  key: "diagnosticsOk" | "diagnosticsWarn" | "diagnosticsFail" | "diagnosticsInfo";
} {
  if (status === "ok") {
    return {
      color: "success",
      icon: <CheckCircle2 className="size-4 text-success" aria-hidden="true" />,
      key: "diagnosticsOk",
    };
  }
  if (status === "warn") {
    return {
      color: "warning",
      icon: <TriangleAlert className="size-4 text-warning" aria-hidden="true" />,
      key: "diagnosticsWarn",
    };
  }
  if (status === "fail") {
    return {
      color: "danger",
      icon: <XCircle className="size-4 text-danger" aria-hidden="true" />,
      key: "diagnosticsFail",
    };
  }
  if (status === "info") {
    return {
      color: "default",
      icon: <Info className="size-4 text-muted" aria-hidden="true" />,
      key: "diagnosticsInfo",
    };
  }
  return {
    color: "default",
    icon: <CircleDashed className="size-4 text-muted" aria-hidden="true" />,
    key: "diagnosticsInfo",
  };
}

export function SettingsAbout() {
  const { t, fmt } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const metrics = useEngineStore((s) => s.metrics);
  const openOnboarding = useUiStore((s) => s.openOnboarding);

  const [info, setInfo] = useState<AppInfo | null>(null);
  const [report, setReport] = useState<DiagnosticsReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadDiagnostics = useCallback(async (isRefresh = false) => {
    if (isRefresh) setRefreshing(true);
    else setLoading(true);
    setError(null);
    try {
      const [appInfo, diagnostics] = await Promise.all([
        api.getAppInfo(),
        api.getDiagnostics(),
      ]);
      setInfo(appInfo);
      setReport(diagnostics);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void loadDiagnostics();
  }, [loadDiagnostics]);

  const exportDiagnostics = async () => {
    setExporting(true);
    try {
      const [appInfo, diagnostics] = await Promise.all([
        api.getAppInfo(),
        api.getDiagnostics(),
      ]);
      const stamp = new Date().toISOString().replace(/[:T]/g, "-").slice(0, 19);
      const filename = `echosub-diagnostics-${stamp}.json`;
      const payload = {
        generatedAt: Date.now(),
        appInfo,
        diagnostics,
        metrics,
        settings: { ...settings, telemetry: settings.telemetry },
      };
      downloadTextFile(filename, JSON.stringify(payload, null, 2), "application/json");
      await new Promise((resolve) => setTimeout(resolve, 350));
      notifySuccess(fmt(t.settings.about.diagnosticsExported, { path: filename }));
    } catch (err) {
      notifyError(errorText(err));
    } finally {
      setExporting(false);
    }
  };

  const licenses: Array<{ id: string; title: string; body: string }> = [
    {
      id: "llama.cpp",
      title: `${t.settings.about.licenseLlamaName} — MIT`,
      body: t.settings.about.licenseLlamaDesc,
    },
    {
      id: "tinyasr",
      title: `${t.settings.about.licenseTinyasrName} — Apache-2.0`,
      body: t.settings.about.licenseTinyasrDesc,
    },
    {
      id: "hy-mt3",
      title: `${t.settings.about.licenseHymtName} — Apache-2.0`,
      body: t.settings.about.licenseHymtDesc,
    },
    {
      id: "models",
      title: t.settings.about.licenseModelsName,
      body: t.settings.about.licenseModelsDesc,
    },
    {
      id: "ui",
      title: t.settings.about.licenseUiName,
      body: t.settings.about.licenseUiDesc,
    },
  ];

  return (
    <SettingsSection title={t.settings.about.title} description={t.settings.about.desc}>

      <SettingsCard
        title={t.settings.about.versionTitle}
        footer={
          <Button size="sm" variant="secondary" onPress={openOnboarding}>
            <Sparkles className="size-4" aria-hidden="true" />
            {t.settings.about.reopenOnboarding}
          </Button>
        }
      >
        <SettingRow label={t.settings.about.version}>
          <span className="font-mono text-sm tabular-nums">
            {info ? `v${info.version}` : t.common.loading}
          </span>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.about.build}>
          <span className="font-mono text-sm tabular-nums">
            {info ? info.build : t.common.loading}
          </span>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.about.identifier}>
          <span className="font-mono text-sm">{info ? info.identifier : t.common.loading}</span>
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.about.licensesTitle} description={t.settings.about.licensesDesc}>
        <div className="py-2">
          <Accordion className="w-full" allowsMultipleExpanded>
            {licenses.map((item) => (
              <Accordion.Item key={item.id} id={item.id}>
                <Accordion.Heading>
                  <Accordion.Trigger className="px-0 py-3 text-[13px] leading-[1.4] font-medium">
                    {item.title}
                    <Accordion.Indicator>
                      <ChevronDown />
                    </Accordion.Indicator>
                  </Accordion.Trigger>
                </Accordion.Heading>
                <Accordion.Panel>
                  <Accordion.Body className="px-0 pt-0 pb-3 text-[12.5px] leading-[1.5] text-muted">
                    {item.body}
                  </Accordion.Body>
                </Accordion.Panel>
              </Accordion.Item>
            ))}
          </Accordion>
        </div>
      </SettingsCard>

      <SettingsCard title={t.settings.about.modelSourcesTitle} description={t.settings.about.modelSourcesDesc}>
        <SettingRow label={t.settings.about.sourceHfLabel}>
          <span className="inline-flex items-center gap-1.5 font-mono text-xs text-muted">
            {t.settings.about.sourceHfValue}
            <ExternalLink className="size-3.5" aria-hidden="true" />
          </span>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.about.sourceMirrorLabel}>
          <span className="inline-flex items-center gap-1.5 font-mono text-xs text-muted">
            {t.settings.about.sourceMirrorValue}
            <ExternalLink className="size-3.5" aria-hidden="true" />
          </span>
        </SettingRow>
        <RowDivider />
        <p className="py-3 text-xs leading-relaxed text-muted">{t.settings.about.sourceNote}</p>
      </SettingsCard>

      <SettingsCard
        title={t.settings.about.diagnosticsTitle}
        description={t.settings.about.diagnosticsDesc}
        footer={
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              isPending={refreshing}
              onPress={() => void loadDiagnostics(true)}
            >
              {({ isPending }) => (
                <>
                  {!isPending ? <RefreshCw className="size-4" aria-hidden="true" /> : null}
                  {t.settings.about.diagnosticsRefresh}
                </>
              )}
            </Button>
            <Button size="sm" variant="primary" isPending={exporting} onPress={() => void exportDiagnostics()}>
              {({ isPending }) => (
                <>
                  {!isPending ? <Download className="size-4" aria-hidden="true" /> : null}
                  {isPending ? t.settings.about.diagnosticsExporting : t.settings.about.diagnosticsExport}
                </>
              )}
            </Button>
            {report ? (
              <span className="text-xs text-muted tabular-nums">
                {fmt(t.settings.about.diagnosticsGenerated, {
                  time: formatDateTime(report.generatedAt),
                })}
              </span>
            ) : null}
          </div>
        }
      >
        {loading ? (
          <div className="flex items-center justify-center gap-2 py-8 text-[13px] leading-[1.4] text-muted">
            <Spinner size="sm" />
            {t.common.loading}
          </div>
        ) : error ? (
          <div className="py-3">
            <Alert status="danger">
              <Alert.Indicator />
              <Alert.Content>
                <Alert.Title>{t.common.error}</Alert.Title>
                <Alert.Description>{error}</Alert.Description>
              </Alert.Content>
              <Button size="sm" variant="secondary" onPress={() => void loadDiagnostics()}>
                {t.common.retry}
              </Button>
            </Alert>
          </div>
        ) : (
          <ul className="flex flex-col divide-y divide-separator">
            {report?.items.map((item) => {
              const meta = statusMeta(item.status);
              return (
                <li key={item.id} className="flex items-start justify-between gap-4 py-3">
                  <div className="flex min-w-0 items-start gap-2.5">
                    <span className="mt-0.5 shrink-0">{meta.icon}</span>
                    <div className="flex min-w-0 flex-col gap-0.5">
                      <span className="text-[13px] leading-5 font-medium text-foreground">
                        {item.label}
                      </span>
                      <span className="text-xs leading-[1.4] text-muted">{item.detail}</span>
                    </div>
                  </div>
                  <Chip color={meta.color} variant="soft" size="sm" className="shrink-0">
                    <Chip.Label>{t.settings.about[meta.key]}</Chip.Label>
                  </Chip>
                </li>
              );
            })}
          </ul>
        )}
      </SettingsCard>
    </SettingsSection>
  );
}
