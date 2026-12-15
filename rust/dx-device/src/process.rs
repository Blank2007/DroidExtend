//! Real subprocess transport with bounded timeout, cancellation and cleanup.
//!
//! Output is captured through a unique temporary file instead of pipes, so a
//! chatty child can never deadlock on a full pipe buffer and killing a child
//! never blocks on an unbounded read. Child processes are created without a
//! console window (`CREATE_NO_WINDOW`) and inherit `TMP`/`TEMP` pointing at a
//! writable directory so the adb daemon can create its `adb.log`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dx_core::{DxError, Result};

use crate::transport::{AdbCommand, AdbOutput, AdbTransport, CancelToken};

/// Poll interval for child completion, cancellation and deadline checks.
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Upper bound on waiting for a terminated child to be reaped.
const KILL_GRACE: Duration = Duration::from_secs(2);
/// Maximum output kept from one command (16 MiB).
const MAX_OUTPUT_BYTES: u64 = 16 * 1024 * 1024;
/// Marker appended after truncated output.
const TRUNCATION_MARKER: &str = "\n[output truncated at 16 MiB]\n";
/// `CREATE_NO_WINDOW` process creation flag on Windows.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Production transport that runs adb as a real child process.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessTransport;

impl ProcessTransport {
    /// Create a new process transport.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl AdbTransport for ProcessTransport {
    fn run(&self, cmd: &AdbCommand, cancel: &CancelToken) -> Result<AdbOutput> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let work_dir = select_work_dir(cmd.temp_dir.as_deref()).ok_or_else(|| {
            DxError::io(
                "cannot prepare a writable temp directory for adb",
                io::Error::other("no writable temp directory"),
            )
        })?;
        let (capture_path, capture_file) = create_capture_file(&work_dir).map_err(|err| {
            DxError::io(
                format!(
                    "cannot create adb output capture file in {}",
                    work_dir.display()
                ),
                err,
            )
        })?;
        let _guard = CaptureGuard {
            path: capture_path.clone(),
        };
        let stderr_file = capture_file
            .try_clone()
            .map_err(|err| DxError::io("cannot duplicate adb output capture handle", err))?;
        let deadline = Instant::now() + cmd.timeout;
        let mut child = spawn_child(cmd, &work_dir, capture_file, stderr_file)
            .map_err(|err| DxError::io(format!("cannot spawn {}", cmd.program.display()), err))?;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(err) => {
                    terminate_tree(&mut child);
                    return Err(DxError::io(
                        format!("cannot poll {}", cmd.program.display()),
                        err,
                    ));
                }
            }
            if cancel.is_cancelled() {
                terminate_tree(&mut child);
                return Err(DxError::cancelled());
            }
            let now = Instant::now();
            if now >= deadline {
                terminate_tree(&mut child);
                return Err(DxError::timeout("adb", cmd.timeout.as_millis() as u64));
            }
            std::thread::sleep((deadline - now).min(POLL_INTERVAL));
        };
        let text = read_capture(&capture_path).map_err(|err| {
            DxError::io(
                format!("cannot read adb output capture {}", capture_path.display()),
                err,
            )
        })?;
        Ok(AdbOutput {
            code: status.code(),
            text,
        })
    }
}

/// Deletes the capture file when the command ends, whatever the outcome.
struct CaptureGuard {
    path: PathBuf,
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        if fs::remove_file(&self.path).is_err() {
            // The child may still be closing the inherited handle; retry once.
            std::thread::sleep(Duration::from_millis(10));
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn next_id() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

fn unique_name(prefix: &str, suffix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{prefix}-{}-{}-{nanos}{suffix}",
        std::process::id(),
        next_id()
    )
}

fn ensure_writable_dir(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(unique_name("dx-adb-probe", ".tmp"));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn select_work_dir(preferred: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = preferred {
        candidates.push(dir.to_path_buf());
    }
    candidates.push(std::env::temp_dir());
    candidates.into_iter().find(|dir| ensure_writable_dir(dir))
}

fn create_capture_file(dir: &Path) -> io::Result<(PathBuf, File)> {
    let mut last_err = None;
    for _ in 0..8 {
        let path = dir.join(unique_name("dx-adb", ".log"));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => last_err = Some(err),
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        io::Error::new(
            ErrorKind::AlreadyExists,
            "cannot allocate a unique adb capture file",
        )
    }))
}

