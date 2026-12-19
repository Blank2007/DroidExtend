//! Best-effort file logger with size-based rotation.
//!
//! Mirrors the legacy Python host logger (`host/applog.py`): the log file
//! lives next to the settings file, grows up to a configurable cap (2 MiB by
//! default) and keeps a single rotated backup (`<name>.1`). Every operation is
//! best effort: I/O failures are recorded in [`Logger::last_error`] and never
//! panic.
//!
//! By default line prefixes use UTC `HH:MM:SS` timestamps and the startup
//! header uses a UTC `YYYY-MM-DD HH:MM:SS` timestamp, both sourced from the
//! injected [`Clock`]. The GUI opts into the 2.x-style local-time format
//! (`local_time = true`, `show_level = false`) with runtime toggles so the
//! verbosity can change without reopening the file.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::clock::{
    format_local_log_time, format_local_log_timestamp, format_log_time, format_log_timestamp,
    Clock, SystemClock,
};

/// Default rotation threshold: 2 MiB.
pub const DEFAULT_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Prefix used for the startup header when an empty prefix is supplied.
const DEFAULT_PREFIX: &str = "DroidExtend";

/// Severity of a log message, ordered from most to least verbose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Verbose debugging detail.
    Debug,
    /// Normal informational messages.
    Info,
    /// Recoverable problems worth noticing.
    Warn,
    /// Failures that need attention.
    Error,
}

impl Level {
    /// Uppercase tag used in log lines (`DEBUG`, `INFO`, `WARN`, `ERROR`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    /// Parse a level name case-insensitively; unknown names return `None`.
    #[must_use]
    pub fn parse(value: &str) -> Option<Level> {
        if value.eq_ignore_ascii_case("debug") {
            Some(Self::Debug)
        } else if value.eq_ignore_ascii_case("info") {
            Some(Self::Info)
        } else if value.eq_ignore_ascii_case("warn") {
            Some(Self::Warn)
        } else if value.eq_ignore_ascii_case("error") {
            Some(Self::Error)
        } else {
            None
        }
    }
}

/// Configuration for [`Logger::open`].
#[derive(Clone)]
pub struct LogOptions {
    /// Minimum level written by [`Logger::log`] and its helpers.
    pub min_level: Level,
    /// Mirror written entries to stdout/stderr in addition to the file.
    pub console: bool,
    /// Rotation threshold in bytes.
    pub max_bytes: u64,
    /// Clock used for timestamps; `None` uses [`SystemClock`].
    pub clock: Option<Arc<dyn Clock>>,
    /// Use the system local time zone for headers and line prefixes.
    pub local_time: bool,
    /// Include the `[LEVEL]` tag in [`Logger::log`] lines.
    pub show_level: bool,
}

impl Default for LogOptions {
    fn default() -> Self {
        Self {
            min_level: Level::Info,
            console: false,
            max_bytes: DEFAULT_MAX_BYTES,
            clock: None,
            local_time: false,
            show_level: true,
        }
    }
}

impl fmt::Debug for LogOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogOptions")
            .field("min_level", &self.min_level)
            .field("console", &self.console)
            .field("max_bytes", &self.max_bytes)
            .field("clock_set", &self.clock.is_some())
            .field("local_time", &self.local_time)
            .field("show_level", &self.show_level)
            .finish()
    }
}

struct State {
    file: Option<File>,
    last_error: Option<String>,
    closed: bool,
}

struct Inner {
    path: PathBuf,
    prefix: String,
    min_level: AtomicU8,
    show_level: AtomicBool,
    console: bool,
    max_bytes: u64,
    clock: Arc<dyn Clock>,
    local_time: bool,
    state: Mutex<State>,
}

/// Thread-safe, best-effort log writer with size-based rotation.
///
/// Cloning a `Logger` shares the same open file, options and error state.
#[derive(Clone)]
pub struct Logger {
    inner: Arc<Inner>,
}

impl fmt::Debug for Logger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file_open = self.is_file_open();
        f.debug_struct("Logger")
            .field("path", &self.inner.path)
            .field("prefix", &self.inner.prefix)
            .field("min_level", &self.min_level())
            .field("show_level", &self.show_level())
            .field("console", &self.inner.console)
            .field("max_bytes", &self.inner.max_bytes)
            .field("local_time", &self.inner.local_time)
            .field("file_open", &file_open)
            .finish()
    }
}

