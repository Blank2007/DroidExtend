//! dx-app -- UI entry point (`DroidExtend.exe`) of the DroidExtend dual-process
//! host rewrite.
//!
//! Stage 5: the UI process owns only the window/WebView2 shell and a thin
//! launcher. `gui` (and the implicit GUI invocation issued by shortcuts and
//! autostart entries) runs the window host against a separate Engine process
//! over `dx-ipc`; the hidden `notify` helper and the `--fix-display` elevation
//! gate stay local; every other CLI invocation is forwarded verbatim to the
//! same-directory Engine executable.

#![recursion_limit = "512"]

pub mod cli;

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "UI entry point (DroidExtend.exe): GUI launcher, hidden notify helper and transparent forwarding of CLI commands to the Engine executable.";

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
