//! Audio primitives for the EchoSub pipeline: ring buffer, linear resampler to
//! 16 kHz mono, a simple energy-based VAD, and platform capture trait stubs.
//!
//! The pipeline contract (architecture doc §3.2) is that every downstream
//! component consumes **16 kHz mono f32 PCM**. [`LinearResampler`] and
//! [`AudioChunk`] enforce that boundary.

use serde::{Deserialize, Serialize};
use std::sync::mpsc;

use subtitle_protocol::ApiError;

pub mod capture;
pub mod file;
pub mod wasapi;
pub mod resampler;
pub mod ring_buffer;
pub mod vad;

pub use capture::{
    AndroidAudioCapture, AudioCapture, CoreAudioCapture, WasapiLoopbackCapture, WasapiMicCapture,
};
pub use resampler::{
    downmix_to_mono, resample_to_16k_mono, rms, LinearResampler, TARGET_SAMPLE_RATE,
};
pub use ring_buffer::RingBuffer;
pub use file::WavFileAudioSource;
pub use vad::{EnergyVad, SpeechSegment, VadConfig};

/// A block of PCM audio on its way through the pipeline.
///
/// After [`LinearResampler`] processing, `samples` is always 16 kHz mono f32.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioChunk {
    /// Mono f32 samples (16 kHz by convention).
    pub samples: Vec<f32>,
    /// Unix milliseconds of the first sample in the chunk.
    pub ts_ms: u64,
}

impl AudioChunk {
    pub fn new(samples: Vec<f32>, ts_ms: u64) -> Self {
        Self { samples, ts_ms }
    }

    /// Duration of this chunk in milliseconds at `sample_rate`.
    pub fn duration_ms(&self, sample_rate: u32) -> u64 {
        if sample_rate == 0 {
            return 0;
        }
        (self.samples.len() as u64 * 1000) / sample_rate as u64
    }
}

/// Which physical/logical audio source a chunk comes from.
///
/// Serializes as `"output"` (system output / loopback, remote participants)
/// or `"mic"` (microphone, the local user).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AudioSourceKind {
    #[serde(rename = "output")]
    OutputAudio,
    #[serde(rename = "mic")]
    Microphone,
}

impl AudioSourceKind {
    /// Wire name: `"output"` or `"mic"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            AudioSourceKind::OutputAudio => "output",
            AudioSourceKind::Microphone => "mic",
        }
    }

    /// Parse `"output"` / `"mic"`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "output" => Some(AudioSourceKind::OutputAudio),
            "mic" => Some(AudioSourceKind::Microphone),
            _ => None,
        }
    }

    /// `AudioLevelEvent.source` string for this kind.
    pub const fn event_source(self) -> &'static str {
        self.as_str()
    }
}

impl std::fmt::Display for AudioSourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A captured audio source that pushes 16 kHz mono f32 chunks into `tx`.
///
/// Mirrors the architecture doc §4.1:
/// ```ignore
/// fn start(&mut self, tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError>;
/// fn stop(&mut self);
/// ```
///
/// Platform implementations live in [`capture`] and are currently stubs.
pub trait AudioSource: Send {
    /// Which kind of source this is (output loopback vs microphone).
    fn kind(&self) -> AudioSourceKind;

    /// Start producing 16 kHz mono f32 [`AudioChunk`]s on `tx`.
    ///
    /// Returns an [`ApiError::Engine`] if the backend is not wired / the device
    /// cannot be opened, or [`ApiError::Permission`] when OS capture permission
    /// was denied.
    fn start(&mut self, tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError>;

    /// Stop producing audio and release the device. Idempotent.
    fn stop(&mut self);

    /// Whether capture is currently active.
    fn is_running(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_source_kind_wire_names() {
        assert_eq!(AudioSourceKind::OutputAudio.as_str(), "output");
        assert_eq!(AudioSourceKind::Microphone.as_str(), "mic");
        assert_eq!(
            AudioSourceKind::parse("output"),
            Some(AudioSourceKind::OutputAudio)
        );
        assert_eq!(
            AudioSourceKind::parse("mic"),
            Some(AudioSourceKind::Microphone)
        );
        assert_eq!(AudioSourceKind::parse("speaker"), None);
        assert_eq!(AudioSourceKind::OutputAudio.to_string(), "output");

        assert_eq!(
            serde_json::to_value(AudioSourceKind::OutputAudio).unwrap(),
            serde_json::json!("output")
        );
        assert_eq!(
            serde_json::to_value(AudioSourceKind::Microphone).unwrap(),
            serde_json::json!("mic")
        );
        let back: AudioSourceKind = serde_json::from_value(serde_json::json!("mic")).unwrap();
        assert_eq!(back, AudioSourceKind::Microphone);
        assert!(
            serde_json::from_value::<AudioSourceKind>(serde_json::json!("outputAudio")).is_err()
        );
    }

    #[test]
    fn audio_chunk_json_and_duration() {
        let c = AudioChunk::new(vec![0.0; 1600], 1_700_000_000_000);
        assert_eq!(c.duration_ms(16_000), 100);
        assert_eq!(c.duration_ms(0), 0);
        let v = serde_json::to_value(&c).unwrap();
        assert!(v.get("samples").is_some());
        assert_eq!(v["tsMs"], serde_json::json!(1_700_000_000_000i64));
    }
}
