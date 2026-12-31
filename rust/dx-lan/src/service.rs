//! LAN discovery and pairing service (`lan1` protocol).
//!
//! [`LanService::start`] binds a UDP socket on `0.0.0.0:<lan_port>` and runs
//! one background receive thread. The thread answers phone `announce`
//! datagrams with `ack`, maintains the nearby-device table with a five-second
//! TTL and delivers the phone's pairing replies to the thread blocked in
//! [`LanService::begin_pairing`] or [`LanService::pair`].
//!
//! Pairing is driven by the PC and has two blocking steps:
//!
//! 1. [`LanService::begin_pairing`] unicasts `pair_begin` to a nearby phone
//!    and waits for `pair_begin_ok` (the phone's nonce and a ttl) or
//!    `pair_begin_fail`. On success the session is stored in `pair_session`
//!    until it expires, is cancelled, is forgotten or is consumed.
//! 2. The phone shows a six-digit code. [`LanService::pair`] takes the code,
//!    uses the session's phone nonce to derive the keys, waits for `pair_ok` /
//!    `pair_fail`, verifies the proof and saves the new record with
//!    `trusted: false`. The UI then asks the user and calls
//!    [`LanService::set_trusted`].
//!
//! [`LanService::stop`] (also called from `Drop`) sets the stop flag, wakes
//! any waiter, drops the pending session and joins the thread; the socket's
//! read timeout bounds how long the join can take.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_core::crypto::{constant_time_eq, hex_decode, hex_encode};
use dx_core::serde_json::{self, Value};

use crate::protocol::{
    build_ack, build_connect_req, build_forget_request, build_pair_begin, build_pair_request,
    derive_session_key, forget_proof, pair_ok_proof, pair_request_proof, parse_datagram,
    parse_nonce_hex, seal_token, token_keystream, LanMessage, NONCE_LEN,
};
use crate::random::{random_array, random_hex};
use crate::store::{unix_now_secs, PairedDevice, PairingStore};

/// Default TCP port of the PC's video stream.
pub const DEFAULT_HOST_PORT: u16 = 27183;
/// Default TCP port of the PC's touch input channel.
pub const DEFAULT_TOUCH_PORT: u16 = 27184;
/// Default UDP port for LAN discovery and pairing.
pub const DEFAULT_DISCOVERY_PORT: u16 = 27185;

/// How long a phone stays listed as online after its last `announce`.
pub const DEVICE_TTL: Duration = Duration::from_secs(5);
/// Total time [`LanService::begin_pairing`] waits for `pair_begin_ok` /
/// `pair_begin_fail`, and [`LanService::pair`] waits for `pair_ok` /
/// `pair_fail`.
pub const PAIR_TIMEOUT: Duration = Duration::from_secs(5);
/// Delay between retransmissions of `pair_begin` / `pair_request` while a
/// pairing call is pending.
pub const PAIR_RESEND_INTERVAL: Duration = Duration::from_millis(800);
/// Maximum number of `pair_begin` datagrams per [`LanService::begin_pairing`]
/// call or `pair_request` datagrams per [`LanService::pair`] call (the initial
/// send plus two retransmissions).
pub const PAIR_MAX_SENDS: u32 = 3;
/// Default lifetime of a pairing session when `pair_begin_ok` omits `ttl`
/// (or sends zero): 120 seconds.
pub const PAIR_SESSION_TTL: Duration = Duration::from_secs(120);
/// Smallest `ttl` in seconds accepted from `pair_begin_ok`.
pub const PAIR_SESSION_TTL_MIN_SECS: u64 = 1;
/// Largest `ttl` in seconds accepted from `pair_begin_ok`.
pub const PAIR_SESSION_TTL_MAX_SECS: u64 = 600;
/// Read timeout of the receive socket; bounds stop latency and sets how often
/// the device table is pruned when no datagrams arrive.
pub const RECV_TIMEOUT: Duration = Duration::from_millis(150);

/// Upper bound on remembered phone addresses used by [`LanService::ips`].
const MAX_SEEN_IPS: usize = 32;
/// Fallback name when `COMPUTERNAME` is unavailable.
const FALLBACK_PC_NAME: &str = "Windows PC";

/// Configuration of a [`LanService`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanConfig {
    /// UDP port the service binds for discovery and pairing (0 picks a free port).
    pub lan_port: u16,
    /// TCP port of the video stream, advertised in `ack` / `pair_request`.
    pub host_port: u16,
    /// TCP port of the touch channel, advertised in `ack` / `pair_request`.
    pub touch_port: u16,
    /// PC identifier to use when the store does not have one yet. An empty
    /// value (or a store that already has a `pc_id`) makes the service use or
    /// generate the stored identifier instead.
    pub pc_id: String,
    /// Display name advertised to phones. Empty means `"Windows PC"`.
    pub pc_name: String,
    /// Version advertised to phones. Empty means this crate's version.
    pub version: String,
}

impl Default for LanConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl LanConfig {
    /// Default configuration: standard ports, the machine's `COMPUTERNAME` as
    /// name, this crate's version and an empty `pc_id` (resolved at start).
    #[must_use]
    pub fn new() -> Self {
        Self::with_identity(default_pc_name(), env!("CARGO_PKG_VERSION"))
    }

    /// Configuration with default ports and an explicit name and version.
    #[must_use]
    pub fn with_identity(pc_name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            lan_port: DEFAULT_DISCOVERY_PORT,
            host_port: DEFAULT_HOST_PORT,
            touch_port: DEFAULT_TOUCH_PORT,
            pc_id: String::new(),
            pc_name: pc_name.into(),
            version: version.into(),
        }
    }
}

/// `COMPUTERNAME` or `"Windows PC"`.
fn default_pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| FALLBACK_PC_NAME.to_string())
}

/// One phone shown to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanDevice {
    /// Phone `device_id`.
    pub id: String,
    /// Display name announced by the phone.
    pub name: String,
    /// IPv4 address (empty for a paired phone that has never been seen online).
    pub ip: String,
    /// UDP port of the phone.
    pub port: u16,
    /// Whether a token for this device is saved in the pairing store.
    pub paired: bool,
    /// Whether an `announce` was received within the last five seconds.
    pub online: bool,
    /// Whether the stored record for this device is trusted by the user.
    ///
    /// Always `false` for an unpaired device. A freshly paired device is
    /// saved untrusted until the user confirms via [`LanService::set_trusted`].
    pub trusted: bool,
}

