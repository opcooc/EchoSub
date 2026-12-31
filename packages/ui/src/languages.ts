// Supported-language table for EchoSub (pure data, no dependencies).
//
// Mirrors `crates/subtitle-mt/src/languages.rs` (`LANGUAGES`) and the Rust
// `LanguageOption` struct (`get_languages` command): same codes, same order,
// same zhName/enName. Keep the two files in sync when adding languages.
//
// - `zhName` is also the string passed to the Hy-MT3 StreamRevise prompt
//   ("翻译为{zhName}"), so it must stay a natural Chinese language name
//   (e.g. "中文", "英语", "日语").
// - The first 25 rows are the common languages shipped in the UI; the rest
//   extend towards the model card's full 102-language table.

import type { LanguageOption } from "./types";

/** Sentinel used by the UI for "auto detect" (`sourceLang: null` on the wire). */
export const AUTO_LANGUAGE_CODE = "auto" as const;

export const COMMON_LANGUAGES: readonly LanguageOption[] = [
  // --- 25 common languages (required set) ---
  { code: "zh", zhName: "中文", enName: "Chinese" },
  { code: "en", zhName: "英语", enName: "English" },
  { code: "ja", zhName: "日语", enName: "Japanese" },
  { code: "ko", zhName: "韩语", enName: "Korean" },
  { code: "fr", zhName: "法语", enName: "French" },
  { code: "de", zhName: "德语", enName: "German" },
  { code: "es", zhName: "西班牙语", enName: "Spanish" },
  { code: "ru", zhName: "俄语", enName: "Russian" },
  { code: "pt", zhName: "葡萄牙语", enName: "Portuguese" },
  { code: "it", zhName: "意大利语", enName: "Italian" },
  { code: "ar", zhName: "阿拉伯语", enName: "Arabic" },
  { code: "th", zhName: "泰语", enName: "Thai" },
  { code: "vi", zhName: "越南语", enName: "Vietnamese" },
  { code: "id", zhName: "印尼语", enName: "Indonesian" },
  { code: "tr", zhName: "土耳其语", enName: "Turkish" },
  { code: "nl", zhName: "荷兰语", enName: "Dutch" },
  { code: "pl", zhName: "波兰语", enName: "Polish" },
  { code: "sv", zhName: "瑞典语", enName: "Swedish" },
  { code: "hi", zhName: "印地语", enName: "Hindi" },
  { code: "yue", zhName: "粤语", enName: "Cantonese" },
  { code: "zh-TW", zhName: "繁体中文", enName: "Traditional Chinese" },
  { code: "uk", zhName: "乌克兰语", enName: "Ukrainian" },
  { code: "cs", zhName: "捷克语", enName: "Czech" },
  { code: "he", zhName: "希伯来语", enName: "Hebrew" },
  { code: "ms", zhName: "马来语", enName: "Malay" },
  // --- extras (extend towards the full 102-language model-card table) ---
  { code: "ro", zhName: "罗马尼亚语", enName: "Romanian" },
  { code: "el", zhName: "希腊语", enName: "Greek" },
  { code: "hu", zhName: "匈牙利语", enName: "Hungarian" },
  { code: "fi", zhName: "芬兰语", enName: "Finnish" },
  { code: "da", zhName: "丹麦语", enName: "Danish" },
  { code: "no", zhName: "挪威语", enName: "Norwegian" },
  { code: "sk", zhName: "斯洛伐克语", enName: "Slovak" },
  { code: "bg", zhName: "保加利亚语", enName: "Bulgarian" },
  { code: "hr", zhName: "克罗地亚语", enName: "Croatian" },
  { code: "sr", zhName: "塞尔维亚语", enName: "Serbian" },
  { code: "fa", zhName: "波斯语", enName: "Persian" },
  { code: "bn", zhName: "孟加拉语", enName: "Bengali" },
  { code: "ta", zhName: "泰米尔语", enName: "Tamil" },
  { code: "fil", zhName: "菲律宾语", enName: "Filipino" },
  { code: "mn", zhName: "蒙古语", enName: "Mongolian" },
];

/** Alias used by callers that prefer the "supported" naming. */
export const SUPPORTED_LANGUAGES = COMMON_LANGUAGES;

/** Default source/target language codes (docs/ipc-contract.md AppSettings defaults). */
export const DEFAULT_SOURCE_LANG: string | null = null; // null => auto detect (tinylid)
export const DEFAULT_TARGET_LANG = "zh";

/** Target languages offered in pickers (all common languages). */
export const TARGET_LANGUAGES: readonly LanguageOption[] = COMMON_LANGUAGES;

/** Source languages selectable manually (plus "auto" / null). */
export const SOURCE_LANGUAGES: readonly LanguageOption[] = COMMON_LANGUAGES;

const BY_CODE: ReadonlyMap<string, LanguageOption> = new Map(
  COMMON_LANGUAGES.map((lang) => [lang.code.toLowerCase(), lang]),
);

/** Normalize a code the same way as the Rust side (`zh_tw` / `ZH-tw` -> `zh-tw`). */
function normalizeCode(code: string): string {
  return code.trim().replace(/_/g, "-").toLowerCase();
}

/** Look up a language by code. Accepts case-insensitive codes and "auto". */
export function findLanguage(code: string | null | undefined): LanguageOption | undefined {
  if (!code) return undefined;
  return BY_CODE.get(normalizeCode(code));
}

/**
 * Display name for a language code. Unknown codes are returned as-is so UI
 * never crashes on a code coming from a newer backend.
 */
export function languageName(code: string | null | undefined, locale: "zh" | "en" = "zh"): string {
  if (!code || code === AUTO_LANGUAGE_CODE) return locale === "zh" ? "自动检测" : "Auto detect";
  const found = findLanguage(code);
  if (!found) return code;
  return locale === "zh" ? found.zhName : found.enName;
}

/** Validate a language code against the common table. */
export function isKnownLanguage(code: string): boolean {
  return BY_CODE.has(normalizeCode(code));
}
