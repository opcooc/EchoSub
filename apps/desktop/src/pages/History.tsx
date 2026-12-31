import {
  Alert,
  Button,
  Chip,
  Dropdown,
  Label,
  Separator,
  Spinner,
  Tooltip,
} from "@heroui/react";
import {
  ChevronDown,
  ChevronUp,
  Download,
  FileJson,
  FileText,
  History as HistoryIcon,
  Play,
  RotateCcw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { CheckboxField, SelectField, TextInputField } from "@/components/common/Controls";
import { ConfirmDialog } from "@/components/subtitle/ConfirmDialog";
import { SpeakerChip } from "@/components/subtitle/SubtitleLine";
import { formatDateTime, formatPercent, formatTime, languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useHistoryStore } from "@/stores/history";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import type { ExportFormat, SubtitleRecord } from "@/lib/types";

function dayKey(ts: number): string {
  const d = new Date(ts);
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

function toDateInput(ms: number | null): string {
  if (ms === null) return "";
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function dayLabel(ts: number, uiLang: string): string {
  try {
    return new Date(ts).toLocaleDateString(
      uiLang === "zh" ? "zh-CN" : uiLang === "ja" ? "ja-JP" : "en-US",
      { year: "numeric", month: "short", day: "numeric", weekday: "short" },
    );
  } catch {
    return new Date(ts).toLocaleDateString();
  }
}

export function HistoryPage() {
  const { t, fmt, uiLang, lang } = useI18n();
  const languages = useLanguages();
  const settings = useSettingsStore((s) => s.settings);

  const items = useHistoryStore((s) => s.items);
  const total = useHistoryStore((s) => s.total);
  const loading = useHistoryStore((s) => s.loading);
  const loadingMore = useHistoryStore((s) => s.loadingMore);
  const error = useHistoryStore((s) => s.error);
  const filters = useHistoryStore((s) => s.filters);

  const clearConfirmOpen = useUiStore((s) => s.clearHistoryConfirmOpen);
  const setClearConfirmOpen = useUiStore((s) => s.setClearHistoryConfirmOpen);

  const [searchInput, setSearchInput] = useState(filters.search);
  const [fromInput, setFromInput] = useState(() => toDateInput(filters.fromMs));
  const [toInput, setToInput] = useState(() => toDateInput(filters.toMs));
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [deletingId, setDeletingId] = useState<number | null>(null);
  const initialLoadedRef = useRef(false);

  useEffect(() => {
    if (initialLoadedRef.current) return;
    initialLoadedRef.current = true;
    void useHistoryStore.getState().load();
  }, []);

  // Debounced search (200ms).
  useEffect(() => {
    const handle = setTimeout(() => {
      const current = useHistoryStore.getState().filters.search;
      if (searchInput !== current) {
        void useHistoryStore.getState().setFilters({ search: searchInput });
      }
    }, 200);
    return () => clearTimeout(handle);
  }, [searchInput]);

  const hasFilters = filters.search.trim().length > 0 || filters.range !== "all" || filters.finalsOnly;

  const groups = useMemo(() => {
    const map = new Map<string, SubtitleRecord[]>();
    for (const record of items) {
      const key = dayKey(record.createdAt);
      const list = map.get(key);
      if (list) list.push(record);
      else map.set(key, [record]);
    }
    return Array.from(map.entries()).map(([key, records]) => ({ key, records }));
  }, [items]);

  const retry = () => {
    void useHistoryStore.getState().load();
  };

  const clearSearchAndFilters = () => {
    setSearchInput("");
    setFromInput("");
    setToInput("");
    void useHistoryStore
      .getState()
      .setFilters({ search: "", range: "all", fromMs: null, toMs: null, finalsOnly: false });
  };

  const handleExport = async (format: ExportFormat) => {
    if (total === 0 && items.length === 0) {
      notifyError(t.history.exportFailed, t.history.exportEmpty);
      return;
    }
    try {
      const path = await useHistoryStore
        .getState()
        .exportRecords(format, settings.exportDir || undefined);
      notifySuccess(fmt(t.history.exportedTo, { path }));
    } catch (err) {
      notifyError(t.history.exportFailed, errorText(err));
    }
  };

  const handleDelete = async (id: number) => {
    setDeletingId(id);
    try {
      await useHistoryStore.getState().remove(id);
      if (expandedId === id) setExpandedId(null);
      notifyInfo(t.history.deleteSuccess);
    } catch (err) {
      notifyError(t.history.deleteFailed, errorText(err));
    } finally {
      setDeletingId(null);
    }
  };

  const confirmClear = async () => {
    try {
      await useHistoryStore.getState().clear();
      setExpandedId(null);
      notifySuccess(t.history.clearSuccess);
    } catch (err) {
      notifyError(t.history.clearFailed, errorText(err));
    }
  };

  const rangeOptions = [
    { id: "today", label: t.history.rangeToday },
    { id: "7d", label: t.history.range7d },
    { id: "custom", label: t.history.rangeCustom },
    { id: "all", label: t.history.rangeAll },
  ];

  const applyCustomDate = (bound: "from" | "to", value: string) => {
    let ms: number | null = null;
    if (value) {
      const parsed = new Date(`${value}T00:00:00`);
      if (!Number.isNaN(parsed.getTime())) {
        if (bound === "to") parsed.setHours(23, 59, 59, 999);
        ms = parsed.getTime();
      }
    }
    if (bound === "from") setFromInput(value);
    else setToInput(value);
    const patch = bound === "from" ? { fromMs: ms } : { toMs: ms };
    if (filters.range !== "custom") {
      void useHistoryStore.getState().setFilters({ range: "custom", ...patch });
    } else {
      void useHistoryStore.getState().setFilters(patch);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 p-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="min-w-[220px] flex-1 text-[12.5px] leading-[1.35] text-muted">
          {t.history.desc}
        </p>
        <div className="flex items-center gap-2">
          <Dropdown>
            <Button variant="secondary" size="sm">
              <Download className="size-3.5" aria-hidden="true" />
              {t.history.export}
              <ChevronDown className="size-3.5" aria-hidden="true" />
            </Button>
            <Dropdown.Popover placement="bottom end">
              <Dropdown.Menu onAction={(key) => void handleExport(String(key) as ExportFormat)}>
                <Dropdown.Item id="txt" textValue={t.history.exportTxt}>
                  <FileText className="size-4 text-muted" aria-hidden="true" />
                  <Label>{t.history.exportTxt}</Label>
                </Dropdown.Item>
                <Dropdown.Item id="md" textValue={t.history.exportMd}>
                  <FileText className="size-4 text-muted" aria-hidden="true" />
                  <Label>{t.history.exportMd}</Label>
                </Dropdown.Item>
                <Dropdown.Item id="srt" textValue={t.history.exportSrt}>
                  <FileText className="size-4 text-muted" aria-hidden="true" />
                  <Label>{t.history.exportSrt}</Label>
                </Dropdown.Item>
                <Dropdown.Item id="json" textValue={t.history.exportJson}>
                  <FileJson className="size-4 text-muted" aria-hidden="true" />
                  <Label>{t.history.exportJson}</Label>
                </Dropdown.Item>
              </Dropdown.Menu>
            </Dropdown.Popover>
          </Dropdown>
          <Button
            variant="danger-soft"
            size="sm"
            isDisabled={items.length === 0 && !hasFilters && total === 0}
            onPress={() => setClearConfirmOpen(true)}
          >
            <Trash2 className="size-3.5" aria-hidden="true" />
            {t.history.clearAll}
          </Button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-separator bg-surface px-4 py-2.5">
        <TextInputField
          hideLabel
          ariaLabel={t.history.searchAria}
          placeholder={t.history.searchPlaceholder}
          value={searchInput}
          onChange={setSearchInput}
          className="min-w-[200px] flex-1 sm:max-w-sm"
          prefix={<Search className="size-3.5 text-muted" aria-hidden="true" />}
          suffix={
            searchInput ? (
              <Button
                isIconOnly
                size="sm"
                variant="ghost"
                aria-label={t.common.clearSearch}
                onPress={() => {
                  setSearchInput("");
                  void useHistoryStore.getState().setFilters({ search: "" });
                }}
              >
                <X className="size-3.5" aria-hidden="true" />
              </Button>
            ) : undefined
          }
        />
        <SelectField
          hideLabel
          ariaLabel={t.history.rangeLabel}
          value={filters.range}
          onChange={(value) => {
            if (value !== "custom") {
              setFromInput("");
              setToInput("");
              void useHistoryStore
                .getState()
                .setFilters({ range: value as "today" | "7d" | "all", fromMs: null, toMs: null });
            } else {
              void useHistoryStore.getState().setFilters({ range: "custom" });
            }
          }}
          options={rangeOptions}
          className="w-[136px]"
          fullWidth={false}
        />
        {filters.range === "custom" ? (
          <div className="flex flex-wrap items-center gap-2">
            <TextInputField
              hideLabel
              ariaLabel={t.history.fromDate}
              type="date"
              value={fromInput}
              onChange={(value) => applyCustomDate("from", value)}
              className="w-[148px]"
              fullWidth={false}
            />
            <span className="text-xs text-muted" aria-hidden="true">
              –
            </span>
            <TextInputField
              hideLabel
              ariaLabel={t.history.toDate}
              type="date"
              value={toInput}
              onChange={(value) => applyCustomDate("to", value)}
              className="w-[148px]"
              fullWidth={false}
            />
          </div>
        ) : null}
        <CheckboxField
          checked={filters.finalsOnly}
          onChange={(checked) => void useHistoryStore.getState().setFilters({ finalsOnly: checked })}
        >
          <span className="text-[12.5px] font-normal">{t.history.finalsOnly}</span>
        </CheckboxField>
        <span className="ml-auto text-xs text-muted tabular-nums">
          {fmt(t.history.recordsCount, { n: total })}
        </span>
      </div>

      {error ? (
        <Alert status="danger" className="border border-separator">
          <Alert.Indicator />
          <Alert.Content>
            <Alert.Title>{t.history.loadErrorTitle}</Alert.Title>
            <Alert.Description>{error}</Alert.Description>
          </Alert.Content>
          <Button size="sm" variant="secondary" onPress={retry}>
            <RotateCcw className="size-3.5" aria-hidden="true" />
            {t.history.retry}
          </Button>
        </Alert>
      ) : null}

      <div className="min-h-0 flex-1 overflow-y-auto pr-1">
        {loading && items.length === 0 ? (
          <div
            className="flex h-full min-h-[280px] flex-col items-center justify-center gap-2.5"
            aria-busy="true"
            aria-label={t.history.loading}
          >
            <Spinner size="md" />
            <p className="text-[12.5px] leading-[1.35] text-muted">{t.history.loading}</p>
          </div>
        ) : !loading && !error && total === 0 ? (
          <div className="flex h-full min-h-[280px] flex-col items-center justify-center gap-4 px-4 text-center">
            {hasFilters ? (
              <>
                <Search className="size-6 text-muted" aria-hidden="true" />
                <div className="flex max-w-sm flex-col gap-2">
                  <h2 className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
                    {t.history.noResultsTitle}
                  </h2>
                  <p className="text-[12.5px] leading-[1.35] text-muted">{t.history.noResultsBody}</p>
                </div>
                <Button variant="secondary" onPress={clearSearchAndFilters}>
                  {t.history.clearSearch}
                </Button>
              </>
            ) : (
              <>
                <HistoryIcon className="size-6 text-muted" aria-hidden="true" />
                <div className="flex max-w-sm flex-col gap-2">
                  <h2 className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
                    {t.history.emptyTitle}
                  </h2>
                  <p className="text-[12.5px] leading-[1.35] text-muted">{t.history.emptyBody}</p>
                </div>
                <Button
                  variant="primary"
                  onPress={() => {
                    useUiStore.getState().navigate("live");
                  }}
                >
                  <Play className="size-4" aria-hidden="true" />
                  {t.live.start}
                </Button>
              </>
            )}
          </div>
        ) : (
          <div className="flex flex-col gap-4 pb-2">
            {groups.map((group) => {
              const label = dayLabel(group.records[0]?.createdAt ?? Date.now(), uiLang);
              return (
                <section key={group.key} aria-label={label}>
                  <h3 className="sticky top-0 z-10 -mx-1 bg-background px-1 py-1.5 text-[11px] font-semibold tracking-[0.05em] text-muted uppercase">
                    {label}
                  </h3>
                  <ul className="divide-y divide-separator overflow-hidden rounded-xl border border-separator bg-surface">
                    {group.records.map((record) => {
                      const expanded = expandedId === record.id;
                      return (
                        <li
                          key={record.id}
                          className="flex flex-col gap-2 px-3.5 py-2.5 transition-colors hover:bg-default/60"
                        >
                          <div className="flex items-start justify-between gap-3">
                            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="font-mono text-[11px] leading-5 text-muted tabular-nums">
                                  {formatTime(record.createdAt)}
                                </span>
                                <Separator orientation="vertical" className="h-3" />
                                <SpeakerChip speaker={record.speaker} size="sm" />
                                {record.lang ? (
                                  <Chip size="sm" variant="secondary">
                                    <Chip.Label>{record.lang.split("-")[0]?.toUpperCase()}</Chip.Label>
                                  </Chip>
                                ) : null}
                                {!record.isFinal ? (
                                  <Chip size="sm" color="warning" variant="soft">
                                    <Chip.Label>{t.history.partialTag}</Chip.Label>
                                  </Chip>
                                ) : null}
                              </div>
                              <p className="text-[12.5px] leading-[1.45] break-words text-muted">
                                {record.sourceText}
                              </p>
                              <p className="text-[14px] leading-[1.45] break-words text-foreground">
                                {record.translatedText}
                              </p>
                            </div>
                            <div className="flex shrink-0 items-center gap-0.5">
                              <Tooltip delay={150}>
                                <Button
                                  isIconOnly
                                  size="sm"
                                  variant="ghost"
                                  className="text-muted data-[hovered=true]:text-foreground"
                                  aria-label={expanded ? t.history.collapseAria : t.history.expandAria}
                                  aria-expanded={expanded}
                                  onPress={() => setExpandedId(expanded ? null : record.id)}
                                >
                                  {expanded ? (
                                    <ChevronUp className="size-4" aria-hidden="true" />
                                  ) : (
                                    <ChevronDown className="size-4" aria-hidden="true" />
                                  )}
                                </Button>
                                <Tooltip.Content>
                                  <p className="text-xs">
                                    {expanded ? t.history.collapseAria : t.history.expandAria}
                                  </p>
                                </Tooltip.Content>
                              </Tooltip>
                              <Tooltip delay={150}>
                                <Button
                                  isIconOnly
                                  size="sm"
                                  variant="ghost"
                                  className="group text-muted"
                                  aria-label={t.history.deleteAria}
                                  isDisabled={deletingId === record.id}
                                  onPress={() => void handleDelete(record.id)}
                                >
                                  <Trash2
                                    className="size-4 transition-colors group-hover:text-danger group-data-[hovered=true]:text-danger"
                                    aria-hidden="true"
                                  />
                                </Button>
                                <Tooltip.Content>
                                  <p className="text-xs">{t.history.deleteTooltip}</p>
                                </Tooltip.Content>
                              </Tooltip>
                            </div>
                          </div>

                          {expanded ? (
                            <dl className="flex flex-wrap gap-x-5 gap-y-1.5 border-t border-separator pt-2.5 text-xs text-muted">
                              <div className="flex items-center gap-1.5">
                                <dt>{t.history.detailLcp}</dt>
                                <dd className="font-medium text-foreground tabular-nums">
                                  {formatPercent(record.lcp ?? null, 0)}
                                </dd>
                              </div>
                              <div className="flex items-center gap-1.5">
                                <dt>{t.history.detailLatency}</dt>
                                <dd className="font-medium text-foreground tabular-nums">
                                  {record.latencyMs !== null ? `${record.latencyMs} ms` : "—"}
                                </dd>
                              </div>
                              <div className="flex items-center gap-1.5">
                                <dt>{t.history.detailLang}</dt>
                                <dd className="font-medium text-foreground">
                                  {record.lang ? languageLabel(record.lang, languages, uiLang) : "—"}
                                </dd>
                              </div>
                              <div className="flex items-center gap-1.5">
                                <dt>{t.history.detailSpeaker}</dt>
                                <dd className="font-medium text-foreground">
                                  {record.speaker === "their" ? t.speaker.their : t.speaker.mine}
                                </dd>
                              </div>
                              <div className="flex items-center gap-1.5">
                                <dt>{t.history.detailTime}</dt>
                                <dd className="font-medium text-foreground tabular-nums">
                                  {formatDateTime(record.createdAt)}
                                </dd>
                              </div>
                            </dl>
                          ) : null}
                        </li>
                      );
                    })}
                  </ul>
                </section>
              );
            })}

            <div className="flex flex-col items-center gap-2 py-2">
              {items.length < total ? (
                <Button
                  variant="secondary"
                  size="sm"
                  isPending={loadingMore}
                  onPress={() => void useHistoryStore.getState().loadMore()}
                >
                  {t.history.loadMore}
                </Button>
              ) : null}
              <span className="text-xs text-muted tabular-nums">
                {fmt(t.history.recordsCount, { n: total })}
              </span>
            </div>
          </div>
        )}
      </div>

      <ConfirmDialog
        isOpen={clearConfirmOpen}
        onOpenChange={setClearConfirmOpen}
        title={t.history.clearConfirmTitle}
        description={t.history.clearConfirmBody}
        confirmLabel={t.history.clearConfirmOk}
        cancelLabel={t.history.clearConfirmCancel}
        tone="danger"
        icon={<Trash2 className="size-4" aria-hidden="true" />}
        onConfirm={confirmClear}
      />
      <span className="sr-only">{lang}</span>
    </div>
  );
}
