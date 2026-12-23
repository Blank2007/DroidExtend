//! `dx-app media` - capture and encoding orchestration CLI for stage 5.
//!
//! Two subcommands wrap dx-media:
//! - `media list` enumerates the outputs reported by DroidCapture.exe.
//! - `media capture` starts a real capture backend (native / ddagrab / gdigrab)
//!   for a fixed duration, collects per-AU timing and native perf data, and
//!   optionally writes the JSONL trace consumed by the stage 5 bench runner.
//!
//! The CLI never reads or writes settings files or logs; everything it needs
//! comes from the command line and the program root.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::paths::PathResolver;
use dx_core::serde_json::{self, json, Map, Value};
use dx_media::{
    BackendPreference, CaptureRect, CapturedFrame, Codec, MediaCapture, MediaConfig, MediaLog,
    NativePerfLine, RateControl, TraceEvent, TraceSink,
};
use dx_session::trace::TraceWriter;

/// Options that consume the following token as their value. Used by the early
/// dispatch scan so option values are never mistaken for the subcommand.
const VALUE_OPTIONS: [&str; 24] = [
    "--data-dir",
    "--config",
    "--legacy-settings",
    "--log",
    "--root",
    "--width",
    "--height",
    "--fps",
    "--duration",
    "--backend",
    "--encoder",
    "--codec",
    "--quality",
    "--bitrate",
    "--gop",
    "--preset",
    "--rate-control",
    "--draw-mouse",
    "--rect",
    "--adapter",
    "--output",
    "--dda-adapter",
    "--dda-output-idx",
    "--trace",
];

/// Injected dependencies for the media CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaCliDeps {
    /// Program root directory (DroidCapture.exe and ffmpeg.exe hang off it).
    pub root: PathBuf,
    /// Data directory; accepted for CLI symmetry and currently unused.
    pub data_dir: PathBuf,
}

/// Raw parsed options for both media subcommands.
#[derive(Debug, Clone, Default)]
struct RawOptions {
    command: Option<String>,
    topic: Option<String>,
    help: bool,
    json: bool,
    root: Option<String>,
    data_dir: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<u32>,
    duration: Option<f64>,
    backend: Option<BackendPreference>,
    encoder: Option<String>,
    codec: Option<Codec>,
    quality: Option<u8>,
    bitrate: Option<u32>,
    gop: Option<u32>,
    preset: Option<String>,
    rate_control: Option<RateControl>,
    draw_mouse: Option<bool>,
    rect: Option<CaptureRect>,
    adapter: Option<u32>,
    output: Option<u32>,
    dda_adapter: Option<u32>,
    dda_output_idx: Option<u32>,
    trace: Option<String>,
}

impl RawOptions {
    /// First capture-only option that was given, if any. Used to reject
    /// capture options on the read-only `media list` subcommand.
    fn capture_option_used(&self) -> Option<&'static str> {
        if self.width.is_some() {
            return Some("--width");
        }
        if self.height.is_some() {
            return Some("--height");
        }
        if self.fps.is_some() {
            return Some("--fps");
        }
        if self.duration.is_some() {
            return Some("--duration");
        }
        if self.backend.is_some() {
            return Some("--backend");
        }
        if self.encoder.is_some() {
            return Some("--encoder");
        }
        if self.codec.is_some() {
            return Some("--codec");
        }
        if self.quality.is_some() {
            return Some("--quality");
        }
        if self.bitrate.is_some() {
            return Some("--bitrate");
        }
        if self.gop.is_some() {
            return Some("--gop");
        }
        if self.preset.is_some() {
            return Some("--preset");
        }
        if self.rate_control.is_some() {
            return Some("--rate-control");
        }
        if self.draw_mouse.is_some() {
            return Some("--draw-mouse");
        }
        if self.rect.is_some() {
            return Some("--rect");
        }
        if self.adapter.is_some() {
            return Some("--adapter");
        }
        if self.output.is_some() {
            return Some("--output");
        }
        if self.dda_adapter.is_some() {
            return Some("--dda-adapter");
        }
        if self.dda_output_idx.is_some() {
            return Some("--dda-output-idx");
        }
        if self.trace.is_some() {
            return Some("--trace");
        }
        None
    }
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn ensure_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

fn join_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn full_help() -> String {
    [
        "DroidExtend media CLI (stage 5: capture and encoding orchestration)",
        "",
        "USAGE:",
        "    dx-app media list [--json] [--root DIR] [--data-dir DIR]",
        "    dx-app media capture --width W --height H [OPTIONS]",
        "    dx-app media help [list|capture]",
        "",
        "SUBCOMMANDS:",
        "    list     List capture outputs reported by DroidCapture.exe (read-only).",
        "    capture  Start a capture backend for a fixed duration and report statistics.",
        "    help     Show this help or a subcommand help.",
        "",
        "OPTIONS (capture):",
        "    --fps N                Frame rate 1..=480 (default 120)",
        "    --duration SEC         Capture duration in seconds, > 0 (default 10)",
        "    --backend MODE         auto|native|ddagrab|gdigrab (default auto)",
        "    --encoder NAME         ffmpeg encoder name (default h264_nvenc)",
        "    --codec h264|hevc      Stream codec (default h264)",
        "    --quality N            Encoder quality 1..=51 (default 20)",
        "    --bitrate N            Target bitrate in Mbps 1..=1000 (default 20)",
        "    --gop N                GOP length; omit = backend default (native infinite, ffmpeg fps);",
        "                           explicit 0 = infinite for native",
        "    --preset P             Encoder preset (default depends on encoder; p1 for nvenc)",
        "    --rate-control M       vbr|cbr (default vbr)",
        "    --draw-mouse 0|1       Draw the cursor into the capture (default 0)",
        "    --rect X,Y,W,H         Capture rectangle in virtual-screen pixels",
        "    --adapter A            Native adapter index (also ddagrab default)",
        "    --output O             Native output index (also ddagrab default)",
        "    --dda-adapter A        ddagrab adapter index",
        "    --dda-output-idx I     ddagrab output index",
        "    --trace FILE           Write a JSONL trace (capture/native_perf/backend_*)",
        "    --json                 Print machine-readable JSON",
        "    --root DIR             Program root (defaults to the installed root)",
        "    --data-dir DIR         Data directory (accepted for CLI symmetry; unused)",
        "",
        "media list prints one line per output:",
        "    native #<adapter>.<output>  <gpu>  <width>x<height> @ (<x>,<y>)  <device>  attached=<0|1>",
        "",
        "Exit codes: 0 success, 1 runtime error, 2 usage error.",
        "",
    ]
    .join("\n")
}

