//! Native build pipeline (stage 11).
//!
//! Builds the Android APK (aapt2, javac, D8, zipalign, apksigner), the Windows
//! executable (cargo build --release) and the Inno Setup installer without any
//! Python dependency. The dry-run plan lists inputs, programs and steps
//! without touching the filesystem.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const ANDROID_PACKAGE: &str = "com.droidextend";
const BUILD_TOOLS_DIR: &str = "tools/sdk/build-tools/34.0.0";
const ANDROID_JAR_PATH: &str = "tools/sdk/platforms/android-34/android.jar";
const R8_JAR_PATH: &str = "tools/sdk/build-tools/r8-9.5.23.jar";
const APK_OUTPUT: &str = "dist/DroidExtend.apk";
const INSTALLER_SCRIPT: &str = "tools/installer/DroidExtend.iss";

const APK_STAGES: [&str; 9] = [
    "jvm-tests",
    "aapt2-compile",
    "aapt2-link",
    "javac",
    "d8",
    "package-dex",
    "zipalign",
    "apksigner-sign",
    "apksigner-verify",
];

const UI_INPUTS: [&str; 8] = [
    "rust/xtask/src/build.rs",
    "rust/Cargo.toml",
    "rust/Cargo.lock",
    "rust/dx-app",
    "rust/dx-shell",
    "rust/dx-core",
    "rust/dx-engine-protocol",
    "DroidExtend.ico",
];

const ENGINE_INPUTS: [&str; 14] = [
    "rust/xtask/src/build.rs",
    "rust/Cargo.toml",
    "rust/Cargo.lock",
    "rust/dx-engine",
    "rust/dx-engine-protocol",
    "rust/dx-ipc",
    "rust/dx-core",
    "rust/dx-protocol",
    "rust/dx-device",
    "rust/dx-display",
    "rust/dx-media",
    "rust/dx-input",
    "rust/dx-session",
    "rust/dx-update",
];

const FIXED_JDK_CANDIDATES: [&str; 6] = [
    "C:\\Program Files\\Eclipse Adoptium\\jdk-17",
    "C:\\Program Files\\Eclipse Adoptium\\jdk-21",
    "C:\\Program Files\\Java\\jdk-17",
    "C:\\Program Files\\Java\\jdk-21",
    "C:\\Program Files\\Microsoft\\jdk-17.0.13.11-hotspot",
    "C:\\Program Files\\Android\\Android Studio\\jbr",
];

const JVM_SUITES: [(&str, [&str; 2]); 5] = [
    ("InputQueueTest", ["InputQueue.java", "InputQueueTest.java"]),
    ("TouchAuthTest", ["TouchAuth.java", "TouchAuthTest.java"]),
    ("TouchMathTest", ["TouchMath.java", "TouchMathTest.java"]),
    (
        "LanProtocolTest",
        ["LanProtocol.java", "LanProtocolTest.java"],
    ),
    (
        "UpdateThrottleTest",
        ["UpdateThrottle.java", "UpdateThrottleTest.java"],
    ),
];

/// Runs xtask build <target> [--dry-run] [--json].
pub(crate) fn cmd_build(args: &[String]) -> u8 {
    match crate::repo_root() {
        Ok(root) => run_build_args(&root, args),
        Err(err) => {
            eprintln!("xtask: {err}");
            2
        }
    }
}

/// Builds the requested targets (apk, ui, engine, installer or all) natively
/// for the release and auto-release pipelines. `exe` stays accepted as an
/// alias for `ui`. Prints progress; returns an error message on the first
/// failure.
pub(crate) fn build_targets(root: &Path, targets: &[&str]) -> Result<(), String> {
    let expanded = expand_targets(targets)?;
    for target in expanded {
        let step = build_step(root, target).ok_or_else(|| {
            format!("unknown build target '{target}' (expected apk, ui, engine, installer or all)")
        })?;
        validate_step_real(root, &step)?;
        build_one(root, target)?;
    }
    Ok(())
}

fn expand_targets(targets: &[&str]) -> Result<Vec<&'static str>, String> {
    let mut expanded = Vec::new();
    for target in targets {
        match *target {
            "apk" => expanded.push("apk"),
            "ui" | "exe" => expanded.push("ui"),
            "engine" => expanded.push("engine"),
            "installer" => expanded.push("installer"),
            "all" => {
                expanded.push("apk");
                expanded.push("ui");
                expanded.push("engine");
                expanded.push("installer");
            }
            other => {
                return Err(format!(
                    "unknown build target '{other}' (expected apk, ui, engine, installer or all)"
                ));
            }
        }
    }
    Ok(expanded)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BuildStep {
    target: &'static str,
    program: String,
    program_available: bool,
    args: Vec<String>,
    inputs: Vec<String>,
    note: &'static str,
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn apk_inputs(root: &Path, keystore: &Path) -> Vec<String> {
    let keystore_display = crate::path_for_report(root, keystore);
    vec![
        "android/AndroidManifest.xml".to_string(),
        "android/src".to_string(),
        "android/res".to_string(),
        "android/test".to_string(),
        keystore_display,
        "rust/xtask/src/build.rs".to_string(),
        format!("{BUILD_TOOLS_DIR}/aapt2.exe"),
        format!("{BUILD_TOOLS_DIR}/zipalign.exe"),
        format!("{BUILD_TOOLS_DIR}/apksigner.bat"),
        format!("{BUILD_TOOLS_DIR}/d8.bat"),
        R8_JAR_PATH.to_string(),
        ANDROID_JAR_PATH.to_string(),
    ]
}

fn installer_inputs(version: &str) -> Vec<String> {
    vec![
        INSTALLER_SCRIPT.to_string(),
        "tools/installer/ChineseSimplified.isl".to_string(),
        "dist".to_string(),
        "DroidExtend.ico".to_string(),
        "README.md".to_string(),
        "第三方组件许可.txt".to_string(),
        "LICENSE".to_string(),
        "tools/ffmpeg/bin/ffmpeg.exe".to_string(),
        "tools/native/DroidCapture.exe".to_string(),
        "tools/platform-tools/adb.exe".to_string(),
        "tools/platform-tools/AdbWinApi.dll".to_string(),
        "tools/platform-tools/AdbWinUsbApi.dll".to_string(),
        "tools/vdd_install.ps1".to_string(),
        "tools/vdd_install_cmd.bat".to_string(),
        "tools/vdd_signer.cer".to_string(),
        "tools/vdd_uninstall.ps1".to_string(),
        "tools/vdd_uninstall_cmd.bat".to_string(),
        "tools/vdd/nefcon/x64/nefconw.exe".to_string(),
        "tools/vdd/vdd25/VirtualDisplayDriver".to_string(),
        APK_OUTPUT.to_string(),
        "assets/donate/wechat.png".to_string(),
        "assets/donate/alipay.png".to_string(),
        "rust/xtask/src/build.rs".to_string(),
        format!("dist/dx-app-{version}.exe"),
        format!("dist/dx-engine-{version}.exe"),
    ]
}

fn build_step(root: &Path, target: &str) -> Option<BuildStep> {
    match target {
        "apk" => {
            let (program, available) = match find_jdk() {
                Ok(jdk) => match java_tool(&jdk, "javac") {
                    Ok(javac) => (crate::path_for_report(root, &javac), true),
                    Err(_) => ("javac".to_string(), false),
                },
                Err(_) => ("javac".to_string(), false),
            };
            let keystore = keystore_path(root);
            Some(BuildStep {
                target: "apk",
                program,
                program_available: available,
                args: strings(&APK_STAGES),
                inputs: apk_inputs(root, &keystore),
                note: "native Android build: JVM tests, aapt2 compile/link, javac, D8 (R8 9.5.23 jar or d8.bat fallback), ZIP classes*.dex, zipalign, apksigner -> dist/DroidExtend.apk",
            })
        }
        "ui" | "exe" => {
            let (program, available) = resolve_cargo();
            Some(BuildStep {
                target: "ui",
                program,
                program_available: available,
                args: strings(&["build", "-p", "dx-app", "--release", "--offline"]),
                inputs: strings(&UI_INPUTS),
                note: "cargo --release build of dx-app in rust/ -> dist/dx-app-<version>.exe (installed as DroidExtend.exe)",
            })
        }
        "engine" => {
            let (program, available) = resolve_cargo();
            Some(BuildStep {
                target: "engine",
                program,
                program_available: available,
                args: strings(&["build", "-p", "dx-engine", "--release", "--offline"]),
                inputs: strings(&ENGINE_INPUTS),
                note: "cargo --release build of dx-engine in rust/ -> dist/dx-engine-<version>.exe (installed as DroidExtend.Engine.exe)",
            })
        }
        "installer" => {
            let (program, available) = resolve_iscc();
            let version = workspace_version(root);
            Some(BuildStep {
                target: "installer",
                program,
                program_available: available,
                args: strings(&[INSTALLER_SCRIPT]),
                inputs: installer_inputs(&version),
                note: "Inno Setup 6 compile -> dist/DroidExtend-Setup-<version>.exe",
            })
        }
        _ => None,
    }
}

fn build_steps(root: &Path, target: &str) -> Option<Vec<BuildStep>> {
    match target {
        "all" => Some(vec![
            build_step(root, "apk")?,
            build_step(root, "ui")?,
            build_step(root, "engine")?,
            build_step(root, "installer")?,
        ]),
        other => build_step(root, other).map(|step| vec![step]),
    }
}

fn program_hint(target: &str) -> &'static str {
    match target {
        "apk" => "install a JDK 17+ or set JAVA_HOME",
        "ui" | "exe" | "engine" => "install the Rust toolchain or set CARGO",
        _ => "install Inno Setup 6 or set DX_ISCC",
    }
}

