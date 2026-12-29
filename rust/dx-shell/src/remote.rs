//! Engine link owned by the UI process (stage 5 of the dual-process split).
//!
//! The UI process hosts only the window and the WebView; all application state
//! lives in the Engine process. [`EngineLink`] owns one dedicated IPC thread
//! that:
//!
//! * starts the Engine process when needed and connects to its named pipe
//!   (`dx-ipc` client), waiting for the Engine to become ready,
//! * performs the `hello` handshake and reads `ui_boot` so the window can be
//!   created with the persisted theme/geometry (bounded startup wait),
//! * executes bridge requests (`act` / `logs`) and answers `snapshot` from a
//!   cached copy, delivering every reply to the page through the tao event
//!   loop (the UI thread never blocks on the pipe),
//! * detects a dead connection, restarts the Engine when it exited and
//!   reconnects with exponential backoff,
//! * asks the Engine to run the application shutdown flow when the UI exits.
//!
//! The page keeps its 400 ms `snapshot` / `logs` polling loop; the worker
//! refreshes the cached snapshot in the background so a page poll never has to
//! wait for an IPC round trip.

#![allow(clippy::too_many_lines)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use dx_core::job::{JobAccounting, JobStats};
use dx_engine_protocol::{
    Capabilities, ClientInfo, ClientProtocolVersion, ErrorCode, Event as EngineEvent, HelloRequest,
    ProtocolError, Request, ResponseData, UiActRequest, UiBootReply, UiEventRequest, UiGeometry,
    UiGeometryRequest, UiLogsRequest, UiShutdownReason, UiShutdownRequest, PROTOCOL_VERSION,
};
use dx_ipc::{default_pipe_name, ClientConfig, IpcClient, IpcError, IpcLimits};

use crate::bridge::{
    envelope_err, envelope_ok, response_script, Appearance, CloseAction, HostBackend,
    ShutdownReason, UiEvent, WindowGeometry, E_BUSY, E_ENGINE, E_INTERNAL,
};
use crate::ShellError;

/// How long the shell waits for the first Engine handshake before the window
/// is created with defaults (the worker keeps reconnecting in the background).
const STARTUP_WAIT: Duration = Duration::from_secs(8);
/// Timeout of one `ui_boot` / `ui_snapshot` / `ui_logs` request.
const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout of a `ui_act` request (some acts run installers or diagnostics).
const ACT_TIMEOUT: Duration = Duration::from_secs(120);
/// Minimum interval between cached snapshot refreshes while connected.
const SNAPSHOT_INTERVAL: Duration = Duration::from_millis(300);
/// First reconnect delay after a disconnect.
const RECONNECT_MIN: Duration = Duration::from_millis(250);
/// Longest reconnect delay.
const RECONNECT_MAX: Duration = Duration::from_secs(2);
/// Delay between connect attempts right after the Engine was spawned.
const SPAWN_RETRY: Duration = Duration::from_millis(120);
/// Per-attempt connect timeout for the named pipe.
const CONNECT_ATTEMPT: Duration = Duration::from_millis(700);
/// Consecutive pipe failures against a live Engine child before it is replaced.
const MAX_FAILED_CONNECTS: u32 = 6;
/// Spawn attempts that exited without a successful handshake before the worker
/// stops respawning and only retries connecting (another Engine may own the
/// session, e.g. after a UI restart).
const MAX_SPAWN_EXITS: u32 = 3;
/// How long the worker waits for the Engine process to exit after `ui_shutdown`.
const EXIT_WAIT: Duration = Duration::from_secs(5);
/// Event polling slice while connected (keeps command latency low).
const EVENT_WAIT_MS: u64 = 15;
/// Interval between Engine process accounting refreshes while connected.
const STATS_INTERVAL: Duration = Duration::from_secs(2);

/// Environment variable naming an explicit Engine executable (tests / portable).
const ENV_ENGINE_EXE: &str = "DX_ENGINE_EXE";
/// Environment variable naming an explicit IPC pipe (tests).
const ENV_ENGINE_PIPE: &str = "DX_ENGINE_PIPE";

/// Connection state of the Engine link, mirrored into the page's snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    /// The Engine process was started and the link is waiting for it.
    Starting,
    /// The handshake succeeded and requests are being served.
    Connected,
    /// No Engine is reachable; the link keeps retrying with backoff.
    Disconnected,
    /// A previous connection dropped (or a shutting-down Engine is busy); the
    /// link is reconnecting.
    Reconnecting,
    /// The Engine speaks an incompatible protocol version.
    Incompatible,
}

impl EngineState {
    /// Stable wire name used in the snapshot's `engine.state` field.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Connected => "connected",
            Self::Disconnected => "disconnected",
            Self::Reconnecting => "reconnecting",
            Self::Incompatible => "incompatible",
        }
    }

    /// Short status-bar label (the page is zh-CN only).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Starting => "正在启动引擎…",
            Self::Connected => "已连接",
            Self::Disconnected => "引擎未启动",
            Self::Reconnecting => "正在重连引擎…",
            Self::Incompatible => "引擎版本不兼容",
        }
    }

    /// Status dot class (`green` / `yellow` / `red`, see `style.css`).
    #[must_use]
    pub const fn dot(self) -> &'static str {
        match self {
            Self::Connected => "green",
            Self::Starting | Self::Reconnecting => "yellow",
            Self::Disconnected | Self::Incompatible => "red",
        }
    }
}

/// How the UI launches the Engine process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineLaunch {
    /// Full named-pipe path the Engine listens on.
    pub pipe: String,
    /// Engine executable.
    pub exe: PathBuf,
    /// Arguments passed to the Engine (`--pipe <pipe> --ui-exe <exe> ...`).
    pub args: Vec<OsString>,
}

