//! Subtitle emission debounce (architecture doc §4.6: 150–250 ms).
//!
//! Coalesces high-frequency partial revisions per speaker before they reach
//! the UI, while letting finals through immediately:
//!
//! * A partial is emitted immediately if no partial was emitted for that
//!   speaker within `interval_ms` (leading edge); otherwise it replaces the
//!   pending partial for that speaker.
//! * [`SubtitleDebouncer::flush_due`] emits the latest pending partial once
//!   `interval_ms` has elapsed since the last emission (trailing edge).
//! * A final is always emitted immediately and discards any pending partial
//!   for the same speaker.

use subtitle_protocol::{Speaker, Subtitle};

/// Per-speaker leading + trailing debouncer for partial subtitles.
#[derive(Clone, Debug)]
pub struct SubtitleDebouncer {
    interval_ms: u64,
    last_emit_ms: [Option<u64>; 2],
    pending: [Option<Subtitle>; 2],
}

impl SubtitleDebouncer {
    pub fn new(interval_ms: u64) -> Self {
        Self {
            interval_ms,
            last_emit_ms: [None, None],
            pending: [None, None],
        }
    }

    pub fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Change the debounce interval (effective for subsequent pushes/flushes).
    pub fn set_interval_ms(&mut self, interval_ms: u64) {
        self.interval_ms = interval_ms;
    }

    fn due(&self, idx: usize, now_ms: u64) -> bool {
        match self.last_emit_ms[idx] {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= self.interval_ms,
        }
    }

    /// Offer a subtitle at timeline position `now_ms`. Returns the subtitles
    /// that should be emitted right now (0, 1 or 2 items).
    pub fn push(&mut self, sub: Subtitle, now_ms: u64) -> Vec<Subtitle> {
        let idx = sub.speaker.index();
        if sub.is_final {
            self.pending[idx] = None;
            self.last_emit_ms[idx] = Some(now_ms);
            return vec![sub];
        }
        if self.due(idx, now_ms) {
            self.pending[idx] = None;
            self.last_emit_ms[idx] = Some(now_ms);
            vec![sub]
        } else {
            self.pending[idx] = Some(sub);
            Vec::new()
        }
    }

    /// Emit pending partials whose debounce interval has elapsed at `now_ms`.
    pub fn flush_due(&mut self, now_ms: u64) -> Vec<Subtitle> {
        let mut out = Vec::new();
        for idx in 0..2 {
            if self.pending[idx].is_some() && self.due(idx, now_ms) {
                if let Some(sub) = self.pending[idx].take() {
                    self.last_emit_ms[idx] = Some(now_ms);
                    out.push(sub);
                }
            }
        }
        out
    }

    /// Pending (not yet emitted) partial for `speaker`.
    pub fn pending(&self, speaker: Speaker) -> Option<&Subtitle> {
        self.pending[speaker.index()].as_ref()
    }

    /// Drop all pending partials (keeps the emit timestamps).
    pub fn clear(&mut self) {
        self.pending = [None, None];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(speaker: Speaker, id: u64, text: &str, is_final: bool) -> Subtitle {
        Subtitle {
            utterance_id: id,
            source: "src".into(),
            text: text.into(),
            is_final,
            speaker,
            lcp: 0.0,
            lang: None,
            latency_ms: None,
        }
    }

    #[test]
    fn leading_edge_emits_first_partial_immediately() {
        let mut d = SubtitleDebouncer::new(200);
        let out = d.push(sub(Speaker::Their, 1, "a", false), 0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "a");
    }

    #[test]
    fn partials_within_interval_are_coalesced_to_the_latest() {
        let mut d = SubtitleDebouncer::new(200);
        let _ = d.push(sub(Speaker::Their, 1, "a", false), 0);
        // Inside the window: buffered, not emitted.
        assert!(d.push(sub(Speaker::Their, 1, "ab", false), 50).is_empty());
        assert!(d.push(sub(Speaker::Their, 1, "abc", false), 120).is_empty());
        assert_eq!(d.pending(Speaker::Their).unwrap().text, "abc");
        // Still not due.
        assert!(d.flush_due(190).is_empty());
        assert!(d.pending(Speaker::Their).is_some());
        // Due at 200: emits the latest buffered partial only.
        let out = d.flush_due(200);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "abc");
        assert!(d.pending(Speaker::Their).is_none());
        assert!(d.flush_due(400).is_empty());
    }

    #[test]
    fn push_after_interval_emits_immediately_and_drops_pending() {
        let mut d = SubtitleDebouncer::new(200);
        let _ = d.push(sub(Speaker::Their, 1, "a", false), 0);
        assert!(d.push(sub(Speaker::Their, 1, "ab", false), 60).is_empty());
        let out = d.push(sub(Speaker::Their, 1, "abc", false), 200);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, "abc");
        assert!(d.pending(Speaker::Their).is_none());
    }

    #[test]
    fn final_passes_through_and_clears_pending_partial() {
        let mut d = SubtitleDebouncer::new(200);
        let _ = d.push(sub(Speaker::Their, 1, "a", false), 0);
        assert!(d.push(sub(Speaker::Their, 1, "ab", false), 50).is_empty());
        let out = d.push(sub(Speaker::Their, 1, "abc.", true), 60);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_final);
        assert_eq!(out[0].text, "abc.");
        assert!(d.pending(Speaker::Their).is_none());
        assert!(
            d.flush_due(1000).is_empty(),
            "pending partial was discarded"
        );
    }

    #[test]
    fn speakers_are_debounced_independently() {
        let mut d = SubtitleDebouncer::new(200);
        let out = d.push(sub(Speaker::Their, 1, "t1", false), 0);
        assert_eq!(out.len(), 1);
        // Mine's first partial is independent of Their's last emit time.
        let out = d.push(sub(Speaker::Mine, 1, "m1", false), 10);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].speaker, Speaker::Mine);

        // Both buffer inside their windows.
        assert!(d.push(sub(Speaker::Their, 1, "t2", false), 60).is_empty());
        assert!(d.push(sub(Speaker::Mine, 1, "m2", false), 70).is_empty());
        let out = d.flush_due(200);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].speaker, Speaker::Their);
        assert_eq!(out[0].text, "t2");
        let out = d.flush_due(210);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].speaker, Speaker::Mine);
        assert_eq!(out[0].text, "m2");
    }

    #[test]
    fn zero_interval_emits_everything() {
        let mut d = SubtitleDebouncer::new(0);
        assert_eq!(d.push(sub(Speaker::Their, 1, "a", false), 0).len(), 1);
        assert_eq!(d.push(sub(Speaker::Their, 1, "ab", false), 0).len(), 1);
    }

    #[test]
    fn set_interval_and_clear() {
        let mut d = SubtitleDebouncer::new(200);
        let _ = d.push(sub(Speaker::Their, 1, "a", false), 0);
        assert!(d.push(sub(Speaker::Their, 1, "ab", false), 50).is_empty());
        d.clear();
        assert!(d.pending(Speaker::Their).is_none());
        d.set_interval_ms(100);
        assert_eq!(d.interval_ms(), 100);
        let out = d.push(sub(Speaker::Their, 1, "ac", false), 100);
        assert_eq!(out.len(), 1);
    }
}