fn input_exists(root: &Path, input: &str) -> bool {
    crate::resolve_target(root, input).exists()
}

fn build_missing_inputs(root: &Path, steps: &[BuildStep]) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for step in steps {
        for input in &step.inputs {
            if !input_exists(root, input) {
                let marker = format!("{}:{input}", step.target);
                if !missing.contains(&marker) {
                    missing.push(marker);
                }
            }
        }
    }
    missing
}

fn render_build_plan_text(root: &Path, steps: &[BuildStep], dry_run: bool) -> String {
    let mut lines = Vec::new();
    for step in steps {
        let mode = if dry_run { "[dry-run]" } else { "[build]" };
        lines.push(format!("{mode} step {}: {}", step.target, step.program));
        if !step.program_available {
            lines.push(format!(
                "  error: program not found ({})",
                program_hint(step.target)
            ));
        }
        lines.push(format!("  args: {}", step.args.join(" ")));
        let missing = step
            .inputs
            .iter()
            .filter(|input| !input_exists(root, input))
            .count();
        lines.push(format!(
            "  inputs: {} checked, {missing} missing",
            step.inputs.len()
        ));
        for input in &step.inputs {
            let status = if input_exists(root, input) {
                "ok"
            } else {
                "MISSING"
            };
            lines.push(format!("    [{status}] {input}"));
        }
        lines.push(format!("  note: {}", step.note));
    }
    if dry_run {
        let programs = steps.iter().filter(|step| !step.program_available).count();
        let missing = build_missing_inputs(root, steps).len();
        lines.push(format!(
            "[dry-run] {programs} program(s) missing, {missing} input(s) missing; no files were written and no build command was executed"
        ));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn render_build_plan_json(root: &Path, steps: &[BuildStep], dry_run: bool) -> String {
    let mut out = String::new();
    out.push('{');
    out.push_str("\"command\":\"build\",");
    out.push_str(&format!("\"dry_run\":{dry_run},"));
    out.push_str(&format!(
        "\"root\":\"{}\",",
        crate::json_escape(&crate::display_rel_path(root))
    ));
    out.push_str("\"steps\":[");
    for (index, step) in steps.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str(&format!(
            "\"target\":\"{}\",",
            crate::json_escape(step.target)
        ));
        out.push_str(&format!(
            "\"program\":\"{}\",",
            crate::json_escape(&step.program)
        ));
        out.push_str(&format!(
            "\"program_available\":{},",
            step.program_available
        ));
        out.push_str("\"args\":[");
        let args: Vec<String> = step
            .args
            .iter()
            .map(|arg| format!("\"{}\"", crate::json_escape(arg)))
            .collect();
        out.push_str(&args.join(","));
        out.push_str("],\"inputs\":[");
        let inputs: Vec<String> = step
            .inputs
            .iter()
            .map(|input| {
                format!(
                    "{{\"path\":\"{}\",\"exists\":{}}}",
                    crate::json_escape(input),
                    input_exists(root, input)
                )
            })
            .collect();
        out.push_str(&inputs.join(","));
        out.push_str(&format!(
            "],\"note\":\"{}\"}}",
            crate::json_escape(step.note)
        ));
    }
    out.push_str("]}");
    out
}

fn validate_step_real(root: &Path, step: &BuildStep) -> Result<(), String> {
    let keystore = if step.target == "apk" {
        let path = keystore_path(root);
        let display = crate::path_for_report(root, &path);
        Some((path, display))
    } else {
        None
    };
    let mut missing = Vec::new();
    let mut keystore_missing = false;
    for input in &step.inputs {
        if input_exists(root, input) {
            continue;
        }
        if let Some((_, display)) = &keystore {
            if *display == *input {
                keystore_missing = true;
                continue;
            }
        }
        missing.push(format!("{}:{input}", step.target));
    }
    if !missing.is_empty() {
        return Err(format!("missing build inputs: {}", missing.join(", ")));
    }
    if let Some((path, _)) = &keystore {
        if keystore_missing || !path.is_file() {
            return Err(keystore_guard_message(path));
        }
    }
    if !step.program_available {
        return Err(format!("required program not found: {}", step.program));
    }
    Ok(())
}

fn run_build_args(root: &Path, args: &[String]) -> u8 {
    let mut target: Option<String> = None;
    let mut dry_run = false;
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--json" => json = true,
            other if other.starts_with('-') => {
                eprintln!("xtask: unknown build option '{other}'");
                return 2;
            }
            other => {
                if target.is_some() {
                    eprintln!(
                        "xtask: build takes exactly one target (apk, ui, engine, installer or all)"
                    );
                    return 2;
                }
                target = Some(other.to_string());
            }
        }
    }
    let Some(target) = target else {
        eprintln!("xtask: build requires a target: apk, ui, engine, installer or all");
        return 2;
    };
    let Some(steps) = build_steps(root, &target) else {
        eprintln!(
            "xtask: unknown build target '{target}' (expected apk, ui, engine, installer or all)"
        );
        return 2;
    };
    if dry_run {
        if json {
            println!("{}", render_build_plan_json(root, &steps, true));
        } else {
            print!("{}", render_build_plan_text(root, &steps, true));
        }
        let missing_programs: Vec<String> = steps
            .iter()
            .filter(|step| !step.program_available)
            .map(|step| step.program.clone())
            .collect();
        let missing_inputs = build_missing_inputs(root, &steps);
        if !missing_programs.is_empty() || !missing_inputs.is_empty() {
            if !json {
                for program in &missing_programs {
                    eprintln!("xtask: required program not found: {program}");
                }
                if !missing_inputs.is_empty() {
                    eprintln!(
                        "xtask: {} required input(s) missing: {}",
                        missing_inputs.len(),
                        missing_inputs.join(", ")
                    );
                }
            }
            return 1;
        }
        return 0;
    }
    if json {
        println!("{}", render_build_plan_json(root, &steps, false));
    }
    let expanded = expand_targets(&[target.as_str()]).unwrap_or_default();
    for step_target in expanded {
        let Some(step) = build_step(root, step_target) else {
            return 2;
        };
        if !json {
            print!(
                "{}",
                render_build_plan_text(root, std::slice::from_ref(&step), false)
            );
        }
        if let Err(err) = validate_step_real(root, &step) {
            eprintln!("xtask: {err}");
            return 2;
        }
        if let Err(err) = build_one(root, step_target) {
            eprintln!("xtask: {err}");
            return 1;
        }
    }
    0
}

fn build_one(root: &Path, target: &str) -> Result<(), String> {
    match target {
        "apk" => build_apk(root),
        "ui" | "exe" => build_ui(root),
        "engine" => build_engine(root),
        "installer" => build_installer(root),
        other => Err(format!(
            "unknown build target '{other}' (expected apk, ui, engine, installer or all)"
        )),
    }
}

// ---------------------------------------------------------------------------
// Program discovery
// ---------------------------------------------------------------------------

fn find_program(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.components().count() > 1 && direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        if !name.contains('.') {
            let with_ext = dir.join(format!("{name}.exe"));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
    }
    None
}

fn resolve_cargo() -> (String, bool) {
    let name = crate::cargo_binary();
    if Path::new(&name).is_file() {
        return (name, true);
    }
    match find_program(&name) {
        Some(path) => (path.to_string_lossy().into_owned(), true),
        None => (name, false),
    }
}

fn resolve_iscc() -> (String, bool) {
    let dx_iscc = env::var_os("DX_ISCC")
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned());
    let local = env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(|value| {
            PathBuf::from(value)
                .join("Programs")
                .join("Inno Setup 6")
                .join("ISCC.exe")
        });
    let program_files = [
        PathBuf::from("C:\\Program Files (x86)\\Inno Setup 6\\ISCC.exe"),
        PathBuf::from("C:\\Program Files\\Inno Setup 6\\ISCC.exe"),
    ];
    let on_path = find_program("ISCC");
    resolve_iscc_from(
        dx_iscc.as_deref(),
        local.as_deref(),
        &program_files,
        on_path.as_deref(),
    )
}

