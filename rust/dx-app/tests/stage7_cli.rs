//! Stage 7 CLI and GUI backend contract tests (headless).
//!
//! Every case drives dx_app::cli::gui::GuiBackend with headless = true, so no
//! window, tray, registry or schtasks operation is ever started; the update and
//! diagnostic-tool acts only run read-only probes (or fail cleanly) and never
//! open a browser or Explorer window.
//! Shell-side envelope handling lives in dx-shell; here we verify that the
//! application backend honours every act, the settings form, the docs, the
//! guards, the geometry persistence and the shutdown clean-up.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use dx_app::cli;
use dx_app::cli::gui::{
    format_geometry, gui_usage_text, parse_geometry, parse_gui_args, run_gui_cli, GuiBackend,
    APP_DATE,
};
use dx_core::paths::{PathEnvironment, PathResolver};
use dx_core::serde_json::{json, Value};
use dx_core::settings::Settings;
use dx_shell::bridge::dispatch_act;
use dx_shell::{
    ActName, ActReply, CloseAction, GuiOptions, HostBackend, OpenDirKind, ShutdownReason, UiEvent,
    WindowGeometry, ACT_NAMES,
};

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let unique = format!(
            "dx-app-stage7-{}-{}-{}",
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

    fn program(&self) -> PathBuf {
        let dir = self.path.join("program");
        fs::create_dir_all(&dir).expect("create program dir");
        dir
    }

    fn data(&self) -> PathBuf {
        let dir = self.path.join("data");
        fs::create_dir_all(&dir).expect("create data dir");
        dir
    }

    fn resolver(&self) -> PathResolver {
        let env = PathEnvironment {
            root: self.program(),
            home_dir: Some(self.data()),
            local_app_data: None,
            temp_dir: Some(self.data()),
            env_data_dir: Some(self.data()),
        };
        PathResolver::new(env)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn backend_in(dir: &TempDir) -> GuiBackend {
    GuiBackend::new(dir.resolver(), &GuiOptions::default(), true)
}

fn act(backend: &mut GuiBackend, name: &str, payload: Value) -> Value {
    dispatch_act(backend, name, &payload).result
}

fn log_texts(backend: &mut GuiBackend) -> Vec<String> {
    backend
        .logs(0)
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|line| line["m"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn has_log(backend: &mut GuiBackend, needle: &str) -> bool {
    log_texts(backend).iter().any(|text| text.contains(needle))
}

/// Pins the UI language so assertions never depend on the host locale.
fn set_language(backend: &mut GuiBackend, language: &str) {
    assert_eq!(
        act(
            backend,
            "set",
            json!({"field": "language", "value": language})
        ),
        json!(true)
    );
}

fn os(tokens: &[&str]) -> Vec<OsString> {
    tokens.iter().map(OsString::from).collect()
}

/// Polls the log ring until a line contains `needle`; returns all lines.
fn wait_log_contains(backend: &mut GuiBackend, needle: &str, timeout: Duration) -> Vec<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let texts = log_texts(backend);
        if texts.iter().any(|t| t.contains(needle)) {
            return texts;
        }
        if Instant::now() >= deadline {
            panic!("log never contained {needle:?} within {timeout:?}: {texts:#?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until one of `needles` shows up (or the timeout passes); returns the log.
fn wait_log_any(backend: &mut GuiBackend, needles: &[&str], timeout: Duration) -> Vec<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let texts = log_texts(backend);
        if texts.iter().any(|t| needles.iter().any(|n| t.contains(n))) {
            return texts;
        }
        if Instant::now() >= deadline {
            panic!("log never contained any of {needles:?} within {timeout:?}: {texts:#?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until the shared busy slot is released (worker finished).
fn wait_not_busy(backend: &mut GuiBackend, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if backend.snapshot()["busy"] == json!(false) {
            return;
        }
        if Instant::now() >= deadline {
            panic!("backend stayed busy for {timeout:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ----------------------------------------------------------------------------
// act name contract
// ----------------------------------------------------------------------------

#[test]
fn act_name_table_matches_frozen_contract() {
    let mut expected = vec![
        "set",
        "start",
        "stop",
        "save_settings",
        "log",
        "open_url",
        "open_dir",
        "quit",
        "installDriver",
        "uninstallDriver",
        "diagnose",
        "linkspeed",
        "cursorCheck",
        "testNotify",
        "checkUpdate",
        "installUpdate",
        "saveLog",
        "doc",
        "cleanupOrphans",
        "vddOff",
        "installUsbDriver",
        "installApk",
        "openDir",
        "answer",
        "privacy",
        "acceptTerms",
        "autoStream",
        "resetSettings",
        "checkAnnouncements",
        "readAnnouncement",
        "dismissAnnouncement",
    ];
    expected.sort_unstable();
    let mut actual: Vec<&str> = ACT_NAMES.to_vec();
    actual.sort_unstable();
    assert_eq!(actual, expected);
    assert_eq!(ACT_NAMES.len(), 31);
    for name in ACT_NAMES {
        let parsed =
            ActName::parse(name).unwrap_or_else(|| panic!("ACT_NAMES entry {name} does not parse"));
        assert_eq!(parsed.as_str(), name);
        // The backend accepts every name without panicking.
    }
    assert!(ActName::parse("bogus").is_none());
    assert!(ActName::parse("Set").is_none());
}

#[test]
fn unknown_act_returns_false_and_is_logged() {
    let dir = TempDir::new("unknown-act");
    let mut backend = backend_in(&dir);
    let reply = act(&mut backend, "notAnAct", json!({}));
    assert_eq!(reply, json!(false));
    assert!(has_log(&mut backend, "未知 act"));
}

// ----------------------------------------------------------------------------
// snapshot / logs
// ----------------------------------------------------------------------------

#[test]
fn snapshot_exposes_all_frontend_keys() {
    let dir = TempDir::new("snapshot");
    let mut backend = backend_in(&dir);
    let snap = backend.snapshot();
    assert!(snap.is_object());
    for key in [
        "stat",
        "statText",
        "dot",
        "note",
        "device",
        "metrics",
        "gpu",
        "display",
        "driver",
        "streaming",
        "busy",
        "summary",
        "form",
        "lang",
        "version",
        "date",
        "seq",
        "update",
        "upd",
        "updMsg",
        "terms",
        "ask",
        "error",
    ] {
        assert!(snap.get(key).is_some(), "snapshot misses {key}: {snap}");
    }
    assert_eq!(snap["version"], json!(dx_core::VERSION));
    assert_eq!(snap["date"], json!(APP_DATE));
    assert_eq!(snap["stat"], json!("ready"));
    assert_eq!(snap["streaming"], json!(false));
    assert_eq!(snap["busy"], json!(false));
    assert_eq!(
        snap["terms"],
        json!(true),
        "fresh settings must require accepting terms"
    );
    assert!(snap["ask"].is_null());
    assert_eq!(snap["upd"]["state"], json!("idle"));
    let lang = snap["lang"].as_str().unwrap();
    assert!(lang == "zh" || lang == "en");
    for key in ["cap", "send", "phone", "lat"] {
        assert_eq!(snap["metrics"][key], json!("-"));
    }
    assert!(snap["driver"].is_object());

    let form = &snap["form"];
    for key in [
        "mode",
        "res",
        "resList",
        "custom",
        "w",
        "h",
        "resCustom",
        "hz",
        "hzList",
        "fps",
        "fpsList",
        "bitrate",
        "bitrateList",
        "rc",
        "rcList",
        "quality",
        "qualityList",
        "encoder",
        "encList",
        "preset",
        "presetList",
        "backend",
        "backendList",
        "captureGpu",
        "gpuList",
        "position",
        "positionList",
        "posX",
        "posY",
        "drawMouse",
        "touch",
        "matchPhone",
        "reinstallApk",
        "autoStream",
        "autoStreamWait",
        "autostart",
        "closeAction",
        "vddOffMode",
        "vddOffModeList",
        "theme",
        "language",
        "notify",
        "checkUpdates",
        "checkPrerelease",
        "logVerbose",
    ] {
        assert!(form.get(key).is_some(), "form misses {key}: {form}");
    }
    assert!(!form["resList"].as_array().unwrap().is_empty());
    assert!(form["resList"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == "1920x1080"));
    assert_eq!(form["hzList"].as_array().unwrap().len(), 8);
    assert_eq!(form["fpsList"].as_array().unwrap().len(), 10);
    assert_eq!(form["bitrateList"].as_array().unwrap().len(), 13);
    assert_eq!(form["qualityList"].as_array().unwrap().len(), 12);
    assert_eq!(form["rcList"].as_array().unwrap().len(), 2);
    assert_eq!(form["positionList"].as_array().unwrap().len(), 3);
    assert_eq!(form["backendList"].as_array().unwrap().len(), 3);
    assert_eq!(form["vddOffModeList"].as_array().unwrap().len(), 2);
    let enc_list = form["encList"].as_array().unwrap();
    assert_eq!(enc_list.len(), 12);
    for item in enc_list {
        assert!(item["v"].is_string() && item["label"].is_string());
    }
    for kind in [
        "master", "stream", "manual", "fail", "driver", "update", "apk", "misc",
    ] {
        assert!(form["notify"].get(kind).is_some(), "notify misses {kind}");
    }
    assert!(snap["seq"].as_u64().unwrap() >= 1);
    assert!(!snap["summary"].as_str().unwrap().is_empty());
}

#[test]
fn logs_are_paged_filtered_and_bounded() {
    let dir = TempDir::new("logs");
    let mut backend = backend_in(&dir);
    let initial = backend.snapshot()["seq"].as_u64().unwrap();
    for i in 0..1000u32 {
        let reply = backend.act(ActName::Log, &json!({"text": format!("entry {i}")}));
        assert_eq!(reply, ActReply::Bool(true));
    }
    let seq = backend.snapshot()["seq"].as_u64().unwrap();
    assert_eq!(seq, initial + 1000);
    let page = backend.logs(0);
    let lines = page.as_array().expect("logs returns an array");
    assert_eq!(lines.len(), 800);
    for line in lines {
        assert!(line.get("n").is_some());
        assert!(line.get("t").is_some());
        assert!(line.get("m").is_some());
        assert!(line.get("tag").is_some());
    }
    assert_eq!(lines[0]["m"], json!("entry 200"));
    assert_eq!(lines[799]["m"], json!("entry 999"));
    assert_eq!(lines[799]["n"].as_u64().unwrap(), seq);
    let tail = backend.logs(seq - 5);
    assert_eq!(tail.as_array().unwrap().len(), 5);
    assert_eq!(tail.as_array().unwrap()[4]["m"], json!("entry 999"));
    assert!(backend.logs(seq).as_array().unwrap().is_empty());

    // Push past the 4000-line ring: only the newest lines survive.
    for i in 1000..4700u32 {
        backend.act(ActName::Log, &json!({"text": format!("entry {i}")}));
    }
    let total = backend.snapshot()["seq"].as_u64().unwrap();
    let newest = backend.logs(0);
    let newest = newest.as_array().unwrap();
    assert_eq!(newest.len(), 800);
    assert_eq!(newest[799]["m"], json!("entry 4699"));
    assert_eq!(newest[799]["n"].as_u64().unwrap(), total);
    assert_eq!(newest[0]["n"].as_u64().unwrap(), total - 799);
}

// ----------------------------------------------------------------------------
// set: whitelist, types, ranges, persistence
// ----------------------------------------------------------------------------

#[test]
fn set_rejects_unknown_field_missing_value_and_bad_types() {
    let dir = TempDir::new("set-bad");
    let mut backend = backend_in(&dir);
    let r = act(&mut backend, "set", json!({"value": 1}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));
    let r = act(&mut backend, "set", json!({"field": "bogus", "value": 1}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));
    let r = act(&mut backend, "set", json!({"field": "theme"}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));
    // Known field, wrong value type -> false from the backend, nothing changes.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "fps", "value": "fast"})
        ),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": true})),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "drawMouse", "value": "definitely"})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "notify", "value": "maybe"})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "notify", "value": {"fail": "maybe"}})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "notify", "value": {"bogus": true}})
        ),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "res", "value": 1920})),
        json!(false)
    );
    let form = backend.snapshot()["form"].clone();
    assert!(form["fps"].as_u64().unwrap() >= 1);
    assert!(form["drawMouse"].is_boolean());
    assert!(form["notify"]["master"].is_boolean());
    // Headless backends do not run the GPU probe, so only Auto is listed and
    // the saved value is empty.
    assert_eq!(form["captureGpu"], json!(""));
    let gpu_list = form["gpuList"].as_array().unwrap();
    assert_eq!(gpu_list.len(), 1);
    assert_eq!(gpu_list[0]["v"], json!(""));
}

#[test]
fn set_validates_ranges_and_enumerations() {
    let dir = TempDir::new("set-ranges");
    let mut backend = backend_in(&dir);
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 0})),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 241})),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 60})),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["fps"], json!(60));
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 0})),
        json!(false)
    );
    assert_eq!(
        backend.snapshot()["form"]["fps"],
        json!(60),
        "failed set must not change state"
    );

    assert_eq!(
        act(&mut backend, "set", json!({"field": "hz", "value": 120})),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["hz"], json!(120));
    assert_eq!(
        act(&mut backend, "set", json!({"field": "hz", "value": 0})),
        json!(false)
    );

    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "bitrate", "value": 20})
        ),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "bitrate", "value": 0})),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "quality", "value": 28})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "quality", "value": 99})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "posX", "value": -1920})
        ),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "posY", "value": 100})),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["posX"], json!(-1920));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "posX", "value": 999999})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "autoStreamWait", "value": 30})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "autoStreamWait", "value": 99999})
        ),
        json!(false)
    );

    // Resolution presets and custom resolution.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "res", "value": "1920x1080"})
        ),
        json!(true)
    );
    let form = backend.snapshot()["form"].clone();
    assert_eq!(form["w"], json!(1920));
    assert_eq!(form["h"], json!(1080));
    assert_eq!(form["custom"], json!(false));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "res", "value": "bogus"})
        ),
        json!(false)
    );
    let custom_label = form["resCustom"].as_str().unwrap().to_string();
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "res", "value": custom_label})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["custom"], json!(true));
    assert_eq!(
        act(&mut backend, "set", json!({"field": "w", "value": 1280})),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "h", "value": 720})),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "w", "value": 10})),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "w", "value": 99999})),
        json!(false)
    );
    let form = backend.snapshot()["form"].clone();
    assert_eq!(form["w"], json!(1280));
    assert_eq!(form["h"], json!(720));
    assert_eq!(form["custom"], json!(true));
    assert_eq!(form["res"], json!("1280x720"));

    // Encoder / RC / preset / backend / position / mode.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "libx264"})
        ),
        json!(true)
    );
    let form = backend.snapshot()["form"].clone();
    let presets: Vec<&str> = form["presetList"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(presets.contains(&"veryfast"));
    assert!(presets.contains(&form["preset"].as_str().unwrap()));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "nope"})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "preset", "value": "p5"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "preset", "value": "ultrafast"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "preset", "value": "bogus"})
        ),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "rc", "value": "cbr"})),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "set", json!({"field": "rc", "value": "nope"})),
        json!(false)
    );
    assert!(backend.snapshot()["summary"]
        .as_str()
        .unwrap()
        .contains("CBR"));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "backend", "value": "ffmpeg"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "backend", "value": "ddagrab"})
        ),
        json!(false)
    );
    // Capture GPU: empty clears to Auto; a valid "adapter|name" is kept
    // verbatim (trimmed); malformed values are rejected and leave state alone.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "captureGpu", "value": " 1 | AMD Radeon(TM) 610M "})
        ),
        json!(true)
    );
    assert_eq!(
        backend.snapshot()["form"]["captureGpu"],
        json!("1|AMD Radeon(TM) 610M")
    );
    // The saved GPU is not in the (empty) headless probe list, but must stay
    // visible in the dropdown so the UI never hides the user's choice.
    let gpu_list = backend.snapshot()["form"]["gpuList"].clone();
    assert_eq!(gpu_list.as_array().unwrap().len(), 2);
    assert_eq!(gpu_list[1]["v"], json!("1|AMD Radeon(TM) 610M"));
    for bad in [json!("0"), json!("|NVIDIA"), json!("x|NVIDIA"), json!(7)] {
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "captureGpu", "value": bad})
            ),
            json!(false),
            "malformed captureGpu must be rejected: {bad}"
        );
    }
    assert_eq!(
        backend.snapshot()["form"]["captureGpu"],
        json!("1|AMD Radeon(TM) 610M"),
        "failed captureGpu set must not change state"
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "captureGpu", "value": ""})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["captureGpu"], json!(""));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "position", "value": "left"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "position", "value": "custom"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "position", "value": "middle"})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "mode", "value": "mirror"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "mode", "value": "extend"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "mode", "value": "bogus"})
        ),
        json!(false)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "vddOffMode", "value": "deep"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "vddOffMode", "value": "bogus"})
        ),
        json!(false)
    );

    // Booleans and notify tree.
    for field in [
        "drawMouse",
        "touch",
        "matchPhone",
        "reinstallApk",
        "autoStream",
        "checkUpdates",
        "checkPrerelease",
        "logVerbose",
    ] {
        assert_eq!(
            act(&mut backend, "set", json!({"field": field, "value": true})),
            json!(true),
            "{field}"
        );
        assert_eq!(backend.snapshot()["form"][field], json!(true), "{field}");
        assert_eq!(
            act(&mut backend, "set", json!({"field": field, "value": false})),
            json!(true),
            "{field}"
        );
        assert_eq!(backend.snapshot()["form"][field], json!(false), "{field}");
    }
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "notify", "value": true})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["notify"]["master"], json!(true));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "notify", "value": {"master": true, "apk": false, "misc": true}})
        ),
        json!(true)
    );
    let notify = backend.snapshot()["form"]["notify"].clone();
    assert_eq!(notify["master"], json!(true));
    assert_eq!(notify["apk"], json!(false));
    assert_eq!(notify["misc"], json!(true));
}

