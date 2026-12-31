//! Loopback touch listener: single active connection takeover, compatible
//! auth challenge/response, failure rate limiting, watchdog and clean stop.
//!
//! Behavior notes (contract section 1):
//! * Strict mode with an old 2.4.9 APK: the challenge record is written to the
//!   socket (the old client ignores bytes from the host); when the old client
//!   sends its first touch record (`DOWN`), the server logs
//!   `触摸认证失败: {addr}`, counts `rejected_auth`, closes the connection and
//!   the old `InputClient` reconnects every ~700 ms until the rate limiter
//!   pauses accepting for the cooldown window (`触摸认证失败次数过多，暂停接受连接 10 秒`).
//! * Compat mode lets legacy unauthenticated clients through once (one
//!   server-wide counter and log line); authenticated clients work in both
//!   Compat and Strict.
//! * A takeover by a new connection owns all state from then on: the old
//!   reader thread never releases the new connection's pressed button.
//!
//! # Threading
//!
//! `TouchProcessor` (from `dx-protocol`) is not `Send` (its `NoticeHook` is
//! `Box<dyn FnMut(u16, &str)>`), so instead of sharing it behind a mutex a
//! dedicated `touch-worker` thread owns the processor, the mouse injector and
//! all connection/auth state. The accept, reader and watchdog threads send
//! commands over an `mpsc` channel; the worker replies on per-command
//! `sync_channel`s for synchronous queries (`stats`, `release`, `accept`).

use std::collections::{HashSet, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_core::crypto::ChaCha20;
use dx_core::{DxError, Result};
use dx_protocol::touch::{
    ScreenRect, TouchProcessor, TouchRecord, TouchSink, RECV_SIZE, RECV_TIMEOUT_S,
    TOUCH_DISCONNECTED_LOG,
};

use crate::auth::{self, AuthMode};
use crate::injector::{build_injector, MouseInjector};
use crate::types::{LogSink, NoticeHook, NoticeKind, PhoneNotice, TouchConfig, TouchServerStats};
use crate::win32;

const LISTENING_PREFIX: &str = "触摸通道监听 127.0.0.1:";
const CONNECTED_PREFIX: &str = "触摸通道已连接: ";
const AUTH_FAILED_PREFIX: &str = "触摸认证失败: ";
const AUTH_PAUSE_LOG: &str = "触摸认证失败次数过多，暂停接受连接 10 秒";
const LEGACY_PREFIX: &str = "旧版手机客户端（未认证）已连接: ";
const LEGACY_SUFFIX: &str = "（兼容模式放行）";
const TAKEOVER_REASON: &str = "新连接接管";
const WATCHDOG_REASON: &str = "手机长时间没有动作";
const STOP_REASON: &str = "触摸服务已停止";
const ACCEPT_POLL: Duration = Duration::from_millis(5);
const WATCHDOG_WAKE_SLICE: Duration = Duration::from_millis(50);
const THREAD_JOIN_TIMEOUT: Duration = Duration::from_secs(2);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

fn lock_or_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

enum AuthPhase {
    /// `AuthMode::Off`: AUTH records are ignored and no handshake is required.
    NotRequired,
    /// Waiting for response record `received` (0..4) to complete `buffer`.
    Pending {
        expected: [u8; auth::AUTH_PROOF_LEN],
        received: usize,
        buffer: [u8; auth::AUTH_PROOF_LEN],
    },
    /// Proof verified; all normal records are allowed.
    Authenticated,
    /// Compat mode legacy client; allowed but unauthenticated.
    Legacy,
}

struct ConnAuth {
    phase: AuthPhase,
    /// Challenge nonce this connection was issued; input for the touch stream key.
    nonce: Option<u32>,
}

impl ConnAuth {
    fn new(
        mode: AuthMode,
        expected: Option<[u8; auth::AUTH_PROOF_LEN]>,
        nonce: Option<u32>,
    ) -> Self {
        let phase = match (mode, expected) {
            (AuthMode::Off, _) => AuthPhase::NotRequired,
            (_, Some(expected)) => AuthPhase::Pending {
                expected,
                received: 0,
                buffer: [0u8; auth::AUTH_PROOF_LEN],
            },
            (_, None) => AuthPhase::Legacy,
        };
        Self { phase, nonce }
    }

    fn is_allowed(&self) -> bool {
        matches!(
            self.phase,
            AuthPhase::NotRequired | AuthPhase::Authenticated | AuthPhase::Legacy
        )
    }
}

enum AuthStep {
    Ignored,
    Authenticated,
    Failed,
}

struct ActiveConn {
    id: u64,
    addr: String,
    shutdown: TcpStream,
    auth: ConnAuth,
    pending: Vec<u8>,
    /// Set once the proof is verified: all later records are ChaCha20 ciphertext.
    touch_cipher: Option<ChaCha20>,
}

struct Outputs {
    logs: Vec<String>,
    notices: Vec<(u16, String)>,
}

struct SinkAdapter<'a> {
    injector: &'a mut dyn MouseInjector,
}

