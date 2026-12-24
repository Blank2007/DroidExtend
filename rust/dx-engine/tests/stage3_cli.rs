//! Integration tests for the stage 3 `proto` and `session` CLI surfaces.
//!
//! Every test spawns the real `dx-app` binary, so the assertions cover the
//! argument parser, exit codes, stdout/stderr separation and the JSON shapes
//! that the external verifier and Python oracle rely on.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use dx_core::serde_json::{self, Value};

/// Path to the binary under test.
const BIN: &str = env!("CARGO_BIN_EXE_dx-engine");

/// Counter that keeps temporary directory names unique in one test process.
static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Small throw-away directory that falls back to `target/test-tmp` when the
/// system temp directory is not writable in the sandbox.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let unique = format!(
            "dx-app-stage3-{}-{}-{}",
            std::process::id(),
            name,
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let mut path = std::env::temp_dir().join(&unique);
        if fs::create_dir_all(&path).is_err() {
            path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("target")
                .join("test-tmp")
                .join(&unique);
            fs::create_dir_all(&path).expect("create fallback temp directory");
        }
        Self { path }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Runs `dx-app` with `args` and returns its captured output.
fn run_app(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {BIN}: {err}"))
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Parses stdout as one JSON document, panicking with context on failure.
fn parse_stdout(output: &Output) -> Value {
    let text = stdout_text(output);
    serde_json::from_str(&text)
        .unwrap_or_else(|err| panic!("stdout is not valid JSON: {err}; stdout was {text:?}"))
}

fn exit_code(output: &Output) -> Option<i32> {
    output.status.code()
}

/// Two Annex-B access units: one IDR keyframe and one non-keyframe, split by
/// AUD delimiters. This is enough for the replay capture to produce frames.
fn replay_bytes() -> Vec<u8> {
    let mut bytes = Vec::new();
    // AUD + SPS + PPS + IDR slice
    bytes.extend_from_slice(&[0, 0, 0, 1, 0x09, 0xf0]);
    bytes.extend_from_slice(&[0x67, 0x42, 0x00, 0x1e]);
    bytes.extend_from_slice(&[0x68, 0xce, 0x3c, 0x80]);
    bytes.extend_from_slice(&[0x65, 0x88, 0x84, 0x21, 0xa0]);
    // AUD + non-IDR slice
    bytes.extend_from_slice(&[0, 0, 0, 1, 0x09, 0xf0]);
    bytes.extend_from_slice(&[0x41, 0x9a, 0x12, 0x34]);
    bytes
}

#[test]
fn version_reports_stage_three() {
    let output = run_app(&["--version"]);
    assert_eq!(exit_code(&output), Some(0));
    let stdout = stdout_text(&output);
    let expected = format!(
        "DroidExtend {} (protocol {}.{}, commit {}, stage {}: {})",
        dx_core::VERSION,
        dx_engine_protocol::PROTOCOL_MAJOR,
        dx_engine_protocol::PROTOCOL_MINOR,
        dx_core::BUILD_COMMIT,
        dx_core::STAGE,
        dx_core::STAGE_NAME
    );
    assert_eq!(stdout.trim(), expected);
    assert!(stdout.contains(&format!(
        "stage {}: {}",
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )));
    assert!(stderr_text(&output).is_empty());

    let json_output = run_app(&["--version", "--json"]);
    assert_eq!(exit_code(&json_output), Some(0));
    let value = parse_stdout(&json_output);
    assert_eq!(value["stage"], dx_core::STAGE);
    assert_eq!(value["stage_name"], dx_core::STAGE_NAME);
    assert_eq!(value["version"], dx_core::VERSION);
    assert_eq!(
        value["protocol"],
        format!(
            "{}.{}",
            dx_engine_protocol::PROTOCOL_MAJOR,
            dx_engine_protocol::PROTOCOL_MINOR
        )
    );
    assert_eq!(value["commit"], dx_core::BUILD_COMMIT);
}

#[test]
fn proto_header_and_parse_header_roundtrip() {
    let output = run_app(&[
        "proto", "header", "--width", "1920", "--height", "1080", "--fps", "60", "--stamp",
        "1000000",
    ]);
    assert_eq!(exit_code(&output), Some(0));
    assert!(stderr_text(&output).is_empty());
    let value = parse_stdout(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["magic"], "DXS3");
    assert_eq!(value["len"], 25);
    let hex = value["hex"].as_str().expect("hex string").to_string();
    assert_eq!(hex.len(), 50);
    assert!(hex.starts_with("44585333"));

    let parsed = run_app(&["proto", "parse-header", "--hex", &hex]);
    assert_eq!(exit_code(&parsed), Some(0));
    let parsed_value = parse_stdout(&parsed);
    assert_eq!(parsed_value["ok"], true);
    assert_eq!(parsed_value["magic"], "DXS3");
    assert_eq!(parsed_value["width"], 1920);
    assert_eq!(parsed_value["height"], 1080);
    assert_eq!(parsed_value["fps"], 60);
    assert_eq!(parsed_value["host_now_us"], 1000000);
    assert_eq!(parsed_value["note"], "");
    assert_eq!(parsed_value["codec"], "h264");
    assert_eq!(parsed_value["consumed"], 25);

    let note = "NVENC VBR Q20 · 40Mbps";
    let with_note = run_app(&[
        "proto", "header", "--width", "1920", "--height", "1080", "--fps", "60", "--stamp",
        "1000000", "--note", note,
    ]);
    assert_eq!(exit_code(&with_note), Some(0));
    let with_note_value = parse_stdout(&with_note);
    assert_eq!(with_note_value["len"], 48);
    let note_hex = with_note_value["hex"].as_str().expect("hex").to_string();
    let parsed_note = run_app(&["proto", "parse-header", "--hex", &note_hex]);
    let parsed_note_value = parse_stdout(&parsed_note);
    assert_eq!(parsed_note_value["note"], note);
    assert_eq!(parsed_note_value["codec"], "h264");
    assert_eq!(parsed_note_value["consumed"], 48);

    let hevc = run_app(&[
        "proto",
        "header",
        "--width",
        "1280",
        "--height",
        "720",
        "--fps",
        "30",
        "--note",
        "HEVC x265",
    ]);
    let hevc_value = parse_stdout(&hevc);
    let hevc_parsed = run_app(&[
        "proto",
        "parse-header",
        "--hex",
        hevc_value["hex"].as_str().expect("hex"),
    ]);
    let hevc_parsed_value = parse_stdout(&hevc_parsed);
    assert_eq!(hevc_parsed_value["codec"], "hevc");

    let dxs2 = run_app(&[
        "proto", "header", "--width", "1920", "--height", "1080", "--fps", "60", "--stamp",
        "1000000", "--dxs2",
    ]);
    assert_eq!(exit_code(&dxs2), Some(0));
    let dxs2_value = parse_stdout(&dxs2);
    assert_eq!(dxs2_value["magic"], "DXS2");
    assert_eq!(dxs2_value["len"], 24);
    let dxs2_hex = dxs2_value["hex"].as_str().expect("hex").to_string();
    assert_eq!(dxs2_hex.len(), 48);
    let dxs2_parsed = run_app(&["proto", "parse-header", "--hex", &dxs2_hex]);
    let dxs2_parsed_value = parse_stdout(&dxs2_parsed);
    assert_eq!(dxs2_parsed_value["magic"], "DXS2");
    assert_eq!(dxs2_parsed_value["width"], 1920);
    assert_eq!(dxs2_parsed_value["note"], "");
    assert_eq!(dxs2_parsed_value["consumed"], 24);

    let bad = run_app(&["proto", "parse-header", "--hex", "00"]);
    assert_eq!(exit_code(&bad), Some(1));
    let bad_value = parse_stdout(&bad);
    assert_eq!(bad_value["ok"], false);
    assert!(bad_value["error"]
        .as_str()
        .map(|text| !text.is_empty())
        .unwrap_or(false));
    assert!(stderr_text(&bad).is_empty());
}

#[test]
fn proto_frame_header_and_stream_roundtrip() {
    let header = run_app(&[
        "proto",
        "frame-header",
        "--len",
        "5",
        "--stamp",
        "123456789",
    ]);
    assert_eq!(exit_code(&header), Some(0));
    let header_value = parse_stdout(&header);
    assert_eq!(header_value["ok"], true);
    assert_eq!(header_value["len"], 5);
    assert_eq!(header_value["stamp_us"], 123456789);
    let header_hex = header_value["hex"].as_str().expect("hex").to_string();
    assert_eq!(header_hex.len(), 24);

    let parsed = run_app(&["proto", "parse-frame-header", "--hex", &header_hex]);
    assert_eq!(exit_code(&parsed), Some(0));
    let parsed_value = parse_stdout(&parsed);
    assert_eq!(parsed_value["ok"], true);
    assert_eq!(parsed_value["len"], 5);
    assert_eq!(parsed_value["stamp_us"], 123456789);

    for bad_len in ["0", "-1", "9000000"] {
        let bad = run_app(&["proto", "frame-header", "--len", bad_len, "--stamp", "1"]);
        assert_eq!(exit_code(&bad), Some(1), "len {bad_len}");
        let value = parse_stdout(&bad);
        assert_eq!(value["ok"], false);
        let error = value["error"].as_str().expect("error string");
        assert!(
            error.starts_with("bad frame length"),
            "len {bad_len}: {error}"
        );
    }

    let non_numeric = run_app(&["proto", "frame-header", "--len", "abc", "--stamp", "1"]);
    assert_eq!(exit_code(&non_numeric), Some(2));
    assert!(stderr_text(&non_numeric).contains("invalid value for --len"));

    let bad_header = run_app(&["proto", "parse-frame-header", "--hex", "00"]);
    assert_eq!(exit_code(&bad_header), Some(1));
    let bad_header_value = parse_stdout(&bad_header);
    assert_eq!(bad_header_value["ok"], false);

    let encoded = run_app(&[
        "proto",
        "encode-frame",
        "--payload-hex",
        "deadbeef",
        "--stamp",
        "42",
    ]);
    assert_eq!(exit_code(&encoded), Some(0));
    let encoded_value = parse_stdout(&encoded);
    assert_eq!(encoded_value["ok"], true);
    let frame_hex = encoded_value["hex"].as_str().expect("hex").to_string();
    assert_eq!(frame_hex.len(), 32);

    let stream_header = run_app(&[
        "proto", "header", "--width", "1920", "--height", "1080", "--fps", "60", "--stamp", "0",
    ]);
    let stream_header_value = parse_stdout(&stream_header);
    let stream_hex = format!(
        "{}{}",
        stream_header_value["hex"].as_str().expect("hex"),
        frame_hex
    );
    let decoded = run_app(&["proto", "decode-stream", "--hex", &stream_hex]);
    assert_eq!(exit_code(&decoded), Some(0));
    let decoded_value = parse_stdout(&decoded);
    assert_eq!(decoded_value["ok"], true);
    assert_eq!(decoded_value["count"], 1);
    let frames = decoded_value["frames"].as_array().expect("frames array");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["len"], 4);
    assert_eq!(frames[0]["stamp_us"], 42);
    assert_eq!(frames[0]["payload_hex"], "deadbeef");

    let empty_payload = run_app(&["proto", "encode-frame", "--payload-hex", "", "--stamp", "0"]);
    assert_eq!(exit_code(&empty_payload), Some(1));
    let empty_value = parse_stdout(&empty_payload);
    assert_eq!(empty_value["ok"], false);

    let bad_stream = run_app(&["proto", "decode-stream", "--hex", "00"]);
    assert_eq!(exit_code(&bad_stream), Some(1));
    let bad_stream_value = parse_stdout(&bad_stream);
    assert_eq!(bad_stream_value["ok"], false);
}

