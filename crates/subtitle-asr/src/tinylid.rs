//! TinyLID — TinyASR's built-in automatic language identification module.
//!
//! TinyLID ships as part of the tinyasr library (C API `include/tinylid.h`):
//!
//! - **78 languages**, 4-bit Whisper-tiny encoder, ~4 MiB model weights
//!   (`tinylid.bin.gz`, downloaded remotely — see `models/models.json` id
//!   `tinyasr-tinylid`).
//! - It **only listens to speech that Silero VAD has already flagged**:
//!   the host calls `tinylid_set_vad(handle, enabled)` once and then feeds
//!   only VAD speech segments through `tinylid_speech(handle, pcm, len)`.
//!   Music, noise and silence never reach the classifier.
//!
//! The native library is not linked in this build, so this module provides:
//!
//! - [`TinyLidProcessor`] — a pure-Rust implementation of the VAD gating
//!   state machine (`tinylid_set_vad` / `tinylid_speech` semantics) with an
//!   injectable classifier; used by tests and as the adapter that will wrap
//!   the FFI calls;
//! - [`TinyLidEngine`] — the FFI stub returning [`ApiError::Engine`] with
//!   the exact C functions to bind.

use subtitle_protocol::ApiError;

/// Number of languages TinyLID can identify (per tinyasr).
pub const TINYLID_LANGUAGE_COUNT: usize = 78;
/// Model weights file name in the remote manifest (`tinyasr-tinylid`).
pub const TINYLID_MODEL_FILE: &str = "tinylid.bin.gz";
/// Sample rate TinyLID expects (Whisper-style 16 kHz mono f32).
pub const TINYLID_SAMPLE_RATE: u32 = 16_000;
/// Default minimum amount of speech (0.25 s) before a language decision.
pub const TINYLID_MIN_SPEECH_SAMPLES: usize = TINYLID_SAMPLE_RATE as usize / 4;
/// Upper bound for the rolling speech window (6 s).
pub const TINYLID_MAX_SPEECH_SAMPLES: usize = TINYLID_SAMPLE_RATE as usize * 6;

/// One language identification result.
#[derive(Clone, Debug, PartialEq)]
pub struct TinyLidResult {
    /// BCP-47-ish language code (`"zh"`, `"en"`, `"ja"`, ...).
    pub lang: String,
    /// Confidence in `0.0..=1.0`.
    pub confidence: f32,
}

type Classifier = Box<dyn Fn(&[f32]) -> Option<TinyLidResult> + Send>;

/// VAD-gated TinyLID front-end.
///
/// Mirrors the C API contract:
/// - [`set_vad`](Self::set_vad) ↔ `tinylid_set_vad(handle, enabled)`
/// - [`speech`](Self::speech) ↔ `tinylid_speech(handle, pcm, len)`
///
/// Only chunks explicitly marked `is_speech = true` (i.e. produced by Silero
/// VAD / tinyasr's built-in VAD) are accumulated and classified. Chunks
/// marked `false` (music, noise, silence) are ignored completely and do not
/// even touch the speech window.
pub struct TinyLidProcessor {
    vad_gate: bool,
    speech_samples: u64,
    buffer: Vec<f32>,
    min_samples: usize,
    max_samples: usize,
    classifier: Classifier,
}

impl Default for TinyLidProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl TinyLidProcessor {
    /// Create a processor with the default (placeholder) classifier.
    pub fn new() -> Self {
        Self {
            vad_gate: true,
            speech_samples: 0,
            buffer: Vec::new(),
            min_samples: TINYLID_MIN_SPEECH_SAMPLES,
            max_samples: TINYLID_MAX_SPEECH_SAMPLES,
            classifier: Box::new(default_placeholder_classifier),
        }
    }

    /// Create a processor with a custom classifier (used by tests / FFI
    /// adapter once the native backend is linked).
    pub fn with_classifier(classifier: Classifier) -> Self {
        let mut p = Self::new();
        p.classifier = classifier;
        p
    }

