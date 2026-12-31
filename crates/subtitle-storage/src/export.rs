//! Subtitle export renderers: `txt`, `md`, `srt`, `json`.
//!
//! All renderers are pure functions over [`SubtitleRecord`] slices (oldest ->
//! newest), which keeps them trivially testable. Timestamps in `txt` / `md` /
//! `srt` are relative to the first record so exports are timezone independent.

use std::fmt::Write as _;

use subtitle_protocol::{ApiError, Speaker, SubtitleRecord};

/// Supported export formats for `export_subtitles`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Txt,
    Markdown,
    Srt,
    Json,
}

impl ExportFormat {
    /// Parse `"txt" | "md" | "srt" | "json"` (case-insensitive; `"markdown"` and
    /// `"text"` are accepted as aliases).
    pub fn parse(format: &str) -> Result<Self, ApiError> {
        match format.trim().to_ascii_lowercase().as_str() {
            "txt" | "text" => Ok(ExportFormat::Txt),
            "md" | "markdown" => Ok(ExportFormat::Markdown),
            "srt" => Ok(ExportFormat::Srt),
            "json" => Ok(ExportFormat::Json),
            other => Err(ApiError::Invalid(format!(
                "unsupported export format: {other:?} (expected txt | md | srt | json)"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ExportFormat::Txt => "txt",
            ExportFormat::Markdown => "md",
            ExportFormat::Srt => "srt",
            ExportFormat::Json => "json",
        }
    }

    /// File extension without the dot.
    pub fn extension(self) -> &'static str {
        self.as_str()
    }
}

fn speaker_label(speaker: Speaker) -> &'static str {
    match speaker {
        Speaker::Their => "对方",
        Speaker::Mine => "我",
    }
}

/// Relative milliseconds clamped to `>= 0`.
fn relative_ms(created_at: i64, base_ms: i64) -> u64 {
    created_at.saturating_sub(base_ms).max(0) as u64
}

/// `HH:MM:SS` for a relative millisecond offset.
pub fn format_clock(ms: u64) -> String {
    let total_secs = ms / 1000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// SRT timecode `HH:MM:SS,mmm`.
pub fn format_srt_timecode(ms: u64) -> String {
    let millis = ms % 1000;
    format!("{},{:03}", format_clock(ms), millis)
}

/// Render `records` (oldest -> newest) in `format`.
pub fn render_export(records: &[SubtitleRecord], format: ExportFormat) -> String {
    match format {
        ExportFormat::Txt => render_txt(records),
        ExportFormat::Markdown => render_markdown(records),
        ExportFormat::Srt => render_srt(records),
        ExportFormat::Json => render_json(records),
    }
}

fn base_ms(records: &[SubtitleRecord]) -> i64 {
    records.iter().map(|r| r.created_at).min().unwrap_or(0)
}

fn render_txt(records: &[SubtitleRecord]) -> String {
    let base = base_ms(records);
    let mut blocks = Vec::with_capacity(records.len());
    for rec in records {
        let clock = format_clock(relative_ms(rec.created_at, base));
        let label = speaker_label(rec.speaker);
        let src = rec.source_text.trim();
        let tr = rec.translated_text.trim();
        let mut block = if src.is_empty() {
            format!("[{clock}] {label}")
        } else {
            format!("[{clock}] {label}: {src}")
        };
        if !tr.is_empty() {
            block.push('\n');
            block.push_str(tr);
        }
        blocks.push(block);
    }
    if blocks.is_empty() {
        return String::new();
    }
    let mut out = blocks.join("\n\n");
    out.push('\n');
    out
}

fn render_markdown(records: &[SubtitleRecord]) -> String {
    let base = base_ms(records);
    let mut out = String::from("# EchoSub 字幕记录\n");
    for rec in records {
        let clock = format_clock(relative_ms(rec.created_at, base));
        let label = speaker_label(rec.speaker);
        let src = rec.source_text.trim();
        let tr = rec.translated_text.trim();
        let _ = write!(out, "\n- **[{clock}] {label}**\n");
        if !src.is_empty() {
            let _ = writeln!(out, "  - 原文：{src}");
        }
        if !tr.is_empty() {
            let _ = writeln!(out, "  - 译文：{tr}");
        }
    }
    out
}

fn render_srt(records: &[SubtitleRecord]) -> String {
    if records.is_empty() {
        return String::new();
    }
    let base = base_ms(records);
    let starts: Vec<u64> = records
        .iter()
        .map(|r| relative_ms(r.created_at, base))
        .collect();
    let mut blocks = Vec::with_capacity(records.len());
    for (i, rec) in records.iter().enumerate() {
        let start = starts[i];
        let end = match starts.get(i + 1) {
            Some(&next) if next > start => next.min(start + 8_000),
            _ => start + 3_000,
        };
        let src = rec.source_text.trim();
        let tr = rec.translated_text.trim();
        let mut text_lines: Vec<&str> = Vec::new();
        if !src.is_empty() {
            text_lines.push(src);
        }
        if !tr.is_empty() {
            text_lines.push(tr);
        }
        blocks.push(format!(
            "{}\n{} --> {}\n{}",
            i + 1,
            format_srt_timecode(start),
            format_srt_timecode(end),
            text_lines.join("\n")
        ));
    }
    let mut out = blocks.join("\n\n");
    out.push('\n');
    out
}

fn render_json(records: &[SubtitleRecord]) -> String {
    let mut s = serde_json::to_string_pretty(records).unwrap_or_else(|_| "[]".to_string());
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(
        id: i64,
        speaker: Speaker,
        source: &str,
        translated: &str,
        created_at: i64,
    ) -> SubtitleRecord {
        SubtitleRecord {
            id,
            session_id: 1,
            utterance_id: id as u64,
            speaker,
            source_text: source.into(),
            translated_text: translated.into(),
            is_final: true,
            lang: Some("en".into()),
            lcp: Some(0.9),
            latency_ms: Some(90),
            created_at,
        }
    }

    fn sample() -> Vec<SubtitleRecord> {
        let base = 1_700_000_000_000i64;
        vec![
            rec(1, Speaker::Their, "Hello everyone", "大家好", base),
            rec(
                2,
                Speaker::Mine,
                "我们先开始吧",
                "我们先开始吧。",
                base + 2_000,
            ),
        ]
    }

    #[test]
    fn format_parsing() {
        assert_eq!(ExportFormat::parse("txt").unwrap(), ExportFormat::Txt);
        assert_eq!(ExportFormat::parse("TEXT").unwrap(), ExportFormat::Txt);
        assert_eq!(ExportFormat::parse("md").unwrap(), ExportFormat::Markdown);
        assert_eq!(
            ExportFormat::parse("markdown").unwrap(),
            ExportFormat::Markdown
        );
        assert_eq!(ExportFormat::parse("srt").unwrap(), ExportFormat::Srt);
        assert_eq!(ExportFormat::parse(" JSON ").unwrap(), ExportFormat::Json);
        assert_eq!(ExportFormat::Json.extension(), "json");
        assert!(matches!(
            ExportFormat::parse("vtt"),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(ExportFormat::parse(""), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn clock_and_srt_timecode_formatting() {
        assert_eq!(format_clock(0), "00:00:00");
        assert_eq!(format_clock(65_000), "00:01:05");
        assert_eq!(format_clock(3_723_456), "01:02:03");
        assert_eq!(format_srt_timecode(0), "00:00:00,000");
        assert_eq!(format_srt_timecode(2_000), "00:00:02,000");
        assert_eq!(format_srt_timecode(3_723_045), "01:02:03,045");
    }

    #[test]
    fn txt_export_exact() {
        let out = render_export(&sample(), ExportFormat::Txt);
        assert_eq!(
            out,
            "[00:00:00] 对方: Hello everyone\n大家好\n\n[00:00:02] 我: 我们先开始吧\n我们先开始吧。\n"
        );
        assert_eq!(render_export(&[], ExportFormat::Txt), "");
    }

    #[test]
    fn txt_export_without_source_omits_source_line() {
        let r = vec![rec(1, Speaker::Their, "", "只有译文", 5_000)];
        assert_eq!(
            render_export(&r, ExportFormat::Txt),
            "[00:00:00] 对方\n只有译文\n"
        );
    }

    #[test]
    fn markdown_export_exact() {
        let out = render_export(&sample(), ExportFormat::Markdown);
        let expected = "\
# EchoSub 字幕记录

- **[00:00:00] 对方**
  - 原文：Hello everyone
  - 译文：大家好

- **[00:00:02] 我**
  - 原文：我们先开始吧
  - 译文：我们先开始吧。
";
        assert_eq!(out, expected);
        assert_eq!(
            render_export(&[], ExportFormat::Markdown),
            "# EchoSub 字幕记录\n"
        );
    }

    #[test]
    fn srt_export_exact() {
        let out = render_export(&sample(), ExportFormat::Srt);
        let expected = "\
1
00:00:00,000 --> 00:00:02,000
Hello everyone
大家好

2
00:00:02,000 --> 00:00:05,000
我们先开始吧
我们先开始吧。
";
        assert_eq!(out, expected);
        assert_eq!(render_export(&[], ExportFormat::Srt), "");
    }

    #[test]
    fn srt_caps_long_gaps_and_handles_equal_timestamps() {
        let base = 100_000i64;
        let records = vec![
            rec(1, Speaker::Their, "a", "甲", base),
            rec(2, Speaker::Their, "b", "乙", base + 20_000),
            rec(3, Speaker::Their, "c", "丙", base + 20_000),
        ];
        let out = render_export(&records, ExportFormat::Srt);
        // First block is capped at 8 s, the equal-timestamp block is 3 s.
        assert!(out.contains("1\n00:00:00,000 --> 00:00:08,000\n"));
        assert!(out.contains("2\n00:00:20,000 --> 00:00:23,000\n"));
        assert!(out.contains("3\n00:00:20,000 --> 00:00:23,000\n"));
    }

    #[test]
    fn json_export_is_camel_case_array() {
        let out = render_export(&sample(), ExportFormat::Json);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["speaker"], serde_json::json!("their"));
        assert_eq!(arr[0]["sourceText"], serde_json::json!("Hello everyone"));
        assert_eq!(arr[0]["translatedText"], serde_json::json!("大家好"));
        assert_eq!(arr[1]["speaker"], serde_json::json!("mine"));
        assert_eq!(arr[1]["createdAt"], serde_json::json!(1_700_000_002_000i64));
        assert!(out.ends_with('\n'));
    }
}