impl EngineLaunch {
    /// Resolves the Engine executable and pipe for this UI launch.
    ///
    /// * pipe: `DX_ENGINE_PIPE`, else the per-user default from `dx-ipc`.
    /// * exe: `DX_ENGINE_EXE`, else `DroidExtend.Engine.exe` next to this
    ///   executable, else `dx-engine.exe` next to it.
    pub fn for_ui(args: &[OsString]) -> Result<Self, ShellError> {
        let pipe = resolve_pipe()?;
        let exe = find_engine_exe()?;
        let ui = std::env::current_exe()
            .map_err(|e| ShellError::System(format!("无法确定当前程序路径：{e}")))?;
        Ok(Self {
            args: build_engine_args(&pipe, &ui, args),
            pipe,
            exe,
        })
    }

    /// Spawns the Engine process with hidden console output.
    fn spawn(&self) -> Result<Child, String> {
        let mut command = Command::new(&self.exe);
        command
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
            .spawn()
            .map_err(|e| format!("无法启动引擎 {}：{e}", self.exe.display()))
    }
}

/// Determines the IPC pipe: explicit env override, else per-user default.
pub fn resolve_pipe() -> Result<String, ShellError> {
    if let Some(pipe) = std::env::var_os(ENV_ENGINE_PIPE) {
        let pipe = pipe.to_string_lossy().trim().to_string();
        if !pipe.is_empty() {
            return Ok(pipe);
        }
    }
    default_pipe_name().map_err(|e| ShellError::System(format!("无法确定引擎管道名：{e}")))
}

/// Locates the Engine executable (`DX_ENGINE_EXE`, then well-known names).
pub fn find_engine_exe() -> Result<PathBuf, ShellError> {
    if let Some(exe) = std::env::var_os(ENV_ENGINE_EXE) {
        let exe = PathBuf::from(exe);
        if exe.is_file() {
            return Ok(exe);
        }
        return Err(ShellError::System(format!(
            "DX_ENGINE_EXE 指向的引擎不存在：{}",
            exe.display()
        )));
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .ok_or_else(|| ShellError::System("无法确定当前程序目录".to_string()))?;
    for name in ["DroidExtend.Engine.exe", "dx-engine.exe"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(ShellError::System(format!(
        "找不到引擎程序（{} 同目录下应有 DroidExtend.Engine.exe）",
        dir.display()
    )))
}

/// Translates the UI's own arguments into the Engine daemon arguments.
///
/// UI-only flags (`--minimized`, `--no-elevate`) stay in the UI; `--data-dir`,
/// `--config` and `--stream` are forwarded; the pipe and UI executable are
/// always provided explicitly.
#[must_use]
pub fn build_engine_args(pipe: &str, ui_exe: &std::path::Path, args: &[OsString]) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec![
        "--pipe".into(),
        pipe.into(),
        "--ui-exe".into(),
        ui_exe.as_os_str().to_os_string(),
    ];
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if text == "--stream" {
            out.push("--ui-stream".into());
        } else if text == "--data-dir" || text == "--config" {
            if let Some(value) = iter.peek() {
                out.push(text.into_owned().into());
                out.push((*value).clone());
                iter.next();
            }
        } else if let Some(value) = text.strip_prefix("--data-dir=") {
            out.push("--data-dir".into());
            out.push(value.into());
        } else if let Some(value) = text.strip_prefix("--config=") {
            out.push("--config".into());
            out.push(value.into());
        }
    }
    out
}

/// One message from the IPC worker to the UI thread.
#[derive(Debug, Clone)]
pub enum UiMsg {
    /// `window.__dxResolve(id, envelope)` script to evaluate.
    Eval(String),
    /// The resolved appearance changed (dark/light).
    Theme(bool),
    /// The Engine asked the application to quit.
    Quit,
}

/// One command from the UI thread to the IPC worker.
enum WorkerCmd {
    /// `act(name, payload)` request; `id` is the page's correlation id.
    Act {
        id: u64,
        name: String,
        payload: Value,
    },
    /// Fire-and-forget act from the shell itself (no page correlation id);
    /// the Engine's reply is dropped. Used by the startup `autoStream` dispatch.
    ActIgnore { name: String, payload: Value },
    /// `logs(since)` request.
    Logs { id: u64, since: u64 },
    /// Refresh the cached snapshot as soon as possible.
    Refresh,
    /// Shell lifecycle event to forward to the Engine.
    UiEvent { event: &'static str, payload: Value },
    /// Window geometry to persist.
    Geometry(WindowGeometry),
    /// Shell-side log line (forwarded through the `log` act).
    LogLine {
        level: &'static str,
        message: String,
    },
    /// UI exit: run the Engine shutdown flow and stop the worker.
    Shutdown(ShutdownReason),
}

/// State shared between the UI thread and the worker.
struct Shared {
    cmd: Mutex<Sender<WorkerCmd>>,
    cache: Mutex<LinkCache>,
    wake: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

impl Shared {
    /// Wakes the UI event loop; no-op until the shell installed its proxy.
    fn wake(&self) {
        if let Ok(wake) = self.wake.lock() {
            if let Some(wake) = wake.as_ref() {
                wake();
            }
        }
    }
}

/// Anything the UI thread may read without waiting for the Engine.
struct LinkCache {
    state: EngineState,
    detail: String,
    epoch: u64,
    dark: bool,
    close_action: CloseAction,
    geometry: Option<WindowGeometry>,
    lang: String,
    snapshot: Option<Value>,
    /// PID of the Engine process the link is talking to (from `ui_boot`).
    pid: Option<u32>,
    /// Engine/application version reported by `ui_boot`.
    version: String,
    /// Unix epoch milliseconds when the Engine process started (`ui_boot`).
    started_at_ms: u64,
    /// Negotiated protocol version rendered as `major.minor`.
    protocol: String,
    /// Exit status text of the last Engine process that ended, if any.
    last_exit: Option<String>,
    /// Engine process restarts after a previous connection existed.
    restarts: u32,
    /// Restarts caused by an unsuccessful Engine exit status.
    crashes: u32,
    /// Job accounting of the current Engine process (peak memory, CPU time).
    stats: Option<JobStats>,
}

impl LinkCache {
    fn new() -> Self {
        Self {
            state: EngineState::Starting,
            detail: String::new(),
            epoch: 0,
            dark: Appearance::default().dark,
            close_action: CloseAction::default(),
            geometry: None,
            lang: "zh".to_string(),
            snapshot: None,
            pid: None,
            version: String::new(),
            started_at_ms: 0,
            protocol: String::new(),
            last_exit: None,
            restarts: 0,
            crashes: 0,
            stats: None,
        }
    }

