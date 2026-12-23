//! Windows Named Pipe IPC between the DroidExtend UI process and the Engine
//! process.
//!
//! - [`client`]: [`IpcClient`] connects to the Engine pipe, multiplexes
//!   requests by `request_id`, delivers sequenced events and reconnects.
//! - [`server`]: [`IpcServer`] binds the per-user pipe, verifies peers and
//!   hands out server-side [`Connection`]s.
//! - [`framing`]: `u32` little-endian length prefix + UTF-8 JSON envelope, with
//!   an 8 MiB default frame limit.
//! - [`pending`]: bounded in-flight request table with timeout and fail-all.
//! - [`events`]: bounded event queue with per-class coalescing, dropping and
//!   backpressure.
//! - [`transport`]: raw Win32 Named Pipe transport, SID-only DACL and
//!   process-id/token-SID peer verification.
//! - [`connection`]: reader thread and connection state shared by both ends.
//! - [`limits`]: configurable limits and timeouts.

#[cfg(not(windows))]
compile_error!("dx-ipc implements the Windows Named Pipe transport and only builds on Windows");

pub mod client;
pub mod connection;
pub mod error;
pub mod events;
pub mod framing;
pub mod limits;
pub mod pending;
pub mod server;
pub mod transport;

pub use client::{ClientConfig, IpcClient};
pub use connection::{Connection, InboundQueue, InboundRequest, IpcStats, LogFn, Transport};
pub use error::IpcError;
pub use events::{EventFrame, EventQueue, EventQueueStats, PushOutcome};
pub use framing::{encode_envelope, write_envelope, FrameReader, LENGTH_PREFIX_BYTES};
pub use limits::{
    IpcLimits, DEFAULT_CONNECT_TIMEOUT, DEFAULT_MAX_CONNECTIONS, DEFAULT_MAX_EVENT_QUEUE,
    DEFAULT_MAX_FRAME_BYTES, DEFAULT_MAX_INBOUND_REQUESTS, DEFAULT_MAX_PENDING_REQUESTS,
    DEFAULT_REQUEST_TIMEOUT,
};
pub use pending::{PendingTable, PendingWaiter};
pub use server::{IpcServer, ServerConfig, ServerStats};
pub use transport::{
    client_peer, connect_named_pipe, current_user_sid, default_pipe_name, server_peer,
    validate_pipe_name, PeerInfo, PipeListener, PipeStream,
};

/// Crate name used by workspace self-description checks.
pub const CRATE_NAME: &str = "dx-ipc";

/// One-line responsibility of this crate.
pub const RESPONSIBILITY: &str = "Windows Named Pipe IPC: framing, client/server, pending requests, bounded event queues, timeouts, peer verification and reconnect for UI <-> Engine";

/// Crate version, matching the workspace version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_self_description() {
        assert_eq!(CRATE_NAME, "dx-ipc");
        assert!(!RESPONSIBILITY.trim().is_empty());
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn default_limits_are_sane() {
        let limits = IpcLimits::default();
        assert_eq!(limits.max_frame_bytes, 8 * 1024 * 1024);
        assert_eq!(limits.max_pending_requests, 64);
        assert_eq!(limits.max_event_queue, 256);
        assert_eq!(limits.max_connections, 2);
        assert_eq!(limits.max_inbound_requests, 64);
        assert_eq!(limits.request_timeout, Duration::from_secs(30));
        assert_eq!(limits.connect_timeout, Duration::from_secs(3));
        limits.validate().expect("default limits valid");
    }

    use std::time::Duration;
}
