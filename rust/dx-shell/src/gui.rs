//! Native window + WebView2 host + bridge dispatch + event loop.
//!
//! Runs on the main thread. `tao` owns the window and message loop, `wry`
//! hosts WebView2 with the embedded frontend served over `dx://localhost`.
//! IPC callbacks arrive on the UI thread; every response is delivered through
//! `window.__dxResolve(id, envelope)` from the compatibility shim.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use wry::{WebContext, WebView, WebViewBuilder};

use crate::assets;
use crate::bridge::{
    dispatch_act, dispatch_logs, envelope_err, envelope_ok, parse_request, response_script,
    BridgeError, HostBackend, ShutdownReason, UiEvent, WindowGeometry, E_BAD_ARGS,
    E_UNKNOWN_METHOD,
};
use crate::close::{CloseDecision, CloseMachine, CloseState, DEFAULT_ASK_TIMEOUT_MS};
use crate::icon::AppIcons;
use crate::remote::{EngineLink, RemoteBackend, UiMsg};
use crate::single::{self, SingleInstance};
use crate::tray::{Tray, TrayEvent};
use crate::winhook::{SessionEvent, SessionHook};
use crate::{GuiOptions, ShellError, DEFAULT_WINDOW_SIZE, MIN_WINDOW_SIZE, WINDOW_TITLE};

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SW_MINIMIZE: i32 = 6;
const SW_MAXIMIZE: i32 = 3;
const SW_RESTORE: i32 = 9;
const WINDOW_NCLBUTTONDOWN: u32 = 0x00A1;
const HIT_TEST_CAPTION: usize = 2;

/// Interval of the background wake tick that drives channel polling and close
/// timeouts (see [`ShellUserEvent`]).
const WAKE_INTERVAL_MS: u64 = 50;
/// Upper bound the UI thread waits for the IPC worker to hand the shutdown
/// request to the Engine before the process exits.
const REMOTE_SHUTDOWN_WAIT_MS: u64 = 2500;

/// tao user event used to wake the main loop while it is idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellUserEvent {
    /// Periodic tick: poll session/tray channels and close timeouts.
    Wake,
    /// A second launch asked the running instance to show its window.
    Activate,
}

/// `DwmSetWindowAttribute` attributes controlling the dark title bar.
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_USE_IMMERSIVE_DARK_MODE_PRE_20H1: u32 = 19;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WindowPlacement {
    length: u32,
    flags: u32,
    show_cmd: u32,
    pt_min: Point,
    pt_max: Point,
    rc_normal: Rect,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const c_void, size: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn ReleaseCapture() -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn GetWindowPlacement(hwnd: isize, placement: *mut WindowPlacement) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
}

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;

/// Converts the restored (normal) outer rectangle plus the frame thickness
/// into the geometry saved across runs: outer position and *inner* client
/// size. Saving the outer size while tao's WindowBuilder restores it as the
/// inner size made the window grow by the frame thickness on every restart,
/// so both sides must use the same space.
fn inner_geometry(normal: Rect, frame_w: i32, frame_h: i32) -> Option<WindowGeometry> {
    let width = u32::try_from((normal.right - normal.left).checked_sub(frame_w)?).ok()?;
    let height = u32::try_from((normal.bottom - normal.top).checked_sub(frame_h)?).ok()?;
    if width < 400 || height < 300 {
        return None;
    }
    Some(WindowGeometry {
        x: normal.left,
        y: normal.top,
        width,
        height,
        maximized: false,
    })
}

/// Window actions accepted by the `win` bridge method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinAction {
    /// Minimize to taskbar.
    Min,
    /// Toggle maximize / restore (`max` and `dbl`).
    Max,
    /// Open the in-page settings menu (legacy `#btnMenu`).
    Menu,
    /// Run the close state machine.
    Close,
    /// Hide the window to the tray.
    Tray,
}

/// Parses the `win(action)` argument; unknown actions return `None` (and are
/// answered with `true`, the legacy no-op contract).
#[must_use]
pub fn parse_win_action(action: &str) -> Option<WinAction> {
    match action.trim() {
        "min" => Some(WinAction::Min),
        "max" | "dbl" => Some(WinAction::Max),
        "menu" => Some(WinAction::Menu),
        "close" => Some(WinAction::Close),
        "tray" => Some(WinAction::Tray),
        _ => None,
    }
}

