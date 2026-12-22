//! System tray icon (Win32 `Shell_NotifyIconW`) with a small popup menu.
//!
//! Like the session hook, the tray owns a hidden window on a dedicated thread
//! so the tao window procedure never has to be subclassed. Events (show window,
//! exit) are forwarded through a channel to the event loop.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use crate::ShellError;

/// Callback message sent by the shell to the tray window.
pub const WM_TRAY_CALLBACK: u32 = 0x8001;
/// Custom message posted by [`show_balloon`] to ask the tray thread to display
/// a balloon notification. It is `WM_APP + 2` so it can never collide with the
/// shell callback message above (`WM_APP + 1`).
pub const WM_TRAY_NOTIFY: u32 = WM_APP + 2;
/// `WM_LBUTTONUP`
pub const WM_LBUTTONUP: usize = 0x0202;
/// `WM_LBUTTONDBLCLK`
pub const WM_LBUTTONDBLCLK: usize = 0x0203;
/// `WM_RBUTTONUP`
pub const WM_RBUTTONUP: usize = 0x0205;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_NULL: u32 = 0x0000;
const WM_APP: u32 = 0x8000;

const NIM_ADD: u32 = 0x0000;
const NIM_MODIFY: u32 = 0x0001;
const NIM_DELETE: u32 = 0x0002;
const NIF_MESSAGE: u32 = 0x0001;
const NIF_ICON: u32 = 0x0002;
const NIF_TIP: u32 = 0x0004;
const NIF_STATE: u32 = 0x0008;
const NIF_INFO: u32 = 0x0010;
const NIIF_INFO: u32 = 0x0001;
const NIS_HIDDEN: u32 = 0x0001;

const MF_STRING: u32 = 0x0000;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_RETURNCMD: u32 = 0x0100;

/// Menu id: show the main window.
pub const TRAY_MENU_SHOW: u32 = 1;
/// Menu id: quit the application.
pub const TRAY_MENU_EXIT: u32 = 2;

/// Event produced by the tray thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// Left click / double click: show and focus the main window.
    Show,
    /// The user picked a menu item: show the main window.
    MenuShow,
    /// The user picked "exit" from the tray menu.
    MenuExit,
}

/// Maps the low word of the tray callback `lParam` to an event (pure).
#[must_use]
pub fn tray_event_from_callback(message: usize) -> Option<TrayEvent> {
    match message {
        WM_LBUTTONUP | WM_LBUTTONDBLCLK => Some(TrayEvent::Show),
        _ => None,
    }
}

/// Maps a popup menu command id to an event (pure).
#[must_use]
pub fn tray_event_from_menu_id(id: u32) -> Option<TrayEvent> {
    match id {
        TRAY_MENU_SHOW => Some(TrayEvent::MenuShow),
        TRAY_MENU_EXIT => Some(TrayEvent::MenuExit),
        _ => None,
    }
}

/// Kind of a message delivered to the tray window procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayMessageKind {
    /// Shell callback for mouse input on the tray icon (`WM_TRAY_CALLBACK`).
    Callback,
    /// Balloon request posted by [`show_balloon`] (`WM_TRAY_NOTIFY`).
    Notify,
}

