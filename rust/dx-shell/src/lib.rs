//! `dx-shell` -- Win32 window and message loop, WebView2 hosting, embedded frontend, bridge
//!
//! Stage 0 scaffold: this crate only records its identity and shares the
//! workspace version from `dx-core`. Window hosting, WebView2, the bridge, tray and single-instance handling arrive in stage 7.
//! See the audit report (docs/, section 9.1) for the migration plan.

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Win32 window and message loop, WebView2 environment and controller, embedded frontend loading, typed bridge commands, title bar/DPI/theme, tray, single instance and shutdown hooks.";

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
        assert_eq!(CRATE_NAME, "dx-shell");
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