impl LanDevice {
    /// JSON view of the device, handy for the shell bridge.
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "ip": self.ip,
            "port": self.port,
            "paired": self.paired,
            "online": self.online,
            "trusted": self.trusted,
        })
    }
}

/// Error returned by [`LanService::begin_pairing`] and [`LanService::pair`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    /// The phone rejected the six-digit code (`reason:"code"`).
    Code,
    /// There is no pairing session for this device, or the session expired.
    ///
    /// Also returned when the phone reports `reason:"expired"`, when a
    /// session was cancelled/forgotten/replaced while `pair` was waiting for
    /// the phone's `pair_ok`, or when a `pair_begin_fail` carries that reason.
    Expired,
    /// The phone is locked (`reason:"locked"` from `pair_fail` /
    /// `pair_begin_fail`). The pairing session is cleared.
    Locked,
    /// Another device already has an unexpired pairing session, another
    /// blocking pairing call owns the wait slot, or the phone reported
    /// `reason:"busy"`.
    Busy,
    /// No `pair_begin_ok`/`pair_begin_fail` (for `begin_pairing`) or
    /// `pair_ok`/`pair_fail` (for `pair`) arrived before the deadline.
    Timeout,
    /// The device is not in the nearby-device table (never announced or its
    /// announce expired). [`LanService::begin_pairing`] also returns this
    /// when the service is not running.
    NoDevice,
    /// The pairing code is not six ASCII digits, the phone's `pair_ok` proof
    /// failed verification / was malformed, or a `pair_fail` /
    /// `pair_begin_fail` reason is not one of `code`, `expired`, `locked`,
    /// `busy`.
    Invalid,
    /// The service was stopped while waiting, the datagram could not be
    /// sent, or the store could not be written.
    Io(String),
}

impl fmt::Display for PairError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Code => formatter.write_str("the phone rejected the pairing code"),
            Self::Expired => formatter.write_str("the pairing session is missing or expired"),
            Self::Locked => formatter.write_str("the phone is locked"),
            Self::Busy => {
                formatter.write_str("a pairing is already in progress or the phone is busy")
            }
            Self::Timeout => formatter.write_str("the phone did not answer in time"),
            Self::NoDevice => formatter.write_str("the device is not available on the LAN"),
            Self::Invalid => formatter.write_str("invalid pairing code or pairing proof"),
            Self::Io(message) => write!(formatter, "LAN service I/O error: {message}"),
        }
    }
}

impl std::error::Error for PairError {}

/// Runtime configuration shared with the receive thread.
#[derive(Debug, Clone)]
struct ConfigState {
    lan_port: u16,
    host_port: u16,
    touch_port: u16,
    pc_id: String,
    pc_name: String,
    version: String,
}

/// Latest `announce` of one phone.
#[derive(Debug, Clone)]
pub(crate) struct DeviceEntry {
    id: String,
    name: String,
    ip: String,
    port: u16,
    last_seen: Instant,
}

/// One accepted pairing session, created by [`LanService::begin_pairing`]
/// from a phone's `pair_begin_ok` and consumed by [`LanService::pair`].
#[derive(Debug, Clone)]
pub(crate) struct PairSession {
    /// Phone the session belongs to.
    pub(crate) device_id: String,
    /// 16-byte nonce chosen by the phone in `pair_begin_ok`.
    pub(crate) phone_nonce: [u8; NONCE_LEN],
    /// Monotonic instant after which the session is no longer valid.
    pub(crate) expires_at: Instant,
}

/// What the single wait slot is currently reserved for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitKind {
    /// No blocking `begin_pairing` / `pair` call owns the slot.
    Idle,
    /// Waiting for `pair_begin_ok` / `pair_begin_fail`.
    Begin,
    /// Waiting for `pair_ok` / `pair_fail`.
    Pair,
}

/// Reply delivered by the receive thread to a pending blocking pairing call.
#[derive(Debug, Clone)]
enum PairReply {
    /// `pair_begin_ok` with the parsed phone nonce and effective session ttl.
    BeginOk {
        nonce: [u8; NONCE_LEN],
        ttl: Duration,
    },
    /// `pair_begin_fail` with the phone's raw reason.
    BeginFail { reason: String },
    /// `pair_ok`.
    Ok { name: String, proof: String },
    /// `pair_fail`.
    Fail { reason: String },
}

/// Slot that carries the pending pairing attempt (`begin_pairing` or `pair`)
/// and its reply. Only one blocking pairing call can own the slot at a time.
#[derive(Debug)]
struct PairWait {
    kind: WaitKind,
    device_id: String,
    phone_nonce: [u8; NONCE_LEN],
    pc_nonce: [u8; NONCE_LEN],
    /// 本次单播请求的目标地址，用于核对响应来源，避免局域网中其他主机
    /// 抢先回复 `pair_begin_ok` / `pair_begin_fail` 或伪造 `pair_ok` / `pair_fail`。
    target: Option<SocketAddr>,
    reply: Option<PairReply>,
}

impl Default for PairWait {
    fn default() -> Self {
        Self {
            kind: WaitKind::Idle,
            device_id: String::new(),
            phone_nonce: [0u8; NONCE_LEN],
            pc_nonce: [0u8; NONCE_LEN],
            target: None,
            reply: None,
        }
    }
}

impl PairWait {
    /// Release the slot after a blocking call finished or was aborted.
    fn release(&mut self) {
        self.kind = WaitKind::Idle;
        self.device_id.clear();
        self.phone_nonce = [0u8; NONCE_LEN];
        self.pc_nonce = [0u8; NONCE_LEN];
        self.target = None;
        self.reply = None;
    }
}

/// Result of a blocking request/response exchange with a phone.
#[derive(Debug)]
enum ExchangeOutcome {
    /// The phone's reply (already checked against the wait slot's kind).
    Reply(PairReply),
    /// `stop()` was called while waiting.
    Stopped,
    /// The UDP datagram could not be sent.
    SendError(io::Error),
    /// No reply arrived before the deadline.
    Timeout,
}

