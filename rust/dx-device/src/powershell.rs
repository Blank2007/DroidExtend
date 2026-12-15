//! PowerShell discovery and script execution with timeout, kill and cancel.
//!
//! Legacy `host/ps.py` probed four PowerShell candidates once per process and
//! cached the first one that answered `$PSVersionTable.PSVersion.Major`;
//! `host/adb.py::_powershell` ran diagnostic scripts with a 30 s timeout but
//! never terminated a hung child (known issue M12). This module keeps the
//! candidate order, probe script and 12 s probe budget, merges stderr into
//! stdout, decodes UTF-8 lossily and returns `Ok(String::new())` on any
//! failure, while the new runner starts with no window, kills and reaps the
//! child on timeout or cancellation, and reports cancellation as
//! [`dx_core::DxError::Cancelled`].

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::{DxError, Result};

use crate::transport::CancelToken;

/// Script used to probe whether a PowerShell candidate is usable.
pub const PROBE_SCRIPT: &str = "$PSVersionTable.PSVersion.Major";

/// Timeout budget for probing one PowerShell candidate (legacy `ps.py` used 12 s).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(12);

/// Default timeout for diagnostic scripts (legacy `adb.py::_powershell` used 30 s).
pub const DEFAULT_SCRIPT_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum number of captured output bytes read back from a child process.
const MAX_CAPTURE_BYTES: u64 = 16 * 1024 * 1024;
/// Poll interval while waiting for a child process.
const POLL_INTERVAL: Duration = Duration::from_millis(15);
/// `CREATE_NO_WINDOW` process creation flag on Windows.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Something that can run a PowerShell script on behalf of diagnostics.
///
/// Implementations must honour cancellation: a cancelled token yields
/// [`DxError::Cancelled`] so callers can abort a report instead of treating
/// cancellation as an empty script result.
pub trait ScriptRunner: Send + Sync {
    /// Run `script` for at most `timeout` and return its merged output.
    ///
    /// Non-cancellation failures are reported as `Ok(String::new())`;
    /// cancellation is [`DxError::Cancelled`].
    fn run_script(&self, script: &str, timeout: Duration, cancel: &CancelToken) -> Result<String>;
}

/// Real PowerShell runner backed by the discovered executable.
#[derive(Debug, Clone)]
pub struct PowerShellRunner {
    path: Option<PathBuf>,
}

impl PowerShellRunner {
    /// Create a runner using the process-wide cached PowerShell probe.
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: Self::powershell_path(),
        }
    }

    /// Create a runner from the environment; identical to [`Self::new`] and
    /// kept for symmetry with legacy call sites.
    #[must_use]
    pub fn from_env() -> Self {
        Self::new()
    }

    /// Return the cached path of the first working PowerShell candidate.
    ///
    /// Probing mirrors `host/ps.py`: the four candidates are tried in fixed
    /// order, each with the probe script, a 12 s timeout and a hidden window;
    /// the first candidate exiting successfully with non-empty trimmed output
    /// wins. The result is cached for the lifetime of the process.
    #[must_use]
    pub fn powershell_path() -> Option<PathBuf> {
        static CACHED: OnceLock<Option<PathBuf>> = OnceLock::new();
        CACHED.get_or_init(discover_powershell).clone()
    }

    /// Resolved PowerShell executable, or `None` when no candidate worked.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl Default for PowerShellRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptRunner for PowerShellRunner {
    fn run_script(&self, script: &str, timeout: Duration, cancel: &CancelToken) -> Result<String> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let Some(exe) = self.path.as_deref() else {
            return Ok(String::new());
        };
        match capture_process(exe, script, timeout, Some(cancel), true) {
            Ok(outcome) => Ok(outcome.text),
            Err(ProcessError::Cancelled) => Err(DxError::cancelled()),
            Err(ProcessError::Failed) => Ok(String::new()),
        }
    }
}

/// In-memory script runner for tests: pops queued replies in order and records
/// every executed script.
#[derive(Default)]
pub struct FakeScriptRunner {
    replies: Mutex<VecDeque<String>>,
    calls: Mutex<Vec<String>>,
}

impl FakeScriptRunner {
    /// Create a runner that returns `replies` in order.
    #[must_use]
    pub fn new(replies: Vec<String>) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Append one reply to the queue.
    pub fn push(&self, reply: impl Into<String>) {
        lock_or_recover(&self.replies).push_back(reply.into());
    }

    /// Scripts executed so far, in call order.
    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        lock_or_recover(&self.calls).clone()
    }
}

