//! Windows session / power hooks (`WM_QUERYENDSESSION`, `WM_ENDSESSION`,
//! `WM_POWERBROADCAST`).
//!
//! A dedicated thread owns a hidden top-level window and a standard message
//! pump. Events are translated by a pure function into [`SessionEvent`]s and
//! forwarded through a channel so the UI event loop (which does not expose raw
//! window messages) and the Engine session watcher can react on their own
//! threads.
//!
//! This module lives in `dx-core` so both processes of the split architecture
//! share the same implementation: the UI process reacts to log-off/shutdown
//! (close-button policy) and the Engine watches the same messages to stop
//! running tasks and terminate cleanly (`阶段 7：处理 Windows 注销、关机、休眠恢复`).

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crate::error::DxError;

/// `WM_QUERYENDSESSION`.
pub const WM_QUERYENDSESSION: u32 = 0x0011;
/// `WM_ENDSESSION`.
pub const WM_ENDSESSION: u32 = 0x0016;
/// `WM_POWERBROADCAST`.
pub const WM_POWERBROADCAST: u32 = 0x0218;
/// `WM_CLOSE`.
const WM_CLOSE: u32 = 0x0010;
/// `WM_DESTROY`.
const WM_DESTROY: u32 = 0x0002;
/// `PBT_APMSUSPEND`.
pub const PBT_APMSUSPEND: usize = 0x0004;
/// `PBT_APMRESUMEAUTOMATIC`.
pub const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

/// Window class name of the hidden hook window.
pub const HOOK_WINDOW_CLASS: &str = "DroidExtendSessionHookWindow";
/// Window title of the hidden hook window.
pub const HOOK_WINDOW_TITLE: &str = "DroidExtendSessionHook";

/// Session event delivered to the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// Windows is asking whether the app can close (`WM_QUERYENDSESSION`).
    QueryEndSession,
    /// The session is ending (`WM_ENDSESSION` with `wParam != 0`).
    EndSession,
    /// The machine is about to suspend.
    PowerSuspend,
    /// The machine resumed.
    PowerResume,
}

/// Maps a raw window message to a [`SessionEvent`] (pure, unit-testable).
#[must_use]
pub fn session_event_from_message(msg: u32, wparam: usize) -> Option<SessionEvent> {
    match msg {
        WM_QUERYENDSESSION => Some(SessionEvent::QueryEndSession),
        WM_ENDSESSION => {
            if wparam != 0 {
                Some(SessionEvent::EndSession)
            } else {
                None
            }
        }
        WM_POWERBROADCAST => match wparam {
            PBT_APMSUSPEND => Some(SessionEvent::PowerSuspend),
            PBT_APMRESUMEAUTOMATIC => Some(SessionEvent::PowerResume),
            _ => None,
        },
        _ => None,
    }
}

type WndProc = extern "system" fn(isize, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowExW(
        parent: isize,
        after: isize,
        class: *const u16,
        title: *const u16,
    ) -> isize;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn UnregisterClassW(name: *const u16, instance: isize) -> i32;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn PostQuitMessage(exit_code: i32);
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetModuleHandleW(name: *const u16) -> isize;
}

/// Finds the hidden session-hook window owned by `pid` on the current desktop.
///
/// Lets tests and diagnostics locate the hook window without holding the
/// [`SessionHook`] handle.
#[must_use]
pub fn find_hook_window_for_pid(pid: u32) -> Option<isize> {
    let class = wide(HOOK_WINDOW_CLASS);
    let title = wide(HOOK_WINDOW_TITLE);
    let mut after: isize = 0;
    loop {
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let hwnd = unsafe { FindWindowExW(0, after, class.as_ptr(), title.as_ptr()) };
        if hwnd == 0 {
            return None;
        }
        let mut owner: u32 = 0;
        // SAFETY: `owner` is writable and `hwnd` came from `FindWindowExW`.
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == pid {
            return Some(hwnd);
        }
        after = hwnd;
    }
}