impl TouchSink for SinkAdapter<'_> {
    fn down(&mut self, x: u16, y: u16) {
        self.injector.down(x, y);
    }

    fn move_to(&mut self, x: u16, y: u16) {
        self.injector.move_to(x, y);
    }

    fn up(&mut self, x: u16, y: u16) {
        self.injector.up(x, y);
    }

    fn right_click(&mut self, x: u16, y: u16) {
        self.injector.right_click(x, y);
    }

    fn scroll(&mut self, dx: i16, dy: i16) {
        self.injector.scroll(dx, dy);
    }

    fn release(&mut self, why: &str) -> bool {
        self.injector.release(why)
    }
}

struct AcceptReply {
    proceed: bool,
    challenge: Option<[u8; 9]>,
}

enum Command {
    SetRect(Option<ScreenRect>),
    SetDevice(Option<String>),
    Release {
        why: String,
        reply: SyncSender<bool>,
    },
    Stats {
        reply: SyncSender<TouchServerStats>,
    },
    ActiveClient {
        reply: SyncSender<Option<String>>,
    },
    Accept {
        conn_id: u64,
        addr: String,
        shutdown: TcpStream,
        reply: SyncSender<AcceptReply>,
    },
    Chunk {
        conn_id: u64,
        data: Vec<u8>,
    },
    Disconnect {
        conn_id: u64,
    },
    ChallengeFailed {
        conn_id: u64,
    },
    WatchdogTick,
    Stop {
        reply: SyncSender<TouchServerStats>,
    },
    Exit,
}

struct WorkerSetup {
    injector: Box<dyn MouseInjector>,
    log: LogSink,
    on_notice: NoticeHook,
    auth: AuthMode,
    secret: Vec<u8>,
    double_click_ms: u32,
    auth_window: Duration,
    auth_cooldown: Duration,
    auth_fail_threshold: u32,
    watchdog_interval: Duration,
    stuck_after: f64,
}

struct Worker {
    injector: Box<dyn MouseInjector>,
    processor: TouchProcessor,
    log: LogSink,
    on_notice: NoticeHook,
    auth: AuthMode,
    secret: Vec<u8>,
    auth_window: Duration,
    auth_cooldown: Duration,
    auth_fail_threshold: u32,
    stuck_after: f64,
    logs_cursor: usize,
    notices_cursor: usize,
    active: Option<ActiveConn>,
    rejected_auth: u64,
    legacy_clients: u64,
    legacy_logged: bool,
    authenticated_clients: u64,
    /// Challenge nonces already handed out. A nonce must never be issued twice:
    /// an old challenge/response pair captured on the wire would otherwise
    /// become a valid proof for a later connection (issue #9).
    used_nonces: HashSet<u32>,
    failures: VecDeque<Instant>,
    cooldown_until: Option<Instant>,
}

impl Worker {
    fn new(setup: WorkerSetup) -> Self {
        let processor = TouchProcessor::with_double_click_ms(u64::from(setup.double_click_ms));
        Self {
            injector: setup.injector,
            processor,
            log: setup.log,
            on_notice: setup.on_notice,
            auth: setup.auth,
            secret: setup.secret,
            auth_window: setup.auth_window,
            auth_cooldown: setup.auth_cooldown,
            auth_fail_threshold: setup.auth_fail_threshold,
            stuck_after: setup.stuck_after,
            logs_cursor: 0,
            notices_cursor: 0,
            active: None,
            rejected_auth: 0,
            legacy_clients: 0,
            legacy_logged: false,
            authenticated_clients: 0,
            used_nonces: HashSet::new(),
            failures: VecDeque::new(),
            cooldown_until: None,
        }
    }