fn resolve_iscc_from(
    dx_iscc: Option<&str>,
    local: Option<&Path>,
    program_files: &[PathBuf],
    on_path: Option<&Path>,
) -> (String, bool) {
    if let Some(text) = dx_iscc {
        let available = Path::new(text).is_file() || find_program(text).is_some();
        return (text.to_string(), available);
    }
    if let Some(local) = local.filter(|path| path.is_file()) {
        return (local.to_string_lossy().into_owned(), true);
    }
    for candidate in program_files {
        if candidate.is_file() {
            return (candidate.to_string_lossy().into_owned(), true);
        }
    }
    match on_path {
        Some(path) => (path.to_string_lossy().into_owned(), true),
        None => ("ISCC.exe".to_string(), false),
    }
}

fn no_jdk_error() -> String {
    "no JDK found; set JAVA_HOME to a JDK 17+ install".to_string()
}

fn jdk_candidates(java_home: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(java_home) = java_home.filter(|path| !path.as_os_str().is_empty()) {
        out.push(java_home.to_path_buf());
    }
    if let Some(home) = home {
        let runtime = home
            .join("AppData")
            .join("Roaming")
            .join(".minecraft")
            .join("runtime");
        out.push(runtime.join("java-runtime-delta"));
        out.push(runtime.join("java-runtime-alpha"));
    }
    for fixed in FIXED_JDK_CANDIDATES {
        out.push(PathBuf::from(fixed));
    }
    out
}

fn has_javac(home: &Path) -> bool {
    home.join("bin").join("javac.exe").is_file()
}

fn jdk_home_from_javac(javac: &Path) -> Option<PathBuf> {
    let home = javac.parent()?.parent()?;
    if has_javac(home) {
        Some(home.to_path_buf())
    } else {
        None
    }
}

fn find_jdk_in(candidates: &[PathBuf], path_jdk: Option<&Path>) -> Option<PathBuf> {
    for candidate in candidates {
        if has_javac(candidate) {
            return Some(candidate.clone());
        }
    }
    path_jdk
        .filter(|home| has_javac(home))
        .map(Path::to_path_buf)
}

fn find_jdk() -> Result<PathBuf, String> {
    let java_home = env::var_os("JAVA_HOME").map(PathBuf::from);
    let home = env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from);
    let candidates = jdk_candidates(java_home.as_deref(), home.as_deref());
    let path_jdk = find_program("javac").and_then(|javac| jdk_home_from_javac(&javac));
    find_jdk_in(&candidates, path_jdk.as_deref()).ok_or_else(no_jdk_error)
}

fn java_tool(jdk: &Path, name: &str) -> Result<PathBuf, String> {
    for ext in [".exe", ".bat", ""] {
        let candidate = jdk.join("bin").join(format!("{name}{ext}"));
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!("{name} not found in {}", jdk.display()))
}

// ---------------------------------------------------------------------------
// Keystore
// ---------------------------------------------------------------------------

fn keystore_path(root: &Path) -> PathBuf {
    match env::var_os("DX_KEYSTORE") {
        Some(value) if !value.is_empty() => crate::resolve_target(root, &value.to_string_lossy()),
        _ => root.join("android").join("droidextend.keystore"),
    }
}

fn keystore_password() -> String {
    non_empty_env("DX_KS_PASS").unwrap_or_else(|| "droidextend".to_string())
}

fn keystore_alias() -> String {
    non_empty_env("DX_KS_ALIAS").unwrap_or_else(|| "droidextend".to_string())
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

fn keystore_guard_message(keystore: &Path) -> String {
    format!(
        "ERROR: signing keystore not found: {}\nDroidExtend no longer auto-generates a signing key (a new key would make future updates fail with INSTALL_FAILED_UPDATE_INCOMPATIBLE).\nProvide android/droidextend.keystore or set DX_KEYSTORE to an existing keystore (password/alias via DX_KS_PASS / DX_KS_ALIAS); see README / ADR-012 for CI configuration.  Use --debug for an unsigned build.",
        keystore.display()
    )
}

fn workspace_version(root: &Path) -> String {
    let manifest = root.join("rust").join("Cargo.toml");
    if let Ok(text) = fs::read_to_string(&manifest) {
        if let Some(version) = crate::parse_workspace_version(&text) {
            return version;
        }
    }
    dx_core::VERSION.to_string()
}

fn ui_output_path(root: &Path) -> PathBuf {
    root.join("dist")
        .join(format!("dx-app-{}.exe", workspace_version(root)))
}

fn engine_output_path(root: &Path) -> PathBuf {
    root.join("dist")
        .join(format!("dx-engine-{}.exe", workspace_version(root)))
}

fn installer_output_path(root: &Path) -> PathBuf {
    root.join("dist")
        .join(format!("DroidExtend-Setup-{}.exe", workspace_version(root)))
}

// ---------------------------------------------------------------------------
// Subprocess helpers
// ---------------------------------------------------------------------------

fn os(value: &str) -> OsString {
    OsString::from(value)
}

fn os_path(path: &Path) -> OsString {
    path.as_os_str().to_os_string()
}

#[cfg(windows)]
fn is_batch_file(program: &Path) -> bool {
    match program.extension().and_then(|ext| ext.to_str()) {
        Some(ext) => ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd"),
        None => false,
    }
}

#[cfg(windows)]
fn command_for(program: &Path, args: &[OsString]) -> Command {
    use std::os::windows::process::CommandExt as _;
    if is_batch_file(program) {
        let comspec = env::var_os("COMSPEC")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| OsString::from("cmd.exe"));
        let mut line = String::from("/D /S /C \"");
        line.push('"');
        line.push_str(&program.to_string_lossy());
        line.push('"');
        for arg in args {
            line.push_str(" \"");
            line.push_str(&arg.to_string_lossy());
            line.push('"');
        }
        line.push('"');
        let mut command = Command::new(comspec);
        command.raw_arg(line);
        return command;
    }
    let mut command = Command::new(program);
    command.args(args);
    command
}

#[cfg(not(windows))]
fn command_for(program: &Path, args: &[OsString]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

fn describe_command(program: &Path, args: &[OsString]) -> String {
    let mut tokens = vec![program.display().to_string()];
    tokens.extend(args.iter().map(|arg| arg.to_string_lossy().into_owned()));
    let shown: Vec<String> = tokens
        .iter()
        .take(6)
        .map(|token| {
            if token.contains(' ') {
                format!("\"{token}\"")
            } else {
                token.clone()
            }
        })
        .collect();
    let suffix = if tokens.len() > 6 { " ..." } else { "" };
    format!("  $ {}{suffix}", shown.join(" "))
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count > max_chars {
        text.chars().skip(count - max_chars).collect()
    } else {
        text.to_string()
    }
}

fn print_tail(bytes: &[u8], max_chars: usize) {
    println!("{}", tail_chars(&String::from_utf8_lossy(bytes), max_chars));
}

fn run_capture(
    root: &Path,
    program: &Path,
    args: &[OsString],
    java_home: Option<&Path>,
) -> Result<String, String> {
    println!("{}", describe_command(program, args));
    let mut command = command_for(program, args);
    command.current_dir(root);
    if let Some(java_home) = java_home {
        command.env("JAVA_HOME", java_home);
    }
    let output = command
        .output()
        .map_err(|err| format!("failed to run {}: {err}", program.display()))?;
    if !output.status.success() {
        let code = output.status.code().unwrap_or(1);
        print_tail(&output.stdout, 6000);
        print_tail(&output.stderr, 6000);
        return Err(format!("FAILED ({code}): {}", program.display()));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let trimmed = stderr.trim();
    if !trimmed.is_empty() {
        for line in trimmed.lines() {
            let lower = line.to_lowercase();
            if line.trim().is_empty() || lower.contains("warning") || lower.contains("note:") {
                continue;
            }
            println!("    {line}");
        }
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn remove_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|err| format!("cannot remove {}: {err}", dir.display()))?;
    }
    Ok(())
}

fn remove_file(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|err| format!("cannot remove {}: {err}", path.display()))?;
    }
    Ok(())
}

fn collect_files(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|err| format!("cannot read {}: {err}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_files(&path, extension, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
            out.push(path);
        }
    }
    Ok(())
}

fn count_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_files(&path);
        } else {
            count += 1;
        }
    }
    count
}

// ---------------------------------------------------------------------------
// Minimal ZIP reader/writer (CRC32 + stored/deflate) used to merge classes*.dex
// ---------------------------------------------------------------------------

struct ZipEntry {
    raw_name: Vec<u8>,
    method: u16,
    flags: u16,
    mod_time: u16,
    mod_date: u16,
    crc32: u32,
    uncompressed_size: u32,
    compressed_size: u32,
    data: Vec<u8>,
}

impl ZipEntry {
    fn name(&self) -> String {
        String::from_utf8_lossy(&self.raw_name).into_owned()
    }

    fn is_classes_dex(&self) -> bool {
        let name = self.name();
        name.starts_with("classes") && name.ends_with(".dex")
    }

