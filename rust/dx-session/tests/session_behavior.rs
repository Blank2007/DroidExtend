//! End-to-end behavioural tests for the session supervisor.
//!
//! Every test drives a real [`SessionHandle`] with a fake capture source, a fake
//! link manager and either no phone at all or a loopback TCP client speaking the
//! stage-3 wire protocol. Nothing here touches a real phone, adb or an encoder.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Barrier, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::clock::{monotonic_ms, Clock, SystemClock};
use dx_core::DxError;
use dx_protocol::frame::FrameHeader;
use dx_protocol::uplink::UplinkStats;
use dx_protocol::video::VideoHeader;
use dx_protocol::FRAME_HEADER_SIZE;

use dx_session::capture::{CaptureSource, CaptureStarted, CaptureStats};
use dx_session::keep_link::{
    LinkManager, LinkRepair, LINK_BACK_FIRST_TEXT, LINK_BACK_TEXT, LINK_LOST_TEXT,
    LINK_RECONNECTED_TEXT,
};
use dx_session::server::ServerConfig;
use dx_session::session::{
    SessionConfig, SessionDeps, SessionEventKind, SessionHandle, SessionSnapshot, StartReport,
};
use dx_session::state::SessionState;
use dx_session::{AccessUnit, LogSink};

const FAKE_PAYLOAD: [u8; 6] = [0, 0, 0, 1, 0x41, 0x9a];

#[derive(Clone, Default)]
struct Logs {
    lines: Arc<Mutex<Vec<String>>>,
}

impl Logs {
    fn new() -> Self {
        Self::default()
    }

    fn sink(&self) -> LogSink {
        let lines = Arc::clone(&self.lines);
        Arc::new(move |line: &str| {
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(line.to_string());
        })
    }

