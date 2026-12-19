//! Clocks and timestamp formatting for the DroidExtend host.
//!
//! The workspace forbids `unsafe` outside small, audited FFI shims and does
//! not pull in a calendar crate, so this module converts Unix milliseconds to
//! civil UTC dates with the standard civil-from-days algorithm and offers a
//! local-time formatting helper for the 2.x-compatible log mode (stage 13).
//! The local-time helper uses the Win32 FileTime conversion on Windows and
//! falls back to UTC on other platforms.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// A source of wall-clock and monotonic time. Implementations must be cheap and
/// safe to share between threads.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch (1970-01-01T00:00:00Z).
    fn now_unix_ms(&self) -> u64;

    /// Milliseconds since an arbitrary process-local monotonic origin.
    fn now_monotonic_ms(&self) -> u64;

    /// Microseconds since the same process-local monotonic origin.
    ///
    /// The default derives microseconds from milliseconds for simple clocks;
    /// [`SystemClock`] overrides it with true microsecond resolution so frame
    /// timestamps can be attributed at access-unit boundaries (stage 5).
    fn now_monotonic_us(&self) -> u64 {
        self.now_monotonic_ms().saturating_mul(1_000)
    }
}

/// Real system clock backed by `SystemTime` and a process-local `Instant`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

static MONOTONIC_ORIGIN: OnceLock<Instant> = OnceLock::new();

impl Clock for SystemClock {
    fn now_unix_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0)
    }

    fn now_monotonic_ms(&self) -> u64 {
        let origin = MONOTONIC_ORIGIN.get_or_init(Instant::now);
        u64::try_from(origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn now_monotonic_us(&self) -> u64 {
        let origin = MONOTONIC_ORIGIN.get_or_init(Instant::now);
        u64::try_from(origin.elapsed().as_micros()).unwrap_or(u64::MAX)
    }
}

/// A deterministic clock for tests and simulations.
#[derive(Debug, Clone)]
pub struct FixedClock {
    unix_ms: Arc<AtomicU64>,
    monotonic_ms: Arc<AtomicU64>,
}

impl FixedClock {
    /// Create a fixed clock at `unix_ms` with a monotonic counter starting at 0.
    #[must_use]
    pub fn new(unix_ms: u64) -> Self {
        Self::with_monotonic(unix_ms, 0)
    }

    /// Create a fixed clock with explicit wall-clock and monotonic values.
    #[must_use]
    pub fn with_monotonic(unix_ms: u64, monotonic_ms: u64) -> Self {
        Self {
            unix_ms: Arc::new(AtomicU64::new(unix_ms)),
            monotonic_ms: Arc::new(AtomicU64::new(monotonic_ms)),
        }
    }

    /// Set the wall-clock value.
    pub fn set_unix_ms(&self, unix_ms: u64) {
        self.unix_ms.store(unix_ms, Ordering::SeqCst);
    }

    /// Advance both wall-clock and monotonic time by `delta_ms`.
    pub fn advance_ms(&self, delta_ms: u64) {
        self.unix_ms.fetch_add(delta_ms, Ordering::SeqCst);
        self.monotonic_ms.fetch_add(delta_ms, Ordering::SeqCst);
    }

    /// Current wall-clock value.
    #[must_use]
    pub fn unix_ms(&self) -> u64 {
        self.unix_ms.load(Ordering::SeqCst)
    }

    /// Current monotonic value.
    #[must_use]
    pub fn monotonic_ms(&self) -> u64 {
        self.monotonic_ms.load(Ordering::SeqCst)
    }
}

impl Clock for FixedClock {
    fn now_unix_ms(&self) -> u64 {
        self.unix_ms.load(Ordering::SeqCst)
    }

    fn now_monotonic_ms(&self) -> u64 {
        self.monotonic_ms.load(Ordering::SeqCst)
    }
}

/// Convenience helper: wall-clock milliseconds since the Unix epoch.
#[must_use]
pub fn now_unix_ms() -> u64 {
    SystemClock.now_unix_ms()
}

/// Convenience helper: process-local monotonic milliseconds.
#[must_use]
pub fn monotonic_ms() -> u64 {
    SystemClock.now_monotonic_ms()
}

/// Convenience helper: process-local monotonic microseconds.
#[must_use]
pub fn monotonic_us() -> u64 {
    SystemClock.now_monotonic_us()
}

/// Broken-down UTC date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcDateTime {
    /// Gregorian year.
    pub year: i32,
    /// Month, 1..=12.
    pub month: u32,
    /// Day of month, 1..=31.
    pub day: u32,
    /// Hour, 0..=23.
    pub hour: u32,
    /// Minute, 0..=59.
    pub minute: u32,
    /// Second, 0..=59.
    pub second: u32,
    /// Millisecond, 0..=999.
    pub millisecond: u32,
}