    fn log_line(&self, line: &str) {
        (self.log.as_ref())(line);
    }

    fn take_outputs(&mut self) -> Outputs {
        let logs = self.processor.logs()[self.logs_cursor..].to_vec();
        self.logs_cursor = self.processor.logs().len();
        let notices = self.processor.notices()[self.notices_cursor..].to_vec();
        self.notices_cursor = self.processor.notices().len();
        Outputs { logs, notices }
    }

    fn emit(&self, outputs: Outputs) {
        for line in outputs.logs {
            self.log_line(&line);
        }
        for (code, message) in outputs.notices {
            let notice = PhoneNotice {
                code,
                kind: NoticeKind::from_code(code),
                message,
            };
            let hook = &self.on_notice;
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (hook.as_ref())(notice);
            }));
        }
    }

    /// Count one authentication failure and engage the cooldown when the
    /// sliding window reaches the configured threshold.
    fn record_auth_failure(&mut self, addr: &str) {
        self.rejected_auth += 1;
        self.log_line(&format!("{AUTH_FAILED_PREFIX}{addr}"));
        let now = Instant::now();
        while let Some(front) = self.failures.front() {
            if now.duration_since(*front) >= self.auth_window {
                self.failures.pop_front();
            } else {
                break;
            }
        }
        self.failures.push_back(now);
        let threshold = self.auth_fail_threshold.max(1);
        if self.failures.len() as u32 >= threshold {
            self.failures.clear();
            let already_cooling = self.cooldown_until.is_some_and(|until| now < until);
            if !already_cooling {
                self.cooldown_until = Some(now + self.auth_cooldown);
                self.log_line(AUTH_PAUSE_LOG);
            }
        }
    }

    /// Drop the active connection, releasing any held press with `手机断开`
    /// and queueing the disconnect log.
    fn close_active(&mut self) {
        if let Some(conn) = self.active.take() {
            let Worker {
                processor,
                injector,
                ..
            } = self;
            processor.disconnect(&mut SinkAdapter {
                injector: injector.as_mut(),
            });
            let _ = conn.shutdown.shutdown(Shutdown::Both);
        }
    }

    fn handle_accept(&mut self, conn_id: u64, addr: String, shutdown: TcpStream) -> AcceptReply {
        self.processor.on_client_connected();
        let now = Instant::now();
        if self.auth != AuthMode::Off {
            if let Some(until) = self.cooldown_until {
                if now < until {
                    // Cooldown: close immediately without a challenge; counted as a failed connection.
                    self.rejected_auth += 1;
                    return AcceptReply {
                        proceed: false,
                        challenge: None,
                    };
                }
                self.cooldown_until = None;
            }
        }
        // Takeover: the new connection becomes active; release and close the old one.
        if let Some(old) = self.active.take() {
            let Worker {
                processor,
                injector,
                ..
            } = self;
            let _ = processor.release(
                TAKEOVER_REASON,
                &mut SinkAdapter {
                    injector: injector.as_mut(),
                },
            );
            let _ = old.shutdown.shutdown(Shutdown::Both);
            self.log_line(TOUCH_DISCONNECTED_LOG);
        }
        let mut challenge_record = None;
        let mut challenge_nonce = None;
        let expected = if self.auth != AuthMode::Off {
            let mut nonce = 0u32;
            for _ in 0..16 {
                let bytes = win32::random_bytes(4);
                if bytes.len() < 4 {
                    continue;
                }
                nonce = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if !self.used_nonces.contains(&nonce) {
                    break;
                }
            }
            while self.used_nonces.contains(&nonce) {
                nonce = nonce.wrapping_add(1);
            }
            self.used_nonces.insert(nonce);
            challenge_record = Some(auth::challenge_record(nonce));
            challenge_nonce = Some(nonce);
            Some(auth::proof(&self.secret, nonce))
        } else {
            None
        };
        self.active = Some(ActiveConn {
            id: conn_id,
            addr: addr.clone(),
            shutdown,
            auth: ConnAuth::new(self.auth, expected, challenge_nonce),
            pending: Vec::new(),
            touch_cipher: None,
        });
        self.log_line(&format!("{CONNECTED_PREFIX}{addr}"));
        let outputs = self.take_outputs();
        self.emit(outputs);
        AcceptReply {
            proceed: true,
            challenge: challenge_record,
        }
    }

    fn handle_chunk(&mut self, conn_id: u64, data: &[u8]) {
        if self.active.as_ref().map(|conn| conn.id) != Some(conn_id) {
            return;
        }
        let mut normal: Vec<TouchRecord> = Vec::new();
        let mut auth_failed = false;
        let mut authenticated = false;
        let mut legacy_now = false;
        let addr = self
            .active
            .as_ref()
            .map(|conn| conn.addr.clone())
            .unwrap_or_default();
        let legacy_mode = self.auth;
        let secret = self.secret.clone();
        {
            let Worker {
                active,
                legacy_logged,
                legacy_clients,
                ..
            } = self;
            let Some(conn) = active.as_mut() else {
                return;
            };
            conn.pending.extend_from_slice(data);
            while conn.pending.len() >= 9 {
                let mut raw: [u8; 9] = match conn.pending[..9].try_into() {
                    Ok(raw) => raw,
                    Err(_) => break,
                };
                conn.pending.drain(..9);
                if let Some(cipher) = conn.touch_cipher.as_mut() {
                    cipher.apply(&mut raw);
                    if let Ok(record) = TouchRecord::decode(&raw) {
                        normal.push(record);
                    }
                    continue;
                }
                let record = match TouchRecord::decode(&raw) {
                    Ok(record) => record,
                    Err(_) => continue,
                };
                if record.action == auth::AUTH_ACTION {
                    match handle_auth_record(conn, &raw) {
                        AuthStep::Ignored => continue,
                        AuthStep::Authenticated => {
                            authenticated = true;
                            if let Some(nonce) = conn.auth.nonce {
                                conn.touch_cipher = Some(auth::touch_cipher(&secret, nonce));
                            }
                            continue;
                        }
                        AuthStep::Failed => {
                            auth_failed = true;
                            break;
                        }
                    }
                }
                if legacy_mode != AuthMode::Off && !conn.auth.is_allowed() {
                    match legacy_mode {
                        AuthMode::Strict => {
                            auth_failed = true;
                            break;
                        }
                        AuthMode::Compat => {
                            conn.auth.phase = AuthPhase::Legacy;
                            if !*legacy_logged {
                                *legacy_logged = true;
                                *legacy_clients += 1;
                                legacy_now = true;
                            }
                        }
                        AuthMode::Off => {}
                    }
                }
                normal.push(record);
            }
        }
        if authenticated {
            self.authenticated_clients += 1;
        }
        if legacy_now {
            self.log_line(&format!("{LEGACY_PREFIX}{addr}{LEGACY_SUFFIX}"));
        }
        if auth_failed {
            self.record_auth_failure(&addr);
        }
        if !normal.is_empty() {
            let now_ms = dx_core::clock::monotonic_ms();
            let Worker {
                processor,
                injector,
                ..
            } = self;
            processor.apply_batch(
                &normal,
                now_ms,
                &mut SinkAdapter {
                    injector: injector.as_mut(),
                },
            );
        }
        if auth_failed {
            self.close_active();
        }
        let outputs = self.take_outputs();
        self.emit(outputs);
    }

    fn watchdog_check(&mut self) {
        if self.injector.held_for() > self.stuck_after {
            let Worker {
                processor,
                injector,
                ..
            } = self;
            let _ = processor.release(
                WATCHDOG_REASON,
                &mut SinkAdapter {
                    injector: injector.as_mut(),
                },
            );
        }
        let outputs = self.take_outputs();
        self.emit(outputs);
    }

    fn stop_teardown(&mut self) {
        let had_active = self.active.is_some();
        if let Some(conn) = self.active.take() {
            let Worker {
                processor,
                injector,
                ..
            } = self;
            let _ = processor.release(
                STOP_REASON,
                &mut SinkAdapter {
                    injector: injector.as_mut(),
                },
            );
            let _ = conn.shutdown.shutdown(Shutdown::Both);
        }
        let mut outputs = self.take_outputs();
        if had_active {
            outputs.logs.insert(0, TOUCH_DISCONNECTED_LOG.to_string());
        }
        self.emit(outputs);
    }

    fn stats(&self) -> TouchServerStats {
        let processor = self.processor.stats();
        TouchServerStats {
            events: processor.events,
            clients: processor.clients,
            notices: processor.notices,
            received: processor.received,
            merged: processor.merged,
            double_clicks: processor.double,
            rejected_auth: self.rejected_auth,
            legacy_clients: self.legacy_clients,
            authenticated_clients: self.authenticated_clients,
            active_client: self.active.as_ref().map(|conn| conn.addr.clone()),
            auth_mode: self.auth.as_str(),
        }
    }

    fn run(mut self, rx: Receiver<Command>) {
        while let Ok(command) = rx.recv() {
            match command {
                Command::Exit => break,
                Command::SetRect(rect) => self.injector.set_rect(rect),
                Command::SetDevice(device) => self.injector.set_device(device),
                Command::Release { why, reply } => {
                    let released = {
                        let Worker {
                            processor,
                            injector,
                            ..
                        } = &mut self;
                        processor.release(
                            &why,
                            &mut SinkAdapter {
                                injector: injector.as_mut(),
                            },
                        )
                    };
                    let outputs = self.take_outputs();
                    self.emit(outputs);
                    let _ = reply.send(released);
                }
                Command::Stats { reply } => {
                    let _ = reply.send(self.stats());
                }
                Command::ActiveClient { reply } => {
                    let _ = reply.send(self.active.as_ref().map(|conn| conn.addr.clone()));
                }
                Command::Accept {
                    conn_id,
                    addr,
                    shutdown,
                    reply,
                } => {
                    let reply_value = self.handle_accept(conn_id, addr, shutdown);
                    let _ = reply.send(reply_value);
                }
                Command::Chunk { conn_id, data } => self.handle_chunk(conn_id, &data),
                Command::Disconnect { conn_id } => {
                    if self.active.as_ref().map(|conn| conn.id) == Some(conn_id) {
                        self.close_active();
                    }
                    let outputs = self.take_outputs();
                    self.emit(outputs);
                }
                Command::ChallengeFailed { conn_id } => {
                    if self.active.as_ref().map(|conn| conn.id) == Some(conn_id) {
                        self.close_active();
                    }
                    let outputs = self.take_outputs();
                    self.emit(outputs);
                }
                Command::WatchdogTick => self.watchdog_check(),
                Command::Stop { reply } => {
                    self.stop_teardown();
                    let snapshot = self.stats();
                    let _ = reply.send(snapshot);
                }
            }
        }
    }
}

