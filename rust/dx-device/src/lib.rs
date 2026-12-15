//! `dx-device` -- ADB subprocess management, device discovery, reverse mappings,
//! APK install/update checks and USB/HDC diagnostics.
//!
//! Stage 2 ("device management") implements the device layer on top of
//! `dx-core`: timeout/cancel-safe adb subprocess transport, device discovery,
//! screen orientation/size parsing, own-port reverse mappings, a safe APK
//! ZIP/AXML reader with install/update decisions, PowerShell-based read-only
//! diagnostics and a `dx-app device` CLI for verification. The legacy Python
//! host remains the shipped application until stage 10.

pub mod adb;
pub mod apk;
pub mod devices;
pub mod diagnose;
pub mod locator;
pub mod messages;
pub mod powershell;
pub mod prepare;
pub mod process;
pub mod reverse;
pub mod screen;
pub mod transport;

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "ADB subprocess management (timeout/cancel/kill), device discovery, orientation and physical size, reverse management, APK version/install/update checks and USB/HDC diagnostics.";

/// Workspace version, inherited from `[workspace.package]` through `dx-core`.
pub const VERSION: &str = dx_core::VERSION;

/// Video reverse/streaming port (frozen).
pub const HOST_PORT: u16 = 27183;

/// Touch-input reverse port (frozen).
pub const INPUT_PORT: u16 = 27184;

/// Huawei hdc bridge port that conflicts with adb.
pub const HDC_PORT: u16 = 8710;

/// Default Android package name.
pub const DEFAULT_PACKAGE: &str = "com.droidextend";

/// Default Android launcher component.
pub const DEFAULT_COMPONENT: &str = "com.droidextend/.MainActivity";

/// Default timeout for adb commands that do not specify their own.
pub const DEFAULT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// USB driver documentation link used in diagnostics.
pub const DRIVER_URL: &str = "https://developer.android.com/studio/run/win-usb";

/// Huawei troubleshooting documentation link used by the hint block.
pub const HUAWEI_DOC_URL: &str =
    "https://github.com/Blank2007/DroidExtend/blob/main/docs/HUAWEI.md";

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
        assert_eq!(CRATE_NAME, "dx-device");
    }

    #[test]
    fn version_matches_package_and_core() {
        assert_eq!(version(), VERSION);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        assert_eq!(VERSION, dx_core::VERSION);
    }

    #[test]
    fn responsibility_and_ports_are_frozen() {
        assert!(!RESPONSIBILITY.trim().is_empty());
        assert_eq!(HOST_PORT, 27183);
        assert_eq!(INPUT_PORT, 27184);
        assert_eq!(HDC_PORT, 8710);
        assert_eq!(DEFAULT_PACKAGE, "com.droidextend");
        assert_eq!(DEFAULT_COMPONENT, "com.droidextend/.MainActivity");
    }
}
