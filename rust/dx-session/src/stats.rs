//! Stream statistics tracker.
//!
//! Port of the statistics part of `Session._tick` plus `_stat_key`,
//! `_stat_moved` and `_stat_line` from `host/session.py`.
//!
//! One line answers where the frames went: how fast the capture produces,
//! how many megabits leave the socket, and (when the phone reports it) how
//! many frames it receives and shows. The line is printed only when a number
//! moves into a different bucket and at most once per `stats_every`.

use std::time::Duration;

use dx_protocol::uplink::UplinkState;

use crate::capture::CaptureStats;
use crate::server::ServerStats;
use crate::{STATS_EVERY, STATS_LATE, STATS_QUIET};

/// Minimum spacing between two samples (old hard-coded `dt < 0.75`).
pub const SAMPLE_THROTTLE: Duration = Duration::from_millis(750);
/// Client-reported statistics older than this are treated as absent (old `age >= 6.0`).
pub const CLIENT_STATS_STALE: Duration = Duration::from_millis(6000);

const NO_REPORT_LABEL: &str = "手机没回报";
const REPORT_LABEL: &str = "手机有回报";

/// One emitted statistics line.
#[derive(Debug, Clone, PartialEq)]
pub struct StatSample {
    /// Formatted log line.
    pub line: String,
    /// Capture frame rate in frames per second.
    pub fps: f64,
    /// Capture payload bitrate in megabits per second.
    pub mbps: f64,
    /// Fingerprint label: `手机没回报` or `手机有回报`.
    pub key: String,
}

#[derive(Debug, Clone)]
enum StatKey {
    NoReport {
        fps: f64,
    },
    Report {
        recv_fps: f64,
        shown_fps: f64,
        latency_ms: f64,
    },
}

impl StatKey {
    fn label(&self) -> &'static str {
        match self {
            Self::NoReport { .. } => NO_REPORT_LABEL,
            Self::Report { .. } => REPORT_LABEL,
        }
    }
}

/// Statistics sampler and line emitter for one session.
#[derive(Debug, Clone)]
pub struct StatsTracker {
    every: Duration,
    quiet: Duration,
    late: Duration,
    start_ms: u64,
    last_sample_ms: Option<u64>,
    last_frames: u64,
    last_bytes: u64,
    fps: f64,
    mbps: f64,
    seen: Option<StatKey>,
    last_stat_log_ms: Option<u64>,
    last_line: Option<String>,
}

impl StatsTracker {
    /// Create a tracker with the legacy timings (`STATS_EVERY` 10 s,
    /// `STATS_QUIET` 12 s, `STATS_LATE` 20 s) anchored at `start_ms`.
    #[must_use]
    pub fn new(start_ms: u64) -> Self {
        Self::with_timings(start_ms, STATS_EVERY, STATS_QUIET, STATS_LATE)
    }

    /// Create a tracker with custom timings (used by session tests).
    #[must_use]
    pub fn with_timings(start_ms: u64, every: Duration, quiet: Duration, late: Duration) -> Self {
        Self {
            every,
            quiet,
            late,
            start_ms,
            last_sample_ms: Some(start_ms),
            last_frames: 0,
            last_bytes: 0,
            fps: 0.0,
            mbps: 0.0,
            seen: None,
            last_stat_log_ms: None,
            last_line: None,
        }
    }

    /// Reset all state for a fresh session anchored at `start_ms`.
    ///
    /// Clears the frame fingerprint and the last log time so the first line of
    /// the new session is always emitted; `fps`/`mbps` restart at zero.
    pub fn reset(&mut self, start_ms: u64) {
        self.start_ms = start_ms;
        self.last_sample_ms = Some(start_ms);
        self.last_frames = 0;
        self.last_bytes = 0;
        self.fps = 0.0;
        self.mbps = 0.0;
        self.seen = None;
        self.last_stat_log_ms = None;
        self.last_line = None;
    }