/// Posts a window message to `hwnd`.
///
/// Exposed for tests and diagnostics that simulate session/power messages
/// without going through the OS.
#[must_use]
pub fn post_message(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> bool {
    // SAFETY: plain Win32 call; the caller guarantees `hwnd` is a valid window.
    unsafe { PostMessageW(hwnd, msg, wparam, lparam) != 0 }
}

type SessionHandler = Box<dyn Fn(SessionEvent)>;

thread_local! {
    static HANDLER: RefCell<Option<SessionHandler>> = const { RefCell::new(None) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

extern "system" fn hook_wnd_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_DESTROY {
        // SAFETY: ends the message loop on this thread.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    if let Some(event) = session_event_from_message(msg, wparam) {
        HANDLER.with(|cell| {
            if let Some(handler) = cell.borrow().as_ref() {
                handler(event);
            }
        });
        return match msg {
            WM_QUERYENDSESSION => 1, // allow the session to end
            WM_ENDSESSION => 0,
            _ => 1,
        };
    }
    // SAFETY: default handling for all other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Running session hook. Dropping it closes the hidden window and joins the thread.
pub struct SessionHook {
    hwnd: Arc<AtomicIsize>,
    thread: Option<JoinHandle<()>>,
}

impl SessionHook {
    /// Starts the hook and returns the receiver of session events.
    pub fn spawn() -> Result<(Self, Receiver<SessionEvent>), DxError> {
        let (tx, rx) = mpsc::channel::<SessionEvent>();
        let hwnd_slot = Arc::new(AtomicIsize::new(0));
        let ready_slot = hwnd_slot.clone();
        let (init_tx, init_rx) = mpsc::channel::<Result<isize, String>>();
        let handle = thread::Builder::new()
            .name("dx-session-hook".into())
            .spawn(move || {
                let class_name = wide(HOOK_WINDOW_CLASS);
                // SAFETY: GetModuleHandleW(0) returns the process image base.
                let instance = unsafe { GetModuleHandleW(ptr::null()) };
                HANDLER.with(|cell| {
                    *cell.borrow_mut() = Some(Box::new(move |ev| {
                        let _ = tx.send(ev);
                    }));
                });
                let class = WndClassW {
                    style: 0,
                    wnd_proc: Some(hook_wnd_proc),
                    cls_extra: 0,
                    wnd_extra: 0,
                    instance,
                    icon: 0,
                    cursor: 0,
                    background: 0,
                    menu_name: ptr::null(),
                    class_name: class_name.as_ptr(),
                };
                // SAFETY: class points to valid memory for the duration of the call.
                let atom = unsafe { RegisterClassW(&class) };
                if atom == 0 {
                    let _ = init_tx.send(Err("RegisterClassW failed".into()));
                    return;
                }
                let title = wide(HOOK_WINDOW_TITLE);
                // Top-level hidden window (not HWND_MESSAGE: session notifications
                // are only delivered to top-level windows).
                // SAFETY: all pointers are valid NUL-terminated wide strings.
                let hwnd = unsafe {
                    CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        title.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        instance,
                        ptr::null_mut(),
                    )
                };
                if hwnd == 0 {
                    let _ = init_tx.send(Err("CreateWindowExW failed".into()));
                    return;
                }
                ready_slot.store(hwnd, Ordering::SeqCst);
                let _ = init_tx.send(Ok(hwnd));
                let mut msg = Msg {
                    hwnd: 0,
                    message: 0,
                    wparam: 0,
                    lparam: 0,
                    time: 0,
                    pt_x: 0,
                    pt_y: 0,
                };
                // SAFETY: standard message loop; GetMessageW blocks until a message arrives.
                unsafe {
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                HANDLER.with(|cell| {
                    *cell.borrow_mut() = None;
                });
                // SAFETY: unregister the class we registered on this thread.
                unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            })
            .map_err(|e| DxError::Other(format!("spawn session hook thread: {e}")))?;
        match init_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(_)) => Ok((
                Self {
                    hwnd: hwnd_slot,
                    thread: Some(handle),
                },
                rx,
            )),
            Ok(Err(e)) => Err(DxError::Other(e)),
            Err(_) => Err(DxError::Other(
                "session hook thread did not start in time".into(),
            )),
        }
    }

    /// Raw handle of the hidden hook window (0 while the thread is starting or
    /// after it stopped). Exposed for tests and diagnostics.
    #[must_use]
    pub fn hwnd(&self) -> isize {
        self.hwnd.load(Ordering::SeqCst)
    }
}

impl Drop for SessionHook {
    fn drop(&mut self) {
        let hwnd = self.hwnd.load(Ordering::SeqCst);
        if hwnd != 0 {
            // SAFETY: posting WM_CLOSE to our hidden window ends its message loop.
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

// Keep helper referenced (used by the tray module's window cleanup path).
#[allow(dead_code)]
fn destroy_window(hwnd: isize) {
    // SAFETY: hwnd belongs to the calling thread.
    unsafe { DestroyWindow(hwnd) };
}

// Silence unused-constant warning on non-exposed messages.
const _: u32 = WM_DESTROY;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Both hook tests register the same window class; serialize them so the
    /// second spawn never races the first one's UnregisterClassW.
    static HOOK_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn maps_session_messages() {
        assert_eq!(
            session_event_from_message(WM_QUERYENDSESSION, 0),
            Some(SessionEvent::QueryEndSession)
        );
        assert_eq!(session_event_from_message(WM_ENDSESSION, 0), None);
        assert_eq!(
            session_event_from_message(WM_ENDSESSION, 1),
            Some(SessionEvent::EndSession)
        );
        assert_eq!(
            session_event_from_message(WM_POWERBROADCAST, PBT_APMSUSPEND),
            Some(SessionEvent::PowerSuspend)
        );
        assert_eq!(
            session_event_from_message(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC),
            Some(SessionEvent::PowerResume)
        );
        assert_eq!(session_event_from_message(WM_POWERBROADCAST, 99), None);
        assert_eq!(session_event_from_message(0x0100, 0), None);
    }

    #[test]
    fn hook_thread_starts_and_stops() {
        let _guard = HOOK_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (hook, _rx) = SessionHook::spawn().expect("session hook");
        assert_ne!(hook.hwnd(), 0, "hook window handle must be published");
        drop(hook);
    }

    #[test]
    fn hook_window_forwards_end_session() {
        #[link(name = "user32")]
        extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> isize;
        }
        let _guard = HOOK_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (hook, rx) = SessionHook::spawn().expect("session hook");
        let class = wide(HOOK_WINDOW_CLASS);
        // SAFETY: class is a valid NUL-terminated wide string.
        let hwnd = unsafe { FindWindowW(class.as_ptr(), ptr::null()) };
        assert_ne!(hwnd, 0, "session hook window must exist");
        // SAFETY: hwnd is the live hook window owned by this process.
        assert_ne!(unsafe { PostMessageW(hwnd, WM_ENDSESSION, 1, 0) }, 0);
        let event = rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("session event");
        assert_eq!(event, SessionEvent::EndSession);
        drop(hook);
    }
}