#[test]
fn main_page_gpu_label_follows_capture_gpu_and_encoder() {
    let dir = TempDir::new("gpu-label");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    // Headless runs never probe GPUs, so Auto has no name to show yet; the
    // label must stay empty rather than keep a stale name from earlier.
    assert_eq!(backend.snapshot()["gpu"], json!(""));
    // Picking a capture GPU updates the main-page label immediately.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "captureGpu", "value": "1|AMD Radeon(TM) 610M"})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["gpu"], json!("AMD Radeon(TM) 610M"));
    // A software encoder always captures through gdigrab; the label must say
    // so instead of keeping the previously selected GPU name.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "libx264"})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["gpu"], json!("gdigrab（软件采集）"));
    // Back to hardware + Auto: the stale AMD name must not come back.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "captureGpu", "value": ""})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "hevc_nvenc"})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["gpu"], json!(""));
    // English labels follow the same rules.
    set_language(&mut backend, "en");
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "libx264"})
        ),
        json!(true)
    );
    assert_eq!(backend.snapshot()["gpu"], json!("gdigrab (software)"));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "captureGpu", "value": "0|NVIDIA GeForce RTX 5070 Laptop GPU"})
        ),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "encoder", "value": "hevc_nvenc"})
        ),
        json!(true)
    );
    assert_eq!(
        backend.snapshot()["gpu"],
        json!("NVIDIA GeForce RTX 5070 Laptop GPU")
    );
}

