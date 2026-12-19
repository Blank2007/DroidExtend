//! End-to-end regression tests for `tools/vdd_install_cmd.bat`.
//!
//! Ported from the stage 4-10 Python suite `tests/test_vdd_install_cmd.py`.
//! Covers MINOR-01 (success needs the owned node to be started and healthy),
//! ADR-006 ownership and the GAP-03 automated fallback.
//!
//! Every test executes the real batch file with cmd.exe.  The external programs
//! it runs (pnputil, reg, certutil, nefcon, whoami, timeout) are replaced with
//! small .cmd stubs that come first on PATH and read their data from files in a
//! per-case fixture directory under `rust/target/xtask-fixtures/vdd-<case>`.
//! Nothing here needs elevation and nothing touches the real device tree, a
//! real display, the real registry or the certificate store.
//!
//! Run from the `rust/` directory:
//!
//!     cargo test -p xtask --test vdd_install_cmd

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HWID: &str = r"Root\MttVDD";
const DISPLAY_CLASS_GUID: &str = "{4d36e968-e325-11ce-bfc1-08002be10318}";
const OTHER_CLASS_GUID: &str = "{4d36e972-e325-11ce-bfc1-08002be10318}";

// First token values taken from tools/tmp/stage4-verify/logs/
// pnputil-display-properties.utf8.txt (a healthy node and the disabled node).
const DN_STARTED_CLEAN: &str = "0x0180200B (25174027)"; // DN_STARTED, DN_HAS_PROBLEM clear
const DN_STARTED_WITH_PROBLEM: &str = "0x01802409 (25175049)"; // DN_STARTED + DN_HAS_PROBLEM
const DN_CLEAN_NOT_STARTED: &str = "0x01802002 (25174018)"; // DN_STARTED clear, no problem bit
const DN_DISABLED: &str = "0x01802401 (25175041)"; // DN_HAS_PROBLEM, DN_STARTED clear
const PROBLEM_OK: &str = "0x00000000 (0)";
const PROBLEM_DISABLED: &str = "0x00000016 (22)";

const ROOT_KEY: &str = r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Enum\ROOT\DISPLAY\0001";

const DONE_MARKER: &str = "=== VDD install (cmd fallback) done ===";
const BAT_RELATIVE: &str = r"tools\vdd_install_cmd.bat";

// ---------------------------------------------------------------------------
// Stubs.  They only talk to files below the per-test fixture directory.
// ---------------------------------------------------------------------------

const STUB_WHOAMI: &str = r#"@echo off
>>"%FAKE_CALLS%" echo whoami %*
if not "%FAKE_ELEVATED%"=="0" echo Mandatory Label\High Mandatory Level    Label    S-1-16-12288
exit /b 0
"#;

const STUB_CERTUTIL: &str = r#"@echo off
>>"%FAKE_CALLS%" echo certutil %*
exit /b 0
"#;

const STUB_TIMEOUT: &str = r#"@echo off
>>"%FAKE_CALLS%" echo timeout %*
exit /b 0
"#;

const STUB_NEFCON: &str = r#"@echo off
>>"%FAKE_CALLS%" echo nefcon %*
if /i "%~1"=="install" exit /b %FAKE_NEF_INSTALL_RC%
exit /b %FAKE_NEF_REMOVE_RC%
"#;

const STUB_PNPUTIL: &str = r#"@echo off
>>"%FAKE_CALLS%" echo pnputil %*
set "FAKE_MODE=ids"
for %%A in (%*) do if /i "%%A"=="/properties" set "FAKE_MODE=props"
if "%FAKE_MODE%"=="props" goto :props
echo Microsoft PnP Utility
echo Instance ID: fake-deviceids-listing log-only
exit /b 0
:props
if defined FAKE_PNP_FILE type "%FAKE_PNP_FILE%"
exit /b %FAKE_PNP_RC%
"#;

const STUB_REG: &str = r#"@echo off
>>"%FAKE_CALLS%" echo reg %*
echo %* | findstr /i /c:"/s " >nul
if not errorlevel 1 goto :roots
echo %* | findstr /i /c:"ClassGUID" >nul
if not errorlevel 1 goto :classguid
echo %* | findstr /i /c:"ConfigFlags" >nul
if not errorlevel 1 goto :configflags
exit /b 1
:roots
type "%FAKE_REG_ROOT%"
exit /b %FAKE_REG_ROOT_RC%
:classguid
if not defined FAKE_REG_CLASS_GUID goto :missing
echo.
echo HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Enum\ROOT\DISPLAY\0001
echo     ClassGUID    REG_SZ    %FAKE_REG_CLASS_GUID%
echo.
exit /b 0
:configflags
if not "%FAKE_REG_CF_RC%"=="0" goto :missing
echo.
echo HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Enum\ROOT\DISPLAY\0001
echo     ConfigFlags    REG_DWORD    %FAKE_REG_CF_DATA%
echo.
exit /b 0
:missing
echo ERROR: The system was unable to find the specified registry key or value.
exit /b 1
"#;

