//! Phone-side clock, drift, latency and PTS models.
//!
//! Pure-arithmetic port of the phone-side clock controller
//! (`android/src/com/droidextend/StreamClient.java` and `VideoDecoder.java`)
//! as frozen by `tests/fixtures/protocol/clock.json` and the reference
//! implementation in `tests/test_protocol_vectors.py` (`StreamClockModel`,
//! `drift_step`, `percentile_ms`, `shown_latency`, `dxu1_line`).
//! There are no system-clock calls: callers pass timestamps and latencies in,
//! so every decision is deterministic and directly testable.
//!
//! ## Model overview
//!
//! * A frame's latency (`lat_us`) is the receive timestamp minus the host frame
//!   stamp, after accounting for the current clock skew.
//! * Latencies greater than [`STALE_SKIP_US`] are stale and ask the decoder to
//!   skip to the next key frame.
//! * Samples in the strict open interval
//!   ([`SAMPLE_LAT_MIN_US_EXCLUSIVE`], [`SAMPLE_LAT_MAX_US_EXCLUSIVE`]) feed the
//!   statistics window: non-negative values accumulate into `lat_sum` /
//!   `lat_count`, positive values maintain `lat_min`, and every sampled value
//!   (negative included) maintains `lat_min_all`.
//! * If the handshake offset landed on the wrong side of zero, `lat_min_all`
//!   below [`EARLY_FIX_MIN_US`] triggers a one-shot clock fix: every ten frames
//!   up to frame [`EARLY_CHECK_LAST_FRAME`], or at the next two-second report.
//!   The fix is clamped at [`CLOCK_FIX_CLAMP_US`] and marks the clock fixed.
//! * Once the clock is fixed, each two-second report compares the window's
//!   positive minimum against the drift floor: an excess above
//!   [`DRIFT_MIN_US`] adjusts the skew, an excess above [`DRIFT_CAP_US`] resets
//!   the floor instead.
//! * A normal report reset clears only the per-window counters and minimum
//!   (`frames`, `bytes`, `lat_sum`, `lat_count`, `lat_min`, `last_report`) and
//!   keeps `lat_min_all`, the drift floor, `clock_fixed` and `skew`. A clock-fix
//!   reset clears the whole window state, including `lat_min_all` and the drift
//!   floor, while keeping the corrected skew and `clock_fixed = true`.
//!
//! All floating-point helpers mirror Python `float` arithmetic and the Java
//! `Math.round` helper (`floor(x + 0.5)`, NaN -> 0, +/-inf -> +/-(1 << 62)).

/// Latency above this value (microseconds) means the frame is stale and the
/// decoder should skip to the next key frame (`STALE_SKIP_US`).
pub const STALE_SKIP_US: i64 = 120_000;

/// Drift excess (microseconds) above which the clock skew is adjusted.
pub const DRIFT_MIN_US: i64 = 50;

/// Drift excess (microseconds) above which the drift floor is reset instead of
/// adjusting the skew.
pub const DRIFT_CAP_US: i64 = 1_500;

/// How long the phone retries feeding a unit before dropping to the next key
/// frame (milliseconds).
pub const FEED_RETRY_MS: u64 = 100;

/// Idle release timeout for the input queue (milliseconds).
pub const IDLE_RELEASE_MS: u64 = 60_000;

/// Phone connect timeout (milliseconds).
pub const CONNECT_TIMEOUT_MS: u64 = 3_000;

/// Sleep between reconnect attempts (milliseconds).
pub const RETRY_SLEEP_MS: u64 = 700;

/// Minimum interval between key-frame requests (milliseconds).
pub const KEYFRAME_MIN_INTERVAL_MS: u64 = 250;

/// Exclusive lower bound of the sampled latency window (microseconds).
pub const SAMPLE_LAT_MIN_US_EXCLUSIVE: i64 = -1_000_000;

/// Exclusive upper bound of the sampled latency window (microseconds).
pub const SAMPLE_LAT_MAX_US_EXCLUSIVE: i64 = 5_000_000;