#[test]
fn set_persists_and_reloads_settings() {
    let dir = TempDir::new("persist");
    {
        let mut backend = backend_in(&dir);
        assert_eq!(
            act(&mut backend, "set", json!({"field": "fps", "value": 75})),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "touch", "value": true})
            ),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "mode", "value": "mirror"})
            ),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "theme", "value": "dark"})
            ),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "closeAction", "value": "tray"})
            ),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "language", "value": "en"})
            ),
            json!(true)
        );
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "captureGpu", "value": "1|AMD Radeon(TM) 610M"})
            ),
            json!(true)
        );
        assert_eq!(backend.snapshot()["lang"], json!("en"));
        assert!(backend.appearance().dark);
        assert_eq!(backend.close_action(), CloseAction::Tray);
    }
    let settings_path = dir.resolver().settings_path();
    assert!(settings_path.is_file(), "settings file must be written");
    let mut reloaded = backend_in(&dir);
    let form = reloaded.snapshot()["form"].clone();
    assert_eq!(form["fps"], json!(75));
    assert_eq!(form["touch"], json!(true));
    assert_eq!(form["mode"], json!("mirror"));
    assert_eq!(form["theme"], json!("dark"));
    assert_eq!(form["closeAction"], json!("tray"));
    assert_eq!(form["language"], json!("en"));
    assert_eq!(form["captureGpu"], json!("1|AMD Radeon(TM) 610M"));
    assert_eq!(reloaded.close_action(), CloseAction::Tray);
    assert!(reloaded.appearance().dark);
    assert_eq!(reloaded.snapshot()["lang"], json!("en"));
}

