//! Deterministic mock ASR engine.
//!
//! `MockAsrEngine` does not run a model: it derives utterances from the energy
//! of the fed PCM and a fixed script of sentences. This makes the whole
//! `subtitle-core` pipeline runnable in tests and in the desktop demo without
//! any native libraries:
//!
//! * Voiced chunks start an utterance (`utterance_id` increments from 1).
//! * While speech continues, it emits up to three **partial** hypotheses whose
//!   text grows through [`DEFAULT_PARTIAL_FRACTIONS`] of the script sentence,
//!   one every [`MockAsrConfig::partial_interval_ms`] (default 200 ms).
//! * After [`MockAsrConfig::silence_end_ms`] (default 500 ms) of silence — or
//!   after [`MockAsrConfig::max_utterance_ms`] (default 12 s) of speech — it
//!   emits a **final** hypothesis with the full script sentence and advances to
//!   the next sentence.
//!
//! The output depends only on the PCM energy/duration sequence, never on wall
//! clock time, so tests are fully deterministic.

use std::time::Instant;

use subtitle_protocol::ApiError;

use crate::{AsrConfig, AsrEngine, AsrHypothesis};

/// Partial text is a prefix of the sentence at these fractions (stage 1..=3).
pub const DEFAULT_PARTIAL_FRACTIONS: [f32; 3] = [0.35, 0.65, 0.9];

/// Default script (the 6th sentence is Chinese so the demo shows mixed input).
pub fn default_script() -> Vec<String> {
    vec![
        "Hello everyone, thanks for joining the meeting.".to_string(),
        "Let's review the project timeline for next week.".to_string(),
        "Could you share your screen and walk us through the design?".to_string(),
        "I think we should focus on the latency issue first.".to_string(),
        "That sounds good to me, let's schedule a follow-up tomorrow.".to_string(),
        "好的，我们下周再讨论一下这个方案。".to_string(),
    ]
}

/// Tuning knobs for [`MockAsrEngine`].
#[derive(Clone, Debug, PartialEq)]
pub struct MockAsrConfig {
    /// Sample rate of the PCM fed to [`AsrEngine::feed`]; default 16 kHz.
    pub sample_rate: u32,
    /// RMS energy threshold separating speech from silence; default `0.05`.
    pub energy_threshold: f32,
    /// Speech duration between partial hypotheses; default `200` ms.
    pub partial_interval_ms: u32,
    /// Silence duration (ms) that endpoints an utterance; default `500` ms.
    pub silence_end_ms: u32,
    /// Maximum utterance duration before a forced final; default `12000` ms.
    pub max_utterance_ms: u32,
}

impl Default for MockAsrConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16_000,
            energy_threshold: 0.05,
            partial_interval_ms: 200,
            silence_end_ms: 500,
            max_utterance_ms: 12_000,
        }
    }
}

/// Deterministic mock ASR engine. See the module docs for behaviour.
#[derive(Clone, Debug)]
pub struct MockAsrEngine {
    cfg: MockAsrConfig,
    script: Vec<String>,
    script_index: usize,
    next_utterance_id: u64,
    clock_ms: u64,
    in_utterance: bool,
    utterance_id: u64,
    utterance_start_ms: u32,
    speech_ms: u32,
    silence_ms: u32,
    /// Number of partials already emitted for the current utterance (0..=3).
    stage: u32,
    next_partial_at_ms: u32,
}

impl Default for MockAsrEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MockAsrEngine {
    /// Engine with the default config and [`default_script`].
    pub fn new() -> Self {
        Self::with_config_and_script(MockAsrConfig::default(), default_script())
    }

    /// Engine using `cfg` and the default script.
    pub fn with_config(cfg: MockAsrConfig) -> Self {
        Self::with_config_and_script(cfg, default_script())
    }

    /// Engine using `cfg` and a custom script (cycled for every utterance).
    pub fn with_config_and_script<I, S>(cfg: MockAsrConfig, script: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut script: Vec<String> = script.into_iter().map(Into::into).collect();
        if script.is_empty() {
            script = default_script();
        }
        Self {
            cfg,
            script,
            script_index: 0,
            next_utterance_id: 1,
            clock_ms: 0,
            in_utterance: false,
            utterance_id: 0,
            utterance_start_ms: 0,
            speech_ms: 0,
            silence_ms: 0,
            stage: 0,
            next_partial_at_ms: 0,
        }
    }