/// Consume one AUTH record. The proof is compared with a constant-time
/// comparison only after all four ordered chunks have been accumulated.
fn handle_auth_record(conn: &mut ActiveConn, record: &[u8; 9]) -> AuthStep {
    let step = match &mut conn.auth.phase {
        AuthPhase::NotRequired | AuthPhase::Authenticated | AuthPhase::Legacy => AuthStep::Ignored,
        AuthPhase::Pending {
            expected,
            received,
            buffer,
        } => match auth::parse_response(record) {
            Some((index, _x, z)) if index == *received => {
                let offset = index * 4;
                buffer[offset..offset + 4].copy_from_slice(&z.to_le_bytes());
                *received += 1;
                if *received == auth::AUTH_RESPONSE_RECORDS {
                    if auth::constant_time_eq(buffer, expected) {
                        AuthStep::Authenticated
                    } else {
                        AuthStep::Failed
                    }
                } else {
                    AuthStep::Ignored
                }
            }
            _ => AuthStep::Failed,
        },
    };
    if matches!(step, AuthStep::Authenticated) {
        conn.auth.phase = AuthPhase::Authenticated;
    }
    step
}

struct Shared {
    tx: Mutex<Sender<Command>>,
    stop: AtomicBool,
    next_conn_id: AtomicU64,
    readers: Mutex<Vec<JoinHandle<()>>>,
}

