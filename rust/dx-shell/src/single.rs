//! Single-instance guard via a named Win32 mutex.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use crate::ShellError;

/// Default mutex name (`Local\` = per logon session).
pub const SINGLE_INSTANCE_NAME: &str = "Local\\DroidExtend.SingleInstance";
/// Named auto-reset event used by a second launch to ask the primary instance
/// to show its window.
///
/// A non-elevated second instance cannot call `ShowWindow` on the elevated
/// primary window (UIPI silently denies it), but both processes run as the same
/// user and can open the same kernel event. The primary waits on the event and
/// raises its own window from inside its own (elevated) process.
pub const ACTIVATE_EVENT_NAME: &str = "Local\\DroidExtend.Activate";
/// Test-only environment override that suffixes both the mutex and the
/// activation event name. Automation uses it to launch a second copy next to
/// an installed instance that is already running (for example while verifying
/// a fix on the same machine). Unset in normal use.
pub const INSTANCE_SUFFIX_ENV: &str = "DX_INSTANCE_SUFFIX";

const ERROR_ALREADY_EXISTS: u32 = 183;
const ERROR_ACCESS_DENIED: u32 = 5;
const SYNCHRONIZE: u32 = 0x0010_0000;
const EVENT_MODIFY_STATE: u32 = 0x0002;
const ASFW_ANY: u32 = u32::MAX;
const WAIT_OBJECT_0: u32 = 0;
const SW_RESTORE: i32 = 9;
const SW_SHOW: i32 = 5;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> isize;
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn CreateEventW(
        attrs: *const c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> isize;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn SetEvent(handle: isize) -> i32;
    fn WaitForSingleObject(handle: isize, timeout_ms: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
    fn GetCurrentProcessId() -> u32;
    fn Sleep(ms: u32);
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn suffixed(base: &str, raw: Option<&str>) -> String {
    let clean: String = raw
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(32)
        .collect();
    if clean.is_empty() {
        base.to_string()
    } else {
        format!("{base}.{clean}")
    }
}

/// Mutex name used by this process (default name plus an optional test suffix).
#[must_use]
pub fn instance_name() -> String {
    suffixed(
        SINGLE_INSTANCE_NAME,
        std::env::var(INSTANCE_SUFFIX_ENV).ok().as_deref(),
    )
}

/// Activation event name used by this process (default plus optional test suffix).
#[must_use]
pub fn activate_event_name() -> String {
    suffixed(
        ACTIVATE_EVENT_NAME,
        std::env::var(INSTANCE_SUFFIX_ENV).ok().as_deref(),
    )
}

/// Owning handle to the single-instance mutex; released on drop.
#[derive(Debug)]
pub struct SingleInstance {
    handle: isize,
}

impl SingleInstance {
    /// Tries to become the primary instance under `name`.
    ///
    /// Returns `Ok(Some(guard))` when this process created the mutex and is the
    /// primary instance, `Ok(None)` when another instance already holds it.
    pub fn acquire(name: &str) -> Result<Option<Self>, ShellError> {
        let wname = wide(name);
        // SAFETY: `wname` is a valid NUL-terminated wide string for the call.
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wname.as_ptr()) };
        if handle == 0 {
            return Err(ShellError::System(format!(
                "CreateMutexW failed (err {})",
                last_error()
            )));
        }
        if last_error() == ERROR_ALREADY_EXISTS {
            // SAFETY: closing the handle we just opened.
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: handle is valid and owned by this guard.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

fn last_error() -> u32 {
    // SAFETY: GetLastError has no preconditions; must be called right after the
    // failing/querying call (no intervening Win32 calls in between).
    unsafe { GetLastError() }
}

/// Returns `true` when a mutex named `name` currently exists.
///
/// A mutex held by a process at a higher integrity level cannot be opened for
/// `SYNCHRONIZE`; `ERROR_ACCESS_DENIED` still proves that it exists.
#[must_use]
pub fn instance_running(name: &str) -> bool {
    let wname = wide(name);
    // SAFETY: `wname` is a valid NUL-terminated wide string for the call.
    let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, wname.as_ptr()) };
    if handle != 0 {
        // SAFETY: closing the handle we just opened.
        unsafe { CloseHandle(handle) };
        return true;
    }
    last_error() == ERROR_ACCESS_DENIED
}

/// Brings the existing `DroidExtend` window to the foreground (second launch).
///
/// Returns `true` when a window with `title` was found.
#[must_use]
pub fn activate_existing_window(title: &str) -> bool {
    let wtitle = wide(title);
    // SAFETY: valid NUL-terminated wide string.
    let hwnd = unsafe { FindWindowW(ptr::null(), wtitle.as_ptr()) };
    if hwnd == 0 {
        return false;
    }
    // SAFETY: hwnd is a window handle returned by FindWindowW; it may have
    // been destroyed concurrently, in which case the calls fail harmlessly.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        // Allow the foreground hand-off: the current process may set foreground.
        AllowSetForegroundWindow(GetCurrentProcessId());
        SetForegroundWindow(hwnd);
    }
    true
}

/// Waits briefly for an existing window to appear, then activates it.
#[must_use]
pub fn activate_existing_with_retry(title: &str, attempts: u32) -> bool {
    for _ in 0..attempts {
        if activate_existing_window(title) {
            return true;
        }
        // SAFETY: Sleep has no preconditions.
        unsafe { Sleep(120) };
    }
    false
}

/// Owning handle to the activation event created by the primary instance.
///
/// The event is auto-reset, so a single `SetEvent` wakes the primary exactly
/// once. Released on drop when the primary exits.
#[derive(Debug)]
pub struct ActivateSignal {
    handle: isize,
}