impl Logger {
    /// Open (or create) the log file at `path`.
    ///
    /// Creates missing parent directories, rotates an existing file larger
    /// than `options.max_bytes` to `<path>.1`, opens the file in append mode
    /// and writes a startup header. Any failure is recorded via
    /// [`Logger::last_error`] and leaves the logger usable as a best-effort
    /// no-op instead of panicking.
    pub fn open(path: impl Into<PathBuf>, prefix: &str, options: LogOptions) -> Self {
        let path = path.into();
        let clock: Arc<dyn Clock> = match options.clock {
            Some(clock) => clock,
            None => Arc::new(SystemClock),
        };
        let prefix = if prefix.is_empty() {
            DEFAULT_PREFIX.to_string()
        } else {
            prefix.to_string()
        };
        let logger = Self {
            inner: Arc::new(Inner {
                path,
                prefix,
                min_level: AtomicU8::new(level_to_u8(options.min_level)),
                show_level: AtomicBool::new(options.show_level),
                console: options.console,
                max_bytes: options.max_bytes,
                clock,
                local_time: options.local_time,
                state: Mutex::new(State {
                    file: None,
                    last_error: None,
                    closed: false,
                }),
            }),
        };
        logger.initialize();
        logger
    }

    /// Full path of the log file, whether or not it is open.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Whether the log file is currently open for writing.
    #[must_use]
    pub fn is_file_open(&self) -> bool {
        self.lock_state().file.is_some()
    }

