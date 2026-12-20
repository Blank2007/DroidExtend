//! Loopback integration tests for the `dx-session` stream server.
//!
//! Every test binds an ephemeral port on 127.0.0.1 and drives the server over
//! real TCP sockets, mirroring the old Python host/server.py behaviour: handshake
//! header, `<IQ>` frames, uplink event lines, slow-client stall, connection
//! replacement, and bounded `stop`.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::clock::{Clock, FixedClock};
use dx_protocol::uplink::UplinkStats;
use dx_protocol::video::VideoHeader;
use dx_protocol::{HELLO_LATE_MS, HELLO_TIMEOUT_MS, MAX_UNIT, UPLINK_POLL_MS};
use dx_session::server::{
    ClientInfo, PutOutcome, ServerCallbacks, ServerConfig, ServerStats, StreamServer,
};
use dx_session::{AccessUnit, LogSink, HOST_PORT};

type HeaderFn = Arc<dyn Fn(&ClientInfo) -> VideoHeader + Send + Sync>;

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

fn test_config() -> ServerConfig {
    ServerConfig {
        port: 0,
        hello_timeout: Duration::from_millis(120),
        hello_late: Duration::from_millis(500),
        uplink_poll: Duration::from_millis(40),
        send_wait: Duration::from_millis(20),
        send_stall: Duration::from_millis(500),
        ..ServerConfig::default()
    }
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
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
    fn start(config: ServerConfig, header: HeaderFn) -> Self {
        Self::start_with_clock(
            config,
            header,
            Arc::new(FixedClock::with_monotonic(0, 1_000)),
        )
    }

    fn start_with_clock(config: ServerConfig, header: HeaderFn, clock: Arc<FixedClock>) -> Self {
        let logs = Arc::new(Mutex::new(Vec::new()));
        let connected = Arc::new(Mutex::new(Vec::new()));
        let keyframes = Arc::new(AtomicUsize::new(0));
        let connected_cb = Arc::clone(&connected);
        let keyframes_cb = Arc::clone(&keyframes);
        let server = StreamServer::start(
            config,
            ServerCallbacks {
                header,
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

    fn log_occurrences(&self, needle: &str) -> usize {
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

    fn wait_log_exact(&self, line: &str, timeout: Duration) -> bool {
        wait_until(
            || {
                self.logs
                    .lock()
                    .expect("logs lock")
                    .iter()
                    .any(|entry| entry == line)
            },
            timeout,
        )
    }
}

fn connect(server: &StreamServer) -> TcpStream {
    let stream = TcpStream::connect(server.local_addr()).expect("connect server");
    stream.set_nodelay(true).expect("set nodelay");
    stream
        .set_read_timeout(Some(secs(5)))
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct WireHeader {
    magic: [u8; 4],
    width: u32,
    height: u32,
    fps: u32,
    host_now_us: u64,
    note: Option<String>,
}

fn read_wire_header(stream: &mut TcpStream) -> WireHeader {
    let mut base = [0u8; 24];
    read_exact_bytes(stream, &mut base).expect("read video header");
    let magic: [u8; 4] = base[0..4].try_into().expect("magic slice");
    let width = u32::from_le_bytes(base[4..8].try_into().expect("width slice"));
    let height = u32::from_le_bytes(base[8..12].try_into().expect("height slice"));
    let fps = u32::from_le_bytes(base[12..16].try_into().expect("fps slice"));
    let host_now_us = u64::from_le_bytes(base[16..24].try_into().expect("time slice"));
    let note = if magic == *b"DXS3" {
        let mut len = [0u8; 1];
        read_exact_bytes(stream, &mut len).expect("read note length");
        let mut note = vec![0u8; usize::from(len[0])];
        read_exact_bytes(stream, &mut note).expect("read note bytes");
        Some(String::from_utf8(note).expect("note is utf8"))
    } else {
        assert_eq!(&magic, b"DXS2", "unexpected header magic");
        None
    };
    WireHeader {
        magic,
        width,
        height,
        fps,
        host_now_us,
        note,
    }
}

fn read_frame(stream: &mut TcpStream) -> (u32, u64, Vec<u8>) {
    let mut header = [0u8; 12];
    read_exact_bytes(stream, &mut header).expect("read frame header");
    let len = u32::from_le_bytes(header[0..4].try_into().expect("len slice"));
    let stamp = u64::from_le_bytes(header[4..12].try_into().expect("stamp slice"));
    let mut payload = vec![0u8; len as usize];
    read_exact_bytes(stream, &mut payload).expect("read frame payload");
    (len, stamp, payload)
}

/// Returns true once the peer closed the connection (EOF or reset), false on timeout.
fn expect_closed(stream: &mut TcpStream, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(20)));
    let mut buffer = [0u8; 8192];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return true,
            Ok(_) => {
                if Instant::now() >= deadline {
                    return false;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return false;
                }
            }
            Err(_) => return true,
        }
    }
}

#[test]
fn dxs3_handshake_sends_header_frames_and_logs() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    assert_eq!(h.server.port(), h.server.local_addr().port());
    assert_eq!(h.server.local_addr().ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert!(!h.server.connected());

    let mut c = connect(&h.server);
    let client_addr = c.local_addr().expect("client local addr");
    c.write_all(b"DXH1 60\n").expect("write hello");
    let wire = read_wire_header(&mut c);
    assert_eq!(wire.magic, *b"DXS3");
    assert_eq!(
        (wire.width, wire.height, wire.fps, wire.host_now_us),
        (1280, 720, 30, 1_000)
    );
    assert_eq!(wire.note.as_deref(), Some("h264"));

    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 60,
        secs(2)
    ));
    assert_eq!(h.server.client_addr(), Some(client_addr));
    assert!(wait_until(
        || h.connected.lock().expect("connected lock").len() == 1,
        secs(2)
    ));
    let info = h.connected.lock().expect("connected lock")[0].clone();
    assert_eq!(info.addr, client_addr);
    assert_eq!(info.hz, 60);
    assert!(h.wait_log_exact("手机面板刷新率 60Hz", secs(2)));
    assert!(h.wait_log_exact(
        &format!("手机已连接: {}:{}", client_addr.ip(), client_addr.port()),
        secs(2)
    ));
    assert!(h.wait_log_exact("已发送握手 1280x720@30  h264", secs(2)));
    assert_eq!(h.server.stats().clients, 1);

    let outcome = h.server.put(&[
        AccessUnit::new(b"abc".to_vec(), true, 111),
        AccessUnit::new(vec![9u8; 10], false, 222),
    ]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 2,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c), (3, 111, b"abc".to_vec()));
    assert_eq!(read_frame(&mut c), (10, 222, vec![9u8; 10]));
    let stats = h.server.stats();
    assert_eq!(stats.sent, 2);
    assert_eq!(stats.bytes, 13);
    assert_eq!(stats.dropped, 0);
    assert_eq!(stats.clients, 1);
    assert!(stats.send_ms >= 0.0);

    assert_eq!(h.server.client_stats(), None);
    assert_eq!(h.server.client_stats_at_ms(), None);
    h.clock.advance_ms(500);
    c.write_all(b"DXU1 30 25 1500 12\n").expect("write stats");
    assert!(wait_until(
        || h.server.client_stats()
            == Some(UplinkStats {
                recv_fps: 30,
                shown_fps: 25,
                kbps: 1500,
                latency_ms: 12
            }),
        secs(2)
    ));
    assert_eq!(h.server.client_stats_at_ms(), Some(h.clock.monotonic_ms()));
    assert_eq!(h.server.keyframe_requests(), 0);
}

