//! `dx-app session` - streaming session runner (stage 3 replay, stage 5 capture, stage 6 touch).
//!
//! `session run` either replays an Annex-B file (`--replay`) or runs a real
//! capture backend through `dx-media` (`--capture`), starts a real `dx-session`
//! stream server on loopback and keeps the session alive for `--duration`
//! seconds (or until the session enters the failed state). `--trace` writes a
//! per-event JSONL trace (capture / native_perf / session_start / send /
//! summary). With `--json` stdout carries only the final JSON summary; log
//! lines go to stderr, to the optional `--log` file, and always into
//! `summary.logs` for evidence.
//!
//! `--touch on` additionally starts the stage-6 touch input server (`dx-input`),
//! either from the beginning or toggled at runtime with `--touch-toggle-at`; the
//! summary gains a `touch` snapshot object.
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::clock::{format_log_time, monotonic_ms, now_unix_ms, SystemClock};
use dx_core::paths::PathResolver;
use dx_core::serde_json::{json, Value};
use dx_core::{STAGE, STAGE_NAME, VERSION};
use dx_device::adb::{Adb, AdbConfig};
use dx_device::devices::{find_device, find_device_pinned};
use dx_device::messages::NoopSink;
use dx_device::reverse::{ensure_reverse, session_reverse_mappings, ReverseMapping};
use dx_device::transport::CancelToken;
use dx_device::{DEFAULT_COMPONENT, DEFAULT_PACKAGE};
use dx_input::auth::AuthMode;
use dx_input::InjectMode;
use dx_media::{BackendPreference, Codec, MediaCapture, MediaConfig, RateControl, TraceEvent};
use dx_protocol::touch::ScreenRect;
use dx_session::capture::CaptureSource;
use dx_session::keep_link::{AdbLinkManager, LinkManager};
use dx_session::media_source::MediaCaptureSource;
use dx_session::note::quality_note;
use dx_session::replay::{ReplayCapture, ReplayConfig};
use dx_session::server::ServerConfig;
use dx_session::session::{
    SessionConfig, SessionDeps, SessionEvent, SessionEventKind, SessionHandle, SessionSnapshot,
    StartReport, StopReport,
};
use dx_session::state::SessionState;
use dx_session::trace::{json_string, summary_line, TraceWriter};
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
    r#"DroidExtend dx-app session -- replay or live-capture streaming session (stages 3/5/6)

USAGE:
    dx-app session run --replay FILE [OPTIONS]
    dx-app session run --capture auto|native|ddagrab|gdigrab [OPTIONS]
    dx-app session help

SOURCE (exactly one is required):
    --replay <FILE>          Replay capture file to stream (stage 3 path)
    --capture <MODE>         Live capture backend: auto, native, ddagrab or gdigrab
                             (mutually exclusive with --replay)

OPTIONS:
    --fps <N>                Stream frame rate (default: 60)
    --width <N>              Frame width in pixels (default: 1920)
    --height <N>             Frame height in pixels (default: 1080)
    --port <N>               TCP listen port (default: 27183; 0 picks a free port)
    --duration <SEC>         How long to run before stopping (default: 20; > 0)
    --loop / --no-loop       Loop the replay file (default: --loop; --replay only)
    --stall-after <SEC>      Make the replay capture stall after SEC seconds (--replay only)
    --die-after <SEC>        Make the replay capture die after SEC seconds (--replay only)
    --encoder <NAME>         Encoder name (capture: default h264_nvenc; replay: quality note)
    --rate-control <NAME>    Rate control: vbr or cbr (default: vbr)
    --quality <N>            Quality value 1..=51 (default: 20)
    --bitrate <N>            Bitrate in Mbps 1..=1000 (default: 40; capture mode default 40)
    --gop <N>                GOP length for --capture (0 = infinite; omitted = encoder default)
    --preset <NAME>          Encoder preset for --capture (e.g. p1, p4)
    --codec <h264|hevc>      Codec for --capture (default: h264)
    --draw-mouse <0|1>       Capture cursor for --capture (default: 0)
    --rect <X,Y,W,H>         Capture rectangle for --capture
    --adapter <A>            Native capture adapter index for --capture
    --output <O>             Native capture output index for --capture
    --dda-adapter <A>        ddagrab DXGI adapter index for --capture
    --dda-output-idx <I>     ddagrab output index for --capture
    --trace <FILE>           Write JSONL trace (capture/native_perf/send/session_start/summary)
    --touch <on|off>         Start the loopback touch reverse-control server (default: off)
    --touch-port <N>         Touch listen port (default: 27184; 0 picks a free port)
    --touch-rect <X,Y,W,H>   Screen rectangle touch coordinates map onto
    --touch-device <NAME>    Display device whose live rectangle touch coordinates follow
    --touch-auth <MODE>      Touch auth extension: off, compat or strict (default: compat)
    --touch-secret <HEX>     Fixed 32-byte touch auth secret in hex (default: random per server)
    --touch-toggle-at <SEC>  Diagnostic: toggle touch on/off once at SEC seconds
    --touch-inject <MODE>    Touch injection: win32, null or record (default: win32)
    --touch-record <FILE>    JSONL record file for --touch-inject record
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

The session starts a loopback stream server, starts either the replay source or
the live capture backend (DroidCapture.exe / ffmpeg), and runs for --duration
seconds (or until the session enters the failed state). With --json, stdout
carries only the summary object; log lines go to stderr and to --log, and are
always collected in summary.logs.

--trace writes one JSON object per line: capture and native_perf events from
dx-media, session_start once capture starts, one send record per socket write
attempt (t_stamp_us / t_send_us on the host monotonic microsecond clock), and a
final summary record.

--touch starts the dx-input touch server on 127.0.0.1 (9-byte records, single
active connection, compatible auth challenge/response extension; legacy phone
clients are accepted in the default compat mode, strict rejects them). Log lines follow the D6
compatibility matrix, and the summary carries a `touch` snapshot object.

Exit codes: 0 success, 1 runtime error, 2 usage error.
"#
}