    fn all(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn count(&self, needle: &str) -> usize {
        self.all()
            .iter()
            .filter(|line| line.contains(needle))
            .count()
    }

    fn wait_for(&self, needle: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(line) = self.all().into_iter().find(|line| line.contains(needle)) {
                return line;
            }
            if Instant::now() >= deadline {
                panic!(
                    "timed out after {timeout:?} waiting for log {needle:?}; logs:\n{}",
                    self.all().join("\n")
                );
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn wait_until<T>(
    what: &str,
    timeout: Duration,
    logs: &Logs,
    mut probe: impl FnMut() -> Option<T>,
) -> T {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(value) = probe() {
            return value;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out after {timeout:?} waiting for {what}; logs:\n{}",
                logs.all().join("\n")
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn snap(handle: &SessionHandle) -> SessionSnapshot {
    handle.snapshot().expect("session snapshot")
}

fn has_event(snapshot: &SessionSnapshot, predicate: impl Fn(&SessionEventKind) -> bool) -> bool {
    snapshot.events.iter().any(|event| predicate(&event.kind))
}

fn write_uplink(stream: &mut TcpStream, line: &str) {
    stream
        .write_all(format!("{line}\n").as_bytes())
        .expect("write uplink line");
    let _ = stream.flush();
}

struct TestClient {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl TestClient {
    fn connect(port: u16) -> Self {
        let stream =
            TcpStream::connect(("127.0.0.1", port)).expect("connect to the session stream port");
        stream.set_nodelay(true).expect("set TCP_NODELAY");
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .expect("set read timeout");
        Self {
            stream,
            buf: Vec::new(),
        }
    }

    fn send_line(&mut self, line: &str) {
        write_uplink(&mut self.stream, line);
    }

    fn fill(&mut self, deadline: Instant) {
        let mut chunk = [0u8; 4096];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => panic!("server closed the connection while reading"),
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                    return;
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::TimedOut =>
                {
                    if Instant::now() >= deadline {
                        panic!("timed out waiting for server bytes");
                    }
                }
                Err(error) => panic!("client read failed: {error}"),
            }
        }
    }

    fn read_header(&mut self) -> VideoHeader {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if let Ok((header, used)) = VideoHeader::decode_prefix(&self.buf) {
                self.buf.drain(..used);
                return header;
            }
            if Instant::now() >= deadline {
                panic!(
                    "timed out reading the DXS header; buffered {} byte(s)",
                    self.buf.len()
                );
            }
            self.fill(deadline);
        }
    }

    fn read_frame(&mut self) -> (FrameHeader, Vec<u8>) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while self.buf.len() < FRAME_HEADER_SIZE {
            self.fill(deadline);
        }
        let header =
            FrameHeader::decode(&self.buf[..FRAME_HEADER_SIZE]).expect("valid frame header");
        self.buf.drain(..FRAME_HEADER_SIZE);
        let len = usize::try_from(header.len).expect("frame length fits usize");
        while self.buf.len() < len {
            self.fill(deadline);
        }
        let payload: Vec<u8> = self.buf.drain(..len).collect();
        (header, payload)
    }
}

struct FakeInner {
    active: bool,
    starts: u32,
    stops: u32,
    fail_starts: u32,
    dead: bool,
    stall: bool,
    stall_since: Option<Instant>,
    access_lost: bool,
    error_tail: String,
    emit_frames: bool,
    idr_ok: bool,
    idr_requests: u32,
    frames: u64,
    bytes: u64,
    backend: String,
    width: u32,
    height: u32,
}

impl Default for FakeInner {
    fn default() -> Self {
        Self {
            active: false,
            starts: 0,
            stops: 0,
            fail_starts: 0,
            dead: false,
            stall: false,
            stall_since: None,
            access_lost: false,
            error_tail: String::new(),
            emit_frames: true,
            idr_ok: true,
            idr_requests: 0,
            frames: 0,
            bytes: 0,
            backend: "fake".to_string(),
            width: 1920,
            height: 1080,
        }
    }
}

struct FakeCapture {
    inner: Mutex<FakeInner>,
}

impl FakeCapture {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FakeInner::default()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, FakeInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn set_stall(&self, stall: bool) {
        let mut inner = self.lock();
        inner.stall = stall;
        inner.stall_since = stall.then(Instant::now);
    }

    fn set_dead(&self, dead: bool) {
        self.lock().dead = dead;
    }

    fn set_access_lost(&self, lost: bool) {
        self.lock().access_lost = lost;
    }

    fn set_error_tail(&self, tail: &str) {
        self.lock().error_tail = tail.to_string();
    }

    fn fail_next_starts(&self, count: u32) {
        self.lock().fail_starts = count;
    }

    fn set_idr_ok(&self, ok: bool) {
        self.lock().idr_ok = ok;
    }

    fn set_size(&self, width: u32, height: u32) {
        let mut inner = self.lock();
        inner.width = width;
        inner.height = height;
    }

    fn starts(&self) -> u32 {
        self.lock().starts
    }

    fn idr_requests(&self) -> u32 {
        self.lock().idr_requests
    }

    fn frames(&self) -> u64 {
        self.lock().frames
    }
}

impl CaptureSource for FakeCapture {
    fn start(&self) -> dx_core::Result<CaptureStarted> {
        let mut inner = self.lock();
        if inner.fail_starts > 0 {
            inner.fail_starts -= 1;
            return Err(DxError::other("boom"));
        }
        inner.active = true;
        inner.starts += 1;
        inner.stall = false;
        inner.stall_since = None;
        inner.dead = false;
        inner.access_lost = false;
        inner.frames = 0;
        inner.bytes = 0;
        Ok(CaptureStarted {
            backend: inner.backend.clone(),
            width: inner.width,
            height: inner.height,
        })
    }

    fn get_units(&self, timeout: Duration) -> Vec<AccessUnit> {
        let deadline = Instant::now() + timeout;
        loop {
            let (active, emitting) = {
                let inner = self.lock();
                (
                    inner.active,
                    inner.active && !inner.dead && !inner.stall && inner.emit_frames,
                )
            };
            if emitting {
                let slice = timeout.min(Duration::from_millis(15));
                if !slice.is_zero() {
                    thread::sleep(slice);
                }
                let mut inner = self.lock();
                if inner.active && !inner.dead && !inner.stall && inner.emit_frames {
                    inner.frames += 1;
                    inner.bytes += FAKE_PAYLOAD.len() as u64;
                    let stamp_us = monotonic_ms().saturating_mul(1000);
                    return vec![AccessUnit::new(FAKE_PAYLOAD.to_vec(), false, stamp_us)];
                }
                continue;
            }
            if !active {
                return Vec::new();
            }
            let now = Instant::now();
            if now >= deadline {
                return Vec::new();
            }
            let remaining = deadline.saturating_duration_since(now);
            thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    }

    fn request_idr(&self) -> bool {
        let mut inner = self.lock();
        if inner.active && inner.idr_ok {
            inner.idr_requests += 1;
            true
        } else {
            false
        }
    }

    fn dead(&self) -> bool {
        let inner = self.lock();
        inner.active && inner.dead
    }

    fn stalled(&self, limit: Duration) -> bool {
        let inner = self.lock();
        inner.active
            && inner.stall
            && inner
                .stall_since
                .is_some_and(|since| since.elapsed() >= limit)
    }

    fn access_lost(&self) -> bool {
        let inner = self.lock();
        inner.active && inner.access_lost
    }

    fn error_tail(&self) -> String {
        self.lock().error_tail.clone()
    }

    fn stats(&self) -> CaptureStats {
        let inner = self.lock();
        CaptureStats {
            frames: inner.frames,
            bytes: inner.bytes,
            dropped: 0,
        }
    }

    fn backend_used(&self) -> Option<String> {
        let inner = self.lock();
        inner.active.then(|| inner.backend.clone())
    }

    fn stop(&self) {
        let mut inner = self.lock();
        inner.active = false;
        inner.stops += 1;
        inner.stall = false;
        inner.stall_since = None;
        inner.dead = false;
        inner.access_lost = false;
    }
}

#[derive(Clone)]
enum RepairReply {
    Repair(LinkRepair),
    Fail(String),
}

struct LinkState {
    queue: VecDeque<RepairReply>,
    serial: Option<String>,
    calls: Vec<u64>,
}

struct FakeLinkManager {
    state: Mutex<LinkState>,
}

impl FakeLinkManager {
    fn new(serial: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(LinkState {
                queue: VecDeque::new(),
                serial: serial.map(str::to_string),
                calls: Vec::new(),
            }),
        })
    }

    fn push(&self, reply: RepairReply) {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .queue
            .push_back(reply);
    }

    fn calls(&self) -> Vec<u64> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .calls
            .clone()
    }
}

impl LinkManager for FakeLinkManager {
    fn repair(&self, now_ms: u64) -> dx_core::Result<Option<LinkRepair>> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.calls.push(now_ms);
        match state.queue.pop_front() {
            Some(RepairReply::Repair(repair)) => {
                state.serial = Some(repair.serial.clone());
                Ok(Some(repair))
            }
            Some(RepairReply::Fail(message)) => Err(DxError::other(message)),
            None => Ok(None),
        }
    }

