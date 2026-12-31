//! Loopback integration tests for `dx-input` covering contract section 3.
//!
//! Every test binds `127.0.0.1:0` (ephemeral port), uses short timeouts and
//! `InjectMode::Record` with a fake desktop override, so the real desktop is
//! never touched.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::crypto::ChaCha20;
use dx_input::{
    auth, recording_injector, AuthMode, InjectMode, InjectRecord, LogSink, NoticeKind, PhoneNotice,
    ScreenRect, TouchConfig, TouchServer, TouchServerStats, AUTH_ACTION,
};
use dx_protocol::touch::{
    notice_text, screen_point, scroll_record, touch_to_abs, TouchRecord, DOWN, MOVE, NOTICE,
    RCLICK, UP,
};

const MOVE_FLAGS: u32 = 0xC001;
const LEFTDOWN: u32 = 0x0002;
const LEFTUP: u32 = 0x0004;
const RIGHTDOWN: u32 = 0x0008;
const RIGHTUP: u32 = 0x0010;
const WHEEL: u32 = 0x0800;
const HWHEEL: u32 = 0x1000;
const AUTH_PAUSE_LOG: &str = "触摸认证失败次数过多，暂停接受连接 10 秒";

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn temp_record_path(tag: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "dx-input-loop-{}-{}-{}.jsonl",
        std::process::id(),
        id,
        tag
    ))
}