    /// `tinylid_set_vad(handle, enabled)`.
    ///
    /// When the VAD gate is disabled, `speech()` also rejects frames unless
    /// the caller explicitly marks them as speech — either way non-speech is
    /// never classified.
    pub fn set_vad(&mut self, enabled: bool) {
        self.vad_gate = enabled;
    }

    pub fn vad_gate(&self) -> bool {
        self.vad_gate
    }

    /// Number of speech samples accumulated in the rolling window.
    pub fn speech_samples(&self) -> u64 {
        self.speech_samples
    }

    /// Drop the rolling window (e.g. at sentence boundaries).
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.speech_samples = 0;
    }

    /// `tinylid_speech(handle, pcm, len)` — feed one frame.
    ///
    /// `is_speech` must come from Silero VAD (tinyasr's `tinylid_speech` only
    /// ever sees speech frames; music / noise / silence are filtered before
    /// this point). Non-speech frames return `None` and are not accumulated.
    pub fn speech(&mut self, pcm: &[f32], is_speech: bool) -> Option<TinyLidResult> {
        if !is_speech {
            // Music, noise and silence are excluded from language detection.
            return None;
        }
        if pcm.is_empty() {
            return None;
        }
        self.speech_samples += pcm.len() as u64;
        self.buffer.extend_from_slice(pcm);
        if self.buffer.len() > self.max_samples {
            let overflow = self.buffer.len() - self.max_samples;
            self.buffer.drain(0..overflow);
        }
        if self.buffer.len() < self.min_samples {
            return None;
        }
        (self.classifier)(&self.buffer)
    }
}

/// Placeholder classifier used until the native Whisper-tiny INT4 encoder is
/// linked. Uses crude spectral proxies only so the UI/state machine works in
/// this build; real language decisions come from `tinylid_speech`.
fn default_placeholder_classifier(pcm: &[f32]) -> Option<TinyLidResult> {
    if pcm.is_empty() {
        return None;
    }
    let energy: f32 = pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32;
    if energy.sqrt() < 1e-4 {
        return None; // effectively silence
    }
    let crossings = pcm.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
    let zcr = crossings as f32 / pcm.len() as f32;
    let lang = if zcr > 0.12 {
        "en"
    } else if zcr > 0.04 {
        "ja"
    } else {
        "zh"
    };
    Some(TinyLidResult {
        lang: lang.to_string(),
        confidence: 0.5,
    })
}

/// Native TinyLID FFI stub (`include/tinylid.h`).
///
/// The functions to bind once `libtinyasr` is linked:
///
/// ```c
/// tinylid_handle *tinylid_new(const char *model_path);   // tinylid.bin.gz
/// void           tinylid_free(tinylid_handle *h);
/// void           tinylid_set_vad(tinylid_handle *h, int enabled);
/// void           tinylid_speech(tinylid_handle *h, const float *pcm, int len);
/// int            tinylid_detect(tinylid_handle *h, int *lang_out, float *conf_out);
/// ```
///
/// `tinylid_set_vad` hooks TinyLID to Silero VAD so that only speech segments
/// (detected by the VAD, not music/noise/silence) are passed to
/// `tinylid_speech`. `tinylid_detect` returns a language index into the
/// 78-language table plus a confidence.
#[derive(Clone, Debug, Default)]
pub struct TinyLidEngine {
    _private: (),
}

