//! High-level adb wrapper: fixed command table, timeouts and version parsing.
//!
//! Every device-scoped method validates the serial and prepends `-s <serial>`
//! to the argument list. Timeouts follow the legacy `host/adb.py` table exactly;
//! a non-zero exit code is never turned into an error by [`Adb::run`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dx_core::paths::PathResolver;
use dx_core::{DxError, Result};

use crate::locator::{default_temp_dir, locate_adb};
use crate::process::ProcessTransport;
use crate::transport::{AdbCommand, AdbOutput, AdbTransport, CancelToken};
use crate::DEFAULT_TIMEOUT;

/// Timeout of `adb version`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
/// Timeout of `adb start-server`.
const START_SERVER_TIMEOUT: Duration = Duration::from_secs(25);
/// Timeout of `adb kill-server`.
const KILL_SERVER_TIMEOUT: Duration = Duration::from_secs(10);
/// Default timeout of `adb wait-for-device`.
const WAIT_FOR_DEVICE_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout of `adb reverse tcp:<remote> tcp:<local>`.
const REVERSE_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout of `adb reverse --list` and `adb reverse --remove`.
const REVERSE_QUERY_TIMEOUT: Duration = Duration::from_secs(15);
/// Timeout of `adb shell am force-stop <package>`.
const FORCE_STOP_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout of `adb shell am start -n <component>`.
const START_APP_TIMEOUT: Duration = Duration::from_secs(25);

/// Configuration for locating adb and the scratch directories it needs.
#[derive(Debug, Clone)]
pub struct AdbConfig {
    /// Explicit adb path; used verbatim when set (existence is not checked).
    pub adb_path: Option<PathBuf>,
    /// Application root used for `tools/tmp`, APK lookup and diagnostics.
    pub root: PathBuf,
    /// `PATH` value used for adb lookup; `None` reads the process `PATH`.
    pub path_env: Option<OsString>,
    /// Scratch directory for adb; defaults to `<root>/tools/tmp`.
    pub temp_dir: Option<PathBuf>,
    /// Reserved directory for optional diagnostic capture output; the stage 2
    /// transport always deletes its capture file after each command.
    pub capture_dir: Option<PathBuf>,
    /// Default timeout for callers that do not pass an explicit one.
    pub default_timeout: Duration,
}

impl AdbConfig {
    /// Build a configuration rooted at `root` with default settings.
    #[must_use]
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self {
            adb_path: None,
            root: root.into(),
            path_env: None,
            temp_dir: None,
            capture_dir: None,
            default_timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Build a configuration whose root is the resolver root.
    #[must_use]
    pub fn from_path_resolver(resolver: &PathResolver) -> Self {
        Self::from_root(resolver.root().to_path_buf())
    }

    /// Set an explicit adb path.
    #[must_use]
    pub fn with_adb_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.adb_path = Some(path.into());
        self
    }

    /// Resolve the adb executable: explicit path, else the locator order.
    #[must_use]
    pub fn resolved_adb_path(&self) -> Option<PathBuf> {
        self.adb_path
            .clone()
            .or_else(|| locate_adb(&self.root, self.path_env.as_deref()))
    }

    /// Resolve the scratch directory: `temp_dir`, else `<root>/tools/tmp`.
    #[must_use]
    pub fn resolved_temp_dir(&self) -> PathBuf {
        self.temp_dir
            .clone()
            .unwrap_or_else(|| default_temp_dir(&self.root))
    }
}

/// High-level adb facade bound to one executable and transport.
pub struct Adb {
    transport: Arc<dyn AdbTransport>,
    exe: PathBuf,
    config: AdbConfig,
}

