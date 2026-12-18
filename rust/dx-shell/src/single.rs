//! Single-instance guard via a named Win32 mutex.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use crate::ShellError;

/// Default mutex name (`Local\` = per logon session).
pub const SINGLE_INSTANCE_NAME: &str = "Local\\DroidExtend.SingleInstance";

const ERROR_ALREADY_EXISTS: u32 = 183;
const SW_RESTORE: i32 = 9;
const SW_SHOW: i32 = 5;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> isize;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
