//! Timing helpers shared by the capture pipeline, the CLI and benchmarks.

/// Maps the native sidecar's microsecond clock onto the host monotonic clock.
///
/// DroidCapture.exe prints its own monotonic clock in the verbose frame lines
/// (`t=`). The host stamps an access unit with its own clock (`t_stamp_us`)
/// when the unit boundary comes out of the pipe. The difference between the two
/// is a constant offset plus a non-negative transport delay, so the smallest
/// difference seen so far is the best estimate of that offset. The offset is a
/// running minimum: it only ever shrinks, and rows already written are never
/// rewritten.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeClockAligner {
    offset_us: Option<i64>,
}

impl NativeClockAligner {
    /// Creates an aligner that has not seen any sample yet.
    #[must_use]
    pub fn new() -> Self {
        Self { offset_us: None }
    }

    /// Creates an aligner with a pre-established offset (for example restored
    /// from an earlier run). Mostly useful for tests and resumed traces.
    #[must_use]
    pub fn with_offset(offset_us: i64) -> Self {
        Self {
            offset_us: Some(offset_us),
        }
    }

    /// The running-minimum offset in microseconds, if a sample was observed.
    #[must_use]
    pub fn offset_us(&self) -> Option<i64> {
        self.offset_us
    }

    /// Forgets the current offset.
    pub fn reset(&mut self) {
        self.offset_us = None;
    }

    /// Observes one (host stamp, native timestamp) pair and returns the
    /// updated offset. The offset is the minimum of all observed differences
    /// `t_stamp_us - t_out_us`; it may be negative.
    pub fn update(&mut self, t_stamp_us: u64, t_out_us: u64) -> i64 {
        let diff = i128::from(t_stamp_us) - i128::from(t_out_us);
        let diff = diff.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        let offset = match self.offset_us {
            Some(current) => current.min(diff),
            None => diff,
        };
        self.offset_us = Some(offset);
        offset
    }

    /// Estimated host-clock moment at which encoding finished:
    /// `min(t_out_us + offset, t_stamp_us)`. None until an offset exists.
    #[must_use]
    pub fn estimate_done(&self, t_stamp_us: u64, t_out_us: u64) -> Option<u64> {
        let offset = self.offset_us?;
        let sum = i128::from(t_out_us) + i128::from(offset);
        let cap = i128::from(t_stamp_us);
        Some(sum.clamp(0, cap) as u64)
    }

    /// Estimated host-clock moment at which encoding started:
    /// `t_enc_done_est_us - enc_ms * 1000` (saturating at zero).
    #[must_use]
    pub fn estimate_start(&self, t_stamp_us: u64, t_out_us: u64, enc_ms: f64) -> Option<u64> {
        let done = self.estimate_done(t_stamp_us, t_out_us)?;
        Some(done.saturating_sub(enc_us(enc_ms)))
    }

    /// Both estimates as `(t_enc_done_est_us, t_enc_start_est_us)`.
    /// None until an offset exists.
    #[must_use]
    pub fn estimate(&self, t_stamp_us: u64, t_out_us: u64, enc_ms: f64) -> Option<(u64, u64)> {
        let done = self.estimate_done(t_stamp_us, t_out_us)?;
        let start = done.saturating_sub(enc_us(enc_ms));
        Some((done, start))
    }
}