    /// Snapshot served to the page: the Engine's last snapshot with the link
    /// state injected; while disconnected the status fields say so.
    fn snapshot_json(&self) -> Value {
        let connected = self.state == EngineState::Connected;
        let mut snap = match &self.snapshot {
            Some(value) => value.clone(),
            None => json!({
                "version": "",
                "statText": self.state.label(),
                "dot": self.state.dot(),
                "device": "",
                "note": self.detail,
                "metrics": { "cap": "—", "send": "—", "phone": "—", "lat": "—" },
                "display": "虚拟显示器 —",
                "gpu": "采集显卡 —",
                "summary": "",
                "form": {},
                "streaming": false,
                "busy": false,
                "stat": "",
            }),
        };
        if let Value::Object(map) = &mut snap {
            let mut engine = json!({
                "state": self.state.as_str(),
                "detail": self.detail,
                "epoch": self.epoch,
                "lang": self.lang,
                "pid": self.pid,
                "version": self.version,
                "started_at_ms": self.started_at_ms,
                "protocol": self.protocol,
                "crashes": self.crashes,
                "restarts": self.restarts,
            });
            if let Some(exit) = &self.last_exit {
                engine["last_exit"] = Value::String(exit.clone());
            }
            if let Some(stats) = &self.stats {
                engine["mem_bytes"] = json!(stats.peak_memory_bytes);
                engine["cpu_ms"] = json!(stats.total_user_ms.saturating_add(stats.total_kernel_ms));
                engine["active_processes"] = json!(stats.active_processes);
            }
            map.insert("engine".into(), engine);
            if !connected {
                map.insert(
                    "statText".into(),
                    Value::String(self.state.label().to_string()),
                );
                map.insert("dot".into(), Value::String(self.state.dot().to_string()));
                map.insert("streaming".into(), Value::Bool(false));
                map.insert("busy".into(), Value::Bool(false));
                if !self.detail.is_empty() {
                    map.insert("note".into(), Value::String(self.detail.clone()));
                }
            }
        }
        snap
    }
}

/// Handle of the Engine link used by the shell (`Arc<EngineLink>`).
pub struct EngineLink {
    shared: Arc<Shared>,
    inbox: Mutex<Receiver<UiMsg>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for EngineLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineLink")
            .field("state", &self.state())
            .finish()
    }
}

impl EngineLink {
    /// Starts the Engine process (if not running), waits up to [`STARTUP_WAIT`]
    /// for the handshake and returns the link. The worker keeps retrying in the
    /// background when the Engine is not reachable yet.
    ///
    /// `args` are the UI's own command-line arguments; the Engine-specific
    /// ones are derived by [`EngineLaunch::for_ui`].
    pub fn start(args: &[OsString]) -> Result<Arc<Self>, ShellError> {
        let launch = EngineLaunch::for_ui(args)?;
        Ok(Self::start_launch(launch))
    }

    /// Starts the link for an explicit launch specification (tests).
    #[must_use]
    pub fn start_launch(launch: EngineLaunch) -> Arc<Self> {
        let (cmd_tx, cmd_rx) = channel();
        let (msg_tx, msg_rx) = channel();
        let (boot_tx, boot_rx) = channel();
        let shared = Arc::new(Shared {
            cmd: Mutex::new(cmd_tx),
            cache: Mutex::new(LinkCache::new()),
            wake: Mutex::new(None),
        });
        let worker = Worker {
            launch,
            shared: Arc::clone(&shared),
            msg: msg_tx,
            cmd: cmd_rx,
            child: None,
            client: None,
            boot_tx: Some(boot_tx),
            had_connection: false,
            failed_connects: 0,
            spawn_exits: 0,
            backoff: RECONNECT_MIN,
            next_attempt: Instant::now(),
            next_snapshot: Instant::now(),
            refresh_due: false,
            quit: false,
            shutdown_sent: false,
            job: None,
            next_stats: Instant::now(),
        };
        let join = std::thread::Builder::new()
            .name("dx-shell-engine-link".into())
            .spawn(move || worker.run())
            .ok();
        // Bounded startup handshake: the window is created with the persisted
        // theme/geometry once `ui_boot` arrived, or with defaults on timeout.
        let _ = boot_rx.recv_timeout(STARTUP_WAIT);
        Arc::new(Self {
            shared,
            inbox: Mutex::new(msg_rx),
            join: Mutex::new(join),
        })
    }

    /// Installs the event-loop wake callback used by the worker.
    pub fn set_wake(&self, wake: Box<dyn Fn() + Send + Sync>) {
        if let Ok(mut slot) = self.shared.wake.lock() {
            *slot = Some(wake);
        }
    }

    /// Current link state.
    #[must_use]
    pub fn state(&self) -> EngineState {
        self.shared
            .cache
            .lock()
            .map_or(EngineState::Disconnected, |cache| cache.state)
    }

    /// Snapshot served to the page (cached snapshot + `engine` state).
    #[must_use]
    pub fn snapshot_json(&self) -> Value {
        self.shared
            .cache
            .lock()
            .map_or(Value::Null, |cache| cache.snapshot_json())
    }

