//! Stage 3 contract verification tests for `dx-session`.
//!
//! Written by the independent verifier from `stage3_contract.md` (§2, §3, §5)
//! and the legacy host modules; it must not be edited to fit the
//! implementation. Every test is deterministic or uses bounded polling on a
//! real 127.0.0.1 loopback socket.

use std::collections::{HashSet, VecDeque};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::clock::{Clock, FixedClock, SystemClock};
use dx_protocol::uplink::{UplinkState, UplinkStats};
use dx_protocol::video::{Codec, VideoHeader};
use dx_session::capture::{CaptureSource, CaptureStarted, CaptureStats};
use dx_session::keep_link::{
    KeepLink, LinkManager, LinkRepair, LINK_BACK_FIRST_TEXT, LINK_BACK_TEXT, LINK_LOST_DELAY,
    LINK_LOST_TEXT, LINK_RECONNECTED_TEXT,
};
use dx_session::note::{quality_note, wanted_stream_fps};
use dx_session::replay::{ReplayCapture, ReplayConfig};
use dx_session::server::{ClientInfo, PutOutcome, ServerCallbacks, ServerConfig, StreamServer};
use dx_session::session::{
    SessionConfig, SessionDeps, SessionEventKind, SessionHandle, SessionSnapshot,
};
use dx_session::state::{SessionMachine, SessionState, SessionTrigger};
use dx_session::stats::{StatsTracker, CLIENT_STATS_STALE, SAMPLE_THROTTLE};
use dx_session::watchdog::{Watchdog, WatchdogDecision, ACCESS_LOST_HINT, DEAD_REASON};
use dx_session::{AccessUnit, LogSink};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Logs {
    sink: LogSink,
    lines: Arc<Mutex<Vec<String>>>,
}

impl Logs {
    fn new() -> Self {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&lines);
        let sink: LogSink = Arc::new(move |line: &str| {
            collected.lock().unwrap().push(line.to_string());
        });
        Self { sink, lines }
    }

    fn snapshot(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    fn has(&self, exact: &str) -> bool {
        self.snapshot().iter().any(|line| line == exact)
    }

    fn any_contains(&self, needle: &str) -> bool {
        self.snapshot().iter().any(|line| line.contains(needle))
    }

    fn count_exact(&self, exact: &str) -> usize {
        self.snapshot()
            .iter()
            .filter(|line| line.as_str() == exact)
            .count()
    }
}

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut predicate: F) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if predicate() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "expected {expected}, got {actual}"
    );
}

fn unit(data: &[u8], keyframe: bool, stamp_us: u64) -> AccessUnit {
    AccessUnit::new(data.to_vec(), keyframe, stamp_us)
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
    stream.set_nodelay(true).expect("set_nodelay");
    stream
}

fn read_exact_upto(stream: &mut TcpStream, n: usize, timeout: Duration) -> Vec<u8> {
    stream
        .set_read_timeout(Some(timeout))
        .expect("set_read_timeout");
    let mut buf = vec![0u8; n];
    let mut got = 0usize;
    while got < n {
        match stream.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(k) => got += k,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(error) => panic!("socket read failed: {error}"),
        }
    }
    buf.truncate(got);
    buf
}

fn read_header(stream: &mut TcpStream, timeout: Duration) -> (Vec<u8>, VideoHeader) {
    let mut bytes = read_exact_upto(stream, 24, timeout);
    assert!(
        bytes.len() >= 24,
        "short handshake header: {} bytes",
        bytes.len()
    );
    if &bytes[0..4] == b"DXS3" {
        let tag = read_exact_upto(stream, 1, timeout);
        assert_eq!(tag.len(), 1, "missing note length byte");
        let note_len = usize::from(tag[0]);
        bytes.push(tag[0]);
        if note_len > 0 {
            let note = read_exact_upto(stream, note_len, timeout);
            assert_eq!(note.len(), note_len, "short note payload");
            bytes.extend_from_slice(&note);
        }
    }
    let header = VideoHeader::decode(&bytes).expect("decode handshake header");
    (bytes, header)
}

fn read_frame(stream: &mut TcpStream, timeout: Duration) -> (u64, Vec<u8>) {
    let head = read_exact_upto(stream, 12, timeout);
    assert_eq!(head.len(), 12, "short frame header: {} bytes", head.len());
    let len = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
    let stamp = u64::from_le_bytes(head[4..12].try_into().unwrap());
    let payload = read_exact_upto(stream, len, timeout);
    assert_eq!(
        payload.len(),
        len,
        "short frame payload: {} of {len}",
        payload.len()
    );
    (stamp, payload)
}

fn read_optional_frame(stream: &mut TcpStream, timeout: Duration) -> Option<(u64, Vec<u8>)> {
    let head = read_exact_upto(stream, 12, timeout);
    if head.is_empty() {
        return None;
    }
    assert_eq!(head.len(), 12, "partial frame header: {} bytes", head.len());
    let len = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
    let stamp = u64::from_le_bytes(head[4..12].try_into().unwrap());
    let payload = read_exact_upto(stream, len, timeout);
    assert_eq!(payload.len(), len, "short frame payload");
    Some((stamp, payload))
}

type HeaderFn = Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync>;

fn header_fn(note: &'static str) -> HeaderFn {
    Arc::new(move |_info| VideoHeader::new(1920, 1080, 60, 1_700_000_000_000_000, note))
}

struct ServerFixture {
    server: Arc<StreamServer>,
    logs: Logs,
    connected: Arc<Mutex<Vec<ClientInfo>>>,
    keyframes: Arc<AtomicUsize>,
}

impl ServerFixture {
    fn port(&self) -> u16 {
        self.server.port()
    }

    fn handshake(&self, hello: Option<&str>) -> (TcpStream, VideoHeader, Vec<u8>) {
        let mut stream = connect(self.port());
        if let Some(line) = hello {
            stream.write_all(line.as_bytes()).expect("write hello");
        }
        let (bytes, header) = read_header(&mut stream, Duration::from_secs(3));
        (stream, header, bytes)
    }
}

fn start_fixture(mut config: ServerConfig, header: HeaderFn) -> ServerFixture {
    config.port = 0;
    let logs = Logs::new();
    let connected = Arc::new(Mutex::new(Vec::new()));
    let keyframes = Arc::new(AtomicUsize::new(0));
    let connected_sink = Arc::clone(&connected);
    let keyframe_sink = Arc::clone(&keyframes);
    let callbacks = ServerCallbacks {
        header,
        on_connected: Arc::new(move |info: ClientInfo| {
            connected_sink.lock().unwrap().push(info);
        }),
        on_keyframe_request: Arc::new(move || {
            keyframe_sink.fetch_add(1, Ordering::SeqCst);
        }),
        log: logs.sink.clone(),
    };
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(1_700_000_000_000));
    let server = StreamServer::start(config, callbacks, clock).expect("server start");
    ServerFixture {
        server: Arc::new(server),
        logs,
        connected,
        keyframes,
    }
}

// ---------------------------------------------------------------------------
// §2 StreamServer
// ---------------------------------------------------------------------------

#[test]
fn server_handshake_and_frames() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            ..ServerConfig::default()
        },
        header_fn("NVENC VBR Q20 · 40Mbps"),
    );
    assert_eq!(fx.server.local_addr().ip().to_string(), "127.0.0.1");
    assert_ne!(fx.server.port(), 0);
    assert!(!fx.server.connected());
    assert_eq!(fx.server.client_addr(), None);
    assert_eq!(fx.server.client_hz(), 0);
    assert_eq!(fx.server.client_portrait(), None);
    assert_eq!(fx.server.client_stats(), None);
    assert_eq!(fx.server.keyframe_requests(), 0);
    let (mut stream, header, bytes) = fx.handshake(Some("DXH1 120\n"));
    let client_addr = stream.local_addr().unwrap();
    let note = "NVENC VBR Q20 · 40Mbps";
    assert_eq!(
        header,
        VideoHeader::new(1920, 1080, 60, 1_700_000_000_000_000, note)
    );
    assert_eq!(&bytes[0..4], b"DXS3");
    assert_eq!(bytes.len(), 24 + 1 + note.len());
    assert_eq!(header.codec(), Codec::H264);
    assert!(wait_until(Duration::from_secs(2), || {
        fx.connected.lock().unwrap().len() == 1
    }));
    let info = fx.connected.lock().unwrap()[0].clone();
    assert_eq!(info.hz, 120);
    assert_eq!(info.addr, client_addr);
    assert!(fx.server.connected());
    assert_eq!(fx.server.client_hz(), 120);
    assert_eq!(fx.server.client_addr(), Some(client_addr));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.logs.has("手机面板刷新率 120Hz")
    }));
    assert!(fx.logs.has(&format!("手机已连接: {client_addr}")));
    assert!(fx
        .logs
        .has("已发送握手 1920x1080@60  NVENC VBR Q20 · 40Mbps"));
    let outcome = fx.server.put(&[
        unit(b"FRAME-ONE", true, 111),
        unit(b"FRAME-TWO-LONGER", false, 222),
    ]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 2,
            dropped_connection: false
        }
    );
    let (stamp1, payload1) = read_frame(&mut stream, Duration::from_secs(3));
    assert_eq!(stamp1, 111);
    assert_eq!(payload1, b"FRAME-ONE");
    let (stamp2, payload2) = read_frame(&mut stream, Duration::from_secs(3));
    assert_eq!(stamp2, 222);
    assert_eq!(payload2, b"FRAME-TWO-LONGER");
    let stats = fx.server.stats();
    assert_eq!(stats.sent, 2);
    assert_eq!(stats.bytes, 9 + 16);
    assert_eq!(stats.clients, 1);
    assert_eq!(stats.dropped, 0);
    assert_eq!(stats.slow, 0);
    assert!(stats.send_ms >= 0.0);
    assert_eq!(
        fx.server.put(&[]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    fx.server.stop();
}

#[test]
fn server_put_without_client_is_silent_noop() {
    let fx = start_fixture(ServerConfig::default(), header_fn(""));
    let outcome = fx
        .server
        .put(&[unit(b"data", true, 1), unit(b"more", false, 2)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    assert_eq!(
        fx.server.stats(),
        dx_session::server::ServerStats::default()
    );
    assert!(fx.logs.snapshot().is_empty());
    fx.server.stop();
}

#[test]
fn server_no_hello_times_out_to_zero_hz_and_accepts_late_hello() {
    let seen_hz = Arc::new(Mutex::new(Vec::new()));
    let seen_sink = Arc::clone(&seen_hz);
    let header: HeaderFn = Arc::new(move |info| {
        seen_sink.lock().unwrap().push(info.hz);
        VideoHeader::new(1280, 720, 60, 111, &format!("hello {}", info.hz))
    });
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(120),
            hello_late: Duration::from_millis(800),
            uplink_poll: Duration::from_millis(50),
            ..ServerConfig::default()
        },
        header,
    );
    let (mut stream, header_out, bytes) = fx.handshake(None);
    assert_eq!(header_out, VideoHeader::new(1280, 720, 60, 111, "hello 0"));
    assert_eq!(bytes.len(), 24 + 1 + "hello 0".len());
    assert!(wait_until(Duration::from_secs(2), || {
        fx.connected.lock().unwrap().len() == 1
    }));
    assert_eq!(fx.connected.lock().unwrap()[0].hz, 0);
    assert_eq!(fx.server.client_hz(), 0);
    assert_eq!(fx.server.client_addr(), Some(stream.local_addr().unwrap()));
    assert_eq!(*seen_hz.lock().unwrap(), vec![0]);
    assert!(!fx.logs.any_contains("手机面板刷新率"));
    stream.write_all(b"DXH1 90\n").expect("late hello");
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_hz() == 90
    }));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.logs.has("手机面板刷新率 90Hz（握手之后才到）")
    }));
    assert!(fx.server.connected());
    thread::sleep(Duration::from_millis(150));
    assert_eq!(fx.server.client_hz(), 90);
    assert_eq!(*seen_hz.lock().unwrap(), vec![0]);
    fx.server.stop();
}

#[test]
fn server_late_hello_after_hello_late_window_is_still_accepted() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(60),
            hello_late: Duration::from_millis(120),
            uplink_poll: Duration::from_millis(30),
            ..ServerConfig::default()
        },
        header_fn(""),
    );
    let (mut stream, header, _bytes) = fx.handshake(None);
    assert_eq!(header.width, 1920);
    assert!(wait_until(Duration::from_secs(2), || {
        fx.connected.lock().unwrap().len() == 1
    }));
    // Let the late-hello read window (120 ms) expire: this only switches the
    // uplink poll timeout; a DXH1 line is still accepted while hz is unknown
    // (same as the legacy host `_handle_uplink_line`).
    thread::sleep(Duration::from_millis(350));
    stream.write_all(b"DXH1 90\n").expect("late hello");
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_hz() == 90
    }));
    assert!(fx.logs.has("手机面板刷新率 90Hz（握手之后才到）"));
    assert!(fx.logs.count_exact("手机面板刷新率 90Hz") == 0);
    assert!(fx.server.connected());
    // Uplink still works after the late window closed.
    stream.write_all(b"DXP1 1\n").expect("portrait");
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_portrait() == Some(true)
    }));
    fx.server.stop();
}

#[test]
fn server_hello_read_is_capped_at_32_bytes() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(800),
            ..ServerConfig::default()
        },
        header_fn(""),
    );
    let mut stream = connect(fx.port());
    let mut payload = b"DXH1 120".to_vec();
    payload.extend(std::iter::repeat(b' ').take(30));
    assert!(payload.len() > 32);
    stream.write_all(&payload).expect("padded hello");
    let _ = read_header(&mut stream, Duration::from_secs(3));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_hz() == 120
    }));
    assert!(fx.logs.has("手机面板刷新率 120Hz"));
    fx.server.stop();
}

