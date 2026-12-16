//! Capture watchdog.
//!
//! Mirrors `Session._watch_capture` from the legacy host: a dead or stalled
//! capture is restarted at most once every `recover_wait`; repeated failures
//! are logged quietly (every sixth attempt is loud again) so that a machine
//! with an unplugged display does not fill the log.

use std::time::Duration;

use crate::capture::CaptureSource;

/// Hint appended to the capture-lost log when DXGI reports `ACCESS_LOST`.
pub const ACCESS_LOST_HINT: &str =
    "（DXGI 报 887a0026 ACCESS_LOST：显示模式变了，或者刚弹过 UAC 提权窗口）";

/// Reason reported when the capture process exited.
pub const DEAD_REASON: &str = "采集进程已退出";

/// Outcome of one watchdog poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchdogDecision {
    /// Capture is healthy; the failure counter was reset.
    Healthy,
    /// Nothing to do right now: no capture, or the recover interval has not
    /// elapsed since the last restart attempt.
    Waiting,
    /// Capture is dead or stalled and should be restarted now.
    Lost {
        /// Human-readable reason (Chinese, matches the legacy log).
        reason: String,
        /// Always `true`; present so callers can log the decision directly.
        attempt: bool,
        /// When true the caller should not log this attempt.
        quiet: bool,
        /// Optional troubleshooting hint (DXGI access lost).
        hint: Option<String>,
    },
}

/// Watchdog state for one session.
#[derive(Debug, Clone)]
pub struct Watchdog {
    stall_limit: Duration,
    recover_wait: Duration,
    tries: u32,
    last_recover_ms: Option<u64>,
}

impl Watchdog {
    /// Create a watchdog with the stall limit and minimum time between
    /// restart attempts.
    #[must_use]
    pub fn new(stall_limit: Duration, recover_wait: Duration) -> Self {
        Self {
            stall_limit,
            recover_wait,
            tries: 0,
            last_recover_ms: None,
        }
    }

    /// Inspect `capture` at `now_ms` (monotonic milliseconds).
    ///
    /// * `None` → [`WatchdogDecision::Waiting`] (the failure counter is kept).
    /// * dead → reason `采集进程已退出`; stalled → `采集卡住（N 秒没有画面）`;
    /// * healthy → the failure counter resets and [`WatchdogDecision::Healthy`]
    ///   is returned;
    /// * while less than `recover_wait` elapsed since the previous attempt →
    ///   [`WatchdogDecision::Waiting`];
    /// * otherwise an attempt is recorded (`tries += 1`) and
    ///   [`WatchdogDecision::Lost`] is returned. The attempt is quiet when
    ///   `tries > 1 && tries % 6 != 0` (old `_watch_capture` formula: the first
    ///   failure and then every sixth attempt are logged).
    pub fn check(&mut self, now_ms: u64, capture: Option<&dyn CaptureSource>) -> WatchdogDecision {
        let Some(cap) = capture else {
            return WatchdogDecision::Waiting;
        };
        let reason = if cap.dead() {
            DEAD_REASON.to_string()
        } else if cap.stalled(self.stall_limit) {
            format!("采集卡住（{} 秒没有画面）", self.stall_limit.as_secs())
        } else {
            self.tries = 0;
            return WatchdogDecision::Healthy;
        };
        if !self.attempt_due(now_ms) {
            return WatchdogDecision::Waiting;
        }
        let (quiet, hint) = self.record_attempt(now_ms, cap.access_lost());
        WatchdogDecision::Lost {
            reason,
            attempt: true,
            quiet,
            hint,
        }
    }

    /// Record a restart attempt for a capture the session is still recovering.
    ///
    /// Used after a failed restart while the session stays in
    /// `RecoveringCapture`. Returns `Some(quiet)` when an attempt may be made
    /// now, or `None` while the `recover_wait` throttle is active.
    pub fn begin_attempt(&mut self, now_ms: u64) -> Option<bool> {
        if !self.attempt_due(now_ms) {
            return None;
        }
        Some(self.record_attempt(now_ms, false).0)
    }

    /// Reset the failure counter after a successful restart or a healthy poll.
    pub fn on_recovered(&mut self) {
        self.tries = 0;
    }