    /// Appearance resolved from the last `ui_boot` / act reply.
    #[must_use]
    pub fn dark(&self) -> bool {
        self.shared.cache.lock().map_or(true, |cache| cache.dark)
    }

    /// Close-button action from the last `ui_boot` / act reply.
    #[must_use]
    pub fn close_action(&self) -> CloseAction {
        self.shared
            .cache
            .lock()
            .map_or(CloseAction::Ask, |cache| cache.close_action)
    }

    /// Saved window geometry from `ui_boot`.
    #[must_use]
    pub fn saved_geometry(&self) -> Option<WindowGeometry> {
        self.shared
            .cache
            .lock()
            .ok()
            .and_then(|cache| cache.geometry)
    }

    /// PID of the connected Engine process, when connected.
    #[must_use]
    pub fn engine_pid(&self) -> Option<u32> {
        self.shared.cache.lock().ok().and_then(|cache| cache.pid)
    }

    /// Sends a command to the worker; fails only when the worker is gone.
    fn send(&self, cmd: WorkerCmd) {
        if let Ok(sender) = self.shared.cmd.lock() {
            let _ = sender.send(cmd);
        }
    }

    /// Submits one `act(name, payload)` bridge request.
    pub fn submit_act(&self, id: u64, name: String, payload: Value) {
        self.send(WorkerCmd::Act { id, name, payload });
    }

    /// Forwards a shell-originated act to the Engine without waiting for or
    /// evaluating its reply (no page correlation id).
    pub fn submit_act_ignore(&self, name: &str, payload: Value) {
        self.send(WorkerCmd::ActIgnore {
            name: name.to_string(),
            payload,
        });
    }

    /// Submits one `logs(since)` bridge request.
    pub fn submit_logs(&self, id: u64, since: u64) {
        self.send(WorkerCmd::Logs { id, since });
    }

    /// Asks the worker to refresh the cached snapshot now.
    pub fn request_refresh(&self) {
        self.send(WorkerCmd::Refresh);
    }

    /// Forwards a shell lifecycle event (`hidden_to_tray`, `shown`, ...).
    pub fn notify_ui_event(&self, event: &'static str, payload: Value) {
        self.send(WorkerCmd::UiEvent { event, payload });
    }

    /// Persists the window geometry through the Engine.
    pub fn save_geometry(&self, geometry: WindowGeometry) {
        self.send(WorkerCmd::Geometry(geometry));
    }

    /// Writes a shell-side log line into the Engine's log.
    pub fn log_line(&self, level: &'static str, message: &str) {
        self.send(WorkerCmd::LogLine {
            level,
            message: message.to_string(),
        });
    }

    /// Asks the Engine to shut down; call once when the UI exits.
    pub fn shutdown(&self, reason: ShutdownReason) {
        self.send(WorkerCmd::Shutdown(reason));
    }

    /// Drains messages queued for the UI thread.
    #[must_use]
    pub fn poll(&self) -> Vec<UiMsg> {
        let mut out = Vec::new();
        let Ok(rx) = self.inbox.lock() else {
            return out;
        };
        while let Ok(msg) = rx.try_recv() {
            out.push(msg);
        }
        out
    }