#[test]
fn proto_stats_and_hello_lines() {
    let stats = run_app(&["proto", "stats", "--line", "DXU1 119.6 120.0 24000 14"]);
    assert_eq!(exit_code(&stats), Some(0));
    assert!(stderr_text(&stats).is_empty());
    let stats_value = parse_stdout(&stats);
    assert_eq!(stats_value["ok"], true);
    assert_eq!(stats_value["stats"]["recv_fps"], 119);
    assert_eq!(stats_value["stats"]["shown_fps"], 120);
    assert_eq!(stats_value["stats"]["kbps"], 24000);
    assert_eq!(stats_value["stats"]["latency_ms"], 14);

    let invalid = run_app(&["proto", "stats", "--line", "garbage"]);
    assert_eq!(exit_code(&invalid), Some(0));
    let invalid_value = parse_stdout(&invalid);
    assert_eq!(invalid_value["ok"], true);
    assert!(invalid_value["stats"].is_null());

    let negative = run_app(&["proto", "stats", "--line", "DXU1 -1 2 3 4"]);
    assert_eq!(exit_code(&negative), Some(0));
    let negative_value = parse_stdout(&negative);
    assert_eq!(negative_value["ok"], true);
    assert!(negative_value["stats"].is_null());

    let hello = run_app(&["proto", "hello", "--line", "DXH1 120"]);
    assert_eq!(exit_code(&hello), Some(0));
    let hello_value = parse_stdout(&hello);
    assert_eq!(hello_value["ok"], true);
    assert_eq!(hello_value["hz"], 120);
    assert!(hello_value.get("overflow").is_none());

    let hello_decimal = run_app(&["proto", "hello", "--line", "DXH1 90.9"]);
    let hello_decimal_value = parse_stdout(&hello_decimal);
    assert_eq!(hello_decimal_value["hz"], 90);

    let hello_bad = run_app(&["proto", "hello", "--line", "DXH1 abc"]);
    assert_eq!(exit_code(&hello_bad), Some(0));
    let hello_bad_value = parse_stdout(&hello_bad);
    assert_eq!(hello_bad_value["ok"], true);
    assert!(hello_bad_value["hz"].is_null());
    assert!(hello_bad_value.get("overflow").is_none());

    let hello_out_of_range = run_app(&["proto", "hello", "--line", "DXH1 1001"]);
    let hello_out_of_range_value = parse_stdout(&hello_out_of_range);
    assert!(hello_out_of_range_value["hz"].is_null());
    assert!(hello_out_of_range_value.get("overflow").is_none());

    let hello_overflow = run_app(&["proto", "hello", "--line", "DXH1 inf"]);
    assert_eq!(exit_code(&hello_overflow), Some(0));
    let hello_overflow_value = parse_stdout(&hello_overflow);
    assert_eq!(hello_overflow_value["ok"], true);
    assert!(hello_overflow_value["hz"].is_null());
    assert_eq!(hello_overflow_value["overflow"], true);
}

