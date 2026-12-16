//! `dx-app proto` - protocol inspection helpers for stage 3.
//!
//! Every subcommand is a thin wrapper around `dx-protocol` so the Python
//! oracle and the stage-3 verifier can exercise the wire format from the
//! command line. Successful subcommands always print one JSON object on
//! stdout. Runtime failures print `{"ok":false,"error":"..."}` on stdout and
//! exit 1; usage errors exit 2 (a human message on stderr, or a JSON error on
//! stdout when `--json` is given). `help` / `--help` prints the human usage
//! text and exits 0.

use std::ffi::OsString;

use dx_core::serde_json::{json, Value};
use dx_protocol::frame::{
    decode_stream, encode_frame, encode_frame_header, validate_frame_length, FrameHeader,
};
use dx_protocol::touch::{decode_scroll, decode_touch_record, encode_touch_record};
use dx_protocol::uplink::{parse_hello_line, parse_stats_line, HelloParse};
use dx_protocol::video::{codec_from_note, HeaderMagic, VideoHeader};

use super::CliRun;

/// Stage-1 options that consume the following token as their value.
const STAGE1_VALUE_OPTIONS: [&str; 4] = ["--data-dir", "--config", "--legacy-settings", "--log"];

/// Finds the `proto` subcommand in full program arguments and returns the
/// tokens after `proto` (or after `help proto`).
///
/// Returns `None` when the arguments belong to another CLI. Stage-1 options
/// that take a separate value are skipped so a path named `proto` is not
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
    if first_text == "proto" {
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
            .map(|arg| arg.to_string_lossy() == "proto")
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

/// Runs the `proto` CLI for `tokens` (the arguments after `proto`).
pub fn run_proto_cli_real(tokens: &[OsString]) -> CliRun {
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
            if token.split('=').next() == Some("--json") {
                return usage_error("option --json does not take a value", json_requested);
            }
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
    let rest: Vec<String> = strings
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != command_index)
        .map(|(_, token)| token.clone())
        .collect();
    match execute(&command, &rest) {
        Ok(value) => CliRun {
            code: 0,
            stdout: format!("{}\n", pretty(&value)),
            stderr: String::new(),
        },
        Err(Failure::Usage(message)) => usage_error(&message, json_requested),
        Err(Failure::Runtime(message)) => CliRun {
            code: 1,
            stdout: format!("{}\n", pretty(&json!({ "ok": false, "error": message }))),
            stderr: String::new(),
        },
    }
}

/// Why a `proto` subcommand failed.
enum Failure {
    /// Bad command line: exit 2.
    Usage(String),
    /// Protocol/data failure: exit 1 with a JSON error on stdout.
    Runtime(String),
}

fn execute(command: &str, tokens: &[String]) -> Result<Value, Failure> {
    match command {
        "header" => cmd_header(tokens),
        "parse-header" => cmd_parse_header(tokens),
        "frame-header" => cmd_frame_header(tokens),
        "parse-frame-header" => cmd_parse_frame_header(tokens),
        "encode-frame" => cmd_encode_frame(tokens),
        "decode-stream" => cmd_decode_stream(tokens),
        "stats" => cmd_stats(tokens),
        "hello" => cmd_hello(tokens),
        "touch" => cmd_touch(tokens),
        "parse-touch" => cmd_parse_touch(tokens),
        "decode-scroll" => cmd_decode_scroll(tokens),
        other => Err(Failure::Usage(format!("unknown subcommand '{other}'"))),
    }
}

fn cmd_header(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(
        tokens,
        &["--width", "--height", "--fps", "--note", "--stamp"],
        &["--dxs2"],
    )?;
    let width = parse_u32_option(&options, "--width")?;
    let height = parse_u32_option(&options, "--height")?;
    let fps = parse_u32_option(&options, "--fps")?;
    let stamp = parse_u64_option(&options, "--stamp", 0)?;
    let note = options.get("--note")?.unwrap_or_default();
    let dxs2 = options.has_flag("--dxs2");
    let (magic, bytes) = if dxs2 {
        (
            "DXS2",
            VideoHeader::dxs2(width, height, fps, stamp).encode(),
        )
    } else {
        (
            "DXS3",
            VideoHeader::new(width, height, fps, stamp, &note).encode(),
        )
    };
    Ok(json!({
        "ok": true,
        "magic": magic,
        "hex": encode_hex(&bytes),
        "len": bytes.len(),
    }))
}

