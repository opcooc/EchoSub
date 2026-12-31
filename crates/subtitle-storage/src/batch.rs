//! Simple write buffer for batching subtitle upserts.
//!
//! Architecture doc §12.3 / §14.5: `subtitle-core` writes subtitle revisions
//! through a buffer flushed every **200 ms or 50 rows**, so the translation
//! hot path never waits on SQLite fsyncs. The buffer is deliberately tiny and
//! synchronous; the shell (or a dedicated flush task) decides when to call
//! [`SubtitleWriteBuffer::should_flush`] / [`SubtitleWriteBuffer::flush`].

use subtitle_protocol::{ApiError, Subtitle};

use crate::Storage;

/// Default number of pending revisions that triggers a flush.
pub const DEFAULT_FLUSH_BATCH_SIZE: usize = 50;
/// Default interval (ms) that triggers a flush.
pub const DEFAULT_FLUSH_INTERVAL_MS: u64 = 200;

/// Buffered `(session_id, subtitle, created_at)` upserts waiting to be flushed.
#[derive(Debug)]
pub struct SubtitleWriteBuffer {
    pending: Vec<(i64, Subtitle, i64)>,
    capacity: usize,
    oldest_pending_ms: Option<i64>,
}

impl Default for SubtitleWriteBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_FLUSH_BATCH_SIZE)
    }
}

impl SubtitleWriteBuffer {
    /// Buffer that reports full after `capacity` items (`>= 1`).
    pub fn new(capacity: usize) -> Self {
        Self {
            pending: Vec::new(),
            capacity: capacity.max(1),
            oldest_pending_ms: None,
        }
    }

    /// Buffer with the default capacity of 50 (200 ms interval is up to the caller).
    pub fn with_defaults() -> Self {
        Self::new(DEFAULT_FLUSH_BATCH_SIZE)
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.pending.len() >= self.capacity
    }

    /// Queue a subtitle revision. Returns `true` when the buffer is full and
    /// should be flushed now.
    pub fn push(&mut self, session_id: i64, sub: Subtitle, created_at: i64) -> bool {
        if self.pending.is_empty() {
            self.oldest_pending_ms = Some(created_at);
        }
        self.pending.push((session_id, sub, created_at));
        self.is_full()
    }

    /// Whether the caller should flush at `now_ms`: buffer full, or the oldest
    /// pending item has waited at least `interval_ms`.
    pub fn should_flush(&self, now_ms: i64, interval_ms: u64) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        if self.is_full() {
            return true;
        }
        match self.oldest_pending_ms {
            Some(oldest) => now_ms.saturating_sub(oldest) >= interval_ms as i64,
            None => false,
        }
    }

    /// Flush all pending items in one SQLite transaction. On error the pending
    /// items are kept so the caller can retry.
    pub fn flush(&mut self, storage: &Storage) -> Result<usize, ApiError> {
        if self.pending.is_empty() {
            return Ok(0);
        }
        let items = std::mem::take(&mut self.pending);
        match storage.upsert_subtitles_batch(&items) {
            Ok(n) => {
                self.oldest_pending_ms = None;
                Ok(n)
            }
            Err(err) => {
                self.pending = items;
                Err(err)
            }
        }
    }

    /// Inspect the pending items (oldest -> newest).
    pub fn pending(&self) -> &[(i64, Subtitle, i64)] {
        &self.pending
    }

    /// Drop everything pending without writing.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.oldest_pending_ms = None;
    }
}
