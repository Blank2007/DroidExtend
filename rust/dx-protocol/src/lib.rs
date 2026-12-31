//! `dx-protocol` -- frozen DroidExtend wire protocol, uplink parsing and phone-side models.
//!
//! Stage 3 ports the protocol contract frozen in `docs/协议冻结清单.md` and
//! `docs/PROTOCOL_FREEZE.md`: the 27183 DXS3/DXS2 handshake and frame headers,
//! the DXH1/DXP1/DXU1/DXL1/DXK1 uplink lines, and the phone-side clock, latency
//! and touch/input arithmetic that the Android client implements. The crate has
//! no external dependencies; vector tests load `tests/fixtures/protocol/*.json`.

pub mod clock;
pub mod error;
pub mod frame;
pub mod secure;
pub mod touch;
pub mod uplink;
pub mod video;

pub use error::{ProtocolError, ProtocolResult};

/// DXS3 handshake magic.
pub const MAGIC_DXS3: &[u8; 4] = b"DXS3";
/// DXS2 handshake magic (no quality note).
pub const MAGIC_DXS2: &[u8; 4] = b"DXS2";
/// TCP port the host listens on for the video stream (and ADB reverse).
pub const HOST_PORT: u16 = 27183;
/// TCP port used by the touch input channel.
pub const INPUT_PORT: u16 = 27184;
/// Maximum accepted Annex-B access-unit payload (8 MiB).
pub const MAX_UNIT: usize = 8 * 1024 * 1024;
/// Fixed part of the DXS3/DXS2 handshake header (`<4sIIIQ>`).
pub const HEADER_SIZE: usize = 24;
/// Maximum UTF-8 note length in the DXS3 handshake.
pub const NOTE_MAX: usize = 255;
/// Frame header size (`<IQ>`).
pub const FRAME_HEADER_SIZE: usize = 12;
/// Host-side hello timeout (ms).
pub const HELLO_TIMEOUT_MS: u64 = 1600;
/// Host-side late-hello read timeout (ms).
pub const HELLO_LATE_MS: u64 = 3000;
/// Host-side normal uplink polling timeout (ms).
pub const UPLINK_POLL_MS: u64 = 500;
/// Maximum buffered uplink line length before the buffer is cleared.
pub const UPLINK_LINE_MAX: usize = 400;
/// Maximum bytes scanned while reading the initial hello line.
pub const HELLO_MAX: usize = 32;
/// Phone-to-host panel refresh greeting prefix.
pub const HELLO_MAGIC: &str = "DXH1";
/// Phone-to-host wireless video authentication prefix (`DXA1 <64 lowercase hex token>`).
/// Optional second line sent immediately after the `DXH1` hello line on wireless sessions;
/// USB sessions do not send it.
pub const AUTH_MAGIC: &str = "DXA1";
/// Maximum length in bytes of the `DXA1` line, including its terminating LF.
pub const AUTH_LINE_MAX: usize = 128;
/// Length in bytes of the token encoded as 64 lowercase hex characters by `DXA1`.
pub const AUTH_TOKEN_LEN: usize = 32;
/// Phone-to-host statistics prefix.
pub const UPLINK_MAGIC: &str = "DXU1";
/// Phone-to-host log text prefix.
pub const EVENT_MAGIC: &str = "DXL1";
/// Phone-to-host keyframe request prefix.
pub const KEYFRAME_MAGIC: &str = "DXK1";
/// Phone-to-host screen orientation prefix.
pub const PORTRAIT_MAGIC: &str = "DXP1";
