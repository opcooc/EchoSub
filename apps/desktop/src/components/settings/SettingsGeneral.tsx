import { Button, Kbd } from "@heroui/react";
import { RefreshCw, Sparkles } from "lucide-react";
import { useState } from "react";
import { SelectField, SwitchField } from "@/components/common/Controls";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo } from "@/lib/notify";
import { useSettingsStore } from "@/stores/settings";
import { useUiStore } from "@/stores/ui";
import { SettingRow, SettingsCard, RowDivider, SettingsSection } from "./SettingRow";

function Shortcut({ children }: { children: React.ReactNode }) {
  return <span className="inline-flex items-center gap-1">{children}</span>;
}

export function SettingsGeneral() {
  const { t, fmt } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const openOnboarding = useUiStore((s) => s.openOnboarding);
  const [checking, setChecking] = useState(false);
  const [updateResult, setUpdateResult] = useState<string | null>(null);

  const checkUpdates = async () => {
    setChecking(true);
    setUpdateResult(null);
    try {
      const info = await api.getAppInfo();
      await new Promise((resolve) => setTimeout(resolve, 800));
      const message = fmt(t.settings.general.upToDate, { version: info.version });
      setUpdateResult(message);
      notifyInfo(message);
    } catch (error) {
      notifyError(t.settings.general.checkUpdates, errorText(error));
    } finally {
      setChecking(false);
    }
  };

  return (
    <SettingsSection title={t.settings.general.title} description={t.settings.desc}>

      <SettingsCard title={t.settings.general.startupSection}>
        <SettingRow
          label={t.settings.general.launchOnStartup}
          description={t.settings.general.launchOnStartupDesc}
        >
          <SwitchField
            checked={settings.launchOnStartup}
            onChange={(checked) => update({ launchOnStartup: checked })}
            ariaLabel={t.settings.general.launchOnStartup}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.autoStart}
          description={t.settings.general.autoStartDesc}
        >
          <SwitchField
            checked={settings.autoStartSubtitles}
            onChange={(checked) => update({ autoStartSubtitles: checked })}
            ariaLabel={t.settings.general.autoStart}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.minimizeToTray}
          description={t.settings.general.minimizeToTrayDesc}
        >
          <SwitchField
            checked={settings.minimizeToTray}
            onChange={(checked) => update({ minimizeToTray: checked })}
            ariaLabel={t.settings.general.minimizeToTray}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.uiLang}
          description={t.settings.general.uiLangDesc}
          controlClassName="sm:w-48"
        >
          <SelectField
            hideLabel
            ariaLabel={t.settings.general.uiLang}
            value={settings.uiLang}
            onChange={(value) => update({ uiLang: value })}
            options={[
              { id: "zh", label: "简体中文" },
              { id: "en", label: "English" },
              { id: "ja", label: "日本語" },
            ]}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.checkUpdates}
          description={t.settings.general.checkUpdatesDesc}
        >
          <div className="flex flex-col items-end gap-1">
            <Button
              size="sm"
              variant="secondary"
              isPending={checking}
              onPress={() => void checkUpdates()}
            >
              {({ isPending }) => (
                <>
                  {!isPending ? <RefreshCw className="size-4" aria-hidden="true" /> : null}
                  {isPending ? t.settings.general.checking : t.settings.general.checkUpdatesButton}
                </>
              )}
            </Button>
            {updateResult ? (
              <span className="text-xs text-muted">{updateResult}</span>
            ) : null}
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.telemetry}
          description={t.settings.general.telemetryDesc}
        >
          <SwitchField
            checked={settings.telemetry}
            onChange={(checked) => update({ telemetry: checked })}
            ariaLabel={t.settings.general.telemetry}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.general.onboarding}
          description={t.settings.general.onboardingDesc}
        >
          <Button size="sm" variant="secondary" onPress={openOnboarding}>
            <Sparkles className="size-4" aria-hidden="true" />
            {t.settings.general.onboardingButton}
          </Button>
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.general.shortcutsTitle}>
        <SettingRow label={t.settings.general.shortcutPages}>
          <Shortcut>
            <Kbd>
              <Kbd.Abbr keyValue="ctrl" />
              <Kbd.Content>1 / 2 / 3</Kbd.Content>
            </Kbd>
          </Shortcut>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.general.shortcutSettings}>
          <Shortcut>
            <Kbd>
              <Kbd.Abbr keyValue="ctrl" />
              <Kbd.Content>,</Kbd.Content>
            </Kbd>
          </Shortcut>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.general.shortcutToggle}>
          <Shortcut>
            <Kbd>
              <Kbd.Abbr keyValue="ctrl" />
              <Kbd.Abbr keyValue="shift" />
              <Kbd.Content>T</Kbd.Content>
            </Kbd>
          </Shortcut>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.general.shortcutPause}>
          <Shortcut>
            <Kbd>
              <Kbd.Abbr keyValue="ctrl" />
              <Kbd.Abbr keyValue="shift" />
              <Kbd.Content>P</Kbd.Content>
            </Kbd>
          </Shortcut>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.general.shortcutOverlay}>
          <Shortcut>
            <Kbd>
              <Kbd.Abbr keyValue="ctrl" />
              <Kbd.Abbr keyValue="shift" />
              <Kbd.Content>L</Kbd.Content>
            </Kbd>
          </Shortcut>
        </SettingRow>
      </SettingsCard>
    </SettingsSection>
  );
}
