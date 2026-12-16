//! `dx-app session` - replay-driven streaming session runner for stage 3.
//!
//! `session run` loads an Annex-B replay file, starts a real `dx-session`
//! stream server on loopback and keeps the session alive for `--duration`
//! seconds (or until the session enters the failed state). With `--json`
//! stdout carries only the final JSON summary; log lines go to stderr, to
//! the optional `--log` file, and always into `summary.logs` for evidence.
//!
//! Log lines are formatted as `HH:MM:SS [INFO] text` (warnings use `[WARN]`).
//! `--quiet` silences stderr; `--no-log` silences both stderr and the log
//! file while `summary.logs` still records the lines.
//!
//! Exit codes: 0 success, 1 runtime error, 2 usage error. Runtime failures
//! with `--json` print `{"ok":false,"error":"..."}` on stdout.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::clock::{format_log_time, monotonic_ms, now_unix_ms, SystemClock};
use dx_core::paths::PathResolver;
use dx_core::serde_json::{json, Value};
use dx_core::{STAGE, STAGE_NAME, VERSION};
use dx_device::adb::{Adb, AdbConfig};
use dx_device::devices::{find_device, find_device_pinned};
use dx_device::messages::NoopSink;
use dx_device::reverse::{ensure_reverse, DEFAULT_REVERSE_MAPPINGS};
use dx_device::transport::CancelToken;
use dx_device::{DEFAULT_COMPONENT, DEFAULT_PACKAGE};
use dx_session::capture::CaptureSource;
use dx_session::keep_link::{AdbLinkManager, LinkManager};
use dx_session::note::quality_note;
use dx_session::replay::{ReplayCapture, ReplayConfig};
use dx_session::server::ServerConfig;
use dx_session::session::{
    SessionConfig, SessionDeps, SessionEvent, SessionEventKind, SessionHandle, SessionSnapshot,
    StartReport, StopReport,
};
use dx_session::state::SessionState;
use dx_session::LogSink;

use super::CliRun;

/// Stage-1 options that consume the following token as their value.
const STAGE1_VALUE_OPTIONS: [&str; 4] = ["--data-dir", "--config", "--legacy-settings", "--log"];

/// Default TCP port of the stream server.
const DEFAULT_PORT: u16 = 27183;
/// Default run duration in seconds.
const DEFAULT_DURATION_SECS: f64 = 20.0;
/// Upper bound accepted for `--duration`, `--stall-after` and `--die-after`.
const MAX_SECONDS: f64 = 86_400.0;
/// Timeout for starting the session supervisor.
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout for stopping the session supervisor.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Timeout for shutting the session supervisor thread down.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// Pause between `force_stop` and `start_app` when `--launch` is given.
const LAUNCH_DELAY: Duration = Duration::from_millis(300);
/// Poll interval while waiting for `--duration` to elapse.
const RUN_POLL: Duration = Duration::from_millis(50);

/// Finds the `session` subcommand in full program arguments and returns the
/// tokens after `session` (or after `help session`).
///
/// Returns `None` when the arguments belong to another CLI. Stage-1 options
/// that take a separate value are skipped so a path named `session` is not
/// mistaken for the subcommand.
pub(crate) fn dispatch_tokens_os(args: &[OsString]) -> Option<Vec<OsString>> {
    let mut index = 0usize;
    let mut after_double_dash = false;
    let mut positional: Option<usize> = None;
    while index < args.len() {
        let raw = args[index].to_string_lossy();
        let token = raw.as_ref();
        if after_double_dash {
            positional = Some(index);
            break;
        }
        if token == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            let name = token.split('=').next().unwrap_or(token);
            if STAGE1_VALUE_OPTIONS.contains(&name) && !token.contains('=') {
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        positional = Some(index);
        break;
    }
    let first = positional?;
    let first_text = args[first].to_string_lossy();
    if first_text == "session" {
        let mut tokens: Vec<OsString> = Vec::with_capacity(args.len().saturating_sub(1));
        for (offset, arg) in args.iter().enumerate() {
            if offset != first {
                tokens.push(arg.clone());
            }
        }
        return Some(tokens);
    }
    if first_text == "help"
        && args
            .get(first + 1)
            .map(|arg| arg.to_string_lossy() == "session")
            .unwrap_or(false)
    {
        let mut tokens: Vec<OsString> = Vec::with_capacity(args.len().saturating_sub(first));
        tokens.push(OsString::from("help"));
        for arg in args.iter().skip(first + 2) {
            tokens.push(arg.clone());
        }
        return Some(tokens);
    }
    None
}

/// String flavour of [`dispatch_tokens_os`].
pub(crate) fn dispatch_tokens(args: &[String]) -> Option<Vec<OsString>> {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    dispatch_tokens_os(&os)
}

/// Runs the `session` CLI for `tokens` (the arguments after `session`).
pub fn run_session_cli_real(tokens: &[OsString]) -> CliRun {
    let strings: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let json_requested = strings.iter().any(|token| token == "--json");
    let help_requested = strings
        .iter()
        .any(|token| token == "--help" || token == "-h");
    let mut command: Option<(String, usize)> = None;
    for (index, token) in strings.iter().enumerate() {
        if token == "--json" || token == "--help" || token == "-h" {
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            return usage_error(&format!("unknown option '{token}'"), json_requested);
        }
        command = Some((token.clone(), index));
        break;
    }
    if help_requested || command.as_ref().map(|(name, _)| name.as_str()) == Some("help") {
        return CliRun {
            code: 0,
            stdout: usage_text().to_string(),
            stderr: String::new(),
        };
    }
    let Some((command, command_index)) = command else {
        return usage_error("missing subcommand", json_requested);
    };
    if command != "run" {
        return usage_error(&format!("unknown subcommand '{command}'"), json_requested);
    }
    let rest: Vec<String> = strings
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != command_index)
        .map(|(_, token)| token.clone())
        .collect();
    let options = match parse_run_options(&rest) {
        Ok(options) => options,
        Err(message) => return usage_error(&message, json_requested),
    };
    let log = match SessionLog::open(options.log.as_deref(), options.quiet, options.no_log) {
        Ok(log) => Arc::new(log),
        Err(message) => return runtime_error(&message, options.json),
    };
    match run_runtime(&options, &log) {
        Ok(summary) => {
            let ok = summary.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let stdout = if options.json {
                format!("{}\n", pretty(&summary))
            } else {
                human_summary(&summary)
            };
            CliRun {
                code: if ok { 0 } else { 1 },
                stdout,
                stderr: String::new(),
            }
        }
        Err(message) => runtime_error(&message, options.json),
    }
}