    fn current_serial(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .serial
            .clone()
    }
}

fn test_config() -> SessionConfig {
    SessionConfig {
        server: ServerConfig {
            port: 0,
            ..Default::default()
        },
        width: 1920,
        height: 1080,
        fps: 60,
        encoder: "h264_nvenc".to_string(),
        note: "qnote".to_string(),
        match_phone: false,
        capture_boot_wait: Duration::from_secs(5),
        hello_grace: Duration::from_millis(50),
        stall_limit: Duration::from_millis(100),
        recover_wait: Duration::from_millis(150),
        stats_every: Duration::from_millis(100),
        stats_quiet: Duration::ZERO,
        stats_late: Duration::ZERO,
        link_first_grace: Duration::from_millis(100),
        link_retry: Duration::from_millis(50),
        link_retry_back: Duration::from_secs(10),
        keyframe_min_interval: Duration::from_millis(100),
        ..SessionConfig::default()
    }
}

fn spawn_session(
    config: SessionConfig,
    capture: Arc<dyn CaptureSource>,
    link: Option<Arc<dyn LinkManager>>,
    logs: &Logs,
) -> SessionHandle {
    let deps = SessionDeps {
        capture,
        link,
        clock: Arc::new(SystemClock) as Arc<dyn Clock>,
        log: logs.sink(),
    };
    SessionHandle::spawn(config, deps).expect("spawn session supervisor")
}

fn assert_invalid_start(result: dx_core::Result<StartReport>) {
    match result {
        Err(DxError::InvalidInput(message)) => {
            assert!(
                message.contains("already") || message.contains("running"),
                "duplicate start message must mention already/running: {message}"
            );
        }
        other => panic!("duplicate start must fail with InvalidInput, got {other:?}"),
    }
}