/// Converts an encode duration in milliseconds to whole microseconds.
/// Negative, NaN and infinite inputs count as zero.
#[must_use]
pub fn enc_us(enc_ms: f64) -> u64 {
    if !enc_ms.is_finite() || enc_ms <= 0.0 {
        return 0;
    }
    let us = enc_ms * 1000.0;
    if us >= (u64::MAX as f64) {
        u64::MAX
    } else {
        us as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_establishes_the_offset() {
        let mut a = NativeClockAligner::new();
        assert_eq!(a.offset_us(), None);
        assert_eq!(a.estimate_done(1_000, 900), None);
        assert_eq!(a.update(1_000, 900), 100);
        assert_eq!(a.offset_us(), Some(100));
        assert_eq!(a.estimate_done(1_000, 900), Some(1_000));
        // Encoding longer than the available time saturates at zero.
        assert_eq!(a.estimate(1_000, 900, 2.0), Some((1_000, 0)));
        // With a realistic spread the start estimate deducts enc_ms.
        assert_eq!(
            a.estimate(1_001_000, 900_900, 2.0),
            Some((901_000, 899_000))
        );
        assert_eq!(a.estimate_start(1_001_000, 900_900, 2.0), Some(899_000));
    }

    #[test]
    fn offset_is_the_running_minimum_of_the_difference() {
        let mut a = NativeClockAligner::new();
        assert_eq!(a.update(1_000, 0), 1_000);
        // A smaller difference wins.
        assert_eq!(a.update(2_000, 1_500), 500);
        assert_eq!(a.offset_us(), Some(500));
        // A larger one does not raise the offset again.
        assert_eq!(a.update(9_000, 1_000), 500);
        assert_eq!(a.offset_us(), Some(500));
        // An even smaller one lowers it.
        assert_eq!(a.update(10_000, 9_800), 200);
        assert_eq!(a.offset_us(), Some(200));
    }

    #[test]
    fn offset_may_be_negative() {
        let mut a = NativeClockAligner::new();
        assert_eq!(a.update(1_000, 5_000), -4_000);
        assert_eq!(a.offset_us(), Some(-4_000));
        // t_out + offset clamps at zero.
        assert_eq!(a.estimate_done(1_000, 5_000), Some(1_000));
        assert_eq!(a.estimate_done(10_000, 5_000), Some(1_000));
        assert_eq!(a.estimate_done(10_000, 15_000), Some(10_000));
    }

    #[test]
    fn done_estimate_is_capped_by_the_host_stamp() {
        let a = NativeClockAligner::with_offset(0);
        // offset 0, t_out larger than the stamp: capped at the stamp.
        assert_eq!(a.estimate_done(500, 900), Some(500));
        assert_eq!(a.estimate_done(500, 400), Some(400));
    }

    #[test]
    fn start_estimate_deducts_encode_time_and_saturates() {
        let mut a = NativeClockAligner::new();
        a.update(10_000, 9_000); // offset 1000
                                 // done = min(9000+1000, 10000) = 10000; enc 2.5 ms = 2500 us
        assert_eq!(a.estimate(10_000, 9_000, 2.5), Some((10_000, 7_500)));
        // Encoding longer than the available time saturates at zero.
        assert_eq!(a.estimate_start(10_000, 9_000, 50.0), Some(0));
        assert_eq!(a.estimate_start(1, 0, 1e12), Some(0));
    }

    #[test]
    fn estimates_are_non_decreasing_for_a_normal_frame_sequence() {
        let mut a = NativeClockAligner::new();
        let mut last_done = 0;
        let mut last_start = 0;
        for k in 0..300u64 {
            let t_out = 50_000_000 + k * 8_333;
            // occasional jitter in arrival time; monotonic host clock
            let t_stamp = t_out + 1_500 + (k % 7) * 120;
            a.update(t_stamp, t_out);
            let (done, start) = a.estimate(t_stamp, t_out, 1.3).unwrap();
            assert!(done >= last_done, "done went backwards at {k}");
            assert!(start >= last_start, "start went backwards at {k}");
            assert!(done <= t_stamp);
            assert!(start <= done);
            last_done = done;
            last_start = start;
        }
        assert_eq!(a.offset_us(), Some(1_500));
    }

    #[test]
    fn update_returns_the_updated_offset() {
        let mut a = NativeClockAligner::new();
        assert_eq!(a.update(10, 0), 10);
        assert_eq!(a.update(20, 15), 5);
        assert_eq!(a.update(30, 0), 5);
        assert_eq!(a.offset_us(), Some(5));
    }

    #[test]
    fn reset_forgets_the_offset() {
        let mut a = NativeClockAligner::with_offset(5);
        assert_eq!(a.estimate_done(100, 0), Some(5));
        a.reset();
        assert_eq!(a.offset_us(), None);
        assert_eq!(a.estimate_done(100, 0), None);
    }

    #[test]
    fn enc_us_handles_edge_values() {
        assert_eq!(enc_us(0.0), 0);
        assert_eq!(enc_us(-1.0), 0);
        assert_eq!(enc_us(f64::NAN), 0);
        assert_eq!(enc_us(f64::INFINITY), 0);
        assert_eq!(enc_us(1.0), 1_000);
        assert_eq!(enc_us(1.234), 1_234);
        assert_eq!(enc_us(0.0001), 0);
        assert_eq!(enc_us(1e20), u64::MAX);
    }

    #[test]
    fn extreme_inputs_do_not_panic() {
        let mut a = NativeClockAligner::new();
        // u64::MAX stamp against zero t_out
        let _ = a.update(u64::MAX, 0);
        assert_eq!(a.offset_us(), Some(i64::MAX));
        let mut b = NativeClockAligner::new();
        let off = b.update(0, u64::MAX);
        assert_eq!(off, i64::MIN);
        assert_eq!(b.estimate_done(0, u64::MAX), Some(0));
        // The offset is clamped to i64::MIN, so t_out + offset stops at i64::MAX.
        assert_eq!(b.estimate_done(u64::MAX, u64::MAX), Some(i64::MAX as u64));
    }
}
