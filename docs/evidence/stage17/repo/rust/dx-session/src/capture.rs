//! Capture source trait and shared types.
//!
//! A [`CaptureSource`] hides whether frames come from the real encoder
//! pipeline (stage 4/5) or from the deterministic [`crate::replay`] source
//! used by tests and the CLI. The session supervisor only talks to this trait.

use std::time::Duration;

use crate::AccessUnit;

/// Description returned by [`CaptureSource::start`] when capture begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureStarted {
    /// Backend that actually started (for example `native`, `gdigrab` or `replay`).
    pub backend: String,
    /// Encoded frame width in pixels.
    pub width: u32,
    /// Encoded frame height in pixels.
    pub height: u32,
}

/// Monotonic counters reported by a capture source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CaptureStats {
    /// Access units produced since the capture started.
    pub frames: u64,
    /// Payload bytes produced since the capture started.
    pub bytes: u64,
    /// Frames dropped by the capture source itself.
    pub dropped: u64,
}

/// A source of encoded Annex-B access units for one streaming session.
///
/// Implementations must be safe to share between the supervisor thread (which
/// starts, stops and watches the source) and the pump thread (which calls
/// [`CaptureSource::get_units`]). All methods take `&self`; interior mutability
/// is expected.
pub trait CaptureSource: Send + Sync {
    /// Start (or restart) capture and begin producing access units.
    ///
    /// May be called repeatedly (the watchdog restarts a dead or stalled
    /// source). A successful return means the source will start producing.
    fn start(&self) -> dx_core::Result<CaptureStarted>;

    /// Update the target frame rate for the next [`CaptureSource::start`].
    ///
    /// Default implementations ignore the hint; sources that encode at a
    /// configurable rate apply it when restarted.
    fn set_target_fps(&self, _fps: u32) {}

    /// Collect access units produced since the last call.
    ///
    /// Waits at most `timeout` for the next unit. Returns an empty vector when
    /// the timeout expires, the source was stopped, or it is stalled.
    fn get_units(&self, timeout: Duration) -> Vec<AccessUnit>;

    /// Ask the encoder for a keyframe on the next picture.
    ///
    /// Returns `true` when the request was accepted; sources that cannot force
    /// a keyframe return `false`.
    fn request_idr(&self) -> bool;

    /// Whether the capture process has exited or failed fatally.
    fn dead(&self) -> bool;

    /// Whether the source has produced no picture for more than `limit`.
    fn stalled(&self, limit: Duration) -> bool;

    /// Whether the capture surface was lost (for example DXGI ACCESS_LOST).
    ///
    /// Used by the watchdog to add a troubleshooting hint to the log.
    fn access_lost(&self) -> bool {
        false
    }

    /// Tail of the capture process diagnostics (normally its stderr).
    ///
    /// The watchdog logs only the last non-empty line, prefixed with
    /// `  ffmpeg: `, when a capture loss is reported.
    fn error_tail(&self) -> String {
        String::new()
    }

    /// Current cumulative capture counters.
    fn stats(&self) -> CaptureStats;

    /// Name of the backend currently in use, if capture is running.
    fn backend_used(&self) -> Option<String>;

    /// GPU name that produced the frames, when the source knows it.
    fn gpu_used(&self) -> Option<String> {
        None
    }

    /// Stop capture and wake any thread blocked in [`CaptureSource::get_units`].
    ///
    /// Must be idempotent; a later [`CaptureSource::start`] starts fresh.
    fn stop(&self);
}
