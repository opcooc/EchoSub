import { Button, Card, Chip, Separator, Typography } from 'heroui-native';
import { useCallback, useEffect, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { Uniwind } from 'uniwind';

import { useI18n, type MessageKey } from '../../src/lib/i18n';
import {
  mobileIpc,
  type AppSettings,
  type DiagnosticsReport,
  type ModelInfo,
} from '../../src/lib/ipc';

const TARGET_LANG_CHOICES: { code: string; key: MessageKey }[] = [
  { code: 'zh', key: 'settings.lang.zh' },
  { code: 'en', key: 'settings.lang.en' },
  { code: 'ja', key: 'settings.lang.ja' },
  { code: 'ko', key: 'settings.lang.ko' },
  { code: 'fr', key: 'settings.lang.fr' },
  { code: 'de', key: 'settings.lang.de' },
  { code: 'es', key: 'settings.lang.es' },
];

const SOURCE_LANG_CHOICES: { code: string | null; key: MessageKey }[] = [
  { code: null, key: 'settings.sourceLang.auto' },
  { code: 'en', key: 'settings.lang.en' },
  { code: 'zh', key: 'settings.lang.zh' },
  { code: 'ja', key: 'settings.lang.ja' },
  { code: 'ko', key: 'settings.lang.ko' },
];

const THEME_CHOICES: { value: AppSettings['theme']; key: MessageKey }[] = [
  { value: 'system', key: 'settings.theme.system' },
  { value: 'light', key: 'settings.theme.light' },
  { value: 'dark', key: 'settings.theme.dark' },
];

const PERMISSION_KEYS: MessageKey[] = [
  'settings.perm.record_audio',
  'settings.perm.foreground_service',
  'settings.perm.post_notifications',
  'settings.perm.system_alert_window',
];

/**
 * 设置 (Settings) — language, theme, model info, permissions and diagnostics.
 * Values persist through `save_settings` (AppSettings in docs/ipc-contract.md).
 */
export default function SettingsScreen() {
  const { t } = useI18n();
  const insets = useSafeAreaInsets();
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [diagnostics, setDiagnostics] = useState<DiagnosticsReport | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let alive = true;
    (async () => {
      const [loadedSettings, loadedModels, loadedDiagnostics] = await Promise.all([
        mobileIpc.getSettings(),
        mobileIpc.listModels(),
        mobileIpc.getDiagnostics(),
      ]);
      if (!alive) return;
      setSettings(loadedSettings);
      setModels(loadedModels);
      setDiagnostics(loadedDiagnostics);
      Uniwind.setTheme(loadedSettings.theme);
    })().catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  const updateSettings = useCallback((patch: Partial<AppSettings>) => {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
  }, []);

  const handleSelectTheme = useCallback(
    (theme: AppSettings['theme']) => {
      Uniwind.setTheme(theme);
      updateSettings({ theme });
    },
    [updateSettings],
  );

  const handleActivateModel = useCallback(
    async (id: string) => {
      await mobileIpc.activateModel(id);
      const nextModels = await mobileIpc.listModels();
      setModels(nextModels);
      updateSettings({ localModelId: id });
    },
    [updateSettings],
  );

  const handleSave = useCallback(async () => {
    if (!settings) return;
    await mobileIpc.saveSettings(settings);
    setSaved(true);
    setTimeout(() => setSaved(false), 1600);
  }, [settings]);

  if (!settings) {
    return (
      <View className="flex-1 items-center justify-center bg-background">
        <Typography color="muted">{t('common.loading')}</Typography>
      </View>
    );
  }

  const activeModel = models.find((m) => m.isActive) ?? null;

  return (
    <ScrollView
      className="flex-1 bg-background"
      contentContainerClassName="gap-4 px-4 pb-10 pt-3"
      style={{ paddingTop: insets.top }}
      showsVerticalScrollIndicator={false}
    >
      <View className="flex-row items-center justify-between">
        <Typography.Heading type="h3">{t('settings.title')}</Typography.Heading>
        {saved ? (
          <Chip size="sm" variant="soft" color="success">
            <Chip.Label>{t('settings.saved')}</Chip.Label>
          </Chip>
        ) : null}
      </View>

      {/* 翻译引擎 */}
      <Card>
        <View className="gap-3">
          <Typography weight="semibold">{t('settings.engine')}</Typography>
          <View className="flex-row flex-wrap gap-2">
            {(['local', 'cloud'] as const).map((engineType) => (
              <Button
                key={engineType}
                size="sm"
                variant={settings.engineType === engineType ? 'primary' : 'outline'}
                onPress={() => updateSettings({ engineType })}
              >
                <Button.Label>
                  {engineType === 'local'
                    ? t('settings.engine.local')
                    : t('settings.engine.cloud')}
                </Button.Label>
              </Button>
            ))}
          </View>

          {settings.engineType === 'cloud' ? (
            <Typography type="body-xs" color="muted">
              {t('settings.engine.cloudNote')}
            </Typography>
          ) : (
            <View className="gap-2">
              <Typography type="body-xs" color="muted">
                {t('settings.engine.activeModel')}
                {activeModel ? `：${activeModel.name}` : ''}
              </Typography>
              {models.map((model) => (
                <View
                  key={model.id}
                  className="flex-row flex-wrap items-center justify-between gap-2"
                >
                  <View className="flex-1 gap-1">
                    <View className="flex-row flex-wrap items-center gap-2">
                      <Typography type="body-sm" weight="medium">
                        {model.name}
                      </Typography>
                      <Chip
                        size="sm"
                        variant="soft"
                        color={model.state === 'downloaded' ? 'success' : 'default'}
                      >
                        <Chip.Label>{modelStateText(model.state, t)}</Chip.Label>
                      </Chip>
                      {model.isActive ? (
                        <Chip size="sm" variant="soft" color="accent">
                          <Chip.Label>{t('settings.model.active')}</Chip.Label>
                        </Chip>
                      ) : null}
                    </View>
                    <Typography type="body-xs" color="muted">
                      {`${formatBytes(model.sizeBytes)}${
                        model.quantization ? ` · ${model.quantization}` : ''
                      }${model.description ? ` · ${model.description}` : ''}`}
                    </Typography>
                  </View>
                  {model.kind === 'mt' && !model.isActive ? (
                    <Button size="sm" variant="secondary" onPress={() => handleActivateModel(model.id)}>
                      <Button.Label>{t('settings.model.setActive')}</Button.Label>
                    </Button>
                  ) : null}
                </View>
              ))}
              <Typography type="body-xs" color="muted">
                {t('settings.engine.asr')}
              </Typography>
            </View>
          )}
        </View>
      </Card>

      {/* 语言 */}
      <Card>
        <View className="gap-3">
          <Typography weight="semibold">{t('settings.language')}</Typography>

          <View className="gap-2">
            <Typography type="body-sm" color="muted">
              {t('settings.targetLang')}
            </Typography>
            <View className="flex-row flex-wrap gap-2">
              {TARGET_LANG_CHOICES.map((choice) => (
                <Button
                  key={choice.code}
                  size="sm"
                  variant={settings.targetLang === choice.code ? 'primary' : 'outline'}
                  onPress={() => updateSettings({ targetLang: choice.code })}
                >
                  <Button.Label>{t(choice.key)}</Button.Label>
                </Button>
              ))}
            </View>
          </View>

          <Separator />

          <View className="gap-2">
            <Typography type="body-sm" color="muted">
              {t('settings.sourceLang')}
            </Typography>
            <View className="flex-row flex-wrap gap-2">
              {SOURCE_LANG_CHOICES.map((choice) => {
                const selected = settings.sourceLang === choice.code;
                return (
                  <Button
                    key={choice.code ?? 'auto'}
                    size="sm"
                    variant={selected ? 'primary' : 'outline'}
                    onPress={() => updateSettings({ sourceLang: choice.code })}
                  >
                    <Button.Label>{t(choice.key)}</Button.Label>
                  </Button>
                );
              })}
            </View>
          </View>
        </View>
      </Card>

      {/* 外观主题 */}
      <Card>
        <View className="gap-3">
          <Typography weight="semibold">{t('settings.theme')}</Typography>
          <View className="flex-row flex-wrap gap-2">
            {THEME_CHOICES.map((choice) => (
              <Button
                key={choice.value}
                size="sm"
                variant={settings.theme === choice.value ? 'primary' : 'outline'}
                onPress={() => handleSelectTheme(choice.value)}
              >
                <Button.Label>{t(choice.key)}</Button.Label>
              </Button>
            ))}
          </View>
        </View>
      </Card>

      {/* 权限与诊断 */}
      <Card>
        <View className="gap-3">
          <Typography weight="semibold">{t('settings.permissions')}</Typography>
          {PERMISSION_KEYS.map((key) => (
            <View key={key} className="flex-row items-center justify-between gap-2">
              <Typography type="body-sm" className="flex-1">
                {t(key)}
              </Typography>
              <Chip size="sm" variant="soft" color="warning">
                <Chip.Label>{t('settings.perm.pending')}</Chip.Label>
              </Chip>
            </View>
          ))}

          <Separator />

          {diagnostics?.items.map((item) => (
            <View key={item.id} className="gap-1">
              <View className="flex-row items-center gap-2">
                <Chip size="sm" variant="soft" color={statusColor(item.status)}>
                  <Chip.Label>{item.status.toUpperCase()}</Chip.Label>
                </Chip>
                <Typography type="body-sm" weight="medium" className="flex-1">
                  {item.label}
                </Typography>
              </View>
              <Typography type="body-xs" color="muted">
                {item.detail}
              </Typography>
            </View>
          ))}
        </View>
      </Card>

      {/* 关于 */}
      <Card>
        <View className="gap-2">
          <Typography weight="semibold">{t('settings.about')}</Typography>
          <Typography type="body-sm" color="muted">
            {t('settings.about.desc')}
          </Typography>
          <Typography type="body-xs" color="muted">
            {t('settings.about.version')}
          </Typography>
        </View>
      </Card>

      <Button size="lg" variant="primary" onPress={handleSave}>
        <Button.Label>{t('settings.save')}</Button.Label>
      </Button>
    </ScrollView>
  );
}

function statusColor(status: string): 'success' | 'warning' | 'danger' | 'default' {
  switch (status) {
    case 'ok':
      return 'success';
    case 'warn':
      return 'warning';
    case 'fail':
      return 'danger';
    default:
      return 'default';
  }
}

function modelStateText(state: string, translate: (key: MessageKey) => string): string {
  switch (state) {
    case 'downloaded':
      return translate('settings.model.state.downloaded');
    case 'downloading':
      return translate('settings.model.state.downloading');
    case 'verifying':
      return translate('settings.model.state.verifying');
    case 'paused':
      return translate('settings.model.state.paused');
    case 'error':
      return translate('settings.model.state.error');
    default:
      return translate('settings.model.state.not_downloaded');
  }
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  return `${Math.round(bytes / 1024)} KiB`;
}
