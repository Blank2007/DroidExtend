//! `dx-app input` - touch reverse-control CLI for stage 6.
//!
//! Subcommands wrap `dx-input`:
//! - `input serve` runs the loopback touch listener (27184 by default) with
//!   optional auth/injection/watchdog settings and prints a summary.
//! - `input map` maps normalized phone coordinates through the same formula as
//!   the injector without injecting anything.
//! - `input desktop` reports the physical and virtual desktop rectangles.
//! - `input auth-vector` prints the deterministic auth extension test vector.
//!
//! Logs and port announcements always go to stderr immediately (so a harness can
//! read the ephemeral port from `触摸通道监听 127.0.0.1:<port>`); with `--json`
//! stdout contains only the final JSON summary.

use std::ffi::OsString;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::serde_json::{json, Value};
use dx_input::auth::{challenge_record, hmac_sha256, proof, response_records, AUTH_MSG_PREFIX};
use dx_input::types::{InjectMode, PhoneNotice, TouchConfig};
use dx_input::win32;
use dx_input::{auth::AuthMode, TouchServer};
use dx_protocol::touch::{abs_coords, screen_point, ScreenRect};

/// Options that consume the following token as their value.
const VALUE_OPTIONS: [&str; 23] = [
    "--data-dir",
    "--config",
    "--legacy-settings",
    "--log",
    "--root",
    "--port",
    "--duration",
    "--rect",
    "--device",
    "--desktop",
    "--auth",
    "--secret",
    "--inject",
    "--record",
    "--double-click-ms",
    "--watchdog-ms",
    "--stuck-after",
    "--sync-ttl-ms",
    "--auth-window-ms",
    "--auth-cooldown-ms",
    "--auth-fail-threshold",
    "--nx",
    "--ny",
];

const DEFAULT_SECRET_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const DEFAULT_NONCE: u32 = 0x1122_3344;

#[derive(Debug, Clone, Default)]
struct RawOptions {
    command: Option<String>,
    topic: Option<String>,
    help: bool,
    json: bool,
    port: Option<u16>,
    duration: Option<f64>,
    rect: Option<ScreenRect>,
    device: Option<String>,
    desktop: Option<ScreenRect>,
    auth: Option<AuthMode>,
    secret: Option<String>,
    nonce: Option<u32>,
    inject: Option<String>,
    record: Option<String>,
    double_click_ms: Option<u32>,
    watchdog_ms: Option<u64>,
    stuck_after: Option<f64>,
    sync_ttl_ms: Option<u64>,
    auth_window_ms: Option<u64>,
    auth_cooldown_ms: Option<u64>,
    auth_fail_threshold: Option<u32>,
    nx: Option<u16>,
    ny: Option<u16>,
}

fn pretty_json(value: &Value) -> String {
    dx_core::serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
}