#[test]
fn theme_and_close_action_mapping() {
    let dir = TempDir::new("theme-close");
    let mut backend = backend_in(&dir);
    let out = dispatch_act(
        &mut backend,
        "set",
        &json!({"field": "theme", "value": "light"}),
    );
    assert_eq!(out.result, json!(true));
    assert!(out.theme_changed);
    assert!(!backend.appearance().dark);
    let out = dispatch_act(
        &mut backend,
        "set",
        &json!({"field": "theme", "value": "dark"}),
    );
    assert!(out.theme_changed);
    assert!(backend.appearance().dark);
    let out = dispatch_act(
        &mut backend,
        "set",
        &json!({"field": "theme", "value": "auto"}),
    );
    assert!(out.theme_changed);
    let out = dispatch_act(
        &mut backend,
        "set",
        &json!({"field": "theme", "value": "bogus"}),
    );
    assert_eq!(out.result, json!(false));
    assert!(!out.theme_changed);
    let out = dispatch_act(&mut backend, "set", &json!({"field": "fps", "value": 30}));
    assert!(!out.theme_changed);

    for (value, expected) in [
        ("quit", CloseAction::Quit),
        ("tray", CloseAction::Tray),
        ("ask", CloseAction::Ask),
    ] {
        assert_eq!(
            act(
                &mut backend,
                "set",
                json!({"field": "closeAction", "value": value})
            ),
            json!(true)
        );
        assert_eq!(backend.close_action(), expected);
    }
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "closeAction", "value": "bogus"})
        ),
        json!(false)
    );
    assert_eq!(backend.close_action(), CloseAction::Ask);
}

