//! Phase 6 benchmark: real UI bridge traffic over the real Engine pipe.
//!
//! Starts a real [`Engine`] with a headless [`GuiBackend`] attached, binds the
//! real [`EngineServer`] on a named pipe and drives it through [`IpcClient`]
//! exactly like the Tauri UI worker does (`dx-shell::remote`):
//!
//! - `UiBoot` once (page load),
//! - `UiSnapshot` at 10 Hz (the stage-6 "state/metrics frequency") and at the
//!   real UI cadence (300 ms, `dx-shell/src/remote.rs`),
//! - `EngineStatus` at 10 Hz.
//!
//! The reported reply sizes are the real serialized JSON produced by
//! `GuiBackend::snapshot()`; `ipc_stats` gives the observed frame count and
//! byte totals on the pipe (frames are JSON envelopes, never video frames).
//!
//! `#[ignore]`d so the normal test run stays fast:
//!
//! ```text
//! cargo test --offline -p dx-engine --test ipc_traffic_bench -- --ignored --nocapture
//! ```
//!
//! Environment:
//! - `DX_BENCH_SECS`: seconds of the 10 Hz phases (default 5)
#![cfg(windows)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dx_core::bridge::GuiOptions;
use dx_core::paths::{PathEnvironment, PathResolver};
use dx_engine::app::GuiBackend;
use dx_engine::engine::Engine;
use dx_engine::server::{EngineServer, EngineServerConfig};
use dx_engine_protocol::{
    Capabilities, ClientInfo, ClientProtocolVersion, HelloRequest, Request, Response,
};
use dx_ipc::{ClientConfig, IpcClient, IpcError, IpcLimits};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn serial() -> u64 {
    NEXT.fetch_add(1, Ordering::SeqCst)
}