fn ensure_newline(text: &str) -> String {
    if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

fn rect_json(rect: &ScreenRect) -> Value {
    json!({
        "left": rect.left,
        "top": rect.top,
        "width": rect.width,
        "height": rect.height,
    })
}

fn full_help() -> String {
    [
        "DroidExtend input CLI (stage 6: touch reverse control with compatible auth)",
        "",
        "USAGE:",
        "    dx-app input serve --port N [OPTIONS]",
        "    dx-app input map --nx N --ny N [OPTIONS]",
        "    dx-app input desktop [--json]",
        "    dx-app input auth-vector [--secret HEX] [--nonce N] [--json]",
        "    dx-app input help [serve|map|desktop|auth-vector]",
        "",
        "SUBCOMMANDS:",
        "    serve        Run the loopback touch listener (9-byte records, single active",
        "                 connection, MOVE folding, gestures, double-click, watchdog).",
        "    map          Map normalized phone coordinates to screen pixels and SendInput",
        "                 absolute ticks without injecting anything.",
        "    desktop      Print the physical and virtual desktop rectangles.",
        "    auth-vector  Print the deterministic auth extension vector (challenge/proof).",
        "    help         Show this help or a subcommand help.",
        "",
        "OPTIONS (serve):",
        "    --port N                  Listen port on 127.0.0.1; 0 picks a free port (default 27184)",
        "    --duration SEC            Run for SEC seconds (default: run until killed)",
        "    --rect X,Y,W,H            Target rectangle mapped by touch (default: virtual desktop)",
        "    --device NAME             Display device to follow (e.g. \\.\\DISPLAY31)",
        "    --desktop L,T,W,H         Override the physical desktop rectangle (tests)",
        "    --auth off|compat|strict  Auth extension mode (default compat)",
        "    --secret HEX              Fixed 32-byte auth secret (hex; default random per server)",
        "    --inject win32|null|record  Injection backend (default win32)",
        "    --record FILE             JSONL injection log (required when --inject record)",
        "    --double-click-ms N       Double-click window override in ms (default: system value, clamped 100..=1000)",
        "    --watchdog-ms N           Watchdog period in ms (default 2000)",
        "    --stuck-after SEC         Release a held press after SEC seconds (default 30)",
        "    --sync-ttl-ms N           Display mapping refresh interval in ms (default 1000)",
        "    --auth-window-ms N        Auth failure sliding window in ms (default 10000)",
        "    --auth-cooldown-ms N      Auth failure cooldown in ms (default 10000)",
        "    --auth-fail-threshold N   Failures in window before cooldown (default 5)",
        "    --json                    Print only the final summary as JSON on stdout",
        "",
        "OPTIONS (map):",
        "    --nx N --ny N             Normalized coordinates 0..=65535",
        "    --rect X,Y,W,H            Target rectangle (default: device rect or virtual desktop)",
        "    --device NAME             Follow this display device when --rect is omitted",
        "    --desktop L,T,W,H         Override the physical desktop rectangle",
        "",
        "OPTIONS (auth-vector):",
        "    --secret HEX              Secret bytes (default 000102...1f)",
        "    --nonce N                 Challenge nonce u32, decimal or 0x hex (default 0x11223344)",
        "",
        "Logs and the listen line are written to stderr immediately; JSON mode writes",
        "only the final summary to stdout. Exit codes: 0 success, 1 runtime error,",
        "2 usage error.",
        "",
    ]
    .join("\n")
}

fn serve_help() -> String {
    "USAGE:\n    dx-app input serve --port N [--duration SEC] [OPTIONS]\n\nRun the touch listener. The listen line 触摸通道监听 127.0.0.1:<port> is written\nto stderr as soon as the socket is bound (also with --json), followed by all\ntouch logs. --inject record requires --record FILE; --record without\n--inject record is a usage error.\nRun 'dx-app input --help' for all options.\n".to_string()
}

fn map_help() -> String {
    "USAGE:\n    dx-app input map --nx N --ny N [--rect X,Y,W,H] [--desktop L,T,W,H] [--device NAME] [--json]\n\nMap normalized coordinates to screen pixels (x,y) and SendInput absolute ticks\n(dx,dy) using the same formula as the injector, without injecting.\n".to_string()
}

fn desktop_help() -> String {
    "USAGE:\n    dx-app input desktop [--json]\n\nPrint the physical desktop (union of monitor rectangles) and the virtual\ndesktop (GetSystemMetrics SM_*VIRTUALSCREEN).\n".to_string()
}

fn auth_vector_help() -> String {
    "USAGE:\n    dx-app input auth-vector [--secret HEX] [--nonce N] [--json]\n\nPrint the deterministic auth test vector: challenge record, message, HMAC-SHA256,\n16-byte proof and the four response records.\n".to_string()
}

fn help_run(topic: Option<&str>, json_mode: bool) -> crate::cli::CliRun {
    let text = match topic {
        Some("serve") => serve_help(),
        Some("map") => map_help(),
        Some("desktop") => desktop_help(),
        Some("auth-vector") => auth_vector_help(),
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
            stderr: format!("dx-app input: {message}\n\nRun dx-app input --help for usage.\n"),
        }
    }
}

fn runtime_error(command: &str, message: &str, json_mode: bool) -> crate::cli::CliRun {
    let user_message = format!("触摸操作失败：{message} / touch operation failed: {message}");
    if json_mode {
        let value = json!({
            "ok": false,
            "command": command,
            "error": message,
            "user_message": user_message,
        });
        crate::cli::CliRun {
            code: 1,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: format!("{user_message}\n"),
        }
    } else {
        crate::cli::CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("{user_message}\n"),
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
        if value.is_empty() {
            return Err(format!("option {name} requires a non-empty value"));
        }
        return Ok(value.to_string());
    }
    let next = *index + 1;
    if next >= tokens.len() {
        return Err(format!("option {name} requires a value"));
    }
    let value = &tokens[next];
    if value.is_empty() || value.starts_with("--") {
        return Err(format!("option {name} requires a value"));
    }
    *index = next;
    Ok(value.clone())
}