/// Parsed options of `session run`.
#[derive(Debug, Clone)]
struct RunOptions {
    replay: PathBuf,
    capture: Option<String>,
    gop: Option<u32>,
    preset: Option<String>,
    codec: Option<String>,
    draw_mouse: Option<bool>,
    rect: Option<String>,
    adapter: Option<u32>,
    output: Option<u32>,
    dda_adapter: Option<u32>,
    dda_output_idx: Option<u32>,
    trace: Option<PathBuf>,
    touch: bool,
    touch_port: u16,
    touch_rect: Option<String>,
    touch_device: Option<String>,
    touch_auth: String,
    touch_secret: Option<String>,
    touch_toggle_at: Option<f64>,
    touch_inject: String,
    touch_record: Option<PathBuf>,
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
        capture: None,
        gop: None,
        preset: None,
        codec: None,
        draw_mouse: None,
        rect: None,
        adapter: None,
        output: None,
        dda_adapter: None,
        dda_output_idx: None,
        trace: None,
        touch: false,
        touch_port: dx_input::INPUT_PORT,
        touch_rect: None,
        touch_device: None,
        touch_auth: "compat".to_string(),
        touch_secret: None,
        touch_toggle_at: None,
        touch_inject: "win32".to_string(),
        touch_record: None,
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

fn parse_u8_clamped(value: &str, flag: &str, min: u32, max: u32) -> Result<u32, String> {
    let parsed = parse_u32_option(value, flag)?;
    if parsed < min || parsed > max {
        return Err(format!(
            "invalid value '{value}' for {flag}: expected an integer in {min}..={max}"
        ));
    }
    Ok(parsed)
}

fn parse_bool_01(value: &str, flag: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        other => Err(format!(
            "invalid value '{other}' for {flag}: expected 0 or 1"
        )),
    }
}

fn parse_rect_option(value: &str) -> Result<dx_media::CaptureRect, String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(format!(
            "invalid value '{value}' for --rect: expected X,Y,W,H"
        ));
    }
    let left = parts[0]
        .parse::<i32>()
        .map_err(|_| format!("invalid value '{value}' for --rect: X must be an integer"))?;
    let top = parts[1]
        .parse::<i32>()
        .map_err(|_| format!("invalid value '{value}' for --rect: Y must be an integer"))?;
    let width = parts[2]
        .parse::<u32>()
        .map_err(|_| format!("invalid value '{value}' for --rect: W must be a positive integer"))?;
    let height = parts[3]
        .parse::<u32>()
        .map_err(|_| format!("invalid value '{value}' for --rect: H must be a positive integer"))?;
    if width == 0 || height == 0 {
        return Err(format!(
            "invalid value '{value}' for --rect: W and H must be greater than 0"
        ));
    }
    Ok(dx_media::CaptureRect::new(left, top, width, height))
}

fn parse_screen_rect_option(value: &str) -> Result<ScreenRect, String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(format!(
            "invalid value '{value}' for --touch-rect: expected X,Y,W,H"
        ));
    }
    let left = parts[0]
        .parse::<i32>()
        .map_err(|_| format!("invalid value '{value}' for --touch-rect: X must be an integer"))?;
    let top = parts[1]
        .parse::<i32>()
        .map_err(|_| format!("invalid value '{value}' for --touch-rect: Y must be an integer"))?;
    let width = parts[2].parse::<i32>().map_err(|_| {
        format!("invalid value '{value}' for --touch-rect: W must be a positive integer")
    })?;
    let height = parts[3].parse::<i32>().map_err(|_| {
        format!("invalid value '{value}' for --touch-rect: H must be a positive integer")
    })?;
    if width <= 0 || height <= 0 {
        return Err(format!(
            "invalid value '{value}' for --touch-rect: W and H must be greater than 0"
        ));
    }
    Ok(ScreenRect {
        left,
        top,
        width,
        height,
    })
}

fn parse_run_options(tokens: &[String]) -> Result<RunOptions, String> {
    let mut options = default_run_options();
    let mut replay: Option<String> = None;
    let mut duration: Option<f64> = None;
    let mut loop_used = false;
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
            "--capture" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let preference = BackendPreference::parse(&value).ok_or_else(|| {
                    format!(
                        "invalid value '{value}' for --capture: expected auto, native, ddagrab or gdigrab"
                    )
                })?;
                options.capture = Some(preference.as_str().to_string());
            }
            "--gop" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.gop = Some(parse_u32_option(&value, name)?);
            }
            "--preset" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if value.is_empty() {
                    return Err("option --preset requires a non-empty value".to_string());
                }
                options.preset = Some(value);
            }
            "--codec" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let codec = Codec::parse(&value).ok_or_else(|| {
                    format!("invalid value '{value}' for --codec: expected h264 or hevc")
                })?;
                options.codec = Some(codec.as_str().to_string());
            }
            "--draw-mouse" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.draw_mouse = Some(parse_bool_01(&value, name)?);
            }
            "--rect" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let rect = parse_rect_option(&value)?;
                options.rect = Some(format!(
                    "{},{},{},{}",
                    rect.left, rect.top, rect.width, rect.height
                ));
            }
            "--adapter" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.adapter = Some(parse_u32_option(&value, name)?);
            }
            "--output" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.output = Some(parse_u32_option(&value, name)?);
            }
            "--dda-adapter" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.dda_adapter = Some(parse_u32_option(&value, name)?);
            }
            "--dda-output-idx" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.dda_output_idx = Some(parse_u32_option(&value, name)?);
            }
            "--trace" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if value.is_empty() {
                    return Err("option --trace requires a non-empty path".to_string());
                }
                options.trace = Some(PathBuf::from(value));
            }
            "--touch" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.touch = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    other => {
                        return Err(format!(
                            "invalid value '{other}' for --touch: expected on or off"
                        ));
                    }
                };
            }
            "--touch-port" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.touch_port = parse_u16_option(&value, name)?;
            }
            "--touch-rect" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let rect = parse_screen_rect_option(&value)?;
                options.touch_rect = Some(format!(
                    "{},{},{},{}",
                    rect.left, rect.top, rect.width, rect.height
                ));
            }
            "--touch-device" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if value.is_empty() {
                    return Err("option --touch-device requires a non-empty value".to_string());
                }
                options.touch_device = Some(value);
            }
            "--touch-auth" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if AuthMode::parse(&value).is_none() {
                    return Err(format!(
                        "invalid value {value:?} for --touch-auth: expected off, compat or strict"
                    ));
                }
                options.touch_auth = value;
            }
            "--touch-secret" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                let bytes = parse_touch_secret(&value)?;
                if bytes.len() != 32 {
                    return Err(format!(
                        "invalid value for --touch-secret: expected 32 bytes (64 hex digits), got {}",
                        bytes.len()
                    ));
                }
                options.touch_secret = Some(value);
            }
            "--touch-toggle-at" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                options.touch_toggle_at = Some(parse_seconds_option(&value, name)?);
            }
            "--touch-inject" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if !matches!(value.as_str(), "win32" | "null" | "record") {
                    return Err(format!(
                        "invalid value '{value}' for --touch-inject: expected win32, null or record"
                    ));
                }
                options.touch_inject = value;
            }
            "--touch-record" => {
                let value = take_option_value(tokens, &mut index, inline, name)?;
                if value.is_empty() {
                    return Err("option --touch-record requires a non-empty path".to_string());
                }
                options.touch_record = Some(PathBuf::from(value));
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
                loop_used = true;
                options.loop_playback = true;
            }
            "--no-loop" => {
                reject_inline(inline, name)?;
                loop_used = true;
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
    let capture_used = options.capture.is_some();
    if options.touch_inject == "record" && options.touch_record.is_none() {
        return Err("option --touch-inject record requires --touch-record <FILE>".to_string());
    }
    if options.touch_record.is_some() && options.touch_inject != "record" {
        return Err("option --touch-record requires --touch-inject record".to_string());
    }
    if replay.is_some() && capture_used {
        return Err("options --replay and --capture are mutually exclusive".to_string());
    }
    if replay.is_none() && !capture_used {
        return Err(
            "missing required option --replay <FILE> or --capture <auto|native|ddagrab|gdigrab>"
                .to_string(),
        );
    }
    if capture_used {
        if loop_used {
            return Err("options --loop/--no-loop can only be used with --replay".to_string());
        }
        if options.stall_after.is_some() {
            return Err("option --stall-after requires --replay".to_string());
        }
        if options.die_after.is_some() {
            return Err("option --die-after requires --replay".to_string());
        }
        if options.width > 7680 {
            return Err("option --width must be at most 7680 with --capture".to_string());
        }
        if options.height > 4320 {
            return Err("option --height must be at most 4320 with --capture".to_string());
        }
        if options.fps > 480 {
            return Err("option --fps must be at most 480 with --capture".to_string());
        }
        options.quality = parse_u8_clamped(&options.quality.to_string(), "--quality", 1, 51)?;
        options.bitrate = parse_u8_clamped(&options.bitrate.to_string(), "--bitrate", 1, 1000)?;
        if RateControl::parse(&options.rate_control).is_none() {
            return Err(format!(
                "invalid value '{}' for --rate-control: expected vbr or cbr",
                options.rate_control
            ));
        }
    } else {
        let used_capture_only = options.gop.is_some()
            || options.preset.is_some()
            || options.codec.is_some()
            || options.draw_mouse.is_some()
            || options.rect.is_some()
            || options.adapter.is_some()
            || options.output.is_some()
            || options.dda_adapter.is_some()
            || options.dda_output_idx.is_some();
        if used_capture_only {
            return Err(
                "capture options (--gop, --preset, --codec, --draw-mouse, --rect, --adapter, --output, --dda-adapter, --dda-output-idx) require --capture"
                    .to_string(),
            );
        }
    }
    if let Some(replay) = replay {
        if replay.is_empty() {
            return Err("option --replay requires a non-empty path".to_string());
        }
        options.replay = PathBuf::from(replay);
    }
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
///
/// Polls session snapshots until `deadline`. A snapshot timeout is not a
/// failure: the supervisor thread handles `Start` synchronously and blocks in
/// `start_capture_attempt` while a backend starts. With `--capture auto` the
/// native → ddagrab → gdigrab fallback chain can take well over the 2 s
/// snapshot timeout, so a timed-out poll is retried until the run deadline.
/// Only a closed supervisor channel or the `Failed` state ends the wait early.
fn wait_for_run_deadline(
    handle: &SessionHandle,
    deadline: Instant,
    poll: Duration,
) -> Option<String> {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(poll));
        match handle.snapshot() {
            Ok(snapshot) => {
                if snapshot.state == SessionState::Failed {
                    return Some("session entered the failed state".to_string());
                }
            }
            Err(dx_core::DxError::Timeout { .. }) => {}
            Err(err) => return Some(format!("session snapshot failed: {err}")),
        }
    }
}