/// Why a runtime failure is reported to the caller.
fn usage_error(message: &str, json_mode: bool) -> CliRun {
    if json_mode {
        let value = json!({
            "ok": false,
            "error": message,
            "user_message": message,
        });
        CliRun {
            code: 2,
            stdout: format!("{}\n", pretty(&value)),
            stderr: String::new(),
        }
    } else {
        CliRun {
            code: 2,
            stdout: String::new(),
            stderr: format!(
                "dx-app session: {message}\n\nRun 'dx-app session --help' for usage.\n"
            ),
        }
    }
}

/// Builds the exit-1 result for a runtime failure.
fn runtime_error(message: &str, json_mode: bool) -> CliRun {
    if json_mode {
        let value = json!({ "ok": false, "error": message });
        CliRun {
            code: 1,
            stdout: format!("{}\n", pretty(&value)),
            stderr: String::new(),
        }
    } else {
        CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("dx-app session: {message}\n"),
        }
    }
}

fn pretty(value: &Value) -> String {
    dx_core::serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// Human-readable usage text for `dx-app session`.
fn usage_text() -> &'static str {
    r#"DroidExtend dx-app session -- replay-driven streaming session (stage 3: protocol-and-session)

USAGE:
    dx-app session run --replay FILE [OPTIONS]
    dx-app session help

OPTIONS:
    --replay <FILE>          Replay capture file to stream (required)
    --fps <N>                Stream frame rate (default: 60)
    --width <N>              Frame width in pixels (default: 1920)
    --height <N>             Frame height in pixels (default: 1080)
    --port <N>               TCP listen port (default: 27183; 0 picks a free port)
    --duration <SEC>         How long to run before stopping (default: 20; > 0)
    --loop / --no-loop       Loop the replay file (default: --loop)
    --stall-after <SEC>      Make the replay capture stall after SEC seconds
    --die-after <SEC>        Make the replay capture die after SEC seconds
    --encoder <NAME>         Encoder name used in the quality note (default: h264_nvenc)
    --rate-control <NAME>    Rate control used in the quality note (default: vbr)
    --quality <N>            Quality value used in the quality note (default: 20)
    --bitrate <N>            Bitrate in Mbps used in the quality note (default: 40)
    --note <TEXT>            Override the generated quality note
    --match-phone / --no-match-phone
                             Cap the stream rate by the phone panel rate (default: on)
    --keep-link              Keep the adb reverse tunnel alive via AdbLinkManager
    --no-keep-link           Do not run the keep-link manager (default)
    --ensure-reverse         Run 'adb reverse' for the stream ports before starting
    --launch                 Force-stop, then start the phone app once listening
    --keep-app               Do not force-stop the phone app on exit
    --component <NAME>       Activity component for --launch (default: com.droidextend/.MainActivity)
    --serial <SERIAL>        Target device serial (default: pick the only ready device)
    --adb <PATH>             Path to adb (default: auto-detect)
    --root <DIR>             Installation root used to locate bundled tools
    --force-stop-on-exit     Force-stop the phone app when the session ends
                             (--launch implies this unless --keep-app is given)
    --log <PATH>             Append log lines (HH:MM:SS [INFO] text) to PATH
    --json                   Print only the final JSON summary on stdout
    --quiet                  Do not print log lines to stderr
    --no-log                 Disable stderr and log-file output; summary.logs still records lines
    --help, -h               Show this help, then exit

The session starts a loopback stream server, streams the replay capture and runs
for --duration seconds (or until the session enters the failed state). With
--json, stdout carries only the summary object; log lines go to stderr and to
--log, and are always collected in summary.logs.

Exit codes: 0 success, 1 runtime error, 2 usage error.
"#
}

/// Parsed options of `session run`.
#[derive(Debug, Clone)]
struct RunOptions {
    replay: PathBuf,
    fps: u32,
    width: u32,
    height: u32,
    port: u16,
    duration: f64,
    loop_playback: bool,
    stall_after: Option<f64>,
    die_after: Option<f64>,
    encoder: String,
    rate_control: String,
    quality: u32,
    bitrate: u32,
    note: Option<String>,
    match_phone: bool,
    keep_link: bool,
    ensure_reverse: bool,
    launch: bool,
    keep_app: bool,
    component: String,
    serial: Option<String>,
    adb: Option<PathBuf>,
    root: Option<PathBuf>,
    force_stop_on_exit: bool,
    log: Option<PathBuf>,
    json: bool,
    quiet: bool,
    no_log: bool,
}

