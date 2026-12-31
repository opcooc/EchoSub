import { Card, Chip, Input, Typography } from 'heroui-native';
import { useEffect, useState } from 'react';
import { FlatList, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useI18n } from '../../src/lib/i18n';
import { mobileIpc, type SubtitleRecord } from '../../src/lib/ipc';

/**
 * 字幕记录 (History) — searches the local subtitle history through the
 * `get_history` command (SQLite via the Rust backend).
 */
export default function HistoryScreen() {
  const { t } = useI18n();
  const insets = useSafeAreaInsets();
  const [query, setQuery] = useState('');
  const [records, setRecords] = useState<SubtitleRecord[]>([]);

  useEffect(() => {
    let alive = true;
    // Small debounce so typing does not hit the DB on every keystroke.
    const handle = setTimeout(() => {
      mobileIpc
        .getHistory({ search: query.trim() || undefined, range: 'all', limit: 100 })
        .then((page) => {
          if (alive) setRecords(page.items);
        })
        .catch(() => {
          if (alive) setRecords([]);
        });
    }, 150);
    return () => {
      alive = false;
      clearTimeout(handle);
    };
  }, [query]);

  const renderItem = ({ item }: { item: SubtitleRecord }) => <RecordCard record={item} />;

  return (
    <View className="flex-1 bg-background" style={{ paddingTop: insets.top }}>
      <View className="gap-2 px-4 pb-3 pt-2">
        <Typography.Heading type="h3">{t('history.title')}</Typography.Heading>
        <Typography type="body-sm" color="muted">
          {t('history.subtitle')}
        </Typography>
        <Input
          placeholder={t('history.searchPlaceholder')}
          value={query}
          onChangeText={setQuery}
          autoCorrect={false}
          autoCapitalize="none"
          returnKeyType="search"
        />
        <Typography type="body-xs" color="muted">
          {t('history.count', { count: records.length })}
        </Typography>
      </View>

      <FlatList
        className="flex-1"
        data={records}
        keyExtractor={(item) => String(item.id)}
        renderItem={renderItem}
        contentContainerClassName="gap-3 px-4 pb-6 pt-1"
        keyboardShouldPersistTaps="handled"
        ListEmptyComponent={
          <View className="items-center py-12">
            <Typography type="body-sm" color="muted">
              {t('history.empty')}
            </Typography>
          </View>
        }
      />
    </View>
  );
}

function formatTimestamp(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function RecordCard({ record }: { record: SubtitleRecord }) {
  const { t } = useI18n();
  const isMine = record.speaker === 'mine';

  return (
    <Card>
      <View className="gap-2">
        <View className="flex-row items-center gap-2">
          <Chip size="sm" variant="soft" color={isMine ? 'success' : 'accent'}>
            <Chip.Label>{isMine ? t('live.speaker.mine') : t('live.speaker.their')}</Chip.Label>
          </Chip>
          {record.lang ? (
            <Typography type="body-xs" color="muted">
              {record.lang.toUpperCase()}
            </Typography>
          ) : null}
          <View className="flex-1" />
          <Typography type="body-xs" color="muted">
            {formatTimestamp(record.createdAt)}
          </Typography>
        </View>

        <Typography type="body-sm" color="muted">
          {record.sourceText}
        </Typography>
        <Typography type="body">{record.translatedText}</Typography>

        {record.latencyMs !== null || record.lcp !== null ? (
          <Typography type="body-xs" color="muted">
            {[
              record.lcp !== null ? `LCP ${Math.round(record.lcp * 100)}%` : null,
              record.latencyMs !== null ? `${record.latencyMs} ms` : null,
            ]
              .filter((part): part is string => part !== null)
              .join(' · ')}
          </Typography>
        ) : null}
      </View>
    </Card>
  );
}
