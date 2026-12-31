//! Rolling runtime metrics: latency percentiles, average LCP and prefix hit
//! rate. Lock-light: atomic counters for LCP/hit stats, an `RwLock` ring for
//! latency samples.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::RwLock;

use subtitle_protocol::MetricsSnapshot;

/// A revision counts as a "prefix hit" when at least 90% of the previous
/// translation survives as the common prefix (`lcp >= 0.9`).
pub const PREFIX_HIT_THRESHOLD: f32 = 0.9;

/// Maximum number of latency samples retained (older half is dropped).
const MAX_LATENCY_SAMPLES: usize = 4096;
/// Sentinel for "no VRAM value".
const NO_VRAM: u32 = u32::MAX;
/// Sentinel for "minimum LCP not recorded yet" (micro units, 1_000_000 = 1.0).
const LCP_MICROS_ONE: u64 = 1_000_000;
const LCP_MIN_SENTINEL: u64 = LCP_MICROS_ONE + 1;

/// Aggregated LCP (longest common prefix retention) statistics over revisions
/// that had a previous translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LcpStats {
    /// Number of revisions with a previous translation included.
    pub samples: u64,
    /// Mean `lcp_ratio` over `samples` (`0.0` when empty).
    pub avg: f32,
    /// Minimum observed ratio (`0.0` when empty).
    pub min: f32,
    /// Maximum observed ratio (`0.0` when empty).
    pub max: f32,
    /// Revisions with `lcp >= PREFIX_HIT_THRESHOLD`.
    pub prefix_hits: u64,
    /// `prefix_hits / samples` (`0.0` when empty).
    pub prefix_hit_rate: f32,
}

/// Thread-safe metrics collector shared between the pipeline and the shell.
#[derive(Debug)]
pub struct MetricsCollector {
    latencies_ms: RwLock<Vec<f32>>,
    lcp_sum_micros: AtomicU64,
    lcp_samples: AtomicU64,
    lcp_min_micros: AtomicU64,
    lcp_max_micros: AtomicU64,
    prefix_hits: AtomicU64,
    vram_mb: AtomicU32,
    backend: RwLock<Option<String>>,
}

impl Default for MetricsCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsCollector {
    pub fn new() -> Self {
        Self {
            latencies_ms: RwLock::new(Vec::new()),
            lcp_sum_micros: AtomicU64::new(0),
            lcp_samples: AtomicU64::new(0),
            lcp_min_micros: AtomicU64::new(LCP_MIN_SENTINEL),
            lcp_max_micros: AtomicU64::new(0),
            prefix_hits: AtomicU64::new(0),
            vram_mb: AtomicU32::new(NO_VRAM),
            backend: RwLock::new(None),
        }
    }