fn default_run_options() -> RunOptions {
    RunOptions {
        replay: PathBuf::new(),
        fps: 60,
        width: 1920,
        height: 1080,
        port: DEFAULT_PORT,
        duration: DEFAULT_DURATION_SECS,
        loop_playback: true,
        stall_after: None,
        die_after: None,
        encoder: "h264_nvenc".to_string(),
        rate_control: "vbr".to_string(),
        quality: 20,
        bitrate: 40,
        note: None,
        match_phone: true,
        keep_link: false,
        ensure_reverse: false,
        launch: false,
        keep_app: false,
        component: DEFAULT_COMPONENT.to_string(),
        serial: None,
        adb: None,
        root: None,
        force_stop_on_exit: false,
        log: None,
        json: false,
        quiet: false,
        no_log: false,
    }
}

fn parse_u32_option(value: &str, flag: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("invalid value '{value}' for {flag}: expected a non-negative integer"))
}

fn parse_u16_option(value: &str, flag: &str) -> Result<u16, String> {
    value.parse::<u16>().map_err(|_| {
        format!("invalid value '{value}' for {flag}: expected an integer in 0..=65535")
    })
}

fn parse_seconds_option(value: &str, flag: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("invalid value '{value}' for {flag}: expected a number of seconds"))?;
    if !parsed.is_finite() || parsed < 0.0 {
        return Err(format!(
            "invalid value '{value}' for {flag}: expected a non-negative number of seconds"
        ));
    }
    if parsed > MAX_SECONDS {
        return Err(format!(
            "invalid value '{value}' for {flag}: must be at most {MAX_SECONDS} seconds"
        ));
    }
    Ok(parsed)
}

fn take_option_value(
    tokens: &[String],
    index: &mut usize,
    inline: Option<String>,
    flag: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    tokens
        .get(*index)
        .cloned()
        .ok_or_else(|| format!("option {flag} requires a value"))
}

fn parse_run_options(tokens: &[String]) -> Result<RunOptions, String> {
    let mut options = default_run_options();
    let mut replay: Option<String> = None;
    let mut duration: Option<f64> = None;
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        let (name, inline) = match token.split_once('=') {
            Some((name, value)) if token.starts_with("--") => (name, Some(value.to_string())),
            _ => (token.as_str(), None),
        };
        match name {
            "--replay" => {
                replay = Some(take_option_value(tokens, &mut index, inline, name)?);
            }
            "--fps" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let parsed = parse_u32_option(&value, name)?;
                if parsed == 0 {
                    return Err("option --fps must be greater than 0".to_string());
                }
                options.fps = parsed;
            }
            "--width" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let parsed = parse_u32_option(&value, name)?;
                if parsed == 0 {
                    return Err("option --width must be greater than 0".to_string());
                }
                options.width = parsed;
            }
            "--height" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let parsed = parse_u32_option(&value, name)?;
                if parsed == 0 {
                    return Err("option --height must be greater than 0".to_string());
                }
                options.height = parsed;
            }
            "--port" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.port = parse_u16_option(&value, name)?;
            }
            "--duration" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let parsed = parse_seconds_option(&value, name)?;
                if !parsed.is_finite() || parsed <= 0.0 {
                    return Err("option --duration must be greater than 0".to_string());
                }
                duration = Some(parsed);
            }
            "--stall-after" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.stall_after = Some(parse_seconds_option(&value, name)?);
            }
            "--die-after" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.die_after = Some(parse_seconds_option(&value, name)?);
            }
            "--encoder" => {
                options.encoder = take_option_value(tokens, &mut index, inline, name)?;
            }
            "--rate-control" => {
                options.rate_control = take_option_value(tokens, &mut index, inline, name)?;
            }
            "--quality" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.quality = parse_u32_option(&value, name)?;
            }
            "--bitrate" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.bitrate = parse_u32_option(&value, name)?;
            }
            "--note" => {
                options.note = Some(take_option_value(tokens, &mut index, inline, name)?);
            }
            "--component" => {
                options.component = take_option_value(tokens, &mut index, inline, name)?;
            }
            "--serial" => {
                options.serial = Some(take_option_value(tokens, &mut index, inline, name)?);
            }
            "--adb" => {
                options.adb = Some(PathBuf::from(take_option_value(
                    tokens, &mut index, inline, name,
                )?));
            }
            "--root" => {
                options.root = Some(PathBuf::from(take_option_value(
                    tokens, &mut index, inline, name,
                )?));
            }
            "--log" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.log = Some(PathBuf::from(value));
            }
            "--loop" => {
                reject_inline(inline, name)?;
                options.loop_playback = true;
            }
            "--no-loop" => {
                reject_inline(inline, name)?;
                options.loop_playback = false;
            }
            "--match-phone" => {
                reject_inline(inline, name)?;
                options.match_phone = true;
            }
            "--no-match-phone" => {
                reject_inline(inline, name)?;
                options.match_phone = false;
            }
            "--keep-link" => {
                reject_inline(inline, name)?;
                options.keep_link = true;
            }
            "--no-keep-link" => {
                reject_inline(inline, name)?;
                options.keep_link = false;
            }
            "--ensure-reverse" => {
                reject_inline(inline, name)?;
                options.ensure_reverse = true;
            }
            "--launch" => {
                reject_inline(inline, name)?;
                options.launch = true;
            }
            "--keep-app" => {
                reject_inline(inline, name)?;
                options.keep_app = true;
            }
            "--force-stop-on-exit" => {
                reject_inline(inline, name)?;
                options.force_stop_on_exit = true;
            }
            "--json" => {
                reject_inline(inline, name)?;
                options.json = true;
            }
            "--quiet" => {
                reject_inline(inline, name)?;
                options.quiet = true;
            }
            "--no-log" => {
                reject_inline(inline, name)?;
                options.no_log = true;
            }
            other => {
                return Err(format!("unknown option '{other}'"));
            }
        }
        index += 1;
    }
    let Some(replay) = replay else {
        return Err("missing required option --replay <FILE>".to_string());
    };
    if replay.is_empty() {
        return Err("option --replay requires a non-empty path".to_string());
    }
    options.replay = PathBuf::from(replay);
    if let Some(duration) = duration {
        options.duration = duration;
    }
    Ok(options)
}

