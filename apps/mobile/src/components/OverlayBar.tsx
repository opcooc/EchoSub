import Ionicons from '@expo/vector-icons/Ionicons';
import { Button, Card, Chip, Typography, useThemeColor } from 'heroui-native';
import { View } from 'react-native';

import { useI18n } from '../lib/i18n';
import type { Subtitle } from '../lib/ipc';

export interface OverlayBarProps {
  /** Latest subtitle to show (partial or final). */
  subtitle: Subtitle | null;
  visible?: boolean;
  onClose?: () => void;
}

/**
 * In-app preview of the simplified single-line overlay (docs/design-ui.md §8).
 *
 * On Android the real overlay is a system window (`SYSTEM_ALERT_WINDOW`) drawn by
 * the native Kotlin layer (or a Tauri overlay window) and fed from Rust events —
 * it must stay a single subtitle line with drag + close, independent of React.
 * This component mirrors that content so the UX can be previewed in Expo Go /
 * dev builds. Colors come from HeroUI Native's default theme tokens only.
 */
export function OverlayBar({ subtitle, visible = true, onClose }: OverlayBarProps) {
  const { t } = useI18n();
  const iconColor = useThemeColor('muted');

  if (!visible) return null;

  const isMine = subtitle?.speaker === 'mine';

  return (
    <Card>
      <View className="gap-1">
        <View className="flex-row items-center gap-2">
          {subtitle ? (
            <Chip size="sm" variant="soft" color={isMine ? 'success' : 'accent'}>
              <Chip.Label>{isMine ? t('live.speaker.mine') : t('live.speaker.their')}</Chip.Label>
            </Chip>
          ) : null}
          <Typography type="body-xs" color="muted">
            {t('overlay.preview')}
          </Typography>
          <View className="flex-1" />
          {onClose ? (
            <Button
              size="sm"
              variant="ghost"
              isIconOnly
              accessibilityLabel={t('overlay.close')}
              onPress={onClose}
            >
              <Ionicons name="close" size={16} color={iconColor} />
            </Button>
          ) : null}
        </View>

        {subtitle ? (
          <>
            <Typography type="body-sm" color="muted" numberOfLines={1}>
              {subtitle.source}
            </Typography>
            <Typography type="body" weight="semibold" numberOfLines={2}>
              {subtitle.isFinal ? subtitle.text : `${subtitle.text}▌`}
            </Typography>
          </>
        ) : (
          <Typography type="body-sm" color="muted">
            {t('overlay.empty')}
          </Typography>
        )}

        <Typography type="body-xs" color="muted">
          {t('overlay.desktopNote')}
        </Typography>
      </View>
    </Card>
  );
}

export default OverlayBar;