#[test]
fn dxs2_header_and_no_hello_legacy_client() {
    let h = Harness::start(
        test_config(),
        header_fn(VideoHeader::dxs2(1920, 1080, 60, 777)),
    );
    let mut c = connect(&h.server);
    let started = Instant::now();
    let wire = read_wire_header(&mut c);
    assert!(
        started.elapsed() >= Duration::from_millis(100),
        "no-hello connection should wait hello_timeout first, took {:?}",
        started.elapsed()
    );
    assert_eq!(wire.magic, *b"DXS2");
    assert_eq!(
        (wire.width, wire.height, wire.fps, wire.host_now_us),
        (1920, 1080, 60, 777)
    );
    assert_eq!(wire.note, None);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    assert_eq!(h.server.client_hz(), 0);
    assert!(h.wait_log_exact("已发送握手 1920x1080@60", secs(1)));
    assert_eq!(h.log_occurrences("已发送握手"), 1);
    assert!(h.wait_log("手机已连接: ", secs(1)));
    assert_eq!(h.log_occurrences("手机面板刷新率"), 0);
    assert_eq!(h.connected.lock().expect("connected lock")[0].hz, 0);

    c.set_read_timeout(Some(Duration::from_millis(150)))
        .expect("short timeout");
    let mut extra = [0u8; 1];
    let error = c
        .read(&mut extra)
        .expect_err("DXS2 header has no note byte");
    assert!(
        matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
        "unexpected read result: {error:?}"
    );
    c.set_read_timeout(Some(secs(5))).expect("restore timeout");

    let outcome = h.server.put(&[AccessUnit::new(vec![1u8; 4], false, 9)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c), (4, 9, vec![1u8; 4]));
}

#[test]
fn late_hello_updates_hz_and_logs_once() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    let mut c = connect(&h.server);
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    assert_eq!(h.server.client_hz(), 0);
    thread::sleep(Duration::from_millis(550));
    c.write_all(b"DXH1 90\nDXH1 120\n")
        .expect("write late hello");
    assert!(wait_until(|| h.server.client_hz() == 90, secs(1)));
    assert!(h.wait_log_exact("手机面板刷新率 90Hz（握手之后才到）", secs(1)));
    thread::sleep(Duration::from_millis(120));
    assert_eq!(h.server.client_hz(), 90);
    assert_eq!(h.log_occurrences("手机面板刷新率"), 1);
    assert_eq!(h.log_occurrences("握手之后才到"), 1);
}