/// Touch mode toggled by `--touch-toggle-at`, plus the shared keep-link flag
/// updated to the state `set_touch` actually reports so repairs follow the
/// live touch mode.
struct TouchToggle<'a> {
    target: bool,
    flag: &'a AtomicBool,
}

/// Wait loop variant used by `--touch-toggle-at`: once the configured offset has
/// elapsed, switch touch control to `toggle.target` exactly once and keep
/// polling snapshots until `deadline`.
fn wait_with_touch_toggle(
    handle: &SessionHandle,
    deadline: Instant,
    poll: Duration,
    run_started_ms: u64,
    toggle_at_ms: u64,
    toggle: TouchToggle<'_>,
    log: &SessionLog,
) -> Option<String> {
    let mut fired = false;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        if !fired && monotonic_ms().saturating_sub(run_started_ms) >= toggle_at_ms {
            fired = true;
            match handle.set_touch(toggle.target) {
                Ok(enabled) => {
                    toggle.flag.store(enabled, Ordering::Relaxed);
                    log.info(&format!(
                        "touch toggle at {:.3}s: touch {}",
                        toggle_at_ms as f64 / 1000.0,
                        if enabled { "on" } else { "off" }
                    ));
                }
                Err(err) => log.warn(&format!(
                    "touch toggle at {:.3}s failed: {err}",
                    toggle_at_ms as f64 / 1000.0
                )),
            }
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(poll));
        match handle.snapshot() {
            Ok(snapshot) => {
                if snapshot.state == SessionState::Failed {
                    return Some("session entered the failed state".to_string());
                }
            }
            Err(dx_core::DxError::Timeout { .. }) => {}
            Err(err) => return Some(format!("session snapshot failed: {err}")),
        }
    }
}