fn capture_help() -> String {
    let mut text =
        String::from("USAGE:\n    dx-app media capture --width W --height H [OPTIONS]\n\n");
    text.push_str("Start a capture backend for a fixed duration, collect per-AU timing and native perf data, and optionally write a JSONL trace.\n");
    text.push_str("Required: --width W (1..=7680) and --height H (1..=4320). Optional flags are listed by 'dx-app media --help'.\n");
    text.push_str("Run 'dx-app media --help' for the full option list.\n");
    text
}

fn list_help() -> String {
    String::from(
        "USAGE:\n    dx-app media list [--json] [--root DIR] [--data-dir DIR]\n\nList capture outputs reported by DroidCapture.exe --list (read-only).\nRun 'dx-app media --help' for the full option list.\n",
    )
}

fn help_run(topic: Option<&str>, json_mode: bool) -> crate::cli::CliRun {
    let text = match topic {
        Some("capture") => capture_help(),
        Some("list") => list_help(),
        _ => full_help(),
    };
    if json_mode {
        let value = json!({ "ok": true, "command": "help", "help": text });
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        crate::cli::CliRun {
            code: 0,
            stdout: ensure_newline(&text),
            stderr: String::new(),
        }
    }
}

fn usage_error(message: &str, json_mode: bool) -> crate::cli::CliRun {
    let user_message = format!("用法错误：{message} / usage error: {message}");
    if json_mode {
        let value = json!({ "ok": false, "error": message, "user_message": user_message });
        crate::cli::CliRun {
            code: 2,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        crate::cli::CliRun {
            code: 2,
            stdout: String::new(),
            stderr: format!("dx-app media: {message}\n\nRun dx-app media --help for usage.\n"),
        }
    }
}

fn take_value(
    tokens: &[String],
    index: &mut usize,
    name: &str,
    inline: Option<&str>,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    let next = *index + 1;
    if next >= tokens.len() {
        return Err(format!("option {name} requires a value"));
    }
    let value = &tokens[next];
    if value.starts_with("--") {
        return Err(format!("option {name} requires a value"));
    }
    *index = next;
    Ok(value.clone())
}

fn take_nonempty(
    tokens: &[String],
    index: &mut usize,
    name: &str,
    inline: Option<&str>,
) -> Result<String, String> {
    let value = take_value(tokens, index, name, inline)?;
    if value.is_empty() {
        return Err(format!("option {name} requires a non-empty value"));
    }
    Ok(value)
}

fn parse_integer(name: &str, raw: &str) -> Result<u32, String> {
    raw.trim()
        .parse::<u32>()
        .map_err(|_| format!("invalid {name} value {raw} (expected a non-negative integer)"))
}

fn parse_ranged_u32(name: &str, raw: &str, min: u32, max: u32) -> Result<u32, String> {
    let value: u32 = raw.trim().parse().map_err(|_| {
        format!("invalid {name} value {raw} (expected an integer in {min}..={max})")
    })?;
    if value < min || value > max {
        return Err(format!(
            "invalid {name} value {raw} (expected an integer in {min}..={max})"
        ));
    }
    Ok(value)
}

fn parse_boolean_flag(name: &str, raw: &str) -> Result<bool, String> {
    match raw.trim() {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("invalid {name} value {raw} (expected 0 or 1)")),
    }
}

fn parse_duration(raw: &str) -> Result<f64, String> {
    let value: f64 = raw.trim().parse().map_err(|_| {
        format!("invalid --duration value {raw} (expected a positive number of seconds)")
    })?;
    if !value.is_finite() || value <= 0.0 {
        return Err(format!(
            "invalid --duration value {raw} (expected a positive number of seconds)"
        ));
    }
    Ok(value)
}

fn parse_rect(raw: &str) -> Result<CaptureRect, String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(format!(
            "invalid --rect value {raw} (expected X,Y,W,H with positive W and H)"
        ));
    }
    let left: i32 = parts[0].parse().map_err(|_| {
        format!("invalid --rect value {raw} (expected X,Y,W,H with positive W and H)")
    })?;
    let top: i32 = parts[1].parse().map_err(|_| {
        format!("invalid --rect value {raw} (expected X,Y,W,H with positive W and H)")
    })?;
    let width: u32 = parts[2].parse().map_err(|_| {
        format!("invalid --rect value {raw} (expected X,Y,W,H with positive W and H)")
    })?;
    let height: u32 = parts[3].parse().map_err(|_| {
        format!("invalid --rect value {raw} (expected X,Y,W,H with positive W and H)")
    })?;
    if width == 0 || height == 0 {
        return Err(format!(
            "invalid --rect value {raw} (expected X,Y,W,H with positive W and H)"
        ));
    }
    Ok(CaptureRect::new(left, top, width, height))
}

