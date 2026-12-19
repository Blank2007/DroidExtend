//! dx-app -- entry point, command-line handling and composition root of the
//! DroidExtend host rewrite.
//!
//! Stage 1 provides the minimal executable that exercises the dx-core
//! foundation: schema v1 settings loading/saving, legacy settings and old
//! data-directory migration, corruption recovery, logging, clocks and version
//! reporting. The GUI, single-instance guard, --fix-display mode and full
//! startup composition arrive in later stages; see the audit report (docs/,
//! section 9.1).

#![recursion_limit = "512"]

pub mod cli;
#[cfg(windows)]
pub mod win;

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Application entry point and argument parsing, startup order, composition root, lightweight --fix-display binary, logging and exception fallback.";

/// Workspace version, inherited from [workspace.package] through dx-core.
pub const VERSION: &str = dx_core::VERSION;

/// Returns the workspace version shared by every crate.
#[must_use]
pub fn version() -> &'static str {
    VERSION
}

/// One-line banner printed by the minimal stage 1 binary.
#[must_use]
pub fn banner() -> String {
    format!(
        "DroidExtend {} - stage {}: {} (dx-app)",
        VERSION,
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_cargo() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
        assert_eq!(CRATE_NAME, "dx-app");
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
    fn banner_mentions_version_stage_and_crate() {
        let text = banner();
        assert!(text.starts_with("DroidExtend "));
        assert!(text.contains(VERSION));
        assert!(text.contains(&format!("stage {}", dx_core::STAGE)));
        assert!(text.contains(dx_core::STAGE_NAME));
        assert!(text.ends_with("(dx-app)"));
    }
}