#[test]
fn server_uplink_events_update_state_and_logs() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            uplink_poll: Duration::from_millis(40),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_hz() == 120
    }));
    let uplink_lines = "DXU1 120 118 40000 12\nDXL1 手机日志 hello\nDXP1 1\nDXK1\nDXP1 0\nDXP1 0\n";
    stream
        .write_all(uplink_lines.as_bytes())
        .expect("write uplink lines");
    let expected = UplinkStats {
        recv_fps: 120,
        shown_fps: 118,
        kbps: 40000,
        latency_ms: 12,
    };
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_stats() == Some(expected)
            && fx.server.client_portrait() == Some(false)
            && fx.server.keyframe_requests() == 1
            && fx.logs.has("手机方向: 横屏")
    }));
    assert_eq!(fx.server.client_stats_at_ms(), Some(0));
    assert_eq!(fx.keyframes.load(Ordering::SeqCst), 1);
    assert!(fx.logs.has("手机: 手机日志 hello"));
    assert_eq!(fx.logs.count_exact("手机方向: 竖屏"), 1);
    assert_eq!(fx.logs.count_exact("手机方向: 横屏"), 1);
    fx.server.stop();
}

#[test]
fn server_invalid_uplink_lines_are_ignored_without_killing_the_reader() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            uplink_poll: Duration::from_millis(40),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_hz() == 120
    }));
    stream
        .write_all(b"DXU1 10 9 inf 5\nDXU1 nan 1 1 1\nDXP1 nan\nDXL1\nDXH1 9999\n")
        .expect("write invalid lines");
    thread::sleep(Duration::from_millis(150));
    assert_eq!(fx.server.client_stats(), None);
    assert_eq!(fx.server.client_portrait(), None);
    assert_eq!(fx.server.keyframe_requests(), 0);
    assert_eq!(fx.keyframes.load(Ordering::SeqCst), 0);
    let snapshot = fx.logs.snapshot();
    assert_eq!(snapshot.len(), 3, "unexpected uplink logs: {snapshot:?}");
    assert!(!fx.logs.any_contains("手机: "));
    assert!(!fx.logs.any_contains("手机方向"));
    // The reader survives and keeps processing later valid lines.
    stream
        .write_all(b"DXU1 30 29 1000 5\nDXL1 ok\n")
        .expect("write valid lines");
    let expected = UplinkStats {
        recv_fps: 30,
        shown_fps: 29,
        kbps: 1000,
        latency_ms: 5,
    };
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_stats() == Some(expected) && fx.logs.has("手机: ok")
    }));
    assert!(fx.server.connected());
    fx.server.stop();
}

#[test]
fn server_uplink_eof_drops_quietly_and_accepts_reconnect() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            uplink_poll: Duration::from_millis(40),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || fx.server.connected()));
    drop(stream);
    assert!(wait_until(Duration::from_secs(2), || !fx
        .server
        .connected()));
    assert!(!fx.logs.has("断开手机连接"));
    assert!(!fx.logs.any_contains("停止接收数据"));
    assert!(!fx.logs.has("上一路连接已断开，接受新连接"));
    assert_eq!(fx.server.stats().dropped, 0);
    let (stream2, _header2, _bytes2) = fx.handshake(Some("DXH1 60\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && fx.server.client_hz() == 60
    }));
    assert_eq!(fx.server.stats().clients, 2);
    drop(stream2);
    fx.server.stop();
}

#[test]
fn server_new_connection_replaces_old_and_resets_phone_state() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            uplink_poll: Duration::from_millis(40),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut first, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    let first_addr = first.local_addr().unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && fx.server.client_hz() == 120
    }));
    first
        .write_all(b"DXP1 1\nDXU1 10 9 500 5\n")
        .expect("first phone uplink");
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_portrait() == Some(true) && fx.server.client_stats().is_some()
    }));
    assert_eq!(fx.server.client_addr(), Some(first_addr));
    let (second, header2, _bytes2) = fx.handshake(Some("DXH1 90\n"));
    let second_addr = second.local_addr().unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.client_addr() == Some(second_addr) && fx.server.client_hz() == 90
    }));
    assert!(fx.server.connected());
    assert_eq!(fx.server.client_portrait(), None);
    assert_eq!(fx.server.client_stats(), None);
    assert_eq!(fx.server.client_stats_at_ms(), None);
    assert_eq!(fx.server.keyframe_requests(), 0);
    assert_eq!(header2.fps, 60);
    assert_eq!(fx.server.stats().clients, 2);
    assert!(wait_until(Duration::from_secs(2), || {
        fx.logs.has("上一路连接已断开，接受新连接") && fx.connected.lock().unwrap().len() == 2
    }));
    assert_eq!(fx.connected.lock().unwrap().len(), 2);
    assert_eq!(fx.connected.lock().unwrap()[1].hz, 90);
    let closed = read_exact_upto(&mut first, 1, Duration::from_millis(500));
    assert!(closed.is_empty(), "old connection should be closed");
    fx.server.stop();
}

#[test]
fn server_drop_client_logs_once_and_closes() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || fx.server.connected()));
    fx.server.drop_client();
    assert!(!fx.server.connected());
    assert_eq!(fx.logs.count_exact("断开手机连接"), 1);
    assert!(read_exact_upto(&mut stream, 1, Duration::from_millis(500)).is_empty());
    fx.server.drop_client();
    assert_eq!(fx.logs.count_exact("断开手机连接"), 1);
    fx.server.stop();
}

#[test]
fn server_invalid_frame_lengths_are_dropped_not_written() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            max_unit: 64,
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && !fx.connected.lock().unwrap().is_empty()
    }));
    let outcome = fx.server.put(&[
        unit(&[0u8; 65], true, 1),
        unit(&[], false, 2),
        unit(&[7u8; 64], true, 5),
    ]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    let (stamp, payload) = read_frame(&mut stream, Duration::from_secs(3));
    assert_eq!(stamp, 5);
    assert_eq!(payload, vec![7u8; 64]);
    assert!(read_optional_frame(&mut stream, Duration::from_millis(150)).is_none());
    let stats = fx.server.stats();
    assert_eq!(stats.sent, 1);
    assert_eq!(stats.bytes, 64);
    assert_eq!(stats.dropped, 2);
    fx.server.stop();
}

#[test]
fn server_large_frame_max_unit_roundtrip() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && !fx.connected.lock().unwrap().is_empty()
    }));
    let size = 8 * 1024 * 1024;
    let payload: Vec<u8> = (0..size).map(|index| (index * 31 + 7) as u8).collect();
    let reader = thread::spawn(move || read_frame(&mut stream, Duration::from_secs(10)));
    let outcome = fx
        .server
        .put(&[AccessUnit::new(payload.clone(), true, 987_654_321)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    let (stamp, got) = reader.join().unwrap();
    assert_eq!(stamp, 987_654_321);
    assert_eq!(got.len(), size);
    assert_eq!(got, payload);
    let stats = fx.server.stats();
    assert_eq!(stats.sent, 1);
    assert_eq!(stats.bytes, size as u64);
    assert_eq!(stats.dropped, 0);
    fx.server.stop();
}

#[test]
fn server_put_during_handshake_is_noop_and_never_blocks() {
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let entered_tx = Mutex::new(entered_tx);
    let release_rx = Mutex::new(release_rx);
    let header: HeaderFn = Arc::new(move |_info| {
        let _ = entered_tx.lock().unwrap().send(());
        let _ = release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5));
        VideoHeader::new(640, 480, 30, 5, "")
    });
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(800),
            ..ServerConfig::default()
        },
        header,
    );
    let mut stream = connect(fx.port());
    stream.write_all(b"DXH1 60\n").expect("hello");
    entered_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("header callback entered");
    assert!(fx.server.connected());
    let early = fx.server.put(&[unit(b"EARLY", true, 1)]);
    assert_eq!(
        early,
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    assert_eq!(fx.server.stats().sent, 0);
    release_tx.send(()).expect("release header callback");
    let (bytes, header_out) = read_header(&mut stream, Duration::from_secs(3));
    assert_eq!(header_out, VideoHeader::new(640, 480, 30, 5, ""));
    assert_eq!(bytes.len(), 25);
    assert!(wait_until(Duration::from_secs(2), || {
        !fx.connected.lock().unwrap().is_empty()
    }));
    let late = fx.server.put(&[unit(b"LATE", true, 2)]);
    assert_eq!(
        late,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    let (stamp, payload) = read_frame(&mut stream, Duration::from_secs(3));
    assert_eq!(stamp, 2);
    assert_eq!(payload, b"LATE");
    fx.server.stop();
}

#[test]
fn server_concurrent_put_single_writer_frames_never_interleave() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && !fx.connected.lock().unwrap().is_empty()
    }));
    const THREADS: u32 = 3;
    const PER_THREAD: u32 = 15;
    const TOTAL: usize = (THREADS * PER_THREAD) as usize;
    const SIZE: usize = 512;
    let reader = thread::spawn(move || {
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        for _ in 0..TOTAL {
            let (stamp, payload) = read_frame(&mut stream, Duration::from_secs(5));
            assert_eq!(payload.len(), SIZE);
            let tag = u32::from_le_bytes(payload[0..4].try_into().unwrap());
            let seq = u32::from_le_bytes(payload[4..8].try_into().unwrap());
            assert_eq!(stamp, u64::from(tag) * 1000 + u64::from(seq));
            let marker = ((tag * 16 + seq) & 0xff) as u8;
            assert!(
                payload[8..].iter().all(|&b| b == marker),
                "torn frame payload"
            );
            assert!(seen.insert((tag, seq)), "duplicate frame {tag}/{seq}");
        }
        seen.len()
    });
    let mut writers = Vec::new();
    for tag in 0..THREADS {
        let server = Arc::clone(&fx.server);
        writers.push(thread::spawn(move || {
            for seq in 0..PER_THREAD {
                let mut payload = vec![((tag * 16 + seq) & 0xff) as u8; SIZE];
                payload[0..4].copy_from_slice(&tag.to_le_bytes());
                payload[4..8].copy_from_slice(&seq.to_le_bytes());
                let stamp = u64::from(tag) * 1000 + u64::from(seq);
                let outcome = server.put(&[AccessUnit::new(payload, seq == 0, stamp)]);
                assert_eq!(
                    outcome,
                    PutOutcome {
                        sent: 1,
                        dropped_connection: false
                    }
                );
            }
        }));
    }
    for writer in writers {
        writer.join().expect("writer thread");
    }
    assert_eq!(reader.join().expect("reader thread"), TOTAL);
    let stats = fx.server.stats();
    assert_eq!(stats.sent, TOTAL as u64);
    assert_eq!(stats.bytes, (TOTAL * SIZE) as u64);
    assert_eq!(stats.dropped, 0);
    fx.server.stop();
}

#[test]
fn server_slow_client_stalls_then_is_dropped_quietly() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            send_wait: Duration::from_millis(25),
            send_stall: Duration::from_millis(200),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (_stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || {
        fx.server.connected() && !fx.connected.lock().unwrap().is_empty()
    }));
    // The phone never reads: fill the socket buffers until the server gives up.
    let data = vec![0xABu8; 2 * 1024 * 1024];
    let mut attempted = 0u64;
    let mut dropped_connection = false;
    for _ in 0..24 {
        attempted += 1;
        let outcome = fx.server.put(&[unit(&data, false, attempted)]);
        if outcome.dropped_connection {
            dropped_connection = true;
            break;
        }
    }
    assert!(dropped_connection, "slow client was never dropped");
    let stall_line = "手机停止接收数据（0.2 秒写不进去），断开等它重连";
    assert!(fx.logs.has(stall_line), "logs: {:?}", fx.logs.snapshot());
    assert!(!fx.logs.has("断开手机连接"));
    assert!(!fx.server.connected());
    let stats = fx.server.stats();
    assert_eq!(stats.sent + stats.dropped, attempted);
    assert!(stats.dropped >= 1);
    fx.server.stop();
}

#[test]
fn server_stop_is_fast_idempotent_and_disconnects() {
    let fx = start_fixture(
        ServerConfig {
            hello_timeout: Duration::from_millis(400),
            ..ServerConfig::default()
        },
        header_fn("note"),
    );
    let (mut stream, _header, _bytes) = fx.handshake(Some("DXH1 120\n"));
    assert!(wait_until(Duration::from_secs(2), || fx.server.connected()));
    let started = Instant::now();
    fx.server.stop();
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(1), "stop took {elapsed:?}");
    let again = Instant::now();
    fx.server.stop();
    assert!(again.elapsed() < Duration::from_secs(1));
    assert!(!fx.server.connected());
    assert!(read_exact_upto(&mut stream, 1, Duration::from_millis(500)).is_empty());
    let outcome = fx.server.put(&[unit(b"after", true, 1)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
}

#[test]
fn server_bind_conflict_returns_error() {
    let fx = start_fixture(ServerConfig::default(), header_fn(""));
    let port = fx.server.port();
    let logs = Logs::new();
    let callbacks = ServerCallbacks {
        header: header_fn(""),
        on_connected: Arc::new(|_info: ClientInfo| {}),
        on_keyframe_request: Arc::new(|| {}),
        log: logs.sink.clone(),
    };
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(1));
    let result = StreamServer::start(
        ServerConfig {
            port,
            ..ServerConfig::default()
        },
        callbacks,
        clock,
    );
    let error = result.expect_err("second bind on the same port must fail");
    assert!(
        error.to_string().contains("绑定视频端口"),
        "unexpected error: {error}"
    );
    fx.server.stop();
}

