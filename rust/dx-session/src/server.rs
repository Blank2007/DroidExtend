//! Single-writer TCP stream server for the DroidExtend video protocol.
//!
//! Ports `host/server.py`: listens on `127.0.0.1:<port>` (usually 27183),
//! accepts one phone at a time, reads the optional `DXH1 <hz>` hello line,
//! writes the `DXS3`/`DXS2` handshake header, then pushes access units as
//! `<IQ>`-prefixed frames and reads phone-to-host uplink lines (`DXU1`, `DXL1`,
//! `DXP1`, `DXK1`, late `DXH1`).
//!
//! Deliberate fixes relative to the Python server (audit finding H4):
//! - The handshake header and every frame write share one per-connection
//!   writer lock, so header bytes and frame bytes can never interleave, and
//!   [`StreamServer::put`] never writes before the handshake header is out.
//! - Accepted sockets run in non-blocking mode and every wait is an explicit,
//!   independent logical deadline instead of a shared socket timeout: the hello
//!   read uses `hello_timeout`, the uplink loop uses `hello_late` /
//!   `uplink_poll`, and writes use `send_wait` slices against their own
//!   `send_stall` budget. The uplink thread therefore keeps recording phone
//!   statistics while a slow client blocks a frame write, and no read timeout
//!   can abort a write (audit finding H4).
//! - `SO_RCVTIMEO` / `SO_SNDTIMEO` are deliberately never used: on Windows a
//!   blocking `send` that hits `SO_SNDTIMEO` may already have transmitted all
//!   bytes and still report `WSAETIMEDOUT`, so retrying duplicates stream
//!   bytes; non-blocking writes report the exact byte count written.
//! - `put` waits in `send_wait` slices with its own `send_stall` budget; the
//!   uplink thread keeps running while a slow client blocks a write.
//! - Frame payloads are validated against `1..=max_unit` before writing.
//! - When the uplink thread hits EOF or a socket error on the current
//!   connection it clears the connection, so [`StreamServer::connected`]
//!   immediately turns `false` (old `_read_uplink` left `self.conn` set).
//!
//! Platform note: stable `std` on Windows exposes neither `SO_SNDBUF` nor
//! `SO_REUSEADDR`, and this workspace forbids `unsafe` and new dependencies.
//! [`ServerConfig::sndbuf`] is kept for parity and future use, but the socket
//! option is not applied; `TcpListener::bind` is used as-is (ports opened with
//! `port == 0` are always free).

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_core::clock::Clock;
use dx_core::{DxError, Result as DxResult};
use dx_protocol::frame::encode_frame_header;
use dx_protocol::uplink::{
    hello_late_log_line, hello_log_line, parse_hello_bytes, phone_log_line, portrait_log_line,
    HelloParse, UplinkEvent, UplinkReader, UplinkStats,
};
use dx_protocol::video::VideoHeader;
use dx_protocol::FRAME_HEADER_SIZE;
use dx_protocol::{HELLO_LATE_MS, HELLO_MAX, HELLO_TIMEOUT_MS, MAX_UNIT, UPLINK_POLL_MS};

use crate::AccessUnit;

/// Thread-safe log sink shared with the session layer.
pub type LogSink = crate::LogSink;

/// Frame write durations at or above this many milliseconds count as slow.
const SLOW_FRAME_MS: f64 = 25.0;
/// Idle sleep of the non-blocking accept loop (keeps `stop` responsive).
const ACCEPT_IDLE_SLEEP: Duration = Duration::from_millis(5);
/// Sleep slice of the non-blocking hello read loop (keeps `stop` responsive).
const HELLO_SLEEP_SLICE: Duration = Duration::from_millis(5);
/// Sleep slice of the non-blocking uplink read loop.
const UPLINK_SLEEP_SLICE: Duration = Duration::from_millis(5);
/// Sleep slice while waiting for socket writability in `write_parts`.
const WRITE_SLEEP_SLICE: Duration = Duration::from_millis(5);
/// Total time `stop` waits for its threads before detaching the stragglers.
const STOP_JOIN_BUDGET: Duration = Duration::from_millis(800);