// ----------------------------------------------------------------------------
// acts: update, tools (linkspeed, cursor check, USB driver), docs, terms, reset, guards
// ----------------------------------------------------------------------------

#[test]
fn install_update_refuses_without_a_checked_update() {
    let dir = TempDir::new("update-refuse");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(act(&mut backend, "installUpdate", json!({})), json!(false));
    assert!(has_log(&mut backend, "还没检查到可用的新版本。"));
    let snap = backend.snapshot();
    assert_eq!(snap["upd"]["state"], json!("idle"));
    assert_eq!(snap["update"], json!(null));
    assert_eq!(snap["busy"], json!(false));
    // installUpdate never takes the worker slot, so other acts still run.
    assert_eq!(act(&mut backend, "installUpdate", json!({})), json!(false));
}

#[test]
fn check_update_starts_and_reports_a_result() {
    let dir = TempDir::new("update-check");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(act(&mut backend, "checkUpdate", json!({})), json!(true));
    wait_log_contains(
        &mut backend,
        "正在向 GitHub 查询最新版本",
        Duration::from_secs(10),
    );
    let texts = wait_log_any(
        &mut backend,
        &["检查更新失败：", "已是最新版本 v", "发现新版本 v"],
        Duration::from_secs(30),
    );
    if texts.iter().any(|t| t.contains("检查更新失败：")) {
        // Offline CI: the manual check must explain itself through updMsg.
        let snap = backend.snapshot();
        assert_eq!(snap["updMsg"]["kind"], json!("error"));
        assert!(snap["updMsg"]["text"]
            .as_str()
            .unwrap_or("")
            .contains("查询 GitHub 失败："));
    } else {
        let snap = backend.snapshot();
        let (kind, text) = match (
            snap["updMsg"]["kind"].as_str(),
            snap["updMsg"]["text"].as_str(),
        ) {
            (Some(k), Some(t)) => (k, t),
            other => panic!("nothing newer: {other:?}"),
        };
        assert!(
            kind == "latest" || snap["update"].is_object(),
            "unexpected result kind={kind} update={}",
            snap["update"]
        );
        assert!(
            text.contains("已经是最新版本") || text.is_empty(),
            "unexpected updMsg text: {text}"
        );
    }
    let snap = backend.snapshot();
    assert_eq!(
        snap["busy"],
        json!(false),
        "check must not hold worker slot"
    );
}

#[test]
fn cursor_check_writes_a_report_zip() {
    let dir = TempDir::new("cursor-check");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(act(&mut backend, "cursorCheck", json!({})), json!(true));
    let texts = wait_log_contains(
        &mut backend,
        "光标绘制报告已生成：",
        Duration::from_secs(30),
    );
    assert!(texts.iter().any(|t| t.contains("—— 光标绘制检测 ——")));
    assert!(texts.iter().any(|t| t.contains("不会换掉你正在用的光标")));
    assert!(texts.iter().any(|t| t.contains("把这个 zip 发给开发者")));
    let line = texts
        .iter()
        .find(|t| t.contains("光标绘制报告已生成："))
        .expect("line");
    let path = line
        .split("光标绘制报告已生成：")
        .nth(1)
        .expect("path after marker")
        .trim()
        .to_string();
    assert!(path.contains("diagnostics"), "{path}");
    assert!(path.contains("cursor-report-"), "{path}");
    assert!(path.ends_with(".zip"), "{path}");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("report zip {path}: {e}"));
    assert!(
        bytes.starts_with(b"PK\x03\x04"),
        "report must be a zip archive"
    );
    wait_log_contains(&mut backend, "—— 检测结束 ——", Duration::from_secs(10));
    wait_not_busy(&mut backend, Duration::from_secs(10));
}

#[test]
fn linkspeed_reports_missing_adb_as_a_failure() {
    let dir = TempDir::new("linkspeed");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(act(&mut backend, "linkspeed", json!({})), json!(true));
    let texts = wait_log_contains(&mut backend, "链路测速失败", Duration::from_secs(15));
    assert!(
        texts.iter().any(|t| t.contains("链路测速失败: ")),
        "legacy failure line missing: {texts:#?}"
    );
    wait_not_busy(&mut backend, Duration::from_secs(10));
}

#[test]
fn install_usb_driver_explains_missing_bundled_driver() {
    let dir = TempDir::new("usb-driver");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(
        act(&mut backend, "installUsbDriver", json!({})),
        json!(true)
    );
    let texts = wait_log_contains(
        &mut backend,
        "本程序没有随包提供 USB 驱动",
        Duration::from_secs(15),
    );
    assert!(texts.iter().any(|t| t.contains("先试试这个")));
    wait_not_busy(&mut backend, Duration::from_secs(10));
    assert_eq!(backend.snapshot()["busy"], json!(false));
}