fn wait_for(timeout: Duration, what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    loop {
        if cond() {
            return;
        }
        if start.elapsed() >= timeout {
            panic!("timed out after {timeout:?} waiting for {what}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_records(path: &Path) -> Vec<InjectRecord> {
    let content = std::fs::read_to_string(path).unwrap_or_default();
    content
        .lines()
        .filter_map(|line| {
            let value: dx_core::serde_json::Value = dx_core::serde_json::from_str(line).ok()?;
            Some(InjectRecord {
                flags: value["flags"].as_u64()? as u32,
                dx: value["dx"].as_i64()? as i32,
                dy: value["dy"].as_i64()? as i32,
                data: value["data"].as_u64()? as u32,
            })
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

struct TestServer {
    server: TouchServer,
    port: u16,
    logs: Arc<Mutex<Vec<String>>>,
    notices: Arc<Mutex<Vec<PhoneNotice>>>,
    path: PathBuf,
}

impl TestServer {
    fn start(auth_mode: AuthMode, tweak: impl FnOnce(&mut TouchConfig)) -> Self {
        Self::start_with_prefill(auth_mode, None, tweak)
    }

    fn start_with_prefill(
        auth_mode: AuthMode,
        prefill: Option<&str>,
        tweak: impl FnOnce(&mut TouchConfig),
    ) -> Self {
        let path = temp_record_path("rec");
        if let Some(text) = prefill {
            std::fs::write(&path, text).expect("prefill record file");
        }
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let notices: Arc<Mutex<Vec<PhoneNotice>>> = Arc::new(Mutex::new(Vec::new()));
        let log_handle = Arc::clone(&logs);
        let notice_handle = Arc::clone(&notices);
        let mut config = TouchConfig {
            port: 0,
            bind: "127.0.0.1".to_string(),
            rect: Some(ScreenRect::new(0, 0, 1920, 1080)),
            device: None,
            auth: auth_mode,
            auth_secret: Some(vec![7u8; 32]),
            inject: InjectMode::Record { path: path.clone() },
            log: Arc::new(move |line: &str| {
                log_handle.lock().expect("logs").push(line.to_string());
            }),
            on_notice: Arc::new(move |notice: PhoneNotice| {
                notice_handle.lock().expect("notices").push(notice);
            }),
            double_click_ms: Some(500),
            watchdog_interval: Duration::from_millis(100),
            stuck_after: 30.0,
            sync_ttl: Duration::from_secs(1),
            desktop_override: Some(ScreenRect::new(0, 0, 1920, 1080)),
            auth_window: Duration::from_secs(10),
            auth_cooldown: Duration::from_millis(300),
            auth_fail_threshold: 3,
        };
        tweak(&mut config);
        let mut server = TouchServer::new(config).expect("create server");
        let port = server.start().expect("start server");
        Self {
            server,
            port,
            logs,
            notices,
            path,
        }
    }

    fn logs(&self) -> Vec<String> {
        self.logs.lock().expect("logs").clone()
    }

    fn notices(&self) -> Vec<PhoneNotice> {
        self.notices.lock().expect("notices").clone()
    }

    fn records(&self) -> Vec<InjectRecord> {
        read_records(&self.path)
    }

    fn stats(&self) -> TouchServerStats {
        self.server.stats()
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .expect("read timeout");
        stream.set_nodelay(true).expect("nodelay");
        stream
    }

    fn wait_records(&self, count: usize) -> Vec<InjectRecord> {
        wait_for(
            Duration::from_secs(2),
            &format!("{count} inject records"),
            || self.records().len() >= count,
        );
        self.records()
    }

    fn wait_log(&self, needle: &str) -> Vec<String> {
        wait_for(Duration::from_secs(2), needle, || {
            self.logs().iter().any(|line| line == needle)
        });
        self.logs()
    }
}

fn client_addr(stream: &TcpStream) -> String {
    stream.local_addr().expect("local addr").to_string()
}

fn send_bytes(stream: &mut TcpStream, bytes: &[u8]) {
    stream.write_all(bytes).expect("write");
}

/// Write without asserting success: the server closes the connection as soon as
/// it rejects a record, so follow-up writes may race with that close.
fn try_send_bytes(stream: &mut TcpStream, bytes: &[u8]) {
    let _ = stream.write_all(bytes);
}

fn send_record(stream: &mut TcpStream, record: TouchRecord) {
    send_bytes(stream, &record.encode());
}

/// Records after the four proof records travel ChaCha20-encrypted.
fn send_secure_record(stream: &mut TcpStream, cipher: &mut ChaCha20, record: TouchRecord) {
    let mut bytes = record.encode();
    cipher.apply(&mut bytes);
    send_bytes(stream, &bytes);
}

fn read_challenge(stream: &mut TcpStream) -> u32 {
    let mut buf = [0u8; 9];
    stream.read_exact(&mut buf).expect("read challenge");
    auth::parse_challenge(&buf).expect("valid challenge record")
}

fn authenticate(stream: &mut TcpStream, secret: &[u8]) -> u32 {
    let nonce = read_challenge(stream);
    let proof = auth::proof(secret, nonce);
    for record in auth::response_records(&proof) {
        stream.write_all(&record).expect("write auth response");
    }
    nonce
}

fn assert_closed(stream: &mut TcpStream) {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut buf = [0u8; 64];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return,
            Ok(_) => {
                if Instant::now() >= deadline {
                    panic!("connection still open after draining data");
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if Instant::now() >= deadline {
                    panic!("timed out waiting for connection to close");
                }
            }
            Err(_) => return,
        }
    }
}

#[test]
fn auth_wire_vectors_roundtrip_and_rejection() {
    let secret: Vec<u8> = (0u8..=31).collect();
    let nonce = 0x1122_3344u32;
    let proof = auth::proof(&secret, nonce);
    assert_eq!(hex(&proof), "f1025801822045d2e282f36783648e02");
    assert_eq!(hex(&auth::challenge_record(nonce)), "0701a0010044332211");
    let responses = auth::response_records(&proof);
    let joined: Vec<String> = responses.iter().map(|r| hex(r)).collect();
    assert_eq!(
        joined.join(" "),
        "0701a10100f1025801 0702a10100822045d2 0703a10100e282f367 0704a1010083648e02"
    );
    assert_eq!(
        auth::parse_challenge(&auth::challenge_record(nonce)),
        Some(nonce)
    );
    for (index, record) in responses.iter().enumerate() {
        let parsed = auth::parse_response(record).expect("parse response");
        let z = u32::from_le_bytes([
            proof[index * 4],
            proof[index * 4 + 1],
            proof[index * 4 + 2],
            proof[index * 4 + 3],
        ]);
        assert_eq!(parsed, (index, 0xA101 + index as u16, z));
    }
    let mut bad_action = responses[0];
    bad_action[0] = AUTH_ACTION - 1;
    assert!(auth::parse_response(&bad_action).is_none());
    let mut bad_x = responses[0];
    bad_x[1..3].copy_from_slice(&0xA000u16.to_le_bytes());
    assert!(auth::parse_response(&bad_x).is_none());
    let mut bad_y = responses[0];
    bad_y[3..5].copy_from_slice(&2u16.to_le_bytes());
    assert!(auth::parse_response(&bad_y).is_none());
    assert!(auth::parse_challenge(&responses[0]).is_none());
    let other_secret = vec![8u8; 32];
    assert_ne!(auth::proof(&other_secret, nonce), proof);
    assert_ne!(auth::proof(&secret, nonce ^ 1), proof);
}

#[test]
fn compat_legacy_client_passes_without_auth() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    let addr = client_addr(&client);
    assert!(srv
        .logs()
        .contains(&format!("触摸通道监听 127.0.0.1:{}", srv.port)));
    // The challenge is written to the socket but a legacy client never answers it.
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    send_record(&mut client, TouchRecord::new(MOVE, 200, 200, 0));
    send_record(&mut client, TouchRecord::new(UP, 300, 300, 0));
    let records = srv.wait_records(5);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, MOVE_FLAGS, LEFTUP]
    );
    let rect = ScreenRect::new(0, 0, 1920, 1080);
    let desktop = ScreenRect::new(0, 0, 1920, 1080);
    let (ax, ay) = touch_to_abs(&rect, &desktop, 100, 100);
    assert_eq!(
        (records[0].dx, records[0].dy),
        (i32::from(ax), i32::from(ay))
    );
    let (bx, by) = touch_to_abs(&rect, &desktop, 200, 200);
    assert_eq!(
        (records[2].dx, records[2].dy),
        (i32::from(bx), i32::from(by))
    );
    let (cx, cy) = touch_to_abs(&rect, &desktop, 300, 300);
    assert_eq!(
        (records[3].dx, records[3].dy),
        (i32::from(cx), i32::from(cy))
    );
    let legacy_line = format!("旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）");
    let logs = srv.wait_log(&legacy_line);
    assert!(logs.contains(&format!("触摸通道已连接: {addr}")));
    assert_eq!(srv.stats().legacy_clients, 1);
    assert_eq!(srv.stats().clients, 1);
    assert_eq!(srv.stats().active_client.as_deref(), Some(addr.as_str()));
    assert_eq!(srv.stats().auth_mode, "compat");
    assert_eq!(srv.stats().received, 3);
    assert_eq!(srv.stats().events, 3);
    // A second gesture from the same legacy client does not log or count again.
    send_record(&mut client, TouchRecord::new(DOWN, 400, 400, 0));
    send_record(&mut client, TouchRecord::new(UP, 400, 400, 0));
    srv.wait_records(9);
    wait_for(Duration::from_secs(2), "second gesture processed", || {
        srv.stats().events == 5
    });
    assert_eq!(srv.stats().legacy_clients, 1);
    assert_eq!(
        srv.logs()
            .iter()
            .filter(|line| line.starts_with("旧版手机客户端"))
            .count(),
        1
    );
    assert!(srv.stats().active_client.is_some());
}

#[test]
fn strict_auth_handshake_and_rate_limit() {
    let secret = vec![7u8; 32];
    let secret_for_cfg = secret.clone();
    let srv = TestServer::start(AuthMode::Strict, move |cfg| {
        cfg.auth_secret = Some(secret_for_cfg);
        cfg.auth_fail_threshold = 3;
        cfg.auth_cooldown = Duration::from_millis(700);
    });
    // 1. An authenticated client works end to end.
    let mut good = srv.connect();
    let good_nonce = authenticate(&mut good, &secret);
    let mut good_cipher = auth::touch_cipher(&secret, good_nonce);
    send_secure_record(
        &mut good,
        &mut good_cipher,
        TouchRecord::new(DOWN, 10, 10, 0),
    );
    send_secure_record(&mut good, &mut good_cipher, TouchRecord::new(UP, 20, 20, 0));
    let records = srv.wait_records(4);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]);
    wait_for(Duration::from_secs(2), "authenticated count", || {
        srv.stats().authenticated_clients == 1
    });
    assert_eq!(srv.stats().rejected_auth, 0);
    // 2. Legacy unauthenticated client: its first DOWN is rejected and logged.
    let mut legacy = srv.connect();
    let legacy_addr = client_addr(&legacy);
    let _ = read_challenge(&mut legacy);
    send_record(&mut legacy, TouchRecord::new(DOWN, 30, 30, 0));
    assert_closed(&mut legacy);
    srv.wait_log(&format!("触摸认证失败: {legacy_addr}"));
    wait_for(Duration::from_secs(2), "rejected 1", || {
        srv.stats().rejected_auth == 1
    });
    assert_eq!(
        srv.records().len(),
        4,
        "rejected DOWN must not inject input"
    );
    assert!(srv.stats().active_client.is_none());
    // 3. Wrong proof is rejected after all four chunks (no early accept).
    let mut wrong = srv.connect();
    let wrong_addr = client_addr(&wrong);
    let nonce = read_challenge(&mut wrong);
    let bad_proof = auth::proof(b"not the secret", nonce);
    assert_ne!(bad_proof, auth::proof(&secret, nonce));
    for record in auth::response_records(&bad_proof) {
        send_bytes(&mut wrong, &record);
    }
    assert_closed(&mut wrong);
    srv.wait_log(&format!("触摸认证失败: {wrong_addr}"));
    wait_for(Duration::from_secs(2), "rejected 2", || {
        srv.stats().rejected_auth == 2
    });
    assert_eq!(srv.stats().authenticated_clients, 1);
    // 4. Out-of-order response chunks (index 1 first) fail and hit the threshold.
    let mut out_of_order = srv.connect();
    let ooo_addr = client_addr(&out_of_order);
    let nonce = read_challenge(&mut out_of_order);
    let proof = auth::proof(&secret, nonce);
    let responses = auth::response_records(&proof);
    send_bytes(&mut out_of_order, &responses[1]);
    try_send_bytes(&mut out_of_order, &responses[0]);
    try_send_bytes(&mut out_of_order, &responses[2]);
    try_send_bytes(&mut out_of_order, &responses[3]);
    assert_closed(&mut out_of_order);
    srv.wait_log(&format!("触摸认证失败: {ooo_addr}"));
    let logs = srv.wait_log(AUTH_PAUSE_LOG);
    assert_eq!(
        logs.iter()
            .filter(|line| line.as_str() == AUTH_PAUSE_LOG)
            .count(),
        1
    );
    wait_for(Duration::from_secs(2), "rejected 3", || {
        srv.stats().rejected_auth == 3
    });
    // 5. During the cooldown new connections are closed without a challenge or log.
    let log_count_before = srv.logs().len();
    let mut blocked = srv.connect();
    let mut buf = [0u8; 9];
    let read_result = blocked.read_exact(&mut buf);
    assert!(
        read_result.is_err(),
        "cooldown connection must be closed without a challenge"
    );
    assert_closed(&mut blocked);
    wait_for(Duration::from_secs(2), "rejected 4", || {
        srv.stats().rejected_auth == 4
    });
    assert_eq!(
        srv.logs().len(),
        log_count_before,
        "cooldown rejection must not log"
    );
    assert_eq!(
        srv.logs()
            .iter()
            .filter(|line| line.as_str() == AUTH_PAUSE_LOG)
            .count(),
        1
    );
    // 6. After the cooldown a fresh client gets a challenge and can authenticate.
    std::thread::sleep(Duration::from_millis(800));
    let mut recovered = srv.connect();
    let recovered_nonce = authenticate(&mut recovered, &secret);
    let mut recovered_cipher = auth::touch_cipher(&secret, recovered_nonce);
    send_secure_record(
        &mut recovered,
        &mut recovered_cipher,
        TouchRecord::new(DOWN, 40, 40, 0),
    );
    wait_for(Duration::from_secs(2), "second authenticated", || {
        srv.stats().authenticated_clients == 2
    });
    srv.wait_records(6);
    let stats = srv.stats();
    assert_eq!(stats.rejected_auth, 4);
    assert_eq!(stats.authenticated_clients, 2);
    assert_eq!(stats.legacy_clients, 0);
    assert_eq!(stats.clients, 6);
}

