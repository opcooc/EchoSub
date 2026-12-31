//! Real on-device ASR: TinyASR (GGUF, via audio.cpp CLI) + TinyLID language ID.
//!
//! ## Pipeline
//! 1. 16 kHz mono PCM arrives in 20 ms frames. An energy VAD segments speech
//!    with a 240 ms pre-roll, 700 ms end-of-utterance silence and a 12 s cap.
//! 2. Only on speech segments, TinyLID (`tinylid.bin.gz`, 78 languages, 4-bit
//!    Whisper-tiny encoder) predicts the spoken language. The language is
//!    mapped to the TinyASR GGUF pack that supports it.
//! 3. The speech segment is written as a temporary 16 kHz WAV and transcribed
//!    by `audiocpp_cli` (`--task asr --family tinyasr --model <pack>`), which
//!    runs the Zipformer2 transducer on CPU (~0.3 s for a 4 s clip).
//! 4. While an utterance is still open, a partial hypothesis is produced every
//!    ~2 s so StreamRevise can revise the subtitle live; endpointing emits the
//!    final hypothesis.
//!
//! `audio.cpp` v0.9.10-preview (TinyASR support added 2026-12-26) ships the
//! prebuilt `audiocpp_cli` used here; TinyLID runs in-process through the
//! `tinyasr` crate's `lid` module.

use std::collections::VecDeque;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use subtitle_protocol::ApiError;

use crate::{AsrConfig, AsrEngine, AsrHypothesis};

const SAMPLE_RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms
const PREROLL_FRAMES: usize = 12; // 240 ms
const SPEECH_RMS: f32 = 0.010;
const END_SILENCE_FRAMES: usize = 35; // 700 ms
const MIN_SPEECH_FRAMES: usize = 15; // 300 ms
const MAX_UTTERANCE_FRAMES: usize = 600; // 12 s
const PARTIAL_INTERVAL_FRAMES: usize = 100; // 2 s
const ASR_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Clone, Debug)]
struct LanguagePack {
    path: PathBuf,
    /// Lower-case language codes supported by this pack, e.g. `["en", "ru", "uk"]`.
    langs: Vec<String>,
}

impl LanguagePack {
    fn supports(&self, code: &str) -> bool {
        self.langs.iter().any(|l| l == code)
    }
    /// Language code to pass to `audiocpp_cli --language`.
    fn cli_lang(&self, wanted: Option<&str>) -> String {
        if let Some(w) = wanted {
            if let Some(found) = self.langs.iter().find(|l| l.as_str() == w) {
                return found.clone();
            }
        }
        if let Some(en) = self.langs.iter().find(|l| l.as_str() == "en") {
            return en.clone();
        }
        self.langs
            .first()
            .cloned()
            .unwrap_or_else(|| "en".to_string())
    }
}

fn normalize_lang_code(code: &str) -> String {
    let lower = code.trim().to_ascii_lowercase().replace('_', "-");
    let base = lower.split('-').next().unwrap_or(&lower).to_string();
    match base.as_str() {
        "yue" | "cmn" | "zh" => "zh".to_string(),
        "nb" | "nn" | "no" => "no".to_string(),
        other => other.to_string(),
    }
}