    #[cfg(test)]
    fn bytes(&self) -> Result<Vec<u8>, String> {
        match self.method {
            0 => Ok(self.data.clone()),
            8 => {
                let out = miniz_oxide::inflate::decompress_to_vec(&self.data).map_err(|err| {
                    format!("cannot inflate ZIP entry '{}': {err:?}", self.name())
                })?;
                if out.len() != self.uncompressed_size as usize {
                    return Err(format!("ZIP entry '{}' size mismatch", self.name()));
                }
                Ok(out)
            }
            other => Err(format!(
                "unsupported ZIP compression method {other} for '{}'",
                self.name()
            )),
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, String> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| "truncated ZIP archive".to_string())?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| "truncated ZIP archive".to_string())?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn has_signature(data: &[u8], offset: usize, signature: [u8; 4]) -> bool {
    data.get(offset..offset + 4) == Some(signature.as_slice())
}

fn read_zip(data: &[u8]) -> Result<Vec<ZipEntry>, String> {
    if data.len() < 22 {
        return Err("not a ZIP archive: too short".to_string());
    }
    let min_eocd = data.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut eocd: Option<usize> = None;
    let mut pos = data.len() - 22;
    loop {
        if has_signature(data, pos, [0x50, 0x4b, 0x05, 0x06]) {
            let comment_len = usize::from(read_u16(data, pos + 20)?);
            if pos + 22 + comment_len == data.len() {
                eocd = Some(pos);
                break;
            }
        }
        if pos == min_eocd {
            break;
        }
        pos -= 1;
    }
    let eocd =
        eocd.ok_or_else(|| "not a ZIP archive: end of central directory not found".to_string())?;
    let total_entries = usize::from(read_u16(data, eocd + 10)?);
    let cd_size = read_u32(data, eocd + 12)? as usize;
    let cd_offset = read_u32(data, eocd + 16)? as usize;
    if total_entries == 0xFFFF || cd_offset == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
        return Err("ZIP64 archives are not supported".to_string());
    }
    let Some(cd_end) = cd_offset.checked_add(cd_size) else {
        return Err("not a ZIP archive: central directory out of bounds".to_string());
    };
    if cd_end > data.len() {
        return Err("not a ZIP archive: central directory out of bounds".to_string());
    }
    let mut entries = Vec::with_capacity(total_entries);
    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if !has_signature(data, pos, [0x50, 0x4b, 0x01, 0x02]) {
            return Err("not a ZIP archive: bad central directory signature".to_string());
        }
        let flags = read_u16(data, pos + 8)?;
        let method = read_u16(data, pos + 10)?;
        let mod_time = read_u16(data, pos + 12)?;
        let mod_date = read_u16(data, pos + 14)?;
        let crc = read_u32(data, pos + 16)?;
        let compressed_size = read_u32(data, pos + 20)?;
        let uncompressed_size = read_u32(data, pos + 24)?;
        let name_len = usize::from(read_u16(data, pos + 28)?);
        let extra_len = usize::from(read_u16(data, pos + 30)?);
        let comment_len = usize::from(read_u16(data, pos + 32)?);
        let local_offset = read_u32(data, pos + 42)? as usize;
        if compressed_size == 0xFFFF_FFFF
            || uncompressed_size == 0xFFFF_FFFF
            || local_offset == 0xFFFF_FFFF
        {
            return Err("ZIP64 archives are not supported".to_string());
        }
        let name_start = pos + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| "truncated ZIP archive".to_string())?;
        let raw_name = data
            .get(name_start..name_end)
            .ok_or_else(|| "truncated ZIP archive".to_string())?
            .to_vec();
        if !has_signature(data, local_offset, [0x50, 0x4b, 0x03, 0x04]) {
            return Err("not a ZIP archive: bad local header signature".to_string());
        }
        let local_name_len = usize::from(read_u16(data, local_offset + 26)?);
        let local_extra_len = usize::from(read_u16(data, local_offset + 28)?);
        let data_start = local_offset + 30 + local_name_len + local_extra_len;
        let data_end = data_start
            .checked_add(compressed_size as usize)
            .ok_or_else(|| "truncated ZIP archive".to_string())?;
        let payload = data
            .get(data_start..data_end)
            .ok_or_else(|| "truncated ZIP archive".to_string())?
            .to_vec();
        entries.push(ZipEntry {
            raw_name,
            method,
            flags,
            mod_time,
            mod_date,
            crc32: crc,
            uncompressed_size,
            compressed_size,
            data: payload,
        });
        pos = name_end
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .ok_or_else(|| "truncated ZIP archive".to_string())?;
    }
    Ok(entries)
}

fn write_zip(entries: &[ZipEntry]) -> Result<Vec<u8>, String> {
    if entries.len() > usize::from(u16::MAX) {
        return Err("too many ZIP entries".to_string());
    }
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<u32> = Vec::with_capacity(entries.len());
    for entry in entries {
        let offset =
            u32::try_from(out.len()).map_err(|_| "ZIP archive is too large".to_string())?;
        let name_len = u16::try_from(entry.raw_name.len())
            .map_err(|_| format!("ZIP entry name too long: {}", entry.name()))?;
        let csize = u32::try_from(entry.data.len())
            .map_err(|_| format!("ZIP entry too large: {}", entry.name()))?;
        if csize != entry.compressed_size {
            return Err(format!(
                "ZIP entry compressed size mismatch: {}",
                entry.name()
            ));
        }
        if entry.method == 0 && csize != entry.uncompressed_size {
            return Err(format!("stored ZIP entry size mismatch: {}", entry.name()));
        }
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&entry.flags.to_le_bytes());
        out.extend_from_slice(&entry.method.to_le_bytes());
        out.extend_from_slice(&entry.mod_time.to_le_bytes());
        out.extend_from_slice(&entry.mod_date.to_le_bytes());
        out.extend_from_slice(&entry.crc32.to_le_bytes());
        out.extend_from_slice(&csize.to_le_bytes());
        out.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&entry.raw_name);
        out.extend_from_slice(&entry.data);
        offsets.push(offset);
    }
    let cd_offset = u32::try_from(out.len()).map_err(|_| "ZIP archive is too large".to_string())?;
    for (entry, offset) in entries.iter().zip(offsets.iter()) {
        let name_len = u16::try_from(entry.raw_name.len())
            .map_err(|_| format!("ZIP entry name too long: {}", entry.name()))?;
        let csize = u32::try_from(entry.data.len())
            .map_err(|_| format!("ZIP entry too large: {}", entry.name()))?;
        out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&entry.flags.to_le_bytes());
        out.extend_from_slice(&entry.method.to_le_bytes());
        out.extend_from_slice(&entry.mod_time.to_le_bytes());
        out.extend_from_slice(&entry.mod_date.to_le_bytes());
        out.extend_from_slice(&entry.crc32.to_le_bytes());
        out.extend_from_slice(&csize.to_le_bytes());
        out.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&entry.raw_name);
    }
    let cd_size = u32::try_from(out.len() - cd_offset as usize)
        .map_err(|_| "ZIP archive is too large".to_string())?;
    let count = entries.len() as u16;
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

fn package_apk(base_apk: &[u8], dexes: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let base_entries = read_zip(base_apk)?;
    let mut entries: Vec<ZipEntry> = Vec::new();
    for entry in base_entries {
        if entry.is_classes_dex() {
            continue;
        }
        let flags = entry.flags & 0x0800;
        entries.push(ZipEntry { flags, ..entry });
    }
    for (name, bytes) in dexes {
        let compressed = miniz_oxide::deflate::compress_to_vec(bytes, 6);
        let size = u32::try_from(bytes.len())
            .map_err(|_| format!("{name} is too large for a ZIP entry"))?;
        let csize = u32::try_from(compressed.len())
            .map_err(|_| format!("{name} is too large for a ZIP entry"))?;
        entries.push(ZipEntry {
            raw_name: name.as_bytes().to_vec(),
            method: 8,
            flags: 0x0800,
            mod_time: 0,
            mod_date: 0x0021,
            crc32: crc32(bytes),
            uncompressed_size: size,
            compressed_size: csize,
            data: compressed,
        });
    }
    write_zip(&entries)
}

// ---------------------------------------------------------------------------
// APK build
// ---------------------------------------------------------------------------

fn run_jvm_tests(
    root: &Path,
    android_dir: &Path,
    build_dir: &Path,
    jdk: &Path,
    javac: &Path,
    java: &Path,
) -> Result<(), String> {
    let out = build_dir.join("jvmtest");
    remove_dir(&out)?;
    fs::create_dir_all(&out).map_err(|err| format!("cannot create {}: {err}", out.display()))?;
    let src_dir = android_dir.join("src").join("com").join("droidextend");
    let test_dir = android_dir.join("test");
    for (name, files) in JVM_SUITES {
        let mut srcs: Vec<OsString> = Vec::new();
        for file in files {
            let base = if file.ends_with("Test.java") {
                &test_dir
            } else {
                &src_dir
            };
            srcs.push(os_path(&base.join(file)));
        }
        let mut args: Vec<OsString> = vec![
            os("-encoding"),
            os("UTF-8"),
            os("-nowarn"),
            os("-d"),
            os_path(&out),
        ];
        args.extend(srcs);
        run_capture(root, javac, &args, Some(jdk))?;
        let run_args = vec![
            os("-ea"),
            os("-cp"),
            os_path(&out),
            OsString::from(format!("{ANDROID_PACKAGE}.{name}")),
        ];
        let stdout = run_capture(root, java, &run_args, Some(jdk))?;
        println!("    {name}: {}", stdout.trim());
    }
    Ok(())
}