/// Decides whether a `--capture` session must be reported as failed even
/// though the supervisor stopped cleanly.
///
/// Two cases are failures: capture never started (either every attempted
/// backend failed, or no attempt happened before the session ended), and
/// capture was lost with no recovery before the session ended. Without this
/// check a run that produced zero frames still exited 0 with `ok: true`.
fn capture_session_failure(
    events: &[SessionEvent],
    attempts: &[dx_media::BackendAttempt],
) -> Option<String> {
    let started = events.iter().any(|event| {
        matches!(
            event.kind,
            SessionEventKind::CaptureStarted { .. } | SessionEventKind::CaptureRecovered { .. }
        )
    });
    if !started {
        if attempts.is_empty() {
            return Some(
                "采集没有启动：会话结束前没有启动任何采集（手机未连接，或启动等待 6 秒还没到）"
                    .to_string(),
            );
        }
        let detail = attempts
            .iter()
            .map(|attempt| {
                format!(
                    "{}: {}",
                    attempt.backend,
                    attempt.reason.clone().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        return Some(format!("采集启动失败：所有采集后端都没能启动（{detail}）"));
    }
    let last_lifecycle = events.iter().rev().find(|event| {
        matches!(
            event.kind,
            SessionEventKind::CaptureStarted { .. }
                | SessionEventKind::CaptureLost { .. }
                | SessionEventKind::CaptureRecovered { .. }
        )
    });
    if matches!(
        last_lifecycle.map(|event| &event.kind),
        Some(SessionEventKind::CaptureLost { .. })
    ) {
        return Some("采集中断后没有在会话结束前恢复".to_string());
    }
    None
}

/// Maps the CLI's `--touch-inject` / `--touch-record` pair to a [`InjectMode`].
fn touch_inject_mode(options: &RunOptions) -> Result<InjectMode, String> {
    match options.touch_inject.as_str() {
        "win32" => Ok(InjectMode::Win32),
        "null" => Ok(InjectMode::Null),
        "record" => {
            let path = options.touch_record.clone().ok_or_else(|| {
                "option --touch-inject record requires --touch-record <FILE>".to_string()
            })?;
            Ok(InjectMode::Record { path })
        }
        other => Err(format!(
            "invalid --touch-inject '{other}': expected win32, null or record"
        )),
    }
}

/// Maps the CLI's `--touch-auth` string to an [`AuthMode`].
fn touch_auth_mode(options: &RunOptions) -> Result<AuthMode, String> {
    AuthMode::parse(&options.touch_auth).ok_or_else(|| {
        format!(
            "invalid --touch-auth '{}': expected off, compat or strict",
            options.touch_auth
        )
    })
}

/// Decodes `--touch-secret` hex into raw bytes.
fn parse_touch_secret(raw: &str) -> Result<Vec<u8>, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("option --touch-secret requires a non-empty hex value".to_string());
    }
    if text.len() % 2 != 0 {
        return Err(
            "invalid value for --touch-secret: hex string must have an even number of digits"
                .to_string(),
        );
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0usize;
    while index < bytes.len() {
        let pair = std::str::from_utf8(&bytes[index..index + 2])
            .map_err(|_| "invalid value for --touch-secret: non-ASCII hex".to_string())?;
        let value = u8::from_str_radix(pair, 16)
            .map_err(|_| format!("invalid value for --touch-secret: bad hex digits {pair}"))?;
        out.push(value);
        index += 2;
    }
    Ok(out)
}

/// Reverse mappings for `--ensure-reverse`: the video port always, plus the
/// touch port only while touch input is enabled for this run.
fn ensure_reverse_mappings(options: &RunOptions) -> Vec<ReverseMapping> {
    session_reverse_mappings(options.port, options.touch_port, options.touch)
}

fn run_runtime(options: &RunOptions, log: &Arc<SessionLog>) -> Result<Value, String> {
    let cancel = CancelToken::new();
    let root = options
        .root
        .clone()
        .unwrap_or_else(|| PathResolver::from_process().root().to_path_buf());

    let trace_writer: Option<Arc<TraceWriter>> = match &options.trace {
        Some(path) => Some(
            TraceWriter::create(path)
                .map_err(|err| format!("cannot create trace file {}: {err}", path.display()))?,
        ),
        None => None,
    };

    let mut media_handle: Option<Arc<MediaCapture>> = None;
    let capture: Arc<dyn CaptureSource> = if let Some(mode) = &options.capture {
        let backend = BackendPreference::parse(mode)
            .ok_or_else(|| format!("invalid --capture mode '{mode}'"))?;
        let codec = Codec::parse(options.codec.as_deref().unwrap_or("h264"))
            .ok_or_else(|| "invalid --codec: expected h264 or hevc".to_string())?;
        let rate_control = RateControl::parse(&options.rate_control).ok_or_else(|| {
            format!(
                "invalid --rate-control '{}': expected vbr or cbr",
                options.rate_control
            )
        })?;
        let rect = match &options.rect {
            Some(text) => parse_rect_option(text)?,
            None => dx_media::CaptureRect::default(),
        };
        let config = MediaConfig {
            root: root.clone(),
            backend,
            encoder: options.encoder.clone(),
            codec,
            fps: options.fps,
            width: options.width,
            height: options.height,
            rect,
            rect_desc: options.rect.clone(),
            quality: options.quality as u8,
            rate_control,
            bitrate_mbps: options.bitrate,
            gop: options.gop,
            preset: options.preset.clone(),
            draw_mouse: options.draw_mouse.unwrap_or(false),
            adapter: options.adapter,
            output: options.output,
            dda_adapter: options.dda_adapter,
            dda_output_idx: options.dda_output_idx,
            ..MediaConfig::default()
        };
        let media_log: dx_media::MediaLog = {
            let log = Arc::clone(log);
            Arc::new(move |line: &str| log.info(line))
        };
        let trace_sink: Option<dx_media::TraceSink> = trace_writer.as_ref().map(|writer| {
            let writer = Arc::clone(writer);
            let sink = move |event: &TraceEvent| {
                writer.write_line(&event.to_json_string());
            };
            Arc::new(sink) as dx_media::TraceSink
        });
        let media = Arc::new(MediaCapture::new(config, media_log, trace_sink));
        media_handle = Some(Arc::clone(&media));
        Arc::new(MediaCaptureSource::new(media)) as Arc<dyn CaptureSource>
    } else {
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
        Arc::new(replay) as Arc<dyn CaptureSource>
    };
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
        if !options.touch {
            // Drop a stale touch tunnel so the phone stops dialling a host
            // port that is not listening while touch input is off.
            adb_ref
                .reverse_remove(target_serial, options.touch_port, &cancel)
                .map_err(|err| format!("ensure-reverse failed: {err}"))?;
        }
        let mappings = ensure_reverse_mappings(options);
        let report = ensure_reverse(adb_ref, target_serial, &mappings, &NoopSink, &cancel)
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
    let mut config = SessionConfig {
        server: server_config,
        width: options.width,
        height: options.height,
        fps: options.fps,
        encoder: options.encoder.clone(),
        note,
        match_phone: options.match_phone,
        touch: options.touch,
        touch_port: options.touch_port,
        touch_rect: match &options.touch_rect {
            Some(text) => Some(parse_screen_rect_option(text)?),
            None => None,
        },
        touch_device: options.touch_device.clone(),
        touch_auth: touch_auth_mode(options)?,
        touch_secret: options
            .touch_secret
            .as_deref()
            .map(parse_touch_secret)
            .transpose()?,
        touch_inject: touch_inject_mode(options)?,
        ..SessionConfig::default()
    };
    if options.capture.is_none() {
        // The replay source is instant and harmless; start it on the first
        // tick instead of waiting for a phone that may never connect.
        config.capture_boot_wait = Duration::ZERO;
    }

    let sink: LogSink = {
        let log = Arc::clone(log);
        Arc::new(move |line: &str| log.info(line))
    };
    let touch_flag = Arc::new(AtomicBool::new(options.touch));
    let link: Option<Arc<dyn LinkManager>> = if options.keep_link {
        let link_adb = make_adb(&root, options.adb.as_deref())?;
        Some(Arc::new(
            AdbLinkManager::new(link_adb, options.serial.clone(), Arc::clone(&sink))
                .with_touch_flag(Arc::clone(&touch_flag)),
        ))
    } else {
        None
    };

    let deps = SessionDeps {
        capture,
        link,
        clock: Arc::new(SystemClock),
        log: Arc::clone(&sink),
    };

    let run_started = monotonic_ms();
    let handle = SessionHandle::spawn_with_trace(config, deps, trace_writer.clone())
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
    let mut failure = match options.touch_toggle_at {
        Some(seconds) => wait_with_touch_toggle(
            &handle,
            deadline,
            RUN_POLL,
            run_started,
            (seconds * 1000.0).round() as u64,
            TouchToggle {
                target: !options.touch,
                flag: &touch_flag,
            },
            log.as_ref(),
        ),
        None => wait_for_run_deadline(&handle, deadline, RUN_POLL),
    };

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

    if failure.is_none() && options.capture.is_some() {
        let attempts = media_handle
            .as_ref()
            .map(|media| media.attempts())
            .unwrap_or_default();
        failure = capture_session_failure(&snapshot.events, &attempts);
    }

    if let Some(message) = &failure {
        log.warn(&format!("session failure: {message}"));
    }

    let mut warnings = log.warnings();
    if let Some(writer) = &trace_writer {
        let backend = snapshot.capture.backend.clone().unwrap_or_default();
        let fields: Vec<(&str, String)> = vec![
            ("backend", json_string(&backend)),
            ("frames", snapshot.capture_stats.frames.to_string()),
            ("bytes", snapshot.capture_stats.bytes.to_string()),
            ("sent", snapshot.server_stats.sent.to_string()),
            ("dropped", snapshot.server_stats.dropped.to_string()),
            ("wire_bytes", snapshot.wire_bytes.to_string()),
            ("elapsed_ms", elapsed_ms.to_string()),
        ];
        writer.write_line(&summary_line(failure.is_none(), &fields));
        if let Some(err) = writer.last_error() {
            let message = format!("trace file write failed: {err}");
            log.warn(&message);
            warnings.push(message);
        }
    }

    let parts = SummaryParts {
        snapshot: &snapshot,
        started: &started,
        stop: &stop_report,
        options,
        elapsed_ms,
        failure: failure.as_deref(),
        logs: log.lines(),
        warnings,
    };
    let mut summary = build_summary(&parts);
    if let Some(object) = summary.as_object_mut() {
        if let Some(media) = &media_handle {
            let attempts: Vec<Value> = media
                .attempts()
                .into_iter()
                .map(|attempt| {
                    json!({
                        "backend": attempt.backend,
                        "ok": attempt.ok,
                        "reason": attempt.reason,
                    })
                })
                .collect();
            object.insert("capture_attempts".to_string(), Value::Array(attempts));
        }
    }
    Ok(summary)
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
    let touch = &snapshot.touch;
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
        "wire_bytes": snapshot.wire_bytes,
        "backend_used": capture.backend.clone().map_or(Value::Null, Value::String),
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
        "touch": {
            // `enabled` records whether touch was enabled at any point in this run;
            // the snapshot is taken after stop, when `active` is already false.
            "enabled": touch.enabled,
            "active": touch.active,
            "port": touch.port,
            "auth": touch.auth,
            "active_client": touch.active_client.clone().map_or(Value::Null, Value::String),
            "events": touch.events,
            "clients": touch.clients,
            "notices": touch.notices,
            "received": touch.received,
            "merged": touch.merged,
            "double_clicks": touch.double_clicks,
            "rejected_auth": touch.rejected_auth,
            "legacy_clients": touch.legacy_clients,
            "authenticated_clients": touch.authenticated_clients,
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
        "trace_path": parts
            .options
            .trace
            .as_ref()
            .map_or(Value::Null, |path| Value::String(path.display().to_string())),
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
        SessionEventKind::TouchChanged { enabled } => {
            ("touch_changed", format!("enabled={enabled}"))
        }
        SessionEventKind::PhoneNotice {
            code,
            kind,
            message,
        } => ("phone_notice", format!("code={code} kind={kind} {message}")),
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
    if summary
        .get("touch")
        .and_then(|touch| touch.get("enabled"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        lines.push(format!(
            "touch: enabled={} active={} port={} auth={} active_client={} events={} clients={} notices={} received={} merged={} double_clicks={} rejected_auth={} legacy_clients={} authenticated_clients={}",
            nested_text("touch", "enabled"),
            nested_text("touch", "active"),
            nested_text("touch", "port"),
            nested_text("touch", "auth"),
            nested_text("touch", "active_client"),
            nested_text("touch", "events"),
            nested_text("touch", "clients"),
            nested_text("touch", "notices"),
            nested_text("touch", "received"),
            nested_text("touch", "merged"),
            nested_text("touch", "double_clicks"),
            nested_text("touch", "rejected_auth"),
            nested_text("touch", "legacy_clients"),
            nested_text("touch", "authenticated_clients")
        ));
    }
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

    #[test]
    fn parses_capture_mode_options() {
        let options = parse_run_options(&strings(&[
            "--capture",
            "auto",
            "--fps",
            "120",
            "--width",
            "2560",
            "--height",
            "1600",
            "--gop",
            "0",
            "--preset",
            "p1",
            "--codec",
            "hevc",
            "--draw-mouse",
            "1",
            "--rect",
            "10,20,1280,720",
            "--adapter",
            "0",
            "--output",
            "1",
            "--dda-adapter",
            "2",
            "--dda-output-idx",
            "3",
            "--trace",
            "trace.jsonl",
        ]))
        .unwrap();
        assert_eq!(options.capture.as_deref(), Some("auto"));
        assert_eq!(options.fps, 120);
        assert_eq!(options.width, 2560);
        assert_eq!(options.height, 1600);
        assert_eq!(options.gop, Some(0));
        assert_eq!(options.preset.as_deref(), Some("p1"));
        assert_eq!(options.codec.as_deref(), Some("hevc"));
        assert_eq!(options.draw_mouse, Some(true));
        let rect = parse_rect_option("10,20,1280,720").unwrap();
        assert_eq!(
            (rect.left, rect.top, rect.width, rect.height),
            (10, 20, 1280, 720)
        );
        assert_eq!(options.adapter, Some(0));
        assert_eq!(options.output, Some(1));
        assert_eq!(options.dda_adapter, Some(2));
        assert_eq!(options.dda_output_idx, Some(3));
        assert_eq!(options.trace, Some(PathBuf::from("trace.jsonl")));

        let native = parse_run_options(&strings(&[
            "--capture",
            "native",
            "--draw-mouse",
            "0",
            "--rect",
            "0,0,640,360",
        ]))
        .unwrap();
        assert_eq!(native.capture.as_deref(), Some("native"));
        assert_eq!(native.draw_mouse, Some(false));
        assert!(native.trace.is_none());
    }

    #[test]
    fn parses_touch_options_and_validates() {
        let options = parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--touch",
            "on",
            "--touch-port",
            "0",
            "--touch-rect",
            "10,20,1280,720",
            "--touch-device",
            "\\\\.\\DISPLAY5",
            "--touch-auth",
            "strict",
            "--touch-secret",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "--touch-toggle-at",
            "1.5",
            "--touch-inject",
            "record",
            "--touch-record",
            "touch.jsonl",
        ]))
        .unwrap();
        assert!(options.touch);
        assert_eq!(options.touch_port, 0);
        assert_eq!(options.touch_rect.as_deref(), Some("10,20,1280,720"));
        assert_eq!(options.touch_device.as_deref(), Some("\\\\.\\DISPLAY5"));
        assert_eq!(options.touch_auth, "strict");
        assert_eq!(touch_auth_mode(&options).unwrap(), AuthMode::Strict);
        assert_eq!(
            parse_touch_secret(options.touch_secret.as_deref().unwrap())
                .unwrap()
                .len(),
            32
        );
        assert_eq!(options.touch_toggle_at, Some(1.5));
        assert!(matches!(
            touch_inject_mode(&options).unwrap(),
            InjectMode::Record { .. }
        ));

        let defaults = parse_run_options(&strings(&["--replay", "clip.h264"])).unwrap();
        assert!(!defaults.touch);
        assert_eq!(defaults.touch_port, dx_input::INPUT_PORT);
        assert_eq!(defaults.touch_inject, "win32");
        assert_eq!(defaults.touch_auth, "compat");
        assert!(defaults.touch_secret.is_none());
        assert_eq!(touch_auth_mode(&defaults).unwrap(), AuthMode::Compat);
        assert!(matches!(
            touch_inject_mode(&defaults).unwrap(),
            InjectMode::Win32
        ));
        let null = parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--touch-inject",
            "null",
        ]))
        .unwrap();
        assert!(matches!(
            touch_inject_mode(&null).unwrap(),
            InjectMode::Null
        ));
        assert!(parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--touch-toggle-at",
            "0",
        ]))
        .is_ok());

        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch", "maybe"]))
                .unwrap_err()
                .contains("--touch")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-port", "70000"]))
                .unwrap_err()
                .contains("--touch-port")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-rect", "0,0,0,0"]))
                .unwrap_err()
                .contains("--touch-rect")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-inject", "record"]))
                .unwrap_err()
                .contains("--touch-record")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-record", "r.jsonl"]))
                .unwrap_err()
                .contains("--touch-inject record")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-inject", "bogus"]))
                .unwrap_err()
                .contains("--touch-inject")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-toggle-at", "-1"]))
                .unwrap_err()
                .contains("--touch-toggle-at")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-device", ""]))
                .unwrap_err()
                .contains("--touch-device")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-auth", "bogus"]))
                .unwrap_err()
                .contains("--touch-auth")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-secret", "abc"]))
                .unwrap_err()
                .contains("--touch-secret")
        );
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-secret", "00"]))
                .unwrap_err()
                .contains("--touch-secret")
        );
        assert!(parse_run_options(&strings(&[
            "--replay",
            "a",
            "--touch-secret",
            &"zz".repeat(32)
        ]))
        .unwrap_err()
        .contains("--touch-secret"));
        assert!(
            parse_run_options(&strings(&["--replay", "a", "--touch-auth", "off"]))
                .map(|opts| touch_auth_mode(&opts).unwrap() == AuthMode::Off)
                .unwrap()
        );
    }

    #[test]
    fn replay_run_with_touch_reports_snapshot_and_toggle_events() {
        let dir =
            std::env::temp_dir().join(format!("dx-session-touch-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("clip.h264");
        let stream: Vec<u8> = vec![
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1,
            0x65, 0x88, 0x84, 0x00, 0, 0, 0, 1, 0x41, 0x9a, 0x22, 0x00,
        ];
        std::fs::write(&replay, &stream).unwrap();
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.clone().into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.6"),
            OsString::from("--touch"),
            OsString::from("on"),
            OsString::from("--touch-port"),
            OsString::from("0"),
            OsString::from("--touch-inject"),
            OsString::from("null"),
            OsString::from("--touch-toggle-at"),
            OsString::from("0.15"),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        assert_eq!(run.code, 0, "stderr: {} stdout: {}", run.stderr, run.stdout);
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["touch"]["enabled"], json!(true));
        assert_eq!(value["touch"]["active"], json!(false));
        assert_eq!(value["touch"]["auth"], json!("compat"));
        assert_ne!(value["touch"]["port"], json!(0));
        assert_eq!(value["touch"]["clients"], json!(0));
        let logs = value["logs"].as_array().unwrap();
        let joined = logs
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("触摸通道监听 127.0.0.1:"), "logs: {joined}");
        assert!(joined.contains("触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）"));
        assert!(joined.contains("触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）"));
        assert!(
            joined.contains("touch toggle at 0.150s: touch off"),
            "logs: {joined}"
        );
        let events = value["events"].as_array().unwrap();
        assert!(
            events.iter().any(|event| {
                event["kind"] == json!("touch_changed") && event["detail"] == json!("enabled=false")
            }),
            "events: {events:?}"
        );

        let human = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.2"),
            OsString::from("--touch"),
            OsString::from("on"),
            OsString::from("--touch-port"),
            OsString::from("0"),
            OsString::from("--touch-inject"),
            OsString::from("null"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            human.code, 0,
            "stderr: {} stdout: {}",
            human.stderr, human.stdout
        );
        assert!(
            human
                .stdout
                .contains("touch: enabled=true active=false port="),
            "stdout: {}",
            human.stdout
        );
    }

    #[test]
    fn replay_run_with_touch_bind_failure_reports_disabled() {
        let dir =
            std::env::temp_dir().join(format!("dx-session-touch-bind-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("clip.h264");
        let stream: Vec<u8> = vec![
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1,
            0x65, 0x88, 0x84, 0x00, 0, 0, 0, 1, 0x41, 0x9a, 0x22, 0x00,
        ];
        std::fs::write(&replay, &stream).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let busy_port = listener.local_addr().unwrap().port().to_string();
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.3"),
            OsString::from("--touch"),
            OsString::from("on"),
            OsString::from("--touch-port"),
            OsString::from(busy_port),
            OsString::from("--touch-inject"),
            OsString::from("null"),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(run.code, 0, "stderr: {} stdout: {}", run.stderr, run.stdout);
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["touch"]["enabled"], json!(false));
        assert_eq!(value["touch"]["active"], json!(false));
        assert_eq!(value["touch"]["port"], json!(0));
        let joined = value["logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("触摸通道启动失败"), "logs: {joined}");
        assert!(
            !joined.contains("触摸通道监听 127.0.0.1:"),
            "logs: {joined}"
        );
        drop(listener);
    }

    #[test]
    fn replay_run_with_touch_off_then_toggled_on_reports_enabled() {
        let dir = std::env::temp_dir().join(format!(
            "dx-session-touch-toggled-on-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("clip.h264");
        let stream: Vec<u8> = vec![
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1,
            0x65, 0x88, 0x84, 0x00, 0, 0, 0, 1, 0x41, 0x9a, 0x22, 0x00,
        ];
        std::fs::write(&replay, &stream).unwrap();
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.clone().into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.5"),
            OsString::from("--touch"),
            OsString::from("off"),
            OsString::from("--touch-port"),
            OsString::from("0"),
            OsString::from("--touch-inject"),
            OsString::from("null"),
            OsString::from("--touch-toggle-at"),
            OsString::from("0.15"),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        assert_eq!(run.code, 0, "stderr: {} stdout: {}", run.stderr, run.stdout);
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["touch"]["enabled"], json!(true));
        assert_eq!(value["touch"]["active"], json!(false));
        assert_ne!(value["touch"]["port"], json!(0));
        let joined = value["logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("触摸通道监听 127.0.0.1:"), "logs: {joined}");
        assert!(joined.contains("触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）"));
        assert!(
            joined.contains("touch toggle at 0.150s: touch on"),
            "logs: {joined}"
        );
        let events = value["events"].as_array().unwrap();
        assert!(
            events.iter().any(|event| {
                event["kind"] == json!("touch_changed") && event["detail"] == json!("enabled=true")
            }),
            "events: {events:?}"
        );

        let human = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.5"),
            OsString::from("--touch"),
            OsString::from("off"),
            OsString::from("--touch-port"),
            OsString::from("0"),
            OsString::from("--touch-inject"),
            OsString::from("null"),
            OsString::from("--touch-toggle-at"),
            OsString::from("0.15"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            human.code, 0,
            "stderr: {} stdout: {}",
            human.stderr, human.stdout
        );
        assert!(
            human
                .stdout
                .contains("touch: enabled=true active=false port="),
            "stdout: {}",
            human.stdout
        );
    }

    #[test]
    fn capture_and_replay_modes_are_enforced() {
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--replay", "a.h264"]))
                .unwrap_err()
                .contains("mutually exclusive")
        );
        assert!(parse_run_options(&strings(&["--capture", "bogus"]))
            .unwrap_err()
            .contains("--capture"));
        assert!(
            parse_run_options(&strings(&["--replay", "a.h264", "--gop", "60"]))
                .unwrap_err()
                .contains("require --capture")
        );
        assert!(parse_run_options(&strings(&["--replay", "a.h264", "--trace", "t.jsonl"])).is_ok());
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--no-loop"]))
                .unwrap_err()
                .contains("--no-loop")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--stall-after", "1"]))
                .unwrap_err()
                .contains("--stall-after")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--width", "7681"]))
                .unwrap_err()
                .contains("--width")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--height", "4321"]))
                .unwrap_err()
                .contains("--height")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--fps", "481"]))
                .unwrap_err()
                .contains("--fps")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--quality", "52"]))
                .unwrap_err()
                .contains("--quality")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--bitrate", "1001"]))
                .unwrap_err()
                .contains("--bitrate")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--rate-control", "crf"]))
                .unwrap_err()
                .contains("--rate-control")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--codec", "vp9"]))
                .unwrap_err()
                .contains("--codec")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--draw-mouse", "2"]))
                .unwrap_err()
                .contains("--draw-mouse")
        );
        assert!(
            parse_run_options(&strings(&["--capture", "auto", "--rect", "0,0,0,0"]))
                .unwrap_err()
                .contains("--rect")
        );
    }

    #[test]
    fn replay_run_writes_trace_and_summary_fields() {
        let dir =
            std::env::temp_dir().join(format!("dx-session-trace-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("clip.h264");
        let stream: Vec<u8> = vec![
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1,
            0x65, 0x88, 0x84, 0x00, 0, 0, 0, 1, 0x41, 0x9a, 0x22, 0x00,
        ];
        std::fs::write(&replay, &stream).unwrap();
        let trace = dir.join("trace.jsonl");
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.clone().into_os_string(),
            OsString::from("--fps"),
            OsString::from("30"),
            OsString::from("--width"),
            OsString::from("64"),
            OsString::from("--height"),
            OsString::from("64"),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.2"),
            OsString::from("--trace"),
            trace.clone().into_os_string(),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let trace_text = std::fs::read_to_string(&trace);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(run.code, 0, "stderr: {} stdout: {}", run.stderr, run.stdout);
        assert!(run.stderr.is_empty());
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["trace_path"], json!(trace.display().to_string()));
        assert_eq!(value["backend_used"], json!("replay"));
        assert!(value["wire_bytes"].is_u64());
        assert_eq!(value["capture"]["backend"], json!("replay"));
        assert!(value["capture_attempts"].is_null());
        let text = trace_text.unwrap();
        let kinds: Vec<String> = text
            .lines()
            .map(|line| {
                dx_core::serde_json::from_str::<Value>(line).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert!(
            kinds.contains(&"session_start".to_string()),
            "kinds: {kinds:?}"
        );
        assert_eq!(kinds.last().map(String::as_str), Some("summary"));
        for line in text.lines() {
            let parsed: Value = dx_core::serde_json::from_str(line).unwrap();
            assert_eq!(parsed["v"], json!(1));
        }
    }

    #[test]
    fn trace_path_that_is_a_directory_fails_before_starting() {
        let dir = std::env::temp_dir().join(format!("dx-session-trace-dir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let replay = dir.join("clip.h264");
        std::fs::write(
            &replay,
            [
                0u8, 0, 0, 1, 0x67, 0x42, 0x00, 0x1e, 0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00,
            ],
        )
        .unwrap();
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--replay"),
            replay.into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("0.1"),
            OsString::from("--trace"),
            dir.clone().into_os_string(),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(run.code, 1);
        assert!(run.stderr.is_empty());
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(false));
        assert!(value["error"]
            .as_str()
            .unwrap()
            .contains("cannot create trace file"));
    }

    #[test]
    fn capture_failure_reports_never_started_and_unrecovered_loss() {
        let event = |seq: u64, kind: SessionEventKind| SessionEvent {
            seq,
            at_ms: seq,
            kind,
        };
        let started = |seq: u64| {
            event(
                seq,
                SessionEventKind::CaptureStarted {
                    backend: "native".to_string(),
                    width: 2560,
                    height: 1600,
                    fps: 120,
                },
            )
        };
        let failed = vec![
            dx_media::BackendAttempt {
                backend: "native".to_string(),
                ok: false,
                reason: Some("missing".to_string()),
            },
            dx_media::BackendAttempt {
                backend: "gdigrab".to_string(),
                ok: false,
                reason: Some("ffmpeg missing".to_string()),
            },
        ];
        let never = capture_session_failure(&[], &failed).unwrap();
        assert!(never.contains("采集启动失败"), "{never}");
        assert!(never.contains("native: missing"), "{never}");
        assert!(never.contains("gdigrab: ffmpeg missing"), "{never}");
        let no_attempt = capture_session_failure(&[], &[]).unwrap();
        assert!(no_attempt.contains("采集没有启动"), "{no_attempt}");
        let ok = vec![started(1)];
        assert!(capture_session_failure(&ok, &failed).is_none());
        let lost = vec![
            started(1),
            event(
                2,
                SessionEventKind::CaptureLost {
                    reason: "exit".to_string(),
                },
            ),
        ];
        assert!(capture_session_failure(&lost, &[])
            .unwrap()
            .contains("采集中断"));
        let recovered = vec![
            started(1),
            event(
                2,
                SessionEventKind::CaptureLost {
                    reason: "exit".to_string(),
                },
            ),
            event(
                3,
                SessionEventKind::CaptureRecovered {
                    backend: "native".to_string(),
                    width: 2560,
                    height: 1600,
                    fps: 120,
                },
            ),
        ];
        assert!(capture_session_failure(&recovered, &[]).is_none());
    }

    #[test]
    fn capture_mode_without_any_working_backend_exits_nonzero() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("dx-session-capture-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("empty-root");
        std::fs::create_dir_all(&root).unwrap();
        let trace = dir.join("trace.jsonl");
        let run = run_session_cli_real(&[
            OsString::from("run"),
            OsString::from("--capture"),
            OsString::from("native"),
            OsString::from("--root"),
            root.into_os_string(),
            OsString::from("--port"),
            OsString::from("0"),
            OsString::from("--duration"),
            OsString::from("7"),
            OsString::from("--trace"),
            trace.clone().into_os_string(),
            OsString::from("--json"),
            OsString::from("--quiet"),
            OsString::from("--no-log"),
        ]);
        let trace_text = std::fs::read_to_string(&trace).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(run.code, 1, "stderr: {} stdout: {}", run.stderr, run.stdout);
        let value: Value = dx_core::serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["frames_sent"], json!(0));
        let error = value["error"].as_str().unwrap();
        assert!(error.contains("采集启动失败"), "{error}");
        assert!(
            error.contains("ddagrab") && error.contains("gdigrab"),
            "{error}"
        );
        let attempts = value["capture_attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 2, "{attempts:?}");
        assert!(attempts.iter().all(|attempt| attempt["ok"] == json!(false)));
        let summary = trace_text
            .lines()
            .map(|line| dx_core::serde_json::from_str::<Value>(line).unwrap())
            .find(|line| line["kind"] == json!("summary"))
            .expect("trace summary line");
        assert_eq!(summary["ok"], json!(false));
    }

    struct SlowStartCapture {
        starts: std::sync::atomic::AtomicU64,
        active: std::sync::atomic::AtomicBool,
    }

    impl CaptureSource for SlowStartCapture {
        fn start(&self) -> dx_core::Result<dx_session::capture::CaptureStarted> {
            std::thread::sleep(Duration::from_millis(2400));
            self.starts
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.active.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(dx_session::capture::CaptureStarted {
                backend: "slow".to_string(),
                width: 320,
                height: 180,
            })
        }

        fn get_units(&self, _timeout: Duration) -> Vec<dx_session::AccessUnit> {
            Vec::new()
        }

        fn request_idr(&self) -> bool {
            false
        }

        fn dead(&self) -> bool {
            false
        }

        fn stalled(&self, _limit: Duration) -> bool {
            false
        }

        fn stats(&self) -> dx_session::capture::CaptureStats {
            dx_session::capture::CaptureStats::default()
        }

        fn backend_used(&self) -> Option<String> {
            self.active
                .load(std::sync::atomic::Ordering::SeqCst)
                .then(|| "slow".to_string())
        }

        fn stop(&self) {
            self.active
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn snapshot_timeout_while_capture_is_starting_does_not_fail_the_run() {
        let capture = Arc::new(SlowStartCapture {
            starts: std::sync::atomic::AtomicU64::new(0),
            active: std::sync::atomic::AtomicBool::new(false),
        });
        let mut config = SessionConfig::default();
        config.server.port = 0;
        config.capture_boot_wait = Duration::ZERO;
        config.stall_limit = Duration::from_secs(30);
        config.stats_every = Duration::from_secs(30);
        config.stats_quiet = Duration::from_secs(30);
        config.stats_late = Duration::from_secs(60);
        let deps = SessionDeps {
            capture: capture.clone(),
            link: None,
            clock: Arc::new(SystemClock),
            log: Arc::new(|_line: &str| {}),
        };
        let handle = SessionHandle::spawn(config, deps).expect("spawn session");
        handle.start(Duration::from_secs(5)).expect("start session");
        // The supervisor blocks inside capture.start() for 2.4 s, longer than
        // the 2 s snapshot timeout; the run loop must keep polling instead of
        // reporting a session failure (the auto fallback chain can take even
        // longer when it falls through native, ddagrab and gdigrab).
        let deadline = Instant::now() + Duration::from_millis(3600);
        let failure = wait_for_run_deadline(&handle, deadline, RUN_POLL);
        assert!(failure.is_none(), "unexpected failure: {failure:?}");
        assert!(
            capture.starts.load(std::sync::atomic::Ordering::SeqCst) >= 1,
            "slow capture should have started"
        );
        let _ = handle.stop(STOP_TIMEOUT);
        let _ = handle.shutdown(SHUTDOWN_TIMEOUT);
    }

    #[test]
    fn ensure_reverse_mappings_follow_touch_flag() {
        let off = parse_run_options(&strings(&["--replay", "clip.h264", "--ensure-reverse"]))
            .expect("parse defaults");
        assert!(!off.touch);
        assert_eq!(
            ensure_reverse_mappings(&off),
            vec![ReverseMapping {
                remote: DEFAULT_PORT,
                local: DEFAULT_PORT,
            }]
        );

        let on = parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--ensure-reverse",
            "--touch",
            "on",
        ]))
        .expect("parse --touch on");
        assert!(on.touch);
        assert_eq!(
            ensure_reverse_mappings(&on),
            vec![
                ReverseMapping {
                    remote: DEFAULT_PORT,
                    local: DEFAULT_PORT,
                },
                ReverseMapping {
                    remote: dx_input::INPUT_PORT,
                    local: dx_input::INPUT_PORT,
                },
            ]
        );

        let custom = parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--ensure-reverse",
            "--touch",
            "on",
            "--port",
            "28001",
            "--touch-port",
            "28002",
        ]))
        .expect("parse custom ports");
        assert_eq!(
            ensure_reverse_mappings(&custom),
            vec![
                ReverseMapping {
                    remote: 28001,
                    local: 28001,
                },
                ReverseMapping {
                    remote: 28002,
                    local: 28002,
                },
            ]
        );

        let duplicate = parse_run_options(&strings(&[
            "--replay",
            "clip.h264",
            "--ensure-reverse",
            "--touch",
            "on",
            "--port",
            "28001",
            "--touch-port",
            "28001",
        ]))
        .expect("parse duplicate ports");
        assert_eq!(
            ensure_reverse_mappings(&duplicate),
            vec![ReverseMapping {
                remote: 28001,
                local: 28001,
            }]
        );
    }
}