#[test]
fn proto_touch_and_scroll() {
    let touch = run_app(&[
        "proto", "touch", "--action", "1", "--x", "100", "--y", "200", "--z", "0",
    ]);
    assert_eq!(exit_code(&touch), Some(0));
    let touch_value = parse_stdout(&touch);
    assert_eq!(touch_value["ok"], true);
    let touch_hex = touch_value["hex"].as_str().expect("hex").to_string();
    assert_eq!(touch_hex, "016400c80000000000");
    assert_eq!(touch_hex.len(), 18);

    let parsed = run_app(&["proto", "parse-touch", "--hex", &touch_hex]);
    assert_eq!(exit_code(&parsed), Some(0));
    let parsed_value = parse_stdout(&parsed);
    assert_eq!(parsed_value["ok"], true);
    assert_eq!(parsed_value["action"], 1);
    assert_eq!(parsed_value["x"], 100);
    assert_eq!(parsed_value["y"], 200);
    assert_eq!(parsed_value["z"], 0);

    let short = run_app(&["proto", "parse-touch", "--hex", "00"]);
    assert_eq!(exit_code(&short), Some(1));
    assert_eq!(parse_stdout(&short)["ok"], false);

    let out_of_range = run_app(&[
        "proto", "touch", "--action", "1", "--x", "70000", "--y", "0", "--z", "0",
    ]);
    assert_eq!(exit_code(&out_of_range), Some(1));
    assert_eq!(parse_stdout(&out_of_range)["ok"], false);

    let missing = run_app(&["proto", "touch", "--action", "1", "--x", "0", "--y", "0"]);
    assert_eq!(exit_code(&missing), Some(2));

    let zero_scroll = run_app(&["proto", "decode-scroll", "--z", "0"]);
    assert_eq!(exit_code(&zero_scroll), Some(0));
    let zero_value = parse_stdout(&zero_scroll);
    assert_eq!(zero_value["ok"], true);
    assert_eq!(zero_value["dx"], 0);
    assert_eq!(zero_value["dy"], 0);

    // low 16 bits = -2 (0xfffe), high 16 bits = 3
    let scroll = run_app(&["proto", "decode-scroll", "--z", "262142"]);
    assert_eq!(exit_code(&scroll), Some(0));
    let scroll_value = parse_stdout(&scroll);
    assert_eq!(scroll_value["ok"], true);
    assert_eq!(scroll_value["dx"], -2);
    assert_eq!(scroll_value["dy"], 3);
}