// ---------------------------------------------------------------------------
// §3 state machine
// ---------------------------------------------------------------------------

fn drive(machine: &mut SessionMachine, trigger: SessionTrigger) -> SessionState {
    machine
        .transition(trigger)
        .unwrap_or_else(|error| panic!("transition {trigger} failed: {error}"))
}

fn assert_illegal(machine: &mut SessionMachine, trigger: SessionTrigger, needle: &str) {
    let before = machine.state();
    let error = machine
        .transition(trigger)
        .expect_err("expected an illegal transition");
    let text = error.to_string();
    assert!(text.contains(needle), "unexpected error text: {text}");
    assert_eq!(
        machine.state(),
        before,
        "state changed after failed {trigger}"
    );
}

#[test]
fn state_machine_happy_path_and_strings() {
    let mut machine = SessionMachine::new();
    assert_eq!(machine.state(), SessionState::Idle);
    assert_eq!(machine.state(), SessionState::default());
    assert_eq!(SessionState::Idle.as_str(), "idle");
    assert_eq!(SessionState::Starting.as_str(), "starting");
    assert_eq!(SessionState::Listening.as_str(), "listening");
    assert_eq!(SessionState::Streaming.as_str(), "streaming");
    assert_eq!(
        SessionState::RecoveringCapture.as_str(),
        "recovering_capture"
    );
    assert_eq!(SessionState::Stopping.as_str(), "stopping");
    assert_eq!(SessionState::Stopped.as_str(), "stopped");
    assert_eq!(SessionState::Failed.as_str(), "failed");
    for state in [
        SessionState::Idle,
        SessionState::Starting,
        SessionState::Listening,
        SessionState::Streaming,
        SessionState::RecoveringCapture,
        SessionState::Stopping,
        SessionState::Stopped,
        SessionState::Failed,
    ] {
        assert_eq!(state.to_string(), state.as_str());
        let active = matches!(
            state,
            SessionState::Listening | SessionState::Streaming | SessionState::RecoveringCapture
        );
        assert_eq!(state.is_active(), active, "{state:?}");
    }
    assert_eq!(
        drive(&mut machine, SessionTrigger::Start),
        SessionState::Starting
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Started),
        SessionState::Listening
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientConnected),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientDisconnected),
        SessionState::Listening
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientConnected),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Stop),
        SessionState::Stopping
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Stopped),
        SessionState::Stopped
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Start),
        SessionState::Starting
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::StartFailed),
        SessionState::Failed
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Start),
        SessionState::Starting
    );
    assert_eq!(
        SessionTrigger::CaptureStarted { connected: true }.to_string(),
        "capture_started(connected=true)"
    );
    assert_eq!(
        SessionTrigger::CaptureRecovered { connected: false }.to_string(),
        "capture_recovered(connected=false)"
    );
    for (trigger, text) in [
        (SessionTrigger::Start, "start"),
        (SessionTrigger::Started, "started"),
        (SessionTrigger::StartFailed, "start_failed"),
        (SessionTrigger::ClientConnected, "client_connected"),
        (SessionTrigger::ClientDisconnected, "client_disconnected"),
        (SessionTrigger::CaptureLost, "capture_lost"),
        (SessionTrigger::CaptureFailed, "capture_failed"),
        (SessionTrigger::Stop, "stop"),
        (SessionTrigger::Stopped, "stopped"),
        (SessionTrigger::Fatal, "fatal"),
    ] {
        assert_eq!(trigger.to_string(), text);
    }
}

#[test]
fn state_machine_capture_recovery_paths() {
    let mut machine = SessionMachine::new();
    drive(&mut machine, SessionTrigger::Start);
    drive(&mut machine, SessionTrigger::Started);
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureLost),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientConnected),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientDisconnected),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(
            &mut machine,
            SessionTrigger::CaptureRecovered { connected: true }
        ),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureFailed),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureLost),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(
            &mut machine,
            SessionTrigger::CaptureStarted { connected: false }
        ),
        SessionState::Listening
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureFailed),
        SessionState::Listening
    );
    assert_eq!(
        drive(
            &mut machine,
            SessionTrigger::CaptureStarted { connected: true }
        ),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientDisconnected),
        SessionState::Listening
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::ClientDisconnected),
        SessionState::Listening
    );
    assert_eq!(
        drive(
            &mut machine,
            SessionTrigger::CaptureRecovered { connected: false }
        ),
        SessionState::Listening
    );
    assert_eq!(
        drive(
            &mut machine,
            SessionTrigger::CaptureStarted { connected: true }
        ),
        SessionState::Streaming
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureLost),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::CaptureFailed),
        SessionState::RecoveringCapture
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Stop),
        SessionState::Stopping
    );
    assert_eq!(
        drive(&mut machine, SessionTrigger::Stopped),
        SessionState::Stopped
    );
}

#[test]
fn state_machine_illegal_transitions_are_errors_and_keep_state() {
    let mut machine = SessionMachine::new();
    // Idle accepts only Start and Fatal.
    assert_illegal(&mut machine, SessionTrigger::Started, "invalid transition");
    assert_illegal(
        &mut machine,
        SessionTrigger::ClientConnected,
        "invalid transition",
    );
    assert_illegal(
        &mut machine,
        SessionTrigger::ClientDisconnected,
        "invalid transition",
    );
    assert_illegal(
        &mut machine,
        SessionTrigger::CaptureLost,
        "invalid transition",
    );
    assert_illegal(
        &mut machine,
        SessionTrigger::CaptureFailed,
        "invalid transition",
    );
    assert_illegal(
        &mut machine,
        SessionTrigger::CaptureStarted { connected: true },
        "invalid transition",
    );
    assert_illegal(
        &mut machine,
        SessionTrigger::CaptureRecovered { connected: false },
        "invalid transition",
    );
    assert_illegal(&mut machine, SessionTrigger::Stop, "invalid transition");
    assert_illegal(&mut machine, SessionTrigger::Stopped, "invalid transition");
    assert_illegal(
        &mut machine,
        SessionTrigger::StartFailed,
        "invalid transition",
    );
    // Starting: Start rejected as already active, other triggers invalid.
    drive(&mut machine, SessionTrigger::Start);
    assert_illegal(&mut machine, SessionTrigger::Start, "already active");
    assert_illegal(
        &mut machine,
        SessionTrigger::ClientConnected,
        "invalid transition",
    );
    assert_illegal(&mut machine, SessionTrigger::Stop, "invalid transition");
    assert_illegal(&mut machine, SessionTrigger::Stopped, "invalid transition");
    drive(&mut machine, SessionTrigger::Started);
    // Listening: Start rejected, Started/Stopped illegal, Stop is fine but checked later.
    assert_illegal(&mut machine, SessionTrigger::Start, "already active");
    assert_illegal(&mut machine, SessionTrigger::Started, "invalid transition");
    assert_illegal(&mut machine, SessionTrigger::Stopped, "invalid transition");
    assert_illegal(
        &mut machine,
        SessionTrigger::StartFailed,
        "invalid transition",
    );
    drive(&mut machine, SessionTrigger::ClientConnected);
    assert_illegal(&mut machine, SessionTrigger::Start, "already active");
    assert_illegal(&mut machine, SessionTrigger::Started, "invalid transition");
    drive(&mut machine, SessionTrigger::Stop);
    // Stopping: Start is rejected with its own message; Started/ClientConnected illegal.
    assert_illegal(&mut machine, SessionTrigger::Start, "already stopping");
    assert_illegal(
        &mut machine,
        SessionTrigger::ClientConnected,
        "invalid transition",
    );
    assert_illegal(&mut machine, SessionTrigger::Started, "invalid transition");
    drive(&mut machine, SessionTrigger::Stopped);
    assert_illegal(&mut machine, SessionTrigger::Stop, "invalid transition");
    // Failed: only Start and Fatal.
    drive(&mut machine, SessionTrigger::Start);
    drive(&mut machine, SessionTrigger::StartFailed);
    assert_illegal(&mut machine, SessionTrigger::Stop, "invalid transition");
    assert_illegal(&mut machine, SessionTrigger::Stopped, "invalid transition");
    drive(&mut machine, SessionTrigger::Start);
    assert_eq!(
        drive(&mut machine, SessionTrigger::Fatal),
        SessionState::Failed
    );
    // Fatal is accepted from an active streaming state too.
    drive(&mut machine, SessionTrigger::Start);
    drive(&mut machine, SessionTrigger::Started);
    drive(&mut machine, SessionTrigger::ClientConnected);
    assert_eq!(
        drive(&mut machine, SessionTrigger::Fatal),
        SessionState::Failed
    );
    // Fatal from Stopping lands in Failed.
    drive(&mut machine, SessionTrigger::Start);
    drive(&mut machine, SessionTrigger::Started);
    drive(&mut machine, SessionTrigger::Stop);
    assert_eq!(
        drive(&mut machine, SessionTrigger::Fatal),
        SessionState::Failed
    );
}

// ---------------------------------------------------------------------------
// §3 module constants, note helpers
// ---------------------------------------------------------------------------

#[test]
fn session_constants_match_contract() {
    assert_eq!(dx_session::HOST_PORT, 27183);
    assert_eq!(dx_session::INPUT_PORT, 27184);
    assert_eq!(dx_session::CAPTURE_BOOT_WAIT, Duration::from_secs(6));
    assert_eq!(dx_session::HELLO_GRACE, Duration::from_millis(2500));
    assert_eq!(dx_session::STALL_LIMIT, Duration::from_secs(3));
    assert_eq!(dx_session::RECOVER_WAIT, Duration::from_secs(4));
    assert_eq!(dx_session::STATS_EVERY, Duration::from_secs(10));
    assert_eq!(dx_session::STATS_QUIET, Duration::from_secs(12));
    assert_eq!(dx_session::STATS_LATE, Duration::from_secs(20));
    assert_eq!(dx_session::LINK_RETRY, Duration::from_secs(2));
    assert_eq!(dx_session::LINK_RETRY_BACK, Duration::from_secs(6));
    assert_eq!(dx_session::LINK_FIRST_GRACE, Duration::from_secs(3));
    assert_eq!(dx_session::KEYFRAME_MIN_INTERVAL, Duration::from_secs(2));
    assert_eq!(SAMPLE_THROTTLE, Duration::from_millis(750));
    assert_eq!(CLIENT_STATS_STALE, Duration::from_millis(6000));
    assert_eq!(LINK_LOST_DELAY, Duration::from_millis(1500));
}

#[test]
fn note_quality_note_matches_legacy_formats() {
    assert_eq!(
        quality_note("h264_nvenc", "vbr", 20, 40, None),
        "NVENC VBR Q20 · 40Mbps"
    );
    assert_eq!(
        quality_note("hevc_nvenc", "cbr", 20, 40, None),
        "NVENC HEVC CBR · 40Mbps"
    );
    assert_eq!(
        quality_note("h264_amf", "VBR", 18, 25, Some("dxgi")),
        "AMF VBR Q18 · 25Mbps · dxgi"
    );
    assert_eq!(
        quality_note("hevc_amf", "cbr", 20, 40, Some("")),
        "AMF HEVC CBR · 40Mbps"
    );
    assert_eq!(
        quality_note("libx264", "cbr", 20, 12, None),
        "x264 CBR · 12Mbps"
    );
    assert_eq!(
        quality_note("libx265", "vbr", 22, 18, None),
        "x265 VBR Q22 · 18Mbps"
    );
    assert_eq!(
        quality_note("custom_enc", "cbr", 20, 8, None),
        "custom_enc CBR · 8Mbps"
    );
    assert_eq!(quality_note("", "vbr", 20, 8, None), "? VBR Q20 · 8Mbps");
    assert!(!quality_note("libx264", "cbr", 16, 10, None).contains(" Q"));
}

#[test]
fn note_wanted_stream_fps_caps_and_zero_handling() {
    assert_eq!(wanted_stream_fps(60, 120), 60);
    assert_eq!(wanted_stream_fps(120, 60), 60);
    assert_eq!(wanted_stream_fps(60, 0), 60);
    assert_eq!(wanted_stream_fps(0, 120), 0);
    assert_eq!(wanted_stream_fps(0, 0), 0);
    assert_eq!(wanted_stream_fps(90, 90), 90);
}

// ---------------------------------------------------------------------------
// §3 replay capture
// ---------------------------------------------------------------------------

fn annexb(nals: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for nal in nals {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(nal);
    }
    out
}

fn replay_h264_stream() -> Vec<u8> {
    let aud_sps_pps_idr: &[&[u8]] = &[
        &[0x09, 0xf0],
        &[0x67, 0x42, 0x00, 0x1e],
        &[0x68, 0xce],
        &[0x65, 0x88, 0x84],
    ];
    let aud_p1: &[&[u8]] = &[&[0x09, 0xf0], &[0x41, 0x9a]];
    let mut out = annexb(aud_sps_pps_idr);
    out.extend_from_slice(&annexb(aud_p1));
    out
}

