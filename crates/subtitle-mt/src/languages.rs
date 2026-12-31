//! Target-language table (code -> Chinese name / English name).
//!
//! Hy-MT3 expects the target language written as its **Chinese name**
//! (`中文`, `英语`, `日语`, ...), looked up from the model card's 102-language
//! table. The list below covers the 25 common languages EchoSub ships in the
//! UI plus a few extras; the full 102-entry table can be extended by appending
//! rows to [`LANGUAGES`] — nothing else needs to change.

use serde::{Deserialize, Serialize};
use subtitle_protocol::LanguageOption;

/// `(code, zh_name, en_name)` rows. Order is the UI display order:
/// the 25 required common languages first, then extras.
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    // --- 25 common languages (required set) -----------------------------
    ("zh", "中文", "Chinese"),
    ("en", "英语", "English"),
    ("ja", "日语", "Japanese"),
    ("ko", "韩语", "Korean"),
    ("fr", "法语", "French"),
    ("de", "德语", "German"),
    ("es", "西班牙语", "Spanish"),
    ("ru", "俄语", "Russian"),
    ("pt", "葡萄牙语", "Portuguese"),
    ("it", "意大利语", "Italian"),
    ("ar", "阿拉伯语", "Arabic"),
    ("th", "泰语", "Thai"),
    ("vi", "越南语", "Vietnamese"),
    ("id", "印尼语", "Indonesian"),
    ("tr", "土耳其语", "Turkish"),
    ("nl", "荷兰语", "Dutch"),
    ("pl", "波兰语", "Polish"),
    ("sv", "瑞典语", "Swedish"),
    ("hi", "印地语", "Hindi"),
    ("yue", "粤语", "Cantonese"),
    ("zh-TW", "繁体中文", "Traditional Chinese"),
    ("uk", "乌克兰语", "Ukrainian"),
    ("cs", "捷克语", "Czech"),
    ("he", "希伯来语", "Hebrew"),
    ("ms", "马来语", "Malay"),
    // --- extras (extend towards the full 102-language model-card table) --
    ("ro", "罗马尼亚语", "Romanian"),
    ("el", "希腊语", "Greek"),
    ("hu", "匈牙利语", "Hungarian"),
    ("fi", "芬兰语", "Finnish"),
    ("da", "丹麦语", "Danish"),
    ("no", "挪威语", "Norwegian"),
    ("sk", "斯洛伐克语", "Slovak"),
    ("bg", "保加利亚语", "Bulgarian"),
    ("hr", "克罗地亚语", "Croatian"),
    ("sr", "塞尔维亚语", "Serbian"),
    ("fa", "波斯语", "Persian"),
    ("bn", "孟加拉语", "Bengali"),
    ("ta", "泰米尔语", "Tamil"),
    ("fil", "菲律宾语", "Filipino"),
    ("mn", "蒙古语", "Mongolian"),
];

/// Number of entries in the built-in language table.
pub const LANGUAGE_COUNT: usize = LANGUAGES.len();

fn normalize_code(code: &str) -> String {
    code.trim().replace('_', "-").to_ascii_lowercase()
}

fn find_row(code: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let want = normalize_code(code);
    if want.is_empty() {
        return None;
    }
    LANGUAGES
        .iter()
        .find(|(c, _, _)| c.eq_ignore_ascii_case(&want))
}

/// Chinese name of a language code, e.g. `zh_name("ja") == Some("日语")`.
///
/// Lookup is case-insensitive and accepts `_` in place of `-` (`zh_tw`).
pub fn zh_name(code: &str) -> Option<&'static str> {
    find_row(code).map(|(_, zh, _)| *zh)
}

/// English name of a language code, e.g. `en_name("ja") == Some("Japanese")`.
pub fn en_name(code: &str) -> Option<&'static str> {
    find_row(code).map(|(_, _, en)| *en)
}

/// The full language table as IPC [`LanguageOption`]s (`get_languages`).
pub fn languages() -> Vec<LanguageOption> {
    LANGUAGES
        .iter()
        .map(|(code, zh, en)| LanguageOption {
            code: (*code).to_string(),
            zh_name: (*zh).to_string(),
            en_name: (*en).to_string(),
        })
        .collect()
}

/// Resolved target language (code + Chinese/English names).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lang {
    pub code: String,
    pub zh_name: String,
    pub en_name: String,
}

