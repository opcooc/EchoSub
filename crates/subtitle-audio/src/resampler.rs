//! Streaming linear resampler: arbitrary input rate + channel count -> 16 kHz mono.
//!
//! Deliberately dependency-free (no `rubato`/`speexdsp`): linear interpolation
//! is plenty for 16 kHz voice ASR, and the stateful implementation gives exact
//! continuity across chunk boundaries.

use subtitle_protocol::ApiError;

/// Sample rate every downstream component (VAD, ASR) expects.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Supported channel counts (1 = mono, 2 = stereo, up to 32).
pub const MAX_CHANNELS: u16 = 32;

/// Downmix interleaved PCM to mono by averaging each frame's channels.
///
/// A trailing partial frame (fewer samples than `channels`) is ignored.
pub fn downmix_to_mono(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    let frames = interleaved.len() / ch;
    let mut out = Vec::with_capacity(frames);
    if ch == 1 {
        out.extend_from_slice(&interleaved[..frames]);
        return out;
    }
    let inv = 1.0 / ch as f32;
    for frame in interleaved.chunks_exact(ch) {
        let sum: f32 = frame.iter().sum();
        out.push(sum * inv);
    }
    out
}

/// Root-mean-square amplitude of `samples` (`0.0` for an empty slice).
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Stateful linear resampler converting interleaved input to 16 kHz mono f32.
///
/// Call [`process`](Self::process) for every incoming chunk; optionally call
/// [`flush`](Self::flush) at end-of-stream to drain the final interpolated tail.
#[derive(Debug, Clone)]
pub struct LinearResampler {
    input_rate: u32,
    output_rate: u32,
    channels: u16,
    /// Input samples per output sample (`input_rate / output_rate`).
    ratio: f64,
    /// Fractional read position (in input samples) inside `buf`.
    pos: f64,
    /// Pending mono input samples not yet consumed.
    buf: Vec<f32>,
}

impl LinearResampler {
    /// Create a resampler for `input_rate` Hz interleaved PCM with `channels` channels.
    ///
    /// Errors with [`ApiError::Invalid`] on a zero/absurd sample rate or an
    /// unsupported channel count.
    pub fn new(input_rate: u32, channels: u16) -> Result<Self, ApiError> {
        if input_rate == 0 || input_rate > 384_000 {
            return Err(ApiError::Invalid(format!(
                "unsupported input sample rate: {input_rate}"
            )));
        }
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(ApiError::Invalid(format!(
                "unsupported channel count: {channels} (expected 1..={MAX_CHANNELS})"
            )));
        }
        Ok(Self {
            input_rate,
            output_rate: TARGET_SAMPLE_RATE,
            channels,
            ratio: input_rate as f64 / TARGET_SAMPLE_RATE as f64,
            pos: 0.0,
            buf: Vec::new(),
        })
    }

    /// Convenience constructor for the common 16 kHz target.
    pub fn to_16k(input_rate: u32, channels: u16) -> Result<Self, ApiError> {
        Self::new(input_rate, channels)
    }

    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }

    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Input samples consumed per output sample.
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Feed interleaved input samples; returns newly available 16 kHz mono output.
    pub fn process(&mut self, interleaved: &[f32]) -> Vec<f32> {
        let mono = downmix_to_mono(interleaved, self.channels);
        if mono.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(&mono);

        let approx = (mono.len() as f64 / self.ratio).ceil() as usize + 1;
        let mut out = Vec::with_capacity(approx);
        let buf_len = self.buf.len() as f64;
        while self.pos + 1.0 < buf_len {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = self.buf[i];
            let b = self.buf[i + 1];
            out.push(a + (b - a) * frac);
            self.pos += self.ratio;
        }

        // Drop input samples that can never be read again (keep the sample at
        // `floor(pos)` and the one after it for the next call).
        let keep_from = (self.pos.floor() as usize).min(self.buf.len().saturating_sub(1));
        if keep_from > 0 {
            self.buf.drain(..keep_from);
            self.pos -= keep_from as f64;
        }
        out
    }

    /// Drain the remaining interpolated tail at end-of-stream and reset state.
    ///
    /// For an exact-ratio stream (48k -> 16k) this adds no extra samples; for
    /// arbitrary rates (44.1k -> 16k) it emits the final fractional sample(s).
    pub fn flush(&mut self) -> Vec<f32> {
        let mut out = Vec::new();
        let len = self.buf.len() as f64;
        while self.pos < len {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            let a = self.buf[i];
            let b = if i + 1 < self.buf.len() {
                self.buf[i + 1]
            } else {
                a
            };
            out.push(a + (b - a) * frac);
            self.pos += self.ratio;
        }
        self.buf.clear();
        self.pos = 0.0;
        out
    }

    /// Drop all buffered state (e.g. when switching audio devices).
    pub fn reset(&mut self) {
        self.buf.clear();
        self.pos = 0.0;
    }
}