/// Tunable timings; [`Timing::default`] is the contract behaviour.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    pub(crate) ttl: Duration,
    pub(crate) pair_timeout: Duration,
    pub(crate) resend_interval: Duration,
    pub(crate) max_sends: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ttl: DEVICE_TTL,
            pair_timeout: PAIR_TIMEOUT,
            resend_interval: PAIR_RESEND_INTERVAL,
            max_sends: PAIR_MAX_SENDS,
        }
    }
}

/// State shared between the service handle, the receive thread and any
/// thread blocked in [`LanService::begin_pairing`] or [`LanService::pair`].
/// The receive thread only holds an `Arc<Shared>`, never the `LanService`, so
/// joining it cannot deadlock.
pub(crate) struct Shared {
    running: AtomicBool,
    socket: Arc<UdpSocket>,
    config: Mutex<ConfigState>,
    devices: Mutex<HashMap<String, DeviceEntry>>,
    seen_ips: Mutex<Vec<String>>,
    store: Mutex<PairingStore>,
    pair_wait: Mutex<PairWait>,
    /// Accepted pairing session (created by `begin_pairing`, consumed by
    /// `pair`); visible crate-wide so tests can inspect/expire it.
    pub(crate) pair_session: Mutex<Option<PairSession>>,
    pair_cv: Condvar,
    ttl: Duration,
    pair_timeout: Duration,
    resend_interval: Duration,
    max_sends: u32,
}

/// Lock a mutex, recovering the guard if a previous holder panicked.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether `code` is exactly six ASCII digits.
pub(crate) fn is_valid_pairing_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit())
}

/// Effective pairing-session lifetime from the `ttl` field (seconds) of
/// `pair_begin_ok`.
///
/// A missing or zero `ttl` selects [`PAIR_SESSION_TTL`] (120 s). Any other
/// value is clamped to [`PAIR_SESSION_TTL_MIN_SECS`]..=[`PAIR_SESSION_TTL_MAX_SECS`]
/// (1..=600 s).
pub(crate) fn pair_session_ttl(ttl_secs: Option<u64>) -> Duration {
    match ttl_secs {
        None | Some(0) => PAIR_SESSION_TTL,
        Some(secs) => {
            Duration::from_secs(secs.clamp(PAIR_SESSION_TTL_MIN_SECS, PAIR_SESSION_TTL_MAX_SECS))
        }
    }
}

/// Map a phone's `pair_fail` / `pair_begin_fail` reason to [`PairError`].
fn map_fail_reason(reason: &str) -> PairError {
    match reason {
        "code" => PairError::Code,
        "expired" => PairError::Expired,
        "locked" => PairError::Locked,
        "busy" => PairError::Busy,
        _ => PairError::Invalid,
    }
}

/// Whether `address` lies in `100.64.0.0/10`, the carrier-grade NAT range
/// Tailscale assigns to this machine.
pub(crate) fn is_tailscale_address(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    octets[0] == 100 && (octets[1] & 0b1100_0000) == 64
}

/// Whether `address` is a usable candidate for [`LanService::ips`].
pub(crate) fn is_reportable_ip(address: Ipv4Addr) -> bool {
    !address.is_loopback()
        && !address.is_unspecified()
        && !address.is_broadcast()
        && !address.is_multicast()
}

/// Source address the OS would pick to reach `target` (no packet is sent).
fn route_source_ip(target: SocketAddr) -> Option<Ipv4Addr> {
    if !target.is_ipv4() {
        return None;
    }
    let socket = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))).ok()?;
    socket.connect(target).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(address) => Some(*address.ip()),
        SocketAddr::V6(_) => None,
    }
}

/// Append `address` if it is reportable and not already in `out`.
fn push_unique_ip(out: &mut Vec<String>, address: Ipv4Addr) {
    if !is_reportable_ip(address) {
        return;
    }
    let text = address.to_string();
    if !out.contains(&text) {
        out.push(text);
    }
}

