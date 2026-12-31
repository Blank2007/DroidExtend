//! Loopback tests for the v2 wireless encrypted handshake.
//!
//! Every test binds an ephemeral port on 127.0.0.1 and drives the real
//! `StreamServer` over TCP. The phone side is simulated with the same
//! `dx_protocol::secure` primitives the Android client mirrors: `DXH2 <hz>`,
//! `DXA2 <client nonce>`, the server's `DXC2 <server nonce>` challenge, and
//! `DXP2 <proof>`. After the proof all video bytes are XORed with a per-direction
//! ChaCha20 stream, exactly as on a real wireless connection.
//!
//! Time-based rate limiting uses the injected `FixedClock`, so the 10 s block
//! expiry is tested without sleeping.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::clock::{Clock, FixedClock};
use dx_protocol::secure::{
    client_nonce_line, client_proof, parse_server_nonce_line, proof_line, session_cipher,
    SessionCipher,
};
use dx_protocol::video::VideoHeader;
use dx_session::server::{ClientInfo, ServerCallbacks, ServerConfig, StreamServer};
use dx_session::LogSink;

type HeaderFn = Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync>;

const CORRECT: [u8; 32] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x87, 0x98, 0xa9, 0xba, 0xcb, 0xdc, 0xed, 0xfe, 0x0f,
];

/// Fixed client nonce used by the tests (16 bytes).
const CN: [u8; 16] = [
    0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb0,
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

    /// Fails the test if any log line contains any of the given secrets (the
    /// token, a proof, a nonce, a wrong token ...).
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

/// Reads (in clear text, before the cipher starts) one server line ending in LF.
fn read_line(stream: &mut TcpStream) -> String {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => panic!(
                "connection closed while waiting for a line, got {:?}",
                String::from_utf8_lossy(&out)
            ),
            Ok(_) => {
                out.push(byte[0]);
                if byte[0] == b'\n' {
                    break;
                }
                assert!(out.len() <= 512, "server line too long");
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => panic!("read_line failed: {error}"),
        }
    }
    String::from_utf8(out).expect("utf8 line")
}

/// Reads the `DXS3` handshake header written by the server after a successful
/// plain (USB) hello exchange.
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