/// `lat_min_all` must be strictly below this value to trigger a clock fix
/// (microseconds).
pub const EARLY_FIX_MIN_US: i64 = -3_000;

/// Lower clamp applied to a clock fix (microseconds).
pub const CLOCK_FIX_CLAMP_US: i64 = -2_000_000;

/// First frame on which the early clock-fix check runs.
pub const EARLY_CHECK_FIRST_FRAME: i64 = 10;

/// Last frame on which the early clock-fix check runs.
pub const EARLY_CHECK_LAST_FRAME: i64 = 120;

/// Early clock-fix checks run every this many frames.
pub const EARLY_CHECK_EVERY: i64 = 10;

/// Report period (milliseconds).
pub const REPORT_PERIOD_MS: i64 = 2_000;

/// `shown_latency` ignores a latency strictly above this value (microseconds).
pub const SHOWN_LAT_IGNORE_ABOVE_US: i64 = 10_000_000;

/// `shown_latency` ignores a latency strictly below this value (microseconds).
pub const SHOWN_LAT_IGNORE_BELOW_US: i64 = -2_000;

/// Maximum number of samples in the decoder latency percentile window.
pub const LAT_WINDOW: usize = 256;

/// Split-window size used by the decoder latency model.
pub const SPLIT_WINDOW: usize = 128;

/// Handed-to-surface window size used by the decoder latency model.
pub const HANDED_WINDOW: usize = 480;

/// Dequeue timeout for an output frame (microseconds).
pub const DEQ_TIMEOUT_US: i64 = 1_000;

/// Maximum age of an output frame before it is released (microseconds).
pub const DEQ_OUTPUT_US: i64 = 5_000;

/// Poll / wait slice for the input queue (milliseconds).
pub const QUEUE_WAIT_MS: u64 = 2;

/// Consecutive input-queue refusals before skipping to the next key frame.
pub const INPUT_QUEUE_REFUSALS_TO_SKIP: u32 = 3;

/// First HEVC key-frame NAL unit type (inclusive).
pub const HEVC_KEY_NAL_MIN: u8 = 16;

/// Last HEVC key-frame NAL unit type (inclusive).
pub const HEVC_KEY_NAL_MAX: u8 = 21;

/// H.264 IDR NAL unit type.
pub const H264_KEY_NAL: u8 = 5;

/// Returns `true` when a latency sample is stale (`lat_us > STALE_SKIP_US`).
#[must_use]
pub fn should_skip_stale(lat_us: i64) -> bool {
    lat_us > STALE_SKIP_US
}

/// How one latency sample contributes to the phone statistics window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleWindow {
    /// Whether the sample lies inside the strict (-1 s, +5 s) window and is
    /// counted in `lat_sum` / `lat_count`.
    pub sampled: bool,
    /// Whether the sample contributes to `lat_min` (sampled and positive).
    pub contributes_positive_min: bool,
    /// Whether the sample contributes to `lat_min_all` (all sampled samples).
    pub contributes_min_all: bool,
}

/// Classify a latency sample against the sampled window bounds.
#[must_use]
pub fn sample_window(lat_us: i64) -> SampleWindow {
    let sampled = lat_us > SAMPLE_LAT_MIN_US_EXCLUSIVE && lat_us < SAMPLE_LAT_MAX_US_EXCLUSIVE;
    SampleWindow {
        sampled,
        contributes_positive_min: sampled && lat_us > 0,
        contributes_min_all: sampled,
    }
}

/// Clamp an absolute minimum into the one-shot fix range, if it warrants a
/// fix at all (`lat_min_all < EARLY_FIX_MIN_US`).
fn fix_from_min(lat_min_all: Option<i64>) -> Option<i64> {
    lat_min_all
        .filter(|&min| min < EARLY_FIX_MIN_US)
        .map(|min| min.max(CLOCK_FIX_CLAMP_US))
}