impl Shared {
    /// Dispatch one received datagram.
    pub(crate) fn handle_datagram(&self, data: &[u8], source: SocketAddr, now: Instant) {
        let Some(message) = parse_datagram(data) else {
            return;
        };
        match message {
            LanMessage::Announce(announce) => {
                let config = lock(&self.config).clone();
                if announce.id == config.pc_id {
                    return;
                }
                let socket_ip = match source.ip() {
                    IpAddr::V4(ip) => ip.to_string(),
                    IpAddr::V6(ip) => ip.to_string(),
                };
                // The contract caches the source port of the datagram.
                let port = source.port();
                let name: String = announce.name.chars().take(128).collect();
                let entry = DeviceEntry {
                    id: announce.id.clone(),
                    name: name.clone(),
                    ip: socket_ip.clone(),
                    port,
                    last_seen: now,
                };
                {
                    let mut devices = lock(&self.devices);
                    devices.insert(announce.id.clone(), entry);
                    // Opportunistic pruning keeps a synthetic-time test from
                    // growing the table when real time jumps ahead.
                    devices
                        .retain(|_, item| now.saturating_duration_since(item.last_seen) < self.ttl);
                }
                {
                    let mut seen = lock(&self.seen_ips);
                    if !seen.contains(&socket_ip) {
                        if seen.len() >= MAX_SEEN_IPS {
                            seen.remove(0);
                        }
                        seen.push(socket_ip.clone());
                    }
                }
                {
                    // Keep the persisted endpoint of a paired phone fresh.
                    let store = lock(&self.store);
                    let _ = store.refresh_endpoint(&announce.id, &name, &socket_ip, port);
                }
                let ack = build_ack(
                    &config.pc_id,
                    &config.pc_name,
                    &config.version,
                    config.lan_port,
                    config.host_port,
                    config.touch_port,
                );
                let _ = self.socket.send_to(ack.as_bytes(), source);
            }
            LanMessage::PairBeginOk { id, nonce, ttl } => {
                if id != lock(&self.config).pc_id {
                    return;
                }
                let Some(phone_nonce) = parse_nonce_hex(&nonce) else {
                    return;
                };
                let matched = {
                    let mut wait = lock(&self.pair_wait);
                    // 只接受本次单播目标（同一 ip:port）的回复：同一台手机用
                    // 其 announce 端口回复，其他主机不知道目标端口，仅核对
                    // pc_id 会让局域网内的抢答覆盖正确 nonce 导致配对失败。
                    if wait.kind != WaitKind::Begin
                        || wait.reply.is_some()
                        || wait.target != Some(source)
                    {
                        false
                    } else {
                        wait.reply = Some(PairReply::BeginOk {
                            nonce: phone_nonce,
                            ttl: pair_session_ttl(ttl),
                        });
                        true
                    }
                };
                if matched {
                    self.pair_cv.notify_all();
                }
            }
            LanMessage::PairBeginFail { id, reason } => {
                if id != lock(&self.config).pc_id {
                    return;
                }
                let matched = {
                    let mut wait = lock(&self.pair_wait);
                    // 与 `pair_begin_ok` 相同：只接受本次单播目标发回的失败原因。
                    if wait.kind != WaitKind::Begin
                        || wait.reply.is_some()
                        || wait.target != Some(source)
                    {
                        false
                    } else {
                        wait.reply = Some(PairReply::BeginFail { reason });
                        true
                    }
                };
                if matched {
                    self.pair_cv.notify_all();
                }
            }
            LanMessage::PairOk {
                id,
                name,
                pc_nonce,
                phone_nonce,
                proof,
            } => {
                let Some(pc_nonce) = parse_nonce_hex(&pc_nonce) else {
                    return;
                };
                let Some(phone_nonce) = parse_nonce_hex(&phone_nonce) else {
                    return;
                };
                let matched = {
                    let mut wait = lock(&self.pair_wait);
                    // First matching reply wins; later datagrams cannot
                    // overwrite a reply that has not been collected yet.
                    // 手机可能从同一 IP 的另一个端口回复，因此只核对来源 IP；
                    // 这能阻止局域网中其他主机伪造 pair_ok。
                    if wait.kind != WaitKind::Pair
                        || wait.reply.is_some()
                        || !wait.target.is_some_and(|target| target.ip() == source.ip())
                        || wait.device_id != id
                        || wait.pc_nonce != pc_nonce
                        || wait.phone_nonce != phone_nonce
                    {
                        None
                    } else {
                        wait.reply = Some(PairReply::Ok { name, proof });
                        Some(())
                    }
                };
                if matched.is_some() {
                    self.pair_cv.notify_all();
                }
            }
            LanMessage::PairFail {
                id,
                pc_nonce,
                phone_nonce,
                reason,
            } => {
                let Some(pc_nonce) = parse_nonce_hex(&pc_nonce) else {
                    return;
                };
                let Some(phone_nonce) = parse_nonce_hex(&phone_nonce) else {
                    return;
                };
                let matched = {
                    let mut wait = lock(&self.pair_wait);
                    // See the `pair_ok` branch: first matching reply wins.
                    // 同样只接受来自本次目标 IP 的 pair_fail。
                    if wait.kind != WaitKind::Pair
                        || wait.reply.is_some()
                        || !wait.target.is_some_and(|target| target.ip() == source.ip())
                        || wait.device_id != id
                        || wait.pc_nonce != pc_nonce
                        || wait.phone_nonce != phone_nonce
                    {
                        None
                    } else {
                        wait.reply = Some(PairReply::Fail { reason });
                        Some(())
                    }
                };
                if matched.is_some() {
                    self.pair_cv.notify_all();
                }
            }
            // `connect_req` is sent by the PC to a phone; a PC that receives
            // one ignores it like any other message it does not handle.
            LanMessage::ConnectReq(_) | LanMessage::Other(_) => {}
        }
    }

    /// Drop devices whose last `announce` is at least the TTL old.
    pub(crate) fn prune_at(&self, now: Instant) {
        let ttl = self.ttl;
        let mut devices = lock(&self.devices);
        devices.retain(|_, entry| now.saturating_duration_since(entry.last_seen) < ttl);
    }

    /// Live entries keyed by id, pruned at `now`.
    fn live_devices(&self, now: Instant) -> HashMap<String, DeviceEntry> {
        let ttl = self.ttl;
        let mut devices = lock(&self.devices);
        devices.retain(|_, entry| now.saturating_duration_since(entry.last_seen) < ttl);
        devices.clone()
    }

    /// Send `packet` to `target`, retransmit it every `resend_interval` up to
    /// `max_sends` times in total, and wait until a reply was stored in the
    /// wait slot, `stop()` was called, or `pair_timeout` elapsed.
    ///
    /// The caller must already own the wait slot (`kind != Idle`). The slot
    /// is released before returning. Waiting is done on the condition
    /// variable, so there is no busy loop.
    fn exchange(&self, packet: &[u8], target: SocketAddr) -> ExchangeOutcome {
        let deadline = Instant::now() + self.pair_timeout;
        let mut next_send = Instant::now();
        let mut sends = 0u32;
        loop {
            if !self.running.load(Ordering::SeqCst) {
                lock(&self.pair_wait).release();
                return ExchangeOutcome::Stopped;
            }
            let now = Instant::now();
            if sends < self.max_sends && now >= next_send {
                if let Err(error) = self.socket.send_to(packet, target) {
                    lock(&self.pair_wait).release();
                    return ExchangeOutcome::SendError(error);
                }
                sends += 1;
                next_send = now + self.resend_interval;
                continue;
            }
            let mut wait = lock(&self.pair_wait);
            if let Some(reply) = wait.reply.take() {
                wait.release();
                return ExchangeOutcome::Reply(reply);
            }
            if now >= deadline {
                wait.release();
                return ExchangeOutcome::Timeout;
            }
            // Once every allowed send went out, only the deadline (or a
            // reply notification) ends the wait.
            let wake = if sends < self.max_sends {
                deadline.min(next_send)
            } else {
                deadline
            };
            let pause = wake.saturating_duration_since(now);
            if pause > Duration::ZERO {
                let _ = self.pair_cv.wait_timeout(wait, pause);
            }
        }
    }

    /// Drop the pairing session when it still belongs to `device_id` and was
    /// created from `phone_nonce`.
    fn clear_session(&self, device_id: &str, phone_nonce: [u8; NONCE_LEN]) {
        let mut session = lock(&self.pair_session);
        let same_session = session.as_ref().is_some_and(|current| {
            current.device_id == device_id && current.phone_nonce == phone_nonce
        });
        if same_session {
            *session = None;
        }
    }

