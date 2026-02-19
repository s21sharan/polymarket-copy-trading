//! Leader quality analysis — detects high-frequency (bot-like) trading patterns.
//!
//! Pure logic: takes only timestamps so it is fully unit-testable without a database.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

/// Thresholds for high-frequency trading detection.
const MAX_TRADES_PER_HOUR: usize = 20;
const MAX_TRADES_PER_24H: usize = 100;
const MIN_MEDIAN_INTERVAL_SECS: i64 = 120;
const MIN_BURST_WINDOWS: usize = 2;
const BURST_WINDOW_THRESHOLD: usize = 5; // trades in 1 minute = burst
const MIN_DATAPOINTS: usize = 10;

/// Result of analysing a leader's trading timestamps.
#[derive(Debug, Clone, Serialize)]
pub struct LeaderQualityReport {
    /// Whether we have enough data to make a determination.
    pub has_sufficient_data: bool,
    /// Overall verdict: true if any threshold is exceeded.
    pub high_frequency: bool,
    /// Max trades observed in any rolling 1-hour window.
    pub max_trades_per_hour: usize,
    /// Trades in the most recent 24-hour window.
    pub trades_in_24h: usize,
    /// Median interval between consecutive trades (seconds). None if < 2 trades.
    pub median_interval_secs: Option<f64>,
    /// Number of 1-minute windows containing ≥ BURST_WINDOW_THRESHOLD trades.
    pub burst_window_count: usize,
    /// Total data points analysed.
    pub data_points: usize,
    /// Which specific thresholds were exceeded (human-readable).
    pub exceeded_thresholds: Vec<String>,
}

/// Analyse a leader's trading timestamps and produce a quality report.
///
/// `timestamps` should be sorted descending (most recent first), which is the
/// natural order returned by the DB query. The function handles either order.
pub fn compute_leader_quality(timestamps: &[DateTime<Utc>]) -> LeaderQualityReport {
    let data_points = timestamps.len();

    if data_points < MIN_DATAPOINTS {
        return LeaderQualityReport {
            has_sufficient_data: false,
            high_frequency: false,
            max_trades_per_hour: 0,
            trades_in_24h: 0,
            median_interval_secs: None,
            burst_window_count: 0,
            data_points,
            exceeded_thresholds: vec![],
        };
    }

    // Sort ascending (oldest first) for interval calculations.
    let mut sorted: Vec<DateTime<Utc>> = timestamps.to_vec();
    sorted.sort();

    // --- Intervals between consecutive trades ---
    let mut intervals: Vec<f64> = Vec::with_capacity(sorted.len() - 1);
    for pair in sorted.windows(2) {
        let diff = (pair[1] - pair[0]).num_milliseconds() as f64 / 1000.0;
        intervals.push(diff);
    }
    let median_interval_secs = if intervals.is_empty() {
        None
    } else {
        let mut sorted_intervals = intervals.clone();
        sorted_intervals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mid = sorted_intervals.len() / 2;
        if sorted_intervals.len() % 2 == 0 {
            Some((sorted_intervals[mid - 1] + sorted_intervals[mid]) / 2.0)
        } else {
            Some(sorted_intervals[mid])
        }
    };

    // --- Max trades in any rolling 1-hour window ---
    let max_trades_per_hour = rolling_window_max(&sorted, Duration::hours(1));

    // --- Trades in last 24 hours ---
    let now = sorted.last().copied().unwrap_or_else(Utc::now);
    let cutoff_24h = now - Duration::hours(24);
    let trades_in_24h = sorted.iter().filter(|t| **t >= cutoff_24h).count();

    // --- Burst windows (1-minute windows with ≥ BURST_WINDOW_THRESHOLD trades) ---
    let burst_window_count = count_burst_windows(&sorted, Duration::minutes(1), BURST_WINDOW_THRESHOLD);

    // --- Determine exceeded thresholds ---
    let mut exceeded_thresholds: Vec<String> = Vec::new();

    if max_trades_per_hour > MAX_TRADES_PER_HOUR {
        exceeded_thresholds.push(format!(
            "trades_per_hour: {} (threshold: {})",
            max_trades_per_hour, MAX_TRADES_PER_HOUR
        ));
    }
    if trades_in_24h > MAX_TRADES_PER_24H {
        exceeded_thresholds.push(format!(
            "trades_in_24h: {} (threshold: {})",
            trades_in_24h, MAX_TRADES_PER_24H
        ));
    }
    if let Some(median) = median_interval_secs {
        if median < MIN_MEDIAN_INTERVAL_SECS as f64 {
            exceeded_thresholds.push(format!(
                "median_interval_secs: {:.1} (threshold: {})",
                median, MIN_MEDIAN_INTERVAL_SECS
            ));
        }
    }
    if burst_window_count >= MIN_BURST_WINDOWS {
        exceeded_thresholds.push(format!(
            "burst_windows: {} (threshold: {})",
            burst_window_count, MIN_BURST_WINDOWS
        ));
    }

    let high_frequency = !exceeded_thresholds.is_empty();

    LeaderQualityReport {
        has_sufficient_data: true,
        high_frequency,
        max_trades_per_hour,
        trades_in_24h,
        median_interval_secs,
        burst_window_count,
        data_points,
        exceeded_thresholds,
    }
}

