//! `dx-session` -- stream server, session supervisor, keep-link and capture watchdog.
//!
//! Stage 3 implements the host-side streaming session contract: a single-writer
//! TCP server (`server`), an explicit session state machine with configurable
//! timings (`capture`, `state`, `watchdog`, `stats`, `note`, `keep_link`,
//! `session`), and a deterministic replay capture source (`replay`) used by the
//! `dx-app session` CLI and integration tests. Real capture and display
//! integration arrive in stages 4/5.

use std::sync::Arc;
use std::time::Duration;

pub mod capture;
pub mod keep_link;
pub mod media_source;
pub mod note;
pub mod replay;
pub mod server;
pub mod session;
pub mod state;
pub mod stats;
pub mod trace;
pub mod watchdog;

/// Host TCP port for the video stream.
pub const HOST_PORT: u16 = dx_protocol::HOST_PORT;
/// Host TCP port for touch input.
pub const INPUT_PORT: u16 = dx_protocol::INPUT_PORT;
/// Wait this long after session start before starting capture without a client.
pub const CAPTURE_BOOT_WAIT: Duration = Duration::from_secs(6);
/// Old hello grace used before choosing the capture frame rate (kept for parity).
pub const HELLO_GRACE: Duration = Duration::from_millis(2500);
/// Capture is considered stalled after this many seconds without data.
pub const STALL_LIMIT: Duration = Duration::from_millis(3000);
/// Minimum wait between capture recovery attempts.
pub const RECOVER_WAIT: Duration = Duration::from_millis(4000);
/// Interval between periodic stats lines.
pub const STATS_EVERY: Duration = Duration::from_millis(10000);
/// Stats are suppressed during the first seconds after start.
pub const STATS_QUIET: Duration = Duration::from_millis(12000);
/// After this time a low shown-fps report is no longer suppressed.
pub const STATS_LATE: Duration = Duration::from_millis(20000);
/// Keep-link retry interval while adb forwarding is missing.
pub const LINK_RETRY: Duration = Duration::from_millis(2000);
/// Keep-link retry interval after the link was restored once.
pub const LINK_RETRY_BACK: Duration = Duration::from_millis(6000);
/// Grace period before keep-link repairs a link that was never connected.
pub const LINK_FIRST_GRACE: Duration = Duration::from_millis(3000);
/// Minimum interval between keyframe requests forwarded to the capture source.
pub const KEYFRAME_MIN_INTERVAL: Duration = Duration::from_millis(2000);

/// Thread-safe log sink used by the session and by callbacks.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// One Annex-B access unit emitted by a capture source and sent to the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessUnit {
    /// Annex-B access unit payload (must be 1..=8 MiB on the wire).
    pub data: Vec<u8>,
    /// Whether the unit contains a keyframe (IDR/IRAP).
    pub keyframe: bool,
    /// Host timestamp in microseconds attached to the frame header.
    pub stamp_us: u64,
}

impl AccessUnit {
    /// Creates a new access unit.
    #[must_use]
    pub fn new(data: impl Into<Vec<u8>>, keyframe: bool, stamp_us: u64) -> Self {
        Self {
            data: data.into(),
            keyframe,
            stamp_us,
        }
    }
}
