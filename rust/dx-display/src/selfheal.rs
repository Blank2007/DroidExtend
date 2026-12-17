//! Start-up and shutdown self-heal for the `.dx-running` marker.
//!
//! Port of the `_check_last_run` / `prepare_power_off` logic in
//! `host/webui/core.py`. The marker sits in the data directory and records that
//! the application is running; if it is still there on the next start, the last
//! run did not exit cleanly (reboot, crash, or killed from Task Manager) and the
//! leftover virtual screen and device node are cleaned up before the window
//! opens.
//!
//! The Python version only ever tested the marker for existence. Here it keeps
//! the old `pid <pid> <timestamp>` prefix and adds the ownership fields ADR-007
//! asks for: the application name, our driver hardware id and the program root.
//! The timestamp is UTC (`dx_core::clock` has no local-time formatter; the
//! Python version used local time).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::repair;
use crate::types::SelfHealReport;
use crate::vdd::Vdd;
use crate::win32;

/// Name of the running marker file inside the data directory.
pub const MARKER_NAME: &str = ".dx-running";

/// Application name recorded in the run marker for ownership checks.
pub const MARKER_APP: &str = "DroidExtend";

/// Log line emitted when the marker from a previous run is still present.
const DIRTY_LOG: &str = "上次没有正常退出（重启、崩溃，或者被任务管理器结束了），先收拾残留。";

/// Log line emitted when the driver is enabled but no adapter is present.
const RESTART_LOG: &str = "虚拟显示器驱动还开着，系统里却找不到它的屏，重启一次设备节点。";

/// Log line emitted after the start-up clean-up finished.
const HEAL_DONE_LOG: &str = "残留收拾完了。";

/// Log line emitted after a successful shutdown release.
const POWER_OFF_DONE_LOG: &str = "关机前已经把虚拟屏摘下来、设备节点也禁用了。";

/// Path of the running marker inside `data_dir`.
#[must_use]
pub fn marker_path(data_dir: &Path) -> PathBuf {
    data_dir.join(MARKER_NAME)
}

/// Build the marker content for a pid, timestamp and program root.
///
/// The first three fields keep the Python layout (`pid <pid> <timestamp>`);
/// the trailing `app=`, `hwid=` and quoted `root=` fields are the ownership
/// information required by ADR-007.
#[must_use]
pub fn marker_contents(pid: u32, timestamp: &str, root: &Path) -> String {
    format!(
        "pid {pid} {timestamp} app={MARKER_APP} hwid={} root=\"{}\"\n",
        crate::ownership::OUR_HARDWARE_ID,
        root.display()
    )
}

/// True when a running marker already exists in `data_dir`.
#[must_use]
pub fn is_dirty(data_dir: &Path) -> bool {
    marker_path(data_dir).is_file()
}

/// Read the marker content, or `None` when it does not exist / cannot be read.
#[must_use]
pub fn read_marker(data_dir: &Path) -> Option<String> {
    fs::read_to_string(marker_path(data_dir)).ok()
}

/// Write a fresh marker containing the current pid, a UTC timestamp and the
/// ownership fields.
///
/// Returns the content that was written. The parent directory must already
/// exist, matching the Python `open(marker, "w")` behaviour.
pub fn write_marker(data_dir: &Path, root: &Path) -> io::Result<String> {
    let timestamp = dx_core::clock::format_log_timestamp(dx_core::clock::now_unix_ms());
    let content = marker_contents(std::process::id(), &timestamp, root);
    fs::write(marker_path(data_dir), content.as_bytes())?;
    Ok(content)
}