const STUB_FILES: [(&str, &str); 5] = [
    ("whoami.cmd", STUB_WHOAMI),
    ("certutil.cmd", STUB_CERTUTIL),
    ("timeout.cmd", STUB_TIMEOUT),
    ("pnputil.cmd", STUB_PNPUTIL),
    ("reg.cmd", STUB_REG),
];

// ---------------------------------------------------------------------------
// Synthetic pnputil / reg fixtures (same layout as the real capture).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct PnpOpts<'a> {
    devnode: &'a str,
    problem: &'a str,
    status: &'a str,
    description: &'a str,
    compatible_ids: Option<&'a [&'a str]>,
    omit_state: bool,
    localized: bool,
}

impl Default for PnpOpts<'_> {
    fn default() -> Self {
        Self {
            devnode: DN_STARTED_CLEAN,
            problem: PROBLEM_OK,
            status: "Started",
            description: "MttVDD Device",
            compatible_ids: None,
            omit_state: false,
            localized: false,
        }
    }
}

/// One 'pnputil /enum-devices /properties' device block, as text.
fn pnp_block(instance: &str, hardware_ids: &[&str], opts: PnpOpts<'_>) -> String {
    let (lab_instance, lab_desc, lab_class) = if opts.localized {
        ("实例 ID:", "设备描述:", "类名:")
    } else {
        ("Instance ID:", "Device Description:", "Class Name:")
    };
    let (lab_guid, lab_status, lab_driver, lab_props) = if opts.localized {
        ("类 GUID:", "状态:", "驱动程序:", "属性:")
    } else {
        ("Class GUID:", "Status:", "Driver Name:", "Properties:")
    };
    let mut lines: Vec<String> = vec![
        format!("{lab_instance}                {instance}"),
        format!("{lab_desc}         {}", opts.description),
        format!("{lab_class}                 Display"),
        format!("{lab_guid}                 {DISPLAY_CLASS_GUID}"),
        format!("{lab_status}                     {}", opts.status),
        format!("{lab_driver}                oem42.inf"),
        lab_props.to_string(),
        "    DEVPKEY_Device_DeviceDesc [String]:".to_string(),
        format!("        {}", opts.description),
        "    DEVPKEY_Device_HardwareIds [String List]:".to_string(),
    ];
    lines.extend(hardware_ids.iter().map(|h| format!("        {h}")));
    lines.extend([
        "    DEVPKEY_Device_Class [String]:".to_string(),
        "        Display".to_string(),
    ]);
    if let Some(compatible) = opts.compatible_ids {
        lines.push("    DEVPKEY_Device_CompatibleIds [String List]:".to_string());
        lines.extend(compatible.iter().map(|c| format!("        {c}")));
    }
    lines.extend([
        "    DEVPKEY_Device_InstanceId [String]:".to_string(),
        format!("        {instance}"),
    ]);
    if !opts.omit_state {
        lines.extend([
            "    DEVPKEY_Device_DevNodeStatus [UINT32]:".to_string(),
            format!("        {}", opts.devnode),
            "    DEVPKEY_Device_ProblemCode [UINT32]:".to_string(),
            format!("        {}", opts.problem),
        ]);
    }
    lines.extend([
        "    DEVPKEY_Device_UpperFilters [String List]:".to_string(),
        "        IndirectKmd".to_string(),
        "    DEVPKEY_Device_Service [String]:".to_string(),
        "        WUDFRd".to_string(),
    ]);
    lines.join("\n")
}

fn pnp_output(blocks: &[String]) -> String {
    format!("Microsoft PnP Utility\n\n{}\n", blocks.join("\n\n"))
}

/// Text of 'reg query ... /s /v HardwareID'.
///
/// Each entry is (key, raw data of the REG_MULTI_SZ value).
fn registry_root(entries: &[(&str, &str)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (key, data) in entries {
        parts.push((*key).to_string());
        parts.push(format!("    HardwareID    REG_MULTI_SZ    {data}"));
    }
    format!("{}\n", parts.join("\n\n"))
}

fn settings_xml() -> String {
    [
        r#"<?xml version="1.0" encoding="utf-8"?>"#,
        "<SoftwareHdr>",
        "  <monitors>",
        "    <monitor>",
        "      <resolution>1920, 1080</resolution>",
        "      <g_refresh_rate>60</g_refresh_rate>",
        "      <g_refresh_rate>120</g_refresh_rate>",
        "    </monitor>",
        "  </monitors>",
        "</SoftwareHdr>",
        "",
    ]
    .join("\n")
}

// ---------------------------------------------------------------------------
// Paths and harness.
// ---------------------------------------------------------------------------

fn rust_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives under rust/")
        .to_path_buf()
}

fn repo_root() -> PathBuf {
    rust_root()
        .parent()
        .expect("rust/ lives under the repository root")
        .to_path_buf()
}

fn fixture_dir(case: &str) -> PathBuf {
    rust_root()
        .join("target")
        .join("xtask-fixtures")
        .join(format!("vdd-{case}"))
}

