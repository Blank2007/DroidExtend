//! Session supervisor: ties the stream server, capture source and keep-link
//! together behind a thread-safe [`SessionHandle`].
//!
//! The supervisor runs on its own thread and owns all mutable session state.
//! Callers interact through commands (`start`, `stop`, `snapshot`, plus a
//! shutdown handshake) sent over a standard `mpsc` channel. Server callbacks
//! (`on_connected`, `on_keyframe_request`) only enqueue commands and never block
//! the server threads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dx_core::clock::Clock;
use dx_core::DxError;
use dx_input::{
    AuthMode, InjectMode, NoticeHook, PhoneNotice, TouchConfig, TouchServer, TouchServerStats,
};
use dx_protocol::touch::ScreenRect;
use dx_protocol::uplink::{UplinkState, UplinkStats};
use dx_protocol::video::VideoHeader;

use crate::capture::{CaptureSource, CaptureStarted, CaptureStats};
use crate::keep_link::{KeepLink, LinkManager};
use crate::note::wanted_stream_fps;
use crate::server::{ClientInfo, ServerCallbacks, ServerConfig, ServerStats, StreamServer};
use crate::state::{SessionMachine, SessionState, SessionTrigger};
use crate::stats::StatsTracker;
use crate::trace::{session_start_line, TraceWriter};
use crate::watchdog::{Watchdog, WatchdogDecision};
use crate::LogSink;

/// Render a capture-start failure for the session log without repeating the
/// "采集启动失败: " prefix that `MediaCapture::start` already adds.
fn capture_failure_log(err: &DxError) -> String {
    let text = err.to_string();
    let detail = text.strip_prefix("采集启动失败: ").unwrap_or(&text);
    format!("采集启动失败: {detail}")
}

/// Supervisor tick interval (well under the 100 ms budget).
const TICK_INTERVAL: Duration = Duration::from_millis(50);
/// Blocking wait used by the pump thread in `capture.get_units`.
const PUMP_POLL: Duration = Duration::from_millis(400);
/// Short sleep while capture is not running.
const PUMP_IDLE_SLEEP: Duration = Duration::from_millis(10);
/// Bounded wait when joining the pump thread during stop.
const PUMP_JOIN_WAIT: Duration = Duration::from_millis(600);
/// Timeout used by [`SessionHandle::snapshot`].
const SNAPSHOT_TIMEOUT: Duration = Duration::from_millis(2000);
/// Wait for the supervisor shutdown acknowledgement during drop.
const DROP_SHUTDOWN_WAIT: Duration = Duration::from_millis(1200);
/// Bounded wait for the supervisor thread during drop.
const DROP_JOIN_WAIT: Duration = Duration::from_millis(2000);
/// Timeout used by the touch control commands (`set_touch`, `release_input`).
const TOUCH_COMMAND_TIMEOUT: Duration = Duration::from_millis(4000);
/// Log line emitted when the touch channel is switched on (D6-10).
const TOUCH_ENABLED_LOG: &str = "触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）";
/// Log line emitted when the touch channel is switched off (D6-10).
const TOUCH_DISABLED_LOG: &str = "触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）";

/// Configuration for one session supervisor.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Server configuration (port, bind address, timeouts).
    pub server: ServerConfig,
    /// Handshake width in pixels.
    pub width: u32,
    /// Handshake height in pixels.
    pub height: u32,
    /// Requested capture frame rate.
    pub fps: u32,
    /// Encoder name used in log lines (for example `h264_nvenc`).
    pub encoder: String,
    /// Handshake note; passed through verbatim.
    pub note: String,
    /// Whether to emit orientation hints when the phone orientation differs.
    pub match_phone: bool,
    /// Delay before capture starts when no phone is connected.
    pub capture_boot_wait: Duration,
    /// Grace period used when a connected client has not reported its panel.
    pub hello_grace: Duration,
    /// Watchdog stall limit.
    pub stall_limit: Duration,
    /// Minimum delay between capture restart attempts.
    pub recover_wait: Duration,
    /// Minimum interval between stats lines.
    pub stats_every: Duration,
    /// Quiet period after start before the first stats line.
    pub stats_quiet: Duration,
    /// Extra delay before accepting low `shown_fps` reports as stable.
    pub stats_late: Duration,
    /// Minimum delay before repairing a missing adb reverse when no phone ever connected.
    pub link_first_grace: Duration,
    /// Retry interval while the link has not been repaired yet.
    pub link_retry: Duration,
    /// Retry interval after the link was repaired (phone still absent).
    pub link_retry_back: Duration,
    /// Minimum interval between encoder keyframe requests.
    pub keyframe_min_interval: Duration,
    /// Whether the touch input server is enabled when the session starts.
    pub touch: bool,
    /// Touch input listen port (`0` picks a free port; default `27184`).
    pub touch_port: u16,
    /// Optional touch listen address (`None` = `127.0.0.1`; wireless sessions
    /// use `Some("0.0.0.0")` so paired phones on the LAN can connect).
    pub touch_bind: Option<String>,
    /// Virtual-screen rectangle mapped by touch input (`None` = physical desktop).
    pub touch_rect: Option<ScreenRect>,
    /// Display device followed by touch coordinate mapping.
    pub touch_device: Option<String>,
    /// Touch authentication mode (default `Compat`).
    pub touch_auth: AuthMode,
    /// Fixed 32-byte auth secret for tests (`None` = random per server).
    pub touch_secret: Option<Vec<u8>>,
    /// How touch events are injected (default `Win32`; tests use `Null`/`Record`).
    pub touch_inject: InjectMode,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            width: 1920,
            height: 1080,
            fps: 60,
            encoder: "h264_nvenc".to_string(),
            note: String::new(),
            match_phone: true,
            capture_boot_wait: crate::CAPTURE_BOOT_WAIT,
            hello_grace: crate::HELLO_GRACE,
            stall_limit: crate::STALL_LIMIT,
            recover_wait: crate::RECOVER_WAIT,
            stats_every: crate::STATS_EVERY,
            stats_quiet: crate::STATS_QUIET,
            stats_late: crate::STATS_LATE,
            link_first_grace: crate::LINK_FIRST_GRACE,
            link_retry: crate::LINK_RETRY,
            link_retry_back: crate::LINK_RETRY_BACK,
            keyframe_min_interval: crate::KEYFRAME_MIN_INTERVAL,
            touch: false,
            touch_port: crate::INPUT_PORT,
            touch_bind: None,
            touch_rect: None,
            touch_device: None,
            touch_auth: AuthMode::Compat,
            touch_secret: None,
            touch_inject: InjectMode::Win32,
        }
    }
}

impl SessionConfig {
    /// Effective touch listen address: `touch_bind`, or loopback when unset.
    fn touch_bind_addr(&self) -> String {
        self.touch_bind
            .clone()
            .unwrap_or_else(|| "127.0.0.1".to_string())
    }
}