    /// Last recorded I/O error, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        self.lock_state().last_error.clone()
    }

    /// Current minimum level for [`Logger::log`].
    #[must_use]
    pub fn min_level(&self) -> Level {
        u8_to_level(self.inner.min_level.load(Ordering::Relaxed)).unwrap_or(Level::Info)
    }

    /// Change the minimum level at runtime (for example when the user toggles
    /// verbose logging in the GUI).
    pub fn set_min_level(&self, level: Level) {
        self.inner
            .min_level
            .store(level_to_u8(level), Ordering::Relaxed);
    }

    /// Whether [`Logger::log`] lines carry a `[LEVEL]` tag.
    #[must_use]
    pub fn show_level(&self) -> bool {
        self.inner.show_level.load(Ordering::Relaxed)
    }

    /// Toggle the `[LEVEL]` tag at runtime.
    pub fn set_show_level(&self, show: bool) {
        self.inner.show_level.store(show, Ordering::Relaxed);
    }

    /// Write a line stamped `HH:MM:SS message`, regardless of `min_level`.
    ///
    /// Embedded newlines in `message` are preserved. When `console` is
    /// enabled the entry is also written to stdout.
    pub fn line(&self, message: &str) {
        let time = self.format_time(self.now_unix_ms());
        let entry = format!("{time} {message}\n");
        if self.write_entry(&entry) && self.inner.console {
            write_console(Stream::Out, &entry);
        }
    }

    /// Write `message` at `level` when `level >= min_level`.
    ///
    /// Entries are formatted `HH:MM:SS [LEVEL] message`. When `console` is
    /// enabled, debug/info entries go to stdout and warn/error entries go to
    /// stderr.
    pub fn log(&self, level: Level, message: &str) {
        if level < self.min_level() {
            return;
        }
        let time = self.format_time(self.now_unix_ms());
        let entry = if self.show_level() {
            format!("{time} [{}] {message}\n", level.as_str())
        } else {
            format!("{time} {message}\n")
        };
        if self.write_entry(&entry) && self.inner.console {
            let stream = if matches!(level, Level::Warn | Level::Error) {
                Stream::Err
            } else {
                Stream::Out
            };
            write_console(stream, &entry);
        }
    }

    /// Log at [`Level::Debug`].
    pub fn debug(&self, message: &str) {
        self.log(Level::Debug, message);
    }

    /// Log at [`Level::Info`].
    pub fn info(&self, message: &str) {
        self.log(Level::Info, message);
    }

    /// Log at [`Level::Warn`].
    pub fn warn(&self, message: &str) {
        self.log(Level::Warn, message);
    }

    /// Log at [`Level::Error`].
    pub fn error(&self, message: &str) {
        self.log(Level::Error, message);
    }

    /// Append `text` verbatim, adding a trailing newline when missing.
    ///
    /// No timestamp is added and the entry bypasses the `min_level` filter.
    pub fn write_block(&self, text: &str) {
        if text.ends_with('\n') {
            let _ = self.write_entry(text);
        } else {
            let block = format!("{text}\n");
            let _ = self.write_entry(&block);
        }
    }

    /// Flush the open file, if any. Errors are recorded, never returned.
    pub fn flush(&self) {
        let mut state = self.lock_state();
        let result = match state.file.as_mut() {
            Some(file) => file.flush(),
            None => return,
        };
        if let Err(err) = result {
            Self::record_error(
                &mut state,
                format!("flush {}: {err}", self.inner.path.display()),
            );
        }
    }

    /// Close the log file. Later writes become safe no-ops.
    pub fn close(&self) {
        let mut state = self.lock_state();
        state.closed = true;
        if let Some(mut file) = state.file.take() {
            if let Err(err) = file.flush() {
                Self::record_error(
                    &mut state,
                    format!("close {}: {err}", self.inner.path.display()),
                );
            }
        }
    }

    fn now_unix_ms(&self) -> u64 {
        self.inner.clock.now_unix_ms()
    }

    fn format_time(&self, unix_ms: u64) -> String {
        if self.inner.local_time {
            format_local_log_time(unix_ms)
        } else {
            format_log_time(unix_ms)
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn record_error(state: &mut State, message: String) {
        state.last_error = Some(message);
    }

    fn initialize(&self) {
        let mut state = self.lock_state();
        if let Some(parent) = self.inner.path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(err) = fs::create_dir_all(parent) {
                    Self::record_error(
                        &mut state,
                        format!("create directory {}: {err}", parent.display()),
                    );
                    state.file = None;
                    return;
                }
            }
        }
        let should_rotate = match fs::metadata(&self.inner.path) {
            Ok(metadata) => metadata.is_file() && metadata.len() > self.inner.max_bytes,
            Err(_) => false,
        };
        if should_rotate {
            self.rotate(&mut state);
            return;
        }
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.inner.path)
        {
            Ok(mut file) => {
                if let Err(err) = write_header(
                    &mut file,
                    self.now_unix_ms(),
                    &self.inner.prefix,
                    self.inner.local_time,
                ) {
                    Self::record_error(
                        &mut state,
                        format!("write header {}: {err}", self.inner.path.display()),
                    );
                }
                state.file = Some(file);
            }
            Err(err) => {
                Self::record_error(
                    &mut state,
                    format!("open {}: {err}", self.inner.path.display()),
                );
                state.file = None;
            }
        }
    }

    fn rotate(&self, state: &mut State) {
        state.file = None;
        let backup = backup_path(&self.inner.path);
        match fs::remove_file(&backup) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                Self::record_error(state, format!("remove backup {}: {err}", backup.display()));
            }
        }
        if let Err(err) = fs::rename(&self.inner.path, &backup) {
            Self::record_error(
                state,
                format!(
                    "rotate {} to {}: {err}",
                    self.inner.path.display(),
                    backup.display()
                ),
            );
        }
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.inner.path)
        {
            Ok(mut file) => {
                if let Err(err) = write_header(
                    &mut file,
                    self.now_unix_ms(),
                    &self.inner.prefix,
                    self.inner.local_time,
                ) {
                    Self::record_error(
                        state,
                        format!("write header {}: {err}", self.inner.path.display()),
                    );
                }
                state.file = Some(file);
            }
            Err(err) => {
                Self::record_error(
                    state,
                    format!("reopen {}: {err}", self.inner.path.display()),
                );
                state.file = None;
            }
        }
    }

    fn rotate_if_needed(&self, state: &mut State) {
        let size = match state.file.as_ref() {
            Some(file) => match file.metadata() {
                Ok(metadata) => metadata.len(),
                Err(err) => {
                    Self::record_error(
                        state,
                        format!("metadata {}: {err}", self.inner.path.display()),
                    );
                    return;
                }
            },
            None => return,
        };
        if size > self.inner.max_bytes {
            self.rotate(state);
        }
    }

    fn write_entry(&self, text: &str) -> bool {
        let mut state = self.lock_state();
        if state.closed {
            return false;
        }
        if state.file.is_none() {
            return true;
        }
        self.rotate_if_needed(&mut state);
        let result = match state.file.as_mut() {
            Some(file) => file.write_all(text.as_bytes()).and_then(|()| file.flush()),
            None => return true,
        };
        if let Err(err) = result {
            Self::record_error(
                &mut state,
                format!("write {}: {err}", self.inner.path.display()),
            );
        }
        true
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".1");
    PathBuf::from(os)
}

