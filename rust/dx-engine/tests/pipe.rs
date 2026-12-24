//! Integration tests: a real Engine over a real named pipe.
//!
//! Each test binds an [`EngineServer`] on a unique pipe name and talks to it
//! through the multiplexing [`IpcClient`], exercising the handshake, request
//! dispatch, event push, draining gate and the standalone `dx-engine` binary.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_core::paths::{PathEnvironment, PathResolver};
use dx_engine::engine::Engine;
use dx_engine::server::{EngineServer, EngineServerConfig};
use dx_engine_protocol::{
    ClientInfo, ClientProtocolVersion, EngineLifecycle, ErrorCode, Event, HelloRequest, Request,
    ResponseData, SettingsUpdateRequest, ShutdownReason, ShutdownRequest,
};
use dx_ipc::{ClientConfig, IpcClient, IpcError, IpcLimits};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn serial() -> u64 {
    NEXT.fetch_add(1, Ordering::SeqCst)
}

fn unique_pipe(tag: &str) -> String {
    format!(
        r"\\.\pipe\DroidExtend.EngineTest.{}.{tag}.{}",
        std::process::id(),
        serial()
    )
}

/// Short timeouts so a stuck test fails fast instead of hanging for 30 s.
fn fast_limits() -> IpcLimits {
    IpcLimits {
        connect_timeout: Duration::from_secs(2),
        request_timeout: Duration::from_secs(5),
        ..IpcLimits::default()
    }
}

fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dx-engine-pipe-{tag}-{}-{}",
        std::process::id(),
        serial()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn hello_request(version: (u16, u16)) -> Request {
    Request::Hello(HelloRequest {
        client: ClientInfo {
            name: "DroidExtendTests".to_string(),
            version: "3.3.2".to_string(),
            pid: std::process::id(),
        },
        capabilities: dx_engine_protocol::Capabilities::all(),
        protocol_version: ClientProtocolVersion {
            major: version.0,
            minor: version.1,
        },
    })
}

/// A running Engine + EngineServer pair on a unique pipe and temp data dir.
struct Harness {
    engine: Arc<Engine>,
    server: Arc<EngineServer>,
    thread: Option<JoinHandle<Result<(), IpcError>>>,
    pipe: String,
    dir: PathBuf,
}

impl Harness {
    fn start(tag: &str) -> Self {
        let dir = temp_dir(tag);
        let mut env = PathEnvironment::from_process(&dir);
        env.env_data_dir = Some(dir.clone());
        let engine = Engine::new(PathResolver::new(env));
        let pipe = unique_pipe(tag);
        let server =
            EngineServer::bind_with(Arc::clone(&engine), EngineServerConfig::at(pipe.clone()))
                .expect("bind engine server");
        let running = Arc::clone(&server);
        let thread = thread::Builder::new()
            .name(format!("engine-server-{tag}"))
            .spawn(move || running.run())
            .expect("spawn server thread");
        engine.mark_ready();
        Self {
            engine,
            server,
            thread: Some(thread),
            pipe,
            dir,
        }
    }

    fn connect(&self) -> IpcClient {
        IpcClient::connect(ClientConfig::at(self.pipe.clone()).with_limits(fast_limits()))
            .expect("connect to engine pipe")
    }