/// Builds the JS that switches the page's light class to the resolved theme.
#[must_use]
pub fn theme_class_script(dark: bool) -> String {
    format!(
        "(function(){{var b=document.body;if(b){{b.classList.toggle('light', {});}}}})();",
        if dark { "false" } else { "true" }
    )
}

/// Act dispatched for `GuiOptions::stream` (legacy `--stream` called
/// `core.auto_stream()` via the `autoStream` act, never a bare `start`).
pub const STREAM_START_ACT: &str = "autoStream";

/// What the shell should do once the window, webview and tray exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupPlan {
    /// The window starts hidden and the UI is told it lives in the tray.
    pub hidden_to_tray: bool,
    /// Minimized was requested but no tray icon exists: show the window instead.
    pub show_window: bool,
    /// Dispatch `autoStream` once at startup.
    pub auto_stream: bool,
}

/// Pure startup plan (unit-tested): minimizing is only safe when the tray icon
/// was actually added (NIM_ADD handshake in `Tray::spawn`).
#[must_use]
pub fn plan_startup(minimized: bool, tray_ok: bool, stream: bool) -> StartupPlan {
    StartupPlan {
        hidden_to_tray: minimized && tray_ok,
        show_window: minimized && !tray_ok,
        auto_stream: stream,
    }
}

/// Where the shell's startup `autoStream` act is dispatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupActRoute {
    /// In-process backend: run the legacy bridge dispatch on the UI thread.
    Local,
    /// Dual-process mode: forward the act to the Engine over IPC (no page id).
    Engine,
}

/// Pure routing decision for the startup `autoStream` act.
///
/// `RemoteBackend::act` is the deferred page path and answers `false` without
/// forwarding, so in dual-process mode the shell has to send the act through
/// the Engine link instead of the local dispatch (regression: `--stream` /
/// autostart silently stopped starting projection after the split).
#[must_use]
pub fn startup_act_route(remote: bool) -> StartupActRoute {
    if remote {
        StartupActRoute::Engine
    } else {
        StartupActRoute::Local
    }
}

/// Whether a saved geometry is sane enough to restore.
#[must_use]
pub fn geometry_usable(g: &WindowGeometry) -> bool {
    g.width >= 400 && g.height >= 300 && g.width <= 16_384 && g.height <= 16_384
}

/// Applies the dark/light title bar attribute (best effort; returns both HRESULTs).
#[must_use]
pub fn apply_dwm_dark(hwnd: isize, dark: bool) -> (i32, i32) {
    let value: i32 = i32::from(dark);
    let mut results = [0i32; 2];
    for (slot, attr) in results.iter_mut().zip([
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_USE_IMMERSIVE_DARK_MODE_PRE_20H1,
    ]) {
        // SAFETY: hwnd is a live top-level window; `value` is a 4-byte BOOL.
        *slot = unsafe {
            DwmSetWindowAttribute(hwnd, attr, (&value as *const i32).cast::<c_void>(), 4)
        };
    }
    (results[0], results[1])
}

struct ShellState {
    webview: Option<WebView>,
    backend: Box<dyn HostBackend>,
    remote: Option<Arc<EngineLink>>,
    close: CloseMachine,
    hwnd: isize,
    tray: Option<Tray>,
    visible: bool,
    exit_requested: bool,
    started: Instant,
}

impl ShellState {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn eval(&self, js: &str) {
        if let Some(webview) = &self.webview {
            if let Err(e) = webview.evaluate_script(js) {
                eprintln!("[dx-shell] evaluate_script failed: {e}");
            }
        }
    }

    fn log(&mut self, level: &str, message: &str) {
        self.backend.shell_log(level, message);
    }
}

fn apply_theme(state: &mut ShellState) {
    let dark = state.backend.appearance().dark;
    let _ = apply_dwm_dark(state.hwnd, dark);
    state.eval(&theme_class_script(dark));
}