#[test]
fn proto_usage_and_error_exit_codes() {
    let help = run_app(&["proto", "--help"]);
    assert_eq!(exit_code(&help), Some(0));
    let help_text = stdout_text(&help);
    assert!(help_text.contains("dx-app proto - protocol inspection"));
    assert!(help_text.contains("proto header"));
    assert!(stderr_text(&help).is_empty());

    let help_subcommand = run_app(&["help", "proto"]);
    assert_eq!(exit_code(&help_subcommand), Some(0));
    assert_eq!(stdout_text(&help_subcommand), help_text);

    let unknown = run_app(&["proto", "bogus"]);
    assert_eq!(exit_code(&unknown), Some(2));
    assert!(stderr_text(&unknown).contains("unknown subcommand"));
    assert!(stdout_text(&unknown).is_empty());

    let unknown_json = run_app(&["proto", "bogus", "--json"]);
    assert_eq!(exit_code(&unknown_json), Some(2));
    let unknown_json_value = parse_stdout(&unknown_json);
    assert_eq!(unknown_json_value["ok"], false);
    assert!(unknown_json_value["error"]
        .as_str()
        .map(|text| text.contains("unknown subcommand"))
        .unwrap_or(false));

    let missing = run_app(&["proto"]);
    assert_eq!(exit_code(&missing), Some(2));
    assert!(stderr_text(&missing).contains("missing subcommand"));

    let missing_value = run_app(&["proto", "header", "--width", "1920"]);
    assert_eq!(exit_code(&missing_value), Some(2));
    assert!(stderr_text(&missing_value).contains("--height"));
}