/// Reads the `DXS3` header from an encrypted wireless stream. `cipher` is the
/// server-direction view (`apply_outgoing` XORs the server's keystream).
fn read_encrypted_header(
    stream: &mut TcpStream,
    cipher: &mut SessionCipher,
) -> ([u8; 4], u32, u32, u32) {
    let mut buf = [0u8; 24];
    read_exact_bytes(stream, &mut buf).expect("read encrypted header");
    cipher.apply_outgoing(&mut buf);
    let magic = [buf[0], buf[1], buf[2], buf[3]];
    let width = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let height = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
    let fps = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
    if &magic == b"DXS3" {
        let mut note_len = [0u8; 1];
        read_exact_bytes(stream, &mut note_len).expect("read note length");
        cipher.apply_outgoing(&mut note_len);
        let mut note = vec![0u8; usize::from(note_len[0])];
        read_exact_bytes(stream, &mut note).expect("read note");
        cipher.apply_outgoing(&mut note);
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

/// A rejected client must never see a `DXS3` header: it receives either nothing
/// or only the plaintext `DXC2` challenge issued before the proof is checked.
fn assert_rejected(stream: &mut TcpStream) {
    let received = read_until_closed(stream);
    if received.is_empty() {
        return;
    }
    let text = String::from_utf8_lossy(&received);
    assert!(
        text.starts_with("DXC2 ")
            && text.ends_with('\n')
            && received.iter().filter(|byte| **byte == b'\n').count() == 1,
        "rejected client received {} unexpected bytes: {:?}",
        received.len(),
        text
    );
}

/// Sends `DXH2 <hz>` + `DXA2 <CN>`, reads the `DXC2` challenge, answers with the
/// correct proof and returns the server-direction cipher view.
fn handshake_with_nonce(
    stream: &mut TcpStream,
    token: &[u8],
    hz: u32,
    cn: [u8; 16],
) -> SessionCipher {
    send(
        stream,
        format!("DXH2 {hz}\n{}", client_nonce_line(&cn)).as_bytes(),
    );
    let line = read_line(stream);
    let server_nonce = parse_server_nonce_line(&line)
        .unwrap_or_else(|| panic!("expected DXC2 challenge, got {line:?}"));
    let proof = client_proof(token, &cn, &server_nonce);
    send(stream, proof_line(&proof).as_bytes());
    session_cipher(token, &cn, &server_nonce)
}

fn handshake(stream: &mut TcpStream, token: &[u8], hz: u32) -> SessionCipher {
    handshake_with_nonce(stream, token, hz, CN)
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
}

#[test]
fn v2_handshake_is_accepted_and_encrypts_the_header() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token.clone()));
    let mut stream = connect(&harness.server);
    let mut cipher = handshake(&mut stream, &token, 120);

    // The first 24 bytes on the wire must NOT be the plaintext DXS3 header.
    let mut raw = [0u8; 24];
    read_exact_bytes(&mut stream, &mut raw).expect("read raw header");
    assert_ne!(&raw[..4], b"DXS3", "header must not be sent in clear text");
    assert_ne!(&raw[..4], b"DXH2", "ciphertext must differ from plaintext");
    cipher.apply_outgoing(&mut raw);
    assert_eq!(&raw[..4], b"DXS3");
    let width = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    let height = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let fps = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
    assert_eq!((width, height, fps), (1280, 720, 30));
    let mut note_len = [0u8; 1];
    read_exact_bytes(&mut stream, &mut note_len).expect("read note length");
    cipher.apply_outgoing(&mut note_len);
    let mut note = vec![0u8; usize::from(note_len[0])];
    read_exact_bytes(&mut stream, &mut note).expect("read note");
    cipher.apply_outgoing(&mut note);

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
    assert!(harness.wait_log("已发送握手 1280x720@30", Duration::from_secs(2)));
    let logs = harness.logs();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("手机已连接: 127.0.0.1:")),
        "logs: {logs:?}"
    );
    harness.assert_no_secret_in_logs(&[&token_hex, &hex_lower(&CN)]);
}

#[test]
fn v2_lines_split_across_packets_are_reassembled() {
    let token = CORRECT.to_vec();
    let harness = Harness::start(Some(token.clone()));
    let mut stream = connect(&harness.server);
    let nonce_line = client_nonce_line(&CN);
    // Split the hello + nonce line at every interesting boundary.
    let first = format!("DXH2 120\n{nonce_line}");
    for chunk in [&first[..4], &first[4..9], &first[9..20], &first[20..]] {
        send(&mut stream, chunk.as_bytes());
        thread::sleep(Duration::from_millis(15));
    }
    let line = read_line(&mut stream);
    let server_nonce = parse_server_nonce_line(&line)
        .unwrap_or_else(|| panic!("expected DXC2 challenge, got {line:?}"));
    let proof = proof_line(&client_proof(&token, &CN, &server_nonce));
    for chunk in [&proof[..3], &proof[3..11], &proof[11..]] {
        send(&mut stream, chunk.as_bytes());
        thread::sleep(Duration::from_millis(15));
    }
    let mut cipher = session_cipher(&token, &CN, &server_nonce);
    let (magic, width, height, fps) = read_encrypted_header(&mut stream, &mut cipher);
    assert_eq!(&magic, b"DXS3");
    assert_eq!((width, height, fps), (1280, 720, 30));
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
}

#[test]
fn v2_handshake_tolerates_crlf() {
    let token = CORRECT.to_vec();
    let harness = Harness::start(Some(token.clone()));
    let mut stream = connect(&harness.server);
    let nonce_line = client_nonce_line(&CN).replace('\n', "\r\n");
    send(&mut stream, format!("DXH2 120\r\n{nonce_line}").as_bytes());
    let line = read_line(&mut stream);
    let server_nonce = parse_server_nonce_line(&line)
        .unwrap_or_else(|| panic!("expected DXC2 challenge, got {line:?}"));
    let proof = proof_line(&client_proof(&token, &CN, &server_nonce)).replace('\n', "\r\n");
    send(&mut stream, proof.as_bytes());
    let mut cipher = session_cipher(&token, &CN, &server_nonce);
    let (magic, _, _, _) = read_encrypted_header(&mut stream, &mut cipher);
    assert_eq!(&magic, b"DXS3");
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
}

