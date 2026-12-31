//! Loopback tests for the wireless `DXA1` second-line authentication.
//!
//! Every test binds an ephemeral port on 127.0.0.1 and drives the real
//! `StreamServer` over TCP. Time-based rate limiting uses the injected
//! `FixedClock`, so the 10 s block expiry is tested without sleeping.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::clock::{Clock, FixedClock};
use dx_protocol::video::VideoHeader;
use dx_session::server::{ClientInfo, ServerCallbacks, ServerConfig, StreamServer};
use dx_session::LogSink;

type HeaderFn = Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync>;

const CORRECT: [u8; 32] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x87, 0x98, 0xa9, 0xba, 0xcb, 0xdc, 0xed, 0xfe, 0x0f,
];

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn default_header() -> VideoHeader {
    VideoHeader::new(1280, 720, 30, 1_000, "h264")
}

fn header_fn(header: VideoHeader) -> HeaderFn {
    Arc::new(move |_info| header.clone())
}

fn log_sink(logs: &Arc<Mutex<Vec<String>>>) -> LogSink {
    let logs = Arc::clone(logs);
    Arc::new(move |line: &str| logs.lock().expect("logs lock").push(line.to_string()))
}

fn auth_config(token: Option<Vec<u8>>) -> ServerConfig {
    ServerConfig {
        port: 0,
        hello_timeout: Duration::from_millis(200),
        hello_late: Duration::from_millis(500),
        uplink_poll: Duration::from_millis(40),
        send_wait: Duration::from_millis(20),
        send_stall: Duration::from_millis(500),
        auth_token: token,
        ..ServerConfig::default()
    }
}

