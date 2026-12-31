import {
  Alert,
  Button,
  Card,
  Checkbox,
  Chip,
  Dropdown,
  Label,
  Modal,
  ProgressBar,
  Separator,
  Spinner,
  Table,
  Tabs,
  Tooltip,
} from "@heroui/react";
import type { Selection } from "@heroui/react";
import {
  CheckCircle2,
  CircleDashed,
  Cloud,
  Download,
  Ellipsis,
  HardDrive,
  Info,
  Pause,
  PauseCircle,
  Play,
  RefreshCw,
  Search,
  Trash2,
  TriangleAlert,
  Upload,
  X,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { TextInputField } from "@/components/common/Controls";
import { formatBytes, formatSpeed } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess } from "@/lib/notify";
import { useModelsStore } from "@/stores/models";
import { useProvidersStore } from "@/stores/providers";
import { useUiStore } from "@/stores/ui";
import type { ModelInfo, ProviderConfig } from "@/lib/types";
import { ConfirmDialog } from "./ConfirmDialog";

type LibraryTab = "local" | "cloud";
type RowAction = "activate" | "download" | "pause" | "resume" | "delete";

const GIB = 1024 * 1024 * 1024;

/**
 * Stronger unselected edge for table selection checkboxes (same contrast fix as Controls):
 * HeroUI's 1px `--field-border` reads too faint at 16px on the table surface.
 */
const TABLE_CHECKBOX_CONTROL_CLASS =
  "size-4 shrink-0 [.checkbox:not([data-selected=true]):not([data-indeterminate=true])_&]:border-muted";

function SelectionCheckbox({ ariaLabel }: { ariaLabel: string }) {
  return (
    <Checkbox aria-label={ariaLabel} slot="selection" variant="secondary">
      <Checkbox.Content>
        <Checkbox.Control className={TABLE_CHECKBOX_CONTROL_CLASS}>
          <Checkbox.Indicator />
        </Checkbox.Control>
      </Checkbox.Content>
    </Checkbox>
  );
}

function remainingTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0s";
  if (seconds < 60) return `${Math.ceil(seconds)}s`;
  const m = Math.floor(seconds / 60);
  const s = Math.round(seconds % 60);
  if (m < 60) return `${m}m ${s}s`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