/// Injected dependencies for a session supervisor.
pub struct SessionDeps {
    /// Capture source (real encoder or replay fixture).
    pub capture: Arc<dyn CaptureSource>,
    /// Optional adb link manager used for keep-link repairs.
    pub link: Option<Arc<dyn LinkManager>>,
    /// Clock used for all timestamps.
    pub clock: Arc<dyn Clock>,
    /// Log sink receiving all session log lines.
    pub log: LogSink,
}

/// Observable session events recorded in the snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEventKind {
    /// State machine transition.
    StateChanged {
        /// Previous state.
        from: SessionState,
        /// New state.
        to: SessionState,
    },
    /// A client completed the handshake.
    ClientConnected {
        /// Client address.
        addr: String,
        /// Panel refresh rate reported in the hello line (`0` when unknown).
        hz: u32,
    },
    /// The connected client went away.
    ClientDisconnected,
    /// Capture started for the first time in this session run.
    CaptureStarted {
        /// Backend that started.
        backend: String,
        /// Frame width.
        width: u32,
        /// Frame height.
        height: u32,
        /// Capture frame rate.
        fps: u32,
    },
    /// Watchdog detected a dead or stalled capture.
    CaptureLost {
        /// Human-readable reason.
        reason: String,
    },
    /// Capture recovered after a loss.
    CaptureRecovered {
        /// Backend that recovered.
        backend: String,
        /// Frame width.
        width: u32,
        /// Frame height.
        height: u32,
        /// Capture frame rate.
        fps: u32,
    },
    /// A capture restart attempt failed.
    CaptureRestartFailed {
        /// Error text from the capture source.
        error: String,
    },
    /// A phone keyframe request was forwarded to the encoder.
    KeyframeRequested,
    /// Keep-link attempted or completed a link repair.
    LinkRepair {
        /// Whether the repair succeeded.
        ok: bool,
        /// Serial of the repaired device, if known.
        serial: Option<String>,
    },
    /// Orientation mismatch hint.
    OrientationHint {
        /// Full hint text.
        text: String,
    },
    /// Touch input was switched on or off at runtime.
    TouchChanged {
        /// Whether touch input is enabled after the change.
        enabled: bool,
    },
    /// The phone sent a NOTICE record over the touch channel.
    PhoneNotice {
        /// Raw notice code.
        code: u16,
        /// Strongly typed notice kind (`screen_off`, `screen_on`, `app_gone`, `other`).
        kind: String,
        /// Human-readable notice text.
        message: String,
    },
    /// Periodic statistics line.
    Stats {
        /// Rendered statistics line.
        line: String,
    },
    /// Stop sequence started.
    Stopping,
    /// Stop sequence finished.
    Stopped,
}

/// One recorded session event.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionEvent {
    /// Monotonic sequence number starting at 1 for each session run.
    pub seq: u64,
    /// Monotonic timestamp in milliseconds.
    pub at_ms: u64,
    /// Event payload.
    pub kind: SessionEventKind,
}

/// Result of a successful [`SessionHandle::start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartReport {
    /// State after start (`Listening`).
    pub state: SessionState,
    /// Actual bound port (resolved when port 0 was configured).
    pub port: u16,
    /// Monotonic start timestamp in milliseconds.
    pub started_ms: u64,
}

/// Result of [`SessionHandle::stop`] and [`SessionHandle::shutdown`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopReport {
    /// True when there was nothing to stop (Idle/Stopped/Failed or a repeated stop).
    pub already_stopped: bool,
    /// Total stop duration in milliseconds.
    pub elapsed_ms: u64,
    /// Time spent stopping the stream server in milliseconds.
    pub server_stop_ms: u64,
    /// Time spent stopping the capture source in milliseconds.
    pub capture_stop_ms: u64,
    /// State after the stop call.
    pub state: SessionState,
}

/// Snapshot of the client side of the stream server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSnapshot {
    /// Whether a client is currently connected.
    pub connected: bool,
    /// Client address, if known.
    pub addr: Option<String>,
    /// Panel refresh rate reported by the phone (`0` when unknown).
    pub hz: u32,
    /// Orientation reported by the phone (`true` = portrait).
    pub portrait: Option<bool>,
    /// Number of keyframe request lines accepted from the phone.
    pub keyframe_requests: u64,
    /// Latest phone statistics report, if any.
    pub stats: Option<UplinkStats>,
    /// Age of the latest phone statistics report in milliseconds.
    pub stats_age_ms: Option<u64>,
}

/// Snapshot of the capture source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSnapshot {
    /// Whether capture is currently active.
    pub active: bool,
    /// Last known backend name.
    pub backend: Option<String>,
    /// GPU name that produced the captured frames, when known.
    pub gpu: Option<String>,
    /// Current width.
    pub width: u32,
    /// Current height.
    pub height: u32,
    /// Current capture frame rate.
    pub fps: u32,
    /// Cumulative frames produced.
    pub frames: u64,
    /// Cumulative payload bytes produced.
    pub bytes: u64,
}

/// Snapshot of the keep-link state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSnapshot {
    /// Whether a link manager is configured.
    pub enabled: bool,
    /// Last known device serial.
    pub serial: Option<String>,
    /// Whether the adb reverse was rebuilt while waiting for the phone.
    pub link_back: bool,
    /// Successful repairs.
    pub repairs: u64,
    /// Total repair attempts.
    pub attempts: u64,
}

/// Snapshot of the touch input server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TouchSnapshot {
    /// Whether the touch channel is currently running.
    pub enabled: bool,
    /// Reserved for symmetry with `enabled` (the listener is either up or down).
    pub active: bool,
    /// Actual listen port (`0` when never started).
    pub port: u16,
    /// Authentication mode name (`off`, `compat` or `strict`).
    pub auth: String,
    /// Currently active connection address, if any.
    pub active_client: Option<String>,
    /// Records applied by the gesture processor.
    pub events: u64,
    /// Connections accepted.
    pub clients: u64,
    /// NOTICE records received.
    pub notices: u64,
    /// Records unpacked from the stream.
    pub received: u64,
    /// Consecutive MOVE records collapsed.
    pub merged: u64,
    /// Double clicks snapped to the previous tap position.
    pub double_clicks: u64,
    /// Connections rejected because of failed authentication.
    pub rejected_auth: u64,
    /// Legacy (unauthenticated) clients accepted in compat mode.
    pub legacy_clients: u64,
    /// Clients that completed the auth handshake.
    pub authenticated_clients: u64,
}

