// Metro config for Expo + Uniwind (Tailwind CSS bindings for React Native).
// `withUniwindConfig` compiles global.css (tailwindcss + uniwind + heroui-native/styles)
// and generates class-name typings into src/uniwind-types.d.ts on first run.
const { getDefaultConfig } = require('expo/metro-config');
const { withUniwindConfig } = require('uniwind/metro');

const config = getDefaultConfig(__dirname);

module.exports = withUniwindConfig(config, {
  cssEntryFile: './global.css',
  dtsFile: './src/uniwind-types.d.ts',
});