#[test]
fn doc_and_privacy_serve_embedded_assets() {
    let dir = TempDir::new("docs");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    for which in ["manual", "changelog", "about", "license"] {
        let reply = act(&mut backend, "doc", json!({"which": which}));
        assert!(reply.is_object(), "doc {which}: {reply}");
        assert!(!reply["title"].as_str().unwrap_or("").is_empty());
        assert!(
            !reply["body"].as_str().unwrap_or("").is_empty(),
            "doc {which} body empty"
        );
        assert!(reply["links"].is_array());
    }
    let manual = act(&mut backend, "doc", json!({"which": "manual"}));
    assert_eq!(manual["links"].as_array().unwrap().len(), 2);
    let license = act(&mut backend, "doc", json!({"which": "license"}));
    assert!(license["body"].as_str().unwrap().len() > 100);
    let privacy = act(&mut backend, "privacy", json!({}));
    assert!(!privacy["title"].as_str().unwrap_or("").is_empty());
    assert!(!privacy["body"].as_str().unwrap_or("").is_empty());
    assert_eq!(privacy["links"].as_array().unwrap().len(), 2);

    let bad = act(&mut backend, "doc", json!({"which": "secret"}));
    assert_eq!(bad["code"], json!("E_BAD_ARGS"));
    let bad = act(&mut backend, "doc", json!({}));
    assert_eq!(bad["code"], json!("E_BAD_ARGS"));

    // English UI switches the documentation titles.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "language", "value": "en"})
        ),
        json!(true)
    );
    let manual_en = act(&mut backend, "doc", json!({"which": "manual"}));
    assert_eq!(manual_en["title"], json!("Manual"));
    let privacy_en = act(&mut backend, "privacy", json!({}));
    assert_ne!(privacy_en["body"], privacy["body"]);
}

#[test]
fn doc_bodies_report_the_running_version_and_date() {
    let dir = TempDir::new("doc-version");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    let version = format!("v{}", dx_core::VERSION);
    let date = format!("({APP_DATE})");

    // Chinese UI.
    let about = act(&mut backend, "doc", json!({"which": "about"}));
    let body = about["body"].as_str().unwrap();
    assert!(
        body.contains(&version),
        "about zh must show {version}: {body}"
    );
    assert!(body.contains(&date), "about zh must show {date}: {body}");
    assert!(
        !body.contains("v2.4.9"),
        "about zh still has the old version"
    );
    assert!(
        !body.contains("2026-11-30"),
        "about zh still has the old date"
    );
    assert!(body.starts_with("DroidExtend"), "{body}");

    let manual = act(&mut backend, "doc", json!({"which": "manual"}));
    let body = manual["body"].as_str().unwrap();
    let first = body.lines().next().unwrap_or("");
    assert!(
        first.contains(&version),
        "manual zh title must show {version}: {first}"
    );
    assert!(first.contains("使用说明"), "{first}");
    assert!(
        !body.contains("v2.4.9"),
        "manual zh still has the old version"
    );

    // English UI.
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "language", "value": "en"})
        ),
        json!(true)
    );
    let about = act(&mut backend, "doc", json!({"which": "about"}));
    let body = about["body"].as_str().unwrap();
    let lines: Vec<&str> = body.lines().collect();
    assert!(lines[0].contains("DroidExtend"), "{body}");
    assert!(
        lines[1].starts_with(&format!("Version {version}")),
        "about en line 2 must show {version}: {}",
        lines.get(1).unwrap_or(&"")
    );
    assert!(
        lines[1].contains(&date),
        "about en line 2 must show {date}: {}",
        lines[1]
    );
    assert!(
        !body.contains("v2.4.9"),
        "about en still has the old version"
    );
    assert!(
        !body.contains("2026-11-30"),
        "about en still has the old date"
    );

    let manual = act(&mut backend, "doc", json!({"which": "manual"}));
    let body = manual["body"].as_str().unwrap();
    let first = body.lines().next().unwrap_or("");
    assert!(
        first.contains(&version),
        "manual en title must show {version}: {first}"
    );
    assert!(first.contains("DroidExtend manual"), "{first}");
    assert!(
        !body.contains("v2.4.9"),
        "manual en still has the old version"
    );
}

#[test]
fn accept_terms_is_fail_closed_and_gates_auto_stream() {
    let dir = TempDir::new("terms");
    let mut backend = backend_in(&dir);
    assert_eq!(backend.snapshot()["terms"], json!(true));
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "autoStream", "value": true})
        ),
        json!(true)
    );
    // Terms not accepted yet: autoStream must refuse and notify via the log.
    let reply = act(&mut backend, "autoStream", json!({}));
    assert_eq!(reply, json!(true));
    assert!(has_log(&mut backend, "还没看过并同意使用条款"));
    let snap = backend.snapshot();
    assert_eq!(snap["terms"], json!(true));
    assert_eq!(snap["streaming"], json!(false));
    assert_eq!(snap["busy"], json!(false));

    // Accept the terms: fail-closed becomes accepted and persists.
    assert_eq!(act(&mut backend, "acceptTerms", json!({})), json!(true));
    assert_eq!(backend.snapshot()["terms"], json!(false));
    assert_eq!(
        act(&mut backend, "acceptTerms", json!({})),
        json!(true),
        "idempotent"
    );
    let text = fs::read_to_string(dir.resolver().settings_path()).expect("settings written");
    assert!(text.contains("privacy_accepted"));
    let loaded = dx_core::settings::load_settings(dir.resolver().settings_path()).unwrap();
    assert_eq!(loaded.settings.privacy_accepted, "1");

    // Reloading keeps the acceptance.
    let mut reloaded = backend_in(&dir);
    assert_eq!(reloaded.snapshot()["terms"], json!(false));
}

#[test]
fn reset_settings_restores_defaults() {
    let dir = TempDir::new("reset");
    let mut backend = backend_in(&dir);
    let defaults = Settings::defaults();
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 75})),
        json!(true)
    );
    assert_eq!(
        act(
            &mut backend,
            "set",
            json!({"field": "theme", "value": "dark"})
        ),
        json!(true)
    );
    assert_eq!(act(&mut backend, "acceptTerms", json!({})), json!(true));
    assert_eq!(act(&mut backend, "resetSettings", json!({})), json!(true));
    let snap = backend.snapshot();
    assert_eq!(snap["form"]["fps"], json!(defaults.fps));
    assert_eq!(snap["form"]["theme"], json!(defaults.theme));
    assert_eq!(
        snap["terms"],
        json!(true),
        "reset drops terms acceptance too"
    );
    assert!(has_log(&mut backend, "设置已重置为默认值"));
    // The backend still works after a reset.
    assert_eq!(
        act(&mut backend, "set", json!({"field": "fps", "value": 60})),
        json!(true)
    );
    assert_eq!(backend.snapshot()["form"]["fps"], json!(60));
}