/// Consistent snapshot of the whole session state.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    /// Current state.
    pub state: SessionState,
    /// Bound stream port (0 before the first start).
    pub port: u16,
    /// Monotonic start timestamp of the current run.
    pub started_ms: Option<u64>,
    /// Milliseconds since the current run started.
    pub uptime_ms: Option<u64>,
    /// Whether a client has connected at least once in this run.
    pub ever_client: bool,
    /// Total accepted client connections in this run.
    pub clients_total: u64,
    /// Reconnections (connections beyond the first).
    pub reconnects: u64,
    /// Client snapshot.
    pub client: ClientSnapshot,
    /// Capture snapshot.
    pub capture: CaptureSnapshot,
    /// Stream server counters.
    pub server_stats: ServerStats,
    /// Raw capture counters.
    pub capture_stats: CaptureStats,
    /// Measured capture frame rate from the stats tracker.
    pub capture_fps: f64,
    /// Measured capture bitrate in Mbps from the stats tracker.
    pub capture_mbps: f64,
    /// Keep-link snapshot.
    pub link: LinkSnapshot,
    /// Number of successful capture recoveries in this run.
    pub recoveries: u64,
    /// Number of keyframe requests forwarded to the encoder in this run.
    pub keyframe_requests: u64,
    /// Last emitted statistics line.
    pub last_stats_line: Option<String>,
    /// Recorded events in sequence order.
    pub events: Vec<SessionEvent>,
    /// Report of the last stop call, if any.
    pub stop: Option<StopReport>,
    /// Total socket bytes written by the server (frame header + payload).
    pub wire_bytes: u64,
    /// Touch input snapshot.
    pub touch: TouchSnapshot,
}

enum Command {
    Start {
        reply: mpsc::Sender<dx_core::Result<StartReport>>,
    },
    Stop {
        reply: mpsc::Sender<dx_core::Result<StopReport>>,
    },
    Snapshot {
        reply: mpsc::Sender<dx_core::Result<SessionSnapshot>>,
    },
    ClientConnected(ClientInfo),
    KeyframeRequested,
    SetTouch {
        enabled: bool,
        reply: mpsc::Sender<bool>,
    },
    ReleaseInput {
        reply: mpsc::Sender<bool>,
    },
    PhoneNotice(PhoneNotice),
    Shutdown {
        reply: mpsc::Sender<()>,
    },
}

