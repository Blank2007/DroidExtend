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
//! Wireless authentication (v2, see `dx_protocol::secure`): when
//! [`ServerConfig::auth_token`] is `Some`, the phone opens with
//! `DXH2 <hz>\n` + `DXA2 <client nonce>\n`, the server answers with
//! `DXC2 <server nonce>\n`, checks `DXP2 <HMAC proof>\n` in constant time and
//! from then on encrypts both directions with ChaCha20. Legacy `DXH1` +
//! `DXA1` clients are rejected with a hint to update the phone app. Failures
//! are logged without the token or the line contents, and a source IP that
//! fails 5 times within 5 seconds is refused for 10 seconds. With
//! `auth_token = None` the USB handshake is byte-for-byte unchanged.
//!
//! Platform note: stable `std` on Windows exposes neither `SO_SNDBUF` nor
//! `SO_REUSEADDR`, and this workspace forbids `unsafe` and new dependencies.
//! [`ServerConfig::sndbuf`] is kept for parity and future use, but the socket
//! option is not applied; `TcpListener::bind` is used as-is (ports opened with
//! `port == 0` are always free).

use std::collections::HashMap;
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
use dx_protocol::secure::{
    parse_client_nonce_line, parse_proof_line, server_nonce_line, session_cipher,
    verify_client_proof, SessionCipher, HANDSHAKE_LINE_MAX, NONCE_LEN,
};
use dx_protocol::uplink::{
    hello_late_log_line, hello_log_line, parse_hello_bytes, parse_hello_v2_bytes, phone_log_line,
    portrait_log_line, HelloParse, UplinkEvent, UplinkReader, UplinkStats,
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
/// Total time allowed for the whole wireless v2 handshake (both nonce lines
/// and the proof round trip).
const AUTH_TIMEOUT: Duration = Duration::from_millis(1500);
/// Sliding window for counting video authentication failures per source IP.
const AUTH_FAILURE_WINDOW_MS: u64 = 5_000;
/// Authentication failures within the window that block a source IP.
const AUTH_FAILURE_LIMIT: u32 = 5;
/// How long a source IP stays refused after hitting the failure limit.
const AUTH_BLOCK_MS: u64 = 10_000;

/// Configuration of a [`StreamServer`].
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// TCP port to listen on; `0` picks an ephemeral port.
    pub port: u16,
    /// Local address to bind.
    pub bind: IpAddr,
    /// Optional 32-byte shared token for wireless sessions.
    ///
    /// `None` keeps the USB handshake (no nonce exchange, plaintext stream).
    /// `Some(token)` runs the v2 handshake (`DXH2` + `DXA2`, server `DXC2`,
    /// client `DXP2` proof) and encrypts both directions afterwards.
    pub auth_token: Option<Vec<u8>>,
    /// A connection the wireless wait worker already accepted and checked
    /// with `peek` (the hello bytes are still unread in the socket).
    ///
    /// When present, [`StreamServer::start`] serves this connection first
    /// instead of waiting for the phone to reconnect.
    pub preaccepted: Option<Arc<TcpStream>>,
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
            auth_token: None,
            preaccepted: None,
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
    /// v2 无线会话的发送方向加密器；USB 会话和 v2 握手前的头保持 None。
    cipher: Option<SessionCipher>,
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
    auth_limiter: Mutex<AuthRateLimiter>,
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
        mut config: ServerConfig,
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
        // A connection accepted by the wireless wait worker keeps its hello
        // lines unread (it only peeked at them). Hand that socket to the
        // accept loop as the first client so the phone does not have to drop
        // and reconnect while the session is being built.
        let preaccepted = config.preaccepted.take().and_then(|stream| {
            let addr = stream.peer_addr().ok()?;
            let stream = stream.try_clone().ok()?;
            Some((stream, addr))
        });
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
            auth_limiter: Mutex::new(AuthRateLimiter::default()),
        });
        let accept_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("dx-accept".to_string())
            .spawn(move || accept_loop(accept_shared, listener, preaccepted))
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
            let result = {
                let writer_ref = &mut *writer;
                write_parts(
                    &self.shared,
                    conn.id,
                    &mut writer_ref.stream,
                    &[&header, &unit.data],
                    writer_ref.cipher.as_mut(),
                )
            };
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