#[test]
fn replay_splits_units_and_reports_capture_started() {
    let stream = replay_h264_stream();
    let config = ReplayConfig {
        fps: 100,
        loop_playback: false,
        ..ReplayConfig::default()
    };
    let capture = ReplayCapture::from_bytes(&stream, 1280, 720, config);
    assert_eq!(capture.unit_count(), 2);
    assert!(capture.has_keyframe());
    assert!(capture.dead());
    assert_eq!(capture.backend_used(), None);
    let started = capture.start().expect("replay start");
    assert_eq!(
        started,
        CaptureStarted {
            backend: "replay".to_string(),
            width: 1280,
            height: 720,
        }
    );
    assert_eq!(capture.backend_used(), Some("replay".to_string()));
    assert!(!capture.dead());
    let mut got = Vec::new();
    for _ in 0..10 {
        let batch = capture.get_units(Duration::from_millis(60));
        if batch.is_empty() {
            break;
        }
        got.extend(batch);
    }
    assert_eq!(got.len(), 2);
    let key = annexb(&[
        &[0x09, 0xf0],
        &[0x67, 0x42, 0x00, 0x1e],
        &[0x68, 0xce],
        &[0x65, 0x88, 0x84],
    ]);
    let delta = annexb(&[&[0x09, 0xf0], &[0x41, 0x9a]]);
    assert!(got[0].keyframe);
    assert_eq!(got[0].data, key);
    assert!(!got[1].keyframe);
    assert_eq!(got[1].data, delta);
    let stats = capture.stats();
    assert_eq!(stats.frames, 2);
    assert_eq!(stats.bytes, (key.len() + delta.len()) as u64);
    assert_eq!(stats.dropped, 0);
    capture.stop();
    assert_eq!(capture.backend_used(), None);
    assert!(capture.dead());
    assert!(capture.get_units(Duration::from_millis(10)).is_empty());
    // Counters survive stop and reset on the next start.
    assert_eq!(capture.stats().frames, 2);
    let restarted = capture.start().expect("restart");
    assert_eq!(restarted.backend, "replay");
    assert_eq!(capture.stats().frames, 0);
    assert_eq!(capture.stats().bytes, 0);
    capture.stop();
}

#[test]
fn replay_loops_and_emits_paced_units() {
    let stream = annexb(&[&[0x65, 0x88, 0x01]]);
    let config = ReplayConfig {
        fps: 1000,
        loop_playback: true,
        ..ReplayConfig::default()
    };
    let capture = ReplayCapture::from_bytes(&stream, 640, 360, config);
    assert_eq!(capture.unit_count(), 1);
    assert!(capture.has_keyframe());
    capture.start().expect("start");
    // Under pacing get_units returns as soon as the next frame is not due yet,
    // so call it repeatedly and check every unit is a full copy of the looped file.
    let mut stamps = Vec::new();
    for _ in 0..64 {
        let batch = capture.get_units(Duration::from_millis(100));
        assert!(!batch.is_empty(), "looping replay must keep emitting units");
        for emitted in &batch {
            assert!(emitted.keyframe);
            assert_eq!(emitted.data, stream);
            stamps.push(emitted.stamp_us);
        }
    }
    assert!(stamps.len() >= 64);
    for pair in stamps.windows(2) {
        assert!(pair[0] <= pair[1], "stamps must be non-decreasing");
    }
    assert!(capture.stats().frames >= 64);
    capture.stop();
}

#[test]
fn replay_single_pass_exhausts_when_not_looping() {
    let stream = annexb(&[&[0x65, 0x88, 0x01]]);
    let config = ReplayConfig {
        fps: 1000,
        loop_playback: false,
        ..ReplayConfig::default()
    };
    let capture = ReplayCapture::from_bytes(&stream, 640, 360, config);
    capture.start().expect("start");
    let mut got = 0usize;
    for _ in 0..5 {
        got += capture.get_units(Duration::from_millis(20)).len();
    }
    assert_eq!(got, 1);
    assert_eq!(capture.stats().frames, 1);
    let empty = capture.get_units(Duration::from_millis(15));
    assert!(empty.is_empty());
    capture.stop();
}

#[test]
fn replay_empty_input_fails_start_and_raw_bytes_is_one_unit() {
    let empty = ReplayCapture::from_bytes(&[], 640, 480, ReplayConfig::default());
    assert_eq!(empty.unit_count(), 0);
    assert!(!empty.has_keyframe());
    let error = empty.start().expect_err("empty replay must fail");
    assert!(
        error
            .to_string()
            .contains("replay capture has no access units"),
        "unexpected error: {error}"
    );
    let raw = ReplayCapture::from_bytes(b"not annex-b", 640, 480, ReplayConfig::default());
    assert_eq!(raw.unit_count(), 1);
    assert!(!raw.has_keyframe());
    raw.start().expect("raw bytes still start");
    raw.stop();
}

#[test]
fn replay_stall_after_and_die_after_report_flags() {
    let stream = replay_h264_stream();
    let stalled = ReplayCapture::from_bytes(
        &stream,
        640,
        480,
        ReplayConfig {
            fps: 1000,
            stall_after: Some(Duration::from_millis(30)),
            ..ReplayConfig::default()
        },
    );
    stalled.start().expect("start");
    thread::sleep(Duration::from_millis(70));
    assert!(stalled.stalled(Duration::from_secs(10)));
    assert!(!stalled.dead());
    stalled.stop();
    let dying = ReplayCapture::from_bytes(
        &stream,
        640,
        480,
        ReplayConfig {
            fps: 1000,
            die_after: Some(Duration::from_millis(30)),
            ..ReplayConfig::default()
        },
    );
    dying.start().expect("start");
    thread::sleep(Duration::from_millis(70));
    assert!(dying.dead());
    assert!(!dying.stalled(Duration::from_secs(10)));
    assert!(dying.get_units(Duration::from_millis(5)).is_empty());
    dying.stop();
}

#[test]
fn replay_from_file_reads_stream_and_reports_io_errors() {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("dx-stage3-replay-{}.h264", std::process::id()));
    std::fs::write(&path, replay_h264_stream()).expect("write temp replay file");
    let capture =
        ReplayCapture::from_file(&path, 1920, 1080, ReplayConfig::default()).expect("from_file");
    assert_eq!(capture.unit_count(), 2);
    assert!(capture.has_keyframe());
    let _ = std::fs::remove_file(&path);
    let missing = Path::new("dx-stage3-verifier-missing-file.h264");
    let error = ReplayCapture::from_file(missing, 640, 480, ReplayConfig::default())
        .err()
        .expect("missing file must fail");
    assert!(
        error.to_string().contains("read replay file"),
        "unexpected error: {error}"
    );
}

// ---------------------------------------------------------------------------
// §3 capture trait defaults + watchdog
// ---------------------------------------------------------------------------

struct FakeCapture {
    dead: AtomicBool,
    stalled: AtomicBool,
    access_lost: AtomicBool,
}

impl FakeCapture {
    fn new() -> Self {
        Self {
            dead: AtomicBool::new(false),
            stalled: AtomicBool::new(false),
            access_lost: AtomicBool::new(false),
        }
    }

    fn dead() -> Self {
        let capture = Self::new();
        capture.dead.store(true, Ordering::SeqCst);
        capture
    }

    fn stalled() -> Self {
        let capture = Self::new();
        capture.stalled.store(true, Ordering::SeqCst);
        capture
    }

    fn access_lost_and_stalled() -> Self {
        let capture = Self::stalled();
        capture.access_lost.store(true, Ordering::SeqCst);
        capture
    }
}

impl CaptureSource for FakeCapture {
    fn start(&self) -> dx_core::Result<CaptureStarted> {
        Ok(CaptureStarted {
            backend: "fake".to_string(),
            width: 16,
            height: 16,
        })
    }

    fn get_units(&self, _timeout: Duration) -> Vec<AccessUnit> {
        Vec::new()
    }

    fn request_idr(&self) -> bool {
        false
    }

    fn dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    fn stalled(&self, _limit: Duration) -> bool {
        self.stalled.load(Ordering::SeqCst)
    }

    fn access_lost(&self) -> bool {
        self.access_lost.load(Ordering::SeqCst)
    }

    fn stats(&self) -> CaptureStats {
        CaptureStats::default()
    }

    fn backend_used(&self) -> Option<String> {
        None
    }

    fn stop(&self) {}
}

#[test]
fn watchdog_healthy_waiting_and_stalled_decisions() {
    let mut watchdog = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
    assert_eq!(watchdog.stall_limit(), Duration::from_secs(3));
    assert_eq!(watchdog.recover_wait(), Duration::from_secs(4));
    let healthy = FakeCapture::new();
    let stalled = FakeCapture::stalled();
    assert_eq!(watchdog.check(500, None), WatchdogDecision::Waiting);
    assert_eq!(
        watchdog.check(600, Some(&healthy)),
        WatchdogDecision::Healthy
    );
    assert_eq!(watchdog.tries(), 0);
    assert_eq!(
        watchdog.check(700, Some(&stalled)),
        WatchdogDecision::Lost {
            reason: "采集卡住（3 秒没有画面）".to_string(),
            attempt: true,
            quiet: false,
            hint: None,
        }
    );
    assert_eq!(watchdog.tries(), 1);
    assert_eq!(watchdog.last_recover_ms(), Some(700));
    // Throttled until recover_wait (4 s) elapsed; tries are preserved.
    assert_eq!(
        watchdog.check(1000, Some(&stalled)),
        WatchdogDecision::Waiting
    );
    assert_eq!(watchdog.tries(), 1);
    assert_eq!(watchdog.check(4700, None), WatchdogDecision::Waiting);
    let second = watchdog.check(4700, Some(&stalled));
    assert_eq!(
        second,
        WatchdogDecision::Lost {
            reason: "采集卡住（3 秒没有画面）".to_string(),
            attempt: true,
            quiet: true,
            hint: None,
        }
    );
    assert_eq!(watchdog.tries(), 2);
    assert_eq!(watchdog.last_recover_ms(), Some(4700));
    // Every sixth attempt is loud again.
    for (index, quiet) in [(3u32, true), (4, true), (5, true), (6, false)] {
        let now = 4700 + u64::from(index - 1) * 4000;
        let decision = watchdog.check(now, Some(&stalled));
        assert_eq!(
            decision,
            WatchdogDecision::Lost {
                reason: "采集卡住（3 秒没有画面）".to_string(),
                attempt: true,
                quiet,
                hint: None,
            },
            "attempt {index}"
        );
        assert_eq!(watchdog.tries(), index);
    }
    watchdog.on_recovered();
    assert_eq!(watchdog.tries(), 0);
    assert_eq!(
        watchdog.check(30_000, Some(&healthy)),
        WatchdogDecision::Healthy
    );
}

#[test]
fn watchdog_dead_reason_and_access_lost_hint() {
    let mut watchdog = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
    let dead = FakeCapture::dead();
    let decision = watchdog.check(100, Some(&dead));
    assert_eq!(
        decision,
        WatchdogDecision::Lost {
            reason: DEAD_REASON.to_string(),
            attempt: true,
            quiet: false,
            hint: None,
        }
    );
    assert_eq!(DEAD_REASON, "采集进程已退出");
    let mut watchdog = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
    let lost = FakeCapture::access_lost_and_stalled();
    let decision = watchdog.check(100, Some(&lost));
    assert_eq!(
        decision,
        WatchdogDecision::Lost {
            reason: "采集卡住（3 秒没有画面）".to_string(),
            attempt: true,
            quiet: false,
            hint: Some(ACCESS_LOST_HINT.to_string()),
        }
    );
    assert!(ACCESS_LOST_HINT.contains("887a0026"));
    assert!(matches!(
        watchdog.check(5000, Some(&lost)),
        WatchdogDecision::Lost {
            attempt: true,
            quiet: true,
            ..
        }
    ));
    let healthy = FakeCapture::new();
    let mut clean = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
    assert_eq!(clean.check(1, Some(&healthy)), WatchdogDecision::Healthy);
}

#[test]
fn watchdog_begin_attempt_respects_throttle() {
    let mut watchdog = Watchdog::new(Duration::from_secs(3), Duration::from_secs(4));
    assert_eq!(watchdog.begin_attempt(1000), Some(false));
    assert_eq!(watchdog.tries(), 1);
    assert_eq!(watchdog.last_recover_ms(), Some(1000));
    assert_eq!(watchdog.begin_attempt(2000), None);
    assert_eq!(watchdog.tries(), 1);
    assert_eq!(watchdog.begin_attempt(4999), None);
    assert_eq!(watchdog.begin_attempt(5000), Some(true));
    assert_eq!(watchdog.tries(), 2);
    assert_eq!(watchdog.last_recover_ms(), Some(5000));
}

// ---------------------------------------------------------------------------
// §3 stats tracker
// ---------------------------------------------------------------------------

fn capture(frames: u64, bytes: u64) -> CaptureStats {
    CaptureStats {
        frames,
        bytes,
        dropped: 0,
    }
}

fn reported_state(recv_fps: i64, shown_fps: i64, latency_ms: i64, at_ms: u64) -> UplinkState {
    UplinkState {
        client_hz: 120,
        client_portrait: None,
        keyframe_requests: 0,
        stats: Some(UplinkStats {
            recv_fps,
            shown_fps,
            kbps: 40_000,
            latency_ms,
        }),
        stats_at_ms: Some(at_ms),
        logs: Vec::new(),
    }
}