fn cmd_parse_header(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--hex"], &[])?;
    let hex = options.require("--hex")?;
    let bytes = decode_hex(&hex).map_err(Failure::Runtime)?;
    let (header, consumed) = VideoHeader::decode_prefix(&bytes).map_err(protocol_failure)?;
    let magic = match header.magic {
        HeaderMagic::Dxs3 => "DXS3",
        HeaderMagic::Dxs2 => "DXS2",
    };
    let codec = codec_from_note(&header.note);
    Ok(json!({
        "ok": true,
        "magic": magic,
        "width": header.width,
        "height": header.height,
        "fps": header.fps,
        "host_now_us": header.host_now_us,
        "note": header.note,
        "codec": codec.as_str(),
        "consumed": consumed,
    }))
}

fn cmd_frame_header(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--len", "--stamp"], &[])?;
    let len_text = options.require("--len")?;
    let len: i64 = len_text
        .trim()
        .parse()
        .map_err(|_| Failure::Usage(format!("invalid value for --len: '{len_text}'")))?;
    let stamp = parse_u64_option(&options, "--stamp", 0)?;
    let len_u32 = validate_frame_length(len).map_err(protocol_failure)?;
    let bytes = encode_frame_header(len_u32, stamp);
    Ok(json!({
        "ok": true,
        "hex": encode_hex(&bytes),
        "len": len_u32,
        "stamp_us": stamp,
    }))
}

fn cmd_parse_frame_header(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--hex"], &[])?;
    let hex = options.require("--hex")?;
    let bytes = decode_hex(&hex).map_err(Failure::Runtime)?;
    let header = FrameHeader::decode(&bytes).map_err(protocol_failure)?;
    Ok(json!({
        "ok": true,
        "len": header.len,
        "stamp_us": header.stamp_us,
    }))
}

fn cmd_encode_frame(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--payload-hex", "--stamp"], &[])?;
    let payload_hex = options.require("--payload-hex")?;
    let stamp = parse_u64_option(&options, "--stamp", 0)?;
    let payload = decode_hex(&payload_hex).map_err(Failure::Runtime)?;
    let bytes = encode_frame(&payload, stamp).map_err(protocol_failure)?;
    Ok(json!({
        "ok": true,
        "hex": encode_hex(&bytes),
    }))
}

fn cmd_decode_stream(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--hex"], &[])?;
    let hex = options.require("--hex")?;
    let bytes = decode_hex(&hex).map_err(Failure::Runtime)?;
    let frames = decode_stream(&bytes).map_err(protocol_failure)?;
    let items: Vec<Value> = frames
        .iter()
        .map(|frame| {
            json!({
                "len": frame.payload.len(),
                "stamp_us": frame.stamp_us,
                "payload_hex": encode_hex(&frame.payload),
            })
        })
        .collect();
    let count = items.len();
    Ok(json!({
        "ok": true,
        "frames": items,
        "count": count,
    }))
}

fn cmd_stats(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--line"], &[])?;
    let line = options.require("--line")?;
    let stats = match parse_stats_line(&line) {
        Some(stats) => json!({
            "recv_fps": stats.recv_fps,
            "shown_fps": stats.shown_fps,
            "kbps": stats.kbps,
            "latency_ms": stats.latency_ms,
        }),
        None => Value::Null,
    };
    Ok(json!({ "ok": true, "stats": stats }))
}

fn cmd_hello(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--line"], &[])?;
    let line = options.require("--line")?;
    let value = match parse_hello_line(&line) {
        HelloParse::Hz(hz) => json!({ "ok": true, "hz": hz }),
        HelloParse::Invalid => json!({ "ok": true, "hz": null }),
        HelloParse::Overflow => json!({ "ok": true, "hz": null, "overflow": true }),
    };
    Ok(value)
}

fn cmd_touch(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--action", "--x", "--y", "--z"], &[])?;
    let action_text = options.require("--action")?;
    let x_text = options.require("--x")?;
    let y_text = options.require("--y")?;
    let z_text = options.require("--z")?;
    let action = parse_i64_value("--action", &action_text)?;
    let x = parse_i64_value("--x", &x_text)?;
    let y = parse_i64_value("--y", &y_text)?;
    let z = parse_i64_value("--z", &z_text)?;
    if !(0..=255).contains(&action) {
        return Err(Failure::Runtime(format!(
            "invalid touch action {action}: expected 0..=255"
        )));
    }
    if !(0..=u16::MAX as i64).contains(&x) || !(0..=u16::MAX as i64).contains(&y) {
        return Err(Failure::Runtime(format!(
            "invalid touch coordinate ({x}, {y}): expected 0..=65535"
        )));
    }
    if !(0..=u32::MAX as i64).contains(&z) {
        return Err(Failure::Runtime(format!(
            "invalid touch z {z}: expected 0..={}",
            u32::MAX
        )));
    }
    let bytes = encode_touch_record(action as u8, x as u16, y as u16, z as u32);
    Ok(json!({ "ok": true, "hex": encode_hex(&bytes) }))
}