#[test]
fn basic_start_stop_and_concurrent_start_guard() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let handle = Arc::new(spawn_session(test_config(), capture.clone(), None, &logs));

    let idle = snap(&handle);
    assert_eq!(idle.state, SessionState::Idle);
    assert_eq!(idle.port, 0);
    assert!(idle.started_ms.is_none());

    // Two racing Start calls: exactly one succeeds, the other gets InvalidInput.
    let barrier = Arc::new(Barrier::new(2));
    let mut threads = Vec::new();
    for _ in 0..2 {
        let handle = Arc::clone(&handle);
        let barrier = Arc::clone(&barrier);
        threads.push(thread::spawn(move || {
            barrier.wait();
            handle.start(Duration::from_secs(5))
        }));
    }
    let results: Vec<dx_core::Result<StartReport>> = threads
        .into_iter()
        .map(|thread| thread.join().expect("start thread"))
        .collect();
    let successes: Vec<StartReport> = results
        .iter()
        .filter_map(|result| match result {
            Ok(report) => Some(report.clone()),
            Err(_) => None,
        })
        .collect();
    assert_eq!(successes.len(), 1, "exactly one concurrent start must win");
    assert_eq!(results.iter().filter(|result| result.is_err()).count(), 1);
    for result in results {
        if result.is_err() {
            assert_invalid_start(result);
        }
    }
    let report = &successes[0];
    assert_eq!(report.state, SessionState::Listening);
    let port = report.port;
    assert!(port > 0, "port 0 must resolve to an ephemeral port");
    logs.wait_for(
        &format!("监听 127.0.0.1:{port}，等待手机连接…"),
        Duration::from_secs(2),
    );

    let listening = snap(&handle);
    assert_eq!(listening.state, SessionState::Listening);
    assert_eq!(listening.port, port);
    assert_eq!(listening.started_ms, Some(report.started_ms));
    assert!(listening.uptime_ms.is_some());
    assert!(!listening.ever_client);
    assert_eq!(listening.clients_total, 0);
    assert_eq!(listening.reconnects, 0);
    assert!(!listening.client.connected);
    assert!(
        !listening.capture.active,
        "no capture before client or boot wait"
    );
    assert!(!listening.link.enabled);
    assert_eq!(listening.events[0].seq, 1);
    assert_eq!(
        listening.events[0].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Idle,
            to: SessionState::Starting,
        }
    );
    assert_eq!(
        listening.events[1].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Starting,
            to: SessionState::Listening,
        }
    );

    // Sequential duplicate start while active is rejected too.
    assert_invalid_start(handle.start(Duration::from_secs(5)));

    let stop = handle.stop(Duration::from_secs(10)).expect("first stop");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
    assert!(stop.elapsed_ms < 5000, "stop took {} ms", stop.elapsed_ms);
    assert!(stop.server_stop_ms <= stop.elapsed_ms);
    assert!(stop.capture_stop_ms <= stop.elapsed_ms);
    logs.wait_for("会话已停止", Duration::from_secs(2));

    let stopped = snap(&handle);
    assert_eq!(stopped.state, SessionState::Stopped);
    assert_eq!(stopped.stop.as_ref(), Some(&stop));
    assert!(has_event(&stopped, |kind| matches!(
        kind,
        SessionEventKind::StateChanged {
            from: SessionState::Listening,
            to: SessionState::Stopping,
        }
    )));
    assert!(has_event(&stopped, |kind| matches!(
        kind,
        SessionEventKind::StateChanged {
            from: SessionState::Stopping,
            to: SessionState::Stopped,
        }
    )));
    assert!(has_event(&stopped, |kind| matches!(
        kind,
        SessionEventKind::Stopping
    )));
    assert!(has_event(&stopped, |kind| matches!(
        kind,
        SessionEventKind::Stopped
    )));

    // A repeated stop is idempotent.
    let again = handle.stop(Duration::from_secs(10)).expect("repeat stop");
    assert!(again.already_stopped);
    assert_eq!(again.elapsed_ms, 0);
    assert_eq!(again.server_stop_ms, 0);
    assert_eq!(again.capture_stop_ms, 0);
    assert_eq!(again.state, SessionState::Stopped);

    // A stopped session can be started again.
    let second = handle
        .start(Duration::from_secs(5))
        .expect("restart after stop");
    assert_eq!(second.state, SessionState::Listening);
    assert!(second.port > 0);
    let second_stop = handle
        .stop(Duration::from_secs(10))
        .expect("stop second run");
    assert!(!second_stop.already_stopped);
    assert_eq!(second_stop.state, SessionState::Stopped);

    let handle = match Arc::try_unwrap(handle) {
        Ok(handle) => handle,
        Err(_) => panic!("session handle is still shared"),
    };
    let shutdown = handle.shutdown(Duration::from_secs(5)).expect("shutdown");
    assert!(shutdown.already_stopped);
    assert_eq!(shutdown.state, SessionState::Stopped);
}