fn parse_screen_rect(name: &str, raw: &str) -> Result<ScreenRect, String> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 4 {
        return Err(format!(
            "invalid {name} value {raw} (expected X,Y,W,H with 4 integers)"
        ));
    }
    let mut values = [0i32; 4];
    for (slot, part) in values.iter_mut().zip(parts.iter()) {
        *slot = part.trim().parse::<i32>().map_err(|_| {
            format!("invalid {name} value {raw} (expected X,Y,W,H with 4 integers)")
        })?;
    }
    if values[2] <= 0 || values[3] <= 0 {
        return Err(format!(
            "invalid {name} value {raw} (width and height must be positive)"
        ));
    }
    Ok(ScreenRect::new(values[0], values[1], values[2], values[3]))
}

fn parse_u16(name: &str, raw: &str) -> Result<u16, String> {
    raw.trim()
        .parse::<u16>()
        .map_err(|_| format!("invalid {name} value {raw} (expected an integer in 0..=65535)"))
}

fn parse_u64(name: &str, raw: &str, min: u64) -> Result<u64, String> {
    let value: u64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid {name} value {raw} (expected an integer >= {min})"))?;
    if value < min {
        return Err(format!(
            "invalid {name} value {raw} (expected an integer >= {min})"
        ));
    }
    Ok(value)
}

fn parse_f64(name: &str, raw: &str, min: f64, exclusive: bool) -> Result<f64, String> {
    let value: f64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid {name} value {raw} (expected a number)"))?;
    if !value.is_finite() || value < min || (exclusive && value <= min) {
        let bound = if exclusive { ">" } else { ">=" };
        return Err(format!(
            "invalid {name} value {raw} (expected a number {bound} {min})"
        ));
    }
    Ok(value)
}

fn parse_nonce(raw: &str) -> Result<u32, String> {
    let text = raw.trim();
    let parsed = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16)
    } else {
        text.parse::<u32>()
    };
    parsed.map_err(|_| format!("invalid --nonce value {raw} (expected a u32, decimal or 0x hex)"))
}