#[test]
fn single_active_takeover_and_old_eof_does_not_release_new_press() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut first = srv.connect();
    let addr_first = client_addr(&first);
    send_record(&mut first, TouchRecord::new(DOWN, 100, 100, 0));
    srv.wait_records(2);
    wait_for(Duration::from_secs(2), "first active", || {
        srv.stats().active_client.as_deref() == Some(addr_first.as_str())
    });
    let mut second = srv.connect();
    let addr_second = client_addr(&second);
    wait_for(Duration::from_secs(2), "second active", || {
        srv.stats().active_client.as_deref() == Some(addr_second.as_str())
    });
    // The old connection is closed by the server: its reader sees EOF after the pending challenge.
    assert_closed(&mut first);
    let records = srv.wait_records(3);
    assert_eq!(records[2].flags, LEFTUP);
    wait_for(Duration::from_secs(2), "takeover log order", || {
        let logs = srv.logs();
        let reset = logs
            .iter()
            .position(|line| line == "触摸手势已被重置（新连接接管）");
        let disco = logs.iter().position(|line| line == "触摸通道已断开");
        let conn = logs
            .iter()
            .position(|line| line == &format!("触摸通道已连接: {addr_second}"));
        matches!((reset, disco, conn), (Some(r), Some(d), Some(c)) if r < d && d < c)
    });
    // The new connection works normally.
    send_record(&mut second, TouchRecord::new(DOWN, 500, 500, 0));
    srv.wait_records(5);
    send_record(&mut second, TouchRecord::new(UP, 500, 500, 0));
    let records = srv.wait_records(7);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, LEFTUP, MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]
    );
    // Hold on the new connection; the old connection's EOF/cleanup must not release it.
    send_record(&mut second, TouchRecord::new(DOWN, 600, 600, 0));
    srv.wait_records(9);
    drop(first);
    std::thread::sleep(Duration::from_millis(150));
    let records = srv.records();
    assert_eq!(records.len(), 9);
    assert_eq!(records[8].flags, LEFTDOWN);
    assert_eq!(
        srv.stats().active_client.as_deref(),
        Some(addr_second.as_str())
    );
    // Only when the active connection disconnects is the press released with 手机断开.
    let _ = second.shutdown(Shutdown::Both);
    drop(second);
    srv.wait_log("触摸手势已被重置（手机断开）");
    let logs = srv.logs();
    let reset_pos = logs
        .iter()
        .position(|line| line == "触摸手势已被重置（手机断开）")
        .expect("reset log");
    let disc_pos = logs
        .iter()
        .rposition(|line| line == "触摸通道已断开")
        .expect("disconnect log");
    assert!(reset_pos < disc_pos);
    let records = srv.wait_records(10);
    assert_eq!(records[9].flags, LEFTUP);
    wait_for(Duration::from_secs(2), "no active client", || {
        srv.stats().active_client.is_none()
    });
    wait_for(Duration::from_secs(2), "second disconnect log", || {
        srv.logs()
            .iter()
            .filter(|line| line.as_str() == "触摸通道已断开")
            .count()
            == 2
    });
}