/// Thread-safe handle to a running session supervisor.
pub struct SessionHandle {
    sender: Mutex<mpsc::Sender<Command>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl SessionHandle {
    /// Spawn the supervisor thread; the session starts in `Idle` and does not block.
    pub fn spawn(config: SessionConfig, deps: SessionDeps) -> dx_core::Result<Self> {
        Self::spawn_with_trace(config, deps, None)
    }

    /// Spawn the supervisor thread and optionally append session events
    /// (`send`, `session_start`) to a shared JSONL trace file.
    pub fn spawn_with_trace(
        config: SessionConfig,
        deps: SessionDeps,
        trace: Option<Arc<TraceWriter>>,
    ) -> dx_core::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Command>();
        let shared = Arc::new(Mutex::new(sender.clone()));
        let thread = std::thread::Builder::new()
            .name("dx-session-supervisor".to_string())
            .spawn(move || supervisor_main(config, deps, trace, receiver, shared))
            .map_err(|err| DxError::io("spawn session supervisor thread", err))?;
        Ok(Self {
            sender: Mutex::new(sender),
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Start streaming. Concurrent or repeated calls: only one succeeds; the rest
    /// fail with `InvalidInput` whose message mentions `already` or `running`.
    pub fn start(&self, timeout: Duration) -> dx_core::Result<StartReport> {
        let (reply, receiver) = mpsc::channel();
        self.send_command(Command::Start { reply })?;
        match receiver.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(DxError::timeout("session start", dur_ms(timeout)))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(DxError::other(
                "session supervisor stopped before replying to start",
            )),
        }
    }

    /// Stop the session. The first call performs the full stop sequence; later
    /// calls return `already_stopped = true`.
    pub fn stop(&self, timeout: Duration) -> dx_core::Result<StopReport> {
        let (reply, receiver) = mpsc::channel();
        self.send_command(Command::Stop { reply })?;
        match receiver.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(DxError::timeout("session stop", dur_ms(timeout)))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(DxError::other(
                "session supervisor stopped before replying to stop",
            )),
        }
    }

    /// Request a consistent snapshot from the supervisor thread.
    pub fn snapshot(&self) -> dx_core::Result<SessionSnapshot> {
        let (reply, receiver) = mpsc::channel();
        self.send_command(Command::Snapshot { reply })?;
        match receiver.recv_timeout(SNAPSHOT_TIMEOUT) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(DxError::timeout(
                "session snapshot",
                dur_ms(SNAPSHOT_TIMEOUT),
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(DxError::other(
                "session supervisor stopped before replying to snapshot",
            )),
        }
    }

    /// Stop the session and join the supervisor thread.
    pub fn shutdown(self, timeout: Duration) -> dx_core::Result<StopReport> {
        let report = self.stop(timeout)?;
        let (done, done_rx) = mpsc::channel::<()>();
        let sent = self
            .sender
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .send(Command::Shutdown { reply: done })
            .is_ok();
        if sent {
            match done_rx.recv_timeout(timeout) {
                Ok(()) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(DxError::timeout("session shutdown", dur_ms(timeout)));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {}
            }
        }
        let handle = self
            .thread
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(handle) = handle {
            let deadline = Instant::now() + timeout;
            while !handle.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            if !handle.is_finished() {
                return Err(DxError::timeout("session shutdown", dur_ms(timeout)));
            }
            let _ = handle.join();
        }
        Ok(report)
    }

    /// Switch the touch input channel on or off at runtime.
    ///
    /// Returns whether touch input is enabled after the call. Logs the
    /// compatibility messages (`触摸控制已开启…` / `触摸控制已关闭…`) and emits a
    /// [`SessionEventKind::TouchChanged`] event when the state changes.
    pub fn set_touch(&self, enabled: bool) -> dx_core::Result<bool> {
        let (reply, receiver) = mpsc::channel();
        self.send_command(Command::SetTouch { enabled, reply })?;
        match receiver.recv_timeout(TOUCH_COMMAND_TIMEOUT) {
            Ok(result) => Ok(result),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(DxError::timeout(
                "session set_touch",
                dur_ms(TOUCH_COMMAND_TIMEOUT),
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(DxError::other(
                "session supervisor stopped before replying to set_touch",
            )),
        }
    }

    /// Release any held touch press (for example when the control window is
    /// hidden or closed). Returns whether a press was held and released.
    pub fn release_input(&self) -> dx_core::Result<bool> {
        let (reply, receiver) = mpsc::channel();
        self.send_command(Command::ReleaseInput { reply })?;
        match receiver.recv_timeout(TOUCH_COMMAND_TIMEOUT) {
            Ok(result) => Ok(result),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(DxError::timeout(
                "session release_input",
                dur_ms(TOUCH_COMMAND_TIMEOUT),
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(DxError::other(
                "session supervisor stopped before replying to release_input",
            )),
        }
    }

    fn send_command(&self, command: Command) -> dx_core::Result<()> {
        self.sender
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .send(command)
            .map_err(|_| DxError::other("session supervisor is not running"))
    }
}

impl Drop for SessionHandle {
    fn drop(&mut self) {
        let handle = self
            .thread
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        let Some(handle) = handle else {
            return;
        };
        let (done, done_rx) = mpsc::channel::<()>();
        let sent = self
            .sender
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .send(Command::Shutdown { reply: done })
            .is_ok();
        if sent {
            let _ = done_rx.recv_timeout(DROP_SHUTDOWN_WAIT);
        }
        let deadline = Instant::now() + DROP_JOIN_WAIT;
        while !handle.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

struct PumpHandle {
    stop: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

fn spawn_pump(
    capture: Arc<dyn CaptureSource>,
    server: Arc<StreamServer>,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> PumpHandle {
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let stop_flag = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("dx-session-pump".to_string())
        .spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                if !running.load(Ordering::SeqCst) {
                    std::thread::sleep(PUMP_IDLE_SLEEP);
                    continue;
                }
                let units = capture.get_units(PUMP_POLL);
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                if units.is_empty() || !running.load(Ordering::SeqCst) {
                    continue;
                }
                let _ = server.put(&units);
            }
            let _ = done_tx.send(());
        })
        .ok();
    PumpHandle {
        stop,
        done: done_rx,
        thread,
    }
}

fn supervisor_main(
    config: SessionConfig,
    deps: SessionDeps,
    trace: Option<Arc<TraceWriter>>,
    receiver: mpsc::Receiver<Command>,
    command_sender: Arc<Mutex<mpsc::Sender<Command>>>,
) {
    let mut supervisor = Supervisor::new(config, deps, trace, command_sender);
    let mut next_tick = Instant::now();
    loop {
        if Instant::now() >= next_tick {
            supervisor.tick();
            next_tick = Instant::now() + TICK_INTERVAL;
        }
        let wait = next_tick.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(wait) {
            Ok(command) => {
                if supervisor.handle_command(command) {
                    return;
                }
                while let Ok(command) = receiver.try_recv() {
                    if supervisor.handle_command(command) {
                        return;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = supervisor.stop_session();
                return;
            }
        }
    }
}

fn dur_ms(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

fn elapsed_ms(since: Instant) -> u64 {
    since.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

fn send_from_callback(sender: &Arc<Mutex<mpsc::Sender<Command>>>, command: Command) {
    let guard = sender.lock().unwrap_or_else(|poison| poison.into_inner());
    let _ = guard.send(command);
}

struct Supervisor {
    config: SessionConfig,
    capture: Arc<dyn CaptureSource>,
    link: Option<Arc<dyn LinkManager>>,
    clock: Arc<dyn Clock>,
    log: LogSink,
    command_sender: Arc<Mutex<mpsc::Sender<Command>>>,
    machine: SessionMachine,
    events: Vec<SessionEvent>,
    next_event_seq: u64,
    server: Option<Arc<StreamServer>>,
    pump: Option<PumpHandle>,
    capture_running: Arc<AtomicBool>,
    capture_active: bool,
    capture_backend: Option<String>,
    capture_size: Option<(u32, u32)>,
    capture_fps: u32,
    /// Capture counters from backend instances that have already stopped in this session.
    capture_done: CaptureStats,
    last_capture_fail_ms: Option<u64>,
    started_ms: Option<u64>,
    port: u16,
    stream_fps: u32,
    ever_client: bool,
    reconnects: u64,
    stats: StatsTracker,
    last_stats_line: Option<String>,
    recoveries: u64,
    keyframe_requests: u64,
    /// When the last forwarded keyframe request was logged/emitted as an event;
    /// the encoder is still asked for every request, only the log is throttled.
    last_keyframe_ms: Option<u64>,
    keep_link: KeepLink,
    orientation_hinted: Option<bool>,
    connected_prev: bool,
    stop_report: Option<StopReport>,
    watchdog: Watchdog,
    trace: Option<Arc<TraceWriter>>,
    trace_session_started: bool,
    touch: Option<TouchServer>,
    touch_running: bool,
    /// Whether touch was ever enabled during this session (survives stop so the
    /// final snapshot can report that touch ran even after it was toggled off).
    touch_ever_enabled: bool,
    touch_port: u16,
    last_touch_stats: TouchServerStats,
}

impl Supervisor {
    fn new(
        config: SessionConfig,
        deps: SessionDeps,
        trace: Option<Arc<TraceWriter>>,
        command_sender: Arc<Mutex<mpsc::Sender<Command>>>,
    ) -> Self {
        let now = deps.clock.now_monotonic_ms();
        let enabled = deps.link.is_some();
        let keep_link = KeepLink::with_timings(
            enabled,
            None,
            Arc::clone(&deps.log),
            config.link_first_grace,
            config.link_retry,
            config.link_retry_back,
        );
        let stats = StatsTracker::with_timings(
            now,
            config.stats_every,
            config.stats_quiet,
            config.stats_late,
        );
        let watchdog = Watchdog::new(config.stall_limit, config.recover_wait);
        let stream_fps = config.fps;
        Self {
            capture_fps: config.fps,
            capture_done: CaptureStats::default(),
            stream_fps,
            stats,
            watchdog,
            keep_link,
            machine: SessionMachine::new(),
            events: Vec::new(),
            next_event_seq: 1,
            server: None,
            pump: None,
            capture_running: Arc::new(AtomicBool::new(false)),
            capture_active: false,
            capture_backend: None,
            capture_size: None,
            last_capture_fail_ms: None,
            started_ms: None,
            port: 0,
            ever_client: false,
            reconnects: 0,
            last_stats_line: None,
            recoveries: 0,
            keyframe_requests: 0,
            last_keyframe_ms: None,
            orientation_hinted: None,
            connected_prev: false,
            stop_report: None,
            trace,
            trace_session_started: false,
            touch: None,
            touch_running: false,
            touch_ever_enabled: false,
            touch_port: 0,
            last_touch_stats: TouchServerStats::default(),
            config,
            capture: deps.capture,
            link: deps.link,
            clock: deps.clock,
            log: deps.log,
            command_sender,
        }
    }

    fn handle_command(&mut self, command: Command) -> bool {
        match command {
            Command::Start { reply } => {
                let result = self.start_session();
                let _ = reply.send(result);
                false
            }
            Command::Stop { reply } => {
                let result = self.stop_session();
                let _ = reply.send(result);
                false
            }
            Command::Snapshot { reply } => {
                let _ = reply.send(Ok(self.snapshot()));
                false
            }
            Command::ClientConnected(info) => {
                self.handle_client_connected(info);
                false
            }
            Command::KeyframeRequested => {
                self.handle_keyframe_request();
                false
            }
            Command::SetTouch { enabled, reply } => {
                let result = self.set_touch_enabled(enabled);
                let _ = reply.send(result);
                false
            }
            Command::ReleaseInput { reply } => {
                let result = self.release_touch("控制窗口已关闭");
                let _ = reply.send(result);
                false
            }
            Command::PhoneNotice(notice) => {
                self.push_event(SessionEventKind::PhoneNotice {
                    code: notice.code,
                    kind: notice.kind.as_str().to_string(),
                    message: notice.message,
                });
                false
            }
            Command::Shutdown { reply } => {
                let _ = self.stop_session();
                let _ = reply.send(());
                true
            }
        }
    }

    fn push_event(&mut self, kind: SessionEventKind) {
        let seq = self.next_event_seq;
        self.next_event_seq = self.next_event_seq.saturating_add(1);
        let at_ms = self.clock.now_monotonic_ms();
        self.events.push(SessionEvent { seq, at_ms, kind });
    }

    fn emit_state_changed(&mut self, from: SessionState, to: SessionState) {
        if from != to {
            self.push_event(SessionEventKind::StateChanged { from, to });
        }
    }

    fn transition(&mut self, trigger: SessionTrigger) {
        let from = self.machine.state();
        if let Ok(to) = self.machine.transition(trigger) {
            self.emit_state_changed(from, to);
        }
    }

    fn start_session(&mut self) -> dx_core::Result<StartReport> {
        let from = self.machine.state();
        self.machine.transition(SessionTrigger::Start)?;
        let now = self.clock.now_monotonic_ms();
        self.events.clear();
        self.next_event_seq = 1;
        self.ever_client = false;
        self.reconnects = 0;
        self.recoveries = 0;
        self.keyframe_requests = 0;
        self.last_keyframe_ms = None;
        self.last_stats_line = None;
        self.stop_report = None;
        self.orientation_hinted = None;
        self.connected_prev = false;
        self.capture_active = false;
        self.capture_running.store(false, Ordering::SeqCst);
        self.capture_backend = None;
        self.capture_size = None;
        self.capture_done = CaptureStats::default();
        self.capture_fps = self.config.fps;
        self.stream_fps = self.config.fps;
        self.trace_session_started = false;
        self.last_capture_fail_ms = None;
        self.ever_client = false;
        if self.touch_running || self.touch.is_some() {
            self.stop_touch_server(false);
        }
        self.touch_running = false;
        self.touch_ever_enabled = false;
        self.touch_port = 0;
        self.last_touch_stats = TouchServerStats::default();
        self.emit_state_changed(from, SessionState::Starting);
        let initial_serial = self
            .link
            .as_ref()
            .and_then(|manager| manager.current_serial());
        self.keep_link = KeepLink::with_timings(
            self.link.is_some(),
            initial_serial,
            Arc::clone(&self.log),
            self.config.link_first_grace,
            self.config.link_retry,
            self.config.link_retry_back,
        );
        let width = self.config.width;
        let height = self.config.height;
        let cfg_fps = self.config.fps;
        let note = self.config.note.clone();
        let clock = Arc::clone(&self.clock);
        let header: Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync> =
            Arc::new(move |info: &ClientInfo| {
                let fps = wanted_stream_fps(cfg_fps, info.hz);
                // The handshake timestamp must share its clock with frame stamps
                // (the phone subtracts its own clock offset from both), and the
                // legacy host sends the monotonic microsecond clock in both places.
                let host_now_us = clock.now_monotonic_us();
                VideoHeader::new(width, height, fps, host_now_us, &note)
            });
        let on_connected: Arc<dyn Fn(ClientInfo) + Send + Sync> = {
            let sender = Arc::clone(&self.command_sender);
            Arc::new(move |info: ClientInfo| {
                send_from_callback(&sender, Command::ClientConnected(info));
            })
        };
        let on_keyframe_request: Arc<dyn Fn() + Send + Sync> = {
            let sender = Arc::clone(&self.command_sender);
            Arc::new(move || {
                send_from_callback(&sender, Command::KeyframeRequested);
            })
        };
        let callbacks = ServerCallbacks {
            header,
            on_connected,
            on_keyframe_request,
            log: Arc::clone(&self.log),
        };
        let server = match StreamServer::start(
            self.config.server.clone(),
            callbacks,
            Arc::clone(&self.clock),
        ) {
            Ok(server) => Arc::new(server),
            Err(err) => {
                let _ = self.machine.transition(SessionTrigger::StartFailed);
                self.emit_state_changed(SessionState::Starting, SessionState::Failed);
                return Err(err);
            }
        };
        self.server = Some(Arc::clone(&server));
        if let Some(trace) = &self.trace {
            let writer = Arc::clone(trace);
            server.set_send_observer(Some(Arc::new(move |record| {
                writer.write_line(&crate::trace::send_line(record));
            })));
        }
        self.port = server.port();
        self.started_ms = Some(now);
        self.stats = StatsTracker::with_timings(
            now,
            self.config.stats_every,
            self.config.stats_quiet,
            self.config.stats_late,
        );
        self.watchdog = Watchdog::new(self.config.stall_limit, self.config.recover_wait);
        self.connected_prev = server.connected();
        let running = Arc::new(AtomicBool::new(false));
        self.capture_running = Arc::clone(&running);
        let pump_stop = Arc::new(AtomicBool::new(false));
        self.pump = Some(spawn_pump(
            Arc::clone(&self.capture),
            Arc::clone(&server),
            running,
            pump_stop,
        ));
        let started_state = self.machine.transition(SessionTrigger::Started)?;
        self.emit_state_changed(SessionState::Starting, started_state);
        let local = server.local_addr();
        let line = format!("监听 {local}，等待手机连接…");
        (self.log)(&line);
        if self.config.capture_boot_wait.is_zero() {
            let now = self.clock.now_monotonic_ms();
            self.start_capture_attempt(now);
        }
        if self.config.touch {
            if let Err(err) = self.start_touch_server() {
                (self.log)(&format!("触摸通道启动失败: {err}"));
            }
        }
        Ok(StartReport {
            state: started_state,
            port: self.port,
            started_ms: now,
        })
    }

    fn stop_session(&mut self) -> dx_core::Result<StopReport> {
        let begin = Instant::now();
        let state = self.machine.state();
        if !state.is_active() {
            let report = StopReport {
                already_stopped: true,
                elapsed_ms: 0,
                server_stop_ms: 0,
                capture_stop_ms: 0,
                state,
            };
            if self.stop_report.is_none() {
                self.stop_report = Some(report.clone());
            }
            return Ok(report);
        }
        let _ = self.machine.transition(SessionTrigger::Stop)?;
        self.emit_state_changed(state, SessionState::Stopping);
        self.push_event(SessionEventKind::Stopping);
        self.stop_touch_server(false);
        let server_started = Instant::now();
        if let Some(server) = &self.server {
            server.stop();
        }
        let server_stop_ms = elapsed_ms(server_started);
        self.capture_running.store(false, Ordering::SeqCst);
        let capture_started = Instant::now();
        self.capture.stop();
        let capture_stop_ms = elapsed_ms(capture_started);
        self.fold_capture_stats();
        self.capture_active = false;
        self.stop_pump();
        self.connected_prev = false;
        let _ = self.machine.transition(SessionTrigger::Stopped);
        let final_state = self.machine.state();
        self.emit_state_changed(SessionState::Stopping, final_state);
        self.push_event(SessionEventKind::Stopped);
        (self.log)("会话已停止");
        let report = StopReport {
            already_stopped: false,
            elapsed_ms: elapsed_ms(begin),
            server_stop_ms,
            capture_stop_ms,
            state: final_state,
        };
        self.stop_report = Some(report.clone());
        Ok(report)
    }

    fn stop_pump(&mut self) {
        let Some(mut pump) = self.pump.take() else {
            return;
        };
        pump.stop.store(true, Ordering::SeqCst);
        let finished = pump.done.recv_timeout(PUMP_JOIN_WAIT).is_ok();
        if finished {
            if let Some(handle) = pump.thread.take() {
                let _ = handle.join();
            }
        }
    }

    fn stop_capture_source(&mut self) {
        self.capture_running.store(false, Ordering::SeqCst);
        self.capture.stop();
        self.fold_capture_stats();
        self.capture_active = false;
    }

    /// Fold the current backend instance's counters into the session totals.
    ///
    /// `CaptureSource::stats` keeps reporting the last instance's counters after
    /// `stop()`, so this must run exactly once per stopped instance while
    /// `capture_active` is still true; `MediaCapture` and `ReplayCapture` reset
    /// their counters when the next instance starts.
    fn fold_capture_stats(&mut self) {
        if !self.capture_active {
            return;
        }
        let live = self.capture.stats();
        self.capture_done.frames = self.capture_done.frames.saturating_add(live.frames);
        self.capture_done.bytes = self.capture_done.bytes.saturating_add(live.bytes);
        self.capture_done.dropped = self.capture_done.dropped.saturating_add(live.dropped);
    }

    /// Capture counters accumulated over every backend instance in this session
    /// (previous stopped instances plus the live one, if any).
    fn capture_totals(&self) -> CaptureStats {
        let mut totals = self.capture_done;
        if self.capture_active {
            let live = self.capture.stats();
            totals.frames = totals.frames.saturating_add(live.frames);
            totals.bytes = totals.bytes.saturating_add(live.bytes);
            totals.dropped = totals.dropped.saturating_add(live.dropped);
        }
        totals
    }

    fn start_capture_raw(&mut self, fps: u32) -> dx_core::Result<CaptureStarted> {
        self.capture.set_target_fps(fps);
        let started = self.capture.start()?;
        self.capture_active = true;
        self.capture_running.store(true, Ordering::SeqCst);
        self.capture_fps = fps;
        self.stream_fps = fps;
        self.capture_backend = Some(started.backend.clone());
        self.capture_size = Some((started.width, started.height));
        if !self.trace_session_started {
            if let Some(trace) = &self.trace {
                let note = if self.config.note.is_empty() {
                    None
                } else {
                    Some(self.config.note.as_str())
                };
                trace.write_line(&session_start_line(
                    self.clock.now_monotonic_us(),
                    &started.backend,
                    started.width,
                    started.height,
                    fps,
                    note,
                ));
            }
            self.trace_session_started = true;
        }
        if self.touch_running {
            if let Some(server) = &self.touch {
                server.set_rect(self.config.touch_rect);
                server.set_device(self.config.touch_device.clone());
            }
        }
        Ok(started)
    }

    fn start_capture_attempt(&mut self, now: u64) {
        if self.capture_active {
            return;
        }
        let state = self.machine.state();
        if !state.is_active() || state == SessionState::RecoveringCapture {
            return;
        }
        let hz = self.server.as_ref().map(|s| s.client_hz()).unwrap_or(0);
        let fps = self.stream_fps;
        if hz > 0 && fps != self.config.fps {
            let cfg_fps = self.config.fps;
            (self.log)(&format!(
                "手机面板 {hz}Hz，编码帧率 {cfg_fps} → {fps} fps（多出来的帧只会积压成卡顿）"
            ));
        }
        match self.start_capture_raw(fps) {
            Ok(started) => {
                self.last_capture_fail_ms = None;
                (self.log)(&format!(
                    "编码器 {} / 采集 {}",
                    self.config.encoder, started.backend
                ));
                self.push_event(SessionEventKind::CaptureStarted {
                    backend: started.backend,
                    width: started.width,
                    height: started.height,
                    fps,
                });
                let connected = self.server.as_ref().map(|s| s.connected()).unwrap_or(false);
                self.transition(SessionTrigger::CaptureStarted { connected });
            }
            Err(err) => {
                self.last_capture_fail_ms = Some(now);
                (self.log)(&capture_failure_log(&err));
            }
        }
    }

    fn restart_capture_at(&mut self, now: u64, new_fps: u32) {
        if self.capture_active {
            self.stop_capture_source();
        }
        match self.start_capture_raw(new_fps) {
            Ok(started) => {
                self.last_capture_fail_ms = None;
                (self.log)(&format!(
                    "编码器 {} / 采集 {}",
                    self.config.encoder, started.backend
                ));
                self.push_event(SessionEventKind::CaptureStarted {
                    backend: started.backend,
                    width: started.width,
                    height: started.height,
                    fps: new_fps,
                });
                let connected = self.server.as_ref().map(|s| s.connected()).unwrap_or(false);
                self.transition(SessionTrigger::CaptureStarted { connected });
            }
            Err(err) => {
                self.last_capture_fail_ms = Some(now);
                (self.log)(&capture_failure_log(&err));
                self.push_event(SessionEventKind::CaptureRestartFailed {
                    error: err.to_string(),
                });
            }
        }
    }

    fn handle_client_connected(&mut self, info: ClientInfo) {
        if !self.machine.state().is_active() {
            return;
        }
        let now = self.clock.now_monotonic_ms();
        let serial = self
            .link
            .as_ref()
            .and_then(|manager| manager.current_serial());
        self.keep_link.on_client_connected(serial.as_deref());
        self.ever_client = true;
        self.connected_prev = true;
        let clients_total = self.server.as_ref().map(|s| s.stats().clients).unwrap_or(0);
        self.reconnects = clients_total.saturating_sub(1);
        let hz = info.hz;
        self.push_event(SessionEventKind::ClientConnected {
            addr: info.addr.to_string(),
            hz,
        });
        self.transition(SessionTrigger::ClientConnected);
        let new_fps = wanted_stream_fps(self.config.fps, hz);
        let old_fps = self.capture_fps;
        self.stream_fps = new_fps;
        if self.capture_active {
            if old_fps != new_fps {
                (self.log)(&format!(
                    "编码帧率 {old_fps} → {new_fps} fps（对齐手机面板 {hz}Hz）"
                ));
                self.capture_fps = new_fps;
                self.restart_capture_at(now, new_fps);
            }
        } else {
            if hz > 0 && old_fps != new_fps {
                (self.log)(&format!(
                    "编码帧率 {old_fps} → {new_fps} fps（对齐手机面板 {hz}Hz）"
                ));
            }
            self.capture_fps = new_fps;
            if self.machine.state() != SessionState::RecoveringCapture {
                self.start_capture_attempt(now);
            }
        }
    }

    fn handle_keyframe_request(&mut self) {
        if !self.machine.state().is_active() || !self.capture_active {
            return;
        }
        // Every DXK1 reaches the encoder: the old APK asks once when its
        // decoder falls behind and never retries, so dropping a request that
        // lands inside the log-throttle window can freeze the picture until
        // the next natural keyframe (which an infinite GOP never sends).
        if !self.capture.request_idr() {
            return;
        }
        self.keyframe_requests = self.keyframe_requests.saturating_add(1);
        let now = self.clock.now_monotonic_ms();
        let interval = dur_ms(self.config.keyframe_min_interval);
        let log_due = match self.last_keyframe_ms {
            Some(last) => now.saturating_sub(last) >= interval,
            None => true,
        };
        if log_due {
            self.last_keyframe_ms = Some(now);
            (self.log)("手机请求关键帧，已让编码器补一帧");
            self.push_event(SessionEventKind::KeyframeRequested);
        }
    }

    fn attempt_recovery(&mut self, now: u64, quiet: bool, old_size: Option<(u32, u32)>) {
        if self.capture_active {
            return;
        }
        let fps = self.stream_fps;
        match self.start_capture_raw(fps) {
            Ok(started) => {
                self.last_capture_fail_ms = None;
                self.finish_recovered(started, old_size);
            }
            Err(err) => {
                self.last_capture_fail_ms = Some(now);
                if !quiet {
                    (self.log)(&format!("  重连失败: {err}"));
                }
                self.push_event(SessionEventKind::CaptureRestartFailed {
                    error: err.to_string(),
                });
            }
        }
    }

    fn finish_recovered(&mut self, started: CaptureStarted, old_size: Option<(u32, u32)>) {
        self.watchdog.on_recovered();
        self.recoveries = self.recoveries.saturating_add(1);
        let fps = self.capture_fps;
        (self.log)(&format!(
            "  采集已恢复: {}  {}x{}@{}",
            started.backend, started.width, started.height, fps
        ));
        self.push_event(SessionEventKind::CaptureRecovered {
            backend: started.backend.clone(),
            width: started.width,
            height: started.height,
            fps,
        });
        let connected = self.server.as_ref().map(|s| s.connected()).unwrap_or(false);
        self.transition(SessionTrigger::CaptureRecovered { connected });
        if let Some((old_w, old_h)) = old_size {
            if (old_w, old_h) != (started.width, started.height) {
                (self.log)(&format!(
                    "  画面尺寸变了 {old_w}x{old_h} → {}x{}，让手机重新握手",
                    started.width, started.height
                ));
                if let Some(server) = &self.server {
                    server.drop_client();
                }
            }
        }
    }

    fn handle_capture_lost(&mut self, now: u64, reason: String, quiet: bool, hint: Option<String>) {
        let old_size = self.capture_size;
        self.push_event(SessionEventKind::CaptureLost {
            reason: reason.clone(),
        });
        if !quiet {
            let hint_text = hint.unwrap_or_default();
            (self.log)(&format!("采集中断：{reason}{hint_text}，正在重连采集…"));
            let tail = self.capture.error_tail();
            let last_line = tail
                .trim()
                .lines()
                .last()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string);
            if let Some(line) = last_line {
                (self.log)(&format!("  ffmpeg: {line}"));
            }
        }
        self.transition(SessionTrigger::CaptureLost);
        self.stop_capture_source();
        self.attempt_recovery(now, quiet, old_size);
    }

    fn uplink_state(&self) -> Option<UplinkState> {
        let server = self.server.as_ref()?;
        Some(UplinkState {
            client_hz: server.client_hz(),
            client_portrait: server.client_portrait(),
            keyframe_requests: server.keyframe_requests(),
            stats: server.client_stats(),
            stats_at_ms: server.client_stats_at_ms(),
            logs: Vec::new(),
        })
    }

    fn tick(&mut self) {
        if !self.machine.state().is_active() {
            return;
        }
        let Some(server) = self.server.clone() else {
            return;
        };
        let now = self.clock.now_monotonic_ms();
        let connected = server.connected();
        let hz = server.client_hz();
        if connected && hz > 0 {
            let wanted = wanted_stream_fps(self.config.fps, hz);
            if wanted != self.stream_fps {
                let old = self.stream_fps;
                self.stream_fps = wanted;
                self.capture_fps = wanted;
                (self.log)(&format!(
                    "编码帧率 {old} → {wanted} fps（对齐手机面板 {hz}Hz）"
                ));
                if self.capture_active {
                    self.restart_capture_at(now, wanted);
                }
            }
        }
        if !self.capture_active {
            if self.machine.state() == SessionState::RecoveringCapture {
                if let Some(quiet) = self.watchdog.begin_attempt(now) {
                    let old_size = self.capture_size;
                    self.attempt_recovery(now, quiet, old_size);
                }
            } else {
                self.tick_initial_capture(now, connected);
            }
        }
        if self.capture_active {
            let decision = self.watchdog.check(now, Some(self.capture.as_ref()));
            if let WatchdogDecision::Lost {
                reason,
                quiet,
                hint,
                ..
            } = decision
            {
                self.handle_capture_lost(now, reason, quiet, hint);
            }
        }
        if connected {
            let uplink = self.uplink_state();
            let capture_stats = self.capture_totals();
            let server_stats = server.stats();
            let sample = self.stats.sample(
                now,
                Some(capture_stats),
                &server_stats,
                uplink.as_ref(),
                self.stream_fps,
            );
            if let Some(sample) = sample {
                (self.log)(&sample.line);
                self.last_stats_line = Some(sample.line.clone());
                self.push_event(SessionEventKind::Stats { line: sample.line });
            }
        } else {
            let capture_stats = self.capture_totals();
            self.stats.record(now, Some(capture_stats));
        }
        let connected = server.connected();
        if connected {
            self.connected_prev = true;
        } else if self.connected_prev {
            self.connected_prev = false;
            self.transition(SessionTrigger::ClientDisconnected);
            self.push_event(SessionEventKind::ClientDisconnected);
        }
        let repairs_before = self.keep_link.repairs();
        let attempts_before = self.keep_link.attempts();
        if let Some(manager) = self.link.clone() {
            self.keep_link.tick(now, connected, manager.as_ref());
            let repairs_after = self.keep_link.repairs();
            let attempts_after = self.keep_link.attempts();
            if repairs_after > repairs_before || attempts_after > attempts_before {
                self.push_event(SessionEventKind::LinkRepair {
                    ok: repairs_after > repairs_before,
                    serial: self.keep_link.serial().map(str::to_string),
                });
            }
        }
        if self.config.match_phone && self.config.width > 0 && self.config.height > 0 {
            if let Some(upright) = server.client_portrait() {
                let virtual_portrait = self.config.height > self.config.width;
                if upright != virtual_portrait && self.orientation_hinted != Some(upright) {
                    self.orientation_hinted = Some(upright);
                    let phone = if upright { "竖屏" } else { "横屏" };
                    let screen = if virtual_portrait { "竖屏" } else { "横屏" };
                    let text = format!(
                        "手机现在是{phone}，虚拟屏是{screen}；点「停止」再「开始投屏」就按手机的方向重排"
                    );
                    (self.log)(&text);
                    self.push_event(SessionEventKind::OrientationHint { text });
                }
            }
        }
    }

    fn tick_initial_capture(&mut self, now: u64, connected: bool) {
        if self.capture_active {
            return;
        }
        let since = self
            .started_ms
            .map(|started| now.saturating_sub(started))
            .unwrap_or(0);
        let boot_wait = dur_ms(self.config.capture_boot_wait);
        if !connected && since < boot_wait {
            return;
        }
        if let Some(failed_at) = self.last_capture_fail_ms {
            if now.saturating_sub(failed_at) < dur_ms(self.config.recover_wait) {
                return;
            }
        }
        self.start_capture_attempt(now);
    }

    fn touch_config(&self) -> TouchConfig {
        let command_sender = Arc::clone(&self.command_sender);
        let on_notice: NoticeHook = Arc::new(move |notice: PhoneNotice| {
            send_from_callback(&command_sender, Command::PhoneNotice(notice));
        });
        TouchConfig {
            port: self.config.touch_port,
            bind: self.config.touch_bind_addr(),
            rect: self.config.touch_rect,
            device: self.config.touch_device.clone(),
            auth: self.config.touch_auth,
            auth_secret: self.config.touch_secret.clone(),
            inject: self.config.touch_inject.clone(),
            log: Arc::clone(&self.log),
            on_notice,
            ..TouchConfig::default()
        }
    }

    fn start_touch_server(&mut self) -> dx_core::Result<u16> {
        if self.touch_running {
            return Ok(self.touch_port);
        }
        let mut server = TouchServer::new(self.touch_config())?;
        let port = server.start()?;
        self.touch_port = port;
        self.touch_running = true;
        self.touch_ever_enabled = true;
        self.last_touch_stats = TouchServerStats::default();
        self.touch = Some(server);
        (self.log)(TOUCH_ENABLED_LOG);
        Ok(port)
    }

    fn stop_touch_server(&mut self, log_disabled: bool) {
        let Some(mut server) = self.touch.take() else {
            return;
        };
        if self.touch_running {
            server.stop();
            self.touch_running = false;
            (self.log)("触摸通道已停止");
        }
        self.last_touch_stats = server.stats();
        if log_disabled {
            (self.log)(TOUCH_DISABLED_LOG);
        }
    }

    fn set_touch_enabled(&mut self, enabled: bool) -> bool {
        if enabled {
            if self.touch_running {
                return true;
            }
            match self.start_touch_server() {
                Ok(_) => {
                    self.push_event(SessionEventKind::TouchChanged { enabled: true });
                    true
                }
                Err(err) => {
                    (self.log)(&format!("触摸通道启动失败: {err}"));
                    false
                }
            }
        } else {
            if !self.touch_running {
                return false;
            }
            self.stop_touch_server(true);
            self.push_event(SessionEventKind::TouchChanged { enabled: false });
            false
        }
    }

    fn release_touch(&mut self, why: &str) -> bool {
        match &self.touch {
            Some(server) if self.touch_running => server.release(why),
            _ => false,
        }
    }

    fn touch_snapshot(&self) -> TouchSnapshot {
        let live = self.touch.as_ref().map(|server| server.stats());
        let stats = live
            .clone()
            .unwrap_or_else(|| self.last_touch_stats.clone());
        TouchSnapshot {
            enabled: self.touch_ever_enabled,
            active: self.touch_running,
            port: self.touch_port,
            auth: self.config.touch_auth.as_str().to_string(),
            active_client: stats.active_client.clone(),
            events: stats.events,
            clients: stats.clients,
            notices: stats.notices,
            received: stats.received,
            merged: stats.merged,
            double_clicks: stats.double_clicks,
            rejected_auth: stats.rejected_auth,
            legacy_clients: stats.legacy_clients,
            authenticated_clients: stats.authenticated_clients,
        }
    }

    fn snapshot(&self) -> SessionSnapshot {
        let now = self.clock.now_monotonic_ms();
        let server_stats = self
            .server
            .as_ref()
            .map(|server| server.stats())
            .unwrap_or_default();
        let clients_total = server_stats.clients;
        let connected = self
            .server
            .as_ref()
            .map(|server| server.connected())
            .unwrap_or(false);
        let addr = self
            .server
            .as_ref()
            .and_then(|server| server.client_addr())
            .map(|addr| addr.to_string());
        let hz = self
            .server
            .as_ref()
            .map(|server| server.client_hz())
            .unwrap_or(0);
        let portrait = self
            .server
            .as_ref()
            .and_then(|server| server.client_portrait());
        let client_keyframe_requests = self
            .server
            .as_ref()
            .map(|server| server.keyframe_requests())
            .unwrap_or(0);
        let client_stats = self
            .server
            .as_ref()
            .and_then(|server| server.client_stats());
        let client_stats_at = self
            .server
            .as_ref()
            .and_then(|server| server.client_stats_at_ms());
        let stats_age_ms = client_stats_at.map(|at| now.saturating_sub(at));
        let capture_stats = self.capture_totals();
        let capture_backend = if self.capture_active {
            self.capture
                .backend_used()
                .or_else(|| self.capture_backend.clone())
        } else {
            self.capture_backend.clone()
        };
        let (width, height) = self
            .capture_size
            .unwrap_or((self.config.width, self.config.height));
        let uptime_ms = self.started_ms.map(|started| now.saturating_sub(started));
        let wire_bytes = self
            .server
            .as_ref()
            .map(|server| server.wire_bytes())
            .unwrap_or(0);
        SessionSnapshot {
            state: self.machine.state(),
            port: self.port,
            started_ms: self.started_ms,
            uptime_ms,
            ever_client: self.ever_client,
            clients_total,
            reconnects: self.reconnects,
            client: ClientSnapshot {
                connected,
                addr,
                hz,
                portrait,
                keyframe_requests: client_keyframe_requests,
                stats: client_stats,
                stats_age_ms,
            },
            capture: CaptureSnapshot {
                active: self.capture_active,
                backend: capture_backend,
                gpu: self.capture.gpu_used(),
                width,
                height,
                fps: self.capture_fps,
                frames: capture_stats.frames,
                bytes: capture_stats.bytes,
            },
            server_stats,
            capture_stats,
            capture_fps: self.stats.fps(),
            capture_mbps: self.stats.mbps(),
            link: LinkSnapshot {
                enabled: self.keep_link.enabled(),
                serial: self.keep_link.serial().map(str::to_string),
                link_back: self.keep_link.link_back(),
                repairs: self.keep_link.repairs(),
                attempts: self.keep_link.attempts(),
            },
            recoveries: self.recoveries,
            keyframe_requests: self.keyframe_requests,
            last_stats_line: self.last_stats_line.clone(),
            events: self.events.clone(),
            stop: self.stop_report.clone(),
            wire_bytes,
            touch: self.touch_snapshot(),
        }
    }
}

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn touch_bind_defaults_to_loopback_and_is_configurable() {
        let config = SessionConfig::default();
        assert!(config.touch_bind.is_none());
        assert_eq!(config.touch_bind_addr(), "127.0.0.1");
        assert!(config.server.auth_token.is_none());
        let wireless = SessionConfig {
            touch_bind: Some("0.0.0.0".to_string()),
            server: ServerConfig {
                auth_token: Some(vec![0xAB; 32]),
                ..ServerConfig::default()
            },
            ..SessionConfig::default()
        };
        assert_eq!(wireless.touch_bind_addr(), "0.0.0.0");
        assert_eq!(wireless.server.auth_token.as_ref().map(Vec::len), Some(32));
    }
}
