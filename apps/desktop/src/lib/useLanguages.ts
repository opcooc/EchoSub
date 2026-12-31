import { useEffect, useState } from "react";
import { FALLBACK_LANGUAGES } from "./defaults";
import { api } from "./ipc";
import type { LanguageOption } from "./types";

let cachedLanguages: LanguageOption[] | null = null;

export function useLanguages(): LanguageOption[] {
  const [languages, setLanguages] = useState<LanguageOption[]>(cachedLanguages ?? FALLBACK_LANGUAGES);
  useEffect(() => {
    if (cachedLanguages) return;
    let alive = true;
    api
      .getLanguages()
      .then((list) => {
        if (Array.isArray(list) && list.length > 0) {
          cachedLanguages = list;
          if (alive) setLanguages(list);
        }
      })
      .catch(() => {
        // Fallback list is already displayed.
      });
    return () => {
      alive = false;
    };
  }, []);
  return languages;
}
