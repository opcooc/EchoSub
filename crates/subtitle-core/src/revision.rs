//! Revision chain state machine (architecture doc §4.6).
//!
//! Per speaker it keeps:
//! * the **live** utterance: id, source, latest translation (`prev_translation`);
//! * the **committed history**: source sentences of finalized utterances,
//!   capped at 5 (oldest -> newest).
//!
//! `on_partial` translates with `is_final = false` and updates the live
//! translation; `on_final` translates with `is_final = true`, pushes the source
//! into history and closes the live utterance. Each emitted [`Subtitle`]
//! carries the LCP ratio vs the previous translation of the same utterance
//! (0.0 for the first revision or when the utterance id changes).

use std::collections::VecDeque;

use subtitle_mt::{lcp_ratio, Lang, TranslateReq};
use subtitle_protocol::{ApiError, Speaker, Subtitle};

/// Committed source history kept per speaker (architecture §4.6: cap 5).
pub const DEFAULT_HISTORY_CAP: usize = 5;

#[derive(Clone, Debug)]
struct LiveUtterance {
    utterance_id: u64,
    source: String,
    translation: String,
}

/// Per-speaker revision state machine.
#[derive(Clone, Debug)]
pub struct RevisionChain {
    target: Lang,
    history_cap: usize,
    live: [Option<LiveUtterance>; 2],
    history: [VecDeque<String>; 2],
}

impl Default for RevisionChain {
    fn default() -> Self {
        Self::new()
    }
}

impl RevisionChain {
    /// Chain with the default target language (`zh`) and history cap 5.
    pub fn new() -> Self {
        Self::with_target(Lang::default())
    }

    /// Chain with a specific target language and history cap 5.
    pub fn with_target(target: Lang) -> Self {
        Self::with_config(target, DEFAULT_HISTORY_CAP)
    }

    /// Chain with explicit target language and per-speaker history cap.
    /// `history_cap = 0` disables history.
    pub fn with_config(target: Lang, history_cap: usize) -> Self {
        Self {
            target,
            history_cap,
            live: [None, None],
            history: std::array::from_fn(|_| VecDeque::new()),
        }
    }

    pub fn target_lang(&self) -> &Lang {
        &self.target
    }

    /// Change the target language used for subsequent requests.
    pub fn set_target_lang(&mut self, lang: Lang) {
        self.target = lang;
    }

    pub fn history_cap(&self) -> usize {
        self.history_cap
    }

    /// Committed source history for `speaker`, oldest -> newest (at most
    /// `history_cap` entries).
    pub fn history(&self, speaker: Speaker) -> Vec<String> {
        self.history[speaker.index()].iter().cloned().collect()
    }

    /// Utterance id of the open / live utterance for `speaker`, if any.
    pub fn live_utterance_id(&self, speaker: Speaker) -> Option<u64> {
        self.live[speaker.index()].as_ref().map(|l| l.utterance_id)
    }

    /// Latest live translation for `speaker`, if an utterance is open.
    pub fn live_translation(&self, speaker: Speaker) -> Option<&str> {
        self.live[speaker.index()]
            .as_ref()
            .map(|l| l.translation.as_str())
    }

    /// Latest live ASR source for `speaker`, if an utterance is open.
    pub fn live_source(&self, speaker: Speaker) -> Option<&str> {
        self.live[speaker.index()]
            .as_ref()
            .map(|l| l.source.as_str())
    }

    /// Handle a partial ASR hypothesis.
    ///
    /// `translate` is called with the rendered request (source, `is_final =
    /// false`, target, per-speaker history, `previous_translation` = live
    /// translation of the same utterance id).
    pub fn on_partial<F>(
        &mut self,
        speaker: Speaker,
        utterance_id: u64,
        source: impl Into<String>,
        translate: F,
    ) -> Result<Subtitle, ApiError>
    where
        F: FnMut(&TranslateReq) -> Result<String, ApiError>,
    {
        self.step(speaker, utterance_id, source.into(), false, translate)
    }

    /// Handle a final ASR hypothesis.
    ///
    /// `translate` is called with `is_final = true`, the live `previous_translation`
    /// (if the utterance id matches), and the committed history **before** the
    /// current source is pushed. On success the source is pushed into the
    /// speaker's history (cap enforced), and the live utterance is closed.
    pub fn on_final<F>(
        &mut self,
        speaker: Speaker,
        utterance_id: u64,
        source: impl Into<String>,
        translate: F,
    ) -> Result<Subtitle, ApiError>
    where
        F: FnMut(&TranslateReq) -> Result<String, ApiError>,
    {
        self.step(speaker, utterance_id, source.into(), true, translate)
    }

