//! Offline regression tests for the stage 4 verification gaps (stage 5 cleanup).
//!
//! Every case here is deterministic, needs no administrator rights and never
//! attaches, detaches, retargets or reconfigures a real display. Mutating
//! commands are only expected to fail at their gates: the ownership check for
//! retarget/attach/detach, argument validation for --hz, the run-marker write
//! for self-heal and the pre-flight checks of vdd install/uninstall.
//!
//! The vdd install/uninstall cases below use a throw-away program root. The
//! only case that gets past the script/payload checks hides Windows PowerShell
//! and pwsh from the child by pointing SystemRoot and PATH at an empty temp
//! directory, so run_ps_file returns None and no shell, UAC prompt or driver
//! node is ever touched. Error-code branches that require an actually running
//! elevated script (exit codes 2/3/4/5/1223 after launch, or success markers)
//! are intentionally out of scope for this offline suite.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use dx_core::serde_json::{self, Value};
use dx_display::types::{DesktopRect, RequestedPlacement, RetargetResult};

/// Path to the binary under test.
const BIN: &str = env!("CARGO_BIN_EXE_dx-engine");

/// Counter that keeps temporary directory names unique in one test process.
static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Small throw-away directory that falls back to target/test-tmp when the
/// system temp directory is not writable in the sandbox.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let unique = format!(
            "dx-app-stage5-{}-{}-{}",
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

/// The workspace root (rust/) that hosts the bundled tools.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("dx-app lives inside the workspace")
        .to_path_buf()
}

/// Builds the command for dx-app display <args> pinned to the given dirs.
fn display_command(args: &[&str], root: &Path, data: &Path, settings: &Path) -> Command {
    let mut full: Vec<String> = vec!["display".to_string()];
    full.extend(args.iter().map(|arg| (*arg).to_string()));
    full.push("--root".to_string());
    full.push(root.display().to_string());
    full.push("--data-dir".to_string());
    full.push(data.display().to_string());
    full.push("--settings-dir".to_string());
    full.push(settings.display().to_string());
    let mut command = Command::new(BIN);
    command.args(&full);
    command
}

/// Runs dx-app display <args> and returns its captured output.
fn run_display(args: &[&str], root: &Path, data: &Path, settings: &Path) -> Output {
    display_command(args, root, data, settings)
        .output()
        .unwrap_or_else(|err| panic!("failed to spawn {BIN}: {err}"))
}