/// Configuration of a [`StreamServer`].
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// TCP port to listen on; `0` picks an ephemeral port.
    pub port: u16,
    /// Local address to bind.
    pub bind: IpAddr,
    /// Requested `SO_SNDBUF` in bytes (kept for parity; not applied by `std`).
    pub sndbuf: usize,
    /// Maximum wait for the optional initial `DXH1` hello line.
    pub hello_timeout: Duration,
    /// Read timeout while the phone has not sent any hello yet.
    pub hello_late: Duration,
    /// Normal uplink read poll timeout after the late-hello window.
    pub uplink_poll: Duration,
    /// One write attempt slice before the stall budget is charged.
    pub send_wait: Duration,
    /// Cumulative write wait after which a frame is abandoned as stalled.
    pub send_stall: Duration,
    /// Maximum accepted frame payload in bytes.
    pub max_unit: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: crate::HOST_PORT,
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            sndbuf: 256 * 1024,
            hello_timeout: Duration::from_millis(HELLO_TIMEOUT_MS),
            hello_late: Duration::from_millis(HELLO_LATE_MS),
            uplink_poll: Duration::from_millis(UPLINK_POLL_MS),
            send_wait: Duration::from_millis(250),
            send_stall: Duration::from_millis(2000),
            max_unit: MAX_UNIT,
        }
    }
}

/// Information about the connected phone handed to the callbacks.
#[derive(Debug, Clone)]
pub struct ClientInfo {
    /// Peer address of the TCP connection.
    pub addr: SocketAddr,
    /// Panel refresh rate from the hello line (`0` when unknown).
    pub hz: u32,
}

/// Session callbacks invoked by the server threads.
pub struct ServerCallbacks {
    /// Produces the handshake header after the hello read, before the write lock.
    pub header: Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync>,
    /// Called after the handshake header was written successfully.
    pub on_connected: Arc<dyn Fn(ClientInfo) + Send + Sync>,
    /// Called for every accepted `DXK1` keyframe request.
    pub on_keyframe_request: Arc<dyn Fn() + Send + Sync>,
    /// Server log sink (same lines the Python server logged).
    pub log: LogSink,
}

/// Cumulative server statistics (old `server.py` counters).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerStats {
    /// Complete frames written to a phone.
    pub sent: u64,
    /// Frames skipped (invalid size) or dropped when a connection died.
    pub dropped: u64,
    /// Payload bytes written in complete frames.
    pub bytes: u64,
    /// Connections accepted since start.
    pub clients: u64,
    /// Frames whose write took at least 25 ms.
    pub slow: u64,
    /// Cumulative frame write time in milliseconds (old `send_ms` sum).
    pub send_ms: f64,
}

/// Result of one [`StreamServer::put`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutOutcome {
    /// Units written completely during this call.
    pub sent: usize,
    /// Whether the connection was abandoned during this call.
    pub dropped_connection: bool,
}

/// One socket write attempt observed by [`StreamServer::put`] (stage 5 trace).
///
/// A record is emitted for every frame the writer actually attempts to send,
/// whether it completes (`ok == true`) or fails (`ok == false`, with `error`).
/// `t_send_us` is the host monotonic microsecond timestamp taken when the write
/// attempt finished; `send_us` is the write duration in microseconds, so the
/// attempt started at `t_send_us - send_us`. `wire_bytes` counts the 12-byte
/// frame header plus the payload for complete writes and is `0` on failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendRecord {
    /// Monotonic attempt sequence number (starts at 0 for each server).
    pub seq: u64,
    /// Frame timestamp carried in the 12-byte `<IQ>` header.
    pub stamp_us: u64,
    /// Annex-B payload bytes of the access unit.
    pub payload_bytes: usize,
    /// Bytes handed to the socket (header + payload) on a complete write.
    pub wire_bytes: usize,
    /// Host monotonic microseconds when the write attempt finished.
    pub t_send_us: u64,
    /// Write duration in microseconds.
    pub send_us: u64,
    /// Whether the whole frame (header + payload) was written.
    pub ok: bool,
    /// Failure label (`abandoned`, `stalled`, `io: ...`) when `ok == false`.
    pub error: Option<String>,
}

/// Observer invoked after every attempted frame write (never while holding the
/// connection writer lock; handlers should be cheap and non-blocking).
pub type SendObserver = Arc<dyn Fn(&SendRecord) + Send + Sync>;

