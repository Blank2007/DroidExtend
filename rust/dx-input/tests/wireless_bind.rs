//! Loopback tests for the configurable touch listener address and the
//! shared-secret `Strict` handshake on a wireless (`0.0.0.0`) bind.
//!
//! All tests bind an ephemeral port and inject only into a `Record` file with a
//! fake desktop override, so the real desktop is never touched.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::crypto::ChaCha20;
use dx_input::{
    auth, AuthMode, InjectMode, InjectRecord, LogSink, PhoneNotice, ScreenRect, TouchConfig,
    TouchServer, TouchServerStats,
};
use dx_protocol::touch::{TouchRecord, DOWN, MOVE, UP};

const MOVE_FLAGS: u32 = 0xC001;
const LEFTDOWN: u32 = 0x0002;
const LEFTUP: u32 = 0x0004;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn temp_record_path(tag: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "dx-input-wireless-{}-{}-{}.jsonl",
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

fn log_sink(logs: &Arc<Mutex<Vec<String>>>) -> LogSink {
    let logs = Arc::clone(logs);
    Arc::new(move |line: &str| logs.lock().expect("logs").push(line.to_string()))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

struct Server {
    server: TouchServer,
    port: u16,
    logs: Arc<Mutex<Vec<String>>>,
    path: PathBuf,
}

impl Server {
    /// Builds a config from `TouchConfig::default()` (so `bind` keeps its
    /// default unless tweaked) plus loopback-safe test overrides.
    fn start(tweak: impl FnOnce(&mut TouchConfig)) -> Self {
        let path = temp_record_path("rec");
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let notices: Arc<Mutex<Vec<PhoneNotice>>> = Arc::new(Mutex::new(Vec::new()));
        let notice_handle = Arc::clone(&notices);
        let mut config = TouchConfig {
            port: 0,
            rect: Some(ScreenRect::new(0, 0, 1920, 1080)),
            device: None,
            inject: InjectMode::Record { path: path.clone() },
            log: log_sink(&logs),
            on_notice: Arc::new(move |notice: PhoneNotice| {
                notice_handle.lock().expect("notices").push(notice);
            }),
            double_click_ms: Some(500),
            watchdog_interval: Duration::from_millis(100),
            stuck_after: 30.0,
            sync_ttl: Duration::from_secs(1),
            desktop_override: Some(ScreenRect::new(0, 0, 1920, 1080)),
            auth_window: Duration::from_secs(10),
            auth_cooldown: Duration::from_millis(500),
            auth_fail_threshold: 3,
            ..TouchConfig::default()
        };
        tweak(&mut config);
        let mut server = TouchServer::new(config).expect("create server");
        let port = server.start().expect("start server");
        Self {
            server,
            port,
            logs,
            path,
        }
    }

    fn logs(&self) -> Vec<String> {
        self.logs.lock().expect("logs").clone()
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
}

fn send_record(stream: &mut TcpStream, record: TouchRecord) {
    stream.write_all(&record.encode()).expect("write record");
}

/// Records after the four proof records travel ChaCha20-encrypted.
fn send_secure_record(stream: &mut TcpStream, cipher: &mut ChaCha20, record: TouchRecord) {
    let mut bytes = record.encode();
    cipher.apply(&mut bytes);
    stream.write_all(&bytes).expect("write record");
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
fn default_touch_config_binds_loopback_and_keeps_legacy_log_prefix() {
    let defaults = TouchConfig::default();
    assert_eq!(defaults.bind, "127.0.0.1");
    assert_eq!(defaults.port, dx_protocol::INPUT_PORT);
    assert_eq!(defaults.auth, AuthMode::Compat);
    assert!(defaults.auth_secret.is_none());

    // No `bind` tweak: the server must use the default loopback address.
    let srv = Server::start(|_| {});
    let logs = srv.logs();
    let expected = format!("触摸通道监听 127.0.0.1:{}", srv.port);
    assert!(logs.contains(&expected), "logs: {logs:?}");
    assert!(
        !logs.iter().any(|line| line.contains("0.0.0.0")),
        "logs: {logs:?}"
    );

    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(DOWN, 100, 100, 0));
    send_record(&mut client, TouchRecord::new(MOVE, 200, 200, 0));
    send_record(&mut client, TouchRecord::new(UP, 300, 300, 0));
    let records = srv.wait_records(5);
    let flags: Vec<u32> = records.iter().map(|record| record.flags).collect();
    assert_eq!(
        flags,
        vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, MOVE_FLAGS, LEFTUP]
    );
    wait_for(Duration::from_secs(2), "first client stats", || {
        srv.stats().clients == 1 && srv.stats().events == 3
    });
    assert_eq!(srv.stats().auth_mode, "compat");
    assert_eq!(srv.stats().legacy_clients, 1);
}

#[test]
fn any_interface_bind_accepts_connections_and_logs_the_actual_address() {
    let srv = Server::start(|config| {
        config.bind = "0.0.0.0".to_string();
        // Default auth mode ("off"): no challenge is sent before touch records.
        config.auth = AuthMode::Off;
    });
    let logs = srv.logs();
    let expected = format!("触摸通道监听 0.0.0.0:{}", srv.port);
    assert!(logs.contains(&expected), "logs: {logs:?}");
    assert!(
        !logs
            .iter()
            .any(|line| line.contains("触摸通道监听 127.0.0.1:")),
        "wildcard bind must not claim loopback only: {logs:?}"
    );
    assert_ne!(srv.port, 0);

    let mut client = srv.connect();
    send_record(&mut client, TouchRecord::new(DOWN, 40, 60, 0));
    send_record(&mut client, TouchRecord::new(UP, 40, 60, 0));
    let records = srv.wait_records(4);
    let flags: Vec<u32> = records.iter().map(|record| record.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]);
    wait_for(Duration::from_secs(2), "wireless client connected", || {
        srv.stats().clients == 1 && srv.stats().active_client.is_some()
    });
    let logs = srv.logs();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("触摸通道已连接: 127.0.0.1:")),
        "logs: {logs:?}"
    );
}

