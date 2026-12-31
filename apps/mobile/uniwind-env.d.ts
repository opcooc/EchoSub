// Uniwind typings for `className` props on React Native components and for the
// registered themes. Mirrors the file Uniwind generates (src/uniwind-types.d.ts)
// — only the HeroUI Native default light/dark themes are registered here.
/// <reference types="uniwind/types" />

declare module 'uniwind' {
  export interface UniwindConfig {
    themes: readonly ['light', 'dark'];
  }
}

export {};