impl ScriptRunner for FakeScriptRunner {
    fn run_script(&self, script: &str, _timeout: Duration, cancel: &CancelToken) -> Result<String> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        lock_or_recover(&self.calls).push(script.to_string());
        let reply = lock_or_recover(&self.replies)
            .pop_front()
            .unwrap_or_default();
        Ok(reply)
    }
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Candidate executables in legacy `ps.py` order.
///
/// The first entry is an absolute path under the Windows directory and is
/// skipped without spawning when it does not exist; the remaining three are
/// looked up through `PATH`.
fn candidate_programs() -> Vec<PathBuf> {
    let root = std::env::var_os("SystemRoot")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| OsString::from(r"C:\Windows"));
    candidate_programs_from(Path::new(&root))
}

fn candidate_programs_from(windows_root: &Path) -> Vec<PathBuf> {
    vec![
        windows_root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe"),
        PathBuf::from("powershell.exe"),
        PathBuf::from("pwsh.exe"),
        PathBuf::from("pwsh"),
    ]
}

fn discover_powershell() -> Option<PathBuf> {
    for candidate in candidate_programs() {
        if let Some(version) = probe_candidate(&candidate) {
            if !version.is_empty() {
                return Some(candidate);
            }
        }
    }
    None
}

fn probe_candidate(exe: &Path) -> Option<String> {
    if exe.is_absolute() && !exe.exists() {
        return None;
    }
    let outcome = capture_process(exe, PROBE_SCRIPT, PROBE_TIMEOUT, None, false).ok()?;
    if !outcome.status.success() {
        return None;
    }
    let version = outcome.text.trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

struct CaptureOutcome {
    status: ExitStatus,
    text: String,
}

enum ProcessError {
    Cancelled,
    Failed,
}

/// Spawn `exe -NoProfile -NonInteractive -Command <script>`, redirect its
/// output into a unique temporary capture file and wait until it exits,
/// times out or is cancelled.
///
/// On timeout or cancellation the child is killed and reaped. Every failure
/// other than cancellation collapses into [`ProcessError::Failed`]; the caller
/// turns that into an empty string (or skips the candidate during probing).
fn capture_process(
    exe: &Path,
    script: &str,
    timeout: Duration,
    cancel: Option<&CancelToken>,
    merge_stderr: bool,
) -> std::result::Result<CaptureOutcome, ProcessError> {
    let (capture_path, capture_file) = create_capture_file().map_err(|_| ProcessError::Failed)?;
    let _guard = CaptureGuard {
        path: capture_path.clone(),
    };
    let stderr_handle = if merge_stderr {
        Some(capture_file.try_clone().map_err(|_| ProcessError::Failed)?)
    } else {
        None
    };
    let mut command = Command::new(exe);
    command
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-Command")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::from(capture_file));
    if let Some(handle) = stderr_handle {
        command.stderr(Stdio::from(handle));
    } else {
        command.stderr(Stdio::null());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|_| ProcessError::Failed)?;
    let start = Instant::now();
    let status = loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            terminate(&mut child);
            return Err(ProcessError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(_) => {
                terminate(&mut child);
                return Err(ProcessError::Failed);
            }
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            terminate(&mut child);
            return Err(ProcessError::Failed);
        }
        let remaining = timeout - elapsed;
        thread::sleep(POLL_INTERVAL.min(remaining));
    };
    let text = read_capture(&capture_path);
    Ok(CaptureOutcome { status, text })
}