    /// Sample at `now_ms` and possibly emit a statistics line.
    ///
    /// The call is throttled to one update per [`SAMPLE_THROTTLE`]; within the
    /// throttle it does nothing and returns `None`. Otherwise capture
    /// `frames`/`bytes` are differenced against the previous sample to refresh
    /// [`StatsTracker::fps`] and [`StatsTracker::mbps`] (negative deltas, from a
    /// capture restart, clamp to zero).
    ///
    /// A line is returned only when all of the following hold: `now_ms -
    /// start_ms >= quiet`; a fingerprint exists (see below); the fingerprint
    /// moved enough compared with the last emitted line; and at least `every`
    /// elapsed since the last emitted line. Client statistics are considered
    /// when `client_stats` carries `stats` received less than
    /// [`CLIENT_STATS_STALE`] ago: when the phone reports a `shown_fps` below
    /// `0.6 * stream_fps` before `late` elapsed since start the sample is
    /// suppressed (the stream is still ramping).
    ///
    /// `server_stats` is accepted for symmetry with the session loop; the line
    /// only reports capture numbers and phone-side numbers (matching the legacy
    /// `_stat_line`).
    pub fn sample(
        &mut self,
        now_ms: u64,
        capture: Option<CaptureStats>,
        server_stats: &ServerStats,
        client_stats: Option<&UplinkState>,
        stream_fps: u32,
    ) -> Option<StatSample> {
        let _ = server_stats;
        self.advance(now_ms, capture)?;
        let since_ms = now_ms.saturating_sub(self.start_ms);
        if since_ms < duration_ms(self.quiet) {
            return None;
        }
        let reported = fresh_client_stats(now_ms, client_stats);
        let key = match reported {
            None => StatKey::NoReport { fps: self.fps },
            Some(stats) => {
                let fps_ref = if stream_fps == 0 {
                    1.0
                } else {
                    f64::from(stream_fps)
                };
                if (stats.shown_fps as f64) < 0.6 * fps_ref && since_ms < duration_ms(self.late) {
                    return None;
                }
                StatKey::Report {
                    recv_fps: stats.recv_fps as f64,
                    shown_fps: stats.shown_fps as f64,
                    latency_ms: stats.latency_ms as f64,
                }
            }
        };
        if let Some(last) = self.last_stat_log_ms {
            if now_ms.saturating_sub(last) < duration_ms(self.every) {
                return None;
            }
        }
        if !key_moved(self.seen.as_ref(), &key) {
            return None;
        }
        let line = self.format_line(reported);
        self.seen = Some(key.clone());
        self.last_stat_log_ms = Some(now_ms);
        self.last_line = Some(line.clone());
        Some(StatSample {
            line,
            fps: self.fps,
            mbps: self.mbps,
            key: key.label().to_string(),
        })
    }

    /// Update only the capture counters and rates, without evaluating a line.
    ///
    /// Matches the legacy `_tick`, which refreshes `fps`/`mbps` even while no
    /// phone is connected but only prints a stats line while one is.
    pub fn record(&mut self, now_ms: u64, capture: Option<CaptureStats>) {
        let _ = self.advance(now_ms, capture);
    }

    /// Last emitted statistics line, if any.
    #[must_use]
    pub fn last_line(&self) -> Option<&str> {
        self.last_line.as_deref()
    }

    /// Last sampled capture frame rate.
    #[must_use]
    pub fn fps(&self) -> f64 {
        self.fps
    }

    /// Last sampled capture bitrate in megabits per second.
    #[must_use]
    pub fn mbps(&self) -> f64 {
        self.mbps
    }

    /// Apply the 0.75 s throttle and refresh capture rates.
    ///
    /// Returns `Some(dt_seconds)` when the throttle allowed a sample.
    fn advance(&mut self, now_ms: u64, capture: Option<CaptureStats>) -> Option<f64> {
        let last = self.last_sample_ms?;
        let dt_ms = now_ms.saturating_sub(last);
        if dt_ms < duration_ms(SAMPLE_THROTTLE) {
            return None;
        }
        self.last_sample_ms = Some(now_ms);
        let dt = dt_ms as f64 / 1000.0;
        if let Some(cap) = capture {
            let df = i128::from(cap.frames) - i128::from(self.last_frames);
            let db = i128::from(cap.bytes) - i128::from(self.last_bytes);
            let df = df.max(0) as f64;
            let db = db.max(0) as f64;
            self.fps = df / dt;
            self.mbps = db * 8.0 / dt / 1e6;
            self.last_frames = cap.frames;
            self.last_bytes = cap.bytes;
        }
        Some(dt)
    }