    /// Drop the pairing session of `device_id`, whatever its nonce.
    fn clear_session_for(&self, device_id: &str) {
        let mut session = lock(&self.pair_session);
        if session
            .as_ref()
            .is_some_and(|current| current.device_id == device_id)
        {
            *session = None;
        }
    }
}

/// The receive loop: runs until `running` is cleared.
fn receive_loop(shared: Arc<Shared>) {
    let mut buffer = [0u8; 2048];
    while shared.running.load(Ordering::Acquire) {
        match shared.socket.recv_from(&mut buffer) {
            Ok((length, source)) => {
                if !shared.running.load(Ordering::Acquire) {
                    break;
                }
                let length = length.min(buffer.len());
                shared.handle_datagram(&buffer[..length], source, Instant::now());
            }
            Err(error) => match error.kind() {
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
                    shared.prune_at(Instant::now());
                }
                io::ErrorKind::Interrupted => {}
                _ => {
                    if !shared.running.load(Ordering::Acquire) {
                        break;
                    }
                    // Windows reports ICMP port-unreachable for a previous
                    // send_to as WSAECONNRESET on the next receive. Pause
                    // briefly instead of spinning, then keep serving.
                    thread::sleep(Duration::from_millis(20));
                }
            },
        }
    }
}

/// Running LAN discovery and pairing service. Stopping happens on
/// [`LanService::stop`] or on drop.
pub struct LanService {
    pub(crate) shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for LanService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LanService")
            .field("config", &self.config())
            .field("running", &self.is_running())
            .finish()
    }
}

impl LanService {
    /// Bind `0.0.0.0:<config.lan_port>` and start the background receive
    /// thread.
    ///
    /// The PC identifier is taken from `store` when present; otherwise
    /// `config.pc_id` is used if non-empty; otherwise a random 32-hex id is
    /// generated and persisted immediately. `store` and the service share
    /// state, so a store opened earlier sees later pairings.
    ///
    /// # Errors
    ///
    /// Returns an `io::Error` when the UDP socket cannot be bound, the
    /// generated PC identifier cannot be persisted or the receive thread
    /// cannot be spawned.
    pub fn start(config: LanConfig, store: PairingStore) -> io::Result<Self> {
        Self::start_inner(config, store, Timing::default())
    }

