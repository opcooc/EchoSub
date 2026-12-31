/**
 * Subtitle appearance exception (design-ui §0.3 / §2.6).
 *
 * This is the ONLY file in src/ allowed to contain color literals. Every value
 * here is user-preference data for rendered subtitle characters (outline,
 * shadow, background and picker presets) — never UI chrome, theme tokens or
 * CSS variables. All UI colors come from HeroUI semantic components/utilities.
 */

export interface SubtitleAppearanceDefaults {
  theme: "system" | "dark" | "light";
  fontFamily: string;
  fontSize: number;
  fontWeight: number;
  letterSpacing: number;
  lineHeight: number;
  textAlign: "left" | "center" | "right";
  textTransform: "none" | "uppercase";
  fullwidthNormalize: boolean;
  outlineWidth: number;
  outlineColor: string;
  shadowEnabled: boolean;
  shadowBlur: number;
  shadowOffset: number;
  bgColor: string;
  bgOpacity: number;
  bgRadius: number;
  overlayOpacity: number;
  overlayPosition: string;
  overlayClickThrough: boolean;
  overlayAlwaysOnTop: boolean;
  overlayShowToolbar: boolean;
  overlayMaxLines: number;
  overlayBlur: boolean;
  overlayIdleFade: boolean;
}

export const APPEARANCE_DEFAULTS: SubtitleAppearanceDefaults = {
  theme: "system",
  fontFamily: "Noto Sans CJK",
  fontSize: 28,
  fontWeight: 500,
  letterSpacing: 0,
  lineHeight: 1.35,
  textAlign: "center",
  textTransform: "none",
  fullwidthNormalize: false,
  outlineWidth: 2,
  outlineColor: "#000000",
  shadowEnabled: true,
  shadowBlur: 4,
  shadowOffset: 1,
  bgColor: "#000000",
  bgOpacity: 0.45,
  bgRadius: 8,
  overlayOpacity: 0.95,
  overlayPosition: "bottom-center",
  overlayClickThrough: false,
  overlayAlwaysOnTop: true,
  overlayShowToolbar: true,
  overlayMaxLines: 2,
  overlayBlur: false,
  overlayIdleFade: true,
};

/** Font choices offered in Settings → Appearance (default font first). */
export const SUBTITLE_FONT_OPTIONS = [
  "Noto Sans CJK",
  "Microsoft YaHei",
  "PingFang SC",
  "Source Han Sans",
  "Arial",
  "Segoe UI",
] as const;

export const SUBTITLE_FONT_WEIGHT_OPTIONS = [400, 500, 700] as const;

/** Subtitle color shortcuts (subtitle character appearance data only). */
export const SUBTITLE_COLOR_PRESETS = [
  "#000000",
  "#ffffff",
  "#f8fafc",
  "#facc15",
  "#f97316",
  "#ef4444",
  "#22c55e",
  "#3b82f6",
  "#a855f7",
] as const;

export const SUBTITLE_BG_COLOR_PRESETS = [
  "#000000",
  "#1e293b",
  "#0f172a",
  "#ffffff",
  "#7f1d1d",
  "#14532d",
  "#1e3a8a",
] as const;