/// Early clock-fix decision: `Some(fix_us)` when the one-shot fix should be
/// applied at the current frame count.
///
/// Mirrors `StreamClockModel.early_decision`: the clock must not be fixed yet,
/// the frame count must be a positive multiple of [`EARLY_CHECK_EVERY`] within
/// [`EARLY_CHECK_LAST_FRAME`], and `lat_min_all` must be below
/// [`EARLY_FIX_MIN_US`]. The fix is `max(lat_min_all, CLOCK_FIX_CLAMP_US)`.
#[must_use]
pub fn early_fix_decision(clock_fixed: bool, frames: i64, lat_min_all: Option<i64>) -> Option<i64> {
    if !clock_fixed
        && frames > 0
        && frames % EARLY_CHECK_EVERY == 0
        && frames <= EARLY_CHECK_LAST_FRAME
    {
        fix_from_min(lat_min_all)
    } else {
        None
    }
}

/// Report-time clock-fix decision: `Some(fix_us)` when `lat_min_all` is below
/// [`EARLY_FIX_MIN_US`], clamped at [`CLOCK_FIX_CLAMP_US`].
#[must_use]
pub fn report_fix_decision(lat_min_all: Option<i64>) -> Option<i64> {
    fix_from_min(lat_min_all)
}

/// Action selected by the drift step at report time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriftAction {
    /// Excess within +/-[`DRIFT_MIN_US`]: nothing changes.
    None,
    /// No floor existed yet: the window minimum becomes the floor.
    SetFloor,
    /// Small excess: the skew is adjusted by `excess_us`.
    Adjust,
    /// Large excess (> [`DRIFT_CAP_US`]): the window minimum becomes the new
    /// floor without touching the skew.
    ResetFloor,
}

impl DriftAction {
    /// Lowercase string form matching the JSON vector `action` field.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SetFloor => "set_floor",
            Self::Adjust => "adjust",
            Self::ResetFloor => "reset_floor",
        }
    }
}

/// Result of one drift decision (`drift_step` in the Python reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriftStep {
    /// Action to apply.
    pub action: DriftAction,
    /// `lat_min - floor` when both existed, otherwise `None`.
    pub excess_us: Option<i64>,
    /// Floor after applying the action.
    pub new_floor_us: Option<i64>,
    /// Amount to add to the clock skew (non-zero only for [`DriftAction::Adjust`]).
    pub skew_delta_us: i64,
}

/// Pure drift step over the previous floor and the window's positive minimum.
///
/// * `lat_min_us == None` -> no-op, excess `None`.
/// * `floor_us == None` -> set the floor to `lat_min_us`, no excess.
/// * `abs(excess) > DRIFT_CAP_US` -> reset the floor to `lat_min_us`.
/// * `abs(excess) > DRIFT_MIN_US` -> adjust the skew by `excess`.
/// * otherwise -> no-op with the excess reported.
#[must_use]
pub fn drift_step(floor_us: Option<i64>, lat_min_us: Option<i64>) -> DriftStep {
    let Some(lat_min) = lat_min_us else {
        return DriftStep {
            action: DriftAction::None,
            excess_us: None,
            new_floor_us: floor_us,
            skew_delta_us: 0,
        };
    };
    let Some(floor) = floor_us else {
        return DriftStep {
            action: DriftAction::SetFloor,
            excess_us: None,
            new_floor_us: Some(lat_min),
            skew_delta_us: 0,
        };
    };
    let excess = lat_min - floor;
    let magnitude = excess.unsigned_abs();
    if magnitude > DRIFT_CAP_US.unsigned_abs() {
        DriftStep {
            action: DriftAction::ResetFloor,
            excess_us: Some(excess),
            new_floor_us: Some(lat_min),
            skew_delta_us: 0,
        }
    } else if magnitude > DRIFT_MIN_US.unsigned_abs() {
        DriftStep {
            action: DriftAction::Adjust,
            excess_us: Some(excess),
            new_floor_us: Some(floor),
            skew_delta_us: excess,
        }
    } else {
        DriftStep {
            action: DriftAction::None,
            excess_us: Some(excess),
            new_floor_us: Some(floor),
            skew_delta_us: 0,
        }
    }
}