#[test]
fn strict_auth_with_shared_secret_succeeds_for_right_secret_and_rejects_wrong_one() {
    let token: Vec<u8> = (0u8..32)
        .map(|index| index.wrapping_mul(9) ^ 0x5a)
        .collect();
    let secret_for_cfg = token.clone();
    let srv = Server::start(move |config| {
        config.bind = "0.0.0.0".to_string();
        config.auth = AuthMode::Strict;
        config.auth_secret = Some(secret_for_cfg);
    });
    assert_eq!(srv.stats().auth_mode, "strict");

    // 1. Correct shared secret over the wireless bind: challenge/response
    //    (HMAC-SHA256(secret, "DroidExtend touch auth v1" || nonce_le)[..16])
    //    followed by ordinary touch records.
    let mut good = srv.connect();
    let nonce = authenticate(&mut good, &token);
    let mut good_cipher = auth::touch_cipher(&token, nonce);
    send_secure_record(
        &mut good,
        &mut good_cipher,
        TouchRecord::new(DOWN, 10, 10, 0),
    );
    send_secure_record(&mut good, &mut good_cipher, TouchRecord::new(UP, 20, 20, 0));
    let records = srv.wait_records(4);
    let flags: Vec<u32> = records.iter().map(|record| record.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]);
    wait_for(
        Duration::from_secs(2),
        "authenticated client counted",
        || srv.stats().authenticated_clients == 1,
    );
    assert_eq!(srv.stats().rejected_auth, 0);
    assert_eq!(srv.stats().legacy_clients, 0);
    assert!(srv.stats().active_client.is_some());
    let logs = srv.logs();
    assert!(logs.contains(&format!("触摸通道监听 0.0.0.0:{}", srv.port)));
    assert!(
        logs.iter()
            .any(|line| line.starts_with("触摸通道已连接: 127.0.0.1:")),
        "logs: {logs:?}"
    );
    let joined = logs.join("\n").to_lowercase();
    assert!(
        !joined.contains(&hex(&token)),
        "logs leaked the touch secret"
    );

    // 2. Wrong secret (same length, one bit different) is rejected, never
    //    reaches injection, and does not affect the authenticated client.
    let mut wrong_secret = token.clone();
    wrong_secret[31] ^= 0x01;
    let mut bad = srv.connect();
    let bad_addr = bad.local_addr().expect("local addr").to_string();
    let nonce = read_challenge(&mut bad);
    let bad_proof = auth::proof(&wrong_secret, nonce);
    assert_ne!(bad_proof, auth::proof(&token, nonce));
    for record in auth::response_records(&bad_proof) {
        bad.write_all(&record).expect("write bad auth response");
    }
    assert_closed(&mut bad);
    wait_for(Duration::from_secs(2), "rejected_auth == 1", || {
        srv.stats().rejected_auth == 1
    });
    wait_for(Duration::from_secs(2), "rejection logged", || {
        srv.logs()
            .iter()
            .any(|line| line == &format!("触摸认证失败: {bad_addr}"))
    });
    assert_eq!(
        srv.records().len(),
        4,
        "rejected client must not inject input"
    );
    assert_eq!(srv.stats().authenticated_clients, 1);
    assert_eq!(srv.stats().rejected_auth, 1);

    // 3. The service keeps accepting wireless clients after the rejection:
    //    a fresh client with the correct shared secret authenticates and injects.
    //    (dx-input keeps a single active connection; accepting the rejected
    //    peer already took over and closed the first one, as in USB mode.)
    let mut second_good = srv.connect();
    let second_nonce = authenticate(&mut second_good, &token);
    let mut second_cipher = auth::touch_cipher(&token, second_nonce);
    send_secure_record(
        &mut second_good,
        &mut second_cipher,
        TouchRecord::new(DOWN, 30, 30, 0),
    );
    send_secure_record(
        &mut second_good,
        &mut second_cipher,
        TouchRecord::new(UP, 40, 40, 0),
    );
    let records = srv.wait_records(8);
    let flags: Vec<u32> = records[4..8].iter().map(|record| record.flags).collect();
    assert_eq!(flags, vec![MOVE_FLAGS, LEFTDOWN, MOVE_FLAGS, LEFTUP]);
    wait_for(
        Duration::from_secs(2),
        "second authenticated client",
        || srv.stats().authenticated_clients == 2,
    );
    assert_eq!(srv.stats().rejected_auth, 1);
    assert_eq!(srv.stats().legacy_clients, 0);
}
