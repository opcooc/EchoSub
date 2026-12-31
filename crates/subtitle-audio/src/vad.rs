//! Simple energy-based voice activity detector.
//!
//! This is a dependency-free stand-in for Silero VAD (architecture doc §4.3):
//! the frame energy (RMS amplitude, `0.0..=1.0`) is compared against
//! [`VadConfig::threshold`] (default `0.5`). It emits a stream of
//! [`SpeechSegment`]s:
//!
//! * `is_final == false` — periodic partial snapshots while the speaker keeps
//!   talking (every [`VadConfig::partial_interval_ms`], default 400 ms);
//! * `is_final == true` — emitted after `silence_ms` of trailing silence, or
//!   when the sentence reaches `max_sentence_ms` (forced cut, default 12 s).
//!
//! When `tinyasr` is the ASR engine its built-in Silero VAD replaces this
//! detector (architecture §4.4); `EnergyVad` is used for windowed engines
//! (whisper.cpp, cloud ASR) and for tests/demo.

use crate::resampler::rms;
use crate::ring_buffer::RingBuffer;

/// A detected speech interval. Partial segments (`is_final == false`) are
/// snapshots of the in-progress sentence; final segments are endpointed.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechSegment {
    /// Segment start on the feed timeline (milliseconds).
    pub start_ms: u32,
    /// Segment end on the feed timeline (milliseconds).
    pub end_ms: u32,
    /// 16 kHz mono f32 PCM. For partials this is everything accumulated so far.
    pub pcm: Vec<f32>,
    /// `true` once the endpoint / max-sentence cut has fired.
    pub is_final: bool,
}

/// Tuning knobs for [`EnergyVad`]. Defaults mirror the architecture doc §4.3
/// and the UI defaults in `AppSettings` (0.5 / 500 ms / 12 s).
#[derive(Clone, Debug, PartialEq)]
pub struct VadConfig {
    /// RMS speech threshold (`0.0..=1.0`); default `0.5`.
    pub threshold: f32,
    /// Trailing silence needed to endpoint a sentence; default `500` ms.
    pub silence_ms: u32,
    /// Maximum sentence length before a forced cut; default `12000` ms.
    pub max_sentence_ms: u32,
    /// Audio kept as pre-roll before the first voiced frame; default `200` ms.
    pub speech_pad_ms: u32,
    /// Interval between partial segment snapshots; `0` disables partials.
    /// Default `400` ms.
    pub partial_interval_ms: u32,
    /// Analysis frame length; default `20` ms.
    pub frame_ms: u32,
    /// Sample rate of the PCM passed to [`EnergyVad::feed`]; default 16 kHz.
    pub sample_rate: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.5,
            silence_ms: 500,
            max_sentence_ms: 12_000,
            speech_pad_ms: 200,
            partial_interval_ms: 400,
            frame_ms: 20,
            sample_rate: 16_000,
        }
    }
}

/// Energy-based VAD. Feed 16 kHz mono PCM with [`feed`](Self::feed).
#[derive(Debug, Clone)]
pub struct EnergyVad {
    cfg: VadConfig,
    frame_size: usize,
    /// Samples not yet forming a complete analysis frame.
    pending: Vec<f32>,
    /// Pre-roll audio kept before speech onset (bounded by `speech_pad_ms`).
    preroll: RingBuffer<f32>,
    in_speech: bool,
    segment_start_ms: u64,
    segment_pcm: Vec<f32>,
    /// Duration of voiced audio accumulated in the current segment.
    speech_ms: u32,
    /// Trailing silence accumulated in the current segment.
    silence_ms: u32,
    /// Next `speech_ms` value at which a partial snapshot is due.
    next_partial_at_ms: u32,
    /// Timeline clock: `ts_ms` of the next sample to process.
    clock_ms: u64,
}

impl EnergyVad {
    /// Create a VAD from `cfg` (invalid `sample_rate` / `frame_ms` fall back to
    /// the 16 kHz / 20 ms defaults).
    pub fn new(mut cfg: VadConfig) -> Self {
        let defaults = VadConfig::default();
        if cfg.sample_rate == 0 {
            cfg.sample_rate = defaults.sample_rate;
        }
        if cfg.frame_ms == 0 {
            cfg.frame_ms = defaults.frame_ms;
        }
        let frame_size = ((cfg.sample_rate as u64 * cfg.frame_ms as u64) / 1000).max(1) as usize;
        let preroll_len = ((cfg.sample_rate as u64 * cfg.speech_pad_ms as u64) / 1000) as usize;
        Self {
            cfg,
            frame_size,
            pending: Vec::new(),
            preroll: RingBuffer::new(preroll_len),
            in_speech: false,
            segment_start_ms: 0,
            segment_pcm: Vec::new(),
            speech_ms: 0,
            silence_ms: 0,
            next_partial_at_ms: 0,
            clock_ms: 0,
        }
    }