/// Java `Math.round(double)` as modelled by the Python reference: returns
/// `floor(x + 0.5)`, `0` for NaN and +/-`(1 << 62)` for infinite inputs.
///
/// Finite values outside the `i64` range saturate to the integer bounds.
#[must_use]
pub fn java_round(x: f64) -> i64 {
    if x.is_nan() {
        0
    } else if x.is_infinite() {
        if x > 0.0 {
            1_i64 << 62
        } else {
            -(1_i64 << 62)
        }
    } else {
        (x + 0.5).floor() as i64
    }
}

/// Synthesize presentation timestamps: `frameIndex * 1_000_000 / max(fps, 1)`
/// (integer microseconds, truncating toward zero for non-negative indices).
#[must_use]
pub fn pts_us(frame_index: i64, fps: i64) -> i64 {
    let divisor = fps.max(1);
    let numerator = i128::from(frame_index) * 1_000_000;
    let quotient = numerator.div_euclid(i128::from(divisor));
    i64::try_from(quotient).unwrap_or(if quotient < 0 { i64::MIN } else { i64::MAX })
}

/// Percentile of the decoder latency window in milliseconds.
///
/// Uses at most the first [`LAT_WINDOW`] values, sorts them, picks the index
/// `java_round((n - 1) * p / 100.0)` clamped to `0..=n-1`, and returns
/// `value_us / 1000.0`. When no values are present, returns `-1.0` if
/// `fallback_shown_us < 0` (shown latency unknown) or the fallback shown
/// latency in milliseconds otherwise.
#[must_use]
pub fn percentile_ms(values: &[i64], p: i64, fallback_shown_us: i64) -> f64 {
    let n = values.len().min(LAT_WINDOW);
    if n == 0 {
        return if fallback_shown_us < 0 {
            -1.0
        } else {
            fallback_shown_us as f64 / 1000.0
        };
    }
    let mut sorted = values[..n].to_vec();
    sorted.sort_unstable();
    let numerator = i128::from((n - 1) as i64) * i128::from(p);
    let index = java_round(numerator as f64 / 100.0);
    let index = index.clamp(0, (n - 1) as i64) as usize;
    sorted[index] as f64 / 1000.0
}

/// Wire-to-glass latency measurements for one displayed frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownLatency {
    /// Total latency from host stamp to display (microseconds, clamped at 0).
    pub shown_us: i64,
    /// Transfer time from host stamp to phone receipt (microseconds, >= 0).
    pub net_us: i64,
    /// Time from phone receipt to display (microseconds, >= 0).
    pub decode_us: i64,
    /// Whether the sample should be added to the decoder's shown-latency
    /// window (true only for a positive clamped total latency).
    pub add_to_window: bool,
}

/// Compute the shown latency for one frame, or `None` when the sample must be
/// ignored (unknown stamp or total latency outside
/// `[SHOWN_LAT_IGNORE_BELOW_US, SHOWN_LAT_IGNORE_ABOVE_US]`).
///
/// Mirrors `shown_latency` in the Python reference: the total latency below
/// zero is clamped to zero after the ignore checks, and `add_to_window` is
/// decided from the clamped value.
#[must_use]
pub fn shown_latency(host_stamp_us: i64, recv_us: i64, now_us: i64) -> Option<ShownLatency> {
    if host_stamp_us <= 0 {
        return None;
    }
    let mut shown_us = now_us - host_stamp_us;
    if !(SHOWN_LAT_IGNORE_BELOW_US..=SHOWN_LAT_IGNORE_ABOVE_US).contains(&shown_us) {
        return None;
    }
    if shown_us < 0 {
        shown_us = 0;
    }
    let net_us = (recv_us - host_stamp_us).max(0);
    let decode_us = (now_us - recv_us).max(0);
    Some(ShownLatency {
        shown_us,
        net_us,
        decode_us,
        add_to_window: shown_us > 0,
    })
}

