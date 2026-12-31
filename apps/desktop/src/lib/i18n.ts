import { useMemo } from "react";
import { en } from "@/i18n/en";
import { ja } from "@/i18n/ja";
import { zh, type Dict } from "@/i18n/zh";
import { useSettingsStore } from "@/stores/settings";

export type UiLang = "zh" | "en" | "ja";

export const dictionaries: Record<UiLang, Dict> = { zh, en, ja };

export function normalizeLang(lang: string | null | undefined): UiLang {
  if (lang === "en" || lang === "ja") return lang;
  return "zh";
}

export function getDict(lang: string | null | undefined): Dict {
  return dictionaries[normalizeLang(lang)];
}

export function interpolate(template: string, vars?: Record<string, string | number>): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, key: string) => {
    const value = vars[key];
    return value === undefined ? match : String(value);
  });
}

export function useI18n() {
  const uiLang = useSettingsStore((state) => state.settings.uiLang);
  const lang = normalizeLang(uiLang);
  const t = dictionaries[lang];
  const fmt = useMemo(() => interpolate, []);
  return { lang, uiLang, t, fmt };
}

export type { Dict };
