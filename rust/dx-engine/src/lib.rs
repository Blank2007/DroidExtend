//! DroidExtend Engine process (stage 4 of the dual-process split).
//!
//! The Engine owns the business services (devices, display, projection,
//! settings, updates, announcements, diagnostics) and exposes them to a UI
//! process through the `dx-ipc` server. It carries no WebView, front-end page,
//! window or tray dependency: those stay in the UI process (`DroidExtend.exe`).
//!
//! The service layer is shaped so that stage 5 can swap the UI side to IPC
//! without changing any business crate: each service validates arguments,
//! orchestrates the existing crates (dx-device, dx-display, dx-session,
//! dx-media, dx-input, dx-update, dx-core) and returns protocol DTOs.
//!
//! Threading model: the Engine itself is synchronous. The IPC server thread
//! accepts connections and dispatches requests on per-connection threads;
//! short requests run inline, long tasks run on spawned worker threads and
//! report progress through the task table and the event hub.
//!
//! # Example
//!
//! ```no_run
//! use dx_core::paths::PathResolver;
//! use dx_engine::engine::Engine;
//!
//! let engine = Engine::new(PathResolver::from_process());
//! engine.mark_ready();
//! ```
//!
//! # Linking
//!
//! The Engine intentionally does not link `dx-shell`: the UI-only crate pulls
//! WebView2 and the tray stack, which must not enter the Engine dependency
//! tree (stage 4 acceptance).

#![allow(unsafe_code)]
#![recursion_limit = "512"]

pub mod app;
pub mod cli;
pub mod engine;
pub mod events;
pub mod instance;
pub mod logs;
pub mod server;
pub mod services;
pub mod tasks;
pub mod wireless;

#[cfg(test)]
mod tests;

/// Crate name used by contract tests (mirrors the other dx-* crates).
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Short description of the crate's responsibility.
pub const RESPONSIBILITY: &str = "DroidExtend Engine process: application service layer over the business crates, IPC server and engine entry point";

/// Engine version reported in `HelloAck` and `EngineStatus`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Protocol version implemented by this Engine (major, minor).
pub const PROTOCOL_VERSION: (u16, u16) = (
    dx_engine_protocol::PROTOCOL_MAJOR,
    dx_engine_protocol::PROTOCOL_MINOR,
);

/// Protocol version as `MAJOR.MINOR` (for example `1.0`), as printed by
/// `--version` and recorded in diagnostics.
#[must_use]
pub fn protocol_version_string() -> String {
    format!("{}.{}", PROTOCOL_VERSION.0, PROTOCOL_VERSION.1)
}

/// Application version, protocol version and build commit in one line (the
/// suffix shared by both executables' `--version` output).
#[must_use]
pub fn version_suffix() -> String {
    format!(
        "protocol {}, commit {}, stage {}: {}",
        protocol_version_string(),
        dx_core::BUILD_COMMIT,
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )
}

/// `--version` line of the Engine CLI (also printed when the UI executable
/// forwards `--version` to the Engine).
#[must_use]
pub fn cli_version_line() -> String {
    format!("DroidExtend {} ({})", VERSION, version_suffix())
}

/// `--version` line of the Engine daemon binary (`DroidExtend.Engine.exe`).
#[must_use]
pub fn engine_version_line() -> String {
    format!("DroidExtend Engine {} ({})", VERSION, version_suffix())
}