/// One connected phone and its writer lock.
struct Conn {
    id: u64,
    addr: SocketAddr,
    writer: Mutex<Writer>,
    ctrl: TcpStream,
}

impl Conn {
    fn shutdown(&self) {
        let _ = self.ctrl.shutdown(Shutdown::Both);
    }
}

struct Writer {
    stream: TcpStream,
    handshake_done: bool,
}

struct Inner {
    next_id: u64,
    conn: Option<Arc<Conn>>,
    client_hz: u32,
    client_portrait: Option<bool>,
    client_stats: Option<UplinkStats>,
    client_stats_at_ms: Option<u64>,
    keyframe_requests: u64,
    stats: ServerStats,
}

impl Inner {
    fn new() -> Self {
        Self {
            next_id: 1,
            conn: None,
            client_hz: 0,
            client_portrait: None,
            client_stats: None,
            client_stats_at_ms: None,
            keyframe_requests: 0,
            stats: ServerStats::default(),
        }
    }
}

struct ServerShared {
    config: ServerConfig,
    callbacks: ServerCallbacks,
    clock: Arc<dyn Clock>,
    stop: AtomicBool,
    inner: Mutex<Inner>,
    uplink: Mutex<Vec<JoinHandle<()>>>,
    send_seq: AtomicU64,
    wire_bytes: AtomicU64,
    send_observer: Mutex<Option<SendObserver>>,
}

impl ServerShared {
    fn is_current(&self, conn_id: u64) -> bool {
        lock_inner(&self.inner)
            .conn
            .as_ref()
            .is_some_and(|conn| conn.id == conn_id)
    }

    /// Quietly drops the current connection if it is still `conn_id`.
    fn drop_if_current_quiet(&self, conn_id: u64) -> bool {
        let removed = {
            let mut inner = lock_inner(&self.inner);
            if inner.conn.as_ref().map(|conn| conn.id) == Some(conn_id) {
                inner.conn.take()
            } else {
                None
            }
        };
        match removed {
            Some(conn) => {
                conn.shutdown();
                true
            }
            None => false,
        }
    }

    /// Applies one uplink event; returns `false` once the connection is stale.
    fn apply_event(&self, conn_id: u64, event: UplinkEvent, now_ms: u64) -> bool {
        match event {
            UplinkEvent::Ignored => self.is_current(conn_id),
            UplinkEvent::Stats(stats) => {
                let mut inner = lock_inner(&self.inner);
                if inner.conn.as_ref().map(|conn| conn.id) != Some(conn_id) {
                    return false;
                }
                inner.client_stats = Some(stats);
                inner.client_stats_at_ms = Some(now_ms);
                true
            }
            UplinkEvent::Log(text) => {
                if !self.is_current(conn_id) {
                    return false;
                }
                (self.callbacks.log)(&phone_log_line(&text));
                true
            }
            UplinkEvent::Portrait(upright) => {
                let line = {
                    let mut inner = lock_inner(&self.inner);
                    if inner.conn.as_ref().map(|conn| conn.id) != Some(conn_id) {
                        return false;
                    }
                    if inner.client_portrait == Some(upright) {
                        None
                    } else {
                        inner.client_portrait = Some(upright);
                        Some(portrait_log_line(upright))
                    }
                };
                if let Some(line) = line {
                    (self.callbacks.log)(&line);
                }
                true
            }
            UplinkEvent::KeyframeRequest => {
                let still_current = {
                    let mut inner = lock_inner(&self.inner);
                    if inner.conn.as_ref().map(|conn| conn.id) != Some(conn_id) {
                        false
                    } else {
                        inner.keyframe_requests = inner.keyframe_requests.saturating_add(1);
                        true
                    }
                };
                if !still_current {
                    return false;
                }
                let callback = &self.callbacks.on_keyframe_request;
                let _ = catch_unwind(AssertUnwindSafe(|| callback()));
                true
            }
            UplinkEvent::PanelHzLate(hz) => {
                let line = {
                    let mut inner = lock_inner(&self.inner);
                    if inner.conn.as_ref().map(|conn| conn.id) != Some(conn_id) {
                        return false;
                    }
                    if inner.client_hz == 0 {
                        inner.client_hz = hz;
                        Some(hello_late_log_line(hz))
                    } else {
                        None
                    }
                };
                if let Some(line) = line {
                    (self.callbacks.log)(&line);
                }
                true
            }
        }
    }
}