impl Shared {
    fn send(&self, command: Command) -> bool {
        let tx = lock_or_recover(&self.tx);
        tx.send(command).is_ok()
    }
}

fn reader_loop(shared: &Arc<Shared>, mut stream: TcpStream, conn_id: u64) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs_f64(RECV_TIMEOUT_S)));
    let mut chunk = [0u8; RECV_SIZE];
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let data = chunk[..n].to_vec();
                if !shared.send(Command::Chunk { conn_id, data }) {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    drop(stream);
    // During stop the worker's Stop command owns teardown; never report a
    // disconnect that could race ahead of it and steal the stop release.
    if !shared.stop.load(Ordering::Acquire) {
        shared.send(Command::Disconnect { conn_id });
    }
}

fn spawn_reader(shared: &Arc<Shared>, stream: TcpStream, conn_id: u64) {
    let shared_clone = Arc::clone(shared);
    let spawned = thread::Builder::new()
        .name(format!("touch-reader-{conn_id}"))
        .spawn(move || reader_loop(&shared_clone, stream, conn_id));
    match spawned {
        Ok(handle) => {
            lock_or_recover(&shared.readers).push(handle);
        }
        Err(_) => {
            // The stream was dropped with the closure; let the worker tear down.
            shared.send(Command::ChallengeFailed { conn_id });
        }
    }
}