fn cmd_parse_touch(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--hex"], &[])?;
    let hex = options.require("--hex")?;
    let bytes = decode_hex(&hex).map_err(Failure::Runtime)?;
    let record = decode_touch_record(&bytes).map_err(protocol_failure)?;
    Ok(json!({
        "ok": true,
        "action": record.action,
        "x": record.x,
        "y": record.y,
        "z": record.z,
    }))
}

fn cmd_decode_scroll(tokens: &[String]) -> Result<Value, Failure> {
    let options = parse_options(tokens, &["--z"], &[])?;
    let z_text = options.require("--z")?;
    let z = parse_i64_value("--z", &z_text)?;
    if !(0..=u32::MAX as i64).contains(&z) {
        return Err(Failure::Runtime(format!(
            "invalid scroll value {z}: expected 0..={}",
            u32::MAX
        )));
    }
    let (dx, dy) = decode_scroll(z as u32);
    Ok(json!({ "ok": true, "dx": dx, "dy": dy }))
}

struct Parsed {
    values: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Parsed {
    fn get(&self, name: &str) -> Result<Option<String>, Failure> {
        let mut found: Option<&str> = None;
        for (key, value) in &self.values {
            if key == name {
                if found.is_some() {
                    return Err(Failure::Usage(format!(
                        "option {name} given more than once"
                    )));
                }
                found = Some(value);
            }
        }
        Ok(found.map(str::to_string))
    }

    fn require(&self, name: &str) -> Result<String, Failure> {
        self.get(name)?
            .ok_or_else(|| Failure::Usage(format!("missing option {name}")))
    }

    fn has_flag(&self, name: &str) -> bool {
        self.flags.iter().any(|flag| flag == name)
    }
}

fn parse_options(
    tokens: &[String],
    value_names: &[&str],
    flag_names: &[&str],
) -> Result<Parsed, Failure> {
    let mut values: Vec<(String, String)> = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < tokens.len() {
        let raw = tokens[index].as_str();
        if raw == "--json" || raw == "--help" || raw == "-h" {
            index += 1;
            continue;
        }
        if !raw.starts_with("--") {
            return Err(Failure::Usage(format!("unexpected argument '{raw}'")));
        }
        let (name, inline) = match raw.split_once('=') {
            Some((head, value)) => (head, Some(value)),
            None => (raw, None),
        };
        if flag_names.contains(&name) {
            if inline.is_some() {
                return Err(Failure::Usage(format!(
                    "option {name} does not take a value"
                )));
            }
            flags.push(name.to_string());
            index += 1;
            continue;
        }
        if !value_names.contains(&name) {
            return Err(Failure::Usage(format!("unknown option '{name}'")));
        }
        let value = match inline {
            Some(value) => value.to_string(),
            None => {
                index += 1;
                match tokens.get(index) {
                    Some(value) => value.clone(),
                    None => {
                        return Err(Failure::Usage(format!("option {name} requires a value")));
                    }
                }
            }
        };
        values.push((name.to_string(), value));
        index += 1;
    }
    Ok(Parsed { values, flags })
}

fn parse_i64_value(option: &str, value: &str) -> Result<i64, Failure> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| Failure::Usage(format!("invalid value for {option}: '{value}'")))
}

fn parse_u32_option(options: &Parsed, name: &str) -> Result<u32, Failure> {
    let text = options.require(name)?;
    text.trim()
        .parse::<u32>()
        .map_err(|_| Failure::Usage(format!("invalid value for {name}: '{text}'")))
}

fn parse_u64_option(options: &Parsed, name: &str, default: u64) -> Result<u64, Failure> {
    match options.get(name)? {
        Some(text) => text
            .trim()
            .parse::<u64>()
            .map_err(|_| Failure::Usage(format!("invalid value for {name}: '{text}'"))),
        None => Ok(default),
    }
}

fn protocol_failure(error: dx_protocol::ProtocolError) -> Failure {
    Failure::Runtime(error.to_string())
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let compact: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if compact.len() % 2 != 0 {
        return Err(format!(
            "invalid hex string: odd number of digits ({})",
            compact.len()
        ));
    }
    let mut out = Vec::with_capacity(compact.len() / 2);
    for pair in compact.chunks(2) {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn hex_digit(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        other => Err(format!(
            "invalid hex string: unexpected character '{}'",
            char::from(other)
        )),
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

fn pretty(value: &Value) -> String {
    match dx_core::serde_json::to_string_pretty(value) {
        Ok(text) => text,
        Err(_) => value.to_string(),
    }
}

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
            stderr: format!("dx-app proto: {message}\n\nRun 'dx-app proto --help' for usage.\n"),
        }
    }
}

