import '../global.css';

import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { HeroUINativeProvider } from 'heroui-native';
import { StyleSheet } from 'react-native';
import { GestureHandlerRootView } from 'react-native-gesture-handler';

/**
 * Root layout for EchoSub mobile.
 * - `HeroUINativeProvider` wires global text/animation/toast config for heroui-native.
 * - Theme is Uniwind's light/dark (default HeroUI Native theme); screens call
 *   `Uniwind.setTheme('system' | 'light' | 'dark')` from Settings.
 */
export default function RootLayout() {
  return (
    <GestureHandlerRootView style={styles.root}>
      <HeroUINativeProvider
        config={{
          devInfo: { stylingPrinciples: false },
          textProps: { maxFontSizeMultiplier: 2 },
        }}
      >
        <Stack screenOptions={{ headerShown: false }}>
          <Stack.Screen name="(tabs)" />
        </Stack>
        <StatusBar style="auto" />
      </HeroUINativeProvider>
    </GestureHandlerRootView>
  );
}

const styles = StyleSheet.create({
  root: {
    flex: 1,
  },
});