fn handle_accept(shared: &Arc<Shared>, mut stream: TcpStream, addr: String) {
    let conn_id = shared.next_conn_id.fetch_add(1, Ordering::SeqCst);
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let shutdown = match stream.try_clone() {
        Ok(shutdown) => shutdown,
        Err(_) => {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    };
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    let accepted = shared.send(Command::Accept {
        conn_id,
        addr,
        shutdown,
        reply: reply_tx,
    });
    if !accepted {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let reply = match reply_rx.recv_timeout(REPLY_TIMEOUT) {
        Ok(reply) => reply,
        Err(_) => {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    };
    if !reply.proceed {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    if let Some(challenge) = reply.challenge {
        if stream.write_all(&challenge).is_err() {
            let _ = stream.shutdown(Shutdown::Both);
            shared.send(Command::ChallengeFailed { conn_id });
            return;
        }
    }
    spawn_reader(shared, stream, conn_id);
}

fn accept_loop(shared: &Arc<Shared>, listener: TcpListener) {
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                if shared.stop.load(Ordering::Acquire) {
                    let _ = stream.shutdown(Shutdown::Both);
                    break;
                }
                handle_accept(shared, stream, peer.to_string());
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL);
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => {
                if shared.stop.load(Ordering::Acquire) {
                    break;
                }
                thread::sleep(ACCEPT_POLL);
            }
        }
    }
}

fn watchdog_loop(shared: &Arc<Shared>, interval: Duration) {
    let interval = interval.max(Duration::from_millis(1));
    let mut next_tick = Instant::now() + interval;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let now = Instant::now();
        if now >= next_tick {
            if !shared.send(Command::WatchdogTick) {
                break;
            }
            next_tick = Instant::now() + interval;
        }
        let now = Instant::now();
        let sleep_for = if next_tick > now {
            (next_tick - now).min(WATCHDOG_WAKE_SLICE)
        } else {
            Duration::from_millis(1)
        };
        thread::sleep(sleep_for);
    }
}

fn join_bounded(handle: JoinHandle<()>, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let _ = handle.join();
}

/// Touch listener (loopback `127.0.0.1` by default, port 27184; see
/// [`TouchConfig::bind`] for wireless LAN sessions).
///
/// `TouchServer` is both `Send` and `Sync`; the `&self` methods (`set_rect`,
/// `set_device`, `release`, `stats`, `active_client`) are safe to call from
/// any thread.
pub struct TouchServer {
    shared: Arc<Shared>,
    setup: Mutex<Option<WorkerSetup>>,
    rx: Mutex<Option<Receiver<Command>>>,
    worker: Option<JoinHandle<()>>,
    accept_handle: Option<JoinHandle<()>>,
    watchdog_handle: Option<JoinHandle<()>>,
    port: Arc<AtomicU16>,
    bind_port: u16,
    bind: String,
    auth_mode: &'static str,
    last_stats: Mutex<Option<TouchServerStats>>,
    running: bool,
}