#[test]
fn double_click_snaps_up_to_first_tap() {
    let srv = TestServer::start(AuthMode::Compat, |cfg| {
        cfg.double_click_ms = Some(500);
    });
    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(DOWN, 1000, 1000, 0));
    send_record(&mut client, TouchRecord::new(UP, 1020, 1005, 0));
    send_record(&mut client, TouchRecord::new(DOWN, 1010, 1010, 0));
    send_record(&mut client, TouchRecord::new(UP, 3000, 3000, 0));
    let records = srv.wait_records(8);
    wait_for(Duration::from_secs(2), "double click counted", || {
        srv.stats().double_clicks == 1
    });
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP, MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]
    );
    let rect = ScreenRect::new(0, 0, 1920, 1080);
    let desktop = ScreenRect::new(0, 0, 1920, 1080);
    let (sx, sy) = touch_to_abs(&rect, &desktop, 1020, 1005);
    // dx-protocol stores the first tap at its UP coordinate; the snap uses
    // that coordinate for the second DOWN and the second UP (never 3000).
    assert_eq!(
        (records[2].dx, records[2].dy),
        (i32::from(sx), i32::from(sy))
    );
    assert_eq!(
        (records[4].dx, records[4].dy),
        (i32::from(sx), i32::from(sy))
    );
    assert_eq!(
        (records[6].dx, records[6].dy),
        (i32::from(sx), i32::from(sy))
    );
    assert_eq!(srv.stats().double_clicks, 1);
}