#[test]
fn open_url_and_open_dir_reject_hostile_targets() {
    let dir = TempDir::new("guards");
    let mut backend = backend_in(&dir);
    for url in [
        "https://evil.example/x",
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "http://github.com/Blank2007/DroidExtend",
    ] {
        let r = act(&mut backend, "open_url", json!({"url": url}));
        assert_eq!(r["code"], json!("E_FORBIDDEN"), "{url}: {r}");
        assert_eq!(r["ok"], json!(false));
    }
    let r = act(&mut backend, "open_url", json!({}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));
    let ok = act(
        &mut backend,
        "open_url",
        json!({"url": "https://github.com/Blank2007/DroidExtend/issues"}),
    );
    assert_eq!(
        ok,
        json!(true),
        "allowed URL opens through headless backend"
    );

    let roots = backend.allowed_dir_roots();
    assert_eq!(roots.len(), 2);
    let program = dir.program().canonicalize().unwrap();
    assert!(roots.contains(&program));

    let r = act(
        &mut backend,
        "open_dir",
        json!({"path": "C:\\Windows\\System32"}),
    );
    assert_eq!(r["code"], json!("E_FORBIDDEN"), "outside root: {r}");
    let escape = format!("{}/../data", dir.program().display());
    let r = act(&mut backend, "open_dir", json!({"path": escape}));
    assert_eq!(r["code"], json!("E_FORBIDDEN"), "dot-dot escape: {r}");
    let r = act(
        &mut backend,
        "open_dir",
        json!({"path": "\\\\server\\share"}),
    );
    assert_eq!(r["code"], json!("E_FORBIDDEN"), "UNC path: {r}");
    let r = act(&mut backend, "open_dir", json!({}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));

    let sub = dir.program().join("docs");
    fs::create_dir_all(&sub).unwrap();
    let r = act(
        &mut backend,
        "open_dir",
        json!({"path": sub.display().to_string()}),
    );
    assert_eq!(r, json!(true), "allowed subdirectory: {r}");

    assert_eq!(
        act(&mut backend, "openDir", json!({"which": "root"})),
        json!(true)
    );
    assert_eq!(
        act(&mut backend, "openDir", json!({"which": "config"})),
        json!(true)
    );
    let r = act(&mut backend, "openDir", json!({"which": "bogus"}));
    assert_eq!(r["code"], json!("E_BAD_ARGS"));
    assert!(backend.open_dir_kind(OpenDirKind::Config));
}

#[test]
fn answer_and_log_contracts() {
    let dir = TempDir::new("answer-log");
    let mut backend = backend_in(&dir);
    // No pending question: answering an unknown id fails cleanly.
    assert_eq!(
        act(&mut backend, "answer", json!({"id": 1, "ok": true})),
        json!(false)
    );
    assert_eq!(
        act(&mut backend, "answer", json!({"id": "x", "ok": true}))["code"],
        json!("E_BAD_ARGS")
    );
    assert_eq!(
        act(&mut backend, "answer", json!({"id": 1}))["code"],
        json!("E_BAD_ARGS")
    );
    assert_eq!(
        act(&mut backend, "answer", json!({}))["code"],
        json!("E_BAD_ARGS")
    );

    assert_eq!(
        act(&mut backend, "log", json!({"text": 123}))["code"],
        json!("E_BAD_ARGS")
    );
    assert_eq!(
        act(&mut backend, "log", json!({"text": "hello from the page"})),
        json!(true)
    );
    assert!(has_log(&mut backend, "hello from the page"));
    assert_eq!(act(&mut backend, "log", json!({})), json!(true));
    assert_eq!(act(&mut backend, "log", json!(null)), json!(true));
}