#[test]
fn stats_tracker_rates_throttle_and_report_lines() {
    let server_stats = dx_session::server::ServerStats::default();
    let mut tracker = StatsTracker::with_timings(
        0,
        Duration::from_secs(10),
        Duration::from_secs(12),
        Duration::from_secs(20),
    );
    assert_eq!(tracker.last_line(), None);
    // Throttled: less than 750 ms since the last sample does nothing.
    assert!(tracker
        .sample(500, Some(capture(60, 5_000_000)), &server_stats, None, 60)
        .is_none());
    assert_eq!(tracker.fps(), 0.0);
    // First allowed sample at 1 s refreshes rates but is inside the quiet window.
    assert!(tracker
        .sample(1000, Some(capture(60, 5_000_000)), &server_stats, None, 60)
        .is_none());
    approx(tracker.fps(), 60.0);
    approx(tracker.mbps(), 40.0);
    assert_eq!(tracker.last_line(), None);
    // At 12 s a full 11 s window: (720-60)/11 = 60 fps, 55 MB * 8 / 11 s = 40 Mbps.
    let sample = tracker
        .sample(
            12_000,
            Some(capture(720, 60_000_000)),
            &server_stats,
            None,
            60,
        )
        .expect("first stats line at quiet boundary");
    assert_eq!(sample.key, "手机没回报");
    approx(sample.fps, 60.0);
    approx(sample.mbps, 40.0);
    assert_eq!(
        sample.line,
        "采集 60 fps · 发送 40.0 Mbps · 手机暂无回报（1.8.4 之前的 App 不会回话）"
    );
    assert_eq!(tracker.last_line(), Some(sample.line.as_str()));
    // Same numbers 1 s later: key did not move and every (10 s) not elapsed.
    assert!(tracker
        .sample(
            13_000,
            Some(capture(780, 65_000_000)),
            &server_stats,
            None,
            60
        )
        .is_none());
    // 10 s after the last line with no new frames: fps drops to 0 -> key moved.
    let idle = tracker
        .sample(
            22_000,
            Some(capture(780, 65_000_000)),
            &server_stats,
            None,
            60,
        )
        .expect("drop to zero must be reported");
    assert_eq!(
        idle.line,
        "采集 0 fps · 发送 0.0 Mbps · 手机暂无回报（1.8.4 之前的 App 不会回话）"
    );
    // With fresh phone stats the line switches to the reported variant.
    let phone = reported_state(60, 55, 12, 32_000);
    let line = tracker
        .sample(
            33_000,
            Some(capture(780, 65_000_000)),
            &server_stats,
            Some(&phone),
            60,
        )
        .expect("first reported line");
    assert_eq!(line.key, "手机有回报");
    assert_eq!(
        line.line,
        "采集 0 fps · 发送 0.0 Mbps · 手机 收 60 fps / 显示 55 fps · 12 ms"
    );
    // Throttle still applies.
    assert!(tracker
        .sample(
            33_500,
            Some(capture(780, 65_000_000)),
            &server_stats,
            Some(&phone),
            60
        )
        .is_none());
    // Stale phone stats (age >= 6 s) fall back to the no-report variant.
    let stale = tracker
        .sample(
            43_000,
            Some(capture(780, 65_000_000)),
            &server_stats,
            Some(&phone),
            60,
        )
        .expect("stale phone stats must switch back");
    assert_eq!(stale.key, "手机没回报");
    assert!(stale
        .line
        .ends_with("手机暂无回报（1.8.4 之前的 App 不会回话）"));
    // reset clears rates, fingerprint and last line.
    tracker.reset(50_000);
    approx(tracker.fps(), 0.0);
    assert_eq!(tracker.last_line(), None);
    tracker.record(52_000, Some(capture(120, 10_000_000)));
    approx(tracker.fps(), 60.0);
    approx(tracker.mbps(), 40.0);
    assert!(tracker
        .sample(
            52_000,
            Some(capture(120, 10_000_000)),
            &server_stats,
            None,
            60
        )
        .is_none());
}

#[test]
fn stats_tracker_suppresses_low_shown_fps_until_late() {
    let server_stats = dx_session::server::ServerStats::default();
    let mut tracker = StatsTracker::with_timings(
        0,
        Duration::from_secs(1),
        Duration::from_secs(1),
        Duration::from_secs(5),
    );
    // shown 30 < 0.6 * 60 before STATS_LATE (5 s) -> suppressed entirely.
    let early_phone = reported_state(60, 30, 5, 1500);
    assert!(tracker
        .sample(
            2000,
            Some(capture(120, 5_000_000)),
            &server_stats,
            Some(&early_phone),
            60
        )
        .is_none());
    approx(tracker.fps(), 60.0);
    // After late elapsed the low report is emitted.
    let late_phone = reported_state(60, 30, 5, 5500);
    let sample = tracker
        .sample(
            6000,
            Some(capture(360, 15_000_000)),
            &server_stats,
            Some(&late_phone),
            60,
        )
        .expect("report after late window");
    assert_eq!(
        sample.line,
        "采集 60 fps · 发送 20.0 Mbps · 手机 收 60 fps / 显示 30 fps · 5 ms"
    );
    assert_eq!(sample.key, "手机有回报");
    // A stream_fps of 0 uses the 1.0 fallback reference, so shown 30 is not suppressed.
    let mut other = StatsTracker::with_timings(
        0,
        Duration::from_secs(1),
        Duration::from_secs(1),
        Duration::from_secs(5),
    );
    let phone = reported_state(60, 30, 5, 1500);
    assert!(other
        .sample(
            2000,
            Some(capture(120, 5_000_000)),
            &server_stats,
            Some(&phone),
            0
        )
        .is_some());
}

#[test]
fn stats_tracker_negative_deltas_clamp_and_none_capture_keeps_rates() {
    let server_stats = dx_session::server::ServerStats::default();
    let mut tracker = StatsTracker::new(0);
    tracker.record(2000, Some(capture(100, 1_000_000)));
    approx(tracker.fps(), 50.0);
    approx(tracker.mbps(), 4.0);
    // Capture restart: counters went backwards -> zero, not negative.
    tracker.record(3000, Some(capture(50, 500_000)));
    approx(tracker.fps(), 0.0);
    approx(tracker.mbps(), 0.0);
    // No capture: rates keep the previous value.
    tracker.record(4000, Some(capture(75, 1_500_000)));
    approx(tracker.fps(), 25.0);
    approx(tracker.mbps(), 8.0);
    tracker.record(5000, None);
    approx(tracker.fps(), 25.0);
    approx(tracker.mbps(), 8.0);
    let _ = server_stats;
}

// ---------------------------------------------------------------------------
// §3 keep_link
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum LinkReply {
    Absent,
    Repaired,
    Failed(&'static str),
}

struct FakeLink {
    replies: Mutex<VecDeque<LinkReply>>,
    calls: Mutex<Vec<u64>>,
    serial: Mutex<Option<String>>,
}

impl FakeLink {
    fn new(serial: Option<&str>, replies: Vec<LinkReply>) -> Self {
        Self {
            replies: Mutex::new(VecDeque::from(replies)),
            calls: Mutex::new(Vec::new()),
            serial: Mutex::new(serial.map(str::to_string)),
        }
    }

    fn calls(&self) -> Vec<u64> {
        self.calls.lock().unwrap().clone()
    }
}

impl LinkManager for FakeLink {
    fn repair(&self, now_ms: u64) -> dx_core::Result<Option<LinkRepair>> {
        self.calls.lock().unwrap().push(now_ms);
        let reply = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(LinkReply::Absent);
        match reply {
            LinkReply::Absent => Ok(None),
            LinkReply::Repaired => Ok(Some(LinkRepair {
                serial: self.serial.lock().unwrap().clone().unwrap_or_default(),
                mappings: vec![dx_session::HOST_PORT, dx_session::INPUT_PORT],
            })),
            LinkReply::Failed(message) => Err(dx_core::DxError::invalid(message)),
        }
    }

    fn current_serial(&self) -> Option<String> {
        self.serial.lock().unwrap().clone()
    }
}

#[test]
fn keep_link_disabled_never_repairs() {
    let logs = Logs::new();
    let mut link = KeepLink::new(false, Some("SER-1".to_string()), logs.sink.clone());
    let manager = FakeLink::new(Some("SER-1"), vec![LinkReply::Repaired; 4]);
    assert!(!link.enabled());
    assert_eq!(link.serial(), Some("SER-1"));
    for tick in 0..10u64 {
        link.tick(tick * 1000, false, &manager);
    }
    assert_eq!(manager.calls(), Vec::<u64>::new());
    assert_eq!(link.attempts(), 0);
    assert_eq!(link.repairs(), 0);
    assert!(!link.ever_client());
    assert!(!link.link_back());
    assert!(logs.snapshot().is_empty());
}

#[test]
fn keep_link_first_grace_repairs_and_back_interval() {
    let logs = Logs::new();
    let mut link = KeepLink::new(true, Some("SER-1".to_string()), logs.sink.clone());
    let manager = FakeLink::new(
        Some("SER-2"),
        vec![
            LinkReply::Repaired,
            LinkReply::Repaired,
            LinkReply::Absent,
            LinkReply::Failed("adb failed"),
            LinkReply::Repaired,
        ],
    );
    link.tick(1000, false, &manager);
    link.tick(2500, false, &manager);
    assert_eq!(link.attempts(), 0, "first grace is 3 s before any client");
    link.tick(4000, false, &manager);
    assert_eq!(link.attempts(), 1);
    assert_eq!(link.repairs(), 1);
    assert_eq!(link.serial(), Some("SER-2"));
    assert!(link.link_back());
    assert_eq!(logs.snapshot(), vec![LINK_BACK_FIRST_TEXT.to_string()]);
    // After the tunnel is back the retry interval is LINK_RETRY_BACK (6 s).
    link.tick(5000, false, &manager);
    link.tick(9999, false, &manager);
    assert_eq!(link.attempts(), 1);
    link.tick(10_000, false, &manager);
    assert_eq!(link.attempts(), 2);
    assert_eq!(link.repairs(), 2);
    assert_eq!(logs.snapshot(), vec![LINK_BACK_FIRST_TEXT.to_string()]);
    // Tunnel gone again -> link_back false; no log; back to LINK_RETRY (2 s).
    link.tick(11_000, false, &manager);
    link.tick(16_000, false, &manager);
    assert_eq!(link.attempts(), 3);
    assert!(!link.link_back());
    assert_eq!(logs.snapshot(), vec![LINK_BACK_FIRST_TEXT.to_string()]);
    link.tick(17_500, false, &manager);
    assert_eq!(link.attempts(), 3);
    link.tick(18_000, false, &manager);
    assert_eq!(link.attempts(), 4);
    assert!(logs.any_contains("  重新建立 adb 转发失败: invalid input: adb failed"));
    assert!(!link.link_back());
    link.tick(20_000, false, &manager);
    assert_eq!(link.attempts(), 5);
    assert_eq!(link.repairs(), 3);
    assert!(link.link_back());
    assert_eq!(logs.count_exact(LINK_BACK_FIRST_TEXT), 2);
    assert_eq!(manager.calls(), vec![4000, 10_000, 16_000, 18_000, 20_000]);
    // A phone connects while the link was gone: reconnect line, state reset.
    link.on_client_connected(Some("SER-9"));
    assert!(link.ever_client());
    assert_eq!(link.serial(), Some("SER-9"));
    assert!(!link.link_back());
    assert!(logs.has(LINK_RECONNECTED_TEXT));
    let calls_before = manager.calls().len();
    link.tick(21_000, true, &manager);
    assert_eq!(
        manager.calls().len(),
        calls_before,
        "connected ticks never repair"
    );
}

#[test]
fn keep_link_lost_notice_error_quiet_and_reconnect() {
    let logs = Logs::new();
    let mut link = KeepLink::new(true, Some("SER-1".to_string()), logs.sink.clone());
    let manager = FakeLink::new(
        Some("SER-A"),
        vec![
            LinkReply::Failed("boom"),
            LinkReply::Repaired,
            LinkReply::Failed("adb missing"),
            LinkReply::Absent,
            LinkReply::Failed("adb missing"),
        ],
    );
    link.on_client_connected(Some("SER-1"));
    assert!(link.ever_client());
    assert!(logs.snapshot().is_empty(), "clean connect logs nothing");
    link.tick(0, false, &manager);
    // 1 s after disconnect: no lost notice yet; first retry at 2 s cadence.
    link.tick(1000, false, &manager);
    assert!(!logs.has(LINK_LOST_TEXT));
    assert_eq!(link.attempts(), 1);
    assert!(logs.any_contains("  重新建立 adb 转发失败: invalid input: boom"));
    // 1.5 s after disconnect: lost notice exactly once.
    link.tick(1500, false, &manager);
    assert_eq!(logs.count_exact(LINK_LOST_TEXT), 1);
    assert_eq!(link.attempts(), 1, "2 s retry throttle still active");
    link.tick(2000, false, &manager);
    assert_eq!(link.attempts(), 1);
    // Retry at 3 s succeeds -> link back line, serial updated.
    link.tick(3000, false, &manager);
    assert_eq!(link.attempts(), 2);
    assert_eq!(link.repairs(), 1);
    assert!(link.link_back());
    assert_eq!(link.serial(), Some("SER-A"));
    assert_eq!(logs.count_exact(LINK_BACK_TEXT), 1);
    // Back state: retry interval becomes 6 s.
    link.tick(4000, false, &manager);
    assert_eq!(link.attempts(), 2);
    link.tick(9000, false, &manager);
    assert_eq!(link.attempts(), 3);
    // Failure while link_back is true stays quiet and keeps link_back.
    assert!(!logs.any_contains("adb missing"));
    assert!(link.link_back());
    link.tick(15_000, false, &manager);
    assert_eq!(link.attempts(), 4);
    assert!(!link.link_back(), "Ok(None) clears link_back");
    link.tick(17_000, false, &manager);
    assert_eq!(link.attempts(), 5);
    assert!(logs.any_contains("  重新建立 adb 转发失败: invalid input: adb missing"));
    link.on_client_connected(Some("SER-B"));
    assert_eq!(logs.count_exact(LINK_RECONNECTED_TEXT), 1);
    assert_eq!(link.serial(), Some("SER-B"));
    assert!(!link.link_back());
    assert_eq!(manager.calls(), vec![1000, 3000, 9000, 15_000, 17_000]);
    // Clean reconnect later logs nothing extra.
    link.on_client_connected(Some("SER-B"));
    assert_eq!(logs.count_exact(LINK_RECONNECTED_TEXT), 1);
    assert_eq!(logs.count_exact(LINK_LOST_TEXT), 1);
}

#[test]
fn keep_link_connected_tick_clears_gone_state() {
    let logs = Logs::new();
    let mut link = KeepLink::new(true, None, logs.sink.clone());
    let manager = FakeLink::new(Some("SER-1"), vec![LinkReply::Repaired; 3]);
    link.tick(1000, false, &manager);
    link.tick(2500, false, &manager);
    assert_eq!(link.attempts(), 0);
    // Phone connects before the first grace expired: gone timer resets.
    link.on_client_connected(Some("SER-1"));
    assert_eq!(link.serial(), Some("SER-1"));
    link.tick(3000, true, &manager);
    link.tick(4000, false, &manager);
    // Once a client was seen, the first retry happens on the next tick
    // (no first grace) and the lost notice fires 1.5 s after the disconnect.
    link.tick(5500, false, &manager);
    assert_eq!(link.attempts(), 1);
    assert!(link.link_back());
    assert!(logs.has(LINK_BACK_TEXT));
    assert_eq!(logs.count_exact(LINK_LOST_TEXT), 1);
    // Now link_back is true, so the retry interval is LINK_RETRY_BACK (6 s).
    link.tick(6000, false, &manager);
    assert_eq!(link.attempts(), 1);
    link.tick(11_500, false, &manager);
    assert_eq!(link.attempts(), 2);
    assert!(link.ever_client());
}

// ---------------------------------------------------------------------------
// §3 Session supervisor (SessionHandle / SessionConfig / SessionDeps)
// ---------------------------------------------------------------------------

fn session_config(port: u16) -> SessionConfig {
    let server = ServerConfig {
        port,
        ..ServerConfig::default()
    };
    SessionConfig {
        server,
        width: 640,
        height: 480,
        fps: 60,
        encoder: "h264_nvenc".to_string(),
        note: String::new(),
        match_phone: false,
        capture_boot_wait: Duration::ZERO,
        hello_grace: Duration::from_millis(200),
        stall_limit: Duration::from_millis(200),
        recover_wait: Duration::from_millis(150),
        stats_every: Duration::from_millis(100),
        stats_quiet: Duration::from_millis(50),
        stats_late: Duration::from_millis(500),
        link_first_grace: Duration::from_millis(50),
        link_retry: Duration::from_millis(60),
        link_retry_back: Duration::from_millis(120),
        keyframe_min_interval: Duration::from_millis(150),
        ..SessionConfig::default()
    }
}

fn spawn_session(
    config: SessionConfig,
    capture: Arc<dyn CaptureSource>,
    link: Option<Arc<dyn LinkManager>>,
    clock: Arc<dyn Clock>,
    logs: &Logs,
) -> SessionHandle {
    let deps = SessionDeps {
        capture,
        link,
        clock,
        log: logs.sink.clone(),
    };
    SessionHandle::spawn(config, deps).expect("spawn session handle")
}

fn replay_capture(fps: u32, loop_playback: bool) -> Arc<dyn CaptureSource> {
    Arc::new(ReplayCapture::from_bytes(
        &replay_h264_stream(),
        640,
        480,
        ReplayConfig {
            fps,
            loop_playback,
            ..ReplayConfig::default()
        },
    ))
}

fn system_clock() -> Arc<dyn Clock> {
    Arc::new(SystemClock)
}

fn phone_say(stream: &mut TcpStream, line: &str) {
    stream.write_all(line.as_bytes()).expect("write uplink");
    stream.write_all(&[10]).expect("write newline");
    stream.flush().expect("flush uplink");
}

fn stream_closed(stream: &mut TcpStream, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 512];
    loop {
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let remaining = deadline.saturating_duration_since(now);
        stream
            .set_read_timeout(Some(remaining.max(Duration::from_millis(1))))
            .expect("set_read_timeout");
        match stream.read(&mut buf) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                return false;
            }
            Err(_) => return true,
        }
    }
}