fn discover_packs(models_dir: &Path) -> Vec<LanguagePack> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(models_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if !(lower.starts_with("tinyasr-") && lower.ends_with(".gguf")) {
            continue;
        }
        // tinyasr-en-ru-uk-q4_0.gguf -> ["en", "ru", "uk"]
        let stem = lower
            .trim_start_matches("tinyasr-")
            .trim_end_matches(".gguf");
        let base = stem.split("-q").next().unwrap_or(stem);
        let langs: Vec<String> = base
            .split('-')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if langs.is_empty() {
            continue;
        }
        out.push(LanguagePack {
            path: entry.path(),
            langs,
        });
    }
    // Stable preference order: en packs first, then zh, then alphabetical.
    out.sort_by(|a, b| {
        let rank = |p: &LanguagePack| {
            if p.supports("en") {
                0
            } else if p.supports("zh") {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

fn load_tinylid(models_dir: &Path, threads: usize) -> Result<tinyasr::lid::Model, ApiError> {
    let gz = models_dir.join("tinylid.bin.gz");
    let raw = models_dir.join("tinylid.bin");
    let bytes = if gz.is_file() {
        let mut file = fs::File::open(&gz)
            .map_err(|e| ApiError::Engine(format!("无法打开 TinyLID 模型 {}：{e}", gz.display())))?;
        let mut decoder = flate2::read::GzDecoder::new(&mut file);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| ApiError::Engine(format!("解压 TinyLID 模型失败：{e}")))?;
        out
    } else if raw.is_file() {
        fs::read(&raw)
            .map_err(|e| ApiError::Engine(format!("无法读取 TinyLID 模型 {}：{e}", raw.display())))?
    } else {
        return Err(ApiError::Engine(format!(
            "未找到 TinyLID 模型：{}（请先下载 TinyLID 语种识别模型）",
            gz.display()
        )));
    };
    let mut model = tinyasr::lid::Model::from_bytes(&bytes)
        .map_err(|e| ApiError::Engine(format!("TinyLID 模型无效：{e}")))?;
    if threads > 1 {
        model.set_threads(threads);
    }
    Ok(model)
}

fn write_wav_pcm16(path: &Path, samples: &[f32]) -> Result<(), ApiError> {
    let data_len = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    buf.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(path, buf)
        .map_err(|e| ApiError::Engine(format!("写入临时 WAV 失败：{e}")))
}

fn parse_audio_cpp_stdout(stdout: &str) -> String {
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("speech_segments=") {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(rest.trim()) {
                let parts: Vec<String> = items
                    .iter()
                    .filter_map(|item| item.get("text").and_then(|v| v.as_str()))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !parts.is_empty() {
                    return parts.join(" ");
                }
            }
        }
    }
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("text_output=") {
            let t = rest.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

use serde_json::Value;

/// Real TinyASR engine (audio.cpp TinyASR-GGUF + TinyLID).
pub struct TinyAsrEngine {
    cli: PathBuf,
    models_dir: PathBuf,
    lid: Option<Arc<tinyasr::lid::Model>>,
    packs: Vec<LanguagePack>,
    forced_lang: Option<String>,
    threads: usize,

    // VAD / segmentation state
    pending: Vec<f32>,
    preroll: VecDeque<Vec<f32>>,
    buf: Vec<f32>,
    in_speech: bool,
    silence_frames: usize,
    speech_frames: usize,
    last_partial_len: usize,
    utterance_id: u64,
    utterance_start_sample: u64,
    sample_pos: u64,
    current_pack: Option<usize>,
    current_lang: Option<String>,
    last_detected: Option<(String, f32, bool)>,
    temp_seq: u64,
}

impl TinyAsrEngine {
    /// Construct from explicit paths (used by `CoreRuntime`).
    pub fn from_paths(
        cli: PathBuf,
        models_dir: PathBuf,
        source_lang: Option<String>,
        threads: usize,
    ) -> Result<Self, ApiError> {
        let packs = discover_packs(&models_dir);
        let forced_lang = source_lang
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_lang_code);
        let lid = if forced_lang.is_some() {
            load_tinylid(&models_dir, threads).ok().map(Arc::new)
        } else {
            Some(Arc::new(load_tinylid(&models_dir, threads)?))
        };
        Ok(Self {
            cli,
            models_dir,
            lid,
            packs,
            forced_lang,
            threads: threads.max(1),
            pending: Vec::new(),
            preroll: VecDeque::new(),
            buf: Vec::new(),
            in_speech: false,
            silence_frames: 0,
            speech_frames: 0,
            last_partial_len: 0,
            utterance_id: 1,
            utterance_start_sample: 0,
            sample_pos: 0,
            current_pack: None,
            current_lang: None,
            last_detected: None,
            temp_seq: 0,
        })
    }

    /// Construct from environment variables / [`AsrConfig`] (used by the
    /// generic factory): `ECHOSUB_AUDIO_CPP_CLI` and `ECHOSUB_MODELS_DIR`.
    pub fn from_env(cfg: &AsrConfig) -> Result<Self, ApiError> {
        let cli = std::env::var_os("ECHOSUB_AUDIO_CPP_CLI")
            .map(PathBuf::from)
            .or_else(|| cfg.model_path.as_ref().map(|p| PathBuf::from(p).join("audiocpp_cli.exe")))
            .or_else(|| which_in_path("audiocpp_cli.exe"))
            .ok_or_else(|| {
                ApiError::Engine(
                    "未配置 audio.cpp 运行时：请设置 ECHOSUB_AUDIO_CPP_CLI 或通过 CoreRuntime 配置 runtime/audiocpp"
                        .to_string(),
                )
            })?;
        let models_dir = std::env::var_os("ECHOSUB_MODELS_DIR")
            .map(PathBuf::from)
            .or_else(|| cfg.model_path.as_ref().map(PathBuf::from))
            .ok_or_else(|| {
                ApiError::Engine("未配置 TinyASR 模型目录：请设置 ECHOSUB_MODELS_DIR".to_string())
            })?;
        Self::from_paths(cli, models_dir, cfg.source_lang.clone(), 4)
    }

    /// Fallible constructor for factory callers.
    pub fn try_load(cfg: &AsrConfig) -> Result<Self, ApiError> {
        Self::from_env(cfg)
    }

    pub fn new() -> Self {
        Self {
            cli: PathBuf::new(),
            models_dir: PathBuf::new(),
            lid: None,
            packs: Vec::new(),
            forced_lang: None,
            threads: 4,
            pending: Vec::new(),
            preroll: VecDeque::new(),
            buf: Vec::new(),
            in_speech: false,
            silence_frames: 0,
            speech_frames: 0,
            last_partial_len: 0,
            utterance_id: 1,
            utterance_start_sample: 0,
            sample_pos: 0,
            current_pack: None,
            current_lang: None,
            last_detected: None,
            temp_seq: 0,
        }
    }

    pub fn not_wired_error() -> ApiError {
        ApiError::Engine("TinyASR native engine requires audio.cpp runtime + TinyASR GGUF pack + TinyLID model".to_string())
    }

    fn reset_utterance(&mut self) {
        self.buf.clear();
        self.in_speech = false;
        self.silence_frames = 0;
        self.speech_frames = 0;
        self.last_partial_len = 0;
        self.current_pack = None;
        self.current_lang = None;
    }

    /// Detect spoken language on a speech segment via TinyLID and resolve the
    /// language pack. Only called on VAD speech segments.
    fn detect_language(&mut self, samples: &[f32]) -> Result<(String, f32, bool), ApiError> {
        if let Some(forced) = self.forced_lang.clone() {
            let supported = self.packs.iter().any(|p| p.supports(&forced));
            self.last_detected = Some((forced.clone(), 1.0, supported));
            return Ok((forced, 1.0, supported));
        }
        if let Some(lid) = &self.lid {
            let probs = lid.predict(samples, tinyasr::lid::Mode::Fast);
            let top = lid.top(&probs, 1);
            if let Some((raw, conf)) = top.first() {
                let code = normalize_lang_code(raw);
                let supported = self.packs.iter().any(|p| p.supports(&code));
                self.last_detected = Some((code.clone(), *conf, supported));
                return Ok((code, *conf, supported));
            }
        }
        // Fallback: text/engine heuristic isn't available before ASR; pick the
        // first pack and its preferred language.
        let fallback = self
            .packs
            .first()
            .map(|p| p.cli_lang(None))
            .unwrap_or_else(|| "en".to_string());
        self.last_detected = Some((fallback.clone(), 0.0, false));
        Ok((fallback, 0.0, false))
    }

    fn select_pack(&mut self, code: &str) -> Option<usize> {
        if let Some(idx) = self.packs.iter().position(|p| p.supports(code)) {
            self.current_pack = Some(idx);
            self.current_lang = Some(code.to_string());
            return Some(idx);
        }
        // Prefer an English pack, else the first available pack.
        let fallback = self
            .packs
            .iter()
            .position(|p| p.supports("en"))
            .or_else(|| if self.packs.is_empty() { None } else { Some(0) })?;
        let lang = self.packs[fallback].cli_lang(None);
        self.current_pack = Some(fallback);
        self.current_lang = Some(lang);
        Some(fallback)
    }

    fn ensure_language(&mut self, samples: &[f32]) -> Result<(), ApiError> {
        if self.current_pack.is_some() && self.current_lang.is_some() {
            return Ok(());
        }
        if self.packs.is_empty() {
            return Err(ApiError::Engine(format!(
                "未找到 TinyASR GGUF 语言包（{}）",
                self.models_dir.display()
            )));
        }
        let (code, _, _) = self.detect_language(samples)?;
        self.select_pack(&code);
        Ok(())
    }

    fn run_cli(&mut self, samples: &[f32]) -> Result<String, ApiError> {
        self.ensure_language(samples)?;
        let pack_idx = self
            .current_pack
            .ok_or_else(|| ApiError::Engine("没有可用的 TinyASR 语言包".to_string()))?;
        let lang = self
            .current_lang
            .clone()
            .unwrap_or_else(|| self.packs[pack_idx].cli_lang(None));
        let pack_path = self.packs[pack_idx].path.clone();
        if !self.cli.is_file() {
            return Err(ApiError::Engine(format!(
                "未找到 audio.cpp 运行时：{}",
                self.cli.display()
            )));
        }
        self.temp_seq += 1;
        let wav = std::env::temp_dir().join(format!(
            "echosub-asr-{}-{}.wav",
            std::process::id(),
            self.temp_seq
        ));
        write_wav_pcm16(&wav, samples)?;

        let mut cmd = Command::new(&self.cli);
        cmd.arg("--task")
            .arg("asr")
            .arg("--family")
            .arg("tinyasr")
            .arg("--model")
            .arg(&pack_path)
            .arg("--backend")
            .arg("cpu")
            .arg("--threads")
            .arg(self.threads.to_string())
            .arg("--audio")
            .arg(&wav)
            .arg("--language")
            .arg(&lang)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Some(parent) = self.cli.parent() {
            cmd.current_dir(parent);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| ApiError::Engine(format!("无法启动 audio.cpp CLI：{e}")))?;
        let deadline = Instant::now() + ASR_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = fs::remove_file(&wav);
                        return Err(ApiError::Engine("TinyASR 识别超时".to_string()));
                    }
                    std::thread::sleep(Duration::from_millis(8));
                }
                Err(e) => {
                    let _ = fs::remove_file(&wav);
                    return Err(ApiError::Engine(format!("等待 TinyASR 进程失败：{e}")));
                }
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|e| ApiError::Engine(format!("读取 TinyASR 输出失败：{e}")))?;
        let _ = fs::remove_file(&wav);
        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(parse_audio_cpp_stdout(&stdout))
    }

    fn hypothesis(&self, text: String, is_final: bool) -> AsrHypothesis {
        let start_ms = (self.utterance_start_sample * 1000 / SAMPLE_RATE as u64) as u32;
        let end_ms = (self.sample_pos * 1000 / SAMPLE_RATE as u64) as u32;
        AsrHypothesis {
            text,
            is_final,
            utterance_id: self.utterance_id,
            start_ms,
            end_ms: end_ms.max(start_ms),
        }
    }
}