    /// Waits (bounded) for the worker thread to finish after [`Self::shutdown`].
    pub fn join(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            let done = self.join.lock().ok().map_or(true, |handle| {
                handle.as_ref().map_or(true, |h| h.is_finished())
            });
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// A `HostBackend` that forwards everything to the Engine link.
pub struct RemoteBackend {
    link: Arc<EngineLink>,
}

impl RemoteBackend {
    /// Wraps the link as the shell's backend.
    #[must_use]
    pub fn new(link: Arc<EngineLink>) -> Self {
        Self { link }
    }
}

impl HostBackend for RemoteBackend {
    fn snapshot(&mut self) -> Value {
        self.link.snapshot_json()
    }

    fn logs(&mut self, _since: u64) -> Value {
        // Remote mode answers `logs` asynchronously in the shell; this is the
        // local-mode contract only.
        json!([])
    }

    fn act(&mut self, _name: crate::bridge::ActName, _payload: &Value) -> crate::bridge::ActReply {
        // Remote mode routes acts through the shell's deferred IPC path.
        crate::bridge::ActReply::Bool(false)
    }

    fn shutdown(&mut self, reason: ShutdownReason) {
        self.link.shutdown(reason);
    }

    fn appearance(&self) -> Appearance {
        Appearance {
            dark: self.link.dark(),
        }
    }

    fn close_action(&self) -> CloseAction {
        self.link.close_action()
    }

    fn saved_geometry(&self) -> Option<WindowGeometry> {
        self.link.saved_geometry()
    }

    fn save_geometry(&mut self, geometry: WindowGeometry) {
        self.link.save_geometry(geometry);
    }

    fn ui_event(&mut self, event: UiEvent) {
        let (name, payload) = match event {
            UiEvent::HiddenToTray => ("hidden_to_tray", json!({})),
            UiEvent::Shown => ("shown", json!({})),
            UiEvent::ThemeChanged(dark) => ("theme_changed", json!({ "dark": dark })),
            UiEvent::MaxChanged(maximized) => ("max_changed", json!({ "maximized": maximized })),
        };
        self.link.notify_ui_event(name, payload);
    }

    fn shell_log(&mut self, level: &str, message: &str) {
        let level = match level {
            "err" | "error" => "err",
            "warn" | "warning" => "warn",
            "debug" => "debug",
            _ => "info",
        };
        self.link.log_line(level, message);
    }
}

/// The IPC worker thread state.
struct Worker {
    launch: EngineLaunch,
    shared: Arc<Shared>,
    msg: Sender<UiMsg>,
    cmd: Receiver<WorkerCmd>,
    child: Option<Child>,
    client: Option<IpcClient>,
    boot_tx: Option<Sender<()>>,
    had_connection: bool,
    failed_connects: u32,
    spawn_exits: u32,
    backoff: Duration,
    next_attempt: Instant,
    next_snapshot: Instant,
    refresh_due: bool,
    quit: bool,
    shutdown_sent: bool,
    /// Job accounting for the current Engine child (never kills on close).
    job: Option<JobAccounting>,
    /// Next time the accounting is refreshed into the cache.
    next_stats: Instant,
}

impl Worker {
    fn run(mut self) {
        while !self.quit {
            if self.client.is_none() {
                let now = Instant::now();
                if now >= self.next_attempt {
                    self.try_connect();
                    continue;
                }
                let wait = self.next_attempt.saturating_duration_since(now);
                match self.cmd.recv_timeout(wait) {
                    Ok(cmd) => self.offline_command(cmd),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                continue;
            }
            // Connected: drain pending commands first.
            loop {
                match self.cmd.try_recv() {
                    Ok(cmd) => self.connected_command(cmd),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.quit = true;
                        break;
                    }
                }
                if self.quit || self.client.is_none() {
                    break;
                }
            }
            if self.quit {
                break;
            }
            if self.client.is_none() {
                continue;
            }
            self.poll_events();
            if self.client.is_some() {
                self.refresh_snapshot_if_due();
                self.refresh_stats_if_due();
            }
        }
        self.wait_for_exit();
    }

    fn set_state(&self, state: EngineState, detail: &str) {
        if let Ok(mut cache) = self.shared.cache.lock() {
            cache.state = state;
            cache.detail = detail.to_string();
        }
    }

    fn send_msg(&self, msg: UiMsg) {
        if self.msg.send(msg).is_ok() {
            self.shared.wake();
        }
    }

    fn eval(&self, script: String) {
        self.send_msg(UiMsg::Eval(script));
    }

    fn store_snapshot(&self, value: Value) {
        if let Ok(mut cache) = self.shared.cache.lock() {
            cache.snapshot = Some(value);
        }
    }

    fn dark(&self) -> bool {
        self.shared.cache.lock().map_or(true, |cache| cache.dark)
    }

    fn schedule_retry(&mut self) {
        self.next_attempt = Instant::now() + self.backoff;
        self.backoff = (self.backoff * 2).min(RECONNECT_MAX);
    }

    /// One connection attempt: connect to whatever Engine listens on the pipe,
    /// or spawn one when none is running, then handshake.
    fn try_connect(&mut self) {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.child = None;
                    self.job = None;
                    let text = status.to_string();
                    let crashed = self.had_connection && !status.success();
                    if let Ok(mut cache) = self.shared.cache.lock() {
                        cache.last_exit = Some(text.clone());
                        cache.stats = None;
                        cache.pid = None;
                        if crashed {
                            cache.crashes = cache.crashes.saturating_add(1);
                        }
                    }
                    if self.had_connection {
                        self.log_store(
                            "warn",
                            &format!(
                                "引擎进程已退出（{text}）{}，准备重启",
                                if crashed { "，异常退出" } else { "" }
                            ),
                        );
                    } else {
                        self.spawn_exits = self.spawn_exits.saturating_add(1);
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    self.child = None;
                    self.job = None;
                }
            }
        }
        let limits = IpcLimits {
            connect_timeout: CONNECT_ATTEMPT,
            request_timeout: QUERY_TIMEOUT,
            ..IpcLimits::default()
        };
        let config = ClientConfig::at(self.launch.pipe.clone()).with_limits(limits);
        let client = match IpcClient::connect(config) {
            Ok(client) => client,
            Err(error) => {
                // Nothing listens on the pipe: start an Engine if none is
                // running here (and the previous spawns did not just fail).
                if self.child.is_none() && self.spawn_exits < MAX_SPAWN_EXITS {
                    match self.launch.spawn() {
                        Ok(child) => {
                            // Account for the Engine process tree (resource
                            // diagnostics only; closing the job never kills).
                            self.job =
                                JobAccounting::create().filter(|job| job.assign_pid(child.id()));
                            self.child = Some(child);
                            self.failed_connects = 0;
                            if self.had_connection {
                                if let Ok(mut cache) = self.shared.cache.lock() {
                                    cache.restarts = cache.restarts.saturating_add(1);
                                    cache.stats = None;
                                }
                                self.set_state(EngineState::Reconnecting, "正在重启引擎…");
                            } else {
                                self.set_state(EngineState::Starting, "正在启动引擎…");
                            }
                            self.next_attempt = Instant::now() + SPAWN_RETRY;
                            return;
                        }
                        Err(detail) => {
                            self.set_state(EngineState::Disconnected, &detail);
                            self.schedule_retry();
                            return;
                        }
                    }
                }
                self.connect_failed(&error);
                return;
            }
        };
        self.handshake(client);
    }