fn spawn_child(cmd: &AdbCommand, work_dir: &Path, stdout: File, stderr: File) -> io::Result<Child> {
    let mut command = Command::new(&cmd.program);
    command.args(&cmd.args);
    command.stdin(Stdio::null());
    command.stdout(Stdio::from(stdout));
    command.stderr(Stdio::from(stderr));
    command.env("TMP", work_dir);
    command.env("TEMP", work_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

fn read_capture(path: &Path) -> io::Result<String> {
    let file = File::open(path)?;
    let mut buffer = Vec::new();
    let mut reader = BufReader::new(file).take(MAX_OUTPUT_BYTES + 1);
    reader.read_to_end(&mut buffer)?;
    let truncated = buffer.len() as u64 > MAX_OUTPUT_BYTES;
    if truncated {
        buffer.truncate(MAX_OUTPUT_BYTES as usize);
    }
    let mut text = String::from_utf8_lossy(&buffer).into_owned();
    if truncated {
        text.push_str(TRUNCATION_MARKER);
    }
    Ok(text)
}

/// Kills the child and, on Windows, its whole process tree, then reaps it with
/// a bounded wait so a stuck child can never hang the caller.
fn terminate_tree(child: &mut Child) {
    let deadline = Instant::now() + KILL_GRACE;
    #[cfg(windows)]
    {
        let _ = run_taskkill(child.id(), deadline);
    }
    let _ = child.kill();
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => {
                if Instant::now() >= deadline {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(windows)]
fn run_taskkill(pid: u32, deadline: Instant) -> bool {
    use std::os::windows::process::CommandExt;
    let pid_arg = pid.to_string();
    let mut command = Command::new("taskkill");
    command.args(["/F", "/T", "/PID", pid_arg.as_str()]);
    command.stdin(Stdio::null());
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());
    command.creation_flags(CREATE_NO_WINDOW);
    let mut killer = match command.spawn() {
        Ok(child) => child,
        Err(_) => return false,
    };
    loop {
        match killer.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = killer.kill();
                    let _ = killer.wait();
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(unique_name(&format!("dx-proc-test-{tag}"), ""));
            fs::create_dir_all(&path).expect("create test temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, bytes).expect("write file");
    }

    #[test]
    fn read_capture_caps_output_at_16_mib() {
        let dir = TempDir::new("cap");
        let path = dir.path().join("big.log");
        let size = MAX_OUTPUT_BYTES as usize + 1024;
        let mut bytes = vec![b'a'; size];
        bytes[size - 1] = b'z';
        write_file(&path, &bytes);
        let text = read_capture(&path).expect("read capture");
        assert!(text.ends_with(TRUNCATION_MARKER));
        let body = &text[..text.len() - TRUNCATION_MARKER.len()];
        assert_eq!(body.len(), MAX_OUTPUT_BYTES as usize);
        assert!(body.bytes().all(|b| b == b'a'));
    }

    #[test]
    fn read_capture_decodes_lossily_without_stripping_ansi() {
        let dir = TempDir::new("lossy");
        let path = dir.path().join("bytes.log");
        write_file(&path, b"ok\xff\xfe\x1b[31mred\x1b[0m\r\n");
        let text = read_capture(&path).expect("read capture");
        assert_eq!(text, "ok\u{FFFD}\u{FFFD}\u{1b}[31mred\u{1b}[0m\r\n");
    }

    #[test]
    fn select_work_dir_falls_back_to_env_temp_when_preferred_is_a_file() {
        let dir = TempDir::new("select");
        let blocker = dir.path().join("blocked");
        write_file(&blocker, b"not a directory");
        let selected = select_work_dir(Some(&blocker)).expect("fallback dir");
        assert_eq!(selected, std::env::temp_dir());
        assert!(select_work_dir(Some(dir.path())).is_some());
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::ffi::OsString;
    use std::sync::Arc;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(unique_name(&format!("dx-proc-win-{tag}"), ""));
            fs::create_dir_all(&path).expect("create test temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn entries(&self) -> Vec<PathBuf> {
            fs::read_dir(&self.path)
                .expect("read test temp dir")
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .collect()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn cmd_program() -> PathBuf {
        std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("cmd.exe"))
    }

    fn cmd_command(args: &[&str], timeout_ms: u64, temp_dir: Option<&Path>) -> AdbCommand {
        AdbCommand {
            program: cmd_program(),
            args: args.iter().map(OsString::from).collect(),
            timeout: Duration::from_millis(timeout_ms),
            temp_dir: temp_dir.map(Path::to_path_buf),
        }
    }

    #[test]
    fn captures_output_and_exit_code_and_cleans_up() {
        let dir = TempDir::new("echo");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let out = transport
            .run(
                &cmd_command(&["/C", "echo", "hello"], 10_000, Some(dir.path())),
                &token,
            )
            .expect("run echo");
        assert_eq!(out.code, Some(0));
        assert_eq!(out.text, "hello\r\n");
        let out = transport
            .run(
                &cmd_command(&["/C", "exit", "/b", "7"], 10_000, Some(dir.path())),
                &token,
            )
            .expect("run exit");
        assert_eq!(out.code, Some(7));
        assert_eq!(out.text, "");
        assert!(dir.entries().is_empty(), "capture files must be cleaned up");
    }

    #[test]
    fn merges_stdout_and_stderr() {
        let dir = TempDir::new("merge");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let out = transport
            .run(
                &cmd_command(
                    &["/C", "echo out & echo err 1>&2"],
                    10_000,
                    Some(dir.path()),
                ),
                &token,
            )
            .expect("run merge");
        assert_eq!(out.code, Some(0));
        assert!(out.text.contains("out"), "missing stdout: {:?}", out.text);
        assert!(out.text.contains("err"), "missing stderr: {:?}", out.text);
        assert!(dir.entries().is_empty());
    }

    #[test]
    fn sets_tmp_and_temp_to_the_work_dir() {
        let dir = TempDir::new("env");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let expected = dir.path().display().to_string().to_ascii_lowercase();
        for var in ["%TEMP%", "%TMP%"] {
            let out = transport
                .run(
                    &cmd_command(&["/C", "echo", var], 10_000, Some(dir.path())),
                    &token,
                )
                .expect("run env");
            assert_eq!(out.code, Some(0), "{var}: {:?}", out.text);
            assert_eq!(out.text.trim().to_ascii_lowercase(), expected, "{var}");
        }
        assert!(dir.entries().is_empty());
    }

    #[test]
    fn large_output_is_capped_and_cleaned_up() {
        let dir = TempDir::new("large");
        let big = dir.path().join("big.txt");
        let payload = vec![b'a'; MAX_OUTPUT_BYTES as usize + 1024];
        fs::write(&big, &payload).expect("write big file");
        drop(payload);
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let big_arg = big.to_string_lossy().into_owned();
        let out = transport
            .run(
                &cmd_command(&["/C", "type", big_arg.as_str()], 30_000, Some(dir.path())),
                &token,
            )
            .expect("run type");
        assert_eq!(out.code, Some(0));
        assert!(out.text.ends_with(TRUNCATION_MARKER));
        let body = &out.text[..out.text.len() - TRUNCATION_MARKER.len()];
        assert_eq!(body.len(), MAX_OUTPUT_BYTES as usize);
        assert!(body.bytes().all(|b| b == b'a'));
        fs::remove_file(&big).expect("remove big file");
        assert!(dir.entries().is_empty(), "capture files must be cleaned up");
    }

    #[test]
    fn timeout_kills_child_and_cleans_up() {
        let dir = TempDir::new("timeout");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let started = Instant::now();
        let err = transport
            .run(
                &cmd_command(
                    &["/C", "ping", "-n", "30", "127.0.0.1"],
                    300,
                    Some(dir.path()),
                ),
                &token,
            )
            .expect_err("timeout");
        let elapsed = started.elapsed();
        assert!(matches!(
            err,
            DxError::Timeout {
                what: "adb",
                ms: 300
            }
        ));
        assert!(
            elapsed >= Duration::from_millis(250),
            "too fast: {elapsed:?}"
        );
        assert!(elapsed < Duration::from_secs(6), "too slow: {elapsed:?}");
        assert!(dir.entries().is_empty(), "capture files must be cleaned up");
    }

    #[test]
    fn cancel_kills_child_and_cleans_up() {
        let dir = TempDir::new("cancel");
        let dir_path = dir.path().to_path_buf();
        let transport = Arc::new(ProcessTransport::new());
        let token = CancelToken::new();
        let worker_token = token.clone();
        let handle = std::thread::spawn(move || {
            let cmd = cmd_command(
                &["/C", "ping", "-n", "30", "127.0.0.1"],
                30_000,
                Some(&dir_path),
            );
            transport.run(&cmd, &worker_token)
        });
        std::thread::sleep(Duration::from_millis(200));
        let started = Instant::now();
        token.cancel();
        let err = handle.join().expect("join worker").expect_err("cancelled");
        let elapsed = started.elapsed();
        assert!(matches!(err, DxError::Cancelled), "unexpected error: {err}");
        assert!(elapsed < Duration::from_secs(6), "slow cancel: {elapsed:?}");
        assert!(dir.entries().is_empty(), "capture files must be cleaned up");
    }

    #[test]
    fn spawn_failure_returns_io_error_and_cleans_up() {
        let dir = TempDir::new("spawn-fail");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let command = AdbCommand {
            program: dir.path().join("does-not-exist-adb.exe"),
            args: Vec::new(),
            timeout: Duration::from_secs(5),
            temp_dir: Some(dir.path().to_path_buf()),
        };
        let err = transport.run(&command, &token).expect_err("spawn failure");
        assert!(matches!(err, DxError::Io { .. }), "unexpected error: {err}");
        assert!(dir.entries().is_empty(), "capture files must be cleaned up");
    }

    #[test]
    fn pre_cancelled_token_returns_cancelled_without_creating_files() {
        let dir = TempDir::new("pre-cancel");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        token.cancel();
        let err = transport
            .run(
                &cmd_command(&["/C", "echo", "nope"], 5_000, Some(dir.path())),
                &token,
            )
            .expect_err("cancelled");
        assert!(matches!(err, DxError::Cancelled));
        assert!(dir.entries().is_empty());
    }

    #[test]
    fn unwritable_preferred_dir_falls_back_to_env_temp() {
        let dir = TempDir::new("fallback");
        let blocker = dir.path().join("blocked");
        fs::write(&blocker, b"not a directory").expect("write blocker");
        let transport = ProcessTransport::new();
        let token = CancelToken::new();
        let out = transport
            .run(
                &cmd_command(&["/C", "echo", "hi"], 10_000, Some(&blocker)),
                &token,
            )
            .expect("run with fallback");
        assert_eq!(out.code, Some(0));
        assert_eq!(out.text, "hi\r\n");
    }
}
