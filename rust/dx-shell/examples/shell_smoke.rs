#![recursion_limit = "512"]
//! Real-window smoke example for dx-shell (Stage 7).
//!
//! Launches the native window with the embedded frontend and a stub backend,
//! logging every bridge interaction to a file so an external script can
//! verify: window created, WebView2 built, snapshot/logs round-trip, act
//! round-trip, theme applied, close -> shutdown -> exit.
//!
//! Environment variables:
//! - `DX_SMOKE_LOG`  log file path (default: `<exe dir>/shell_smoke_log.txt`)
//! - `DX_SMOKE_DATA` WebView2 user-data directory (default `<exe dir>/data`)
//! - `DX_SMOKE_CLOSE` close action: `quit` (default) | `tray` | `ask`
//! - `DX_SMOKE_THEME` `dark` (default) | `light`

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dx_shell::{
    ActName, ActReply, Appearance, CloseAction, GuiOptions, HostBackend, OpenDirKind,
    ShutdownReason, UiEvent, WindowGeometry,
};
use serde_json::{json, Value};

struct Stub {
    log_path: PathBuf,
    accepted: bool,
    dark: bool,
    close_action: CloseAction,
    roots: Vec<PathBuf>,
    started: Instant,
    snapshots: u32,
    logs_seen: u32,
}

impl Stub {
    fn log(&self, level: &str, message: &str) {
        let ms = self.started.elapsed().as_millis();
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let _ = writeln!(f, "[{ms:>6}ms] [{level}] {message}");
        }
    }

    fn snapshot_value(&self) -> Value {
        json!({
            "version": "3.0.0-beta.8-smoke",
            "statText": "就绪（dx-shell 真实窗口 smoke）",
            "device": "示例设备（StubBackend）",
            "note": "真实前端 + dx-shell 原生窗口 + dx:// 协议 + wry IPC",
            "dot": "idle",
            "metrics": {"cap": "-", "send": "-", "phone": "-", "lat": "-"},
            "display": "虚拟显示器 1920x1080",
            "gpu": "示例显卡",
            "summary": "1920x1080 · 60 Hz · 8 Mbps",
            "streaming": false,
            "busy": false,
            "form": {
                "mode": "extend", "matchPhone": true, "res": "1920x1080", "resCustom": "",
                "resList": [{"v":"1920x1080","zh":"1920 × 1080"},{"v":"2560x1600","zh":"2560 × 1600"}],
                "custom": false, "w": 2560, "h": 1600, "hz": 60, "hzList": [60, 120, 144],
                "fps": 60, "fpsList": [30, 60, 90], "bitrate": 8, "bitrateList": [4, 8, 12, 16],
                "quality": "balanced", "qualityList": [{"v":"fast","zh":"流畅"},{"v":"balanced","zh":"均衡"},{"v":"sharp","zh":"清晰"}],
                "preset": "p1", "presetList": [{"v":"p1","zh":"默认"}],
                "encoder": "h264", "encList": [{"v":"h264","zh":"H.264"},{"v":"h265","zh":"H.265"}],
                "backend": "auto", "backendList": [{"v":"auto","zh":"自动"}],
                "position": "right", "positionList": [{"v":"right","zh":"右边"},{"v":"left","zh":"左边"},{"v":"custom","zh":"自定义"}],
                "posX": 0, "posY": 0, "rc": "cbr", "rcList": [{"v":"cbr","zh":"CBR"}],
                "vddOffMode": "keep", "vddOffModeList": [{"v":"keep","zh":"保持"}],
                "autoStream": true, "autoStreamWait": 30, "autostart": false,
                "checkPrerelease": false, "checkUpdates": true, "closeAction": "ask",
                "drawMouse": true, "notify": true, "reinstallApk": false,
                "theme": if self.dark { "dark" } else { "light" }, "touch": true
            },
            "driver": {}, "terms": !self.accepted, "ask": null, "update": null,
            "upd": {"state": "idle"}, "updMsg": null, "error": null, "lang": "zh"
        })
    }
}

impl HostBackend for Stub {
    fn snapshot(&mut self) -> Value {
        self.snapshots += 1;
        if self.snapshots == 1 {
            self.log("info", "snapshot served (first)");
        }
        self.snapshot_value()
    }

