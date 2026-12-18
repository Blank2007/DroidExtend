//! `dx-input` -- touch reverse-control listener, 9-byte framing, gesture state machine,
//! authentication handshake, mouse injection and desktop coordinate mapping.
//!
//! The crate owns the loopback listener on `127.0.0.1:27184` ([`TouchServer`]),
//! the wire-level auth extension (`AUTH = 7`, see [`auth`]), the mouse injection
//! abstraction ([`injector`]) and the Win32 FFI layer ([`win32`], the only module
//! allowed to use `unsafe`).
//!
//! Stage 6 (frozen contract): the public API in this crate is fixed; see
//! `tools/tmp/stage6-contract.md`. Touch framing, MOVE folding, gesture and
//! double-click detection, scroll accumulation and notice decoding live in
//! `dx-protocol::touch`; this crate adds auth, mapping, injection and lifecycle.
//!
//! ## Compatibility note (Strict mode vs. old 2.4.9 APK)
//!
//! An old 2.4.9 phone APK does not know about the AUTH record. In `Strict` mode
//! the server still writes the 9-byte challenge; the old client ignores those
//! bytes and sends its first `DOWN`, which the server rejects with
//! `触摸认证失败: {addr}` and closes. The old `InputClient` then reconnects about
//! every 700 ms, so after `auth_fail_threshold` failures within `auth_window` the
//! rate limiter pauses accepting connections for `auth_cooldown` and logs
//! `触摸认证失败次数过多，暂停接受连接 10 秒`. Use `Compat` for legacy phones.

pub mod auth;
pub mod injector;
pub mod server;
pub mod types;
pub mod win32;

pub use auth::{AuthMode, AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_RESPONSE_X_BASE, AUTH_VERSION};
pub use dx_protocol::touch::{ScreenRect, INPUT_PORT};
pub use injector::{null_injector, recording_injector, InjectRecord, MouseInjector};
pub use server::TouchServer;
pub use types::{
    InjectMode, LogSink, NoticeHook, NoticeKind, PhoneNotice, TouchConfig, TouchServerStats,
};

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Touch reverse-control listener on port 27184, single active connection, 9-byte framing and MOVE folding, gesture/double-click state machine, mouse injection and desktop mapping.";

/// Workspace version, inherited from `[workspace.package]` through `dx-core`.
pub const VERSION: &str = dx_core::VERSION;

/// Returns the workspace version shared by every crate.
#[must_use]
pub fn version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_cargo() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
        assert_eq!(CRATE_NAME, "dx-input");
    }

    #[test]
    fn version_matches_package_and_core() {
        assert_eq!(version(), VERSION);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        assert_eq!(VERSION, dx_core::VERSION);
    }

    #[test]
    fn responsibility_is_not_empty() {
        assert!(!RESPONSIBILITY.trim().is_empty());
    }

    #[test]
    fn reexports_are_reachable() {
        let _ = INPUT_PORT;
        let _ = AUTH_ACTION;
        let _ = AUTH_CHALLENGE_X;
        let _ = AUTH_RESPONSE_X_BASE;
        let _ = AUTH_VERSION;
        let _: AuthMode = AuthMode::default();
        let _: InjectMode = InjectMode::default();
        let _: TouchConfig = TouchConfig::default();
        let _: TouchServerStats = TouchServerStats::default();
        let log: LogSink = std::sync::Arc::new(|_line: &str| {});
        let null = null_injector(std::sync::Arc::clone(&log), 500, None);
        let _ = null.held_for();
        let (recording, records) = recording_injector(log, 500, None);
        let _ = recording.held_for();
        let _ = records.lock().map(|guard| guard.len());
        let _ = InjectRecord {
            flags: 0,
            dx: 0,
            dy: 0,
            data: 0,
        };
        let _ = NoticeKind::ScreenOff;
        let _ = TouchServer::new;
        let _ = ScreenRect::new(0, 0, 1, 1);
    }
}