/// Format the phone-to-host `DXU1` statistics line from one report window.
///
/// Parameters mirror `dxu1_line` in the Python reference:
/// `frames` received in the window, wire `bytes`, `secs_ms` window length
/// (floored at 1 ms), shown-frame delta, decoder median latency
/// (`p50_ms < 0` means unknown), and the fallback latency sum/count.
/// Rounded values follow [`java_round`].
#[must_use]
pub fn dxu1_line(
    frames: i64,
    bytes: i64,
    secs_ms: i64,
    shown_delta: i64,
    p50_ms: f64,
    lat_sum: i64,
    lat_count: i64,
) -> String {
    let secs = secs_ms.max(1);
    let stream_fps = java_round(frames as f64 * 1000.0 / secs as f64);
    let shown_fps = java_round(shown_delta as f64 * 1000.0 / secs as f64);
    let kbps = java_round(bytes as f64 * 8.0 / secs as f64);
    let latency = if p50_ms >= 0.0 {
        p50_ms
    } else if lat_count > 0 {
        lat_sum as f64 / lat_count as f64 / 1000.0
    } else {
        -1.0
    };
    let latency_ms = java_round(latency.max(0.0));
    format!("DXU1 {stream_fps} {shown_fps} {kbps} {latency_ms}")
}

/// Outcome of [`StreamClockModel::report`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportOutcome {
    /// Less than [`REPORT_PERIOD_MS`] elapsed since the previous report.
    TooSoon,
    /// A report-time clock fix was applied; the window was reset and no
    /// statistics line should be published for this window.
    ClockFix {
        /// Offset (microseconds) added to the clock skew.
        fixed_us: i64,
    },
    /// A normal report window was closed.
    Report {
        /// `lat_min - floor` when both existed, otherwise `None`.
        excess_us: Option<i64>,
        /// Drift action applied to the floor and/or skew.
        drift_action: DriftAction,
        /// Effective window length in milliseconds (`max(elapsed, 1)`).
        secs_ms: i64,
        /// Offset delta added to the clock skew (`0` unless adjusting).
        skew_delta_us: i64,
    },
}

/// Deterministic port of the Python reference `StreamClockModel`.
///
/// The model tracks the handshake clock skew, the per-report window counters
/// and the cross-window fix state; it never reads a system clock. Call
/// [`observe`](Self::observe) or [`observe_frame`](Self::observe_frame) for each
/// received frame, [`maybe_early_fix`](Self::maybe_early_fix) after every frame,
/// and [`report`](Self::report) when the two-second report timer fires.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamClockModel {
    skew: f64,
    clock_fixed: bool,
    frames: i64,
    bytes: i64,
    lat_sum: i64,
    lat_count: i64,
    lat_min: Option<i64>,
    lat_min_all: Option<i64>,
    floor: Option<i64>,
    last_report: i64,
}

impl StreamClockModel {
    /// Create a model with zero initial skew and an unfixed clock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a model with an explicit initial clock skew (microseconds).
    #[must_use]
    pub fn with_skew(skew: f64) -> Self {
        Self {
            skew,
            ..Self::default()
        }
    }

    /// Accumulate wire bytes (`len + 12` per frame) into the report window.
    pub fn add_bytes(&mut self, wire_bytes: i64) {
        self.bytes += wire_bytes;
    }

    /// Observe one received frame: accumulate its wire bytes and its latency.
    pub fn observe_frame(&mut self, lat_us: i64, wire_bytes: i64) {
        self.add_bytes(wire_bytes);
        self.observe(lat_us);
    }

    /// Observe one frame latency: bump `frames` and update the window
    /// statistics for samples inside the strict (-1 s, +5 s) window.
    pub fn observe(&mut self, lat_us: i64) {
        self.frames += 1;
        let window = sample_window(lat_us);
        if !window.sampled {
            return;
        }
        self.lat_sum += lat_us.max(0);
        self.lat_count += 1;
        if window.contributes_positive_min
            && (self.lat_min.is_none() || self.lat_min.is_some_and(|min| lat_us < min))
        {
            self.lat_min = Some(lat_us);
        }
        if self.lat_min_all.is_none() || self.lat_min_all.is_some_and(|min| lat_us < min) {
            self.lat_min_all = Some(lat_us);
        }
    }