fn decode_hex(raw: &str) -> Result<Vec<u8>, String> {
    let text = raw.trim();
    if text.len() % 2 != 0 {
        return Err("hex string must have an even number of digits".to_string());
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let pair = std::str::from_utf8(&bytes[index..index + 2])
            .map_err(|_| "hex string contains non-ASCII characters".to_string())?;
        let value =
            u8::from_str_radix(pair, 16).map_err(|_| format!("invalid hex digits {pair}"))?;
        out.push(value);
        index += 2;
    }
    Ok(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn parse_raw(tokens: &[String]) -> Result<RawOptions, String> {
    let mut parsed = RawOptions::default();
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--" {
            index += 1;
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            let (name, inline) = match token.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (token.as_str(), None),
            };
            match name {
                "--help" | "-h" => parsed.help = true,
                "--json" => parsed.json = true,
                "--port" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.port = Some(value.parse::<u16>().map_err(|_| {
                        format!("invalid --port value {value} (expected 0..=65535)")
                    })?);
                }
                "--duration" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.duration = Some(parse_f64("--duration", &value, 0.0, true)?);
                }
                "--rect" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.rect = Some(parse_screen_rect("--rect", &value)?);
                }
                "--device" => {
                    parsed.device = Some(take_value(tokens, &mut index, name, inline)?);
                }
                "--desktop" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.desktop = Some(parse_screen_rect("--desktop", &value)?);
                }
                "--auth" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.auth = Some(AuthMode::parse(&value).ok_or_else(|| {
                        format!("invalid --auth value {value} (expected off|compat|strict)")
                    })?);
                }
                "--secret" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    decode_hex(&value).map_err(|err| format!("invalid --secret: {err}"))?;
                    parsed.secret = Some(value);
                }
                "--nonce" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.nonce = Some(parse_nonce(&value)?);
                }
                "--inject" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    if !matches!(value.as_str(), "win32" | "null" | "record") {
                        return Err(format!(
                            "invalid --inject value {value} (expected win32|null|record)"
                        ));
                    }
                    parsed.inject = Some(value);
                }
                "--record" => {
                    parsed.record = Some(take_value(tokens, &mut index, name, inline)?);
                }
                "--double-click-ms" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    let ms = parse_u64("--double-click-ms", &value, 1)?;
                    if ms > u64::from(u32::MAX) {
                        return Err(format!("invalid --double-click-ms value {value}"));
                    }
                    parsed.double_click_ms = Some(ms as u32);
                }
                "--watchdog-ms" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.watchdog_ms = Some(parse_u64("--watchdog-ms", &value, 1)?);
                }
                "--stuck-after" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.stuck_after = Some(parse_f64("--stuck-after", &value, 0.0, false)?);
                }
                "--sync-ttl-ms" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.sync_ttl_ms = Some(parse_u64("--sync-ttl-ms", &value, 0)?);
                }
                "--auth-window-ms" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.auth_window_ms = Some(parse_u64("--auth-window-ms", &value, 1)?);
                }
                "--auth-cooldown-ms" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.auth_cooldown_ms = Some(parse_u64("--auth-cooldown-ms", &value, 1)?);
                }
                "--auth-fail-threshold" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    let threshold = parse_u64("--auth-fail-threshold", &value, 1)?;
                    if threshold > u64::from(u32::MAX) {
                        return Err(format!("invalid --auth-fail-threshold value {value}"));
                    }
                    parsed.auth_fail_threshold = Some(threshold as u32);
                }
                "--nx" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.nx = Some(parse_u16("--nx", &value)?);
                }
                "--ny" => {
                    let value = take_value(tokens, &mut index, name, inline)?;
                    parsed.ny = Some(parse_u16("--ny", &value)?);
                }
                "--root" | "--data-dir" | "--config" | "--legacy-settings" | "--log" => {
                    let _ = take_value(tokens, &mut index, name, inline)?;
                }
                other => return Err(format!("unknown option {other}")),
            }
            index += 1;
            continue;
        }
        if parsed.command.is_none() {
            parsed.command = Some(token.clone());
        } else if parsed.topic.is_none() && parsed.command.as_deref() == Some("help") {
            parsed.topic = Some(token.clone());
        } else {
            return Err(format!("unexpected argument {token}"));
        }
        index += 1;
    }
    Ok(parsed)
}

