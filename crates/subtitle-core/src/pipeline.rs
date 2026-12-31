//! End-to-end pipeline: PCM -> [`AsrEngine`] -> [`RevisionChain`] -> [`TranslationEngine`].
//!
//! Each speaker has its own ASR lane (utterance ids and streaming state are
//! independent per speaker). Real engines are injected with
//! [`Pipeline::with_engines`]; test-only mock engines are available under the
//! `test-support` feature.
//!
//! Note on VAD: streaming ASR engines such as tinyasr carry their own
//! Silero VAD and endpointing (architecture doc §4.4), so the pipeline feeds
//! raw 16 kHz mono PCM straight to the ASR lane. `subtitle_audio::EnergyVad`
//! is available for windowed engines (whisper.cpp / cloud ASR).

use std::sync::Arc;
use std::time::Instant;

use subtitle_asr::{AsrEngine, AsrHypothesis};
use subtitle_mt::{Lang, TranslateReq, TranslationEngine};
#[cfg(any(test, feature = "test-support"))]
use subtitle_asr::MockAsrEngine;
#[cfg(any(test, feature = "test-support"))]
use subtitle_mt::MockTranslator;
use subtitle_protocol::{ApiError, Speaker, Subtitle};

use crate::metrics::MetricsCollector;
use crate::revision::RevisionChain;

/// Test-only scripted lines for the mock `"their"` lane (not used in production).
#[cfg(any(test, feature = "test-support"))]
pub const DEFAULT_THEIR_SCRIPT: &[&str] = &[
    "Hello everyone, thanks for joining the meeting.",
    "Let's review the project timeline for next week.",
    "Could you share your screen and walk us through the design?",
    "I think we should focus on the latency issue first.",
    "That sounds good to me, let's schedule a follow-up tomorrow.",
];

/// Test-only scripted lines for the mock `"mine"` lane (not used in production).
#[cfg(any(test, feature = "test-support"))]
pub const DEFAULT_MINE_SCRIPT: &[&str] = &[
    "大家好，感谢参加今天的会议。",
    "我先简单介绍一下项目的进展。",
    "这个方案我们需要再讨论一下细节。",
    "好的，那我们下周同一时间继续沟通。",
];

/// Lightweight language heuristic used by the mock pipeline (real builds use
/// `tinylid` on the speech segment). Script-based and deterministic:
/// kana -> `ja`, hangul -> `ko`, any Han character -> `zh`, otherwise `en`.
pub fn detect_language(text: &str) -> &'static str {
    let mut has_kana = false;
    let mut has_hangul = false;
    let mut has_han = false;
    for c in text.chars() {
        let u = c as u32;
        if (0x3040..=0x30FF).contains(&u) {
            has_kana = true;
        } else if (0xAC00..=0xD7AF).contains(&u) || (0x1100..=0x11FF).contains(&u) {
            has_hangul = true;
        } else if (0x4E00..=0x9FFF).contains(&u) || (0x3400..=0x4DBF).contains(&u) {
            has_han = true;
        }
    }
    if has_kana {
        "ja"
    } else if has_hangul {
        "ko"
    } else if has_han {
        "zh"
    } else {
        "en"
    }
}

/// The orchestrated ASR -> revision chain -> translator pipeline.
pub struct Pipeline {
    chain: RevisionChain,
    translator: Box<dyn TranslationEngine>,
    /// Per-speaker ASR lanes indexed by [`Speaker::index`] (0 = Their, 1 = Mine).
    asr: [Box<dyn AsrEngine>; 2],
    metrics: Arc<MetricsCollector>,
    source_lang: Option<String>,
}

impl Pipeline {
    /// Test-only pipeline with mock ASR scripts + mock translator.
    #[cfg(any(test, feature = "test-support"))]
    pub fn new(target_lang: Lang) -> Self {
        Self::with_metrics(target_lang, Arc::new(MetricsCollector::new()))
    }