fn build_apk(root: &Path) -> Result<(), String> {
    let started = Instant::now();
    let jdk = find_jdk()?;
    let javac = java_tool(&jdk, "javac")?;
    let java = java_tool(&jdk, "java")?;
    let android_dir = root.join("android");
    let build_dir = android_dir.join("build");
    let dist = root.join("dist");
    fs::create_dir_all(&build_dir)
        .map_err(|err| format!("cannot create {}: {err}", build_dir.display()))?;
    fs::create_dir_all(&dist).map_err(|err| format!("cannot create {}: {err}", dist.display()))?;

    let build_tools = root.join(BUILD_TOOLS_DIR);
    let android_jar = root.join(ANDROID_JAR_PATH);
    let r8_jar = root.join(R8_JAR_PATH);
    let aapt2 = build_tools.join("aapt2.exe");
    let zipalign = build_tools.join("zipalign.exe");
    let apksigner = build_tools.join("apksigner.bat");
    let d8_bat = build_tools.join("d8.bat");

    println!("\n[0/7] jvm tests");
    run_jvm_tests(root, &android_dir, &build_dir, &jdk, &javac, &java)?;

    let mut srcs: Vec<PathBuf> = Vec::new();
    collect_files(&android_dir.join("src"), "java", &mut srcs)?;
    srcs.sort();
    println!("source files: {}", srcs.len());

    println!("\n[1/7] aapt2 compile");
    let res_dir = android_dir.join("res");
    let res_zip = build_dir.join("res.zip");
    let mut res_args: Vec<OsString> = Vec::new();
    if res_dir.is_dir() {
        remove_file(&res_zip)?;
        let args = vec![
            os("compile"),
            os("--dir"),
            os_path(&res_dir),
            os("-o"),
            os_path(&res_zip),
        ];
        run_capture(root, &aapt2, &args, Some(&jdk))?;
        res_args.push(os_path(&res_zip));
        let count = count_files(&res_dir);
        let size = fs::metadata(&res_zip).map(|meta| meta.len()).unwrap_or(0);
        println!(
            "    compiled {count} resource files -> {:.1} KB",
            size as f64 / 1024.0
        );
    } else {
        println!("    no res/ directory, building without resources");
    }

    println!("\n[2/7] aapt2 link");
    let base_apk = build_dir.join("base.apk");
    let gen_dir = build_dir.join("gen");
    remove_dir(&gen_dir)?;
    fs::create_dir_all(&gen_dir)
        .map_err(|err| format!("cannot create {}: {err}", gen_dir.display()))?;
    let mut link_args: Vec<OsString> = vec![
        os("link"),
        os("-o"),
        os_path(&base_apk),
        os("-I"),
        os_path(&android_jar),
        os("--manifest"),
        os_path(&android_dir.join("AndroidManifest.xml")),
        os("--min-sdk-version"),
        os("21"),
        os("--target-sdk-version"),
        os("34"),
        os("--java"),
        os_path(&gen_dir),
        os("--no-version-vectors"),
    ];
    link_args.extend(res_args);
    run_capture(root, &aapt2, &link_args, Some(&jdk))?;
    let mut generated: Vec<PathBuf> = Vec::new();
    collect_files(&gen_dir, "java", &mut generated)?;
    generated.sort();
    let r_java_count = generated
        .iter()
        .filter(|path| path.file_name() == Some(std::ffi::OsStr::new("R.java")))
        .count();
    srcs.extend(generated);
    println!("    generated {r_java_count} R.java");

    println!("\n[3/7] javac");
    let classes = build_dir.join("classes");
    // Start from an empty directory: javac only writes the classes of the files
    // it is given, so a deleted or renamed source would otherwise leave its old
    // .class behind and D8 would pack it into the dex.
    remove_dir(&classes)?;
    fs::create_dir_all(&classes)
        .map_err(|err| format!("cannot create {}: {err}", classes.display()))?;
    let mut javac_args: Vec<OsString> = vec![
        os("-encoding"),
        os("UTF-8"),
        os("-nowarn"),
        os("-source"),
        os("8"),
        os("-target"),
        os("8"),
        os("-bootclasspath"),
        os_path(&android_jar),
        os("-d"),
        os_path(&classes),
    ];
    javac_args.extend(srcs.iter().map(|path| os_path(path)));
    run_capture(root, &javac, &javac_args, Some(&jdk))?;

    println!("\n[4/7] d8 (R8 9.5.23)");
    let mut classfiles: Vec<PathBuf> = Vec::new();
    collect_files(&classes, "class", &mut classfiles)?;
    classfiles.sort();
    if classfiles.is_empty() {
        return Err("no .class files were produced by javac".to_string());
    }
    let dex_dir = build_dir.join("dex");
    remove_dir(&dex_dir)?;
    fs::create_dir_all(&dex_dir)
        .map_err(|err| format!("cannot create {}: {err}", dex_dir.display()))?;
    let mut d8_tail: Vec<OsString> = vec![
        os("--release"),
        os("--min-api"),
        os("21"),
        os("--lib"),
        os_path(&android_jar),
        os("--output"),
        os_path(&dex_dir),
    ];
    d8_tail.extend(classfiles.iter().map(|path| os_path(path)));
    if r8_jar.is_file() {
        let mut args: Vec<OsString> =
            vec![os("-cp"), os_path(&r8_jar), os("com.android.tools.r8.D8")];
        args.extend(d8_tail);
        run_capture(root, &java, &args, Some(&jdk))?;
    } else {
        run_capture(root, &d8_bat, &d8_tail, Some(&jdk))?;
    }

    println!("\n[5/7] packaging classes.dex");
    let unsigned = build_dir.join("unsigned.apk");
    remove_file(&unsigned)?;
    let base_bytes =
        fs::read(&base_apk).map_err(|err| format!("cannot read {}: {err}", base_apk.display()))?;
    let mut dex_names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&dex_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".dex") {
                dex_names.push(name);
            }
        }
    }
    dex_names.sort();
    if dex_names.is_empty() {
        return Err(format!(
            "D8 produced no .dex files in {}",
            dex_dir.display()
        ));
    }
    let mut dexes: Vec<(String, Vec<u8>)> = Vec::new();
    for name in &dex_names {
        let path = dex_dir.join(name);
        let bytes =
            fs::read(&path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        dexes.push((name.clone(), bytes));
    }
    let packaged = package_apk(&base_bytes, &dexes)?;
    fs::write(&unsigned, &packaged)
        .map_err(|err| format!("cannot write {}: {err}", unsigned.display()))?;
    println!(
        "    dex files: {}  ->  {:.1} KB",
        dex_names.join(","),
        packaged.len() as f64 / 1024.0
    );

    println!("\n[6/7] zipalign");
    let aligned = build_dir.join("aligned.apk");
    remove_file(&aligned)?;
    let align_args = vec![
        os("-f"),
        os("-p"),
        os("4"),
        os_path(&unsigned),
        os_path(&aligned),
    ];
    run_capture(root, &zipalign, &align_args, Some(&jdk))?;

    println!("\n[7/7] sign");
    let keystore = keystore_path(root);
    if !keystore.is_file() {
        return Err(keystore_guard_message(&keystore));
    }
    let password = keystore_password();
    let alias = keystore_alias();
    let out = root.join(APK_OUTPUT);
    remove_file(&out)?;
    let sign_args = vec![
        os("sign"),
        os("--ks"),
        os_path(&keystore),
        os("--ks-pass"),
        OsString::from(format!("pass:{password}")),
        os("--key-pass"),
        OsString::from(format!("pass:{password}")),
        os("--ks-key-alias"),
        OsString::from(alias),
        os("--v1-signing-enabled"),
        os("true"),
        os("--v2-signing-enabled"),
        os("true"),
        os("--min-sdk-version"),
        os("21"),
        os("--out"),
        os_path(&out),
        os_path(&aligned),
    ];
    run_capture(root, &apksigner, &sign_args, Some(&jdk))?;
    println!("\n    verify:");
    let verify_args = vec![os("verify"), os("--print-certs"), os("-v"), os_path(&out)];
    let verify = run_capture(root, &apksigner, &verify_args, Some(&jdk))?;
    println!("{verify}");
    let bytes = fs::read(&out).map_err(|err| format!("cannot read {}: {err}", out.display()))?;
    println!(
        "\nAPK -> {}  ({:.2} MB, {:.1}s total)",
        crate::path_for_report(root, &out),
        bytes.len() as f64 / 1_000_000.0,
        started.elapsed().as_secs_f64()
    );
    println!(
        "    {} bytes  sha256 {}",
        bytes.len(),
        crate::sha256_hex(&bytes)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// EXE build
// ---------------------------------------------------------------------------

/// Builds the UI executable (`dx-app` → `dist/dx-app-<version>.exe`).
fn build_ui(root: &Path) -> Result<(), String> {
    build_rust_binary(root, "dx-app", "dx-app.exe", &ui_output_path(root))
}

/// Builds the Engine executable (`dx-engine` → `dist/dx-engine-<version>.exe`).
fn build_engine(root: &Path) -> Result<(), String> {
    build_rust_binary(
        root,
        "dx-engine",
        "dx-engine.exe",
        &engine_output_path(root),
    )
}

/// Shared cargo release build + copy into `dist/` for both executables.
fn build_rust_binary(
    root: &Path,
    crate_name: &str,
    artifact: &str,
    destination: &Path,
) -> Result<(), String> {
    let (cargo, available) = resolve_cargo();
    if !available {
        return Err(format!("required program not found: {cargo}"));
    }
    let rust_dir = root.join("rust");
    println!("  building {artifact} (cargo build -p {crate_name} --release --offline) ...");
    println!("  $ {cargo} build -p {crate_name} --release --offline");
    let mut command = Command::new(&cargo);
    command
        .args(["build", "-p", crate_name, "--release", "--offline"])
        .current_dir(&rust_dir);
    // Let `dx-core/build.rs` stamp the built binaries with this commit even
    // when `git` is not on PATH (for example when GIT_EXE points at it).
    if let Some(commit) = crate::git_commit(root) {
        command.env("DX_BUILD_COMMIT", &commit[..commit.len().min(12)]);
    }
    let status = command
        .status()
        .map_err(|err| format!("failed to run {cargo}: {err}"))?;
    if !status.success() {
        return Err(format!(
            "cargo build -p {crate_name} --release --offline failed (exit code {})",
            status.code().unwrap_or(1)
        ));
    }
    let target_dir = match env::var_os("CARGO_TARGET_DIR").filter(|value| !value.is_empty()) {
        Some(value) => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                rust_dir.join(path)
            }
        }
        None => rust_dir.join("target"),
    };
    let source = target_dir.join("release").join(artifact);
    if !source.is_file() {
        return Err(format!("missing cargo artifact: {}", source.display()));
    }
    let dist = root.join("dist");
    fs::create_dir_all(&dist).map_err(|err| format!("cannot create {}: {err}", dist.display()))?;
    let bytes =
        fs::read(&source).map_err(|err| format!("cannot read {}: {err}", source.display()))?;
    fs::write(destination, &bytes)
        .map_err(|err| format!("cannot write {}: {err}", destination.display()))?;
    println!(
        "  -> {} ({} bytes)",
        crate::path_for_report(root, destination),
        bytes.len()
    );
    println!("     sha256 {}", crate::sha256_hex(&bytes));
    Ok(())
}