impl ActivateSignal {
    /// Creates (or opens) the activation event under `name`.
    ///
    /// # Errors
    ///
    /// Returns [`ShellError::System`] when `CreateEventW` fails.
    pub fn create(name: &str) -> Result<Self, ShellError> {
        let wname = wide(name);
        // SAFETY: `wname` is a valid NUL-terminated wide string for the call.
        let handle = unsafe { CreateEventW(ptr::null(), 0, 0, wname.as_ptr()) };
        if handle == 0 {
            return Err(ShellError::System(format!(
                "CreateEventW failed (err {})",
                last_error()
            )));
        }
        Ok(Self { handle })
    }

    /// Blocks until the event is signalled or `timeout_ms` elapses.
    ///
    /// Returns `true` when the event was signalled.
    #[must_use]
    pub fn wait(&self, timeout_ms: u32) -> bool {
        // SAFETY: `self.handle` is a valid event handle owned by this value.
        unsafe { WaitForSingleObject(self.handle, timeout_ms) == WAIT_OBJECT_0 }
    }
}

impl Drop for ActivateSignal {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: handle is valid and owned by this guard.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

/// Signals the primary instance's activation event, if it exists.
///
/// Returns `true` when the event was opened and set. A failure (for example
/// an older version that does not create the event) is reported as `false` so
/// callers can fall back to the legacy `FindWindow`/`ShowWindow` path.
#[must_use]
pub fn signal_existing(name: &str) -> bool {
    let wname = wide(name);
    // SAFETY: `wname` is a valid NUL-terminated wide string for the call.
    let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wname.as_ptr()) };
    if handle == 0 {
        return false;
    }
    // SAFETY: `handle` is a valid event handle; the call is harmless on failure.
    let signalled = unsafe {
        // The launching (second) instance is allowed to hand the foreground to
        // the primary window it is about to wake.
        AllowSetForegroundWindow(ASFW_ANY);
        SetEvent(handle) != 0
    };
    // SAFETY: closing the handle we just opened.
    unsafe { CloseHandle(handle) };
    signalled
}

/// Signals the activation event, retrying briefly to cover a primary instance
/// that is still creating the event during startup.
#[must_use]
pub fn signal_existing_with_retry(name: &str, attempts: u32) -> bool {
    for _ in 0..attempts.max(1) {
        if signal_existing(name) {
            return true;
        }
        // SAFETY: Sleep has no preconditions.
        unsafe { Sleep(120) };
    }
    false
}

/// Brings the existing instance's window to the foreground (second launch).
///
/// Prefers the cross-process activation event, which works even when the
/// primary runs elevated and this process does not (UIPI blocks its direct
/// `ShowWindow`). Falls back to the legacy window lookup for older builds.
#[must_use]
pub fn activate_existing(title: &str) -> bool {
    if signal_existing_with_retry(&activate_event_name(), 5) {
        return true;
    }
    activate_existing_with_retry(title, 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_suffix_filters_and_appends() {
        assert_eq!(suffixed("Local\\X", None), "Local\\X");
        assert_eq!(suffixed("Local\\X", Some("")), "Local\\X");
        assert_eq!(suffixed("Local\\X", Some("abc")), "Local\\X.abc");
        assert_eq!(suffixed("Local\\X", Some("a b;c")), "Local\\X.abc");
        assert_eq!(suffixed("Local\\X", Some("!!!")), "Local\\X");
        let long = "x".repeat(40);
        assert_eq!(
            suffixed("Local\\X", Some(&long)),
            format!("Local\\X.{}", "x".repeat(32))
        );
    }

    #[test]
    fn second_acquire_reports_existing_and_drop_releases() {
        let name = format!("Local\\DroidExtend.Test.{}.{}", std::process::id(), 7);
        let first = SingleInstance::acquire(&name).expect("first acquire");
        assert!(first.is_some());
        let second = SingleInstance::acquire(&name).expect("second acquire");
        assert!(second.is_none());
        drop(first);
        let third = SingleInstance::acquire(&name).expect("third acquire");
        assert!(third.is_some());
    }

    #[test]
    fn activating_missing_window_returns_false() {
        assert!(!activate_existing_window(
            "DroidExtend.NoSuchWindow.For.Unit.Test"
        ));
    }

    #[test]
    fn instance_running_tracks_live_mutex() {
        let name = format!("Local\\DroidExtend.Running.Test.{}.11", std::process::id());
        assert!(!instance_running(&name));
        let guard = SingleInstance::acquire(&name)
            .expect("acquire")
            .expect("primary instance");
        assert!(instance_running(&name));
        drop(guard);
        assert!(!instance_running(&name));
    }

    #[test]
    fn activation_event_signal_wakes_the_primary() {
        let name = format!("Local\\DroidExtend.Activate.Test.{}.13", std::process::id());
        let signal = std::sync::Arc::new(ActivateSignal::create(&name).expect("create event"));
        assert!(!signal.wait(10));
        let waiter_signal = std::sync::Arc::clone(&signal);
        let waiter = std::thread::spawn(move || waiter_signal.wait(2000));
        assert!(signal_existing_with_retry(&name, 5));
        assert!(waiter.join().expect("waiter thread"));
        // Auto-reset: the event is no longer signalled after one wake.
        assert!(!signal.wait(10));
    }

    #[test]
    fn signalling_a_missing_event_reports_false() {
        assert!(!signal_existing(
            "Local\\DroidExtend.Activate.Missing.For.Unit.Test"
        ));
    }
}