    /// VAD with [`VadConfig::default`].
    pub fn with_defaults() -> Self {
        Self::new(VadConfig::default())
    }

    pub fn config(&self) -> &VadConfig {
        &self.cfg
    }

    /// Whether a sentence is currently open.
    pub fn is_speech(&self) -> bool {
        self.in_speech
    }

    /// Samples per analysis frame.
    pub fn frame_size(&self) -> usize {
        self.frame_size
    }

    /// Feed 16 kHz mono PCM. `ts_ms` is the timeline position of the first
    /// sample in `samples`; segment timestamps are reported on this timeline.
    pub fn feed(&mut self, samples: &[f32], ts_ms: u64) -> Vec<SpeechSegment> {
        let mut out = Vec::new();
        if samples.is_empty() {
            return out;
        }
        self.clock_ms = ts_ms;
        self.pending.extend_from_slice(samples);
        let pending = std::mem::take(&mut self.pending);
        let mut offset = 0usize;
        let frame_ms =
            ((self.frame_size as u64 * 1000) / self.cfg.sample_rate as u64).max(1) as u32;
        while pending.len() - offset >= self.frame_size {
            let frame = &pending[offset..offset + self.frame_size];
            offset += self.frame_size;
            self.process_frame(frame, frame_ms, &mut out);
        }
        if offset < pending.len() {
            self.pending = pending[offset..].to_vec();
        }
        out
    }

    /// Finalize any in-progress sentence at end-of-stream. Returns the final
    /// segment if one was open, otherwise `None`.
    pub fn flush(&mut self) -> Option<SpeechSegment> {
        if !self.in_speech {
            self.pending.clear();
            return None;
        }
        if !self.pending.is_empty() {
            let remaining = std::mem::take(&mut self.pending);
            let extra_ms = ((remaining.len() as u64 * 1000) / self.cfg.sample_rate as u64) as u32;
            self.segment_pcm.extend_from_slice(&remaining);
            self.clock_ms += extra_ms as u64;
        }
        let seg = SpeechSegment {
            start_ms: self.segment_start_ms.min(u32::MAX as u64) as u32,
            end_ms: self.clock_ms.min(u32::MAX as u64) as u32,
            pcm: std::mem::take(&mut self.segment_pcm),
            is_final: true,
        };
        self.reset_sentence();
        Some(seg)
    }

    /// Drop any in-progress sentence and buffered audio.
    pub fn reset(&mut self) {
        self.pending.clear();
        self.preroll.clear();
        self.in_speech = false;
        self.segment_pcm.clear();
        self.speech_ms = 0;
        self.silence_ms = 0;
        self.next_partial_at_ms = 0;
        self.clock_ms = 0;
    }

    fn reset_sentence(&mut self) {
        self.in_speech = false;
        self.segment_pcm.clear();
        self.speech_ms = 0;
        self.silence_ms = 0;
        self.next_partial_at_ms = 0;
        self.preroll.clear();
    }

    fn process_frame(&mut self, frame: &[f32], frame_ms: u32, out: &mut Vec<SpeechSegment>) {
        let voiced = rms(frame) >= self.cfg.threshold;
        let frame_end_ms = self.clock_ms + frame_ms as u64;

        if !self.in_speech {
            if voiced {
                // Speech onset: prepend the pre-roll so word beginnings are kept.
                self.in_speech = true;
                let pad_samples = self.preroll.len();
                let pad_ms = (pad_samples as u64 * 1000) / self.cfg.sample_rate as u64;
                self.segment_start_ms = self.clock_ms.saturating_sub(pad_ms);
                self.segment_pcm.extend(self.preroll.iter().copied());
                self.preroll.clear();
                self.segment_pcm.extend_from_slice(frame);
                self.speech_ms = frame_ms;
                self.silence_ms = 0;
                self.next_partial_at_ms = self.cfg.partial_interval_ms;
                self.maybe_emit_partial(frame_end_ms, out);
                self.maybe_force_cut(frame_end_ms, out);
            } else {
                self.preroll.extend(frame.iter().copied());
            }
        } else if voiced {
            self.segment_pcm.extend_from_slice(frame);
            self.speech_ms = self.speech_ms.saturating_add(frame_ms);
            self.silence_ms = 0;
            self.maybe_emit_partial(frame_end_ms, out);
            self.maybe_force_cut(frame_end_ms, out);
        } else {
            // Short internal silence: keep it in the segment until the endpoint fires.
            self.segment_pcm.extend_from_slice(frame);
            self.silence_ms = self.silence_ms.saturating_add(frame_ms);
            if self.silence_ms >= self.cfg.silence_ms {
                self.emit_final(frame_end_ms, out);
            }
        }

        self.clock_ms = frame_end_ms;
    }