/// Single-writer TCP stream server for the phone video connection.
pub struct StreamServer {
    shared: Arc<ServerShared>,
    local_addr: SocketAddr,
    accept: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for StreamServer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StreamServer")
            .field("local_addr", &self.local_addr)
            .field("connected", &self.connected())
            .finish_non_exhaustive()
    }
}

impl StreamServer {
    /// Binds the listener and starts the accept thread.
    ///
    /// Logs neither `监听 127.0.0.1:...` nor the accept-thread exit line: stage 3
    /// assigns the listen log to the session layer, and the Python accept-thread
    /// exit line is not part of the stage 3 log contract.
    pub fn start(
        config: ServerConfig,
        callbacks: ServerCallbacks,
        clock: Arc<dyn Clock>,
    ) -> DxResult<Self> {
        let bind_addr = SocketAddr::new(config.bind, config.port);
        let listener = TcpListener::bind(bind_addr)
            .map_err(|error| DxError::io(format!("绑定视频端口 {bind_addr} 失败"), error))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| DxError::io("读取监听地址失败", error))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| DxError::io("设置监听端口非阻塞失败", error))?;
        let shared = Arc::new(ServerShared {
            config,
            callbacks,
            clock,
            stop: AtomicBool::new(false),
            inner: Mutex::new(Inner::new()),
            uplink: Mutex::new(Vec::new()),
            send_seq: AtomicU64::new(0),
            wire_bytes: AtomicU64::new(0),
            send_observer: Mutex::new(None),
        });
        let accept_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("dx-accept".to_string())
            .spawn(move || accept_loop(accept_shared, listener))
            .map_err(|error| DxError::io("启动监听线程失败", error))?;
        Ok(Self {
            shared,
            local_addr,
            accept: Mutex::new(Some(handle)),
        })
    }

    /// Local TCP port the server is listening on.
    pub fn port(&self) -> u16 {
        self.local_addr.port()
    }

    /// Full local socket address the server is listening on.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Whether a phone connection is currently registered.
    pub fn connected(&self) -> bool {
        lock_inner(&self.shared.inner).conn.is_some()
    }

    /// Peer address of the current connection, if any.
    pub fn client_addr(&self) -> Option<SocketAddr> {
        lock_inner(&self.shared.inner)
            .conn
            .as_ref()
            .map(|conn| conn.addr)
    }

    /// Panel refresh rate learned from `DXH1` (`0` when unknown).
    pub fn client_hz(&self) -> u32 {
        lock_inner(&self.shared.inner).client_hz
    }

    /// Last reported screen orientation (`true` = portrait/upright).
    pub fn client_portrait(&self) -> Option<bool> {
        lock_inner(&self.shared.inner).client_portrait
    }

    /// Most recent valid `DXU1` statistics.
    pub fn client_stats(&self) -> Option<UplinkStats> {
        lock_inner(&self.shared.inner).client_stats
    }

    /// Monotonic milliseconds of the most recent valid `DXU1`.
    pub fn client_stats_at_ms(&self) -> Option<u64> {
        lock_inner(&self.shared.inner).client_stats_at_ms
    }

    /// Cumulative accepted `DXK1` requests (not reset on reconnect).
    pub fn keyframe_requests(&self) -> u64 {
        lock_inner(&self.shared.inner).keyframe_requests
    }

    /// Snapshot of the cumulative server statistics.
    pub fn stats(&self) -> ServerStats {
        lock_inner(&self.shared.inner).stats.clone()
    }

    /// Cumulative wire bytes (12-byte frame header + payload) of complete frames.
    pub fn wire_bytes(&self) -> u64 {
        self.shared.wire_bytes.load(Ordering::SeqCst)
    }

    /// Installs (or clears) the per-frame send observer used by stage 5 traces.
    ///
    /// The observer runs on the writer thread after each attempted frame write,
    /// outside the connection writer lock. Passing `None` disables it.
    pub fn set_send_observer(&self, observer: Option<SendObserver>) {
        *lock_inner(&self.shared.send_observer) = observer;
    }

    /// Writes access units as `<IQ>`-prefixed frames to the current phone.
    ///
    /// Empty input or no current connection is a silent no-op. Payloads outside
    /// `1..=max_unit` are skipped and counted as dropped. A connection that
    /// stalls for `send_stall` or fails mid-write is quietly dropped and the
    /// returned outcome reports `dropped_connection = true`.
    pub fn put(&self, units: &[AccessUnit]) -> PutOutcome {
        let mut outcome = PutOutcome {
            sent: 0,
            dropped_connection: false,
        };
        if units.is_empty() {
            return outcome;
        }
        let conn = lock_inner(&self.shared.inner).conn.clone();
        let Some(conn) = conn else {
            return outcome;
        };
        let mut writer = lock_inner(&conn.writer);
        if !writer.handshake_done {
            return outcome;
        }
        if self.shared.stop.load(Ordering::SeqCst) || !self.shared.is_current(conn.id) {
            return outcome;
        }
        let max_unit = self.shared.config.max_unit.min(u32::MAX as usize);
        let observer = lock_inner(&self.shared.send_observer).clone();
        for (index, unit) in units.iter().enumerate() {
            let len = unit.data.len();
            if len == 0 || len > max_unit {
                let mut inner = lock_inner(&self.shared.inner);
                inner.stats.dropped = inner.stats.dropped.saturating_add(1);
                continue;
            }
            let header = encode_frame_header(len as u32, unit.stamp_us);
            let started = Instant::now();
            let result = write_parts(
                &self.shared,
                conn.id,
                &mut writer.stream,
                &[&header, &unit.data],
            );
            let elapsed = started.elapsed();
            let elapsed_ms = elapsed.as_secs_f64() * 1000.0;
            let send_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
            let t_send_us = self.shared.clock.now_monotonic_us();
            let seq = self.shared.send_seq.fetch_add(1, Ordering::SeqCst);
            let failure_label = match &result {
                Ok(()) => None,
                Err(WriteFail::Abandoned) => Some("abandoned".to_string()),
                Err(WriteFail::Stalled) => Some("stalled".to_string()),
                Err(WriteFail::Io(error)) => Some(format!("io: {error}")),
            };
            let wire_bytes = if result.is_ok() {
                FRAME_HEADER_SIZE + len
            } else {
                0
            };
            if let Some(observer) = &observer {
                let record = SendRecord {
                    seq,
                    stamp_us: unit.stamp_us,
                    payload_bytes: len,
                    wire_bytes,
                    t_send_us,
                    send_us,
                    ok: result.is_ok(),
                    error: failure_label,
                };
                let _ = catch_unwind(AssertUnwindSafe(|| observer(&record)));
            }
            match result {
                Ok(()) => {
                    outcome.sent += 1;
                    self.shared
                        .wire_bytes
                        .fetch_add(wire_bytes as u64, Ordering::SeqCst);
                    let mut inner = lock_inner(&self.shared.inner);
                    inner.stats.sent = inner.stats.sent.saturating_add(1);
                    inner.stats.bytes = inner.stats.bytes.saturating_add(len as u64);
                    inner.stats.send_ms += elapsed_ms;
                    if elapsed_ms >= SLOW_FRAME_MS {
                        inner.stats.slow = inner.stats.slow.saturating_add(1);
                    }
                }
                Err(WriteFail::Abandoned) => {
                    let remaining = (units.len() - index) as u64;
                    let mut inner = lock_inner(&self.shared.inner);
                    inner.stats.dropped = inner.stats.dropped.saturating_add(remaining);
                    outcome.dropped_connection = true;
                    break;
                }
                Err(failure) => {
                    let remaining = (units.len() - index) as u64;
                    {
                        let mut inner = lock_inner(&self.shared.inner);
                        inner.stats.dropped = inner.stats.dropped.saturating_add(remaining);
                    }
                    outcome.dropped_connection = true;
                    drop(writer);
                    match failure {
                        WriteFail::Stalled => {
                            if self.shared.is_current(conn.id) {
                                let secs = self.shared.config.send_stall.as_secs_f64();
                                (self.shared.callbacks.log)(&format!(
                                    "手机停止接收数据（{secs:.1} 秒写不进去），断开等它重连"
                                ));
                                self.shared.drop_if_current_quiet(conn.id);
                            }
                        }
                        WriteFail::Io(_) => {
                            self.shared.drop_if_current_quiet(conn.id);
                        }
                        WriteFail::Abandoned => {}
                    }
                    break;
                }
            }
        }
        outcome
    }

    /// Disconnects the current phone with the user-visible `断开手机连接` log.
    pub fn drop_client(&self) {
        let removed = lock_inner(&self.shared.inner).conn.take();
        if let Some(conn) = removed {
            (self.shared.callbacks.log)("断开手机连接");
            conn.shutdown();
        }
    }

    /// Stops accepting, drops the current connection and joins the threads.
    ///
    /// Idempotent and safe to call concurrently; joins are bounded by
    /// [`STOP_JOIN_BUDGET`]. [`Drop`] calls this as well.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let removed = lock_inner(&self.shared.inner).conn.take();
        if let Some(conn) = removed {
            conn.shutdown();
        }
        let deadline = Instant::now() + STOP_JOIN_BUDGET;
        {
            let mut accept = lock_inner(&self.accept);
            if let Some(handle) = accept.take() {
                join_until(handle, deadline);
            }
        }
        let handles: Vec<JoinHandle<()>> = {
            let mut uplink = lock_inner(&self.shared.uplink);
            uplink.drain(..).collect()
        };
        for handle in handles {
            join_until(handle, deadline);
        }
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.stop();
    }
}