fn parse_media(tokens: &[String]) -> Result<RawOptions, String> {
    let mut options = RawOptions::default();
    let mut positionals: Vec<String> = Vec::new();
    let mut index = 0usize;
    let mut after_double_dash = false;
    while index < tokens.len() {
        let token = &tokens[index];
        if after_double_dash {
            positionals.push(token.clone());
            index += 1;
            continue;
        }
        if token == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if token == "--help" || token == "-h" {
            options.help = true;
            index += 1;
            continue;
        }
        if token == "--json" {
            options.json = true;
            index += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("--") {
            let (name, inline) = match rest.split_once('=') {
                Some((left, right)) => (format!("--{left}"), Some(right.to_string())),
                None => (format!("--{rest}"), None),
            };
            if inline.is_some() && matches!(name.as_str(), "--json" | "--help") {
                return Err(format!("option {name} does not take a value"));
            }
            match name.as_str() {
                "--root" => {
                    options.root =
                        Some(take_nonempty(tokens, &mut index, &name, inline.as_deref())?)
                }
                "--data-dir" => {
                    options.data_dir =
                        Some(take_nonempty(tokens, &mut index, &name, inline.as_deref())?)
                }
                "--trace" => {
                    options.trace =
                        Some(take_nonempty(tokens, &mut index, &name, inline.as_deref())?)
                }
                "--width" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.width = Some(parse_ranged_u32(&name, &raw, 1, 7680)?);
                }
                "--height" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.height = Some(parse_ranged_u32(&name, &raw, 1, 4320)?);
                }
                "--fps" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.fps = Some(parse_ranged_u32(&name, &raw, 1, 480)?);
                }
                "--duration" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.duration = Some(parse_duration(&raw)?);
                }
                "--quality" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.quality = Some(parse_ranged_u32(&name, &raw, 1, 51)? as u8);
                }
                "--bitrate" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.bitrate = Some(parse_ranged_u32(&name, &raw, 1, 1000)?);
                }
                "--gop" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.gop = Some(parse_integer(&name, &raw)?);
                }
                "--adapter" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.adapter = Some(parse_integer(&name, &raw)?);
                }
                "--output" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.output = Some(parse_integer(&name, &raw)?);
                }
                "--dda-adapter" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.dda_adapter = Some(parse_integer(&name, &raw)?);
                }
                "--dda-output-idx" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.dda_output_idx = Some(parse_integer(&name, &raw)?);
                }
                "--backend" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.backend = Some(BackendPreference::parse(&raw).ok_or_else(|| {
                        format!(
                            "invalid --backend value {raw} (expected auto|native|ddagrab|gdigrab)"
                        )
                    })?);
                }
                "--encoder" => {
                    options.encoder =
                        Some(take_nonempty(tokens, &mut index, &name, inline.as_deref())?)
                }
                "--codec" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.codec = Some(Codec::parse(&raw).ok_or_else(|| {
                        format!("invalid --codec value {raw} (expected h264|hevc)")
                    })?);
                }
                "--preset" => {
                    options.preset =
                        Some(take_nonempty(tokens, &mut index, &name, inline.as_deref())?)
                }
                "--rate-control" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.rate_control = Some(RateControl::parse(&raw).ok_or_else(|| {
                        format!("invalid --rate-control value {raw} (expected vbr|cbr)")
                    })?);
                }
                "--draw-mouse" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.draw_mouse = Some(parse_boolean_flag(&name, &raw)?);
                }
                "--rect" => {
                    let raw = take_value(tokens, &mut index, &name, inline.as_deref())?;
                    options.rect = Some(parse_rect(&raw)?);
                }
                _ => return Err(format!("unknown option {name}")),
            }
            index += 1;
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            return Err(format!("unknown option {token}"));
        }
        positionals.push(token.clone());
        index += 1;
    }
    if let Some(first) = positionals.first() {
        options.command = Some(first.clone());
        if let Some(second) = positionals.get(1) {
            options.topic = Some(second.clone());
        }
        if let Some(extra) = positionals.get(2) {
            return Err(format!("unexpected argument {extra}"));
        }
    }
    Ok(options)
}

fn validate_raw(options: &RawOptions, command: &str) -> Result<(), String> {
    match command {
        "list" => {
            if let Some(topic) = &options.topic {
                return Err(format!("unexpected argument {topic}"));
            }
            if let Some(name) = options.capture_option_used() {
                return Err(format!("option {name} is not supported by media list"));
            }
            Ok(())
        }
        "capture" => {
            if let Some(topic) = &options.topic {
                return Err(format!("unexpected argument {topic}"));
            }
            if options.width.is_none() {
                return Err("missing required option --width <PIXELS>".to_string());
            }
            if options.height.is_none() {
                return Err("missing required option --height <PIXELS>".to_string());
            }
            Ok(())
        }
        "help" => Ok(()),
        other => Err(format!("unknown subcommand {other}")),
    }
}

fn build_config(options: &RawOptions, root: &Path) -> Result<MediaConfig, String> {
    let width = options
        .width
        .ok_or_else(|| "missing required option --width <PIXELS>".to_string())?;
    let height = options
        .height
        .ok_or_else(|| "missing required option --height <PIXELS>".to_string())?;
    let config = MediaConfig {
        root: root.to_path_buf(),
        backend: options.backend.unwrap_or(BackendPreference::Auto),
        encoder: options
            .encoder
            .clone()
            .unwrap_or_else(|| "h264_nvenc".to_string()),
        codec: options.codec.unwrap_or(Codec::H264),
        fps: options.fps.unwrap_or(120),
        width,
        height,
        rect: options.rect.unwrap_or_default(),
        quality: options.quality.unwrap_or(20),
        rate_control: options.rate_control.unwrap_or(RateControl::Vbr),
        bitrate_mbps: options.bitrate.unwrap_or(20),
        gop: options.gop,
        preset: options.preset.clone(),
        draw_mouse: options.draw_mouse.unwrap_or(false),
        adapter: options.adapter,
        output: options.output,
        dda_adapter: options.dda_adapter,
        dda_output_idx: options.dda_output_idx,
        native_verbose: true,
        ..MediaConfig::default()
    };
    config.validate().map_err(|err| err.to_string())?;
    Ok(config)
}