#[test]
fn non_finite_hello_is_ignored_and_late_hello_still_works() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 1e309\n")
        .expect("write overflowing hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    assert_eq!(h.server.client_hz(), 0);
    assert_eq!(h.log_occurrences("手机面板刷新率"), 0);
    c.write_all(b"DXH1 inf\n").expect("write inf");
    thread::sleep(Duration::from_millis(80));
    assert_eq!(h.server.client_hz(), 0);
    c.write_all(b"DXH1 NaN\nDXH1 0\nDXH1 1001\n")
        .expect("write invalid hellos");
    thread::sleep(Duration::from_millis(100));
    assert_eq!(h.server.client_hz(), 0);
    c.write_all(b"DXH1 75.9\n").expect("write valid late hello");
    assert!(wait_until(|| h.server.client_hz() == 75, secs(1)));
    assert!(h.wait_log_exact("手机面板刷新率 75Hz（握手之后才到）", secs(1)));
    // the uplink loop survived the non-finite lines
    let outcome = h.server.put(&[AccessUnit::new(vec![1u8; 2], false, 1)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c), (2, 1, vec![1u8; 2]));
}

#[test]
fn uplink_events_update_state_and_logs() {
    let clock = Arc::new(FixedClock::with_monotonic(0, 1_000));
    let h = Harness::start_with_clock(
        test_config(),
        header_fn(default_header()),
        Arc::clone(&clock),
    );
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));

    c.write_all(b"DXU1 30 25 1500 12\n").expect("write stats");
    assert!(wait_until(
        || h.server.client_stats()
            == Some(UplinkStats {
                recv_fps: 30,
                shown_fps: 25,
                kbps: 1500,
                latency_ms: 12
            }),
        secs(1)
    ));
    assert_eq!(h.server.client_stats_at_ms(), Some(1_000));
    clock.advance_ms(500);
    c.write_all(b"DXU1 29 24 1400 18 extra\n")
        .expect("write stats with extra token");
    assert!(wait_until(
        || h.server.client_stats()
            == Some(UplinkStats {
                recv_fps: 29,
                shown_fps: 24,
                kbps: 1400,
                latency_ms: 18
            }),
        secs(1)
    ));
    assert_eq!(h.server.client_stats_at_ms(), Some(1_500));
    clock.advance_ms(250);
    for bad in ["DXU1 -1 0 0 0\n", "DXU1 abc\n", "DXU1 1 2 3\n", "DXU1\n"] {
        c.write_all(bad.as_bytes()).expect("write invalid stats");
    }
    thread::sleep(Duration::from_millis(80));
    assert_eq!(
        h.server.client_stats(),
        Some(UplinkStats {
            recv_fps: 29,
            shown_fps: 24,
            kbps: 1400,
            latency_ms: 18
        })
    );
    assert_eq!(h.server.client_stats_at_ms(), Some(1_500));

    c.write_all(b"DXL1 hello phone\n").expect("write log line");
    assert!(h.wait_log_exact("手机: hello phone", secs(1)));

    c.write_all(b"DXP1 1\n").expect("write portrait");
    assert!(wait_until(
        || h.server.client_portrait() == Some(true),
        secs(1)
    ));
    assert!(h.wait_log_exact("手机方向: 竖屏", secs(1)));
    c.write_all(b"DXP1 1\nDXP1 1.5\n")
        .expect("write duplicate portrait");
    thread::sleep(Duration::from_millis(80));
    assert_eq!(h.log_occurrences("手机方向: 竖屏"), 1);
    c.write_all(b"DXP1 0\n").expect("write landscape");
    assert!(wait_until(
        || h.server.client_portrait() == Some(false),
        secs(1)
    ));
    assert!(h.wait_log_exact("手机方向: 横屏", secs(1)));

    c.write_all(b"DXK1\nDXK1 extra\n")
        .expect("write keyframe requests");
    assert!(wait_until(|| h.server.keyframe_requests() == 2, secs(1)));
    assert_eq!(h.keyframes.load(Ordering::SeqCst), 2);

    c.write_all(b"HELLO there\n\nDXH1 120\n")
        .expect("write unknown lines");
    thread::sleep(Duration::from_millis(80));
    assert_eq!(h.server.client_hz(), 60);
    assert_eq!(h.server.keyframe_requests(), 2);
    assert!(h.server.connected());
}