enum WriteFail {
    Stalled,
    Io(io::Error),
    Abandoned,
}

fn lock_inner<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn effective_send_wait(config: &ServerConfig) -> Duration {
    if config.send_wait.is_zero() {
        Duration::from_millis(1)
    } else {
        config.send_wait
    }
}

fn join_until(handle: JoinHandle<()>, deadline: Instant) -> bool {
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let _ = handle.join();
    true
}

fn accept_loop(shared: Arc<ServerShared>, listener: TcpListener) {
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        match listener.accept() {
            Ok((stream, addr)) => {
                if shared.stop.load(Ordering::SeqCst) {
                    let _ = stream.shutdown(Shutdown::Both);
                    break;
                }
                handle_connection(&shared, stream, addr);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_IDLE_SLEEP);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(ACCEPT_IDLE_SLEEP);
            }
        }
    }
    // `listener` is dropped here, releasing the port.
}

fn push_uplink_handle(shared: &ServerShared, handle: JoinHandle<()>) {
    let mut handles = lock_inner(&shared.uplink);
    let mut index = 0;
    while index < handles.len() {
        if handles[index].is_finished() {
            let finished = handles.remove(index);
            let _ = finished.join();
        } else {
            index += 1;
        }
    }
    handles.push(handle);
}

/// Reads the optional initial `DXH1` hello line, mirroring old `_read_hello`.
///
/// Returns `(hz, leftover)`. On timeout or a socket error the buffer is returned
/// unparsed with `hz == 0` (old code returned `(0, buf)` without parsing a
/// partial line); parsing only happens after an LF, 32 bytes, or EOF.
fn read_hello(stream: &mut TcpStream, config: &ServerConfig, stop: &AtomicBool) -> (u32, Vec<u8>) {
    let mut buf: Vec<u8> = Vec::with_capacity(HELLO_MAX);
    let timeout = config.hello_timeout.max(Duration::from_millis(1));
    let mut idle = Duration::ZERO;
    loop {
        if stop.load(Ordering::SeqCst) {
            return (0, buf);
        }
        if buf.len() >= HELLO_MAX || buf.contains(&b'\n') {
            break;
        }
        let remaining = timeout.saturating_sub(idle);
        if remaining.is_zero() {
            return (0, buf);
        }
        let mut chunk = [0u8; HELLO_MAX];
        let want = HELLO_MAX - buf.len();
        match stream.read(&mut chunk[..want]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                idle = Duration::ZERO;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let slice = remaining
                    .min(HELLO_SLEEP_SLICE)
                    .max(Duration::from_millis(1));
                let before = Instant::now();
                thread::sleep(slice);
                idle = idle.saturating_add(before.elapsed());
                if idle >= timeout {
                    return (0, buf);
                }
            }
            Err(_) => return (0, buf),
        }
    }
    let hz = match parse_hello_bytes(&buf) {
        HelloParse::Hz(hz) => hz,
        HelloParse::Invalid | HelloParse::Overflow => 0,
    };
    (hz, buf)
}