    fn logs(&mut self, _since: u64) -> Value {
        self.logs_seen += 1;
        if self.logs_seen == 1 {
            self.log("info", "logs served (first)");
        }
        json!([{"n": 1, "t": "03:00:00", "m": "dx-shell smoke log line", "tag": ""}])
    }

    fn act(&mut self, name: ActName, payload: &Value) -> ActReply {
        self.log(
            "info",
            &format!("act {} payload={}", name.as_str(), payload),
        );
        match name {
            ActName::Privacy => ActReply::Value(json!({
                "title": "使用条款与隐私说明",
                "body": "这是 dx-shell 真实窗口 smoke 的桩数据。\n\n用于验证 act(privacy) 往返与条款弹窗渲染。"
            })),
            ActName::AcceptTerms => {
                self.accepted = true;
                ActReply::Bool(true)
            }
            ActName::Set => {
                if payload.get("field").and_then(Value::as_str) == Some("theme") {
                    self.dark = payload.get("value").and_then(Value::as_str) != Some("light");
                    self.log("info", &format!("theme now dark={}", self.dark));
                }
                ActReply::Bool(true)
            }
            ActName::Doc => ActReply::Value(json!({"title": "使用说明", "body": "桩文档"})),
            ActName::ResetSettings | ActName::AutoStream | ActName::Start | ActName::Stop => {
                ActReply::Bool(true)
            }
            ActName::Answer => ActReply::Bool(true),
            other => ActReply::Unimplemented(other.as_str()),
        }
    }

    fn shutdown(&mut self, reason: ShutdownReason) {
        self.log("info", &format!("shutdown reason={reason:?}"));
    }

    fn open_url(&mut self, url: &str) -> bool {
        self.log("info", &format!("open_url {url}"));
        true
    }

    fn open_dir_path(&mut self, path: &Path) -> bool {
        self.log("info", &format!("open_dir_path {}", path.display()));
        true
    }

    fn open_dir_kind(&mut self, which: OpenDirKind) -> bool {
        self.log("info", &format!("open_dir_kind {which:?}"));
        true
    }

    fn allowed_dir_roots(&self) -> Vec<PathBuf> {
        self.roots.clone()
    }

    fn appearance(&self) -> Appearance {
        Appearance { dark: self.dark }
    }

    fn close_action(&self) -> CloseAction {
        self.close_action
    }

    fn saved_geometry(&self) -> Option<WindowGeometry> {
        None
    }

    fn save_geometry(&mut self, geometry: WindowGeometry) {
        self.log("info", &format!("save_geometry {geometry:?}"));
    }

    fn ui_event(&mut self, event: UiEvent) {
        self.log("info", &format!("ui_event {event:?}"));
    }

    fn shell_log(&mut self, level: &str, message: &str) {
        self.log(level, message);
    }
}

fn main() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let log_path = std::env::var_os("DX_SMOKE_LOG")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe_dir.join("shell_smoke_log.txt"));
    let data_dir = std::env::var_os("DX_SMOKE_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe_dir.join("data"));
    let close_action = std::env::var("DX_SMOKE_CLOSE")
        .map(|v| CloseAction::parse(&v))
        .unwrap_or(CloseAction::Quit);
    let dark = std::env::var("DX_SMOKE_THEME")
        .map(|v| v != "light")
        .unwrap_or(true);
    let stream = std::env::var("DX_SMOKE_STREAM")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let _ = std::fs::remove_file(&log_path);
    // Safety net so a failed smoke never leaves a window process behind.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(150));
        std::process::exit(9);
    });
    let roots = vec![exe_dir.clone()];
    let stub = Stub {
        log_path,
        accepted: false,
        dark,
        close_action,
        roots,
        started: Instant::now(),
        snapshots: 0,
        logs_seen: 0,
    };
    let options = GuiOptions {
        minimized: false,
        stream,
        data_dir: Some(data_dir),
        config_path: None,
    };
    match dx_shell::run_gui(options, Box::new(stub)) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("dx-shell smoke failed: {e}");
            std::process::exit(1);
        }
    }
}