#[test]
fn keyframe_callback_panic_is_swallowed() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let jumps = Arc::new(AtomicUsize::new(0));
    let jumps_cb = Arc::clone(&jumps);
    let on_keyframe: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if jumps_cb.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("keyframe callback failure");
        }
    });
    let server = StreamServer::start(
        test_config(),
        ServerCallbacks {
            header: header_fn(default_header()),
            on_connected: Arc::new(|_info| {}),
            on_keyframe_request: on_keyframe,
            log: log_sink(&logs),
        },
        Arc::new(FixedClock::with_monotonic(0, 0)),
    )
    .expect("start server");
    let mut c = connect(&server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| server.connected(), secs(1)));
    c.write_all(b"DXK1\nDXK1\n")
        .expect("write keyframe requests");
    assert!(wait_until(|| server.keyframe_requests() == 2, secs(1)));
    thread::sleep(Duration::from_millis(80));
    assert_eq!(
        jumps.load(Ordering::SeqCst),
        2,
        "both callbacks should be invoked"
    );
    assert!(server.connected());
    let outcome = server.put(&[AccessUnit::new(vec![3u8; 2], false, 4)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c), (2, 4, vec![3u8; 2]));
}

#[test]
fn hello_leftover_is_processed_lazily_on_next_chunk() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 90\nDXP1 1\n")
        .expect("write hello plus portrait in one segment");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    assert_eq!(h.server.client_hz(), 90);
    assert!(h.wait_log_exact("手机面板刷新率 90Hz", secs(1)));
    thread::sleep(Duration::from_millis(200));
    assert_eq!(
        h.server.client_portrait(),
        None,
        "leftover line waits for the first uplink chunk"
    );
    assert_eq!(h.log_occurrences("手机方向"), 0);
    c.write_all(b"DXU1 11 12 13 14\n")
        .expect("write first uplink chunk");
    assert!(wait_until(
        || h.server.client_portrait() == Some(true),
        secs(1)
    ));
    assert!(h.wait_log_exact("手机方向: 竖屏", secs(1)));
    assert!(wait_until(
        || h.server.client_stats()
            == Some(UplinkStats {
                recv_fps: 11,
                shown_fps: 12,
                kbps: 13,
                latency_ms: 14
            }),
        secs(1)
    ));
    let logs = h.logs();
    let hello_pos = logs
        .iter()
        .position(|line| line == "手机面板刷新率 90Hz")
        .expect("hello log");
    let portrait_pos = logs
        .iter()
        .position(|line| line == "手机方向: 竖屏")
        .expect("portrait log");
    assert!(portrait_pos > hello_pos);
}

#[test]
fn big_frame_boundaries_are_enforced() {
    let config = ServerConfig {
        send_wait: Duration::from_millis(50),
        send_stall: Duration::from_secs(5),
        ..test_config()
    };
    let h = Harness::start(config, header_fn(default_header()));
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));

    let invalid = h.server.put(&[
        AccessUnit::new(Vec::new(), false, 1),
        AccessUnit::new(vec![0xEEu8; MAX_UNIT + 1], false, 2),
    ]);
    assert_eq!(
        invalid,
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    assert_eq!(h.server.stats().dropped, 2);
    assert_eq!(h.server.stats().sent, 0);
    assert_eq!(h.server.stats().bytes, 0);
    c.set_read_timeout(Some(Duration::from_millis(150)))
        .expect("short timeout");
    let mut probe = [0u8; 1];
    let error = c
        .read(&mut probe)
        .expect_err("invalid frames must not write bytes");
    assert!(
        matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
        "unexpected read result: {error:?}"
    );
    c.set_read_timeout(Some(secs(10))).expect("restore timeout");

    let big: Vec<u8> = (0..MAX_UNIT).map(|index| (index % 251) as u8).collect();
    let units = vec![
        AccessUnit::new(vec![0xABu8], true, 10),
        AccessUnit::new(Vec::new(), false, 11),
        AccessUnit::new(big.clone(), true, 12),
        AccessUnit::new(vec![0xCDu8; MAX_UNIT + 1], false, 13),
        AccessUnit::new(b"tail".to_vec(), false, 14),
    ];
    let reader = thread::spawn(move || {
        let mut stream = c;
        (
            read_frame(&mut stream),
            read_frame(&mut stream),
            read_frame(&mut stream),
        )
    });
    let outcome = h.server.put(&units);
    let (first, second, third) = reader.join().expect("reader thread");
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 3,
            dropped_connection: false
        }
    );
    assert_eq!(first, (1, 10, vec![0xABu8]));
    assert_eq!(second.0 as usize, MAX_UNIT);
    assert_eq!(second.1, 12);
    assert_eq!(second.2, big);
    assert_eq!(third, (4, 14, b"tail".to_vec()));
    let stats = h.server.stats();
    assert_eq!(stats.sent, 3);
    assert_eq!(stats.dropped, 4);
    assert_eq!(stats.bytes, (1 + MAX_UNIT + 4) as u64);
}