fn level_to_u8(level: Level) -> u8 {
    match level {
        Level::Debug => 0,
        Level::Info => 1,
        Level::Warn => 2,
        Level::Error => 3,
    }
}

fn u8_to_level(value: u8) -> Option<Level> {
    match value {
        0 => Some(Level::Debug),
        1 => Some(Level::Info),
        2 => Some(Level::Warn),
        3 => Some(Level::Error),
        _ => None,
    }
}

fn write_header(file: &mut File, unix_ms: u64, prefix: &str, local_time: bool) -> io::Result<()> {
    let stamp = if local_time {
        format_local_log_timestamp(unix_ms)
    } else {
        format_log_timestamp(unix_ms)
    };
    let header = format!("\n=== {stamp} {prefix} ===\n");
    file.write_all(header.as_bytes())?;
    file.flush()
}

enum Stream {
    Out,
    Err,
}

fn write_console(stream: Stream, text: &str) {
    match stream {
        Stream::Out => {
            let mut out = io::stdout().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
        Stream::Err => {
            let mut err = io::stderr().lock();
            let _ = err.write_all(text.as_bytes());
            let _ = err.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixedClock;
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicU64, Ordering};

    const TEST_UNIX_MS: u64 = 1_797_372_630_000;
    const TEST_STAMP: &str = "2026-12-15 22:10:30";
    const TEST_TIME: &str = "22:10:30";

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
            let pid = std::process::id();
            let dir_name = format!("dx-core-log-{pid}-{name}-{id}");
            let mut candidates = vec![std::env::temp_dir().join(&dir_name)];
            // Prefer the system temp directory; fall back to the workspace
            // `target/tmp` when the test process is confined to the workspace
            // (for example under an agent sandbox).
            if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
                candidates.push(
                    Path::new(manifest)
                        .join("..")
                        .join("target")
                        .join("tmp")
                        .join(&dir_name),
                );
            }
            for path in candidates {
                if fs::create_dir_all(&path).is_ok() {
                    return Self { path };
                }
            }
            panic!("could not create test directory for {name}");
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn header_at(prefix: &str, stamp: &str) -> String {
        format!("\n=== {stamp} {prefix} ===\n")
    }

    fn expected_header(prefix: &str) -> String {
        header_at(prefix, TEST_STAMP)
    }

    fn options_with(clock: Arc<dyn Clock>, min_level: Level, max_bytes: u64) -> LogOptions {
        LogOptions {
            min_level,
            console: false,
            max_bytes,
            clock: Some(clock),
            ..LogOptions::default()
        }
    }

    fn test_clock() -> Arc<FixedClock> {
        Arc::new(FixedClock::new(TEST_UNIX_MS))
    }

    fn line_message(index: usize) -> String {
        let pad = "p".repeat(32);
        format!("entry-{index:03}-{pad}")
    }

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn open_creates_parents_writes_header_and_append_preserves_old_content() {
        let dir = TestDir::new("open-append");
        let path = dir.path().join("nested").join("deeper").join("app.log");
        assert!(!path.parent().expect("parent").exists());
        let clock = test_clock();
        let logger = Logger::open(
            path.clone(),
            "App",
            options_with(clock.clone(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        assert!(logger.is_file_open());
        assert_eq!(logger.last_error(), None);
        assert_eq!(logger.path(), path.as_path());
        assert!(path.parent().expect("parent").is_dir());
        let header = expected_header("App");
        assert_eq!(fs::read_to_string(&path).expect("read log"), header);
        logger.line("first run");
        logger.close();
        clock.advance_ms(60_000);
        let second = Logger::open(
            path.clone(),
            "App",
            options_with(clock, Level::Debug, DEFAULT_MAX_BYTES),
        );
        second.line("second run");
        second.close();
        let content = fs::read_to_string(&path).expect("read log");
        let second_header = header_at("App", "2026-12-15 22:11:30");
        let expected = format!("{header}22:10:30 first run\n{second_header}22:11:30 second run\n");
        assert_eq!(content, expected);
        assert_eq!(content.matches("=== 2026-12-15").count(), 2);
    }

    #[test]
    fn line_formats_utc_time_and_preserves_unicode_and_newlines() {
        let dir = TestDir::new("line");
        let path = dir.path().join("app.log");
        let clock = test_clock();
        let logger = Logger::open(
            path.clone(),
            "时间",
            options_with(clock.clone(), Level::Error, DEFAULT_MAX_BYTES),
        );
        logger.line("hello");
        logger.line("世界 🌍");
        logger.line("multi\nline");
        clock.advance_ms(1_000);
        logger.line("tick");
        let content = fs::read_to_string(&path).expect("read log");
        let header = expected_header("时间");
        assert_eq!(
            content,
            format!(
                "{header}{TEST_TIME} hello\n{TEST_TIME} 世界 🌍\n{TEST_TIME} multi\nline\n22:10:31 tick\n"
            )
        );
        logger.close();
    }

    #[test]
    fn log_filters_by_min_level_and_formats_level_tags() {
        let dir = TestDir::new("level");
        let path = dir.path().join("app.log");
        let logger = Logger::open(
            path.clone(),
            "Levels",
            options_with(test_clock(), Level::Warn, DEFAULT_MAX_BYTES),
        );
        logger.debug("debug-hidden");
        logger.info("info-hidden");
        logger.log(Level::Info, "explicit-info-hidden");
        logger.warn("warn-visible");
        logger.error("error-visible");
        logger.log(Level::Error, "explicit-error-visible");
        let content = fs::read_to_string(&path).expect("read log");
        let header = expected_header("Levels");
        assert_eq!(
            content,
            format!(
                "{header}{TEST_TIME} [WARN] warn-visible\n{TEST_TIME} [ERROR] error-visible\n{TEST_TIME} [ERROR] explicit-error-visible\n"
            )
        );
        assert!(!content.contains("debug-hidden"));
        assert!(!content.contains("info-hidden"));
        for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
            assert_eq!(Level::parse(level.as_str()), Some(level));
            let lower = level.as_str().to_ascii_lowercase();
            assert_eq!(Level::parse(lower.as_str()), Some(level));
        }
        assert_eq!(Level::as_str(Level::Debug), "DEBUG");
        assert_eq!(Level::as_str(Level::Info), "INFO");
        assert_eq!(Level::as_str(Level::Warn), "WARN");
        assert_eq!(Level::as_str(Level::Error), "ERROR");
        assert_eq!(Level::parse("wArN"), Some(Level::Warn));
        assert_eq!(Level::parse("trace"), None);
        assert_eq!(Level::parse(""), None);
        assert_eq!(Level::parse(" info"), None);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
        logger.close();
    }

    #[test]
    fn write_block_appends_newline_without_timestamp() {
        let dir = TestDir::new("block");
        let path = dir.path().join("app.log");
        let logger = Logger::open(
            path.clone(),
            "Block",
            options_with(test_clock(), Level::Error, DEFAULT_MAX_BYTES),
        );
        logger.write_block("no trailing newline");
        logger.write_block("with trailing\n");
        logger.write_block("first\nsecond");
        logger.write_block("");
        let content = fs::read_to_string(&path).expect("read log");
        let header = expected_header("Block");
        let expected = format!("{header}no trailing newline\nwith trailing\nfirst\nsecond\n\n");
        assert_eq!(content, expected);
        let body = content
            .strip_prefix(header.as_str())
            .expect("header prefix");
        assert!(!body.contains(TEST_TIME));
        logger.close();
    }

    #[test]
    fn rotation_keeps_old_content_in_single_backup() {
        let dir = TestDir::new("rotate");
        let path = dir.path().join("app.log");
        let backup = backup_path(&path);
        let header = expected_header("Rotate");
        let message0 = line_message(0);
        let line_len = format!("{TEST_TIME} {message0}\n").len();
        assert_eq!(header.len(), 36);
        assert_eq!(line_len, 52);
        let logger = Logger::open(
            path.clone(),
            "Rotate",
            options_with(test_clock(), Level::Debug, 200),
        );
        for index in 0..5 {
            let message = line_message(index);
            logger.line(&message);
        }
        let first_backup = fs::read_to_string(&backup).expect("read backup");
        let first_current = fs::read_to_string(&path).expect("read current");
        let mut expected_backup = header.clone();
        for index in 0..4 {
            let message = line_message(index);
            expected_backup.push_str(&format!("{TEST_TIME} {message}\n"));
        }
        assert_eq!(first_backup, expected_backup);
        let message4 = line_message(4);
        assert_eq!(first_current, format!("{header}{TEST_TIME} {message4}\n"));
        assert!(!first_backup.contains(message4.as_str()));
        assert!(!first_current.contains(message0.as_str()));

        for index in 5..9 {
            let message = line_message(index);
            logger.line(&message);
        }
        let second_backup = fs::read_to_string(&backup).expect("read backup");
        let second_current = fs::read_to_string(&path).expect("read current");
        let mut expected_second_backup = header.clone();
        for index in 4..8 {
            let message = line_message(index);
            expected_second_backup.push_str(&format!("{TEST_TIME} {message}\n"));
        }
        assert_eq!(second_backup, expected_second_backup);
        let message8 = line_message(8);
        assert_eq!(second_current, format!("{header}{TEST_TIME} {message8}\n"));
        assert!(!second_backup.contains(message0.as_str()));
        assert!(!second_backup.contains(message8.as_str()));
        assert!(!second_current.contains(message4.as_str()));
        assert!(!dir.path().join("app.log.2").exists());
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("dir entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(names, ["app.log".to_string(), "app.log.1".to_string()]);
        logger.close();
    }

    #[test]
    fn open_rotates_existing_file_over_max_bytes() {
        let dir = TestDir::new("open-rotate");
        let path = dir.path().join("app.log");
        let pad = "z".repeat(300);
        let old_content = format!("old-{pad}\n");
        fs::write(&path, &old_content).expect("seed large log");
        let logger = Logger::open(
            path.clone(),
            "OpenRotate",
            options_with(test_clock(), Level::Debug, 200),
        );
        assert!(logger.is_file_open());
        assert_eq!(logger.last_error(), None);
        let backup = backup_path(&path);
        assert_eq!(
            fs::read_to_string(&backup).expect("read backup"),
            old_content
        );
        assert_eq!(
            fs::read_to_string(&path).expect("read current"),
            expected_header("OpenRotate")
        );
        logger.close();
    }

    #[test]
    fn concurrent_lines_are_not_lost_and_clones_share_state() {
        assert_send_sync::<Logger>();
        let dir = TestDir::new("threads");
        let path = dir.path().join("app.log");
        let logger = Logger::open(
            path.clone(),
            "Threads",
            options_with(test_clock(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        let clone = logger.clone();
        clone.line("from-clone");
        assert!(fs::read_to_string(&path)
            .expect("read log")
            .contains("from-clone"));
        let mut handles = Vec::new();
        for thread in 0..8 {
            let worker = logger.clone();
            handles.push(std::thread::spawn(move || {
                for index in 0..100 {
                    worker.line(&format!("thread-{thread}-line-{index}"));
                }
            }));
        }
        for handle in handles {
            handle.join().expect("worker thread panicked");
        }
        let content = fs::read_to_string(&path).expect("read log");
        let header = expected_header("Threads");
        let body = content.strip_prefix(header.as_str()).expect("header");
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 801);
        let mut unique = HashSet::new();
        for line in &lines {
            assert!(unique.insert((*line).to_string()), "duplicate line: {line}");
        }
        for thread in 0..8 {
            let prefix = format!("{TEST_TIME} thread-{thread}-");
            let count = lines
                .iter()
                .filter(|line| line.starts_with(prefix.as_str()))
                .count();
            assert_eq!(count, 100, "thread {thread} lost lines");
        }
        logger.close();
    }

    #[test]
    fn failures_are_best_effort_and_never_panic() {
        let dir = TestDir::new("best-effort");
        let dir_path = dir.path().join("a-directory");
        fs::create_dir_all(&dir_path).expect("create dir target");
        let logger = Logger::open(
            dir_path.clone(),
            "Dir",
            options_with(test_clock(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        assert!(!logger.is_file_open());
        let error = logger.last_error().expect("directory open records error");
        assert!(!error.is_empty());
        assert_eq!(logger.path(), dir_path.as_path());
        logger.line("line");
        logger.info("info");
        logger.log(Level::Error, "err");
        logger.write_block("block");
        logger.flush();
        logger.close();
        logger.close();

        let blocker = dir.path().join("blocking-file");
        fs::write(&blocker, b"not a directory").expect("write blocker");
        let nested = blocker.join("app.log");
        let logger = Logger::open(
            nested.clone(),
            "Blocked",
            options_with(test_clock(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        assert!(!logger.is_file_open());
        assert!(logger.last_error().is_some());
        assert_eq!(logger.path(), nested.as_path());
        logger.line("line");
        logger.log(Level::Warn, "warn");
        logger.write_block("block");
        logger.flush();
        logger.close();
        logger.line("after close");
        logger.flush();
    }

    #[test]
    fn close_stops_writes_and_flush_is_safe() {
        let dir = TestDir::new("close");
        let path = dir.path().join("app.log");
        let logger = Logger::open(
            path.clone(),
            "Close",
            options_with(test_clock(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        logger.line("before close");
        logger.flush();
        assert!(logger.is_file_open());
        logger.close();
        assert!(!logger.is_file_open());
        let size_after_close = fs::metadata(&path).expect("metadata").len();
        logger.line("after close line");
        logger.debug("after close debug");
        logger.warn("after close warn");
        logger.write_block("after close block");
        logger.flush();
        logger.close();
        let clone = logger.clone();
        clone.error("clone after close");
        clone.flush();
        assert_eq!(
            fs::metadata(&path).expect("metadata").len(),
            size_after_close
        );
        let content = fs::read_to_string(&path).expect("read log");
        let header = expected_header("Close");
        assert_eq!(content, format!("{header}{TEST_TIME} before close\n"));
        assert!(!content.contains("after close"));
    }

    #[test]
    fn default_options_and_debug_representations() {
        let defaults = LogOptions::default();
        assert_eq!(defaults.min_level, Level::Info);
        assert!(!defaults.console);
        assert_eq!(defaults.max_bytes, DEFAULT_MAX_BYTES);
        assert_eq!(DEFAULT_MAX_BYTES, 2 * 1024 * 1024);
        assert!(defaults.clock.is_none());
        assert!(!defaults.local_time);
        assert!(defaults.show_level);
        let defaults_debug = format!("{defaults:?}");
        assert!(defaults_debug.contains("min_level: Info"));
        assert!(defaults_debug.contains("clock_set: false"));
        assert!(defaults_debug.contains("local_time: false"));
        assert!(defaults_debug.contains("show_level: true"));

        let clock: Arc<dyn Clock> = test_clock();
        let with_clock = LogOptions {
            clock: Some(clock),
            ..LogOptions::default()
        };
        let clock_debug = format!("{with_clock:?}");
        assert!(clock_debug.contains("clock_set: true"));

        let dir = TestDir::new("debug");
        let path = dir.path().join("app.log");
        let logger = Logger::open(
            path.clone(),
            "",
            options_with(test_clock(), Level::Debug, DEFAULT_MAX_BYTES),
        );
        let logger_debug = format!("{logger:?}");
        assert!(logger_debug.contains("Logger"));
        assert!(logger_debug.contains("app.log"));
        assert!(logger_debug.contains("file_open: true"));
        assert_eq!(
            fs::read_to_string(&path).expect("read log"),
            expected_header("DroidExtend")
        );
        logger.close();
    }

    #[test]
    fn local_time_and_level_toggles_apply_to_headers_and_lines() {
        let dir = TestDir::new("local-verbose");
        let path = dir.path().join("app.log");
        let clock = test_clock();
        let logger = Logger::open(
            path.clone(),
            "Local",
            LogOptions {
                local_time: true,
                show_level: false,
                min_level: Level::Info,
                clock: Some(clock.clone()),
                ..LogOptions::default()
            },
        );
        let header = fs::read_to_string(&path).expect("read header");
        let expected_stamp = crate::clock::format_local_log_timestamp(TEST_UNIX_MS);
        assert_eq!(header, format!("\n=== {expected_stamp} Local ===\n"));
        logger.info("simple line");
        logger.debug("hidden debug");
        logger.set_min_level(Level::Debug);
        logger.set_show_level(true);
        logger.debug("visible debug");
        logger.close();
        let content = fs::read_to_string(&path).expect("read log");
        let local_time = crate::clock::format_local_log_time(TEST_UNIX_MS);
        assert!(content.contains(&format!("{local_time} simple line\n")));
        assert!(!content.contains("hidden debug"));
        assert!(content.contains(&format!("{local_time} [DEBUG] visible debug\n")));
        assert_eq!(logger.min_level(), Level::Debug);
        assert!(logger.show_level());
        let debug = format!("{logger:?}");
        assert!(debug.contains("local_time: true"));
    }
}