fn unique_pipe(tag: &str) -> String {
    format!(
        r"\\.\pipe\DroidExtend.EngineBench.{}.{tag}.{}",
        std::process::id(),
        serial()
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn limits() -> IpcLimits {
    IpcLimits {
        connect_timeout: Duration::from_secs(3),
        request_timeout: Duration::from_secs(10),
        ..IpcLimits::default()
    }
}

fn hello_request() -> Request {
    Request::Hello(HelloRequest {
        client: ClientInfo {
            name: "dx-bench".to_string(),
            version: "3.3.2".to_string(),
            pid: std::process::id(),
        },
        capabilities: Capabilities::all(),
        protocol_version: ClientProtocolVersion { major: 1, minor: 0 },
    })
}

/// Robust percentile (`p` in `0..=1`) over unsorted samples.
fn percentile(samples: &[f64], p: f64) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    Some(sorted[idx.min(sorted.len() - 1)])
}

fn stats(samples: &[f64]) -> Value {
    let sum: f64 = samples.iter().sum();
    let mean = if samples.is_empty() {
        None
    } else {
        Some(sum / samples.len() as f64)
    };
    json!({
        "samples": samples.len(),
        "min_us": percentile(samples, 0.0),
        "p50_us": percentile(samples, 0.5),
        "p90_us": percentile(samples, 0.9),
        "p99_us": percentile(samples, 0.99),
        "max_us": percentile(samples, 1.0),
        "mean_us": mean,
    })
}

fn size_stats(sizes: &[usize]) -> Value {
    json!({
        "min": sizes.iter().min().copied(),
        "max": sizes.iter().max().copied(),
        "last": sizes.last().copied(),
    })
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "dx-engine-bench-{tag}-{}-{}",
            std::process::id(),
            serial()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn resolver(&self) -> PathResolver {
        let data = self.path.join("data");
        let program = self.path.join("program");
        let _ = std::fs::create_dir_all(&data);
        let _ = std::fs::create_dir_all(&program);
        let env = PathEnvironment {
            root: program,
            home_dir: Some(data.clone()),
            local_app_data: None,
            temp_dir: Some(data.clone()),
            env_data_dir: Some(data),
        };
        PathResolver::new(env)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Harness {
    engine: Arc<Engine>,
    server: Arc<EngineServer>,
    thread: Option<JoinHandle<Result<(), IpcError>>>,
    pipe: String,
    _dir: TempDir,
}

impl Harness {
    fn start(tag: &str, with_app: bool) -> Self {
        let dir = TempDir::new(tag);
        let engine = Engine::new(dir.resolver());
        if with_app {
            let app = GuiBackend::new(dir.resolver(), &GuiOptions::default(), true);
            engine.attach_app(app);
        }
        let pipe = unique_pipe(tag);
        let server =
            EngineServer::bind_with(Arc::clone(&engine), EngineServerConfig::at(pipe.clone()))
                .expect("bind engine server");
        let running = Arc::clone(&server);
        let thread = thread::Builder::new()
            .name(format!("engine-bench-{tag}"))
            .spawn(move || running.run())
            .expect("spawn server thread");
        engine.mark_ready();
        Self {
            engine,
            server,
            thread: Some(thread),
            pipe,
            _dir: dir,
        }
    }

    fn connect(&self) -> IpcClient {
        let client = IpcClient::connect(ClientConfig::at(self.pipe.clone()).with_limits(limits()))
            .expect("connect");
        let reply = client.call(hello_request()).expect("hello");
        assert!(reply.is_ok(), "hello failed: {reply:?}");
        client
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.engine.core().request_shutdown();
        self.server.shutdown();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // `dir` is dropped after this body.
    }
}

/// One request round-trip recording RTT and serialized reply size.
fn timed_call(client: &IpcClient, request: Request) -> (f64, Response, usize) {
    let started = Instant::now();
    let response = client.call(request).expect("bench request");
    let rtt_us = started.elapsed().as_secs_f64() * 1e6;
    assert!(response.is_ok(), "request failed: {:?}", response.error);
    let size = serde_json::to_string(&response)
        .map(|text| text.len())
        .unwrap_or(0);
    (rtt_us, response, size)
}

#[test]
#[ignore = "manual phase 6 benchmark; run with --ignored --nocapture"]
fn ipc_traffic_bench() {
    let secs: u64 = std::env::var("DX_BENCH_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let ten_hz_ticks = (secs * 10) as usize;

    let harness = Harness::start("traffic", true);
    let client = harness.connect();

    // Boot handshake of the page.
    let (boot_rtt, boot_reply, boot_size) = timed_call(&client, Request::UiBoot);

    // Warm-up snapshot (first call may run one-off maintenance).
    let (_, _, _) = timed_call(&client, Request::UiSnapshot);

    // Phase A: UiSnapshot at 10 Hz (stage 6 state/metrics frequency).
    let mut snap_rtt: Vec<f64> = Vec::with_capacity(ten_hz_ticks);
    let mut snap_sizes: Vec<usize> = Vec::with_capacity(ten_hz_ticks);
    for _ in 0..ten_hz_ticks {
        let started = Instant::now();
        let (rtt, _response, size) = timed_call(&client, Request::UiSnapshot);
        snap_rtt.push(rtt);
        snap_sizes.push(size);
        let rest = Duration::from_millis(100).saturating_sub(started.elapsed());
        thread::sleep(rest);
    }

    // Phase B: UiSnapshot at the real UI cadence (300 ms).
    let mut cadence_rtt: Vec<f64> = Vec::new();
    let mut cadence_sizes: Vec<usize> = Vec::new();
    for _ in 0..10 {
        let started = Instant::now();
        let (rtt, _response, size) = timed_call(&client, Request::UiSnapshot);
        cadence_rtt.push(rtt);
        cadence_sizes.push(size);
        let rest = Duration::from_millis(300).saturating_sub(started.elapsed());
        thread::sleep(rest);
    }

    // Phase C: EngineStatus at 10 Hz.
    let mut status_rtt: Vec<f64> = Vec::with_capacity(ten_hz_ticks);
    let mut status_sizes: Vec<usize> = Vec::with_capacity(ten_hz_ticks);
    for _ in 0..ten_hz_ticks {
        let started = Instant::now();
        let (rtt, _response, size) = timed_call(&client, Request::EngineStatus);
        status_rtt.push(rtt);
        status_sizes.push(size);
        let rest = Duration::from_millis(100).saturating_sub(started.elapsed());
        thread::sleep(rest);
    }

    let ipc_stats = client.stats();
    drop(client);
    drop(harness);

    let report = json!({
        "bench": "dx-engine real UI traffic over the named pipe (headless GuiBackend, real EngineServer)",
        "timestamp_ms": now_ms(),
        "secs_per_10hz_phase": secs,
        "ui_cadence_ms": 300,
        "ui_boot": { "rtt_us": boot_rtt, "reply_bytes": boot_size, "ok": boot_reply.is_ok() },
        "ui_snapshot_10hz": {
            "rtt": stats(&snap_rtt),
            "reply_bytes": size_stats(&snap_sizes),
        },
        "ui_snapshot_ui_cadence": {
            "rtt": stats(&cadence_rtt),
            "reply_bytes": size_stats(&cadence_sizes),
        },
        "engine_status_10hz": {
            "rtt": stats(&status_rtt),
            "reply_bytes": size_stats(&status_sizes),
        },
        "ipc_stats": {
            "frames_in": ipc_stats.frames_in,
            "frames_out": ipc_stats.frames_out,
            "bytes_in": ipc_stats.bytes_in,
            "bytes_out": ipc_stats.bytes_out,
            "responses_matched": ipc_stats.responses_matched,
            "events_enqueued": ipc_stats.events_enqueued,
            "events_dropped": ipc_stats.events_dropped,
            "requests_sent": ipc_stats.requests_sent,
            "requests_timed_out": ipc_stats.requests_timed_out,
            "max_frame_bytes": snap_sizes.iter().chain(status_sizes.iter()).copied().max(),
            "avg_bytes_per_frame_in": if ipc_stats.frames_in > 0 { Some(ipc_stats.bytes_in as f64 / ipc_stats.frames_in as f64) } else { None },
        },
    });
    println!(
        "BENCH_JSON:{}",
        serde_json::to_string(&report).expect("serialize report")
    );
}
