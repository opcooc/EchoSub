//! Hy-MT3 StreamRevise prompt renderer + chat template constants.
//!
//! The template below is copied **verbatim** from architecture doc §4.5 and
//! must stay byte-for-byte identical: the model is prefix-trained on this exact
//! layout, so even small deviations (extra blank lines, different wording)
//! destroy KV prefix reuse and punctuation control.

use crate::languages::Lang;

/// Static instruction that always opens the `【背景信息】` block. It comes
/// first so its KV prefix can be reused across every request.
pub const STREAM_INSTRUCTION: &str = "这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。";

/// Maximum number of history sentences rendered into the prompt.
pub const MAX_HISTORY: usize = 5;

/// Render the StreamRevise prompt (architecture doc §4.5, verbatim).
///
/// Layout:
/// ```text
/// 【背景信息】
/// {STREAM_INSTRUCTION}
///
/// 前文上下文：            (optional — last 5 history entries, oldest first)
/// {h1}
/// {h2}
///
/// 上一版译文：            (optional — trimmed, omitted when empty)
/// {prev_tl}
///
/// 状态：进行中 | 本句结束
///
/// 请结合背景信息将以下文本翻译为{target.zh_name()}，注意只需要输出翻译后的结果，不要额外解释。
///
/// 【待翻译文本】
/// {current_source}
/// ```
///
/// History handling matches the reference implementation exactly: take the
/// **last 5 raw entries** (`rev().take(5).rev()`), then trim each and drop
/// empty ones. `prev_tl` is trimmed and omitted if empty. `current_source` is
/// inserted as-is.
pub fn render_streaming_prompt(
    target: &Lang,
    current_source: &str,
    is_final: bool,
    history: &[String],
    prev_tl: Option<&str>,
) -> String {
    let mut bg = vec![STREAM_INSTRUCTION.to_string()];
    let h: Vec<&str> = history
        .iter()
        .rev()
        .take(MAX_HISTORY)
        .rev()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !h.is_empty() {
        bg.push(format!("前文上下文：\n{}", h.join("\n")));
    }
    if let Some(p) = prev_tl.map(str::trim).filter(|p| !p.is_empty()) {
        bg.push(format!("上一版译文：\n{p}"));
    }
    bg.push(format!(
        "状态：{}",
        if is_final {
            "本句结束"
        } else {
            "进行中"
        }
    ));
    format!(
        "【背景信息】\n{}\n\n请结合背景信息将以下文本翻译为{}，注意只需要输出翻译后的结果，不要额外解释。\n\n【待翻译文本】\n{}",
        bg.join("\n\n"),
        target.zh_name(),
        current_source
    )
}

// ---------------------------------------------------------------------------
// Hy-MT3 chat template + stop token
// ---------------------------------------------------------------------------

/// Hy-MT3 begin-of-sentence token: `<｜hy_begin▁of▁sentence｜>`.
pub const HY_BEGIN_OF_SENTENCE: &str = "<｜hy_begin▁of▁sentence｜>";
/// Hy-MT3 user turn marker: `<｜hy_User｜>`.
pub const HY_USER: &str = "<｜hy_User｜>";
/// Hy-MT3 assistant turn marker: `<｜hy_Assistant｜>`.
pub const HY_ASSISTANT: &str = "<｜hy_Assistant｜>";
/// Stop token id used by llama.cpp sampling (`<｜hy_place▁holder▁no▁2｜>`).
pub const HY_STOP_TOKEN_ID: u32 = 120_020;
/// Text form of the stop token: `<｜hy_place▁holder▁no▁2｜>`.
pub const HY_STOP_TOKEN_TEXT: &str = "<｜hy_place▁holder▁no▁2｜>";
/// Alias kept short for callers.
pub const HY_STOP_TOKEN: u32 = HY_STOP_TOKEN_ID;