#[test]
fn legacy_hello_is_rejected_with_an_update_hint() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH1 120\nDXA1 {token_hex}\n").as_bytes(),
    );
    assert_rejected(&mut stream);
    assert!(
        harness.wait_log("仍在使用旧版无线协议（DXH1）", Duration::from_secs(2)),
        "logs: {:?}",
        harness.logs()
    );
    assert!(harness.log_exists("更新到最新版本"));
    assert_eq!(harness.connected_count(), 0);
    assert_eq!(harness.server.stats().clients, 0);
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

#[test]
fn wrong_proof_is_rejected_without_leaking_secrets() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let wrong_token = [0x5au8; 32];
    let wrong_hex = hex_lower(&wrong_token);
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let line = read_line(&mut stream);
    let server_nonce = parse_server_nonce_line(&line)
        .unwrap_or_else(|| panic!("expected DXC2 challenge, got {line:?}"));
    let bad_proof = client_proof(&wrong_token, &CN, &server_nonce);
    let bad_proof_hex = hex_lower(&bad_proof);
    send(&mut stream, proof_line(&bad_proof).as_bytes());
    assert_rejected(&mut stream);
    assert!(
        harness.wait_log("配对证明不匹配", Duration::from_secs(2)),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);
    assert_eq!(harness.server.stats().clients, 0);
    harness.assert_no_secret_in_logs(&[
        &token_hex,
        &wrong_hex,
        &bad_proof_hex,
        &hex_lower(&CN),
        &hex_lower(&server_nonce),
    ]);
}

#[test]
fn missing_proof_times_out_and_closes() {
    let token = CORRECT.to_vec();
    let harness = Harness::start(Some(token));
    let mut stream = connect(&harness.server);
    let started = Instant::now();
    send(
        &mut stream,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let line = read_line(&mut stream);
    assert!(line.starts_with("DXC2 "));
    // Send nothing: the 1.5 s total handshake deadline must close the socket.
    assert_rejected(&mut stream);
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(1200) && elapsed < Duration::from_secs(4),
        "timeout took {elapsed:?}"
    );
    assert!(
        harness.wait_log("未在 1.5 秒内完成加密握手", Duration::from_secs(2)),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);
}

#[test]
fn malformed_handshake_lines_are_rejected() {
    let token = CORRECT.to_vec();
    let harness = Harness::start(Some(token.clone()));
    let upper = client_nonce_line(&CN).to_uppercase();
    let short = "DXA2 abcd\n";
    let cases: Vec<Vec<u8>> = vec![
        b"HELLO there\nDXA2 00112233445566778899aabbccddeeff\n".to_vec(),
        format!("DXH2 120\n{upper}").into_bytes(),
        format!("DXH2 120\n{short}").into_bytes(),
    ];
    for (index, bytes) in cases.into_iter().enumerate() {
        let mut stream = connect(&harness.server);
        send(&mut stream, &bytes);
        assert_rejected(&mut stream);
        assert!(
            wait_until(
                || harness.log_count("视频鉴权失败: ") == index + 1,
                Duration::from_secs(2)
            ),
            "case {index} was not logged ({:?}): {:?}",
            String::from_utf8_lossy(&bytes),
            harness.logs()
        );
    }
    assert_eq!(harness.connected_count(), 0);

    // Other malformed shapes: bad nonce hex, a non-numeric rate, an over-long
    // line. Each starts from a fresh server so the failure budget is not hit.
    for bytes in [
        format!("DXH2 120\nDXA2 {}\n", "zz".repeat(16)).into_bytes(),
        b"DXH2 abc\nDXA2 00112233445566778899aabbccddeeff\n".to_vec(),
        format!("{}\n", "A".repeat(300)).into_bytes(),
    ] {
        let harness = Harness::start(Some(token.clone()));
        let mut stream = connect(&harness.server);
        send(&mut stream, &bytes);
        assert_rejected(&mut stream);
        assert!(harness.wait_log("视频鉴权失败: ", Duration::from_secs(2)));
        assert_eq!(harness.connected_count(), 0);
    }

    // After the challenge, a malformed DXP2 line is rejected as well.
    let harness = Harness::start(Some(token.clone()));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let line = read_line(&mut stream);
    assert!(line.starts_with("DXC2 "));
    send(&mut stream, b"DXP2 not-hex\n");
    assert_rejected(&mut stream);
    assert!(harness.wait_log("握手行格式无效", Duration::from_secs(2)));
    assert_eq!(harness.connected_count(), 0);
}