fn terminate(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn read_capture(path: &Path) -> String {
    let Ok(file) = File::open(path) else {
        return String::new();
    };
    let mut bytes = Vec::new();
    if file
        .take(MAX_CAPTURE_BYTES)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

struct CaptureGuard {
    path: PathBuf,
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn create_capture_file() -> io::Result<(PathBuf, File)> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..32 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("dx-ps-{pid}-{id}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a unique PowerShell capture file",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cancelled_token() -> CancelToken {
        let token = CancelToken::new();
        token.cancel();
        token
    }

    #[test]
    fn candidate_order_matches_legacy_ps_py() {
        let candidates = candidate_programs_from(Path::new(r"C:\Windows"));
        assert_eq!(
            candidates,
            vec![
                PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
                PathBuf::from("powershell.exe"),
                PathBuf::from("pwsh.exe"),
                PathBuf::from("pwsh"),
            ]
        );
        assert!(candidates[0].is_absolute());
        assert!(candidates[1..].iter().all(|path| !path.is_absolute()));
    }

    #[test]
    fn candidate_root_is_joined_not_hardcoded() {
        let candidates = candidate_programs_from(Path::new(r"D:\WinNT"));
        assert_eq!(
            candidates[0],
            PathBuf::from(r"D:\WinNT\System32\WindowsPowerShell\v1.0\powershell.exe")
        );
        assert_eq!(candidates.len(), 4);
    }

    #[test]
    fn probe_and_timeout_constants_match_legacy() {
        assert_eq!(PROBE_SCRIPT, "$PSVersionTable.PSVersion.Major");
        assert_eq!(PROBE_TIMEOUT, Duration::from_secs(12));
        assert_eq!(DEFAULT_SCRIPT_TIMEOUT, Duration::from_secs(30));
    }

    #[test]
    fn runner_without_path_returns_empty_output() {
        let runner = PowerShellRunner { path: None };
        assert!(runner.path().is_none());
        let token = CancelToken::new();
        let output = runner
            .run_script("Get-Date", DEFAULT_SCRIPT_TIMEOUT, &token)
            .expect("missing PowerShell is not an error");
        assert!(output.is_empty());
    }

    #[test]
    fn runner_without_path_still_reports_cancellation() {
        let runner = PowerShellRunner { path: None };
        let token = cancelled_token();
        let err = runner
            .run_script("Get-Date", DEFAULT_SCRIPT_TIMEOUT, &token)
            .expect_err("cancelled token must fail");
        assert!(matches!(err, DxError::Cancelled));
    }

    #[test]
    fn runner_path_accessor_returns_configured_path() {
        let runner = PowerShellRunner {
            path: Some(PathBuf::from(r"C:\pwsh.exe")),
        };
        assert_eq!(runner.path(), Some(Path::new(r"C:\pwsh.exe")));
    }

    #[test]
    fn fake_runner_pops_replies_in_order_and_records_calls() {
        let runner = FakeScriptRunner::new(vec!["first".into(), "second".into()]);
        runner.push("third");
        let token = CancelToken::new();
        assert_eq!(
            runner
                .run_script("script-a", DEFAULT_SCRIPT_TIMEOUT, &token)
                .unwrap(),
            "first"
        );
        assert_eq!(
            runner
                .run_script("script-b", DEFAULT_SCRIPT_TIMEOUT, &token)
                .unwrap(),
            "second"
        );
        assert_eq!(
            runner
                .run_script("script-c", DEFAULT_SCRIPT_TIMEOUT, &token)
                .unwrap(),
            "third"
        );
        assert_eq!(
            runner
                .run_script("script-d", DEFAULT_SCRIPT_TIMEOUT, &token)
                .unwrap(),
            ""
        );
        assert_eq!(
            runner.calls(),
            vec!["script-a", "script-b", "script-c", "script-d"]
        );
    }

    #[test]
    fn fake_runner_default_is_empty() {
        let runner = FakeScriptRunner::default();
        let token = CancelToken::new();
        assert_eq!(
            runner
                .run_script("anything", DEFAULT_SCRIPT_TIMEOUT, &token)
                .unwrap(),
            ""
        );
        assert_eq!(runner.calls(), vec!["anything"]);
    }

    #[test]
    fn fake_runner_checks_cancel_before_recording() {
        let runner = FakeScriptRunner::new(vec!["unused".into()]);
        let token = cancelled_token();
        let err = runner
            .run_script("script-a", DEFAULT_SCRIPT_TIMEOUT, &token)
            .expect_err("cancelled token must fail");
        assert!(matches!(err, DxError::Cancelled));
        assert!(runner.calls().is_empty());
        let fresh = CancelToken::new();
        assert_eq!(
            runner
                .run_script("script-b", DEFAULT_SCRIPT_TIMEOUT, &fresh)
                .unwrap(),
            "unused"
        );
    }

    #[test]
    fn capture_file_names_are_unique_and_removed_by_guard() {
        let (path_a, file_a) = create_capture_file().expect("create first capture");
        let (path_b, file_b) = create_capture_file().expect("create second capture");
        assert_ne!(path_a, path_b);
        drop(file_a);
        drop(file_b);
        assert!(path_a.exists());
        {
            let _guard = CaptureGuard {
                path: path_a.clone(),
            };
        }
        assert!(!path_a.exists());
        let _ = fs::remove_file(&path_b);
    }

    #[test]
    fn capture_process_failure_for_missing_executable_is_failed() {
        let result = capture_process(
            Path::new("definitely-not-a-real-powershell-binary-dx"),
            PROBE_SCRIPT,
            Duration::from_millis(200),
            None,
            true,
        );
        assert!(matches!(result, Err(ProcessError::Failed)));
    }
}
