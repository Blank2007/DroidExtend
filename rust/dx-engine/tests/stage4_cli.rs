//! Integration tests for the stage 4 `display` CLI surface and the early
//! `--fix-display` shortcut.
//!
//! Every test spawns the real `dx-app` binary. The tests are safe to run
//! repeatedly on a real Windows desktop: read-only commands (`status`, `scan`,
//! `mirror`, `vdd status`, `topology validate`, `xml show`) only query the
//! system, `xml` edits touch a throw-away settings directory, and the mutating
//! display commands are only exercised through argument-validation failures.
//! The real `C:\VirtualDisplayDriver` directory and the desktop are never
//! modified.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use dx_core::serde_json::{self, Value};

/// Path to the binary under test.
const BIN: &str = env!("CARGO_BIN_EXE_dx-engine");

/// Minimal VDD settings document with one resolution row and two refresh rates.
const SETTINGS_FIXTURE: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
    "<vdd_settings>\n",
    "    <monitors>\n",
    "        <count>1</count>\n",
    "    </monitors>\n",
    "    <global>\n",
    "        <g_refresh_rate>60</g_refresh_rate>\n",
    "        <g_refresh_rate>120</g_refresh_rate>\n",
    "    </global>\n",
    "    <resolutions>\n",
    "        <resolution><width>1920</width><height>1080</height><refresh_rate>60</refresh_rate></resolution>\n",
    "    </resolutions>\n",
    "</vdd_settings>\n",
);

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
            "dx-app-stage4-{}-{}-{}",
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

    fn path(&self) -> &Path {
        &self.path
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write_settings(&self) -> PathBuf {
        let path = self.file("vdd_settings.xml");
        fs::write(&path, SETTINGS_FIXTURE).expect("write settings fixture");
        path
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.path)
            .map(|iter| {
                iter.filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The workspace root (`rust/`) that hosts the bundled tools.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("dx-app lives inside the workspace")
        .to_path_buf()
}

/// Runs `dx-app` with `args` and returns its captured output.
fn run_app<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {BIN}: {err}"))
}

/// Runs `dx-app display <args>` pinned to the given root/data/settings dirs.
fn run_display(args: &[&str], root: &Path, data: &Path, settings: &Path) -> Output {
    let mut full: Vec<String> = vec!["display".to_string()];
    full.extend(args.iter().map(|arg| (*arg).to_string()));
    full.push("--root".to_string());
    full.push(root.display().to_string());
    full.push("--data-dir".to_string());
    full.push(data.display().to_string());
    full.push("--settings-dir".to_string());
    full.push(settings.display().to_string());
    let refs: Vec<&str> = full.iter().map(String::as_str).collect();
    run_app(&refs)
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

fn json_array_len(value: &Value, key: &str) -> u64 {
    value[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} is not an array: {value}"))
        .len() as u64
}

#[test]
fn display_help_lists_all_subcommands() {
    let help = run_app(&["display", "--help"]);
    assert_eq!(exit_code(&help), Some(0));
    assert!(stderr_text(&help).is_empty());
    let stdout = stdout_text(&help);
    for subcommand in [
        "status",
        "scan",
        "extend",
        "mirror",
        "retarget",
        "attach",
        "detach",
        "stop",
        "topology",
        "release",
        "vdd",
        "xml",
        "self-heal",
        "power-off",
        "fix-display",
    ] {
        assert!(
            stdout.contains(subcommand),
            "help should mention {subcommand}: {stdout}"
        );
    }
    assert!(stdout.contains("dx-app display status"));
    assert!(stdout.contains("--fix-display"));
    assert!(stdout.contains("子命令"));

    let alias = run_app(&["help", "display"]);
    assert_eq!(exit_code(&alias), Some(0));
    assert_eq!(stdout_text(&alias), stdout);

    let english = run_app(&["display", "--help", "--lang", "en"]);
    assert_eq!(exit_code(&english), Some(0));
    let english_stdout = stdout_text(&english);
    assert!(english_stdout.contains("SUBCOMMANDS:"));
    assert!(english_stdout.contains("dx-app display status"));

    let topic = run_app(&["display", "extend", "--help"]);
    assert_eq!(exit_code(&topic), Some(0));
    let topic_stdout = stdout_text(&topic);
    assert!(topic_stdout.contains("--width"));
    assert!(topic_stdout.contains("--height"));
    assert!(!topic_stdout.contains("self-heal"));

    let xml_topic = run_app(&["display", "xml", "--help"]);
    assert_eq!(exit_code(&xml_topic), Some(0));
    let xml_stdout = stdout_text(&xml_topic);
    assert!(xml_stdout.contains("add-resolution"));
    assert!(xml_stdout.contains("set-count"));

    let json_help = run_app(&["display", "--help", "--json"]);
    assert_eq!(exit_code(&json_help), Some(0));
    assert!(stderr_text(&json_help).is_empty());
    let value = parse_stdout(&json_help);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "help");
    assert!(value["help"].as_str().unwrap().contains("display status"));
}

#[test]
fn display_usage_errors_exit_two() {
    let cases: &[&[&str]] = &[
        &[],
        &["bogus"],
        &["status", "--bogus"],
        &["status", "extra"],
        &["status", "--lang", "fr"],
        &["status", "--root"],
        &["status", "--width", "abc"],
        &["extend"],
        &["extend", "--width", "1920"],
        &["extend", "--width", "0", "--height", "1080"],
        &["extend", "--width", "1920", "--height", "1080", "extra"],
        &["retarget", "--width", "1920", "--height", "1080"],
        &["attach"],
        &["attach", "--device", "X", "--width", "1920"],
        &["detach"],
        &["topology", "bogus"],
        &["vdd"],
        &["vdd", "bogus"],
        &["xml"],
        &["xml", "bogus"],
        &["xml", "add-resolution", "--width", "100"],
        &["xml", "set-count"],
    ];
    for case in cases {
        let mut args: Vec<&str> = vec!["display"];
        args.extend_from_slice(case);
        let output = run_app(&args);
        assert_eq!(exit_code(&output), Some(2), "case {case:?}");
        assert!(stdout_text(&output).is_empty(), "case {case:?}");
        let stderr = stderr_text(&output);
        assert!(
            stderr.contains("dx-app display:"),
            "case {case:?}: {stderr}"
        );
        assert!(
            stderr.contains("Run dx-app display --help for usage."),
            "case {case:?}: {stderr}"
        );
    }

    let unknown_json = run_app(&["display", "bogus", "--json"]);
    assert_eq!(exit_code(&unknown_json), Some(2));
    assert!(stderr_text(&unknown_json).is_empty());
    let value = parse_stdout(&unknown_json);
    assert_eq!(value["ok"], false);
    assert!(value["error"]
        .as_str()
        .unwrap()
        .contains("unknown subcommand"));
    assert!(value["user_message"].is_string());

    let missing_json = run_app(&["display", "extend", "--width", "1920", "--json"]);
    assert_eq!(exit_code(&missing_json), Some(2));
    assert!(stderr_text(&missing_json).is_empty());
    let value = parse_stdout(&missing_json);
    assert_eq!(value["ok"], false);
    assert!(value["error"].as_str().unwrap().contains("--height"));

    let bad_lang_json = run_app(&["display", "status", "--lang", "fr", "--json"]);
    assert_eq!(exit_code(&bad_lang_json), Some(2));
    assert!(stderr_text(&bad_lang_json).is_empty());
    let value = parse_stdout(&bad_lang_json);
    assert_eq!(value["ok"], false);
    assert!(value["error"].as_str().unwrap().contains("--lang"));
}

#[test]
fn display_status_reports_read_only_machine_state() {
    let root = workspace_root();
    let data = TempDir::new("status-data");
    let settings = TempDir::new("status-settings");

    let output = run_display(&["status", "--json"], &root, data.path(), settings.path());
    assert_eq!(
        exit_code(&output),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert!(stderr_text(&output).is_empty());
    let value = parse_stdout(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "status");
    assert!(value["admin"].is_boolean());
    assert!(value["vdd"].is_object());
    assert!(value["vdd"]["state"].is_string());
    assert!(value["vdd"]["admin"].is_boolean());
    assert!(value["scan"].is_array());
    assert!(value["monitors"].is_array());
    assert!(value["foreign"].is_array());
    assert!(value["bounds"].is_null() || value["bounds"].is_object());
    assert!(value["paths"].is_array() || value["paths"].is_null());
    assert_eq!(
        value["summary"]["monitors"].as_u64(),
        Some(json_array_len(&value, "monitors"))
    );
    assert_eq!(
        value["summary"]["scan_count"].as_u64(),
        Some(json_array_len(&value, "scan"))
    );
    assert_eq!(value["summary"]["state"], value["vdd"]["state"]);
    assert_eq!(value["logs"], Value::Array(Vec::new()));

    let human = run_display(&["status"], &root, data.path(), settings.path());
    assert_eq!(exit_code(&human), Some(0));
    let stdout = stdout_text(&human);
    assert!(stdout.contains("虚拟屏状态"));
    assert!(stdout.contains("显示器数量"));
    assert!(stdout.contains("扫描适配器"));

    let english = run_display(
        &["status", "--lang", "en"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&english), Some(0));
    let english_stdout = stdout_text(&english);
    assert!(english_stdout.contains("Virtual display state"));
    assert!(english_stdout.contains("Monitors"));

    assert!(data.entries().is_empty(), "status must not write data dir");
    assert!(
        settings.entries().is_empty(),
        "status must not write settings dir"
    );
}

#[test]
fn display_scan_marks_ours_and_foreign_rows() {
    let root = workspace_root();
    let data = TempDir::new("scan-data");
    let settings = TempDir::new("scan-settings");
    let output = run_display(&["scan", "--json"], &root, data.path(), settings.path());
    assert_eq!(
        exit_code(&output),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert!(stderr_text(&output).is_empty());
    let value = parse_stdout(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "scan");
    let rows = value["rows"].as_array().expect("rows array");
    assert_eq!(value["count"].as_u64(), Some(rows.len() as u64));
    let ours_count = rows.iter().filter(|row| row["ours"] == true).count() as u64;
    let foreign_count = rows.iter().filter(|row| row["foreign"] == true).count() as u64;
    assert_eq!(value["ours"].as_u64(), Some(ours_count));
    assert_eq!(value["foreign"].as_u64(), Some(foreign_count));
    for row in rows {
        assert!(row["ours"].is_boolean(), "row {row}");
        assert!(row["foreign"].is_boolean(), "row {row}");
        assert!(row["desc"].is_string(), "row {row}");
        assert!(row["id"].is_string(), "row {row}");
        assert!(row["name"].is_string(), "row {row}");
        if row["ours"] == true {
            assert_eq!(row["foreign"], false, "ours row {row}");
            assert!(
                row["id"].as_str().unwrap().starts_with("Root\\MttVDD"),
                "ours row id {row}"
            );
        }
        let desc = row["desc"].as_str().unwrap();
        if desc.contains("MuMu") || desc.contains("GameViewer") {
            assert_eq!(row["ours"], false, "third-party row {row}");
            assert_eq!(row["foreign"], true, "third-party row {row}");
        }
    }

    let human_zh = run_display(&["scan"], &root, data.path(), settings.path());
    assert_eq!(exit_code(&human_zh), Some(0));
    assert!(stdout_text(&human_zh).contains("扫描到"));
    let human_en = run_display(
        &["scan", "--lang", "en"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&human_en), Some(0));
    assert!(stdout_text(&human_en).contains("Scanned"));
    assert!(data.entries().is_empty());
    assert!(settings.entries().is_empty());
}

#[test]
fn display_mirror_and_vdd_status_are_read_only() {
    let root = workspace_root();
    let data = TempDir::new("mirror-data");
    let settings = TempDir::new("mirror-settings");

    let mirror = run_display(&["mirror", "--json"], &root, data.path(), settings.path());
    assert_eq!(
        exit_code(&mirror),
        Some(0),
        "stderr: {}",
        stderr_text(&mirror)
    );
    assert!(stderr_text(&mirror).is_empty());
    let value = parse_stdout(&mirror);
    assert_eq!(value["command"], "mirror");
    assert_eq!(value["ok"], value["monitor"].is_object());
    assert!(value["monitor"].is_null() || value["monitor"].is_object());
    if value["monitor"].is_object() {
        assert!(value["monitor"]["name"].is_string());
        assert!(value["monitor"]["width"].is_u64());
        assert!(value["monitor"]["height"].is_u64());
    }

    let fallback = run_display(
        &["mirror", "--monitor", "No-Such-Monitor-DX", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&fallback), Some(0));
    let fallback_value = parse_stdout(&fallback);
    if fallback_value["monitor"].is_object() {
        let note = fallback_value["note"].as_str().unwrap_or("");
        assert!(note.contains("No-Such-Monitor-DX"), "note: {note}");
    } else {
        assert!(fallback_value["ok"] == false);
    }

    let mirror_human = run_display(&["mirror"], &root, data.path(), settings.path());
    assert_eq!(exit_code(&mirror_human), Some(0));
    let mirror_stdout = stdout_text(&mirror_human);
    assert!(mirror_stdout.contains("镜像目标") || mirror_stdout.contains("没有找到可镜像的显示器"));

    let vdd = run_display(
        &["vdd", "status", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&vdd), Some(0), "stderr: {}", stderr_text(&vdd));
    assert!(stderr_text(&vdd).is_empty());
    let value = parse_stdout(&vdd);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "vdd");
    assert_eq!(value["action"], "status");
    assert!(value["status"].is_object());
    assert!(value["status"]["state"].is_string());
    assert!(value["status"]["admin"].is_boolean());

    let vdd_human = run_display(&["vdd", "status"], &root, data.path(), settings.path());
    assert_eq!(exit_code(&vdd_human), Some(0));
    assert!(stdout_text(&vdd_human).contains("虚拟屏状态"));

    assert!(data.entries().is_empty());
    assert!(settings.entries().is_empty());
}

#[test]
fn display_topology_validate_reports_return_code() {
    let root = workspace_root();
    let data = TempDir::new("topology-data");
    let settings = TempDir::new("topology-settings");
    let output = run_display(
        &["topology", "validate", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    let value = parse_stdout(&output);
    assert_eq!(value["command"], "topology");
    assert_eq!(value["action"], "validate");
    assert!(value["rc"].is_i64());
    let ok = value["rc"].as_i64() == Some(0);
    assert_eq!(value["ok"], ok);
    assert_eq!(exit_code(&output), Some(if ok { 0 } else { 1 }));
    assert!(data.entries().is_empty());
    assert!(settings.entries().is_empty());

    let human = run_display(
        &["topology", "validate"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&human), Some(if ok { 0 } else { 1 }));
    let stdout = stdout_text(&human);
    assert!(stdout.contains("校验扩展拓扑返回码"));
    assert!(stdout.contains(if ok { "成功" } else { "失败" }));
}

#[test]
fn display_xml_edits_only_the_temp_settings_file() {
    let root = workspace_root();
    let data = TempDir::new("xml-data");
    let settings = TempDir::new("xml-settings");
    let settings_file = settings.write_settings();

    let show = run_display(
        &["xml", "show", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&show), Some(0), "stderr: {}", stderr_text(&show));
    assert!(stderr_text(&show).is_empty());
    let value = parse_stdout(&show);
    assert_eq!(value["ok"], true);
    assert_eq!(value["action"], "show");
    assert_eq!(
        value["path"].as_str(),
        Some(settings_file.to_string_lossy().as_ref())
    );
    assert_eq!(value["resolutions"], serde_json::json!([[1920, 1080]]));
    assert_eq!(value["refresh_rates"], serde_json::json!([60, 120]));
    assert_eq!(value["declared_count"], 1);
    assert_eq!(value["target_mode_count"], 2);
    assert_eq!(value["rates_per_row"], 2);
    assert_eq!(value["room"], 44);
    assert_eq!(value["max_target_modes"], 90);

    let show_human = run_display(&["xml", "show"], &root, data.path(), settings.path());
    assert_eq!(exit_code(&show_human), Some(0));
    assert!(stdout_text(&show_human).contains("设置文件"));
    let show_en = run_display(
        &["xml", "show", "--lang", "en"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&show_en), Some(0));
    assert!(stdout_text(&show_en).contains("Settings file"));

    let room = run_display(
        &["xml", "room", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&room), Some(0));
    let value = parse_stdout(&room);
    assert_eq!(value["action"], "room");
    assert_eq!(value["room"], 44);
    assert_eq!(value["rates_per_row"], 2);
    assert_eq!(value["max_target_modes"], 90);

    let added = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--json",
        ],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(
        exit_code(&added),
        Some(0),
        "stderr: {}",
        stderr_text(&added)
    );
    assert!(stderr_text(&added).is_empty());
    let value = parse_stdout(&added);
    assert_eq!(value["ok"], true);
    assert_eq!(value["action"], "add-resolution");
    assert_eq!(value["added"], true);
    assert_eq!(value["resolution"], serde_json::json!([1280, 720]));
    assert_eq!(value["hz"], 60);
    let after_add = fs::read_to_string(&settings_file).expect("read settings");

    let duplicate = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--json",
        ],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&duplicate), Some(0));
    let value = parse_stdout(&duplicate);
    assert_eq!(value["ok"], true);
    assert_eq!(value["added"], false);
    assert_eq!(
        fs::read_to_string(&settings_file).expect("read settings"),
        after_add,
        "duplicate add-resolution must not rewrite the file"
    );

    let after = run_display(
        &["xml", "show", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&after), Some(0));
    let value = parse_stdout(&after);
    let resolutions = value["resolutions"].as_array().expect("resolutions");
    assert!(resolutions.contains(&serde_json::json!([1920, 1080])));
    assert!(resolutions.contains(&serde_json::json!([1280, 720])));
    assert_eq!(value["target_mode_count"], 4);

    let count = run_display(
        &["xml", "set-count", "--count", "2", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(
        exit_code(&count),
        Some(0),
        "stderr: {}",
        stderr_text(&count)
    );
    let value = parse_stdout(&count);
    assert_eq!(value["ok"], true);
    assert_eq!(value["action"], "set-count");
    assert_eq!(value["count"], 2);
    assert_eq!(value["changed"], true);

    let same = run_display(
        &["xml", "set-count", "--count", "2", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&same), Some(0));
    let value = parse_stdout(&same);
    assert_eq!(value["changed"], false);

    let after_count = run_display(
        &["xml", "show", "--json"],
        &root,
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&after_count), Some(0));
    assert_eq!(parse_stdout(&after_count)["declared_count"], 2);
    assert!(
        data.entries().is_empty(),
        "xml commands must not write data dir"
    );

    // Missing settings files fail cleanly with exit code 1.
    let empty = TempDir::new("xml-empty");
    let missing = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--json",
        ],
        &root,
        data.path(),
        empty.path(),
    );
    assert_eq!(exit_code(&missing), Some(1));
    assert!(stderr_text(&missing).contains("cannot add resolution"));
    let value = parse_stdout(&missing);
    assert_eq!(value["ok"], false);
    assert!(value["added"].is_null());
    assert!(value["error"]
        .as_str()
        .unwrap()
        .contains("cannot add resolution"));

    let missing_human = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
        ],
        &root,
        data.path(),
        empty.path(),
    );
    assert_eq!(exit_code(&missing_human), Some(1));
    assert!(stdout_text(&missing_human).contains("无法把分辨率"));
    assert!(stderr_text(&missing_human).contains("cannot add resolution"));

    let missing_count = run_display(
        &["xml", "set-count", "--count", "1", "--json"],
        &root,
        data.path(),
        empty.path(),
    );
    assert_eq!(exit_code(&missing_count), Some(1));
    let value = parse_stdout(&missing_count);
    assert_eq!(value["ok"], false);
    assert!(value["changed"].is_null());
    assert!(empty.entries().is_empty());
}