#[test]
fn slow_client_stalls_and_uplink_keeps_working() {
    let config = ServerConfig {
        port: 0,
        hello_timeout: Duration::from_millis(120),
        hello_late: Duration::from_millis(300),
        uplink_poll: Duration::from_millis(40),
        send_wait: Duration::from_millis(40),
        send_stall: Duration::from_millis(600),
        ..ServerConfig::default()
    };
    let h = Harness::start(config, header_fn(default_header()));
    let server = Arc::clone(&h.server);
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));

    // Stop reading on purpose; 32 x 2 MiB guarantees the kernel buffers fill.
    let unit = vec![0x5Au8; 2 * 1024 * 1024];
    let units: Vec<AccessUnit> = (0..32)
        .map(|index| AccessUnit::new(unit.clone(), false, index))
        .collect();
    let (tx, rx) = mpsc::channel();
    let put_thread = thread::spawn(move || {
        let outcome = server.put(&units);
        let _ = tx.send(outcome);
    });
    thread::sleep(Duration::from_millis(120));
    assert!(
        rx.try_recv().is_err(),
        "put must still be blocked on the non-reading client"
    );
    c.write_all(b"DXU1 10 9 800 15\n")
        .expect("write stats while writer is blocked");
    assert!(
        wait_until(
            || h.server.client_stats()
                == Some(UplinkStats {
                    recv_fps: 10,
                    shown_fps: 9,
                    kbps: 800,
                    latency_ms: 15
                }),
            secs(1)
        ),
        "uplink stats must be recorded while put is blocked (audit H4)"
    );
    assert_eq!(h.server.client_stats_at_ms(), Some(h.clock.monotonic_ms()));
    assert!(
        rx.try_recv().is_err(),
        "stats must arrive before the writer gives up"
    );
    let outcome = rx
        .recv_timeout(secs(5))
        .expect("put should end with a stall");
    put_thread.join().expect("put thread");
    assert!(outcome.dropped_connection);
    assert!(
        outcome.sent < units_len(),
        "not all units may be sent to a stalled client"
    );

    assert!(h.wait_log_exact("手机停止接收数据（0.6 秒写不进去），断开等它重连", secs(1)));
    assert!(wait_until(|| !h.server.connected(), secs(1)));
    let stats = h.server.stats();
    assert_eq!(stats.sent, outcome.sent as u64);
    assert_eq!(stats.sent + stats.dropped, 32);
    assert!(stats.dropped >= 1);
    assert!(expect_closed(&mut c, Duration::from_secs(2)));

    // The server keeps serving: a fresh phone completes the handshake and streams.
    let mut c2 = connect(&h.server);
    c2.write_all(b"DXH1 90\n").expect("write hello");
    let wire = read_wire_header(&mut c2);
    assert_eq!(wire.magic, *b"DXS3");
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 90,
        secs(1)
    ));
    let outcome = h.server.put(&[AccessUnit::new(vec![7u8; 8], false, 55)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c2), (8, 55, vec![7u8; 8]));
}

fn units_len() -> usize {
    32
}

#[test]
fn slow_frame_is_counted() {
    let config = ServerConfig {
        send_wait: Duration::from_millis(20),
        send_stall: Duration::from_secs(5),
        ..test_config()
    };
    let h = Harness::start(config, header_fn(default_header()));
    let server = Arc::clone(&h.server);
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));

    // Loopback buffers absorb several MiB after the client has read once, so a
    // single 8 MiB frame can complete instantly. Push 8 max-size frames while the
    // client is not reading, then let it drain: at least one frame write must
    // block past the 25 ms slow threshold.
    const FRAMES: usize = 8;
    let payload = vec![0x42u8; MAX_UNIT];
    let units: Vec<AccessUnit> = (0..FRAMES)
        .map(|index| AccessUnit::new(payload.clone(), true, 70 + index as u64))
        .collect();
    let put_thread = thread::spawn(move || server.put(&units));
    thread::sleep(Duration::from_millis(200));
    for index in 0..FRAMES {
        let (len, stamp, payload) = read_frame(&mut c);
        assert_eq!(len as usize, MAX_UNIT);
        assert_eq!(stamp, 70 + index as u64);
        assert!(
            payload.iter().all(|&byte| byte == 0x42),
            "frame {index} payload corrupted"
        );
    }
    let outcome = put_thread.join().expect("put thread");
    assert_eq!(
        outcome,
        PutOutcome {
            sent: FRAMES,
            dropped_connection: false,
        }
    );
    let stats = h.server.stats();
    assert_eq!(stats.sent, FRAMES as u64);
    assert_eq!(stats.bytes, (FRAMES * MAX_UNIT) as u64);
    assert!(
        stats.slow >= 1,
        "blocked frame should count as slow: {stats:?}"
    );
    assert!(stats.send_ms >= 25.0, "send_ms={}", stats.send_ms);
}