    /// Record one translation result.
    ///
    /// * `latency_ms` — translation latency for this revision (all revisions).
    /// * `lcp` — longest-common-prefix ratio vs the previous translation.
    /// * `had_previous` — whether a non-empty previous translation existed.
    ///   LCP average / prefix hit rate only count revisions where it did (a
    ///   first partial always has LCP 0 and would skew the average).
    pub fn record_translation(&self, latency_ms: f32, lcp: f32, had_previous: bool) {
        if latency_ms.is_finite() && latency_ms >= 0.0 {
            let mut lat = self.latencies_ms.write().unwrap();
            if lat.len() >= MAX_LATENCY_SAMPLES {
                lat.drain(..MAX_LATENCY_SAMPLES / 2);
            }
            lat.push(latency_ms);
        }
        if had_previous {
            let clamped = if lcp.is_finite() {
                lcp.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let micros = (clamped * LCP_MICROS_ONE as f32).round() as u64;
            self.lcp_sum_micros.fetch_add(micros, Ordering::Relaxed);
            self.lcp_samples.fetch_add(1, Ordering::Relaxed);
            self.lcp_min_micros.fetch_min(micros, Ordering::Relaxed);
            self.lcp_max_micros.fetch_max(micros, Ordering::Relaxed);
            if clamped >= PREFIX_HIT_THRESHOLD {
                self.prefix_hits.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Set the reported VRAM usage (`None` clears it).
    pub fn set_vram_mb(&self, vram_mb: Option<u32>) {
        self.vram_mb
            .store(vram_mb.unwrap_or(NO_VRAM), Ordering::Relaxed);
    }

    /// Set the reported inference backend (`"vulkan"`, `"mock"`, ...).
    pub fn set_backend(&self, backend: Option<&str>) {
        *self.backend.write().unwrap() = backend.map(str::to_string);
    }

    /// Number of latency samples recorded.
    pub fn sample_count(&self) -> usize {
        self.latencies_ms.read().unwrap().len()
    }

    /// `(p50, p90)` of the recorded latencies in milliseconds (nearest-rank;
    /// `(0.0, 0.0)` when no samples).
    pub fn latency_percentiles(&self) -> (f32, f32) {
        let mut lat = self.latencies_ms.read().unwrap().clone();
        if lat.is_empty() {
            return (0.0, 0.0);
        }
        lat.sort_by(|a, b| a.total_cmp(b));
        (percentile(&lat, 50.0), percentile(&lat, 90.0))
    }

    /// Aggregated LCP statistics over revisions that had a previous translation.
    pub fn lcp_stats(&self) -> LcpStats {
        let samples = self.lcp_samples.load(Ordering::Relaxed);
        if samples == 0 {
            return LcpStats::default();
        }
        let sum = self.lcp_sum_micros.load(Ordering::Relaxed) as f64;
        let hits = self.prefix_hits.load(Ordering::Relaxed);
        let min = self.lcp_min_micros.load(Ordering::Relaxed);
        let max = self.lcp_max_micros.load(Ordering::Relaxed);
        LcpStats {
            samples,
            avg: (sum / samples as f64 / LCP_MICROS_ONE as f64) as f32,
            min: min as f32 / LCP_MICROS_ONE as f32,
            max: max as f32 / LCP_MICROS_ONE as f32,
            prefix_hits: hits,
            prefix_hit_rate: hits as f32 / samples as f32,
        }
    }

    /// Snapshot in the IPC [`MetricsSnapshot`] shape.
    pub fn snapshot(&self) -> MetricsSnapshot {
        let (p50, p90) = self.latency_percentiles();
        let lcp = self.lcp_stats();
        let vram = self.vram_mb.load(Ordering::Relaxed);
        MetricsSnapshot {
            latency_p50_ms: p50,
            latency_p90_ms: p90,
            lcp: lcp.avg,
            prefix_hit_rate: lcp.prefix_hit_rate,
            vram_mb: if vram == NO_VRAM { None } else { Some(vram) },
            backend: self.backend.read().unwrap().clone(),
        }
    }

    /// Clear all samples and counters (keeps backend / VRAM).
    pub fn reset(&self) {
        self.latencies_ms.write().unwrap().clear();
        self.lcp_sum_micros.store(0, Ordering::Relaxed);
        self.lcp_samples.store(0, Ordering::Relaxed);
        self.lcp_min_micros
            .store(LCP_MIN_SENTINEL, Ordering::Relaxed);
        self.lcp_max_micros.store(0, Ordering::Relaxed);
        self.prefix_hits.store(0, Ordering::Relaxed);
    }
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f32).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_percentiles_nearest_rank() {
        let m = MetricsCollector::new();
        assert_eq!(m.latency_percentiles(), (0.0, 0.0));
        assert_eq!(m.snapshot().latency_p50_ms, 0.0);

        for v in [50.0, 10.0, 40.0, 20.0, 30.0] {
            m.record_translation(v, 0.0, false);
        }
        // Sorted: 10,20,30,40,50 -> p50 idx 2 = 30, p90 idx 4 = 50.
        assert_eq!(m.latency_percentiles(), (30.0, 50.0));
        assert_eq!(m.sample_count(), 5);

        let snap = m.snapshot();
        assert_eq!(snap.latency_p50_ms, 30.0);
        assert_eq!(snap.latency_p90_ms, 50.0);
    }

    #[test]
    fn p90_single_and_large_samples() {
        let m = MetricsCollector::new();
        m.record_translation(12.0, 0.0, false);
        assert_eq!(m.latency_percentiles(), (12.0, 12.0));
        m.reset();
        for i in 1..=100 {
            m.record_translation(i as f32, 0.0, false);
        }
        let (p50, p90) = m.latency_percentiles();
        assert_eq!(p50, 50.0);
        assert_eq!(p90, 90.0);
    }

    #[test]
    fn lcp_and_prefix_hit_stats_only_count_revisions() {
        let m = MetricsCollector::new();
        // First partial (no previous) is excluded from LCP stats.
        m.record_translation(20.0, 0.0, false);
        assert_eq!(m.lcp_stats(), LcpStats::default());

        m.record_translation(30.0, 1.0, true);
        m.record_translation(40.0, 0.8, true);
        m.record_translation(50.0, 0.95, true);
        let stats = m.lcp_stats();
        assert_eq!(stats.samples, 3);
        assert!(
            (stats.avg - (1.0 + 0.8 + 0.95) / 3.0).abs() < 1e-4,
            "{stats:?}"
        );
        assert_eq!(stats.min, 0.8);
        assert_eq!(stats.max, 1.0);
        assert_eq!(stats.prefix_hits, 2, "1.0 and 0.95 are >= 0.9");
        assert!((stats.prefix_hit_rate - 2.0 / 3.0).abs() < 1e-4);

        let snap = m.snapshot();
        assert!((snap.lcp - stats.avg).abs() < 1e-6);
        assert!((snap.prefix_hit_rate - stats.prefix_hit_rate).abs() < 1e-6);
        assert_eq!(snap.vram_mb, None);
        assert_eq!(snap.backend, None);
    }

    #[test]
    fn prefix_threshold_is_inclusive() {
        let m = MetricsCollector::new();
        m.record_translation(1.0, PREFIX_HIT_THRESHOLD, true);
        m.record_translation(1.0, 0.899, true);
        let s = m.lcp_stats();
        assert_eq!(s.prefix_hits, 1);
        assert!((s.prefix_hit_rate - 0.5).abs() < 1e-6);
    }

    #[test]
    fn lcp_values_are_clamped_and_sanitized() {
        let m = MetricsCollector::new();
        m.record_translation(1.0, 5.0, true);
        m.record_translation(1.0, -1.0, true);
        m.record_translation(1.0, f32::NAN, true);
        let s = m.lcp_stats();
        assert_eq!(s.samples, 3);
        assert!(s.max <= 1.0 && s.min >= 0.0);
        assert_eq!(s.prefix_hits, 1);
    }

    #[test]
    fn backend_and_vram_roundtrip() {
        let m = MetricsCollector::new();
        m.set_backend(Some("vulkan"));
        m.set_vram_mb(Some(1240));
        let snap = m.snapshot();
        assert_eq!(snap.backend.as_deref(), Some("vulkan"));
        assert_eq!(snap.vram_mb, Some(1240));
        m.set_backend(None);
        m.set_vram_mb(None);
        let snap = m.snapshot();
        assert_eq!(snap.backend, None);
        assert_eq!(snap.vram_mb, None);
    }

    #[test]
    fn reset_clears_samples() {
        let m = MetricsCollector::new();
        m.record_translation(10.0, 1.0, true);
        m.reset();
        assert_eq!(m.sample_count(), 0);
        assert_eq!(m.latency_percentiles(), (0.0, 0.0));
        assert_eq!(m.lcp_stats(), LcpStats::default());
    }
}