/// Nearest-rank quantile on a sorted non-empty slice.
fn quantile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (p.clamp(0.0, 1.0) * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

fn round_to(value: f64, digits: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let factor = 10_f64.powi(digits);
    (value * factor).round() / factor
}

#[derive(Debug, Default)]
struct EncStats {
    samples: Vec<f64>,
}

impl EncStats {
    fn push(&mut self, value: f64) {
        if value.is_finite() {
            self.samples.push(value);
        }
    }

    fn to_json(&self) -> Value {
        let count = self.samples.len();
        if count == 0 {
            return json!({
                "count": 0,
                "mean": null,
                "p50": null,
                "p90": null,
                "p99": null,
                "max": null,
            });
        }
        let mut sorted = self.samples.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mean = sorted.iter().sum::<f64>() / count as f64;
        let max = *sorted.last().unwrap_or(&0.0);
        json!({
            "count": count,
            "mean": round_to(mean, 3),
            "p50": round_to(quantile(&sorted, 0.50), 3),
            "p90": round_to(quantile(&sorted, 0.90), 3),
            "p99": round_to(quantile(&sorted, 0.99), 3),
            "max": round_to(max, 3),
        })
    }
}

#[derive(Debug, Default)]
struct Acc {
    frames: u64,
    bytes: u64,
    keyframes: u64,
    fresh_true: u64,
    fresh_false: u64,
    fresh_unknown: u64,
    enc: EncStats,
}

impl Acc {
    fn record(&mut self, frame: &CapturedFrame) {
        self.frames += 1;
        self.bytes = self.bytes.saturating_add(frame.data.len() as u64);
        if frame.keyframe {
            self.keyframes += 1;
        }
        match frame.fresh {
            Some(true) => self.fresh_true += 1,
            Some(false) => self.fresh_false += 1,
            None => self.fresh_unknown += 1,
        }
        if let Some(native) = &frame.native {
            self.enc.push(native.enc_ms);
        }
    }

    fn fresh_ratio(&self) -> Option<f64> {
        let known = self.fresh_true + self.fresh_false;
        if known == 0 {
            None
        } else {
            Some(self.fresh_true as f64 / known as f64)
        }
    }
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn collect_logs(buffer: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    buffer.lock().map(|guard| guard.clone()).unwrap_or_default()
}

fn attempts_json(media: &MediaCapture) -> Value {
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
    json!(attempts)
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

fn failure_value(
    command: &str,
    error: &str,
    user_message: &str,
    logs: &[String],
    attempts: &Value,
    extra: &[(&str, Value)],
) -> Value {
    let mut map = Map::new();
    map.insert("ok".to_string(), Value::Bool(false));
    map.insert("command".to_string(), Value::String(command.to_string()));
    map.insert("error".to_string(), Value::String(error.to_string()));
    map.insert(
        "user_message".to_string(),
        Value::String(user_message.to_string()),
    );
    map.insert("logs".to_string(), json!(logs));
    map.insert("attempts".to_string(), attempts.clone());
    for (key, value) in extra {
        map.insert((*key).to_string(), value.clone());
    }
    Value::Object(map)
}

fn run_json_failure(
    command: &str,
    error: &str,
    user_message: &str,
    logs: &[String],
    attempts: &Value,
    extra: &[(&str, Value)],
) -> crate::cli::CliRun {
    let value = failure_value(command, error, user_message, logs, attempts, extra);
    let mut stderr = join_lines(logs);
    if error != user_message && !error.is_empty() {
        stderr.push_str(&ensure_newline(error));
    }
    crate::cli::CliRun {
        code: 1,
        stdout: format!("{}\n", pretty_json(&value)),
        stderr,
    }
}

fn run_text_failure(logs: &[String], user_message: &str) -> crate::cli::CliRun {
    let mut stderr = join_lines(logs);
    stderr.push_str(&ensure_newline(user_message));
    crate::cli::CliRun {
        code: 1,
        stdout: String::new(),
        stderr,
    }
}

fn cmd_list(deps: &MediaCliDeps, options: &RawOptions) -> crate::cli::CliRun {
    let logs_buffer = Arc::new(Mutex::new(Vec::<String>::new()));
    let log: MediaLog = {
        let buffer = logs_buffer.clone();
        Arc::new(move |line: &str| {
            if let Ok(mut guard) = buffer.lock() {
                guard.push(line.to_string());
            }
        })
    };
    let config = MediaConfig {
        root: deps.root.clone(),
        ..MediaConfig::default()
    };
    let media = MediaCapture::new(config, log, None);
    match media.list_native_outputs() {
        Ok(outputs) => {
            let logs = collect_logs(&logs_buffer);
            if options.json {
                let rows: Vec<Value> = outputs
                    .iter()
                    .map(|output| {
                        json!({
                            "adapter": output.adapter,
                            "output": output.output,
                            "gpu": output.gpu,
                            "device": output.device,
                            "width": output.width,
                            "height": output.height,
                            "x": output.x,
                            "y": output.y,
                            "attached": output.attached,
                            "rect": {
                                "left": output.rect.left,
                                "top": output.rect.top,
                                "width": output.rect.width,
                                "height": output.rect.height,
                            },
                        })
                    })
                    .collect();
                let value = json!({
                    "ok": true,
                    "command": "media list",
                    "count": rows.len(),
                    "outputs": rows,
                    "logs": logs,
                });
                crate::cli::CliRun {
                    code: 0,
                    stdout: format!("{}\n", pretty_json(&value)),
                    stderr: join_lines(&logs),
                }
            } else {
                let mut stdout = String::new();
                for output in &outputs {
                    stdout.push_str(&format!(
                        "native #{}.{}  {}  {}x{} @ ({},{})  {}  attached={}\n",
                        output.adapter,
                        output.output,
                        output.gpu,
                        output.width,
                        output.height,
                        output.x,
                        output.y,
                        output.device,
                        if output.attached { 1 } else { 0 }
                    ));
                }
                crate::cli::CliRun {
                    code: 0,
                    stdout,
                    stderr: join_lines(&logs),
                }
            }
        }
        Err(err) => {
            let logs = collect_logs(&logs_buffer);
            let detail = err.to_string();
            let user_message =
                format!("列出采集输出失败：{detail} / failed to list capture outputs: {detail}");
            let attempts = Value::Null;
            if options.json {
                run_json_failure("media list", &detail, &user_message, &logs, &attempts, &[])
            } else {
                run_text_failure(&logs, &user_message)
            }
        }
    }
}

fn cmd_capture(deps: &MediaCliDeps, options: &RawOptions) -> crate::cli::CliRun {
    let config = match build_config(options, &deps.root) {
        Ok(config) => config,
        Err(message) => return usage_error(&message, options.json),
    };
    let duration_secs = options.duration.unwrap_or(10.0);
    let trace_writer = match &options.trace {
        Some(path) => match TraceWriter::create(Path::new(path)) {
            Ok(writer) => Some(writer),
            Err(err) => {
                let detail = err.to_string();
                let user_message = format!(
                    "无法创建 trace 文件：{detail} / failed to create trace file: {detail}"
                );
                let logs = Vec::new();
                let attempts = Value::Null;
                if options.json {
                    return run_json_failure(
                        "media capture",
                        &detail,
                        &user_message,
                        &logs,
                        &attempts,
                        &[],
                    );
                }
                return run_text_failure(&logs, &user_message);
            }
        },
        None => None,
    };
    let logs_buffer = Arc::new(Mutex::new(Vec::<String>::new()));
    let perf_buffer = Arc::new(Mutex::new(Vec::<NativePerfLine>::new()));
    let log: MediaLog = {
        let buffer = logs_buffer.clone();
        Arc::new(move |line: &str| {
            if let Ok(mut guard) = buffer.lock() {
                guard.push(line.to_string());
            }
        })
    };
    let trace_sink: TraceSink = {
        let perf_buffer = perf_buffer.clone();
        let writer = trace_writer.clone();
        Arc::new(move |event: &TraceEvent| {
            if let TraceEvent::NativePerf { perf, .. } = event {
                if let Ok(mut guard) = perf_buffer.lock() {
                    guard.push(perf.clone());
                }
            }
            if let Some(writer) = &writer {
                writer.write_line(&event.to_json_string());
            }
        })
    };
    let media = MediaCapture::new(config.clone(), log, Some(trace_sink));
    let started = Instant::now();
    let info = match media.start() {
        Ok(info) => info,
        Err(err) => {
            let startup_ms = elapsed_ms(started);
            let logs = collect_logs(&logs_buffer);
            let attempts = attempts_json(&media);
            let detail = err.to_string();
            // `MediaCapture::start` already prefixes its error with the same
            // Chinese phrase; strip it once so the user message does not read
            // "采集启动失败：采集启动失败: ...".
            let detail = detail
                .strip_prefix("采集启动失败: ")
                .unwrap_or(&detail)
                .to_string();
            let user_message =
                format!("采集启动失败：{detail} / capture failed to start: {detail}");
            let extra = [
                ("width", json!(config.width)),
                ("height", json!(config.height)),
                ("fps", json!(config.fps)),
                ("startup_ms", json!(round_to(startup_ms, 1))),
                ("trace_path", json!(options.trace)),
            ];
            if options.json {
                return run_json_failure(
                    "media capture",
                    &detail,
                    &user_message,
                    &logs,
                    &attempts,
                    &extra,
                );
            }
            return run_text_failure(&logs, &user_message);
        }
    };
    let startup_ms = elapsed_ms(started);
    let duration = Duration::from_secs_f64(duration_secs);
    let capture_start = Instant::now();
    let mut acc = Acc::default();
    let mut failure: Option<(String, String)> = None;
    loop {
        let elapsed = capture_start.elapsed();
        if elapsed >= duration {
            break;
        }
        let wait = duration
            .saturating_sub(elapsed)
            .min(Duration::from_millis(100));
        for frame in &media.get_frames(wait) {
            acc.record(frame);
        }
        if capture_start.elapsed() < duration {
            if media.access_lost() {
                let detail = format!(
                    "capture access lost (AcquireNextFrame ACCESS_LOST): {}",
                    first_line(&media.error_tail()).unwrap_or_else(|| "(no stderr)".to_string())
                );
                let user_message = format!(
                    "采集访问丢失（桌面切换或显卡复位）：{detail} / capture access lost (desktop switch or GPU reset): {detail}"
                );
                failure = Some((detail, user_message));
                break;
            }
            if media.dead() {
                for frame in &media.get_frames(Duration::ZERO) {
                    acc.record(frame);
                }
                let code = media.last_exit_code();
                let tail =
                    first_line(&media.error_tail()).unwrap_or_else(|| "(no stderr)".to_string());
                let detail = format!("capture backend exited early (exit_code={code:?}): {tail}");
                let user_message = format!(
                    "采集进程在到时长之前意外退出：{detail} / capture backend exited before the requested duration: {detail}"
                );
                failure = Some((detail, user_message));
                break;
            }
        }
    }
    let elapsed_ms = elapsed_ms(capture_start);
    media.stop();
    let exit_code = media.last_exit_code();
    if let Some(writer) = &trace_writer {
        if let Some(err) = writer.last_error() {
            if let Ok(mut guard) = logs_buffer.lock() {
                guard.push(err);
            }
        }
    }
    let logs = collect_logs(&logs_buffer);
    let attempts = attempts_json(&media);
    if let Some((error, user_message)) = failure {
        let extra = [
            ("backend", json!(info.backend)),
            ("width", json!(info.width)),
            ("height", json!(info.height)),
            ("fps", json!(config.fps)),
            ("frames", json!(acc.frames)),
            ("bytes", json!(acc.bytes)),
            ("keyframes", json!(acc.keyframes)),
            ("startup_ms", json!(round_to(startup_ms, 1))),
            ("elapsed_ms", json!(round_to(elapsed_ms, 1))),
            ("exit_code", json!(exit_code)),
            ("trace_path", json!(options.trace)),
        ];
        if options.json {
            return run_json_failure(
                "media capture",
                &error,
                &user_message,
                &logs,
                &attempts,
                &extra,
            );
        }
        return run_text_failure(&logs, &user_message);
    }
    let fps_actual = if elapsed_ms > 0.0 {
        acc.frames as f64 * 1000.0 / elapsed_ms
    } else {
        0.0
    };
    let fresh_ratio = acc.fresh_ratio();
    let perf_lines: Vec<NativePerfLine> = perf_buffer
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let native_perf: Vec<Value> = perf_lines.iter().map(NativePerfLine::to_json).collect();
    let last_native_perf = perf_lines
        .last()
        .map(NativePerfLine::to_json)
        .unwrap_or(Value::Null);
    if options.json {
        let value = json!({
            "ok": true,
            "command": "media capture",
            "backend": info.backend,
            "attempts": attempts,
            "width": info.width,
            "height": info.height,
            "fps": config.fps,
            "frames": acc.frames,
            "bytes": acc.bytes,
            "keyframes": acc.keyframes,
            "duration_ms": round_to(duration_secs * 1000.0, 1),
            "elapsed_ms": round_to(elapsed_ms, 1),
            "fps_actual": round_to(fps_actual, 3),
            "fresh_ratio": fresh_ratio.map(|value| round_to(value, 4)),
            "fresh": {
                "true": acc.fresh_true,
                "false": acc.fresh_false,
                "unknown": acc.fresh_unknown,
            },
            "enc_ms": acc.enc.to_json(),
            "native_perf": native_perf,
            "last_native_perf": last_native_perf,
            "startup_ms": round_to(startup_ms, 1),
            "exit_code": exit_code,
            "trace_path": options.trace,
            "logs": logs,
        });
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: join_lines(&logs),
        }
    } else {
        let mut human = String::new();
        human.push_str(&format!(
            "采集完成: backend={} {}x{}@{}\n",
            info.backend, info.width, info.height, config.fps
        ));
        human.push_str(&format!(
            "帧数: {}，字节: {}，关键帧: {}\n",
            acc.frames, acc.bytes, acc.keyframes
        ));
        human.push_str(&format!(
            "实际帧率: {:.1} fps，新内容占比: {}\n",
            fps_actual,
            fresh_ratio
                .map(|value| format!("{:.1}%", value * 100.0))
                .unwrap_or_else(|| "n/a".to_string())
        ));
        if let Some(perf) = perf_lines.last() {
            human.push_str(&format!(
                "native perf: fps={:.1} mbps={:.2} enc_p50={:.2} enc_p90={:.2} enc_max={:.2} acq_gap_p50={:.2} repeats={}({}) dropped={}({})\n",
                perf.fps,
                perf.mbps,
                perf.enc_p50_ms,
                perf.enc_p90_ms,
                perf.enc_max_ms,
                perf.acq_gap_p50_ms,
                perf.repeats_run,
                perf.repeats_max,
                perf.dropped,
                perf.dropped_max
            ));
        }
        human.push_str(&format!(
            "启动耗时: {:.1} ms，退出码: {}\n",
            startup_ms,
            exit_code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "n/a".to_string())
        ));
        if let Some(path) = &options.trace {
            human.push_str(&format!("trace: {path}\n"));
        }
        crate::cli::CliRun {
            code: 0,
            stdout: human,
            stderr: join_lines(&logs),
        }
    }
}

/// Runs the media CLI for tokens (the arguments after media).
pub fn run_media_cli(tokens: &[OsString], deps: &MediaCliDeps) -> crate::cli::CliRun {
    let strings: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let json_anywhere = strings.iter().any(|token| token == "--json");
    let parsed = match parse_media(&strings) {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message, json_anywhere),
    };
    let command = parsed.command.clone().unwrap_or_default();
    if parsed.help || command == "help" || command.is_empty() {
        let topic = if command == "help" {
            parsed.topic.as_deref()
        } else if command.is_empty() {
            None
        } else {
            Some(command.as_str())
        };
        return help_run(topic, parsed.json);
    }
    if let Err(message) = validate_raw(&parsed, &command) {
        return usage_error(&message, parsed.json);
    }
    let root = parsed
        .root
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| deps.root.clone());
    let data_dir = parsed
        .data_dir
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| deps.data_dir.clone());
    let effective = MediaCliDeps { root, data_dir };
    match command.as_str() {
        "list" => cmd_list(&effective, &parsed),
        "capture" => cmd_capture(&effective, &parsed),
        other => usage_error(&format!("unknown subcommand {other}"), parsed.json),
    }
}

