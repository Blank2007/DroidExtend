//! `dx-input` -- touch reverse-control listener, 9-byte framing, gesture state machine,
//!
//! Stage 0 scaffold: this crate only records its identity and shares the
//! workspace version from `dx-core`. Touch framing, gesture state machine, injection and coordinate mapping arrive in stage 6.
//! See the audit report (docs/, section 9.1) for the migration plan.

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
}