#[test]
fn session_help_and_usage_errors() {
    let help = run_app(&["session", "--help"]);
    assert_eq!(exit_code(&help), Some(0));
    let help_text = stdout_text(&help);
    assert!(help_text.contains("dx-app session run --replay FILE"));
    assert!(help_text.contains("--no-keep-link"));
    assert!(help_text.contains("--stall-after"));
    assert!(help_text.contains("--die-after"));
    assert!(help_text.contains("--ensure-reverse"));
    assert!(help_text.contains("--launch"));
    assert!(stderr_text(&help).is_empty());

    let help_subcommand = run_app(&["help", "session"]);
    assert_eq!(exit_code(&help_subcommand), Some(0));
    assert_eq!(stdout_text(&help_subcommand), help_text);

    let missing_replay = run_app(&["session", "run", "--json"]);
    assert_eq!(exit_code(&missing_replay), Some(2));
    let value = parse_stdout(&missing_replay);
    assert_eq!(value["ok"], false);
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("--replay"), "error was {error}");
    assert!(stderr_text(&missing_replay).is_empty());

    let unknown_subcommand = run_app(&["session", "bogus"]);
    assert_eq!(exit_code(&unknown_subcommand), Some(2));
    assert!(stderr_text(&unknown_subcommand).contains("unknown subcommand"));

    let bad_duration = run_app(&[
        "session",
        "run",
        "--replay",
        "some-file",
        "--duration",
        "0",
        "--json",
    ]);
    assert_eq!(exit_code(&bad_duration), Some(2));
    let bad_duration_value = parse_stdout(&bad_duration);
    assert_eq!(bad_duration_value["ok"], false);
    assert!(bad_duration_value["error"]
        .as_str()
        .map(|text| text.contains("--duration"))
        .unwrap_or(false));

    let unknown_option = run_app(&["session", "run", "--replay", "x", "--nope"]);
    assert_eq!(exit_code(&unknown_option), Some(2));
    assert!(stderr_text(&unknown_option).contains("unknown option"));

    let missing_file = run_app(&[
        "session",
        "run",
        "--replay",
        "does-not-exist.dxr",
        "--json",
        "--quiet",
        "--no-keep-link",
    ]);
    assert_eq!(exit_code(&missing_file), Some(1));
    let missing_file_value = parse_stdout(&missing_file);
    assert_eq!(missing_file_value["ok"], false);
    assert!(missing_file_value["error"]
        .as_str()
        .map(|text| text.contains("cannot load replay file"))
        .unwrap_or(false));
    assert!(stderr_text(&missing_file).is_empty());
}

