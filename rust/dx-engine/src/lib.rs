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
