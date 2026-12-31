//! `dx-core` -- shared foundation of the DroidExtend Rust rewrite.
//!
//! Stage 1 ("workspace and application skeleton") implemented the foundation
//! that later crates build on: explicit schema v1 settings with legacy
//! migration, backup and corruption recovery, paths and data-directory
//! migration, logging with rotation, clocks, error types, version/i18n basics
//! and notification types. Stage 2 ("device management") added `dx-device`.
//! Stage 3 ("protocol and session") adds `dx-protocol` (wire format, uplink
//! parsing, phone clock/touch models) and `dx-session` (stream server, session
//! supervisor, keep-link and capture watchdog). The release pipeline is
//! untouched; see the audit report (docs/, section 9.1) and ADR-001/007/012.
//!
//! The workspace version comes from `[workspace.package]` in the root
//! `Cargo.toml` and is inherited through `version.workspace = true`; every
//! other crate re-exports [`VERSION`], so there is a single version source.

pub mod bridge;
pub mod clock;
pub mod close;
pub mod crypto;
pub mod error;
pub mod i18n;
#[cfg(windows)]
pub mod job;
pub mod log;
pub mod notify;
pub mod paths;
pub mod random;
#[cfg(windows)]
pub mod session;
pub mod settings;
pub mod theme;
pub mod version;
#[cfg(windows)]
pub mod win;

pub use bridge::{GuiOptions, HostBackend};
pub use error::{DxError, Result};

/// Re-export of `serde_json` so downstream crates can serialize reports without
/// adding another dependency entry.
pub use serde_json;

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Shared foundation: config schema/version/migration, paths and data directory, logging, clock, error types, version/i18n basics and notification types.";

/// Workspace version, inherited from `[workspace.package]`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Git commit the binary was built from (`unknown` when the build had no git
/// information). Injected by `dx-core/build.rs` from `DX_BUILD_COMMIT` or
/// `git rev-parse --short=12 HEAD`; printed by both executables' `--version`.
pub const BUILD_COMMIT: &str = env!("DX_BUILD_COMMIT");

/// Current stage of the Rust rewrite (`7` = GUI and application integration).
pub const STAGE: u32 = 7;

/// Short, machine-readable name of the current stage.
pub const STAGE_NAME: &str = "gui-app-integration";

/// One-sentence summary of what the current stage covers.
pub const STAGE_SUMMARY: &str = "Stage 7: GUI and application integration; dx-shell hosts the native tao/wry window with a webview bridge, tray, single-instance guard, native theme and close state machine, while dx-app implements the headless-testable HostBackend (snapshot, logs, form settings, session/device/display orchestration, terms, reset and shutdown clean-up) for the embedded web UI.";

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
        assert_eq!(CRATE_NAME, "dx-core");
    }

    #[test]
    fn version_is_the_workspace_version() {
        assert_eq!(version(), VERSION);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        let major = VERSION.split('.').next().unwrap_or("");
        assert!(!major.is_empty());
        assert!(major.chars().all(|ch| ch.is_ascii_digit()));
    }

    #[test]
    fn build_commit_is_hex_or_unknown() {
        assert!(!BUILD_COMMIT.trim().is_empty());
        if BUILD_COMMIT != "unknown" {
            assert!(BUILD_COMMIT.len() <= 12, "commit: {BUILD_COMMIT}");
            assert!(
                BUILD_COMMIT.chars().all(|ch| ch.is_ascii_hexdigit()),
                "commit: {BUILD_COMMIT}"
            );
        }
    }

    #[test]
    fn stage_constants_describe_stage_seven() {
        assert_eq!(STAGE, 7);
        assert_eq!(STAGE_NAME, "gui-app-integration");
        assert!(!STAGE_SUMMARY.trim().is_empty());
    }

    #[test]
    fn responsibility_is_not_empty() {
        assert!(!RESPONSIBILITY.trim().is_empty());
    }
}