    fn maybe_emit_partial(&mut self, frame_end_ms: u64, out: &mut Vec<SpeechSegment>) {
        let interval = self.cfg.partial_interval_ms;
        if interval == 0 {
            return;
        }
        while self.speech_ms >= self.next_partial_at_ms && self.next_partial_at_ms > 0 {
            out.push(SpeechSegment {
                start_ms: self.segment_start_ms.min(u32::MAX as u64) as u32,
                end_ms: frame_end_ms.min(u32::MAX as u64) as u32,
                pcm: self.segment_pcm.clone(),
                is_final: false,
            });
            self.next_partial_at_ms = self.next_partial_at_ms.saturating_add(interval);
        }
    }

    fn maybe_force_cut(&mut self, frame_end_ms: u64, out: &mut Vec<SpeechSegment>) {
        if self.speech_ms >= self.cfg.max_sentence_ms {
            self.emit_final(frame_end_ms, out);
        }
    }

    fn emit_final(&mut self, frame_end_ms: u64, out: &mut Vec<SpeechSegment>) {
        out.push(SpeechSegment {
            start_ms: self.segment_start_ms.min(u32::MAX as u64) as u32,
            end_ms: frame_end_ms.min(u32::MAX as u64) as u32,
            pcm: std::mem::take(&mut self.segment_pcm),
            is_final: true,
        });
        self.reset_sentence();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 kHz mono tone; 440 Hz at amplitude 1.0 has RMS ~0.707 (> 0.5 threshold).
    fn tone(ms: u32, amp: f32) -> Vec<f32> {
        let n = 16 * ms as usize;
        (0..n)
            .map(|i| amp * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16_000.0).sin())
            .collect()
    }

    fn silence(ms: u32) -> Vec<f32> {
        vec![0.0; 16 * ms as usize]
    }

    #[test]
    fn default_config_matches_architecture_defaults() {
        let c = VadConfig::default();
        assert_eq!(c.threshold, 0.5);
        assert_eq!(c.silence_ms, 500);
        assert_eq!(c.max_sentence_ms, 12_000);
        assert_eq!(c.speech_pad_ms, 200);
        assert_eq!(c.partial_interval_ms, 400);
        assert_eq!(c.frame_ms, 20);
        assert_eq!(c.sample_rate, 16_000);
        let vad = EnergyVad::with_defaults();
        assert_eq!(vad.frame_size(), 320);
        assert!(!vad.is_speech());
    }

    #[test]
    fn silence_never_produces_segments() {
        let mut vad = EnergyVad::with_defaults();
        let out = vad.feed(&silence(2000), 0);
        assert!(out.is_empty());
        assert!(!vad.is_speech());
        assert!(vad.flush().is_none());
    }

    #[test]
    fn speech_then_silence_emits_partials_then_final() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 0;
        let mut vad = EnergyVad::new(cfg);

        let speech = tone(440, 1.0);
        let mut segments = vad.feed(&speech, 0);
        assert!(vad.is_speech());
        // Emitted on the 20 ms frame ending at 400 ms; 440 ms does not reach 800 ms.
        assert_eq!(segments.len(), 1);
        let p = &segments[0];
        assert!(!p.is_final);
        assert_eq!(p.start_ms, 0);
        assert_eq!(p.end_ms, 400);
        assert_eq!(p.pcm.len(), 400 * 16);

        // 460 ms of silence is not enough to endpoint (need 500 ms).
        let early = vad.feed(&silence(460), 440);
        assert!(early.is_empty());
        assert!(vad.is_speech());