/// Runs dx-app display <args> with SystemRoot and PATH replaced by an empty
/// directory. dx-display then finds neither Windows PowerShell nor pwsh.
fn run_display_without_powershell(
    args: &[&str],
    root: &Path,
    data: &Path,
    settings: &Path,
    empty_env_dir: &Path,
) -> Output {
    let mut command = display_command(args, root, data, settings);
    command.env("SystemRoot", empty_env_dir);
    command.env("PATH", empty_env_dir);
    command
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

/// Asserts a directory is still exactly empty after a refused/failed command.
fn assert_untouched(dir: &TempDir, label: &str) {
    let entries = dir.entries();
    assert!(
        entries.is_empty(),
        "{label} should not have written anything, found {entries:?}"
    );
}

#[test]
fn gate_refuses_non_owned_displays_before_any_change() {
    let device = r"\\.\DISPLAY999";
    for command in ["retarget", "attach", "detach"] {
        let root = TempDir::new(&format!("gate-{command}-root"));
        let data = TempDir::new(&format!("gate-{command}-data"));
        let settings = TempDir::new(&format!("gate-{command}-settings"));
        let args: Vec<&str> = match command {
            "retarget" => vec![
                "retarget", "--device", device, "--width", "1920", "--height", "1080", "--json",
            ],
            "attach" => vec!["attach", "--device", device, "--json"],
            _ => vec!["detach", "--device", device, "--json"],
        };
        let out = run_display(&args, root.path(), data.path(), settings.path());
        let context = format!(
            "{command}: stdout={:?} stderr={:?}",
            stdout_text(&out),
            stderr_text(&out)
        );
        assert_eq!(exit_code(&out), Some(1), "{context}");
        let value = parse_stdout(&out);
        assert_eq!(value["ok"], false, "{context}");
        assert_eq!(value["command"], command, "{context}");
        assert_eq!(value["device"], device, "{context}");
        let error = value["error"].as_str().expect("error field is a string");
        assert!(
            error.contains("display: 拒绝操作") && error.contains("MttVDD"),
            "unexpected error for {command}: {error}"
        );
        assert!(
            error.contains(device),
            "the refusal should name the requested device: {error}"
        );
        let user = value["user_message"]
            .as_str()
            .expect("user_message field is a string");
        assert!(
            user.contains("显示操作失败"),
            "unexpected user_message: {user}"
        );
        assert!(value["logs"].is_array(), "logs field is missing: {value}");
        assert!(
            stderr_text(&out).contains("拒绝操作"),
            "the JSON mode stderr should carry the error detail: {:?}",
            stderr_text(&out)
        );
        assert_untouched(&root, "retarget/attach/detach refusal (root)");
        assert_untouched(&data, "retarget/attach/detach refusal (data)");
        assert_untouched(&settings, "retarget/attach/detach refusal (settings)");
    }
}

#[test]
fn gate_refuses_third_party_lookalike_names() {
    let device = "DX-ThirdParty-Virtual-Display-999";
    let root = TempDir::new("gate-thirdparty-root");
    let data = TempDir::new("gate-thirdparty-data");
    let settings = TempDir::new("gate-thirdparty-settings");
    let out = run_display(
        &["attach", "--device", device, "--json"],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "attach", "{context}");
    assert_eq!(value["device"], device, "{context}");
    let error = value["error"].as_str().expect("error field is a string");
    assert!(
        error.contains("拒绝操作") && error.contains(device),
        "{error}"
    );
    assert_untouched(&root, "lookalike refusal (root)");
    assert_untouched(&data, "lookalike refusal (data)");
    assert_untouched(&settings, "lookalike refusal (settings)");
}

#[test]
fn gate_refusal_reads_the_same_in_human_english_mode() {
    let device = r"\\.\DISPLAY999";
    let root = TempDir::new("gate-human-root");
    let data = TempDir::new("gate-human-data");
    let settings = TempDir::new("gate-human-settings");
    let out = run_display(
        &["detach", "--device", device, "--lang", "en"],
        root.path(),
        data.path(),
        settings.path(),
    );
    assert_eq!(exit_code(&out), Some(1), "stderr={:?}", stderr_text(&out));
    let stdout = stdout_text(&out);
    let stderr = stderr_text(&out);
    assert!(stdout.contains("display operation failed:"), "{stdout}");
    assert!(stdout.contains("拒绝操作"), "{stdout}");
    assert!(stderr.contains("拒绝操作"), "{stderr}");
    assert!(
        !stderr.contains("display operation failed:"),
        "stderr carries the raw error detail only: {stderr:?}"
    );
    assert_untouched(&root, "human gate refusal (root)");
    assert_untouched(&data, "human gate refusal (data)");
    assert_untouched(&settings, "human gate refusal (settings)");
}

#[test]
fn hz_zero_is_a_usage_error_before_any_display_operation() {
    let root = TempDir::new("hz-zero-root");
    let data = TempDir::new("hz-zero-data");
    let settings = TempDir::new("hz-zero-settings");
    let message = "invalid --hz value 0 (expected a positive integer)";

    let human = run_display(
        &["extend", "--width", "1920", "--height", "1080", "--hz", "0"],
        root.path(),
        data.path(),
        settings.path(),
    );
    assert_eq!(
        exit_code(&human),
        Some(2),
        "stderr={:?}",
        stderr_text(&human)
    );
    assert!(
        stdout_text(&human).is_empty(),
        "a usage error must not print stdout: {:?}",
        stdout_text(&human)
    );
    let stderr = stderr_text(&human);
    assert!(stderr.contains("dx-app display:"), "{stderr}");
    assert!(stderr.contains(message), "{stderr}");
    assert!(
        stderr.contains("Run dx-app display --help for usage."),
        "{stderr}"
    );

    for args in [
        vec![
            "retarget",
            "--device",
            "dx-not-used",
            "--width",
            "1920",
            "--height",
            "1080",
            "--hz",
            "0",
            "--json",
        ],
        vec![
            "attach",
            "--device",
            "dx-not-used",
            "--width",
            "1920",
            "--height",
            "1080",
            "--hz",
            "0",
            "--json",
        ],
    ] {
        let out = run_display(&args, root.path(), data.path(), settings.path());
        assert_eq!(exit_code(&out), Some(2), "args={args:?}");
        assert!(
            stderr_text(&out).is_empty(),
            "JSON usage errors keep stderr empty: {:?}",
            stderr_text(&out)
        );
        let value = parse_stdout(&out);
        assert_eq!(value["ok"], false, "args={args:?}");
        assert_eq!(value["error"].as_str(), Some(message), "args={args:?}");
        assert_eq!(
            value["user_message"].as_str(),
            Some(message),
            "args={args:?}"
        );
    }

    assert_untouched(&root, "--hz 0 (root)");
    assert_untouched(&data, "--hz 0 (data)");
    assert_untouched(&settings, "--hz 0 (settings)");
}

#[test]
fn self_heal_missing_data_dir_fails_closed_in_json() {
    let workspace = workspace_root();
    let data = TempDir::new("selfheal-json-data");
    let missing = data.file("missing-data-dir");
    let settings = TempDir::new("selfheal-json-settings");
    let out = run_display(
        &["self-heal", "--json"],
        &workspace,
        &missing,
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "self-heal", "{context}");
    assert_eq!(value["dirty"], false, "{context}");
    assert_eq!(value["marker_written"], false, "{context}");
    assert_eq!(value["marker_removed"], Value::Null, "{context}");
    assert_eq!(value["node_restart_attempted"], false, "{context}");
    assert_eq!(value["node_restarted"], false, "{context}");
    assert_eq!(value["release"], Value::Null, "{context}");
    let notes = value["notes"]
        .as_array()
        .unwrap_or_else(|| panic!("notes should be an array: {context}"));
    assert!(
        notes
            .iter()
            .filter_map(Value::as_str)
            .any(|note| note.contains("写运行标记失败")),
        "the failure to write the marker should be reported in notes: {notes:?}"
    );
    assert!(
        stderr_text(&out).contains("写运行标记失败"),
        "JSON mode stderr carries the log lines: {:?}",
        stderr_text(&out)
    );
    assert!(
        !missing.exists(),
        "self-heal must not create the missing data directory"
    );
    assert_untouched(&data, "self-heal missing data dir (parent)");
    assert_untouched(&settings, "self-heal missing data dir (settings)");
}

#[test]
fn self_heal_missing_data_dir_human_report_explains_failure() {
    let workspace = workspace_root();
    let data = TempDir::new("selfheal-human-data");
    let missing = data.file("missing-data-dir");
    let settings = TempDir::new("selfheal-human-settings");
    let out = run_display(
        &["self-heal", "--lang", "en"],
        &workspace,
        &missing,
        settings.path(),
    );
    let stdout = stdout_text(&out);
    assert_eq!(exit_code(&out), Some(1), "stdout={stdout:?}");
    assert!(stdout.contains("Result: FAILED"), "{stdout}");
    assert!(stdout.contains("Run marker written: no"), "{stdout}");
    assert!(stdout.contains("Stale run marker: no"), "{stdout}");
    assert!(stdout.contains("Node restarted: no"), "{stdout}");
    assert!(stdout.contains("写运行标记失败"), "{stdout}");
    assert!(
        stderr_text(&out).is_empty(),
        "human self-heal failures do not print stderr: {:?}",
        stderr_text(&out)
    );
    assert!(
        !missing.exists(),
        "self-heal must not create the missing dir"
    );
    assert_untouched(&data, "self-heal human (parent)");
}

/// Checks the structural fields every failed vdd operation carries without
/// asserting anything about the real machine's driver state.
fn assert_vdd_failure_shape(value: &Value, action: &str, code: i64, context: &str) {
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "vdd", "{context}");
    assert_eq!(value["action"], action, "{context}");
    assert_eq!(value["code"].as_i64(), Some(code), "{context}");
    assert_eq!(value["log"].as_str(), Some(""), "{context}");
    assert!(value["message"].is_string(), "{context}");
    assert!(value["logs"].is_array(), "{context}");
    let status = &value["status"];
    assert!(
        status.is_object(),
        "status should be a snapshot object: {context}"
    );
    assert!(status["admin"].is_boolean(), "{context}");
    assert!(status["state"].is_string(), "{context}");
    assert!(status["node"].is_array(), "{context}");
    assert!(status["foreign"].is_array(), "{context}");
    assert!(
        status["enabled"].is_null() || status["enabled"].is_boolean(),
        "{context}"
    );
    assert_eq!(
        status["files"], false,
        "the throw-away settings directory holds no vdd_settings.xml: {context}"
    );
}