fn wait_snapshot(
    handle: &SessionHandle,
    timeout: Duration,
    pred: impl Fn(&SessionSnapshot) -> bool,
) -> SessionSnapshot {
    let deadline = Instant::now() + timeout;
    loop {
        let snap = handle.snapshot().expect("snapshot during wait");
        if pred(&snap) {
            return snap;
        }
        if Instant::now() >= deadline {
            panic!("condition not reached within {timeout:?}; last snapshot: {snap:?}");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

struct ScriptedCapture {
    size: Mutex<(u32, u32)>,
    dead: AtomicBool,
    stalled: AtomicBool,
    access_lost: AtomicBool,
    running: AtomicBool,
    error_tail: Mutex<String>,
    starts: AtomicUsize,
    stops: AtomicUsize,
    fail_next_starts: AtomicUsize,
    idr_ok: AtomicBool,
    idr_calls: AtomicUsize,
}

impl ScriptedCapture {
    fn new() -> Self {
        Self {
            size: Mutex::new((640, 480)),
            dead: AtomicBool::new(false),
            stalled: AtomicBool::new(false),
            access_lost: AtomicBool::new(false),
            running: AtomicBool::new(false),
            error_tail: Mutex::new(String::new()),
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
            fail_next_starts: AtomicUsize::new(0),
            idr_ok: AtomicBool::new(false),
            idr_calls: AtomicUsize::new(0),
        }
    }

    fn allow_idr(&self) {
        self.idr_ok.store(true, Ordering::SeqCst);
    }

    fn fail_next_starts(&self, count: usize) {
        self.fail_next_starts.store(count, Ordering::SeqCst);
    }

    fn mark_dead(&self) {
        self.dead.store(true, Ordering::SeqCst);
    }

    fn set_size(&self, width: u32, height: u32) {
        *self.size.lock().unwrap() = (width, height);
    }

    fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }

    fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }

    fn idr_calls(&self) -> usize {
        self.idr_calls.load(Ordering::SeqCst)
    }
}

impl CaptureSource for ScriptedCapture {
    fn start(&self) -> dx_core::Result<CaptureStarted> {
        let remaining = self.fail_next_starts.load(Ordering::SeqCst);
        if remaining > 0 {
            self.fail_next_starts.fetch_sub(1, Ordering::SeqCst);
            return Err(dx_core::DxError::invalid("scripted capture start failure"));
        }
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        self.dead.store(false, Ordering::SeqCst);
        self.stalled.store(false, Ordering::SeqCst);
        let (width, height) = *self.size.lock().unwrap();
        Ok(CaptureStarted {
            backend: "fake".to_string(),
            width,
            height,
        })
    }

    fn get_units(&self, timeout: Duration) -> Vec<AccessUnit> {
        let wait = timeout.min(Duration::from_millis(10));
        if !wait.is_zero() {
            thread::sleep(wait);
        }
        Vec::new()
    }

    fn request_idr(&self) -> bool {
        self.idr_calls.fetch_add(1, Ordering::SeqCst);
        self.idr_ok.load(Ordering::SeqCst)
    }

    fn dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    fn stalled(&self, _limit: Duration) -> bool {
        self.stalled.load(Ordering::SeqCst)
    }

    fn access_lost(&self) -> bool {
        self.access_lost.load(Ordering::SeqCst)
    }

    fn error_tail(&self) -> String {
        self.error_tail.lock().unwrap().clone()
    }

    fn stats(&self) -> CaptureStats {
        CaptureStats::default()
    }

    fn backend_used(&self) -> Option<String> {
        if self.running.load(Ordering::SeqCst) {
            Some("fake".to_string())
        } else {
            None
        }
    }

    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
    }
}

#[test]
fn session_lifecycle_spawn_start_stop_and_events() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.note = "NVENC VBR Q20 · 40Mbps".to_string();
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let before = handle.snapshot().expect("snapshot before start");
    assert_eq!(before.state, SessionState::Idle);
    assert_eq!(before.port, 0);
    assert_eq!(before.started_ms, None);
    assert_eq!(before.uptime_ms, None);
    assert!(!before.capture.active);
    assert!(!before.client.connected);
    assert!(before.events.is_empty());
    assert!(before.stop.is_none());

    let started = handle.start(Duration::from_secs(3)).expect("start");
    assert_eq!(started.state, SessionState::Listening);
    assert_ne!(started.port, 0);
    let listen_line = format!("监听 127.0.0.1:{}，等待手机连接…", started.port);
    assert!(logs.has(&listen_line), "logs: {:?}", logs.snapshot());
    assert!(
        wait_until(Duration::from_secs(2), || {
            handle
                .snapshot()
                .map(|snapshot| snapshot.capture.active)
                .unwrap_or(false)
        }),
        "capture never started"
    );
    let running = handle.snapshot().expect("snapshot running");
    assert_eq!(running.state, SessionState::Listening);
    assert_eq!(running.port, started.port);
    assert_eq!(running.started_ms, Some(started.started_ms));
    assert!(running.uptime_ms.is_some());
    assert!(running.capture.active);
    assert_eq!(running.capture.backend.as_deref(), Some("replay"));
    assert_eq!(running.capture.width, 640);
    assert_eq!(running.capture.height, 480);
    assert_eq!(running.capture.fps, 60);
    assert_eq!(running.events.len(), 3, "events: {:?}", running.events);
    for (index, event) in running.events.iter().enumerate() {
        assert_eq!(event.seq, (index + 1) as u64);
    }
    assert_eq!(
        running.events[0].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Idle,
            to: SessionState::Starting,
        }
    );
    assert_eq!(
        running.events[1].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Starting,
            to: SessionState::Listening,
        }
    );
    assert_eq!(
        running.events[2].kind,
        SessionEventKind::CaptureStarted {
            backend: "replay".to_string(),
            width: 640,
            height: 480,
            fps: 60,
        }
    );
    assert!(logs.has("编码器 h264_nvenc / 采集 replay"));

    let stop = handle.stop(Duration::from_secs(3)).expect("stop");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
    assert!(stop.elapsed_ms < 1000, "stop took {} ms", stop.elapsed_ms);
    let stopped = handle.snapshot().expect("snapshot stopped");
    assert_eq!(stopped.state, SessionState::Stopped);
    assert!(!stopped.client.connected);
    assert!(!stopped.capture.active);
    assert_eq!(stopped.stop, Some(stop.clone()));
    assert!(logs.has("会话已停止"));
    let kinds: Vec<SessionEventKind> = stopped
        .events
        .iter()
        .map(|event| event.kind.clone())
        .collect();
    let stopping_at = kinds
        .iter()
        .position(|kind| *kind == SessionEventKind::Stopping)
        .expect("Stopping event");
    assert!(stopping_at >= 1, "events: {kinds:?}");
    assert_eq!(kinds.len(), stopping_at + 3, "events: {kinds:?}");
    assert_eq!(
        kinds[stopping_at - 1],
        SessionEventKind::StateChanged {
            from: SessionState::Listening,
            to: SessionState::Stopping,
        }
    );
    assert_eq!(
        kinds[stopping_at + 1],
        SessionEventKind::StateChanged {
            from: SessionState::Stopping,
            to: SessionState::Stopped,
        }
    );
    assert_eq!(kinds[stopping_at + 2], SessionEventKind::Stopped);
    for pair in stopped.events.windows(2) {
        assert_eq!(
            pair[1].seq,
            pair[0].seq + 1,
            "event seq gap: {:?}",
            stopped.events
        );
    }
    let again = handle.stop(Duration::from_secs(1)).expect("second stop");
    assert!(again.already_stopped);
    assert_eq!(again.state, SessionState::Stopped);
    assert_eq!(again.elapsed_ms, 0);
    let report = handle.shutdown(Duration::from_secs(2)).expect("shutdown");
    assert!(report.already_stopped);
    assert_eq!(report.state, SessionState::Stopped);
}

#[test]
fn session_stop_before_start_is_already_stopped() {
    let logs = Logs::new();
    let handle = spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let idle = handle.snapshot().expect("idle snapshot");
    assert_eq!(idle.state, SessionState::Idle);
    let report = handle.stop(Duration::from_secs(1)).expect("stop idle");
    assert!(report.already_stopped);
    assert_eq!(report.state, SessionState::Idle);
    assert_eq!(report.elapsed_ms, 0);
    assert_eq!(report.server_stop_ms, 0);
    assert_eq!(report.capture_stop_ms, 0);
    assert!(logs.snapshot().is_empty());
    let after = handle.snapshot().expect("snapshot after idle stop");
    assert_eq!(after.state, SessionState::Idle);
    assert_eq!(after.stop, Some(report));
    assert!(after.events.is_empty());

    let started = handle
        .start(Duration::from_secs(3))
        .expect("start after idle stop");
    assert_eq!(started.state, SessionState::Listening);
    let stop = handle.stop(Duration::from_secs(3)).expect("stop running");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
    let report = handle.shutdown(Duration::from_secs(2)).expect("shutdown");
    assert!(report.already_stopped);
    assert_eq!(report.state, SessionState::Stopped);
}