fn wait_until(mut check: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if check() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

struct Harness {
    server: Arc<StreamServer>,
    logs: Arc<Mutex<Vec<String>>>,
    clock: Arc<FixedClock>,
    connected: Arc<Mutex<Vec<ClientInfo>>>,
    keyframes: Arc<AtomicUsize>,
}

impl Harness {
    fn start(token: Option<Vec<u8>>) -> Self {
        let logs = Arc::new(Mutex::new(Vec::new()));
        let connected = Arc::new(Mutex::new(Vec::new()));
        let keyframes = Arc::new(AtomicUsize::new(0));
        let clock = Arc::new(FixedClock::with_monotonic(0, 1_000));
        let connected_cb = Arc::clone(&connected);
        let keyframes_cb = Arc::clone(&keyframes);
        let server = StreamServer::start(
            auth_config(token),
            ServerCallbacks {
                header: header_fn(default_header()),
                on_connected: Arc::new(move |info| {
                    connected_cb.lock().expect("connected lock").push(info);
                }),
                on_keyframe_request: Arc::new(move || {
                    keyframes_cb.fetch_add(1, Ordering::SeqCst);
                }),
                log: log_sink(&logs),
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .expect("start server");
        Self {
            server: Arc::new(server),
            logs,
            clock,
            connected,
            keyframes,
        }
    }

    fn logs(&self) -> Vec<String> {
        self.logs.lock().expect("logs lock").clone()
    }

    fn log_exists(&self, needle: &str) -> bool {
        self.logs
            .lock()
            .expect("logs lock")
            .iter()
            .any(|line| line.contains(needle))
    }

    fn log_count(&self, needle: &str) -> usize {
        self.logs
            .lock()
            .expect("logs lock")
            .iter()
            .filter(|line| line.contains(needle))
            .count()
    }

    fn wait_log(&self, needle: &str, timeout: Duration) -> bool {
        wait_until(|| self.log_exists(needle), timeout)
    }

    fn connected_count(&self) -> usize {
        self.connected.lock().expect("connected lock").len()
    }

    fn keyframe_count(&self) -> usize {
        self.keyframes.load(Ordering::SeqCst)
    }

    /// Fails the test if any log line contains the configured token, its hex
    /// form, or the rejected (wrong) token's hex form.
    fn assert_no_secret_in_logs(&self, secrets: &[&str]) {
        let logs = self.logs();
        for line in &logs {
            for secret in secrets {
                assert!(
                    !line.to_lowercase().contains(&secret.to_lowercase()),
                    "log leaked secret material: {line:?}"
                );
            }
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.server.stop();
    }
}

fn connect(server: &StreamServer) -> TcpStream {
    let stream = TcpStream::connect(server.local_addr()).expect("connect server");
    stream.set_nodelay(true).expect("set nodelay");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    stream
}

fn read_exact_bytes(stream: &mut TcpStream, mut buf: &mut [u8]) -> io::Result<()> {
    while !buf.is_empty() {
        match stream.read(buf) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "unexpected eof",
                ));
            }
            Ok(n) => {
                let rest = buf;
                buf = &mut rest[n..];
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Reads the `DXS3` handshake header written by the server after a successful
/// hello (and, for wireless, `DXA1`) exchange.
fn read_header(stream: &mut TcpStream) -> ([u8; 4], u32, u32, u32) {
    let mut buf = [0u8; 24];
    read_exact_bytes(stream, &mut buf).expect("read header");
    let magic = [buf[0], buf[1], buf[2], buf[3]];
    let width = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let height = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
    let fps = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
    if &magic == b"DXS3" {
        let mut note_len = [0u8; 1];
        read_exact_bytes(stream, &mut note_len).expect("read note length");
        let mut note = vec![0u8; usize::from(note_len[0])];
        read_exact_bytes(stream, &mut note).expect("read note");
    }
    (magic, width, height, fps)
}

fn send(stream: &mut TcpStream, bytes: &[u8]) {
    stream.write_all(bytes).expect("write to server");
    stream.flush().expect("flush");
}

/// Reads until the server closes the connection. Panics if the peer stays
/// open past the socket's read timeout.
fn read_until_closed(stream: &mut TcpStream) -> Vec<u8> {
    let mut received = Vec::new();
    let mut buf = [0u8; 256];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => received.extend_from_slice(&buf[..n]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                panic!("server kept the connection open instead of closing it");
            }
            Err(_) => break,
        }
    }
    received
}

fn assert_rejected(stream: &mut TcpStream) {
    let received = read_until_closed(stream);
    assert!(
        received.is_empty(),
        "rejected client received {} bytes, expected no handshake header",
        received.len()
    );
}

#[test]
fn without_token_legacy_hello_is_unchanged() {
    let harness = Harness::start(None);
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH1 120\n");
    let (magic, width, height, fps) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(harness.server.stats().clients, 1);
    assert_eq!(
        harness
            .connected
            .lock()
            .expect("connected")
            .first()
            .map(|info| info.hz),
        Some(120)
    );
    let logs = harness.logs();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("手机已连接: 127.0.0.1:")),
        "logs: {logs:?}"
    );
    assert!(
        logs.iter()
            .any(|line| line.starts_with("已发送握手 1280x720@30")),
        "logs: {logs:?}"
    );
    assert!(
        !logs.iter().any(|line| line.contains("鉴权")),
        "logs: {logs:?}"
    );
    assert!(
        !logs.iter().any(|line| line.contains("DXA1")),
        "logs: {logs:?}"
    );
}

#[test]
fn correct_token_in_same_packet_as_hello_is_accepted() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );
    let (magic, width, height, fps) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(harness.server.stats().clients, 1);
    assert!(
        harness.log_exists("手机已连接"),
        "logs: {:?}",
        harness.logs()
    );
    assert!(
        harness.log_exists("已发送握手 1280x720@30"),
        "logs: {:?}",
        harness.logs()
    );
    assert!(
        !harness.log_exists("视频鉴权失败"),
        "logs: {:?}",
        harness.logs()
    );
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

#[test]
fn correct_token_sent_separately_with_crlf_is_accepted() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH1 90\n");
    thread::sleep(Duration::from_millis(60));
    send(&mut stream, format!("DXA1 {token_hex}\r\n").as_bytes());
    let (magic, width, height, fps) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(harness.server.client_hz(), 90);
    assert!(!harness.log_exists("视频鉴权失败"));
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