fn which_in_path(exe: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

impl Default for TinyAsrEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AsrEngine for TinyAsrEngine {
    fn name(&self) -> &str {
        "tinyasr"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        if !self.cli.is_file() {
            return Err(ApiError::Engine(format!(
                "未配置 audio.cpp 运行时：{}（请检查 runtime/audiocpp）",
                self.cli.display()
            )));
        }
        if self.packs.is_empty() {
            let packs = discover_packs(&self.models_dir);
            if packs.is_empty() {
                return Err(ApiError::Engine(format!(
                    "未找到 TinyASR GGUF 语言包：{}",
                    self.models_dir.display()
                )));
            }
            self.packs = packs;
        }
        if self.lid.is_none() && self.forced_lang.is_none() {
            self.lid = Some(Arc::new(load_tinylid(&self.models_dir, self.threads)?));
        }
        Ok(())
    }

    fn feed(&mut self, pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        let mut out = Vec::new();
        self.pending.extend_from_slice(pcm);
        while self.pending.len() >= FRAME {
            let frame: Vec<f32> = self.pending.drain(..FRAME).collect();
            self.sample_pos += FRAME as u64;
            let rms = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
            let speech = rms >= SPEECH_RMS;
            if !self.in_speech {
                if speech {
                    self.in_speech = true;
                    self.silence_frames = 0;
                    self.speech_frames = 1;
                    self.utterance_start_sample = self
                        .sample_pos
                        .saturating_sub((PREROLL_FRAMES * FRAME) as u64);
                    self.buf.clear();
                    for pre in self.preroll.drain(..) {
                        self.buf.extend_from_slice(&pre);
                    }
                    self.buf.extend_from_slice(&frame);
                    self.last_partial_len = 0;
                    self.current_pack = None;
                    self.current_lang = None;
                } else {
                    if self.preroll.len() >= PREROLL_FRAMES {
                        self.preroll.pop_front();
                    }
                    self.preroll.push_back(frame);
                }
                continue;
            }

            self.buf.extend_from_slice(&frame);
            if speech {
                self.speech_frames += 1;
                self.silence_frames = 0;
            } else {
                self.silence_frames += 1;
            }

            let buf_len = self.buf.len();
            let partial_due = buf_len >= PARTIAL_INTERVAL_FRAMES * FRAME
                && buf_len.saturating_sub(self.last_partial_len) >= PARTIAL_INTERVAL_FRAMES * FRAME;
            let final_due = self.silence_frames >= END_SILENCE_FRAMES
                || buf_len >= MAX_UTTERANCE_FRAMES * FRAME;

            if final_due {
                if self.speech_frames >= MIN_SPEECH_FRAMES {
                    let samples = std::mem::take(&mut self.buf);
                    let start_sample = self.utterance_start_sample;
                    let end_sample = self.sample_pos;
                    self.utterance_start_sample = start_sample;
                    self.sample_pos = end_sample;
                    match self.run_cli(&samples) {
                        Ok(text) if !text.trim().is_empty() => {
                            out.push(self.hypothesis(text.trim().to_string(), true));
                            self.utterance_id += 1;
                        }
                        Ok(_) => {}
                        Err(err) => log_error(&err),
                    }
                }
                self.reset_utterance();
            } else if partial_due {
                if self.speech_frames >= MIN_SPEECH_FRAMES {
                    let samples = self.buf.clone();
                    match self.run_cli(&samples) {
                        Ok(text) if !text.trim().is_empty() => {
                            out.push(self.hypothesis(text.trim().to_string(), false));
                        }
                        Ok(_) => {}
                        Err(err) => log_error(&err),
                    }
                    self.last_partial_len = self.buf.len();
                } else {
                    self.last_partial_len = self.buf.len();
                }
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<AsrHypothesis> {
        let mut out = Vec::new();
        if self.in_speech && self.speech_frames >= MIN_SPEECH_FRAMES {
            let samples = std::mem::take(&mut self.buf);
            if let Ok(text) = self.run_cli(&samples) {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    out.push(self.hypothesis(text, true));
                    self.utterance_id += 1;
                }
            }
        }
        self.reset_utterance();
        out
    }

    fn reset(&mut self) {
        self.pending.clear();
        self.preroll.clear();
        self.reset_utterance();
    }

    fn detected_language(&self) -> Option<(String, f32, bool)> {
        self.last_detected.clone()
    }
}

fn log_error(err: &ApiError) {
    // Keep the engine non-fatal: errors are surfaced via the pipeline loop.
    eprintln!("[subtitle-asr] TinyASR error: {err}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_writer_has_valid_header() {
        let p = std::env::temp_dir().join("echosub-asr-test.wav");
        write_wav_pcm16(&p, &[0.0, 0.5, -0.5]).unwrap();
        let bytes = fs::read(&p).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(bytes.len(), 44 + 6);
        let _ = fs::remove_file(p);
    }

    #[test]
    fn parses_audio_cpp_stdout_segments_and_text() {
        let out = "family=tinyasr\ntask=asr\nspeech_segments=[{\"start_sample\":0,\"end_sample\":24320,\"text\":\"Good morning, everyone.\"},{\"start_sample\":30720,\"end_sample\":59136,\"text\":\"Thanks for joining.\"}]\ntext_output=Good morning, everyone. Thanks for joining.";
        assert_eq!(
            parse_audio_cpp_stdout(out),
            "Good morning, everyone. Thanks for joining."
        );
        assert_eq!(parse_audio_cpp_stdout("text_output=Hello"), "Hello");
        assert_eq!(parse_audio_cpp_stdout("nothing"), "");
    }

    #[test]
    fn normalizes_language_codes() {
        assert_eq!(normalize_lang_code("zh-Hant"), "zh");
        assert_eq!(normalize_lang_code("en_US"), "en");
        assert_eq!(normalize_lang_code("RU"), "ru");
    }

    #[test]
    fn missing_runtime_reports_clear_error() {
        let mut e = TinyAsrEngine::new();
        let err = e.load(&AsrConfig::default()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(_)));
    }
}