#[test]
fn vdd_install_with_empty_fake_root_reports_missing_script() {
    let root = TempDir::new("vdd-empty-root");
    let data = TempDir::new("vdd-empty-data");
    let settings = TempDir::new("vdd-empty-settings");
    let out = run_display(
        &["vdd", "install", "--json"],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_vdd_failure_shape(&value, "install", 3, &context);
    // Production joins the literal relative constant "tools/vdd_install.ps1"
    // onto the root; on Windows Path::display keeps that forward slash.
    let expected_script = root.path().join("tools/vdd_install.ps1");
    let message = value["message"].as_str().unwrap_or("");
    assert!(message.contains("安装脚本不存在："), "{message:?}");
    assert!(
        message.contains(&expected_script.display().to_string()),
        "{message:?}"
    );
    assert_untouched(&root, "empty fake root");
    assert_untouched(&data, "vdd install missing script (data)");
    assert_untouched(&settings, "vdd install missing script (settings)");
}

#[test]
fn vdd_install_with_script_only_reports_incomplete_driver_files() {
    let root = TempDir::new("vdd-script-only-root");
    let data = TempDir::new("vdd-script-only-data");
    let settings = TempDir::new("vdd-script-only-settings");
    fs::create_dir_all(root.path().join("tools")).expect("create tools dir");
    fs::write(
        root.path().join("tools").join("vdd_install.ps1"),
        b"# stub install script\n",
    )
    .expect("write stub install script");
    let out = run_display(
        &["vdd", "install", "--json"],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_vdd_failure_shape(&value, "install", 3, &context);
    let message = value["message"].as_str().unwrap_or("");
    // Same mixed-separator display as Vdd::with_settings (root.join(REL)).
    let src = root.path().join("tools/vdd/vdd25/VirtualDisplayDriver");
    let nefcon = root.path().join("tools/vdd/nefcon/x64/nefconw.exe");
    assert!(message.contains("驱动文件不完整："), "{message:?}");
    assert!(message.contains(&src.display().to_string()), "{message:?}");
    assert!(
        message.contains(&nefcon.display().to_string()),
        "{message:?}"
    );
    assert_untouched(&data, "vdd install incomplete payload (data)");
    assert_untouched(&settings, "vdd install incomplete payload (settings)");
}

#[test]
fn vdd_install_staged_root_without_powershell_fails_before_running_anything() {
    let root = TempDir::new("vdd-staged-root");
    let data = TempDir::new("vdd-staged-data");
    let settings = TempDir::new("vdd-staged-settings");
    let empty_env_dir = TempDir::new("vdd-staged-no-powershell");
    fs::create_dir_all(root.path().join("tools")).expect("create tools dir");
    fs::write(
        root.path().join("tools").join("vdd_install.ps1"),
        b"exit 77\n",
    )
    .expect("write stub install script");
    fs::create_dir_all(
        root.path()
            .join("tools")
            .join("vdd")
            .join("vdd25")
            .join("VirtualDisplayDriver"),
    )
    .expect("create stub src dir");
    fs::create_dir_all(
        root.path()
            .join("tools")
            .join("vdd")
            .join("nefcon")
            .join("x64"),
    )
    .expect("create stub nefcon dir");
    fs::write(
        root.path()
            .join("tools")
            .join("vdd")
            .join("nefcon")
            .join("x64")
            .join("nefconw.exe"),
        b"stub",
    )
    .expect("write stub nefcon file");

    let out = run_display_without_powershell(
        &["vdd", "install", "--json"],
        root.path(),
        data.path(),
        settings.path(),
        empty_env_dir.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_vdd_failure_shape(&value, "install", 1, &context);
    let message = value["message"].as_str().unwrap_or("");
    assert!(message.contains("找不到 PowerShell"), "{message:?}");
    assert!(message.contains("无法安装驱动"), "{message:?}");
    assert_eq!(value["log"].as_str(), Some(""), "nothing should have run");
    assert_untouched(&data, "no-PowerShell install (data)");
    assert_untouched(&settings, "no-PowerShell install (settings)");
    assert_untouched(&empty_env_dir, "sanitized env dir");
}

#[test]
fn vdd_uninstall_maps_missing_script_to_3_and_missing_powershell_to_1() {
    let data = TempDir::new("vdd-uninstall-data");
    let settings = TempDir::new("vdd-uninstall-settings");

    // No uninstall script anywhere in the throw-away root.
    let bare_root = TempDir::new("vdd-uninstall-bare-root");
    let out = run_display(
        &["vdd", "uninstall", "--json"],
        bare_root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_vdd_failure_shape(&value, "uninstall", 3, &context);
    let expected_script = bare_root.path().join("tools/vdd_uninstall.ps1");
    let message = value["message"].as_str().unwrap_or("");
    assert!(message.contains("卸载脚本不存在："), "{message:?}");
    assert!(
        message.contains(&expected_script.display().to_string()),
        "{message:?}"
    );
    assert_untouched(&data, "uninstall missing script (data)");

    // Script present, but PowerShell is hidden from the child process.
    let script_root = TempDir::new("vdd-uninstall-script-root");
    let empty_env_dir = TempDir::new("vdd-uninstall-no-powershell");
    fs::create_dir_all(script_root.path().join("tools")).expect("create tools dir");
    fs::write(
        script_root.path().join("tools").join("vdd_uninstall.ps1"),
        b"exit 77\n",
    )
    .expect("write stub uninstall script");
    let out = run_display_without_powershell(
        &["vdd", "uninstall", "--json"],
        script_root.path(),
        data.path(),
        settings.path(),
        empty_env_dir.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_vdd_failure_shape(&value, "uninstall", 1, &context);
    let message = value["message"].as_str().unwrap_or("");
    assert!(message.contains("找不到 PowerShell"), "{message:?}");
    assert!(message.contains("无法卸载驱动"), "{message:?}");
    assert_eq!(value["log"].as_str(), Some(""), "nothing should have run");
    assert_untouched(&data, "no-PowerShell uninstall (data)");
    assert_untouched(&settings, "no-PowerShell uninstall (settings)");
    assert_untouched(&empty_env_dir, "sanitized env dir");
}

#[test]
fn retarget_result_json_always_carries_verification_fields() {
    let default_value = RetargetResult::default().to_json();
    assert_eq!(default_value["changed"], false);
    assert_eq!(default_value["unchanged"], false);
    assert_eq!(default_value["applied"], false);
    assert_eq!(default_value["position_adjusted"], false);
    assert_eq!(default_value["requested"], Value::Null);
    assert_eq!(default_value["rect"], Value::Null);
    assert_eq!(default_value["notes"].as_array().map(Vec::len), Some(0));

    let result = RetargetResult {
        changed: true,
        unchanged: false,
        applied: true,
        position_adjusted: true,
        requested: Some(RequestedPlacement {
            width: 1920,
            height: 1080,
            hz: 60,
            left: -1920,
            top: 240,
        }),
        rect: Some(DesktopRect {
            left: -1920,
            top: 240,
            right: 0,
            bottom: 1320,
            width: 1920,
            height: 1080,
            hz: 60,
        }),
        notes: vec!["note one".to_string(), "note two".to_string()],
    };
    let value = result.to_json();
    assert_eq!(value["changed"].as_bool(), Some(true));
    assert_eq!(value["unchanged"].as_bool(), Some(false));
    assert_eq!(value["applied"].as_bool(), Some(true));
    assert_eq!(value["position_adjusted"].as_bool(), Some(true));
    let requested = &value["requested"];
    assert_eq!(requested["width"].as_u64(), Some(1920));
    assert_eq!(requested["height"].as_u64(), Some(1080));
    assert_eq!(requested["hz"].as_u64(), Some(60));
    assert_eq!(requested["left"].as_i64(), Some(-1920));
    assert_eq!(requested["top"].as_i64(), Some(240));
    let rect = &value["rect"];
    assert_eq!(rect["left"].as_i64(), Some(-1920));
    assert_eq!(rect["top"].as_i64(), Some(240));
    assert_eq!(rect["right"].as_i64(), Some(0));
    assert_eq!(rect["bottom"].as_i64(), Some(1320));
    assert_eq!(rect["width"].as_u64(), Some(1920));
    assert_eq!(rect["height"].as_u64(), Some(1080));
    assert_eq!(rect["hz"].as_u64(), Some(60));
    assert_eq!(
        value["notes"],
        serde_json::from_str::<Value>(r#"["note one", "note two"]"#).unwrap()
    );
}

/// Two refresh-rate blocks mean two target modes per resolution row; 45 rows
/// therefore fill the 90 target-mode table exactly.
fn full_table_settings(first_row_is_auto: bool) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<vdd_settings>\n");
    xml.push_str("    <monitors>\n        <count>1</count>\n    </monitors>\n");
    xml.push_str("    <global>\n        <g_refresh_rate>60</g_refresh_rate>\n        <g_refresh_rate>120</g_refresh_rate>\n    </global>\n");
    xml.push_str("    <resolutions>\n");
    for index in 0..45u32 {
        let width = 1000 + index;
        let auto = if index == 0 && first_row_is_auto {
            " auto=\"1\""
        } else {
            ""
        };
        xml.push_str(&format!(
            "        <resolution{auto}><width>{width}</width><height>500</height><refresh_rate>60</refresh_rate></resolution>\n"
        ));
    }
    xml.push_str("    </resolutions>\n");
    xml.push_str("</vdd_settings>\n");
    xml
}

fn settings_file(settings: &TempDir, contents: &str) -> PathBuf {
    let path = settings.file("vdd_settings.xml");
    fs::write(&path, contents).expect("write settings fixture");
    path
}

#[test]
fn xml_full_table_evicts_only_the_oldest_auto_row() {
    let root = TempDir::new("xml-full-auto-root");
    let data = TempDir::new("xml-full-auto-data");
    let settings = TempDir::new("xml-full-auto-settings");
    let path = settings_file(&settings, &full_table_settings(true));

    let before = parse_stdout(&run_display(
        &["xml", "show", "--json"],
        root.path(),
        data.path(),
        settings.path(),
    ));
    assert_eq!(before["target_mode_count"].as_u64(), Some(90), "{before}");
    assert_eq!(before["room"].as_u64(), Some(0), "{before}");
    assert_eq!(before["rates_per_row"].as_u64(), Some(2), "{before}");

    let out = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--hz",
            "60",
            "--json",
        ],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(0), "{context}");
    let value = parse_stdout(&out);
    assert_eq!(value["ok"], true, "{context}");
    assert_eq!(value["command"], "xml", "{context}");
    assert_eq!(value["action"], "add-resolution", "{context}");
    assert_eq!(value["added"], true, "{context}");
    assert_eq!(value["hz"].as_u64(), Some(60), "{context}");
    assert_eq!(value["resolution"][0].as_u64(), Some(1280), "{context}");
    assert_eq!(value["resolution"][1].as_u64(), Some(720), "{context}");

    let text = fs::read_to_string(&path).expect("read edited settings");
    assert_eq!(
        text.matches("</resolution>").count(),
        45,
        "table stays at 45 rows"
    );
    assert!(
        text.contains("<width>1280</width><height>720</height><refresh_rate>60</refresh_rate>"),
        "new row was not written: {text}"
    );
    assert!(
        !text.contains("<width>1000</width>"),
        "the oldest auto row should have been evicted: {text}"
    );
    assert!(
        text.contains("<width>1001</width>"),
        "newer rows must stay: {text}"
    );
    assert!(
        text.contains("<width>1044</width>"),
        "the last row must stay: {text}"
    );

    let after = parse_stdout(&run_display(
        &["xml", "show", "--json"],
        root.path(),
        data.path(),
        settings.path(),
    ));
    assert_eq!(after["target_mode_count"].as_u64(), Some(90), "{after}");
    assert_eq!(after["room"].as_u64(), Some(0), "{after}");
    let sizes = after["resolutions"]
        .as_array()
        .unwrap_or_else(|| panic!("resolutions should be an array: {after}"));
    assert!(sizes.contains(&serde_json::json!([1280, 720])), "{after}");
    assert!(!sizes.contains(&serde_json::json!([1000, 500])), "{after}");
    assert_eq!(settings.entries(), vec!["vdd_settings.xml".to_string()]);
    assert_untouched(&data, "xml full table with auto row (data)");
}

#[test]
fn xml_full_table_without_auto_rows_fails_and_keeps_the_file_bytes() {
    let root = TempDir::new("xml-full-static-root");
    let data = TempDir::new("xml-full-static-data");
    let settings = TempDir::new("xml-full-static-settings");
    let path = settings_file(&settings, &full_table_settings(false));
    let before = fs::read(&path).expect("snapshot settings bytes");

    let out = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--hz",
            "60",
            "--json",
        ],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&out),
        stderr_text(&out)
    );
    assert_eq!(exit_code(&out), Some(1), "{context}");
    let value = parse_stdout(&out);
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "xml", "{context}");
    assert_eq!(value["action"], "add-resolution", "{context}");
    assert_eq!(value["added"], Value::Null, "{context}");
    let error = value["error"].as_str().expect("error field is a string");
    assert!(error.contains("cannot add resolution"), "{error}");
    assert!(
        stderr_text(&out).contains("cannot add resolution"),
        "{context}"
    );
    assert_eq!(
        fs::read(&path).expect("read settings after refusal"),
        before,
        "a full table without auto rows must stay byte-for-byte unchanged"
    );
    assert_eq!(settings.entries(), vec!["vdd_settings.xml".to_string()]);
    assert_untouched(&data, "xml full table without auto row (data)");
}