fn usage_text() -> &'static str {
    concat!(
        "dx-app proto - protocol inspection (stage 3)\n\n",
        "USAGE:\n",
        "    dx-app proto header --width W --height H --fps F [--note TEXT] [--stamp US] [--dxs2]\n",
        "    dx-app proto parse-header --hex HEX\n",
        "    dx-app proto frame-header --len N --stamp US\n",
        "    dx-app proto parse-frame-header --hex HEX\n",
        "    dx-app proto encode-frame --payload-hex HEX --stamp US\n",
        "    dx-app proto decode-stream --hex HEX\n",
        "    dx-app proto stats --line TEXT\n",
        "    dx-app proto hello --line TEXT\n",
        "    dx-app proto touch --action A --x X --y Y --z Z\n",
        "    dx-app proto parse-touch --hex HEX\n",
        "    dx-app proto decode-scroll --z N\n",
        "    dx-app proto help | --help\n\n",
        "Successful commands print one JSON object on stdout.\n",
        "Exit codes: 0 success, 1 runtime error, 2 usage error.\n",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> CliRun {
        let tokens: Vec<OsString> = args.iter().map(OsString::from).collect();
        run_proto_cli_real(&tokens)
    }

    #[test]
    fn hex_round_trip() {
        let bytes = decode_hex("00aBff").expect("valid hex");
        assert_eq!(bytes, vec![0x00, 0xab, 0xff]);
        assert_eq!(encode_hex(&bytes), "00abff");
        assert!(decode_hex("abc").is_err());
        assert!(decode_hex("zz").is_err());
    }

    #[test]
    fn dispatch_finds_proto_after_stage1_options() {
        let args = ["--log", "run.log", "proto", "header"];
        let strings: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let tokens = dispatch_tokens(&strings).expect("proto dispatch");
        assert_eq!(
            tokens,
            vec![
                OsString::from("--log"),
                OsString::from("run.log"),
                OsString::from("header")
            ]
        );
        let help: Vec<String> = ["help", "proto"]
            .iter()
            .map(|arg| arg.to_string())
            .collect();
        assert!(dispatch_tokens(&help).is_some());
        let device: Vec<String> = ["device", "probe"]
            .iter()
            .map(|arg| arg.to_string())
            .collect();
        assert!(dispatch_tokens(&device).is_none());
    }

    #[test]
    fn header_round_trip_through_cli() {
        let created = run(&[
            "header", "--width", "1920", "--height", "1080", "--fps", "60", "--stamp", "1000000",
        ]);
        assert_eq!(created.code, 0);
        let value: Value = dx_core::serde_json::from_str(&created.stdout).expect("json");
        assert_eq!(value["magic"], "DXS3");
        let hex = value["hex"].as_str().expect("hex").to_string();
        let parsed = run(&["parse-header", "--hex", &hex]);
        assert_eq!(parsed.code, 0);
        let parsed: Value = dx_core::serde_json::from_str(&parsed.stdout).expect("json");
        assert_eq!(parsed["width"], 1920);
        assert_eq!(parsed["height"], 1080);
        assert_eq!(parsed["fps"], 60);
        assert_eq!(parsed["host_now_us"], 1_000_000);
        assert_eq!(parsed["codec"], "h264");
    }

    #[test]
    fn usage_errors_exit_two() {
        assert_eq!(run(&[]).code, 2);
        assert_eq!(run(&["bogus"]).code, 2);
        assert_eq!(run(&["header", "--width", "1920"]).code, 2);
        let json = run(&["--json", "bogus"]);
        assert_eq!(json.code, 2);
        let value: Value = dx_core::serde_json::from_str(&json.stdout).expect("json");
        assert_eq!(value["ok"], false);
    }

    #[test]
    fn runtime_errors_exit_one() {
        let bad = run(&["parse-header", "--hex", "00"]);
        assert_eq!(bad.code, 1);
        let value: Value = dx_core::serde_json::from_str(&bad.stdout).expect("json");
        assert_eq!(value["ok"], false);
        let negative = run(&["frame-header", "--len", "-3", "--stamp", "0"]);
        assert_eq!(negative.code, 1);
        assert!(negative.stdout.contains("bad frame length -3"));
    }

    #[test]
    fn help_exits_zero() {
        let help = run(&["help"]);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("USAGE:"));
        assert_eq!(run(&["--help"]).code, 0);
    }
}