fn show_window_raw(hwnd: isize, show: bool) {
    // SAFETY: hwnd is the live tao window handle.
    unsafe {
        if show {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn save_geometry(state: &mut ShellState) {
    let mut win = Rect::default();
    let mut client = Rect::default();
    // SAFETY: both rects are valid for the duration of the calls.
    if unsafe { GetWindowRect(state.hwnd, &mut win) } == 0
        || unsafe { GetClientRect(state.hwnd, &mut client) } == 0
    {
        return;
    }
    // SAFETY: IsZoomed has no preconditions.
    let maximized = unsafe { IsZoomed(state.hwnd) } != 0;
    let (normal, frame_w, frame_h) = if maximized {
        // A maximized window's rect is inflated beyond the screen, so derive
        // the restored frame from the placement and the frame style instead.
        let mut wp = WindowPlacement {
            length: u32::try_from(std::mem::size_of::<WindowPlacement>()).unwrap_or(0),
            flags: 0,
            show_cmd: 0,
            pt_min: Point::default(),
            pt_max: Point::default(),
            rc_normal: win,
        };
        // SAFETY: wp.length is set and wp is writable.
        if unsafe { GetWindowPlacement(state.hwnd, &mut wp) } == 0 {
            return;
        }
        // SAFETY: style queries have no preconditions.
        let style = unsafe { GetWindowLongPtrW(state.hwnd, GWL_STYLE) } as u32;
        let ex_style = unsafe { GetWindowLongPtrW(state.hwnd, GWL_EXSTYLE) } as u32;
        let mut adj = Rect::default();
        // SAFETY: adj is writable; AdjustWindowRectEx only reads the styles.
        if unsafe { AdjustWindowRectEx(&mut adj, style, 0, ex_style) } == 0 {
            return;
        }
        (wp.rc_normal, adj.right - adj.left, adj.bottom - adj.top)
    } else {
        (
            win,
            (win.right - win.left) - (client.right - client.left),
            (win.bottom - win.top) - (client.bottom - client.top),
        )
    };
    if let Some(mut g) = inner_geometry(normal, frame_w, frame_h) {
        g.maximized = maximized;
        state.backend.save_geometry(g);
    }
}

fn hide_to_tray(state: &mut ShellState) {
    if state.tray.is_none() {
        // No tray icon: hiding would lose the window, so treat it as quit.
        begin_shutdown(state, ShutdownReason::Quit);
        return;
    }
    save_geometry(state);
    show_window_raw(state.hwnd, false);
    state.visible = false;
    state.backend.ui_event(UiEvent::HiddenToTray);
    state.log("debug", "window hidden to tray");
}

fn show_window(state: &mut ShellState) {
    // SAFETY: hwnd is the live tao window handle.
    unsafe {
        if IsIconic(state.hwnd) != 0 {
            ShowWindow(state.hwnd, SW_RESTORE);
        } else {
            ShowWindow(state.hwnd, SW_SHOW);
        }
        SetForegroundWindow(state.hwnd);
    }
    state.visible = true;
    state.backend.ui_event(UiEvent::Shown);
    state.log("debug", "window shown from tray");
}

fn begin_shutdown(state: &mut ShellState, reason: ShutdownReason) {
    if state.exit_requested {
        return;
    }
    let _ = state.close.on_quit_chosen();
    if state.close.state() != CloseState::Quitting {
        return;
    }
    state.log("debug", &format!("shutdown requested: {reason:?}"));
    save_geometry(state);
    show_window_raw(state.hwnd, false);
    state.visible = false;
    // Remove the tray icon before the backend shutdown so no stray clicks arrive.
    state.tray = None;
    state.backend.shutdown(reason);
    if let Some(link) = &state.remote {
        // Give the IPC worker a bounded moment to deliver the shutdown request
        // to the Engine and wait for it to disconnect; the UI thread is about
        // to leave the message loop and the process would kill the worker.
        link.join(Duration::from_millis(REMOTE_SHUTDOWN_WAIT_MS));
    }
    state.exit_requested = true;
    state.close.finish();
}

fn ask_close_js() -> &'static str {
    "if (typeof window.__dxAskHost === 'function') { window.__dxAskHost(); } else if (typeof window.askClose === 'function') { window.askClose(); }"
}

fn handle_close_request(state: &mut ShellState) -> &'static str {
    let now = state.now_ms();
    let action = state.backend.close_action();
    match state.close.on_close_request(now, action) {
        CloseDecision::RunShutdown => {
            begin_shutdown(state, ShutdownReason::Quit);
            "quit"
        }
        CloseDecision::HideToTray => {
            hide_to_tray(state);
            "tray"
        }
        CloseDecision::Ask => {
            state.eval(ask_close_js());
            "ask"
        }
        CloseDecision::Ignore => match state.close.state() {
            CloseState::Quitting | CloseState::Done => "quit",
            CloseState::Asking { .. } => "ask",
            CloseState::Idle => "tray",
        },
    }
}

fn win_action(state: &mut ShellState, action: Option<WinAction>) -> Value {
    match action {
        Some(WinAction::Min) => {
            // SAFETY: hwnd is the live window handle.
            unsafe { ShowWindow(state.hwnd, SW_MINIMIZE) };
            Value::Bool(true)
        }
        Some(WinAction::Max) => {
            // SAFETY: hwnd is the live window handle.
            let maximized = unsafe { IsZoomed(state.hwnd) } != 0;
            // SAFETY: hwnd is the live window handle.
            unsafe {
                ShowWindow(state.hwnd, if maximized { SW_RESTORE } else { SW_MAXIMIZE });
            }
            state.backend.ui_event(UiEvent::MaxChanged(!maximized));
            Value::Bool(true)
        }
        Some(WinAction::Menu) => {
            state.eval("var m=document.getElementById('btnMenu'); if(m && !m.classList.contains('hidden') && m.offsetParent !== null) { m.click(); }");
            Value::Bool(true)
        }
        Some(WinAction::Close) => Value::String(handle_close_request(state).to_string()),
        Some(WinAction::Tray) => {
            // The page chose "hide to tray" (may answer a pending ask dialog).
            let _ = state.close.on_tray_chosen();
            if state.visible {
                hide_to_tray(state);
            }
            Value::String("tray".to_string())
        }
        None => Value::Bool(true),
    }
}

fn start_window_drag(hwnd: isize) {
    // SAFETY: hwnd is the live window handle; the posted message starts the
    // system move loop after the current IPC callback returns.
    unsafe {
        ReleaseCapture();
        PostMessageW(hwnd, WINDOW_NCLBUTTONDOWN, HIT_TEST_CAPTION, 0);
    }
}

fn handle_ipc(state: &Rc<RefCell<ShellState>>, body: &str) {
    let mut s = state.borrow_mut();
    let req = match parse_request(body) {
        Ok(req) => req,
        Err(e) => {
            s.log("err", &format!("IPC 请求无效: {}", e.message));
            let env = envelope_err(0, e.code, &e.message);
            s.eval(&response_script(0, &env));
            return;
        }
    };
    let id = req.id;
    if let Some(link) = s.remote.clone() {
        let handled = match req.method.as_str() {
            "snapshot" => {
                let env = envelope_ok(id, link.snapshot_json());
                s.eval(&response_script(id, &env));
                link.request_refresh();
                true
            }
            "logs" => {
                let since = match req.args.first() {
                    None | Some(Value::Null) => 0u64,
                    Some(value) => match value.as_u64() {
                        Some(value) => value,
                        None => {
                            let env = envelope_err(id, E_BAD_ARGS, "logs 的 seq 必须是非负整数。");
                            s.eval(&response_script(id, &env));
                            return;
                        }
                    },
                };
                link.submit_logs(id, since);
                true
            }
            "act" => {
                let Some(name) = req.args.first().and_then(Value::as_str).map(str::to_string)
                else {
                    s.log("err", "act 缺少名称");
                    let env = envelope_err(id, E_BAD_ARGS, "act 需要名称。");
                    s.eval(&response_script(id, &env));
                    return;
                };
                let payload = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
                link.submit_act(id, name, payload);
                true
            }
            _ => false,
        };
        if handled {
            return;
        }
    }
    let result: Result<Value, BridgeError> = match req.method.as_str() {
        "snapshot" => Ok(s.backend.snapshot()),
        "logs" => dispatch_logs(s.backend.as_mut(), &req.args),
        "act" => {
            let Some(name) = req.args.first().and_then(Value::as_str).map(str::to_string) else {
                s.log("err", "act 缺少名称");
                let env = envelope_err(id, E_BAD_ARGS, "act 需要名称。");
                s.eval(&response_script(id, &env));
                return;
            };
            let payload = req.args.get(1).cloned().unwrap_or_else(|| json!({}));
            let outcome = dispatch_act(s.backend.as_mut(), &name, &payload);
            let env = envelope_ok(id, outcome.result);
            s.eval(&response_script(id, &env));
            if outcome.theme_changed {
                apply_theme(&mut s);
            }
            if outcome.quit {
                begin_shutdown(&mut s, ShutdownReason::Quit);
            }
            return;
        }
        "drag" => {
            let env = envelope_ok(id, Value::Bool(true));
            s.eval(&response_script(id, &env));
            start_window_drag(s.hwnd);
            return;
        }
        "win" => {
            let action = req.args.first().and_then(Value::as_str);
            let value = win_action(&mut s, action.and_then(parse_win_action));
            let env = envelope_ok(id, value);
            s.eval(&response_script(id, &env));
            return;
        }
        "theme_frame" => {
            apply_theme(&mut s);
            let env = envelope_ok(id, Value::Bool(true));
            s.eval(&response_script(id, &env));
            return;
        }
        "__jserror" => {
            let msg = req.args.first().and_then(Value::as_str).unwrap_or("");
            s.log("err", &format!("JS error: {msg}"));
            return;
        }
        "askcancel" => {
            s.close.on_ask_cancelled();
            return;
        }
        other => Err(BridgeError::new(
            E_UNKNOWN_METHOD,
            format!("未知桥接方法：{other}"),
        )),
    };
    let env = match result {
        Ok(value) => envelope_ok(id, value),
        Err(e) => {
            s.log("err", &e.message);
            envelope_err(id, e.code, &e.message)
        }
    };
    s.eval(&response_script(id, &env));
}

fn poll_channels(
    state: &Rc<RefCell<ShellState>>,
    session_rx: &Receiver<SessionEvent>,
    tray_rx: &Option<Receiver<TrayEvent>>,
) {
    drain_remote(state);
    while let Ok(event) = session_rx.try_recv() {
        match event {
            SessionEvent::QueryEndSession => {
                state
                    .borrow_mut()
                    .log("info", "windows is querying whether the session can end");
            }
            SessionEvent::EndSession => {
                state
                    .borrow_mut()
                    .log("warn", "windows session is ending; closing the UI");
                begin_shutdown(&mut state.borrow_mut(), ShutdownReason::PowerOff);
            }
            SessionEvent::PowerSuspend => {
                state.borrow_mut().log("info", "system is about to suspend");
            }
            SessionEvent::PowerResume => {
                state
                    .borrow_mut()
                    .log("info", "system resumed from suspend");
            }
        }
    }
    if let Some(rx) = tray_rx {
        while let Ok(event) = rx.try_recv() {
            match event {
                TrayEvent::Show | TrayEvent::MenuShow => show_window(&mut state.borrow_mut()),
                TrayEvent::MenuExit => {
                    let mut s = state.borrow_mut();
                    let _ = s.close.on_quit_chosen();
                    begin_shutdown(&mut s, ShutdownReason::Quit);
                }
            }
        }
    }
    let mut s = state.borrow_mut();
    if s.backend.wants_quit() {
        let _ = s.close.on_quit_chosen();
        begin_shutdown(&mut s, ShutdownReason::Quit);
    }
    if let CloseState::Asking { .. } = s.close.state() {
        let now = s.now_ms();
        if s.close.on_ask_timeout(now) == CloseDecision::HideToTray {
            hide_to_tray(&mut s);
        }
    }
}

/// Applies messages queued by the Engine IPC worker thread to the UI.
fn drain_remote(state: &Rc<RefCell<ShellState>>) {
    let Some(link) = state.borrow().remote.clone() else {
        return;
    };
    for msg in link.poll() {
        let Ok(mut s) = state.try_borrow_mut() else {
            return;
        };
        match msg {
            UiMsg::Eval(script) => s.eval(&script),
            UiMsg::Theme(_) => apply_theme(&mut s),
            UiMsg::Quit => {
                let _ = s.close.on_quit_chosen();
                begin_shutdown(&mut s, ShutdownReason::Quit);
            }
        }
    }
}

/// Runs the native shell. See [`crate::run_gui`].
pub fn run(options: GuiOptions, backend: Box<dyn HostBackend>) -> Result<i32, ShellError> {
    run_with(options, backend, None)
}

/// Runs the native shell against a separate Engine process. See [`crate::run_gui_remote`].
pub fn run_remote(options: GuiOptions, link: Arc<EngineLink>) -> Result<i32, ShellError> {
    let backend: Box<dyn HostBackend> = Box::new(RemoteBackend::new(Arc::clone(&link)));
    run_with(options, backend, Some(link))
}

fn run_with(
    options: GuiOptions,
    mut backend: Box<dyn HostBackend>,
    remote: Option<Arc<EngineLink>>,
) -> Result<i32, ShellError> {
    let _single = if remote.is_some() {
        // The launcher already owns the single-instance gate before it starts
        // the Engine, so the shell must not race it with a second mutex.
        None
    } else {
        match SingleInstance::acquire(&single::instance_name())? {
            Some(guard) => Some(guard),
            None => {
                let _ = single::activate_existing(WINDOW_TITLE);
                return Ok(0);
            }
        }
    };
    let (_session_hook, session_rx) = SessionHook::spawn()?;
    backend.shell_log(
        "debug",
        &format!("dx-shell stage {} starting", crate::STAGE),
    );

    // tao 0.38's Windows backend does not reliably arm ControlFlow::WaitUntil timers while the
    // loop is idle (process_control_flow only runs from WM_PAINT paths), so a 100 ms WaitUntil
    // never fires when nothing else wakes the loop: session/tray channel messages posted from
    // other threads were never polled. Wake the loop through the tao user-event proxy instead.
    let event_loop = EventLoopBuilder::<ShellUserEvent>::with_user_event().build();
    let wake_proxy = event_loop.create_proxy();
    if let Some(link) = &remote {
        let wake_proxy = event_loop.create_proxy();
        link.set_wake(Box::new(move || {
            let _ = wake_proxy.send_event(ShellUserEvent::Wake);
        }));
    }
    std::thread::Builder::new()
        .name("dx-shell-wake".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(WAKE_INTERVAL_MS));
            if wake_proxy.send_event(ShellUserEvent::Wake).is_err() {
                break;
            }
        })
        .ok();
    // Listen for second launches on a named event. Waking the window from
    // inside this (possibly elevated) process is the only reliable way to show
    // it after a non-elevated second instance started from the shortcut: UIPI
    // silently rejects ShowWindow from a lower integrity level.
    match single::ActivateSignal::create(&single::activate_event_name()) {
        Ok(signal) => {
            let activate_proxy = event_loop.create_proxy();
            std::thread::Builder::new()
                .name("dx-shell-activate".into())
                .spawn(move || {
                    while signal.wait(u32::MAX) {
                        if activate_proxy.send_event(ShellUserEvent::Activate).is_err() {
                            break;
                        }
                    }
                })
                .ok();
        }
        Err(e) => backend.shell_log("debug", &format!("activation event unavailable: {e}")),
    }
    let minimized = options.minimized;
    let stream_on_start = options.stream;
    let geometry = backend.saved_geometry().filter(geometry_usable);
    let mut builder = WindowBuilder::new()
        .with_title(WINDOW_TITLE)
        .with_inner_size(LogicalSize::new(
            DEFAULT_WINDOW_SIZE.0,
            DEFAULT_WINDOW_SIZE.1,
        ))
        .with_min_inner_size(LogicalSize::new(MIN_WINDOW_SIZE.0, MIN_WINDOW_SIZE.1))
        .with_visible(!minimized);
    if let Some(g) = geometry {
        builder = builder
            .with_inner_size(PhysicalSize::new(g.width, g.height))
            .with_position(PhysicalPosition::new(g.x, g.y));
    }
    let window = builder
        .build(&event_loop)
        .map_err(|e| ShellError::Window(e.to_string()))?;
    let hwnd = window.hwnd();
    // 3.2.1: give the window/taskbar the real DroidExtend icon (the Rust shell
    // never assigned one and showed the generic Windows icon).
    let icons = AppIcons::load();
    icons.apply(hwnd);
    let dark = backend.appearance().dark;
    let (hr20, hr19) = apply_dwm_dark(hwnd, dark);
    backend.shell_log(
        "debug",
        &format!("window created hwnd=0x{hwnd:x} dark={dark} dwm20={hr20} dwm19={hr19}"),
    );

    if let Some(dir) = &options.data_dir {
        std::fs::create_dir_all(dir).map_err(|e| {
            ShellError::WebView(format!("创建 WebView2 数据目录失败 {}: {e}", dir.display()))
        })?;
    }
    let mut web_context = WebContext::new(options.data_dir.clone());
    let state = Rc::new(RefCell::new(ShellState {
        webview: None,
        backend,
        remote,
        close: CloseMachine::new(DEFAULT_ASK_TIMEOUT_MS),
        hwnd,
        tray: None,
        visible: !minimized,
        exit_requested: false,
        started: Instant::now(),
    }));
    let state_ipc = Rc::clone(&state);
    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_initialization_script(assets::SHIM_JS)
        .with_custom_protocol("dx".into(), move |_id, req: wry::http::Request<Vec<u8>>| {
            let path = req.uri().path().to_string();
            match assets::lookup(&path) {
                Some(asset) => wry::http::Response::builder()
                    .status(200)
                    .header("Content-Type", asset.content_type)
                    .header("Cache-Control", "no-store")
                    .body(std::borrow::Cow::Owned(asset.body.to_vec()))
                    .unwrap_or_else(|_| {
                        wry::http::Response::new(std::borrow::Cow::Owned(Vec::new()))
                    }),
                None => wry::http::Response::builder()
                    .status(404)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(std::borrow::Cow::Owned(b"not found".to_vec()))
                    .unwrap_or_else(|_| {
                        wry::http::Response::new(std::borrow::Cow::Owned(Vec::new()))
                    }),
            }
        })
        .with_url(assets::INDEX_URL)
        .with_devtools(false)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body().clone();
            handle_ipc(&state_ipc, &body);
        })
        .build(&window)
        .map_err(|e| ShellError::WebView(e.to_string()))?;
    {
        let mut s = state.borrow_mut();
        s.webview = Some(webview);
        s.log("debug", "webview built");
        apply_theme(&mut s);
    }

    let tray_rx = match Tray::spawn(WINDOW_TITLE) {
        Ok((tray, rx)) => {
            state.borrow_mut().tray = Some(tray);
            state.borrow_mut().log("debug", "tray icon ready");
            Some(rx)
        }
        Err(e) => {
            state
                .borrow_mut()
                .log("debug", &format!("tray unavailable: {e}"));
            None
        }
    };
    let plan = plan_startup(minimized, tray_rx.is_some(), stream_on_start);
    if plan.hidden_to_tray {
        let mut s = state.borrow_mut();
        s.backend.ui_event(UiEvent::HiddenToTray);
        s.log("debug", "started minimized to tray");
    } else if plan.show_window {
        let mut s = state.borrow_mut();
        show_window_raw(hwnd, true);
        s.visible = true;
        s.log(
            "warn",
            "no tray icon; showing the window instead of minimizing",
        );
    }
    if plan.auto_stream {
        let mut s = state.borrow_mut();
        match startup_act_route(s.remote.is_some()) {
            StartupActRoute::Engine => {
                if let Some(link) = s.remote.clone() {
                    link.submit_act_ignore(STREAM_START_ACT, json!({}));
                    s.log("debug", "autoStream forwarded to the Engine");
                }
            }
            StartupActRoute::Local => {
                let outcome = dispatch_act(s.backend.as_mut(), STREAM_START_ACT, &json!({}));
                s.log("debug", &format!("autoStream result: {}", outcome.result));
            }
        }
    }

    let state_ev = Rc::clone(&state);
    let mut pending_close = false;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        // WebView2's EvaluateScript (and ShowWindow) can pump Win32 messages
        // synchronously, re-entering this handler while an IPC call still holds
        // the state borrow. Never panic on re-entry: mark close requests as
        // pending and process them on the next wake tick instead.
        let is_close = matches!(
            event,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
        );
        if is_close {
            pending_close = true;
        }
        if matches!(event, Event::LoopDestroyed) {
            if let Ok(mut s) = state_ev.try_borrow_mut() {
                s.log("debug", "message loop destroyed");
            }
            return;
        }
        let wake = matches!(event, Event::UserEvent(ShellUserEvent::Wake));
        let activate = matches!(event, Event::UserEvent(ShellUserEvent::Activate));
        if !is_close && !wake && !activate {
            return;
        }
        if let Ok(mut s) = state_ev.try_borrow_mut() {
            if pending_close {
                pending_close = false;
                let _ = handle_close_request(&mut s);
            }
            if activate && !s.exit_requested {
                show_window(&mut s);
            }
            drop(s);
            if wake {
                poll_channels(&state_ev, &session_rx, &tray_rx);
            }
        }
        if let Ok(s) = state_ev.try_borrow() {
            if s.exit_requested {
                *control_flow = ControlFlow::Exit;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_win_actions() {
        assert_eq!(parse_win_action("min"), Some(WinAction::Min));
        assert_eq!(parse_win_action("max"), Some(WinAction::Max));
        assert_eq!(parse_win_action("dbl"), Some(WinAction::Max));
        assert_eq!(parse_win_action("menu"), Some(WinAction::Menu));
        assert_eq!(parse_win_action("close"), Some(WinAction::Close));
        assert_eq!(parse_win_action("tray"), Some(WinAction::Tray));
        assert_eq!(parse_win_action("bogus"), None);
        assert_eq!(parse_win_action(""), None);
    }

    #[test]
    fn theme_script_is_ascii_and_matches_contract() {
        let dark = theme_class_script(true);
        assert!(dark.is_ascii());
        assert!(dark.contains("classList.toggle('light', false)"));
        let light = theme_class_script(false);
        assert!(light.contains("classList.toggle('light', true)"));
    }

    #[test]
    fn geometry_sanity() {
        assert!(geometry_usable(&WindowGeometry {
            x: 0,
            y: 0,
            width: 1000,
            height: 640,
            maximized: false
        }));
        assert!(!geometry_usable(&WindowGeometry {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
            maximized: false
        }));
        assert!(!geometry_usable(&WindowGeometry {
            x: 0,
            y: 0,
            width: 99_999,
            height: 640,
            maximized: false
        }));
    }

    #[test]
    fn startup_plan_only_hides_when_tray_exists() {
        assert_eq!(
            plan_startup(false, true, false),
            StartupPlan {
                hidden_to_tray: false,
                show_window: false,
                auto_stream: false
            }
        );
        assert_eq!(
            plan_startup(true, true, false),
            StartupPlan {
                hidden_to_tray: true,
                show_window: false,
                auto_stream: false
            }
        );
        assert_eq!(
            plan_startup(true, false, false),
            StartupPlan {
                hidden_to_tray: false,
                show_window: true,
                auto_stream: false
            }
        );
        assert!(plan_startup(false, true, true).auto_stream);
        assert_eq!(STREAM_START_ACT, "autoStream");
        assert!(crate::bridge::ACT_NAMES.contains(&STREAM_START_ACT));
    }

    #[test]
    fn startup_act_uses_the_engine_link_in_dual_process_mode() {
        assert_eq!(startup_act_route(false), StartupActRoute::Local);
        assert_eq!(startup_act_route(true), StartupActRoute::Engine);
    }

    #[test]
    fn ask_close_script_only_targets_page_hook() {
        let js = ask_close_js();
        assert!(js.is_ascii());
        assert!(js.contains("window.askClose"));
    }

    #[test]
    fn geometry_stores_inner_size_and_normal_position() {
        // Outer frame is 18x47 bigger than the client area (1000x640 @ 125%).
        let win = Rect {
            left: 320,
            top: 320,
            right: 1286 + 320,
            bottom: 847 + 320,
        };
        let g = inner_geometry(win, 18, 47).expect("usable");
        assert_eq!((g.width, g.height), (1268, 800));
        assert_eq!((g.x, g.y), (320, 320));
        // Restoring the saved inner size reproduces the same outer frame.
        assert_eq!((g.width + 18, g.height + 47), (1286, 847));
        // A maximized window saves its restored frame, not the screen size.
        let normal = Rect {
            left: 100,
            top: 120,
            right: 100 + 1268,
            bottom: 120 + 847,
        };
        let g2 = inner_geometry(normal, 18, 47).expect("usable");
        assert_eq!((g2.width, g2.height), (1250, 800));
        assert_eq!((g2.x, g2.y), (100, 120));
        // Minimized windows (collapsed to the taskbar) are not worth saving.
        let tiny = Rect {
            left: -32000,
            top: -32000,
            right: -31840,
            bottom: -31970,
        };
        assert!(inner_geometry(tiny, 18, 47).is_none());
    }
}