#[test]
fn xml_malformed_settings_fail_without_changing_the_file() {
    let root = TempDir::new("xml-bad-root");
    let data = TempDir::new("xml-bad-data");
    let settings = TempDir::new("xml-bad-settings");
    let path = settings_file(
        &settings,
        "<vdd_settings><this is not a usable settings file",
    );
    let before = fs::read(&path).expect("snapshot malformed settings bytes");

    let add = run_display(
        &[
            "xml",
            "add-resolution",
            "--width",
            "1280",
            "--height",
            "720",
            "--json",
        ],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&add),
        stderr_text(&add)
    );
    assert_eq!(exit_code(&add), Some(1), "{context}");
    let value = parse_stdout(&add);
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "xml", "{context}");
    assert_eq!(value["action"], "add-resolution", "{context}");
    assert_eq!(value["added"], Value::Null, "{context}");
    let error = value["error"].as_str().expect("error field is a string");
    assert!(error.contains("cannot add resolution"), "{error}");
    assert_eq!(fs::read(&path).expect("read after add-resolution"), before);

    let count = run_display(
        &["xml", "set-count", "--count", "2", "--json"],
        root.path(),
        data.path(),
        settings.path(),
    );
    let context = format!(
        "stdout={:?} stderr={:?}",
        stdout_text(&count),
        stderr_text(&count)
    );
    assert_eq!(exit_code(&count), Some(1), "{context}");
    let value = parse_stdout(&count);
    assert_eq!(value["ok"], false, "{context}");
    assert_eq!(value["command"], "xml", "{context}");
    assert_eq!(value["action"], "set-count", "{context}");
    assert_eq!(value["count"].as_u64(), Some(2), "{context}");
    assert_eq!(value["changed"], Value::Null, "{context}");
    let error = value["error"].as_str().expect("error field is a string");
    assert!(error.contains("cannot set monitor count"), "{error}");
    assert_eq!(fs::read(&path).expect("read after set-count"), before);
    assert_eq!(settings.entries(), vec!["vdd_settings.xml".to_string()]);
    assert_untouched(&data, "xml malformed settings (data)");
}