#[test]
fn drag_move_up_emit_expected_records() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    let rect = ScreenRect::new(0, 0, 1920, 1080);
    let desktop = ScreenRect::new(0, 0, 1920, 1080);
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    srv.wait_records(2);
    send_record(&mut client, TouchRecord::new(MOVE, 200, 200, 0));
    let records = srv.wait_records(3);
    let (mx, my) = touch_to_abs(&rect, &desktop, 200, 200);
    assert_eq!(
        (records[2].dx, records[2].dy),
        (i32::from(mx), i32::from(my))
    );
    send_record(&mut client, TouchRecord::new(MOVE, 300, 300, 0));
    srv.wait_records(4);
    send_record(&mut client, TouchRecord::new(UP, 300, 300, 0));
    let records = srv.wait_records(6);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, MOVE_FLAGS, MOVE_FLAGS, LEFTUP]
    );
    assert!(srv
        .logs()
        .iter()
        .all(|line| !line.starts_with("触摸手势已被重置")));
}

#[test]
fn right_click_emits_right_down_then_right_up() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    let start = Instant::now();
    send_record(&mut client, TouchRecord::new(RCLICK, 400, 400, 0));
    let records = srv.wait_records(3);
    let elapsed = start.elapsed();
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, RIGHTDOWN, RIGHTUP]);
    let rect = ScreenRect::new(0, 0, 1920, 1080);
    let desktop = ScreenRect::new(0, 0, 1920, 1080);
    let (ax, ay) = touch_to_abs(&rect, &desktop, 400, 400);
    assert_eq!(
        (records[0].dx, records[0].dy),
        (i32::from(ax), i32::from(ay))
    );
    assert!(
        elapsed >= Duration::from_millis(20),
        "right click must wait 20ms between down and up: {elapsed:?}"
    );
    assert!(srv
        .logs()
        .iter()
        .all(|line| !line.starts_with("触摸手势已被重置")));
}

#[test]
fn scroll_accumulates_and_orders_vertical_before_horizontal() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    // 40 units of vertical scroll = one 120-delta wheel step.
    send_record(&mut client, scroll_record(0, 40));
    let records = srv.wait_records(1);
    assert_eq!(
        records[0],
        InjectRecord {
            flags: WHEEL,
            dx: 0,
            dy: 0,
            data: 120,
        }
    );
    // Partial scrolls accumulate across records.
    send_record(&mut client, scroll_record(0, 20));
    send_record(&mut client, scroll_record(0, 20));
    let records = srv.wait_records(2);
    assert_eq!(records[1].flags, WHEEL);
    assert_eq!(records[1].data, 120);
    // Both axes cross the threshold: vertical WHEEL comes before horizontal HWHEEL.
    send_record(&mut client, scroll_record(40, 40));
    let records = srv.wait_records(4);
    assert_eq!(records[2].flags, WHEEL);
    assert_eq!(records[2].data, 120);
    assert_eq!(records[3].flags, HWHEEL);
    assert_eq!(records[3].data, 120);
    // Negative scroll uses two's complement data.
    send_record(&mut client, scroll_record(0, -40));
    let records = srv.wait_records(5);
    assert_eq!(
        records[4],
        InjectRecord {
            flags: WHEEL,
            dx: 0,
            dy: 0,
            data: (-120i32) as u32,
        }
    );
    send_record(&mut client, scroll_record(-40, 0));
    let records = srv.wait_records(6);
    assert_eq!(
        records[5],
        InjectRecord {
            flags: HWHEEL,
            dx: 0,
            dy: 0,
            data: (-120i32) as u32,
        }
    );
}

