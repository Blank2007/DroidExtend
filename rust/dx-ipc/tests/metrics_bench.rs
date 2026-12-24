//! Phase 6 benchmark: IPC cost at the ~10 Hz state/metrics frequency.
//!
//! Measures the real `dx-ipc` framing + named-pipe transport with real
//! `dx-engine-protocol` envelopes. It is `#[ignore]`d so the normal test run
//! stays fast; run it manually:
//!
//! ```text
//! cargo test --offline -p dx-ipc --test metrics_bench -- --ignored --nocapture
//! ```
//!
//! Environment:
//! - `DX_BENCH_SECS`: seconds per phase (default 10)
//! - `DX_BENCH_REPLY_BYTES`: size of the synthetic `UiReply` JSON payload
//!   (default 8192; use the real snapshot size measured by the `dx-engine`
//!   `ipc_traffic_bench` for the realistic figure)
//!
//! Phases (one real connection per run, same process):
//! A. Engine -> UI `Event::Metrics` pushed at 10 Hz (one-way latency).
//! B. UI -> Engine `Request::UiSnapshot` calls at 10 Hz (round-trip latency
//!    and serialized reply size).
//! C. Both at once (mixed 10 Hz load).
//!
//! The `ipc_stats` section reports frame counts and byte totals observed by
//! the client; `bytes_per_frame_in` divided by the frame time gives the
//! sustained bandwidth at this cadence.
#![cfg(windows)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dx_engine_protocol::{
    Capabilities, ClientInfo, ClientProtocolVersion, Envelope, Event, HelloRequest, MetricsEvent,
    Request, Response, ResponseData, SessionStats, UiReply,
};
use dx_ipc::{ClientConfig, IpcClient, IpcLimits, IpcServer, ServerConfig};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn unique_pipe(tag: &str) -> String {
    format!(
        r"\\.\pipe\DroidExtend.EngineBench.{}.{tag}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn limits() -> IpcLimits {
    IpcLimits {
        connect_timeout: Duration::from_secs(5),
        request_timeout: Duration::from_secs(10),
        ..IpcLimits::default()
    }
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

fn metrics_event(seq: u64) -> Event {
    Event::Metrics(MetricsEvent {
        session: SessionStats {
            fps: 60.0,
            target_fps: 60,
            latency_ms: Some(22.0),
            bitrate_kbps: 8000,
            frames_sent: seq * 6,
            dropped_frames: 0,
            last_frame_at_ms: Some(now_ms()),
        },
        snapshot_rev: seq,
        timestamp_ms: now_ms(),
    })
}

#[test]
#[ignore = "manual phase 6 benchmark; run with --ignored --nocapture"]
fn metrics_bench_10hz() {
    let secs: u64 = std::env::var("DX_BENCH_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let reply_bytes: usize = std::env::var("DX_BENCH_REPLY_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8192);
    let target = (secs * 10) as usize;

    let pipe = unique_pipe("metrics");
    let server = IpcServer::bind(ServerConfig::at(pipe.clone()).with_limits(limits()))
        .expect("bind bench pipe");

    let stop = Arc::new(AtomicBool::new(false));
    let push = Arc::new(AtomicBool::new(false));
    let sent_at: Arc<Mutex<HashMap<u64, Instant>>> = Arc::new(Mutex::new(HashMap::new()));

    let sample_event = metrics_event(1);
    let event_wire_bytes =
        serde_json::to_string(&Envelope::event(1, &sample_event).expect("encode"))
            .expect("serialize")
            .len();

    let reply_value = json!({ "pad": "x".repeat(reply_bytes) });
    let reply_wire_bytes = serde_json::to_string(&Response::ok(ResponseData::Ui(UiReply {
        value: reply_value.clone(),
    })))
    .expect("serialize")
    .len();

    let server_thread = {
        let stop = Arc::clone(&stop);
        let push = Arc::clone(&push);
        let sent_at = Arc::clone(&sent_at);
        thread::Builder::new()
            .name("bench-server".into())
            .spawn(move || {
                let conn = server
                    .accept(Some(Duration::from_secs(10)))
                    .expect("accept")
                    .expect("connection");
                let pusher = {
                    let conn = Arc::clone(&conn);
                    let stop = Arc::clone(&stop);
                    let push = Arc::clone(&push);
                    let sent_at = Arc::clone(&sent_at);
                    thread::Builder::new()
                        .name("bench-pusher".into())
                        .spawn(move || {
                            let mut seq = 0u64;
                            while !stop.load(Ordering::Acquire) {
                                if push.load(Ordering::Acquire) {
                                    seq += 1;
                                    let event = metrics_event(seq);
                                    let envelope =
                                        Envelope::event(seq, &event).expect("encode metrics event");
                                    sent_at.lock().expect("sent_at").insert(seq, Instant::now());
                                    if conn.send(&envelope).is_err() {
                                        break;
                                    }
                                    thread::sleep(Duration::from_millis(100));
                                } else {
                                    thread::sleep(Duration::from_millis(5));
                                }
                            }
                        })
                        .expect("spawn pusher")
                };
                loop {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    match conn.recv_request(Some(Duration::from_millis(20))) {
                        Ok(Some(inbound)) => {
                            let response = Response::ok(ResponseData::Ui(UiReply {
                                value: reply_value.clone(),
                            }));
                            let envelope =
                                Envelope::response(inbound.request_id, &response).expect("encode");
                            if conn.send(&envelope).is_err() {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
                let _ = pusher.join();
            })
            .expect("spawn bench server")
    };

    let client =
        IpcClient::connect(ClientConfig::at(pipe.clone()).with_limits(limits())).expect("connect");
    let hello = Request::Hello(HelloRequest {
        client: ClientInfo {
            name: "dx-bench".to_string(),
            version: "3.3.2".to_string(),
            pid: std::process::id(),
        },
        capabilities: Capabilities::all(),
        protocol_version: ClientProtocolVersion { major: 1, minor: 0 },
    });
    let hello_reply = client.call(hello).expect("hello");
    assert!(hello_reply.is_ok(), "hello failed: {hello_reply:?}");

    // Phase A: events only, 10 Hz.
    push.store(true, Ordering::Release);
    let mut event_lat: Vec<f64> = Vec::with_capacity(target);
    let deadline = Instant::now() + Duration::from_secs(secs + 5);
    while event_lat.len() < target && Instant::now() < deadline {
        match client.next_event(Some(Duration::from_millis(300))) {
            Ok(Some(frame)) => {
                let recv = Instant::now();
                if let Event::Metrics(metrics) = frame.event {
                    if let Some(sent) = sent_at.lock().expect("sent_at").get(&metrics.snapshot_rev)
                    {
                        event_lat.push(recv.duration_since(*sent).as_secs_f64() * 1e6);
                    }
                }
            }
            Ok(None) => {}
            Err(error) => panic!("next_event failed: {error}"),
        }
    }
    push.store(false, Ordering::Release);
    // Drain any in-flight event so the next phase starts clean.
    thread::sleep(Duration::from_millis(150));
    while let Ok(Some(_)) = client.next_event(Some(Duration::from_millis(20))) {}
    sent_at.lock().expect("sent_at").clear();

    // Phase B: UiSnapshot requests at 10 Hz (cold, no events).
    let mut rtts: Vec<f64> = Vec::with_capacity(target);
    let mut reply_sizes: Vec<usize> = Vec::with_capacity(target);
    for _ in 0..target {
        let started = Instant::now();
        let response = client.call(Request::UiSnapshot).expect("UiSnapshot");
        rtts.push(started.elapsed().as_secs_f64() * 1e6);
        assert!(response.is_ok(), "snapshot failed: {:?}", response.error);
        if let Some(data) = &response.data {
            reply_sizes.push(serde_json::to_string(data).expect("serialize").len());
        }
        let rest = Duration::from_millis(100).saturating_sub(started.elapsed());
        thread::sleep(rest);
    }

    // Phase C: mixed 10 Hz load (UiSnapshot + Metrics events).
    push.store(true, Ordering::Release);
    let mut mixed_rtt: Vec<f64> = Vec::with_capacity(target);
    let mut mixed_lat: Vec<f64> = Vec::with_capacity(target);
    let mut seen = 0usize;
    for _ in 0..target {
        let started = Instant::now();
        let response = client.call(Request::UiSnapshot).expect("UiSnapshot");
        mixed_rtt.push(started.elapsed().as_secs_f64() * 1e6);
        assert!(response.is_ok(), "snapshot failed: {:?}", response.error);
        // Drain events until the end of this 100 ms tick.
        loop {
            let remain = Duration::from_millis(100).saturating_sub(started.elapsed());
            if remain.is_zero() {
                break;
            }
            match client.next_event(Some(remain)) {
                Ok(Some(frame)) => {
                    let recv = Instant::now();
                    seen += 1;
                    if let Event::Metrics(metrics) = frame.event {
                        if let Some(sent) =
                            sent_at.lock().expect("sent_at").get(&metrics.snapshot_rev)
                        {
                            mixed_lat.push(recv.duration_since(*sent).as_secs_f64() * 1e6);
                        }
                    }
                }
                Ok(None) => break,
                Err(error) => panic!("next_event failed: {error}"),
            }
        }
    }
    push.store(false, Ordering::Release);
    thread::sleep(Duration::from_millis(150));
    while let Ok(Some(_)) = client.next_event(Some(Duration::from_millis(20))) {}

    let ipc_stats = client.stats();
    let frames = ipc_stats.clone();
    drop(client);
    stop.store(true, Ordering::Release);
    let _ = server_thread.join();

    let report = json!({
        "bench": "dx-ipc 10 Hz state/metrics traffic (real named pipe, real protocol envelopes)",
        "timestamp_ms": now_ms(),
        "secs_per_phase": secs,
        "cadence_hz": 10,
        "requested_reply_value_bytes": reply_bytes,
        "event_wire_bytes": event_wire_bytes,
        "reply_wire_bytes": reply_wire_bytes,
        "event_metrics_10hz": stats(&event_lat),
        "request_uisnapshot_10hz": stats(&rtts),
        "reply_frame_bytes": {
            "min": reply_sizes.iter().min().copied(),
            "max": reply_sizes.iter().max().copied(),
        },
        "mixed_10hz": {
            "request_uisnapshot": stats(&mixed_rtt),
            "event_metrics_latency": stats(&mixed_lat),
            "events_seen": seen,
        },
        "ipc_stats": {
            "frames_in": ipc_stats.frames_in,
            "frames_out": ipc_stats.frames_out,
            "bytes_in": ipc_stats.bytes_in,
            "bytes_out": ipc_stats.bytes_out,
            "responses_matched": ipc_stats.responses_matched,
            "responses_unmatched": ipc_stats.responses_unmatched,
            "events_enqueued": ipc_stats.events_enqueued,
            "events_dropped": ipc_stats.events_dropped,
            "events_coalesced": ipc_stats.events_coalesced,
            "requests_sent": ipc_stats.requests_sent,
            "requests_timed_out": ipc_stats.requests_timed_out,
            "avg_bytes_per_frame_in": if frames.frames_in > 0 { Some(frames.bytes_in as f64 / frames.frames_in as f64) } else { None },
            "avg_bytes_per_frame_out": if frames.frames_out > 0 { Some(frames.bytes_out as f64 / frames.frames_out as f64) } else { None },
        },
    });
    println!(
        "BENCH_JSON:{}",
        serde_json::to_string(&report).expect("serialize report")
    );
}