    fn step<F>(
        &mut self,
        speaker: Speaker,
        utterance_id: u64,
        source: String,
        is_final: bool,
        mut translate: F,
    ) -> Result<Subtitle, ApiError>
    where
        F: FnMut(&TranslateReq) -> Result<String, ApiError>,
    {
        let idx = speaker.index();
        // A live translation only applies to the same utterance id; a new id
        // (utterance switch without a final) starts fresh.
        let previous = match &self.live[idx] {
            Some(live) if live.utterance_id == utterance_id => Some(live.translation.clone()),
            _ => None,
        };
        let history: Vec<String> = self.history[idx].iter().cloned().collect();
        let req = TranslateReq {
            source: source.clone(),
            is_final,
            target: self.target.clone(),
            history,
            previous_translation: previous.clone(),
        };

        // Errors propagate without mutating the chain state.
        let out = translate(&req)?;
        let text = out.trim().to_string();
        let lcp = match previous.as_deref() {
            Some(prev) if !prev.is_empty() => lcp_ratio(prev, &text),
            _ => 0.0,
        };

        if is_final {
            self.live[idx] = None;
            if self.history_cap > 0 {
                let hist = &mut self.history[idx];
                hist.push_back(source.clone());
                while hist.len() > self.history_cap {
                    hist.pop_front();
                }
            }
        } else {
            self.live[idx] = Some(LiveUtterance {
                utterance_id,
                source: source.clone(),
                translation: text.clone(),
            });
        }

        Ok(Subtitle {
            utterance_id,
            source,
            text,
            is_final,
            speaker,
            lcp,
            lang: None,
            latency_ms: None,
        })
    }

    /// Clear live utterances and committed history for both speakers.
    pub fn reset(&mut self) {
        self.live = [None, None];
        self.history = std::array::from_fn(|_| VecDeque::new());
    }