#[test]
fn fix_display_shortcut_validates_before_stage1() {
    let unknown_json = run_app(&["--fix-display", "--bogus", "--json"]);
    assert_eq!(exit_code(&unknown_json), Some(2));
    assert!(stderr_text(&unknown_json).is_empty());
    let value = parse_stdout(&unknown_json);
    assert_eq!(value["ok"], false);
    assert!(value["error"]
        .as_str()
        .unwrap()
        .contains("unknown option --bogus"));

    let missing_value = run_app(&["--fix-display", "--root"]);
    assert_eq!(exit_code(&missing_value), Some(2));
    assert!(stdout_text(&missing_value).is_empty());
    let stderr = stderr_text(&missing_value);
    assert!(stderr.contains("dx-app --fix-display: option --root requires a value"));
    assert!(stderr.contains("Run dx-app --help for usage."));

    // Stage-1 tokens are rejected by the shortcut before any settings/log access.
    let stage1 = run_app(&["--no-migrate", "--fix-display", "--json"]);
    assert_eq!(exit_code(&stage1), Some(2));
    assert!(stderr_text(&stage1).is_empty());
    let value = parse_stdout(&stage1);
    assert_eq!(value["ok"], false);
    assert!(value["error"]
        .as_str()
        .unwrap()
        .contains("unknown option --no-migrate"));

    let stage1_human = run_app(&["--no-migrate", "--fix-display"]);
    assert_eq!(exit_code(&stage1_human), Some(2));
    assert!(stdout_text(&stage1_human).is_empty());
    assert!(stderr_text(&stage1_human).contains("unknown option --no-migrate"));

    // The shortcut resolves --root/--data-dir itself and fails before writing.
    let root = workspace_root();
    let data = TempDir::new("fix-data");
    let settings = TempDir::new("fix-settings");
    let with_dirs = run_app(&[
        "--fix-display",
        "--bogus",
        "--root",
        root.to_str().expect("utf8 root"),
        "--data-dir",
        data.path().to_str().expect("utf8 data"),
        "--settings-dir",
        settings.path().to_str().expect("utf8 settings"),
        "--json",
    ]);
    assert_eq!(exit_code(&with_dirs), Some(2));
    assert!(stderr_text(&with_dirs).is_empty());
    let value = parse_stdout(&with_dirs);
    assert_eq!(value["ok"], false);
    assert!(
        data.entries().is_empty(),
        "--fix-display shortcut must not write data dir"
    );
    assert!(settings.entries().is_empty());
}

