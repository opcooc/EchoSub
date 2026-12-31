//! Test-only support: deterministic mock engines and synthetic audio for
//! unit tests. This module is compiled only under `cfg(test)` or the
//! `test-support` feature and is never linked into the production binary.

use std::sync::Arc;
use std::time::Duration;

use subtitle_protocol::{ApiError, CaptureConfig, MetricsSnapshot, Speaker};
use tokio::sync::broadcast;

use crate::events::AppEvent;
use crate::metrics::MetricsCollector;
use crate::runtime::CoreRuntime;

/// Sample rate of generated demo audio (16 kHz mono).
pub const DEMO_SAMPLE_RATE: u32 = 16_000;
/// Default tick length (ms) of the demo audio generator / runtime loop.
pub const DEMO_TICK_MS: u32 = 100;

/// One scripted demo line: a speech burst for `speaker` followed by a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct DemoLine {
    pub speaker: Speaker,
    /// Voiced tone length in milliseconds.
    pub speech_ms: u32,
    /// Trailing silence in milliseconds (must exceed MockAsr's 500 ms endpoint
    /// so the final hypothesis fires before the next line starts).
    pub gap_ms: u32,
    /// Tone frequency (just needs to differ per speaker; the demo is synthetic).
    pub freq_hz: f32,
    /// Peak amplitude (`0.8` -> RMS ~0.566, well above the energy threshold).
    pub amplitude: f32,
}

/// Default script: alternating `Their` / `Mine` lines, 600 ms speech + 600 ms gap.
pub fn default_demo_lines() -> Vec<DemoLine> {
    let mk = |speaker: Speaker, freq_hz: f32| DemoLine {
        speaker,
        speech_ms: 600,
        gap_ms: 600,
        freq_hz,
        amplitude: 0.8,
    };
    vec![
        mk(Speaker::Their, 220.0),
        mk(Speaker::Mine, 330.0),
        mk(Speaker::Their, 220.0),
        mk(Speaker::Mine, 330.0),
        mk(Speaker::Their, 220.0),
        mk(Speaker::Mine, 330.0),
        mk(Speaker::Their, 220.0),
        mk(Speaker::Mine, 330.0),
    ]
}

/// Deterministic synthetic audio generator for the demo pipeline.
#[derive(Clone, Debug)]
pub struct DemoDriver {
    sample_rate: u32,
    tick_ms: u32,
    lines: Vec<DemoLine>,
    line_index: usize,
    line_pos_ms: u32,
    clock_ms: u64,
}

impl Default for DemoDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoDriver {
    /// Driver with [`default_demo_lines`] and 100 ms ticks.
    pub fn new() -> Self {
        Self::with_lines(default_demo_lines())
    }

    /// Driver with a custom script (an empty script falls back to the default).
    pub fn with_lines(lines: Vec<DemoLine>) -> Self {
        let lines = if lines.is_empty() {
            default_demo_lines()
        } else {
            lines
        };
        Self {
            sample_rate: DEMO_SAMPLE_RATE,
            tick_ms: DEMO_TICK_MS,
            lines,
            line_index: 0,
            line_pos_ms: 0,
            clock_ms: 0,
        }
    }

    /// Override the chunk length in milliseconds (default 100).
    pub fn with_tick_ms(mut self, tick_ms: u32) -> Self {
        self.tick_ms = tick_ms.max(1);
        self
    }

    pub fn tick_ms(&self) -> u32 {
        self.tick_ms
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn lines(&self) -> &[DemoLine] {
        &self.lines
    }

    /// Restart from the first line at t = 0.
    pub fn reset(&mut self) {
        self.line_index = 0;
        self.line_pos_ms = 0;
        self.clock_ms = 0;
    }

    /// Generate the next chunk: `(speaker, 16 kHz mono f32 samples, ts_ms)`.
    ///
    /// Speech parts are a pure sine tone, gap parts are digital silence. The
    /// script cycles forever.
    pub fn next_chunk(&mut self) -> (Speaker, Vec<f32>, u64) {
        let line = self.lines[self.line_index % self.lines.len()].clone();
        let total = (line.speech_ms + line.gap_ms).max(1);
        let pos = self.line_pos_ms;
        let in_speech = pos < line.speech_ms;
        let remaining = if in_speech {
            line.speech_ms - pos
        } else {
            total - pos
        };
        let chunk_ms = remaining.min(self.tick_ms).max(1);
        let n = ((self.sample_rate as u64 * chunk_ms as u64) / 1000) as usize;

        let samples = if in_speech {
            let t0 = pos as f32 / 1000.0;
            let sr = self.sample_rate as f32;
            let w = 2.0 * std::f32::consts::PI * line.freq_hz;
            (0..n)
                .map(|i| {
                    let t = t0 + i as f32 / sr;
                    line.amplitude * (w * t).sin()
                })
                .collect()
        } else {
            vec![0.0; n]
        };

        let ts_ms = self.clock_ms;
        self.clock_ms += chunk_ms as u64;
        self.line_pos_ms += chunk_ms;
        if self.line_pos_ms >= total {
            self.line_pos_ms = 0;
            self.line_index = (self.line_index + 1) % self.lines.len();
        }
        (line.speaker, samples, ts_ms)
    }
}

/// Wrapper around [`CoreRuntime`] that generates demo subtitles for both
/// speakers as soon as it is started (no audio devices, no models).
pub struct MockRuntime {
    runtime: CoreRuntime,
}

impl Default for MockRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl MockRuntime {
    pub fn new() -> Self {
        Self {
            runtime: CoreRuntime::new(),
        }
    }

