import type { CSSProperties } from "react";
import { APPEARANCE_DEFAULTS } from "./appearanceDefaults";
import type { AppSettings } from "./types";

export type AppearanceSlice = Pick<
  AppSettings,
  | "fontFamily"
  | "fontSize"
  | "fontWeight"
  | "letterSpacing"
  | "lineHeight"
  | "textAlign"
  | "textTransform"
  | "fullwidthNormalize"
  | "outlineWidth"
  | "outlineColor"
  | "shadowEnabled"
  | "shadowBlur"
  | "shadowOffset"
  | "bgColor"
  | "bgOpacity"
  | "bgRadius"
>;

const FALLBACK_STYLE = {
  ...APPEARANCE_DEFAULTS,
} as AppearanceSlice;

/** Append an alpha byte to a user-configured #rrggbb subtitle color. */
export function subtitleColorWithAlpha(hex: string, opacity: number): string {
  const clean = hex.trim().replace(/^#/, "");
  const alpha = Math.round(Math.max(0, Math.min(1, opacity)) * 255)
    .toString(16)
    .padStart(2, "0");
  if (/^[0-9a-fA-F]{6}$/.test(clean)) return `#${clean}${alpha}`;
  if (/^[0-9a-fA-F]{8}$/.test(clean)) return `#${clean.slice(0, 6)}${alpha}`;
  return hex;
}

function outlineAndShadow(a: AppearanceSlice, scale: number): CSSProperties {
  const outlineWidth = a.outlineWidth * scale;
  const outlineShadow =
    outlineWidth > 0
      ? `${outlineWidth}px 0 0 ${a.outlineColor}, -${outlineWidth}px 0 0 ${a.outlineColor}, 0 ${outlineWidth}px 0 ${a.outlineColor}, 0 -${outlineWidth}px 0 ${a.outlineColor}`
      : "";
  const softShadow = a.shadowEnabled
    ? `${a.shadowOffset * scale}px ${a.shadowOffset * scale}px ${a.shadowBlur * scale}px ${a.outlineColor}`
    : "";
  return {
    WebkitTextStrokeWidth: outlineWidth > 0 ? `${outlineWidth}px` : undefined,
    WebkitTextStrokeColor: outlineWidth > 0 ? a.outlineColor : undefined,
    paintOrder: "stroke fill",
    textShadow: [outlineShadow, softShadow].filter(Boolean).join(", ") || undefined,
  };
}

/**
 * Inline typography style for subtitles rendered inside the main window list.
 * Outline/shadow/background belong to the overlay card (buildSubtitleCardStyle)
 * so the reading list keeps clean, theme-aware text; typography still comes
 * exclusively from the user's subtitle appearance settings.
 */
export function buildSubtitleTextStyle(
  appearance: Partial<AppearanceSlice> | undefined,
  compact = true,
): CSSProperties {
  const a = { ...FALLBACK_STYLE, ...(appearance ?? {}) };
  const scale = compact ? 0.8 : 1;
  return {
    fontFamily: a.fontFamily,
    fontSize: a.fontSize * scale,
    fontWeight: a.fontWeight,
    letterSpacing: a.letterSpacing,
    lineHeight: a.lineHeight,
    textAlign: a.textAlign,
    textTransform: a.textTransform,
  };
}

/**
 * Inline style for the subtitle "card" (background + text appearance).
 * These values come exclusively from the user's subtitle appearance settings.
 */
export function buildSubtitleCardStyle(
  appearance: Partial<AppearanceSlice> | undefined,
  compact = false,
): CSSProperties {
  const a = { ...FALLBACK_STYLE, ...(appearance ?? {}) };
  const scale = compact ? 0.82 : 1;
  return {
    fontFamily: a.fontFamily,
    fontSize: a.fontSize * scale,
    fontWeight: a.fontWeight,
    letterSpacing: a.letterSpacing,
    lineHeight: a.lineHeight,
    textAlign: a.textAlign,
    textTransform: a.textTransform,
    backgroundColor: subtitleColorWithAlpha(a.bgColor, a.bgOpacity),
    borderRadius: a.bgRadius,
    padding: `${Math.round(8 * scale)}px ${Math.round(18 * scale)}px`,
    ...outlineAndShadow(a, scale),
  };
}

/** Resolve which parts of a subtitle should be visible from user settings. */
export function resolveSubtitleDisplay(
  settings: Pick<AppSettings, "subtitleContent" | "showSource" | "micShowSource" | "micShowTranslation">,
  speaker: "their" | "mine",
): { showSource: boolean; showTranslation: boolean } {
  let showTranslation = settings.subtitleContent !== "source";
  let showSource = settings.subtitleContent !== "translation";
  showSource = showSource && settings.showSource;
  if (speaker === "mine") {
    showSource = showSource && settings.micShowSource;
    showTranslation = showTranslation && settings.micShowTranslation;
    if (!showSource && !showTranslation) showTranslation = true;
  }
  return { showSource, showTranslation };
}

export function normalizeFullwidth(text: string): string {
  let out = "";
  for (const ch of text) {
    const code = ch.codePointAt(0) ?? 0;
    if (code === 0x3000) {
      out += " ";
    } else if (code >= 0xff01 && code <= 0xff5e) {
      out += String.fromCodePoint(code - 0xfee0);
    } else {
      out += ch;
    }
  }
  return out;
}

export function applyTextAppearance(
  text: string,
  appearance: Pick<AppearanceSlice, "fullwidthNormalize" | "textTransform">,
): string {
  let out = appearance.fullwidthNormalize ? normalizeFullwidth(text) : text;
  if (appearance.textTransform === "uppercase") out = out.toUpperCase();
  return out;
}

export function lcpLength(a: string, b: string): number {
  const max = Math.min(a.length, b.length);
  let i = 0;
  while (i < max && a.charCodeAt(i) === b.charCodeAt(i)) i += 1;
  return i;
}

export function lcpRatio(prev: string, next: string): number {
  if (!next) return 0;
  if (!prev) return 0;
  return lcpLength(prev, next) / Math.max(prev.length, next.length);
}

/**
 * Split a partial revision into (stable prefix, newly added suffix) using the
 * longest common prefix with the previous revision. Final text is never split.
 */
export function splitRevision(prev: string | undefined, next: string, isFinal: boolean): [string, string] {
  if (isFinal || !prev) {
    if (isFinal) return [next, ""];
    return ["", next];
  }
  const n = lcpLength(prev, next);
  return [next.slice(0, n), next.slice(n)];
}