/// Remove the running marker. Missing marker counts as success.
#[must_use]
pub fn clear_marker(data_dir: &Path) -> bool {
    match fs::remove_file(marker_path(data_dir)) {
        Ok(()) => true,
        Err(err) if err.kind() == io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

/// Start-up check: write the running marker, and if one was already present,
/// clean up the leftovers of the previous unclean exit.
///
/// Mirrors `core.py:_check_last_run`. The marker is written before the dirty
/// test, so it belongs to the current run afterwards (and is kept). On a clean
/// start no display or device API is touched beyond writing the marker.
pub fn check_last_run(vdd: &Vdd, data_dir: &Path, log: &mut dyn FnMut(&str)) -> SelfHealReport {
    win32::set_dpi_aware();
    let dirty = is_dirty(data_dir);
    let mut notes: Vec<String> = Vec::new();
    let mut say = |msg: &str| {
        notes.push(msg.to_string());
        log(msg);
    };

    let marker_written = match write_marker(data_dir, vdd.root()) {
        Ok(_) => true,
        Err(err) => {
            say(&format!("写运行标记失败: {err}"));
            false
        }
    };
    if !dirty {
        return SelfHealReport {
            dirty: false,
            node_restart_attempted: false,
            node_restarted: false,
            release: None,
            notes,
            marker_written: Some(marker_written),
            marker_removed: None,
            ok: marker_written,
        };
    }

    say(DIRTY_LOG);
    let mut node_restarted = false;
    let mut node_restart_attempted = false;
    let status = vdd.status();
    if status.enabled == Some(true) && vdd.adapter().is_none() {
        say(RESTART_LOG);
        node_restart_attempted = true;
        let op = vdd.restart_device(&mut say);
        node_restarted = op.ok;
        if !op.ok {
            let detail = if !op.message.trim().is_empty() {
                op.message.trim().to_string()
            } else if let Some(code) = op.code {
                code.to_string()
            } else {
                "?".to_string()
            };
            say(&format!("重启虚拟显示器设备节点失败：{detail}"));
        }
    }
    let release = repair::release_display(vdd, true, false, &mut say);
    let mut ok = marker_written && release.ok;
    // A failed node restart can leave the node enabled even though release
    // found no adapter to disable (full mode only disables when our adapter is
    // present). Verify the end state instead of trusting the steps.
    let after = vdd.status();
    if after.enabled == Some(true) {
        ok = false;
        say("收拾后虚拟显示器仍然是启用状态，自愈没有完全成功。");
    }
    if ok {
        say(HEAL_DONE_LOG);
    } else {
        say("残留没能完全收拾干净，下次启动会再试。");
    }

    SelfHealReport {
        dirty: true,
        node_restart_attempted,
        node_restarted,
        release: Some(release),
        notes,
        marker_written: Some(marker_written),
        marker_removed: None,
        ok,
    }
}

/// Shutdown path: quickly release the virtual screen and disable the device
/// node, then remove the running marker when that succeeded.
///
/// Mirrors `core.py:prepare_power_off`: `fast` mode with the two-second budget.
/// When the release fails the marker is kept so the next start tries again.
pub fn prepare_power_off(vdd: &Vdd, data_dir: &Path, log: &mut dyn FnMut(&str)) -> SelfHealReport {
    let mut notes: Vec<String> = Vec::new();
    let mut say = |msg: &str| {
        notes.push(msg.to_string());
        log(msg);
    };

    let release = repair::release_display(vdd, true, true, &mut say);
    let mut marker_removed = None;
    let mut ok = release.ok;
    if release.ok {
        say(POWER_OFF_DONE_LOG);
        let removed = clear_marker(data_dir);
        marker_removed = Some(removed);
        if !removed {
            ok = false;
            say("运行标记没能删除，下次启动会再检查一遍。");
        }
    }

    SelfHealReport {
        dirty: false,
        node_restart_attempted: false,
        node_restarted: false,
        release: Some(release),
        notes,
        marker_written: None,
        marker_removed,
        ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let seq = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
            let name = format!("dx-selfheal-{tag}-{}-{seq}", std::process::id());
            // Prefer the OS temp directory; some sandboxed build environments deny
            // temp writes to binaries under `target/`, so fall back to the workspace
            // `target/` scratch tree like the xml tests do.
            let mut candidates = vec![std::env::temp_dir().join(&name)];
            if let Some(workspace) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
                candidates.push(
                    workspace
                        .join("target")
                        .join("dx-display-test-tmp")
                        .join(&name),
                );
            }
            for path in candidates {
                if fs::create_dir_all(&path).is_ok() {
                    return TempDir(path);
                }
            }
            panic!("could not create a temporary directory for the selfheal tests");
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn marker_path_and_contents() {
        assert_eq!(MARKER_NAME, ".dx-running");
        assert_eq!(
            marker_path(Path::new("C:/data")),
            PathBuf::from("C:/data").join(".dx-running")
        );
        let root = Path::new("C:/DroidExtend");
        assert_eq!(
            marker_contents(4242, "2026-12-17 22:00:00", root),
            format!(
                "pid 4242 2026-12-17 22:00:00 app=DroidExtend hwid={} root=\"C:/DroidExtend\"\n",
                crate::ownership::OUR_HARDWARE_ID
            )
        );
    }

    #[test]
    fn write_read_and_clear_marker_roundtrip() {
        let dir = TempDir::new("roundtrip");
        assert!(!is_dirty(dir.path()));
        assert_eq!(read_marker(dir.path()), None);

        let root = Path::new("C:/DroidExtend");
        let written = write_marker(dir.path(), root).unwrap();
        assert!(is_dirty(dir.path()));
        assert!(written.starts_with(&format!("pid {} ", std::process::id())));
        assert!(written.contains(" app=DroidExtend hwid=Root\\MttVDD root=\"C:/DroidExtend\""));
        assert!(written.ends_with('\n'));
        assert!(read_marker(dir.path()).unwrap().contains("app=DroidExtend"));
        assert_eq!(read_marker(dir.path()).as_deref(), Some(written.as_str()));

        assert!(clear_marker(dir.path()));
        assert!(!is_dirty(dir.path()));
        assert_eq!(read_marker(dir.path()), None);
    }

    #[test]
    fn clear_marker_missing_is_success() {
        let dir = TempDir::new("missing");
        assert!(clear_marker(dir.path()));
        assert!(!is_dirty(dir.path()));
    }

    #[test]
    fn check_last_run_on_clean_start_only_writes_the_marker() {
        let dir = TempDir::new("clean");
        let root = dir.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let vdd = Vdd::new(&root, dir.path());
        let mut lines: Vec<String> = Vec::new();
        let report = check_last_run(&vdd, dir.path(), &mut |line| lines.push(line.to_string()));

        assert!(!report.dirty);
        assert!(!report.node_restart_attempted);
        assert!(!report.node_restarted);
        assert_eq!(report.release, None);
        assert!(report.notes.is_empty());
        assert!(lines.is_empty());
        assert_eq!(report.marker_written, Some(true));
        assert_eq!(report.marker_removed, None);
        assert!(report.ok);
        assert!(is_dirty(dir.path()));
        let content = read_marker(dir.path()).unwrap();
        assert!(content.starts_with(&format!("pid {} ", std::process::id())));
        assert!(content.contains(&format!(
            " app=DroidExtend hwid={} root=\"",
            crate::ownership::OUR_HARDWARE_ID
        )));
        let rest = content.trim_end_matches('\n');
        let mut parts = rest.splitn(5, ' ');
        let pid = std::process::id().to_string();
        assert_eq!(parts.next(), Some("pid"));
        assert_eq!(parts.next(), Some(pid.as_str()));
        let date = parts.next().unwrap();
        assert_eq!(date.len(), 10);
        assert_eq!(date.matches('-').count(), 2);
        let time = parts.next().unwrap();
        assert_eq!(time.len(), 8);
        assert_eq!(time.matches(':').count(), 2);
        let tail = parts.next().unwrap();
        assert!(tail.starts_with("app=DroidExtend "));
        assert!(tail.ends_with(&format!("root=\"{}\"", dir.path().join("root").display())));
    }

    #[test]
    fn check_last_run_reports_marker_write_failure() {
        let dir = TempDir::new("clean-failure");
        let missing = dir.path().join("missing-data");
        let root = dir.path().join("root");
        let vdd = Vdd::new(&root, dir.path());
        let mut lines: Vec<String> = Vec::new();
        let report = check_last_run(&vdd, &missing, &mut |line| lines.push(line.to_string()));

        assert!(!report.dirty);
        assert!(!report.node_restart_attempted);
        assert!(!report.node_restarted);
        assert_eq!(report.release, None);
        assert_eq!(report.marker_written, Some(false));
        assert_eq!(report.marker_removed, None);
        assert!(!report.ok);
        assert!(report
            .notes
            .iter()
            .any(|line| line.contains("写运行标记失败")));
        assert!(lines.iter().any(|line| line.contains("写运行标记失败")));
        assert!(!missing.exists());
    }
}
