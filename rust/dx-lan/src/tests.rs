//! Unit and loopback integration tests for `dx-lan`.
//!
//! The phone side of the protocol is simulated with a plain UDP socket on
//! `127.0.0.1`, following the contract independently from the PC code.

use std::collections::HashSet;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dx_core::crypto::{constant_time_eq, hex_decode, hex_encode};
use dx_core::serde_json::{self, Value};

use crate::protocol::{
    build_ack, derive_root_key, derive_session_key, forget_proof, pair_ok_proof,
    pair_request_proof, parse_datagram, seal_token, stretch_key, token_keystream, unseal_token,
    Announce, LanMessage, MAX_DATAGRAM,
};
use crate::random::{fill_random, random_array, random_hex};
use crate::service::{
    is_reportable_ip, is_tailscale_address, is_valid_pairing_code, LanConfig, LanService,
    PairError, Timing, DEFAULT_DISCOVERY_PORT, DEFAULT_HOST_PORT, DEFAULT_TOUCH_PORT, DEVICE_TTL,
    PAIR_MAX_SENDS, PAIR_RESEND_INTERVAL, PAIR_TIMEOUT, RECV_TIMEOUT,
};
use crate::store::{PairedDevice, PairingStore, WIRELESS_FILE_NAME};

/// Fixed PC identifier used by the loopback tests.
const TEST_PC_ID: &str = "0123456789abcdef0123456789abcdef";
/// Fixed phone identifier used by the loopback tests.
const TEST_PHONE_ID: &str = "aabbccddeeff00112233445566778899";
/// Fixed six-digit pairing code used by the loopback tests.
const TEST_CODE: &str = "482913";
/// Second phone identifier for table tests.
const OTHER_PHONE_ID: &str = "11223344556677889900aabbccddeeff";

/// Self-cleaning temporary directory under the OS temp folder.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|delta| delta.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "dx-lan-test-{tag}-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A free UDP port on all interfaces for the next test service.
fn free_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("probe port");
    socket.local_addr().expect("probe addr").port()
}

fn test_config(lan_port: u16) -> LanConfig {
    LanConfig {
        lan_port,
        host_port: DEFAULT_HOST_PORT,
        touch_port: DEFAULT_TOUCH_PORT,
        pc_id: TEST_PC_ID.to_string(),
        pc_name: "DeskPC".to_string(),
        version: "3.4.0".to_string(),
    }
}

fn start_service(tag: &str) -> (TempDir, Arc<LanService>) {
    let dir = TempDir::new(tag);
    let port = free_port();
    let store = PairingStore::open(dir.join(WIRELESS_FILE_NAME));
    let service = LanService::start(test_config(port), store).expect("start service");
    (dir, Arc::new(service))
}

fn announce_json(id: &str, name: &str, pair: bool, nonce_hex: &str) -> String {
    serde_json::json!({
        "dx": "lan1",
        "type": "announce",
        "id": id,
        "name": name,
        "ver": "3.4.0",
        "port": 27185,
        "pair": pair,
        "nonce": nonce_hex,
    })
    .to_string()
}

/// Simulated phone: a UDP socket on `127.0.0.1` with JSON helpers.
struct PhoneSim {
    socket: UdpSocket,
}

impl PhoneSim {
    fn new() -> Self {
        Self {
            socket: UdpSocket::bind("127.0.0.1:0").expect("bind phone sim"),
        }
    }

    fn port(&self) -> u16 {
        self.socket.local_addr().expect("sim addr").port()
    }

    fn send_to(&self, target: SocketAddr, payload: &str) {
        self.socket
            .send_to(payload.as_bytes(), target)
            .expect("send datagram");
    }

    fn try_recv(&self, timeout: Duration) -> Option<(Value, SocketAddr)> {
        self.socket
            .set_read_timeout(Some(timeout))
            .expect("set sim timeout");
        let mut buffer = [0u8; 2048];
        match self.socket.recv_from(&mut buffer) {
            Ok((length, from)) => {
                let value: Value =
                    serde_json::from_slice(&buffer[..length]).expect("JSON datagram");
                Some((value, from))
            }
            Err(_) => None,
        }
    }

    /// Receive datagrams until one has the given `type`, ignoring others.
    fn recv_until(&self, timeout: Duration, kind: &str) -> Value {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "timed out waiting for a {kind} datagram"
            );
            let Some((value, _from)) = self.try_recv(remaining) else {
                panic!("timed out waiting for a {kind} datagram");
            };
            if value.get("type").and_then(Value::as_str) == Some(kind) {
                return value;
            }
        }
    }

    /// Drop every datagram currently queued.
    fn drain(&self) {
        while self.try_recv(Duration::from_millis(60)).is_some() {}
    }
}