#[test]
fn session_run_replay_json_summary() {
    let temp = TempDir::new("session-json");
    let replay = temp.file("sample.h264");
    fs::write(&replay, replay_bytes()).expect("write replay fixture");
    let log_path = temp.file("session.log");

    let output = run_app(&[
        "session",
        "run",
        "--replay",
        replay.to_str().expect("utf-8 path"),
        "--port",
        "0",
        "--duration",
        "0.5",
        "--no-keep-link",
        "--json",
        "--quiet",
        "--log",
        log_path.to_str().expect("utf-8 path"),
    ]);
    assert_eq!(
        exit_code(&output),
        Some(0),
        "stderr was {:?}; stdout was {:?}",
        stderr_text(&output),
        stdout_text(&output)
    );
    assert!(stderr_text(&output).is_empty());

    let value = parse_stdout(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["version"], dx_core::VERSION);
    assert_eq!(value["stage"], dx_core::STAGE);
    assert_eq!(value["stage_name"], dx_core::STAGE_NAME);
    assert!(value["port"].as_u64().expect("port") > 0);
    assert_eq!(value["duration_requested_ms"], 500);
    assert!(value["elapsed_ms"].as_u64().expect("elapsed_ms") >= 400);
    assert_eq!(value["state"], "stopped");
    assert_eq!(value["capture"]["backend"], "replay");
    assert_eq!(value["capture"]["width"], 1920);
    assert_eq!(value["capture"]["height"], 1080);
    assert_eq!(value["capture"]["fps"], 60);
    assert!(
        value["capture"]["frames"].as_u64().expect("capture.frames") > 0,
        "capture.frames was {}",
        value["capture"]["frames"]
    );
    assert!(value["server"].is_object());
    assert!(value["client"].is_object());
    assert_eq!(value["link"]["enabled"], false);
    assert!(value["link"]["serial"].is_null());
    assert!(!value["events"].as_array().expect("events").is_empty());
    assert!(!value["logs"].as_array().expect("logs").is_empty());
    assert_eq!(value["stop"]["state"], "stopped");
    assert!(value["stop"]["already_stopped"].is_boolean());
    assert_eq!(value["warnings"].as_array().expect("warnings").len(), 0);
    assert!(value["last_stats_line"].is_null());

    let log_text = fs::read_to_string(&log_path).expect("read log file");
    let log_lines: Vec<&str> = log_text.lines().filter(|line| !line.is_empty()).collect();
    assert!(!log_lines.is_empty());
    for line in &log_lines {
        let mut parts = line.splitn(3, ' ');
        let stamp = parts.next().unwrap_or_default();
        let level = parts.next().unwrap_or_default();
        assert_eq!(stamp.len(), 8, "log timestamp must be HH:MM:SS: {line:?}");
        assert!(
            stamp.chars().filter(|ch| *ch == ':').count() == 2,
            "{line:?}"
        );
        assert!(
            level == "[INFO]" || level == "[WARN]",
            "unexpected log level in {line:?}"
        );
    }
}

#[test]
fn session_run_replay_human_summary() {
    let temp = TempDir::new("session-human");
    let replay = temp.file("sample.h264");
    fs::write(&replay, replay_bytes()).expect("write replay fixture");

    let output = run_app(&[
        "session",
        "run",
        "--replay",
        replay.to_str().expect("utf-8 path"),
        "--port",
        "0",
        "--duration",
        "0.2",
        "--no-loop",
        "--no-keep-link",
        "--quiet",
    ]);
    assert_eq!(
        exit_code(&output),
        Some(0),
        "stderr was {:?}; stdout was {:?}",
        stderr_text(&output),
        stdout_text(&output)
    );
    assert!(stderr_text(&output).is_empty());
    let stdout = stdout_text(&output);
    assert!(stdout.starts_with("dx-app session summary"));
    assert!(stdout.contains("state: stopped"));
    assert!(stdout.contains(&format!(
        "stage {}: {}",
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )));
}