    fn format_line(&self, reported: Option<dx_protocol::uplink::UplinkStats>) -> String {
        let mut line = format!("采集 {:.0} fps · 发送 {:.1} Mbps", self.fps, self.mbps);
        if let Some(stats) = reported {
            line.push_str(&format!(
                " · 手机 收 {} fps / 显示 {} fps · {} ms",
                stats.recv_fps, stats.shown_fps, stats.latency_ms
            ));
        } else {
            line.push_str(" · 手机暂无回报（1.8.4 之前的 App 不会回话）");
        }
        line
    }
}

fn fresh_client_stats(
    now_ms: u64,
    client_stats: Option<&UplinkState>,
) -> Option<dx_protocol::uplink::UplinkStats> {
    let state = client_stats?;
    let stats = state.stats?;
    let at = state.stats_at_ms?;
    if now_ms.saturating_sub(at) < duration_ms(CLIENT_STATS_STALE) {
        Some(stats)
    } else {
        None
    }
}

fn key_moved(old: Option<&StatKey>, new: &StatKey) -> bool {
    let Some(old) = old else {
        return true;
    };
    if old.label() != new.label() {
        return true;
    }
    match (old, new) {
        (StatKey::NoReport { fps: a }, StatKey::NoReport { fps: b }) => moved_by(*a, *b),
        (
            StatKey::Report {
                recv_fps: r1,
                shown_fps: s1,
                latency_ms: l1,
            },
            StatKey::Report {
                recv_fps: r2,
                shown_fps: s2,
                latency_ms: l2,
            },
        ) => moved_by(*r1, *r2) || moved_by(*s1, *s2) || (*l2 - *l1).abs() > 50.0,
        _ => true,
    }
}

