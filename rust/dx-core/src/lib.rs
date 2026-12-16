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

pub mod clock;
pub mod error;
pub mod i18n;
pub mod log;
pub mod notify;
pub mod paths;
pub mod settings;
pub mod version;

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

/// Current stage of the Rust rewrite (`3` = protocol and session).
pub const STAGE: u32 = 3;

/// Short, machine-readable name of the current stage.
pub const STAGE_NAME: &str = "protocol-and-session";

/// One-sentence summary of what the current stage covers.
pub const STAGE_SUMMARY: &str = "Stage 3: protocol and session; dx-protocol ports the frozen DXS3/DXS2 handshake, frame headers, uplink parsing, phone clock, latency and touch/input models against all test vectors, and dx-session implements the single-writer stream server with independent read/write timeouts, the explicit session state machine, keep-link reconnection, capture watchdog and a dx-app session/proto CLI for verification; the release pipeline is untouched.";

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
    fn stage_constants_describe_stage_three() {
        assert_eq!(STAGE, 3);
        assert_eq!(STAGE_NAME, "protocol-and-session");
        assert!(!STAGE_SUMMARY.trim().is_empty());
    }

    #[test]
    fn responsibility_is_not_empty() {
        assert!(!RESPONSIBILITY.trim().is_empty());
    }
}