#[test]
fn watchdog_releases_long_held_press() {
    let srv = TestServer::start(AuthMode::Compat, |cfg| {
        cfg.watchdog_interval = Duration::from_millis(50);
        cfg.stuck_after = 0.15;
    });
    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    srv.wait_records(2);
    srv.wait_log("触摸手势已被重置（手机长时间没有动作）");
    let records = srv.wait_records(3);
    assert_eq!(
        records[2],
        InjectRecord {
            flags: LEFTUP,
            dx: 0,
            dy: 0,
            data: 0,
        }
    );
    assert_eq!(
        srv.stats().active_client.as_deref(),
        Some(client_addr(&client).as_str())
    );
}

#[test]
fn scroll_after_stuck_press_releases_then_scrolls() {
    let srv = TestServer::start(AuthMode::Compat, |cfg| {
        cfg.watchdog_interval = Duration::from_secs(30);
        cfg.stuck_after = 1.0;
    });
    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    srv.wait_records(2);
    std::thread::sleep(Duration::from_millis(1100));
    send_record(&mut client, scroll_record(0, 40));
    let records = srv.wait_records(4);
    assert_eq!(records[2].flags, LEFTUP);
    assert_eq!(
        records[3],
        InjectRecord {
            flags: WHEEL,
            dx: 0,
            dy: 0,
            data: 120,
        }
    );
    assert_eq!(
        srv.logs()
            .iter()
            .filter(|line| line.as_str() == "触摸手势已被重置（按住超过 1 秒没有动作）")
            .count(),
        1
    );
}

#[test]
fn notices_notify_callback_and_log_once() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    for code in [1u16, 2, 3, 99] {
        send_record(&mut client, TouchRecord::new(NOTICE, code, 0, 0));
    }
    wait_for(Duration::from_secs(2), "four notices", || {
        srv.notices().len() == 4
    });
    let notices = srv.notices();
    let expected = [
        (1u16, NoticeKind::ScreenOff, "screen_off"),
        (2, NoticeKind::ScreenOn, "screen_on"),
        (3, NoticeKind::AppGone, "app_gone"),
        (99, NoticeKind::Other(99), "other"),
    ];
    for (notice, (code, kind, name)) in notices.iter().zip(expected.iter()) {
        assert_eq!(notice.code, *code);
        assert_eq!(notice.kind, *kind);
        assert_eq!(notice.kind.as_str(), *name);
        assert_eq!(notice.message, notice_text(*code));
    }
    let logs = srv.logs();
    for code in [1u16, 2, 3, 99] {
        let text = notice_text(code);
        assert_eq!(
            logs.iter().filter(|line| line.as_str() == text).count(),
            1,
            "notice text must be logged exactly once: {text}"
        );
    }
    assert_eq!(srv.stats().notices, 4);
    assert!(
        srv.records().is_empty(),
        "NOTICE records must not inject input"
    );
}

#[test]
fn stop_is_fast_idempotent_and_closes_listener_and_connections() {
    let mut srv = TestServer::start(AuthMode::Compat, |_| {});
    let port = srv.port;
    let idle_start = Instant::now();
    srv.server.stop();
    let idle_elapsed = idle_start.elapsed();
    assert!(
        idle_elapsed < Duration::from_millis(300),
        "idle stop took {idle_elapsed:?}"
    );
    srv.server.stop();
    let rebound = std::net::TcpListener::bind(("127.0.0.1", port));
    assert!(
        rebound.is_ok(),
        "port must be free immediately after stop: {rebound:?}"
    );
    drop(rebound);
    let stats = srv.stats();
    assert_eq!(stats.auth_mode, "compat");
    assert!(srv.server.active_client().is_none());
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "listener must be closed after stop"
    );

    let mut srv2 = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv2.connect();
    let addr = client_addr(&client);
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    srv2.wait_records(2);
    srv2.wait_log(&format!("触摸通道已连接: {addr}"));
    let stop_start = Instant::now();
    srv2.server.stop();
    let stop_elapsed = stop_start.elapsed();
    assert!(
        stop_elapsed < Duration::from_secs(2),
        "held stop took {stop_elapsed:?}"
    );
    let records = srv2.records();
    assert_eq!(records.len(), 3);
    assert_eq!(records[2].flags, LEFTUP);
    let logs = srv2.logs();
    let reset_pos = logs
        .iter()
        .position(|line| line == "触摸手势已被重置（触摸服务已停止）")
        .expect("stop release log");
    let disc_pos = logs
        .iter()
        .position(|line| line == "触摸通道已断开")
        .expect("stop disconnect log");
    assert!(reset_pos < disc_pos);
    assert_closed(&mut client);
    srv2.server.stop();
    let log_count = srv2.logs().len();
    srv2.server.stop();
    assert_eq!(srv2.records().len(), 3);
    assert_eq!(srv2.logs().len(), log_count);
    let stats = srv2.stats();
    assert_eq!(stats.clients, 1);
    assert_eq!(stats.events, 1);
    assert!(srv2.server.active_client().is_none());
}