impl std::fmt::Debug for Adb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adb")
            .field("exe", &self.exe)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Adb {
    /// Create an adb facade backed by [`ProcessTransport`].
    ///
    /// Returns `DxError::Adb` with `code: None` and an `adb not found ...`
    /// message when no adb executable can be located.
    pub fn new(config: AdbConfig) -> Result<Self> {
        let exe = config.resolved_adb_path().ok_or_else(|| {
            DxError::adb(
                None,
                format!(
                    "adb not found (checked tools/platform-tools/adb.exe, PATH, tools/sdk/platform-tools/adb.exe under {})",
                    config.root.display()
                ),
            )
        })?;
        Ok(Self {
            transport: Arc::new(ProcessTransport::new()),
            exe,
            config,
        })
    }

    /// Create an adb facade with an injected transport (tests and CLI).
    #[must_use]
    pub fn with_transport(
        transport: Arc<dyn AdbTransport>,
        exe: PathBuf,
        config: AdbConfig,
    ) -> Self {
        Self {
            transport,
            exe,
            config,
        }
    }

    /// Resolved adb executable path.
    #[must_use]
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Effective configuration.
    #[must_use]
    pub fn config(&self) -> &AdbConfig {
        &self.config
    }

    /// Run a global adb command without `-s <serial>`.
    pub fn run_raw(
        &self,
        args: Vec<OsString>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        let command = AdbCommand {
            program: self.exe.clone(),
            args,
            timeout,
            temp_dir: Some(self.config.resolved_temp_dir()),
        };
        self.transport.run(&command, cancel)
    }

    /// Run an adb command for `serial`, prepending `-s <serial>`.
    ///
    /// An empty or whitespace-only serial is rejected with
    /// [`DxError::InvalidInput`] before any process is started.
    pub fn run(
        &self,
        serial: &str,
        args: Vec<OsString>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        let serial = validate_serial(serial)?;
        let mut full = Vec::with_capacity(args.len() + 2);
        full.push(OsString::from("-s"));
        full.push(OsString::from(serial));
        full.extend(args);
        self.run_raw(full, timeout, cancel)
    }

    /// Return the adb version string, or `"?"` on any failure.
    ///
    /// Timeout: 10s. Successful output is parsed by [`parse_adb_version`].
    #[must_use]
    pub fn version(&self, cancel: &CancelToken) -> String {
        match self.run_raw(vec![OsString::from("version")], VERSION_TIMEOUT, cancel) {
            Ok(out) => parse_adb_version(&out.text),
            Err(_) => "?".to_string(),
        }
    }

    /// Start the adb server (`start-server`, 25s).
    pub fn start_server(&self, cancel: &CancelToken) -> Result<AdbOutput> {
        self.run_raw(
            vec![OsString::from("start-server")],
            START_SERVER_TIMEOUT,
            cancel,
        )
    }

    /// Stop the adb server (`kill-server`, 10s).
    ///
    /// Never called automatically; exposed for explicit user actions and
    /// tests.
    pub fn kill_server(&self, cancel: &CancelToken) -> Result<AdbOutput> {
        self.run_raw(
            vec![OsString::from("kill-server")],
            KILL_SERVER_TIMEOUT,
            cancel,
        )
    }

    /// Wait until `serial` is online (`wait-for-device`).
    ///
    /// Uses 20s when `timeout` is `None`. Returns `Ok(true)` when the exit
    /// code is zero and `Ok(false)` for any other exit code.
    pub fn wait_for_device(
        &self,
        serial: &str,
        timeout: Option<Duration>,
        cancel: &CancelToken,
    ) -> Result<bool> {
        let out = self.run(
            serial,
            vec![OsString::from("wait-for-device")],
            timeout.unwrap_or(WAIT_FOR_DEVICE_TIMEOUT),
            cancel,
        )?;
        Ok(out.code == Some(0))
    }

    /// Run one shell script string: `-s <serial> shell <script>`.
    ///
    /// The script is passed as a single argument and never split or passed
    /// through a host shell.
    pub fn shell_one(
        &self,
        serial: &str,
        script: &str,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![OsString::from("shell"), OsString::from(script)],
            timeout,
            cancel,
        )
    }

    /// Run `-s <serial> shell <args...>` with pre-split arguments.
    pub fn shell_args(
        &self,
        serial: &str,
        args: Vec<OsString>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        let mut full = Vec::with_capacity(args.len() + 1);
        full.push(OsString::from("shell"));
        full.extend(args);
        self.run(serial, full, timeout, cancel)
    }

    /// Create a reverse tunnel `tcp:<remote>` -> `tcp:<local>` (20s).
    pub fn reverse(
        &self,
        serial: &str,
        remote: u16,
        local: u16,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![
                OsString::from("reverse"),
                OsString::from(format!("tcp:{remote}")),
                OsString::from(format!("tcp:{local}")),
            ],
            REVERSE_TIMEOUT,
            cancel,
        )
    }

    /// List reverse tunnels (`reverse --list`, 15s).
    pub fn reverse_list(&self, serial: &str, cancel: &CancelToken) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![OsString::from("reverse"), OsString::from("--list")],
            REVERSE_QUERY_TIMEOUT,
            cancel,
        )
    }

    /// Remove one own reverse tunnel (`reverse --remove tcp:<remote>`, 15s).
    pub fn reverse_remove(
        &self,
        serial: &str,
        remote: u16,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![
                OsString::from("reverse"),
                OsString::from("--remove"),
                OsString::from(format!("tcp:{remote}")),
            ],
            REVERSE_QUERY_TIMEOUT,
            cancel,
        )
    }

    /// Remove every reverse tunnel (`reverse --remove-all`, 15s).
    ///
    /// Compatibility and test use only: this clears tunnels owned by other
    /// tools (legacy defect M12). Normal cleanup must use
    /// [`Adb::reverse_remove`].
    pub fn reverse_remove_all(&self, serial: &str, cancel: &CancelToken) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![OsString::from("reverse"), OsString::from("--remove-all")],
            REVERSE_QUERY_TIMEOUT,
            cancel,
        )
    }

    /// Force-stop `package` (`shell am force-stop <package>`, 20s).
    pub fn force_stop(
        &self,
        serial: &str,
        package: &str,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![
                OsString::from("shell"),
                OsString::from("am"),
                OsString::from("force-stop"),
                OsString::from(package),
            ],
            FORCE_STOP_TIMEOUT,
            cancel,
        )
    }

    /// Launch `component` (`shell am start -n <component>`, 25s).
    pub fn start_app(
        &self,
        serial: &str,
        component: &str,
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        self.run(
            serial,
            vec![
                OsString::from("shell"),
                OsString::from("am"),
                OsString::from("start"),
                OsString::from("-n"),
                OsString::from(component),
            ],
            START_APP_TIMEOUT,
            cancel,
        )
    }

    /// Launch `component` with string extras (`--es key value`), same 25s timeout.
    pub fn start_app_with_extras(
        &self,
        serial: &str,
        component: &str,
        extras: &[(&str, &str)],
        cancel: &CancelToken,
    ) -> Result<AdbOutput> {
        let mut args = vec![
            OsString::from("shell"),
            OsString::from("am"),
            OsString::from("start"),
            OsString::from("-n"),
            OsString::from(component),
        ];
        for (key, value) in extras {
            args.push(OsString::from("--es"));
            args.push(OsString::from(key));
            args.push(OsString::from(value));
        }
        self.run(serial, args, START_APP_TIMEOUT, cancel)
    }

    /// Associated form of [`parse_adb_version`].
    #[must_use]
    pub fn parse_version(text: &str) -> String {
        parse_adb_version(text)
    }
}