    fn handshake(&mut self, client: IpcClient) {
        let hello = Request::Hello(HelloRequest {
            client: ClientInfo {
                name: "DroidExtend".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                pid: std::process::id(),
            },
            capabilities: Capabilities::all(),
            protocol_version: ClientProtocolVersion {
                major: PROTOCOL_VERSION.major,
                minor: PROTOCOL_VERSION.minor,
            },
        });
        let hello = match client.call_timeout(hello, QUERY_TIMEOUT) {
            Ok(response) => response,
            Err(error) => {
                client.close();
                self.connect_failed(&error);
                return;
            }
        };
        if let Some(error) = hello.error {
            client.close();
            self.hello_failed(&error);
            return;
        }
        let boot = match client.call_timeout(Request::UiBoot, QUERY_TIMEOUT) {
            Ok(response) => response,
            Err(error) => {
                client.close();
                self.connect_failed(&error);
                return;
            }
        };
        let boot: UiBootReply = match boot.data {
            Some(ResponseData::UiBoot(boot)) => *boot,
            _ => {
                client.close();
                self.connect_failed(&IpcError::InvalidFrame(
                    "ui_boot did not return boot data".to_string(),
                ));
                return;
            }
        };
        let snapshot = match client.call_timeout(Request::UiSnapshot, QUERY_TIMEOUT) {
            Ok(response) => response.data,
            Err(error) => {
                client.close();
                self.connect_failed(&error);
                return;
            }
        };
        let snapshot_value = match snapshot {
            Some(ResponseData::Ui(reply)) => Some(reply.value),
            _ => None,
        };
        // The handshake succeeded: publish the boot data and the first snapshot.
        // Query the job accounting before publishing `Connected` so a snapshot
        // read the moment the state flips already carries the engine stats.
        let stats = self.job.as_ref().and_then(JobAccounting::query);
        if let Ok(mut cache) = self.shared.cache.lock() {
            cache.dark = boot.dark;
            cache.close_action = CloseAction::parse(&boot.close_action);
            cache.geometry = boot.geometry.map(|g| WindowGeometry {
                x: g.x,
                y: g.y,
                width: g.width,
                height: g.height,
                maximized: g.maximized,
            });
            cache.lang = boot.lang.clone();
            if let Some(value) = snapshot_value {
                cache.snapshot = Some(value);
            }
            cache.epoch += 1;
            cache.state = EngineState::Connected;
            cache.detail.clear();
            cache.pid = Some(boot.pid);
            cache.version = boot.version.clone();
            cache.started_at_ms = boot.started_at_ms;
            cache.protocol = format!("{}.{}", PROTOCOL_VERSION.major, PROTOCOL_VERSION.minor);
            cache.stats = stats;
        }
        self.client = Some(client);
        self.had_connection = true;
        self.failed_connects = 0;
        self.spawn_exits = 0;
        self.shutdown_sent = false;
        self.backoff = RECONNECT_MIN;
        self.next_snapshot = Instant::now() + SNAPSHOT_INTERVAL;
        self.next_stats = if stats.is_some() {
            Instant::now() + STATS_INTERVAL
        } else {
            Instant::now()
        };
        self.refresh_due = false;
        if let Some(tx) = self.boot_tx.take() {
            let _ = tx.send(());
        }
        self.send_msg(UiMsg::Theme(boot.dark));
        self.log_remote(
            "info",
            &format!(
                "已连接引擎 v{} (pid {})，协议 {}.{}",
                boot.version, boot.pid, PROTOCOL_VERSION.major, PROTOCOL_VERSION.minor
            ),
        );
    }

    fn hello_failed(&mut self, error: &ProtocolError) {
        match error.code {
            ErrorCode::VersionIncompatible => {
                self.set_state(EngineState::Incompatible, &error.message);
                self.next_attempt = Instant::now() + Duration::from_secs(3);
            }
            ErrorCode::Busy => {
                self.set_state(EngineState::Reconnecting, "引擎正在关闭，等待重启…");
                self.next_attempt = Instant::now() + Duration::from_millis(200);
            }
            _ => {
                self.set_state(
                    if self.had_connection {
                        EngineState::Reconnecting
                    } else {
                        EngineState::Disconnected
                    },
                    &error.message,
                );
                self.schedule_retry();
            }
        }
    }

    fn connect_failed(&mut self, error: &IpcError) {
        if self.child.is_some() {
            self.failed_connects = self.failed_connects.saturating_add(1);
            if self.failed_connects >= MAX_FAILED_CONNECTS {
                self.kill_child();
            }
        }
        let state = if self.had_connection {
            EngineState::Reconnecting
        } else if self.spawn_exits >= MAX_SPAWN_EXITS {
            EngineState::Disconnected
        } else {
            EngineState::Starting
        };
        let detail = if self.spawn_exits >= MAX_SPAWN_EXITS && !self.had_connection {
            "等待已有引擎实例响应…".to_string()
        } else {
            error.to_string()
        };
        self.set_state(state, &detail);
        self.schedule_retry();
    }

    fn kill_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.failed_connects = 0;
    }

    fn on_disconnect(&mut self, error: &IpcError) {
        if let Some(client) = self.client.take() {
            client.close();
        }
        if let Ok(mut cache) = self.shared.cache.lock() {
            cache.pid = None;
            cache.stats = None;
        }
        if self.shutdown_sent {
            self.quit = true;
            return;
        }
        self.set_state(
            EngineState::Reconnecting,
            &format!("引擎连接已断开：{error}"),
        );
        self.next_attempt = Instant::now() + self.backoff;
        self.backoff = (self.backoff * 2).min(RECONNECT_MAX);
        self.log_store("warn", &format!("引擎连接已断开：{error}"));
    }

    fn poll_events(&mut self) {
        let outcome = match self.client.as_ref() {
            Some(client) => client.next_event(Some(Duration::from_millis(EVENT_WAIT_MS))),
            None => return,
        };
        match outcome {
            Ok(Some(frame)) => self.handle_engine_event(frame.event),
            Ok(None) => {}
            Err(error) => self.on_disconnect(&error),
        }
    }

    fn handle_engine_event(&mut self, event: EngineEvent) {
        if let EngineEvent::Ui(ui) = event {
            match ui.kind.as_str() {
                "theme_changed" => {
                    let dark = ui
                        .data
                        .get("dark")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if let Ok(mut cache) = self.shared.cache.lock() {
                        cache.dark = dark;
                    }
                    self.send_msg(UiMsg::Theme(dark));
                }
                "quit" => self.send_msg(UiMsg::Quit),
                _ => {}
            }
        }
        // Other events only drive the page's 400 ms snapshot poll; the cached
        // snapshot is refreshed by `refresh_snapshot_if_due`.
    }