#[test]
fn split_hello_and_split_auth_line_are_reassembled() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    // First packet ends before the hello's LF and before any auth byte.
    send(&mut stream, b"DXH1 12");
    thread::sleep(Duration::from_millis(40));
    // Second packet finishes the hello and carries only half of the auth line.
    let second = format!("0\nDXA1 {}", &token_hex[..30]);
    send(&mut stream, second.as_bytes());
    thread::sleep(Duration::from_millis(40));
    let third = format!("{}\n", &token_hex[30..]);
    send(&mut stream, third.as_bytes());
    let (magic, width, height, _fps) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height), (1280, 720));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(harness.server.client_hz(), 120);
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

#[test]
fn wrong_token_is_rejected_without_leaking_secrets() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let mut wrong = CORRECT;
    wrong[31] ^= 0x01;
    let wrong_hex = hex_lower(&wrong);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {wrong_hex}\n").as_bytes(),
    );
    assert_rejected(&mut stream);
    assert!(harness.wait_log("视频鉴权失败", Duration::from_secs(2)));
    assert!(harness.log_exists("不匹配"), "logs: {:?}", harness.logs());
    assert!(
        harness.log_exists("127.0.0.1"),
        "logs: {:?}",
        harness.logs()
    );
    assert!(
        !harness.log_exists("手机已连接"),
        "logs: {:?}",
        harness.logs()
    );
    assert!(
        !harness.log_exists("已发送握手"),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);
    assert_eq!(harness.server.stats().clients, 0);
    assert!(!harness.server.connected());
    harness.assert_no_secret_in_logs(&[&token_hex, &wrong_hex]);
}

#[test]
fn missing_second_line_times_out_and_closes() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    let started = Instant::now();
    send(&mut stream, b"DXH1 120\n");
    assert_rejected(&mut stream);
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(1_300),
        "closed after only {elapsed:?}; the 1.5 s auth deadline was not honoured"
    );
    assert!(elapsed < Duration::from_secs(4), "took {elapsed:?}");
    assert!(harness.wait_log(
        "未在 1.5 秒内发送完整的 DXA1 鉴权行",
        Duration::from_secs(2)
    ));
    assert!(
        harness.log_exists("视频鉴权失败"),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);
    assert_eq!(harness.server.stats().clients, 0);
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

#[test]
fn malformed_auth_lines_are_rejected() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let cases: Vec<(String, &str)> = vec![
        ("DXH1 120\nDXA1 ZZZZ\n".to_string(), "格式无效"),
        (
            format!("DXH1 120\nDXA1 {}\n", token_hex.to_uppercase()),
            "格式无效",
        ),
        (format!("DXH1 120\nDXA2 {token_hex}\n"), "格式无效"),
        (format!("DXH1 120\n{token_hex}\n"), "格式无效"),
        (format!("DXH1 120\nDXA1  {token_hex}\n"), "格式无效"),
        (format!("DXH1 120\nDXA1 {}\n", &token_hex[..63]), "格式无效"),
        (format!("DXH1 120\nDXA1 {token_hex}0\n"), "格式无效"),
        (
            format!("DXH1 120\nDXA1 {}\n", "a".repeat(128)),
            "超过 128 字节",
        ),
        (
            format!("DXH1 120\nDXA1 {}\n", "a".repeat(200)),
            "超过 128 字节",
        ),
    ];
    for (payload, expected_log) in cases {
        let harness = Harness::start(Some(token.clone()));
        let mut stream = connect(&harness.server);
        send(&mut stream, payload.as_bytes());
        assert_rejected(&mut stream);
        assert!(
            harness.wait_log("视频鉴权失败", Duration::from_secs(2)),
            "payload {payload:?} produced no rejection log"
        );
        assert!(
            harness.log_exists(expected_log),
            "payload {payload:?}: expected {expected_log:?} in logs: {:?}",
            harness.logs()
        );
        assert!(
            harness.log_exists("已关闭连接"),
            "payload {payload:?}: {:?}",
            harness.logs()
        );
        assert_eq!(harness.connected_count(), 0, "payload {payload:?}");
        assert_eq!(harness.server.stats().clients, 0, "payload {payload:?}");
        assert!(!harness.server.connected(), "payload {payload:?}");
        harness.assert_no_secret_in_logs(&[&token_hex]);
    }
}