#[test]
fn client_connects_streams_and_reconnects_while_capture_keeps_running() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let handle = spawn_session(test_config(), capture.clone(), None, &logs);
    let started = handle.start(Duration::from_secs(5)).expect("start");
    let port = started.port;

    let mut client = TestClient::connect(port);
    client.send_line("DXH1 60");
    let header = client.read_header();
    assert_eq!(header.width, 1920);
    assert_eq!(header.height, 1080);
    assert_eq!(header.fps, 60);
    assert_eq!(header.note, "qnote");

    let snapshot = wait_until(
        "streaming with capture active",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming && s.capture.active).then_some(s)
        },
    );
    assert!(snapshot.client.connected);
    assert_eq!(snapshot.client.hz, 60);
    assert!(snapshot.ever_client);
    assert_eq!(snapshot.clients_total, 1);
    assert_eq!(snapshot.reconnects, 0);
    assert_eq!(snapshot.capture.backend.as_deref(), Some("fake"));
    assert_eq!(snapshot.capture.fps, 60);
    assert!(!snapshot.link.enabled);
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::ClientConnected { hz: 60, .. }
    )));
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::CaptureStarted { fps: 60, .. }
    )));
    logs.wait_for("编码器 h264_nvenc / 采集 fake", Duration::from_secs(2));

    let (frame_header, payload) = client.read_frame();
    assert_eq!(payload, FAKE_PAYLOAD);
    assert_eq!(frame_header.len as usize, FAKE_PAYLOAD.len());
    assert!(frame_header.stamp_us > 0);
    let frames_before = capture.frames();
    let (_, payload2) = client.read_frame();
    assert_eq!(payload2, FAKE_PAYLOAD);
    assert!(capture.frames() > frames_before);

    // The phone drops: state returns to Listening, capture keeps running.
    drop(client);
    let snapshot = wait_until(
        "listening after disconnect",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Listening && !s.client.connected).then_some(s)
        },
    );
    assert!(snapshot.capture.active);
    assert_eq!(snapshot.capture.backend.as_deref(), Some("fake"));
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::ClientDisconnected
    )));
    let frames_at_disconnect = capture.frames();
    thread::sleep(Duration::from_millis(120));
    assert!(
        capture.frames() > frames_at_disconnect,
        "capture must keep emitting"
    );
    assert_eq!(
        capture.starts(),
        1,
        "capture must not restart on disconnect"
    );
    let mid = snap(&handle);
    assert!(mid.capture.frames > 0);

    // Reconnect: a fresh handshake and frames flow again without restarting capture.
    let mut client2 = TestClient::connect(port);
    client2.send_line("DXH1 60");
    let header2 = client2.read_header();
    assert_eq!(header2.width, 1920);
    assert_eq!(header2.fps, 60);
    let snapshot = wait_until(
        "streaming after reconnect",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming && s.clients_total == 2).then_some(s)
        },
    );
    assert_eq!(snapshot.reconnects, 1);
    assert_eq!(snapshot.clients_total, 2);
    assert_eq!(snapshot.capture.backend.as_deref(), Some("fake"));
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::ClientConnected { hz: 60, .. }
    )));
    let (_, payload3) = client2.read_frame();
    assert_eq!(payload3, FAKE_PAYLOAD);
    assert_eq!(
        capture.starts(),
        1,
        "capture keeps running across reconnects"
    );

    let stop = handle.stop(Duration::from_secs(10)).expect("stop");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
}

#[test]
fn late_hello_aligns_fps_and_restarts_capture() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let mut config = test_config();
    config.fps = 240;
    config.server.hello_timeout = Duration::from_millis(100);
    config.server.uplink_poll = Duration::from_millis(50);
    config.server.hello_late = Duration::from_secs(3);
    let handle = spawn_session(config, capture.clone(), None, &logs);
    let started = handle.start(Duration::from_secs(5)).expect("start");

    let mut client = TestClient::connect(started.port);
    // Send no hello: the server times out and handshakes with hz = 0.
    let header = client.read_header();
    assert_eq!(
        header.fps, 240,
        "without a hello the configured fps is kept"
    );

    let snapshot = wait_until(
        "capture started at cfg fps",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming && s.capture.active && s.capture.fps == 240)
                .then_some(s)
        },
    );
    assert_eq!(snapshot.client.hz, 0);
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::ClientConnected { hz: 0, .. }
    )));
    assert_eq!(capture.starts(), 1);
    let _frame = client.read_frame();

    // A hello arriving after the timeout is still honoured by the uplink reader.
    client.send_line("DXH1 120");
    logs.wait_for(
        "编码帧率 240 → 120 fps（对齐手机面板 120Hz）",
        Duration::from_secs(3),
    );
    let snapshot = wait_until(
        "capture aligned to 120 fps",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.capture.fps == 120 && s.client.hz == 120).then_some(s)
        },
    );
    assert_eq!(snapshot.state, SessionState::Streaming);
    assert!(snapshot.capture.active);
    assert!(
        capture.starts() >= 2,
        "capture must restart to apply the aligned fps (starts={})",
        capture.starts()
    );
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureStarted { fps: 120, .. }
    )));
    let _frame = client.read_frame();
    let stop = handle.stop(Duration::from_secs(10)).expect("stop");
    assert_eq!(stop.state, SessionState::Stopped);
}