impl Lang {
    pub fn new(
        code: impl Into<String>,
        zh_name: impl Into<String>,
        en_name: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            zh_name: zh_name.into(),
            en_name: en_name.into(),
        }
    }

    /// Look up a language by code in the built-in table.
    pub fn from_code(code: &str) -> Option<Self> {
        find_row(code).map(|(c, zh, en)| Self::new(*c, *zh, *en))
    }

    /// Look up a language by its Chinese name.
    pub fn from_zh_name(zh: &str) -> Option<Self> {
        let want = zh.trim();
        LANGUAGES
            .iter()
            .find(|(_, name, _)| *name == want)
            .map(|(c, zh, en)| Self::new(*c, *zh, *en))
    }

    /// Chinese name used in the prompt (`翻译为{zh_name}`).
    pub fn zh_name(&self) -> &str {
        &self.zh_name
    }

    /// `zh` (中文) — the default target language.
    pub fn zh() -> Self {
        Self::from_code("zh").expect("zh in table")
    }

    /// `en` (英语).
    pub fn en() -> Self {
        Self::from_code("en").expect("en in table")
    }
}

impl Default for Lang {
    fn default() -> Self {
        Self::zh()
    }
}

impl From<LanguageOption> for Lang {
    fn from(o: LanguageOption) -> Self {
        Self {
            code: o.code,
            zh_name: o.zh_name,
            en_name: o.en_name,
        }
    }
}

impl From<Lang> for LanguageOption {
    fn from(l: Lang) -> Self {
        Self {
            code: l.code,
            zh_name: l.zh_name,
            en_name: l.en_name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_common_languages_are_present() {
        let required = [
            ("zh", "中文"),
            ("en", "英语"),
            ("ja", "日语"),
            ("ko", "韩语"),
            ("fr", "法语"),
            ("de", "德语"),
            ("es", "西班牙语"),
            ("ru", "俄语"),
            ("pt", "葡萄牙语"),
            ("it", "意大利语"),
            ("ar", "阿拉伯语"),
            ("th", "泰语"),
            ("vi", "越南语"),
            ("id", "印尼语"),
            ("tr", "土耳其语"),
            ("nl", "荷兰语"),
            ("pl", "波兰语"),
            ("sv", "瑞典语"),
            ("hi", "印地语"),
            ("yue", "粤语"),
            ("zh-TW", "繁体中文"),
            ("uk", "乌克兰语"),
            ("cs", "捷克语"),
            ("he", "希伯来语"),
            ("ms", "马来语"),
        ];
        assert!(LANGUAGE_COUNT >= 25);
        for (code, zh) in required {
            assert_eq!(zh_name(code), Some(zh), "code {code}");
            let lang = Lang::from_code(code).unwrap_or_else(|| panic!("missing {code}"));
            assert_eq!(lang.zh_name(), zh);
            assert!(!lang.en_name.is_empty());
        }
        assert_eq!(languages().len(), LANGUAGE_COUNT);
    }

    #[test]
    fn lookup_is_case_and_separator_insensitive() {
        assert_eq!(zh_name("ZH"), Some("中文"));
        assert_eq!(zh_name(" zh-tw "), Some("繁体中文"));
        assert_eq!(zh_name("zh_tw"), Some("繁体中文"));
        assert_eq!(zh_name("ZH_TW"), Some("繁体中文"));
        assert_eq!(en_name("ja"), Some("Japanese"));
        assert_eq!(Lang::from_code("zh_tw").unwrap().code, "zh-TW");
        assert_eq!(zh_name("xx"), None);
        assert_eq!(zh_name(""), None);
        assert_eq!(Lang::from_code("klingon"), None);
    }

    #[test]
    fn codes_are_unique_and_names_non_empty() {
        let mut seen = std::collections::HashSet::new();
        for (code, zh, en) in LANGUAGES {
            assert!(
                seen.insert(code.to_ascii_lowercase()),
                "duplicate code {code}"
            );
            assert!(!zh.is_empty() && !en.is_empty());
        }
    }

    #[test]
    fn lang_helpers_and_conversions() {
        assert_eq!(Lang::default(), Lang::zh());
        assert_eq!(Lang::zh().zh_name(), "中文");
        assert_eq!(Lang::en().en_name, "English");
        assert_eq!(Lang::from_zh_name("日语").unwrap().code, "ja");
        assert!(Lang::from_zh_name("nope").is_none());

        let opts = languages();
        let first = opts[0].clone();
        assert_eq!(first.code, "zh");
        assert_eq!(first.zh_name, "中文");
        let lang = Lang::from(first.clone());
        assert_eq!(LanguageOption::from(lang), first);

        let v = serde_json::to_value(Lang::from_code("ja").unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "code": "ja", "zhName": "日语", "enName": "Japanese" })
        );
    }
}
