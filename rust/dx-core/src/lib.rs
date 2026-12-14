//! `dx-core` -- shared foundation of the DroidExtend Rust rewrite.
//!
//! Stage 0 ("baseline and admission freeze") only exposes the workspace
//! identity constants: crate name, responsibility, version, current stage and
//! the stage summary. Configuration, paths, logging, clock, error types,
//! version/i18n basics and notification types are implemented starting in
//! stage 1; see the audit report (docs/, section 9.1).
//!
//! The workspace version comes from `[workspace.package]` in the root
//! `Cargo.toml` and is inherited through `version.workspace = true`; every
//! other crate re-exports [`VERSION`], so there is a single version source.

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Shared foundation: config schema/version/migration, paths and data directory, logging, clock, error types, version/i18n basics and notification types.";

/// Workspace version, inherited from `[workspace.package]`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Current stage of the Rust rewrite (`0` = baseline and admission freeze).
pub const STAGE: u32 = 0;

/// Short, machine-readable name of the current stage.
pub const STAGE_NAME: &str = "baseline-and-freeze";

/// One-sentence summary of what the current stage covers.
pub const STAGE_SUMMARY: &str = "Stage 0: baseline and admission freeze; the workspace is an empty shell, no replacement code is written, and the release pipeline is untouched.";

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
    fn stage_constants_describe_stage_zero() {
        assert_eq!(STAGE, 0);
        assert_eq!(STAGE_NAME, "baseline-and-freeze");
        assert!(!STAGE_SUMMARY.trim().is_empty());
    }

    #[test]
    fn responsibility_is_not_empty() {
        assert!(!RESPONSIBILITY.trim().is_empty());
    }
}
