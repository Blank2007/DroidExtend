//! Bound defaults and configuration validation for the IPC layer.
//!
//! Every queue and table has an explicit, configurable upper bound; the
//! defaults below are the values used by the UI and Engine processes.

use std::time::Duration;

use crate::error::IpcError;

/// Default maximum frame payload in bytes (8 MiB, excluding the 4-byte prefix).
pub const DEFAULT_MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
/// Default maximum number of in-flight requests per connection.
pub const DEFAULT_MAX_PENDING_REQUESTS: usize = 64;
/// Default capacity of the client-side event queue.
pub const DEFAULT_MAX_EVENT_QUEUE: usize = 256;
/// Default maximum number of concurrent connections (one UI + one diagnostic).
pub const DEFAULT_MAX_CONNECTIONS: usize = 2;
/// Default depth of the bounded server-side inbound request queue.
pub const DEFAULT_MAX_INBOUND_REQUESTS: usize = 64;
/// Default request timeout (30 s); long-running work returns a `task_id`
/// and is followed through events instead of holding the request open.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Default time budget for opening the pipe (3 s).
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Hard cap for `max_connections`; `CreateNamedPipeW` accepts at most 254.
pub const MAX_CONNECTIONS_LIMIT: usize = 254;
/// Hard cap for `max_frame_bytes`; the length prefix is a `u32`.
pub const MAX_FRAME_BYTES_LIMIT: usize = u32::MAX as usize;

/// Explicit upper bounds for one IPC connection or listener.
///
/// Values are validated when a client or server is created so that an
/// unbounded queue or an oversized frame limit cannot be configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpcLimits {
    /// Largest accepted frame payload in bytes (the `u32` prefix is excluded).
    pub max_frame_bytes: usize,
    /// Maximum number of in-flight requests waiting for a response.
    pub max_pending_requests: usize,
    /// Capacity of the client-side event queue.
    pub max_event_queue: usize,
    /// Maximum number of concurrent connections accepted by a server.
    pub max_connections: usize,
    /// Capacity of the server-side inbound request queue.
    pub max_inbound_requests: usize,
    /// Default timeout for a request whose response does not arrive.
    pub request_timeout: Duration,
    /// Time budget for opening a named pipe as a client.
    pub connect_timeout: Duration,
}

impl Default for IpcLimits {
    fn default() -> Self {
        Self {
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
            max_pending_requests: DEFAULT_MAX_PENDING_REQUESTS,
            max_event_queue: DEFAULT_MAX_EVENT_QUEUE,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_inbound_requests: DEFAULT_MAX_INBOUND_REQUESTS,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
        }
    }
}

impl IpcLimits {
    /// Checks that every bound is inside its supported range.
    pub fn validate(&self) -> Result<(), IpcError> {
        if self.max_frame_bytes == 0 || self.max_frame_bytes > MAX_FRAME_BYTES_LIMIT {
            return Err(IpcError::InvalidConfig(format!(
                "max_frame_bytes must be 1..={MAX_FRAME_BYTES_LIMIT}, got {}",
                self.max_frame_bytes
            )));
        }
        if self.max_pending_requests == 0 {
            return Err(IpcError::InvalidConfig(
                "max_pending_requests must be at least 1".to_string(),
            ));
        }
        if self.max_event_queue == 0 {
            return Err(IpcError::InvalidConfig(
                "max_event_queue must be at least 1".to_string(),
            ));
        }
        if self.max_connections == 0 || self.max_connections > MAX_CONNECTIONS_LIMIT {
            return Err(IpcError::InvalidConfig(format!(
                "max_connections must be 1..={MAX_CONNECTIONS_LIMIT}, got {}",
                self.max_connections
            )));
        }
        if self.max_inbound_requests == 0 {
            return Err(IpcError::InvalidConfig(
                "max_inbound_requests must be at least 1".to_string(),
            ));
        }
        if self.request_timeout.is_zero() {
            return Err(IpcError::InvalidConfig(
                "request_timeout must be greater than zero".to_string(),
            ));
        }
        if self.connect_timeout.is_zero() {
            return Err(IpcError::InvalidConfig(
                "connect_timeout must be greater than zero".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_bounded_and_valid() {
        let limits = IpcLimits::default();
        assert_eq!(limits.max_frame_bytes, DEFAULT_MAX_FRAME_BYTES);
        assert_eq!(limits.max_pending_requests, 64);
        assert_eq!(limits.max_event_queue, 256);
        assert_eq!(limits.max_connections, 2);
        assert!(limits.validate().is_ok());
    }

    #[test]
    fn invalid_limits_are_rejected() {
        let limits = IpcLimits {
            max_frame_bytes: 0,
            ..IpcLimits::default()
        };
        assert!(matches!(limits.validate(), Err(IpcError::InvalidConfig(_))));
        let limits = IpcLimits {
            max_connections: MAX_CONNECTIONS_LIMIT + 1,
            ..IpcLimits::default()
        };
        assert!(matches!(limits.validate(), Err(IpcError::InvalidConfig(_))));
        let limits = IpcLimits {
            request_timeout: Duration::ZERO,
            ..IpcLimits::default()
        };
        assert!(matches!(limits.validate(), Err(IpcError::InvalidConfig(_))));
        let limits = IpcLimits {
            max_pending_requests: 0,
            ..IpcLimits::default()
        };
        assert!(matches!(limits.validate(), Err(IpcError::InvalidConfig(_))));
    }
}