impl TinyLidEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn not_wired_error() -> ApiError {
        ApiError::Engine(
            "tinylid backend not linked: link libtinyasr (--features c-api) and bind \
             include/tinylid.h (tinylid_new / tinylid_set_vad / tinylid_speech / tinylid_detect)"
                .to_string(),
        )
    }

    /// Load the ~4 MiB INT4 Whisper-tiny language identification weights.
    pub fn load(&mut self, _model_path: &str) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    /// Identify the language of a VAD-confirmed speech segment.
    pub fn detect(&mut self, _pcm: &[f32]) -> Result<TinyLidResult, ApiError> {
        Err(Self::not_wired_error())
    }

    /// Number of languages supported by TinyLID.
    pub fn language_count(&self) -> usize {
        TINYLID_LANGUAGE_COUNT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq_hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| {
                let t = i as f32 / TINYLID_SAMPLE_RATE as f32;
                (2.0 * std::f32::consts::PI * freq_hz * t).sin() * 0.5
            })
            .collect()
    }

    #[test]
    fn constants_match_tinylid_spec() {
        assert_eq!(TINYLID_LANGUAGE_COUNT, 78);
        assert_eq!(TINYLID_MODEL_FILE, "tinylid.bin.gz");
        assert_eq!(TINYLID_SAMPLE_RATE, 16_000);
    }

    #[test]
    fn non_speech_frames_are_excluded() {
        let mut lid = TinyLidProcessor::new();
        // Music / noise / silence flagged false by Silero VAD must never be
        // accumulated or classified.
        let music = tone(440.0, 1600);
        for _ in 0..10 {
            assert!(lid.speech(&music, false).is_none());
        }
        assert_eq!(lid.speech_samples(), 0);
        // Even 0.5 s of "speech-like" signal marked non-speech stays ignored.
        assert!(lid.speech(&tone(220.0, 8000), false).is_none());
        assert_eq!(lid.speech_samples(), 0);
    }

    #[test]
    fn speech_segments_trigger_detection_after_threshold() {
        let mut lid = TinyLidProcessor::with_classifier(Box::new(|_pcm| {
            Some(TinyLidResult {
                lang: "ja".into(),
                confidence: 0.93,
            })
        }));
        lid.set_vad(true);
        // 1600 samples (0.1 s) < 0.25 s threshold -> still no decision.
        assert!(lid.speech(&tone(300.0, 1600), true).is_none());
        // Another 1600 -> 0.2 s, still below threshold.
        assert!(lid.speech(&tone(300.0, 1600), true).is_none());
        // Next chunk crosses 0.25 s -> detection fires.
        let hit = lid.speech(&tone(300.0, 1600), true).expect("detected");
        assert_eq!(hit.lang, "ja");
        assert!((hit.confidence - 0.93).abs() < 1e-6);
        assert!(lid.speech_samples() >= 4800);

        // Reset drops the rolling window.
        lid.reset();
        assert_eq!(lid.speech_samples(), 0);
        assert!(lid.speech(&tone(300.0, 1600), true).is_none());
    }

    #[test]
    fn rolling_window_is_bounded() {
        let mut lid = TinyLidProcessor::with_classifier(Box::new(|pcm| {
            Some(TinyLidResult {
                lang: if pcm.len() <= TINYLID_MAX_SPEECH_SAMPLES {
                    "en".into()
                } else {
                    "overflow".into()
                },
                confidence: 1.0,
            })
        }));
        let chunk = tone(180.0, 4000);
        for _ in 0..(TINYLID_MAX_SPEECH_SAMPLES / 4000 + 4) {
            let _ = lid.speech(&chunk, true);
        }
        // Internals stay bounded; a fresh detection never sees > 6 s.
        let hit = lid.speech(&chunk, true).unwrap();
        assert_eq!(hit.lang, "en");
    }

    #[test]
    fn placeholder_classifier_ignores_silence() {
        let mut lid = TinyLidProcessor::new();
        let silent = vec![0.0f32; 8000];
        assert!(lid.speech(&silent, true).is_none());
        let voiced = tone(440.0, 8000);
        assert!(lid.speech(&voiced, true).is_some());
    }

    #[test]
    fn native_stub_reports_tinylid_api() {
        let mut engine = TinyLidEngine::new();
        assert_eq!(engine.language_count(), 78);
        let err = engine.load("tinylid.bin.gz").unwrap_err();
        assert_eq!(err.kind(), "engine");
        let msg = err.to_string();
        assert!(msg.contains("tinylid.h"));
        assert!(msg.contains("tinylid_set_vad"));
        assert!(msg.contains("tinylid_speech"));
        assert!(engine.detect(&tone(440.0, 8000)).is_err());
    }
}
