import { Button, Tooltip } from "@heroui/react";
import { ArrowRight, Globe, Languages, Monitor, MonitorOff } from "lucide-react";
import { SelectField } from "@/components/common/Controls";
import { languageLabel } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { api } from "@/lib/ipc";
import { notifyInfo } from "@/lib/notify";
import { useLanguages } from "@/lib/useLanguages";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import { StatusChip } from "./StatusChip";

export function Topbar() {
  const { t, fmt, uiLang } = useI18n();
  const page = useUiStore((s) => s.page);
  const overlayVisible = useUiStore((s) => s.overlayVisible);
  const toggleOverlay = useUiStore((s) => s.toggleOverlay);
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const languages = useLanguages();

  const pageTitle =
    page === "live" ? t.live.title : page === "history" ? t.history.title : t.settings.title;

  const sourceOptions = [
    { id: "auto", label: t.topbar.sourceAuto },
    ...languages.map((l) => ({ id: l.code, label: languageLabel(l.code, languages, uiLang) })),
  ];
  const targetOptions = languages.map((l) => ({
    id: l.code,
    label: languageLabel(l.code, languages, uiLang),
  }));

  const onTargetChange = (next: string) => {
    update({ targetLang: next });
    void api.setTargetLang(next).catch(() => {});
    const name = languageLabel(next, languages, uiLang);
    notifyInfo(fmt(t.topbar.langChangedTarget, { lang: name }));
  };

  const onSourceChange = (next: string) => {
    const value = next === "auto" ? null : next;
    update({ sourceLang: value });
    void api.setSourceLang(value).catch(() => {});
    if (value) {
      notifyInfo(fmt(t.topbar.langChangedSource, { lang: languageLabel(value, languages, uiLang) }));
    } else {
      notifyInfo(t.topbar.langChangedAuto);
    }
  };

  const onToggleOverlay = async () => {
    await toggleOverlay();
  };

  return (
    <header className="flex h-12 shrink-0 items-center justify-between gap-4 border-b border-separator bg-background px-6">
      <div className="flex min-w-0 items-center gap-2.5">
        <h1 className="truncate text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">{pageTitle}</h1>
        <StatusChip context="topbar" />
      </div>

      <div className="flex items-center gap-1.5">
        <div className="flex items-center gap-1.5">
          <Globe className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
          <SelectField
            hideLabel
            ariaLabel={t.topbar.sourceLang}
            value={settings.sourceLang ?? "auto"}
            onChange={onSourceChange}
            options={sourceOptions}
            className="w-[140px]"
            fullWidth={false}
            variant="secondary"
          />
          <ArrowRight className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
          <Languages className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
          <SelectField
            hideLabel
            ariaLabel={t.topbar.targetLang}
            value={settings.targetLang}
            onChange={onTargetChange}
            options={targetOptions}
            className="w-[132px]"
            fullWidth={false}
            variant="secondary"
          />
        </div>

        <Tooltip delay={150}>
          <Button
            isIconOnly
            aria-label={overlayVisible ? t.live.overlayHide : t.live.overlayShow}
            aria-pressed={overlayVisible}
            variant={overlayVisible ? "secondary" : "ghost"}
            onPress={() => void onToggleOverlay()}
          >
            {overlayVisible ? (
              <MonitorOff className="size-3.5" aria-hidden="true" />
            ) : (
              <Monitor className="size-3.5" aria-hidden="true" />
            )}
          </Button>
          <Tooltip.Content>
            <p className="text-xs">
              {overlayVisible ? t.live.overlayHide : t.live.overlayShow} · {t.topbar.overlayTitle}
            </p>
          </Tooltip.Content>
        </Tooltip>
      </div>
    </header>
  );
}
