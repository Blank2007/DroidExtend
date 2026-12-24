//! Real-process scenario tests for the UI ↔ Engine link (stage 5).
//!
//! These drive [`dx_shell::EngineLink`] against the real `dx-engine.exe`
//! binary over a real named pipe, covering the three scenarios required by the
//! stage 5 task book:
//!
//! * Engine 未启动 —— the executable is missing, the link reports
//!   `disconnected` with a readable detail instead of hanging or claiming
//!   `connected`;
//! * Engine 断连/重启 —— the running Engine is killed, the link goes through
//!   `reconnecting` and comes back `connected` to a freshly spawned Engine;
//! * UI 重启接管 —— a new link takes over an Engine that is already running
//!   (same PID) instead of replacing it.
//!
//! Every test uses its own pipe name and temporary data directory, so they can
//! run in parallel with each other and with the rest of the workspace tests.

#![cfg(windows)]

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use dx_core::bridge::ShutdownReason;
use dx_shell::remote::{EngineLaunch, UiMsg};
use dx_shell::{EngineLink, EngineState};

/// Counter for unique pipe names and data directories within this process.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// Windows flag that keeps the Engine console hidden during tests.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Locates the workspace-built `dx-engine.exe` (the Engine executable).
///
/// `cargo test --workspace` (and `cargo xtask check`) builds the Engine
/// binary into the workspace `target/<profile>` directory, which is also where
/// the UI binary sits; `DX_ENGINE_EXE` overrides the lookup.
fn engine_exe() -> Option<PathBuf> {
    if let Some(exe) = std::env::var_os("DX_ENGINE_EXE") {
        let exe = PathBuf::from(exe);
        if exe.is_file() {
            return Some(exe);
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(manifest) = std::env::var_os("CARGO_MANIFEST_DIR") {
        let manifest = PathBuf::from(manifest);
        if let Some(rust_dir) = manifest.parent() {
            dirs.push(rust_dir.join("target").join("debug"));
            dirs.push(rust_dir.join("target").join("release"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(PathBuf::from);
        while let Some(d) = dir {
            dirs.push(d.clone());
            dir = d.parent().map(PathBuf::from);
        }
    }
    for dir in dirs {
        for name in ["dx-engine.exe", "DroidExtend.Engine.exe"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Temporary data directory for one scenario.
fn temp_data_dir() -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("dx-link-test-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp data dir");
    dir
}

/// Unique pipe path for one scenario.
fn unique_pipe() -> String {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    format!(
        r"\\.\pipe\DroidExtend.Engine.test.{}.{n}",
        std::process::id()
    )
}

/// Launch specification for `pipe` and `data_dir` using `exe`.
fn launch_for(exe: PathBuf, pipe: &str, data_dir: &std::path::Path) -> EngineLaunch {
    EngineLaunch {
        pipe: pipe.to_string(),
        exe,
        args: vec![
            OsString::from("--pipe"),
            OsString::from(pipe),
            OsString::from("--data-dir"),
            data_dir.as_os_str().to_os_string(),
        ],
    }
}

/// Polls `check` until it returns true or `timeout` elapses.
fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if check() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// True while the process with `pid` is still alive (best effort).
fn process_alive(pid: u32) -> bool {
    let Ok(output) = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
    else {
        return true;
    };
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

/// Starts the Engine manually with the given pipe and data directory.
fn spawn_engine(exe: &std::path::Path, pipe: &str, data_dir: &std::path::Path) -> Child {
    use std::os::windows::process::CommandExt;
    Command::new(exe)
        .args([
            "--pipe",
            pipe,
            "--data-dir",
            &data_dir.display().to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .expect("spawn dx-engine")
}

#[test]
fn missing_engine_executable_reports_disconnected_status() {
    let dir = temp_data_dir();
    let pipe = unique_pipe();
    let missing = dir.join("DroidExtend.Engine.exe");
    let link = EngineLink::start_launch(launch_for(missing, &pipe, &dir));

    let disconnected = wait_until(Duration::from_secs(15), || {
        link.state() == EngineState::Disconnected
    });
    assert!(
        disconnected,
        "expected Disconnected, got {:?}",
        link.state()
    );
    let snapshot = link.snapshot_json();
    assert_eq!(snapshot["engine"]["state"], "disconnected");
    assert_eq!(snapshot["statText"], "引擎未启动");
    let detail = snapshot["engine"]["detail"].as_str().unwrap_or_default();
    assert!(
        detail.contains("无法启动引擎"),
        "detail should name the failure: {detail}"
    );

    link.shutdown(ShutdownReason::Quit);
    link.join(Duration::from_secs(3));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn link_restarts_the_engine_after_it_dies() {
    let exe = engine_exe().expect(
        "dx-engine.exe was not found; build it first (`cargo build -p dx-engine`) or run `cargo test --workspace`",
    );
    let dir = temp_data_dir();
    let pipe = unique_pipe();
    let link = EngineLink::start_launch(launch_for(exe, &pipe, &dir));

    let connected = wait_until(Duration::from_secs(20), || {
        link.state() == EngineState::Connected
    });
    assert!(connected, "expected Connected, got {:?}", link.state());
    let first_pid = link.engine_pid().expect("engine pid after handshake");
    assert_eq!(
        link.snapshot_json()["engine"]["state"],
        "connected",
        "snapshot should report the connected engine"
    );

    // Kill the Engine behind the link's back.
    let killed = Command::new("taskkill")
        .args(["/F", "/PID", &first_pid.to_string()])
        .status()
        .expect("run taskkill");
    assert!(killed.success(), "taskkill should stop pid {first_pid}");

    // The link notices the dropped pipe and reports `reconnecting` (either the
    // explicit state or the "正在重启引擎…" detail) on its way back.
    let saw_reconnecting = wait_until(Duration::from_secs(10), || {
        link.state() == EngineState::Reconnecting
    });
    assert!(
        saw_reconnecting,
        "expected Reconnecting after the engine died, got {:?}",
        link.state()
    );

    // It then spawns a fresh Engine and handshakes again.
    let reconnected = wait_until(Duration::from_secs(30), || {
        link.state() == EngineState::Connected
            && link.engine_pid().is_some_and(|pid| pid != first_pid)
    });
    assert!(
        reconnected,
        "expected Connected to a new engine pid, state={:?} pid={:?}",
        link.state(),
        link.engine_pid()
    );
    let snapshot = link.snapshot_json();
    assert_eq!(snapshot["engine"]["state"], "connected");
    assert_eq!(snapshot["engine"]["protocol"], "1.0");
    assert!(
        snapshot["engine"]["started_at_ms"]
            .as_u64()
            .is_some_and(|ms| ms > 0),
        "engine start time is reported: {snapshot}"
    );
    assert!(
        snapshot["engine"]["version"]
            .as_str()
            .is_some_and(|version| !version.is_empty()),
        "engine version is reported: {snapshot}"
    );
    assert!(
        snapshot["engine"]["crashes"].as_u64().unwrap_or(0) >= 1,
        "the killed engine is counted as a crash: {snapshot}"
    );
    assert!(
        snapshot["engine"]["restarts"].as_u64().unwrap_or(0) >= 1,
        "the respawn is counted as a restart: {snapshot}"
    );
    assert!(
        snapshot["engine"]["last_exit"].as_str().is_some(),
        "the last exit status is recorded: {snapshot}"
    );
    assert!(
        snapshot["engine"]["mem_bytes"]
            .as_u64()
            .is_some_and(|bytes| bytes > 0),
        "job accounting reports peak memory: {snapshot}"
    );

    let second_pid = link.engine_pid().expect("new engine pid");
    link.shutdown(ShutdownReason::Quit);
    link.join(Duration::from_secs(8));
    assert!(
        wait_until(Duration::from_secs(8), || !process_alive(second_pid)),
        "the restarted engine (pid {second_pid}) should exit after ui_shutdown"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn link_takes_over_an_engine_that_is_already_running() {
    let exe = engine_exe().expect(
        "dx-engine.exe was not found; build it first (`cargo build -p dx-engine`) or run `cargo test --workspace`",
    );
    let dir = temp_data_dir();
    let pipe = unique_pipe();
    let mut engine = spawn_engine(&exe, &pipe, &dir);
    let existing_pid = engine.id();

    // A fresh link (the restarted UI) points at the same pipe/executable as
    // the running Engine: it must connect to that Engine, not replace it.
    let link = EngineLink::start_launch(launch_for(exe.clone(), &pipe, &dir));
    let connected = wait_until(Duration::from_secs(20), || {
        link.state() == EngineState::Connected
    });
    assert!(connected, "expected Connected, got {:?}", link.state());
    assert_eq!(
        link.engine_pid(),
        Some(existing_pid),
        "the link should talk to the already running engine"
    );
    let takeover = link.snapshot_json();
    assert_eq!(takeover["engine"]["pid"], existing_pid);
    assert_eq!(takeover["engine"]["protocol"], "1.0");
    assert!(
        takeover["engine"]["started_at_ms"]
            .as_u64()
            .is_some_and(|ms| ms > 0),
        "the taken-over engine reports its start time: {takeover}"
    );
    assert!(
        matches!(engine.try_wait(), Ok(None)),
        "the running engine must stay alive when a new UI takes over"
    );

    // Prove the takeover link actually serves bridge calls.
    link.submit_logs(7, 0);
    let mut answered = false;
    let got_reply = wait_until(Duration::from_secs(10), || {
        for msg in link.poll() {
            if let UiMsg::Eval(script) = msg {
                if script.contains("__dxResolve(7") {
                    answered = true;
                }
            }
        }
        answered
    });
    assert!(got_reply, "logs request should be answered over the link");
    assert!(
        matches!(engine.try_wait(), Ok(None)),
        "the engine should still be the same process"
    );

    // Closing the takeover link shuts the Engine down through ui_shutdown.
    link.shutdown(ShutdownReason::Quit);
    link.join(Duration::from_secs(8));
    assert!(
        wait_until(Duration::from_secs(8), || !process_alive(existing_pid)),
        "the taken-over engine (pid {existing_pid}) should exit after ui_shutdown"
    );
    let _ = engine.wait();
    let _ = fs::remove_dir_all(&dir);
}