/// Count the maximum number of events in any rolling window of `window` duration.
fn rolling_window_max(sorted_asc: &[DateTime<Utc>], window: Duration) -> usize {
    if sorted_asc.is_empty() {
        return 0;
    }
    let mut max_count = 0usize;
    let mut start = 0usize;
    for end in 0..sorted_asc.len() {
        while sorted_asc[end] - sorted_asc[start] > window {
            start += 1;
        }
        let count = end - start + 1;
        if count > max_count {
            max_count = count;
        }
    }
    max_count
}

/// Count non-overlapping 1-minute windows that contain ≥ `threshold` events.
fn count_burst_windows(sorted_asc: &[DateTime<Utc>], window: Duration, threshold: usize) -> usize {
    if sorted_asc.is_empty() {
        return 0;
    }
    let mut bursts = 0usize;
    let mut i = 0;
    while i < sorted_asc.len() {
        let window_end = sorted_asc[i] + window;
        let mut j = i;
        while j < sorted_asc.len() && sorted_asc[j] <= window_end {
            j += 1;
        }
        let count = j - i;
        if count >= threshold {
            bursts += 1;
            // Skip past this burst window to avoid double-counting.
            i = j;
        } else {
            i += 1;
        }
    }
    bursts
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// Helper: create N timestamps starting at `base`, each `interval` apart.
    fn make_timestamps(base: DateTime<Utc>, count: usize, interval: Duration) -> Vec<DateTime<Utc>> {
        (0..count).map(|i| base + interval * i as i32).collect()
    }

    // ── Insufficient data ───────────────────────────────────────────────

    #[test]
    fn test_empty_timestamps() {
        let report = compute_leader_quality(&[]);
        assert!(!report.has_sufficient_data);
        assert!(!report.high_frequency);
        assert_eq!(report.data_points, 0);
    }

    #[test]
    fn test_fewer_than_10_timestamps() {
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 9, Duration::minutes(10));
        let report = compute_leader_quality(&ts);
        assert!(!report.has_sufficient_data);
        assert!(!report.high_frequency);
        assert_eq!(report.data_points, 9);
        assert!(report.exceeded_thresholds.is_empty());
    }

    #[test]
    fn test_exactly_10_timestamps_sufficient() {
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 10, Duration::minutes(10));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert_eq!(report.data_points, 10);
    }

    // ── Normal trader (no thresholds exceeded) ──────────────────────────

    #[test]
    fn test_normal_trader_slow_trades() {
        // 15 trades, 10 minutes apart → 2.5 hours span
        // trades/hr ≈ 6, median interval = 600s, no bursts
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 15, Duration::minutes(10));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(!report.high_frequency);
        assert!(report.max_trades_per_hour <= MAX_TRADES_PER_HOUR);
        assert_eq!(report.median_interval_secs, Some(600.0));
        assert_eq!(report.burst_window_count, 0);
        assert!(report.exceeded_thresholds.is_empty());
    }

    #[test]
    fn test_normal_trader_moderate_frequency() {
        // 20 trades, 5 minutes apart → 95 min span
        // max trades/hr: in any 60-min window → 13 trades
        // median interval = 300s
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 20, Duration::minutes(5));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(!report.high_frequency, "expected not HF: {:?}", report.exceeded_thresholds);
        assert!(report.max_trades_per_hour <= MAX_TRADES_PER_HOUR);
    }

    // ── High frequency: trades/hr threshold ─────────────────────────────

    #[test]
    fn test_hf_trades_per_hour_exceeded() {
        // 25 trades in 1 hour (every ~2.5 minutes, but let's do every 2 min to get 25 in < 50 min)
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 25, Duration::minutes(2));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.high_frequency);
        assert!(report.max_trades_per_hour > MAX_TRADES_PER_HOUR);
        assert!(report.exceeded_thresholds.iter().any(|t| t.contains("trades_per_hour")));
    }

    // ── High frequency: trades/24h threshold ────────────────────────────

    #[test]
    fn test_hf_trades_in_24h_exceeded() {
        // 110 trades, 12 minutes apart → 110*12 = 1320 min ≈ 22 hours (all within 24h)
        // max trades/hr in any window: ≈ 5 (12 min intervals → 5 per hour) — below 20
        // median interval = 720s — above 120
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 0, 0, 0).unwrap();
        let ts = make_timestamps(base, 110, Duration::minutes(12));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.high_frequency);
        assert!(report.trades_in_24h > MAX_TRADES_PER_24H);
        assert!(report.exceeded_thresholds.iter().any(|t| t.contains("trades_in_24h")));
    }

    // ── High frequency: median interval threshold ───────────────────────

    #[test]
    fn test_hf_median_interval_below_threshold() {
        // 15 trades, 60 seconds apart → median = 60s (< 120s threshold)
        // trades/hr = 15 (≤ 20), no bursts (only 1 per minute, not 5)
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 15, Duration::seconds(60));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.high_frequency);
        assert_eq!(report.median_interval_secs, Some(60.0));
        assert!(report.exceeded_thresholds.iter().any(|t| t.contains("median_interval_secs")));
    }

    // ── High frequency: burst windows threshold ─────────────────────────

    #[test]
    fn test_hf_burst_windows_exceeded() {
        // Two separate burst clusters of 6 trades in ~30 seconds each, separated by 2 hours.
        // The rest of the trades are well-spaced to keep other metrics normal.
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 10, 0, 0).unwrap();
        let mut ts: Vec<DateTime<Utc>> = Vec::new();

        // Burst 1: 6 trades at 10:00:00 through 10:00:25 (5s apart)
        for i in 0..6 {
            ts.push(base + Duration::seconds(i * 5));
        }
        // Normal trades to pad data and keep trades/hr and median reasonable
        // Add 10 more trades every 30 minutes starting from 10:30
        for i in 1..=10 {
            ts.push(base + Duration::minutes(30 * i));
        }
        // Burst 2: 6 trades at 15:00:00 through 15:00:25 (5s apart)
        let burst2_base = base + Duration::hours(5);
        for i in 0..6 {
            ts.push(burst2_base + Duration::seconds(i * 5));
        }

        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.burst_window_count >= MIN_BURST_WINDOWS);
        assert!(report.exceeded_thresholds.iter().any(|t| t.contains("burst_windows")));
    }

    // ── Edge cases ──────────────────────────────────────────────────────

    #[test]
    fn test_descending_order_input() {
        // Timestamps in descending order (as returned by DB) should produce same result.
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let mut ts_asc = make_timestamps(base, 15, Duration::minutes(10));
        let report_asc = compute_leader_quality(&ts_asc);

        ts_asc.reverse();
        let report_desc = compute_leader_quality(&ts_asc);

        assert_eq!(report_asc.high_frequency, report_desc.high_frequency);
        assert_eq!(report_asc.max_trades_per_hour, report_desc.max_trades_per_hour);
        assert_eq!(report_asc.median_interval_secs, report_desc.median_interval_secs);
        assert_eq!(report_asc.burst_window_count, report_desc.burst_window_count);
    }

    #[test]
    fn test_all_same_timestamp() {
        // Pathological: 20 trades all at the exact same moment → extreme HF.
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts: Vec<DateTime<Utc>> = vec![base; 20];
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.high_frequency);
        // median interval should be 0
        assert_eq!(report.median_interval_secs, Some(0.0));
    }

    #[test]
    fn test_exactly_at_threshold_not_exceeded() {
        // Exactly 20 trades in 1 hour → should NOT exceed (threshold is > 20).
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        // 20 trades, ~3 min apart → span ≈ 57 min, all within 1 hour
        let ts = make_timestamps(base, 20, Duration::minutes(3));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert_eq!(report.max_trades_per_hour, 20);
        // trades_per_hour == 20, threshold is > 20 → not exceeded
        assert!(!report.exceeded_thresholds.iter().any(|t| t.contains("trades_per_hour")));
    }

    #[test]
    fn test_multiple_thresholds_exceeded() {
        // Very fast trading: 30 trades, 10 seconds apart → all thresholds violated.
        let base = Utc.with_ymd_and_hms(2025, 6, 1, 12, 0, 0).unwrap();
        let ts = make_timestamps(base, 30, Duration::seconds(10));
        let report = compute_leader_quality(&ts);
        assert!(report.has_sufficient_data);
        assert!(report.high_frequency);
        // Should exceed: trades_per_hour (30 in ~5 min), median_interval (10s), burst_windows
        assert!(report.exceeded_thresholds.len() >= 2);
    }
}
