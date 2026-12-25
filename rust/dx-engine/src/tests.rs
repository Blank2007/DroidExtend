//! Unit tests for the Engine request surface.
//!
//! Each test builds an isolated Engine on a temporary data directory so the
//! real settings/log files are never touched.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use dx_core::paths::{PathEnvironment, PathResolver};
use dx_engine_protocol::{
    ClientInfo, ClientProtocolVersion, ErrorCode, HelloRequest, Request, ResponseData,
    SettingsUpdateRequest, ShutdownReason, ShutdownRequest,
};

use crate::engine::Engine;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// Self-cleaning temporary data directory.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "dx-engine-unit-{name}-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&path).expect("create temp data dir");
        Self { path }
    }

    fn path(&self) -> &PathBuf {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn engine_in(dir: &TempDir) -> std::sync::Arc<Engine> {
    let mut env = PathEnvironment::from_process(dir.path());
    env.env_data_dir = Some(dir.path().clone());
    Engine::new(PathResolver::new(env))
}

fn hello(version: (u16, u16)) -> Request {
    Request::Hello(HelloRequest {
        client: ClientInfo {
            name: "DroidExtend".to_string(),
            version: crate::VERSION.to_string(),
            pid: 1234,
        },
        capabilities: dx_engine_protocol::Capabilities::all(),
        protocol_version: ClientProtocolVersion {
            major: version.0,
            minor: version.1,
        },
    })
}

#[test]
fn new_engine_starts_in_starting_state() {
    let dir = TempDir::new("starting");
    let engine = engine_in(&dir);
    let snapshot = engine.snapshot();
    assert_eq!(
        snapshot.engine.lifecycle,
        dx_engine_protocol::EngineLifecycle::Starting
    );
    assert!(!engine.core().shutdown_requested());
    assert_eq!(snapshot.engine.info.version, crate::VERSION);
    assert_eq!(snapshot.engine.info.pid, std::process::id());
}

#[test]
fn mark_ready_moves_lifecycle_and_publishes_engine_state() {
    let dir = TempDir::new("ready");
    let engine = engine_in(&dir);
    let subscription = engine.core().events().subscribe();
    engine.mark_ready();
    assert_eq!(
        engine.core().lifecycle(),
        dx_engine_protocol::EngineLifecycle::Ready
    );
    let event = subscription
        .next_event(Duration::from_secs(2), &|| false)
        .expect("engine_state event");
    match event {
        dx_engine_protocol::Event::EngineState(state) => {
            assert_eq!(state.lifecycle, dx_engine_protocol::EngineLifecycle::Ready);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn hello_negotiates_protocol_and_capabilities() {
    let dir = TempDir::new("hello");
    let engine = engine_in(&dir);
    let response = engine.handle(&hello((1, 0)));
    let data = response.into_result().expect("hello succeeds");
    match data {
        ResponseData::Hello(ack) => {
            assert_eq!(ack.protocol.major, 1);
            assert_eq!(ack.protocol.minor, 0);
            assert_eq!(ack.engine.version, crate::VERSION);
            assert!(!ack.capabilities.is_empty());
        }
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn hello_with_incompatible_major_is_rejected() {
    let dir = TempDir::new("hello-incompatible");
    let engine = engine_in(&dir);
    let response = engine.handle(&hello((9, 0)));
    let error = response
        .into_result()
        .expect_err("incompatible major is rejected");
    assert_eq!(error.code, ErrorCode::VersionIncompatible);
}

#[test]
fn snapshot_lists_every_section() {
    let dir = TempDir::new("snapshot");
    let engine = engine_in(&dir);
    engine.mark_ready();
    let response = engine.handle(&Request::Snapshot);
    match response.into_result().expect("snapshot succeeds") {
        ResponseData::Snapshot(snapshot) => {
            assert_eq!(
                snapshot.engine.lifecycle,
                dx_engine_protocol::EngineLifecycle::Ready
            );
            assert!(
                snapshot.devices.devices.is_empty(),
                "fresh test dir has no devices"
            );
            assert_eq!(snapshot.engine.snapshot_rev, snapshot.rev);
        }
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn engine_status_reports_identity_and_capabilities() {
    let dir = TempDir::new("status");
    let engine = engine_in(&dir);
    engine.mark_ready();
    match engine
        .handle(&Request::EngineStatus)
        .into_result()
        .expect("status succeeds")
    {
        ResponseData::EngineStatus(status) => {
            assert_eq!(status.lifecycle, dx_engine_protocol::EngineLifecycle::Ready);
            assert_eq!(status.info.pid, std::process::id());
            assert_eq!(status.active_tasks, 0);
            assert!(!status.session_running);
        }
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn settings_get_update_and_reset_roundtrip() {
    let dir = TempDir::new("settings");
    let engine = engine_in(&dir);
    let before = match engine
        .handle(&Request::SettingsGet)
        .into_result()
        .expect("settings_get succeeds")
    {
        ResponseData::Settings(snapshot) => snapshot,
        other => panic!("unexpected response: {other:?}"),
    };
    let mut changes = serde_json::Map::new();
    changes.insert(
        "announce_notify".to_string(),
        serde_json::Value::Bool(false),
    );
    let updated = match engine
        .handle(&Request::SettingsUpdate(SettingsUpdateRequest { changes }))
        .into_result()
        .expect("settings_update succeeds")
    {
        ResponseData::Settings(snapshot) => snapshot,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(
        updated.values.get("announce_notify"),
        Some(&serde_json::Value::Bool(false))
    );
    assert!(updated.revision >= before.revision);
    assert!(std::path::Path::new(&dir.path().join("settings.json")).exists());

    let reset = match engine
        .handle(&Request::SettingsReset)
        .into_result()
        .expect("settings_reset succeeds")
    {
        ResponseData::Settings(snapshot) => snapshot,
        other => panic!("unexpected response: {other:?}"),
    };
    assert!(reset.revision > updated.revision);
}

#[test]
fn settings_update_rejects_unknown_keys_without_writing() {
    let dir = TempDir::new("settings-unknown");
    let engine = engine_in(&dir);
    let mut changes = serde_json::Map::new();
    changes.insert("not_a_setting".to_string(), serde_json::Value::Bool(true));
    let error = engine
        .handle(&Request::SettingsUpdate(SettingsUpdateRequest { changes }))
        .into_result()
        .expect_err("unknown setting is rejected");
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn device_list_starts_empty() {
    let dir = TempDir::new("devices");
    let engine = engine_in(&dir);
    match engine
        .handle(&Request::DeviceList)
        .into_result()
        .expect("device_list succeeds")
    {
        ResponseData::DeviceList(list) => assert!(list.devices.is_empty()),
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn flows_owned_by_the_ui_report_not_migrated() {
    let dir = TempDir::new("not-migrated");
    let engine = engine_in(&dir);
    let error = engine
        .handle(&Request::SessionStart(
            dx_engine_protocol::SessionStartRequest {
                serial: None,
                restart: false,
            },
        ))
        .into_result()
        .expect_err("session_start is not migrated yet");
    assert_eq!(error.code, ErrorCode::Resource);
    assert!(error.message.contains("not served by the Engine yet"));
}

#[test]
fn logs_get_returns_page_with_recent_lines() {
    let dir = TempDir::new("logs");
    let engine = engine_in(&dir);
    engine.core().logs().info("unit-test-marker-line");
    let response = engine.handle(&Request::LogsGet(dx_engine_protocol::LogsGetRequest {
        limit: Some(50),
        before_ms: None,
    }));
    match response.into_result().expect("logs_get succeeds") {
        ResponseData::Logs(page) => {
            assert!(page
                .entries
                .iter()
                .any(|entry| entry.text.contains("unit-test-marker-line")));
        }
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn cancel_unknown_task_reports_not_found() {
    let dir = TempDir::new("cancel");
    let engine = engine_in(&dir);
    let response = engine.handle(&Request::Cancel(dx_engine_protocol::CancelRequest {
        target: dx_engine_protocol::CancelTarget::Task("no-such-task".to_string()),
    }));
    match response
        .into_result()
        .expect("cancel succeeds with an outcome")
    {
        ResponseData::Cancel(ack) => {
            assert_eq!(ack.outcome, dx_engine_protocol::CancelOutcome::NotFound);
        }
        other => panic!("unexpected response: {other:?}"),
    }
}

#[test]
fn shutdown_drains_then_requests_process_exit() {
    let dir = TempDir::new("shutdown");
    let engine = engine_in(&dir);
    engine.mark_ready();
    let response = engine.handle(&Request::EngineShutdown(ShutdownRequest {
        reason: ShutdownReason::UserQuit,
        grace_ms: 50,
    }));
    assert!(response.is_ok(), "shutdown is acknowledged: {response:?}");
    assert!(
        engine.core().wait_shutdown(Duration::from_secs(5)),
        "drain thread requests process shutdown"
    );
    assert_eq!(
        engine.core().lifecycle(),
        dx_engine_protocol::EngineLifecycle::Stopped
    );
    // A second shutdown request is idempotent.
    let second = engine.handle(&Request::EngineShutdown(ShutdownRequest {
        reason: ShutdownReason::UserQuit,
        grace_ms: 0,
    }));
    assert!(second.is_ok());
}

#[test]
fn ui_disconnect_keeps_remaining_connections_counted() {
    let dir = TempDir::new("ui-clients");
    let engine = engine_in(&dir);
    engine.mark_ready();
    engine.ui_connected(); // the real UI connection
    engine.ui_connected(); // a short-lived second connection (e.g. diagnostic helper)
    engine.ui_disconnected(); // the helper goes away
                              // The real UI is still attached: the Engine must not consider itself UI-less.
    engine.tick();
    std::thread::sleep(Duration::from_millis(500));
    engine.tick();
    assert!(!engine.core().shutdown_requested());
    assert_eq!(
        engine.core().lifecycle(),
        dx_engine_protocol::EngineLifecycle::Ready
    );
    // Once the last connection is gone the idle-quit watchdog takes over.
    engine.ui_disconnected();
    std::thread::sleep(Duration::from_millis(500));
    engine.tick();
    assert!(
        engine.core().wait_shutdown(Duration::from_secs(5)),
        "idle engine with no UI attached requests shutdown"
    );
}