#[test]
fn watchdog_recovers_from_stall_and_dead_capture() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let mut config = test_config();
    config.capture_boot_wait = Duration::from_millis(50);
    config.stall_limit = Duration::from_millis(100);
    config.recover_wait = Duration::from_millis(150);
    let handle = spawn_session(config, capture.clone(), None, &logs);
    let started = handle.start(Duration::from_secs(5)).expect("start");

    // Without a client, capture starts once capture_boot_wait elapses.
    wait_until(
        "capture active without a client",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Listening && s.capture.active).then_some(s)
        },
    );
    logs.wait_for("编码器 h264_nvenc / 采集 fake", Duration::from_secs(2));
    wait_until("fake frames flowing", Duration::from_secs(2), &logs, || {
        (capture.frames() > 0).then_some(())
    });

    // 1) Stalled capture: ACCESS_LOST hint, ffmpeg error tail, one failed restart.
    capture.set_error_tail("frame= 17 fps=0\nError while decoding stream #0:0\n");
    capture.set_access_lost(true);
    capture.fail_next_starts(1);
    capture.set_stall(true);

    logs.wait_for("采集中断：采集卡住（0 秒没有画面）", Duration::from_secs(3));
    logs.wait_for(
        "（DXGI 报 887a0026 ACCESS_LOST：显示模式变了，或者刚弹过 UAC 提权窗口），正在重连采集…",
        Duration::from_secs(2),
    );
    logs.wait_for(
        "  ffmpeg: Error while decoding stream #0:0",
        Duration::from_secs(2),
    );
    logs.wait_for("  重连失败: boom", Duration::from_secs(2));
    logs.wait_for("  采集已恢复: fake  1920x1080@60", Duration::from_secs(3));

    let snapshot = wait_until(
        "recovery from stall recorded",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.recoveries == 1 && s.capture.active && s.capture.fps == 60).then_some(s)
        },
    );
    assert_eq!(snapshot.state, SessionState::Listening);
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureLost { reason } if reason.as_str() == "采集卡住（0 秒没有画面）"
    )));
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureRestartFailed { error } if error.as_str() == "boom"
    )));
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureRecovered { backend, width: 1920, height: 1080, fps: 60 }
            if backend.as_str() == "fake"
    )));
    wait_until(
        "frames flowing again after recovery",
        Duration::from_secs(2),
        &logs,
        || (capture.frames() > 0).then_some(()),
    );

    // 2) Client connected, then capture dies and comes back with a new frame size.
    capture.set_error_tail("");
    let mut client = TestClient::connect(started.port);
    client.send_line("DXH1 60");
    let header = client.read_header();
    assert_eq!(header.fps, 60);
    wait_until(
        "streaming after connect",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming).then_some(s)
        },
    );
    let _frame = client.read_frame();

    capture.set_size(1280, 720);
    capture.set_dead(true);
    logs.wait_for("采集中断：采集进程已退出", Duration::from_secs(3));
    logs.wait_for("  采集已恢复: fake  1280x720@60", Duration::from_secs(3));
    logs.wait_for(
        "  画面尺寸变了 1920x1080 → 1280x720，让手机重新握手",
        Duration::from_secs(3),
    );

    let snapshot = wait_until(
        "disconnect after size change",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Listening && s.recoveries == 2).then_some(s)
        },
    );
    assert_eq!(snapshot.capture.width, 1280);
    assert_eq!(snapshot.capture.height, 720);
    assert!(!snapshot.client.connected);
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::ClientDisconnected
    )));
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureLost { reason } if reason.as_str() == "采集进程已退出"
    )));
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureRecovered { backend, width: 1280, height: 720, fps: 60 }
            if backend.as_str() == "fake"
    )));
    // Session totals keep the counters of stopped backend instances: the
    // current instance restarts its own counter at zero, the snapshot does not.
    wait_until(
        "frames flowing after second recovery",
        Duration::from_secs(2),
        &logs,
        || (capture.frames() >= 2).then_some(()),
    );
    let totals = wait_until(
        "cumulative capture stats cover previous instances",
        Duration::from_secs(2),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.capture.active && s.capture_stats.frames > capture.frames()).then_some(s)
        },
    );
    assert_eq!(totals.capture.frames, totals.capture_stats.frames);
    assert_eq!(totals.capture.bytes, totals.capture_stats.bytes);
    assert!(totals.capture_stats.frames > capture.frames());
    let stop = handle.stop(Duration::from_secs(10)).expect("stop");
    assert_eq!(stop.state, SessionState::Stopped);
    let after = handle.snapshot().expect("snapshot after stop");
    assert!(after.capture_stats.frames >= totals.capture_stats.frames);
    assert!(after.capture_stats.bytes >= totals.capture_stats.bytes);
    assert_eq!(after.capture.frames, after.capture_stats.frames);
    assert_eq!(after.capture.bytes, after.capture_stats.bytes);
}