    /// [`LanService::start`] with explicit timings (used by tests).
    pub(crate) fn start_inner(
        config: LanConfig,
        store: PairingStore,
        timing: Timing,
    ) -> io::Result<Self> {
        let socket = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], config.lan_port)))?;
        socket.set_read_timeout(Some(RECV_TIMEOUT))?;
        let lan_port = socket.local_addr()?.port();

        let resolved_id = match store.pc_id().filter(|id| !id.trim().is_empty()) {
            Some(stored) => stored,
            None => {
                let candidate = if config.pc_id.trim().is_empty() {
                    random_hex(NONCE_LEN)
                } else {
                    config.pc_id.trim().to_string()
                };
                store.set_pc_id(&candidate).map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        format!("dx-lan: cannot persist pc_id: {error}"),
                    )
                })?;
                candidate
            }
        };
        let pc_name = if config.pc_name.trim().is_empty() {
            FALLBACK_PC_NAME.to_string()
        } else {
            config.pc_name.trim().to_string()
        };
        let version = if config.version.trim().is_empty() {
            env!("CARGO_PKG_VERSION").to_string()
        } else {
            config.version.trim().to_string()
        };

        let shared = Arc::new(Shared {
            running: AtomicBool::new(true),
            socket: Arc::new(socket),
            config: Mutex::new(ConfigState {
                lan_port,
                host_port: config.host_port,
                touch_port: config.touch_port,
                pc_id: resolved_id,
                pc_name,
                version,
            }),
            devices: Mutex::new(HashMap::new()),
            seen_ips: Mutex::new(Vec::new()),
            store: Mutex::new(store),
            pair_wait: Mutex::new(PairWait::default()),
            pair_session: Mutex::new(None),
            pair_cv: Condvar::new(),
            ttl: timing.ttl,
            pair_timeout: timing.pair_timeout,
            resend_interval: timing.resend_interval,
            max_sends: timing.max_sends,
        });

        let thread_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("dx-lan-recv".to_string())
            .spawn(move || receive_loop(thread_shared))
            .map_err(|error| {
                shared.running.store(false, Ordering::SeqCst);
                error
            })?;

        Ok(Self {
            shared,
            thread: Mutex::new(Some(handle)),
        })
    }

    /// Stop the receive thread and wait for it to exit. Idempotent; also
    /// called from `Drop`. A [`LanService::begin_pairing`] or
    /// [`LanService::pair`] blocked in another thread is woken and returns
    /// `PairError::Io`. Any pending pairing session is discarded.
    pub fn stop(&self) {
        self.shared.running.store(false, Ordering::SeqCst);
        {
            let mut wait = lock(&self.shared.pair_wait);
            if wait.kind != WaitKind::Idle {
                wait.reply = None;
            }
        }
        self.shared.pair_cv.notify_all();
        *lock(&self.shared.pair_session) = None;
        let handle = lock(&self.thread).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    /// Whether the service has been started and not stopped.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::SeqCst)
    }

    /// Current configuration, including the effective ports and PC id.
    #[must_use]
    pub fn config(&self) -> LanConfig {
        let config = lock(&self.shared.config);
        LanConfig {
            lan_port: config.lan_port,
            host_port: config.host_port,
            touch_port: config.touch_port,
            pc_id: config.pc_id.clone(),
            pc_name: config.pc_name.clone(),
            version: config.version.clone(),
        }
    }

    /// The effective PC identifier (stored or generated at start).
    #[must_use]
    pub fn pc_id(&self) -> String {
        lock(&self.shared.config).pc_id.clone()
    }

    /// Address the UDP socket is bound to.
    ///
    /// # Errors
    ///
    /// Returns an error when the socket's local address cannot be read.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.shared.socket.local_addr()
    }

    /// A handle to the shared pairing store.
    #[must_use]
    pub fn store(&self) -> PairingStore {
        lock(&self.shared.store).clone()
    }

    /// Paired devices (also listed while offline) plus nearby unpaired
    /// devices currently online.
    ///
    /// Online means an `announce` arrived within the last five seconds.
    /// `paired` reflects whether the store holds a record for the device and
    /// `trusted` mirrors that record's `trusted` flag (always `false` for an
    /// unpaired device). Paired devices come first in store order; nearby
    /// unpaired devices follow sorted by id.
    #[must_use]
    pub fn devices(&self) -> Vec<LanDevice> {
        self.devices_at(Instant::now())
    }

    /// [`LanService::devices`] evaluated at an explicit instant.
    pub(crate) fn devices_at(&self, now: Instant) -> Vec<LanDevice> {
        let live = self.shared.live_devices(now);
        let paired_devices = lock(&self.shared.store).devices();
        let mut out = Vec::with_capacity(paired_devices.len() + live.len());
        for stored in &paired_devices {
            if let Some(entry) = live.get(&stored.id) {
                out.push(LanDevice {
                    id: stored.id.clone(),
                    name: if entry.name.is_empty() {
                        stored.name.clone()
                    } else {
                        entry.name.clone()
                    },
                    ip: entry.ip.clone(),
                    port: entry.port,
                    paired: true,
                    online: true,
                    trusted: stored.trusted,
                });
            } else {
                out.push(LanDevice {
                    id: stored.id.clone(),
                    name: stored.name.clone(),
                    ip: stored.ip.clone(),
                    port: stored.port,
                    paired: true,
                    online: false,
                    trusted: stored.trusted,
                });
            }
        }
        let mut nearby: Vec<&DeviceEntry> = live
            .values()
            .filter(|entry| !paired_devices.iter().any(|stored| stored.id == entry.id))
            .collect();
        nearby.sort_by(|left, right| left.id.cmp(&right.id));
        for entry in nearby {
            out.push(LanDevice {
                id: entry.id.clone(),
                name: entry.name.clone(),
                ip: entry.ip.clone(),
                port: entry.port,
                paired: false,
                online: true,
                trusted: false,
            });
        }
        out
    }

    /// Candidate IPv4 addresses of this machine as strings.
    ///
    /// * the primary egress IP, from a UDP `connect` to `8.8.8.8:80`;
    /// * for every phone address seen in an `announce`, the source IP the
    ///   routing table picks for that phone;
    /// * the Tailscale address when a UDP `connect` to `100.100.100.100:53`
    ///   yields an address in `100.64.0.0/10`.
    ///
    /// Loopback, unspecified, broadcast and multicast addresses are excluded
    /// and duplicates are removed. No packet is sent by the `connect` calls.
    #[must_use]
    pub fn ips(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(primary) = route_source_ip(SocketAddr::from(([8, 8, 8, 8], 80))) {
            push_unique_ip(&mut out, primary);
        }
        let seen = lock(&self.shared.seen_ips).clone();
        for phone in &seen {
            let Ok(address) = phone.parse::<Ipv4Addr>() else {
                continue;
            };
            if let Some(source) = route_source_ip(SocketAddr::from((address, 80))) {
                push_unique_ip(&mut out, source);
            }
        }
        if let Some(tailscale) = route_source_ip(SocketAddr::from(([100, 100, 100, 100], 53))) {
            if is_tailscale_address(tailscale) {
                push_unique_ip(&mut out, tailscale);
            }
        }
        out
    }

    /// Start pairing with an online nearby phone (PC-initiated flow).
    ///
    /// The call unicasts `pair_begin` to the phone's `ip:port`, retransmits
    /// it while waiting and blocks for at most about five seconds until the
    /// phone's `pair_begin_ok` (whose `id` must equal this PC's id and whose
    /// `nonce` must be 32 lowercase hex characters) or `pair_begin_fail`
    /// arrives. On success the pairing session is stored as `pair_session`
    /// with `expires_at = now + ttl` (the phone's `ttl` seconds, clamped to
    /// 1..=600, default 120) and `Ok(())` is returned; the phone now shows a
    /// six-digit code for [`LanService::pair`].
    ///
    /// The phone must be in the live device table (an `announce` arrived
    /// within the last five seconds). If an unexpired session already exists
    /// for another device the call returns [`PairError::Busy`]; re-beginning
    /// for the same device replaces that session on success.
    ///
    /// # Errors
    ///
    /// * [`PairError::NoDevice`] — the service is not running, or the device
    ///   is not in the live device table.
    /// * [`PairError::Busy`] — another device has an unexpired pairing
    ///   session, another blocking pairing call is in progress, or the phone
    ///   answered `pair_begin_fail` with `reason:"busy"`.
    /// * [`PairError::Timeout`] — no `pair_begin_ok` / `pair_begin_fail`
    ///   arrived before the deadline.
    /// * [`PairError::Locked`] / [`PairError::Expired`] — mapped from the
    ///   phone's `pair_begin_fail` reason.
    /// * [`PairError::Invalid`] — `pair_begin_fail` carried an unknown
    ///   reason, or an unexpected reply kind arrived.
    /// * [`PairError::Io`] — the datagram could not be sent, or the service
    ///   was stopped while waiting.
    pub fn begin_pairing(&self, device_id: &str) -> Result<(), PairError> {
        if !self.shared.running.load(Ordering::SeqCst) {
            return Err(PairError::NoDevice);
        }
        let entry = self
            .shared
            .live_devices(Instant::now())
            .get(device_id)
            .cloned();
        let Some(entry) = entry else {
            return Err(PairError::NoDevice);
        };
        let Ok(ip) = entry.ip.parse::<IpAddr>() else {
            return Err(PairError::NoDevice);
        };
        let target = SocketAddr::new(ip, entry.port);
        {
            let now = Instant::now();
            let mut session = lock(&self.shared.pair_session);
            if session
                .as_ref()
                .is_some_and(|current| now >= current.expires_at)
            {
                *session = None;
            }
            if session
                .as_ref()
                .is_some_and(|current| current.device_id != device_id)
            {
                return Err(PairError::Busy);
            }
        }
        let config = lock(&self.shared.config).clone();
        let packet = build_pair_begin(&config.pc_id, &config.pc_name, &config.version);
        {
            let mut wait = lock(&self.shared.pair_wait);
            if wait.kind != WaitKind::Idle {
                return Err(PairError::Busy);
            }
            wait.kind = WaitKind::Begin;
            wait.device_id = device_id.to_string();
            wait.phone_nonce = [0u8; NONCE_LEN];
            wait.pc_nonce = [0u8; NONCE_LEN];
            wait.target = Some(target);
            wait.reply = None;
        }
        match self.shared.exchange(packet.as_bytes(), target) {
            ExchangeOutcome::Reply(PairReply::BeginOk { nonce, ttl }) => {
                let now = Instant::now();
                let mut session = lock(&self.shared.pair_session);
                if session.as_ref().is_some_and(|current| {
                    current.device_id != device_id && now < current.expires_at
                }) {
                    return Err(PairError::Busy);
                }
                *session = Some(PairSession {
                    device_id: device_id.to_string(),
                    phone_nonce: nonce,
                    expires_at: now + ttl,
                });
                Ok(())
            }
            ExchangeOutcome::Reply(PairReply::BeginFail { reason }) => {
                Err(map_fail_reason(&reason))
            }
            ExchangeOutcome::Reply(_) => Err(PairError::Invalid),
            ExchangeOutcome::Stopped => Err(PairError::Io("lan service is stopped".to_string())),
            ExchangeOutcome::SendError(error) => Err(PairError::Io(error.to_string())),
            ExchangeOutcome::Timeout => Err(PairError::Timeout),
        }
    }

    /// Cancel the pending pairing session of `device_id` (no datagram is
    /// sent). Has no effect when the pending session belongs to another
    /// device or when there is none. A [`LanService::pair`] call that is
    /// currently waiting for the phone's reply on that session returns
    /// [`PairError::Expired`] instead of saving a record.
    pub fn cancel_pairing(&self, device_id: &str) {
        self.shared.clear_session_for(device_id);
    }

    /// Ask a nearby phone to start connecting to this PC (`connect_req`).
    ///
    /// Unicasts one `connect_req` datagram to the phone's announce endpoint
    /// (the same `ip:port` that receives `pair_begin`). Delivery is
    /// best-effort UDP: `true` means the datagram was handed to the socket,
    /// not that the phone received or accepted it, so callers that need
    /// reliability repeat the call. Returns `false` when the service is not
    /// running, `device_id` is not in the live device table (unknown, offline
    /// or not announced within [`DEVICE_TTL`]), or the send failed. A leading
    /// `wifi:` prefix on `device_id` is ignored. Pairing state is untouched.
    #[must_use]
    pub fn request_connect(&self, device_id: &str) -> bool {
        if !self.shared.running.load(Ordering::SeqCst) {
            return false;
        }
        let device_id = device_id.strip_prefix("wifi:").unwrap_or(device_id);
        let entry = self
            .shared
            .live_devices(Instant::now())
            .get(device_id)
            .cloned();
        let Some(entry) = entry else {
            return false;
        };
        let Ok(ip) = entry.ip.parse::<IpAddr>() else {
            return false;
        };
        let target = SocketAddr::new(ip, entry.port);
        let config = lock(&self.shared.config).clone();
        let packet = build_connect_req(&config.pc_id, &config.pc_name, &config.version);
        self.shared
            .socket
            .send_to(packet.as_bytes(), target)
            .is_ok()
    }

    /// Complete pairing with an online phone, using the six-digit code the
    /// phone shows after [`LanService::begin_pairing`].
    ///
    /// `code` must be six ASCII digits. The device must have an unexpired
    /// pairing session created by `begin_pairing`; the session's phone nonce
    /// is used to derive the keys. The call blocks for at most about five
    /// seconds: it sends `pair_request`, retransmits it twice more while
    /// waiting, and returns as soon as the phone's `pair_ok` or `pair_fail`
    /// arrives. On `pair_ok` the proof is recomputed from the code and both
    /// nonces and compared in constant time; only then is the new token (with
    /// the phone's name/ip/port and the configured ports) persisted to the
    /// store with `trusted: false`.
    ///
    /// The session is cleared on success and when the phone answers
    /// `pair_fail` with `expired` or `locked`. A `pair_fail` with `code`
    /// (or `busy`) keeps the session so the user can retype the code.
    ///
    /// # Errors
    ///
    /// * [`PairError::Invalid`] — `code` is not six ASCII digits, or the
    ///   `pair_ok` proof did not verify.
    /// * [`PairError::Expired`] — there is no pairing session for this
    ///   device, the session expired, the phone reported `expired`, or the
    ///   session was cancelled, forgotten or replaced while waiting.
    /// * [`PairError::NoDevice`] — the device is not in the live device
    ///   table (never announced or its announce expired).
    /// * [`PairError::Busy`] — another blocking pairing call is already
    ///   running, or the phone answered `pair_fail` with `reason:"busy"`.
    /// * [`PairError::Timeout`] — no reply arrived within the deadline.
    /// * [`PairError::Code`] / [`PairError::Locked`] / [`PairError::Busy`] /
    ///   [`PairError::Expired`] — mapped from the phone's `pair_fail` reason.
    /// * [`PairError::Io`] — the service is stopped, the datagram could not be
    ///   sent, or the store could not be written.
    pub fn pair(&self, device_id: &str, code: &str) -> Result<(), PairError> {
        if !is_valid_pairing_code(code) {
            return Err(PairError::Invalid);
        }
        if !self.shared.running.load(Ordering::SeqCst) {
            return Err(PairError::Io("lan service is stopped".to_string()));
        }
        let phone_nonce = {
            let mut session = lock(&self.shared.pair_session);
            let now = Instant::now();
            let usable = session
                .as_ref()
                .is_some_and(|current| current.device_id == device_id && now < current.expires_at);
            if usable {
                session.as_ref().map(|current| current.phone_nonce)
            } else {
                if session
                    .as_ref()
                    .is_some_and(|current| current.device_id == device_id)
                {
                    *session = None;
                }
                None
            }
        };
        let Some(phone_nonce) = phone_nonce else {
            return Err(PairError::Expired);
        };
        let entry = self
            .shared
            .live_devices(Instant::now())
            .get(device_id)
            .cloned();
        let Some(entry) = entry else {
            return Err(PairError::NoDevice);
        };
        let Ok(ip) = entry.ip.parse::<IpAddr>() else {
            return Err(PairError::NoDevice);
        };
        let target = SocketAddr::new(ip, entry.port);
        let pc_nonce: [u8; NONCE_LEN] = random_array();
        let token: [u8; 32] = random_array();
        let config = lock(&self.shared.config).clone();
        let key = derive_session_key(code, &phone_nonce, &pc_nonce);
        let request_proof = pair_request_proof(&key, &config.pc_id, &pc_nonce);
        let keystream = token_keystream(&key, &pc_nonce, &phone_nonce);
        let sealed = seal_token(&token, &keystream);
        let packet = build_pair_request(
            &config.pc_id,
            &config.pc_name,
            &config.version,
            &hex_encode(&pc_nonce),
            &hex_encode(&phone_nonce),
            &hex_encode(&request_proof),
            &hex_encode(&sealed),
            config.lan_port,
            config.host_port,
            config.touch_port,
        );

        {
            let mut wait = lock(&self.shared.pair_wait);
            if wait.kind != WaitKind::Idle {
                return Err(PairError::Busy);
            }
            wait.kind = WaitKind::Pair;
            wait.device_id = device_id.to_string();
            wait.phone_nonce = phone_nonce;
            wait.pc_nonce = pc_nonce;
            wait.target = Some(target);
            wait.reply = None;
        }

        let reply = match self.shared.exchange(packet.as_bytes(), target) {
            ExchangeOutcome::Reply(reply) => reply,
            ExchangeOutcome::Stopped => {
                return Err(PairError::Io("lan service is stopped".to_string()))
            }
            ExchangeOutcome::SendError(error) => return Err(PairError::Io(error.to_string())),
            ExchangeOutcome::Timeout => return Err(PairError::Timeout),
        };

        match reply {
            PairReply::Fail { reason } => {
                let mapped = map_fail_reason(&reason);
                if matches!(mapped, PairError::Expired | PairError::Locked) {
                    self.shared.clear_session(device_id, phone_nonce);
                }
                Err(mapped)
            }
            PairReply::Ok { name, proof } => {
                let expected = pair_ok_proof(&key, &config.pc_id, &pc_nonce, &phone_nonce);
                let proof_ok = hex_decode(&proof).is_some_and(|bytes| {
                    bytes.len() == expected.len() && constant_time_eq(&expected, &bytes)
                });
                if !proof_ok {
                    return Err(PairError::Invalid);
                }
                let latest = lock(&self.shared.devices)
                    .get(device_id)
                    .cloned()
                    .unwrap_or_else(|| entry.clone());
                let display_name = if !latest.name.is_empty() {
                    latest.name.clone()
                } else if !name.is_empty() {
                    name
                } else {
                    device_id.to_string()
                };
                let record = PairedDevice {
                    id: device_id.to_string(),
                    name: display_name,
                    ip: latest.ip.clone(),
                    port: latest.port,
                    host_port: config.host_port,
                    touch_port: config.touch_port,
                    token: token.to_vec(),
                    paired_at: unix_now_secs(),
                    trusted: false,
                };
                // Hold the session lock across check-and-save so a concurrent
                // cancel_pairing / forget / stop cannot slip in between: a
                // cancelled session must never end in a saved record.
                let mut session = lock(&self.shared.pair_session);
                let still_current = session.as_ref().is_some_and(|current| {
                    current.device_id == device_id && current.phone_nonce == phone_nonce
                });
                if !still_current {
                    return Err(PairError::Expired);
                }
                let store = lock(&self.shared.store);
                store
                    .upsert(record)
                    .map_err(|error| PairError::Io(error.to_string()))?;
                *session = None;
                Ok(())
            }
            PairReply::BeginOk { .. } | PairReply::BeginFail { .. } => Err(PairError::Invalid),
        }
    }

    /// Mark a paired device as trusted or untrusted and persist the change.
    ///
    /// Returns `true` when the device was found in the store and the new
    /// value is in effect (including when the store could not be written;
    /// the in-memory value is updated either way). Returns `false` when no
    /// record exists for `device_id`.
    #[must_use]
    pub fn set_trusted(&self, device_id: &str, trusted: bool) -> bool {
        lock(&self.shared.store)
            .set_trusted(device_id, trusted)
            .unwrap_or(true)
    }

    /// Forget a phone: cancel its pending pairing session, delete its record
    /// (and token) from the store, and when the device is currently online
    /// also unicast a `forget_request`
    /// (`proof = HMAC(token, "dx-lan1 forget|" | hex(nonce))`, fresh random
    /// nonce) to its `ip:port`. Offline devices are only removed locally; a
    /// device that is not paired is left untouched.
    pub fn forget(&self, device_id: &str) {
        self.shared.clear_session_for(device_id);
        let record = {
            let store = lock(&self.shared.store);
            let record = store.get(device_id);
            if record.is_some() {
                let _ = store.remove(device_id);
            }
            record
        };
        let Some(record) = record else {
            return;
        };
        let live = lock(&self.shared.devices).get(device_id).cloned();
        let Some(entry) = live else {
            return;
        };
        let Ok(ip) = entry.ip.parse::<Ipv4Addr>() else {
            return;
        };
        let target = SocketAddr::from((ip, entry.port));
        let config = lock(&self.shared.config).clone();
        let nonce: [u8; NONCE_LEN] = random_array();
        let proof = forget_proof(&record.token, &nonce);
        let packet = build_forget_request(&config.pc_id, &hex_encode(&nonce), &hex_encode(&proof));
        let _ = self.shared.socket.send_to(packet.as_bytes(), target);
    }

    /// Update the advertised video/touch ports at runtime and persist them
    /// onto the paired-device records (best effort).
    pub fn set_ports(&self, host_port: u16, touch_port: u16) {
        {
            let mut config = lock(&self.shared.config);
            config.host_port = host_port;
            config.touch_port = touch_port;
        }
        let store = lock(&self.shared.store);
        let _ = store.update_ports(host_port, touch_port);
    }

    /// The raw token of a paired device, if any.
    #[must_use]
    pub fn token_for(&self, device_id: &str) -> Option<Vec<u8>> {
        lock(&self.shared.store).token_for(device_id)
    }
}

impl Drop for LanService {
    fn drop(&mut self) {
        self.stop();
    }
}
