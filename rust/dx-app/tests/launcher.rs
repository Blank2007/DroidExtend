//! Stage 5 UI-entry (`DroidExtend.exe` / dx-app) launcher contract tests.
//!
//! The GUI window itself needs WebView2 and a desktop session, but the
//! launcher's argument classification, the local `notify` helper errors and the
//! transparent forwarding to the Engine executable are all exercised here.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use dx_app::cli::gui::{gui_usage_text, parse_gui_args};
use dx_app::cli::{classify_for_exe, Invocation};

const DX_APP: &str = env!("CARGO_BIN_EXE_dx-app");

fn os(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn engine_binary() -> Option<PathBuf> {
    let exe = PathBuf::from(DX_APP);
    let candidate = exe.parent()?.join("dx-engine.exe");
    candidate.is_file().then_some(candidate)
}

fn run_dx_app(args: &[&str], engine: Option<&PathBuf>) -> std::process::Output {
    let mut cmd = Command::new(DX_APP);
    cmd.args(args);
    if let Some(engine) = engine {
        cmd.env("DX_ENGINE_EXE", engine);
    }
    cmd.output().expect("run dx-app")
}

// ----------------------------------------------------------------------------
// GUI launcher CLI parsing (moved from stage7_cli.rs)
// ----------------------------------------------------------------------------

#[test]
fn gui_cli_parses_flags_and_reports_errors() {
    let parsed = parse_gui_args(&os(&["--minimized", "--stream"])).unwrap();
    assert!(parsed.minimized && parsed.stream && !parsed.help && !parsed.no_elevate);
    let parsed = parse_gui_args(&os(&["--no-elevate"])).unwrap();
    assert!(parsed.no_elevate && !parsed.minimized && !parsed.stream);
    let parsed = parse_gui_args(&os(&["--help"])).unwrap();
    assert!(parsed.help);
    let parsed = parse_gui_args(&os(&["-h"])).unwrap();
    assert!(parsed.help);
    let parsed = parse_gui_args(&os(&["--data-dir", "D:\\x", "--config", "c.json"])).unwrap();
    assert_eq!(parsed.data_dir, Some(PathBuf::from("D:\\x")));
    assert_eq!(parsed.config, Some(PathBuf::from("c.json")));
    let parsed = parse_gui_args(&os(&["--data-dir=abc", "--config=def.json"])).unwrap();
    assert_eq!(parsed.data_dir, Some(PathBuf::from("abc")));
    assert_eq!(parsed.config, Some(PathBuf::from("def.json")));

    let err = parse_gui_args(&os(&["--bogus"])).unwrap_err();
    assert!(err.contains("unknown option"), "{err}");
    let err = parse_gui_args(&os(&["--data-dir"])).unwrap_err();
    assert!(err.contains("requires a value"), "{err}");
    let err = parse_gui_args(&os(&["stray"])).unwrap_err();
    assert!(err.contains("unexpected argument"), "{err}");
    assert!(parse_gui_args(&[]).unwrap() == Default::default());
}

#[test]
fn gui_usage_text_lists_options() {
    let usage = gui_usage_text();
    for needle in [
        "dx-app gui",
        "--minimized",
        "--stream",
        "--no-elevate",
        "--help",
        "--data-dir",
        "--config",
    ] {
        assert!(usage.contains(needle), "usage misses {needle}: {usage}");
    }
}

// ----------------------------------------------------------------------------
// Launcher classification
// ----------------------------------------------------------------------------

#[test]
fn classification_separates_local_and_forwarded_commands() {
    // Local hidden helper.
    assert_eq!(
        classify_for_exe(
            "DroidExtend.exe",
            &os(&["notify", "--title", "T", "--body", "B"])
        ),
        Invocation::Notify(os(&["--title", "T", "--body", "B"]))
    );
    // Local GUI, explicit and implicit.
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &os(&["gui", "--minimized"])),
        Invocation::Gui(os(&["--minimized"]))
    );
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &[]),
        Invocation::Gui(Vec::new())
    );
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &os(&["--stream"])),
        Invocation::Gui(os(&["--stream"]))
    );
    // Elevation gate then forward.
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &os(&["--fix-display", "--json"])),
        Invocation::FixDisplay(os(&["--fix-display", "--json"]))
    );
    // `--version` is answered locally (the UI prints its own version).
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &os(&["--version"])),
        Invocation::Version(os(&["--version"]))
    );
    assert_eq!(
        classify_for_exe("DroidExtend.exe", &os(&["-V"])),
        Invocation::Version(os(&["-V"]))
    );
    // Everything else forwarded verbatim.
    for args in [
        vec!["--help"],
        vec!["device", "list"],
        vec!["proto", "status"],
        vec!["session", "stop"],
        vec!["display", "status"],
        vec!["media", "probe"],
        vec!["input", "probe"],
    ] {
        assert_eq!(
            classify_for_exe("DroidExtend.exe", &os(&args)),
            Invocation::Forward(os(&args)),
            "args: {args:?}"
        );
    }
}

// ----------------------------------------------------------------------------
// Real process behaviour of DroidExtend.exe (dx-app) binary
// ----------------------------------------------------------------------------

#[test]
fn missing_engine_reports_a_clean_error() {
    let out = Command::new(DX_APP)
        .args(["device", "list"])
        .env(
            "DX_ENGINE_EXE",
            r"C:\definitely-not-here\dx-engine-missing.exe",
        )
        .output()
        .expect("run dx-app");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("DX_ENGINE_EXE"), "stderr: {stderr}");
}

#[test]
fn version_works_without_the_engine_and_names_protocol_and_commit() {
    let out = Command::new(DX_APP)
        .arg("--version")
        .env(
            "DX_ENGINE_EXE",
            r"C:\definitely-not-here\dx-engine-missing.exe",
        )
        .output()
        .expect("run dx-app");
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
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
    assert!(out.stderr.is_empty());
}

#[test]
fn notify_helper_reports_usage_errors_locally() {
    let out = run_dx_app(&["notify", "--title"], None);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("dx-app notify"), "stderr: {stderr}");
    assert!(stderr.contains("requires a value"), "stderr: {stderr}");
}

#[test]
fn forwards_commands_verbatim_to_the_engine() {
    let Some(engine) = engine_binary() else {
        // `cargo test -p dx-app` alone does not build the Engine executable;
        // the workspace test run always does.
        return;
    };
    for args in [
        vec!["--version"],
        vec!["--help"],
        vec!["device", "--help"],
        vec!["definitely-not-a-command"],
    ] {
        let direct = Command::new(&engine)
            .args(&args)
            .output()
            .expect("run dx-engine");
        let forwarded = run_dx_app(&args, Some(&engine));
        assert_eq!(
            forwarded.status.code(),
            direct.status.code(),
            "exit code differs for {args:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&forwarded.stdout),
            String::from_utf8_lossy(&direct.stdout),
            "stdout differs for {args:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&forwarded.stderr),
            String::from_utf8_lossy(&direct.stderr),
            "stderr differs for {args:?}"
        );
    }
}