fn moved_by(old: f64, new: f64) -> bool {
    let span = (0.25 * old.abs()).max(15.0);
    (new - old).abs() > span
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_protocol::uplink::UplinkStats;

    fn cap(frames: u64, bytes: u64) -> CaptureStats {
        CaptureStats {
            frames,
            bytes,
            dropped: 0,
        }
    }

    fn uplink(stats: UplinkStats, at_ms: u64) -> UplinkState {
        UplinkState {
            stats: Some(stats),
            stats_at_ms: Some(at_ms),
            ..UplinkState::new()
        }
    }

    fn fast_tracker(start_ms: u64, quiet_ms: u64, late_ms: u64) -> StatsTracker {
        StatsTracker::with_timings(
            start_ms,
            Duration::from_millis(100),
            Duration::from_millis(quiet_ms),
            Duration::from_millis(late_ms),
        )
    }

    const SRV: ServerStats = ServerStats {
        sent: 0,
        dropped: 0,
        bytes: 0,
        clients: 0,
        slow: 0,
        send_ms: 0.0,
    };

    #[test]
    fn default_constants_match_legacy() {
        assert_eq!(STATS_EVERY, Duration::from_secs(10));
        assert_eq!(STATS_QUIET, Duration::from_secs(12));
        assert_eq!(STATS_LATE, Duration::from_secs(20));
        assert_eq!(SAMPLE_THROTTLE, Duration::from_millis(750));
        assert_eq!(CLIENT_STATS_STALE, Duration::from_millis(6000));
    }

    #[test]
    fn no_line_before_quiet_window() {
        let mut t = StatsTracker::new(0);
        let mut now = 0u64;
        while now + 800 < 12_000 {
            now += 800;
            let out = t.sample(now, Some(cap(now / 16, now * 10)), &SRV, None, 60);
            assert!(out.is_none(), "unexpected line at {now}ms: {out:?}");
        }
        assert!(t.last_line().is_none());
        assert!(t.fps() > 0.0);
        let out = t
            .sample(12_800, Some(cap(12_800 / 16, 12_800 * 10)), &SRV, None, 60)
            .expect("first line after quiet window");
        assert_eq!(out.key, "手机没回报");
        assert!(out
            .line
            .contains("手机暂无回报（1.8.4 之前的 App 不会回话）"));
        assert_eq!(t.last_line(), Some(out.line.as_str()));
    }

    #[test]
    fn formats_capture_rates_without_report() {
        let mut t = fast_tracker(0, 0, 0);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("line");
        assert_eq!(out.fps, 60.0);
        assert!((out.mbps - 4.8).abs() < 1e-9, "{}", out.mbps);
        assert_eq!(
            out.line,
            "采集 60 fps · 发送 4.8 Mbps · 手机暂无回报（1.8.4 之前的 App 不会回话）"
        );
        assert_eq!(out.key, "手机没回报");
        assert_eq!(t.fps(), 60.0);
        assert!((t.mbps() - 4.8).abs() < 1e-9);
    }

    #[test]
    fn formats_phone_report_line() {
        let mut t = fast_tracker(0, 0, 0);
        let stats = UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 4000,
            latency_ms: 12,
        };
        let state = uplink(stats, 700);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, Some(&state), 60)
            .expect("line");
        assert_eq!(out.key, "手机有回报");
        assert_eq!(
            out.line,
            "采集 60 fps · 发送 4.8 Mbps · 手机 收 60 fps / 显示 60 fps · 12 ms"
        );
    }

    #[test]
    fn stale_or_missing_report_falls_back_to_no_report() {
        let stats = UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 4000,
            latency_ms: 12,
        };
        let mut t = fast_tracker(0, 0, 0);
        // age = 6750 - 750 = 6000ms -> stale.
        let stale = uplink(stats, 750);
        let out = t
            .sample(6_750, Some(cap(405, 4_050_000)), &SRV, Some(&stale), 60)
            .expect("line");
        assert_eq!(out.key, "手机没回报");
        assert!(!out.line.contains("手机 收"));

        let mut t = fast_tracker(0, 0, 0);
        let mut state = UplinkState::new();
        state.stats = Some(stats);
        state.stats_at_ms = None;
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, Some(&state), 60)
            .expect("line");
        assert_eq!(out.key, "手机没回报");
    }

    #[test]
    fn report_is_fresh_up_to_six_seconds() {
        let stats = UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 4000,
            latency_ms: 12,
        };
        let mut t = fast_tracker(0, 0, 0);
        // age = 6750 - 751 = 5999ms -> still fresh.
        let state = uplink(stats, 751);
        let out = t
            .sample(6_750, Some(cap(405, 4_050_000)), &SRV, Some(&state), 60)
            .expect("line");
        assert_eq!(out.key, "手机有回报");
    }

    #[test]
    fn low_shown_fps_is_suppressed_before_late_deadline() {
        let low = UplinkStats {
            recv_fps: 60,
            shown_fps: 10,
            kbps: 4000,
            latency_ms: 12,
        };
        let mut t = fast_tracker(0, 0, 20_000);
        for now in [750u64, 1_500, 5_000, 19_999] {
            let at = now.saturating_sub(50);
            let fresh = uplink(low, at);
            let out = t.sample(now, Some(cap(now / 16, now * 600)), &SRV, Some(&fresh), 60);
            assert!(out.is_none(), "suppressed at {now}ms: {out:?}");
        }
        let fresh = uplink(low, 20_700);
        let out = t
            .sample(20_750, Some(cap(1_200, 12_000_000)), &SRV, Some(&fresh), 60)
            .expect("line after late deadline");
        assert_eq!(out.key, "手机有回报");
        assert!(out.line.contains("显示 10 fps"));
    }

    #[test]
    fn equal_shown_fps_to_threshold_is_not_suppressed() {
        let edge = UplinkStats {
            recv_fps: 60,
            shown_fps: 36,
            kbps: 4000,
            latency_ms: 12,
        };
        let mut t = fast_tracker(0, 0, 20_000);
        let state = uplink(edge, 700);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, Some(&state), 60)
            .expect("0.6 * 60 == 36 is not below the line");
        assert_eq!(out.key, "手机有回报");
    }

    #[test]
    fn stream_fps_zero_uses_one_as_reference() {
        let stats = UplinkStats {
            recv_fps: 1,
            shown_fps: 1,
            kbps: 10,
            latency_ms: 5,
        };
        let mut t = fast_tracker(0, 0, 20_000);
        let state = uplink(stats, 700);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, Some(&state), 0)
            .expect("1 >= 0.6 * 1");
        assert_eq!(out.key, "手机有回报");
    }

    #[test]
    fn key_not_moved_emits_nothing() {
        let mut t = fast_tracker(0, 0, 0);
        let first = t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        assert!((first.fps - 60.0).abs() < 1e-9);
        // 70 fps: |70 - 60| = 10 <= max(15, 15) -> not moved.
        let second = t.sample(1_500, Some(cap(45 + 52, 900_000)), &SRV, None, 60);
        assert!(second.is_none(), "{second:?}");
        assert!((t.fps() - 69.33).abs() < 0.5, "{}", t.fps());
        // 68 frames in 0.75s = 90.67 fps: |90.67 - 60| = 30.67 > 15 -> new line.
        let third = t
            .sample(2_250, Some(cap(45 + 52 + 68, 1_500_000)), &SRV, None, 60)
            .expect("moved");
        assert!((third.fps - 68.0 / 0.75).abs() < 0.01, "{}", third.fps);
    }

    #[test]
    fn state_change_emits_immediately() {
        let mut t = fast_tracker(0, 0, 0);
        t.sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("no report");
        let stats = UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 4000,
            latency_ms: 12,
        };
        let state = uplink(stats, 1_400);
        let out = t
            .sample(1_500, Some(cap(90, 900_000)), &SRV, Some(&state), 60)
            .expect("label change");
        assert_eq!(out.key, "手机有回报");
    }

    #[test]
    fn latency_needs_more_than_50ms_delta() {
        let base = UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 4000,
            latency_ms: 12,
        };
        let mut t = fast_tracker(0, 0, 0);
        let s0 = uplink(base, 700);
        t.sample(750, Some(cap(45, 450_000)), &SRV, Some(&s0), 60)
            .expect("first");
        let s1 = uplink(
            UplinkStats {
                latency_ms: 62,
                ..base
            },
            1_400,
        );
        let out = t.sample(1_500, Some(cap(90, 900_000)), &SRV, Some(&s1), 60);
        assert!(out.is_none(), "exactly 50ms is not enough: {out:?}");
        let s2 = uplink(
            UplinkStats {
                latency_ms: 63,
                ..base
            },
            2_150,
        );
        let out = t
            .sample(2_250, Some(cap(135, 1_350_000)), &SRV, Some(&s2), 60)
            .expect("51ms moves");
        assert!(out.line.contains("63 ms"));
    }

    #[test]
    fn respects_emit_interval() {
        let mut t =
            StatsTracker::with_timings(0, Duration::from_secs(10), Duration::ZERO, Duration::ZERO);
        t.sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        // Big jump after 5s but before STATS_EVERY: suppressed.
        let out = t.sample(5_750, Some(cap(45 + 600, 6_000_000)), &SRV, None, 60);
        assert!(out.is_none(), "{out:?}");
        // After another 5s (10s since last line) with a changed rate: emitted.
        let out = t
            .sample(
                10_750,
                Some(cap(45 + 600 + 1_000, 10_000_000)),
                &SRV,
                None,
                60,
            )
            .expect("after interval");
        assert!(out.fps > 0.0);
    }

    #[test]
    fn sampling_is_throttled_to_750ms() {
        let mut t = fast_tracker(0, 0, 0);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        assert!((out.fps - 60.0).abs() < 1e-9);
        // Within the throttle window nothing changes and nothing is emitted.
        for now in [800u64, 1_000, 1_499] {
            let out = t.sample(now, Some(cap(200, 2_000_000)), &SRV, None, 60);
            assert!(out.is_none(), "throttled at {now}ms");
            assert!((t.fps() - 60.0).abs() < 1e-9);
        }
        // At 1500ms the throttle opens and the new counters are used.
        let out = t
            .sample(1_500, Some(cap(45 + 90, 450_000 + 900_000)), &SRV, None, 60)
            .expect("after throttle");
        assert!((out.fps - 120.0).abs() < 1e-9, "{}", out.fps);
    }

    #[test]
    fn negative_delta_clamps_to_zero() {
        let mut t = fast_tracker(0, 0, 0);
        let first = t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        assert!((first.fps - 60.0).abs() < 1e-9);
        // Capture restarted: counters went back to zero.
        let out = t
            .sample(1_500, Some(cap(10, 1_000)), &SRV, None, 60)
            .expect("zeroed line");
        assert_eq!(out.fps, 0.0);
        assert_eq!(out.mbps, 0.0);
        assert_eq!(
            out.line,
            "采集 0 fps · 发送 0.0 Mbps · 手机暂无回报（1.8.4 之前的 App 不会回话）"
        );
        // The next sample continues from the new counters.
        let out = t
            .sample(2_250, Some(cap(10 + 45, 1_000 + 450_000)), &SRV, None, 60)
            .expect("after restart");
        assert!((out.fps - 60.0).abs() < 1e-9, "{}", out.fps);
        assert!((out.mbps - 4.8).abs() < 1e-9, "{}", out.mbps);
    }

    #[test]
    fn missing_capture_keeps_rates() {
        let mut t = fast_tracker(0, 0, 0);
        t.sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        t.record(1_500, None);
        assert!((t.fps() - 60.0).abs() < 1e-9);
        // Same key and no capture change -> no line.
        assert!(t.sample(2_250, None, &SRV, None, 60).is_none());
    }

    #[test]
    fn record_updates_rates_without_line() {
        let mut t = fast_tracker(0, 0, 0);
        t.record(750, Some(cap(45, 450_000)));
        assert!((t.fps() - 60.0).abs() < 1e-9);
        assert!(t.last_line().is_none());
        // Same tick is throttled for a following sample, so nothing emits.
        assert!(t
            .sample(1_000, Some(cap(60, 600_000)), &SRV, None, 60)
            .is_none());
        let out = t.sample(1_500, Some(cap(90, 900_000)), &SRV, None, 60);
        assert!(out.is_some());
    }

    #[test]
    fn reset_clears_state_and_allows_first_line_again() {
        let mut t = fast_tracker(0, 0, 0);
        let out = t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first");
        assert!(t.last_line().is_some());
        let _ = out;
        t.reset(10_000);
        assert!(t.last_line().is_none());
        assert_eq!(t.fps(), 0.0);
        assert_eq!(t.mbps(), 0.0);
        // Throttle is anchored at the new start time.
        assert!(t
            .sample(10_500, Some(cap(30, 300_000)), &SRV, None, 60)
            .is_none());
        let out = t
            .sample(10_750, Some(cap(45, 450_000)), &SRV, None, 60)
            .expect("first line of the new session");
        assert!((out.fps - 60.0).abs() < 1e-9);
    }

    #[test]
    fn quiet_window_blocks_line_but_still_updates_rates() {
        let mut t = fast_tracker(0, 5_000, 0);
        assert!(t
            .sample(750, Some(cap(45, 450_000)), &SRV, None, 60)
            .is_none());
        assert!((t.fps() - 60.0).abs() < 1e-9);
        let out = t
            .sample(5_000, Some(cap(45 + 255, 2_550_000)), &SRV, None, 60)
            .expect("line at quiet boundary");
        assert!((out.fps - 60.0).abs() < 1e-9, "{}", out.fps);
    }
}