fn cmd_text(text: &str) -> Vec<u8> {
    text.replace('\n', "\r\n").into_bytes()
}

fn comspec() -> String {
    env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string())
}

fn system_root() -> String {
    env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string())
}

fn path_with_stub_bin(bin_dir: &Path) -> String {
    let root = system_root();
    let system32 = Path::new(&root).join("System32");
    format!("{};{};{root}", bin_dir.display(), system32.display())
}

fn pathext_with_cmd() -> String {
    let current = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT".to_string());
    if current.to_ascii_uppercase().contains(".CMD") {
        current
    } else {
        format!("{current};.CMD")
    }
}

/// A clean cmd.exe builder: the caller's environment without FAKE_* variables
/// and without PATH/PATHEXT/TEMP/TMP, which each test sets explicitly.
fn clean_command() -> Command {
    let mut command = Command::new(comspec());
    command.env_clear();
    for (key, value) in env::vars_os() {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("FAKE_")
            || matches!(upper.as_str(), "PATH" | "PATHEXT" | "TEMP" | "TMP")
        {
            continue;
        }
        command.env(&key, &value);
    }
    command
}

#[derive(Clone)]
struct RunOpts<'a> {
    pnp_text: &'a str,
    pnp_rc: i32,
    reg_root_text: &'a str,
    reg_root_rc: i32,
    reg_class_guid: &'a str,
    reg_cf_data: &'a str,
    reg_cf_rc: i32,
    nef_install_rc: i32,
    nef_remove_rc: i32,
    elevated: bool,
}

impl Default for RunOpts<'_> {
    fn default() -> Self {
        Self {
            pnp_text: "",
            pnp_rc: 0,
            reg_root_text: "",
            reg_root_rc: 1,
            reg_class_guid: DISPLAY_CLASS_GUID,
            reg_cf_data: "0x0",
            reg_cf_rc: 0,
            nef_install_rc: 0,
            nef_remove_rc: 0,
            elevated: true,
        }
    }
}

struct Outcome {
    rc: i32,
    log: String,
    calls: String,
    output: String,
}

impl Outcome {
    fn diagnostics(&self) -> String {
        format!(
            "--- log ---\n{}\n--- calls ---\n{}\n--- console ---\n{}",
            self.log, self.calls, self.output
        )
    }

    fn assert_rc(&self, expected: i32) {
        assert_eq!(self.rc, expected, "exit code\n{}", self.diagnostics());
    }

    fn assert_failed(&self, expected: i32) {
        self.assert_rc(expected);
        assert!(
            self.log.contains(&format!("failed, code {expected}")),
            "log should report failure code {expected}\n{}",
            self.diagnostics()
        );
        assert!(
            !self.log.contains(DONE_MARKER),
            "log must not contain the done marker\n{}",
            self.diagnostics()
        );
        assert!(
            !self.output.trim().is_empty(),
            "the script should print something on failure\n{}",
            self.diagnostics()
        );
    }

    fn log_has(&self, needle: &str) {
        assert!(
            self.log.contains(needle),
            "log should contain {needle:?}\n{}",
            self.diagnostics()
        );
    }

    fn log_lacks(&self, needle: &str) {
        assert!(
            !self.log.contains(needle),
            "log must not contain {needle:?}\n{}",
            self.diagnostics()
        );
    }

    fn output_has(&self, needle: &str) {
        assert!(
            self.output.contains(needle),
            "console output should contain {needle:?}\n{}",
            self.diagnostics()
        );
    }

    fn calls_have(&self, needle: &str) {
        assert!(
            self.calls.contains(needle),
            "calls should contain {needle:?}\n{}",
            self.diagnostics()
        );
    }

    fn calls_lack(&self, needle: &str) {
        assert!(
            !self.calls.contains(needle),
            "calls must not contain {needle:?}\n{}",
            self.diagnostics()
        );
    }

    fn calls_count(&self, needle: &str) -> usize {
        self.calls.matches(needle).count()
    }
}