fn reject_inline(inline: Option<String>, flag: &str) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("option {flag} does not take a value"));
    }
    Ok(())
}

/// Collects log lines, writes them to stderr and an optional file, and tracks
/// CLI-level warnings for the summary.
struct SessionLog {
    lines: Mutex<Vec<String>>,
    file: Mutex<Option<File>>,
    warnings: Mutex<Vec<String>>,
    console: bool,
}

impl SessionLog {
    fn open(path: Option<&Path>, quiet: bool, no_log: bool) -> Result<Self, String> {
        let file = if no_log {
            None
        } else {
            match path {
                Some(path) => Some(Self::open_file(path)?),
                None => None,
            }
        };
        Ok(Self {
            lines: Mutex::new(Vec::new()),
            file: Mutex::new(file),
            warnings: Mutex::new(Vec::new()),
            console: !quiet && !no_log,
        })
    }

    fn open_file(path: &Path) -> Result<File, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| {
                    format!("cannot create log directory {}: {err}", parent.display())
                })?;
            }
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|err| format!("cannot open log file {}: {err}", path.display()))
    }

    fn write(&self, level: &str, text: &str) {
        let stamp = format_log_time(now_unix_ms());
        let mut lines = self
            .lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for raw in text.split('\n') {
            let line = raw.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let formatted = format!("{stamp} [{level}] {line}");
            lines.push(formatted.clone());
            if let Some(file) = file.as_mut() {
                let _ = writeln!(file, "{formatted}");
                let _ = file.flush();
            }
            if self.console {
                eprintln!("{formatted}");
            }
        }
    }

    fn info(&self, text: &str) {
        self.write("INFO", text);
    }

    fn warn(&self, text: &str) {
        self.write("WARN", text);
        let mut warnings = self
            .warnings
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        warnings.push(text.to_string());
    }

    fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

/// Builds an adb facade for `root` and an optional explicit adb path.
fn make_adb(root: &Path, adb_path: Option<&Path>) -> Result<Adb, String> {
    let mut config = AdbConfig::from_root(root);
    if let Some(path) = adb_path {
        config = config.with_adb_path(path.to_path_buf());
    }
    Adb::new(config).map_err(|err| format!("adb: {err}"))
}

/// Resolves the target device serial for `--ensure-reverse`, `--launch` and
/// `--force-stop-on-exit`.
fn resolve_serial(adb: &Adb, pinned: Option<&str>, cancel: &CancelToken) -> Result<String, String> {
    let device = match pinned {
        Some(serial) => find_device_pinned(adb, serial, cancel)
            .map_err(|failure| format!("device {serial}: {}", failure.diagnostic()))?,
        None => find_device(adb, cancel)
            .map_err(|failure| format!("device: {}", failure.diagnostic()))?,
    };
    Ok(device.serial)
}

