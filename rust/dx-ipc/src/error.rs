//! Transport-level IPC error type.

use std::fmt;

use dx_engine_protocol::ProtocolError;

/// Error returned by the IPC transport, connection or client helpers.
#[derive(Debug)]
pub enum IpcError {
    /// OS-level I/O failure with a short context label.
    Io {
        /// What was being attempted, e.g. `"read frame"`.
        context: &'static str,
        /// Human-readable OS error text.
        message: String,
    },
    /// The peer closed the pipe, the connection was shut down, or the
    /// connection is no longer usable.
    Disconnected,
    /// A request did not receive a response within its timeout.
    Timeout {
        /// Request id that timed out.
        request_id: u64,
        /// Timeout that elapsed, in milliseconds.
        after_ms: u64,
    },
    /// Opening the pipe as a client did not succeed within `connect_timeout`.
    ConnectTimeout {
        /// Pipe name that was being opened.
        pipe_name: String,
        /// Time budget that elapsed, in milliseconds.
        after_ms: u64,
    },
    /// A frame is larger than the configured `max_frame_bytes`.
    FrameTooLarge {
        /// Frame payload length announced by the peer or produced locally.
        len: usize,
        /// Configured maximum payload length.
        max: usize,
    },
    /// Frame bytes could not be parsed as a protocol envelope.
    InvalidFrame(String),
    /// The peer violated the protocol (invalid envelope, wrong message kind
    /// for its role, undecodable payload, ...).
    Protocol(ProtocolError),
    /// A valid error response returned by the peer for a specific request.
    Remote(ProtocolError),
    /// Named-pipe creation, naming or security-descriptor failure.
    Pipe(String),
    /// The peer process could not be verified as the current user.
    PeerRejected(String),
    /// Too many in-flight requests on this connection.
    PendingFull {
        /// Configured maximum number of pending requests.
        max: usize,
    },
    /// Invalid configuration or limits.
    InvalidConfig(String),
}

impl IpcError {
    /// Whether this error means the connection is gone.
    #[must_use]
    pub fn is_disconnected(&self) -> bool {
        matches!(self, Self::Disconnected)
    }

    /// Whether this error is a request timeout.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Timeout { .. } | Self::ConnectTimeout { .. })
    }
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, message } => write!(f, "ipc io error ({context}): {message}"),
            Self::Disconnected => f.write_str("ipc connection closed"),
            Self::Timeout {
                request_id,
                after_ms,
            } => write!(
                f,
                "request {request_id} timed out after {after_ms} ms waiting for the Engine"
            ),
            Self::ConnectTimeout {
                pipe_name,
                after_ms,
            } => write!(f, "opening pipe {pipe_name} timed out after {after_ms} ms"),
            Self::FrameTooLarge { len, max } => write!(
                f,
                "frame of {len} bytes exceeds the configured maximum of {max} bytes"
            ),
            Self::InvalidFrame(reason) => write!(f, "invalid ipc frame: {reason}"),
            Self::Protocol(error) => write!(f, "protocol error: {error}"),
            Self::Remote(error) => write!(f, "Engine error: {error}"),
            Self::Pipe(reason) => write!(f, "named pipe error: {reason}"),
            Self::PeerRejected(reason) => write!(f, "peer verification failed: {reason}"),
            Self::PendingFull { max } => {
                write!(f, "too many pending requests (limit {max})")
            }
            Self::InvalidConfig(reason) => write!(f, "invalid ipc configuration: {reason}"),
        }
    }
}

impl std::error::Error for IpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Protocol(error) | Self::Remote(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ProtocolError> for IpcError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_engine_protocol::ErrorCode;
    use std::error::Error as _;

    #[test]
    fn classification_and_display() {
        assert!(IpcError::Disconnected.is_disconnected());
        assert!(!IpcError::Disconnected.is_timeout());
        let timeout = IpcError::Timeout {
            request_id: 7,
            after_ms: 30_000,
        };
        assert!(timeout.is_timeout());
        assert!(timeout.to_string().contains("request 7"));
        let remote = IpcError::Remote(ProtocolError::not_found("no such task"));
        assert!(!remote.is_disconnected());
        assert!(remote.to_string().contains("Engine error"));
        assert_eq!(
            remote.source().map(|s| s.to_string()),
            Some(ProtocolError::not_found("no such task").to_string())
        );
        let too_large = IpcError::FrameTooLarge { len: 100, max: 50 };
        assert!(too_large.to_string().contains("100"));
        assert!(!IpcError::from(ProtocolError::not_found("x")).is_disconnected());
        let _ = ErrorCode::NotFound;
    }
}
