//! Stage 7 — GUI and application integration for DroidExtend.
//!
//! `dx-shell` owns the native window (tao), the embedded WebView2 host (wry),
//! the `dx://localhost` asset protocol, the compatibility shim that maps the
//! page's `window.pywebview.api` calls onto the IPC bridge, the close/exit
//! state machine, the tray icon, the single-instance guard and the Windows
//! session (power-off) hooks. The transport-independent bridge pieces
//! (`bridge`, `close`, `theme`) live in `dx-core` and are re-exported here so
//! existing callers keep working. Stage 5 of the dual-process split adds
//! [`remote`], the Engine-backed host used when the window talks to a separate
//! Engine process over `dx-ipc` instead of an in-process backend.

#![allow(clippy::too_many_lines)]

pub use dx_core::bridge;
pub use dx_core::close;
pub use dx_core::theme;

pub mod assets;
#[cfg(windows)]
pub mod gui;
#[cfg(windows)]
pub mod icon;
#[cfg(windows)]
pub mod remote;
#[cfg(windows)]
pub mod single;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod winhook;

pub use bridge::{
    ActName, ActOutcome, ActReply, Appearance, BridgeError, CloseAction, HostBackend, OpenDirKind,
    Request, ShutdownReason, ThemePreference, UiEvent, WindowGeometry, ACT_NAMES, E_BAD_ARGS,
    E_BAD_JSON, E_BUSY, E_CANCELLED, E_ENGINE, E_FORBIDDEN, E_INTERNAL, E_IO, E_UNIMPLEMENTED,
    E_UNKNOWN_ACT, E_UNKNOWN_METHOD, MAX_PAYLOAD_BYTES, SET_FIELD_NAMES,
};
pub use close::{CloseDecision, CloseMachine, CloseState, DEFAULT_ASK_TIMEOUT_MS};
pub use dx_core::GuiOptions;
#[cfg(windows)]
pub use remote::{EngineLink, EngineState};
#[cfg(windows)]
pub use tray::{show_balloon, show_transient_balloon};

use std::fmt;

/// Stage number owned by this crate.
pub const STAGE: u32 = 7;
/// Machine-readable stage name.
pub const STAGE_NAME: &str = "gui-app-integration";
/// One-line stage summary shown in diagnostics.
pub const STAGE_SUMMARY: &str =
    "Stage 7: native Window + WebView2 host, 28-act bridge, tray, single instance, close/exit/power hooks";

/// Native window title.
pub const WINDOW_TITLE: &str = "DroidExtend";
/// Default logical inner size `(width, height)`.
pub const DEFAULT_WINDOW_SIZE: (f64, f64) = (1000.0, 640.0);
/// Minimum logical inner size `(width, height)`.
pub const MIN_WINDOW_SIZE: (f64, f64) = (880.0, 600.0);

/// Shell startup / runtime failure.
#[derive(Debug)]
pub enum ShellError {
    /// The window or event loop could not be created.
    Window(String),
    /// WebView2 failed to initialise (missing runtime, bad data dir, ...).
    WebView(String),
    /// Single-instance mutex or session hook failure.
    System(String),
    /// IO failure (data directory, ...).
    Io(std::io::Error),
    /// The current platform is not supported.
    Unsupported(String),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window(m) => write!(f, "窗口创建失败：{m}"),
            Self::WebView(m) => write!(f, "WebView2 初始化失败：{m}"),
            Self::System(m) => write!(f, "系统调用失败：{m}"),
            Self::Io(e) => write!(f, "文件操作失败：{e}"),
            Self::Unsupported(m) => write!(f, "不支持的平台：{m}"),
        }
    }
}

impl std::error::Error for ShellError {}

impl From<std::io::Error> for ShellError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<dx_core::DxError> for ShellError {
    fn from(value: dx_core::DxError) -> Self {
        Self::System(value.to_string())
    }
}

/// Runs the native shell until the user exits (or the session ends).
///
/// Must be called on the main thread. Returns the process exit code (`0` on a
/// normal exit, including when another instance is already running and was
/// brought to the foreground).
#[cfg(windows)]
pub fn run_gui(options: GuiOptions, backend: Box<dyn HostBackend>) -> Result<i32, ShellError> {
    gui::run(options, backend)
}

/// Runs the native shell against a separate Engine process over IPC.
///
/// This is the stage 5 entry used by the real `DroidExtend.exe gui` launcher:
/// the page, the bridge acts and the shutdown flow all travel through
/// [`EngineLink`]; the shell only keeps the window, tray, theme and close
/// state machine.
#[cfg(windows)]
pub fn run_gui_remote(
    options: GuiOptions,
    link: std::sync::Arc<EngineLink>,
) -> Result<i32, ShellError> {
    gui::run_remote(options, link)
}

/// Non-Windows stub: the GUI host requires Win32 and WebView2.
#[cfg(not(windows))]
/// Runs the native shell (unsupported on this platform).
pub fn run_gui(_options: GuiOptions, _backend: Box<dyn HostBackend>) -> Result<i32, ShellError> {
    Err(ShellError::Unsupported(
        "dx-shell GUI requires Windows".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_constants() {
        assert_eq!(STAGE, 7);
        assert_eq!(STAGE_NAME, "gui-app-integration");
        assert_eq!(WINDOW_TITLE, "DroidExtend");
        assert!(
            DEFAULT_WINDOW_SIZE.0 > MIN_WINDOW_SIZE.0 && DEFAULT_WINDOW_SIZE.1 > MIN_WINDOW_SIZE.1
        );
    }

    #[test]
    fn error_display_is_human_readable() {
        let e = ShellError::WebView("boom".into());
        assert!(e.to_string().contains("WebView2"));
    }
}