impl TouchServer {
    /// Build a server from `config` (does not bind or spawn threads yet).
    ///
    /// `InjectMode::Record` creates/truncates its record file here.
    pub fn new(config: TouchConfig) -> Result<Self> {
        let secret = match config.auth_secret {
            Some(secret) => secret,
            None => win32::random_bytes(32),
        };
        let double_click_ms = config
            .double_click_ms
            .unwrap_or_else(win32::get_double_click_time);
        let injector = build_injector(
            &config.inject,
            config.rect,
            config.device,
            Arc::clone(&config.log),
            double_click_ms,
            config.desktop_override,
            config.sync_ttl,
            config.stuck_after,
        )?;
        let setup = WorkerSetup {
            injector,
            log: config.log,
            on_notice: config.on_notice,
            auth: config.auth,
            secret,
            double_click_ms,
            auth_window: config.auth_window,
            auth_cooldown: config.auth_cooldown,
            auth_fail_threshold: config.auth_fail_threshold,
            watchdog_interval: config.watchdog_interval,
            stuck_after: config.stuck_after,
        };
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            tx: Mutex::new(tx),
            stop: AtomicBool::new(false),
            next_conn_id: AtomicU64::new(1),
            readers: Mutex::new(Vec::new()),
        });
        Ok(Self {
            shared,
            setup: Mutex::new(Some(setup)),
            rx: Mutex::new(Some(rx)),
            worker: None,
            accept_handle: None,
            watchdog_handle: None,
            port: Arc::new(AtomicU16::new(config.port)),
            bind_port: config.port,
            bind: config.bind,
            auth_mode: config.auth.as_str(),
            last_stats: Mutex::new(None),
            running: false,
        })
    }

    /// Bind `bind:port` (default `127.0.0.1:port`), log
    /// `触摸通道监听 {bind}:{port}` and spawn the worker, accept and watchdog
    /// threads. Returns the actual bound port (resolved when `port == 0`).
    pub fn start(&mut self) -> Result<u16> {
        if self.running {
            return Ok(self.port());
        }
        let listener = TcpListener::bind((self.bind.as_str(), self.bind_port)).map_err(|err| {
            DxError::io(
                format!(
                    "cannot bind touch listener on {}:{}",
                    self.bind, self.bind_port
                ),
                err,
            )
        })?;
        let port = listener
            .local_addr()
            .map_err(|err| DxError::io("cannot read touch listener address", err))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|err| DxError::io("cannot set touch listener nonblocking", err))?;
        let setup = {
            let mut guard = lock_or_recover(&self.setup);
            guard.take()
        };
        let Some(setup) = setup else {
            return Err(DxError::other("touch server has already been stopped"));
        };
        let rx = {
            let mut guard = lock_or_recover(&self.rx);
            guard.take()
        };
        let Some(rx) = rx else {
            return Err(DxError::other("touch server has already been stopped"));
        };
        let log = Arc::clone(&setup.log);
        let watchdog_interval = setup.watchdog_interval;
        let worker = thread::Builder::new()
            .name("touch-worker".to_string())
            .spawn(move || Worker::new(setup).run(rx))
            .map_err(|err| DxError::io("cannot spawn touch worker thread", err))?;
        self.shared.stop.store(false, Ordering::SeqCst);
        self.port.store(port, Ordering::SeqCst);
        self.worker = Some(worker);
        let accept_shared = Arc::clone(&self.shared);
        let accept_handle = match thread::Builder::new()
            .name("touch-accept".to_string())
            .spawn(move || accept_loop(&accept_shared, listener))
        {
            Ok(handle) => handle,
            Err(err) => {
                self.shared.stop.store(true, Ordering::SeqCst);
                let _ = self.shared.send(Command::Exit);
                if let Some(worker) = self.worker.take() {
                    join_bounded(worker, THREAD_JOIN_TIMEOUT);
                }
                return Err(DxError::io("cannot spawn touch accept thread", err));
            }
        };
        let watchdog_shared = Arc::clone(&self.shared);
        let watchdog_handle = match thread::Builder::new()
            .name("touch-watchdog".to_string())
            .spawn(move || watchdog_loop(&watchdog_shared, watchdog_interval))
        {
            Ok(handle) => handle,
            Err(err) => {
                self.shared.stop.store(true, Ordering::SeqCst);
                join_bounded(accept_handle, THREAD_JOIN_TIMEOUT);
                let _ = self.shared.send(Command::Exit);
                if let Some(worker) = self.worker.take() {
                    join_bounded(worker, THREAD_JOIN_TIMEOUT);
                }
                return Err(DxError::io("cannot spawn touch watchdog thread", err));
            }
        };
        self.accept_handle = Some(accept_handle);
        self.watchdog_handle = Some(watchdog_handle);
        self.running = true;
        if self.bind == "127.0.0.1" {
            (log.as_ref())(&format!("{LISTENING_PREFIX}{port}"));
        } else {
            (log.as_ref())(&format!("触摸通道监听 {}:{port}", self.bind));
        }
        Ok(port)
    }

    /// Actual bound port (or the configured port before [`TouchServer::start`]).
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port.load(Ordering::SeqCst)
    }

    /// Replace the mapped rectangle (`None` = virtual desktop).
    pub fn set_rect(&self, rect: Option<ScreenRect>) {
        let _ = self.shared.send(Command::SetRect(rect));
    }

    /// Follow a display device's live rectangle (`None` disables following).
    pub fn set_device(&self, device: Option<String>) {
        let _ = self.shared.send(Command::SetDevice(device));
    }

    /// Release any held press via the processor; returns whether one was held.
    pub fn release(&self, why: &str) -> bool {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let sent = self.shared.send(Command::Release {
            why: why.to_string(),
            reply: reply_tx,
        });
        if !sent {
            return false;
        }
        reply_rx.recv_timeout(REPLY_TIMEOUT).unwrap_or(false)
    }

    /// Stop the server: close the listener and every accepted connection,
    /// release a held press with `触摸服务已停止`, join threads (bounded,
    /// 2 s each) and return promptly. Idempotent; stats stay queryable.
    pub fn stop(&mut self) {
        if !self.running
            && self.worker.is_none()
            && self.accept_handle.is_none()
            && self.watchdog_handle.is_none()
        {
            return;
        }
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.accept_handle.take() {
            join_bounded(handle, THREAD_JOIN_TIMEOUT);
        }
        if self.worker.is_some() {
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            if self.shared.send(Command::Stop { reply: reply_tx }) {
                if let Ok(snapshot) = reply_rx.recv_timeout(REPLY_TIMEOUT) {
                    *lock_or_recover(&self.last_stats) = Some(snapshot);
                }
            }
        }
        let readers: Vec<JoinHandle<()>> = {
            let mut guard = lock_or_recover(&self.shared.readers);
            std::mem::take(&mut *guard)
        };
        for handle in readers {
            join_bounded(handle, THREAD_JOIN_TIMEOUT);
        }
        if let Some(handle) = self.watchdog_handle.take() {
            join_bounded(handle, THREAD_JOIN_TIMEOUT);
        }
        let _ = self.shared.send(Command::Exit);
        if let Some(handle) = self.worker.take() {
            join_bounded(handle, THREAD_JOIN_TIMEOUT);
        }
        self.running = false;
    }

    /// Current counters and active connection snapshot.
    #[must_use]
    pub fn stats(&self) -> TouchServerStats {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if !self.shared.send(Command::Stats { reply: reply_tx }) {
            return self.frozen_stats();
        }
        reply_rx
            .recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| self.frozen_stats())
    }

    /// Counters captured when the worker stopped; used once the worker thread
    /// has exited so `stats()` keeps reporting the final snapshot.
    fn frozen_stats(&self) -> TouchServerStats {
        if let Some(snapshot) = lock_or_recover(&self.last_stats).clone() {
            return snapshot;
        }
        TouchServerStats {
            auth_mode: self.auth_mode,
            ..TouchServerStats::default()
        }
    }

    /// `addr` of the currently active connection, if any.
    #[must_use]
    pub fn active_client(&self) -> Option<String> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if !self.shared.send(Command::ActiveClient { reply: reply_tx }) {
            return None;
        }
        reply_rx.recv_timeout(REPLY_TIMEOUT).ok().flatten()
    }
}

impl Drop for TouchServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn touch_server_is_send_and_sync() {
        assert_send_sync::<TouchServer>();
        assert_send_sync::<TouchConfig>();
    }

    #[test]
    fn log_strings_match_contract() {
        assert_eq!(AUTH_PAUSE_LOG, "触摸认证失败次数过多，暂停接受连接 10 秒");
        assert_eq!(TAKEOVER_REASON, "新连接接管");
        assert_eq!(WATCHDOG_REASON, "手机长时间没有动作");
        assert_eq!(STOP_REASON, "触摸服务已停止");
        assert_eq!(CONNECTED_PREFIX, "触摸通道已连接: ");
        assert_eq!(LISTENING_PREFIX, "触摸通道监听 127.0.0.1:");
        assert_eq!(AUTH_FAILED_PREFIX, "触摸认证失败: ");
        assert_eq!(
            format!("{LEGACY_PREFIX}127.0.0.1:5{LEGACY_SUFFIX}"),
            "旧版手机客户端（未认证）已连接: 127.0.0.1:5（兼容模式放行）"
        );
    }
}