    fn refresh_snapshot_if_due(&mut self) {
        if !self.refresh_due && Instant::now() < self.next_snapshot {
            return;
        }
        self.refresh_due = false;
        self.next_snapshot = Instant::now() + SNAPSHOT_INTERVAL;
        let outcome = match self.client.as_ref() {
            Some(client) => client.call_timeout(Request::UiSnapshot, QUERY_TIMEOUT),
            None => return,
        };
        match outcome {
            Ok(response) => {
                if let Some(ResponseData::Ui(reply)) = response.data {
                    self.store_snapshot(reply.value);
                }
            }
            Err(error) if error.is_disconnected() => self.on_disconnect(&error),
            Err(_) => {}
        }
    }

    /// Refreshes the Engine process accounting (peak memory / CPU time) into
    /// the cache every [`STATS_INTERVAL`]. The job is created without
    /// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so closing it never terminates the
    /// Engine or any child it spawned.
    fn refresh_stats_if_due(&mut self) {
        if Instant::now() < self.next_stats {
            return;
        }
        self.next_stats = Instant::now() + STATS_INTERVAL;
        let stats = self.job.as_ref().and_then(JobAccounting::query);
        if let Ok(mut cache) = self.shared.cache.lock() {
            cache.stats = stats;
        }
    }

    fn connected_command(&mut self, cmd: WorkerCmd) {
        match cmd {
            WorkerCmd::Act { id, name, payload } => {
                let outcome = match self.client.as_ref() {
                    Some(client) => client
                        .call_timeout(Request::UiAct(UiActRequest { name, payload }), ACT_TIMEOUT),
                    None => Err(IpcError::Disconnected),
                };
                let mut theme: Option<bool> = None;
                let mut quit = false;
                let script = match outcome {
                    Ok(response) => {
                        if let Some(error) = response.error {
                            response_script(id, &envelope_err(id, E_ENGINE, &error.message))
                        } else if let Some(ResponseData::Ui(reply)) = response.data {
                            let value = reply.value;
                            let result = value.get("result").cloned().unwrap_or(Value::Null);
                            let theme_changed = value
                                .get("theme_changed")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            quit = value.get("quit").and_then(Value::as_bool).unwrap_or(false);
                            let dark = value
                                .get("dark")
                                .and_then(Value::as_bool)
                                .unwrap_or_else(|| self.dark());
                            if let Ok(mut cache) = self.shared.cache.lock() {
                                cache.dark = dark;
                                cache.close_action = CloseAction::parse(
                                    value
                                        .get("close_action")
                                        .and_then(Value::as_str)
                                        .unwrap_or(""),
                                );
                            }
                            if theme_changed {
                                theme = Some(dark);
                            }
                            response_script(id, &envelope_ok(id, result))
                        } else {
                            response_script(
                                id,
                                &envelope_err(id, E_INTERNAL, "引擎返回了意外的答案"),
                            )
                        }
                    }
                    Err(error) if error.is_disconnected() => {
                        let script = response_script(
                            id,
                            &envelope_err(id, E_ENGINE, &format!("引擎连接已断开：{error}")),
                        );
                        self.on_disconnect(&error);
                        script
                    }
                    Err(error) => response_script(
                        id,
                        &envelope_err(id, E_BUSY, &format!("引擎没有及时响应：{error}")),
                    ),
                };
                // Refresh the cached snapshot before answering so the page's
                // immediate pump() after an act sees the new state.
                self.refresh_snapshot_now();
                self.eval(script);
                if let Some(dark) = theme {
                    self.send_msg(UiMsg::Theme(dark));
                }
                if quit {
                    self.send_msg(UiMsg::Quit);
                }
                self.refresh_due = true;
            }
            WorkerCmd::ActIgnore { name, payload } => {
                self.call_ignore(Request::UiAct(UiActRequest { name, payload }));
            }
            WorkerCmd::Logs { id, since } => {
                let outcome = match self.client.as_ref() {
                    Some(client) => {
                        client.call_timeout(Request::UiLogs(UiLogsRequest { since }), QUERY_TIMEOUT)
                    }
                    None => Err(IpcError::Disconnected),
                };
                match outcome {
                    Ok(response) => {
                        if let Some(error) = response.error {
                            self.eval(response_script(
                                id,
                                &envelope_err(id, E_ENGINE, &error.message),
                            ));
                        } else if let Some(ResponseData::Ui(reply)) = response.data {
                            self.eval(response_script(id, &envelope_ok(id, reply.value)));
                        } else {
                            self.eval(response_script(
                                id,
                                &envelope_err(id, E_INTERNAL, "引擎返回了意外的日志答案"),
                            ));
                        }
                    }
                    Err(error) if error.is_disconnected() => {
                        self.eval(response_script(
                            id,
                            &envelope_err(id, E_ENGINE, &format!("引擎连接已断开：{error}")),
                        ));
                        self.on_disconnect(&error);
                    }
                    Err(error) => {
                        self.eval(response_script(
                            id,
                            &envelope_err(id, E_INTERNAL, &format!("读取日志失败：{error}")),
                        ));
                    }
                }
            }
            WorkerCmd::Refresh => self.refresh_due = true,
            WorkerCmd::UiEvent { event, payload } => {
                self.call_ignore(Request::UiEvent(UiEventRequest {
                    event: event.to_string(),
                    payload,
                }));
            }
            WorkerCmd::Geometry(geometry) => {
                self.call_ignore(Request::UiGeometry(UiGeometryRequest {
                    geometry: UiGeometry {
                        x: geometry.x,
                        y: geometry.y,
                        width: geometry.width,
                        height: geometry.height,
                        maximized: geometry.maximized,
                    },
                }));
            }
            WorkerCmd::LogLine { level, message } => {
                self.call_ignore(Request::UiAct(UiActRequest {
                    name: "log".to_string(),
                    payload: json!({ "text": format!("[{level}] {message}") }),
                }));
            }
            WorkerCmd::Shutdown(reason) => self.begin_shutdown(reason),
        }
    }

