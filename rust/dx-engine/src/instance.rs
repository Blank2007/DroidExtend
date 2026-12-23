//! Single-instance guard for the Engine process.
//!
//! The Engine is a singleton per Windows user session: the first instance
//! owns a named mutex, and a later start detects the existing instance and
//! exits with a clear message instead of silently failing. The mutex name is
//! derived from the IPC pipe name, which already carries the session id and
//! the optional `DX_INSTANCE_SUFFIX`, so tests and the preview setup can run
//! side by side without sharing state.

use std::ffi::c_void;
use std::ptr;

const ERROR_ALREADY_EXISTS: u32 = 183;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> isize;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Name of the Engine singleton mutex for the current pipe / instance suffix.
///
/// Derived from [`dx_ipc::transport::default_pipe_name`] by replacing the
/// pipe namespace with `Local\` and appending `.Mutex`.
#[must_use]
pub fn mutex_name() -> String {
    match dx_ipc::transport::default_pipe_name() {
        Ok(pipe) => format!("Local\\{}.Mutex", pipe.trim_start_matches("\\\\.\\pipe\\")),
        Err(_) => "Local\\DroidExtend.Engine.Mutex".to_string(),
    }
}

/// Handle to the Engine singleton mutex; released on drop (process exit).
pub struct InstanceGuard {
    handle: isize,
    name: String,
}

impl InstanceGuard {
    /// Tries to become the singleton Engine for this user session.
    ///
    /// Returns `Ok(None)` when another Engine already owns the mutex (the
    /// caller should exit with a clear message, not an error code).
    ///
    /// # Errors
    ///
    /// Returns `Err` when `CreateMutexW` fails for a reason other than the
    /// mutex already existing (for example access denied).
    pub fn acquire() -> Result<Option<Self>, String> {
        let name = mutex_name();
        let wname = wide(&name);
        // SAFETY: `wname` is a valid NUL-terminated wide string for the call.
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wname.as_ptr()) };
        if handle == 0 {
            // SAFETY: plain Win32 call without pointer arguments.
            let err = unsafe { GetLastError() };
            return Err(format!("CreateMutexW failed for {name} (err {err})"));
        }
        // SAFETY: plain Win32 call without pointer arguments.
        let last = unsafe { GetLastError() };
        if last == ERROR_ALREADY_EXISTS {
            // SAFETY: closing the handle we just opened.
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self { handle, name }))
    }

    /// The mutex name this guard owns (useful in log lines and tests).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: closing the handle we own.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutex_name_is_local_and_suffixed() {
        let name = mutex_name();
        assert!(name.starts_with("Local\\"), "unexpected mutex name: {name}");
        assert!(name.ends_with(".Mutex"), "unexpected mutex name: {name}");
    }

    #[test]
    fn second_acquire_reports_existing_instance() {
        let first = InstanceGuard::acquire().expect("first acquire");
        if let Some(guard) = first {
            let second = InstanceGuard::acquire().expect("second acquire");
            assert!(second.is_none(), "second Engine must see the singleton");
            drop(guard);
        }
    }
}
