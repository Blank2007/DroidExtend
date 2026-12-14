//! `dx-protocol` -- DXS3 video header, codec payload formats, 9-byte touch records and
//!
//! Stage 0 scaffold: this crate only records its identity and shares the
//! workspace version from `dx-core`. Protocol codecs, test vectors and compatibility tests arrive in stage 3.
//! See the audit report (docs/, section 9.1) for the migration plan.

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "DXS3 video header, DXH1/DXP1/DXU1/DXL1/DXK1 payload formats, 9-byte touch records, clock-drift helpers and protocol test vectors.";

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
        assert_eq!(CRATE_NAME, "dx-protocol");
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