/// Runs the session and returns the summary JSON value.
///
/// `Ok(summary)` is returned whenever the session ran to completion; the
/// summary's `ok` field is false when the session failed mid-run (the caller
/// then exits 1). `Err(message)` covers failures before the run loop.
fn run_runtime(options: &RunOptions, log: &Arc<SessionLog>) -> Result<Value, String> {
    let replay_config = ReplayConfig {
        fps: options.fps,
        loop_playback: options.loop_playback,
        stall_after: options.stall_after.map(Duration::from_secs_f64),
        die_after: options.die_after.map(Duration::from_secs_f64),
        backend: "replay".to_string(),
    };
    let replay = ReplayCapture::from_file(
        &options.replay,
        options.width,
        options.height,
        replay_config,
    )
    .map_err(|err| {
        format!(
            "cannot load replay file {}: {err}",
            options.replay.display()
        )
    })?;

    let cancel = CancelToken::new();
    let root = options
        .root
        .clone()
        .unwrap_or_else(|| PathResolver::from_process().root().to_path_buf());
    let needs_device =
        options.ensure_reverse || options.launch || options.force_stop_on_exit || options.keep_link;

    let mut adb: Option<Adb> = None;
    let mut serial: Option<String> = None;
    if needs_device {
        let instance = make_adb(&root, options.adb.as_deref())?;
        if options.ensure_reverse || options.launch || options.force_stop_on_exit {
            serial = Some(resolve_serial(
                &instance,
                options.serial.as_deref(),
                &cancel,
            )?);
        }
        adb = Some(instance);
    }

    if options.ensure_reverse {
        let adb_ref = adb
            .as_ref()
            .ok_or_else(|| "adb is not available".to_string())?;
        let target_serial = serial
            .as_deref()
            .ok_or_else(|| "no device serial resolved".to_string())?;
        let report = ensure_reverse(
            adb_ref,
            target_serial,
            &DEFAULT_REVERSE_MAPPINGS,
            &NoopSink,
            &cancel,
        )
        .map_err(|err| format!("ensure-reverse failed: {err}"))?;
        if !report.all_ok() {
            let attempts = report
                .attempts
                .iter()
                .map(|attempt| {
                    format!(
                        "tcp:{} add={:?} remove={:?}",
                        attempt.mapping.remote, attempt.add_code, attempt.remove_code
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "ensure-reverse failed on {target_serial}: {attempts}"
            ));
        }
        log.info(&format!("ensure-reverse: ok (serial {target_serial})"));
    }

    let note = match &options.note {
        Some(note) => note.clone(),
        None => quality_note(
            &options.encoder,
            &options.rate_control,
            options.quality,
            options.bitrate,
            None,
        ),
    };
    let server_config = ServerConfig {
        port: options.port,
        ..ServerConfig::default()
    };
    let config = SessionConfig {
        server: server_config,
        width: options.width,
        height: options.height,
        fps: options.fps,
        encoder: options.encoder.clone(),
        note,
        match_phone: options.match_phone,
        // The replay source is instant and harmless; start it on the first
        // tick instead of waiting for a phone that may never connect.
        capture_boot_wait: Duration::ZERO,
        ..SessionConfig::default()
    };

    let sink: LogSink = {
        let log = Arc::clone(log);
        Arc::new(move |line: &str| log.info(line))
    };
    let link: Option<Arc<dyn LinkManager>> = if options.keep_link {
        let link_adb = make_adb(&root, options.adb.as_deref())?;
        Some(Arc::new(AdbLinkManager::new(
            link_adb,
            options.serial.clone(),
            Arc::clone(&sink),
        )))
    } else {
        None
    };

    let deps = SessionDeps {
        capture: Arc::new(replay) as Arc<dyn CaptureSource>,
        link,
        clock: Arc::new(SystemClock),
        log: Arc::clone(&sink),
    };

    let run_started = monotonic_ms();
    let handle = SessionHandle::spawn(config, deps)
        .map_err(|err| format!("cannot start session supervisor: {err}"))?;
    let started = match handle.start(START_TIMEOUT) {
        Ok(report) => report,
        Err(err) => {
            let _ = handle.shutdown(SHUTDOWN_TIMEOUT);
            return Err(format!("session start failed: {err}"));
        }
    };
    if options.launch {
        let adb_ref = adb
            .as_ref()
            .ok_or_else(|| "adb is not available".to_string())?;
        let target_serial = serial
            .as_deref()
            .ok_or_else(|| "no device serial resolved".to_string())?;
        match adb_ref.force_stop(target_serial, DEFAULT_PACKAGE, &cancel) {
            Ok(output) if output.code == Some(0) => {
                log.info(&format!("launch: force-stop {DEFAULT_PACKAGE}"));
            }
            Ok(output) => log.warn(&format!(
                "launch: force-stop {DEFAULT_PACKAGE} returned code {:?}: {}",
                output.code,
                output.text.trim()
            )),
            Err(err) => log.warn(&format!(
                "launch: force-stop {DEFAULT_PACKAGE} failed: {err}"
            )),
        }
        std::thread::sleep(LAUNCH_DELAY);
        match adb_ref.start_app(target_serial, &options.component, &cancel) {
            Ok(output) if output.code == Some(0) => {
                log.info(&format!("launch: started {}", options.component));
            }
            Ok(output) => log.warn(&format!(
                "launch: start {} returned code {:?}: {}",
                options.component,
                output.code,
                output.text.trim()
            )),
            Err(err) => log.warn(&format!(
                "launch: start {} failed: {err}",
                options.component
            )),
        }
    }

    let duration = Duration::from_secs_f64(options.duration);
    let deadline = Instant::now() + duration;
    let mut failure: Option<String> = None;
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(RUN_POLL));
        match handle.snapshot() {
            Ok(snapshot) => {
                if snapshot.state == SessionState::Failed {
                    failure = Some("session entered the failed state".to_string());
                    break;
                }
            }
            Err(err) => {
                failure = Some(format!("session snapshot failed: {err}"));
                break;
            }
        }
    }

    let stop_report = match handle.stop(STOP_TIMEOUT) {
        Ok(report) => report,
        Err(err) => {
            let _ = handle.shutdown(SHUTDOWN_TIMEOUT);
            return Err(format!("session stop failed: {err}"));
        }
    };
    let snapshot = handle
        .snapshot()
        .map_err(|err| format!("session snapshot failed: {err}"))?;
    let elapsed_ms = monotonic_ms().saturating_sub(run_started);
    if let Err(err) = handle.shutdown(SHUTDOWN_TIMEOUT) {
        log.warn(&format!("session shutdown failed: {err}"));
    }

    let should_force_stop = (options.launch || options.force_stop_on_exit) && !options.keep_app;
    if should_force_stop {
        if let (Some(adb_ref), Some(target_serial)) = (adb.as_ref(), serial.as_deref()) {
            match adb_ref.force_stop(target_serial, DEFAULT_PACKAGE, &cancel) {
                Ok(output) if output.code == Some(0) => {
                    log.info(&format!("exit: force-stop {DEFAULT_PACKAGE}"));
                }
                Ok(output) => log.warn(&format!(
                    "exit: force-stop {DEFAULT_PACKAGE} returned code {:?}: {}",
                    output.code,
                    output.text.trim()
                )),
                Err(err) => log.warn(&format!("exit: force-stop {DEFAULT_PACKAGE} failed: {err}")),
            }
        }
    }

    if let Some(message) = &failure {
        log.warn(&format!("session failure: {message}"));
    }

    let parts = SummaryParts {
        snapshot: &snapshot,
        started: &started,
        stop: &stop_report,
        options,
        elapsed_ms,
        failure: failure.as_deref(),
        logs: log.lines(),
        warnings: log.warnings(),
    };
    Ok(build_summary(&parts))
}

