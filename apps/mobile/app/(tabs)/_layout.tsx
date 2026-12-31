import Ionicons from '@expo/vector-icons/Ionicons';
import { Tabs } from 'expo-router';
import { useThemeColor } from 'heroui-native';

import { useI18n } from '../../src/lib/i18n';

/**
 * Bottom tabs: 实时 / 记录 / 设置 (docs/design-ui.md §8).
 * Colors come from HeroUI Native theme tokens via `useThemeColor` — no hardcoded colors.
 */
export default function TabsLayout() {
  const { t } = useI18n();
  const accent = useThemeColor('accent');
  const muted = useThemeColor('muted');
  const background = useThemeColor('background');
  const separator = useThemeColor('separator');

  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        tabBarActiveTintColor: accent,
        tabBarInactiveTintColor: muted,
        tabBarStyle: {
          backgroundColor: background,
          borderTopColor: separator,
        },
      }}
    >
      <Tabs.Screen
        name="index"
        options={{
          title: t('tab.live'),
          tabBarIcon: ({ color, size }) => <Ionicons name="mic-outline" color={typeof color === 'string' ? color : undefined} size={size} />,
        }}
      />
      <Tabs.Screen
        name="history"
        options={{
          title: t('tab.history'),
          tabBarIcon: ({ color, size }) => <Ionicons name="time-outline" color={typeof color === 'string' ? color : undefined} size={size} />,
        }}
      />
      <Tabs.Screen
        name="settings"
        options={{
          title: t('tab.settings'),
          tabBarIcon: ({ color, size }) => (
            <Ionicons name="settings-outline" color={typeof color === 'string' ? color : undefined} size={size} />
          ),
        }}
      />
    </Tabs>
  );
}