    /// Clear live utterance and history for one speaker only.
    pub fn reset_speaker(&mut self, speaker: Speaker) {
        let idx = speaker.index();
        self.live[idx] = None;
        self.history[idx].clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upper(req: &TranslateReq) -> Result<String, ApiError> {
        Ok(req.source.to_uppercase())
    }

    #[test]
    fn partial_to_partial_computes_lcp_against_previous_translation() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let mut seen: Vec<TranslateReq> = Vec::new();

        let s1 = chain
            .on_partial(Speaker::Their, 1, "abc", |req| {
                seen.push(req.clone());
                upper(req)
            })
            .unwrap();
        assert_eq!(s1.utterance_id, 1);
        assert_eq!(s1.source, "abc");
        assert_eq!(s1.text, "ABC");
        assert!(!s1.is_final);
        assert_eq!(s1.speaker, Speaker::Their);
        assert_eq!(s1.lcp, 0.0, "first revision has no previous translation");
        assert_eq!(s1.lang, None);
        assert_eq!(s1.latency_ms, None);

        // prev "ABC" is a prefix of "ABCD" -> lcp 1.0.
        let s2 = chain
            .on_partial(Speaker::Their, 1, "abcd", |req| {
                seen.push(req.clone());
                upper(req)
            })
            .unwrap();
        assert_eq!(s2.text, "ABCD");
        assert_eq!(s2.lcp, 1.0);

        // prev "ABCD" vs "ABXD": common prefix "AB" -> 2/4 = 0.5.
        let s3 = chain
            .on_partial(Speaker::Their, 1, "abxd", |req| {
                seen.push(req.clone());
                upper(req)
            })
            .unwrap();
        assert_eq!(s3.text, "ABXD");
        assert!((s3.lcp - 0.5).abs() < 1e-6, "lcp={}", s3.lcp);

        // Requests carry previous_translation, is_final=false and the target.
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0].previous_translation, None);
        assert_eq!(seen[1].previous_translation.as_deref(), Some("ABC"));
        assert_eq!(seen[2].previous_translation.as_deref(), Some("ABCD"));
        assert!(seen.iter().all(|r| !r.is_final));
        assert!(seen.iter().all(|r| r.target.code == "en"));
        assert!(seen.iter().all(|r| r.history.is_empty()));

        assert_eq!(chain.live_utterance_id(Speaker::Their), Some(1));
        assert_eq!(chain.live_translation(Speaker::Their), Some("ABXD"));
        assert_eq!(chain.live_source(Speaker::Their), Some("abxd"));
    }

    #[test]
    fn partial_to_final_preserves_prefix_and_closes_utterance() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain
            .on_partial(Speaker::Their, 1, "abcd", |req| {
                Ok(req.source.to_uppercase())
            })
            .unwrap();

        let mut final_req: Option<TranslateReq> = None;
        let fin = chain
            .on_final(Speaker::Their, 1, "abcd", |req| {
                final_req = Some(req.clone());
                Ok(format!("{}!", req.source.to_uppercase()))
            })
            .unwrap();
        assert!(fin.is_final);
        assert_eq!(fin.text, "ABCD!");
        assert_eq!(fin.lcp, 1.0, "prev 'ABCD' is fully preserved");
        assert_eq!(
            final_req.as_ref().unwrap().previous_translation.as_deref(),
            Some("ABCD")
        );
        assert!(final_req.as_ref().unwrap().is_final);
        assert!(final_req.as_ref().unwrap().history.is_empty());

        // Live state cleared, source committed.
        assert_eq!(chain.live_utterance_id(Speaker::Their), None);
        assert_eq!(chain.live_translation(Speaker::Their), None);
        assert_eq!(chain.history(Speaker::Their), vec!["abcd".to_string()]);
    }

    #[test]
    fn partial_to_final_with_rewrite_computes_lower_lcp() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain
            .on_partial(Speaker::Their, 1, "abcd", |_| Ok("ABCD".to_string()))
            .unwrap();
        let fin = chain
            .on_final(Speaker::Their, 1, "abcd", |_| Ok("ABXY".to_string()))
            .unwrap();
        assert!(fin.is_final);
        assert_eq!(fin.text, "ABXY");
        // "ABCD" vs "ABXY": common prefix "AB" -> 2/4.
        assert!((fin.lcp - 0.5).abs() < 1e-6, "lcp={}", fin.lcp);
    }

    #[test]
    fn final_without_previous_partial_has_zero_lcp_and_commits() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let mut req_seen: Option<TranslateReq> = None;
        let fin = chain
            .on_final(Speaker::Their, 7, "hello", |req| {
                req_seen = Some(req.clone());
                Ok(req.source.to_uppercase())
            })
            .unwrap();
        assert_eq!(fin.lcp, 0.0);
        assert_eq!(req_seen.unwrap().previous_translation, None);
        assert_eq!(chain.history(Speaker::Their), vec!["hello".to_string()]);
    }

    #[test]
    fn utterance_switch_starts_fresh_without_committing_previous() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain.on_partial(Speaker::Their, 1, "one", upper).unwrap();
        assert_eq!(chain.live_utterance_id(Speaker::Their), Some(1));

        let mut req_seen: Option<TranslateReq> = None;
        let s = chain
            .on_partial(Speaker::Their, 2, "two", |req| {
                req_seen = Some(req.clone());
                upper(req)
            })
            .unwrap();
        // New utterance id: no previous translation, LCP 0, history still empty.
        let req = req_seen.unwrap();
        assert_eq!(req.previous_translation, None);
        assert!(req.history.is_empty());
        assert_eq!(s.lcp, 0.0);
        assert_eq!(s.utterance_id, 2);
        assert_eq!(chain.live_utterance_id(Speaker::Their), Some(2));
        assert_eq!(chain.live_translation(Speaker::Their), Some("TWO"));
        assert!(
            chain.history(Speaker::Their).is_empty(),
            "u1 was never finalized"
        );

        // Finalizing u2 commits only u2.
        let mut fin_req: Option<TranslateReq> = None;
        let fin = chain
            .on_final(Speaker::Their, 2, "two.", |req| {
                fin_req = Some(req.clone());
                upper(req)
            })
            .unwrap();
        assert!(fin.is_final);
        assert_eq!(
            fin_req.unwrap().previous_translation.as_deref(),
            Some("TWO")
        );
        assert_eq!(chain.history(Speaker::Their), vec!["two.".to_string()]);

        // Next utterance sees committed history and no previous translation.
        let mut next_req: Option<TranslateReq> = None;
        let _ = chain
            .on_partial(Speaker::Their, 3, "three", |req| {
                next_req = Some(req.clone());
                upper(req)
            })
            .unwrap();
        let next = next_req.unwrap();
        assert_eq!(next.previous_translation, None);
        assert_eq!(next.history, vec!["two.".to_string()]);
    }

    #[test]
    fn speakers_are_isolated() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain
            .on_final(Speaker::Their, 1, "their src", upper)
            .unwrap();
        assert_eq!(chain.history(Speaker::Their), vec!["their src".to_string()]);
        assert!(chain.history(Speaker::Mine).is_empty());

        let mut mine_req: Option<TranslateReq> = None;
        let _ = chain
            .on_partial(Speaker::Mine, 1, "mine abc", |req| {
                mine_req = Some(req.clone());
                upper(req)
            })
            .unwrap();
        let mreq = mine_req.unwrap();
        assert_eq!(mreq.previous_translation, None);
        assert!(mreq.history.is_empty(), "mine must not see their history");
        assert_eq!(chain.live_translation(Speaker::Mine), Some("MINE ABC"));
        assert_eq!(chain.live_translation(Speaker::Their), None);

        // They can even share the same utterance_id without interfering.
        let _ = chain
            .on_partial(Speaker::Their, 1, "their new", upper)
            .unwrap();
        assert_eq!(chain.live_translation(Speaker::Their), Some("THEIR NEW"));
        assert_eq!(chain.live_translation(Speaker::Mine), Some("MINE ABC"));
        assert_eq!(chain.live_utterance_id(Speaker::Their), Some(1));
        assert_eq!(chain.live_utterance_id(Speaker::Mine), Some(1));

        // Their partial request sees their history, not mine's live state.
        let mut their_req: Option<TranslateReq> = None;
        let _ = chain
            .on_partial(Speaker::Their, 2, "x", |req| {
                their_req = Some(req.clone());
                upper(req)
            })
            .unwrap();
        let treq = their_req.unwrap();
        assert_eq!(treq.previous_translation, None);
        assert_eq!(treq.history, vec!["their src".to_string()]);
    }

    #[test]
    fn history_cap_is_five_per_speaker() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let mut histories_seen: Vec<Vec<String>> = Vec::new();
        for i in 0..7u64 {
            let _ = chain
                .on_final(Speaker::Their, i + 1, format!("s{i}"), |req| {
                    histories_seen.push(req.history.clone());
                    Ok(req.source.clone())
                })
                .unwrap();
        }
        // 7th final (s6) sees the previous 5 committed sources s1..s5.
        assert_eq!(histories_seen[0].len(), 0);
        assert_eq!(histories_seen[5].len(), 5);
        assert_eq!(histories_seen[5], vec!["s0", "s1", "s2", "s3", "s4"]);
        assert_eq!(histories_seen[6], vec!["s1", "s2", "s3", "s4", "s5"]);
        // Cap enforced: only the newest 5 remain, oldest -> newest.
        assert_eq!(
            chain.history(Speaker::Their),
            vec!["s2", "s3", "s4", "s5", "s6"]
        );

        // Mine has its own independent cap.
        for i in 0..6u64 {
            let _ = chain
                .on_final(Speaker::Mine, i + 1, format!("m{i}"), |req| {
                    Ok(req.source.clone())
                })
                .unwrap();
        }
        assert_eq!(
            chain.history(Speaker::Mine),
            vec!["m1", "m2", "m3", "m4", "m5"]
        );
        assert_eq!(
            chain.history(Speaker::Their),
            vec!["s2", "s3", "s4", "s5", "s6"]
        );
    }

    #[test]
    fn history_cap_can_be_configured_or_disabled() {
        let mut chain = RevisionChain::with_config(Lang::en(), 2);
        for i in 0..5u64 {
            let _ = chain
                .on_final(Speaker::Their, i + 1, format!("s{i}"), |req| {
                    Ok(req.source.clone())
                })
                .unwrap();
        }
        assert_eq!(chain.history(Speaker::Their), vec!["s3", "s4"]);

        let mut no_hist = RevisionChain::with_config(Lang::en(), 0);
        let mut last_req = None;
        for i in 0..3u64 {
            let _ = no_hist
                .on_final(Speaker::Their, i + 1, format!("s{i}"), |req| {
                    last_req = Some(req.clone());
                    Ok(req.source.clone())
                })
                .unwrap();
        }
        assert!(no_hist.history(Speaker::Their).is_empty());
        assert!(last_req.unwrap().history.is_empty());
    }

    #[test]
    fn history_and_prev_are_both_passed_to_translate_fn() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain.on_final(Speaker::Their, 1, "first", upper).unwrap();
        let _ = chain
            .on_partial(Speaker::Their, 2, "second part", upper)
            .unwrap();
        let mut req_seen: Option<TranslateReq> = None;
        let _ = chain
            .on_final(Speaker::Their, 2, "second part.", |req| {
                req_seen = Some(req.clone());
                upper(req)
            })
            .unwrap();
        let req = req_seen.unwrap();
        assert_eq!(req.history, vec!["first".to_string()]);
        assert_eq!(req.previous_translation.as_deref(), Some("SECOND PART"));
        assert!(req.is_final);
        // Finalizing commits the source after the request was built.
        assert_eq!(chain.history(Speaker::Their), vec!["first", "second part."]);
    }

    #[test]
    fn translate_error_does_not_corrupt_state() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain.on_partial(Speaker::Their, 1, "abc", upper).unwrap();

        let err = chain
            .on_partial(Speaker::Their, 1, "abcd", |req| {
                assert_eq!(req.previous_translation.as_deref(), Some("ABC"));
                Err(ApiError::Engine("boom".into()))
            })
            .unwrap_err();
        assert!(matches!(err, ApiError::Engine(ref m) if m == "boom"));
        assert_eq!(chain.live_translation(Speaker::Their), Some("ABC"));
        assert_eq!(chain.live_source(Speaker::Their), Some("abc"));

        let err = chain
            .on_final(Speaker::Their, 1, "abcd", |_| {
                Err(ApiError::Engine("final failed".into()))
            })
            .unwrap_err();
        assert!(matches!(err, ApiError::Engine(_)));
        assert_eq!(chain.live_utterance_id(Speaker::Their), Some(1));
        assert!(chain.history(Speaker::Their).is_empty());

        // Still works afterwards with intact previous translation.
        let s = chain.on_partial(Speaker::Their, 1, "abcde", upper).unwrap();
        assert_eq!(s.text, "ABCDE");
        assert_eq!(s.lcp, 1.0);
    }

    #[test]
    fn target_language_switch_applies_to_next_request() {
        let mut chain = RevisionChain::with_target(Lang::zh());
        assert_eq!(chain.target_lang().code, "zh");
        chain.set_target_lang(Lang::from_code("ja").unwrap());
        let mut req_seen: Option<TranslateReq> = None;
        let _ = chain
            .on_partial(Speaker::Their, 1, "x", |req| {
                req_seen = Some(req.clone());
                Ok("y".to_string())
            })
            .unwrap();
        assert_eq!(req_seen.unwrap().target.code, "ja");
    }

    #[test]
    fn reset_and_reset_speaker_clear_state() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let _ = chain.on_partial(Speaker::Their, 1, "a", upper).unwrap();
        let _ = chain.on_final(Speaker::Mine, 1, "b", upper).unwrap();
        chain.reset_speaker(Speaker::Their);
        assert_eq!(chain.live_utterance_id(Speaker::Their), None);
        assert!(chain.history(Speaker::Their).is_empty());
        assert_eq!(chain.history(Speaker::Mine), vec!["b".to_string()]);

        chain.reset();
        assert!(chain.history(Speaker::Mine).is_empty());
        assert_eq!(chain.live_utterance_id(Speaker::Mine), None);
    }

    #[test]
    fn output_is_trimmed_and_empty_previous_is_not_used_for_lcp() {
        let mut chain = RevisionChain::with_target(Lang::en());
        let s = chain
            .on_partial(Speaker::Their, 1, " a ", |_| Ok("  X  ".to_string()))
            .unwrap();
        assert_eq!(s.text, "X");
        // Previous translation was empty: behave like "no previous".
        let _ = chain
            .on_partial(Speaker::Their, 1, " b ", |_| Ok("   ".to_string()))
            .unwrap();
        let s = chain
            .on_partial(Speaker::Their, 1, " c ", |_| Ok("YZ".to_string()))
            .unwrap();
        assert_eq!(s.lcp, 0.0);
    }
}
