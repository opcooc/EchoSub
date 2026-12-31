//! UI-independent orchestration for EchoSub.
//!
//! - [`RevisionChain`] — per-speaker revision state machine (partial -> partial
//!   merging, partial -> final close-out, LCP stats, capped source history).
//! - [`Pipeline`] — ASR -> [`RevisionChain`] -> translator, built from real
//!   engines via [`Pipeline::with_engines`] (test-only mock engines live under
//!   `test-support`).
//! - [`CoreRuntime`] — async facade for the Tauri shell: start/stop/pause/resume,
//!   language switching, metrics, broadcast [`EventBus`] of [`AppEvent`]s,
//!   cancellation via `tokio_util::sync::CancellationToken`, 150–250 ms
//!   subtitle debounce.
//! - [`MetricsCollector`] / [`LcpStats`] — p50/p90 latency, average LCP and
//!   prefix hit rate.
//!
//! No Tauri or platform dependencies live here.

pub mod debounce;
pub mod events;
pub mod metrics;
pub mod pipeline;
pub mod revision;
pub mod runtime;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use debounce::SubtitleDebouncer;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{
    default_demo_lines, DemoDriver, DemoLine, MockRuntime, DEMO_SAMPLE_RATE, DEMO_TICK_MS,
};
pub use events::{AppEvent, EventBus, DEFAULT_BUS_CAPACITY};
pub use metrics::{LcpStats, MetricsCollector, PREFIX_HIT_THRESHOLD};
pub use pipeline::{detect_language, Pipeline};
#[cfg(any(test, feature = "test-support"))]
pub use pipeline::{DEFAULT_MINE_SCRIPT, DEFAULT_THEIR_SCRIPT};
pub use revision::{RevisionChain, DEFAULT_HISTORY_CAP};
pub use runtime::{
    CoreRuntime, EngineRuntimeConfig, DEFAULT_DEBOUNCE_MS, MAX_DEBOUNCE_MS, MIN_DEBOUNCE_MS,
};
#[cfg(any(test, feature = "test-support"))]
pub use runtime::MOCK_MODEL_ID;