#[test]
fn keep_link_repairs_while_waiting_and_logs_lost_and_reconnect() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let manager = FakeLinkManager::new(None);
    manager.push(RepairReply::Fail("adb missing".to_string()));
    manager.push(RepairReply::Repair(LinkRepair {
        serial: "SER1".to_string(),
        mappings: vec![27183, 27184],
    }));
    let link: Arc<dyn LinkManager> = manager.clone();

    let mut config = test_config();
    config.link_first_grace = Duration::from_millis(100);
    config.link_retry = Duration::from_millis(50);
    config.link_retry_back = Duration::from_secs(10);
    let handle = spawn_session(config, capture.clone(), Some(link), &logs);
    let started = handle.start(Duration::from_secs(5)).expect("start");

    // Failed repair is logged, then a successful repair logs the first-time link-back line.
    logs.wait_for(
        "  重新建立 adb 转发失败: adb missing",
        Duration::from_secs(3),
    );
    logs.wait_for(LINK_BACK_FIRST_TEXT, Duration::from_secs(3));
    let snapshot = wait_until(
        "first repair recorded",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.link.repairs == 1 && s.link.link_back && s.link.serial.as_deref() == Some("SER1"))
                .then_some(s)
        },
    );
    assert!(snapshot.link.enabled);
    assert!(snapshot.link.attempts >= 2);
    assert_eq!(manager.calls().len(), 2);
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::LinkRepair {
            ok: false,
            serial: None
        }
    )));
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::LinkRepair { ok: true, serial: Some(serial) } if serial.as_str() == "SER1"
    )));

    // link_back uses the slower retry interval: no extra attempts yet.
    thread::sleep(Duration::from_millis(150));
    assert_eq!(
        manager.calls().len(),
        2,
        "retry_back must throttle repair attempts"
    );

    // First phone connects: capture starts on demand; the reconnect line fires because the link was gone.
    let mut client = TestClient::connect(started.port);
    client.send_line("DXH1 60");
    let header = client.read_header();
    assert_eq!(header.fps, 60);
    let snapshot = wait_until(
        "streaming on first connect",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming && s.capture.active).then_some(s)
        },
    );
    assert_eq!(logs.count(LINK_RECONNECTED_TEXT), 1);
    assert!(!snapshot.link.link_back);
    assert_eq!(snapshot.link.serial.as_deref(), Some("SER1"));
    let _frame = client.read_frame();

    // Phone drops: next repair succeeds with a new serial, 1.5 s later the lost line is logged.
    manager.push(RepairReply::Repair(LinkRepair {
        serial: "SER2".to_string(),
        mappings: vec![27183, 27184],
    }));
    drop(client);
    logs.wait_for(LINK_LOST_TEXT, Duration::from_secs(4));
    logs.wait_for(LINK_BACK_TEXT, Duration::from_secs(4));
    let snapshot = wait_until(
        "second repair recorded",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.link.repairs == 2 && s.link.serial.as_deref() == Some("SER2")).then_some(s)
        },
    );
    assert!(snapshot.link.link_back);
    assert_eq!(snapshot.state, SessionState::Listening);
    assert_eq!(manager.calls().len(), 3);
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::LinkRepair { ok: true, serial: Some(serial) } if serial.as_str() == "SER2"
    )));

    // Phone reconnects after the loss: the reconnect line is logged again.
    let mut client2 = TestClient::connect(started.port);
    client2.send_line("DXH1 60");
    let header2 = client2.read_header();
    assert_eq!(header2.fps, 60);
    let snapshot = wait_until(
        "streaming after reconnect",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.state == SessionState::Streaming && s.capture.active).then_some(s)
        },
    );
    assert_eq!(logs.count(LINK_RECONNECTED_TEXT), 2);
    assert!(!snapshot.link.link_back);
    assert_eq!(snapshot.link.repairs, 2);
    let _frame = client2.read_frame();
    let stop = handle.stop(Duration::from_secs(10)).expect("stop");
    assert_eq!(stop.state, SessionState::Stopped);
}