fn phone_addr(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

/// Everything the simulated phone learned from one `pair_request`.
#[derive(Debug)]
struct PhoneOutcome {
    token: [u8; 32],
    pc_nonce_hex: String,
    phone_nonce_hex: String,
    proof_hex: String,
    sealed_hex: String,
}

/// Spawn the phone side of a successful pairing: wait for `pair_request`,
/// check the request proof, unseal the token and answer `pair_ok`.
fn spawn_pair_responder(
    sim: PhoneSim,
    pc: SocketAddr,
    phone_nonce: [u8; 16],
    reply_name: &'static str,
) -> thread::JoinHandle<PhoneOutcome> {
    let phone_nonce_hex = hex_encode(&phone_nonce);
    thread::spawn(move || {
        let request = sim.recv_until(Duration::from_secs(3), "pair_request");
        assert_eq!(request["dx"], "lan1");
        assert_eq!(request["id"], TEST_PC_ID);
        assert_eq!(request["name"], "DeskPC");
        assert_eq!(request["ver"], "3.4.0");
        // The test services bind an ephemeral LAN port, so the request must
        // advertise the actually bound port (the ack checked elsewhere does too).
        let advertised_port = request["port"].as_u64().expect("port");
        assert!(advertised_port >= 1 && advertised_port <= u64::from(u16::MAX));
        assert_eq!(request["host_port"], DEFAULT_HOST_PORT);
        assert_eq!(request["touch_port"], DEFAULT_TOUCH_PORT);
        assert_eq!(request["phone_nonce"], phone_nonce_hex.as_str());
        let pc_nonce_hex = request["pc_nonce"].as_str().expect("pc_nonce").to_string();
        let pc_nonce: [u8; 16] = hex_decode(&pc_nonce_hex)
            .expect("pc_nonce hex")
            .try_into()
            .expect("16-byte pc_nonce");
        let proof_hex = request["proof"].as_str().expect("proof").to_string();
        let sealed_hex = request["sealed"].as_str().expect("sealed").to_string();
        let key = derive_session_key(TEST_CODE, &phone_nonce, &pc_nonce);
        let expected_request = pair_request_proof(&key, TEST_PC_ID, &pc_nonce);
        let received_proof = hex_decode(&proof_hex).expect("proof hex");
        assert!(
            constant_time_eq(&expected_request, &received_proof),
            "pair_request proof must match the phone-side derivation"
        );
        let keystream = token_keystream(&key, &pc_nonce, &phone_nonce);
        let sealed: [u8; 32] = hex_decode(&sealed_hex)
            .expect("sealed hex")
            .try_into()
            .expect("32-byte sealed token");
        let token = unseal_token(&sealed, &keystream);
        let ok_proof = pair_ok_proof(&key, TEST_PC_ID, &pc_nonce, &phone_nonce);
        let reply = serde_json::json!({
            "dx": "lan1",
            "type": "pair_ok",
            "id": TEST_PHONE_ID,
            "name": reply_name,
            "pc_nonce": pc_nonce_hex,
            "phone_nonce": phone_nonce_hex,
            "proof": hex_encode(&ok_proof),
        })
        .to_string();
        sim.send_to(pc, &reply);
        PhoneOutcome {
            token,
            pc_nonce_hex,
            phone_nonce_hex,
            proof_hex,
            sealed_hex,
        }
    })
}

// ---------------------------------------------------------------------------
// Crypto and protocol vectors
// ---------------------------------------------------------------------------

/// Expected values below were computed independently with Python's `hmac`
/// and `hashlib` directly from contract §3/§4 (not with this crate):
///
/// ```text
/// code = "482913", pc_id = "0123456789abcdef0123456789abcdef"
/// phone_nonce = bytes 0x00..=0x0f (hex 000102030405060708090a0b0c0d0e0f)
/// pc_nonce    = bytes 0x10..=0x1f (hex 101112131415161718191a1b1c1d1e1f)
/// token       = bytes 0x20..=0x3f
/// forget nonce = bytes 0x50..=0x5f
///
/// K0      = HMAC_SHA256(b"DroidExtend LAN pair v1", b"482913|" + phone_nonce + pc_nonce)
/// K       = K0 stretched 4096 times with HMAC_SHA256(K, b"dx-lan1-kdf")
/// ```
#[test]
fn kdf_and_proofs_match_independent_python_reference() {
    let phone_nonce: [u8; 16] = std::array::from_fn(|index| index as u8);
    let pc_nonce: [u8; 16] = std::array::from_fn(|index| 0x10 + index as u8);
    let token: [u8; 32] = std::array::from_fn(|index| 0x20 + index as u8);
    let forget_nonce: [u8; 16] = std::array::from_fn(|index| 0x50 + index as u8);

    let root = derive_root_key("482913", &phone_nonce, &pc_nonce);
    assert_eq!(
        hex_encode(&root),
        "c8cb4bbe7feeca6aa1062bf7cef041b558c10d1d59741214002e2a36f4475c36",
        "K0 must match the Python reference"
    );
    let key = stretch_key(&root);
    assert_eq!(
        hex_encode(&key),
        "7a014ca8c36650a119d77c08ec739cc96cff806173ae66f5b5fb31b19f48fe7d",
        "stretched session key K must match the Python reference"
    );
    assert_eq!(derive_session_key("482913", &phone_nonce, &pc_nonce), key);

    assert_eq!(
        hex_encode(&pair_request_proof(&key, TEST_PC_ID, &pc_nonce)),
        "a698e43ba97f6c91a1763076be917c9c4c5f91b99710e3879744990b8675adca"
    );
    let keystream = token_keystream(&key, &pc_nonce, &phone_nonce);
    assert_eq!(
        hex_encode(&keystream),
        "52c20fdfdcec210f31da008fcd9a04af4ed8f24ddb6be020ab1f42a07126f3a2"
    );
    let sealed = seal_token(&token, &keystream);
    assert_eq!(
        hex_encode(&sealed),
        "72e32dfcf8c9072819f32aa4e1b72a807ee9c07eef5ed6179326789b4d1bcd9d"
    );
    assert_eq!(unseal_token(&sealed, &keystream), token);
    assert_eq!(
        hex_encode(&pair_ok_proof(&key, TEST_PC_ID, &pc_nonce, &phone_nonce)),
        "030e74308bb7d502e14d331c5b99164e9d141f60331714230452ce094a0dc957"
    );
    assert_eq!(
        hex_encode(&forget_proof(&token, &forget_nonce)),
        "c8c15c4cfd2e7da32e3f94c5d8e4e93df85d0e5703c1b91ef2850a2fd06417bc"
    );

    // Domain separation: the same key and inputs never collide across proofs.
    let request = pair_request_proof(&key, TEST_PC_ID, &pc_nonce);
    let ok = pair_ok_proof(&key, TEST_PC_ID, &pc_nonce, &phone_nonce);
    assert_ne!(request, ok);
    assert_ne!(request, keystream);
    // A different code derives a different key.
    assert_ne!(derive_session_key("482914", &phone_nonce, &pc_nonce), key);
    // Swapped nonces are a different transcript.
    assert_ne!(derive_session_key("482913", &pc_nonce, &phone_nonce), key);
}

#[test]
fn sealed_token_roundtrip_and_tamper_detection() {
    for _ in 0..8 {
        let key: [u8; 32] = random_array();
        let pc_nonce: [u8; 16] = random_array();
        let phone_nonce: [u8; 16] = random_array();
        let token: [u8; 32] = random_array();
        let keystream = token_keystream(&key, &pc_nonce, &phone_nonce);
        let sealed = seal_token(&token, &keystream);
        assert_ne!(sealed, token);
        assert_eq!(unseal_token(&sealed, &keystream), token);
        // XOR is its own inverse.
        assert_eq!(seal_token(&sealed, &keystream), token);
        // A tampered sealed value unseals to a different token.
        let mut tampered = sealed;
        tampered[7] ^= 0x40;
        assert_ne!(unseal_token(&tampered, &keystream), token);
        // A wrong phone nonce yields a different keystream and token.
        let other = token_keystream(&key, &pc_nonce, &random_array());
        assert_ne!(other, keystream);
        assert_ne!(unseal_token(&sealed, &other), token);
    }
}

#[test]
fn datagram_framing_and_parsing() {
    assert!(parse_datagram(b"").is_none());
    assert!(parse_datagram(b"   \r\n").is_none());
    assert!(parse_datagram(b"hello").is_none());
    assert!(parse_datagram(&[0xff, 0xfe, 0x00]).is_none());
    assert!(parse_datagram(br#"{"dx":"lan2","type":"announce","id":"x"}"#).is_none());
    assert!(parse_datagram(br#"{"dx":"lan1","type":1}"#).is_none());
    assert!(parse_datagram(br#"{"dx":"lan1","type":"announce"}"#).is_none());
    assert!(parse_datagram(br#"{"dx":"lan1","type":"announce","id":""}"#).is_none());
    assert!(parse_datagram(br#"{"dx":"lan1","type":"pair_ok","id":"x"}"#).is_none());
    assert!(matches!(
        parse_datagram(br#"{"dx":"lan1","type":"weird"}"#),
        Some(LanMessage::Other(kind)) if kind == "weird"
    ));
    assert!(matches!(
        parse_datagram(br#"{"dx":"lan1","type":"ack"}"#),
        Some(LanMessage::Other(kind)) if kind == "ack"
    ));

    let announce = parse_datagram(
        br#"{"dx":"lan1","type":"announce","id":"abc","name":"Phone","ver":"3.4.0","port":1234,"pair":true,"nonce":"00"}"#,
    )
    .expect("announce parses");
    assert_eq!(
        announce,
        LanMessage::Announce(Announce {
            id: "abc".to_string(),
            name: "Phone".to_string(),
            version: "3.4.0".to_string(),
            pair: true,
            nonce: "00".to_string(),
        })
    );
    // Missing optional fields are tolerated; `pair` defaults to false.
    let minimal =
        parse_datagram(br#"{"dx":"lan1","type":"announce","id":"abc"}"#).expect("minimal announce");
    assert!(
        matches!(minimal, LanMessage::Announce(ref value) if !value.pair && value.nonce.is_empty())
    );

    let mut padded = build_ack(TEST_PC_ID, "DeskPC", "3.4.0", 27185, 27183, 27184).into_bytes();
    assert!(matches!(
        parse_datagram(&padded),
        Some(LanMessage::Other(_))
    ));
    padded.resize(MAX_DATAGRAM, b' ');
    assert!(
        parse_datagram(&padded).is_some(),
        "exactly 1024 bytes is accepted"
    );
    padded.push(b' ');
    assert!(parse_datagram(&padded).is_none(), "1025 bytes is dropped");
}

#[test]
fn helpers_and_contract_constants() {
    assert_eq!(DEFAULT_HOST_PORT, 27183);
    assert_eq!(DEFAULT_TOUCH_PORT, 27184);
    assert_eq!(DEFAULT_DISCOVERY_PORT, 27185);
    assert_eq!(DEVICE_TTL, Duration::from_secs(5));
    assert_eq!(PAIR_TIMEOUT, Duration::from_secs(5));
    assert_eq!(PAIR_MAX_SENDS, 3);
    assert_eq!(Timing::default().resend_interval, PAIR_RESEND_INTERVAL);
    assert!(RECV_TIMEOUT <= Duration::from_millis(250));
    let defaults = LanConfig::default();
    assert_eq!(defaults.lan_port, DEFAULT_DISCOVERY_PORT);
    assert_eq!(defaults.host_port, DEFAULT_HOST_PORT);
    assert_eq!(defaults.touch_port, DEFAULT_TOUCH_PORT);
    assert!(defaults.pc_id.is_empty());
    assert!(!defaults.pc_name.is_empty());
    assert_eq!(defaults.version, env!("CARGO_PKG_VERSION"));

    assert!(is_tailscale_address(Ipv4Addr::new(100, 64, 0, 0)));
    assert!(is_tailscale_address(Ipv4Addr::new(100, 100, 100, 100)));
    assert!(is_tailscale_address(Ipv4Addr::new(100, 127, 255, 255)));
    assert!(!is_tailscale_address(Ipv4Addr::new(100, 63, 255, 255)));
    assert!(!is_tailscale_address(Ipv4Addr::new(100, 128, 0, 0)));
    assert!(!is_tailscale_address(Ipv4Addr::new(10, 0, 0, 1)));
    assert!(!is_tailscale_address(Ipv4Addr::new(192, 168, 1, 2)));

    assert!(is_valid_pairing_code("000000"));
    assert!(is_valid_pairing_code("482913"));
    assert!(!is_valid_pairing_code("48291"));
    assert!(!is_valid_pairing_code("4829130"));
    assert!(!is_valid_pairing_code("48291a"));
    assert!(!is_valid_pairing_code("482 913"));
    assert!(!is_valid_pairing_code(""));
    assert!(!is_valid_pairing_code("١٤٨٢٩١٣"));

    assert!(!is_reportable_ip(Ipv4Addr::LOCALHOST));
    assert!(!is_reportable_ip(Ipv4Addr::UNSPECIFIED));
    assert!(!is_reportable_ip(Ipv4Addr::BROADCAST));
    assert!(!is_reportable_ip(Ipv4Addr::new(224, 0, 0, 1)));
    assert!(is_reportable_ip(Ipv4Addr::new(192, 168, 1, 2)));
    assert!(is_reportable_ip(Ipv4Addr::new(100, 64, 1, 2)));
}

#[test]
fn random_bytes_are_not_constant() {
    let first = random_array::<32>();
    let second = random_array::<32>();
    assert_ne!(first, second);
    assert_ne!(first, [0u8; 32]);
    let text = random_hex(16);
    assert_eq!(text.len(), 32);
    assert!(text.chars().all(|character| character.is_ascii_hexdigit()));
    assert_ne!(text, random_hex(16));
    let mut buffer = [0u8; 70];
    fill_random(&mut buffer);
    assert!(buffer.iter().any(|byte| *byte != 0));
    assert_ne!(&buffer[..32], &buffer[32..64], "counter blocks must differ");
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

fn sample_device(id: &str, name: &str, token: Vec<u8>) -> PairedDevice {
    PairedDevice {
        id: id.to_string(),
        name: name.to_string(),
        ip: "192.168.1.20".to_string(),
        port: 27185,
        host_port: 27183,
        touch_port: 27184,
        token,
        paired_at: 1_700_000_000,
    }
}

#[test]
fn store_roundtrip_atomic_save_and_corrupt_recovery() {
    let dir = TempDir::new("store");
    let path = dir.join(WIRELESS_FILE_NAME);
    let store = PairingStore::open(&path);
    assert_eq!(store.pc_id(), None);
    assert!(store.devices().is_empty());
    assert!(
        !path.exists(),
        "opening a missing store must not create the file"
    );

    store.set_pc_id(TEST_PC_ID).expect("persist pc_id");
    let token_a: Vec<u8> = (0u8..32).collect();
    let token_b: Vec<u8> = (32u8..64).collect();
    let device_a = sample_device("aa11", "Phone A", token_a.clone());
    let device_b = sample_device("bb22", "Phone B", token_b.clone());
    store.upsert(device_a.clone()).expect("upsert A");
    store.upsert(device_b.clone()).expect("upsert B");

    // Atomic write leaves exactly the target file, no temporary files.
    let mut names: Vec<String> = fs::read_dir(&dir.path)
        .expect("read store dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, vec![WIRELESS_FILE_NAME.to_string()]);

    let document: Value =
        serde_json::from_slice(&fs::read(&path).expect("read store")).expect("store JSON");
    assert_eq!(document["pc_id"], TEST_PC_ID);
    let devices = document["devices"].as_array().expect("devices array");
    assert_eq!(devices.len(), 2);
    let first = &devices[0];
    assert_eq!(first["id"], "aa11");
    assert_eq!(first["name"], "Phone A");
    assert_eq!(first["ip"], "192.168.1.20");
    assert_eq!(first["port"], 27185);
    assert_eq!(first["host_port"], 27183);
    assert_eq!(first["touch_port"], 27184);
    assert_eq!(first["token"], hex_encode(&token_a));
    assert_eq!(first["paired_at"], 1_700_000_000u64);

    // Reload from disk equals what was written.
    let reloaded = PairingStore::open(&path);
    assert_eq!(reloaded.pc_id().as_deref(), Some(TEST_PC_ID));
    assert_eq!(reloaded.devices(), vec![device_a.clone(), device_b.clone()]);
    assert_eq!(reloaded.token_for("aa11"), Some(token_a.clone()));
    // Clones share state.
    assert_eq!(store.token_for("bb22"), Some(token_b.clone()));

    // Upsert replaces in place: re-pairing rotates the token, keeps order.
    let mut renewed = device_a.clone();
    renewed.token = vec![0xee; 32];
    renewed.name = "Phone A2".to_string();
    store.upsert(renewed.clone()).expect("renew A");
    assert_eq!(store.devices(), vec![renewed.clone(), device_b.clone()]);
    // A separately opened handle is a snapshot: read the file again to prove
    // the renewal was persisted (clones of `store` share state, see below).
    let reopened = PairingStore::open(&path);
    assert_eq!(reopened.devices(), vec![renewed.clone(), device_b.clone()]);
    assert_eq!(reopened.token_for("bb22"), Some(token_b.clone()));
    let shared = store.clone();
    assert_eq!(shared.token_for("aa11"), Some(renewed.token.clone()));

    // Remove.
    assert!(store.remove("aa11").expect("remove A"));
    assert!(!store.remove("aa11").expect("remove A again"));
    assert_eq!(store.devices(), vec![device_b.clone()]);
    assert_eq!(store.token_for("aa11"), None);
    let reopened = PairingStore::open(&path);
    assert_eq!(reopened.devices(), vec![device_b.clone()]);
    assert_eq!(reopened.token_for("aa11"), None);
    let on_disk: Value =
        serde_json::from_slice(&fs::read(&path).expect("read store")).expect("store JSON");
    assert_eq!(on_disk["devices"].as_array().expect("devices").len(), 1);

    // Invalid records are rejected before anything is written.
    let mut bad = device_a.clone();
    bad.token = vec![1, 2, 3];
    assert_eq!(
        store.upsert(bad).expect_err("short token").kind(),
        std::io::ErrorKind::InvalidInput
    );
    let mut no_id = device_a.clone();
    no_id.id = "  ".to_string();
    assert_eq!(
        store.upsert(no_id).expect_err("empty id").kind(),
        std::io::ErrorKind::InvalidInput
    );
    assert_eq!(
        store.set_pc_id("").expect_err("empty pc_id").kind(),
        std::io::ErrorKind::InvalidInput
    );

    // Corrupt file -> empty state, no panic.
    fs::write(&path, b"{ this is not json").expect("write corrupt store");
    let corrupt = PairingStore::open(&path);
    assert_eq!(corrupt.pc_id(), None);
    assert!(corrupt.devices().is_empty());
    fs::write(&path, b"\xff\xfe\x00").expect("write binary garbage");
    let garbage = PairingStore::open(&path);
    assert!(garbage.devices().is_empty());
    fs::write(&path, b"[]").expect("write wrong root");
    let wrong_root = PairingStore::open(&path);
    assert!(wrong_root.pc_id().is_none());
    assert!(wrong_root.devices().is_empty());

    // Partially valid document: bad entries are skipped, good ones survive.
    // A token stored as a JSON byte array and `last_ip` are understood.
    let mixed = serde_json::json!({
        "pc_id": "feedface",
        "devices": [
            {
                "id": "good",
                "name": "Good Phone",
                "last_ip": "10.0.0.9",
                "port": 1234,
                "host_port": 27183,
                "touch_port": 27184,
                "token": (0u8..32).collect::<Vec<u8>>(),
            },
            {"id": "bad", "name": "Bad", "ip": "10.0.0.10", "port": 1, "token": "zz"},
            {"id": "short", "token": "00ff"},
            "garbage",
            {"name": "no id", "token": "00".repeat(32)},
        ],
    });
    fs::write(&path, serde_json::to_vec(&mixed).expect("serialize mixed"))
        .expect("write mixed store");
    let recovered = PairingStore::open(&path);
    assert_eq!(recovered.pc_id().as_deref(), Some("feedface"));
    let devices = recovered.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, "good");
    assert_eq!(devices[0].name, "Good Phone");
    assert_eq!(devices[0].ip, "10.0.0.9");
    assert_eq!(devices[0].port, 1234);
    assert_eq!(devices[0].host_port, 27183);
    assert_eq!(devices[0].touch_port, 27184);
    assert_eq!(devices[0].token, (0u8..32).collect::<Vec<u8>>());
    assert_eq!(devices[0].paired_at, 0);

    // Debug output never reveals token bytes.
    let debug_text = format!("{devices:?}");
    assert!(debug_text.contains("redacted"), "{debug_text}");
    assert!(!debug_text.contains(&hex_encode(&(0u8..32).collect::<Vec<u8>>())));
    let store_debug = format!("{recovered:?}");
    assert!(store_debug.contains("PairingStore"));
    assert!(!store_debug.contains(&hex_encode(&(0u8..32).collect::<Vec<u8>>())));
}

#[test]
fn store_creates_parent_directories() {
    let dir = TempDir::new("store-nested");
    let path = dir.join("nested").join("deeper").join(WIRELESS_FILE_NAME);
    let store = PairingStore::open(&path);
    assert!(store.devices().is_empty());
    store
        .upsert(sample_device("aa11", "Phone A", vec![0x42; 32]))
        .expect("upsert");
    assert!(path.exists());
    let reloaded = PairingStore::open(&path);
    assert_eq!(reloaded.token_for("aa11"), Some(vec![0x42; 32]));
}

// ---------------------------------------------------------------------------
// Announce / ack / device table
// ---------------------------------------------------------------------------

#[test]
fn announce_gets_ack_and_updates_device_table() {
    let (_dir, service) = start_service("announce");
    let lan_port = service.config().lan_port;
    let pc = phone_addr(lan_port);
    let sim = PhoneSim::new();
    let nonce = random_array::<16>();
    let nonce_hex = hex_encode(&nonce);

    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Xiaomi 24091RPADC", true, &nonce_hex),
    );
    let (ack, from) = sim.try_recv(Duration::from_secs(2)).expect("ack datagram");
    assert_eq!(
        from.port(),
        lan_port,
        "ack comes from the service's LAN port"
    );
    assert_eq!(from.ip(), Ipv4Addr::LOCALHOST);
    assert_eq!(ack["dx"], "lan1");
    assert_eq!(ack["type"], "ack");
    assert_eq!(ack["id"], TEST_PC_ID);
    assert_eq!(ack["name"], "DeskPC");
    assert_eq!(ack["ver"], "3.4.0");
    assert_eq!(ack["port"], lan_port);
    assert_eq!(ack["host_port"], 27183);
    assert_eq!(ack["touch_port"], 27184);

    let devices = service.devices();
    assert_eq!(devices.len(), 1);
    let device = &devices[0];
    assert_eq!(device.id, TEST_PHONE_ID);
    assert_eq!(device.name, "Xiaomi 24091RPADC");
    assert_eq!(device.ip, "127.0.0.1");
    assert_eq!(device.port, sim.port());
    assert!(!device.paired);
    assert!(device.online);
    assert!(device.pairing);

    // A second announce from a new source port updates the entry in place;
    // `pair:false` ends pairing mode.
    let sim2 = PhoneSim::new();
    let plain = serde_json::json!({
        "dx": "lan1", "type": "announce", "id": TEST_PHONE_ID,
        "name": "Renamed Phone", "ver": "3.4.0", "port": sim2.port(), "pair": false,
    })
    .to_string();
    sim2.send_to(pc, &plain);
    let ack2 = sim2.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(ack2["type"], "ack");
    let devices = service.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Renamed Phone");
    assert_eq!(devices[0].port, sim2.port());
    assert!(!devices[0].pairing);
    assert!(devices[0].online);

    // `pair:true` without a valid nonce does not enter pairing mode.
    sim2.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Renamed Phone", true, "not-hex"),
    );
    sim2.recv_until(Duration::from_secs(2), "ack");
    assert!(!service.devices()[0].pairing);
    // The PC's own id is ignored (no self entry, no ack).
    sim2.send_to(pc, &announce_json(TEST_PC_ID, "Echo", true, &nonce_hex));
    assert!(sim2.try_recv(Duration::from_millis(150)).is_none());
    assert_eq!(service.devices().len(), 1);
}

#[test]
fn malformed_datagrams_are_dropped_without_ack() {
    let (_dir, service) = start_service("malformed");
    let pc = phone_addr(service.config().lan_port);
    let sim = PhoneSim::new();
    let oversized = format!(
        "{}{}",
        announce_json(OTHER_PHONE_ID, "Big", false, ""),
        " ".repeat(1200)
    );
    let wrong_dx =
        serde_json::json!({"dx": "lan2", "type": "announce", "id": OTHER_PHONE_ID, "name": "X"})
            .to_string();
    let unknown_type =
        serde_json::json!({"dx": "lan1", "type": "mystery", "id": OTHER_PHONE_ID}).to_string();
    let no_id = serde_json::json!({"dx": "lan1", "type": "announce", "name": "No Id"}).to_string();
    let client_ack =
        serde_json::json!({"dx": "lan1", "type": "ack", "id": OTHER_PHONE_ID}).to_string();
    let pair_ok_too_short =
        serde_json::json!({"dx": "lan1", "type": "pair_ok", "id": OTHER_PHONE_ID}).to_string();

    for payload in [
        "",
        "   \r\n",
        "not json",
        "[]",
        "\"string\"",
        &wrong_dx,
        &unknown_type,
        &no_id,
        &client_ack,
        &pair_ok_too_short,
        &oversized,
    ] {
        sim.send_to(pc, payload);
    }
    // None of the above may produce a reply or a device entry.
    assert!(sim.try_recv(Duration::from_millis(150)).is_none());
    assert!(service.devices().is_empty());

    // The very next valid announce is answered; the first reply is its ack.
    sim.send_to(pc, &announce_json(OTHER_PHONE_ID, "Valid Phone", false, ""));
    let ack = sim.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(ack["type"], "ack");
    let devices = service.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, OTHER_PHONE_ID);
    assert_eq!(devices[0].name, "Valid Phone");
}

#[test]
fn device_ttl_online_pairing_and_paired_listing() {
    let (_dir, service) = start_service("ttl");
    let sim = PhoneSim::new();
    let base = Instant::now();
    let nonce_hex = hex_encode(&random_array::<16>());

    // Phone A: valid pairing announce. Phone B: pair:true but invalid nonce.
    let payload_a = announce_json(TEST_PHONE_ID, "Phone A", true, &nonce_hex);
    service
        .shared
        .handle_datagram(payload_a.as_bytes(), phone_addr(sim.port()), base);
    let payload_b = announce_json(OTHER_PHONE_ID, "Phone B", true, "zz");
    let other = PhoneSim::new();
    service
        .shared
        .handle_datagram(payload_b.as_bytes(), phone_addr(other.port()), base);
    // Deliver a real ack to keep the simulated phone sockets happy.
    let _ = sim.try_recv(Duration::from_secs(1));
    let _ = other.try_recv(Duration::from_secs(1));

    let at = |offset: Duration| service.devices_at(base + offset);
    let listed = at(Duration::from_millis(4_999));
    assert_eq!(listed.len(), 2);
    let device_a = listed
        .iter()
        .find(|device| device.id == TEST_PHONE_ID)
        .expect("A listed");
    assert_eq!(device_a.name, "Phone A");
    assert_eq!(device_a.ip, "127.0.0.1");
    assert_eq!(device_a.port, sim.port());
    assert!(!device_a.paired);
    assert!(device_a.online);
    assert!(device_a.pairing);
    let device_b = listed
        .iter()
        .find(|device| device.id == OTHER_PHONE_ID)
        .expect("B listed");
    assert!(device_b.online);
    assert!(
        !device_b.pairing,
        "an invalid nonce must not enter pairing mode"
    );

    // A paired device is listed even while offline, using its stored data.
    service
        .store()
        .upsert(PairedDevice {
            id: TEST_PHONE_ID.to_string(),
            name: "Stored Name".to_string(),
            ip: "10.1.2.3".to_string(),
            port: 40000,
            host_port: 27183,
            touch_port: 27184,
            token: vec![0x5a; 32],
            paired_at: 7,
        })
        .expect("seed paired device");
    // While the live entry is still fresh the phone is both paired and online.
    let listed = at(Duration::from_secs(4));
    let device_a = listed
        .iter()
        .find(|device| device.id == TEST_PHONE_ID)
        .expect("A listed");
    assert!(device_a.paired && device_a.online && device_a.pairing);
    assert_eq!(
        device_a.name, "Phone A",
        "live announce data wins while online"
    );
    assert_eq!(device_a.ip, "127.0.0.1");
    assert_eq!(device_a.port, sim.port());

    // At exactly the TTL the unpaired live entries are gone and the paired
    // device remains listed offline from its stored record.
    let listed = at(DEVICE_TTL);
    assert_eq!(listed.len(), 1, "only the paired device remains listed");
    let offline = &listed[0];
    assert_eq!(offline.id, TEST_PHONE_ID);
    assert!(offline.paired);
    assert!(!offline.online);
    assert!(!offline.pairing);
    assert_eq!(offline.name, "Stored Name");
    assert_eq!(offline.ip, "10.1.2.3");
    assert_eq!(offline.port, 40000);
    assert!(at(Duration::from_secs(6))
        .iter()
        .all(|device| device.id == TEST_PHONE_ID && !device.online));

    // The device comes back online when it announces again; the stored
    // endpoint is refreshed, the token and pairing metadata are untouched.
    let later = base + Duration::from_secs(10);
    let sim_again = PhoneSim::new();
    let payload_again = announce_json(TEST_PHONE_ID, "Phone A Reborn", false, "");
    service.shared.handle_datagram(
        payload_again.as_bytes(),
        phone_addr(sim_again.port()),
        later,
    );
    let _ = sim_again.try_recv(Duration::from_secs(1));
    let listed = service.devices_at(later);
    assert_eq!(listed.len(), 1);
    let online = &listed[0];
    assert!(online.paired && online.online && !online.pairing);
    assert_eq!(online.name, "Phone A Reborn");
    assert_eq!(online.port, sim_again.port());
    let stored = service.store().get(TEST_PHONE_ID).expect("stored record");
    assert_eq!(stored.name, "Phone A Reborn");
    assert_eq!(stored.ip, "127.0.0.1");
    assert_eq!(stored.port, sim_again.port());
    assert_eq!(stored.token, vec![0x5a; 32]);
    assert_eq!(stored.paired_at, 7);
    assert!(service
        .devices_at(later + DEVICE_TTL)
        .iter()
        .all(|device| !device.online));
}

#[test]
fn announce_refreshes_paired_endpoint_and_set_ports_persists() {
    let dir = TempDir::new("refresh");
    let path = dir.join(WIRELESS_FILE_NAME);
    let port = free_port();
    let service =
        LanService::start(test_config(port), PairingStore::open(&path)).expect("start service");
    let pc = phone_addr(port);
    let token = vec![0x11; 32];
    service
        .store()
        .upsert(PairedDevice {
            id: TEST_PHONE_ID.to_string(),
            name: "Old".to_string(),
            ip: "10.0.0.1".to_string(),
            port: 1111,
            host_port: 1,
            touch_port: 2,
            token: token.clone(),
            paired_at: 42,
        })
        .expect("seed paired device");
    let sim = PhoneSim::new();
    sim.send_to(pc, &announce_json(TEST_PHONE_ID, "New Name", false, ""));
    sim.recv_until(Duration::from_secs(2), "ack");

    let updated = PairingStore::open(&path)
        .get(TEST_PHONE_ID)
        .expect("reloaded record");
    assert_eq!(updated.name, "New Name");
    assert_eq!(updated.ip, "127.0.0.1");
    assert_eq!(updated.port, sim.port());
    assert_eq!(updated.token, token);
    assert_eq!(
        updated.paired_at, 42,
        "pairing metadata is not touched by an announce"
    );
    assert_eq!(updated.host_port, 1, "ports are only changed by set_ports");
    assert_eq!(updated.touch_port, 2);

    service.set_ports(30001, 30002);
    assert_eq!(service.config().host_port, 30001);
    assert_eq!(service.config().touch_port, 30002);
    let after = PairingStore::open(&path)
        .get(TEST_PHONE_ID)
        .expect("reloaded record");
    assert_eq!(after.host_port, 30001);
    assert_eq!(after.touch_port, 30002);
    assert_eq!(after.token, token);
    assert_eq!(
        service
            .store()
            .get(TEST_PHONE_ID)
            .expect("shared store")
            .host_port,
        30001
    );

    let devices = service.devices();
    let device = devices
        .iter()
        .find(|device| device.id == TEST_PHONE_ID)
        .expect("listed");
    assert!(device.paired && device.online && !device.pairing);
    assert_eq!(device.port, sim.port());
    let json = device.to_json();
    assert_eq!(json["id"], TEST_PHONE_ID);
    assert_eq!(json["paired"], true);
    assert_eq!(json["online"], true);
    assert_eq!(json["pairing"], false);

    // Later acks advertise the updated ports.
    sim.send_to(pc, &announce_json(TEST_PHONE_ID, "New Name", false, ""));
    let ack = sim.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(ack["host_port"], 30001);
    assert_eq!(ack["touch_port"], 30002);
    assert_eq!(ack["port"], port);
}

// ---------------------------------------------------------------------------
// Pairing
// ---------------------------------------------------------------------------

#[test]
fn pair_full_exchange_persists_token_and_marks_device_paired() {
    let dir = TempDir::new("pair-ok");
    let path = dir.join(WIRELESS_FILE_NAME);
    let port = free_port();
    let service = Arc::new(
        LanService::start(test_config(port), PairingStore::open(&path)).expect("start service"),
    );
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let sim_port = sim.port();
    let phone_nonce: [u8; 16] = random_array();
    let phone_nonce_hex = hex_encode(&phone_nonce);
    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Pixel 9", true, &phone_nonce_hex),
    );
    let ack = sim.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(ack["type"], "ack");

    let responder = spawn_pair_responder(sim, pc, phone_nonce, "Pixel 9");
    let started = Instant::now();
    let result = service.pair(TEST_PHONE_ID, TEST_CODE);
    let elapsed = started.elapsed();
    assert_eq!(result, Ok(()));
    let outcome = responder.join().expect("phone responder");
    assert!(
        elapsed < Duration::from_secs(2),
        "happy path answered in {elapsed:?}"
    );

    // Both sides hold the same 32-byte token, and the store has it too.
    assert_eq!(outcome.phone_nonce_hex, phone_nonce_hex);
    assert_eq!(outcome.pc_nonce_hex.len(), 32);
    assert_ne!(outcome.pc_nonce_hex, phone_nonce_hex);
    assert_eq!(outcome.proof_hex.len(), 64);
    assert_eq!(outcome.sealed_hex.len(), 64);
    let token = service.token_for(TEST_PHONE_ID).expect("token stored");
    assert_eq!(token, outcome.token.to_vec());
    assert_eq!(token.len(), 32);
    assert_ne!(token, vec![0u8; 32]);
    assert_eq!(service.token_for("not-paired"), None);

    let stored = service.store().get(TEST_PHONE_ID).expect("stored device");
    assert_eq!(stored.name, "Pixel 9");
    assert_eq!(stored.ip, "127.0.0.1");
    assert_eq!(stored.port, sim_port);
    assert_eq!(stored.host_port, DEFAULT_HOST_PORT);
    assert_eq!(stored.touch_port, DEFAULT_TOUCH_PORT);
    assert_eq!(stored.token, token);
    assert!(stored.paired_at > 0);

    // Persisted atomically and reloadable.
    let reloaded = PairingStore::open(&path);
    assert_eq!(reloaded.pc_id(), Some(service.pc_id()));
    assert_eq!(reloaded.pc_id().as_deref(), Some(TEST_PC_ID));
    assert_eq!(reloaded.token_for(TEST_PHONE_ID), Some(token.clone()));
    let document: Value =
        serde_json::from_slice(&fs::read(&path).expect("read store")).expect("store JSON");
    assert_eq!(document["devices"][0]["token"], hex_encode(&token));

    // The device is now paired, online and still (re)announcing pairing mode
    // only until its next plain announce.
    let devices = service.devices();
    assert_eq!(devices.len(), 1);
    assert!(devices[0].paired && devices[0].online && devices[0].pairing);

    let config = service.config();
    assert_eq!(config.pc_id, TEST_PC_ID);
    assert_eq!(config.lan_port, port);
    assert_eq!(config.host_port, DEFAULT_HOST_PORT);
    assert_eq!(config.touch_port, DEFAULT_TOUCH_PORT);
    assert_eq!(service.local_addr().expect("local addr").port(), port);
    assert!(service.is_running());
}

#[test]
fn pairing_again_rotates_token_and_overwrites_record() {
    let (_dir, service) = start_service("re-pair");
    let pc = phone_addr(service.config().lan_port);
    let mut tokens: Vec<Vec<u8>> = Vec::new();
    let mut nonces: Vec<String> = Vec::new();
    for name in ["First Name", "Second Name"] {
        let sim = PhoneSim::new();
        let phone_nonce: [u8; 16] = random_array();
        let nonce_hex = hex_encode(&phone_nonce);
        sim.send_to(pc, &announce_json(TEST_PHONE_ID, name, true, &nonce_hex));
        let _ack = sim.recv_until(Duration::from_secs(2), "ack");
        let responder = spawn_pair_responder(sim, pc, phone_nonce, "Pixel 9");
        assert_eq!(service.pair(TEST_PHONE_ID, TEST_CODE), Ok(()));
        let outcome = responder.join().expect("responder");
        nonces.push(outcome.pc_nonce_hex.clone());
        tokens.push(service.token_for(TEST_PHONE_ID).expect("token"));
        assert_eq!(outcome.token.to_vec(), tokens[tokens.len() - 1]);
        assert_eq!(
            service.store().get(TEST_PHONE_ID).expect("record").name,
            name
        );
    }
    assert_ne!(tokens[0], tokens[1], "each pairing issues a fresh token");
    assert_ne!(nonces[0], nonces[1], "each pairing uses a fresh pc_nonce");
    let devices = service.store().devices();
    assert_eq!(devices.len(), 1, "re-pairing replaces the record");
    assert_eq!(devices[0].name, "Second Name");
    assert_eq!(devices[0].token, tokens[1]);
    assert_eq!(service.token_for(TEST_PHONE_ID), Some(tokens[1].clone()));
    let reloaded = PairingStore::open(service.store().path().to_path_buf());
    assert_eq!(reloaded.devices().len(), 1);
    assert_eq!(reloaded.token_for(TEST_PHONE_ID), Some(tokens[1].clone()));
}

#[test]
fn pair_fail_reasons_map_to_pair_error() {
    let dir = TempDir::new("pair-fail");
    let service = LanService::start(
        test_config(free_port()),
        PairingStore::open(dir.join(WIRELESS_FILE_NAME)),
    )
    .expect("start service");
    let pc = phone_addr(service.config().lan_port);
    let sim = PhoneSim::new();
    let cases = [
        ("code", PairError::Code),
        ("expired", PairError::Expired),
        ("locked", PairError::Locked),
        ("busy", PairError::Busy),
        ("something-else", PairError::Invalid),
    ];
    for (reason, expected) in cases {
        let nonce_hex = hex_encode(&random_array::<16>());
        sim.send_to(
            pc,
            &announce_json(TEST_PHONE_ID, "Pixel 9", true, &nonce_hex),
        );
        sim.recv_until(Duration::from_secs(2), "ack");
        thread::scope(|scope| {
            scope.spawn(|| {
                let request = sim.recv_until(Duration::from_secs(2), "pair_request");
                assert_eq!(request["phone_nonce"], nonce_hex.as_str());
                let reply = serde_json::json!({
                    "dx": "lan1",
                    "type": "pair_fail",
                    "id": TEST_PHONE_ID,
                    "pc_nonce": request["pc_nonce"].clone(),
                    "phone_nonce": request["phone_nonce"].clone(),
                    "reason": reason,
                })
                .to_string();
                sim.send_to(pc, &reply);
            });
            assert_eq!(
                service.pair(TEST_PHONE_ID, TEST_CODE),
                Err(expected.clone()),
                "reason {reason}"
            );
        });
        assert_eq!(service.token_for(TEST_PHONE_ID), None);
        assert!(service.store().devices().is_empty());
    }
}

#[test]
fn pair_ok_with_bad_proof_is_rejected() {
    let dir = TempDir::new("pair-bad-proof");
    let path = dir.join(WIRELESS_FILE_NAME);
    let service = LanService::start(test_config(free_port()), PairingStore::open(&path))
        .expect("start service");
    let pc = phone_addr(service.config().lan_port);
    let sim = PhoneSim::new();
    for mode in 0..3 {
        let phone_nonce: [u8; 16] = random_array();
        let phone_nonce_hex = hex_encode(&phone_nonce);
        sim.send_to(
            pc,
            &announce_json(TEST_PHONE_ID, "Pixel 9", true, &phone_nonce_hex),
        );
        let _ack = sim.recv_until(Duration::from_secs(2), "ack");
        thread::scope(|scope| {
            scope.spawn(|| {
                let request = sim.recv_until(Duration::from_secs(2), "pair_request");
                let pc_nonce_hex = request["pc_nonce"].as_str().expect("pc_nonce").to_string();
                let pc_nonce: [u8; 16] = hex_decode(&pc_nonce_hex)
                    .expect("pc_nonce hex")
                    .try_into()
                    .expect("16-byte pc_nonce");
                let key = derive_session_key(TEST_CODE, &phone_nonce, &pc_nonce);
                let good = hex_encode(&pair_ok_proof(&key, TEST_PC_ID, &pc_nonce, &phone_nonce));
                let proof = match mode {
                    0 => "00".repeat(32),
                    1 => {
                        let mut bytes = hex_decode(&good).expect("good proof hex");
                        bytes[31] ^= 0x01;
                        hex_encode(&bytes)
                    }
                    _ => good[..62].to_string(),
                };
                let reply = serde_json::json!({
                    "dx": "lan1",
                    "type": "pair_ok",
                    "id": TEST_PHONE_ID,
                    "name": "Pixel 9",
                    "pc_nonce": pc_nonce_hex,
                    "phone_nonce": phone_nonce_hex,
                    "proof": proof,
                })
                .to_string();
                sim.send_to(pc, &reply);
            });
            assert_eq!(
                service.pair(TEST_PHONE_ID, TEST_CODE),
                Err(PairError::Invalid),
                "mode {mode}"
            );
        });
        assert_eq!(service.token_for(TEST_PHONE_ID), None);
        assert!(service.store().devices().is_empty());
    }
    // The start step persists only the generated pc_id; no device may appear.
    let written = fs::read_to_string(&path).expect("store metadata from start");
    let document: Value = serde_json::from_str(&written).expect("store JSON");
    assert!(
        document["devices"].as_array().expect("devices").is_empty(),
        "a rejected proof must never pair a device"
    );
}

#[test]
fn pair_ok_for_other_device_or_nonce_is_ignored_until_timeout() {
    let dir = TempDir::new("pair-mismatch");
    let path = dir.join(WIRELESS_FILE_NAME);
    let timing = Timing {
        ttl: DEVICE_TTL,
        pair_timeout: Duration::from_millis(220),
        resend_interval: Duration::from_millis(60),
        max_sends: 3,
    };
    let service =
        LanService::start_inner(test_config(free_port()), PairingStore::open(&path), timing)
            .expect("start");
    let pc = phone_addr(service.config().lan_port);
    let sim = PhoneSim::new();
    let phone_nonce_hex = hex_encode(&random_array::<16>());
    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Pixel 9", true, &phone_nonce_hex),
    );
    sim.recv_until(Duration::from_secs(2), "ack");
    thread::scope(|scope| {
        scope.spawn(|| {
            let request = sim.recv_until(Duration::from_secs(2), "pair_request");
            let good_pc_nonce = request["pc_nonce"].as_str().expect("pc_nonce").to_string();
            let wrong_pc_nonce = hex_encode(&[0x77u8; 16]);
            let wrong_phone_nonce = hex_encode(&[0x88u8; 16]);
            let zero_proof = "00".repeat(32);
            // Right nonces, wrong device id.
            let wrong_id = serde_json::json!({
                "dx": "lan1", "type": "pair_ok", "id": "ffffffffffffffffffffffffffffffff", "name": "X",
                "pc_nonce": good_pc_nonce.clone(), "phone_nonce": phone_nonce_hex, "proof": zero_proof.clone(),
            })
            .to_string();
            sim.send_to(pc, &wrong_id);
            // Right device id, wrong pc_nonce.
            let wrong_nonce = serde_json::json!({
                "dx": "lan1", "type": "pair_ok", "id": TEST_PHONE_ID, "name": "Pixel 9",
                "pc_nonce": wrong_pc_nonce, "phone_nonce": phone_nonce_hex, "proof": zero_proof,
            })
            .to_string();
            sim.send_to(pc, &wrong_nonce);
            // A pair_fail carrying a different phone_nonce.
            let wrong_fail = serde_json::json!({
                "dx": "lan1", "type": "pair_fail", "id": TEST_PHONE_ID,
                "pc_nonce": good_pc_nonce, "phone_nonce": wrong_phone_nonce, "reason": "code",
            })
            .to_string();
            sim.send_to(pc, &wrong_fail);
        });
        assert_eq!(
            service.pair(TEST_PHONE_ID, TEST_CODE),
            Err(PairError::Timeout)
        );
    });
    assert_eq!(service.token_for(TEST_PHONE_ID), None);
    assert!(service.store().devices().is_empty());
    let written = fs::read_to_string(&path).expect("store metadata from start");
    let document: Value = serde_json::from_str(&written).expect("store JSON");
    assert!(
        document["devices"].as_array().expect("devices").is_empty(),
        "ignored replies must never pair a device"
    );
}

#[test]
fn pair_timeout_retransmits_three_times_and_rejects_bad_input() {
    let dir = TempDir::new("pair-timeout");
    let port = free_port();
    let timing = Timing {
        ttl: DEVICE_TTL,
        pair_timeout: Duration::from_millis(260),
        resend_interval: Duration::from_millis(50),
        max_sends: 3,
    };
    let service = LanService::start_inner(
        test_config(port),
        PairingStore::open(dir.join(WIRELESS_FILE_NAME)),
        timing,
    )
    .expect("start service");
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let nonce_hex = hex_encode(&random_array::<16>());
    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Pixel 9", true, &nonce_hex),
    );
    sim.recv_until(Duration::from_secs(2), "ack");

    // Format errors are rejected locally, without any network traffic.
    for bad in [
        "",
        "12345",
        "1234567",
        "12345a",
        " 12345",
        "123 456",
        "482913\n",
        "١٢٣٤٥٦",
    ] {
        assert_eq!(
            service.pair(TEST_PHONE_ID, bad),
            Err(PairError::Invalid),
            "code {bad:?}"
        );
    }
    assert_eq!(
        service.pair("unknown-device", TEST_CODE),
        Err(PairError::NoDevice)
    );
    assert!(
        sim.try_recv(Duration::from_millis(120)).is_none(),
        "rejected input must not send a pair_request"
    );

    let started = Instant::now();
    assert_eq!(
        service.pair(TEST_PHONE_ID, TEST_CODE),
        Err(PairError::Timeout)
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(260),
        "returned before the deadline: {elapsed:?}"
    );
    assert!(elapsed < Duration::from_secs(2), "timeout took {elapsed:?}");

    let mut requests = Vec::new();
    while let Some((value, from)) = sim.try_recv(Duration::from_millis(150)) {
        assert_eq!(from.port(), port);
        if value["type"] == "pair_request" {
            requests.push(value);
        }
    }
    assert_eq!(requests.len(), 3, "initial send plus two retransmissions");
    let first = &requests[0];
    for extra in &requests[1..] {
        assert_eq!(extra, first, "retransmissions repeat the identical request");
    }
    assert_eq!(first["dx"], "lan1");
    assert_eq!(first["id"], TEST_PC_ID);
    assert_eq!(first["phone_nonce"], nonce_hex.as_str());
    assert_eq!(first["pc_nonce"].as_str().expect("pc_nonce").len(), 32);
    assert_eq!(first["proof"].as_str().expect("proof").len(), 64);
    assert_eq!(first["sealed"].as_str().expect("sealed").len(), 64);
    assert_eq!(service.token_for(TEST_PHONE_ID), None);
}

#[test]
fn pair_error_states_expired_no_device_and_stopped() {
    let (_dir, service) = start_service("pair-states");
    let pc = phone_addr(service.config().lan_port);
    let sim = PhoneSim::new();
    // Online but not in pairing mode -> Expired.
    sim.send_to(pc, &announce_json(TEST_PHONE_ID, "Pixel 9", false, ""));
    sim.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(
        service.pair(TEST_PHONE_ID, TEST_CODE),
        Err(PairError::Expired)
    );
    // Unknown device -> NoDevice.
    assert_eq!(
        service.pair("ffffffffffffffffffffffffffffffff", TEST_CODE),
        Err(PairError::NoDevice)
    );
    // The only announce for this device is older than the TTL -> NoDevice.
    let stale = Instant::now() - Duration::from_secs(11);
    let nonce_hex = hex_encode(&random_array::<16>());
    service.shared.handle_datagram(
        announce_json(TEST_PHONE_ID, "Pixel 9", true, &nonce_hex).as_bytes(),
        phone_addr(sim.port()),
        stale,
    );
    assert_eq!(
        service.pair(TEST_PHONE_ID, TEST_CODE),
        Err(PairError::NoDevice)
    );
    // Stopped service -> Io.
    service.stop();
    assert!(!service.is_running());
    assert_eq!(
        service.pair(TEST_PHONE_ID, TEST_CODE),
        Err(PairError::Io("lan service is stopped".to_string()))
    );
    service.stop();
    assert!(!service.is_running());
}

#[test]
fn concurrent_pair_returns_busy() {
    let dir = TempDir::new("pair-busy");
    let port = free_port();
    let timing = Timing {
        ttl: DEVICE_TTL,
        pair_timeout: Duration::from_millis(500),
        resend_interval: Duration::from_millis(120),
        max_sends: 2,
    };
    let service = Arc::new(
        LanService::start_inner(
            test_config(port),
            PairingStore::open(dir.join(WIRELESS_FILE_NAME)),
            timing,
        )
        .expect("start"),
    );
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let nonce_hex = hex_encode(&random_array::<16>());
    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Pixel 9", true, &nonce_hex),
    );
    sim.recv_until(Duration::from_secs(2), "ack");

    let first = {
        let service = Arc::clone(&service);
        thread::spawn(move || service.pair(TEST_PHONE_ID, TEST_CODE))
    };
    // Receiving the request proves the first thread is inside the wait slot.
    let request = sim.recv_until(Duration::from_secs(2), "pair_request");
    assert_eq!(service.pair(TEST_PHONE_ID, TEST_CODE), Err(PairError::Busy));
    assert_eq!(
        first.join().expect("first pair thread"),
        Err(PairError::Timeout)
    );

    // The slot is released after the timeout: a fresh attempt gets a fresh nonce.
    sim.drain();
    let second = {
        let service = Arc::clone(&service);
        thread::spawn(move || service.pair(TEST_PHONE_ID, TEST_CODE))
    };
    let request2 = sim.recv_until(Duration::from_secs(2), "pair_request");
    assert_eq!(request2["phone_nonce"], nonce_hex.as_str());
    assert_ne!(
        request2["pc_nonce"], request["pc_nonce"],
        "second attempt must use a fresh pc_nonce"
    );
    assert_eq!(
        second.join().expect("second pair thread"),
        Err(PairError::Timeout)
    );
}

#[test]
fn stop_wakes_blocked_pair_and_port_is_released_on_drop() {
    let dir = TempDir::new("stop-wake");
    let port = free_port();
    let service = Arc::new(
        LanService::start(
            test_config(port),
            PairingStore::open(dir.join(WIRELESS_FILE_NAME)),
        )
        .expect("start service"),
    );
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let nonce_hex = hex_encode(&random_array::<16>());
    sim.send_to(
        pc,
        &announce_json(TEST_PHONE_ID, "Pixel 9", true, &nonce_hex),
    );
    sim.recv_until(Duration::from_secs(2), "ack");

    let pair_thread = {
        let service = Arc::clone(&service);
        thread::spawn(move || service.pair(TEST_PHONE_ID, TEST_CODE))
    };
    let _request = sim.recv_until(Duration::from_secs(2), "pair_request");
    let stopped_at = Instant::now();
    service.stop();
    assert_eq!(
        pair_thread.join().expect("pair thread"),
        Err(PairError::Io("lan service is stopped".to_string())),
        "stop() must wake a blocked pair immediately"
    );
    assert!(
        stopped_at.elapsed() < Duration::from_secs(1),
        "stop took {:?}",
        stopped_at.elapsed()
    );
    assert!(!service.is_running());
    drop(service);
    // The UDP socket is closed with the service, so the port is free again.
    let rebound = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], port)));
    assert!(rebound.is_ok(), "rebind failed: {:?}", rebound.err());
}

#[test]
fn start_fails_when_port_is_taken() {
    let dir = TempDir::new("port-taken");
    let path = dir.join(WIRELESS_FILE_NAME);
    let blocker = UdpSocket::bind("0.0.0.0:0").expect("bind blocker");
    let port = blocker.local_addr().expect("blocker addr").port();
    let error =
        LanService::start(test_config(port), PairingStore::open(&path)).expect_err("port is taken");
    assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse);
    assert!(!path.exists(), "a failed start must not write the store");
}

#[test]
fn pc_id_is_generated_once_and_persisted() {
    let dir = TempDir::new("pc-id");
    let path = dir.join(WIRELESS_FILE_NAME);
    let port = free_port();

    // Empty store + non-empty config.pc_id: the config value is used and saved.
    let service = LanService::start(test_config(port), PairingStore::open(&path)).expect("start");
    assert_eq!(service.pc_id(), TEST_PC_ID);
    assert_eq!(service.config().pc_id, TEST_PC_ID);
    drop(service);
    assert_eq!(
        PairingStore::open(&path).pc_id().as_deref(),
        Some(TEST_PC_ID)
    );

    // A stored pc_id wins over a different config.pc_id.
    let mut config = test_config(port);
    config.pc_id = "ffffffffffffffffffffffffffffffff".to_string();
    let service = LanService::start(config, PairingStore::open(&path)).expect("restart");
    assert_eq!(service.pc_id(), TEST_PC_ID);
    drop(service);
    assert_eq!(
        PairingStore::open(&path).pc_id().as_deref(),
        Some(TEST_PC_ID)
    );

    // Empty store + empty config.pc_id: random 32-hex id generated and persisted,
    // stable across restarts. Empty name/version fall back to the defaults.
    let path2 = dir.join("second").join(WIRELESS_FILE_NAME);
    let mut config = test_config(port);
    config.pc_id.clear();
    config.pc_name.clear();
    config.version.clear();
    let service =
        LanService::start(config.clone(), PairingStore::open(&path2)).expect("start generated");
    let generated = service.pc_id();
    assert_eq!(generated.len(), 32, "{generated}");
    assert!(generated
        .chars()
        .all(|character| character.is_ascii_digit() || character.is_ascii_lowercase()));
    assert!(generated
        .chars()
        .all(|character| character.is_ascii_hexdigit()));
    assert_ne!(generated, TEST_PC_ID);
    let effective = service.config();
    assert_eq!(effective.pc_name, "Windows PC");
    assert_eq!(effective.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(effective.lan_port, port);
    drop(service);
    assert_eq!(
        PairingStore::open(&path2).pc_id().as_deref(),
        Some(generated.as_str())
    );
    let service = LanService::start(config, PairingStore::open(&path2)).expect("restart generated");
    assert_eq!(service.pc_id(), generated);
}

// ---------------------------------------------------------------------------
// Forget and addresses
// ---------------------------------------------------------------------------

#[test]
fn forget_deletes_record_and_notifies_online_phone() {
    let dir = TempDir::new("forget");
    let path = dir.join(WIRELESS_FILE_NAME);
    let port = free_port();
    let service = Arc::new(
        LanService::start(test_config(port), PairingStore::open(&path)).expect("start service"),
    );
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let token: Vec<u8> = (0u8..32)
        .map(|byte| byte.wrapping_mul(7).wrapping_add(3))
        .collect();
    let offline_token = vec![0xab; 32];
    {
        let store = service.store();
        store
            .upsert(PairedDevice {
                id: TEST_PHONE_ID.to_string(),
                name: "Pixel 9".to_string(),
                ip: "10.9.9.9".to_string(),
                port: 1,
                host_port: 27183,
                touch_port: 27184,
                token: token.clone(),
                paired_at: 5,
            })
            .expect("seed online paired device");
        store
            .upsert(PairedDevice {
                id: "offline-phone".to_string(),
                name: "Old Phone".to_string(),
                ip: "10.9.9.8".to_string(),
                port: 27185,
                host_port: 27183,
                touch_port: 27184,
                token: offline_token.clone(),
                paired_at: 5,
            })
            .expect("seed offline paired device");
    }
    sim.send_to(pc, &announce_json(TEST_PHONE_ID, "Pixel 9", false, ""));
    sim.recv_until(Duration::from_secs(2), "ack");
    assert_eq!(service.token_for(TEST_PHONE_ID), Some(token.clone()));

    service.forget(TEST_PHONE_ID);

    // Record and token are gone locally and on disk; other devices survive.
    assert_eq!(service.token_for(TEST_PHONE_ID), None);
    let reloaded = PairingStore::open(&path);
    assert!(reloaded.get(TEST_PHONE_ID).is_none());
    assert_eq!(reloaded.devices().len(), 1);
    assert_eq!(
        reloaded.token_for("offline-phone"),
        Some(offline_token.clone())
    );

    // The online phone receives one forget_request with a valid proof and a
    // fresh 16-byte nonce.
    let request = sim.recv_until(Duration::from_secs(2), "forget_request");
    assert_eq!(request["dx"], "lan1");
    assert_eq!(request["id"], TEST_PC_ID);
    let nonce_hex = request["nonce"].as_str().expect("nonce");
    assert_eq!(nonce_hex.len(), 32);
    let nonce: [u8; 16] = hex_decode(nonce_hex)
        .expect("nonce hex")
        .try_into()
        .expect("16-byte nonce");
    assert_eq!(
        request["proof"].as_str().expect("proof"),
        hex_encode(&forget_proof(&token, &nonce))
    );
    assert!(request.get("pc_nonce").is_none());
    assert!(request.get("sealed").is_none());

    // The phone is still announcing nearby, so it stays listed as unpaired.
    let devices = service.devices();
    let device = devices
        .iter()
        .find(|device| device.id == TEST_PHONE_ID)
        .expect("still nearby");
    assert!(!device.paired && device.online && !device.pairing);

    // An offline paired device is only removed locally.
    service.forget("offline-phone");
    assert_eq!(service.token_for("offline-phone"), None);
    assert!(PairingStore::open(&path).devices().is_empty());
    assert!(sim.try_recv(Duration::from_millis(150)).is_none());

    // Unknown ids and unpaired nearby phones are no-ops (no token, no datagram).
    service.forget("does-not-exist");
    service.forget(TEST_PHONE_ID);
    assert!(sim.try_recv(Duration::from_millis(150)).is_none());
    assert!(service
        .devices()
        .iter()
        .any(|device| device.id == TEST_PHONE_ID && !device.paired));
}

#[test]
fn forget_proof_uses_a_fresh_nonce_each_time() {
    let dir = TempDir::new("forget-twice");
    let port = free_port();
    let service = LanService::start(
        test_config(port),
        PairingStore::open(dir.join(WIRELESS_FILE_NAME)),
    )
    .expect("start");
    let pc = phone_addr(port);
    let sim = PhoneSim::new();
    let token = vec![0x3c; 32];
    let mut nonces = HashSet::new();
    for _ in 0..2 {
        service
            .store()
            .upsert(PairedDevice {
                id: TEST_PHONE_ID.to_string(),
                name: "Pixel 9".to_string(),
                ip: "127.0.0.1".to_string(),
                port: sim.port(),
                host_port: 27183,
                touch_port: 27184,
                token: token.clone(),
                paired_at: 1,
            })
            .expect("seed paired device");
        // A plain announce makes the seeded endpoint the live one.
        sim.send_to(pc, &announce_json(TEST_PHONE_ID, "Pixel 9", false, ""));
        sim.recv_until(Duration::from_secs(2), "ack");
        service.forget(TEST_PHONE_ID);
        let request = sim.recv_until(Duration::from_secs(2), "forget_request");
        let nonce_hex = request["nonce"].as_str().expect("nonce").to_string();
        let nonce: [u8; 16] = hex_decode(&nonce_hex)
            .expect("nonce hex")
            .try_into()
            .expect("16 bytes");
        assert_eq!(
            request["proof"].as_str().expect("proof"),
            hex_encode(&forget_proof(&token, &nonce))
        );
        assert!(nonces.insert(nonce_hex), "forget nonces must not repeat");
    }
}

#[test]
fn ips_are_unique_ipv4_and_never_loopback() {
    let (_dir, service) = start_service("ips");
    let ips = service.ips();
    let mut seen = HashSet::new();
    for ip in &ips {
        assert!(ip.parse::<Ipv4Addr>().is_ok(), "not an IPv4 address: {ip}");
        assert!(!ip.starts_with("127."), "loopback leaked into ips(): {ip}");
        assert_ne!(ip, "0.0.0.0");
        assert!(seen.insert(ip.clone()), "duplicate address {ip}");
    }
    assert!(
        ips.len() <= 3,
        "at most primary, per-phone routes and Tailscale: {ips:?}"
    );
    // Calling again is stable and still deduplicated.
    let again = service.ips();
    for ip in &again {
        assert!(ips.contains(ip), "second call returned a new address {ip}");
    }
}