#[test]
fn save_log_returns_report_object() {
    let dir = TempDir::new("savelog");
    let mut backend = backend_in(&dir);
    assert_eq!(
        act(&mut backend, "log", json!({"text": "marker line"})),
        json!(true)
    );
    let reply = act(&mut backend, "saveLog", json!({}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    let path = reply["path"].as_str().unwrap();
    assert!(path.contains("DroidExtend-"), "{path}");
    assert!(path.ends_with(".log"), "{path}");
    assert!(
        path.contains("data"),
        "headless saveLog targets the data dir: {path}"
    );
    assert!(has_log(&mut backend, "日志已保存"));
}

#[test]
fn stop_when_idle_is_a_noop_and_quit_flag() {
    let dir = TempDir::new("stop-idle");
    let mut backend = backend_in(&dir);
    set_language(&mut backend, "zh");
    assert_eq!(act(&mut backend, "stop", json!({})), json!(true));
    assert!(has_log(&mut backend, "当前没有在投屏"));
    let snap = backend.snapshot();
    assert_eq!(snap["stat"], json!("ready"));
    assert_eq!(snap["streaming"], json!(false));

    let out = dispatch_act(&mut backend, "quit", &json!({}));
    assert_eq!(out.result, json!(true));
    assert!(out.quit);
    assert_eq!(backend.act(ActName::Quit, &json!({})), ActReply::Bool(true));
}

#[test]
fn save_settings_act_returns_true() {
    let dir = TempDir::new("savesettings");
    let mut backend = backend_in(&dir);
    assert_eq!(act(&mut backend, "save_settings", json!({})), json!(true));
    assert_eq!(
        backend.act(ActName::SaveSettings, &json!({})),
        ActReply::Bool(true)
    );
    assert!(dir.resolver().settings_path().is_file());
}

// ----------------------------------------------------------------------------
// geometry / ui events / shutdown
// ----------------------------------------------------------------------------

#[test]
fn geometry_roundtrip_persists_and_rejects_out_of_range() {
    let dir = TempDir::new("geometry");
    let mut backend = backend_in(&dir);
    assert!(backend.saved_geometry().is_none());
    let geometry = WindowGeometry {
        x: -100,
        y: 40,
        width: 1200,
        height: 800,
        maximized: false,
    };
    backend.save_geometry(geometry);
    assert_eq!(backend.saved_geometry(), Some(geometry));
    assert_eq!(format_geometry(geometry), "1200x800+-100+40");
    assert_eq!(parse_geometry("1200x800+-100+40"), Some(geometry));

    // Out-of-range sizes are ignored.
    backend.save_geometry(WindowGeometry {
        width: 100,
        height: 100,
        ..geometry
    });
    assert_eq!(backend.saved_geometry(), Some(geometry));
    let maximized = WindowGeometry {
        maximized: true,
        ..geometry
    };
    backend.save_geometry(maximized);
    assert_eq!(backend.saved_geometry(), Some(maximized));
    assert!(parse_geometry("").is_none());
    assert!(parse_geometry("390x250+0+0").is_none());
    assert!(parse_geometry("1200x800").is_none());
    assert!(parse_geometry("axb+c+d").is_none());

    let reloaded = backend_in(&dir);
    assert_eq!(reloaded.saved_geometry(), Some(maximized));
}

#[test]
fn ui_events_and_shutdown_are_safe_and_idempotent() {
    let dir = TempDir::new("shutdown");
    let mut backend = backend_in(&dir);
    backend.ui_event(UiEvent::HiddenToTray);
    backend.ui_event(UiEvent::Shown);
    backend.ui_event(UiEvent::ThemeChanged(true));
    backend.ui_event(UiEvent::MaxChanged(true));
    assert_eq!(backend.snapshot()["stat"], json!("ready"));

    backend.shutdown(ShutdownReason::Quit);
    let texts = log_texts(&mut backend);
    assert_eq!(
        texts
            .iter()
            .filter(|t| t.contains("收尾完成，退出。"))
            .count(),
        1
    );
    let snap = backend.snapshot();
    assert_eq!(snap["streaming"], json!(false));
    assert_eq!(snap["stat"], json!("stopped"));
    assert!(dir.resolver().settings_path().is_file());
    backend.shutdown(ShutdownReason::Quit);
    let texts = log_texts(&mut backend);
    assert_eq!(
        texts
            .iter()
            .filter(|t| t.contains("收尾完成，退出。"))
            .count(),
        1,
        "second shutdown is a no-op"
    );

    let dir2 = TempDir::new("poweroff");
    let mut backend2 = backend_in(&dir2);
    backend2.shutdown(ShutdownReason::PowerOff);
    let texts = log_texts(&mut backend2);
    assert!(texts.iter().any(|t| t.contains("收到系统关机")));
    assert!(texts.iter().any(|t| t.contains("关机收尾完成。")));
    let snap = backend2.snapshot();
    assert_eq!(snap["stat"], json!("stopped"));
    backend2.shutdown(ShutdownReason::Quit);
    let texts = log_texts(&mut backend2);
    assert!(!texts.iter().any(|t| t.contains("收尾完成，退出。")));
}

// ----------------------------------------------------------------------------
// shell_log / unsupported acts panic-free
// ----------------------------------------------------------------------------

#[test]
fn shell_log_is_routed_to_the_log_ring() {
    let dir = TempDir::new("shell-log");
    let mut backend = backend_in(&dir);
    backend.shell_log("err", "boom");
    backend.shell_log("warn", "careful");
    backend.shell_log("info", "note");
    let lines = backend.logs(0);
    let lines = lines.as_array().unwrap();
    let tail: Vec<&Value> = lines.iter().rev().take(3).collect();
    assert_eq!(tail[2]["m"], json!("boom"));
    assert_eq!(tail[2]["tag"], json!("err"));
    assert_eq!(tail[1]["tag"], json!(""));
    assert_eq!(tail[0]["m"], json!("note"));
}

// ----------------------------------------------------------------------------
// command line parsing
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
fn gui_help_and_dispatch_through_the_cli() {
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
    let run = run_gui_cli(&["gui".into(), "--help".into()]);
    assert_eq!(run.code, 0);
    assert_eq!(run.stdout, usage);
    assert!(run.stderr.is_empty());

    let run = run_gui_cli(&["gui".into(), "--nope".into()]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("unknown option"), "{}", run.stderr);
    assert!(run.stderr.contains("dx-app gui"));

    let run = run_gui_cli(&["gui".into(), "--data-dir".into()]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("requires a value"));

    let run = cli::run(&["gui".into(), "--help".into()]);
    assert_eq!(run.code, 0);
    assert!(run.stdout.contains("dx-app gui"));
    let run = cli::run(&["help".into(), "gui".into()]);
    assert_eq!(run.code, 0);
    assert_eq!(run.stdout, usage);
    let run = cli::run(&[
        "gui".into(),
        "--data-dir".into(),
        "D:\\x".into(),
        "--help".into(),
    ]);
    assert_eq!(run.code, 0);
    assert_eq!(run.stdout, usage);

    assert!(cli::usage_text().contains("dx-app gui"));
    assert!(
        cli::usage_text().contains("help device | proto | session | display | media | input | gui")
    );
}