fn read_lossy(path: &Path) -> String {
    if !path.exists() {
        return String::new();
    }
    let bytes =
        fs::read(path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn write_crlf(path: &Path, text: &str) {
    fs::write(path, cmd_text(text))
        .unwrap_or_else(|err| panic!("cannot write {}: {err}", path.display()));
}

fn run_case(case: &str, opts: RunOpts<'_>) -> Outcome {
    let base = fixture_dir(case);
    if base.exists() {
        fs::remove_dir_all(&base)
            .unwrap_or_else(|err| panic!("cannot clean {}: {err}", base.display()));
    }
    let bin_dir = base.join("bin");
    let src = base.join("src");
    let dest = base.join("dest");
    let local_temp = base.join("temp");
    for directory in [&bin_dir, &src, &local_temp] {
        fs::create_dir_all(directory)
            .unwrap_or_else(|err| panic!("cannot create {}: {err}", directory.display()));
    }
    for (filename, stub) in STUB_FILES {
        write_crlf(&bin_dir.join(filename), stub);
    }
    let nef = base.join("nefcon-stub.cmd");
    write_crlf(&nef, STUB_NEFCON);

    write_crlf(&src.join("MttVDD.inf"), "DriverVer = 01/01/2024,1.0.0.0\n");
    write_crlf(
        &src.join("mttvdd.cat"),
        "stub catalog - certutil is stubbed\n",
    );
    write_crlf(
        &src.join("signer.cer"),
        "stub signer - certutil is stubbed\n",
    );
    write_crlf(&src.join("vdd_settings.xml"), &settings_xml());

    let pnp_file = base.join("pnputil-properties.txt");
    fs::write(&pnp_file, opts.pnp_text)
        .unwrap_or_else(|err| panic!("cannot write {}: {err}", pnp_file.display()));
    let reg_root_file = base.join("reg-root.txt");
    fs::write(&reg_root_file, opts.reg_root_text)
        .unwrap_or_else(|err| panic!("cannot write {}: {err}", reg_root_file.display()));
    let calls = base.join("calls.log");
    let log = base.join("install.log");

    let mut command = clean_command();
    command
        .env("PATH", path_with_stub_bin(&bin_dir))
        .env("PATHEXT", pathext_with_cmd())
        .env("TEMP", &local_temp)
        .env("TMP", &local_temp)
        .env("FAKE_CALLS", &calls)
        .env("FAKE_ELEVATED", if opts.elevated { "1" } else { "0" })
        .env("FAKE_PNP_FILE", &pnp_file)
        .env("FAKE_PNP_RC", opts.pnp_rc.to_string())
        .env("FAKE_REG_ROOT", &reg_root_file)
        .env("FAKE_REG_ROOT_RC", opts.reg_root_rc.to_string())
        .env("FAKE_REG_CLASS_GUID", opts.reg_class_guid)
        .env("FAKE_REG_CF_DATA", opts.reg_cf_data)
        .env("FAKE_REG_CF_RC", opts.reg_cf_rc.to_string())
        .env("FAKE_NEF_INSTALL_RC", opts.nef_install_rc.to_string())
        .env("FAKE_NEF_REMOVE_RC", opts.nef_remove_rc.to_string())
        .arg("/d")
        .arg("/c")
        .arg(BAT_RELATIVE)
        .arg(&src)
        .arg(&nef)
        .arg(&dest)
        .arg(&log)
        .current_dir(repo_root())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = command
        .output()
        .unwrap_or_else(|err| panic!("cannot run {}: {err}", comspec()));
    let mut console = String::from_utf8_lossy(&output.stdout).into_owned();
    console.push_str(&String::from_utf8_lossy(&output.stderr));
    Outcome {
        rc: output.status.code().unwrap_or(-1),
        log: read_lossy(&log),
        calls: read_lossy(&calls),
        output: console,
    }
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

// -- sanity: the stubs really shadow the real tools --------------------------

#[test]
fn test_00_stubs_shadow_real_tools() {
    let base = fixture_dir("shadow");
    if base.exists() {
        fs::remove_dir_all(&base)
            .unwrap_or_else(|err| panic!("cannot clean {}: {err}", base.display()));
    }
    let bin_dir = base.join("bin");
    fs::create_dir_all(&bin_dir)
        .unwrap_or_else(|err| panic!("cannot create {}: {err}", bin_dir.display()));
    for (filename, stub) in STUB_FILES {
        write_crlf(&bin_dir.join(filename), stub);
    }
    let path_value = path_with_stub_bin(&bin_dir);
    let expected_prefix = bin_dir.to_string_lossy().to_lowercase();
    let temp = env::temp_dir();
    for tool in ["certutil", "pnputil", "reg", "whoami", "timeout"] {
        let mut command = clean_command();
        command
            .env("PATH", &path_value)
            .env("PATHEXT", pathext_with_cmd())
            .env("TEMP", &temp)
            .env("TMP", &temp)
            .arg("/d")
            .arg("/c")
            .arg("where")
            .arg(tool)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = command
            .output()
            .unwrap_or_else(|err| panic!("where {tool}: {err}"));
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let lines: Vec<&str> = text.lines().collect();
        assert!(!lines.is_empty(), "where {tool} printed nothing");
        assert!(
            lines[0].to_lowercase().starts_with(&expected_prefix),
            "real tool would have been used first: {}",
            lines[0]
        );
    }
}

// -- MINOR-01: owned node state is part of the verdict -----------------------

#[test]
fn test_owned_started_node_is_success() {
    let pnp = pnp_output(&[
        pnp_block(
            r"PCI\VEN_1002&DEV_164E\4&b799193&0&0041",
            &[r"PCI\VEN_1002&DEV_164E"],
            PnpOpts {
                description: "AMD Radeon(TM) Graphics",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0000",
            &[r"ROOT\DISPLAY\0000"],
            PnpOpts {
                description: "GameViewer Virtual Display",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0001",
            &[HWID],
            PnpOpts {
                devnode: DN_STARTED_CLEAN,
                problem: PROBLEM_OK,
                status: "Started",
                description: "Virtual Display Driver",
                ..PnpOpts::default()
            },
        ),
    ]);
    let res = run_case(
        "success",
        RunOpts {
            pnp_text: &pnp,
            reg_root_rc: 1,
            ..RunOpts::default()
        },
    );
    res.assert_rc(0);
    res.log_has(DONE_MARKER);
    res.log_lacks("failed, code");
    res.log_has("elevated = yes");
    res.log_has(r"owned PnP node is healthy: instance ROOT\DISPLAY\0001");
    res.log_has("owned PnP display node is started and healthy");
    res.log_has("nefcon exit code is 0");
    res.log_has("nefcon install exit = 0");
    res.calls_have("nefcon install ");
    res.calls_have("certutil -addstore -f TrustedPublisher");
    // a valid /properties list decides alone: no registry fallback here
    res.calls_lack("HardwareID");
    res.log_lacks("registry node state");
}

#[test]
fn test_owned_disabled_node_fails_even_when_nefcon_exits_zero() {
    // Shape of the real capture: our node is present but Disabled.
    let pnp = pnp_output(&[
        pnp_block(
            r"ROOT\DISPLAY\0000",
            &[r"ROOT\DISPLAY\0000"],
            PnpOpts {
                description: "GameViewer Virtual Display",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0001",
            &[HWID],
            PnpOpts {
                devnode: DN_DISABLED,
                problem: PROBLEM_DISABLED,
                status: "Disabled",
                description: "Virtual Display Driver",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0002",
            &[r"ROOT\DISPLAY\0002"],
            PnpOpts {
                description: "MuMu Virtual Display",
                ..PnpOpts::default()
            },
        ),
    ]);
    let res = run_case(
        "disabled",
        RunOpts {
            pnp_text: &pnp,
            nef_install_rc: 0,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has(r"owned PnP node is NOT healthy: instance ROOT\DISPLAY\0001");
    res.log_has("DN_STARTED is not set");
    res.log_has("DN_HAS_PROBLEM is set");
    res.log_has("problem code 22");
    res.log_has("Status label Disabled");
    res.log_has("owned display device exists but is NOT started/healthy - install not successful");
    res.log_lacks("owned PnP display node is started and healthy");
    // the reason is printed to the console too, not only hidden in the log
    res.output_has(r"ERROR: instance ROOT\DISPLAY\0001 is owned but not started/healthy");
    res.output_has("Status label Disabled");
}

/// name, status label, devnode, problem, expected exit code, expected reason
type NodeStateCase = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i32,
    Option<&'static str>,
);

#[test]
fn test_node_state_comes_from_devnode_and_problemcode_not_from_label() {
    let variants: [NodeStateCase; 5] = [
        // name, status label, devnode, problem, expected exit, expected reason
        (
            "label_lying_started_but_disabled_state",
            "Started",
            DN_DISABLED,
            PROBLEM_DISABLED,
            5,
            Some("DN_STARTED is not set"),
        ),
        (
            "started_bit_missing",
            "Started",
            DN_CLEAN_NOT_STARTED,
            PROBLEM_OK,
            5,
            Some("DN_STARTED is not set"),
        ),
        (
            "started_but_problem_bit",
            "Started",
            DN_STARTED_WITH_PROBLEM,
            PROBLEM_DISABLED,
            5,
            Some("DN_HAS_PROBLEM is set"),
        ),
        (
            "started_no_problem_bit_but_problemcode",
            "Started",
            DN_STARTED_CLEAN,
            "0x0000000A (10)",
            5,
            Some("problem code 10"),
        ),
        // the decision ignores the Status label: canonical values win
        (
            "unusual_label_but_healthy_state",
            "Unknown",
            DN_STARTED_CLEAN,
            PROBLEM_OK,
            0,
            None,
        ),
    ];
    for (name, status, devnode, problem, expected, reason) in variants {
        let pnp = pnp_output(&[pnp_block(
            r"ROOT\DISPLAY\0001",
            &[HWID],
            PnpOpts {
                devnode,
                problem,
                status,
                ..PnpOpts::default()
            },
        )]);
        let res = run_case(
            name,
            RunOpts {
                pnp_text: &pnp,
                ..RunOpts::default()
            },
        );
        if expected == 0 {
            res.assert_rc(0);
            res.log_has(DONE_MARKER);
        } else {
            res.assert_failed(5);
            res.log_has(reason.expect("failing variant needs a reason"));
            res.log_has("is NOT started/healthy - install not successful");
        }
    }
}

#[test]
fn test_owned_block_without_state_properties_fails() {
    // The old stage 4 fixtures only had the id (no DevNodeStatus / ProblemCode).
    let pnp = pnp_output(&[pnp_block(
        r"ROOT\DISPLAY\0001",
        &[HWID],
        PnpOpts {
            status: "Started",
            omit_state: true,
            ..PnpOpts::default()
        },
    )]);
    let res = run_case(
        "nostate",
        RunOpts {
            pnp_text: &pnp,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has(r"owned PnP node is NOT healthy: instance ROOT\DISPLAY\0001");
    res.log_has("DEVPKEY_Device_DevNodeStatus was not printed for this node");
    res.log_has("DEVPKEY_Device_ProblemCode was not printed for this node");
}

#[test]
fn test_other_block_state_is_not_borrowed() {
    // A healthy foreign block next to our unhealthy block must not help.
    let pnp = pnp_output(&[
        pnp_block(
            r"ROOT\DISPLAY\0000",
            &[r"ROOT\DISPLAY\0000"],
            PnpOpts {
                devnode: DN_STARTED_CLEAN,
                problem: PROBLEM_OK,
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0001",
            &[HWID],
            PnpOpts {
                devnode: DN_DISABLED,
                problem: PROBLEM_DISABLED,
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0002",
            &[r"ROOT\DISPLAY\0002"],
            PnpOpts {
                devnode: DN_STARTED_CLEAN,
                problem: PROBLEM_OK,
                ..PnpOpts::default()
            },
        ),
    ]);
    let res = run_case(
        "borrow",
        RunOpts {
            pnp_text: &pnp,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has(r"owned PnP node is NOT healthy: instance ROOT\DISPLAY\0001");
    res.log_lacks("owned PnP node is healthy:");
}

#[test]
fn test_healthy_owned_node_needs_nefcon_zero() {
    let pnp = pnp_output(&[pnp_block(r"ROOT\DISPLAY\0001", &[HWID], PnpOpts::default())]);
    let res = run_case(
        "nefrc",
        RunOpts {
            pnp_text: &pnp,
            nef_install_rc: 7,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has("nefcon install exit = 7");
    res.log_has(
        "owned display device is healthy but nefcon install exit = 7 - install not successful",
    );
    res.log_lacks(DONE_MARKER);
}

#[test]
fn test_ownership_is_case_insensitive_exact_value() {
    // ADR-006: full-string, case-insensitive comparison.
    for (name, hwid_line) in [("upper", r"ROOT\MTTVDD"), ("mixed", r"root\mtTvDd")] {
        let pnp = pnp_output(&[pnp_block(
            r"ROOT\DISPLAY\0001",
            &[hwid_line],
            PnpOpts::default(),
        )]);
        let case = format!("case-{name}");
        let res = run_case(
            &case,
            RunOpts {
                pnp_text: &pnp,
                ..RunOpts::default()
            },
        );
        res.assert_rc(0);
        res.log_has(DONE_MARKER);
    }
}

#[test]
fn test_owned_block_with_multiple_hardware_ids_including_exact_value() {
    let pnp = pnp_output(&[pnp_block(
        r"ROOT\DISPLAY\0001",
        &[r"ROOT\Other", HWID, r"ROOT\Third"],
        PnpOpts::default(),
    )]);
    let res = run_case(
        "multi-id",
        RunOpts {
            pnp_text: &pnp,
            ..RunOpts::default()
        },
    );
    res.assert_rc(0);
}

#[test]
fn test_localized_pnputil_labels_do_not_change_the_verdict() {
    let healthy = pnp_output(&[pnp_block(
        r"ROOT\DISPLAY\0001",
        &[HWID],
        PnpOpts {
            localized: true,
            status: "已启动",
            ..PnpOpts::default()
        },
    )]);
    let res = run_case(
        "localized-ok",
        RunOpts {
            pnp_text: &healthy,
            ..RunOpts::default()
        },
    );
    res.assert_rc(0);
    res.log_has(r"owned PnP node is healthy: instance ROOT\DISPLAY\0001");
    res.log_has(DONE_MARKER);

    let unhealthy = pnp_output(&[pnp_block(
        r"ROOT\DISPLAY\0001",
        &[HWID],
        PnpOpts {
            localized: true,
            devnode: DN_DISABLED,
            problem: PROBLEM_DISABLED,
            ..PnpOpts::default()
        },
    )]);
    let res = run_case(
        "localized-bad",
        RunOpts {
            pnp_text: &unhealthy,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has("DN_STARTED is not set");
    res.log_has("problem code 22");
}

// -- ADR-006: foreign devices / decoys never count ---------------------------

#[test]
fn test_foreign_and_decoy_devices_only_fail() {
    let compat = [HWID];
    let pnp = pnp_output(&[
        pnp_block(
            r"PCI\VEN_1002&DEV_164E\4&b799193&0&0041",
            &[r"PCI\VEN_1002&DEV_164E"],
            PnpOpts {
                description: "AMD Radeon(TM) Graphics",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0000",
            &[r"ROOT\DISPLAY\0000"],
            PnpOpts {
                description: "GameViewer Virtual Display",
                ..PnpOpts::default()
            },
        ),
        pnp_block(
            r"ROOT\DISPLAY\0002",
            &[r"ROOT\DISPLAY\0002"],
            PnpOpts {
                description: "MuMu Virtual Display",
                ..PnpOpts::default()
            },
        ),
        // a third-party display that calls itself "Virtual Display Driver"
        pnp_block(
            r"ROOT\DISPLAY\0003",
            &[r"ROOT\DISPLAY\0003"],
            PnpOpts {
                description: "Virtual Display Driver",
                ..PnpOpts::default()
            },
        ),
        // look-alike ids: suffix, prefix, child, doubled value, case-less text
        pnp_block(
            r"ROOT\DISPLAY\0004",
            &[r"Root\MttVDD-fake"],
            PnpOpts::default(),
        ),
        pnp_block(r"ROOT\DISPLAY\0005", &[r"Root\MttVDD2"], PnpOpts::default()),
        pnp_block(
            r"ROOT\DISPLAY\0006",
            &[r"Root\MttVDD\Child"],
            PnpOpts::default(),
        ),
        pnp_block(
            r"ROOT\DISPLAY\0007",
            &[r"Root\MttVDD, Root\OtherId"],
            PnpOpts::default(),
        ),
        pnp_block(
            r"ROOT\DISPLAY\0008",
            &[r"Other\Root\MttVDD"],
            PnpOpts::default(),
        ),
        // Root\MttVDD only in another property (CompatibleIds), not HardwareIds
        pnp_block(
            r"ROOT\DISPLAY\0009",
            &[r"ROOT\DISPLAY\0009"],
            PnpOpts {
                compatible_ids: Some(&compat),
                ..PnpOpts::default()
            },
        ),
    ]);
    let res = run_case(
        "decoys",
        RunOpts {
            pnp_text: &pnp,
            nef_install_rc: 0,
            ..RunOpts::default()
        },
    );
    res.assert_failed(4);
    res.log_has(r"no Display device with HardwareIds exactly Root\MttVDD was found after install");
    res.log_lacks("owned display device found");
    // the device list was readable: a stale registry key must not overrule it
    res.log_has("registry fallback not used for a valid list");
    res.calls_lack("HardwareID");
}

#[test]
fn test_valid_list_without_owner_does_not_use_registry_fallback() {
    let pnp = pnp_output(&[pnp_block(
        r"ROOT\DISPLAY\0000",
        &[r"ROOT\DISPLAY\0000"],
        PnpOpts {
            description: "GameViewer Virtual Display",
            ..PnpOpts::default()
        },
    )]);
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    let res = run_case(
        "valid-negative",
        RunOpts {
            pnp_text: &pnp,
            reg_root_text: &reg,
            reg_root_rc: 0,
            reg_class_guid: DISPLAY_CLASS_GUID,
            reg_cf_data: "0x0",
            ..RunOpts::default()
        },
    );
    res.assert_failed(4);
    res.log_has("registry fallback not used for a valid list");
    res.calls_lack("HardwareID");
    res.log_lacks("owned display device found");
}

// -- registry fallback: it must read the CURRENT node state ------------------

#[test]
fn test_registry_fallback_owned_enabled_succeeds_but_only_claims_enabled() {
    // pnputil is unavailable / unusable -> registry fallback.
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    let res = run_case(
        "reg-ok",
        RunOpts {
            pnp_text: "Microsoft PnP Utility\n",
            pnp_rc: 0,
            reg_root_text: &reg,
            reg_root_rc: 0,
            reg_cf_data: "0x0",
            nef_install_rc: 0,
            ..RunOpts::default()
        },
    );
    res.assert_rc(0);
    res.log_has(DONE_MARKER);
    res.log_has("checking registry HardwareID values");
    res.log_has(r"owned display device found in registry: HardwareID is exactly Root\MttVDD and ClassGUID is the Display class");
    res.calls_have("ConfigFlags");
    res.log_has("enabled per registry ConfigFlags");
    res.log_has("the registry has no runtime started state");
    res.log_lacks("owned PnP node is healthy");
    res.log_lacks("owned PnP display node is started and healthy");
    assert!(
        res.calls_count("reg query") >= 3,
        "expected at least three reg query calls\n{}",
        res.diagnostics()
    );
}

#[test]
fn test_registry_fallback_disabled_node_fails() {
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    let res = run_case(
        "reg-disabled",
        RunOpts {
            pnp_text: "Microsoft PnP Utility\n",
            reg_root_text: &reg,
            reg_root_rc: 0,
            reg_cf_data: "0x1",
            nef_install_rc: 0,
            ..RunOpts::default()
        },
    );
    res.assert_failed(5);
    res.log_has("owned display device found in registry");
    res.log_has("is NOT started/healthy - install not successful");
    let expected_state =
        format!("registry node state: registry node {ROOT_KEY} is disabled: ConfigFlags=0x1");
    res.log_has(&expected_state);
    let expected_console = format!("ERROR: registry node {ROOT_KEY} is disabled: ConfigFlags=0x1");
    res.output_has(&expected_console);
    res.log_lacks("enabled per registry ConfigFlags");
}

#[test]
fn test_registry_fallback_missing_or_unreadable_configflags_fails() {
    let variants: [(&str, i32, &str, &str); 2] = [
        (
            "missing",
            1,
            "0x0",
            "has no readable ConfigFlags value - enabled state cannot be confirmed",
        ),
        (
            "nonhex",
            0,
            "garbage",
            "has an unreadable ConfigFlags value: garbage",
        ),
    ];
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    for (name, cf_rc, cf_data, reason) in variants {
        let case = format!("reg-cf-{name}");
        let res = run_case(
            &case,
            RunOpts {
                pnp_text: "Microsoft PnP Utility\n",
                reg_root_text: &reg,
                reg_root_rc: 0,
                reg_cf_rc: cf_rc,
                reg_cf_data: cf_data,
                ..RunOpts::default()
            },
        );
        res.assert_failed(5);
        res.log_has(reason);
        res.log_has("is NOT started/healthy - install not successful");
    }
}

#[test]
fn test_registry_fallback_non_owned_nodes_fail() {
    let variants: [(&str, String, &str); 5] = [
        (
            "suffix",
            registry_root(&[(ROOT_KEY, r"Root\MttVDD-fake")]),
            DISPLAY_CLASS_GUID,
        ),
        (
            "child",
            registry_root(&[(ROOT_KEY, r"Root\MttVDD\Child")]),
            DISPLAY_CLASS_GUID,
        ),
        (
            "wrong-class",
            registry_root(&[(ROOT_KEY, HWID)]),
            OTHER_CLASS_GUID,
        ),
        // a multi-sz list with an extra value is not the exact HardwareID value
        (
            "extra-value",
            registry_root(&[(ROOT_KEY, r"Root\MttVDD Root\OtherId")]),
            DISPLAY_CLASS_GUID,
        ),
        // same value, but under a node of another class instead of Display
        (
            "wrong-class-and-id",
            registry_root(&[(ROOT_KEY, r"Root\MttVDD-fake")]),
            OTHER_CLASS_GUID,
        ),
    ];
    for (name, reg, class_guid) in &variants {
        let case = format!("reg-nonowned-{name}");
        let res = run_case(
            &case,
            RunOpts {
                pnp_text: "Microsoft PnP Utility\n",
                reg_root_text: reg,
                reg_root_rc: 0,
                reg_class_guid: class_guid,
                ..RunOpts::default()
            },
        );
        res.assert_failed(4);
        res.log_lacks("owned display device found");
    }
}

#[test]
fn test_failed_registry_query_is_not_evidence() {
    // reg prints a matching block but exits non-zero: output must be dropped.
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    let res = run_case(
        "reg-rc",
        RunOpts {
            pnp_text: "Microsoft PnP Utility\n",
            reg_root_text: &reg,
            reg_root_rc: 1,
            reg_cf_data: "0x0",
            ..RunOpts::default()
        },
    );
    res.assert_failed(4);
    res.log_has("registry HardwareID query exit = 1");
    res.log_has("registry HardwareID query failed - its output is not used");
    res.log_lacks("owned display device found");
}

#[test]
fn test_nonzero_pnputil_exit_discards_its_output() {
    // Even a perfect owned+healthy block is discarded when pnputil failed;
    // the registry is then consulted and (empty here) gives no owner.
    let pnp = pnp_output(&[pnp_block(r"ROOT\DISPLAY\0001", &[HWID], PnpOpts::default())]);
    let res = run_case(
        "pnp-rc",
        RunOpts {
            pnp_text: &pnp,
            pnp_rc: 5,
            reg_root_text: "",
            reg_root_rc: 0,
            ..RunOpts::default()
        },
    );
    res.assert_failed(4);
    res.log_has("pnputil properties exit = 5");
    res.log_has("checking registry HardwareID values");
    res.log_lacks("owned PnP node is healthy");
    res.log_lacks("owned display device found");
}

#[test]
fn test_registry_fallback_also_used_when_pnputil_exit_is_nonzero() {
    // Same as above, but the registry now shows the enabled node.
    let pnp = pnp_output(&[pnp_block(r"ROOT\DISPLAY\0001", &[HWID], PnpOpts::default())]);
    let reg = registry_root(&[(ROOT_KEY, HWID)]);
    let res = run_case(
        "pnp-rc-fallback",
        RunOpts {
            pnp_text: &pnp,
            pnp_rc: 5,
            reg_root_text: &reg,
            reg_root_rc: 0,
            reg_cf_data: "0x0",
            ..RunOpts::default()
        },
    );
    res.assert_rc(0);
    res.log_has("checking registry HardwareID values");
    res.log_has("enabled per registry ConfigFlags");
    res.log_lacks("owned PnP node is healthy");
}

// -- flow guards -------------------------------------------------------------

#[test]
fn test_not_elevated_exits_two_before_any_change() {
    let res = run_case(
        "notadmin",
        RunOpts {
            pnp_text: "",
            elevated: false,
            ..RunOpts::default()
        },
    );
    res.assert_failed(2);
    res.log_has("ERROR: not running as administrator");
    res.calls_have("whoami");
    res.calls_lack("nefcon");
    res.calls_lack("certutil");
    res.calls_lack("pnputil");
}