fn cmd_serve(parsed: &RawOptions) -> crate::cli::CliRun {
    let port = parsed.port.unwrap_or(dx_protocol::touch::INPUT_PORT);
    let inject_name = parsed.inject.as_deref().unwrap_or("win32");
    let record = parsed.record.clone();
    if inject_name == "record" && record.is_none() {
        return usage_error("--inject record requires --record FILE", parsed.json);
    }
    if inject_name != "record" && record.is_some() {
        return usage_error(
            "--record FILE is only valid with --inject record",
            parsed.json,
        );
    }
    let inject = match inject_name {
        "win32" => InjectMode::Win32,
        "null" => InjectMode::Null,
        "record" => InjectMode::Record {
            path: std::path::PathBuf::from(record.clone().unwrap_or_default()),
        },
        other => {
            return usage_error(
                &format!("invalid --inject value {other} (expected win32|null|record)"),
                parsed.json,
            )
        }
    };
    let auth = parsed.auth.unwrap_or(AuthMode::Compat);
    let secret = match &parsed.secret {
        Some(hex) => {
            match decode_hex(hex) {
                Ok(bytes) => {
                    if bytes.len() != 32 {
                        return usage_error(
                        &format!("--secret must be exactly 32 bytes (64 hex characters), got {} bytes", bytes.len()),
                        parsed.json,
                    );
                    }
                    Some(bytes)
                }
                Err(err) => return usage_error(&format!("invalid --secret: {err}"), parsed.json),
            }
        }
        None => None,
    };
    let log = Arc::new(|line: &str| {
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(stderr, "{line}");
        let _ = stderr.flush();
    });
    let notices: Arc<Mutex<Vec<PhoneNotice>>> = Arc::new(Mutex::new(Vec::new()));
    let notices_hook = Arc::clone(&notices);
    let desktop_before = win32::physical_desktop();
    let config = TouchConfig {
        port,
        bind: "127.0.0.1".to_string(),
        rect: parsed.rect,
        device: parsed.device.clone(),
        auth,
        auth_secret: secret,
        inject,
        log,
        on_notice: Arc::new(move |notice: PhoneNotice| {
            if let Ok(mut guard) = notices_hook.lock() {
                guard.push(notice);
            }
        }),
        double_click_ms: parsed.double_click_ms,
        watchdog_interval: Duration::from_millis(parsed.watchdog_ms.unwrap_or(2000)),
        stuck_after: parsed.stuck_after.unwrap_or(30.0),
        sync_ttl: Duration::from_millis(parsed.sync_ttl_ms.unwrap_or(1000)),
        desktop_override: parsed.desktop,
        auth_window: Duration::from_millis(parsed.auth_window_ms.unwrap_or(10_000)),
        auth_cooldown: Duration::from_millis(parsed.auth_cooldown_ms.unwrap_or(10_000)),
        auth_fail_threshold: parsed.auth_fail_threshold.unwrap_or(5),
    };
    let mut server = match TouchServer::new(config) {
        Ok(server) => server,
        Err(err) => return runtime_error("serve", &err.to_string(), parsed.json),
    };
    let started = Instant::now();
    let bound = match server.start() {
        Ok(port) => port,
        Err(err) => return runtime_error("serve", &err.to_string(), parsed.json),
    };
    if let Some(secs) = parsed.duration {
        let deadline = started + Duration::from_secs_f64(secs);
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(50)));
        }
    } else {
        loop {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let desktop_now = parsed.desktop.unwrap_or(desktop_before);
    server.stop();
    // Sample after teardown so the summary reflects the final state (released
    // held press, closed connection, active_client = null) while keeping totals.
    let stats = server.stats();
    let logged_notices: Vec<Value> = notices
        .lock()
        .map(|guard| {
            guard
                .iter()
                .map(|notice| {
                    json!({
                        "code": notice.code,
                        "kind": notice.kind.as_str(),
                        "message": notice.message,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let value = json!({
        "ok": true,
        "command": "serve",
        "port": bound,
        "duration_ms": elapsed_ms,
        "auth": auth.as_str(),
        "inject": inject_name,
        "rect": parsed.rect.as_ref().map(rect_json),
        "desktop": rect_json(&desktop_now),
        "stats": stats.to_json(),
        "notices": logged_notices,
    });
    if parsed.json {
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        let text = format!(
            "touch listener stopped: port={bound} duration_ms={elapsed_ms} auth={} inject={inject_name}\n",
            auth.as_str()
        );
        crate::cli::CliRun {
            code: 0,
            stdout: text,
            stderr: String::new(),
        }
    }
}

fn cmd_map(parsed: &RawOptions) -> crate::cli::CliRun {
    let Some(nx) = parsed.nx else {
        return usage_error("missing required option --nx <0..=65535>", parsed.json);
    };
    let Some(ny) = parsed.ny else {
        return usage_error("missing required option --ny <0..=65535>", parsed.json);
    };
    let desktop = parsed.desktop.unwrap_or_else(win32::physical_desktop);
    let rect = match parsed.rect {
        Some(rect) => rect,
        None => match parsed.device.as_deref() {
            Some(device) => win32::device_rect(device).unwrap_or_else(win32::virtual_desktop),
            None => win32::virtual_desktop(),
        },
    };
    let (x, y) = screen_point(&rect, nx, ny);
    let (dx, dy) = abs_coords(&desktop, x, y);
    let value = json!({
        "ok": true,
        "command": "map",
        "nx": nx,
        "ny": ny,
        "x": x,
        "y": y,
        "screen_x": x,
        "screen_y": y,
        "dx": dx,
        "dy": dy,
        "desktop": rect_json(&desktop),
        "rect": rect_json(&rect),
    });
    if parsed.json {
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        let text = format!(
            "nx={nx} ny={ny} -> screen=({x:.3}, {y:.3}) abs=({dx}, {dy}) rect={},{} {}x{} desktop={},{} {}x{}\n",
            rect.left, rect.top, rect.width, rect.height, desktop.left, desktop.top, desktop.width, desktop.height
        );
        crate::cli::CliRun {
            code: 0,
            stdout: text,
            stderr: String::new(),
        }
    }
}

fn cmd_desktop(parsed: &RawOptions) -> crate::cli::CliRun {
    let physical = win32::physical_desktop();
    let virtual_desktop = win32::virtual_desktop();
    let value = json!({
        "ok": true,
        "command": "desktop",
        "physical": rect_json(&physical),
        "virtual": rect_json(&virtual_desktop),
    });
    if parsed.json {
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        let text = format!(
            "physical={},{} {}x{}\nvirtual={},{} {}x{}\n",
            physical.left,
            physical.top,
            physical.width,
            physical.height,
            virtual_desktop.left,
            virtual_desktop.top,
            virtual_desktop.width,
            virtual_desktop.height
        );
        crate::cli::CliRun {
            code: 0,
            stdout: text,
            stderr: String::new(),
        }
    }
}

fn cmd_auth_vector(parsed: &RawOptions) -> crate::cli::CliRun {
    let secret = match &parsed.secret {
        Some(hex) => match decode_hex(hex) {
            Ok(bytes) => bytes,
            Err(err) => return usage_error(&format!("invalid --secret: {err}"), parsed.json),
        },
        None => decode_hex(DEFAULT_SECRET_HEX).unwrap_or_default(),
    };
    if secret.is_empty() {
        return usage_error("--secret must not be empty", parsed.json);
    }
    let nonce = parsed.nonce.unwrap_or(DEFAULT_NONCE);
    let mut message = Vec::with_capacity(AUTH_MSG_PREFIX.len() + 4);
    message.extend_from_slice(AUTH_MSG_PREFIX);
    message.extend_from_slice(&nonce.to_le_bytes());
    let mac = hmac_sha256(&secret, &message);
    let proof_bytes = proof(&secret, nonce);
    let challenge = challenge_record(nonce);
    let responses = response_records(&proof_bytes);
    let response_hex: Vec<String> = responses.iter().map(|record| encode_hex(record)).collect();
    let value = json!({
        "ok": true,
        "command": "auth-vector",
        "secret_hex": encode_hex(&secret),
        "nonce": nonce,
        "nonce_hex": format!("{nonce:08x}"),
        "message_hex": encode_hex(&message),
        "hmac_hex": encode_hex(&mac),
        "proof_hex": encode_hex(proof_bytes.as_slice()),
        "challenge_hex": encode_hex(&challenge),
        "response_hex": response_hex,
    });
    if parsed.json {
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        let text = format!(
            "secret={} nonce=0x{nonce:08x}\nchallenge={}\nmessage={}\nhmac={}\nproof={}\nresponses={}\n",
            encode_hex(&secret),
            encode_hex(&challenge),
            encode_hex(&message),
            encode_hex(&mac),
            encode_hex(proof_bytes.as_slice()),
            response_hex.join(",")
        );
        crate::cli::CliRun {
            code: 0,
            stdout: text,
            stderr: String::new(),
        }
    }
}

/// Run the input CLI with already-split arguments.
pub fn run_input_cli(tokens: &[OsString]) -> crate::cli::CliRun {
    let strings: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let parsed = match parse_raw(&strings) {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message, strings.iter().any(|t| t == "--json")),
    };
    if parsed.help || parsed.command.as_deref() == Some("help") {
        let topic = if parsed.command.as_deref() == Some("help") {
            parsed.topic.as_deref()
        } else {
            parsed.command.as_deref()
        };
        if let Some(topic) = topic {
            if !matches!(topic, "serve" | "map" | "desktop" | "auth-vector") {
                return usage_error(&format!("unknown subcommand {topic}"), parsed.json);
            }
        }
        return help_run(topic, parsed.json);
    }
    match parsed.command.as_deref() {
        None => help_run(None, parsed.json),
        Some("serve") => {
            if parsed.nx.is_some() || parsed.ny.is_some() {
                return usage_error("--nx/--ny are only valid for input map", parsed.json);
            }
            cmd_serve(&parsed)
        }
        Some("map") => cmd_map(&parsed),
        Some("desktop") => {
            if parsed.port.is_some() || parsed.duration.is_some() {
                return usage_error("input desktop takes no serve options", parsed.json);
            }
            cmd_desktop(&parsed)
        }
        Some("auth-vector") => cmd_auth_vector(&parsed),
        Some(other) => usage_error(&format!("unknown subcommand {other}"), parsed.json),
    }
}

/// Finds the `input` subcommand in program arguments and returns the tokens
/// after `input` (or after `help input`).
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
    if first_text == "input" {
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
            .map(|arg| arg.to_string_lossy() == "input")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn run(tokens: &[&str]) -> crate::cli::CliRun {
        let os: Vec<OsString> = tokens.iter().map(OsString::from).collect();
        run_input_cli(&os)
    }

    fn parse_json(run: &crate::cli::CliRun) -> Value {
        dx_core::serde_json::from_str(run.stdout.trim()).expect("valid JSON")
    }

    #[test]
    fn auth_vector_defaults_match_the_frozen_vector() {
        let result = run(&["auth-vector", "--json"]);
        assert_eq!(result.code, 0);
        let value = parse_json(&result);
        assert_eq!(
            value["message_hex"],
            "44726f6964457874656e6420746f756368206175746820763144332211"
        );
        assert_eq!(
            value["hmac_hex"],
            "f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f"
        );
        assert_eq!(value["proof_hex"], "f1025801822045d2e282f36783648e02");
        assert_eq!(value["challenge_hex"], "0701a0010044332211");
        assert_eq!(
            value["response_hex"],
            json!([
                "0701a10100f1025801",
                "0702a10100822045d2",
                "0703a10100e282f367",
                "0704a1010083648e02"
            ])
        );
    }

    #[test]
    fn map_uses_rect_and_desktop_mapping() {
        let result = run(&[
            "map",
            "--nx",
            "65535",
            "--ny",
            "0",
            "--rect",
            "100,50,1920,1080",
            "--desktop",
            "0,0,2560,1600",
            "--json",
        ]);
        assert_eq!(result.code, 0);
        let value = parse_json(&result);
        assert_eq!(value["x"], 2019.0);
        assert_eq!(value["y"], 50.0);
        assert_eq!(value["dx"], 51706);
        assert_eq!(value["dy"], 2049);
        assert_eq!(
            value["desktop"],
            json!({"left":0,"top":0,"width":2560,"height":1600})
        );
        assert_eq!(
            value["rect"],
            json!({"left":100,"top":50,"width":1920,"height":1080})
        );
    }

    #[test]
    fn serve_record_requires_record_file() {
        let result = run(&["serve", "--port", "0", "--inject", "record", "--json"]);
        assert_eq!(result.code, 2);
        assert!(result.stderr.is_empty());
        let value = parse_json(&result);
        assert_eq!(value["ok"], false);
        assert!(value["error"].as_str().unwrap().contains("--record"));
    }

    #[test]
    fn record_without_inject_record_is_a_usage_error() {
        let result = run(&["serve", "--port", "0", "--record", "x.jsonl"]);
        assert_eq!(result.code, 2);
        assert!(result.stderr.contains("--inject record"));
    }

    #[test]
    fn unknown_option_and_missing_nx_are_usage_errors() {
        let unknown = run(&["map", "--bogus", "--json"]);
        assert_eq!(unknown.code, 2);
        let value = parse_json(&unknown);
        assert!(value["error"].as_str().unwrap().contains("--bogus"));
        let missing = run(&["map", "--ny", "5"]);
        assert_eq!(missing.code, 2);
        assert!(missing.stderr.contains("--nx"));
    }

    #[test]
    fn help_and_dispatch_work() {
        let help = run(&["--help"]);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app input serve"));
        assert!(dispatch_tokens(&["input".to_string(), "desktop".to_string()]).is_some());
        assert!(dispatch_tokens(&["help".to_string(), "input".to_string()]).is_some());
        assert!(dispatch_tokens(&["--help".to_string()]).is_none());
    }

    #[test]
    fn desktop_reports_both_rectangles() {
        let result = run(&["desktop", "--json"]);
        assert_eq!(result.code, 0);
        let value = parse_json(&result);
        assert_eq!(value["ok"], true);
        assert!(value["physical"]["width"].as_i64().unwrap_or(0) >= 0);
        assert!(value["virtual"]["width"].as_i64().unwrap_or(0) >= 0);
    }

    #[test]
    fn inject_and_auth_values_are_validated() {
        let auth = run(&["serve", "--port", "0", "--auth", "bogus"]);
        assert_eq!(auth.code, 2);
        assert!(auth.stderr.contains("--auth"));
        let inject = run(&["serve", "--port", "0", "--inject", "bogus"]);
        assert_eq!(inject.code, 2);
        assert!(inject.stderr.contains("--inject"));
        let secret = run(&["auth-vector", "--secret", "abc"]);
        assert_eq!(secret.code, 2);
    }
}