export function ModelLibraryDialog() {
  const { t, fmt } = useI18n();
  const open = useUiStore((s) => s.modelLibraryOpen);
  const close = useUiStore((s) => s.closeModelLibrary);
  const openSettings = useUiStore((s) => s.openSettings);
  const setSettingsTab = useUiStore((s) => s.setSettingsTab);

  const models = useModelsStore((s) => s.models);
  const loading = useModelsStore((s) => s.loading);
  const refreshing = useModelsStore((s) => s.refreshing);
  const selectedIds = useModelsStore((s) => s.selectedIds);

  const providers = useProvidersStore((s) => s.providers);
  const providersLoading = useProvidersStore((s) => s.loading);
  const providerStatuses = useProvidersStore((s) => s.statuses);

  const [tab, setTab] = useState<LibraryTab>("local");
  const [search, setSearch] = useState("");
  const [deferredSearch, setDeferredSearch] = useState("");
  const [importPath, setImportPath] = useState("");
  const [dragging, setDragging] = useState(false);
  const [importing, setImporting] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ModelInfo | null>(null);
  const [batchDeleteOpen, setBatchDeleteOpen] = useState(false);
  const [providerTesting, setProviderTesting] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    void useModelsStore.getState().load();
    void useProvidersStore.getState().load();
    setImportPath("");
    setDragging(false);
  }, [open]);

  // Debounced search (150ms).
  useEffect(() => {
    const handle = setTimeout(() => setDeferredSearch(search), 150);
    return () => clearTimeout(handle);
  }, [search]);

  const filteredModels = useMemo(() => {
    const needle = deferredSearch.trim().toLowerCase();
    if (!needle) return models;
    return models.filter((m) =>
      [m.name, m.quantization ?? "", m.description ?? "", m.kind, m.id]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  }, [models, deferredSearch]);

  const filteredProviders = useMemo(() => {
    const needle = deferredSearch.trim().toLowerCase();
    if (!needle) return providers;
    return providers.filter((p) =>
      [p.name, p.baseUrl, p.model ?? "", p.id].join(" ").toLowerCase().includes(needle),
    );
  }, [providers, deferredSearch]);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);
  const visibleIds = useMemo(() => filteredModels.map((m) => m.id), [filteredModels]);

  const handleSelectionChange = (keys: Selection) => {
    if (keys === "all") {
      useModelsStore.getState().setSelectedIds([...selectedIds, ...visibleIds]);
    } else {
      useModelsStore.getState().setSelectedIds(Array.from(keys).map((k) => String(k)));
    }
  };

  const refresh = async () => {
    try {
      if (tab === "local") {
        await useModelsStore.getState().refreshCatalog();
      } else {
        await useProvidersStore.getState().load();
      }
      notifyInfo(t.models.refreshed);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const kindLabel = (kind: string) => {
    if (kind === "mt") return t.models.kindMt;
    if (kind === "asr") return t.models.kindAsr;
    if (kind === "langpack") return t.models.kindLangpack;
    if (kind === "langid") return t.models.kindLangid;
    if (kind === "runtime") return t.models.kindRuntime;
    if (kind === "font") return t.models.kindFont;
    return kind;
  };

  const importModelPath = useCallback(
    async (rawPath: string) => {
      const path = rawPath.trim();
      if (!path) return;
      setImporting(true);
      try {
        const model = await useModelsStore.getState().importModel(path);
        setImportPath("");
        notifySuccess(fmt(t.models.imported, { name: model.name }));
      } catch (error) {
        notifyError(fmt(t.toasts.modelImportFailed, { message: errorText(error) }));
      } finally {
        setImporting(false);
      }
    },
    [fmt, t],
  );

  const doRowAction = async (action: RowAction, model: ModelInfo) => {
    const store = useModelsStore.getState();
    try {
      if (action === "delete") {
        setDeleteTarget(model);
        return;
      }
      if (action === "activate") {
        await store.activate(model.id);
        notifySuccess(fmt(t.toasts.modelActivated, { name: model.name }));
      } else if (action === "download") {
        await store.download(model.kind, model.id);
        notifyInfo(fmt(t.toasts.downloadStarted, { name: model.name }));
      } else if (action === "pause") {
        await store.pause(model.id);
      } else if (action === "resume") {
        await store.resume(model.kind, model.id);
        notifyInfo(fmt(t.toasts.downloadStarted, { name: model.name }));
      }
    } catch (error) {
      if (action === "activate") {
        notifyError(fmt(t.toasts.modelActivateFailed, { message: errorText(error) }));
      } else {
        notifyError(errorText(error));
      }
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget) return;
    const name = deleteTarget.name;
    try {
      await useModelsStore.getState().remove(deleteTarget.id);
      notifyInfo(fmt(t.models.deleted, { name }));
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const confirmBatchDelete = async () => {
    const ids = [...selectedIds];
    let removed = 0;
    for (const id of ids) {
      try {
        await useModelsStore.getState().remove(id);
        removed += 1;
      } catch {
        // Best effort; continue with the rest.
      }
    }
    useModelsStore.getState().clearSelection();
    if (removed > 0) notifyInfo(fmt(t.models.batchDeleted, { n: removed }));
  };

  const cleanupUnused = async () => {
    try {
      const count = await useModelsStore.getState().cleanupUnused();
      if (count > 0) notifyInfo(t.models.cleanupDone);
      else notifyInfo(t.models.cleanupNothing);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const pauseAll = async () => {
    try {
      await useModelsStore.getState().pauseAll();
      notifyInfo(t.models.pausedAll);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const usedBytes = useMemo(
    () =>
      models.reduce((sum, m) => {
        if (m.state === "downloaded") return sum + m.sizeBytes;
        if (m.state === "downloading" || m.state === "paused" || m.state === "verifying") {
          return sum + m.sizeBytes * (m.progress || 0);
        }
        return sum;
      }, 0),
    [models],
  );
  const capacityBytes = 64 * GIB;
  const freeBytes = Math.max(0, capacityBytes - usedBytes);
  const usedPct = Math.min(100, Math.round((usedBytes / capacityBytes) * 100));

  const testProvider = async (provider: ProviderConfig) => {
    setProviderTesting(provider.id);
    try {
      const result = await useProvidersStore.getState().test(provider.id);
      if (result.ok) {
        notifySuccess(fmt(t.toasts.testSuccess, { rtt: result.rttMs ?? 0 }));
      } else {
        notifyError(fmt(t.toasts.testFailed, { message: result.message ?? t.common.unknownError }));
      }
    } finally {
      setProviderTesting(null);
    }
  };

  const activateProvider = async (provider: ProviderConfig) => {
    try {
      await useProvidersStore.getState().save({ ...provider, isActive: true });
      notifySuccess(t.models.cloudSaved);
    } catch (error) {
      notifyError(errorText(error));
    }
  };

  const goConfigureProvider = () => {
    close();
    setSettingsTab("engine");
    openSettings("engine");
  };

  const stateCell = (model: ModelInfo) => {
    if (model.state === "downloaded") {
      return (
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip color="success" variant="soft" size="sm">
            <CheckCircle2 className="size-3" aria-hidden="true" />
            <Chip.Label>{t.models.stateDownloaded}</Chip.Label>
          </Chip>
          {model.isActive ? (
            <Chip color="accent" variant="soft" size="sm">
              <Chip.Label>{t.models.stateActive}</Chip.Label>
            </Chip>
          ) : null}
        </div>
      );
    }
    if (model.state === "downloading" || model.state === "verifying") {
      const pct = Math.round((model.progress || 0) * 100);
      const remainingSec =
        model.state === "downloading" && model.speed && model.speed > 0
          ? ((1 - model.progress) * model.sizeBytes) / model.speed
          : NaN;
      return (
        <div className="flex w-40 flex-col gap-1">
          <div className="flex items-center gap-2">
            <ProgressBar
              aria-label={model.name}
              value={pct}
              size="sm"
              color={model.state === "verifying" ? "warning" : "accent"}
              className="flex-1"
            >
              <ProgressBar.Track>
                <ProgressBar.Fill />
              </ProgressBar.Track>
            </ProgressBar>
            <span className="w-9 text-right text-xs text-muted tabular-nums">{pct}%</span>
          </div>
          <span className="text-[11px] leading-tight text-muted tabular-nums">
            {model.state === "verifying"
              ? t.models.stateVerifying
              : model.speed
                ? fmt(t.models.speed, {
                    speed: formatSpeed(model.speed),
                    time: Number.isFinite(remainingSec)
                      ? remainingTime(remainingSec)
                      : t.models.remainingUnknown,
                  })
                : t.models.stateDownloading}
          </span>
        </div>
      );
    }
    if (model.state === "paused") {
      return (
        <Chip color="warning" variant="soft" size="sm">
          <PauseCircle className="size-3" aria-hidden="true" />
          <Chip.Label className="tabular-nums">
            {t.models.statePaused} {Math.round((model.progress || 0) * 100)}%
          </Chip.Label>
        </Chip>
      );
    }
    if (model.state === "error") {
      return (
        <Chip color="danger" variant="soft" size="sm">
          <TriangleAlert className="size-3" aria-hidden="true" />
          <Chip.Label>{t.models.stateError}</Chip.Label>
        </Chip>
      );
    }
    return (
      <Chip color="default" variant="soft" size="sm">
        <CircleDashed className="size-3" aria-hidden="true" />
        <Chip.Label>{t.models.stateNotDownloaded}</Chip.Label>
      </Chip>
    );
  };

  return (
    <>
      <Modal.Backdrop
        isOpen={open}
        onOpenChange={(next) => {
          if (!next) close();
        }}
      >
        <Modal.Container size="lg">
          <Modal.Dialog className="sm:max-w-[920px]">
            <Modal.CloseTrigger aria-label={t.common.close} />
            <Modal.Header>
              <Modal.Icon className="size-8 rounded-md bg-default text-foreground">
                <HardDrive className="size-4" aria-hidden="true" />
              </Modal.Icon>
              <Modal.Heading className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
                {t.models.title}
              </Modal.Heading>
            </Modal.Header>
            <Modal.Body className="flex flex-col gap-3">
              <p className="text-[12.5px] leading-[1.45] text-muted">{t.models.desc}</p>

              <div className="flex flex-wrap items-center gap-2">
                <TextInputField
                  hideLabel
                  ariaLabel={t.models.searchAria}
                  placeholder={t.models.searchPlaceholder}
                  value={search}
                  onChange={setSearch}
                  className="min-w-[200px] flex-1"
                  prefix={<Search className="size-4 text-muted" aria-hidden="true" />}
                  suffix={
                    search ? (
                      <Button
                        isIconOnly
                        size="sm"
                        variant="ghost"
                        aria-label={t.common.clearSearch}
                        onPress={() => setSearch("")}
                      >
                        <X className="size-3.5" aria-hidden="true" />
                      </Button>
                    ) : undefined
                  }
                />
                <Button
                  size="sm"
                  variant="secondary"
                  isPending={refreshing || providersLoading}
                  onPress={() => void refresh()}
                >
                  {({ isPending }) => (
                    <>
                      {!isPending ? <RefreshCw className="size-4" aria-hidden="true" /> : null}
                      {isPending ? t.models.refreshing : t.models.refreshCatalog}
                    </>
                  )}
                </Button>
              </div>

              <Tabs
                selectedKey={tab}
                onSelectionChange={(key) => {
                  setTab(String(key) as LibraryTab);
                  if (String(key) === "cloud" && providers.length === 0) {
                    void useProvidersStore.getState().load();
                  }
                }}
                className="w-full"
              >
                <Tabs.ListContainer>
                  <Tabs.List aria-label={t.models.title}>
                    <Tabs.Tab id="local">
                      <HardDrive className="size-4" aria-hidden="true" />
                      {t.models.tabLocal}
                      <Tabs.Indicator />
                    </Tabs.Tab>
                    <Tabs.Tab id="cloud">
                      <Cloud className="size-4" aria-hidden="true" />
                      {t.models.tabCloud}
                      <Tabs.Indicator />
                    </Tabs.Tab>
                  </Tabs.List>
                </Tabs.ListContainer>

                <Tabs.Panel id="local" className="mt-0 flex flex-col gap-3 p-0 pt-3">
                  {selectedIds.length > 0 ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-separator bg-surface-secondary px-3 py-2">
                      <span className="text-xs text-muted">
                        {fmt(t.models.selected, { n: selectedIds.length })}
                      </span>
                      <div className="flex items-center gap-2">
                        <Button
                          size="sm"
                          variant="ghost"
                          onPress={() => useModelsStore.getState().clearSelection()}
                        >
                          {t.common.cancel}
                        </Button>
                        <Button
                          size="sm"
                          variant="danger-soft"
                          onPress={() => setBatchDeleteOpen(true)}
                        >
                          <Trash2 className="size-3.5" aria-hidden="true" />
                          {t.models.batchDelete}
                        </Button>
                      </div>
                    </div>
                  ) : null}

                  {loading && models.length === 0 ? (
                    <div className="flex items-center justify-center gap-2 py-10 text-[13px] leading-[1.4] text-muted">
                      <Spinner size="sm" />
                      {t.common.loading}
                    </div>
                  ) : (
                    <Table>
                      <Table.ScrollContainer>
                        <Table.Content
                          aria-label={t.models.title}
                          className="min-w-[680px]"
                          selectionMode="multiple"
                          selectedKeys={selectedSet as unknown as Selection}
                          onSelectionChange={handleSelectionChange}
                        >
                          <Table.Header>
                            <Table.Column className="w-10 pe-0">
                              <Checkbox
                                aria-label={t.models.selected}
                                slot="selection"
                                isIndeterminate={
                                  visibleIds.some((id) => selectedSet.has(id)) &&
                                  !visibleIds.every((id) => selectedSet.has(id))
                                }
                              >
                                <Checkbox.Content>
                                  <Checkbox.Control className={TABLE_CHECKBOX_CONTROL_CLASS}>
                                    <Checkbox.Indicator />
                                  </Checkbox.Control>
                                </Checkbox.Content>
                              </Checkbox>
                            </Table.Column>
                            <Table.Column isRowHeader>{t.models.colName}</Table.Column>
                            <Table.Column className="text-right">{t.models.colSize}</Table.Column>
                            <Table.Column>{t.models.colState}</Table.Column>
                            <Table.Column>{t.models.colActions}</Table.Column>
                          </Table.Header>
                          <Table.Body
                            renderEmptyState={() => (
                              <div className="flex flex-col items-center gap-2 py-8 text-center text-[13px] leading-[1.4] text-muted">
                                <CircleDashed className="size-5" aria-hidden="true" />
                                {filteredModels.length === 0 && search
                                  ? t.models.noResults
                                  : t.models.emptyCatalog}
                              </div>
                            )}
                          >
                            {filteredModels.map((model) => {
                              const active = model.isActive;
                              const menuActions: Array<{ id: RowAction; label: string; danger?: boolean }> = [];
                              if (model.state === "downloaded") {
                                if (!active && (model.kind === "mt" || model.kind === "asr")) {
                                  menuActions.push({ id: "activate", label: t.models.setActive });
                                }
                                menuActions.push({ id: "delete", label: t.models.delete, danger: true });
                              } else if (model.state === "downloading" || model.state === "verifying") {
                                menuActions.push({ id: "pause", label: t.models.pause });
                              } else if (model.state === "paused") {
                                menuActions.push({ id: "resume", label: t.models.resume });
                                menuActions.push({ id: "delete", label: t.models.delete, danger: true });
                              } else {
                                menuActions.push({ id: "download", label: t.models.download });
                                menuActions.push({ id: "delete", label: t.models.delete, danger: true });
                              }

                              let inlineAction: React.ReactNode = null;
                              if (model.state === "downloading" || model.state === "verifying") {
                                inlineAction = (
                                  <Button
                                    size="sm"
                                    variant="secondary"
                                    onPress={() => void doRowAction("pause", model)}
                                  >
                                    <Pause className="size-3.5" aria-hidden="true" />
                                    {t.models.pause}
                                  </Button>
                                );
                              } else if (model.state === "paused") {
                                inlineAction = (
                                  <Button
                                    size="sm"
                                    variant="secondary"
                                    onPress={() => void doRowAction("resume", model)}
                                  >
                                    <Play className="size-3.5" aria-hidden="true" />
                                    {t.models.resume}
                                  </Button>
                                );
                              } else if (model.state === "not_downloaded" || model.state === "error") {
                                inlineAction = (
                                  <Button
                                    size="sm"
                                    variant="secondary"
                                    onPress={() => void doRowAction("download", model)}
                                  >
                                    <Download className="size-3.5" aria-hidden="true" />
                                    {t.models.download}
                                  </Button>
                                );
                              } else if (
                                model.state === "downloaded" &&
                                !active &&
                                (model.kind === "mt" || model.kind === "asr")
                              ) {
                                inlineAction = (
                                  <Button
                                    size="sm"
                                    variant="secondary"
                                    onPress={() => void doRowAction("activate", model)}
                                  >
                                    <CheckCircle2 className="size-3.5" aria-hidden="true" />
                                    {t.models.setActive}
                                  </Button>
                                );
                              }

                              return (
                                <Table.Row key={model.id} id={model.id}>
                                  <Table.Cell className="pe-0">
                                    <SelectionCheckbox ariaLabel={model.name} />
                                  </Table.Cell>
                                  <Table.Cell>
                                    <div className="flex min-w-0 flex-col gap-1">
                                      <span className="text-[13px] leading-[1.4] font-medium break-words text-foreground">
                                        {model.name}
                                      </span>
                                      <div className="flex flex-wrap items-center gap-1.5">
                                        <Chip size="sm" variant="tertiary">
                                          <Chip.Label>{kindLabel(model.kind)}</Chip.Label>
                                        </Chip>
                                        {model.quantization ? (
                                          <Chip size="sm" variant="tertiary">
                                            <Chip.Label>{model.quantization}</Chip.Label>
                                          </Chip>
                                        ) : null}
                                      </div>
                                      {model.description ? (
                                        <span className="line-clamp-2 break-words text-[12px] leading-[1.4] text-muted">
                                          {model.description}
                                        </span>
                                      ) : null}
                                    </div>
                                  </Table.Cell>
                                  <Table.Cell className="text-right text-[13px] tabular-nums whitespace-nowrap">
                                    {formatBytes(model.sizeBytes)}
                                  </Table.Cell>
                                  <Table.Cell>{stateCell(model)}</Table.Cell>
                                  <Table.Cell>
                                    <div className="flex items-center gap-1">
                                      {inlineAction}
                                      <Dropdown>
                                        <Button
                                          isIconOnly
                                          size="sm"
                                          variant="ghost"
                                          aria-label={t.models.actionsAria}
                                        >
                                          <Ellipsis className="size-4" aria-hidden="true" />
                                        </Button>
                                        <Dropdown.Popover>
                                          <Dropdown.Menu
                                            onAction={(key) =>
                                              void doRowAction(String(key) as RowAction, model)
                                            }
                                          >
                                            {menuActions.map((item) => (
                                              <Dropdown.Item
                                                key={item.id}
                                                id={item.id}
                                                textValue={item.label}
                                                variant={item.danger ? "danger" : "default"}
                                              >
                                                <Label>{item.label}</Label>
                                              </Dropdown.Item>
                                            ))}
                                          </Dropdown.Menu>
                                        </Dropdown.Popover>
                                      </Dropdown>
                                    </div>
                                  </Table.Cell>
                                </Table.Row>
                              );
                            })}
                          </Table.Body>
                        </Table.Content>
                      </Table.ScrollContainer>
                    </Table>
                  )}

                  <Card
                    variant="transparent"
                    className={[
                      "rounded-xl border border-dashed bg-surface-secondary p-3 shadow-none",
                      dragging ? "border-accent" : "border-border",
                    ].join(" ")}
                    onDragOver={(event) => {
                      event.preventDefault();
                      setDragging(true);
                    }}
                    onDragLeave={() => setDragging(false)}
                    onDrop={(event) => {
                      event.preventDefault();
                      setDragging(false);
                      const file = event.dataTransfer.files?.[0] as (File & { path?: string }) | undefined;
                      if (file) void importModelPath(file.path ?? file.name);
                    }}
                  >
                    <Card.Content className="flex flex-col gap-2 py-0">
                      <div className="flex items-center gap-2 text-xs leading-[1.4] text-muted">
                        <Upload className="size-3.5 shrink-0" aria-hidden="true" />
                        {t.models.dropHint}
                      </div>
                      <div className="flex flex-wrap items-center gap-2">
                        <TextInputField
                          hideLabel
                          ariaLabel={t.models.importPathAria}
                          placeholder={t.models.importPathPlaceholder}
                          value={importPath}
                          onChange={setImportPath}
                          className="min-w-[200px] flex-1"
                        />
                        <input
                          ref={fileInputRef}
                          type="file"
                          accept=".gguf"
                          className="hidden"
                          tabIndex={-1}
                          aria-hidden="true"
                          onChange={(e) => {
                            const file = e.target.files?.[0] as (File & { path?: string }) | undefined;
                            if (file) void importModelPath(file.path ?? file.name);
                            e.target.value = "";
                          }}
                        />
                        <Button
                          size="sm"
                          variant="primary"
                          isDisabled={!importPath.trim()}
                          isPending={importing}
                          onPress={() => void importModelPath(importPath)}
                        >
                          {t.models.importCta}
                        </Button>
                        <Button
                          size="sm"
                          variant="secondary"
                          onPress={() => fileInputRef.current?.click()}
                        >
                          <Upload className="size-4" aria-hidden="true" />
                          {t.models.importFile}
                        </Button>
                      </div>
                    </Card.Content>
                  </Card>
                </Tabs.Panel>

                <Tabs.Panel id="cloud" className="mt-0 flex flex-col gap-3 p-0 pt-3">
                  <Alert status="accent">
                    <Alert.Indicator>
                      <Info className="size-4" aria-hidden="true" />
                    </Alert.Indicator>
                    <Alert.Content>
                      <Alert.Description className="text-[12.5px] leading-[1.45]">
                        {t.models.cloudHint}
                      </Alert.Description>
                    </Alert.Content>
                    <Button size="sm" variant="secondary" onPress={goConfigureProvider}>
                      {t.settings.nav.engine}
                    </Button>
                  </Alert>

                  {providersLoading && providers.length === 0 ? (
                    <div className="flex items-center justify-center gap-2 py-10 text-[13px] leading-[1.4] text-muted">
                      <Spinner size="sm" />
                      {t.common.loading}
                    </div>
                  ) : filteredProviders.length === 0 ? (
                    <div className="flex flex-col items-center gap-2 py-8 text-[13px] leading-[1.4] text-muted">
                      <CircleDashed className="size-5" aria-hidden="true" />
                      {t.models.noResults}
                    </div>
                  ) : (
                    <ul className="flex flex-col gap-2">
                      {filteredProviders.map((provider) => {
                        const status = providerStatuses[provider.id];
                        const testing = providerTesting === provider.id || status?.state === "testing";
                        return (
                          <li
                            key={provider.id}
                            className="flex flex-col gap-2 rounded-xl border border-separator bg-surface px-4 py-3"
                          >
                            <div className="flex flex-wrap items-start justify-between gap-2">
                              <div className="flex min-w-0 flex-col gap-1">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="text-[13px] leading-[1.4] font-medium text-foreground">
                                    {provider.name}
                                  </span>
                                  {provider.isActive ? (
                                    <Chip color="accent" variant="soft" size="sm">
                                      <Chip.Label>{t.models.activeBadge}</Chip.Label>
                                    </Chip>
                                  ) : null}
                                  <Chip
                                    color={provider.hasKey ? "success" : "warning"}
                                    variant="soft"
                                    size="sm"
                                  >
                                    {provider.hasKey ? (
                                      <CheckCircle2 className="size-3" aria-hidden="true" />
                                    ) : (
                                      <XCircle className="size-3" aria-hidden="true" />
                                    )}
                                    <Chip.Label>
                                      {provider.hasKey ? t.models.keyReady : t.models.keyMissing}
                                    </Chip.Label>
                                  </Chip>
                                </div>
                                <span className="font-mono text-[11.5px] leading-[1.4] break-all text-muted">
                                  {provider.baseUrl || "—"}
                                </span>
                                <span className="text-xs leading-[1.4] text-muted">
                                  {t.settings.engine.cloudModel}: {provider.model ?? "—"}
                                </span>
                              </div>
                              <div className="flex flex-wrap items-center gap-2">
                                <Button
                                  size="sm"
                                  variant="secondary"
                                  isPending={testing}
                                  onPress={() => void testProvider(provider)}
                                >
                                  {testing ? t.models.cloudTestTesting : t.models.cloudTest}
                                </Button>
                                <Button
                                  size="sm"
                                  variant={provider.isActive ? "ghost" : "primary"}
                                  isDisabled={provider.isActive}
                                  onPress={() => void activateProvider(provider)}
                                >
                                  {provider.isActive ? t.models.stateActive : t.models.setActive}
                                </Button>
                              </div>
                            </div>
                            {status && status.state !== "testing" ? (
                              <span className="text-xs leading-[1.4] text-muted">
                                {status.state === "ok"
                                  ? fmt(t.models.cloudTestOk, { rtt: status.rttMs ?? 0 })
                                  : fmt(t.models.cloudTestFail, {
                                      message: status.message ?? t.common.unknownError,
                                    })}
                              </span>
                            ) : null}
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </Tabs.Panel>
              </Tabs>

              <Separator />

              <div className="flex flex-col gap-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-[13px] leading-[1.4] font-medium text-foreground">
                    <HardDrive className="size-4 text-muted" aria-hidden="true" />
                    {t.models.diskUsageLabel}
                    <span className="text-xs font-normal text-muted tabular-nums">
                      ({fmt(t.models.diskUsage, {
                        used: formatBytes(usedBytes),
                        free: formatBytes(freeBytes),
                      })})
                    </span>
                  </div>
                  <div className="flex items-center gap-2">
                    <Button size="sm" variant="secondary" onPress={() => void cleanupUnused()}>
                      <Trash2 className="size-3.5" aria-hidden="true" />
                      {t.models.cleanupUnused}
                    </Button>
                    <Button size="sm" variant="secondary" onPress={() => void pauseAll()}>
                      <Pause className="size-3.5" aria-hidden="true" />
                      {t.models.pauseAll}
                    </Button>
                  </div>
                </div>
                <ProgressBar
                  aria-label={t.models.diskUsageLabel}
                  value={usedPct}
                  color={usedPct > 85 ? "warning" : "accent"}
                  className="w-full"
                >
                  <ProgressBar.Track>
                    <ProgressBar.Fill />
                  </ProgressBar.Track>
                </ProgressBar>
              </div>
            </Modal.Body>
            <Modal.Footer>
              <Button slot="close" variant="secondary">
                {t.common.close}
              </Button>
            </Modal.Footer>
          </Modal.Dialog>
        </Modal.Container>
      </Modal.Backdrop>

      <ConfirmDialog
        isOpen={Boolean(deleteTarget)}
        onOpenChange={(next) => {
          if (!next) setDeleteTarget(null);
        }}
        title={t.models.deleteConfirmTitle}
        description={
          deleteTarget
            ? fmt(t.models.deleteConfirmBody, { name: deleteTarget.name })
            : ""
        }
        confirmLabel={t.models.deleteConfirmOk}
        cancelLabel={t.common.cancel}
        tone="danger"
        icon={<Trash2 className="size-5" aria-hidden="true" />}
        onConfirm={confirmDelete}
      />

      <ConfirmDialog
        isOpen={batchDeleteOpen}
        onOpenChange={setBatchDeleteOpen}
        title={t.models.confirmBatchDeleteTitle}
        description={fmt(t.models.confirmBatchDeleteBody, { n: selectedIds.length })}
        confirmLabel={t.models.batchDelete}
        cancelLabel={t.common.cancel}
        tone="danger"
        icon={<Trash2 className="size-5" aria-hidden="true" />}
        onConfirm={confirmBatchDelete}
      />
    </>
  );
}