    /// Engine with a custom script and default config.
    pub fn with_script<I, S>(script: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::with_config_and_script(MockAsrConfig::default(), script)
    }

    pub fn config(&self) -> &MockAsrConfig {
        &self.cfg
    }

    pub fn script(&self) -> &[String] {
        &self.script
    }

    /// Whether an utterance is currently open.
    pub fn in_utterance(&self) -> bool {
        self.in_utterance
    }

    /// Id that the next opened utterance will get.
    pub fn next_utterance_id(&self) -> u64 {
        self.next_utterance_id
    }

    fn current_sentence(&self) -> &str {
        &self.script[self.script_index % self.script.len()]
    }

    fn make_hypothesis(&self, text: String, is_final: bool, end_ms: u32) -> AsrHypothesis {
        AsrHypothesis {
            text,
            is_final,
            utterance_id: self.utterance_id,
            start_ms: self.utterance_start_ms,
            end_ms,
        }
    }

    fn finalize(&mut self, end_ms: u32) -> AsrHypothesis {
        let text = self.current_sentence().to_string();
        let hyp = self.make_hypothesis(text, true, end_ms);
        self.in_utterance = false;
        self.speech_ms = 0;
        self.silence_ms = 0;
        self.stage = 0;
        self.next_partial_at_ms = 0;
        self.script_index = (self.script_index + 1) % self.script.len();
        hyp
    }

    fn end_ms_now(&self, duration_ms: u32) -> u32 {
        (self.clock_ms + duration_ms as u64).min(u32::MAX as u64) as u32
    }
}

impl AsrEngine for MockAsrEngine {
    fn name(&self) -> &str {
        "mock"
    }

    fn load(&mut self, _cfg: &AsrConfig) -> Result<(), ApiError> {
        Ok(())
    }

    fn feed(&mut self, pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
        let mut out = Vec::new();
        if pcm.is_empty() {
            return out;
        }
        let sr = self.cfg.sample_rate.max(1) as u64;
        let duration_ms = ((pcm.len() as u64 * 1000) / sr).max(1) as u32;
        let energy = rms(pcm);
        let voiced = energy >= self.cfg.energy_threshold;
        let end_ms = self.end_ms_now(duration_ms);

        if voiced {
            if !self.in_utterance {
                self.in_utterance = true;
                self.utterance_id = self.next_utterance_id;
                self.next_utterance_id += 1;
                self.utterance_start_ms = self.clock_ms.min(u32::MAX as u64) as u32;
                self.speech_ms = 0;
                self.silence_ms = 0;
                self.stage = 0;
                self.next_partial_at_ms = self.cfg.partial_interval_ms;
            }
            self.speech_ms = self.speech_ms.saturating_add(duration_ms);
            self.silence_ms = 0;

            if self.cfg.partial_interval_ms > 0 {
                while self.stage < 3 && self.speech_ms >= self.next_partial_at_ms {
                    self.stage += 1;
                    let frac = DEFAULT_PARTIAL_FRACTIONS[(self.stage - 1) as usize];
                    let text = prefix_chars(self.current_sentence(), frac);
                    out.push(self.make_hypothesis(text, false, end_ms));
                    self.next_partial_at_ms = self
                        .next_partial_at_ms
                        .saturating_add(self.cfg.partial_interval_ms);
                }
            }

            if self.speech_ms >= self.cfg.max_utterance_ms {
                out.push(self.finalize(end_ms));
            }
        } else if self.in_utterance {
            self.silence_ms = self.silence_ms.saturating_add(duration_ms);
            if self.silence_ms >= self.cfg.silence_end_ms {
                out.push(self.finalize(end_ms));
            }
        }

        self.clock_ms += duration_ms as u64;
        out
    }

    fn finish(&mut self) -> Vec<AsrHypothesis> {
        if self.in_utterance {
            let end_ms = self.clock_ms.min(u32::MAX as u64) as u32;
            vec![self.finalize(end_ms)]
        } else {
            Vec::new()
        }
    }

    fn reset(&mut self) {
        self.script_index = 0;
        self.next_utterance_id = 1;
        self.clock_ms = 0;
        self.in_utterance = false;
        self.utterance_id = 0;
        self.utterance_start_ms = 0;
        self.speech_ms = 0;
        self.silence_ms = 0;
        self.stage = 0;
        self.next_partial_at_ms = 0;
    }
}