#[test]
fn session_loopback_handshake_streams_frames_and_uplink() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.fps = 30;
    config.note = "NVENC VBR Q20 · 40Mbps".to_string();
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let started = handle.start(Duration::from_secs(3)).expect("start");
    let port = started.port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 120");
    let (raw, header) = read_header(&mut phone, Duration::from_secs(3));
    assert_eq!(header.width, 640);
    assert_eq!(header.height, 480);
    assert_eq!(header.fps, 30);
    assert_eq!(header.note, "NVENC VBR Q20 · 40Mbps");
    assert!(header.host_now_us > 0);
    assert_eq!(raw.len(), 25 + header.note.len());
    assert_eq!(VideoHeader::decode(&raw).expect("decode header"), header);
    let (stamp, payload) = read_frame(&mut phone, Duration::from_secs(3));
    assert!(stamp > 0);
    assert_eq!(&payload[..4], &[0, 0, 0, 1]);

    let streaming = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.client.hz == 120
            && snapshot.state == SessionState::Streaming
    });
    assert!(streaming.ever_client);
    assert_eq!(streaming.clients_total, 1);
    assert_eq!(streaming.reconnects, 0);
    assert_eq!(streaming.capture.fps, 30);
    let addr = streaming.client.addr.clone().expect("client addr");
    assert!(addr.starts_with("127.0.0.1:"), "addr: {addr}");
    assert!(streaming.server_stats.sent >= 1);
    assert!(streaming.server_stats.bytes > 0);
    assert_eq!(streaming.server_stats.clients, 1);
    assert!(logs.has(&format!("手机已连接: {addr}")));
    assert!(logs.has("手机面板刷新率 120Hz"));
    let kinds: Vec<SessionEventKind> = streaming
        .events
        .iter()
        .map(|event| event.kind.clone())
        .collect();
    assert!(kinds.contains(&SessionEventKind::ClientConnected {
        addr: addr.clone(),
        hz: 120,
    }));
    assert!(kinds.contains(&SessionEventKind::StateChanged {
        from: SessionState::Listening,
        to: SessionState::Streaming,
    }));

    phone_say(&mut phone, "DXU1 30 29 1000 12");
    phone_say(&mut phone, "DXP1 1");
    phone_say(&mut phone, "DXL1 hello from phone");
    phone_say(&mut phone, "DXK1");
    let uplinked = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.portrait == Some(true)
            && snapshot.client.stats.is_some()
            && snapshot.client.keyframe_requests == 1
    });
    assert_eq!(
        uplinked.client.stats,
        Some(UplinkStats {
            recv_fps: 30,
            shown_fps: 29,
            kbps: 1000,
            latency_ms: 12,
        })
    );
    assert!(uplinked.client.stats_age_ms.is_some());
    assert_eq!(uplinked.keyframe_requests, 0);
    assert!(!uplinked
        .events
        .iter()
        .any(|event| matches!(event.kind, SessionEventKind::KeyframeRequested)));
    assert!(!logs.has("手机请求关键帧，已让编码器补一帧"));
    assert!(logs.has("手机方向: 竖屏"));
    assert!(logs.has("手机: hello from phone"));

    drop(phone);
    let listening = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Listening && !snapshot.client.connected
    });
    assert_eq!(listening.clients_total, 1);
    let kinds: Vec<SessionEventKind> = listening
        .events
        .iter()
        .map(|event| event.kind.clone())
        .collect();
    assert!(kinds.contains(&SessionEventKind::ClientDisconnected));
    assert!(kinds.contains(&SessionEventKind::StateChanged {
        from: SessionState::Streaming,
        to: SessionState::Listening,
    }));
    let stop = handle.stop(Duration::from_secs(3)).expect("stop");
    assert!(!stop.already_stopped);
    let shutdown = handle.shutdown(Duration::from_secs(2)).expect("shutdown");
    assert!(shutdown.already_stopped);
}

#[test]
fn session_clean_disconnect_and_reconnect_counts_and_fps() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.fps = 120;
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active
            && snapshot.capture.fps == 120
            && snapshot.state == SessionState::Listening
    });

    let mut phone1 = connect(port);
    phone_say(&mut phone1, "DXH1 60");
    let (_, header1) = read_header(&mut phone1, Duration::from_secs(3));
    assert_eq!(header1.fps, 60);
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.client.hz == 60
            && snapshot.capture.fps == 60
            && snapshot.state == SessionState::Streaming
    });
    assert!(logs.has("编码帧率 120 → 60 fps（对齐手机面板 60Hz）"));
    drop(phone1);
    let after_first = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        !snapshot.client.connected && snapshot.state == SessionState::Listening
    });
    assert_eq!(after_first.clients_total, 1);
    assert_eq!(after_first.reconnects, 0);
    assert!(after_first.ever_client);
    assert!(!logs.has("上一路连接已断开，接受新连接"));

    let mut phone2 = connect(port);
    phone_say(&mut phone2, "DXH1 90");
    let (_, header2) = read_header(&mut phone2, Duration::from_secs(3));
    assert_eq!(header2.fps, 90);
    let second = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.client.hz == 90
            && snapshot.capture.fps == 90
            && snapshot.state == SessionState::Streaming
            && snapshot.clients_total == 2
            && snapshot.reconnects == 1
    });
    assert_eq!(second.clients_total, 2);
    assert_eq!(second.reconnects, 1);
    assert!(logs.has("编码帧率 60 → 90 fps（对齐手机面板 90Hz）"));
    let hz_events: Vec<u32> = second
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            SessionEventKind::ClientConnected { hz, .. } => Some(*hz),
            _ => None,
        })
        .collect();
    assert_eq!(hz_events, vec![60, 90]);
    let disconnects = second
        .events
        .iter()
        .filter(|event| matches!(event.kind, SessionEventKind::ClientDisconnected))
        .count();
    assert_eq!(disconnects, 1);
    drop(phone2);
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_live_replacement_closes_old_phone_and_logs() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.fps = 120;
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active
            && snapshot.capture.fps == 120
            && snapshot.state == SessionState::Listening
    });

    let mut phone1 = connect(port);
    phone_say(&mut phone1, "DXH1 60");
    let (_, header1) = read_header(&mut phone1, Duration::from_secs(3));
    assert_eq!(header1.fps, 60);
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.client.hz == 60
            && snapshot.state == SessionState::Streaming
    });

    let mut phone2 = connect(port);
    phone_say(&mut phone2, "DXH1 90");
    let (_, header2) = read_header(&mut phone2, Duration::from_secs(3));
    assert_eq!(header2.fps, 90);
    let replaced = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.client.hz == 90
            && snapshot.clients_total == 2
            && snapshot.reconnects == 1
            && snapshot.state == SessionState::Streaming
    });
    assert_eq!(replaced.reconnects, 1);
    assert_eq!(logs.count_exact("上一路连接已断开，接受新连接"), 1);
    let connected_logs = logs
        .snapshot()
        .into_iter()
        .filter(|line| line.starts_with("手机已连接: "))
        .count();
    assert_eq!(connected_logs, 2);
    let hz_events: Vec<u32> = replaced
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            SessionEventKind::ClientConnected { hz, .. } => Some(*hz),
            _ => None,
        })
        .collect();
    assert_eq!(hz_events, vec![60, 90]);
    assert!(
        stream_closed(&mut phone1, Duration::from_secs(3)),
        "old phone should be closed"
    );
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_late_hello_updates_panel_rate_and_fps() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.server.hello_timeout = Duration::from_millis(120);
    config.server.hello_late = Duration::from_millis(1500);
    config.server.uplink_poll = Duration::from_millis(40);
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;

    let mut phone = connect(port);
    let (_, header) = read_header(&mut phone, Duration::from_secs(3));
    assert_eq!(header.fps, 60);
    let linked = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected && snapshot.state == SessionState::Streaming
    });
    assert_eq!(linked.client.hz, 0);
    assert!(linked
        .events
        .iter()
        .any(|event| matches!(&event.kind, SessionEventKind::ClientConnected { hz: 0, .. })));
    assert!(!logs
        .snapshot()
        .iter()
        .any(|line| line.starts_with("手机面板刷新率")));
    phone_say(&mut phone, "DXH1 45");
    let updated = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.hz == 45 && snapshot.capture.fps == 45
    });
    assert_eq!(updated.state, SessionState::Streaming);
    assert!(logs.has("手机面板刷新率 45Hz（握手之后才到）"));
    assert!(logs.has("编码帧率 60 → 45 fps（对齐手机面板 45Hz）"));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_orientation_hint_logged_once_when_match_phone_enabled() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.match_phone = true;
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;

    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    phone_say(&mut phone, "DXP1 1");
    let expected = "手机现在是竖屏，虚拟屏是横屏；点「停止」再「开始投屏」就按手机的方向重排";
    let hinted = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.events.iter().any(|event| {
            matches!(&event.kind, SessionEventKind::OrientationHint { text } if text == expected)
        })
    });
    assert_eq!(hinted.client.portrait, Some(true));
    assert_eq!(logs.count_exact(expected), 1);
    phone_say(&mut phone, "DXP1 0");
    phone_say(&mut phone, "DXP1 1");
    phone_say(&mut phone, "DXP1 1");
    assert!(
        wait_until(Duration::from_secs(2), || {
            logs.has("手机方向: 横屏") && logs.has("手机方向: 竖屏")
        }),
        "logs: {:?}",
        logs.snapshot()
    );
    thread::sleep(Duration::from_millis(150));
    let later = handle.snapshot().expect("snapshot");
    let hints = later
        .events
        .iter()
        .filter(|event| matches!(event.kind, SessionEventKind::OrientationHint { .. }))
        .count();
    assert_eq!(hints, 1);
    assert_eq!(later.client.portrait, Some(true));
    assert_eq!(logs.count_exact(expected), 1);
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_orientation_hint_disabled_by_match_phone_false() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.match_phone = false;
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    phone_say(&mut phone, "DXP1 1");
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.portrait == Some(true)
    });
    thread::sleep(Duration::from_millis(150));
    let later = handle.snapshot().expect("snapshot");
    assert_eq!(later.client.portrait, Some(true));
    assert!(!later
        .events
        .iter()
        .any(|event| matches!(event.kind, SessionEventKind::OrientationHint { .. })));
    assert!(!logs.snapshot().iter().any(|line| line.contains("手机现在")));
    assert!(logs.has("手机方向: 竖屏"));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_keyframe_requests_are_all_forwarded_and_log_is_throttled() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.keyframe_min_interval = Duration::from_millis(600);
    let capture = Arc::new(ScriptedCapture::new());
    capture.allow_idr();
    let source: Arc<dyn CaptureSource> = capture.clone();
    let handle = spawn_session(config, source, None, system_clock(), &logs);
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active && snapshot.state == SessionState::Listening
    });
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Streaming
    });
    phone_say(&mut phone, "DXK1");
    let first = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.keyframe_requests == 1
    });
    assert_eq!(first.client.keyframe_requests, 1);
    assert_eq!(capture.idr_calls(), 1);
    assert!(logs.has("手机请求关键帧，已让编码器补一帧"));
    assert_eq!(
        first
            .events
            .iter()
            .filter(|event| matches!(event.kind, SessionEventKind::KeyframeRequested))
            .count(),
        1
    );
    // A second DXK1 inside the log window still reaches the encoder: the old
    // APK asks once and never retries, so dropping it can freeze the picture.
    phone_say(&mut phone, "DXK1");
    let second = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.keyframe_requests == 2
    });
    assert_eq!(second.client.keyframe_requests, 2);
    assert_eq!(capture.idr_calls(), 2);
    assert_eq!(logs.count_exact("手机请求关键帧，已让编码器补一帧"), 1);
    assert_eq!(
        second
            .events
            .iter()
            .filter(|event| matches!(event.kind, SessionEventKind::KeyframeRequested))
            .count(),
        1
    );
    // Once the window elapses the next request logs (and records an event) again.
    thread::sleep(Duration::from_millis(650));
    phone_say(&mut phone, "DXK1");
    let third = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.keyframe_requests == 3
    });
    assert_eq!(third.client.keyframe_requests, 3);
    assert_eq!(capture.idr_calls(), 3);
    assert_eq!(logs.count_exact("手机请求关键帧，已让编码器补一帧"), 2);
    assert_eq!(
        third
            .events
            .iter()
            .filter(|event| matches!(event.kind, SessionEventKind::KeyframeRequested))
            .count(),
        2
    );
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_keep_link_repairs_and_logs_through_session() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.link_first_grace = Duration::from_millis(30);
    config.link_retry = Duration::from_millis(40);
    config.link_retry_back = Duration::from_millis(60);
    let link = Arc::new(FakeLink::new(Some("SER-1"), vec![LinkReply::Repaired; 200]));
    let manager: Arc<dyn LinkManager> = link.clone();
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        Some(manager),
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    let repaired = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.link.enabled && snapshot.link.repairs >= 1 && snapshot.link.attempts >= 1
    });
    assert_eq!(repaired.link.serial.as_deref(), Some("SER-1"));
    assert!(repaired.link.link_back);
    assert!(!link.calls().is_empty());
    assert!(logs.has(LINK_BACK_FIRST_TEXT));
    assert_eq!(logs.count_exact(LINK_BACK_FIRST_TEXT), 1);
    assert!(repaired.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::LinkRepair { ok: true, serial } if serial.as_deref() == Some("SER-1")
    )));

    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected && snapshot.state == SessionState::Streaming
    });
    assert!(
        wait_until(Duration::from_secs(3), || logs.has(LINK_RECONNECTED_TEXT)),
        "logs: {:?}",
        logs.snapshot()
    );
    assert_eq!(logs.count_exact(LINK_RECONNECTED_TEXT), 1);

    drop(phone);
    assert!(
        wait_until(Duration::from_secs(4), || logs.has(LINK_LOST_TEXT)),
        "logs: {:?}",
        logs.snapshot()
    );
    assert!(
        wait_until(Duration::from_secs(3), || logs.has(LINK_BACK_TEXT)),
        "logs: {:?}",
        logs.snapshot()
    );
    assert_eq!(logs.count_exact(LINK_LOST_TEXT), 1);
    let mut phone2 = connect(port);
    phone_say(&mut phone2, "DXH1 60");
    let _ = read_header(&mut phone2, Duration::from_secs(3));
    assert!(
        wait_until(Duration::from_secs(3), || {
            logs.count_exact(LINK_RECONNECTED_TEXT) >= 2
        }),
        "logs: {:?}",
        logs.snapshot()
    );
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_watchdog_recovers_dead_capture() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.stall_limit = Duration::from_millis(100);
    config.recover_wait = Duration::from_millis(120);
    let capture = Arc::new(ScriptedCapture::new());
    let source: Arc<dyn CaptureSource> = capture.clone();
    let handle = spawn_session(config, source, None, system_clock(), &logs);
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active && snapshot.state == SessionState::Listening
    });
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Streaming && snapshot.capture.active
    });
    capture.mark_dead();
    let recovered = wait_snapshot(&handle, Duration::from_secs(4), |snapshot| {
        snapshot.recoveries == 1
            && snapshot.capture.active
            && snapshot.state == SessionState::Streaming
    });
    assert_eq!(capture.starts(), 2);
    assert!(capture.stops() >= 1);
    assert!(logs.has("采集中断：采集进程已退出，正在重连采集…"));
    assert!(logs.has("  采集已恢复: fake  640x480@60"));
    assert!(recovered.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureLost { reason } if reason.as_str() == DEAD_REASON
    )));
    assert!(recovered.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureRecovered { backend, width, height, fps }
            if backend == "fake" && *width == 640 && *height == 480 && *fps == 60
    )));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_capture_start_failure_and_recovery_retry() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.stall_limit = Duration::from_millis(100);
    config.recover_wait = Duration::from_millis(300);
    let capture = Arc::new(ScriptedCapture::new());
    capture.fail_next_starts(1);
    let source: Arc<dyn CaptureSource> = capture.clone();
    let handle = spawn_session(config, source, None, system_clock(), &logs);
    handle.start(Duration::from_secs(3)).expect("start");
    assert!(
        wait_until(Duration::from_secs(3), || logs
            .any_contains("采集启动失败: ")),
        "logs: {:?}",
        logs.snapshot()
    );
    assert!(logs.any_contains("scripted capture start failure"));
    let waiting = handle.snapshot().expect("snapshot waiting");
    assert_eq!(waiting.state, SessionState::Listening);
    assert!(!waiting.capture.active);
    assert_eq!(capture.starts(), 0);
    let started = wait_snapshot(&handle, Duration::from_secs(4), |snapshot| {
        snapshot.capture.active
    });
    assert_eq!(started.state, SessionState::Listening);
    assert_eq!(capture.starts(), 1);
    assert!(logs.has("编码器 h264_nvenc / 采集 fake"));

    capture.fail_next_starts(1);
    capture.mark_dead();
    assert!(
        wait_until(Duration::from_secs(3), || logs.any_contains("  重连失败: ")),
        "logs: {:?}",
        logs.snapshot()
    );
    let recovering = handle.snapshot().expect("snapshot recovering");
    assert_eq!(recovering.state, SessionState::RecoveringCapture);
    assert!(!recovering.capture.active);
    assert!(recovering.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureRestartFailed { error } if error.contains("scripted capture start failure")
    )));
    assert!(
        wait_until(Duration::from_secs(3), || {
            logs.any_contains("  采集已恢复: fake  640x480@60")
        }),
        "logs: {:?}",
        logs.snapshot()
    );
    let recovered = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.recoveries == 1
            && snapshot.capture.active
            && snapshot.state == SessionState::Listening
    });
    assert_eq!(capture.starts(), 2);
    assert!(recovered.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureLost { reason } if reason.as_str() == DEAD_REASON
    )));
    assert!(logs.has("采集中断：采集进程已退出，正在重连采集…"));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_capture_size_change_drops_phone_for_new_handshake() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.stall_limit = Duration::from_millis(100);
    config.recover_wait = Duration::from_millis(120);
    let capture = Arc::new(ScriptedCapture::new());
    let source: Arc<dyn CaptureSource> = capture.clone();
    let handle = spawn_session(config, source, None, system_clock(), &logs);
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active
    });
    let mut phone1 = connect(port);
    phone_say(&mut phone1, "DXH1 60");
    let (_, header1) = read_header(&mut phone1, Duration::from_secs(3));
    assert_eq!((header1.width, header1.height), (640, 480));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Streaming && snapshot.client.connected
    });
    capture.set_size(800, 600);
    capture.mark_dead();
    wait_snapshot(&handle, Duration::from_secs(4), |snapshot| {
        snapshot.recoveries == 1
            && snapshot.capture.active
            && snapshot.capture.width == 800
            && snapshot.capture.height == 600
    });
    assert!(logs.has("  画面尺寸变了 640x480 → 800x600，让手机重新握手"));
    assert!(logs.has("  采集已恢复: fake  800x600@60"));
    assert!(
        wait_until(Duration::from_secs(3), || logs.has("断开手机连接")),
        "logs: {:?}",
        logs.snapshot()
    );
    assert!(
        stream_closed(&mut phone1, Duration::from_secs(3)),
        "phone1 should be dropped after size change"
    );
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        !snapshot.client.connected && snapshot.state == SessionState::Listening
    });
    let mut phone2 = connect(port);
    phone_say(&mut phone2, "DXH1 60");
    let (_, header2) = read_header(&mut phone2, Duration::from_secs(3));
    // The virtual screen geometry still comes from the session config; only
    // the capture size changed, so the phone re-handshakes with config dims.
    assert_eq!((header2.width, header2.height), (640, 480));
    let second = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.connected
            && snapshot.state == SessionState::Streaming
            && snapshot.clients_total == 2
            && snapshot.reconnects == 1
    });
    assert_eq!(second.clients_total, 2);
    assert_eq!(second.reconnects, 1);
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_concurrent_start_has_single_winner() {
    let logs = Logs::new();
    let handle = Arc::new(spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    ));
    let barrier = Arc::new(Barrier::new(4));
    let mut threads = Vec::new();
    for _ in 0..4 {
        let handle = Arc::clone(&handle);
        let barrier = Arc::clone(&barrier);
        threads.push(thread::spawn(move || {
            barrier.wait();
            handle.start(Duration::from_secs(4))
        }));
    }
    let mut ok_count = 0;
    let mut err_messages = Vec::new();
    for thread in threads {
        match thread.join().expect("join starter") {
            Ok(report) => {
                assert_eq!(report.state, SessionState::Listening);
                ok_count += 1;
            }
            Err(error) => err_messages.push(error.to_string()),
        }
    }
    assert_eq!(ok_count, 1, "errors: {err_messages:?}");
    assert_eq!(err_messages.len(), 3);
    for message in &err_messages {
        assert!(
            message.contains("already active"),
            "unexpected error: {message}"
        );
    }
    let again = handle
        .start(Duration::from_secs(1))
        .expect_err("second sequential start must fail");
    assert!(again.to_string().contains("already active"));
    let stop = handle.stop(Duration::from_secs(3)).expect("stop");
    assert!(!stop.already_stopped);
    assert_eq!(stop.state, SessionState::Stopped);
    let stop2 = handle.stop(Duration::from_secs(1)).expect("second stop");
    assert!(stop2.already_stopped);
    let handle = match Arc::try_unwrap(handle) {
        Ok(handle) => handle,
        Err(_) => panic!("session handle still shared"),
    };
    let shutdown = handle.shutdown(Duration::from_secs(2)).expect("shutdown");
    assert!(shutdown.already_stopped);
    assert_eq!(shutdown.state, SessionState::Stopped);
}