/// Maps a tray window message id to its kind (pure).
#[must_use]
pub fn tray_message_kind(msg: u32) -> Option<TrayMessageKind> {
    match msg {
        WM_TRAY_CALLBACK => Some(TrayMessageKind::Callback),
        WM_TRAY_NOTIFY => Some(TrayMessageKind::Notify),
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

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

/// `NOTIFYICONDATAW` (x64 layout: 976 bytes).
#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: isize,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: isize,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: isize,
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

#[link(name = "user32")]
extern "system" {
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
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenuEx(
        menu: isize,
        flags: u32,
        x: i32,
        y: i32,
        hwnd: isize,
        tpm: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
}

thread_local! {
    static TRAY_SENDER: RefCell<Option<Sender<TrayEvent>>> = const { RefCell::new(None) };
}

/// HWND of the live tray window (`0` when no tray exists).
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
/// Latest balloon payload waiting for the tray thread to display it.
static PENDING_BALLOON: Mutex<Option<(String, String)>> = Mutex::new(None);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copies `text` into a fixed-size UTF-16 buffer as a NUL-terminated string.
///
/// At most `dst.len() - 1` code units are written; embedded NULs are dropped
/// and a surrogate pair is never split at the truncation boundary.
pub fn copy_utf16(dst: &mut [u16], text: &str) {
    dst.fill(0);
    let Some(limit) = dst.len().checked_sub(1) else {
        return;
    };
    let mut units: Vec<u16> = text.encode_utf16().filter(|&u| u != 0).collect();
    if units.len() > limit {
        units.truncate(limit);
        if units
            .last()
            .is_some_and(|&u| (0xD800..=0xDBFF).contains(&u))
        {
            units.pop();
        }
    }
    dst[..units.len()].copy_from_slice(&units);
}

fn empty_nid(hwnd: isize) -> NotifyIconDataW {
    NotifyIconDataW {
        cb_size: u32::try_from(std::mem::size_of::<NotifyIconDataW>()).unwrap_or(0),
        hwnd,
        u_id: 1,
        u_flags: 0,
        u_callback_message: 0,
        h_icon: 0,
        sz_tip: [0; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_timeout_or_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: 0,
        guid_item: [0; 16],
        h_balloon_icon: 0,
    }
}

/// Builds the `NOTIFYICONDATAW` used to show a balloon on the tray icon (pure).
fn balloon_nid(hwnd: isize, title: &str, body: &str) -> NotifyIconDataW {
    let mut nid = empty_nid(hwnd);
    nid.u_flags = NIF_INFO;
    nid.dw_info_flags = NIIF_INFO;
    copy_utf16(&mut nid.sz_info_title, title);
    copy_utf16(&mut nid.sz_info, body);
    nid
}

/// Shows a balloon through the tray icon owned by `hwnd`.
fn display_balloon(hwnd: isize, title: &str, body: &str) -> bool {
    let nid = balloon_nid(hwnd, title, body);
    // SAFETY: `nid` is a fully initialized NOTIFYICONDATAW for our tray icon.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
}

/// Queues a balloon on `hwnd` and wakes the tray thread with [`WM_TRAY_NOTIFY`].
fn post_balloon(hwnd: isize, title: &str, body: &str) -> bool {
    if hwnd == 0 {
        return false;
    }
    let Ok(mut slot) = PENDING_BALLOON.lock() else {
        return false;
    };
    *slot = Some((title.to_string(), body.to_string()));
    // SAFETY: `hwnd` is the tray window; PostMessageW fails safely once it has
    // been destroyed.
    let posted = unsafe { PostMessageW(hwnd, WM_TRAY_NOTIFY, 0, 0) } != 0;
    if !posted {
        *slot = None;
    }
    posted
}

/// Shows a tray balloon notification from any thread.
///
/// Returns `false` when no tray icon is alive or the request could not be
/// queued for the tray thread.
#[must_use]
pub fn show_balloon(title: &str, body: &str) -> bool {
    let hwnd = TRAY_HWND.load(Ordering::Acquire);
    post_balloon(hwnd, title, body)
}

/// Shows one balloon through a short-lived hidden tray icon.
///
/// Used by the non-elevated notification helper: the elevated GUI cannot show
/// system notifications itself, so it starts a medium-integrity copy of the
/// executable that calls this function and exits after `hold`. Returns `false`
/// when the tray icon could not be created or the balloon could not be queued.
#[must_use]
pub fn show_transient_balloon(title: &str, body: &str, hold: std::time::Duration) -> bool {
    let Ok((tray, _rx)) = Tray::spawn_hidden("DroidExtend") else {
        return false;
    };
    let shown = tray.notify(title, body);
    if shown {
        // Keep the icon alive while the shell displays the balloon; dropping
        // the tray removes the icon (and any pending balloon) immediately.
        thread::sleep(hold);
    }
    drop(tray);
    shown
}

/// Displays the latest queued balloon on the tray thread (if any).
fn handle_balloon(hwnd: isize) {
    let payload = PENDING_BALLOON.lock().ok().and_then(|mut slot| slot.take());
    if let Some((title, body)) = payload {
        let _ = display_balloon(hwnd, &title, &body);
    }
}

fn show_popup_menu(hwnd: isize) -> Option<TrayEvent> {
    let show = wide("显示主窗口");
    let exit = wide("退出");
    // SAFETY: all handles are created and destroyed on this thread; menu item
    // strings outlive the calls.
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return None;
        }
        AppendMenuW(menu, MF_STRING, TRAY_MENU_SHOW as usize, show.as_ptr());
        AppendMenuW(menu, MF_STRING, TRAY_MENU_EXIT as usize, exit.as_ptr());
        let mut pt = Point { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // Required so the menu closes when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if cmd <= 0 {
            None
        } else {
            tray_event_from_menu_id(cmd as u32)
        }
    }
}

extern "system" fn tray_wnd_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_TRAY_NOTIFY => {
            handle_balloon(hwnd);
            0
        }
        WM_TRAY_CALLBACK => {
            let low = (lparam as usize) & 0xFFFF;
            if let Some(event) = tray_event_from_callback(low) {
                TRAY_SENDER.with(|cell| {
                    if let Some(tx) = cell.borrow().as_ref() {
                        let _ = tx.send(event);
                    }
                });
            } else if low == WM_RBUTTONUP {
                if let Some(event) = show_popup_menu(hwnd) {
                    TRAY_SENDER.with(|cell| {
                        if let Some(tx) = cell.borrow().as_ref() {
                            let _ = tx.send(event);
                        }
                    });
                }
            }
            0
        }
        WM_CLOSE => {
            // SAFETY: hwnd belongs to this thread's message loop.
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            let _ = TRAY_HWND.compare_exchange(hwnd, 0, Ordering::AcqRel, Ordering::Acquire);
            let nid = empty_nid(hwnd);
            // SAFETY: removing our own icon.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &nid);
                PostQuitMessage(0);
            }
            0
        }
        _ => {
            // SAFETY: default processing for unhandled messages.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

/// Running tray icon. Dropping it removes the icon and joins the tray thread.
pub struct Tray {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Creates the tray icon with `tooltip` and returns the event receiver.
    pub fn spawn(tooltip: &str) -> Result<(Self, Receiver<TrayEvent>), ShellError> {
        Self::spawn_inner(tooltip, false)
    }

    /// Creates a tray icon that is not shown in the notification area; it can
    /// still display balloon notifications. Used by the notification helper.
    pub fn spawn_hidden(tooltip: &str) -> Result<(Self, Receiver<TrayEvent>), ShellError> {
        Self::spawn_inner(tooltip, true)
    }

    fn spawn_inner(tooltip: &str, hidden: bool) -> Result<(Self, Receiver<TrayEvent>), ShellError> {
        let (tx, rx) = mpsc::channel::<TrayEvent>();
        let (init_tx, init_rx) = mpsc::channel::<Result<isize, String>>();
        let tip = tooltip.to_string();
        let handle = thread::Builder::new()
            .name("dx-tray".into())
            .spawn(move || {
                let class_name = wide("DroidExtendTrayWindow");
                // SAFETY: GetModuleHandleW(0) returns the process image base.
                let instance = unsafe { GetModuleHandleW(ptr::null()) };
                TRAY_SENDER.with(|cell| {
                    *cell.borrow_mut() = Some(tx);
                });
                let class = WndClassW {
                    style: 0,
                    wnd_proc: Some(tray_wnd_proc),
                    cls_extra: 0,
                    wnd_extra: 0,
                    instance,
                    icon: 0,
                    cursor: 0,
                    background: 0,
                    menu_name: ptr::null(),
                    class_name: class_name.as_ptr(),
                };
                // SAFETY: class points to valid memory during the call.
                if unsafe { RegisterClassW(&class) } == 0 {
                    let _ = init_tx.send(Err("RegisterClassW(tray) failed".into()));
                    return;
                }
                let title = wide("DroidExtendTray");
                // Hidden top-level window (no WS_VISIBLE).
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
                    let _ = init_tx.send(Err("CreateWindowExW(tray) failed".into()));
                    return;
                }
                let mut nid = empty_nid(hwnd);
                nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                if hidden {
                    nid.u_flags |= NIF_STATE;
                    nid.dw_state = NIS_HIDDEN;
                    nid.dw_state_mask = NIS_HIDDEN;
                }
                nid.u_callback_message = WM_TRAY_CALLBACK;
                // Application icon (DroidExtend.ico, embedded fallback) instead of
                // the generic system icon; kept alive for the tray thread's life.
                let icon = crate::icon::TrayIcon::load();
                nid.h_icon = icon.handle();
                copy_utf16(&mut nid.sz_tip, &tip);
                // SAFETY: nid is a valid NOTIFYICONDATAW.
                if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } == 0 {
                    let _ = init_tx.send(Err("Shell_NotifyIconW(NIM_ADD) failed".into()));
                    // SAFETY: destroy the window and close the loop.
                    unsafe { DestroyWindow(hwnd) };
                    return;
                }
                TRAY_HWND.store(hwnd, Ordering::Release);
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
                // SAFETY: standard message pump for this thread's hidden window.
                unsafe {
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                TRAY_SENDER.with(|cell| {
                    *cell.borrow_mut() = None;
                });
                let _ = TRAY_HWND.compare_exchange(hwnd, 0, Ordering::AcqRel, Ordering::Acquire);
                // SAFETY: unregister the class registered on this thread.
                unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            })
            .map_err(|e| ShellError::System(format!("spawn tray thread: {e}")))?;
        match init_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(hwnd)) => Ok((
                Self {
                    hwnd,
                    thread: Some(handle),
                },
                rx,
            )),
            Ok(Err(e)) => Err(ShellError::System(e)),
            Err(_) => Err(ShellError::System(
                "tray thread did not start in time".into(),
            )),
        }
    }

    /// Shows a balloon notification through this tray icon.
    #[must_use]
    pub fn notify(&self, title: &str, body: &str) -> bool {
        post_balloon(self.hwnd, title, body)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            // SAFETY: WM_CLOSE triggers DestroyWindow -> NIM_DELETE -> PostQuitMessage.
            unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

// Keep WM_APP documented for callers who build their own callback routing.
const _: u32 = WM_APP;

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes tests that touch the process-wide tray handle.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wide_text(buf: &[u16]) -> String {
        let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    #[test]
    fn notify_icon_data_layout() {
        let size = std::mem::size_of::<NotifyIconDataW>();
        if cfg!(target_pointer_width = "64") {
            assert_eq!(size, 976, "NOTIFYICONDATAW size mismatch: {size}");
        } else {
            assert_eq!(size, 936, "NOTIFYICONDATAW size mismatch: {size}");
        }
    }

    #[test]
    fn callback_and_menu_mapping() {
        assert_eq!(
            tray_event_from_callback(WM_LBUTTONUP),
            Some(TrayEvent::Show)
        );
        assert_eq!(
            tray_event_from_callback(WM_LBUTTONDBLCLK),
            Some(TrayEvent::Show)
        );
        assert_eq!(tray_event_from_callback(WM_RBUTTONUP), None);
        assert_eq!(
            tray_event_from_menu_id(TRAY_MENU_SHOW),
            Some(TrayEvent::MenuShow)
        );
        assert_eq!(
            tray_event_from_menu_id(TRAY_MENU_EXIT),
            Some(TrayEvent::MenuExit)
        );
        assert_eq!(tray_event_from_menu_id(99), None);
    }

    #[test]
    fn notify_message_is_distinct_and_mapped() {
        assert_eq!(WM_TRAY_NOTIFY, WM_APP + 2);
        assert_ne!(WM_TRAY_NOTIFY, WM_TRAY_CALLBACK);
        assert_eq!(
            tray_message_kind(WM_TRAY_CALLBACK),
            Some(TrayMessageKind::Callback)
        );
        assert_eq!(
            tray_message_kind(WM_TRAY_NOTIFY),
            Some(TrayMessageKind::Notify)
        );
        assert_eq!(tray_message_kind(WM_CLOSE), None);
        assert_eq!(tray_message_kind(WM_APP), None);
    }

    #[test]
    fn copy_utf16_truncates_safely_and_terminates() {
        let mut buf = [0xFFFFu16; 8];
        copy_utf16(&mut buf, "abc");
        assert_eq!(wide_text(&buf), "abc");
        assert!(buf[4..].iter().all(|&u| u == 0));

        let mut tiny = [0xFFFFu16; 4];
        copy_utf16(&mut tiny, "abcdef");
        assert_eq!(wide_text(&tiny), "abc");
        assert_eq!(tiny[3], 0);

        let mut nul = [0xFFFFu16; 8];
        copy_utf16(&mut nul, "a\0b");
        assert_eq!(wide_text(&nul), "ab");

        // "a😀" is 'a' plus a surrogate pair; a 3-unit buffer leaves room for
        // two code units, so the pair is dropped rather than split.
        let mut emoji = [0xFFFFu16; 3];
        copy_utf16(&mut emoji, "a😀");
        assert_eq!(wide_text(&emoji), "a");
        assert_eq!(emoji[2], 0);

        let mut fits = [0xFFFFu16; 4];
        copy_utf16(&mut fits, "a😀");
        assert_eq!(wide_text(&fits), "a😀");

        copy_utf16(&mut [], "x");
    }

    #[test]
    fn balloon_nid_fills_info_fields() {
        let title = "DroidExtend ".repeat(20);
        let body = "通知".repeat(300);
        let nid = balloon_nid(77, &title, &body);
        assert_eq!(nid.hwnd, 77);
        assert_eq!(nid.u_id, 1);
        assert_eq!(nid.u_flags, NIF_INFO);
        assert_eq!(nid.dw_info_flags, NIIF_INFO);
        assert_eq!(nid.sz_info_title[63], 0);
        assert_eq!(nid.sz_info[255], 0);
        assert_eq!(wide_text(&nid.sz_info_title).chars().count(), 63);
        assert_eq!(wide_text(&nid.sz_info).chars().count(), 255);

        let short = balloon_nid(5, "标题", "正文");
        assert_eq!(wide_text(&short.sz_info_title), "标题");
        assert_eq!(wide_text(&short.sz_info), "正文");
    }

    #[test]
    fn balloon_without_tray_returns_false() {
        let _guard = lock();
        assert_eq!(TRAY_HWND.load(Ordering::Acquire), 0);
        assert!(!show_balloon("title", "body"));
        assert!(!post_balloon(0, "title", "body"));
        assert!(PENDING_BALLOON.lock().expect("pending").is_none());
    }

    #[test]
    fn tray_spawns_and_removes_cleanly() {
        let _guard = lock();
        let (tray, _rx) = Tray::spawn("DroidExtend").expect("tray spawn");
        assert_eq!(TRAY_HWND.load(Ordering::Acquire), tray.hwnd);
        drop(tray);
        assert_eq!(TRAY_HWND.load(Ordering::Acquire), 0);
        assert!(!show_balloon("DroidExtend", "tray removed"));
    }
}