// ---------------------------------------------------------------------------
// Installer build
// ---------------------------------------------------------------------------

fn build_installer(root: &Path) -> Result<(), String> {
    let (iscc, available) = resolve_iscc();
    if !available {
        return Err(
            "Inno Setup compiler (ISCC.exe) not found; install Inno Setup 6 or set DX_ISCC"
                .to_string(),
        );
    }
    println!("  building the installer (Inno Setup) ...");
    println!("  $ {iscc} {INSTALLER_SCRIPT}");
    let mut command = Command::new(&iscc);
    command.arg(INSTALLER_SCRIPT).current_dir(root);
    let output = command
        .output()
        .map_err(|err| format!("failed to run {iscc}: {err}"))?;
    let expected = installer_output_path(root);
    if !output.status.success() || !expected.is_file() {
        let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
        combined.push_str(&String::from_utf8_lossy(&output.stderr));
        println!("{}", tail_chars(&combined, 3000));
        return Err(format!("ISCC build failed: {}", expected.display()));
    }
    let bytes =
        fs::read(&expected).map_err(|err| format!("cannot read {}: {err}", expected.display()))?;
    println!(
        "  -> {} ({} bytes)",
        crate::path_for_report(root, &expected),
        bytes.len()
    );
    println!("     sha256 {}", crate::sha256_hex(&bytes));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root(name: &str) -> PathBuf {
        let base = crate::workspace_root().expect("workspace root");
        let dir = base.join("target").join("xtask-build-fixtures").join(name);
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("clean fixture");
        }
        fs::create_dir_all(&dir).expect("create fixture");
        dir
    }

    fn write_fixture(root: &Path, rel: &str, content: &[u8]) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("fixture parent");
        }
        fs::write(&path, content).expect("write fixture");
    }

    fn touch(root: &Path, rel: &str) {
        write_fixture(root, rel, b"");
    }

    fn build_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn snapshot(root: &Path) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        collect_snapshot(root, root, &mut out);
        out.sort();
        out
    }

    fn collect_snapshot(base: &Path, dir: &Path, out: &mut Vec<(String, u64)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = crate::display_rel_path(path.strip_prefix(base).unwrap_or(&path));
            if path.is_dir() {
                out.push((format!("{rel}/"), 0));
                collect_snapshot(base, &path, out);
            } else {
                let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                out.push((rel, size));
            }
        }
    }

    #[test]
    fn crc32_matches_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"hello"), 0x3610_A686);
    }

    fn zip_entry(name: &str, data: &[u8], method: u16) -> ZipEntry {
        let stored = match method {
            0 => data.to_vec(),
            8 => miniz_oxide::deflate::compress_to_vec(data, 6),
            _ => data.to_vec(),
        };
        ZipEntry {
            raw_name: name.as_bytes().to_vec(),
            method,
            flags: 0,
            mod_time: 0,
            mod_date: 0x0021,
            crc32: crc32(data),
            uncompressed_size: data.len() as u32,
            compressed_size: stored.len() as u32,
            data: stored,
        }
    }

    #[test]
    fn zip_roundtrip_and_package_apk() {
        let base_entries = vec![
            zip_entry("AndroidManifest.xml", b"<manifest/>", 8),
            zip_entry("resources.arsc", b"arsc-bytes", 0),
            zip_entry("classes.dex", b"stale-dex", 8),
            zip_entry("res/raw/keep.bin", b"keep-me", 0),
        ];
        let base = write_zip(&base_entries).expect("write base zip");
        let parsed = read_zip(&base).expect("read base zip");
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].name(), "AndroidManifest.xml");
        assert_eq!(parsed[0].method, 8);
        assert_eq!(parsed[0].bytes().expect("inflate"), b"<manifest/>".to_vec());
        assert_eq!(parsed[1].method, 0);
        assert_eq!(parsed[1].bytes().expect("stored"), b"arsc-bytes".to_vec());
        assert_eq!(parsed[2].bytes().expect("inflate"), b"stale-dex".to_vec());

        let fresh = b"fresh-dex".repeat(50);
        let packaged = package_apk(
            &base,
            &[
                ("classes.dex".to_string(), fresh.clone()),
                ("classes2.dex".to_string(), b"second-dex".to_vec()),
            ],
        )
        .expect("package apk");
        let entries = read_zip(&packaged).expect("read packaged apk");
        let names: Vec<String> = entries.iter().map(ZipEntry::name).collect();
        assert_eq!(
            names,
            vec![
                "AndroidManifest.xml",
                "resources.arsc",
                "res/raw/keep.bin",
                "classes.dex",
                "classes2.dex"
            ]
        );
        assert_eq!(
            entries[0].bytes().expect("inflate"),
            b"<manifest/>".to_vec()
        );
        assert_eq!(entries[0].method, 8);
        assert_eq!(entries[1].method, 0);
        assert_eq!(entries[1].bytes().expect("stored"), b"arsc-bytes".to_vec());
        assert_eq!(entries[3].bytes().expect("inflate"), fresh);
        assert_eq!(entries[3].method, 8);
        assert_eq!(entries[3].flags, 0x0800);
        assert_eq!(entries[3].crc32, crc32(&fresh));
        assert_eq!(entries[4].bytes().expect("inflate"), b"second-dex".to_vec());
    }

    #[test]
    fn zip_rejects_invalid_and_unsupported_entries() {
        assert!(read_zip(&[]).is_err());
        assert!(read_zip(b"not a zip at all, definitely not an archive").is_err());
        assert!(package_apk(b"garbage", &[]).is_err());
        let entry = zip_entry("weird.bin", b"abc", 99);
        let bytes = write_zip(&[entry]).expect("write zip");
        let parsed = read_zip(&bytes).expect("read zip");
        let err = parsed[0].bytes().expect_err("unsupported method");
        assert!(err.contains("unsupported ZIP compression method 99"));
    }

    #[test]
    fn build_steps_describe_native_pipeline() {
        let root = fixture_root("steps");
        let apk_steps = build_steps(&root, "apk").expect("apk steps");
        assert_eq!(apk_steps.len(), 1);
        let apk = &apk_steps[0];
        assert_eq!(apk.target, "apk");
        assert_eq!(apk.args, strings(&APK_STAGES));
        let keystore_display = crate::path_for_report(&root, &keystore_path(&root));
        assert!(apk.inputs.iter().any(|input| input == &keystore_display));
        for expected in [
            "android/AndroidManifest.xml",
            "android/src",
            "android/res",
            "android/test",
            "rust/xtask/src/build.rs",
            "tools/sdk/build-tools/34.0.0/aapt2.exe",
            "tools/sdk/build-tools/34.0.0/zipalign.exe",
            "tools/sdk/build-tools/34.0.0/apksigner.bat",
            "tools/sdk/build-tools/34.0.0/d8.bat",
            "tools/sdk/build-tools/r8-9.5.23.jar",
            "tools/sdk/platforms/android-34/android.jar",
        ] {
            assert!(
                apk.inputs.iter().any(|input| input == expected),
                "apk inputs missing {expected}"
            );
        }
        assert!(apk.note.contains("dist/DroidExtend.apk"));

        let exe = build_step(&root, "ui").expect("ui step");
        assert_eq!(exe.target, "ui");
        assert_eq!(
            exe.args,
            strings(&["build", "-p", "dx-app", "--release", "--offline"])
        );
        for expected in UI_INPUTS {
            assert!(
                exe.inputs.iter().any(|input| input == expected),
                "exe inputs missing {expected}"
            );
        }
        let engine = build_step(&root, "engine").expect("engine step");
        assert_eq!(engine.target, "engine");
        assert_eq!(
            engine.args,
            strings(&["build", "-p", "dx-engine", "--release", "--offline"])
        );
        for expected in ENGINE_INPUTS {
            assert!(
                engine.inputs.iter().any(|input| input == expected),
                "engine inputs missing {expected}"
            );
        }

        let installer = build_step(&root, "installer").expect("installer step");
        assert_eq!(installer.target, "installer");
        assert_eq!(installer.args, strings(&[INSTALLER_SCRIPT]));
        for expected in [
            "dist",
            "dist/DroidExtend.apk",
            "tools/ffmpeg/bin/ffmpeg.exe",
            "assets/donate/wechat.png",
            "rust/xtask/src/build.rs",
        ] {
            assert!(
                installer.inputs.iter().any(|input| input == expected),
                "installer inputs missing {expected}"
            );
        }
        let dx_exe = format!("dist/dx-app-{}.exe", dx_core::VERSION);
        assert!(installer.inputs.iter().any(|input| input == &dx_exe));
        let engine_exe = format!("dist/dx-engine-{}.exe", dx_core::VERSION);
        assert!(installer.inputs.iter().any(|input| input == &engine_exe));
        assert!(installer.note.contains("DroidExtend-Setup-<version>.exe"));

        let all = build_steps(&root, "all").expect("all steps");
        let targets: Vec<&str> = all.iter().map(|step| step.target).collect();
        assert_eq!(targets, vec!["apk", "ui", "engine", "installer"]);
        assert!(build_steps(&root, "nope").is_none());

        for step in &all {
            let mut inspected = vec![step.program.clone(), step.note.to_string()];
            inspected.extend(step.args.clone());
            inspected.extend(step.inputs.iter().cloned());
            for text in inspected {
                let lower = text.to_lowercase();
                assert!(
                    !lower.contains(".py"),
                    "unexpected Python reference: {text}"
                );
                assert!(
                    !lower.contains("python"),
                    "unexpected Python reference: {text}"
                );
            }
        }
    }

    #[test]
    fn bad_arguments_return_two() {
        let root = fixture_root("bad-args");
        assert_eq!(run_build_args(&root, &[]), 2);
        assert_eq!(run_build_args(&root, &build_args(&["zip"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["apk", "exe"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["apk", "--weird"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["--dry-run"])), 2);
        assert_eq!(cmd_build(&build_args(&[])), 2);
        assert_eq!(cmd_build(&build_args(&["nope"])), 2);
        assert_eq!(cmd_build(&build_args(&["apk", "--bogus"])), 2);
        assert_eq!(cmd_build(&build_args(&["apk", "exe"])), 2);
    }

    #[test]
    fn dry_run_reports_missing_inputs_without_writing() {
        let root = fixture_root("dry-run-missing");
        write_fixture(&root, "README.md", b"hello");
        let before = snapshot(&root);
        assert_eq!(run_build_args(&root, &build_args(&["apk", "--dry-run"])), 1);
        assert_eq!(run_build_args(&root, &build_args(&["all", "--dry-run"])), 1);
        assert_eq!(
            run_build_args(&root, &build_args(&["exe", "--dry-run", "--json"])),
            1
        );
        assert_eq!(run_build_args(&root, &build_args(&["apk"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["exe"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["installer"])), 2);
        assert_eq!(run_build_args(&root, &build_args(&["all"])), 2);
        assert_eq!(snapshot(&root), before);
        assert!(!root.join("dist").exists());
        assert!(!root.join("android").exists());

        let steps = build_steps(&root, "apk").expect("apk steps");
        let json = render_build_plan_json(&root, &steps, true);
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid plan json");
        assert_eq!(value["dry_run"], serde_json::Value::Bool(true));
        assert!(value["steps"][0]["program_available"].is_boolean());
        let inputs = value["steps"][0]["inputs"].as_array().expect("inputs");
        assert!(inputs.iter().all(|input| input["exists"].is_boolean()));
        assert!(inputs
            .iter()
            .any(|input| input["exists"].as_bool() == Some(false)));
    }

    #[test]
    fn dry_run_plan_text_and_json_shape() {
        let root = fixture_root("dry-run-plan");
        write_fixture(
            &root,
            "rust/Cargo.toml",
            b"[workspace.package]\nversion = \"9.9.9\"\n",
        );
        for rel in [
            "rust/xtask/src/build.rs",
            "rust/Cargo.lock",
            "rust/dx-app/Cargo.toml",
            "rust/dx-shell/Cargo.toml",
            "rust/dx-core/Cargo.toml",
            "rust/dx-engine-protocol/Cargo.toml",
            "DroidExtend.ico",
        ] {
            touch(&root, rel);
        }
        let exe = build_step(&root, "ui").expect("ui step");
        assert_eq!(workspace_version(&root), "9.9.9");
        let text = render_build_plan_text(&root, std::slice::from_ref(&exe), true);
        assert!(text.contains("[dry-run] step ui: "));
        assert!(text.contains("args: build -p dx-app --release --offline"));
        assert!(text.contains("inputs: 8 checked, 0 missing"));
        assert!(text.contains("note: "));
        assert!(text.contains("no files were written and no build command was executed"));

        let json = render_build_plan_json(&root, std::slice::from_ref(&exe), true);
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid plan json");
        assert_eq!(value["command"], "build");
        assert_eq!(value["dry_run"], serde_json::Value::Bool(true));
        assert!(value["root"].is_string());
        let steps = value["steps"].as_array().expect("steps array");
        assert_eq!(steps.len(), 1);
        let step = &steps[0];
        assert_eq!(step["target"], "ui");
        assert!(step["program"].is_string());
        assert!(step["program_available"].is_boolean());
        assert_eq!(
            step["args"],
            serde_json::json!(["build", "-p", "dx-app", "--release", "--offline"])
        );
        assert!(step["note"].is_string());
        let inputs = step["inputs"].as_array().expect("inputs array");
        assert_eq!(inputs.len(), 8);
        for input in inputs {
            assert!(input["path"].is_string());
            assert_eq!(input["exists"], serde_json::Value::Bool(true));
        }

        let before = snapshot(&root);
        let expected = if resolve_cargo().1 { 0 } else { 1 };
        assert_eq!(
            run_build_args(&root, &build_args(&["ui", "--dry-run"])),
            expected
        );
        assert_eq!(
            run_build_args(&root, &build_args(&["exe", "--dry-run"])),
            expected
        );
        assert_eq!(
            run_build_args(&root, &build_args(&["ui", "--dry-run", "--json"])),
            expected
        );
        assert_eq!(snapshot(&root), before);
        assert!(!root.join("dist").exists());
    }

    fn create_apk_inputs(root: &Path) {
        for rel in [
            "android/AndroidManifest.xml",
            "android/src/com/droidextend/MainActivity.java",
            "android/res/values/strings.xml",
            "android/test/InputQueueTest.java",
            "rust/xtask/src/build.rs",
            "tools/sdk/build-tools/34.0.0/aapt2.exe",
            "tools/sdk/build-tools/34.0.0/zipalign.exe",
            "tools/sdk/build-tools/34.0.0/apksigner.bat",
            "tools/sdk/build-tools/34.0.0/d8.bat",
            "tools/sdk/build-tools/r8-9.5.23.jar",
            "tools/sdk/platforms/android-34/android.jar",
        ] {
            touch(root, rel);
        }
    }

    #[test]
    fn missing_keystore_reports_actionable_error() {
        let root = fixture_root("missing-keystore");
        create_apk_inputs(&root);
        if matches!(env::var_os("DX_KEYSTORE"), Some(value) if !value.is_empty()) {
            return;
        }
        let keystore_display = crate::path_for_report(&root, &keystore_path(&root));
        assert_eq!(keystore_display, "android/droidextend.keystore");
        let step = build_step(&root, "apk").expect("apk step");
        let err = validate_step_real(&root, &step).expect_err("keystore must be missing");
        for needle in [
            "signing keystore not found",
            "INSTALL_FAILED_UPDATE_INCOMPATIBLE",
            "DX_KEYSTORE",
            "DX_KS_PASS",
            "DX_KS_ALIAS",
            "--debug",
            "android/droidextend.keystore",
        ] {
            assert!(err.contains(needle), "error missing '{needle}': {err}");
        }
        assert_eq!(run_build_args(&root, &build_args(&["apk", "--dry-run"])), 1);
        let before = snapshot(&root);
        assert_eq!(run_build_args(&root, &build_args(&["apk"])), 2);
        assert_eq!(snapshot(&root), before);
    }

    #[test]
    fn keystore_guard_message_keeps_legacy_wording() {
        let message = keystore_guard_message(Path::new("custom.keystore"));
        assert!(message.starts_with("ERROR: signing keystore not found: custom.keystore"));
        assert!(message.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE"));
        assert!(message.contains("DX_KEYSTORE"));
        assert!(message.contains("DX_KS_PASS"));
        assert!(message.contains("DX_KS_ALIAS"));
        assert!(message.contains("Use --debug for an unsigned build."));
    }

    #[test]
    fn jdk_discovery_prefers_configured_then_minecraft_then_path() {
        let root = fixture_root("jdk");
        let java_home = root.join("java-home");
        let home = root.join("home");
        let delta = home.join("AppData/Roaming/.minecraft/runtime/java-runtime-delta");
        let alpha = home.join("AppData/Roaming/.minecraft/runtime/java-runtime-alpha");
        touch(&java_home, "bin/javac.exe");
        touch(&delta, "bin/javac.exe");
        touch(&delta, "bin/java.bat");
        touch(&alpha, "bin/javac.exe");

        let candidates = jdk_candidates(Some(&java_home), Some(&home));
        assert_eq!(candidates.len(), 9);
        assert_eq!(candidates[0], java_home);
        assert_eq!(candidates[1], delta);
        assert_eq!(candidates[2], alpha);
        assert_eq!(find_jdk_in(&candidates, None), Some(java_home.clone()));
        assert_eq!(
            find_jdk_in(&[root.join("missing")], Some(&alpha)),
            Some(alpha.clone())
        );
        assert_eq!(find_jdk_in(&[root.join("missing")], None), None);
        assert_eq!(find_jdk_in(&[], Some(&delta)), Some(delta.clone()));
        assert_eq!(
            no_jdk_error(),
            "no JDK found; set JAVA_HOME to a JDK 17+ install"
        );
        assert_eq!(
            jdk_home_from_javac(&delta.join("bin").join("javac.exe")),
            Some(delta.clone())
        );
        assert_eq!(jdk_home_from_javac(&root.join("javac.exe")), None);

        let javac = java_tool(&delta, "javac").expect("javac");
        assert!(javac.ends_with("javac.exe"));
        let java = java_tool(&delta, "java").expect("java");
        assert!(java.ends_with("java.bat"));
        let err = java_tool(&delta, "keytool").expect_err("missing tool");
        assert!(err.contains("keytool not found in"));
        assert!(err.contains(&delta.display().to_string()));
    }

    #[test]
    fn iscc_resolution_prefers_env_then_localappdata_then_program_files_then_path() {
        let root = fixture_root("iscc");
        let dx = root.join("custom-iscc.exe");
        let local = root.join("local/ISCC.exe");
        let pf86 = root.join("pf86/ISCC.exe");
        let pf64 = root.join("pf64/ISCC.exe");
        let path_iscc = root.join("path/ISCC.exe");
        touch(&root, "custom-iscc.exe");
        touch(&root, "local/ISCC.exe");
        touch(&root, "pf86/ISCC.exe");
        touch(&root, "pf64/ISCC.exe");
        touch(&root, "path/ISCC.exe");
        let dx_text = dx.to_string_lossy().into_owned();
        let local_text = local.to_string_lossy().into_owned();
        let pf86_text = pf86.to_string_lossy().into_owned();
        let pf64_text = pf64.to_string_lossy().into_owned();
        let path_text = path_iscc.to_string_lossy().into_owned();
        let programs = [pf86.clone(), pf64.clone()];
        let missing = root.join("missing-iscc.exe").to_string_lossy().into_owned();

        assert_eq!(
            resolve_iscc_from(Some(&dx_text), Some(&local), &programs, Some(&path_iscc)),
            (dx_text.clone(), true)
        );
        assert_eq!(
            resolve_iscc_from(Some(&missing), Some(&local), &programs, Some(&path_iscc)),
            (missing.clone(), false)
        );
        assert_eq!(
            resolve_iscc_from(None, Some(&local), &programs, Some(&path_iscc)),
            (local_text, true)
        );
        assert_eq!(
            resolve_iscc_from(
                None,
                Some(&root.join("missing")),
                &programs,
                Some(&path_iscc)
            ),
            (pf86_text.clone(), true)
        );
        assert_eq!(
            resolve_iscc_from(None, None, &programs, Some(&path_iscc)),
            (pf86_text, true)
        );
        assert_eq!(
            resolve_iscc_from(
                None,
                None,
                &[root.join("missing"), pf64.clone()],
                Some(&path_iscc)
            ),
            (pf64_text, true)
        );
        assert_eq!(
            resolve_iscc_from(None, None, &[root.join("missing")], Some(&path_iscc)),
            (path_text, true)
        );
        assert_eq!(
            resolve_iscc_from(None, None, &[root.join("missing")], None),
            ("ISCC.exe".to_string(), false)
        );
    }

    #[test]
    fn target_expansion_and_output_paths() {
        let root = fixture_root("targets");
        assert_eq!(expand_targets(&[]).expect("empty"), Vec::<&str>::new());
        assert_eq!(expand_targets(&["apk"]).expect("apk"), vec!["apk"]);
        assert_eq!(
            expand_targets(&["all"]).expect("all"),
            vec!["apk", "ui", "engine", "installer"]
        );
        assert_eq!(expand_targets(&["exe"]).expect("exe alias"), vec!["ui"]);
        assert_eq!(expand_targets(&["engine"]).expect("engine"), vec!["engine"]);
        assert_eq!(
            expand_targets(&["installer", "apk"]).expect("order"),
            vec!["installer", "apk"]
        );
        let err = expand_targets(&["nope"]).expect_err("unknown");
        assert!(err.contains("unknown build target 'nope'"));
        assert!(build_targets(&root, &["nope"]).is_err());
        assert!(build_targets(&root, &[]).is_ok());
        assert!(build_targets(&root, &["exe", "nope"]).is_err());
        assert!(!root.join("dist").exists());
        assert!(!root.join("android").exists());

        write_fixture(
            &root,
            "rust/Cargo.toml",
            b"[workspace.package]\nversion = \"4.5.6\"\n",
        );
        assert_eq!(workspace_version(&root), "4.5.6");
        assert!(ui_output_path(&root).ends_with("dx-app-4.5.6.exe"));
        assert!(engine_output_path(&root).ends_with("dx-engine-4.5.6.exe"));
        assert!(installer_output_path(&root).ends_with("DroidExtend-Setup-4.5.6.exe"));
        assert!(installer_inputs("4.5.6")
            .iter()
            .any(|input| input == "dist/dx-app-4.5.6.exe"));
        assert!(installer_inputs("4.5.6")
            .iter()
            .any(|input| input == "dist/dx-engine-4.5.6.exe"));

        let empty = fixture_root("targets-empty");
        assert_eq!(workspace_version(&empty), dx_core::VERSION);
    }

    #[test]
    fn describe_command_truncates_and_quotes_spaces() {
        let program = Path::new("C:\\Program Files\\jdk\\bin\\javac.exe");
        let args: Vec<OsString> = [
            "-encoding",
            "UTF-8",
            "-nowarn",
            "-source",
            "8",
            "-target",
            "8",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let line = describe_command(program, &args);
        assert!(line.starts_with(
            "  $ \"C:\\Program Files\\jdk\\bin\\javac.exe\" -encoding UTF-8 -nowarn -source 8"
        ));
        assert!(line.ends_with(" ..."));
        let short = describe_command(
            Path::new("zipalign.exe"),
            &[
                OsString::from("-f"),
                OsString::from("-p"),
                OsString::from("4"),
            ],
        );
        assert_eq!(short, "  $ zipalign.exe -f -p 4");
    }
}