impl UtcDateTime {
    /// Convert Unix milliseconds to a UTC calendar date and time.
    #[must_use]
    pub fn from_unix_ms(unix_ms: u64) -> Self {
        let millis_of_day = unix_ms % 86_400_000;
        let days = i64::try_from(unix_ms / 86_400_000).unwrap_or(i64::MAX);
        let (year, month, day) = civil_from_days(days);
        let hour = u32::try_from(millis_of_day / 3_600_000).unwrap_or(23);
        let minute = u32::try_from((millis_of_day / 60_000) % 60).unwrap_or(59);
        let second = u32::try_from((millis_of_day / 1_000) % 60).unwrap_or(59);
        let millisecond = u32::try_from(millis_of_day % 1_000).unwrap_or(999);
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millisecond,
        }
    }

    /// Format as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    #[must_use]
    pub fn to_iso8601(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millisecond
        )
    }

    /// Format as `YYYY-MM-DD HH:MM:SS` for log lines.
    #[must_use]
    pub fn to_log_timestamp(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// Format as `HH:MM:SS` for log line prefixes (mirrors the old host).
    #[must_use]
    pub fn to_log_time(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// Format Unix milliseconds as an ISO-8601 UTC timestamp.
#[must_use]
pub fn format_utc(unix_ms: u64) -> String {
    UtcDateTime::from_unix_ms(unix_ms).to_iso8601()
}

/// Format Unix milliseconds as `YYYY-MM-DD HH:MM:SS` (UTC).
#[must_use]
pub fn format_log_timestamp(unix_ms: u64) -> String {
    UtcDateTime::from_unix_ms(unix_ms).to_log_timestamp()
}

/// Format Unix milliseconds as `HH:MM:SS` (UTC).
#[must_use]
pub fn format_log_time(unix_ms: u64) -> String {
    UtcDateTime::from_unix_ms(unix_ms).to_log_time()
}

/// Format Unix milliseconds as `YYYY-MM-DD HH:MM:SS` in the system local time
/// zone (falls back to UTC when the platform cannot convert local time).
#[must_use]
pub fn format_local_log_timestamp(unix_ms: u64) -> String {
    match local::local_parts(unix_ms) {
        Some((year, month, day, hour, minute, second)) => {
            format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
        }
        None => format_log_timestamp(unix_ms),
    }
}

/// Format Unix milliseconds as `HH:MM:SS` in the system local time zone
/// (falls back to UTC when the platform cannot convert local time).
#[must_use]
pub fn format_local_log_time(unix_ms: u64) -> String {
    match local::local_parts(unix_ms) {
        Some((_, _, _, hour, minute, second)) => format!("{hour:02}:{minute:02}:{second:02}"),
        None => format_log_time(unix_ms),
    }
}

#[cfg(windows)]
mod local {
    //! Minimal Win32 FFI for local-time formatting.
    #![allow(unsafe_code)]

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToLocalFileTime(ft: *const FileTime, local: *mut FileTime) -> i32;
        fn FileTimeToSystemTime(ft: *const FileTime, st: *mut SystemTime) -> i32;
    }

    /// Converts Unix milliseconds to local `(year, month, day, hour, minute, second)`.
    pub(super) fn local_parts(unix_ms: u64) -> Option<(i32, u32, u32, u32, u32, u32)> {
        // Windows FILETIME counts 100 ns ticks since 1601-01-01 UTC.
        let unix_100ns: u128 = u128::from(unix_ms) * 10_000;
        let filetime_100ns = unix_100ns.checked_add(116_444_736_000_000_000)?;
        let filetime_100ns = u64::try_from(filetime_100ns).ok()?;
        let utc = FileTime {
            low: (filetime_100ns & 0xFFFF_FFFF) as u32,
            high: (filetime_100ns >> 32) as u32,
        };
        let mut local_ft = FileTime { low: 0, high: 0 };
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: both pointers reference valid stack values and the calls are
        // independent Win32 conversions with no aliasing requirements.
        let ok = unsafe {
            FileTimeToLocalFileTime(&utc, &mut local_ft) != 0
                && FileTimeToSystemTime(&local_ft, &mut st) != 0
        };
        if !ok {
            return None;
        }
        Some((
            i32::from(st.year),
            u32::from(st.month),
            u32::from(st.day),
            u32::from(st.hour),
            u32::from(st.minute),
            u32::from(st.second),
        ))
    }
}

#[cfg(not(windows))]
mod local {
    pub(super) fn local_parts(_unix_ms: u64) -> Option<(i32, u32, u32, u32, u32, u32)> {
        None
    }
}

/// Days since 1970-01-01 to proleptic Gregorian (year, month, day).
///
/// Algorithm from Howard Hinnant's "chrono-Compatible Low-Level Date
/// Algorithms"; works for the full range of years we can format.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if month <= 2 { year + 1 } else { year };
    (
        i32::try_from(year).unwrap_or(i32::MAX),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_1970() {
        let dt = UtcDateTime::from_unix_ms(0);
        assert_eq!(
            dt,
            UtcDateTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
                millisecond: 0,
            }
        );
        assert_eq!(dt.to_iso8601(), "1970-01-01T00:00:00.000Z");
        assert_eq!(dt.to_log_timestamp(), "1970-01-01 00:00:00");
        assert_eq!(dt.to_log_time(), "00:00:00");
    }

    #[test]
    fn known_timestamps_roundtrip() {
        assert_eq!(format_utc(1_704_067_200_000), "2024-01-01T00:00:00.000Z");
        assert_eq!(format_utc(1_797_372_630_456), "2026-12-15T22:10:30.456Z");
        assert_eq!(
            format_log_timestamp(1_797_372_630_456),
            "2026-12-15 22:10:30"
        );
        assert_eq!(format_log_time(1_797_372_630_456), "22:10:30");
        assert_eq!(format_utc(951_827_696_789), "2000-02-29T12:34:56.789Z");
        assert_eq!(format_utc(1_798_761_599_999), "2026-12-31T23:59:59.999Z");
        assert_eq!(format_utc(1_798_761_600_000), "2027-01-01T00:00:00.000Z");
    }

    #[test]
    fn leap_years_and_century_boundaries() {
        // 2100 is not a leap year: 2100-02-28 -> 2100-03-01.
        let feb28 = UtcDateTime::from_unix_ms(4_107_456_000_000);
        assert_eq!((feb28.year, feb28.month, feb28.day), (2100, 2, 28));
        let mar1 = UtcDateTime::from_unix_ms(4_107_542_400_000);
        assert_eq!((mar1.year, mar1.month, mar1.day), (2100, 3, 1));
    }

    #[test]
    fn fixed_clock_advances_both_counters() {
        let clock = FixedClock::new(1_000);
        assert_eq!(clock.now_unix_ms(), 1_000);
        assert_eq!(clock.now_monotonic_ms(), 0);
        assert_eq!(clock.now_monotonic_us(), 0);
        clock.advance_ms(250);
        assert_eq!(clock.now_unix_ms(), 1_250);
        assert_eq!(clock.now_monotonic_ms(), 250);
        assert_eq!(clock.now_monotonic_us(), 250_000);
        clock.set_unix_ms(5_000);
        assert_eq!(clock.now_unix_ms(), 5_000);
        assert_eq!(clock.now_monotonic_ms(), 250);
        assert_eq!(clock.now_monotonic_us(), 250_000);
    }

    #[test]
    fn fixed_clock_is_shareable_between_threads() {
        let clock = FixedClock::with_monotonic(10, 20);
        let clone = clock.clone();
        let handle = std::thread::spawn(move || {
            clone.advance_ms(5);
        });
        handle.join().expect("thread");
        assert_eq!(clock.now_unix_ms(), 15);
        assert_eq!(clock.now_monotonic_ms(), 25);
    }

    #[test]
    fn local_log_formats_match_shape_and_use_one_local_zone() {
        let ms = 1_797_372_630_000u64;
        let ts = format_local_log_timestamp(ms);
        let time = format_local_log_time(ms);
        assert_eq!(ts.len(), 19, "{ts}");
        assert_eq!(time.len(), 8, "{time}");
        assert_eq!(&ts[11..], time);
        assert_eq!(&ts[4..5], "-");
        assert_eq!(&ts[7..8], "-");
        assert_eq!(&ts[10..11], " ");
        #[cfg(windows)]
        {
            let parts = local::local_parts(ms).expect("local time");
            assert_eq!(
                format!(
                    "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                    parts.0, parts.1, parts.2, parts.3, parts.4, parts.5
                ),
                ts
            );
        }
        // A different instant still produces a valid local stamp.
        let later = format_local_log_timestamp(ms + 3_600_000);
        assert_eq!(later.len(), 19);
        assert_ne!(later, ts);
    }

    #[test]
    fn system_clock_returns_reasonable_values() {
        let clock = SystemClock;
        let wall = clock.now_unix_ms();
        assert!(wall > 1_704_067_200_000, "wall clock before 2024");
        let first = clock.now_monotonic_ms();
        let second = clock.now_monotonic_ms();
        assert!(second >= first);
        let first_us = clock.now_monotonic_us();
        let second_us = clock.now_monotonic_us();
        assert!(second_us >= first_us);
        assert!(second_us - first_us < 1_000_000_000, "monotonic us jumped");
        assert!(now_unix_ms() > 1_704_067_200_000);
        let _ = monotonic_ms();
        let _ = monotonic_us();
    }
}
