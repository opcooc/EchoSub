//! File-backed audio source for replaying a WAV recording through the real
//! pipeline (e.g. end-to-end verification on a machine without an active audio
//! endpoint). Audio is paced in real time, 16 kHz mono chunks.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use subtitle_protocol::ApiError;

use crate::resampler::LinearResampler;
use crate::{AudioChunk, AudioSource, AudioSourceKind};

/// Plays a WAV file (PCM16 or IEEE float 32-bit) as a live 16 kHz mono stream.
pub struct WavFileAudioSource {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WavFileAudioSource {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            stop: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }

    /// Parse any supported WAV file into 16 kHz mono f32 samples.
    pub fn decode_16k_mono(path: &PathBuf) -> Result<Vec<f32>, ApiError> {
        let bytes = fs::read(path)
            .map_err(|e| ApiError::Engine(format!("无法读取音频文件 {}：{e}", path.display())))?;
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(ApiError::Engine("不是有效的 WAV 文件".to_string()));
        }
        let mut pos = 12usize;
        let mut channels = 0u16;
        let mut rate = 0u32;
        let mut bits = 0u16;
        let mut format_tag = 0u16;
        let mut data: Option<&[u8]> = None;
        while pos + 8 <= bytes.len() {
            let id = &bytes[pos..pos + 4];
            let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let body_start = pos + 8;
            let body_end = body_start.saturating_add(size).min(bytes.len());
            if id == b"fmt " && body_end - body_start >= 16 {
                format_tag = u16::from_le_bytes(bytes[body_start..body_start + 2].try_into().unwrap());
                channels = u16::from_le_bytes(bytes[body_start + 2..body_start + 4].try_into().unwrap());
                rate = u32::from_le_bytes(bytes[body_start + 4..body_start + 8].try_into().unwrap());
                bits = u16::from_le_bytes(bytes[body_start + 14..body_start + 16].try_into().unwrap());
            } else if id == b"data" {
                data = Some(&bytes[body_start..body_end]);
            }
            pos = body_start + size + (size & 1);
        }
        let data = data.ok_or_else(|| ApiError::Engine("WAV 缺少 data 块".to_string()))?;
        if channels == 0 || rate == 0 {
            return Err(ApiError::Engine("WAV 格式头无效".to_string()));
        }
        let is_float = format_tag == 3;
        if !(is_float && bits == 32) && !(format_tag == 1 && bits == 16) {
            return Err(ApiError::Engine(format!(
                "不支持的 WAV 编码：format={format_tag} bits={bits}"
            )));
        }
        let frame_bytes = (bits as usize / 8) * channels as usize;
        if frame_bytes == 0 {
            return Err(ApiError::Engine("WAV 帧大小无效".to_string()));
        }
        let frames = data.len() / frame_bytes;
        let mut interleaved = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            let off = i * frame_bytes;
            for c in 0..channels as usize {
                if is_float {
                    let b = &data[off + c * 4..off + c * 4 + 4];
                    interleaved.push(f32::from_le_bytes(b.try_into().unwrap()));
                } else {
                    let b = &data[off + c * 2..off + c * 2 + 2];
                    interleaved.push(i16::from_le_bytes(b.try_into().unwrap()) as f32 / 32768.0);
                }
            }
        }
        if rate == 16_000 && channels == 1 {
            return Ok(interleaved);
        }
        let mut resampler = LinearResampler::to_16k(rate, channels)?;
        let mut out = resampler.process(&interleaved);
        out.extend(resampler.flush());
        Ok(out)
    }
}

impl AudioSource for WavFileAudioSource {
    fn kind(&self) -> AudioSourceKind {
        AudioSourceKind::OutputAudio
    }

    fn start(&mut self, tx: Sender<AudioChunk>) -> Result<(), ApiError> {
        let samples = Self::decode_16k_mono(&self.path)?;
        if samples.is_empty() {
            return Err(ApiError::Engine("音频文件为空".to_string()));
        }
        self.stop.store(false, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        let stop = self.stop.clone();
        let running = self.running.clone();
        let thread = thread::Builder::new()
            .name("echosub-file-audio".to_string())
            .spawn(move || {
                let chunk_len = 320usize; // 20 ms
                let mut idx = 0usize;
                while !stop.load(Ordering::SeqCst) {
                    let chunk = if idx < samples.len() {
                        let end = (idx + chunk_len).min(samples.len());
                        let out = samples[idx..end].to_vec();
                        idx = end;
                        out
                    } else {
                        vec![0.0; chunk_len]
                    };
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    if tx.send(AudioChunk::new(chunk, ts)).is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                running.store(false, Ordering::SeqCst);
            })
            .map_err(|e| ApiError::Engine(format!("启动文件音源线程失败：{e}")))?;
        self.thread = Some(thread);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

#[allow(dead_code)]
fn _unused(_tx: Sender<()>) {
    let _ = mpsc::channel::<()>();
}