#[test]
fn peer_closing_before_handshake_ends_is_rejected() {
    let harness = Harness::start(Some(CORRECT.to_vec()));
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH2 120");
    stream.shutdown(Shutdown::Write).expect("shutdown write");
    assert_rejected(&mut stream);
    assert!(
        harness.wait_log("未发送按行结束的 DXH2 首行", Duration::from_secs(2)),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);

    // Hello line without LF, then EOF.
    let harness = Harness::start(Some(CORRECT.to_vec()));
    let mut stream = connect(&harness.server);
    send(&mut stream, b"DXH2 120\nDXA2 ");
    stream.shutdown(Shutdown::Write).expect("shutdown write");
    assert_rejected(&mut stream);
    assert!(
        harness.wait_log("在握手完成前关闭了连接", Duration::from_secs(2)),
        "logs: {:?}",
        harness.logs()
    );
    assert_eq!(harness.connected_count(), 0);
}

#[test]
fn fifth_failure_blocks_source_and_block_expires_with_clock() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let wrong_token = [0x5au8; 32];
    let wrong_hex = hex_lower(&wrong_token);
    let harness = Harness::start(Some(token.clone()));
    assert!(!harness.log_exists("视频鉴权限流"));
    for attempt in 1..=5 {
        let mut stream = connect(&harness.server);
        send(
            &mut stream,
            format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
        );
        let line = read_line(&mut stream);
        let server_nonce = parse_server_nonce_line(&line).expect("DXC2 challenge");
        let bad_proof = client_proof(&wrong_token, &CN, &server_nonce);
        send(&mut stream, proof_line(&bad_proof).as_bytes());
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

    // While blocked, even the right proof is not looked at or accepted.
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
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
    let mut cipher = handshake(&mut stream, &token, 120);
    let (magic, width, height, fps) = read_encrypted_header(&mut stream, &mut cipher);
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
    let wrong_token = [0x33u8; 32];
    let wrong_hex = hex_lower(&wrong_token);
    let harness = Harness::start(Some(token.clone()));
    let mut legit = connect(&harness.server);
    send(
        &mut legit,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let legit_line = read_line(&mut legit);
    let legit_nonce = parse_server_nonce_line(&legit_line).expect("legit DXC2 challenge");
    send(
        &mut legit,
        proof_line(&client_proof(&token, &CN, &legit_nonce)).as_bytes(),
    );
    let mut legit_cipher = session_cipher(&token, &CN, &legit_nonce);
    let (magic, _, _, _) = read_encrypted_header(&mut legit, &mut legit_cipher);
    assert_eq!(&magic, b"DXS3");
    assert!(wait_until(
        || harness.connected_count() == 1,
        Duration::from_secs(2)
    ));
    let legit_addr = harness.server.client_addr().expect("legit client address");

    let mut attacker = connect(&harness.server);
    send(
        &mut attacker,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let line = read_line(&mut attacker);
    let server_nonce = parse_server_nonce_line(&line).expect("DXC2 challenge");
    let bad_proof = client_proof(&wrong_token, &CN, &server_nonce);
    send(&mut attacker, proof_line(&bad_proof).as_bytes());
    assert_rejected(&mut attacker);
    assert!(harness.wait_log("视频鉴权失败", Duration::from_secs(2)));
    thread::sleep(Duration::from_millis(100));

    assert!(harness.server.connected(), "legit client was dropped");
    assert_eq!(harness.server.client_addr(), Some(legit_addr));
    assert_eq!(harness.server.client_hz(), 120);
    assert_eq!(harness.connected_count(), 1);
    assert_eq!(harness.server.stats().clients, 1);
    assert!(!harness.log_exists("上一路连接已断开"));

    // The legit client's uplink stream (encrypted with the c2s keystream) still
    // reaches the callbacks.
    let mut tx = session_cipher(&token, &CN, &legit_nonce);
    let mut uplink = b"DXK1\n".to_vec();
    tx.apply_incoming(&mut uplink);
    send(&mut legit, &uplink);
    assert!(
        wait_until(|| harness.keyframe_count() >= 1, Duration::from_secs(2)),
        "legit client's keyframe request was not delivered"
    );
    harness.assert_no_secret_in_logs(&[&token_hex, &wrong_hex]);
}

#[test]
fn uplink_bytes_after_proof_are_not_lost() {
    let token = CORRECT.to_vec();
    let token_hex = hex_lower(&token);
    let harness = Harness::start(Some(token.clone()));
    let mut stream = connect(&harness.server);
    send(
        &mut stream,
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
    );
    let line = read_line(&mut stream);
    let server_nonce = parse_server_nonce_line(&line).expect("DXC2 challenge");
    // Proof and an already pipelined encrypted uplink line land in one packet.
    let proof = proof_line(&client_proof(&token, &CN, &server_nonce));
    let mut tx = session_cipher(&token, &CN, &server_nonce);
    let mut pipelined = b"DXK1\n".to_vec();
    tx.apply_incoming(&mut pipelined);
    let mut packet = proof.into_bytes();
    packet.extend_from_slice(&pipelined);
    send(&mut stream, &packet);
    let mut cipher = session_cipher(&token, &CN, &server_nonce);
    let (magic, _, _, _) = read_encrypted_header(&mut stream, &mut cipher);
    assert_eq!(&magic, b"DXS3");
    assert!(harness.wait_log("已发送握手 1280x720@30", Duration::from_secs(2)));
    thread::sleep(Duration::from_millis(60));
    // A second, ordinary encrypted uplink line arrives later. The reader keeps
    // the bytes after the proof's LF and parses both lines once data arrives
    // (the same documented semantics as the clear-text reader).
    let mut second = b"DXK1\n".to_vec();
    tx.apply_incoming(&mut second);
    send(&mut stream, &second);
    assert!(
        wait_until(|| harness.keyframe_count() == 2, Duration::from_secs(3)),
        "expected 2 keyframe requests (pipelined + later), got {}",
        harness.keyframe_count()
    );
    harness.assert_no_secret_in_logs(&[&token_hex]);
}

/// The wireless wait worker accepts the phone's first connection, peeks at the
/// `DXH2` / `DXA2` lines, and hands the same socket to the session's
/// `StreamServer`, which completes the challenge/proof exchange on that very
/// connection without the phone dialling again (issue #9).
#[test]
fn preaccepted_connection_is_served_without_reconnecting() {
    let token = CORRECT.to_vec();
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
        format!("DXH2 120\n{}", client_nonce_line(&CN)).as_bytes(),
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
    let mut config = auth_config(Some(token.clone()));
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

    // No second connection is made: the phone answers the DXC2 challenge and
    // reads its encrypted header on the original socket.
    let line = read_line(&mut phone);
    let server_nonce = parse_server_nonce_line(&line).expect("DXC2 challenge");
    let proof = proof_line(&client_proof(&token, &CN, &server_nonce));
    send(&mut phone, proof.as_bytes());
    let mut cipher = session_cipher(&token, &CN, &server_nonce);
    let (magic, width, height, fps) = read_encrypted_header(&mut phone, &mut cipher);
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