    pub fn with_metrics(metrics: Arc<MetricsCollector>) -> Self {
        Self {
            runtime: CoreRuntime::with_metrics(metrics),
        }
    }

    /// Start with both `"their"` and `"mine"` sources enabled (demo mode).
    pub async fn start(&self) -> Result<(), ApiError> {
        self.runtime.start(CoreRuntime::demo_config()).await
    }

    /// Start with a specific capture config.
    pub async fn start_with(&self, cfg: CaptureConfig) -> Result<(), ApiError> {
        self.runtime.start(cfg).await
    }

    pub async fn stop(&self) -> Result<(), ApiError> {
        self.runtime.stop().await
    }

    pub async fn pause(&self) -> Result<(), ApiError> {
        self.runtime.pause().await
    }

    pub async fn resume(&self) -> Result<(), ApiError> {
        self.runtime.resume().await
    }

    /// Subscribe to the live event stream (`Subtitle`, `AudioLevel`, ...).
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.runtime.subscribe()
    }

    pub fn metrics(&self) -> MetricsSnapshot {
        self.runtime.metrics()
    }

    pub fn is_running(&self) -> bool {
        self.runtime.is_running()
    }

    pub fn runtime(&self) -> &CoreRuntime {
        &self.runtime
    }

    pub fn into_runtime(self) -> CoreRuntime {
        self.runtime
    }
}

/// Wait up to `total` for the next subtitle on `rx` (helper for tests / demos).
pub async fn next_subtitle(
    rx: &mut broadcast::Receiver<AppEvent>,
    total: Duration,
) -> Option<subtitle_protocol::Subtitle> {
    let deadline = tokio::time::Instant::now() + total;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Ok(AppEvent::Subtitle(s))) => return Some(s),
            Ok(Ok(_)) => continue,
            Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_driver_produces_alternating_speech_and_silence_chunks() {
        let mut d = DemoDriver::new();
        assert_eq!(d.tick_ms(), 100);
        assert_eq!(d.sample_rate(), 16_000);
        assert_eq!(d.lines().len(), 8);

        let mut chunks = Vec::new();
        for _ in 0..12 {
            chunks.push(d.next_chunk());
        }
        // Line 1: their speech 600ms (6 chunks) + gap 600ms (6 chunks).
        for (i, (speaker, samples, ts)) in chunks.iter().enumerate() {
            assert_eq!(*speaker, Speaker::Their, "chunk {i}");
            assert_eq!(samples.len(), 1600, "100 ms at 16 kHz");
            assert_eq!(*ts, i as u64 * 100);
            let level = subtitle_audio::rms(samples);
            if i < 6 {
                assert!(level > 0.5, "speech chunk {i} rms={level}");
            } else {
                assert_eq!(level, 0.0, "gap chunk {i} is silent");
            }
        }
        // Chunk 13 starts the Mine line.
        let (speaker, samples, ts) = d.next_chunk();
        assert_eq!(speaker, Speaker::Mine);
        assert_eq!(ts, 1200);
        assert!(subtitle_audio::rms(&samples) > 0.5);
    }

    #[test]
    fn demo_driver_cycles_script_and_resets() {
        let lines = vec![
            DemoLine {
                speaker: Speaker::Mine,
                speech_ms: 100,
                gap_ms: 100,
                freq_hz: 440.0,
                amplitude: 0.8,
            },
            DemoLine {
                speaker: Speaker::Their,
                speech_ms: 100,
                gap_ms: 100,
                freq_hz: 440.0,
                amplitude: 0.8,
            },
        ];
        let mut d = DemoDriver::with_lines(lines);
        let mut speakers = Vec::new();
        for _ in 0..8 {
            speakers.push(d.next_chunk().0);
        }
        assert_eq!(
            speakers,
            vec![
                Speaker::Mine,
                Speaker::Mine,
                Speaker::Their,
                Speaker::Their,
                Speaker::Mine,
                Speaker::Mine,
                Speaker::Their,
                Speaker::Their
            ]
        );
        d.reset();
        assert_eq!(d.next_chunk().2, 0);
    }

    #[test]
    fn empty_lines_fall_back_to_default() {
        let d = DemoDriver::with_lines(Vec::new());
        assert_eq!(d.lines().len(), default_demo_lines().len());
    }

    #[tokio::test]
    async fn mock_runtime_starts_and_stops() {
        let mock = MockRuntime::new();
        assert!(!mock.is_running());
        mock.start().await.unwrap();
        assert!(mock.is_running());
        assert!(matches!(mock.start().await, Err(ApiError::Invalid(_))));
        mock.stop().await.unwrap();
        assert!(!mock.is_running());
    }
}