#[test]
fn session_restart_after_stop_resets_run_state() {
    let logs = Logs::new();
    let handle = spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Streaming
    });
    phone_say(&mut phone, "DXK1");
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.client.keyframe_requests == 1
    });
    drop(phone);
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Listening && !snapshot.client.connected
    });
    let first = handle.stop(Duration::from_secs(3)).expect("first stop");
    assert!(!first.already_stopped);
    assert!(handle.snapshot().expect("stopped").events.len() > 3);

    let second_start = handle.start(Duration::from_secs(3)).expect("restart");
    assert_eq!(second_start.state, SessionState::Listening);
    assert_ne!(second_start.port, 0);
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active && snapshot.state == SessionState::Listening
    });
    let fresh = handle.snapshot().expect("fresh snapshot");
    assert_eq!(fresh.state, SessionState::Listening);
    assert_eq!(fresh.port, second_start.port);
    assert_eq!(fresh.stop, None);
    assert_eq!(fresh.clients_total, 0);
    assert_eq!(fresh.reconnects, 0);
    assert_eq!(fresh.recoveries, 0);
    assert_eq!(fresh.keyframe_requests, 0);
    assert!(!fresh.ever_client);
    assert!(!fresh.client.connected);
    assert_eq!(fresh.server_stats.sent, 0);
    assert_eq!(fresh.events[0].seq, 1);
    assert_eq!(
        fresh.events[0].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Stopped,
            to: SessionState::Starting,
        }
    );
    assert_eq!(
        fresh.events[1].kind,
        SessionEventKind::StateChanged {
            from: SessionState::Starting,
            to: SessionState::Listening,
        }
    );
    assert!(fresh.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureStarted { backend, .. } if backend == "replay"
    )));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_drop_stops_quickly_and_releases_port() {
    let logs = Logs::new();
    let handle = spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active
    });
    let begin = Instant::now();
    drop(handle);
    let elapsed = begin.elapsed();
    assert!(
        elapsed < Duration::from_millis(2500),
        "drop took {elapsed:?}"
    );
    let listener = TcpListener::bind(("127.0.0.1", port));
    assert!(listener.is_ok(), "port {port} still bound after drop");
}

#[test]
fn session_drop_disconnects_phone() {
    let logs = Logs::new();
    let handle = spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.state == SessionState::Streaming
    });
    let begin = Instant::now();
    drop(handle);
    assert!(
        begin.elapsed() < Duration::from_millis(2500),
        "drop took too long"
    );
    assert!(
        stream_closed(&mut phone, Duration::from_secs(3)),
        "phone connection survived session drop"
    );
}

#[test]
fn session_handshake_host_time_comes_from_injected_clock() {
    let logs = Logs::new();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::with_monotonic(1_700_000_000_000, 5_000));
    let handle = spawn_session(
        session_config(0),
        replay_capture(100, true),
        None,
        clock,
        &logs,
    );
    let started = handle.start(Duration::from_secs(3)).expect("start");
    assert_eq!(started.started_ms, 5_000);
    let port = started.port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let (_, header) = read_header(&mut phone, Duration::from_secs(3));
    // Handshake timestamp and frame stamps share the monotonic clock (the
    // legacy host used time.monotonic() for both); FixedClock monotonic is 5000 ms.
    assert_eq!(header.host_now_us, 5_000_000);
    let snapshot = handle.snapshot().expect("snapshot");
    assert_eq!(snapshot.started_ms, Some(5_000));
    assert_eq!(snapshot.uptime_ms, Some(0));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_stats_line_reaches_log_snapshot_and_events() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.fps = 30;
    config.stats_every = Duration::from_millis(100);
    config.stats_quiet = Duration::from_millis(10);
    config.stats_late = Duration::from_millis(2000);
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let _ = read_header(&mut phone, Duration::from_secs(3));
    let with_stats = wait_snapshot(&handle, Duration::from_secs(4), |snapshot| {
        snapshot.last_stats_line.is_some()
    });
    let line = with_stats.last_stats_line.clone().expect("stats line");
    assert!(line.contains("采集 "), "line: {line}");
    assert!(line.contains("Mbps"), "line: {line}");
    assert!(logs.has(&line), "logs: {:?}", logs.snapshot());
    assert!(with_stats.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::Stats { line: event_line } if event_line == &line
    )));
    assert!(with_stats.capture_fps > 0.0);
    phone_say(&mut phone, "DXU1 30 29 1000 12");
    let with_client = wait_snapshot(&handle, Duration::from_secs(4), |snapshot| {
        snapshot.client.stats.is_some()
            && snapshot
                .last_stats_line
                .as_deref()
                .map(|text| text.contains("手机 收 30 fps / 显示 29 fps · 12 ms"))
                .unwrap_or(false)
    });
    assert!(with_client.client.stats.is_some());
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}

#[test]
fn session_capture_waits_for_boot_wait_or_first_phone() {
    let logs = Logs::new();
    let mut config = session_config(0);
    config.capture_boot_wait = Duration::from_secs(5);
    let handle = spawn_session(
        config,
        replay_capture(100, true),
        None,
        system_clock(),
        &logs,
    );
    let port = handle.start(Duration::from_secs(3)).expect("start").port;
    thread::sleep(Duration::from_millis(150));
    let idle = handle.snapshot().expect("snapshot");
    assert_eq!(idle.state, SessionState::Listening);
    assert!(!idle.capture.active);
    assert!(!idle
        .events
        .iter()
        .any(|event| matches!(event.kind, SessionEventKind::CaptureStarted { .. })));
    assert!(!logs.has("编码器 h264_nvenc / 采集 replay"));
    let mut phone = connect(port);
    phone_say(&mut phone, "DXH1 60");
    let (_, header) = read_header(&mut phone, Duration::from_secs(3));
    assert_eq!(header.fps, 60);
    let active = wait_snapshot(&handle, Duration::from_secs(3), |snapshot| {
        snapshot.capture.active && snapshot.state == SessionState::Streaming
    });
    assert_eq!(active.capture.fps, 60);
    assert!(active.events.iter().any(|event| matches!(
        &event.kind,
        SessionEventKind::CaptureStarted { backend, width, height, fps }
            if backend == "replay" && *width == 640 && *height == 480 && *fps == 60
    )));
    assert!(logs.has("编码器 h264_nvenc / 采集 replay"));
    handle.stop(Duration::from_secs(3)).expect("stop");
    handle.shutdown(Duration::from_secs(2)).expect("shutdown");
}