/// Real entry point: resolves --root and --data-dir from the process
/// environment and the raw tokens, then runs the media CLI.
pub fn run_media_cli_real(tokens: &[OsString]) -> crate::cli::CliRun {
    let resolver = PathResolver::from_process();
    let root_override = option_path_os(tokens, "--root");
    let root = root_override
        .clone()
        .unwrap_or_else(|| resolver.root().to_path_buf());
    let data_dir = option_path_os(tokens, "--data-dir").unwrap_or_else(|| {
        if root_override.is_some() {
            root.clone()
        } else {
            resolver.data_dir()
        }
    });
    let deps = MediaCliDeps { root, data_dir };
    run_media_cli(tokens, &deps)
}

/// Finds the media subcommand in full program arguments and returns the tokens
/// after media (or after help media).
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
            if VALUE_OPTIONS.contains(&name) && !token.contains('=') {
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
    if first_text == "media" {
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
            .map(|arg| arg.to_string_lossy() == "media")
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

/// String flavour of dispatch_tokens_os.
pub(crate) fn dispatch_tokens(args: &[String]) -> Option<Vec<OsString>> {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    dispatch_tokens_os(&os)
}

fn option_path_os(tokens: &[OsString], name: &str) -> Option<PathBuf> {
    let mut index = 0usize;
    while index < tokens.len() {
        let raw = tokens[index].to_string_lossy();
        if raw == name {
            let value = tokens.get(index + 1)?;
            if value.is_empty() {
                return None;
            }
            return Some(PathBuf::from(value));
        }
        if let Some(rest) = raw
            .strip_prefix(name)
            .and_then(|tail| tail.strip_prefix('='))
        {
            if rest.is_empty() {
                return None;
            }
            return Some(PathBuf::from(rest));
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(tokens: &[&str]) -> Vec<String> {
        tokens.iter().map(|token| (*token).to_string()).collect()
    }

    fn os_args(tokens: &[&str]) -> Vec<OsString> {
        tokens.iter().map(OsString::from).collect()
    }

    fn deps() -> MediaCliDeps {
        MediaCliDeps {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/dx-app-media-test-missing-root"),
            data_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/dx-app-media-test-data"),
        }
    }

    fn parse_json_stdout(run: &crate::cli::CliRun) -> Value {
        serde_json::from_str(&run.stdout).expect("stdout must be valid JSON")
    }

    #[test]
    fn capture_defaults_match_the_contract() {
        let parsed =
            parse_media(&args(&["capture", "--width", "2560", "--height", "1600"])).expect("parse");
        validate_raw(&parsed, "capture").expect("validate");
        let config = build_config(&parsed, Path::new("R")).expect("build");
        assert_eq!(config.root, PathBuf::from("R"));
        assert_eq!(config.backend, BackendPreference::Auto);
        assert_eq!(config.encoder, "h264_nvenc");
        assert_eq!(config.codec, Codec::H264);
        assert_eq!(config.fps, 120);
        assert_eq!((config.width, config.height), (2560, 1600));
        assert_eq!(config.quality, 20);
        assert_eq!(config.bitrate_mbps, 20);
        assert_eq!(config.rate_control, RateControl::Vbr);
        assert_eq!(config.gop, None);
        assert_eq!(config.preset, None);
        assert!(!config.draw_mouse);
        assert_eq!(config.rect, CaptureRect::default());
        assert_eq!(config.adapter, None);
        assert_eq!(config.output, None);
        assert_eq!(config.dda_adapter, None);
        assert_eq!(config.dda_output_idx, None);
        assert!(config.native_verbose);
    }

    #[test]
    fn parses_every_capture_option_both_spellings() {
        let parsed = parse_media(&args(&[
            "capture",
            "--width=1920",
            "--height",
            "1080",
            "--fps",
            "60",
            "--duration=2.5",
            "--backend",
            "gdigrab",
            "--encoder",
            "libx264",
            "--codec",
            "hevc",
            "--quality=23",
            "--bitrate",
            "30",
            "--gop",
            "0",
            "--preset",
            "p3",
            "--rate-control",
            "cbr",
            "--draw-mouse",
            "1",
            "--rect",
            "-1920,50,1920,1080",
            "--adapter",
            "1",
            "--output=0",
            "--dda-adapter",
            "2",
            "--dda-output-idx",
            "3",
            "--trace",
            "out/trace.jsonl",
            "--root",
            "R",
            "--data-dir",
            "D",
            "--json",
        ]))
        .expect("parse");
        validate_raw(&parsed, "capture").expect("validate");
        let config = build_config(&parsed, Path::new("R")).expect("build");
        assert_eq!(config.fps, 60);
        assert_eq!(config.backend, BackendPreference::Gdigrab);
        assert_eq!(config.encoder, "libx264");
        assert_eq!(config.codec, Codec::Hevc);
        assert_eq!(config.quality, 23);
        assert_eq!(config.bitrate_mbps, 30);
        assert_eq!(config.gop, Some(0));
        assert_eq!(config.preset.as_deref(), Some("p3"));
        assert_eq!(config.rate_control, RateControl::Cbr);
        assert!(config.draw_mouse);
        assert_eq!(config.rect, CaptureRect::new(-1920, 50, 1920, 1080));
        assert_eq!(config.adapter, Some(1));
        assert_eq!(config.output, Some(0));
        assert_eq!(config.dda_adapter, Some(2));
        assert_eq!(config.dda_output_idx, Some(3));
        assert_eq!(parsed.duration, Some(2.5));
        assert_eq!(parsed.trace.as_deref(), Some("out/trace.jsonl"));
        assert_eq!(parsed.root.as_deref(), Some("R"));
        assert_eq!(parsed.data_dir.as_deref(), Some("D"));
        assert!(parsed.json);
    }

    #[test]
    fn last_flag_wins() {
        let parsed = parse_media(&args(&[
            "capture",
            "--width",
            "1280",
            "--width=1920",
            "--height",
            "720",
            "--fps",
            "30",
            "--fps=120",
        ]))
        .expect("parse");
        assert_eq!(parsed.width, Some(1920));
        assert_eq!(parsed.fps, Some(120));
    }

    #[test]
    fn rejects_missing_and_bad_values() {
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (vec!["capture"], "missing required option --width"),
            (
                vec!["capture", "--height", "1080"],
                "missing required option --width",
            ),
            (
                vec!["capture", "--width", "1920"],
                "missing required option --height",
            ),
            (
                vec!["capture", "--width", "0", "--height", "1080"],
                "invalid --width value 0",
            ),
            (
                vec!["capture", "--width", "1920", "--height", "4321"],
                "invalid --height value 4321",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--fps", "0",
                ],
                "invalid --fps value 0",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--fps", "481",
                ],
                "invalid --fps value 481",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--duration",
                    "0",
                ],
                "invalid --duration value 0",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--duration",
                    "soon",
                ],
                "invalid --duration value soon",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--quality",
                    "52",
                ],
                "invalid --quality value 52",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--bitrate",
                    "0",
                ],
                "invalid --bitrate value 0",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--backend",
                    "ffmpeg",
                ],
                "invalid --backend value ffmpeg",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--codec", "av1",
                ],
                "invalid --codec value av1",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--rate-control",
                    "crf",
                ],
                "invalid --rate-control value crf",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--draw-mouse",
                    "2",
                ],
                "invalid --draw-mouse value 2",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--rect", "1,2,3",
                ],
                "invalid --rect value 1,2,3",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--rect", "1,2,0,4",
                ],
                "invalid --rect value 1,2,0,4",
            ),
            (
                vec![
                    "capture", "--width", "1920", "--height", "1080", "--gop", "-1",
                ],
                "invalid --gop value -1",
            ),
            (
                vec![
                    "capture",
                    "--width",
                    "1920",
                    "--height",
                    "1080",
                    "--adapter",
                    "x",
                ],
                "invalid --adapter value x",
            ),
            (
                vec!["capture", "--width", "1920", "--height", "1080", "--bogus"],
                "unknown option --bogus",
            ),
            (
                vec!["capture", "--width", "1920", "--height", "1080", "--json=1"],
                "option --json does not take a value",
            ),
            (
                vec!["capture", "--width", "1920", "--height", "1080", "--trace"],
                "option --trace requires a value",
            ),
            (
                vec!["capture", "--width", "1920", "--height", "1080", "extra"],
                "unexpected argument extra",
            ),
            (vec!["bogus"], "unknown subcommand bogus"),
            (
                vec!["list", "--fps", "120"],
                "option --fps is not supported by media list",
            ),
            (
                vec!["list", "--width", "1920", "--height", "1080"],
                "option --width is not supported by media list",
            ),
        ];
        for (tokens, expected) in cases {
            let result = parse_media(&args(&tokens)).and_then(|parsed| {
                let command = parsed.command.clone().unwrap_or_default();
                validate_raw(&parsed, &command)?;
                if command == "capture" {
                    build_config(&parsed, Path::new("R"))?;
                }
                Ok(())
            });
            let message = result.expect_err("must reject");
            assert!(
                message.contains(expected),
                "tokens {tokens:?}: expected {expected:?} in {message:?}"
            );
        }
    }

    #[test]
    fn rect_accepts_negative_origin_and_trims() {
        assert_eq!(
            parse_rect(" -1920 , -50 , 1920 , 1080 ").unwrap(),
            CaptureRect::new(-1920, -50, 1920, 1080)
        );
        assert_eq!(
            parse_rect("0,0,2560,1600").unwrap(),
            CaptureRect::new(0, 0, 2560, 1600)
        );
    }

    #[test]
    fn enc_stats_quantiles_and_empty_case() {
        let empty = EncStats::default().to_json();
        assert_eq!(empty["count"], 0);
        assert!(empty["mean"].is_null());
        let mut stats = EncStats::default();
        for value in [1.0, 2.0, 3.0, 4.0, 5.0, f64::NAN] {
            stats.push(value);
        }
        let value = stats.to_json();
        assert_eq!(value["count"], 5);
        assert_eq!(value["mean"], 3.0);
        assert_eq!(value["p50"], 3.0);
        assert_eq!(value["p90"], 5.0);
        assert_eq!(value["p99"], 5.0);
        assert_eq!(value["max"], 5.0);
    }

    #[test]
    fn acc_tracks_fresh_ratio_and_enc_samples() {
        let mut acc = Acc::default();
        let frame = |fresh: Option<bool>, enc_ms: Option<f64>| CapturedFrame {
            data: vec![0u8; 10],
            keyframe: true,
            stamp_us: 1,
            fresh,
            native: enc_ms.map(|value| dx_media::NativeFrameInfo {
                frame_index: 0,
                t_out_us: 0,
                enc_ms: value,
                fresh: fresh.unwrap_or(true),
                bytes: 10,
                width: 1,
                height: 1,
            }),
        };
        acc.record(&frame(Some(true), Some(1.0)));
        acc.record(&frame(Some(false), Some(3.0)));
        acc.record(&frame(Some(true), Some(2.0)));
        assert_eq!(acc.frames, 3);
        assert_eq!(acc.bytes, 30);
        assert_eq!(acc.keyframes, 3);
        assert_eq!(acc.fresh_ratio(), Some(2.0 / 3.0));
        assert_eq!(acc.enc.samples.len(), 3);
        let mut unknown = Acc::default();
        unknown.record(&frame(None, None));
        assert_eq!(unknown.fresh_ratio(), None);
        assert!(unknown.enc.samples.is_empty());
    }

    #[test]
    fn dispatch_finds_media_and_skips_value_options() {
        assert_eq!(
            dispatch_tokens(&args(&["media", "list"])),
            Some(os_args(&["list"]))
        );
        assert_eq!(
            dispatch_tokens(&args(&["help", "media"])),
            Some(vec![OsString::from("help")])
        );
        assert_eq!(
            dispatch_tokens(&args(&["--root", "R", "media", "list", "--json"])),
            Some(os_args(&["--root", "R", "list", "--json"]))
        );
        assert_eq!(
            dispatch_tokens(&args(&["--data-dir", "media", "media", "capture"])),
            Some(os_args(&["--data-dir", "media", "capture"]))
        );
        assert!(dispatch_tokens(&args(&["--root", "media"])).is_none());
        assert!(dispatch_tokens(&args(&["session", "media"])).is_none());
    }

    #[test]
    fn help_and_usage_errors_follow_the_cli_contract() {
        let deps = deps();
        let help = run_media_cli(&os_args(&["--help"]), &deps);
        assert_eq!(help.code, 0);
        assert!(help
            .stdout
            .contains("dx-app media capture --width W --height H"));
        assert!(help.stdout.contains("--trace FILE"));
        assert!(help.stderr.is_empty());

        let capture_help = run_media_cli(&os_args(&["capture", "--help"]), &deps);
        assert_eq!(capture_help.code, 0);
        assert!(capture_help.stdout.contains("--width W --height H"));

        let json_help = run_media_cli(&os_args(&["--json", "--help"]), &deps);
        assert_eq!(json_help.code, 0);
        let value = parse_json_stdout(&json_help);
        assert_eq!(value["ok"], true);
        assert_eq!(value["command"], "help");

        let usage = run_media_cli(&os_args(&["capture", "--json"]), &deps);
        assert_eq!(usage.code, 2);
        assert!(usage.stderr.is_empty());
        let value = parse_json_stdout(&usage);
        assert_eq!(value["ok"], false);
        assert!(value["error"].as_str().unwrap().contains("--width"));
        assert!(value["user_message"].as_str().unwrap().contains("用法错误"));

        let text_usage = run_media_cli(&os_args(&["capture"]), &deps);
        assert_eq!(text_usage.code, 2);
        assert!(text_usage.stdout.is_empty());
        assert!(text_usage.stderr.contains("dx-app media:"));
    }

    #[test]
    fn list_reports_missing_engine_as_runtime_failure() {
        let deps = deps();
        let run = run_media_cli(&os_args(&["list", "--root"]), &deps);
        assert_eq!(run.code, 2);
        assert!(run.stdout.is_empty());
        assert!(run.stderr.contains("requires a value"));

        let fake_root = deps.root.clone();
        let root = fake_root.to_string_lossy().into_owned();
        let run = run_media_cli(&os_args(&["list", "--json", "--root", &root]), &deps);
        assert_eq!(run.code, 1, "stdout={} stderr={}", run.stdout, run.stderr);
        let value = parse_json_stdout(&run);
        assert_eq!(value["ok"], false);
        assert_eq!(value["command"], "media list");
        assert!(!value["error"].as_str().unwrap_or("").is_empty());
        assert!(value["logs"].is_array());
    }

    #[test]
    fn capture_reports_missing_engines_with_attempts() {
        let deps = deps();
        let root = deps.root.to_string_lossy().into_owned();
        let run = run_media_cli(
            &os_args(&[
                "capture",
                "--width",
                "320",
                "--height",
                "180",
                "--fps",
                "30",
                "--duration",
                "1",
                "--json",
                "--root",
                &root,
            ]),
            &deps,
        );
        assert_eq!(run.code, 1, "stdout={} stderr={}", run.stdout, run.stderr);
        let value = parse_json_stdout(&run);
        assert_eq!(value["ok"], false);
        assert_eq!(value["command"], "media capture");
        assert!(value["attempts"].is_array());
        assert!(!value["error"].as_str().unwrap_or("").is_empty());
        assert!(value["user_message"]
            .as_str()
            .unwrap_or("")
            .contains("采集启动失败"));
        assert!(value["logs"].is_array());
    }

    #[test]
    fn capture_trace_path_failure_is_reported_before_start() {
        let deps = deps();
        let root = deps.root.to_string_lossy().into_owned();
        let trace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../rust/target/dx-app-media-test-trace-root-file");
        std::fs::create_dir_all(trace_root.parent().unwrap()).ok();
        std::fs::File::create(&trace_root).ok();
        let bad_trace = trace_root
            .join("sub/trace.jsonl")
            .to_string_lossy()
            .into_owned();
        let run = run_media_cli(
            &os_args(&[
                "capture", "--width", "320", "--height", "180", "--trace", &bad_trace, "--json",
                "--root", &root,
            ]),
            &deps,
        );
        assert_eq!(run.code, 1, "stdout={} stderr={}", run.stdout, run.stderr);
        let value = parse_json_stdout(&run);
        assert_eq!(value["ok"], false);
        assert_eq!(value["command"], "media capture");
        assert!(value["error"].as_str().unwrap_or("").contains("trace"));
    }
}