#[test]
fn stats_keyframe_and_orientation_hints_with_client() {
    let logs = Logs::new();
    let capture = FakeCapture::new();
    let mut config = test_config();
    config.match_phone = true;
    config.server.uplink_poll = Duration::from_millis(50);
    config.keyframe_min_interval = Duration::from_millis(100);
    let handle = spawn_session(config, capture.clone(), None, &logs);
    let started = handle.start(Duration::from_secs(5)).expect("start");

    let mut client = TestClient::connect(started.port);
    client.send_line("DXH1 60");
    let header = client.read_header();
    assert_eq!(header.fps, 60);
    let _first = client.read_frame();
    let mut writer = client.stream.try_clone().expect("clone client stream");
    let drainer = thread::spawn(move || {
        let mut client = client;
        let mut sink = [0u8; 16 * 1024];
        loop {
            match client.stream.read(&mut sink) {
                Ok(0) => break,
                Ok(_) => {}
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::TimedOut => {}
                Err(_) => break,
            }
        }
    });

    // 1) No phone report yet: the "no report" stats line appears after the quiet window.
    let first_line = wait_until("first stats line", Duration::from_secs(4), &logs, || {
        let s = handle.snapshot().ok()?;
        s.last_stats_line.clone()
    });
    assert!(first_line.starts_with("采集 "), "stats line: {first_line}");
    assert!(first_line.contains(" 发送 "), "stats line: {first_line}");
    assert!(first_line.contains("Mbps"), "stats line: {first_line}");
    assert!(
        first_line.contains("手机暂无回报（1.8.4 之前的 App 不会回话）"),
        "stats line: {first_line}"
    );
    let snapshot = snap(&handle);
    assert!(snapshot.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::Stats { line } if line == &first_line
    )));

    // 2) A real phone report (DXU1) switches the stats line to the reported figures.
    write_uplink(&mut writer, "DXU1 60 60 8000 16");
    let reported = logs.wait_for(
        "手机 收 60 fps / 显示 60 fps · 16 ms",
        Duration::from_secs(5),
    );
    assert!(reported.starts_with("采集 "), "stats line: {reported}");
    assert!(!reported.contains("手机暂无回报"), "stats line: {reported}");
    let snapshot = wait_until(
        "reported stats line stored",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.last_stats_line.as_deref() == Some(reported.as_str())).then_some(s)
        },
    );
    assert_eq!(
        snapshot.client.stats,
        Some(UplinkStats {
            recv_fps: 60,
            shown_fps: 60,
            kbps: 8000,
            latency_ms: 16,
        })
    );
    assert_eq!(snapshot.client.hz, 60);
    let age = snapshot.client.stats_age_ms.expect("stats age");
    assert!(age < 6000, "unexpected stats age {age}");

    // 3) Keyframe request is forwarded once; a failed request is silently ignored.
    write_uplink(&mut writer, "DXK1");
    logs.wait_for("手机请求关键帧，已让编码器补一帧", Duration::from_secs(3));
    let snapshot = wait_until(
        "keyframe request forwarded",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.keyframe_requests == 1 && s.client.keyframe_requests == 1).then_some(s)
        },
    );
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::KeyframeRequested
    )));
    assert_eq!(capture.idr_requests(), 1);

    capture.set_idr_ok(false);
    thread::sleep(Duration::from_millis(150));
    write_uplink(&mut writer, "DXK1");
    wait_until(
        "second DXK1 counted by the server",
        Duration::from_secs(3),
        &logs,
        || {
            let s = handle.snapshot().ok()?;
            (s.client.keyframe_requests == 2).then_some(s)
        },
    );
    thread::sleep(Duration::from_millis(300));
    let snapshot = snap(&handle);
    assert_eq!(
        snapshot.keyframe_requests, 1,
        "a failed request_idr must not be counted"
    );
    assert_eq!(snapshot.client.keyframe_requests, 2);
    assert_eq!(logs.count("手机请求关键帧"), 1);
    assert_eq!(capture.idr_requests(), 1);

    // 4) A portrait phone with a landscape virtual screen produces one orientation hint.
    write_uplink(&mut writer, "DXP1 1");
    logs.wait_for(
        "手机现在是竖屏，虚拟屏是横屏；点「停止」再「开始投屏」就按手机的方向重排",
        Duration::from_secs(3),
    );
    let snapshot = wait_until("portrait reported", Duration::from_secs(3), &logs, || {
        let s = handle.snapshot().ok()?;
        (s.client.portrait == Some(true)).then_some(s)
    });
    assert!(has_event(&snapshot, |kind| matches!(
        kind,
        SessionEventKind::OrientationHint { .. }
    )));
    assert_eq!(logs.count("手机现在是竖屏"), 1);

    let stop = handle.stop(Duration::from_secs(10)).expect("stop");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
    let _ = drainer.join();
}