#[test]
fn peer_closing_before_auth_line_ends_is_rejected() {
    // Closed mid-line.
    let harness = Harness::start(Some(CORRECT.to_vec()));
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH1 120\nDXA1 abc");
    stream.shutdown(Shutdown::Write).expect("shutdown write");
    assert_rejected(&mut stream);
    assert!(harness.wait_log("在 DXA1 鉴权行结束前关闭了连接", Duration::from_secs(2)));
    assert_eq!(harness.connected_count(), 0);

    // Hello line without LF, then EOF.
    let harness = Harness::start(Some(CORRECT.to_vec()));
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH1 120");
    stream.shutdown(Shutdown::Write).expect("shutdown write");
    assert_rejected(&mut stream);
    assert!(harness.wait_log("未发送按行结束的 DXH1 首行", Duration::from_secs(2)));
    assert_eq!(harness.connected_count(), 0);
}

#[test]
fn fifth_failure_blocks_source_and_block_expires_with_clock() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let wrong_hex = hex_lower(&[0x5au8; 32]);
    let harness = Harness::start(Some(token));
    assert!(!harness.log_exists("视频鉴权限流"));
    for attempt in 1..=5 {
        let mut stream = connect(&harness.server);
        send(
            &mut stream,
            format!("DXH1 120\nDXA1 {wrong_hex}\n").as_bytes(),
        );
        assert_rejected(&mut stream);
        assert!(
            wait_until(
                || harness.log_count("视频鉴权失败: ") == attempt,
                Duration::from_secs(2)
            ),
            "failure {attempt} was not logged: {:?}",
            harness.logs()
        );
        if attempt < 5 {
            assert!(
                !harness.log_exists("视频鉴权限流"),
                "blocked too early at failure {attempt}: {:?}",
                harness.logs()
            );
        }
    }
    assert!(harness.wait_log("暂停接受该来源连接 10 秒", Duration::from_secs(2)));
    assert!(
        harness.log_exists("失败 5/5 次"),
        "logs: {:?}",
        harness.logs()
    );

    // While blocked, even the correct token is not read or accepted.
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );
    assert_rejected(&mut stream);
    assert!(harness.wait_log("失败次数过多，剩余 10 秒内拒绝连接", Duration::from_secs(2)));
    assert_eq!(harness.connected_count(), 0);
    assert_eq!(harness.server.stats().clients, 0);
    assert!(!harness.log_exists("手机已连接"));
    assert_eq!(harness.log_count("视频鉴权失败: "), 5);

    // Advancing the injected clock past the 10 s block lets the source back in.
    harness.clock.advance_ms(10_000);
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );
    let (magic, width, height, fps) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(harness.server.stats().clients, 1);
    assert_eq!(harness.log_count("视频鉴权失败: "), 5);
    harness.assert_no_secret_in_logs(&[&token_hex, &wrong_hex]);
}

#[test]
fn rejected_peer_does_not_displace_existing_wireless_client() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let wrong_hex = hex_lower(&[0x33u8; 32]);
    let harness = Harness::start(Some(token));
    let mut legit = connect(&harness.server);
    send(
        &mut legit,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );
    let (magic, _, _, _) = read_header(&mut legit);
    assert_eq!(&magic, b"DXS3");
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    let legit_addr = harness.server.client_addr().expect("legit client address");

    let mut attacker = connect(&harness.server);
    send(
        &mut attacker,
        format!("DXH1 120\nDXA1 {wrong_hex}\n").as_bytes(),
    );
    assert_rejected(&mut attacker);
    assert!(harness.wait_log("视频鉴权失败", Duration::from_secs(2)));
    thread::sleep(Duration::from_millis(100));

    assert!(harness.server.connected(), "legit client was dropped");
    assert_eq!(harness.server.client_addr(), Some(legit_addr));
    assert_eq!(harness.server.client_hz(), 120);
    assert_eq!(harness.connected_count(), 1);
    assert_eq!(harness.server.stats().clients, 1);
    assert!(!harness.log_exists("上一路连接已断开"));

    // The legit client's uplink stream still reaches the callbacks.
    send(&mut legit, b"DXK1\n");
    assert!(
        wait_until(|| harness.keyframe_count() >= 1, Duration::from_secs(2)),
        "legit client's keyframe request was not delivered"
    );
}