/// Writes all `parts` on a non-blocking socket with `send_wait` slices and a
/// cumulative `send_stall` budget.
///
/// Every `WouldBlock` sleeps at most `send_wait` (capped to a short slice so
/// `stop` and connection replacement are noticed quickly) and charges the
/// measured elapsed time to the stall budget. Partial writes advance the offset
/// by the exact byte count reported by the OS, so no byte is ever written twice.
fn write_parts(
    shared: &ServerShared,
    conn_id: u64,
    stream: &mut TcpStream,
    parts: &[&[u8]],
) -> Result<(), WriteFail> {
    let wait = effective_send_wait(&shared.config);
    let stall = shared.config.send_stall;
    let mut waited = Duration::ZERO;
    for part in parts {
        let mut offset = 0usize;
        while offset < part.len() {
            if shared.stop.load(Ordering::SeqCst) || !shared.is_current(conn_id) {
                return Err(WriteFail::Abandoned);
            }
            match stream.write(&part[offset..]) {
                Ok(0) => {
                    return Err(WriteFail::Io(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "write returned 0 bytes",
                    )));
                }
                Ok(n) => offset += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if shared.stop.load(Ordering::SeqCst) || !shared.is_current(conn_id) {
                        return Err(WriteFail::Abandoned);
                    }
                    if stall.is_zero() {
                        return Err(WriteFail::Stalled);
                    }
                    let slice = wait.min(WRITE_SLEEP_SLICE).max(Duration::from_millis(1));
                    let before = Instant::now();
                    thread::sleep(slice);
                    waited = waited.saturating_add(before.elapsed());
                    if waited >= stall {
                        return Err(WriteFail::Stalled);
                    }
                }
                Err(error) => {
                    if shared.stop.load(Ordering::SeqCst) || !shared.is_current(conn_id) {
                        return Err(WriteFail::Abandoned);
                    }
                    return Err(WriteFail::Io(error));
                }
            }
        }
    }
    Ok(())
}

