// Babel config for Expo SDK 58 + Reanimated 4 / Worklets.
// `babel-preset-expo` already wires the react-native-worklets plugin (required
// by react-native-reanimated 4), so no extra plugin entry is needed.
module.exports = function (api) {
  api.cache(true);
  return {
    presets: ['babel-preset-expo'],
  };
};