    fn connect_and_handshake(&self) -> IpcClient {
        let client = self.connect();
        let response = client.call(hello_request((1, 0))).expect("hello response");
        assert!(response.is_ok(), "hello must succeed: {response:?}");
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
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn handshake_snapshot_and_settings_roundtrip_over_pipe() {
    let harness = Harness::start("roundtrip");
    let client = harness.connect();
    let response = client.call(hello_request((1, 0))).expect("hello response");
    match response.into_result().expect("hello succeeds") {
        ResponseData::Hello(ack) => {
            assert_eq!((ack.protocol.major, ack.protocol.minor), (1, 0));
            assert_eq!(ack.engine.version, dx_engine::VERSION);
            assert_eq!(ack.engine.pid, std::process::id());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    match client
        .call(Request::Snapshot)
        .expect("snapshot")
        .into_result()
        .expect("snapshot succeeds")
    {
        ResponseData::Snapshot(snapshot) => {
            assert_eq!(snapshot.engine.lifecycle, EngineLifecycle::Ready);
            assert!(snapshot.devices.devices.is_empty());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    match client
        .call(Request::SettingsGet)
        .expect("settings_get")
        .into_result()
        .expect("settings_get succeeds")
    {
        ResponseData::Settings(before) => {
            let mut changes = serde_json::Map::new();
            changes.insert(
                "announce_notify".to_string(),
                serde_json::Value::Bool(false),
            );
            let updated = client
                .call(Request::SettingsUpdate(SettingsUpdateRequest { changes }))
                .expect("settings_update")
                .into_result()
                .expect("settings_update succeeds");
            match updated {
                ResponseData::Settings(updated) => {
                    assert_eq!(
                        updated.values.get("announce_notify"),
                        Some(&serde_json::Value::Bool(false))
                    );
                    assert!(updated.revision >= before.revision);
                }
                other => panic!("unexpected response: {other:?}"),
            }
        }
        other => panic!("unexpected response: {other:?}"),
    }

    assert!(
        harness.dir.join("settings.json").exists(),
        "settings persisted"
    );
    match client
        .call(Request::EngineStatus)
        .expect("status")
        .into_result()
        .expect("status succeeds")
    {
        ResponseData::EngineStatus(status) => {
            assert_eq!(status.lifecycle, EngineLifecycle::Ready);
            assert_eq!(status.active_tasks, 0);
        }
        other => panic!("unexpected response: {other:?}"),
    }
    client.close();
}

#[test]
fn events_are_pushed_to_a_connected_client_with_monotonic_seq() {
    let harness = Harness::start("events");
    let client = harness.connect_and_handshake();
    // Generate events after the connection subscribed: a log line (which may
    // emit a `logs` event) and a lifecycle transition (`engine_state`).
    harness.engine.core().logs().info("pipe-event-marker");
    harness.engine.core().set_lifecycle(EngineLifecycle::Ready);
    let mut last_seq = 0u64;
    let mut saw_state = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_state {
        let frame = client
            .next_event(Some(Duration::from_millis(500)))
            .expect("event read");
        let Some(frame) = frame else { continue };
        assert!(
            frame.seq > last_seq,
            "sequence must be monotonic: {} after {}",
            frame.seq,
            last_seq
        );
        last_seq = frame.seq;
        if let Event::EngineState(state) = frame.event {
            if state.lifecycle == EngineLifecycle::Ready {
                saw_state = true;
            }
        }
    }
    assert!(saw_state, "engine_state event delivered to the client");
    assert!(
        last_seq >= 1,
        "at least one sequenced event frame was received"
    );
    client.close();
}

#[test]
fn first_request_must_be_hello() {
    let harness = Harness::start("first-hello");
    let client = harness.connect();
    let response = client
        .call(Request::Snapshot)
        .expect("response to non-hello");
    let error = response
        .into_result()
        .expect_err("non-hello first request is rejected");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(
        wait_until(|| !client.is_connected(), Duration::from_secs(2)),
        "server closes the connection after the violation"
    );
}

#[test]
fn duplicate_hello_is_rejected() {
    let harness = Harness::start("dup-hello");
    let client = harness.connect_and_handshake();
    let response = client
        .call(hello_request((1, 0)))
        .expect("second hello response");
    let error = response
        .into_result()
        .expect_err("duplicate hello is rejected");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(wait_until(
        || !client.is_connected(),
        Duration::from_secs(2)
    ));
}

#[test]
fn incompatible_protocol_major_is_rejected_and_disconnects() {
    let harness = Harness::start("incompatible");
    let client = harness.connect();
    let response = client.call(hello_request((9, 0))).expect("hello response");
    let error = response
        .into_result()
        .expect_err("incompatible major is rejected");
    assert_eq!(error.code, ErrorCode::VersionIncompatible);
    assert!(
        wait_until(|| !client.is_connected(), Duration::from_secs(2)),
        "server closes the connection after an incompatible handshake"
    );
}

#[test]
fn draining_engine_rejects_new_requests_with_busy() {
    let harness = Harness::start("draining");
    let client = harness.connect_and_handshake();
    harness
        .engine
        .core()
        .set_lifecycle(EngineLifecycle::Draining);
    let response = client.call(Request::Snapshot).expect("busy response");
    let error = response
        .into_result()
        .expect_err("new work is rejected while draining");
    assert_eq!(error.code, ErrorCode::Busy);
    client.close();
}

#[test]
fn call_after_client_close_fails_with_disconnected_error() {
    let harness = Harness::start("disconnect");
    let client = harness.connect_and_handshake();
    client.close();
    assert!(
        wait_until(|| !client.is_connected(), Duration::from_secs(2)),
        "client observes its own closed connection"
    );
    let error = client
        .call_timeout(Request::Snapshot, Duration::from_millis(800))
        .expect_err("a closed connection cannot send requests");
    assert!(
        matches!(error, IpcError::Disconnected),
        "expected disconnected, got {error:?}"
    );
}

fn wait_for_pipe(pipe: &str, timeout: Duration) -> Option<IpcClient> {
    let deadline = Instant::now() + timeout;
    let config = ClientConfig::at(pipe.to_string()).with_limits(fast_limits());
    loop {
        if let Ok(client) = IpcClient::connect(config.clone()) {
            return Some(client);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn wait_child(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn engine_binary_starts_handshakes_and_exits_on_shutdown() {
    let dir = temp_dir("binary");
    let pipe = unique_pipe("binary");
    let suffix = format!("t{}{}", std::process::id(), serial());
    let mut child = Command::new(env!("CARGO_BIN_EXE_dx-engine"))
        .args(["--pipe", &pipe, "--data-dir"])
        .arg(&dir)
        .env("DX_INSTANCE_SUFFIX", &suffix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn dx-engine binary");

    let Some(client) = wait_for_pipe(&pipe, Duration::from_secs(15)) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("dx-engine did not start listening on {pipe}");
    };
    let client = {
        client.close();
        IpcClient::connect(ClientConfig::at(pipe.clone()).with_limits(fast_limits()))
            .expect("reconnect")
    };
    let response = client.call(hello_request((1, 0))).expect("hello");
    match response.into_result().expect("hello succeeds") {
        ResponseData::Hello(ack) => {
            assert_eq!(ack.engine.version, dx_engine::VERSION);
            assert_eq!(ack.engine.pid, child.id());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    let logs = client
        .call(Request::LogsGet(dx_engine_protocol::LogsGetRequest {
            limit: Some(100),
            before_ms: None,
        }))
        .expect("logs_get")
        .into_result()
        .expect("logs_get succeeds");
    match logs {
        ResponseData::Logs(page) => {
            assert!(
                page.entries
                    .iter()
                    .any(|entry| entry.text.contains("engine ready")),
                "engine logged its Ready state: {:?}",
                page.entries
                    .iter()
                    .map(|entry| &entry.text)
                    .collect::<Vec<_>>()
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }

    let shutdown = client
        .call(Request::EngineShutdown(ShutdownRequest {
            reason: ShutdownReason::UserQuit,
            grace_ms: 100,
        }))
        .expect("shutdown response");
    assert!(shutdown.is_ok(), "shutdown acknowledged: {shutdown:?}");
    client.close();

    let status = wait_child(&mut child, Duration::from_secs(15));
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("dx-engine did not exit after shutdown");
    }
    assert!(
        status.expect("exit status").success(),
        "dx-engine exits cleanly"
    );

    let log_files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("list data dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
        .collect();
    assert!(
        !log_files.is_empty(),
        "engine wrote a log file in the data dir"
    );
    let log_text = std::fs::read_to_string(&log_files[0]).expect("read engine log");
    assert!(
        log_text.contains("engine pid="),
        "log lines carry process name and pid"
    );
    assert!(
        log_text.contains("engine ready"),
        "log records the Ready transition"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn read_log(dir: &std::path::Path) -> String {
    std::fs::read_dir(dir)
        .expect("list data dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn last_ui_disconnect_shuts_down_idle_engine_without_session() {
    let harness = Harness::start("idlequit");
    let client = harness.connect_and_handshake();
    // The UI goes away without `ui_shutdown`: closing the pipe connection is
    // all the Engine sees.
    client.close();
    assert!(
        wait_until(
            || harness.engine.core().shutdown_requested(),
            Duration::from_secs(6)
        ),
        "engine requests shutdown after the last UI disconnected"
    );
    assert_eq!(
        harness.engine.exit_reason().as_deref(),
        Some("idle shutdown: no UI attached")
    );
}

#[test]
fn session_end_message_requests_engine_shutdown() {
    let harness = Harness::start("sessionend");
    harness
        .engine
        .spawn_session_watch()
        .expect("session watcher starts");
    let pid = std::process::id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let hwnd = loop {
        if let Some(hwnd) = dx_core::session::find_hook_window_for_pid(pid) {
            break hwnd;
        }
        assert!(
            Instant::now() < deadline,
            "session hook window was not created"
        );
        thread::sleep(Duration::from_millis(20));
    };
    // Simulated log-off: WM_ENDSESSION with wParam = 1.
    assert!(
        dx_core::session::post_message(hwnd, dx_core::session::WM_ENDSESSION, 1, 0),
        "WM_ENDSESSION posted to the hook window"
    );
    assert!(
        wait_until(
            || harness.engine.core().shutdown_requested(),
            Duration::from_secs(5)
        ),
        "engine requests shutdown on WM_ENDSESSION"
    );
    assert_eq!(
        harness.engine.exit_reason().as_deref(),
        Some("windows session ending")
    );
}

#[test]
fn second_engine_binary_exits_quietly_when_another_serves_the_pipe() {
    let dir = temp_dir("dupengine");
    let pipe = unique_pipe("dupengine");
    let spawn_binary = |suffix: String| {
        Command::new(env!("CARGO_BIN_EXE_dx-engine"))
            .args(["--pipe", &pipe, "--data-dir"])
            .arg(&dir)
            .env("DX_INSTANCE_SUFFIX", suffix)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn dx-engine binary")
    };
    let mut first = spawn_binary(format!("first{}", serial()));
    let Some(probe) = wait_for_pipe(&pipe, Duration::from_secs(15)) else {
        let _ = first.kill();
        let _ = first.wait();
        panic!("first dx-engine did not start listening on {pipe}");
    };
    probe.close();

    // A second Engine aimed at the same pipe (different singleton suffix) must
    // notice the live instance and exit cleanly without binding.
    let mut second = spawn_binary(format!("second{}", serial()));
    let status = wait_child(&mut second, Duration::from_secs(15));
    if status.is_none() {
        let _ = second.kill();
        let _ = second.wait();
    }
    let status = status.expect("second dx-engine should exit");
    assert!(
        status.success(),
        "second engine exits cleanly, got {status}"
    );

    // The first Engine is still the one serving the pipe.
    let client = IpcClient::connect(ClientConfig::at(pipe.clone()).with_limits(fast_limits()))
        .expect("first engine still serves the pipe");
    let ack = client
        .call(hello_request((1, 0)))
        .expect("hello response")
        .into_result()
        .expect("hello succeeds");
    match ack {
        ResponseData::Hello(ack) => assert_eq!(ack.engine.pid, first.id()),
        other => panic!("unexpected response: {other:?}"),
    }
    let _ = client.call(Request::EngineShutdown(ShutdownRequest {
        reason: ShutdownReason::UserQuit,
        grace_ms: 200,
    }));
    client.close();
    let status = wait_child(&mut first, Duration::from_secs(15));
    if status.is_none() {
        let _ = first.kill();
        let _ = first.wait();
    }
    assert!(
        status.expect("first engine exit").success(),
        "first engine exits cleanly after shutdown"
    );
    let log_text = read_log(&dir);
    assert!(
        log_text.contains("already serving"),
        "second engine logged the live instance: {log_text}"
    );
    assert!(
        log_text.contains("exit_reason:"),
        "engine logs its exit reason: {log_text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn partial_frame_and_abrupt_close_leave_the_engine_serving() {
    use std::io::Write;
    let harness = Harness::start("partialframe");
    let first = harness.connect_and_handshake();
    {
        // A client that writes half a frame header and vanishes.
        let mut raw = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&harness.pipe)
            .expect("open raw pipe");
        raw.write_all(&[0x20, 0x00, 0x00, 0x00, b'{', b'"'])
            .expect("write partial frame");
    }
    thread::sleep(Duration::from_millis(150));

    // The UI's own connection is unaffected and a new client can handshake.
    let snap = first
        .call(Request::Snapshot)
        .expect("snapshot after abrupt close");
    assert!(snap.is_ok(), "existing connection still works: {snap:?}");
    let second = harness.connect_and_handshake();
    let status = second.call(Request::EngineStatus).expect("engine_status");
    assert!(status.is_ok(), "engine_status succeeds: {status:?}");
    second.close();
    first.close();
}

#[test]
fn shutdown_grace_cancels_stuck_tasks_and_records_exit_reason() {
    let harness = Harness::start("grace");
    let client = harness.connect_and_handshake();
    let tasks = Arc::clone(harness.engine.core().tasks());
    let _stuck = tasks.spawn("test_stuck", |task| {
        // Cooperative task: it only stops once cancellation is requested.
        while !task.is_cancelled() {
            thread::sleep(Duration::from_millis(15));
        }
        Err(dx_engine_protocol::ProtocolError::cancelled(
            "cancelled by shutdown",
        ))
    });
    assert_eq!(tasks.active_count(), 1, "the stuck task is running");

    let begun = Instant::now();
    let response = client
        .call(Request::EngineShutdown(ShutdownRequest {
            reason: ShutdownReason::UserQuit,
            grace_ms: 150,
        }))
        .expect("shutdown response");
    assert!(response.is_ok(), "shutdown acknowledged: {response:?}");
    assert!(
        wait_until(
            || harness.engine.core().shutdown_requested(),
            Duration::from_secs(4)
        ),
        "engine completes shutdown after the grace period"
    );
    assert!(
        begun.elapsed() < Duration::from_secs(4),
        "grace elapsed, the stuck task was cancelled and shutdown finished"
    );
    assert_eq!(
        harness.engine.exit_reason().as_deref(),
        Some("shutdown requested by UI (UserQuit)")
    );
    assert_eq!(tasks.active_count(), 0, "cancelled tasks are gone");
    client.close();
}
