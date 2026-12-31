import { Tabs } from "@heroui/react";
import { Captions, Cpu, Info, Palette, Settings as SettingsIcon } from "lucide-react";
import { useEffect, useRef } from "react";
import { SettingsAbout } from "@/components/settings/SettingsAbout";
import { SettingsAppearance } from "@/components/settings/SettingsAppearance";
import { SettingsEngine } from "@/components/settings/SettingsEngine";
import { SettingsGeneral } from "@/components/settings/SettingsGeneral";
import { SettingsSubtitle } from "@/components/settings/SettingsSubtitle";
import { useI18n } from "@/lib/i18n";
import { notifyError, notifySuccess } from "@/lib/notify";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore, type SettingsTab } from "@/stores/ui";

const TABS: Array<{ id: SettingsTab; icon: typeof SettingsIcon; labelKey: "general" | "engine" | "subtitle" | "appearance" | "about" }> = [
  { id: "general", icon: SettingsIcon, labelKey: "general" },
  { id: "engine", icon: Cpu, labelKey: "engine" },
  { id: "subtitle", icon: Captions, labelKey: "subtitle" },
  { id: "appearance", icon: Palette, labelKey: "appearance" },
  { id: "about", icon: Info, labelKey: "about" },
];

export function SettingsPage() {
  const { t } = useI18n();
  const tab = useUiStore((s) => s.settingsTab);
  const setTab = useUiStore((s) => s.setSettingsTab);
  const lastSavedAt = useSettingsStore((s) => s.lastSavedAt);
  const saveError = useSettingsStore((s) => s.saveError);

  const lastToastedRef = useRef<number>(0);
  const lastToastAtRef = useRef<number>(0);
  const lastErrorRef = useRef<string | null>(null);

  useEffect(() => {
    if (!lastSavedAt || lastSavedAt === lastToastedRef.current) return;
    lastToastedRef.current = lastSavedAt;
    const now = Date.now();
    if (now - lastToastAtRef.current >= 700) {
      lastToastAtRef.current = now;
      notifySuccess(t.toasts.settingsSaved);
    }
  }, [lastSavedAt, t]);

  useEffect(() => {
    if (!saveError || saveError === lastErrorRef.current) return;
    lastErrorRef.current = saveError;
    notifyError(t.toasts.settingsSaveFailed, saveError);
  }, [saveError, t]);

  return (
    <Tabs
      orientation="vertical"
      variant="secondary"
      selectedKey={tab}
      onSelectionChange={(key) => setTab(String(key) as SettingsTab)}
      className="flex h-full min-h-0 w-full min-w-0 gap-6 p-6"
    >
      <Tabs.ListContainer className="w-40 shrink-0 border-s-0">
        <Tabs.List aria-label={t.settings.title} className="w-40 gap-0.5 p-0">
          {TABS.map((item) => {
            const Icon = item.icon;
            return (
              <Tabs.Tab
                key={item.id}
                id={item.id}
                className="h-8 justify-start gap-2 px-2.5 text-[13px] leading-5 font-medium"
              >
                <Icon className="size-4 shrink-0" aria-hidden="true" />
                {t.settings.nav[item.labelKey]}
                <Tabs.Indicator />
              </Tabs.Tab>
            );
          })}
        </Tabs.List>
      </Tabs.ListContainer>

      <Tabs.Panel id="general" className="ms-0 min-h-0 min-w-0 flex-1 overflow-y-auto p-0 pr-2">
        <SettingsGeneral />
      </Tabs.Panel>
      <Tabs.Panel id="engine" className="ms-0 min-h-0 min-w-0 flex-1 overflow-y-auto p-0 pr-2">
        <SettingsEngine />
      </Tabs.Panel>
      <Tabs.Panel id="subtitle" className="ms-0 min-h-0 min-w-0 flex-1 overflow-y-auto p-0 pr-2">
        <SettingsSubtitle />
      </Tabs.Panel>
      <Tabs.Panel id="appearance" className="ms-0 min-h-0 min-w-0 flex-1 overflow-y-auto p-0 pr-2">
        <SettingsAppearance />
      </Tabs.Panel>
      <Tabs.Panel id="about" className="ms-0 min-h-0 min-w-0 flex-1 overflow-y-auto p-0 pr-2">
        <SettingsAbout />
      </Tabs.Panel>
    </Tabs>
  );
}