fn validate_serial(serial: &str) -> Result<&str> {
    if serial.trim().is_empty() {
        return Err(DxError::invalid("adb serial must not be empty"));
    }
    Ok(serial)
}

/// Extract the version from `adb version` output.
///
/// Mirrors the legacy `version ([\d.]+)` search: the first `version ` marker
/// followed by a non-empty run of digits and dots yields that run; otherwise the
/// first non-empty trimmed line is returned, and empty input yields `"?"`.
#[must_use]
pub fn parse_adb_version(text: &str) -> String {
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find("version ") {
        let start = search_from + rel + "version ".len();
        let token: String = text[start..]
            .chars()
            .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
            .collect();
        if !token.is_empty() {
            return token;
        }
        search_from = start;
        if search_from >= text.len() {
            break;
        }
    }
    text.trim()
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "?".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{FakeReply, FakeTransport};
    use dx_core::paths::{PathEnvironment, PathResolver};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "dx-adb-test-{tag}-{}-{n}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp root");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, b"stub").expect("write stub");
    }

    fn adb_exe_name() -> &'static str {
        if cfg!(windows) {
            "adb.exe"
        } else {
            "adb"
        }
    }

    fn test_config() -> AdbConfig {
        AdbConfig::from_root(PathBuf::from("dx-test-root"))
            .with_adb_path(Path::new("tools").join("adb.exe"))
    }

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let transport = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(transport.clone()),
            Path::new("tools").join("adb.exe"),
            test_config(),
        );
        (adb, transport)
    }

    #[test]
    fn fixed_command_table_argv_and_timeouts() {
        let (adb, fake) = fake_adb(Vec::new());
        let cancel = CancelToken::new();
        adb.start_server(&cancel).expect("start_server");
        adb.kill_server(&cancel).expect("kill_server");
        adb.wait_for_device("SER", None, &cancel)
            .expect("wait default");
        adb.wait_for_device("SER", Some(Duration::from_secs(7)), &cancel)
            .expect("wait custom");
        adb.shell_one("SER", "wm size", Duration::from_secs(20), &cancel)
            .expect("shell_one");
        adb.shell_args(
            "SER",
            vec![
                OsString::from("pm"),
                OsString::from("path"),
                OsString::from("com.droidextend"),
            ],
            Duration::from_secs(20),
            &cancel,
        )
        .expect("shell_args");
        adb.reverse("SER", 27183, 27184, &cancel).expect("reverse");
        adb.reverse_list("SER", &cancel).expect("reverse_list");
        adb.reverse_remove("SER", 27183, &cancel)
            .expect("reverse_remove");
        adb.reverse_remove_all("SER", &cancel)
            .expect("reverse_remove_all");
        adb.force_stop("SER", "com.droidextend", &cancel)
            .expect("force_stop");
        adb.start_app("SER", "com.droidextend/.MainActivity", &cancel)
            .expect("start_app");
        adb.start_app_with_extras(
            "SER",
            "com.droidextend/.MainActivity",
            &[("dd_link", "usb")],
            &cancel,
        )
        .expect("start_app_with_extras");
        let expected: Vec<(Vec<&str>, u64)> = vec![
            (vec!["start-server"], 25_000),
            (vec!["kill-server"], 10_000),
            (vec!["-s", "SER", "wait-for-device"], 20_000),
            (vec!["-s", "SER", "wait-for-device"], 7_000),
            (vec!["-s", "SER", "shell", "wm size"], 20_000),
            (
                vec!["-s", "SER", "shell", "pm", "path", "com.droidextend"],
                20_000,
            ),
            (
                vec!["-s", "SER", "reverse", "tcp:27183", "tcp:27184"],
                20_000,
            ),
            (vec!["-s", "SER", "reverse", "--list"], 15_000),
            (
                vec!["-s", "SER", "reverse", "--remove", "tcp:27183"],
                15_000,
            ),
            (vec!["-s", "SER", "reverse", "--remove-all"], 15_000),
            (
                vec!["-s", "SER", "shell", "am", "force-stop", "com.droidextend"],
                20_000,
            ),
            (
                vec![
                    "-s",
                    "SER",
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.droidextend/.MainActivity",
                ],
                25_000,
            ),
            (
                vec![
                    "-s",
                    "SER",
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.droidextend/.MainActivity",
                    "--es",
                    "dd_link",
                    "usb",
                ],
                25_000,
            ),
        ];
        let calls = fake.calls();
        assert_eq!(calls.len(), expected.len());
        for (call, (args, timeout_ms)) in calls.iter().zip(expected.iter()) {
            let actual_args: Vec<String> = call
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            let expected_args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
            assert_eq!(actual_args, expected_args);
            assert_eq!(call.timeout, Duration::from_millis(*timeout_ms));
            assert_eq!(call.program, Path::new("tools").join("adb.exe"));
            assert_eq!(
                call.temp_dir,
                Some(Path::new("dx-test-root").join("tools").join("tmp"))
            );
        }
    }

    #[test]
    fn version_uses_10s_timeout_and_never_fails() {
        let (adb, fake) = fake_adb(vec![
            FakeReply::Output {
                code: Some(0),
                text: "Android Debug Bridge version 1.0.41\r\nVersion 30.0.5-abc\r\n".into(),
            },
            FakeReply::Output {
                code: Some(1),
                text: "weird banner\nsecond line\n".into(),
            },
            FakeReply::Output {
                code: Some(0),
                text: "  \n ".into(),
            },
            FakeReply::Io("spawn failed".into()),
            FakeReply::Timeout,
        ]);
        let cancel = CancelToken::new();
        assert_eq!(adb.version(&cancel), "1.0.41");
        assert_eq!(adb.version(&cancel), "weird banner");
        assert_eq!(adb.version(&cancel), "?");
        assert_eq!(adb.version(&cancel), "?");
        assert_eq!(adb.version(&cancel), "?");
        let calls = fake.calls();
        assert_eq!(calls.len(), 5);
        for call in &calls {
            assert_eq!(call.timeout, Duration::from_secs(10));
            let args: Vec<String> = call
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            assert_eq!(args, vec!["version".to_string()]);
        }
        assert_eq!(fake.remaining(), 0);
    }

    #[test]
    fn wait_for_device_honours_custom_timeout_and_exit_code() {
        let (adb, fake) = fake_adb(vec![
            FakeReply::Output {
                code: Some(0),
                text: String::new(),
            },
            FakeReply::Output {
                code: Some(1),
                text: "offline".into(),
            },
            FakeReply::Timeout,
        ]);
        let cancel = CancelToken::new();
        assert!(adb.wait_for_device("SER", None, &cancel).expect("ok"));
        assert!(!adb.wait_for_device("SER", None, &cancel).expect("rc"));
        let err = adb
            .wait_for_device("SER", None, &cancel)
            .expect_err("timeout");
        assert!(matches!(
            err,
            DxError::Timeout {
                what: "adb",
                ms: 20_000
            }
        ));
        let calls = fake.calls();
        assert_eq!(calls.len(), 3);
        for call in &calls {
            assert_eq!(call.timeout, Duration::from_secs(20));
        }
    }

    #[test]
    fn run_raw_has_no_serial_and_run_prepends_it() {
        let (adb, fake) = fake_adb(vec![
            FakeReply::Output {
                code: Some(0),
                text: "raw-out".into(),
            },
            FakeReply::Output {
                code: Some(3),
                text: "run-out".into(),
            },
            FakeReply::Adb("boom".into()),
        ]);
        let cancel = CancelToken::new();
        let raw = adb
            .run_raw(
                vec![OsString::from("devices"), OsString::from("-l")],
                Duration::from_secs(25),
                &cancel,
            )
            .expect("run_raw");
        assert_eq!(
            raw,
            AdbOutput {
                code: Some(0),
                text: "raw-out".into()
            }
        );
        let run = adb
            .run(
                "SER123",
                vec![OsString::from("shell"), OsString::from("getprop")],
                Duration::from_secs(25),
                &cancel,
            )
            .expect("run");
        assert_eq!(run.code, Some(3));
        assert_eq!(run.text, "run-out");
        let err = adb
            .run(
                "SER123",
                vec![OsString::from("shell")],
                Duration::from_secs(25),
                &cancel,
            )
            .expect_err("adb error");
        assert!(matches!(&err, DxError::Adb { code: None, msg } if msg == "boom"));
        assert_eq!(
            fake.call_args(),
            vec![
                vec!["devices".to_string(), "-l".to_string()],
                vec![
                    "-s".to_string(),
                    "SER123".to_string(),
                    "shell".to_string(),
                    "getprop".to_string(),
                ],
                vec!["-s".to_string(), "SER123".to_string(), "shell".to_string()],
            ]
        );
    }

    #[test]
    fn run_rejects_empty_and_blank_serial_before_running() {
        let (adb, fake) = fake_adb(Vec::new());
        let cancel = CancelToken::new();
        let err = adb
            .run(
                "",
                vec![OsString::from("shell")],
                Duration::from_secs(20),
                &cancel,
            )
            .expect_err("empty serial");
        assert!(matches!(err, DxError::InvalidInput(_)));
        let err = adb
            .run("   ", vec![], Duration::from_secs(20), &cancel)
            .expect_err("blank serial");
        assert!(matches!(err, DxError::InvalidInput(_)));
        let err = adb
            .wait_for_device("", None, &cancel)
            .expect_err("empty serial wait");
        assert!(matches!(err, DxError::InvalidInput(_)));
        let err = adb
            .reverse(" ", 27183, 27184, &cancel)
            .expect_err("blank serial reverse");
        assert!(matches!(err, DxError::InvalidInput(_)));
        assert!(fake.call_args().is_empty());
    }

    #[test]
    fn parse_adb_version_cases() {
        let cases: &[(&str, &str)] = &[
            (
                "Android Debug Bridge version 1.0.41\r\nVersion 30.0.5-abc\r\n",
                "1.0.41",
            ),
            ("version 1.0.41", "1.0.41"),
            ("version 1.0.41 (29)", "1.0.41"),
            ("adb version", "adb version"),
            ("first line\nsecond line", "first line"),
            (" \n  second  \nthird", "second"),
            ("", "?"),
            ("   \r\n ", "?"),
            ("no version 2.0 here", "2.0"),
            ("version \nboom", "version"),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_adb_version(text), *expected, "input: {text:?}");
            assert_eq!(Adb::parse_version(text), *expected, "input: {text:?}");
        }
    }

    #[test]
    fn config_defaults_and_accessors() {
        let config = AdbConfig::from_root(PathBuf::from("dx-root"));
        assert_eq!(config.root, PathBuf::from("dx-root"));
        assert_eq!(config.adb_path, None);
        assert_eq!(config.path_env, None);
        assert_eq!(config.temp_dir, None);
        assert_eq!(config.capture_dir, None);
        assert_eq!(config.default_timeout, DEFAULT_TIMEOUT);
        assert_eq!(
            config.resolved_temp_dir(),
            Path::new("dx-root").join("tools").join("tmp")
        );
        let mut with_temp = config.clone();
        with_temp.temp_dir = Some(PathBuf::from("custom-tmp"));
        assert_eq!(with_temp.resolved_temp_dir(), PathBuf::from("custom-tmp"));
        let custom = config
            .clone()
            .with_adb_path(Path::new("custom").join("adb.exe"));
        assert_eq!(custom.adb_path, Some(Path::new("custom").join("adb.exe")));
        assert_eq!(
            custom.resolved_adb_path(),
            Some(Path::new("custom").join("adb.exe"))
        );
        let (adb, _fake) = fake_adb(Vec::new());
        assert_eq!(adb.exe(), Path::new("tools").join("adb.exe").as_path());
        assert_eq!(adb.config().root, PathBuf::from("dx-test-root"));
    }

    #[test]
    fn from_path_resolver_copies_root() {
        let resolver = PathResolver::new(PathEnvironment {
            root: PathBuf::from("dx-resolver-root"),
            home_dir: None,
            local_app_data: None,
            temp_dir: None,
            env_data_dir: None,
        });
        let config = AdbConfig::from_path_resolver(&resolver);
        assert_eq!(config.root, resolver.root().to_path_buf());
        assert_eq!(config.root, PathBuf::from("dx-resolver-root"));
    }

    #[test]
    fn resolved_adb_path_uses_locator_order() {
        let root = TempRoot::new("locate");
        let config = AdbConfig {
            adb_path: None,
            root: root.path().to_path_buf(),
            path_env: Some(OsString::new()),
            temp_dir: None,
            capture_dir: None,
            default_timeout: DEFAULT_TIMEOUT,
        };
        assert_eq!(config.resolved_adb_path(), None);
        let sdk = root
            .path()
            .join("tools")
            .join("sdk")
            .join("platform-tools")
            .join(adb_exe_name());
        touch(&sdk);
        assert_eq!(config.resolved_adb_path(), Some(sdk));
    }

    #[test]
    fn new_fails_without_adb_and_succeeds_when_bundled_exists() {
        let root = TempRoot::new("new");
        let mut config = AdbConfig::from_root(root.path());
        config.path_env = Some(OsString::new());
        let err = Adb::new(config.clone()).expect_err("no adb");
        match &err {
            DxError::Adb { code, msg } => {
                assert_eq!(*code, None);
                assert!(msg.starts_with("adb not found"), "msg: {msg}");
            }
            other => panic!("unexpected error: {other}"),
        }
        let bundled = root
            .path()
            .join("tools")
            .join("platform-tools")
            .join(adb_exe_name());
        touch(&bundled);
        let adb = Adb::new(config).expect("adb found");
        assert_eq!(adb.exe(), bundled.as_path());
        assert_eq!(adb.config().root, root.path());
    }
}