#[test]
fn external_release_reports_held_and_logs_only_when_held() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(MOVE, 100, 100, 0));
    srv.wait_records(1);
    assert!(!srv.server.release("控制窗口已关闭"));
    assert!(srv
        .logs()
        .iter()
        .all(|line| !line.starts_with("触摸手势已被重置")));
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    srv.wait_records(3);
    assert!(srv.server.release("控制窗口已关闭"));
    let records = srv.wait_records(4);
    assert_eq!(records[3].flags, LEFTUP);
    assert_eq!(
        srv.logs()
            .iter()
            .filter(|line| line.as_str() == "触摸手势已被重置（控制窗口已关闭）")
            .count(),
        1
    );
    assert!(!srv.server.release("控制窗口已关闭"));
    assert_eq!(
        srv.logs()
            .iter()
            .filter(|line| line.as_str() == "触摸手势已被重置（控制窗口已关闭）")
            .count(),
        1
    );
    assert_eq!(srv.records().len(), 4);
    assert!(srv.stats().active_client.is_some());
}

#[test]
fn stream_framing_handles_split_multi_and_partial_records() {
    let srv = TestServer::start(AuthMode::Compat, |_| {});
    let mut client = srv.connect();
    let addr = client_addr(&client);
    srv.wait_log(&format!("触摸通道已连接: {addr}"));
    let down = TouchRecord::new(DOWN, 100, 100, 0).encode();
    send_bytes(&mut client, &down[..4]);
    std::thread::sleep(Duration::from_millis(60));
    assert!(
        srv.records().is_empty(),
        "no record may be injected before the ninth byte"
    );
    send_bytes(&mut client, &down[4..]);
    srv.wait_records(2);
    let up = TouchRecord::new(UP, 100, 100, 0).encode();
    send_bytes(&mut client, &up[..5]);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(srv.records().len(), 2);
    send_bytes(&mut client, &up[5..]);
    srv.wait_records(4);
    let mut batch = Vec::new();
    batch.extend_from_slice(&TouchRecord::new(DOWN, 200, 200, 0).encode());
    batch.extend_from_slice(&TouchRecord::new(UP, 300, 300, 0).encode());
    send_bytes(&mut client, &batch);
    let records = srv.wait_records(8);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP, MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]
    );
    // A partial record left over on disconnect is discarded and never leaks.
    let partial = TouchRecord::new(DOWN, 400, 400, 0).encode();
    send_bytes(&mut client, &partial[..4]);
    std::thread::sleep(Duration::from_millis(60));
    let _ = client.shutdown(Shutdown::Both);
    drop(client);
    srv.wait_log("触摸通道已断开");
    assert_eq!(
        srv.records().len(),
        8,
        "partial record must not be injected"
    );
    wait_for(Duration::from_secs(2), "active cleared", || {
        srv.stats().active_client.is_none()
    });
    let mut next = srv.connect();
    send_record(&mut next, TouchRecord::new(DOWN, 500, 500, 0));
    let records = srv.wait_records(10);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(&flags[8..], &[MOVE_FLAGS, LEFTDOWN]);
    wait_for(Duration::from_secs(2), "two clients", || {
        srv.stats().clients == 2
    });
}