    /// Test-only: like [`new`](Self::new) but records metrics into `metrics`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_metrics(target_lang: Lang, metrics: Arc<MetricsCollector>) -> Self {
        let their = MockAsrEngine::with_script(DEFAULT_THEIR_SCRIPT.iter().map(|s| s.to_string()));
        let mine = MockAsrEngine::with_script(DEFAULT_MINE_SCRIPT.iter().map(|s| s.to_string()));
        Self::with_engines(
            target_lang,
            Box::new(their),
            Box::new(mine),
            Box::new(MockTranslator::new()),
            metrics,
        )
    }

    /// Pipeline with custom engines. `their_asr` handles output audio (remote
    /// participants), `mine_asr` handles microphone audio (local user).
    pub fn with_engines(
        target_lang: Lang,
        their_asr: Box<dyn AsrEngine>,
        mine_asr: Box<dyn AsrEngine>,
        translator: Box<dyn TranslationEngine>,
        metrics: Arc<MetricsCollector>,
    ) -> Self {
        Self {
            chain: RevisionChain::with_target(target_lang),
            translator,
            asr: [their_asr, mine_asr],
            metrics,
            source_lang: None,
        }
    }

    /// Change the translation target language for subsequent hypotheses.
    pub fn set_target_lang(&mut self, lang: Lang) {
        self.chain.set_target_lang(lang);
    }

    pub fn target_lang(&self) -> &Lang {
        self.chain.target_lang()
    }

    /// Force a source language (skips the mock heuristic) or `None` for auto.
    pub fn set_source_lang(&mut self, lang: Option<String>) {
        self.source_lang = lang.filter(|s| !s.trim().is_empty());
    }

    pub fn source_lang(&self) -> Option<&str> {
        self.source_lang.as_deref()
    }

    /// Latest VAD-gated language detection from either ASR lane:
    /// `(code, confidence, language_pack_available)`.
    pub fn detected_language(&self) -> Option<(String, f32, bool)> {
        self.asr[0]
            .detected_language()
            .or_else(|| self.asr[1].detected_language())
    }

    /// Access the revision chain (history, live translations).
    pub fn chain(&self) -> &RevisionChain {
        &self.chain
    }

    /// Shared metrics collector.
    pub fn metrics(&self) -> &Arc<MetricsCollector> {
        &self.metrics
    }

    /// Feed 16 kHz mono PCM for `speaker` at engine time `now`.
    ///
    /// Returns the subtitles produced by the mock ASR for this chunk (partials
    /// and/or a final). Translation errors abort the remaining hypotheses of
    /// this call and are returned to the caller.
    pub fn feed(
        &mut self,
        speaker: Speaker,
        pcm: &[f32],
        now: Instant,
    ) -> Result<Vec<Subtitle>, ApiError> {
        let idx = speaker.index();
        let hyps = self.asr[idx].feed(pcm, now);
        self.process_hypotheses(speaker, hyps)
    }

    /// Flush the ASR lane of `speaker` (end-of-stream) and process any final
    /// hypothesis it emits.
    pub fn finish(&mut self, speaker: Speaker) -> Result<Vec<Subtitle>, ApiError> {
        let idx = speaker.index();
        let hyps = self.asr[idx].finish();
        self.process_hypotheses(speaker, hyps)
    }

    /// Clear ASR lanes, revision chain and detected language (metrics are kept).
    pub fn reset(&mut self) {
        self.asr[0].reset();
        self.asr[1].reset();
        self.chain.reset();
    }

    fn process_hypotheses(
        &mut self,
        speaker: Speaker,
        hyps: Vec<AsrHypothesis>,
    ) -> Result<Vec<Subtitle>, ApiError> {
        let idx = speaker.index();
        let mut out = Vec::with_capacity(hyps.len());
        for hyp in hyps {
            if hyp.text.trim().is_empty() {
                continue;
            }
            let mut had_previous = false;
            let mut latency_ms = 0.0f32;
            let translator = &mut self.translator;
            let engine_lang = self.asr[idx]
                .detected_language()
                .map(|(code, _, _)| code);
            let mut translate = |req: &TranslateReq| -> Result<String, ApiError> {
                had_previous = req
                    .previous_translation
                    .as_deref()
                    .map(|p| !p.is_empty())
                    .unwrap_or(false);
                let started = Instant::now();
                let res = translator.translate(req.clone());
                latency_ms = (started.elapsed().as_secs_f64() * 1000.0) as f32;
                res
            };
            let mut sub = if hyp.is_final {
                self.chain
                    .on_final(speaker, hyp.utterance_id, hyp.text, &mut translate)?
            } else {
                self.chain
                    .on_partial(speaker, hyp.utterance_id, hyp.text, &mut translate)?
            };
            drop(translate);

            self.metrics
                .record_translation(latency_ms, sub.lcp, had_previous);
            sub.latency_ms = Some(latency_ms.round().max(0.0) as u64);
            sub.lang = Some(match &self.source_lang {
                Some(code) => code.clone(),
                None => engine_lang
                    .clone()
                    .unwrap_or_else(|| detect_language(&sub.source).to_string()),
            });
            out.push(sub);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use subtitle_asr::{silence, speech_tone};

    fn speech(ms: u32) -> Vec<f32> {
        speech_tone(ms, 16_000)
    }
    fn quiet(ms: u32) -> Vec<f32> {
        silence(ms, 16_000)
    }

    /// Feed `speech_ms` of tone in 100 ms chunks followed by 500 ms silence in
    /// 100 ms chunks (crosses MockAsr's 500 ms endpoint exactly).
    fn feed_utterance(pipeline: &mut Pipeline, speaker: Speaker, speech_ms: u32) -> Vec<Subtitle> {
        let mut out = Vec::new();
        for _ in 0..(speech_ms / 100) {
            out.extend(
                pipeline
                    .feed(speaker, &speech(100), Instant::now())
                    .unwrap(),
            );
        }
        for _ in 0..5 {
            out.extend(pipeline.feed(speaker, &quiet(100), Instant::now()).unwrap());
        }
        out
    }

    struct RecordingTranslator {
        inner: MockTranslator,
        reqs: Arc<Mutex<Vec<TranslateReq>>>,
    }

    impl TranslationEngine for RecordingTranslator {
        fn name(&self) -> &str {
            "recording-mock"
        }
        fn translate(&mut self, req: TranslateReq) -> Result<String, ApiError> {
            self.reqs.lock().unwrap().push(req.clone());
            self.inner.translate(req)
        }
    }

    struct ScriptedAsr {
        hyps: VecDeque<AsrHypothesis>,
    }

    impl AsrEngine for ScriptedAsr {
        fn name(&self) -> &str {
            "scripted"
        }
        fn feed(&mut self, _pcm: &[f32], _now: Instant) -> Vec<AsrHypothesis> {
            self.hyps.drain(..).collect()
        }
    }

    #[test]
    fn end_to_end_mock_pipeline_emits_partials_then_final() {
        let metrics = Arc::new(MetricsCollector::new());
        let reqs = Arc::new(Mutex::new(Vec::new()));
        let their = MockAsrEngine::with_script(["Hello world."]);
        let mine = MockAsrEngine::with_script(["你好世界。"]);
        let translator = RecordingTranslator {
            inner: MockTranslator::new(),
            reqs: reqs.clone(),
        };
        let mut pipeline = Pipeline::with_engines(
            Lang::zh(),
            Box::new(their),
            Box::new(mine),
            Box::new(translator),
            metrics.clone(),
        );

        let subs = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert_eq!(subs.len(), 4, "3 partials + 1 final: {subs:?}");
        let sources: Vec<&str> = subs.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources[0], "Hell");
        assert_eq!(sources[1], "Hello w");
        assert_eq!(sources[2], "Hello worl");
        assert_eq!(sources[3], "Hello world.");
        assert!(subs[..3].iter().all(|s| !s.is_final));
        assert!(subs[3].is_final);

        let texts: Vec<&str> = subs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts[0], "〔中文〕Hell");
        assert_eq!(texts[1], "〔中文〕Hello w");
        assert_eq!(texts[2], "〔中文〕Hello worl");
        assert_eq!(texts[3], "〔中文〕Hello world.");
        assert!(subs.iter().all(|s| s.utterance_id == 1));
        assert!(subs.iter().all(|s| s.speaker == Speaker::Their));
        assert!(subs.iter().all(|s| s.lang.as_deref() == Some("en")));
        assert!(subs.iter().all(|s| s.latency_ms.is_some()));
        assert_eq!(subs[0].lcp, 0.0);
        assert_eq!(subs[1].lcp, 1.0);
        assert_eq!(subs[2].lcp, 1.0);
        assert_eq!(subs[3].lcp, 1.0);

        // Requests: previous translation chains, final has is_final + previous.
        {
            let reqs_log = reqs.lock().unwrap();
            assert_eq!(reqs_log.len(), 4);
            assert_eq!(reqs_log[0].previous_translation, None);
            assert!(!reqs_log[0].is_final);
            assert_eq!(
                reqs_log[1].previous_translation.as_deref(),
                Some("〔中文〕Hell")
            );
            assert_eq!(
                reqs_log[3].previous_translation.as_deref(),
                Some("〔中文〕Hello worl")
            );
            assert!(reqs_log[3].is_final);
            assert_eq!(reqs_log[3].target.code, "zh");
            assert!(reqs_log.iter().all(|r| r.history.is_empty()));
        }

        // History committed only on final.
        assert_eq!(
            pipeline.chain().history(Speaker::Their),
            vec!["Hello world."]
        );
        assert_eq!(pipeline.chain().live_utterance_id(Speaker::Their), None);

        // Metrics: 4 latency samples, all 3 revisions had previous with lcp 1.0.
        let snap = metrics.snapshot();
        assert_eq!(metrics.sample_count(), 4);
        assert!(snap.latency_p50_ms >= 0.0 && snap.latency_p90_ms >= snap.latency_p50_ms);
        assert!((snap.lcp - 1.0).abs() < 1e-4, "lcp={}", snap.lcp);
        assert!((snap.prefix_hit_rate - 1.0).abs() < 1e-4);

        // Second utterance: ids increment and the first sentence is now history.
        let subs2 = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(subs2.iter().all(|s| s.utterance_id == 2));
        assert_eq!(
            subs2[0].lcp, 0.0,
            "new utterance has no previous translation"
        );
        let reqs_log = reqs.lock().unwrap();
        assert_eq!(reqs_log.len(), 8);
        for r in &reqs_log[4..] {
            assert_eq!(r.history, vec!["Hello world.".to_string()]);
        }
        assert_eq!(reqs_log[4].previous_translation, None);
    }

    #[test]
    fn second_utterance_receives_committed_history() {
        let metrics = Arc::new(MetricsCollector::new());
        let reqs = Arc::new(Mutex::new(Vec::new()));
        let their = MockAsrEngine::with_script(["one.", "two."]);
        let mine = MockAsrEngine::with_script(["一。", "二。"]);
        let mut pipeline = Pipeline::with_engines(
            Lang::en(),
            Box::new(their),
            Box::new(mine),
            Box::new(RecordingTranslator {
                inner: MockTranslator::new(),
                reqs: reqs.clone(),
            }),
            metrics,
        );

        let s1 = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert_eq!(s1.last().unwrap().text, "〔英语〕one.");
        let before = reqs.lock().unwrap().len();
        let s2 = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(s2.iter().all(|s| s.utterance_id == 2));
        assert_eq!(s2.last().unwrap().text, "〔英语〕two.");

        let reqs = reqs.lock().unwrap();
        assert_eq!(before, 4);
        assert_eq!(reqs.len(), 8);
        for r in &reqs[4..] {
            assert_eq!(r.history, vec!["one.".to_string()]);
        }
        assert_eq!(reqs[4].previous_translation, None);
        assert!(!reqs[4].is_final);
        assert!(reqs[7].is_final);
        assert_eq!(reqs[7].previous_translation.as_deref(), Some("〔英语〕two"));
    }

    #[test]
    fn speakers_have_independent_lanes_and_detected_langs() {
        let mut pipeline = Pipeline::new(Lang::zh());
        let mine = feed_utterance(&mut pipeline, Speaker::Mine, 600);
        assert_eq!(mine.len(), 4);
        assert!(mine.iter().all(|s| s.speaker == Speaker::Mine));
        assert!(mine.iter().all(|s| s.utterance_id == 1));
        assert!(mine.iter().all(|s| s.lang.as_deref() == Some("zh")));
        assert_eq!(mine[3].text, "〔中文〕大家好，感谢参加今天的会议。");
        assert_eq!(
            pipeline.chain().history(Speaker::Mine),
            vec!["大家好，感谢参加今天的会议。"]
        );
        assert!(pipeline.chain().history(Speaker::Their).is_empty());

        // Their lane starts at utterance 1 as well and uses its own script.
        let their = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert_eq!(their.len(), 4);
        assert!(their.iter().all(|s| s.utterance_id == 1));
        assert!(their.iter().all(|s| s.speaker == Speaker::Their));
        assert_eq!(
            their[3].text,
            "〔中文〕Hello everyone, thanks for joining the meeting."
        );
        assert_eq!(their[3].lang.as_deref(), Some("en"));
        assert_eq!(
            pipeline.chain().history(Speaker::Mine),
            vec!["大家好，感谢参加今天的会议。"]
        );
    }

    #[test]
    fn target_language_switch_changes_translation_tag() {
        let mut pipeline = Pipeline::new(Lang::zh());
        pipeline.set_target_lang(Lang::from_code("ja").unwrap());
        assert_eq!(pipeline.target_lang().code, "ja");
        let subs = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert_eq!(
            subs[3].text,
            "〔日语〕Hello everyone, thanks for joining the meeting."
        );
    }

    #[test]
    fn manual_source_lang_overrides_detection() {
        let mut pipeline = Pipeline::new(Lang::zh());
        pipeline.set_source_lang(Some("fr".into()));
        assert_eq!(pipeline.source_lang(), Some("fr"));
        let subs = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(subs.iter().all(|s| s.lang.as_deref() == Some("fr")));
        pipeline.set_source_lang(None);
        let subs = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(subs.iter().all(|s| s.lang.as_deref() == Some("en")));
    }

    #[test]
    fn asr_correction_rewrites_suffix_and_lowers_lcp() {
        let hyps = vec![
            AsrHypothesis {
                text: "hello wrld".into(),
                is_final: false,
                utterance_id: 1,
                start_ms: 0,
                end_ms: 200,
            },
            AsrHypothesis {
                text: "hello world".into(),
                is_final: false,
                utterance_id: 1,
                start_ms: 0,
                end_ms: 400,
            },
            AsrHypothesis {
                text: "hello world.".into(),
                is_final: true,
                utterance_id: 1,
                start_ms: 0,
                end_ms: 700,
            },
        ];
        let metrics = Arc::new(MetricsCollector::new());
        let mut pipeline = Pipeline::with_engines(
            Lang::zh(),
            Box::new(ScriptedAsr {
                hyps: hyps.into_iter().collect(),
            }),
            Box::new(ScriptedAsr {
                hyps: VecDeque::new(),
            }),
            Box::new(MockTranslator::new()),
            metrics.clone(),
        );
        let subs = pipeline
            .feed(Speaker::Their, &[0.1; 160], Instant::now())
            .unwrap();
        assert_eq!(subs.len(), 3);
        assert_eq!(subs[0].lcp, 0.0);
        assert!(
            subs[1].lcp < 0.9 && subs[1].lcp > 0.6,
            "lcp={}",
            subs[1].lcp
        );
        assert_eq!(subs[2].lcp, 1.0);
        assert!(subs[2].is_final);
        assert_eq!(subs[2].text, "〔中文〕hello world.");

        let snap = metrics.snapshot();
        // Revision 1: ~0.79 LCP (miss), revision 2: 1.0 (hit).
        assert!(snap.prefix_hit_rate > 0.0 && snap.prefix_hit_rate <= 0.5);
        assert!(snap.lcp > 0.8 && snap.lcp < 1.0);
    }

    #[test]
    fn finish_flushes_open_utterance() {
        let mut pipeline = Pipeline::new(Lang::zh());
        let mut partials = Vec::new();
        for _ in 0..3 {
            partials.extend(
                pipeline
                    .feed(Speaker::Their, &speech(100), Instant::now())
                    .unwrap(),
            );
        }
        assert_eq!(partials.len(), 1, "partial at 200 ms");
        assert_eq!(pipeline.chain().live_utterance_id(Speaker::Their), Some(1));
        let fin = pipeline.finish(Speaker::Their).unwrap();
        assert_eq!(fin.len(), 1);
        assert!(fin[0].is_final);
        assert_eq!(
            fin[0].text,
            "〔中文〕Hello everyone, thanks for joining the meeting."
        );
        assert_eq!(pipeline.chain().live_utterance_id(Speaker::Their), None);
        assert!(pipeline.finish(Speaker::Their).unwrap().is_empty());
    }

    #[test]
    fn reset_clears_asr_and_chain() {
        let mut pipeline = Pipeline::new(Lang::zh());
        let _ = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(!pipeline.chain().history(Speaker::Their).is_empty());
        pipeline.reset();
        assert!(pipeline.chain().history(Speaker::Their).is_empty());
        let subs = feed_utterance(&mut pipeline, Speaker::Their, 600);
        assert!(
            subs.iter().all(|s| s.utterance_id == 1),
            "asr reset restarts ids"
        );
    }

    #[test]
    fn detect_language_heuristic() {
        assert_eq!(detect_language("Hello world"), "en");
        assert_eq!(detect_language("今天天气很好"), "zh");
        assert_eq!(detect_language("こんにちは"), "ja");
        assert_eq!(detect_language("안녕하세요"), "ko");
        assert_eq!(detect_language("日本語のテスト"), "ja");
        assert_eq!(detect_language("12345 !?"), "en");
    }
}