    fn offline_command(&mut self, cmd: WorkerCmd) {
        match cmd {
            WorkerCmd::Act { id, .. } | WorkerCmd::Logs { id, .. } => {
                self.eval(response_script(
                    id,
                    &envelope_err(id, E_ENGINE, "引擎未连接，正在重试。"),
                ));
            }
            WorkerCmd::Shutdown(_) => {
                // Never connected: stop the child we spawned, if any.
                if self.child.is_some() {
                    self.kill_child();
                }
                self.quit = true;
            }
            WorkerCmd::Refresh
            | WorkerCmd::UiEvent { .. }
            | WorkerCmd::Geometry(_)
            | WorkerCmd::LogLine { .. }
            | WorkerCmd::ActIgnore { .. } => {}
        }
    }

    fn begin_shutdown(&mut self, reason: ShutdownReason) {
        self.shutdown_sent = true;
        let proto_reason = match reason {
            ShutdownReason::PowerOff => UiShutdownReason::PowerOff,
            ShutdownReason::Quit => UiShutdownReason::Quit,
        };
        if let Some(client) = self.client.as_ref() {
            // The Engine acknowledges immediately and drains on its own thread.
            let _ = client.call_timeout(
                Request::UiShutdown(UiShutdownRequest {
                    reason: proto_reason,
                }),
                QUERY_TIMEOUT,
            );
        }
        self.quit = true;
    }

    fn wait_for_exit(&mut self) {
        // Give the Engine a bounded chance to finish its shutdown flow.
        let deadline = Instant::now() + EXIT_WAIT;
        if self.shutdown_sent {
            if let Some(client) = self.client.take() {
                while client.is_connected() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(30));
                }
                client.close();
            }
            if let Some(child) = self.child.as_mut() {
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(30));
                        }
                        _ => break,
                    }
                }
            }
        }
        self.child = None;
        self.client = None;
    }

    fn call_ignore(&mut self, request: Request) {
        let outcome = match self.client.as_ref() {
            Some(client) => client.call_timeout(request, QUERY_TIMEOUT),
            None => return,
        };
        if let Err(error) = outcome {
            if error.is_disconnected() {
                self.on_disconnect(&error);
            }
        }
    }

    fn refresh_snapshot_now(&mut self) {
        self.refresh_due = false;
        self.next_snapshot = Instant::now() + SNAPSHOT_INTERVAL;
        let outcome = match self.client.as_ref() {
            Some(client) => client.call_timeout(Request::UiSnapshot, QUERY_TIMEOUT),
            None => return,
        };
        match outcome {
            Ok(response) => {
                if let Some(ResponseData::Ui(reply)) = response.data {
                    self.store_snapshot(reply.value);
                }
            }
            Err(error) if error.is_disconnected() => self.on_disconnect(&error),
            Err(_) => {}
        }
    }

    fn log_remote(&mut self, level: &str, message: &str) {
        self.call_ignore(Request::UiAct(UiActRequest {
            name: "log".to_string(),
            payload: json!({ "text": format!("[{level}] {message}") }),
        }));
    }

    /// Logs a worker-side line when connected, else keeps it in the state
    /// detail so the page still shows why the link is down.
    fn log_store(&mut self, level: &str, message: &str) {
        if self.client.is_some() {
            self.log_remote(level, message);
        } else if let Ok(mut cache) = self.shared.cache.lock() {
            cache.detail = message.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_names_and_labels_are_stable() {
        assert_eq!(EngineState::Starting.as_str(), "starting");
        assert_eq!(EngineState::Connected.as_str(), "connected");
        assert_eq!(EngineState::Disconnected.as_str(), "disconnected");
        assert_eq!(EngineState::Reconnecting.as_str(), "reconnecting");
        assert_eq!(EngineState::Incompatible.as_str(), "incompatible");
        for state in [
            EngineState::Starting,
            EngineState::Connected,
            EngineState::Disconnected,
            EngineState::Reconnecting,
            EngineState::Incompatible,
        ] {
            assert!(!state.label().is_empty());
            assert!(matches!(state.dot(), "green" | "yellow" | "red"));
        }
    }

    #[test]
    fn engine_args_forward_only_engine_flags() {
        let os = |items: &[&str]| -> Vec<OsString> { items.iter().map(OsString::from).collect() };
        let args = os(&[
            "--minimized",
            "--stream",
            "--data-dir",
            "D:\\data",
            "--config=cfg.json",
            "--no-elevate",
        ]);
        let out = build_engine_args(
            "\\\\.\\pipe\\x",
            std::path::Path::new("C:\\app\\DroidExtend.exe"),
            &args,
        );
        let text: Vec<String> = out
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            text,
            vec![
                "--pipe",
                "\\\\.\\pipe\\x",
                "--ui-exe",
                "C:\\app\\DroidExtend.exe",
                "--ui-stream",
                "--data-dir",
                "D:\\data",
                "--config",
                "cfg.json",
            ]
        );
    }

    #[test]
    fn disconnected_cache_reports_state_in_snapshot() {
        let mut cache = LinkCache::new();
        cache.state = EngineState::Disconnected;
        cache.detail = "pipe missing".to_string();
        let snap = cache.snapshot_json();
        assert_eq!(snap["engine"]["state"], "disconnected");
        assert_eq!(snap["dot"], "red");
        assert_eq!(snap["statText"], "引擎未启动");
        assert_eq!(snap["streaming"], false);
        assert_eq!(snap["note"], "pipe missing");
        // Connected: the Engine's own snapshot fields win; `engine` is injected.
        cache.state = EngineState::Connected;
        cache.snapshot = Some(json!({
            "version": "3.3.2",
            "statText": "就绪",
            "dot": "green",
            "streaming": false,
        }));
        let snap = cache.snapshot_json();
        assert_eq!(snap["statText"], "就绪");
        assert_eq!(snap["dot"], "green");
        assert_eq!(snap["engine"]["state"], "connected");
        assert!(snap.get("note").is_none());
    }
}