#[test]
fn new_connection_replaces_old_and_resets_client_state() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    let mut c1 = connect(&h.server);
    c1.write_all(b"DXH1 60\n").expect("write hello");
    let w1 = read_wire_header(&mut c1);
    assert_eq!(w1.magic, *b"DXS3");
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 60,
        secs(1)
    ));
    c1.write_all(b"DXU1 10 10 100 5\nDXP1 1\n")
        .expect("write state");
    assert!(wait_until(
        || h.server.client_stats().is_some() && h.server.client_portrait() == Some(true),
        secs(1)
    ));
    assert!(h.server.client_stats_at_ms().is_some());

    let mut c2 = connect(&h.server);
    c2.write_all(b"DXH1 120\n").expect("write hello");
    let w2 = read_wire_header(&mut c2);
    assert_eq!(w2.magic, *b"DXS3");
    let c2_addr = c2.local_addr().expect("client local addr");
    assert!(wait_until(
        || h.server.connected() && h.server.client_addr() == Some(c2_addr),
        secs(1)
    ));
    assert_eq!(h.server.client_hz(), 120);
    assert_eq!(h.server.client_portrait(), None);
    assert_eq!(h.server.client_stats(), None);
    assert_eq!(h.server.client_stats_at_ms(), None);
    assert!(h.wait_log_exact("上一路连接已断开，接受新连接", secs(1)));
    // The disconnect line is logged before the new connection's handshake line,
    // so wait for the handshake log instead of asserting immediately.
    assert!(wait_until(|| h.log_occurrences("已发送握手") == 2, secs(1)));
    assert_eq!(h.server.stats().clients, 2);
    assert_eq!(h.connected.lock().expect("connected lock").len(), 2);
    assert_eq!(h.connected.lock().expect("connected lock")[1].hz, 120);
    assert!(
        expect_closed(&mut c1, Duration::from_millis(500)),
        "old connection should be closed"
    );

    // Uplink bytes from the stale connection must not pollute the new one.
    let _ = c1.write_all(b"DXU1 99 99 999 99\nDXK1\n");
    thread::sleep(Duration::from_millis(150));
    assert_eq!(h.server.client_stats(), None);
    assert_eq!(h.server.keyframe_requests(), 0);

    c2.write_all(b"DXU1 20 18 900 8\n").expect("write stats");
    assert!(wait_until(
        || h.server.client_stats()
            == Some(UplinkStats {
                recv_fps: 20,
                shown_fps: 18,
                kbps: 900,
                latency_ms: 8
            }),
        secs(1)
    ));
    let outcome = h.server.put(&[AccessUnit::new(b"new".to_vec(), false, 3)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c2), (3, 3, b"new".to_vec()));
}

#[test]
fn stop_is_idempotent_and_quick() {
    // stop while the accept thread is waiting for a hello line
    let config = ServerConfig {
        hello_timeout: Duration::from_secs(3),
        ..test_config()
    };
    let h = Harness::start(config, header_fn(default_header()));
    let addr = h.server.local_addr();
    let mut waiting = connect(&h.server);
    thread::sleep(Duration::from_millis(60));
    assert!(!h.server.connected());
    let started = Instant::now();
    h.server.stop();
    let elapsed = started.elapsed();
    assert!(elapsed < secs(1), "stop took {elapsed:?}");
    h.server.stop();
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    assert!(expect_closed(&mut waiting, Duration::from_millis(500)));

    // stop with a live connection
    let h2 = Harness::start(test_config(), header_fn(default_header()));
    let mut c = connect(&h2.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h2.server.connected(), secs(1)));
    let started = Instant::now();
    h2.server.stop();
    let elapsed = started.elapsed();
    assert!(elapsed < secs(1), "stop took {elapsed:?}");
    assert!(!h2.server.connected());
    assert!(expect_closed(&mut c, Duration::from_millis(500)));
    h2.server.stop();
    drop(h2);

    // repeated start/stop keeps working and releases the port each time
    for _ in 0..3 {
        let h3 = Harness::start(test_config(), header_fn(default_header()));
        let addr = h3.server.local_addr();
        assert_ne!(h3.server.port(), 0);
        let mut c3 = connect(&h3.server);
        c3.write_all(b"DXH1 30\n").expect("write hello");
        let _wire = read_wire_header(&mut c3);
        assert!(wait_until(|| h3.server.connected(), secs(1)));
        let started = Instant::now();
        h3.server.stop();
        assert!(started.elapsed() < secs(1));
        assert!(!h3.server.connected());
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    }
}