/// One-shot helper: interleaved PCM at `input_rate` -> 16 kHz mono f32.
pub fn resample_to_16k_mono(
    interleaved: &[f32],
    input_rate: u32,
    channels: u16,
) -> Result<Vec<f32>, ApiError> {
    let mut rs = LinearResampler::new(input_rate, channels)?;
    let mut out = rs.process(interleaved);
    out.extend(rs.flush());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, freq: f32, ms: u32, amp: f32) -> Vec<f32> {
        let n = (rate as u64 * ms as u64 / 1000) as usize;
        (0..n)
            .map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn rejects_invalid_parameters() {
        assert!(matches!(
            LinearResampler::new(0, 2),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            LinearResampler::new(16_000, 0),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            LinearResampler::new(16_000, 33),
            Err(ApiError::Invalid(_))
        ));
        assert!(LinearResampler::new(48_000, 2).is_ok());
    }

    #[test]
    fn downmix_averages_channels() {
        let stereo = [1.0, 3.0, -1.0, 1.0, 0.5, 0.5];
        assert_eq!(downmix_to_mono(&stereo, 2), vec![2.0, 0.0, 0.5]);
        assert_eq!(
            downmix_to_mono(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3),
            vec![2.0, 5.0]
        );
        assert_eq!(downmix_to_mono(&[0.25, 0.75], 1), vec![0.25, 0.75]);
        // Trailing partial frame ignored.
        assert_eq!(downmix_to_mono(&[1.0, 1.0, 0.5], 2), vec![1.0]);
    }

    #[test]
    fn passthrough_at_16k_mono_is_exact() {
        let input: Vec<f32> = (0..1000).map(|i| i as f32 * 0.001).collect();
        let out = resample_to_16k_mono(&input, 16_000, 1).unwrap();
        assert_eq!(out.len(), input.len());
        for (a, b) in input.iter().zip(out.iter()) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn stereo_48k_downmixes_and_decimates_to_16k() {
        // Left = ramp, right = constant 0 -> mono = ramp / 2.
        let frames = 4800usize; // 100 ms at 48 kHz
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            stereo.push(i as f32 * 0.001);
            stereo.push(0.0);
        }
        let out = resample_to_16k_mono(&stereo, 48_000, 2).unwrap();
        assert_eq!(out.len(), 1600, "100 ms at 16 kHz");
        // Output samples sit exactly on input multiples of 3: mono[3k] = 3k * 0.0005.
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[1] - 3.0 * 0.001 * 0.5).abs() < 1e-6);
        assert!((out[100] - 300.0 * 0.001 * 0.5).abs() < 1e-5);
        assert!((out[1599] - 4797.0 * 0.001 * 0.5).abs() < 1e-4);
    }

    #[test]
    fn arbitrary_rate_44k1_produces_expected_length_and_pitch() {
        let input = sine(44_100, 1000.0, 1000, 0.8);
        let mut rs = LinearResampler::new(44_100, 1).unwrap();
        assert_eq!(rs.input_rate(), 44_100);
        assert_eq!(rs.output_rate(), 16_000);
        let mut out = rs.process(&input);
        out.extend(rs.flush());
        // 1 s at 16 kHz = 16000 samples (+/- 1 from fractional boundary).
        assert!(
            (out.len() as i64 - 16_000).abs() <= 1,
            "unexpected output length {}",
            out.len()
        );
        // Zero-crossing count should reflect the 1 kHz tone: ~2000 crossings per second.
        let crossings = out
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        assert!(
            (crossings as i64 - 2000).abs() < 40,
            "expected ~2000 zero crossings, got {crossings}"
        );
        assert!(rms(&out) > 0.4 && rms(&out) < 0.7, "rms={}", rms(&out));
    }

    #[test]
    fn upsampling_8k_to_16k_doubles_length() {
        let input = sine(8_000, 440.0, 100, 0.5); // 800 samples
        let out = resample_to_16k_mono(&input, 8_000, 1).unwrap();
        assert!((out.len() as i64 - 1601).abs() <= 2, "len={}", out.len());
    }

    #[test]
    fn chunked_processing_matches_single_shot() {
        let input = sine(48_000, 500.0, 200, 0.6);
        let mut whole = LinearResampler::new(48_000, 1).unwrap();
        let mut a = whole.process(&input);
        a.extend(whole.flush());

        let mut chunked = LinearResampler::new(48_000, 1).unwrap();
        let mut b = Vec::new();
        for chunk in input.chunks(1111) {
            b.extend(chunked.process(chunk));
        }
        b.extend(chunked.flush());

        assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            assert!((x - y).abs() < 1e-4, "sample {i}: {x} vs {y}");
        }
    }

    #[test]
    fn empty_input_is_noop_and_reset_clears_state() {
        let mut rs = LinearResampler::new(48_000, 2).unwrap();
        assert!(rs.process(&[]).is_empty());
        let _ = rs.process(&[0.5; 960]);
        rs.reset();
        // 1920 interleaved stereo samples = 960 frames / 3 = 320 output samples.
        let out = rs.process(&[0.0; 1920]);
        assert_eq!(out.len(), 320);
    }
}
