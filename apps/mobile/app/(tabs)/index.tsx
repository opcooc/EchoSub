import { Button, Card, Chip, Switch, Typography } from 'heroui-native';
import { useCallback, useEffect, useState } from 'react';
import { FlatList, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { OverlayBar } from '../../src/components/OverlayBar';
import { useI18n } from '../../src/lib/i18n';
import { DEFAULT_CAPTURE_CONFIG, mobileIpc, type Subtitle } from '../../src/lib/ipc';

const MAX_SUBTITLES = 40;

/**
 * 实时字幕 (Live) — bottom-tab home on mobile (docs/design-ui.md §8).
 * Shows the subtitle list (partial revisions + finals), the mic ("我说") switch,
 * start/stop, and the in-app preview of the single-line overlay bar.
 */
export default function LiveScreen() {
  const { t } = useI18n();
  const insets = useSafeAreaInsets();
  const [running, setRunning] = useState(false);
  const [micEnabled, setMicEnabled] = useState(true);
  const [overlayVisible, setOverlayVisible] = useState(false);
  const [subtitles, setSubtitles] = useState<Subtitle[]>([]);

  const upsertSubtitle = useCallback((incoming: Subtitle) => {
    setSubtitles((prev) => {
      const idx = prev.findIndex((s) => s.utteranceId === incoming.utteranceId);
      let next: Subtitle[];
      if (idx >= 0) {
        next = prev.slice();
        next[idx] = incoming;
      } else {
        next = [incoming, ...prev];
      }
      return next.slice(0, MAX_SUBTITLES);
    });
  }, []);

  const [startError, setStartError] = useState<string | null>(null);

  useEffect(() => {
    if (!running) return undefined;
    let disposed = false;
    const unsubscribe = mobileIpc.subscribeSubtitles(upsertSubtitle);
    mobileIpc
      .startCapture({
        ...DEFAULT_CAPTURE_CONFIG,
        outputEnabled: true,
        micEnabled,
      })
      .catch((err: unknown) => {
        if (disposed) return;
        setRunning(false);
        setStartError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      disposed = true;
      unsubscribe();
      void mobileIpc.stopCapture();
    };
  }, [running, micEnabled, upsertSubtitle]);

  const handleToggleRunning = useCallback(() => {
    if (running) {
      setRunning(false);
    } else {
      setStartError(null);
      setSubtitles([]);
      setRunning(true);
    }
  }, [running]);

  const renderItem = useCallback(
    ({ item }: { item: Subtitle }) => <SubtitleCard subtitle={item} />,
    [],
  );

  const latest = subtitles[0] ?? null;

  return (
    <View className="flex-1 bg-background" style={{ paddingTop: insets.top }}>
      <View className="gap-3 px-4 pb-3 pt-2">
        <View className="flex-row items-center justify-between">
          <Typography.Heading type="h3">{t('live.title')}</Typography.Heading>
          <View className="flex-row items-center gap-2">
            <Chip size="sm" variant="soft" color={running ? 'success' : 'default'}>
              <Chip.Label>{running ? t('live.status.running') : t('live.status.idle')}</Chip.Label>
            </Chip>
          </View>
        </View>

        <Card>
          <View className="gap-3">
            <View className="flex-row items-center justify-between gap-3">
              <View className="flex-1 gap-1">
                <Typography weight="medium">{t('live.mic')}</Typography>
                <Typography type="body-xs" color="muted">
                  {t('live.micHint')}
                </Typography>
              </View>
              <Switch isSelected={micEnabled} onSelectedChange={setMicEnabled} />
            </View>

            <View className="flex-row items-center justify-between gap-3">
              <View className="flex-1 gap-1">
                <Typography weight="medium">{t('live.overlay')}</Typography>
                <Typography type="body-xs" color="muted">
                  {t('live.overlayHint')}
                </Typography>
              </View>
              <Switch isSelected={overlayVisible} onSelectedChange={setOverlayVisible} />
            </View>

            <Button
              variant={running ? 'danger-soft' : 'primary'}
              size="lg"
              onPress={handleToggleRunning}
            >
              <Button.Label>{running ? t('live.stop') : t('live.start')}</Button.Label>
            </Button>
          </View>
        </Card>

        <View className="flex-row items-start gap-2">
          <Chip size="sm" variant="soft" color="default">
            <Chip.Label>{t('live.asr.chip')}</Chip.Label>
          </Chip>
          <Typography type="body-xs" color="muted" className="flex-1">
            {startError ?? t('live.captureNote')}
          </Typography>
        </View>
      </View>

      <FlatList
        className="flex-1"
        data={subtitles}
        keyExtractor={(item) => String(item.utteranceId)}
        renderItem={renderItem}
        contentContainerClassName={overlayVisible ? 'gap-3 px-4 pb-48 pt-1' : 'gap-3 px-4 pb-6 pt-1'}
        ListEmptyComponent={
          <View className="items-center py-12">
            <Typography type="body-sm" color="muted">
              {t('live.empty')}
            </Typography>
          </View>
        }
      />

      {overlayVisible ? (
        <View className="absolute bottom-4 left-4 right-4">
          <OverlayBar subtitle={latest} onClose={() => setOverlayVisible(false)} />
        </View>
      ) : null}
    </View>
  );
}

function SubtitleCard({ subtitle }: { subtitle: Subtitle }) {
  const { t } = useI18n();
  const isMine = subtitle.speaker === 'mine';

  return (
    <Card>
      <View className="gap-2">
        <View className="flex-row items-center gap-2">
          <Chip size="sm" variant="soft" color={isMine ? 'success' : 'accent'}>
            <Chip.Label>{isMine ? t('live.speaker.mine') : t('live.speaker.their')}</Chip.Label>
          </Chip>
          <Chip size="sm" variant="soft" color={subtitle.isFinal ? 'default' : 'warning'}>
            <Chip.Label>{subtitle.isFinal ? t('live.final') : t('live.partial')}</Chip.Label>
          </Chip>
          {subtitle.lang ? (
            <Typography type="body-xs" color="muted">
              {subtitle.lang.toUpperCase()}
            </Typography>
          ) : null}
          <View className="flex-1" />
          <Typography type="body-xs" color="muted">
            {subtitle.isFinal
              ? `LCP ${Math.round(subtitle.lcp * 100)}%`
              : `~${subtitle.latencyMs ?? 0} ms`}
          </Typography>
        </View>

        <Typography type="body-sm" color="muted">
          {subtitle.source}
        </Typography>
        <Typography type="body" weight={subtitle.isFinal ? 'medium' : 'semibold'}>
          {subtitle.isFinal ? subtitle.text : `${subtitle.text}▌`}
        </Typography>
      </View>
    </Card>
  );
}