#[allow(clippy::too_many_arguments)]
fn send_until_mapping(
    srv: &TestServer,
    client: &mut TcpStream,
    x: u16,
    y: u16,
    expected: (i32, i32),
) -> InjectRecord {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let before = srv.records().len();
        send_record(client, TouchRecord::new(MOVE, x, y, 0));
        wait_for(Duration::from_secs(1), "mapping record", || {
            srv.records().len() > before
        });
        let records = srv.records();
        let last = *records.last().expect("record");
        if (last.dx, last.dy) == expected {
            return last;
        }
        if Instant::now() >= deadline {
            panic!("mapping did not converge: last={last:?} expected={expected:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn mapping_device_sync_ttl_and_record_file_format() {
    let rect = ScreenRect::new(100, 50, 1001, 501);
    let desktop = ScreenRect::new(-1920, 0, 3840, 1080);
    let srv =
        TestServer::start_with_prefill(AuthMode::Compat, Some("stale garbage\n"), move |cfg| {
            cfg.rect = Some(rect);
            cfg.desktop_override = Some(desktop);
        });
    // The record file is truncated when the injector is created.
    assert_eq!(std::fs::read_to_string(&srv.path).expect("read"), "");
    let mut client = srv.connect();
    let mut expected_records = 0usize;
    for &(x, y) in &[(0u16, 0u16), (65535, 65535), (32768, 16384), (12345, 54321)] {
        send_record(&mut client, TouchRecord::new(MOVE, x, y, 0));
        expected_records += 1;
        let records = srv.wait_records(expected_records);
        let record = records[expected_records - 1];
        assert_eq!(record.flags, MOVE_FLAGS);
        assert_eq!(record.data, 0);
        let (ax, ay) = touch_to_abs(&rect, &desktop, x, y);
        assert_eq!((record.dx, record.dy), (i32::from(ax), i32::from(ay)));
        // Compare against the Python formula with at most 1 tick of tolerance.
        let (sx, sy) = screen_point(&rect, x, y);
        let py_x = ((sx - f64::from(desktop.left)) * 65535.0
            / f64::from((desktop.width - 1).max(1)))
        .round() as i64;
        let py_y = ((sy - f64::from(desktop.top)) * 65535.0
            / f64::from((desktop.height - 1).max(1)))
        .round() as i64;
        assert!((i64::from(record.dx) - py_x).abs() <= 1);
        assert!((i64::from(record.dy) - py_y).abs() <= 1);
    }
    // JSONL lines carry exactly the four contract keys.
    let content = std::fs::read_to_string(&srv.path).expect("read record file");
    let mut line_count = 0;
    for line in content.lines() {
        let value: dx_core::serde_json::Value = dx_core::serde_json::from_str(line).expect("jsonl");
        let object = value.as_object().expect("object");
        assert_eq!(object.len(), 4);
        for key in ["flags", "dx", "dy", "data"] {
            assert!(object.contains_key(key), "missing key {key}");
        }
        line_count += 1;
    }
    assert_eq!(line_count, 4);
    // set_rect switches the mapping immediately.
    let rect2 = ScreenRect::new(0, 0, 500, 400);
    srv.server.set_rect(Some(rect2));
    let (ax, ay) = touch_to_abs(&rect2, &desktop, 65535, 65535);
    let mapped = send_until_mapping(
        &srv,
        &mut client,
        65535,
        65535,
        (i32::from(ax), i32::from(ay)),
    );
    assert_eq!(mapped.flags, MOVE_FLAGS);
    // set_device with an unknown device keeps the manual rectangle and logs nothing.
    srv.server
        .set_device(Some("\\\\.\\DISPLAY_DX_INPUT_NONE".to_string()));
    let (bx, by) = touch_to_abs(&rect2, &desktop, 65535, 65535);
    send_until_mapping(
        &srv,
        &mut client,
        65535,
        65535,
        (i32::from(bx), i32::from(by)),
    );
    std::thread::sleep(Duration::from_millis(50));
    assert!(srv
        .logs()
        .iter()
        .all(|line| !line.starts_with("触摸坐标已跟随显示器移动到")));
    srv.server.set_device(None);
    let (cx, cy) = touch_to_abs(&rect2, &desktop, 1000, 1000);
    let mapped = send_until_mapping(
        &srv,
        &mut client,
        1000,
        1000,
        (i32::from(cx), i32::from(cy)),
    );
    assert_eq!(mapped.flags, MOVE_FLAGS);
    // The public recording injector honours the same mapping formula.
    let log: LogSink = Arc::new(|_line: &str| {});
    let (mut injector, records) = recording_injector(log, 500, Some(desktop));
    injector.set_rect(Some(rect));
    injector.move_to(65535, 65535);
    let recorded = records.lock().expect("lock");
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].flags, MOVE_FLAGS);
    let (ox, oy) = touch_to_abs(&rect, &desktop, 65535, 65535);
    assert_eq!(
        (recorded[0].dx, recorded[0].dy),
        (i32::from(ox), i32::from(oy))
    );
}

#[test]
fn off_mode_sends_no_challenge_and_ignores_auth_records() {
    let srv = TestServer::start(AuthMode::Off, |_| {});
    let mut client = srv.connect();
    let addr = client_addr(&client);
    srv.wait_log(&format!("触摸通道已连接: {addr}"));
    let mut buf = [0u8; 9];
    let read = client.read(&mut buf);
    assert!(
        matches!(
            read,
            Err(ref err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                )
        ),
        "off mode must not send a challenge: {read:?}"
    );
    let fake_auth = TouchRecord::new(AUTH_ACTION, 0xA001, 1, 0x1122_3344);
    send_record(&mut client, fake_auth);
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    send_record(&mut client, TouchRecord::new(UP, 100, 100, 0));
    let records = srv.wait_records(4);
    let flags: Vec<u32> = records.iter().map(|r| r.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]);
    let stats = srv.stats();
    assert_eq!(stats.auth_mode, "off");
    assert_eq!(stats.authenticated_clients, 0);
    assert_eq!(stats.rejected_auth, 0);
    assert_eq!(stats.legacy_clients, 0);
    assert_eq!(stats.events, 2);
    // AUTH records are consumed by the server and never reach TouchProcessor.
    assert_eq!(stats.received, 2);
    assert!(srv
        .logs()
        .iter()
        .all(|line| !line.contains("认证") && !line.contains("旧版")));
}