        // The next 40 ms of silence crosses the 500 ms endpoint.
        segments = vad.feed(&silence(40), 900);
        assert_eq!(segments.len(), 1);
        let f = &segments[0];
        assert!(f.is_final);
        assert_eq!(f.start_ms, 0);
        assert_eq!(f.end_ms, 940);
        // Final includes the trailing 500 ms of silence.
        assert_eq!(f.pcm.len(), 940 * 16);
        assert!(!vad.is_speech());
    }

    #[test]
    fn multiple_partials_are_emitted_while_speech_continues() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 0;
        cfg.partial_interval_ms = 200;
        let mut vad = EnergyVad::new(cfg);
        let segments = vad.feed(&tone(650, 1.0), 0);
        let partials: Vec<_> = segments.iter().filter(|s| !s.is_final).collect();
        assert_eq!(partials.len(), 3, "partials at 200, 400, 600 ms");
        assert_eq!(partials[0].end_ms, 200);
        assert_eq!(partials[1].end_ms, 400);
        assert_eq!(partials[2].end_ms, 600);
        assert!(partials[2].pcm.len() > partials[1].pcm.len());
        assert!(partials[1].pcm.len() > partials[0].pcm.len());
        assert!(segments.iter().all(|s| !s.is_final));
    }

    #[test]
    fn partials_can_be_disabled() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 0;
        cfg.partial_interval_ms = 0;
        let mut vad = EnergyVad::new(cfg);
        assert!(vad.feed(&tone(600, 1.0), 0).is_empty());
        let out = vad.feed(&silence(500), 600);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_final);
    }

    #[test]
    fn preroll_prerolls_start_of_speech() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 200;
        cfg.silence_ms = 200;
        let mut vad = EnergyVad::new(cfg);
        // 100 ms silence then 100 ms speech: start should include the pre-roll.
        let mut audio = silence(100);
        audio.extend(tone(100, 1.0));
        let _ = vad.feed(&audio, 0);
        let mut tail = silence(200);
        let segments = vad.feed(&tail, 200);
        assert_eq!(segments.len(), 1);
        let f = &segments[0];
        assert_eq!(f.start_ms, 0);
        assert_eq!(f.end_ms, 400);
        // 100 ms preroll + 100 ms speech + 200 ms trailing silence.
        assert_eq!(f.pcm.len(), 400 * 16);
        tail.clear();
    }

    #[test]
    fn max_sentence_forces_a_final_cut() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 0;
        cfg.max_sentence_ms = 300;
        cfg.partial_interval_ms = 200;
        cfg.silence_ms = 500;
        let mut vad = EnergyVad::new(cfg);
        let out = vad.feed(&tone(500, 1.0), 0);
        // At 300 ms: partial at 200 then forced final at 300. The remaining
        // 200 ms of tone opens a new sentence and emits its own partial at 500 ms.
        assert_eq!(out.len(), 3);
        assert!(!out[0].is_final);
        assert_eq!(out[0].end_ms, 200);
        assert!(out[1].is_final);
        assert_eq!(out[1].start_ms, 0);
        assert_eq!(out[1].end_ms, 300);
        assert_eq!(out[1].pcm.len(), 300 * 16);
        assert!(!out[2].is_final);
        assert_eq!(out[2].start_ms, 300);
        assert_eq!(out[2].end_ms, 500);

        // The second sentence is still open after the forced cut; 100 ms more
        // speech brings it to 300 ms, which triggers its own forced final.
        assert!(vad.is_speech());
        let rest = vad.feed(&tone(100, 1.0), 500);
        assert_eq!(rest.len(), 1);
        assert!(rest[0].is_final);
        assert_eq!(rest[0].start_ms, 300);
        assert_eq!(rest[0].end_ms, 600);
        assert!(!vad.is_speech());
    }

    #[test]
    fn flush_finalizes_open_sentence() {
        let mut cfg = VadConfig::default();
        cfg.speech_pad_ms = 0;
        cfg.partial_interval_ms = 0;
        let mut vad = EnergyVad::new(cfg);
        let _ = vad.feed(&tone(123, 1.0), 1000);
        let seg = vad.flush().expect("open sentence finalized");
        assert!(seg.is_final);
        assert_eq!(seg.start_ms, 1000);
        assert_eq!(seg.end_ms, 1123);
        assert_eq!(seg.pcm.len(), 123 * 16);
        assert!(!vad.is_speech());
        assert!(vad.flush().is_none());
    }

    #[test]
    fn quiet_audio_below_threshold_is_treated_as_silence() {
        let mut cfg = VadConfig::default();
        cfg.threshold = 0.5;
        cfg.speech_pad_ms = 0;
        let mut vad = EnergyVad::new(cfg);
        // Amplitude 0.3 -> RMS ~0.212 < 0.5.
        let out = vad.feed(&tone(600, 0.3), 0);
        assert!(out.is_empty());
        assert!(!vad.is_speech());
    }
}
