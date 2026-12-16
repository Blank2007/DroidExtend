//! Protocol error types shared by `dx-protocol` modules.
//!
//! The [`std::fmt::Display`] strings reproduce the literal error texts of the
//! Android client (`StreamClient`) and the Python reference model in
//! `tests/test_protocol_vectors.py`, so tests can assert on `to_string()` or on
//! [`ProtocolError::kind`] for the `bad_stream_vectors`.

use std::fmt;

/// Protocol error shared by every codec in `dx-protocol`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// Handshake magic was neither `DXS3` nor `DXS2`.
    ///
    /// `detail` holds the four received bytes decoded as latin-1; `Display`
    /// renders `bad handshake {detail}` like the phone's `IOException`.
    BadHandshake {
        /// Raw magic bytes decoded as latin-1.
        detail: String,
    },
    /// Input ended before a fixed-size handshake or frame header field.
    ///
    /// `needed` is the total byte count required to finish the field and `got`
    /// is the total input length available. `Display` is `eof`, matching the
    /// phone's custom `readIntLE` EOF classification.
    Truncated {
        /// Total bytes required to finish the field.
        needed: usize,
        /// Total bytes available in the input.
        got: usize,
    },
    /// Frame length outside `1..=MAX_UNIT`.
    ///
    /// The value is the signed 32-bit length as the phone reads it (for
    /// example `-1` for `0xFFFFFFFF`). `Display` renders `bad frame length {n}`.
    BadFrameLength(i64),
    /// Input ended at a frame boundary (nothing left to read).
    ///
    /// `Display` is `eof`.
    Eof,
    /// Input ended in the middle of a length-prefixed note or frame payload.
    ///
    /// Mirrors the Java `EOFException` raised by `readFully`; `Display` is
    /// `EOFException`.
    EofException,
    /// Malformed or semantically invalid input.
    ///
    /// `Display` is the message itself.
    InvalidInput(String),
}

/// Protocol result alias.
pub type ProtocolResult<T> = Result<T, ProtocolError>;

impl ProtocolError {
    /// Stable error-kind name used by the `bad_stream_vectors` (`error_kind`).
    ///
    /// `Truncated` shares the `eof` kind with `Eof` because both render as
    /// `eof`; `EofException` is the distinct Java `EOFException`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadHandshake { .. } => "bad_handshake",
            Self::Truncated { .. } | Self::Eof => "eof",
            Self::BadFrameLength(_) => "bad_frame_length",
            Self::EofException => "eof_exception",
            Self::InvalidInput(_) => "invalid_input",
        }
    }

    /// Returns `true` when the error means the input ended early (`Eof`,
    /// `Truncated` or `EofException`).
    #[must_use]
    pub fn is_eof(&self) -> bool {
        matches!(
            self,
            Self::Truncated { .. } | Self::Eof | Self::EofException
        )
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadHandshake { detail } => write!(f, "bad handshake {detail}"),
            Self::Truncated { .. } | Self::Eof => f.write_str("eof"),
            Self::BadFrameLength(len) => write!(f, "bad frame length {len}"),
            Self::EofException => f.write_str("EOFException"),
            Self::InvalidInput(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for ProtocolError {}