/// Wrap `prompt` in the Hy-MT3 chat template:
/// `<｜hy_begin▁of▁sentence｜><｜hy_User｜>{prompt}<｜hy_Assistant｜>`.
pub fn apply_chat_template(prompt: &str) -> String {
    format!("{HY_BEGIN_OF_SENTENCE}{HY_USER}{prompt}{HY_ASSISTANT}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zh() -> Lang {
        Lang::from_code("zh").unwrap()
    }
    fn en() -> Lang {
        Lang::from_code("en").unwrap()
    }
    fn ja() -> Lang {
        Lang::from_code("ja").unwrap()
    }

    #[test]
    fn instruction_text_is_exact() {
        assert_eq!(
            STREAM_INSTRUCTION,
            "这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。"
        );
    }

    #[test]
    fn final_minimal_prompt_exact_output() {
        let got = render_streaming_prompt(&zh(), "Hello world", true, &[], None);
        let expected = "\
【背景信息】
这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。

状态：本句结束

请结合背景信息将以下文本翻译为中文，注意只需要输出翻译后的结果，不要额外解释。

【待翻译文本】
Hello world";
        assert_eq!(got, expected);
    }

    #[test]
    fn partial_minimal_prompt_exact_output() {
        let got = render_streaming_prompt(&en(), "你好", false, &[], None);
        let expected = "\
【背景信息】
这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。

状态：进行中

请结合背景信息将以下文本翻译为英语，注意只需要输出翻译后的结果，不要额外解释。

【待翻译文本】
你好";
        assert_eq!(got, expected);
    }

    #[test]
    fn full_prompt_with_history_and_previous_exact_output() {
        let history = vec![
            "h1".to_string(),
            "h2".to_string(),
            "h3".to_string(),
            "h4".to_string(),
            "h5".to_string(),
            "h6".to_string(),
        ];
        let got = render_streaming_prompt(&ja(), "hello", false, &history, Some("上一版"));
        let expected = "\
【背景信息】
这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。

前文上下文：
h2
h3
h4
h5
h6

上一版译文：
上一版

状态：进行中

请结合背景信息将以下文本翻译为日语，注意只需要输出翻译后的结果，不要额外解释。

【待翻译文本】
hello";
        assert_eq!(got, expected);
    }

    #[test]
    fn history_larger_than_five_uses_last_five_oldest_first() {
        let history: Vec<String> = (1..=8).map(|i| format!("s{i}")).collect();
        let got = render_streaming_prompt(&zh(), "now", true, &history, None);
        assert!(!got.contains("s1\n"));
        assert!(!got.contains("s2\n"));
        assert!(!got.contains("s3\n"));
        let block = "前文上下文：\ns4\ns5\ns6\ns7\ns8\n\n";
        assert!(got.contains(block), "got:\n{got}");
    }

    #[test]
    fn history_entries_are_trimmed_and_empties_dropped() {
        let history = vec![
            "  first  ".to_string(),
            String::new(),
            "   ".to_string(),
            "\tsecond\n".to_string(),
        ];
        let got = render_streaming_prompt(&zh(), "now", false, &history, None);
        assert!(
            got.contains("前文上下文：\nfirst\nsecond\n\n上一版")
                || got.contains("前文上下文：\nfirst\nsecond\n\n状态：")
        );
        assert!(!got.contains("前文上下文：\nfirst\n\n"));
        assert!(!got.contains("  first  "));
    }

    #[test]
    fn last_five_are_taken_before_filtering_empties() {
        // Reference code does take(5) BEFORE trimming/filtering: the blank last
        // entry occupies a slot, so "old" is dropped even though the block ends
        // up with 4 lines.
        let history = vec![
            "old".to_string(),
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
            "   ".to_string(),
        ];
        let got = render_streaming_prompt(&zh(), "now", true, &history, None);
        assert!(!got.contains("old"), "got:\n{got}");
        assert!(got.contains("前文上下文：\na\nb\nc\nd\n\n状态：本句结束"));
    }

    #[test]
    fn empty_or_blank_history_and_prev_are_omitted() {
        let history = vec!["".to_string(), "   ".to_string(), "\n".to_string()];
        let got = render_streaming_prompt(&zh(), "x", true, &history, Some("   \n "));
        assert!(!got.contains("前文上下文"));
        // Note: the instruction itself mentions "上一版译文", so check the block header.
        assert!(!got.contains("上一版译文："));
        assert!(!got.contains("上一版译文：\n"));
        assert_eq!(
            got,
            render_streaming_prompt(&zh(), "x", true, &[], None),
            "blank inputs must render identically to no inputs"
        );
    }

    #[test]
    fn prev_translation_is_trimmed_and_can_stand_alone() {
        let got = render_streaming_prompt(&zh(), "x", false, &[], Some("  上一版译文  "));
        let expected_mid = "\n\n上一版译文：\n上一版译文\n\n状态：进行中\n\n";
        assert!(got.contains(expected_mid), "got:\n{got}");
    }

    #[test]
    fn current_source_is_not_trimmed() {
        let got = render_streaming_prompt(&zh(), " keep spaces ", true, &[], None);
        assert!(got.ends_with("【待翻译文本】\n keep spaces "));
    }

    #[test]
    fn target_uses_chinese_name() {
        assert!(render_streaming_prompt(&zh(), "x", true, &[], None).contains("翻译为中文，"));
        assert!(render_streaming_prompt(&en(), "x", true, &[], None).contains("翻译为英语，"));
        assert!(render_streaming_prompt(&ja(), "x", true, &[], None).contains("翻译为日语，"));
        let tw = Lang::from_code("zh-TW").unwrap();
        assert!(render_streaming_prompt(&tw, "x", true, &[], None).contains("翻译为繁体中文，"));
        let yue = Lang::from_code("yue").unwrap();
        assert!(render_streaming_prompt(&yue, "x", true, &[], None).contains("翻译为粤语，"));
    }

    #[test]
    fn chat_template_constants_and_wrapping() {
        assert_eq!(HY_BEGIN_OF_SENTENCE, "<｜hy_begin▁of▁sentence｜>");
        assert_eq!(HY_USER, "<｜hy_User｜>");
        assert_eq!(HY_ASSISTANT, "<｜hy_Assistant｜>");
        assert_eq!(HY_STOP_TOKEN_TEXT, "<｜hy_place▁holder▁no▁2｜>");
        assert_eq!(HY_STOP_TOKEN_ID, 120_020);
        assert_eq!(HY_STOP_TOKEN, 120_020);
        let wrapped = apply_chat_template("【背景信息】\n...");
        assert_eq!(
            wrapped,
            "<｜hy_begin▁of▁sentence｜><｜hy_User｜>【背景信息】\n...<｜hy_Assistant｜>"
        );
        assert!(wrapped.starts_with("<｜hy_begin▁of▁sentence｜><｜hy_User｜>"));
        assert!(wrapped.ends_with("<｜hy_Assistant｜>"));
    }

    #[test]
    fn prompt_layout_has_exact_separators() {
        // The instruction, status and request line must be separated by blank lines.
        let got = render_streaming_prompt(&zh(), "src", true, &[], None);
        let parts: Vec<&str> = got.split("\n\n").collect();
        assert_eq!(parts.len(), 4, "parts={parts:?}");
        assert_eq!(parts[0], format!("【背景信息】\n{STREAM_INSTRUCTION}"));
        assert_eq!(parts[1], "状态：本句结束");
        assert_eq!(
            parts[2],
            "请结合背景信息将以下文本翻译为中文，注意只需要输出翻译后的结果，不要额外解释。"
        );
        assert_eq!(parts[3], "【待翻译文本】\nsrc");
    }
}