/// Inputs needed to assemble the summary JSON object.
struct SummaryParts<'a> {
    snapshot: &'a SessionSnapshot,
    started: &'a StartReport,
    stop: &'a StopReport,
    options: &'a RunOptions,
    elapsed_ms: u64,
    failure: Option<&'a str>,
    logs: Vec<String>,
    warnings: Vec<String>,
}

fn build_summary(parts: &SummaryParts<'_>) -> Value {
    let snapshot = parts.snapshot;
    let server = &snapshot.server_stats;
    let client = &snapshot.client;
    let capture = &snapshot.capture;
    let link = &snapshot.link;
    let port = if parts.started.port != 0 {
        parts.started.port
    } else {
        snapshot.port
    };
    let last_stats = match &client.stats {
        Some(stats) => json!({
            "recv_fps": stats.recv_fps,
            "shown_fps": stats.shown_fps,
            "kbps": stats.kbps,
            "latency_ms": stats.latency_ms,
        }),
        None => Value::Null,
    };
    let portrait = match client.portrait {
        Some(value) => json!(value),
        None => Value::Null,
    };
    let stats_age_ms = match client.stats_age_ms {
        Some(value) => json!(value),
        None => Value::Null,
    };
    let events: Vec<Value> = snapshot.events.iter().map(event_json).collect();
    let mut summary = json!({
        "ok": parts.failure.is_none(),
        "version": VERSION,
        "stage": STAGE,
        "stage_name": STAGE_NAME,
        "port": port,
        "duration_requested_ms": (parts.options.duration * 1000.0).round() as u64,
        "elapsed_ms": parts.elapsed_ms,
        "state": snapshot.state.as_str(),
        "ever_client": snapshot.ever_client,
        "clients_total": snapshot.clients_total,
        "reconnects": snapshot.reconnects,
        "keyframe_requests": snapshot.keyframe_requests,
        "frames_sent": server.sent,
        "bytes_sent": server.bytes,
        "dropped": server.dropped,
        "slow": server.slow,
        "server": {
            "sent": server.sent,
            "dropped": server.dropped,
            "bytes": server.bytes,
            "clients": server.clients,
            "slow": server.slow,
            "send_ms": server.send_ms,
        },
        "capture": {
            "active": capture.active,
            "backend": capture.backend.clone().map_or(Value::Null, Value::String),
            "width": capture.width,
            "height": capture.height,
            "fps": capture.fps,
            "frames": capture.frames,
            "bytes": capture.bytes,
            "capture_fps": snapshot.capture_fps,
            "capture_mbps": snapshot.capture_mbps,
        },
        "client": {
            "connected": client.connected,
            "hz": client.hz,
            "portrait": portrait,
            "keyframe_requests": client.keyframe_requests,
            "last_stats": last_stats,
            "stats_age_ms": stats_age_ms,
        },
        "link": {
            "enabled": link.enabled,
            "serial": link.serial.clone().map_or(Value::Null, Value::String),
            "link_back": link.link_back,
            "repairs": link.repairs,
            "attempts": link.attempts,
        },
        "recoveries": snapshot.recoveries,
        "last_stats_line": snapshot.last_stats_line.clone().map_or(Value::Null, Value::String),
        "events": events,
        "logs": parts.logs.clone(),
        "stop": {
            "already_stopped": parts.stop.already_stopped,
            "elapsed_ms": parts.stop.elapsed_ms,
            "server_stop_ms": parts.stop.server_stop_ms,
            "capture_stop_ms": parts.stop.capture_stop_ms,
            "state": parts.stop.state.as_str(),
        },
        "warnings": parts.warnings.clone(),
    });
    if let Some(message) = parts.failure {
        if let Some(object) = summary.as_object_mut() {
            object.insert("error".to_string(), Value::String(message.to_string()));
        }
    }
    summary
}

/// Serializes one session event to the summary event shape.
fn event_json(event: &SessionEvent) -> Value {
    let (kind, detail) = match &event.kind {
        SessionEventKind::StateChanged { from, to } => (
            "state_changed",
            format!("{}->{}", from.as_str(), to.as_str()),
        ),
        SessionEventKind::ClientConnected { addr, hz } => {
            ("client_connected", format!("{addr} hz={hz}"))
        }
        SessionEventKind::ClientDisconnected => ("client_disconnected", String::new()),
        SessionEventKind::CaptureStarted {
            backend,
            width,
            height,
            fps,
        } => (
            "capture_started",
            format!("{backend} {width}x{height}@{fps}"),
        ),
        SessionEventKind::CaptureLost { reason } => ("capture_lost", reason.clone()),
        SessionEventKind::CaptureRecovered {
            backend,
            width,
            height,
            fps,
        } => (
            "capture_recovered",
            format!("{backend} {width}x{height}@{fps}"),
        ),
        SessionEventKind::CaptureRestartFailed { error } => {
            ("capture_restart_failed", error.clone())
        }
        SessionEventKind::KeyframeRequested => ("keyframe_requested", String::new()),
        SessionEventKind::LinkRepair { ok, serial } => (
            "link_repair",
            format!("ok={ok} serial={}", serial.as_deref().unwrap_or("-")),
        ),
        SessionEventKind::OrientationHint { text } => ("orientation_hint", text.clone()),
        SessionEventKind::Stats { line } => ("stats", line.clone()),
        SessionEventKind::Stopping => ("stopping", String::new()),
        SessionEventKind::Stopped => ("stopped", String::new()),
    };
    json!({
        "seq": event.seq,
        "at_ms": event.at_ms,
        "kind": kind,
        "detail": detail,
    })
}