    /// Number of restart attempts since the last healthy poll or recovery.
    #[must_use]
    pub fn tries(&self) -> u32 {
        self.tries
    }

    /// Monotonic time of the last recorded restart attempt, if any.
    #[must_use]
    pub fn last_recover_ms(&self) -> Option<u64> {
        self.last_recover_ms
    }

    /// Configured stall limit.
    #[must_use]
    pub fn stall_limit(&self) -> Duration {
        self.stall_limit
    }

    /// Configured minimum interval between restart attempts.
    #[must_use]
    pub fn recover_wait(&self) -> Duration {
        self.recover_wait
    }

    fn attempt_due(&self, now_ms: u64) -> bool {
        match self.last_recover_ms {
            Some(last) => now_ms.saturating_sub(last) >= duration_ms(self.recover_wait),
            None => true,
        }
    }

    fn record_attempt(&mut self, now_ms: u64, access_lost: bool) -> (bool, Option<String>) {
        self.last_recover_ms = Some(now_ms);
        self.tries = self.tries.saturating_add(1);
        let n = self.tries;
        let quiet = n > 1 && n % 6 != 0;
        let hint = if access_lost {
            Some(ACCESS_LOST_HINT.to_string())
        } else {
            None
        };
        (quiet, hint)
    }
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{CaptureStarted, CaptureStats};
    use crate::AccessUnit;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct FakeCapture {
        dead: AtomicBool,
        stalled: AtomicBool,
        access_lost: bool,
        error_tail: String,
    }

    impl FakeCapture {
        fn healthy() -> Self {
            Self {
                dead: AtomicBool::new(false),
                stalled: AtomicBool::new(false),
                access_lost: false,
                error_tail: String::new(),
            }
        }

        fn dead() -> Self {
            let c = Self::healthy();
            c.dead.store(true, Ordering::SeqCst);
            c
        }

        fn stalled() -> Self {
            let c = Self::healthy();
            c.stalled.store(true, Ordering::SeqCst);
            c
        }
    }

    impl CaptureSource for FakeCapture {
        fn start(&self) -> dx_core::Result<CaptureStarted> {
            Ok(CaptureStarted {
                backend: "fake".to_string(),
                width: 16,
                height: 16,
            })
        }

        fn get_units(&self, _timeout: Duration) -> Vec<AccessUnit> {
            Vec::new()
        }

        fn request_idr(&self) -> bool {
            false
        }

        fn dead(&self) -> bool {
            self.dead.load(Ordering::SeqCst)
        }

        fn stalled(&self, _limit: Duration) -> bool {
            self.stalled.load(Ordering::SeqCst)
        }

        fn access_lost(&self) -> bool {
            self.access_lost
        }

        fn error_tail(&self) -> String {
            self.error_tail.clone()
        }

        fn stats(&self) -> CaptureStats {
            CaptureStats::default()
        }

        fn backend_used(&self) -> Option<String> {
            None
        }

        fn stop(&self) {}
    }

