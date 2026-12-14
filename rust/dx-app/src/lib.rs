//! `dx-app` -- entry point, argument parsing, startup order and composition root
//! of the DroidExtend host rewrite.
//!
//! Stage 0 scaffold: the library exposes the crate identity and a placeholder
//! banner printed by the minimal binary. Argument parsing, the lightweight
//! `--fix-display` binary, startup ordering and logging/exception fallback
//! arrive in later stages; see the audit report (docs/, section 9.1).

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Application entry point and argument parsing, startup order, composition root, lightweight --fix-display binary, logging and exception fallback.";

/// Workspace version, inherited from `[workspace.package]` through `dx-core`.
pub const VERSION: &str = dx_core::VERSION;

/// Returns the workspace version shared by every crate.
#[must_use]
pub fn version() -> &'static str {
    VERSION
}

/// One-line banner printed by the stage 0 placeholder binary.
#[must_use]
pub fn banner() -> String {
    format!(
        "DroidExtend {} - stage {} scaffold (dx-app)",
        VERSION,
        dx_core::STAGE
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
        assert!(text.ends_with("(dx-app)"));
    }
}