/// Char-based prefix (works for CJK) rounded down, min 1 char, max full length.
fn prefix_chars(sentence: &str, frac: f32) -> String {
    let chars: Vec<char> = sentence.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let n = ((chars.len() as f32) * frac.clamp(0.0, 1.0)).floor() as usize;
    let n = n.clamp(1, chars.len());
    chars[..n].iter().collect()
}

/// RMS amplitude of `pcm` (local copy to keep this crate free of audio deps).
fn rms(pcm: &[f32]) -> f32 {
    let sum: f64 = pcm.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum / pcm.len() as f64).sqrt() as f32
}

/// Synthetic 440 Hz tone (RMS ~0.566) used as "speech" in tests and demo.
pub fn speech_tone(ms: u32, sample_rate: u32) -> Vec<f32> {
    let n = (sample_rate as u64 * ms as u64 / 1000) as usize;
    let sr = sample_rate.max(1) as f32;
    (0..n)
        .map(|i| 0.8 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr).sin())
        .collect()
}

/// Synthetic silence (`ms` milliseconds at `sample_rate`).
pub fn silence(ms: u32, sample_rate: u32) -> Vec<f32> {
    vec![0.0; (sample_rate as u64 * ms as u64 / 1000) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> MockAsrConfig {
        MockAsrConfig::default()
    }

    #[test]
    fn silence_produces_nothing() {
        let mut eng = MockAsrEngine::new();
        let out = eng.feed(&silence(2000, 16_000), Instant::now());
        assert!(out.is_empty());
        assert!(!eng.in_utterance());
        assert_eq!(eng.next_utterance_id(), 1);
        assert!(eng.finish().is_empty());
    }

    #[test]
    fn speech_produces_partials_then_final_after_silence() {
        let mut eng = MockAsrEngine::with_script(["hello world, this is a test."]);
        assert_eq!(eng.name(), "mock");
        let mut hyps = Vec::new();
        // 600 ms of speech in 100 ms feeds -> partials at 200, 400, 600 ms.
        for _ in 0..6 {
            hyps.extend(eng.feed(&speech_tone(100, 16_000), Instant::now()));
        }
        assert_eq!(hyps.len(), 3, "three partials");
        assert!(hyps.iter().all(|h| !h.is_final));
        assert!(hyps.iter().all(|h| h.utterance_id == 1));
        assert!(hyps[0].text.len() < hyps[1].text.len());
        assert!(hyps[1].text.len() < hyps[2].text.len());
        // Partials are prefixes of the final sentence.
        let full = "hello world, this is a test.";
        for h in &hyps {
            assert!(full.starts_with(&h.text), "{} not prefix of full", h.text);
        }
        assert_eq!(hyps[0].start_ms, 0);
        assert_eq!(hyps[0].end_ms, 200);
        assert_eq!(hyps[1].end_ms, 400);
        assert_eq!(hyps[2].end_ms, 600);
        assert!(eng.in_utterance());

        // 400 ms silence: not enough yet.
        let none = eng.feed(&silence(400, 16_000), Instant::now());
        assert!(none.is_empty());
        assert!(eng.in_utterance());

        // Next 100 ms crosses the 500 ms silence threshold -> final.
        let fin = eng.feed(&silence(100, 16_000), Instant::now());
        assert_eq!(fin.len(), 1);
        let f = &fin[0];
        assert!(f.is_final);
        assert_eq!(f.text, full);
        assert_eq!(f.utterance_id, 1);
        assert_eq!(f.start_ms, 0);
        assert_eq!(f.end_ms, 1100);
        assert!(!eng.in_utterance());
        assert_eq!(eng.next_utterance_id(), 2);
    }

    #[test]
    fn second_utterance_gets_next_id_and_next_script_sentence() {
        let mut eng = MockAsrEngine::with_script(["first sentence here.", "second sentence here."]);
        let mut out = eng.feed(&speech_tone(600, 16_000), Instant::now());
        out.extend(eng.feed(&silence(500, 16_000), Instant::now()));
        assert!(out
            .iter()
            .any(|h| h.is_final && h.text == "first sentence here."));

        let mut out2 = eng.feed(&speech_tone(600, 16_000), Instant::now());
        assert!(out2.iter().all(|h| h.utterance_id == 2));
        out2.extend(eng.feed(&silence(500, 16_000), Instant::now()));
        let fin = out2.iter().find(|h| h.is_final).unwrap();
        assert_eq!(fin.text, "second sentence here.");
        assert_eq!(fin.utterance_id, 2);
        // Timeline keeps advancing.
        assert!(fin.end_ms > 1100);
    }

    #[test]
    fn script_cycles() {
        let mut eng = MockAsrEngine::with_script(["only one."]);
        for expected_id in 1..=3u64 {
            let mut out = eng.feed(&speech_tone(400, 16_000), Instant::now());
            out.extend(eng.feed(&silence(500, 16_000), Instant::now()));
            let fin = out.into_iter().find(|h| h.is_final).expect("final");
            assert_eq!(fin.utterance_id, expected_id);
            assert_eq!(fin.text, "only one.");
        }
    }

    #[test]
    fn max_utterance_forces_final_and_opens_new_utterance() {
        let cfg = MockAsrConfig {
            max_utterance_ms: 500,
            ..cfg()
        };
        let mut eng = MockAsrEngine::with_config_and_script(cfg, ["alpha beta gamma delta."]);
        let mut out = Vec::new();
        for _ in 0..8 {
            out.extend(eng.feed(&speech_tone(100, 16_000), Instant::now()));
        }
        let finals: Vec<_> = out.iter().filter(|h| h.is_final).collect();
        assert_eq!(finals.len(), 1);
        assert_eq!(finals[0].utterance_id, 1);
        assert_eq!(finals[0].end_ms, 500);
        // After the cut, the next voiced chunk opens utterance 2.
        assert!(out.iter().any(|h| h.utterance_id == 2 && !h.is_final));
    }

    #[test]
    fn finish_flushes_open_utterance() {
        let mut eng = MockAsrEngine::with_script(["short one."]);
        let _ = eng.feed(&speech_tone(300, 16_000), Instant::now());
        assert!(eng.in_utterance());
        let fin = eng.finish();
        assert_eq!(fin.len(), 1);
        assert!(fin[0].is_final);
        assert_eq!(fin[0].text, "short one.");
        assert_eq!(fin[0].utterance_id, 1);
        assert!(!eng.in_utterance());
        assert!(eng.finish().is_empty());
    }

    #[test]
    fn partials_are_char_based_for_cjk() {
        let mut eng = MockAsrEngine::with_script(["今天天气很好我们出去走走"]);
        let mut out = eng.feed(&speech_tone(200, 16_000), Instant::now());
        assert_eq!(out.len(), 1);
        assert!(!out[0].is_final);
        let n: usize = out[0].text.chars().count();
        assert!(n >= 1 && n < 12);
        assert!("今天天气很好我们出去走走".starts_with(&out[0].text));
        out.extend(eng.feed(&silence(500, 16_000), Instant::now()));
        let fin = out.iter().find(|h| h.is_final).unwrap();
        assert_eq!(fin.text, "今天天气很好我们出去走走");
    }

    #[test]
    fn deterministic_for_identical_input() {
        let run = || {
            let mut eng = MockAsrEngine::new();
            let mut out = Vec::new();
            out.extend(eng.feed(&speech_tone(500, 16_000), Instant::now()));
            out.extend(eng.feed(&silence(600, 16_000), Instant::now()));
            out.extend(eng.feed(&speech_tone(500, 16_000), Instant::now()));
            out.extend(eng.feed(&silence(600, 16_000), Instant::now()));
            out
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut eng = MockAsrEngine::with_script(["one.", "two."]);
        let _ = eng.feed(&speech_tone(500, 16_000), Instant::now());
        eng.reset();
        assert!(!eng.in_utterance());
        assert_eq!(eng.next_utterance_id(), 1);
        let mut out = eng.feed(&speech_tone(1000, 16_000), Instant::now());
        out.extend(eng.finish());
        assert!(out.iter().all(|h| h.utterance_id == 1));
        assert!(out.iter().all(|h| "one.".starts_with(&h.text)));
        assert!(out.iter().any(|h| h.is_final && h.text == "one."));
    }

    #[test]
    fn empty_script_falls_back_to_default() {
        let eng = MockAsrEngine::with_script(Vec::<String>::new());
        assert_eq!(eng.script(), default_script().as_slice());
    }
}