fn handle_connection(shared: &Arc<ServerShared>, mut stream: TcpStream, addr: SocketAddr) {
    if shared.stop.load(Ordering::SeqCst) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    // All waits on this connection are explicit logical deadlines on a
    // non-blocking socket (see the module docs): no shared SO_RCVTIMEO /
    // SO_SNDTIMEO is installed, so reads and writes never interfere.
    if let Err(error) = stream.set_nonblocking(true) {
        (shared.callbacks.log)(&format!("握手失败: {error}"));
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let _ = stream.set_nodelay(true);

    // Replace any previous connection and reset per-connection phone state.
    let old = {
        let mut inner = lock_inner(&shared.inner);
        let old = inner.conn.take();
        inner.client_portrait = None;
        inner.client_hz = 0;
        inner.client_stats = None;
        inner.client_stats_at_ms = None;
        old
    };
    if let Some(old) = old {
        old.shutdown();
        (shared.callbacks.log)("上一路连接已断开，接受新连接");
    }

    let (hz, hello_left) = read_hello(&mut stream, &shared.config, &shared.stop);
    if shared.stop.load(Ordering::SeqCst) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    if hz > 0 {
        (shared.callbacks.log)(&hello_log_line(hz));
    }

    let writer_stream = match stream.try_clone() {
        Ok(clone) => clone,
        Err(error) => {
            (shared.callbacks.log)(&format!("握手失败: {error}"));
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    };
    let ctrl_stream = match stream.try_clone() {
        Ok(clone) => clone,
        Err(error) => {
            (shared.callbacks.log)(&format!("握手失败: {error}"));
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    };
    let conn = {
        let mut inner = lock_inner(&shared.inner);
        let id = inner.next_id;
        inner.next_id = inner.next_id.saturating_add(1);
        let conn = Arc::new(Conn {
            id,
            addr,
            writer: Mutex::new(Writer {
                stream: writer_stream,
                handshake_done: false,
            }),
            ctrl: ctrl_stream,
        });
        inner.conn = Some(Arc::clone(&conn));
        inner.client_hz = hz;
        inner.stats.clients = inner.stats.clients.saturating_add(1);
        conn
    };
    if shared.stop.load(Ordering::SeqCst) {
        shared.drop_if_current_quiet(conn.id);
        return;
    }
    {
        let ip = addr.ip();
        let port = addr.port();
        (shared.callbacks.log)(&format!("手机已连接: {ip}:{port}"));
    }

    let uplink_shared = Arc::clone(shared);
    let uplink_conn_id = conn.id;
    let reader = UplinkReader::with_leftover(hz, &hello_left);
    let uplink_result = thread::Builder::new()
        .name(format!("dx-uplink-{}", conn.id))
        .spawn(move || uplink_loop(uplink_shared, uplink_conn_id, stream, reader));
    match uplink_result {
        Ok(handle) => push_uplink_handle(shared, handle),
        Err(error) => {
            (shared.callbacks.log)(&format!("握手失败: {error}"));
            shared.drop_if_current_quiet(conn.id);
            return;
        }
    }

    let info = ClientInfo { addr, hz };
    let header_result = catch_unwind(AssertUnwindSafe(|| (shared.callbacks.header)(&info)));
    let header = match header_result {
        Ok(header) => header,
        Err(_) => {
            shared.drop_if_current_quiet(conn.id);
            (shared.callbacks.log)("握手失败: header callback panicked");
            return;
        }
    };
    let bytes = header.encode();
    let write_result = {
        let mut writer = lock_inner(&conn.writer);
        let result = write_parts(shared, conn.id, &mut writer.stream, &[&bytes]);
        if result.is_ok() {
            writer.handshake_done = true;
        }
        result
    };
    match write_result {
        Ok(()) => {
            let width = header.width;
            let height = header.height;
            let fps = header.fps;
            let line = if header.note.is_empty() {
                format!("已发送握手 {width}x{height}@{fps}")
            } else {
                let note = &header.note;
                format!("已发送握手 {width}x{height}@{fps}  {note}")
            };
            (shared.callbacks.log)(&line);
            let on_connected = &shared.callbacks.on_connected;
            let _ = catch_unwind(AssertUnwindSafe(|| on_connected(info)));
        }
        Err(WriteFail::Abandoned) => {
            shared.drop_if_current_quiet(conn.id);
        }
        Err(failure) => {
            let detail = match failure {
                WriteFail::Stalled => {
                    let secs = shared.config.send_stall.as_secs_f64();
                    format!("写入超时（{secs:.1} 秒）")
                }
                WriteFail::Io(error) => error.to_string(),
                WriteFail::Abandoned => String::new(),
            };
            shared.drop_if_current_quiet(conn.id);
            (shared.callbacks.log)(&format!("握手失败: {detail}"));
        }
    }
}

fn uplink_loop(
    shared: Arc<ServerShared>,
    conn_id: u64,
    mut stream: TcpStream,
    mut reader: UplinkReader,
) {
    let mut idle_since = Instant::now();
    let mut buf = [0u8; 1024];
    loop {
        if shared.stop.load(Ordering::SeqCst) || !shared.is_current(conn_id) {
            break;
        }
        let target = if reader.need_hello() {
            shared.config.hello_late
        } else {
            shared.config.uplink_poll
        };
        let target = if target.is_zero() {
            Duration::from_millis(1)
        } else {
            target
        };
        let elapsed = idle_since.elapsed();
        if elapsed >= target {
            reader.on_timeout();
            idle_since = Instant::now();
            continue;
        }
        let remaining = target - elapsed;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                idle_since = Instant::now();
                let now_ms = shared.clock.now_monotonic_ms();
                let events = reader.feed(&buf[..n], now_ms);
                let mut keep_going = true;
                for event in events {
                    if !shared.apply_event(conn_id, event, now_ms) {
                        keep_going = false;
                        break;
                    }
                }
                if !keep_going {
                    break;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let slice = remaining
                    .min(UPLINK_SLEEP_SLICE)
                    .max(Duration::from_millis(1));
                thread::sleep(slice);
            }
            Err(_) => break,
        }
    }
    shared.drop_if_current_quiet(conn_id);
    let _ = stream.shutdown(Shutdown::Both);
}