#[test]
fn xml_invalid_numeric_options_are_usage_errors_before_touching_the_file() {
    let root = TempDir::new("xml-invalid-root");
    let data = TempDir::new("xml-invalid-data");
    let settings = TempDir::new("xml-invalid-settings");
    let path = settings_file(&settings, &full_table_settings(false));
    let before = fs::read(&path).expect("snapshot settings bytes");

    let cases: [(&[&str], &str); 4] = [
        (
            &["xml", "add-resolution", "--width", "0", "--height", "720"],
            "invalid --width value 0 (expected a positive integer)",
        ),
        (
            &[
                "xml",
                "add-resolution",
                "--width",
                "1280",
                "--height",
                "720",
                "--hz",
                "0",
            ],
            "invalid --hz value 0 (expected a positive integer)",
        ),
        (
            &["xml", "set-count", "--count", "abc"],
            "invalid --count value abc (expected a non-negative integer)",
        ),
        (
            &["xml", "set-count", "--count", "-1"],
            "invalid --count value -1 (expected a non-negative integer)",
        ),
    ];
    for (args, expected) in cases {
        let out = run_display(args, root.path(), data.path(), settings.path());
        let context = format!(
            "args={args:?} stdout={:?} stderr={:?}",
            stdout_text(&out),
            stderr_text(&out)
        );
        assert_eq!(exit_code(&out), Some(2), "{context}");
        assert!(stdout_text(&out).is_empty(), "{context}");
        let stderr = stderr_text(&out);
        assert!(stderr.contains("dx-app display:"), "{context}");
        assert!(stderr.contains(expected), "{context}");
        assert!(
            stderr.contains("Run dx-app display --help for usage."),
            "{context}"
        );
    }
    assert_eq!(
        fs::read(&path).expect("read settings after usage errors"),
        before
    );
    assert_eq!(settings.entries(), vec!["vdd_settings.xml".to_string()]);
    assert_untouched(&data, "xml invalid numeric options (data)");
}