/// Renders a compact human-readable summary for the non-`--json` mode.
fn human_summary(summary: &Value) -> String {
    let value_text = |key: &str| match summary.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => "-".to_string(),
        Some(other) => other.to_string(),
    };
    let nested_text = |parent: &str, key: &str| match summary.get(parent) {
        Some(Value::Object(map)) => match map.get(key) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Null) | None => "-".to_string(),
            Some(other) => other.to_string(),
        },
        _ => "-".to_string(),
    };
    let mut lines = Vec::new();
    lines.push("dx-app session summary".to_string());
    lines.push(format!("ok: {}", value_text("ok")));
    lines.push(format!(
        "version: {} (stage {}: {})",
        value_text("version"),
        value_text("stage"),
        value_text("stage_name")
    ));
    lines.push(format!("port: {}", value_text("port")));
    lines.push(format!("state: {}", value_text("state")));
    lines.push(format!(
        "duration_requested_ms: {}",
        value_text("duration_requested_ms")
    ));
    lines.push(format!("elapsed_ms: {}", value_text("elapsed_ms")));
    lines.push(format!("ever_client: {}", value_text("ever_client")));
    lines.push(format!("clients_total: {}", value_text("clients_total")));
    lines.push(format!("reconnects: {}", value_text("reconnects")));
    lines.push(format!(
        "keyframe_requests: {}",
        value_text("keyframe_requests")
    ));
    lines.push(format!("frames_sent: {}", value_text("frames_sent")));
    lines.push(format!("bytes_sent: {}", value_text("bytes_sent")));
    lines.push(format!("dropped: {}", value_text("dropped")));
    lines.push(format!("slow: {}", value_text("slow")));
    lines.push(format!(
        "capture: {} {}x{}@{} active={} frames={} bytes={} fps={} mbps={}",
        nested_text("capture", "backend"),
        nested_text("capture", "width"),
        nested_text("capture", "height"),
        nested_text("capture", "fps"),
        nested_text("capture", "active"),
        nested_text("capture", "frames"),
        nested_text("capture", "bytes"),
        nested_text("capture", "capture_fps"),
        nested_text("capture", "capture_mbps")
    ));
    lines.push(format!(
        "client: connected={} hz={} portrait={} keyframe_requests={} last_stats={} stats_age_ms={}",
        nested_text("client", "connected"),
        nested_text("client", "hz"),
        nested_text("client", "portrait"),
        nested_text("client", "keyframe_requests"),
        nested_text("client", "last_stats"),
        nested_text("client", "stats_age_ms")
    ));
    lines.push(format!(
        "link: enabled={} serial={} link_back={} repairs={} attempts={}",
        nested_text("link", "enabled"),
        nested_text("link", "serial"),
        nested_text("link", "link_back"),
        nested_text("link", "repairs"),
        nested_text("link", "attempts")
    ));
    lines.push(format!("recoveries: {}", value_text("recoveries")));
    lines.push(format!(
        "last_stats_line: {}",
        value_text("last_stats_line")
    ));
    lines.push(format!(
        "stop: elapsed_ms={} server_stop_ms={} capture_stop_ms={} already_stopped={} state={}",
        nested_text("stop", "elapsed_ms"),
        nested_text("stop", "server_stop_ms"),
        nested_text("stop", "capture_stop_ms"),
        nested_text("stop", "already_stopped"),
        nested_text("stop", "state")
    ));
    let event_count = summary
        .get("events")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let log_count = summary
        .get("logs")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let warning_count = summary
        .get("warnings")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    lines.push(format!(
        "events: {event_count} logs: {log_count} warnings: {warning_count}"
    ));
    if let Some(error) = summary.get("error").and_then(Value::as_str) {
        lines.push(format!("error: {error}"));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn parses_defaults_with_required_replay() {
        let options = parse_run_options(&strings(&["--replay", "clip.h264"])).unwrap();
        assert_eq!(options.replay, PathBuf::from("clip.h264"));
        assert_eq!(options.fps, 60);
        assert_eq!(options.width, 1920);
        assert_eq!(options.height, 1080);
        assert_eq!(options.port, 27183);
        assert_eq!(options.duration, 20.0);
        assert!(options.loop_playback);
        assert_eq!(options.encoder, "h264_nvenc");
        assert_eq!(options.rate_control, "vbr");
        assert_eq!(options.quality, 20);
        assert_eq!(options.bitrate, 40);
        assert!(options.note.is_none());
        assert!(options.match_phone);
        assert!(!options.keep_link);
        assert!(!options.ensure_reverse);
        assert!(!options.launch);
        assert!(!options.keep_app);
        assert_eq!(options.component, "com.droidextend/.MainActivity");
        assert!(!options.force_stop_on_exit);
        assert!(!options.json);
        assert!(!options.quiet);
        assert!(!options.no_log);
    }

    #[test]
    fn parses_flags_and_inline_values() {
        let options = parse_run_options(&strings(&[
            "--replay=clip.h264",
            "--fps",
            "30",
            "--width=640",
            "--height",
            "480",
            "--port",
            "0",
            "--duration",
            "0.5",
            "--no-loop",
            "--stall-after",
            "0.2",
            "--die-after=1.5",
            "--encoder",
            "libx264",
            "--rate-control",
            "cbr",
            "--quality",
            "23",
            "--bitrate",
            "8",
            "--note",
            "custom note",
            "--no-match-phone",
            "--keep-link",
            "--ensure-reverse",
            "--launch",
            "--keep-app",
            "--component",
            "com.example/.Main",
            "--serial",
            "abc",
            "--adb",
            "adb.exe",
            "--root",
            "root",
            "--force-stop-on-exit",
            "--log",
            "session.log",
            "--json",
            "--quiet",
            "--no-log",
        ]))
        .unwrap();
        assert_eq!(options.replay, PathBuf::from("clip.h264"));
        assert_eq!(options.fps, 30);
        assert_eq!(options.width, 640);
        assert_eq!(options.height, 480);
        assert_eq!(options.port, 0);
        assert_eq!(options.duration, 0.5);
        assert!(!options.loop_playback);
        assert_eq!(options.stall_after, Some(0.2));
        assert_eq!(options.die_after, Some(1.5));
        assert_eq!(options.encoder, "libx264");
        assert_eq!(options.rate_control, "cbr");
        assert_eq!(options.quality, 23);
        assert_eq!(options.bitrate, 8);
        assert_eq!(options.note.as_deref(), Some("custom note"));
        assert!(!options.match_phone);
        assert!(options.keep_link);
        assert!(options.ensure_reverse);
        assert!(options.launch);
        assert!(options.keep_app);
        assert_eq!(options.component, "com.example/.Main");
        assert_eq!(options.serial.as_deref(), Some("abc"));
        assert_eq!(options.adb, Some(PathBuf::from("adb.exe")));
        assert_eq!(options.root, Some(PathBuf::from("root")));
        assert!(options.force_stop_on_exit);
        assert_eq!(options.log, Some(PathBuf::from("session.log")));
        assert!(options.json);
        assert!(options.quiet);
        assert!(options.no_log);
    }

    #[test]
    fn last_flag_wins_for_pairs() {
        let options = parse_run_options(&strings(&[
            "--replay",
            "a.h264",
            "--no-loop",
            "--loop",
            "--keep-link",
            "--no-keep-link",
        ]))
        .unwrap();
        assert!(options.loop_playback);
        assert!(!options.keep_link);
    }

    #[test]
    fn rejects_missing_or_bad_values() {
        assert!(parse_run_options(&strings(&[]))
            .unwrap_err()
            .contains("--replay"));
        assert!(parse_run_options(&strings(&["--replay"]))
            .unwrap_err()
            .contains("requires a value"));
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--duration", "0"]))
                .unwrap_err()
                .contains("--duration")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--duration", "soon"]))
                .unwrap_err()
                .contains("--duration")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--port", "70000"]))
                .unwrap_err()
                .contains("--port")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--fps", "0"]))
                .unwrap_err()
                .contains("--fps")
        );
        assert!(parse_run_options(&strings(&["--replay", "a", "--json=1"]))
            .unwrap_err()
            .contains("does not take a value"));
        assert!(parse_run_options(&strings(&["--replay", "a", "--bogus"]))
            .unwrap_err()
            .contains("unknown option"));
    }

    #[test]
    fn usage_and_help_exit_zero() {
        let help = run_session_cli_real(&[OsString::from("--help")]);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app session run --replay FILE"));
        let help_cmd = run_session_cli_real(&[OsString::from("help")]);
        assert_eq!(help_cmd.code, 0);
        assert_eq!(help_cmd.stdout, help.stdout);
        let run_help = run_session_cli_real(&[OsString::from("run"), OsString::from("--help")]);
        assert_eq!(run_help.code, 0);
        assert!(run_help.stdout.contains("--duration"));
        let json_help = run_session_cli_real(&[OsString::from("--json"), OsString::from("--help")]);
        assert_eq!(json_help.code, 0);
        assert!(json_help.stdout.contains("USAGE:"));
    }

    #[test]
    fn usage_errors_exit_two() {
        let missing_command = run_session_cli_real(&[]);
        assert_eq!(missing_command.code, 2);
        assert!(missing_command.stderr.contains("missing subcommand"));
        let unknown = run_session_cli_real(&[OsString::from("bogus")]);
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        let missing_replay = run_session_cli_real(&[OsString::from("run")]);
        assert_eq!(missing_replay.code, 2);
        assert!(missing_replay.stderr.contains("--replay"));
        let json_missing = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--json"),
            OsString::from("--port"),
            OsString::from("0"),
        ]);
        assert_eq!(json_missing.code, 2);
        assert!(json_missing.stderr.is_empty());
        let value: Value = dx_core::serde_json::from_str(&json_missing.stdout).unwrap();
        assert_eq!(value["ok"], json!(false));
        assert!(value["error"].as_str().unwrap().contains("--replay"));
    }

    #[test]
    fn runtime_error_for_missing_replay_reports_json() {
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            OsString::from("definitely-missing-file.h264"),
            OsString::from("--json"),
            OsString::from("--quiet"),
        ]);
        assert_eq!(run.code, 1);
        assert!(run.stderr.is_empty());
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(false));
        assert!(value["error"]
            .as_str()
            .unwrap()
            .contains("definitely-missing-file.h264"));
    }

    #[test]
    fn dispatch_skips_stage1_option_values() {
        let args = strings(&["--log", "session", "device", "info"]);
        assert!(dispatch_tokens(&args).is_none());
        let args = strings(&["--data-dir", "session", "session", "run", "--replay", "x"]);
        let tokens = dispatch_tokens(&args).unwrap();
        assert_eq!(
            tokens,
            vec![
                OsString::from("--data-dir"),
                OsString::from("session"),
                OsString::from("run"),
                OsString::from("--replay"),
                OsString::from("x"),
            ]
        );
        let args = strings(&["help", "session"]);
        let tokens = dispatch_tokens(&args).unwrap();
        assert_eq!(tokens, vec![OsString::from("help")]);
    }
}