fn accept_loop(
    shared: Arc<ServerShared>,
    listener: TcpListener,
    preaccepted: Option<(TcpStream, SocketAddr)>,
) {
    if let Some((stream, addr)) = preaccepted {
        handle_connection(&shared, stream, addr);
    }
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

/// Reads the initial hello line (`DXH1` for USB, `DXH2` for wireless v2).
///
/// Returns the raw buffer (the first line plus any bytes the phone already
/// pipelined behind it). On timeout or a socket error the buffer is returned
/// unparsed; the caller's parser then yields `hz == 0` (unchanged legacy
/// behaviour). Parsing only happens after an LF, after [`HELLO_MAX`] bytes or
/// on EOF.
fn read_hello(stream: &mut TcpStream, config: &ServerConfig, stop: &AtomicBool) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::with_capacity(HELLO_MAX);
    let timeout = config.hello_timeout.max(Duration::from_millis(1));
    let mut idle = Duration::ZERO;
    loop {
        if stop.load(Ordering::SeqCst) {
            return buf;
        }
        if buf.len() >= HELLO_MAX || buf.contains(&b'\n') {
            break;
        }
        let remaining = timeout.saturating_sub(idle);
        if remaining.is_zero() {
            return buf;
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
                    return buf;
                }
            }
            Err(_) => return buf,
        }
    }
    buf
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
    mut cipher: Option<&mut SessionCipher>,
) -> Result<(), WriteFail> {
    let wait = effective_send_wait(&shared.config);
    let stall = shared.config.send_stall;
    let mut waited = Duration::ZERO;
    for part in parts {
        // 加密方向：整段先加密，再按已确认写出的字节推进偏移。ChaCha20 的
        // 密钥流只在这段真正被写出时才前进；写失败时连接即将被丢弃，
        // 不存在需要回退流位置的情况。
        let mut encrypted = Vec::new();
        let bytes: &[u8] = match cipher.as_deref_mut() {
            Some(cipher) => {
                encrypted.extend_from_slice(part);
                cipher.apply_outgoing(&mut encrypted);
                &encrypted
            }
            None => part,
        };
        let mut offset = 0usize;
        while offset < bytes.len() {
            if shared.stop.load(Ordering::SeqCst) || !shared.is_current(conn_id) {
                return Err(WriteFail::Abandoned);
            }
            match stream.write(&bytes[offset..]) {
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

/// Per-source-IP failure budget for the `DXA1` video authentication.
///
/// Pure state machine driven by caller-supplied monotonic milliseconds, so the
/// window and block expiry can be tested without sleeping.
#[derive(Debug)]
pub(crate) struct AuthRateLimiter {
    window_ms: u64,
    max_failures: u32,
    block_ms: u64,
    entries: HashMap<IpAddr, AuthFailEntry>,
}

#[derive(Debug, Clone, Copy)]
struct AuthFailEntry {
    window_start_ms: u64,
    failures: u32,
    blocked_until_ms: Option<u64>,
}

/// Result of recording one failed video authentication attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AuthFailureRecord {
    /// Failures recorded for this source in the current window.
    pub failures: u32,
    /// Failure limit that triggers a block.
    pub limit: u32,
    /// Block end (monotonic ms) when this failure triggered a block.
    pub blocked_until_ms: Option<u64>,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self {
            window_ms: AUTH_FAILURE_WINDOW_MS,
            max_failures: AUTH_FAILURE_LIMIT,
            block_ms: AUTH_BLOCK_MS,
            entries: HashMap::new(),
        }
    }
}

impl AuthRateLimiter {
    /// Drops entries whose window or block has elapsed.
    fn prune(&mut self, now_ms: u64) {
        let window_ms = self.window_ms;
        self.entries
            .retain(|_, entry| match entry.blocked_until_ms {
                Some(until) => until > now_ms,
                None => now_ms.saturating_sub(entry.window_start_ms) < window_ms,
            });
    }

    /// Remaining block time in milliseconds for `ip`, or `None` when it may try.
    fn blocked_ms(&mut self, ip: IpAddr, now_ms: u64) -> Option<u64> {
        self.prune(now_ms);
        self.entries
            .get(&ip)
            .and_then(|entry| entry.blocked_until_ms)
            .map(|until| until.saturating_sub(now_ms))
    }

    /// Records one failed attempt from `ip`.
    fn record_failure(&mut self, ip: IpAddr, now_ms: u64) -> AuthFailureRecord {
        self.prune(now_ms);
        let window_ms = self.window_ms;
        let max_failures = self.max_failures;
        let block_ms = self.block_ms;
        let entry = self.entries.entry(ip).or_insert(AuthFailEntry {
            window_start_ms: now_ms,
            failures: 0,
            blocked_until_ms: None,
        });
        if now_ms.saturating_sub(entry.window_start_ms) >= window_ms {
            entry.window_start_ms = now_ms;
            entry.failures = 0;
        }
        entry.failures = entry.failures.saturating_add(1);
        let mut blocked_until_ms = None;
        if entry.failures >= max_failures && entry.blocked_until_ms.is_none() {
            let until = now_ms.saturating_add(block_ms);
            entry.blocked_until_ms = Some(until);
            blocked_until_ms = Some(until);
        }
        AuthFailureRecord {
            failures: entry.failures,
            limit: max_failures,
            blocked_until_ms,
        }
    }
}

/// Reason a wireless video connection was rejected by the v2 handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthReject {
    /// `auth_token` is configured but the opening `DXH2` line was not LF-terminated.
    MissingHello,
    /// The peer closed the connection in the middle of the handshake.
    Closed,
    /// The handshake did not finish within [`AUTH_TIMEOUT`].
    Timeout,
    /// One handshake line (including its LF) exceeded [`HANDSHAKE_LINE_MAX`] bytes.
    TooLong,
    /// A line was not the expected `DXH2` / `DXA2` / `DXP2` form with lowercase hex.
    Malformed,
    /// The `DXP2` proof did not match the token and both nonces.
    Mismatch,
    /// The peer still speaks the retired `DXH1` + `DXA1` wireless protocol.
    LegacyClient,
    /// The system random source failed while generating the server nonce.
    Random,
}

impl AuthReject {
    /// Log line for this rejection. Never contains the token or line contents.
    fn log_line(self, ip: IpAddr) -> String {
        match self {
            Self::MissingHello => {
                format!("视频鉴权失败: {ip} 未发送按行结束的 DXH2 首行，已关闭连接")
            }
            Self::Closed => {
                format!("视频鉴权失败: {ip} 在握手完成前关闭了连接")
            }
            Self::Timeout => {
                format!("视频鉴权失败: {ip} 未在 1.5 秒内完成加密握手，已关闭连接")
            }
            Self::TooLong => {
                format!("视频鉴权失败: {ip} 的握手行超过 {HANDSHAKE_LINE_MAX} 字节，已关闭连接")
            }
            Self::Malformed => {
                format!("视频鉴权失败: {ip} 的握手行格式无效，已关闭连接")
            }
            Self::Mismatch => {
                format!("视频鉴权失败: {ip} 的配对证明不匹配，已关闭连接")
            }
            Self::LegacyClient => {
                format!("视频鉴权失败: {ip} 仍在使用旧版无线协议（DXH1），请把手机端 App 更新到最新版本")
            }
            Self::Random => {
                format!("视频鉴权失败: {ip} 无法生成安全随机数，已关闭连接")
            }
        }
    }
}

/// Successful v2 wireless handshake: the negotiated rate and both ciphers.
struct SecureHandshake {
    hz: u32,
    cipher_out: SessionCipher,
    cipher_in: SessionCipher,
    /// Bytes the phone pipelined after the `DXP2` line. They are already
    /// encrypted and get decrypted with `cipher_in` before the uplink reader
    /// sees them.
    leftover: Vec<u8>,
}

/// Reads one LF-terminated handshake line no longer than
/// [`HANDSHAKE_LINE_MAX`] bytes (including LF), starting with the bytes that
/// were already received in `first`. Returns the line text (without LF; a
/// trailing CR is kept for the line parsers to tolerate) and the bytes
/// following the LF.
fn read_secure_line(
    stream: &mut TcpStream,
    first: &[u8],
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<(String, Vec<u8>), AuthReject> {
    let mut line: Vec<u8> = Vec::with_capacity(HANDSHAKE_LINE_MAX);
    let mut rest: Vec<u8> = Vec::new();
    if let Some(position) = first.iter().position(|&byte| byte == b'\n') {
        if position >= HANDSHAKE_LINE_MAX {
            return Err(AuthReject::TooLong);
        }
        line.extend_from_slice(&first[..position]);
        rest.extend_from_slice(&first[position + 1..]);
        return Ok((String::from_utf8_lossy(&line).into_owned(), rest));
    }
    if first.len() >= HANDSHAKE_LINE_MAX {
        return Err(AuthReject::TooLong);
    }
    line.extend_from_slice(first);
    loop {
        if stop.load(Ordering::SeqCst) {
            return Err(AuthReject::Closed);
        }
        if Instant::now() >= deadline {
            return Err(AuthReject::Timeout);
        }
        let room = HANDSHAKE_LINE_MAX - line.len();
        let mut chunk = [0u8; HANDSHAKE_LINE_MAX];
        match stream.read(&mut chunk[..room]) {
            Ok(0) => return Err(AuthReject::Closed),
            Ok(count) => {
                let data = &chunk[..count];
                if let Some(position) = data.iter().position(|&byte| byte == b'\n') {
                    if line.len() + position >= HANDSHAKE_LINE_MAX {
                        return Err(AuthReject::TooLong);
                    }
                    line.extend_from_slice(&data[..position]);
                    rest.extend_from_slice(&data[position + 1..]);
                    break;
                }
                line.extend_from_slice(data);
                if line.len() >= HANDSHAKE_LINE_MAX {
                    return Err(AuthReject::TooLong);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(AuthReject::Timeout);
                }
                let slice = left.min(HELLO_SLEEP_SLICE).max(Duration::from_millis(1));
                thread::sleep(slice);
            }
            Err(_) => return Err(AuthReject::Closed),
        }
    }
    Ok((String::from_utf8_lossy(&line).into_owned(), rest))
}

/// Writes the plaintext `DXC2` challenge on the non-blocking socket with the
/// same explicit deadline as the reads.
fn write_secure_line(
    stream: &mut TcpStream,
    bytes: &[u8],
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<(), AuthReject> {
    let mut offset = 0usize;
    while offset < bytes.len() {
        if stop.load(Ordering::SeqCst) {
            return Err(AuthReject::Closed);
        }
        if Instant::now() >= deadline {
            return Err(AuthReject::Timeout);
        }
        match stream.write(&bytes[offset..]) {
            Ok(0) => return Err(AuthReject::Closed),
            Ok(count) => offset += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(AuthReject::Timeout);
                }
                let slice = left.min(HELLO_SLEEP_SLICE).max(Duration::from_millis(1));
                thread::sleep(slice);
            }
            Err(_) => return Err(AuthReject::Closed),
        }
    }
    Ok(())
}

/// Runs the v2 wireless handshake (`DXH2`/`DXA2` → `DXC2` → `DXP2`) on
/// `stream`. `hello_buf` is the raw buffer returned by [`read_hello`], whose
/// bytes after the first LF may already hold the client nonce line (or even
/// the proof). Nothing is spoken before the client nonce is well-formed.
///
/// On success the proof has been checked against `token`; the returned
/// ciphers continue from the very next byte in each direction.
fn secure_handshake(
    stream: &mut TcpStream,
    hello_buf: &[u8],
    token: &[u8],
    stop: &AtomicBool,
) -> Result<SecureHandshake, AuthReject> {
    let Some(first_lf) = hello_buf.iter().position(|&byte| byte == b'\n') else {
        return Err(AuthReject::MissingHello);
    };
    let first = String::from_utf8_lossy(&hello_buf[..first_lf]);
    let hz = match parse_hello_v2_bytes(first.as_bytes()) {
        HelloParse::Hz(hz) => hz,
        _ => {
            return Err(if first.starts_with("DXH1") {
                AuthReject::LegacyClient
            } else {
                AuthReject::Malformed
            })
        }
    };
    let deadline = Instant::now() + AUTH_TIMEOUT;

    let (client_line, rest) = read_secure_line(stream, &hello_buf[first_lf + 1..], deadline, stop)?;
    let client_nonce = parse_client_nonce_line(&client_line).ok_or(AuthReject::Malformed)?;

    let mut server_nonce = [0u8; NONCE_LEN];
    if !dx_core::random::fill_bytes(&mut server_nonce) {
        return Err(AuthReject::Random);
    }
    let challenge = server_nonce_line(&server_nonce);
    write_secure_line(stream, challenge.as_bytes(), deadline, stop)?;

    let (proof_text, leftover) = read_secure_line(stream, &rest, deadline, stop)?;
    let proof = parse_proof_line(&proof_text).ok_or(AuthReject::Malformed)?;
    if !verify_client_proof(token, &client_nonce, &server_nonce, &proof) {
        return Err(AuthReject::Mismatch);
    }

    let mut cipher_in = session_cipher(token, &client_nonce, &server_nonce);
    let mut leftover = leftover;
    cipher_in.apply_incoming(&mut leftover);
    Ok(SecureHandshake {
        hz,
        cipher_out: session_cipher(token, &client_nonce, &server_nonce),
        cipher_in,
        leftover,
    })
}
fn handle_connection(shared: &Arc<ServerShared>, mut stream: TcpStream, addr: SocketAddr) {
    if shared.stop.load(Ordering::SeqCst) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    // Refuse sources that burned through their video authentication budget
    // before they can touch the hello parser or displace a live connection.
    if shared.config.auth_token.is_some() {
        let now_ms = shared.clock.now_monotonic_ms();
        if let Some(remaining_ms) = lock_inner(&shared.auth_limiter).blocked_ms(addr.ip(), now_ms) {
            let secs = remaining_ms.div_ceil(1000).max(1);
            (shared.callbacks.log)(&format!(
                "视频鉴权限流: {} 失败次数过多，剩余 {secs} 秒内拒绝连接",
                addr.ip()
            ));
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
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

    // Read and check the hello (and, for wireless, run the complete v2
    // handshake) before replacing any previous connection: a rejected peer
    // must not kick a legitimate phone off the stream and must not touch
    // session state.
    let hello_buf = read_hello(&mut stream, &shared.config, &shared.stop);
    if shared.stop.load(Ordering::SeqCst) {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let (hz, hello_left, cipher_out, cipher_in) = match shared.config.auth_token.as_deref() {
        Some(token) => match secure_handshake(&mut stream, &hello_buf, token, &shared.stop) {
            Ok(handshake) => (
                handshake.hz,
                handshake.leftover,
                Some(handshake.cipher_out),
                Some(handshake.cipher_in),
            ),
            Err(reject) => {
                let _ = stream.shutdown(Shutdown::Both);
                if shared.stop.load(Ordering::SeqCst) {
                    return;
                }
                let now_ms = shared.clock.now_monotonic_ms();
                let failure = lock_inner(&shared.auth_limiter).record_failure(addr.ip(), now_ms);
                let ip = addr.ip();
                (shared.callbacks.log)(&reject.log_line(ip));
                if failure.blocked_until_ms.is_some() {
                    let window_secs = AUTH_FAILURE_WINDOW_MS / 1000;
                    let block_secs = AUTH_BLOCK_MS / 1000;
                    let failures = failure.failures;
                    let limit = failure.limit;
                    (shared.callbacks.log)(&format!(
                        "视频鉴权限流: {ip} {window_secs} 秒内失败 {failures}/{limit} 次，暂停接受该来源连接 {block_secs} 秒"
                    ));
                }
                return;
            }
        },
        None => {
            let hz = match parse_hello_bytes(&hello_buf) {
                HelloParse::Hz(hz) => hz,
                HelloParse::Invalid | HelloParse::Overflow => 0,
            };
            (hz, hello_buf, None, None)
        }
    };
    if hz > 0 {
        (shared.callbacks.log)(&hello_log_line(hz));
    }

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
                cipher: cipher_out,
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
        .spawn(move || uplink_loop(uplink_shared, uplink_conn_id, stream, reader, cipher_in));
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
        let writer_ref = &mut *writer;
        let result = write_parts(
            shared,
            conn.id,
            &mut writer_ref.stream,
            &[&bytes],
            writer_ref.cipher.as_mut(),
        );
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
    mut cipher: Option<SessionCipher>,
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
                let mut plain = [0u8; 1024];
                plain[..n].copy_from_slice(&buf[..n]);
                if let Some(cipher) = cipher.as_mut() {
                    cipher.apply_incoming(&mut plain[..n]);
                }
                let now_ms = shared.clock.now_monotonic_ms();
                let events = reader.feed(&plain[..n], now_ms);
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

#[cfg(test)]
mod auth_tests {
    use super::*;
    use dx_protocol::AUTH_TOKEN_LEN;
    use std::net::Ipv4Addr;

    fn token(seed: u8) -> Vec<u8> {
        (0..AUTH_TOKEN_LEN)
            .map(|index| {
                seed.wrapping_mul(31)
                    .wrapping_add((index as u8).wrapping_mul(7))
            })
            .collect()
    }

    fn hex_lower(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, last))
    }

    #[test]
    fn server_config_default_has_no_auth_token() {
        let config = ServerConfig::default();
        assert!(config.auth_token.is_none());
        assert_eq!(config.bind, IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn reject_log_lines_never_contain_token_material() {
        let expected = token(7);
        let wrong = token(8);
        let wrong_hex = hex_lower(&wrong);
        let expected_hex = hex_lower(&expected);
        let rejects = [
            AuthReject::MissingHello,
            AuthReject::Closed,
            AuthReject::Timeout,
            AuthReject::TooLong,
            AuthReject::Malformed,
            AuthReject::Mismatch,
            AuthReject::LegacyClient,
            AuthReject::Random,
        ];
        for reject in rejects {
            let line = reject.log_line(ip(20));
            assert!(line.starts_with("视频鉴权失败: 192.168.1.20 "), "{line}");
            assert!(!line.contains(&hex_lower(&wrong)), "{line}");
            assert!(!line.contains(&wrong_hex), "{line}");
            assert!(!line.contains(&expected_hex), "{line}");
        }
    }

    #[test]
    fn rate_limiter_blocks_after_limit_and_expires() {
        let mut limiter = AuthRateLimiter::default();
        let attacker = ip(20);
        let neighbour = ip(21);
        for attempt in 1..AUTH_FAILURE_LIMIT {
            let now_ms = 1_000 + u64::from(attempt);
            let record = limiter.record_failure(attacker, now_ms);
            assert_eq!(record.failures, attempt);
            assert_eq!(record.limit, AUTH_FAILURE_LIMIT);
            assert_eq!(record.blocked_until_ms, None);
            assert_eq!(limiter.blocked_ms(attacker, now_ms), None);
        }
        let record = limiter.record_failure(attacker, 1_005);
        assert_eq!(record.failures, AUTH_FAILURE_LIMIT);
        assert_eq!(record.blocked_until_ms, Some(1_005 + AUTH_BLOCK_MS));
        assert_eq!(limiter.blocked_ms(attacker, 1_005), Some(AUTH_BLOCK_MS));
        assert_eq!(
            limiter.blocked_ms(attacker, 1_005 + AUTH_BLOCK_MS - 1),
            Some(1)
        );
        // Other sources keep their own budget while the attacker is blocked.
        assert_eq!(limiter.blocked_ms(neighbour, 1_005), None);
        assert_eq!(limiter.record_failure(neighbour, 1_005).failures, 1);
        assert_eq!(
            limiter.record_failure(neighbour, 1_006).blocked_until_ms,
            None
        );
        // Block expiry clears the counter: one more failure starts a fresh window.
        assert_eq!(limiter.blocked_ms(attacker, 1_005 + AUTH_BLOCK_MS), None);
        let record = limiter.record_failure(attacker, 1_005 + AUTH_BLOCK_MS);
        assert_eq!(record.failures, 1);
        assert_eq!(record.blocked_until_ms, None);
    }

    #[test]
    fn rate_limiter_window_expires_between_failures() {
        let mut limiter = AuthRateLimiter::default();
        let source = ip(30);
        for index in 0..AUTH_FAILURE_LIMIT - 1 {
            let record = limiter.record_failure(source, 2_000 + u64::from(index));
            assert_eq!(record.failures, index + 1);
            assert_eq!(record.blocked_until_ms, None);
        }
        // Four failures at 2000..2003; at 7002 the 5000 ms window has elapsed
        // since its start (5002 ms), so the next failure opens a fresh window.
        assert_eq!(limiter.blocked_ms(source, 7_002), None);
        let record = limiter.record_failure(source, 7_002);
        assert_eq!(record.failures, 1);
        assert_eq!(record.blocked_until_ms, None);
        for index in 1..AUTH_FAILURE_LIMIT {
            let now_ms = 7_002 + u64::from(index);
            let record = limiter.record_failure(source, now_ms);
            assert_eq!(record.failures, index + 1);
            if index == AUTH_FAILURE_LIMIT - 1 {
                assert_eq!(record.blocked_until_ms, Some(now_ms + AUTH_BLOCK_MS));
            } else {
                assert_eq!(record.blocked_until_ms, None);
            }
        }
    }
}