#[test]
fn uplink_bytes_after_auth_line_are_not_lost() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    // One packet: hello, auth line, and an already pipelined uplink line.
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {token_hex}\nDXK1\n").as_bytes(),
    );
    let (magic, _, _, _) = read_header(&mut stream);
    assert_eq!(&magic, b"DXS3");
    assert!(harness.wait_log("已发送握手 1280x720@30", Duration::from_secs(2)));
    thread::sleep(Duration::from_millis(60));
    // A second, ordinary uplink line. The reader must have kept the bytes after
    // the auth line's LF and parsed both lines once data arrives.
    send(&mut stream, b"DXK1\n");
    assert!(
        wait_until(|| harness.keyframe_count() == 2, Duration::from_secs(3)),
        "expected 2 keyframe requests (pipelined + later), got {}",
        harness.keyframe_count()
    );
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

/// The wireless wait worker accepts the phone's first connection, peeks at the
/// `DXH1`/`DXA1` lines to authenticate it, and hands the same socket to the
/// session's `StreamServer`. The phone must get its header on that very
/// connection without dialling again (issue #9).
#[test]
fn preaccepted_connection_is_served_without_reconnecting() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind wait listener");
    let port = listener.local_addr().expect("listener addr").port();
    let mut phone = TcpStream::connect(("127.0.0.1", port)).expect("phone connect");
    phone.set_nodelay(true).expect("nodelay");
    phone
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("phone read timeout");
    let (server_side, _) = listener.accept().expect("accept phone");
    drop(listener);
    send(
        &mut phone,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );

    // What the wait worker does: look at the opening lines without consuming.
    server_side
        .set_read_timeout(Some(Duration::from_millis(1500)))
        .expect("server read timeout");
    let mut seen = [0u8; 256];
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match server_side.peek(&mut seen) {
            Ok(n) if seen[..n].iter().filter(|b| **b == b'\n').count() >= 2 => break,
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => panic!("peek failed: {error}"),
        }
        assert!(Instant::now() < deadline, "handshake lines never arrived");
    }

    let logs = Arc::new(Mutex::new(Vec::new()));
    let connected = Arc::new(Mutex::new(Vec::new()));
    let connected_cb = Arc::clone(&connected);
    let mut config = auth_config(Some(token));
    config.port = port;
    config.bind = "127.0.0.1".parse().expect("loopback ip");
    config.preaccepted = Some(Arc::new(server_side));
    let clock = Arc::new(FixedClock::with_monotonic(0, 1_000));
    let server = StreamServer::start(
        config,
        ServerCallbacks {
            header: header_fn(default_header()),
            on_connected: Arc::new(move |info| {
                connected_cb.lock().expect("connected lock").push(info);
            }),
            on_keyframe_request: Arc::new(|| {}),
            log: log_sink(&logs),
        },
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .expect("start server");

    // No second connection is made: the header arrives on the original socket.
    let (magic, width, height, fps) = read_header(&mut phone);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || connected.lock().expect("connected lock").len() == 1,
        Duration::from_secs(2)
    ));
    assert_eq!(server.stats().clients, 1);
    assert!(server.connected());
    assert!(logs
        .lock()
        .expect("logs lock")
        .iter()
        .any(|line| line.contains("手机已连接")));
    server.stop();
}