    /// Early clock-fix check (call after every observed frame).
    ///
    /// When [`early_fix_decision`] returns a fix, adds it to the skew, marks
    /// the clock fixed, resets all window state and returns the fix.
    pub fn maybe_early_fix(&mut self) -> Option<i64> {
        let fix = early_fix_decision(self.clock_fixed, self.frames, self.lat_min_all)?;
        self.skew += fix as f64;
        self.clock_fixed = true;
        self.reset_all();
        Some(fix)
    }

    /// Close the report window at `now_ms`.
    ///
    /// Returns [`ReportOutcome::TooSoon`] while less than [`REPORT_PERIOD_MS`]
    /// elapsed since the last report. Otherwise applies a report-time clock fix
    /// (resetting all window state and keeping `lat_min_all`/floor cleared), or
    /// applies the drift step and resets only the per-window counters and
    /// minimum, keeping `lat_min_all`, the drift floor, `clock_fixed` and skew.
    pub fn report(&mut self, now_ms: i64) -> ReportOutcome {
        if now_ms - self.last_report < REPORT_PERIOD_MS {
            return ReportOutcome::TooSoon;
        }
        if let Some(fix) = report_fix_decision(self.lat_min_all) {
            self.skew += fix as f64;
            self.clock_fixed = true;
            self.reset_all();
            self.last_report = now_ms;
            return ReportOutcome::ClockFix { fixed_us: fix };
        }
        let step = drift_step(self.floor, self.lat_min);
        self.floor = step.new_floor_us;
        if step.skew_delta_us != 0 {
            self.skew += step.skew_delta_us as f64;
        }
        let secs_ms = (now_ms - self.last_report).max(1);
        self.reset_window();
        self.last_report = now_ms;
        ReportOutcome::Report {
            excess_us: step.excess_us,
            drift_action: step.action,
            secs_ms,
            skew_delta_us: step.skew_delta_us,
        }
    }

    fn reset_window(&mut self) {
        self.frames = 0;
        self.bytes = 0;
        self.lat_sum = 0;
        self.lat_count = 0;
        self.lat_min = None;
    }

    fn reset_all(&mut self) {
        self.lat_min_all = None;
        self.floor = None;
        self.lat_min = None;
        self.lat_sum = 0;
        self.lat_count = 0;
        self.frames = 0;
        self.bytes = 0;
        self.last_report = 0;
    }

    /// Current clock skew in microseconds.
    #[must_use]
    pub fn skew(&self) -> f64 {
        self.skew
    }

    /// Whether the one-shot clock fix has fired.
    #[must_use]
    pub fn clock_fixed(&self) -> bool {
        self.clock_fixed
    }

    /// Frames observed in the current report window.
    #[must_use]
    pub fn frames(&self) -> i64 {
        self.frames
    }

    /// Wire bytes accumulated in the current report window.
    #[must_use]
    pub fn bytes(&self) -> i64 {
        self.bytes
    }

    /// Sum of clamped non-negative sampled latencies in the current window.
    #[must_use]
    pub fn lat_sum(&self) -> i64 {
        self.lat_sum
    }

    /// Number of sampled latencies in the current window.
    #[must_use]
    pub fn lat_count(&self) -> i64 {
        self.lat_count
    }

    /// Smallest positive sampled latency in the current window.
    #[must_use]
    pub fn lat_min(&self) -> Option<i64> {
        self.lat_min
    }

    /// Smallest sampled latency (negative included) since the last fix.
    #[must_use]
    pub fn lat_min_all(&self) -> Option<i64> {
        self.lat_min_all
    }

    /// Drift floor (`latFloorUs`), once a trustworthy window established it.
    #[must_use]
    pub fn lat_floor_us(&self) -> Option<i64> {
        self.floor
    }

    /// Timestamp in milliseconds of the most recent report attempt.
    #[must_use]
    pub fn last_report_ms(&self) -> i64 {
        self.last_report
    }
}