#[test]
fn empty_put_drop_client_and_eof_cleanup() {
    let h = Harness::start(test_config(), header_fn(default_header()));
    assert_eq!(
        h.server.put(&[]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    assert_eq!(
        h.server.put(&[AccessUnit::new(vec![1u8; 4], false, 1)]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    h.server.drop_client();
    assert_eq!(h.log_occurrences("断开手机连接"), 0);
    assert_eq!(h.server.stats(), ServerStats::default());

    let mut c1 = connect(&h.server);
    c1.write_all(b"DXH1 60\n").expect("write hello");
    let _w1 = read_wire_header(&mut c1);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    assert_eq!(
        h.server.put(&[]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    h.server.drop_client();
    assert!(h.wait_log_exact("断开手机连接", secs(1)));
    assert!(!h.server.connected());
    assert_eq!(h.log_occurrences("断开手机连接"), 1);
    assert!(expect_closed(&mut c1, Duration::from_millis(500)));
    h.server.drop_client();
    thread::sleep(Duration::from_millis(60));
    assert_eq!(h.log_occurrences("断开手机连接"), 1);
    assert_eq!(
        h.server.put(&[AccessUnit::new(vec![1u8; 4], false, 1)]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );

    let mut c2 = connect(&h.server);
    c2.write_all(b"DXH1 90\n").expect("write hello");
    let _w2 = read_wire_header(&mut c2);
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 90,
        secs(1)
    ));
    c2.shutdown(Shutdown::Both).expect("shutdown client");
    drop(c2);
    assert!(
        wait_until(|| !h.server.connected(), secs(1)),
        "uplink EOF must clear the connection"
    );
    assert_eq!(
        h.server.put(&[AccessUnit::new(vec![1u8; 4], false, 1)]),
        PutOutcome {
            sent: 0,
            dropped_connection: false
        }
    );
    assert_eq!(h.log_occurrences("断开手机连接"), 1);
    assert_eq!(h.log_occurrences("上一路连接已断开"), 0);

    let mut c3 = connect(&h.server);
    c3.write_all(b"DXH1 45\n").expect("write hello");
    let w3 = read_wire_header(&mut c3);
    assert_eq!(w3.magic, *b"DXS3");
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 45,
        secs(1)
    ));
    let outcome = h.server.put(&[AccessUnit::new(b"x".to_vec(), false, 2)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c3), (1, 2, b"x".to_vec()));
    assert_eq!(h.server.stats().clients, 3);
}

#[test]
fn header_panic_and_long_note_do_not_break_the_server() {
    let calls = Arc::new(AtomicUsize::new(0));
    let long_note = "N".repeat(300);
    let calls_for_header = Arc::clone(&calls);
    let long_note_for_header = long_note.clone();
    let header: HeaderFn = Arc::new(move |_info| {
        let call = calls_for_header.fetch_add(1, Ordering::SeqCst);
        match call {
            0 => panic!("boom header"),
            1 => VideoHeader::new(640, 480, 30, 5, &long_note_for_header),
            _ => VideoHeader::new(1280, 720, 30, 1_000, "h264"),
        }
    });
    let h = Harness::start(test_config(), header);

    let mut c1 = connect(&h.server);
    c1.write_all(b"DXH1 60\n").expect("write hello");
    assert!(h.wait_log_exact("握手失败: header callback panicked", secs(1)));
    assert!(wait_until(|| !h.server.connected(), secs(1)));
    assert!(
        h.connected.lock().expect("connected lock").is_empty(),
        "on_connected must not run after a failed handshake"
    );
    assert!(expect_closed(&mut c1, Duration::from_millis(500)));

    let mut c2 = connect(&h.server);
    c2.write_all(b"DXH1 60\n").expect("write hello");
    let wire = read_wire_header(&mut c2);
    assert_eq!(wire.magic, *b"DXS3");
    assert_eq!(
        (wire.width, wire.height, wire.fps, wire.host_now_us),
        (640, 480, 30, 5)
    );
    assert_eq!(wire.note.as_deref().map(str::len), Some(255));
    assert_eq!(wire.note.as_deref(), Some(&long_note[..255]));
    let expected_log = format!("已发送握手 640x480@30  {long_note}");
    assert!(h.wait_log_exact(&expected_log, secs(1)));
    assert!(wait_until(
        || h.connected.lock().expect("connected lock").len() == 1,
        secs(1)
    ));
    assert_eq!(h.connected.lock().expect("connected lock")[0].hz, 60);

    // Immediate close before any hello must not crash the server.
    let c3 = connect(&h.server);
    let _ = c3.shutdown(Shutdown::Both);
    drop(c3);
    thread::sleep(Duration::from_millis(200));
    assert!(wait_until(|| !h.server.connected(), secs(1)));

    let mut c4 = connect(&h.server);
    c4.write_all(b"DXH1 30\n").expect("write hello");
    let wire = read_wire_header(&mut c4);
    assert_eq!(wire.magic, *b"DXS3");
    assert_eq!(wire.note.as_deref(), Some("h264"));
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 30,
        secs(1)
    ));
    let outcome = h.server.put(&[AccessUnit::new(vec![1u8; 4], false, 7)]);
    assert_eq!(
        outcome,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c4), (4, 7, vec![1u8; 4]));
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[test]
fn concurrent_puts_are_frame_atomic() {
    let config = ServerConfig {
        send_wait: Duration::from_millis(30),
        send_stall: Duration::from_secs(5),
        ..test_config()
    };
    let h = Harness::start(config, header_fn(default_header()));
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    let _wire = read_wire_header(&mut c);
    assert!(wait_until(|| h.server.connected(), secs(1)));
    let mut handles = Vec::new();
    for thread_id in 0..4u32 {
        let server = Arc::clone(&h.server);
        handles.push(thread::spawn(move || {
            for index in 0..10u32 {
                let id = thread_id * 10 + index;
                let payload = vec![id as u8; 64];
                let outcome =
                    server.put(&[AccessUnit::new(payload, index == 0, 1_000 + u64::from(id))]);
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
    let mut seen = Vec::new();
    for _ in 0..40 {
        let (len, stamp, payload) = read_frame(&mut c);
        assert_eq!(len, 64);
        let id = u8::try_from(stamp - 1_000).expect("frame id");
        assert_eq!(
            payload,
            vec![id; 64],
            "frame payload and stamp do not match (interleaved write)"
        );
        seen.push(id);
    }
    for handle in handles {
        handle.join().expect("put thread");
    }
    seen.sort_unstable();
    assert_eq!(seen, (0..40u8).collect::<Vec<_>>());
    let stats = h.server.stats();
    assert_eq!(stats.sent, 40);
    assert_eq!(stats.bytes, 40 * 64);
    assert_eq!(stats.dropped, 0);
}

#[test]
fn put_before_handshake_write_is_a_noop() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_for_header = Arc::clone(&calls);
    let header: HeaderFn = Arc::new(move |_info| {
        if calls_for_header.fetch_add(1, Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(350));
        }
        VideoHeader::new(1280, 720, 30, 1_000, "h264")
    });
    let h = Harness::start(test_config(), header);
    let mut c = connect(&h.server);
    c.write_all(b"DXH1 60\n").expect("write hello");
    assert!(wait_until(
        || h.server.connected() && h.server.client_hz() == 60,
        secs(1)
    ));
    assert!(h.wait_log("手机已连接: ", secs(1)));
    let early = h
        .server
        .put(&[AccessUnit::new(b"early".to_vec(), false, 1)]);
    assert_eq!(
        early,
        PutOutcome {
            sent: 0,
            dropped_connection: false
        },
        "put must not write before the handshake header"
    );
    assert_eq!(h.server.stats().sent, 0);
    let wire = read_wire_header(&mut c);
    assert_eq!(wire.magic, *b"DXS3");
    assert_eq!(wire.note.as_deref(), Some("h264"));
    assert!(h.wait_log_exact("已发送握手 1280x720@30  h264", secs(1)));
    let late = h.server.put(&[AccessUnit::new(b"late".to_vec(), true, 2)]);
    assert_eq!(
        late,
        PutOutcome {
            sent: 1,
            dropped_connection: false
        }
    );
    assert_eq!(read_frame(&mut c), (4, 2, b"late".to_vec()));
    let stats = h.server.stats();
    assert_eq!(stats.sent, 1);
    assert_eq!(stats.dropped, 0);
}

#[test]
fn default_config_and_addresses_match_contract() {
    let config = ServerConfig::default();
    assert_eq!(config.port, HOST_PORT);
    assert_eq!(config.port, 27183);
    assert_eq!(config.bind, IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(config.sndbuf, 256 * 1024);
    assert_eq!(
        config.hello_timeout,
        Duration::from_millis(HELLO_TIMEOUT_MS)
    );
    assert_eq!(config.hello_timeout, Duration::from_millis(1_600));
    assert_eq!(config.hello_late, Duration::from_millis(HELLO_LATE_MS));
    assert_eq!(config.hello_late, Duration::from_millis(3_000));
    assert_eq!(config.uplink_poll, Duration::from_millis(UPLINK_POLL_MS));
    assert_eq!(config.uplink_poll, Duration::from_millis(500));
    assert_eq!(config.send_wait, Duration::from_millis(250));
    assert_eq!(config.send_stall, Duration::from_millis(2_000));
    assert_eq!(config.max_unit, MAX_UNIT);
    assert_eq!(config.max_unit, 8 * 1024 * 1024);

    let h = Harness::start(
        ServerConfig {
            port: 0,
            ..test_config()
        },
        header_fn(default_header()),
    );
    let addr = h.server.local_addr();
    assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_ne!(addr.port(), 0);
    assert_eq!(h.server.port(), addr.port());
    assert!(!h.server.connected());
    assert_eq!(h.server.client_addr(), None);
    assert_eq!(h.server.client_hz(), 0);
    assert_eq!(h.server.client_portrait(), None);
    assert_eq!(h.server.client_stats(), None);
    assert_eq!(h.server.client_stats_at_ms(), None);
    assert_eq!(h.server.keyframe_requests(), 0);
    assert_eq!(h.server.stats(), ServerStats::default());
    let debug = format!("{:?}", h.server);
    assert!(debug.contains("StreamServer"));
}