    #[test]
    fn no_capture_is_waiting_and_keeps_tries() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        let first = wd.check(1_000, Some(&dead));
        assert!(matches!(
            first,
            WatchdogDecision::Lost { attempt: true, .. }
        ));
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.check(2_000, None), WatchdogDecision::Waiting);
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.last_recover_ms(), Some(1_000));
    }

    #[test]
    fn dead_reason_and_first_attempt_is_loud() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        let d = wd.check(100, Some(&dead));
        assert_eq!(
            d,
            WatchdogDecision::Lost {
                reason: DEAD_REASON.to_string(),
                attempt: true,
                quiet: false,
                hint: None,
            }
        );
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.last_recover_ms(), Some(100));
    }

    #[test]
    fn stalled_reason_uses_whole_seconds_of_limit() {
        let mut wd = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
        let stalled = FakeCapture::stalled();
        let d = wd.check(100, Some(&stalled));
        match d {
            WatchdogDecision::Lost { reason, .. } => {
                assert_eq!(reason, "采集卡住（3 秒没有画面）");
            }
            other => panic!("unexpected {other:?}"),
        }
        let mut wd = Watchdog::new(Duration::from_millis(1500), Duration::from_secs(4));
        match wd.check(100, Some(&stalled)) {
            WatchdogDecision::Lost { reason, .. } => {
                assert_eq!(reason, "采集卡住（1 秒没有画面）");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn healthy_resets_tries() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        let healthy = FakeCapture::healthy();
        assert!(matches!(
            wd.check(0, Some(&dead)),
            WatchdogDecision::Lost { .. }
        ));
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.check(1_000, Some(&healthy)), WatchdogDecision::Healthy);
        assert_eq!(wd.tries(), 0);
        assert_eq!(wd.last_recover_ms(), Some(0));
        let d = wd.check(4_000, Some(&dead));
        assert!(matches!(d, WatchdogDecision::Lost { quiet: false, .. }));
        assert_eq!(wd.tries(), 1);
    }

    #[test]
    fn throttles_attempts_by_recover_wait() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        assert!(matches!(
            wd.check(1_000, Some(&dead)),
            WatchdogDecision::Lost { .. }
        ));
        for t in [1_001u64, 2_000, 4_999] {
            assert_eq!(wd.check(t, Some(&dead)), WatchdogDecision::Waiting, "t={t}");
            assert_eq!(wd.tries(), 1);
            assert_eq!(wd.last_recover_ms(), Some(1_000));
        }
        let d = wd.check(5_000, Some(&dead));
        assert!(matches!(
            d,
            WatchdogDecision::Lost {
                attempt: true,
                quiet: true,
                ..
            }
        ));
        assert_eq!(wd.tries(), 2);
        assert_eq!(wd.last_recover_ms(), Some(5_000));
    }

    #[test]
    fn quiet_pattern_matches_legacy_formula() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        let mut quiets = Vec::new();
        for i in 0..7u64 {
            let now = i * 4_000;
            match wd.check(now, Some(&dead)) {
                WatchdogDecision::Lost { attempt, quiet, .. } => {
                    assert!(attempt);
                    quiets.push(quiet);
                }
                other => panic!("attempt {i}: unexpected {other:?}"),
            }
        }
        assert_eq!(quiets, vec![false, true, true, true, true, false, true]);
        assert_eq!(wd.tries(), 7);
    }

    #[test]
    fn access_lost_sets_hint() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let mut cap = FakeCapture::dead();
        cap.access_lost = true;
        match wd.check(10, Some(&cap)) {
            WatchdogDecision::Lost { hint, .. } => {
                assert_eq!(hint.as_deref(), Some(ACCESS_LOST_HINT));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn begin_attempt_respects_throttle_and_counts() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        assert_eq!(wd.begin_attempt(100), Some(false));
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.begin_attempt(3_000), None);
        assert_eq!(wd.tries(), 1);
        assert_eq!(wd.begin_attempt(4_100), Some(true));
        assert_eq!(wd.tries(), 2);
        assert_eq!(wd.last_recover_ms(), Some(4_100));
        wd.on_recovered();
        assert_eq!(wd.tries(), 0);
        assert_eq!(wd.begin_attempt(9_000), Some(false));
    }

    #[test]
    fn on_recovered_resets_tries_but_keeps_last_attempt_time() {
        let mut wd = Watchdog::new(Duration::from_secs(4), Duration::from_secs(4));
        let dead = FakeCapture::dead();
        assert!(matches!(
            wd.check(500, Some(&dead)),
            WatchdogDecision::Lost { .. }
        ));
        wd.on_recovered();
        assert_eq!(wd.tries(), 0);
        assert_eq!(wd.last_recover_ms(), Some(500));
        assert_eq!(wd.check(1_000, Some(&dead)), WatchdogDecision::Waiting);
        assert!(matches!(
            wd.check(4_500, Some(&dead)),
            WatchdogDecision::Lost { quiet: false, .. }
        ));
        assert_eq!(wd.tries(), 1);
    }

    #[test]
    fn zero_wait_allows_back_to_back_attempts() {
        let mut wd = Watchdog::new(Duration::from_secs(1), Duration::ZERO);
        let dead = FakeCapture::dead();
        assert!(matches!(
            wd.check(100, Some(&dead)),
            WatchdogDecision::Lost { .. }
        ));
        assert!(matches!(
            wd.check(100, Some(&dead)),
            WatchdogDecision::Lost { quiet: true, .. }
        ));
        assert_eq!(wd.tries(), 2);
    }
}
