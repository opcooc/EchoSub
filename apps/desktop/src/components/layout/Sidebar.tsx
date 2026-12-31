import { Button, Separator } from "@heroui/react";
import { AudioLines, History, Settings as SettingsIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { useI18n } from "@/lib/i18n";
import { api } from "@/lib/ipc";
import type { AppInfo } from "@/lib/types";
import { useUiStore, type Page } from "@/stores/ui";
import { EngineFooterChip } from "./StatusChip";

const NAV_ITEMS: Array<{ page: Page; icon: typeof AudioLines; labelKey: "live" | "history" | "settings" }> = [
  { page: "live", icon: AudioLines, labelKey: "live" },
  { page: "history", icon: History, labelKey: "history" },
  { page: "settings", icon: SettingsIcon, labelKey: "settings" },
];

export function Sidebar() {
  const { t } = useI18n();
  const page = useUiStore((s) => s.page);
  const navigate = useUiStore((s) => s.navigate);
  const [info, setInfo] = useState<AppInfo | null>(null);

  useEffect(() => {
    let alive = true;
    api
      .getAppInfo()
      .then((value) => {
        if (alive) setInfo(value);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  return (
    <aside className="flex h-full w-[240px] shrink-0 flex-col border-r border-separator bg-surface-secondary">
      <div className="flex h-12 shrink-0 items-center px-3">
        <Button
          fullWidth
          size="sm"
          variant="ghost"
          className="h-8 justify-start gap-2 px-2 text-[13px] font-semibold tracking-[-0.01em]"
          onPress={() => navigate("live")}
          aria-label={t.common.appName}
        >
          <span aria-hidden="true" className="text-base leading-none text-accent">
            ◈
          </span>
          <span>EchoSub</span>
        </Button>
      </div>

      <nav aria-label={t.nav.work} className="flex flex-col gap-0.5 px-2">
        <p className="px-2.5 pt-3 pb-1.5 text-[11px] font-semibold tracking-[0.05em] text-muted uppercase">
          {t.nav.work}
        </p>
        {NAV_ITEMS.map((item) => {
          const active = page === item.page;
          const Icon = item.icon;
          return (
            <Button
              key={item.page}
              fullWidth
              size="sm"
              variant={active ? "secondary" : "ghost"}
              className="relative h-8 justify-start gap-2 px-2.5 text-[13px]"
              aria-current={active ? "page" : undefined}
              onPress={() => navigate(item.page)}
            >
              {active ? (
                <span
                  aria-hidden="true"
                  className="absolute top-1/2 left-0 h-4 w-[3px] -translate-y-1/2 rounded-full bg-accent"
                />
              ) : null}
              <Icon className={active ? "size-4 text-accent" : "size-4 text-muted"} aria-hidden="true" />
              <span className={active ? "font-medium" : undefined}>{t.nav[item.labelKey]}</span>
            </Button>
          );
        })}
      </nav>

      <div className="flex-1" />

      <div className="px-2 pb-3">
        <Separator className="mb-2" />
        <div className="flex flex-col gap-1.5 px-1">
          <EngineFooterChip />
          <p className="px-1 text-[11px] leading-normal text-muted tabular-nums">
            {t.common.appName} {info ? `v${info.version}` : "v0.1.0"}
          </p>
        </div>
      </div>
    </aside>
  );
}