#[test]
fn display_dispatch_skips_stage1_option_values() {
    let settings = TempDir::new("dispatch-settings");
    let settings_text = settings.path().to_string_lossy().into_owned();
    let output = run_app(&[
        "--data-dir",
        "display",
        "display",
        "status",
        "--json",
        "--settings-dir",
        &settings_text,
    ]);
    assert_eq!(
        exit_code(&output),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    let value = parse_stdout(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "status");
    assert!(settings.entries().is_empty());
}

#[test]
fn version_and_usage_follow_stage_constants() {
    let version = run_app(&["--version"]);
    assert_eq!(exit_code(&version), Some(0));
    assert!(stderr_text(&version).is_empty());
    let expected = format!(
        "DroidExtend {} (protocol {}.{}, commit {}, stage {}: {})",
        dx_core::VERSION,
        dx_engine_protocol::PROTOCOL_MAJOR,
        dx_engine_protocol::PROTOCOL_MINOR,
        dx_core::BUILD_COMMIT,
        dx_core::STAGE,
        dx_core::STAGE_NAME
    );
    assert_eq!(stdout_text(&version).trim(), expected);

    let version_json = run_app(&["--version", "--json"]);
    assert_eq!(exit_code(&version_json), Some(0));
    let value = parse_stdout(&version_json);
    assert_eq!(value["stage"], dx_core::STAGE);
    assert_eq!(value["stage_name"], dx_core::STAGE_NAME);
    assert_eq!(value["version"], dx_core::VERSION);
    assert_eq!(value["commit"], dx_core::BUILD_COMMIT);

    let help = run_app(&["--help"]);
    assert_eq!(exit_code(&help), Some(0));
    let stdout = stdout_text(&help);
    assert!(stdout.contains(&format!(
        "stage {}: {}",
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )));
    assert!(stdout.contains("dx-app display <SUBCOMMAND>"));
    assert!(stdout.contains("--fix-display"));
    assert!(stdout.contains("dx-app help device | proto | session | display"));
}
