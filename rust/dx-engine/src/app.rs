//! dx-app gui — Stage 7 GUI host backend and command line entry.
//!
//! Implements dx_shell::HostBackend for the native shell: snapshot/log
//! polling, all 31 acts, session orchestration (device, display, capture,
//! touch), the exit/power-off clean-up and window geometry persistence. Pure
//! helpers stay free of any window so the backend can be driven headlessly
//! from tests/stage7_cli.rs.

#![allow(clippy::too_many_lines)]

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::bridge::{
    ActName, ActReply, Appearance, CloseAction, HostBackend, OpenDirKind, ShutdownReason,
    ThemePreference, UiEvent, WindowGeometry,
};
use dx_core::clock::{format_local_log_time, now_unix_ms, SystemClock};
use dx_core::i18n::{resolve_code, Language, SystemLanguage};
use dx_core::log::{Level, LogOptions, Logger};
use dx_core::notify::NotifyKind;
use dx_core::paths::PathResolver;
use dx_core::serde_json::{json, Value};
use dx_core::settings::{load_settings, save_settings, Settings};
use dx_core::GuiOptions;
use dx_core::VERSION;
use dx_device::adb::{Adb, AdbConfig};
use dx_device::apk::{PromptOutcome, UpdateOffer, UpdatePrompt};
use dx_device::devices::{find_device, probe_device};
use dx_device::diagnose::diagnose_ports_with;
use dx_device::messages::{DeviceEvent, DeviceFailure, EventSink};
use dx_device::powershell::PowerShellRunner;
use dx_device::prepare::{prepare_device, PrepareOptions};
use dx_device::transport::CancelToken;
use dx_device::{DEFAULT_COMPONENT, DEFAULT_PACKAGE, HOST_PORT, INPUT_PORT};
use dx_display::ownership::orphan_detach_targets;
use dx_display::types::{ApplyRequest, Position, VddStatus};
use dx_display::DisplayBackend;
use dx_input::auth::AuthMode;
use dx_input::InjectMode;
use dx_lan::LanService;
use dx_media::{
    detect_ddagrab_adapters, gpu_vendor, BackendPreference, Codec, EncoderKind, MediaCapture,
    MediaConfig, MediaLog, RateControl,
};
use dx_protocol::touch::ScreenRect;
use dx_session::capture::CaptureSource;
use dx_session::keep_link::{AdbLinkManager, LinkManager};
use dx_session::media_source::MediaCaptureSource;
use dx_session::note::quality_note;
use dx_session::server::ServerConfig;
use dx_session::session::{SessionConfig, SessionDeps, SessionEventKind, SessionHandle};
use dx_session::state::SessionState;
use dx_session::LogSink;

use crate::cli::tools;
use crate::wireless::{
    info_json, is_device_trusted, pair_error_text, usb_device_json, wifi_device_json, WifiTarget,
    WirelessState, UNTRUSTED_DEVICE,
};

/// Application release date shown next to the version in the page footer,
/// in the About dialog and in the manual header.
///
/// The asset files under assets/ were captured from the old Python host and
/// still carry its hard-coded version header; the About/Manual bodies are
/// patched at runtime with the real workspace version ([VERSION]) and this
/// date. Update this constant together with the workspace version when
/// cutting a release.
pub const APP_DATE: &str = "2026-12-31";
/// Version of the privacy policy / terms document (persisted in settings).
pub const PRIVACY_VERSION: &str = "1";
/// Maximum number of log lines kept in memory.
pub const LOG_RING_MAX: usize = 4000;
/// Maximum number of log lines returned by one logs call.
pub const LOG_PAGE_MAX: usize = 800;
/// How long the page has to answer an install question before the default applies.
pub const ASK_TIMEOUT: Duration = Duration::from_secs(300);
/// Session start timeout.
pub const START_TIMEOUT: Duration = Duration::from_secs(5);
/// Session stop timeout.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Session supervisor shutdown timeout.
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// Interval between adb devices refreshes in the GUI.
pub const DEVICE_PROBE_INTERVAL: Duration = Duration::from_secs(4);
/// How long a wireless session stays alive after the phone's connection drops
/// without an explicit `app_gone` notice, waiting for the phone to reconnect.
pub const WIRELESS_RECONNECT_GRACE: Duration = Duration::from_secs(30);
/// How often the PC repeats its `connect_req` datagram while waiting for the
/// phone to dial in. UDP is best-effort, so a lost packet must not strand the
/// user on both sides waiting for each other.
pub const WIRELESS_CONNECT_RESEND_INTERVAL: Duration = Duration::from_secs(1);
/// How long the engine waits for the phone to dial in after the user asked to
/// start a wireless session. A phone that is off or unreachable must not keep
/// the app in the waiting state until the user presses Stop by hand.
pub const WIRELESS_WAIT_TIMEOUT: Duration = Duration::from_secs(60);
/// Poll interval of the session monitor thread.
const SESSION_MONITOR_TICK: Duration = Duration::from_millis(400);
/// Repository URL shown in documentation dialogs.
pub const REPO_URL: &str = "https://github.com/Blank2007/DroidExtend";
/// Issue tracker URL shown in documentation dialogs.
pub const ISSUES_URL: &str = "https://github.com/Blank2007/DroidExtend/issues";

const RESOLUTIONS: [(u32, u32); 22] = [
    (1280, 720),
    (1600, 720),
    (1600, 900),
    (1920, 864),
    (1920, 1080),
    (1920, 1200),
    (2000, 1200),
    (2160, 1080),
    (2280, 1080),
    (2340, 1080),
    (2400, 1080),
    (2412, 1080),
    (2560, 1440),
    (2560, 1600),
    (2700, 1224),
    (2712, 1220),
    (2800, 1260),
    (3040, 1440),
    (3120, 1440),
    (3200, 1440),
    (3200, 2136),
    (3840, 2160),
];
const HZ_CHOICES: [u32; 8] = [30, 60, 75, 90, 120, 144, 165, 240];
const FPS_CHOICES: [u32; 10] = [24, 30, 40, 48, 50, 60, 75, 90, 120, 144];
const BITRATE_CHOICES: [u32; 13] = [4, 6, 8, 10, 12, 16, 20, 25, 30, 40, 50, 80, 120];
const QUALITY_CHOICES: [u32; 12] = [14, 16, 17, 18, 20, 22, 23, 24, 26, 28, 32, 36];
const POSITIONS: [(&str, &str, &str); 3] = [
    ("right", "右侧", "Right"),
    ("left", "左侧", "Left"),
    ("custom", "自定义", "Custom"),
];
const BACKENDS: [(&str, &str, &str); 3] = [
    ("auto", "自动", "Auto"),
    ("native", "原生采集", "Native"),
    ("ffmpeg", "ffmpeg", "ffmpeg"),
];
const RATE_CONTROL: [(&str, &str, &str); 2] = [
    ("vbr", "VBR 平均码率", "VBR"),
    ("cbr", "CBR 固定码率", "CBR"),
];
const OFF_MODES: [(&str, &str, &str); 2] = [
    ("deep", "开机时连设备一起关掉", "Turn the device itself off"),
    (
        "desk",
        "设备留着，但不放到桌面上",
        "Keep the device, just keep it off the desktop",
    ),
];
const NOTIFY_KINDS: [&str; 7] = [
    "stream", "manual", "fail", "driver", "update", "apk", "misc",
];
const ENCODERS: [(&str, &str); 12] = [
    ("h264_nvenc", "NVIDIA NVENC · H.264"),
    ("hevc_nvenc", "NVIDIA NVENC · HEVC"),
    ("av1_nvenc", "NVIDIA NVENC · AV1"),
    ("h264_amf", "AMD AMF · H.264"),
    ("hevc_amf", "AMD AMF · HEVC"),
    ("av1_amf", "AMD AMF · AV1"),
    ("h264_qsv", "Intel QSV · H.264"),
    ("hevc_qsv", "Intel QSV · HEVC"),
    ("av1_qsv", "Intel QSV · AV1"),
    ("libx264", "CPU x264（兼容性最好）"),
    ("libx265", "CPU x265"),
    ("libsvtav1", "CPU SVT-AV1"),
];
const NVENC_PRESETS: [&str; 7] = ["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
const X264_PRESETS: [&str; 6] = [
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
];

// ----------------------------------------------------------------------------
// small language / value helpers
// ----------------------------------------------------------------------------

fn pick(lang: &str, zh: &'static str, en: &'static str) -> &'static str {
    if lang == "en" {
        en
    } else {
        zh
    }
}

fn custom_label(lang: &str) -> &'static str {
    pick(lang, "自定义", "Custom")
}

fn lang_obj(lang: &str) -> Language {
    if lang == "en" {
        Language::En
    } else {
        Language::Zh
    }
}

fn caption_list(items: &[(&str, &str, &str)]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|(v, zh, en)| json!({"v": v, "zh": zh, "en": en}))
            .collect(),
    )
}

fn parse_res(text: &str) -> Option<(u32, u32)> {
    let lower = text.trim().to_ascii_lowercase();
    let (w, h) = lower.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn value_u32(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|x| u32::try_from(x).ok()).or_else(|| {
            n.as_f64()
                .filter(|f| *f >= 0.0 && f.fract() == 0.0 && *f <= f64::from(u32::MAX))
                .map(|f| f as u32)
        }),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn value_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n
            .as_i64()
            .and_then(|x| i32::try_from(x).ok())
            .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i32)),
        Value::String(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

fn value_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_f64().map(|f| f != 0.0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Some(true),
            "0" | "false" | "off" | "no" | "" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn value_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Collapse a multi-line error into one readable line for the log.
///
/// Driver errors used to be cut at their first line, which for pnputil was
/// just the "Microsoft PnP 工具" banner; joining the non-empty lines keeps the
/// actual reason (and any PowerShell fallback detail) visible.
fn message_summary(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn failure_text(f: &DeviceFailure, lang: &str) -> String {
    let l = lang_obj(lang);
    let text = f.text(l);
    if text.trim().is_empty() {
        f.diagnostic()
    } else {
        text.to_string()
    }
}

/// Builds a console-program command that never flashes a console window.
#[cfg(windows)]
fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new(program);
    cmd.creation_flags(0x0800_0000);
    cmd
}

/// Builds a console-program command that never flashes a console window.
#[cfg(not(windows))]
fn hidden_command(program: &str) -> Command {
    Command::new(program)
}

/// Opens a URL or directory through the shell without spawning cmd.exe.
fn shell_open_external(target: &str) -> bool {
    #[cfg(windows)]
    {
        dx_core::win::shell_open(target)
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
}

/// Detects the Windows display language via the registry locale name.
fn detect_system_language() -> SystemLanguage {
    // Deterministic override for tests and localized-runner diagnostics:
    // `DX_SYSTEM_LANG=en` / `DX_SYSTEM_LANG=zh` skips the registry lookup.
    if let Ok(value) = std::env::var("DX_SYSTEM_LANG") {
        let value = value.trim().to_ascii_lowercase();
        if value.starts_with("en") {
            return SystemLanguage::English;
        }
        if value.starts_with("zh") {
            return SystemLanguage::Chinese;
        }
    }
    if let Ok(out) = hidden_command("reg")
        .args([
            "query",
            r"HKCU\Control Panel\International",
            "/v",
            "LocaleName",
        ])
        .stderr(Stdio::null())
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        if text.contains("zh-") || text.contains("zh_") || text.contains(" zh") {
            return SystemLanguage::Chinese;
        }
        if text.contains("reg_sz") {
            return SystemLanguage::English;
        }
    }
    SystemLanguage::Chinese
}

/// Reads AppsUseLightTheme from the registry; defaults to dark when unknown.
fn detect_system_dark() -> bool {
    if let Ok(out) = hidden_command("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .stderr(Stdio::null())
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pos) = text.find("0x") {
            return text[pos + 2..].trim_start().starts_with('0');
        }
    }
    true
}

// ----------------------------------------------------------------------------
// shared state between the UI thread and worker threads
// ----------------------------------------------------------------------------

#[derive(Clone)]
struct LogLine {
    n: u64,
    t: String,
    m: String,
    tag: &'static str,
}

#[derive(Clone)]
struct Metrics {
    cap: String,
    send: String,
    phone: String,
    lat: String,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            cap: "-".into(),
            send: "-".into(),
            phone: "-".into(),
            lat: "-".into(),
        }
    }
}

#[derive(Clone)]
struct AskRec {
    id: u64,
    kind: String,
    payload: Value,
    answer: Option<bool>,
}

/// An automatic update offer waiting to be shown by the GUI thread.
struct AutoUpdateOffer {
    key: String,
    info: Value,
}

struct Inner {
    logs: VecDeque<LogLine>,
    seq: u64,
    ask: Option<AskRec>,
    ask_seq: u64,
    stat: &'static str,
    busy: bool,
    streaming: bool,
    did_stream: bool,
    closing: bool,
    shutdown_done: bool,
    auto_cancel: bool,
    dot: &'static str,
    note: String,
    device: String,
    display: String,
    display_target: Option<String>,
    stream_size: Option<(u32, u32)>,
    gpu: String,
    /// Whether the startup "采集显卡: ..." log line has been written for the
    /// current session (the capture GPU is only known once capture starts).
    gpu_logged: bool,
    /// GPUs found for the capture-GPU picker (`(adapter, GPU name)`).
    gpu_choices: Vec<(u32, String)>,
    metrics: Metrics,
    driver: Value,
    session: Option<Arc<SessionHandle>>,
    serial: Option<String>,
    fatal: Option<String>,
    update: Value,
    upd: Value,
    upd_msg: Value,
    /// True while the background release check is running.
    upd_check_busy: bool,
    /// True while the update download / installer handoff is running.
    upd_dl_busy: bool,
    /// Set once the installer has been launched; the shell quits and the
    /// shutdown path skips disabling the VDD device node (legacy `skip_vdd_off`).
    quit_for_update: bool,
    /// Automatic check result waiting for the next `snapshot` tick.
    upd_auto_pending: Option<AutoUpdateOffer>,
    /// Bitrate cap requested by the linkspeed tool; applied on the GUI thread.
    pending_bitrate_cap: Option<u32>,
    /// Last known `settings.bitrate_mbps`, readable from worker threads.
    bitrate_mbps: u32,
    /// Enabled notification categories (`Settings::notify_enabled` snapshot),
    /// indexed like [`NotifyKind::ALL`].
    notify_ok: [bool; 7],
    /// Recently delivered notifications for the 30-second duplicate guard.
    notify_recent: Vec<(Instant, NotifyKind, String, String)>,
    /// Repository announcement entries from the last successful fetch / cache.
    ann_items: Vec<dx_update::announce::Item>,
    /// Unix seconds of the last successful announcement fetch.
    ann_fetched_at: u64,
    /// Read state plus last check time and error.
    ann_state: dx_update::announce::State,
    /// True while the background announcement check is running.
    ann_busy: bool,
    /// Unseen-announcement id set already offered (auto dialog + Windows
    /// notification) during this run.
    ann_offered: String,
    /// True while the page should open the announcement dialog on its next
    /// poll; cleared as soon as every visible announcement is read.
    ann_auto_show: bool,
    /// Last `adb devices` rows that are ready to use (USB device list).
    usb_devices: Vec<Value>,
    /// Cancellation flag while a wireless start is waiting for the phone to
    /// present its pairing token (set by "stop" / shutdown).
    wireless_wait: Option<Arc<AtomicBool>>,
    /// Display name of the paired phone in the current wireless wait/session.
    wireless_name: Option<String>,
    /// While a wireless session waits for a dropped phone to come back: the
    /// instant the grace period ends. `None` outside the grace period.
    reconnect_deadline: Option<Instant>,
}

struct Shared {
    inner: Mutex<Inner>,
    cond: Condvar,
    logger: Option<Logger>,
    /// When false (the default) diagnostic lines (capture stderr detail,
    /// mouse-shape tracking, shell internals) are dropped from both the file
    /// log and the in-memory ring so the output matches the 2.x format.
    verbose: AtomicBool,
    /// Latest `settings.touch`; read by the keep-link repair thread so it
    /// rebuilds only the reverse tunnels that are actually needed (stage 17).
    touch_flag: Arc<AtomicBool>,
}

fn lock_inner(shared: &Shared) -> MutexGuard<'_, Inner> {
    shared.inner.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                logs: VecDeque::new(),
                seq: 0,
                ask: None,
                ask_seq: 0,
                stat: "ready",
                busy: false,
                streaming: false,
                did_stream: false,
                closing: false,
                shutdown_done: false,
                auto_cancel: false,
                dot: "idle",
                note: String::new(),
                device: String::new(),
                display: String::new(),
                display_target: None,
                stream_size: None,
                gpu: String::new(),
                gpu_logged: false,
                gpu_choices: Vec::new(),
                metrics: Metrics::default(),
                driver: json!({"state": "unknown", "instance": "", "enabled": false}),
                session: None,
                serial: None,
                fatal: None,
                update: Value::Null,
                upd: json!({"state": "idle"}),
                upd_msg: Value::Null,
                upd_check_busy: false,
                upd_dl_busy: false,
                quit_for_update: false,
                upd_auto_pending: None,
                pending_bitrate_cap: None,
                bitrate_mbps: 0,
                notify_ok: [false; 7],
                notify_recent: Vec::new(),
                ann_items: Vec::new(),
                ann_fetched_at: 0,
                ann_state: dx_update::announce::State::default(),
                ann_busy: false,
                ann_offered: String::new(),
                ann_auto_show: false,
                usb_devices: Vec::new(),
                wireless_wait: None,
                wireless_name: None,
                reconnect_deadline: None,
            }),
            cond: Condvar::new(),
            logger: None,
            verbose: AtomicBool::new(false),
            touch_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Appends one log line to the ring (and the file log when enabled).
    ///
    /// Diagnostic entries (`debug` level from the shell, or `[native]` /
    /// `[ffmpeg]` stderr detail) are only recorded when `verbose` is on;
    /// otherwise the output stays at the 2.x level of detail.
    fn log(&self, level: &str, msg: &str) {
        let diagnostic = level == "debug" || msg.starts_with("  [");
        if diagnostic && !self.verbose.load(Ordering::Relaxed) {
            return;
        }
        let tag: &'static str = match level {
            "ok" => "ok",
            "err" => "err",
            _ => "",
        };
        if let Some(logger) = &self.logger {
            match level {
                "err" => logger.error(msg),
                "warn" => logger.warn(msg),
                "debug" => logger.debug(msg),
                _ => logger.info(msg),
            }
        }
        let mut g = lock_inner(self);
        g.seq += 1;
        let n = g.seq;
        g.logs.push_back(LogLine {
            n,
            t: format_local_log_time(now_unix_ms()),
            m: msg.to_string(),
            tag,
        });
        while g.logs.len() > LOG_RING_MAX {
            g.logs.pop_front();
        }
    }

    /// Refreshes the cached notification switches from `settings`.
    fn set_notify_prefs(&self, settings: &Settings) {
        let mut g = lock_inner(self);
        for (slot, kind) in g.notify_ok.iter_mut().zip(NotifyKind::ALL) {
            *slot = settings.notify_enabled(kind);
        }
    }

    fn ask(&self, kind: &str, payload: Value, timeout: Duration) -> Option<bool> {
        let id = {
            let mut g = lock_inner(self);
            g.ask_seq += 1;
            let id = g.ask_seq;
            g.ask = Some(AskRec {
                id,
                kind: kind.to_string(),
                payload,
                answer: None,
            });
            id
        };
        let deadline = Instant::now() + timeout;
        let mut g = lock_inner(self);
        loop {
            match g.ask.as_ref() {
                Some(rec) if rec.id == id => {
                    if let Some(answer) = rec.answer {
                        g.ask = None;
                        return Some(answer);
                    }
                }
                _ => return None,
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let wait = deadline - now;
            g = match self.cond.wait_timeout(g, wait) {
                Ok((guard, _)) => guard,
                Err(poison) => poison.into_inner().0,
            };
        }
        if g.ask.as_ref().map(|r| r.id == id).unwrap_or(false) {
            g.ask = None;
        }
        None
    }

    fn answer_ask(&self, id: u64, ok: bool) -> bool {
        let mut g = lock_inner(self);
        match g.ask.as_mut() {
            Some(rec) if rec.id == id && rec.answer.is_none() => {
                rec.answer = Some(ok);
                self.cond.notify_all();
                true
            }
            _ => false,
        }
    }
}

// ----------------------------------------------------------------------------
// worker context
// ----------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) root: PathBuf,
    pub(crate) data_dir: PathBuf,
    resolver: PathResolver,
    pub(crate) lang: &'static str,
    shared: Arc<Shared>,
    /// True when the backend runs without a window (tests never open apps).
    pub(crate) headless: bool,
}

impl Ctx {
    pub(crate) fn log(&self, level: &str, msg: &str) {
        self.shared.log(level, msg);
    }

    pub(crate) fn adb(&self) -> Result<Adb, String> {
        Adb::new(AdbConfig::from_root(&self.root))
            .map_err(|e| format!("{}: {e}", pick(self.lang, "adb 不可用", "adb unavailable")))
    }

    pub(crate) fn display(&self) -> DisplayBackend {
        DisplayBackend::from_resolver(&self.resolver)
    }

    /// True while a screen stream is running (used by the linkspeed tool).
    pub(crate) fn streaming(&self) -> bool {
        lock_inner(&self.shared).streaming
    }

    /// Most recent log lines in the legacy `[HH:MM:SS] message` form.
    pub(crate) fn recent_log_lines(&self, limit: usize) -> Vec<String> {
        let g = lock_inner(&self.shared);
        let start = g.logs.len().saturating_sub(limit);
        g.logs
            .iter()
            .skip(start)
            .map(|l| format!("[{}] {}", l.t, l.m))
            .collect()
    }

    /// Requests a bitrate cap from the linkspeed tool. Returns true when the
    /// current setting is above the cap and will be lowered by the GUI thread.
    pub(crate) fn apply_bitrate_cap(&self, cap: u32) -> bool {
        let mut g = lock_inner(&self.shared);
        g.pending_bitrate_cap = Some(cap);
        g.bitrate_mbps > cap
    }
}

struct GuiPrompt {
    ctx: Ctx,
}

impl UpdatePrompt for GuiPrompt {
    fn confirm(&mut self, offer: &UpdateOffer) -> PromptOutcome {
        let new_name = offer
            .local_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| offer.local_code.to_string());
        self.ctx.log(
            "info",
            &format!(
                "手机端 App 是旧的（{}），程序里带的是 {}",
                offer.installed_code, new_name
            ),
        );
        let payload = json!({
            "old": offer.installed_code,
            "new": offer.local_code,
            "name": new_name,
        });
        match self.ctx.shared.ask("installApp", payload, ASK_TIMEOUT) {
            Some(true) => PromptOutcome::Yes,
            Some(false) => PromptOutcome::No,
            None => PromptOutcome::TimedOut,
        }
    }
}

struct GuiSink {
    ctx: Ctx,
}

impl EventSink for GuiSink {
    fn event(&self, event: &DeviceEvent) {
        let lang = lang_obj(self.ctx.lang);
        let rendered = event.render(lang);
        let text = rendered.text(lang);
        if !text.trim().is_empty() {
            self.ctx.log("info", text);
        }
    }
}

/// Parses the `capture_gpu` setting (`"<adapter>|<gpu name>"`, empty = auto).
fn parse_capture_gpu(raw: &str) -> Option<(u32, String)> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (adapter, name) = raw.split_once('|')?;
    let adapter: u32 = adapter.trim().parse().ok()?;
    Some((adapter, name.trim().to_string()))
}

/// Formats one capture-GPU choice value (`"<adapter>|<gpu name>"`).
fn capture_gpu_value(adapter: u32, name: &str) -> String {
    format!("{}|{}", adapter, name.trim())
}

/// Probes the GPUs usable for capture: native outputs first, then the cheap
/// ddagrab adapter pass. Returns `(adapter, GPU name)` pairs; an empty list
/// means only "Auto" is offered.
fn probe_gpu_choices(root: &Path) -> Vec<(u32, String)> {
    let mut choices: Vec<(u32, String)> = Vec::new();
    let mut push = |adapter: u32, name: &str| {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if !choices
            .iter()
            .any(|(a, n)| *a == adapter && n.eq_ignore_ascii_case(name))
        {
            choices.push((adapter, name.to_string()));
        }
    };
    let config = MediaConfig {
        root: root.to_path_buf(),
        ..MediaConfig::default()
    };
    let log: MediaLog = Arc::new(|_: &str| {});
    let capture = MediaCapture::new(config, log, None);
    if let Ok(outputs) = capture.list_native_outputs() {
        for out in &outputs {
            push(out.adapter, &out.gpu);
        }
    }
    let ffmpeg = MediaConfig {
        root: root.to_path_buf(),
        ..MediaConfig::default()
    }
    .ffmpeg_exe_path();
    if ffmpeg.is_file() {
        for (adapter, name) in detect_ddagrab_adapters(&ffmpeg, Duration::from_millis(1200)) {
            push(adapter, &name);
        }
    }
    choices.sort_by_key(|(a, n)| (*a, n.to_lowercase()));
    choices
}

/// Builds the capture-GPU dropdown items: "Auto" plus every probed GPU and the
/// currently stored value (so a saved choice never disappears from the list).
fn gpu_choice_list(lang: &str, choices: &[(u32, String)], current: &str) -> Vec<Value> {
    let label = |adapter: u32, name: &str| {
        if lang == "en" {
            format!("GPU {adapter} · {name}")
        } else {
            format!("显卡 {adapter} · {name}")
        }
    };
    let mut items: Vec<Value> =
        vec![json!({"v": "", "label": pick(lang, "自动（推荐）", "Auto (recommended)")})];
    let mut seen_current = current.is_empty();
    for (adapter, name) in choices {
        let value = capture_gpu_value(*adapter, name);
        if value == current {
            seen_current = true;
        }
        items.push(json!({"v": value, "label": label(*adapter, name)}));
    }
    if !seen_current {
        if let Some((adapter, name)) = parse_capture_gpu(current) {
            items.push(json!({"v": current, "label": label(adapter, &name)}));
        }
    }
    items
}

/// Label shown on the main page for the capture GPU / capture mode the saved
/// settings will use on the next start.
fn capture_label_from_settings(
    lang: &str,
    settings: &Settings,
    choices: &[(u32, String)],
) -> String {
    let kind = EncoderKind::from_encoder(&settings.encoder);
    if !kind.is_hardware() || settings.backend == "gdigrab" {
        return pick(lang, "gdigrab（软件采集）", "gdigrab (software)").to_string();
    }
    if let Some((adapter, name)) = parse_capture_gpu(&settings.capture_gpu) {
        return choices
            .iter()
            .find(|(a, _)| *a == adapter)
            .map_or(name, |(_, n)| n.clone());
    }
    if let Some(want) = kind.preferred_vendor() {
        if let Some((_, name)) = choices.iter().find(|(_, n)| gpu_vendor(n) == want) {
            return name.clone();
        }
    }
    choices
        .first()
        .map_or_else(String::new, |(_, name)| name.clone())
}

/// Label for the capture mode of a running (or just-started) session: the
/// reported GPU name when there is one, otherwise a mode label such as
/// `gdigrab (software)` so a fallback never leaves a stale GPU name on screen.
fn capture_label_from_live(lang: &str, gpu: Option<&str>, backend: Option<&str>) -> Option<String> {
    if let Some(gpu) = gpu.map(str::trim).filter(|gpu| !gpu.is_empty()) {
        return Some(gpu.to_string());
    }
    match backend.map(str::trim) {
        Some("native") => Some(pick(lang, "原生采集", "Native capture").to_string()),
        Some("ddagrab") => {
            Some(pick(lang, "ddagrab（硬件采集）", "ddagrab (hardware)").to_string())
        }
        Some("gdigrab") => {
            Some(pick(lang, "gdigrab（软件采集）", "gdigrab (software)").to_string())
        }
        Some(other) if !other.is_empty() => Some(other.to_string()),
        _ => None,
    }
}

// ----------------------------------------------------------------------------
// backend
// ----------------------------------------------------------------------------

/// Application-layer backend handed to the native shell.
pub struct GuiBackend {
    resolver: PathResolver,
    settings: Settings,
    settings_path: PathBuf,
    data_dir: PathBuf,
    root: PathBuf,
    lang: &'static str,
    system_lang: SystemLanguage,
    system_dark: bool,
    shared: Arc<Shared>,
    stream_on_start: bool,
    auto_started: bool,
    headless: bool,
    background_started: bool,
    stop_probe: Arc<AtomicBool>,
    started_at: Instant,
    auto_update_checked: bool,
    auto_announce_checked: bool,
    test_quit_at: Option<Instant>,
    /// Wireless LAN service and the selected device ids (stage 2).
    wireless: WirelessState,
}

/// Test/automation hook: when set to a positive number of milliseconds the GUI
/// asks the shell to quit gracefully after that long. Automated tests use it to
/// close an elevated instance that a non-elevated test process cannot signal.
const TEST_AUTO_QUIT_ENV: &str = "DX_TEST_AUTO_QUIT_MS";

fn parse_auto_quit_ms(raw: Option<&str>) -> Option<u64> {
    let ms: u64 = raw?.trim().parse().ok()?;
    (ms > 0).then_some(ms)
}

fn auto_quit_at() -> Option<Instant> {
    let ms = parse_auto_quit_ms(std::env::var(TEST_AUTO_QUIT_ENV).ok().as_deref())?;
    Some(Instant::now() + Duration::from_millis(ms))
}

impl GuiBackend {
    /// Builds a backend from a resolver and shell options.
    ///
    /// Headless mode suppresses file logging and every background thread so
    /// unit tests never touch the system (registry, schtasks, adb, display).
    pub fn new(resolver: PathResolver, options: &GuiOptions, headless: bool) -> Self {
        let settings_path = resolver.settings_path();
        let data_dir = resolver.data_dir();
        let root = resolver.root().to_path_buf();
        let mut shared = Shared::new();
        let mut load_error: Option<String> = None;
        let mut settings = match load_settings(&settings_path) {
            Ok(outcome) => outcome.settings,
            Err(err) => {
                load_error = Some(err.to_string());
                Settings::defaults()
            }
        };
        settings.install_apk = true;
        let verbose = settings.log_verbose;
        shared.verbose.store(verbose, Ordering::Relaxed);
        shared.touch_flag.store(settings.touch, Ordering::Relaxed);
        shared.set_notify_prefs(&settings);
        if !headless {
            let logger = Logger::open(
                resolver.log_path(),
                "gui",
                LogOptions {
                    min_level: if verbose { Level::Debug } else { Level::Info },
                    local_time: true,
                    show_level: verbose,
                    ..LogOptions::default()
                },
            );
            shared.logger = Some(logger);
        }
        let shared = Arc::new(shared);
        if let Some(err) = &load_error {
            shared.log("err", &format!("读取设置失败: {err}"));
        }
        let system_lang = detect_system_language();
        let lang = resolve_code(&settings.language, system_lang);
        let system_dark = detect_system_dark();
        let ann_cache = dx_update::announce::load_cached_items(&data_dir);
        let ann_state = dx_update::announce::read_state(&data_dir);
        {
            let mut g = lock_inner(&shared);
            g.bitrate_mbps = settings.bitrate_mbps;
            if let Some((items, fetched_at)) = ann_cache {
                g.ann_items = items;
                g.ann_fetched_at = fetched_at;
            }
            g.ann_state = ann_state;
            // Show the saved capture GPU / software fallback immediately; the
            // background probe refreshes the label once adapter names arrive.
            let label = capture_label_from_settings(lang, &settings, &g.gpu_choices);
            if !label.is_empty() {
                g.gpu = label;
            }
        }
        let backend = Self {
            resolver,
            settings,
            settings_path,
            data_dir,
            root,
            lang,
            system_lang,
            system_dark,
            shared,
            stream_on_start: options.stream,
            auto_started: false,
            headless,
            background_started: false,
            stop_probe: Arc::new(AtomicBool::new(false)),
            started_at: Instant::now(),
            auto_update_checked: false,
            auto_announce_checked: false,
            test_quit_at: auto_quit_at(),
            wireless: WirelessState::new(),
        };
        backend.log("info", &format!("DroidExtend v{VERSION} 启动"));
        backend
    }

    /// Creates a backend for the real process environment.
    pub fn open(options: &GuiOptions) -> Self {
        Self::new(PathResolver::from_process(), options, false)
    }

    /// Loads settings from an explicit file (`--config`) instead of
    /// `<data-dir>/settings.json`.
    ///
    /// When the file cannot be read the previous settings stay in effect and
    /// the failure is logged.
    pub fn use_settings_file(&mut self, path: PathBuf) {
        self.settings_path = path.clone();
        match load_settings(&path) {
            Ok(outcome) => {
                self.settings = outcome.settings;
                self.settings.install_apk = true;
                let verbose = self.settings.log_verbose;
                self.shared.verbose.store(verbose, Ordering::Relaxed);
                self.shared
                    .touch_flag
                    .store(self.settings.touch, Ordering::Relaxed);
                self.shared.set_notify_prefs(&self.settings);
            }
            Err(err) => {
                self.log(
                    "err",
                    &format!("读取设置文件失败 {}: {err}", path.display()),
                );
            }
        }
    }

    fn log(&self, level: &str, msg: &str) {
        self.shared.log(level, msg);
    }

    /// Applies the current `log_verbose` setting to the live logger and ring.
    fn apply_log_settings(&self) {
        let verbose = self.settings.log_verbose;
        self.shared.verbose.store(verbose, Ordering::Relaxed);
        if let Some(logger) = &self.shared.logger {
            logger.set_min_level(if verbose { Level::Debug } else { Level::Info });
            logger.set_show_level(verbose);
        }
    }

    fn ctx(&self) -> Ctx {
        Ctx {
            root: self.root.clone(),
            data_dir: self.data_dir.clone(),
            resolver: self.resolver.clone(),
            lang: self.lang,
            shared: Arc::clone(&self.shared),
            headless: self.headless,
        }
    }

    /// Starts the background device/driver probe and the last-run self-heal.
    pub fn start_background(&mut self) {
        if self.headless || self.background_started {
            return;
        }
        self.background_started = true;
        let ctx = self.ctx();
        let stop = Arc::clone(&self.stop_probe);
        thread::Builder::new()
            .name("dx-probe".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let (device, usb_devices) = probe_devices(&ctx);
                    let status = ctx.display().status();
                    let set_display = status.adapter.as_ref().map(|a| a.name.clone());
                    {
                        let mut g = lock_inner(&ctx.shared);
                        g.device = device;
                        g.usb_devices = usb_devices;
                        refresh_driver_locked(&mut g, &status);
                        if g.display.is_empty() {
                            if let Some(name) = set_display {
                                g.display = name;
                            }
                        }
                    }
                    for _ in 0..40 {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .ok();
        let ctx = self.ctx();
        thread::Builder::new()
            .name("dx-lastrun".into())
            .spawn(move || {
                let display = ctx.display();
                let mut lines: Vec<String> = Vec::new();
                {
                    let mut push = |s: &str| lines.push(s.to_string());
                    let _ = dx_display::selfheal::check_last_run(
                        display.vdd(),
                        &ctx.data_dir,
                        &mut push,
                    );
                }
                for line in lines {
                    ctx.log("info", &line);
                }
                let status = display.status();
                let mut g = lock_inner(&ctx.shared);
                refresh_driver_locked(&mut g, &status);
            })
            .ok();
        let ctx = self.ctx();
        let stop = Arc::clone(&self.stop_probe);
        thread::Builder::new()
            .name("dx-gpu-probe".into())
            .spawn(move || {
                // Let the window and the first device probe settle first.
                for _ in 0..12 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                // Probing starts ffmpeg processes; wait until no stream is
                // starting or running so it cannot disturb the first frame.
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let idle = {
                        let g = lock_inner(&ctx.shared);
                        !g.streaming && !g.busy
                    };
                    if idle {
                        thread::sleep(Duration::from_millis(400));
                        let still_idle = {
                            let g = lock_inner(&ctx.shared);
                            !g.streaming && !g.busy
                        };
                        if still_idle {
                            break;
                        }
                    } else {
                        thread::sleep(Duration::from_millis(500));
                    }
                }
                let choices = probe_gpu_choices(&ctx.root);
                if !choices.is_empty() && !stop.load(Ordering::Relaxed) {
                    lock_inner(&ctx.shared).gpu_choices = choices;
                }
            })
            .ok();
    }

    /// Stops the background probe thread.
    pub fn stop_background(&mut self) {
        self.stop_probe.store(true, Ordering::Relaxed);
    }

    /// Keeps the touch reverse tunnel (`tcp:27184`) in step with the live touch
    /// server while streaming. With touch off no tunnel is kept: there is no
    /// listener on the host, and the phone's input client writing into the dead
    /// tunnel would stall the USB link for ~2 s on every tap (stage 17).
    fn sync_touch_reverse(&mut self) {
        if self.headless {
            return;
        }
        let (streaming, serial) = {
            let g = lock_inner(&self.shared);
            (g.streaming, g.serial.clone())
        };
        let Some(serial) = serial.filter(|_| streaming) else {
            return;
        };
        // Wireless sessions have no adb device behind them: the phone opens
        // the touch connection itself, so there is no reverse tunnel to sync.
        if serial.starts_with("wifi:") {
            return;
        }
        let Ok(adb) = Adb::new(AdbConfig::from_root(&self.root)) else {
            return;
        };
        let cancel = CancelToken::new();
        let result = if self.settings.touch {
            adb.reverse(&serial, INPUT_PORT, INPUT_PORT, &cancel)
        } else {
            adb.reverse_remove(&serial, INPUT_PORT, &cancel)
        };
        if let Err(err) = result {
            self.log(
                "err",
                &format!(
                    "{}: {err}",
                    pick(
                        self.lang,
                        "同步触摸端口转发失败",
                        "Failed to sync the touch reverse tunnel"
                    )
                ),
            );
        }
    }
}

impl Drop for GuiBackend {
    fn drop(&mut self) {
        if let Some(logger) = &self.shared.logger {
            logger.flush();
        }
    }
}

impl GuiBackend {
    fn terms_pending(&self) -> bool {
        self.settings.privacy_accepted != PRIVACY_VERSION
    }

    fn save_now(&mut self) -> bool {
        match save_settings(&self.settings_path, &self.settings) {
            Ok(_) => {
                self.shared.set_notify_prefs(&self.settings);
                true
            }
            Err(err) => {
                self.log("err", &format!("保存设置失败: {err}"));
                false
            }
        }
    }

    fn spawn_worker(&mut self, f: impl FnOnce(Ctx) + Send + 'static) -> bool {
        {
            let mut g = lock_inner(&self.shared);
            if g.busy {
                drop(g);
                self.log(
                    "err",
                    pick(
                        self.lang,
                        "有操作正在进行，请稍候。",
                        "Another operation is running, please wait.",
                    ),
                );
                return false;
            }
            g.busy = true;
        }
        let ctx = self.ctx();
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            f(ctx);
            let mut g = lock_inner(&shared);
            g.busy = false;
        });
        true
    }

    /// Applies a bitrate cap requested by the linkspeed tool.
    fn pump_bitrate_cap(&mut self) {
        let cap = lock_inner(&self.shared).pending_bitrate_cap.take();
        if let Some(cap) = cap {
            if self.settings.bitrate_mbps > cap {
                self.settings.bitrate_mbps = cap;
                let _ = self.save_now();
                self.log(
                    "err",
                    &format!("当前码率上限高于链路可承载，已自动下调到 {cap} Mbps"),
                );
            }
        }
    }

    /// Starts the automatic update check once per run, a few seconds after
    /// start-up, when the setting is enabled and the terms are accepted.
    fn maybe_auto_check_update(&mut self) {
        if self.headless || self.auto_update_checked || !self.background_started {
            return;
        }
        if self.started_at.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.auto_update_checked = true;
        if !self.settings.check_updates || self.terms_pending() {
            return;
        }
        let _ = self.start_check_update(false);
    }

    /// Starts the automatic announcement check once per run, 8 seconds after
    /// start-up (staggered behind the 3-second update check), when enabled.
    fn maybe_auto_check_announcements(&mut self) {
        if self.headless || self.auto_announce_checked || !self.background_started {
            return;
        }
        if self.started_at.elapsed() < Duration::from_secs(8) {
            return;
        }
        self.auto_announce_checked = true;
        if !self.settings.check_announcements || self.terms_pending() {
            return;
        }
        let _ = self.start_check_announcements(false);
    }

    /// Re-checks the announcement document every 6 hours after the first check.
    fn maybe_periodic_check_announcements(&mut self) {
        if self.headless
            || !self.background_started
            || !self.auto_announce_checked
            || !self.settings.check_announcements
            || self.terms_pending()
        {
            return;
        }
        let now = dx_update::announce::now_unix_secs();
        let (last_check, busy) = {
            let g = lock_inner(&self.shared);
            (g.ann_state.last_check, g.ann_busy)
        };
        if busy || last_check == 0 {
            return;
        }
        if now.saturating_sub(last_check) < dx_update::announce::CHECK_INTERVAL_SECS {
            return;
        }
        let _ = self.start_check_announcements(false);
    }

    /// Starts an announcement check on a detached thread; returns whether it
    /// started.  `manual` checks log their outcome and surface errors to the
    /// page; automatic checks only update the state.
    fn start_check_announcements(&mut self, manual: bool) -> bool {
        {
            let mut g = lock_inner(&self.shared);
            if g.ann_busy {
                drop(g);
                if manual {
                    self.log("info", "上一次公告检查还没结束，稍等一下。");
                }
                return false;
            }
            g.ann_busy = true;
        }
        let ctx = self.ctx();
        let shared = Arc::clone(&self.shared);
        let lang = self.lang;
        let spawned = thread::Builder::new()
            .name("dx-ann-check".into())
            .spawn(move || task_check_announcements(ctx, shared, manual, lang));
        if spawned.is_err() {
            let mut g = lock_inner(&self.shared);
            g.ann_busy = false;
            drop(g);
            self.log("err", "检查公告失败：无法启动检查线程");
            return false;
        }
        true
    }

    /// Marks one visible announcement as read; returns whether the id was
    /// found.
    fn mark_announcement_read(&mut self, payload: &Value) -> bool {
        let Some(id) = payload
            .as_object()
            .and_then(|o| o.get("id"))
            .and_then(Value::as_str)
        else {
            return false;
        };
        let today = dx_update::announce::today_utc();
        let state = {
            let mut g = lock_inner(&self.shared);
            let found = dx_update::announce::visible(&g.ann_items, VERSION, &today)
                .into_iter()
                .any(|it| it.id == id);
            if !found {
                return false;
            }
            dx_update::announce::mark_read(&mut g.ann_state, id);
            g.ann_state.clone()
        };
        dx_update::announce::save_state(&self.data_dir, &state);
        true
    }

    /// Builds the `announcements` snapshot object: visible entries localized
    /// for the current language, the unseen count and check status.
    fn announcements_value(&self, g: &Inner) -> Value {
        let today = dx_update::announce::today_utc();
        let mut active = Vec::new();
        let mut unseen = 0usize;
        for it in dx_update::announce::visible(&g.ann_items, VERSION, &today) {
            let (title, body, link_text) = dx_update::announce::localized(it, self.lang);
            let read = g.ann_state.seen.contains_key(&it.id);
            if !read {
                unseen += 1;
            }
            active.push(json!({
                "id": it.id,
                "level": it.level.as_str(),
                "title": title,
                "body": body,
                "link": it.link,
                "linkText": link_text,
                "publishedAt": it.published_at,
                "pinned": it.pinned,
                "read": read,
            }));
        }
        let auto = g.ann_auto_show && unseen > 0;
        json!({
            "enabled": self.settings.check_announcements,
            "active": active,
            "unseen": unseen,
            "auto": auto,
            "busy": g.ann_busy,
            "lastCheck": g.ann_state.last_check,
            "lastError": g.ann_state.last_error,
            "fetchedAt": g.ann_fetched_at,
        })
    }

    /// Offers unread announcements once per unseen id set per run: sets
    /// `ann_auto_show` so the page opens the announcement dialog on its next
    /// poll, and raises one Windows notification when the master `notify`
    /// switch and `announce_notify` are both on.
    /// Skips while streaming, while the terms dialog is pending, or while the
    /// check is still running.
    fn pump_auto_announce(&mut self) {
        if self.headless || !self.background_started || !self.auto_announce_checked {
            return;
        }
        if !self.settings.check_announcements {
            lock_inner(&self.shared).ann_auto_show = false;
            return;
        }
        if self.terms_pending() {
            return;
        }
        let today = dx_update::announce::today_utc();
        let (key, first, count) = {
            let mut g = lock_inner(&self.shared);
            if g.ann_busy {
                return;
            }
            let mut unseen: Vec<dx_update::announce::Item> =
                dx_update::announce::visible(&g.ann_items, VERSION, &today)
                    .into_iter()
                    .filter(|it| !g.ann_state.seen.contains_key(&it.id))
                    .cloned()
                    .collect();
            if unseen.is_empty() {
                g.ann_auto_show = false;
                return;
            }
            let key = unseen
                .iter()
                .map(|it| it.id.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let first = unseen.remove(0);
            (key, first, unseen.len() + 1)
        };
        {
            let mut g = lock_inner(&self.shared);
            if g.streaming || g.ann_offered == key {
                return;
            }
            g.ann_offered = key;
            g.ann_auto_show = true;
        }
        if self.settings.notify && self.settings.announce_notify {
            let (first_title, _, _) = dx_update::announce::localized(&first, self.lang);
            let title = pick(self.lang, "DroidExtend 公告", "DroidExtend announcement");
            let body = if self.lang == "en" {
                if count > 1 {
                    format!("{first_title} (+{} more)", count - 1)
                } else {
                    first_title
                }
            } else if count > 1 {
                format!("{first_title}（共 {count} 条新公告）")
            } else {
                first_title
            };
            match toast(title, &body) {
                Ok(()) => self.log("info", "公告系统通知已发送"),
                Err(err) => self.log("err", &format!("公告系统通知发送失败: {err}")),
            }
        }
    }

    /// Shows an automatic update offer, at most once per version per run.
    ///
    /// Offers are also shown while a session is running: a check made when the
    /// phone connects must reach the user, who then decides whether to update.
    fn pump_auto_update(&mut self) {
        let pending = {
            let mut g = lock_inner(&self.shared);
            g.upd_auto_pending.take()
        };
        let Some(pending) = pending else {
            return;
        };
        if self.settings.update_offered == pending.key {
            return;
        }
        self.settings.update_offered = pending.key;
        let _ = self.save_now();
        let mut g = lock_inner(&self.shared);
        g.update = pending.info;
    }

    /// Starts a release check on a detached thread; returns whether it started.
    fn start_check_update(&mut self, manual: bool) -> bool {
        {
            let mut g = lock_inner(&self.shared);
            if g.upd_check_busy {
                drop(g);
                if manual {
                    self.log("info", "上一次检查还没结束，稍等一下。");
                }
                return false;
            }
            g.upd_check_busy = true;
        }
        let ctx = self.ctx();
        let shared = Arc::clone(&self.shared);
        let prerelease = self.settings.check_prerelease;
        let lang = self.lang;
        let spawned = thread::Builder::new()
            .name("dx-upd-check".into())
            .spawn(move || task_check_update(ctx, shared, manual, prerelease, lang));
        if spawned.is_err() {
            let mut g = lock_inner(&self.shared);
            g.upd_check_busy = false;
            drop(g);
            self.log("err", "检查更新失败：无法启动检查线程");
            return false;
        }
        true
    }

    /// Starts downloading and applying the update found by the last check.
    fn start_install_update(&mut self) -> bool {
        let (busy, info) = {
            let g = lock_inner(&self.shared);
            (g.upd_dl_busy, g.update.clone())
        };
        if busy {
            self.log("err", "上一次更新还没结束，稍等一下。");
            return false;
        }
        let latest = info
            .get("latest")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if latest.is_empty() {
            self.log("err", "还没检查到可用的新版本。");
            return false;
        }
        let page_url = info
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let setup = info.get("setup").filter(|v| !v.is_null());
        let setup_url = setup
            .and_then(|s| s.get("url"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if setup.is_none() || setup_url.is_empty() {
            self.log("err", "这一版没有附带安装包，只能打开下载页面。");
            let target = if page_url.is_empty() {
                dx_update::RELEASES_URL
            } else {
                page_url.as_str()
            };
            let _ = self.open_url(target);
            return false;
        }
        let (name, size, sha256) = match setup {
            Some(s) => (
                s.get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("DroidExtend-Setup-{latest}.exe")),
                s.get("size").and_then(Value::as_u64).unwrap_or(0),
                s.get("sha256")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            None => unreachable!("setup checked above"),
        };
        {
            let mut g = lock_inner(&self.shared);
            g.upd_dl_busy = true;
            g.upd = json!({"state": "downloading", "done": 0, "total": size, "error": ""});
        }
        let work_dir = dx_update::update_dir(&self.settings.update_dir, &self.data_dir);
        let exe = ui_exe();
        let install_dir = exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone());
        let ctx = self.ctx();
        let shared = Arc::clone(&self.shared);
        let spawned = thread::Builder::new()
            .name("dx-upd-dl".into())
            .spawn(move || {
                task_install_update(
                    ctx,
                    shared,
                    name,
                    setup_url,
                    size,
                    sha256,
                    work_dir,
                    install_dir,
                    exe,
                );
            });
        if spawned.is_err() {
            let mut g = lock_inner(&self.shared);
            g.upd_dl_busy = false;
            g.upd = json!({"state": "error", "done": 0, "total": 0, "error": "无法启动下载线程"});
            drop(g);
            self.log("err", "更新没有继续下去：无法启动下载线程");
            return false;
        }
        true
    }

    /// Synchronises the Windows auto-start entry with the current settings.
    ///
    /// The entry points at the UI executable (see [`ui_exe`]), never at the
    /// Engine process that hosts this backend.
    pub fn sync_autostart(&mut self, reason: AutostartSyncReason) {
        if self.headless {
            return;
        }
        let want = self.settings.autostart;
        let auto_stream = self.settings.auto_stream;
        let close_tray = self.settings.close_action == "tray";
        let mut extra: Vec<&str> = Vec::new();
        if want && (close_tray || auto_stream) {
            extra.push("--minimized");
        }
        if want && auto_stream {
            extra.push("--stream");
        }
        let key = extra.join(" ");
        let exe = ui_exe().display().to_string();
        let cmd = autostart_command(&exe, &key);

        let task_output = query_autostart_task();
        let run_output = query_autostart_run();
        let task_state = autostart_entry_state(task_output.as_deref(), &exe);
        let run_state = autostart_entry_state(run_output.as_deref(), &exe);
        let task_needs_rewrite = autostart_entry_needs_rewrite(task_output.as_deref(), &cmd);
        let run_needs_rewrite = autostart_entry_needs_rewrite(run_output.as_deref(), &cmd);
        let force_write = matches!(reason, AutostartSyncReason::UserAutostartOn);
        let action = autostart_action(
            want,
            force_write,
            self.settings.auto_extra == key,
            task_state,
            task_needs_rewrite,
            run_state,
            run_needs_rewrite,
        );
        match action {
            AutostartAction::Noop => {
                if !want && !self.settings.auto_extra.is_empty() {
                    self.settings.auto_extra.clear();
                    let _ = self.save_now();
                    self.log("info", "已取消开机自动启动。");
                }
            }
            AutostartAction::KeepForeign => {
                if !want && !self.settings.auto_extra.is_empty() {
                    self.settings.auto_extra.clear();
                    let _ = self.save_now();
                    self.log("info", "已取消开机自动启动。");
                }
                let message =
                    autostart_foreign_message(task_output.as_deref(), run_output.as_deref(), &exe);
                if want {
                    self.log(
                        "info",
                        &format!("{message}本次未写入本副本的开机自动启动项。"),
                    );
                } else {
                    self.log("info", &message);
                }
                if matches!(reason, AutostartSyncReason::UserAutostartOff) {
                    self.autostart_notify("开机自动启动", &message);
                }
            }
            AutostartAction::Write { clear_run } => {
                let created = hidden_command("schtasks")
                    .args([
                        "/Create",
                        "/F",
                        "/SC",
                        "ONLOGON",
                        "/TN",
                        "DroidExtend",
                        "/RL",
                        "HIGHEST",
                        "/TR",
                        &cmd,
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if created {
                    if clear_run {
                        let _ = hidden_command("reg")
                            .args(["delete", AUTOSTART_RUN_KEY, "/v", "DroidExtend", "/f"])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();
                    }
                } else {
                    let _ = hidden_command("reg")
                        .args([
                            "add",
                            AUTOSTART_RUN_KEY,
                            "/v",
                            "DroidExtend",
                            "/d",
                            &cmd,
                            "/f",
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                self.settings.auto_extra = key;
                let _ = self.save_now();
                self.log("info", &format!("已设置开机自动启动：{cmd}"));
            }
            AutostartAction::Delete {
                task,
                run,
                foreign_kept,
            } => {
                if task {
                    let _ = hidden_command("schtasks")
                        .args(["/Delete", "/F", "/TN", "DroidExtend"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                if run {
                    let _ = hidden_command("reg")
                        .args(["delete", AUTOSTART_RUN_KEY, "/v", "DroidExtend", "/f"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                let had_extra = !self.settings.auto_extra.is_empty();
                if had_extra {
                    self.settings.auto_extra.clear();
                    let _ = self.save_now();
                }
                if had_extra || task || run {
                    self.log("info", "已取消开机自动启动。");
                }
                if foreign_kept {
                    let message = autostart_foreign_message(
                        task_output.as_deref(),
                        run_output.as_deref(),
                        &exe,
                    );
                    self.log("info", &message);
                    if matches!(reason, AutostartSyncReason::UserAutostartOff) {
                        self.autostart_notify("开机自动启动", &message);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------- snapshot

    fn summary(&self) -> String {
        let s = &self.settings;
        let mut rc = s.rate_control.to_ascii_uppercase();
        if rc.starts_with("VBR") {
            rc = "VBR".to_string();
        }
        if s.mode == "mirror" {
            // Mirror mode captures the selected monitor at its own native
            // resolution; the resolution selector only applies to extend mode.
            let size = lock_inner(&self.shared).stream_size;
            return match size {
                Some((w, h)) => format!(
                    "{} · {} · {} {}x{}@{}",
                    s.encoder,
                    rc,
                    pick(self.lang, "镜像", "mirror"),
                    w,
                    h,
                    s.fps
                ),
                None => format!(
                    "{} · {} · {} · {} fps",
                    s.encoder,
                    rc,
                    pick(
                        self.lang,
                        "镜像跟随被镜像显示器",
                        "mirror follows captured display"
                    ),
                    s.fps
                ),
            };
        }
        format!("{} · {} · {}x{}@{}", s.encoder, rc, s.width, s.height, s.hz)
    }

    fn form_value(&self) -> Value {
        let s = &self.settings;
        let lang = self.lang;
        let res = format!("{}x{}", s.width, s.height);
        let mut res_list: Vec<String> = RESOLUTIONS
            .iter()
            .map(|(w, h)| format!("{w}x{h}"))
            .collect();
        if !res_list.iter().any(|r| r == &res) {
            res_list.insert(0, res.clone());
        }
        let custom = !s.custom_res.is_empty();
        let mut res_items: Vec<Value> = res_list.into_iter().map(Value::String).collect();
        res_items.push(Value::String(custom_label(lang).to_string()));
        let enc = if ENCODERS.iter().any(|(k, _)| *k == s.encoder) {
            s.encoder.clone()
        } else {
            "h264_nvenc".to_string()
        };
        let rc = if RATE_CONTROL.iter().any(|(v, _, _)| *v == s.rate_control) {
            s.rate_control.clone()
        } else {
            "vbr".to_string()
        };
        let be = match s.backend.as_str() {
            "native" | "ffmpeg" | "auto" => s.backend.clone(),
            _ => "auto".to_string(),
        };
        let pos = if POSITIONS.iter().any(|(v, _, _)| *v == s.position) {
            s.position.clone()
        } else {
            "right".to_string()
        };
        let off = if OFF_MODES.iter().any(|(v, _, _)| *v == s.vdd_off_mode) {
            s.vdd_off_mode.clone()
        } else {
            "desk".to_string()
        };
        let is_cpu = matches!(enc.as_str(), "libx264" | "libx265" | "libsvtav1");
        let presets: Vec<&str> = if is_cpu {
            X264_PRESETS.to_vec()
        } else {
            NVENC_PRESETS.to_vec()
        };
        let preset = if presets.contains(&s.preset.as_str()) {
            s.preset.clone()
        } else if is_cpu {
            "veryfast".to_string()
        } else {
            "p4".to_string()
        };
        let enc_list: Vec<Value> = ENCODERS
            .iter()
            .map(|(k, label)| json!({"v": k, "label": label}))
            .collect();
        let close_action = match s.close_action.as_str() {
            "quit" | "tray" | "ask" => s.close_action.clone(),
            _ => "ask".to_string(),
        };
        let theme = match s.theme.as_str() {
            "auto" | "light" | "dark" => s.theme.clone(),
            _ => "auto".to_string(),
        };
        let language = match s.language.as_str() {
            "auto" | "zh" | "en" => s.language.clone(),
            _ => "auto".to_string(),
        };
        let capture_gpu = if s.capture_gpu.is_empty() {
            String::new()
        } else if parse_capture_gpu(&s.capture_gpu).is_some() {
            s.capture_gpu.clone()
        } else {
            String::new()
        };
        let gpu_list = {
            let g = lock_inner(&self.shared);
            gpu_choice_list(lang, &g.gpu_choices, &capture_gpu)
        };
        json!({
            "mode": if s.mode == "mirror" { "mirror" } else { "extend" },
            "res": res,
            "resList": res_items,
            "custom": custom,
            "w": s.width,
            "h": s.height,
            "resCustom": custom_label(lang),
            "hz": s.hz,
            "hzList": HZ_CHOICES.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
            "fps": s.fps,
            "fpsList": FPS_CHOICES.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
            "bitrate": s.bitrate_mbps,
            "bitrateList": BITRATE_CHOICES.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
            "rc": rc,
            "rcList": caption_list(&RATE_CONTROL),
            "quality": s.quality,
            "qualityList": QUALITY_CHOICES.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
            "encoder": enc,
            "encList": enc_list,
            "preset": preset,
            "presetList": presets,
            "backend": be,
            "backendList": caption_list(&BACKENDS),
            "captureGpu": capture_gpu,
            "gpuList": gpu_list,
            "position": pos,
            "positionList": caption_list(&POSITIONS),
            "posX": s.pos_x,
            "posY": s.pos_y,
            "drawMouse": s.draw_mouse,
            "touch": s.touch,
            "matchPhone": s.match_phone,
            "reinstallApk": s.reinstall_apk,
            "autoStream": s.auto_stream,
            "autoStreamWait": s.auto_stream_wait,
            "autostart": s.autostart,
            "closeAction": close_action,
            "vddOffMode": off,
            "vddOffModeList": caption_list(&OFF_MODES),
            "theme": theme,
            "language": language,
            "notify": {
                "master": s.notify,
                "stream": s.notify_stream,
                "manual": s.notify_manual,
                "fail": s.notify_fail,
                "driver": s.notify_driver,
                "update": s.notify_update,
                "apk": s.notify_apk,
                "misc": s.notify_misc,
            },
            "checkUpdates": s.check_updates,
            "checkPrerelease": s.check_prerelease,
            "checkAnnouncements": s.check_announcements,
            "announceNotify": s.announce_notify,
            "logVerbose": s.log_verbose,
        })
    }

    // --------------------------------------------------------------- acts

    fn apply_set(&mut self, payload: &Value) -> bool {
        let Some(obj) = payload.as_object() else {
            return false;
        };
        let (Some(field), Some(value)) =
            (obj.get("field").and_then(Value::as_str), obj.get("value"))
        else {
            return false;
        };
        let lang = self.lang;
        let custom = custom_label(lang);
        let previous_touch = self.settings.touch;
        let previous_autostart = self.settings.autostart;
        {
            let s = &mut self.settings;
            let ok = match field {
                "res" => match value_string(value) {
                    Some(text) if text == custom => {
                        s.custom_res = "1".to_string();
                        true
                    }
                    Some(text) => match parse_res(&text) {
                        Some((w, h))
                            if (160..=16384).contains(&w) && (160..=16384).contains(&h) =>
                        {
                            s.custom_res.clear();
                            s.width = w;
                            s.height = h;
                            true
                        }
                        _ => false,
                    },
                    None => false,
                },
                "w" | "h" => match value_u32(value) {
                    Some(n) if (160..=16384).contains(&n) => {
                        if field == "w" {
                            s.width = n;
                        } else {
                            s.height = n;
                        }
                        s.custom_res = "1".to_string();
                        true
                    }
                    _ => false,
                },
                "hz" => match value_u32(value) {
                    Some(n) if (1..=1000).contains(&n) => {
                        s.hz = n;
                        true
                    }
                    _ => false,
                },
                "fps" => match value_u32(value) {
                    Some(n) if (1..=240).contains(&n) => {
                        s.fps = n;
                        true
                    }
                    _ => false,
                },
                "bitrate" => match value_u32(value) {
                    Some(n) if (1..=1000).contains(&n) => {
                        s.bitrate_mbps = n;
                        true
                    }
                    _ => false,
                },
                "quality" => match value_u32(value) {
                    Some(n) if (1..=51).contains(&n) => {
                        s.quality = n;
                        true
                    }
                    _ => false,
                },
                "posX" => match value_i32(value) {
                    Some(n) if (-32000..=32000).contains(&n) => {
                        s.pos_x = n;
                        true
                    }
                    _ => false,
                },
                "posY" => match value_i32(value) {
                    Some(n) if (-32000..=32000).contains(&n) => {
                        s.pos_y = n;
                        true
                    }
                    _ => false,
                },
                "autoStreamWait" => match value_u32(value) {
                    Some(n) if n <= 3600 => {
                        s.auto_stream_wait = n;
                        true
                    }
                    _ => false,
                },
                "encoder" => match value_string(value) {
                    Some(text) if ENCODERS.iter().any(|(k, _)| *k == text) => {
                        s.encoder = text;
                        let is_cpu =
                            matches!(s.encoder.as_str(), "libx264" | "libx265" | "libsvtav1");
                        let valid = if is_cpu {
                            X264_PRESETS.contains(&s.preset.as_str())
                        } else {
                            NVENC_PRESETS.contains(&s.preset.as_str())
                        };
                        if !valid {
                            s.preset = if is_cpu {
                                "veryfast".to_string()
                            } else {
                                "p4".to_string()
                            };
                        }
                        true
                    }
                    _ => false,
                },
                "rc" => match value_string(value) {
                    Some(text) if RATE_CONTROL.iter().any(|(v, _, _)| *v == text) => {
                        s.rate_control = text;
                        true
                    }
                    _ => false,
                },
                "preset" => match value_string(value) {
                    Some(text)
                        if NVENC_PRESETS.contains(&text.as_str())
                            || X264_PRESETS.contains(&text.as_str()) =>
                    {
                        s.preset = text;
                        true
                    }
                    _ => false,
                },
                "backend" => match value_string(value) {
                    Some(text) if BACKENDS.iter().any(|(v, _, _)| *v == text) => {
                        s.backend = text;
                        true
                    }
                    _ => false,
                },
                "captureGpu" => match value_string(value) {
                    Some(text) => {
                        let text = text.trim();
                        if text.is_empty() {
                            s.capture_gpu.clear();
                            true
                        } else if let Some((adapter, name)) = parse_capture_gpu(text) {
                            s.capture_gpu = capture_gpu_value(adapter, &name);
                            true
                        } else {
                            false
                        }
                    }
                    None => false,
                },
                "position" => match value_string(value) {
                    Some(text)
                        if POSITIONS.iter().any(|(v, _, _)| *v == text)
                            || text == "above"
                            || text == "below" =>
                    {
                        s.position = text;
                        true
                    }
                    _ => false,
                },
                "mode" => match value_string(value) {
                    Some(text) if text == "extend" || text == "mirror" => {
                        s.mode = text;
                        true
                    }
                    _ => false,
                },
                "theme" => match value_string(value) {
                    Some(text) if matches!(text.as_str(), "auto" | "light" | "dark") => {
                        s.theme = text;
                        true
                    }
                    _ => false,
                },
                "language" => match value_string(value) {
                    Some(text) if matches!(text.as_str(), "auto" | "zh" | "en") => {
                        s.language = text;
                        true
                    }
                    _ => false,
                },
                "closeAction" => match value_string(value) {
                    Some(text) if matches!(text.as_str(), "quit" | "tray" | "ask") => {
                        s.close_action = text;
                        true
                    }
                    _ => false,
                },
                "vddOffMode" => match value_string(value) {
                    Some(text) if OFF_MODES.iter().any(|(v, _, _)| *v == text) => {
                        s.vdd_off_mode = text;
                        true
                    }
                    _ => false,
                },
                "notify" => match value {
                    Value::Object(map) => {
                        let mut any = false;
                        let mut bad = false;
                        for (k, v) in map {
                            let Some(flag) = value_bool(v) else {
                                bad = true;
                                break;
                            };
                            if k == "master" {
                                s.notify = flag;
                                any = true;
                                continue;
                            }
                            if let Some(kind) =
                                NOTIFY_KINDS.iter().find(|kind| **kind == k.as_str())
                            {
                                set_notify_kind(s, kind, flag);
                                any = true;
                            }
                        }
                        !bad && any
                    }
                    other => match value_bool(other) {
                        Some(flag) => {
                            s.notify = flag;
                            true
                        }
                        None => false,
                    },
                },
                "drawMouse" => set_bool(value, &mut s.draw_mouse),
                "touch" => set_bool(value, &mut s.touch),
                "matchPhone" => set_bool(value, &mut s.match_phone),
                "reinstallApk" => set_bool(value, &mut s.reinstall_apk),
                "autoStream" => set_bool(value, &mut s.auto_stream),
                "autostart" => set_bool(value, &mut s.autostart),
                "checkUpdates" => set_bool(value, &mut s.check_updates),
                "checkPrerelease" => set_bool(value, &mut s.check_prerelease),
                "checkAnnouncements" => set_bool(value, &mut s.check_announcements),
                "announceNotify" => set_bool(value, &mut s.announce_notify),
                "logVerbose" => set_bool(value, &mut s.log_verbose),
                "host_port" => match value_u32(value) {
                    Some(n)
                        if (1024..=65535).contains(&n)
                            && (u16::try_from(n) == Ok(s.host_port)
                                || (u16::try_from(n).is_ok()
                                    && n != u32::from(s.touch_port)
                                    && n != u32::from(s.lan_port))) =>
                    {
                        s.host_port = n as u16;
                        true
                    }
                    _ => false,
                },
                "touch_port" => match value_u32(value) {
                    Some(n)
                        if (1024..=65535).contains(&n)
                            && (u16::try_from(n) == Ok(s.touch_port)
                                || (u16::try_from(n).is_ok()
                                    && n != u32::from(s.host_port)
                                    && n != u32::from(s.lan_port))) =>
                    {
                        s.touch_port = n as u16;
                        true
                    }
                    _ => false,
                },
                "lan_port" => match value_u32(value) {
                    Some(n)
                        if (1024..=65535).contains(&n)
                            && (u16::try_from(n) == Ok(s.lan_port)
                                || (u16::try_from(n).is_ok()
                                    && n != u32::from(s.host_port)
                                    && n != u32::from(s.touch_port))) =>
                    {
                        s.lan_port = n as u16;
                        true
                    }
                    _ => false,
                },
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        if field == "bitrate" {
            lock_inner(&self.shared).bitrate_mbps = self.settings.bitrate_mbps;
        }
        if field == "autostart" && !self.settings.autostart && self.settings.auto_stream {
            self.settings.auto_stream = false;
            self.log(
                "info",
                "取消了开机自动启动，「开机后自动开始投屏」也一并取消。",
            );
        }
        if field == "language" {
            self.lang = resolve_code(&self.settings.language, self.system_lang);
        }
        if !self.save_now() {
            return false;
        }
        if field == "checkAnnouncements" && self.settings.check_announcements {
            self.auto_announce_checked = true;
            let _ = self.start_check_announcements(false);
        }
        if field == "captureGpu" {
            let text = if self.settings.capture_gpu.is_empty() {
                pick(self.lang, "自动", "Auto").to_string()
            } else {
                parse_capture_gpu(&self.settings.capture_gpu).map_or_else(
                    || self.settings.capture_gpu.clone(),
                    |(adapter, name)| {
                        if self.lang == "en" {
                            format!("GPU {adapter} ({name})")
                        } else {
                            format!("显卡 {adapter}（{name}）")
                        }
                    },
                )
            };
            self.log(
                "info",
                &format!(
                    "{}：{}（下次开始投屏生效）",
                    pick(self.lang, "采集显卡", "Capture GPU"),
                    text
                ),
            );
        }
        if field == "touch" && self.settings.touch != previous_touch {
            self.shared
                .touch_flag
                .store(self.settings.touch, Ordering::Relaxed);
            let handle = { lock_inner(&self.shared).session.clone() };
            if let Some(handle) = handle {
                match handle.set_touch(self.settings.touch) {
                    Ok(_) => {
                        let msg = if self.settings.touch {
                            "触控已开启。"
                        } else {
                            "触控已关闭。"
                        };
                        self.log("info", msg);
                        self.sync_touch_reverse();
                    }
                    Err(err) => self.log("err", &format!("切换触控失败: {err}")),
                }
            }
        }
        if field == "logVerbose" {
            self.apply_log_settings();
            if self.settings.log_verbose {
                self.log("info", "已开启完整日志（包含诊断与鼠标绘制细节）。");
            } else {
                self.log("info", "已关闭完整日志，恢复简洁日志输出。");
            }
        }
        if matches!(field, "host_port" | "touch_port" | "lan_port") {
            if !self.headless {
                self.wireless.restart(&self.settings, &self.data_dir);
            }
            let msg = if self.lang == "en" {
                format!(
                    "Listen ports updated: video {} / touch {} / discovery {} (takes effect on the next session)",
                    self.settings.host_port, self.settings.touch_port, self.settings.lan_port
                )
            } else {
                format!(
                    "监听端口已更新：视频 {} / 触控 {} / 发现 {}（下次开始投屏生效）",
                    self.settings.host_port, self.settings.touch_port, self.settings.lan_port
                )
            };
            self.log("info", &msg);
        }
        if matches!(field, "autostart" | "autoStream" | "closeAction") {
            let reason = match (field, previous_autostart, self.settings.autostart) {
                ("autostart", false, true) => AutostartSyncReason::UserAutostartOn,
                ("autostart", true, false) => AutostartSyncReason::UserAutostartOff,
                _ => AutostartSyncReason::SettingChanged,
            };
            self.sync_autostart(reason);
        }
        true
    }

    fn act_start(&mut self) -> ActReply {
        if !self.save_now() {
            return ActReply::Bool(false);
        }
        let mut lan = None;
        let wifi = if self.settings.link == "wifi" {
            match self
                .wireless
                .target(&self.settings, &self.data_dir, self.headless)
            {
                Ok(target) => {
                    // Running service (target() ensured it): used to send
                    // `connect_req` to the phone while waiting for it to dial.
                    lan = self.wireless.service();
                    Some(target)
                }
                Err(err) => {
                    let text = if err == UNTRUSTED_DEVICE {
                        pick(
                            self.lang,
                            "无线投屏无法开始：这台手机还没有被信任。请在设备列表里点「连接」，按提示选择「信任并记住」。",
                            "Wireless streaming cannot start: this phone is not trusted yet. Click Connect in the device list and choose Trust.",
                        )
                        .to_string()
                    } else {
                        format!(
                            "{}: {err}",
                            pick(
                                self.lang,
                                "无线投屏无法开始",
                                "Wireless streaming cannot start"
                            )
                        )
                    };
                    self.log("err", &text);
                    return ActReply::Bool(false);
                }
            }
        } else {
            None
        };
        let started = begin_start(
            &self.shared,
            self.ctx(),
            self.settings.clone(),
            false,
            wifi,
            lan,
        );
        if !started {
            self.log(
                "err",
                pick(
                    self.lang,
                    "已经在投屏或正在连接中。",
                    "Already streaming or connecting.",
                ),
            );
        }
        ActReply::Bool(started)
    }

    fn act_stop(&mut self) -> ActReply {
        if let Some(cancel) = lock_inner(&self.shared).wireless_wait.clone() {
            cancel.store(true, Ordering::SeqCst);
            self.log(
                "info",
                pick(
                    self.lang,
                    "已取消等待手机连接。",
                    "Stopped waiting for the phone.",
                ),
            );
            return ActReply::Bool(true);
        }
        let (busy, has_session, streaming) = {
            let mut g = lock_inner(&self.shared);
            g.auto_cancel = true;
            (g.busy, g.session.is_some(), g.streaming)
        };
        if busy && !has_session && !streaming {
            self.log(
                "info",
                pick(
                    self.lang,
                    "正在连接手机，请稍候…",
                    "Still connecting, please wait...",
                ),
            );
            return ActReply::Bool(false);
        }
        if !streaming && !has_session {
            self.log(
                "info",
                pick(self.lang, "当前没有在投屏。", "Not streaming."),
            );
            return ActReply::Bool(true);
        }
        {
            let mut g = lock_inner(&self.shared);
            if g.busy {
                drop(g);
                self.log(
                    "info",
                    pick(
                        self.lang,
                        "正在处理其它操作，请稍候…",
                        "Another operation is running, please wait...",
                    ),
                );
                return ActReply::Bool(false);
            }
            g.busy = true;
            g.stat = "stopping";
            // 「停止」 during the reconnect grace stops at once; the monitor
            // must not keep reporting a grace period for a session being torn down.
            g.reconnect_deadline = None;
        }
        let ctx = self.ctx();
        thread::spawn(move || {
            stop_blocking(&ctx);
            let mut g = lock_inner(&ctx.shared);
            g.streaming = false;
            g.stat = "stopped";
            g.busy = false;
        });
        ActReply::Bool(true)
    }

    fn act_log(&mut self, payload: &Value) -> ActReply {
        let text = payload
            .as_object()
            .and_then(|o| o.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !text.is_empty() {
            self.log("info", text);
        }
        ActReply::Bool(true)
    }

    fn test_notify(&mut self) -> ActReply {
        self.log(
            "info",
            pick(
                self.lang,
                "发一条测试通知…",
                "Sending a test notification...",
            ),
        );
        let title = "DroidExtend";
        let body = pick(
            self.lang,
            "这是一条测试通知。看到它就说明通知能正常工作。",
            "This is a test notification. Seeing it means notifications work.",
        );
        match toast(title, body) {
            Ok(()) => ActReply::Bool(true),
            Err(err) => {
                self.log("err", &format!("通知发送失败: {err}"));
                ActReply::Bool(false)
            }
        }
    }

    fn save_log(&mut self) -> ActReply {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        let Some(home) = home else {
            let msg = pick(self.lang, "找不到用户目录", "user home not found");
            self.log("err", &format!("保存日志失败: {msg}"));
            return ActReply::Value(json!({"ok": false, "error": msg}));
        };
        let desktop = home.join("Desktop");
        let base = if self.headless {
            self.data_dir.clone()
        } else if desktop.is_dir() {
            desktop
        } else {
            home
        };
        let (path, lines) = {
            let g = lock_inner(&self.shared);
            let name = format!("DroidExtend-{}.log", timestamp_name(now_unix_ms()));
            (
                base.join(name),
                g.logs
                    .iter()
                    .map(|l| format!("[{}] {}\n", l.t, l.m))
                    .collect::<String>(),
            )
        };
        if self.headless {
            let display = path.display().to_string();
            self.log("ok", &format!("日志已保存: {display}"));
            return ActReply::Value(json!({"ok": true, "path": display}));
        }
        match fs::write(&path, lines) {
            Ok(()) => {
                let display = path.display().to_string();
                self.log("ok", &format!("日志已保存: {display}"));
                ActReply::Value(json!({"ok": true, "path": display}))
            }
            Err(err) => {
                self.log("err", &format!("保存日志失败: {err}"));
                ActReply::Value(json!({"ok": false, "error": err.to_string()}))
            }
        }
    }

    fn accept_terms(&mut self) -> bool {
        self.settings.privacy_accepted = PRIVACY_VERSION.to_string();
        if !self.save_now() {
            self.log(
                "err",
                pick(
                    self.lang,
                    "记录条款同意失败",
                    "failed to record terms acceptance",
                ),
            );
            return false;
        }
        self.log(
            "ok",
            &format!("已接受使用条款与隐私说明（第 {PRIVACY_VERSION} 版）。"),
        );
        true
    }

    fn auto_stream(&mut self) -> ActReply {
        if self.auto_started {
            return ActReply::Bool(true);
        }
        self.auto_started = true;
        if !self.settings.auto_stream {
            if self.stream_on_start {
                self.log(
                    "info",
                    "命令行带了 --stream，但设置里「开机后自动开始投屏」是关的，这次不自动开始。",
                );
            }
            return ActReply::Bool(true);
        }
        if self.terms_pending() {
            self.log("err", "开机自动投屏没有开始：还没看过并同意使用条款。");
            self.autostart_notify(
                "自动投屏没有开始",
                "先打开 DroidExtend 看一遍并同意使用条款。",
            );
            return ActReply::Bool(true);
        }
        if self.settings.link == "wifi" {
            self.log(
                "info",
                "当前是无线模式：开机自动投屏只适用于 USB 数据线，请从设备列表手动连接手机。",
            );
            return ActReply::Bool(true);
        }
        let wait = self.settings.auto_stream_wait;
        let ctx = self.ctx();
        let settings = self.settings.clone();
        let shared = Arc::clone(&self.shared);
        {
            let mut g = lock_inner(&self.shared);
            g.auto_cancel = false;
        }
        thread::spawn(move || auto_stream_worker(ctx, shared, settings, wait));
        ActReply::Bool(true)
    }

    fn autostart_notify(&self, title: &str, body: &str) {
        let _ = notify(&self.ctx(), NotifyKind::Fail, title, body);
    }

    fn reset_settings(&mut self) -> bool {
        if self.settings_path.exists() {
            let _ = fs::remove_file(&self.settings_path);
        }
        self.settings = Settings::defaults();
        self.wireless.selected_wifi = None;
        self.wireless.selected_usb = None;
        if !self.headless {
            self.wireless.restart(&self.settings, &self.data_dir);
        }
        self.lang = resolve_code(&self.settings.language, self.system_lang);
        if !self.save_now() {
            return false;
        }
        self.log("ok", "设置已重置为默认值。");
        true
    }
}

/// Stage 10: the auto-start command now carries the explicit `gui` subcommand so
/// the installed `DroidExtend.exe` starts the native window host instead of the
/// stage 1 startup path (which only writes a log and exits without a window).
fn autostart_command(exe: &str, key: &str) -> String {
    if key.is_empty() {
        format!("\"{exe}\" gui")
    } else {
        format!("\"{exe}\" gui {key}")
    }
}

/// True when `text` (schtasks / reg query output) already mentions the `gui`
/// subcommand. ASCII-only on purpose: the console output is in the OEM code
/// page on Chinese systems.
fn autostart_output_has_gui(text: &str) -> bool {
    text.to_ascii_lowercase().contains(" gui")
}

/// Registry key holding the fallback auto-start value.
const AUTOSTART_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Ownership classification of one existing auto-start entry (task or Run value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutostartEntryState {
    Absent,
    Owned,
    Foreign,
}

/// What triggered an auto-start sync. Only an explicit user toggle may
/// overwrite or clean up entries that belong to another copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartSyncReason {
    /// Application start: repair stale entries without overwriting foreign ones.
    Startup,
    /// A settings change that may affect the entry.
    SettingChanged,
    /// The user explicitly turned auto-start on.
    UserAutostartOn,
    /// The user explicitly turned auto-start off.
    UserAutostartOff,
}

/// Planned side effect of an auto-start sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutostartAction {
    Noop,
    KeepForeign,
    Write {
        clear_run: bool,
    },
    Delete {
        task: bool,
        run: bool,
        foreign_kept: bool,
    },
}

fn query_autostart_task() -> Option<String> {
    let out = hidden_command("schtasks")
        .args(["/Query", "/TN", "DroidExtend", "/FO", "LIST", "/V"])
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn query_autostart_run() -> Option<String> {
    let out = hidden_command("reg")
        .args(["query", AUTOSTART_RUN_KEY, "/v", "DroidExtend"])
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn autostart_entry_state(output: Option<&str>, exe: &str) -> AutostartEntryState {
    match output {
        None => AutostartEntryState::Absent,
        Some(text) => autostart_output_state(text, exe),
    }
}

fn autostart_output_state(output: &str, exe: &str) -> AutostartEntryState {
    if output.trim().is_empty() {
        return AutostartEntryState::Absent;
    }
    if autostart_output_owned_by(output, exe) {
        AutostartEntryState::Owned
    } else {
        AutostartEntryState::Foreign
    }
}

/// True when the existing entry output points at the current executable (or a
/// legacy 2.4.9 Python/script launcher inside its installation directory).
fn autostart_output_owned_by(output: &str, exe: &str) -> bool {
    match autostart_output_command(output) {
        Some(command) => autostart_command_owned(&command, exe),
        None => false,
    }
}

/// True when the queried entry is missing or still uses the pre-3.0 command
/// (no gui subcommand), so the task/registry value must be rewritten even if
/// auto_extra matches the current key.
fn autostart_entry_needs_rewrite(output: Option<&str>, expected_cmd: &str) -> bool {
    match output {
        None => true,
        Some(text) => !(text.contains(expected_cmd) || autostart_output_has_gui(text)),
    }
}

#[allow(clippy::too_many_arguments)]
fn autostart_action(
    want: bool,
    force_write: bool,
    auto_extra_matches: bool,
    task_state: AutostartEntryState,
    task_needs_rewrite: bool,
    run_state: AutostartEntryState,
    run_needs_rewrite: bool,
) -> AutostartAction {
    let any_foreign =
        task_state == AutostartEntryState::Foreign || run_state == AutostartEntryState::Foreign;
    if !want {
        let task = task_state == AutostartEntryState::Owned;
        let run = run_state == AutostartEntryState::Owned;
        if task || run {
            return AutostartAction::Delete {
                task,
                run,
                foreign_kept: any_foreign,
            };
        }
        return if any_foreign {
            AutostartAction::KeepForeign
        } else {
            AutostartAction::Noop
        };
    }
    if any_foreign && !force_write {
        return AutostartAction::KeepForeign;
    }
    let needs_write = if force_write {
        true
    } else if task_state == AutostartEntryState::Owned {
        !auto_extra_matches || task_needs_rewrite
    } else if task_state == AutostartEntryState::Absent && run_state == AutostartEntryState::Owned {
        !auto_extra_matches || run_needs_rewrite
    } else {
        true
    };
    if needs_write {
        AutostartAction::Write {
            clear_run: run_state == AutostartEntryState::Owned,
        }
    } else {
        AutostartAction::Noop
    }
}

/// Extracts the command line from schtasks /Query /FO LIST /V output or a
/// reg query Run value line. Returns None when no command can be recognised.
fn autostart_output_command(output: &str) -> Option<String> {
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        for marker in ["reg_sz", "reg_expand_sz"] {
            let Some(idx) = lower.find(marker) else {
                continue;
            };
            let bytes = lower.as_bytes();
            let before_ok =
                idx == 0 || (!bytes[idx - 1].is_ascii_alphanumeric() && bytes[idx - 1] != b'_');
            let end = idx + marker.len();
            let after_ok =
                end >= bytes.len() || (!bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_');
            if before_ok && after_ok {
                let value = line[end..].trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    for line in output.lines() {
        let Some(start) = autostart_command_start(line) else {
            continue;
        };
        let command = line[start..].trim();
        if !command.is_empty() {
            return Some(command.to_string());
        }
    }
    None
}

fn autostart_command_start(line: &str) -> Option<usize> {
    let mut previous: Option<char> = None;
    for (idx, ch) in line.char_indices() {
        let boundary = match previous {
            None => true,
            Some(prev) => prev.is_whitespace() || prev == ':' || prev == '"',
        };
        if boundary && autostart_command_candidate(&line[idx..]) {
            return Some(idx);
        }
        previous = Some(ch);
    }
    None
}

fn autostart_command_candidate(rest: &str) -> bool {
    if rest.is_empty() {
        return false;
    }
    let (token, quoted) = if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"').unwrap_or(after_quote.len());
        (&after_quote[..end], true)
    } else {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        (&rest[..end], false)
    };
    if token.is_empty() {
        return false;
    }
    let bytes = token.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    if drive || token.starts_with("\\\\") || (token.starts_with('%') && token.len() > 2) {
        return true;
    }
    if quoted {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    const EXTS: [&str; 8] = [
        ".exe", ".com", ".bat", ".cmd", ".py", ".pyw", ".vbs", ".wsf",
    ];
    EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// Splits a Windows command line into tokens, dropping surrounding quotes.
fn split_command_line(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in command.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    tokens.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

fn normalize_win_path(path: &str) -> String {
    let mut text = path.trim().trim_matches('"').trim().replace('/', "\\");
    let stripped = text
        .strip_prefix("\\\\?\\")
        .or_else(|| text.strip_prefix("\\\\.\\"))
        .map(str::to_string);
    if let Some(stripped) = stripped {
        text = stripped;
    }
    while text.ends_with('\\') && text.len() > 1 {
        text.pop();
    }
    text.to_lowercase()
}

fn autostart_legacy_host_program(basename: &str) -> bool {
    let stem = basename.strip_suffix(".exe").unwrap_or(basename);
    if matches!(
        stem,
        "python"
            | "pythonw"
            | "py"
            | "pyw"
            | "cmd"
            | "wscript"
            | "cscript"
            | "powershell"
            | "pwsh"
            | "mshta"
    ) {
        return true;
    }
    match stem.strip_prefix("python") {
        Some(rest) => !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.'),
        None => false,
    }
}

fn autostart_install_dir(normalized_exe: &str) -> Option<&str> {
    let idx = normalized_exe.rfind('\\')?;
    if idx == 0 {
        return None;
    }
    Some(&normalized_exe[..idx])
}

fn path_within_dir(normalized_path: &str, normalized_dir: &str) -> bool {
    if normalized_dir.is_empty() {
        return false;
    }
    if normalized_path == normalized_dir {
        return true;
    }
    match normalized_path.strip_prefix(normalized_dir) {
        Some(rest) => rest.starts_with('\\'),
        None => false,
    }
}

fn autostart_command_owned(command: &str, exe: &str) -> bool {
    let tokens = split_command_line(command);
    let Some(first) = tokens.first() else {
        return false;
    };
    let program = normalize_win_path(first);
    let target = normalize_win_path(exe);
    if program.is_empty() || target.is_empty() {
        return false;
    }
    if program == target {
        return true;
    }
    let basename = program.rsplit('\\').next().unwrap_or(program.as_str());
    if !autostart_legacy_host_program(basename) {
        return false;
    }
    let Some(install_dir) = autostart_install_dir(&target) else {
        return false;
    };
    tokens
        .iter()
        .any(|token| path_within_dir(&normalize_win_path(token), install_dir))
}

fn autostart_foreign_command(
    task_output: Option<&str>,
    run_output: Option<&str>,
    exe: &str,
) -> Option<String> {
    for output in [task_output, run_output].into_iter().flatten() {
        if autostart_output_state(output, exe) == AutostartEntryState::Foreign {
            if let Some(command) = autostart_output_command(output) {
                return Some(command.chars().take(200).collect());
            }
        }
    }
    None
}

fn autostart_foreign_message(
    task_output: Option<&str>,
    run_output: Option<&str>,
    exe: &str,
) -> String {
    match autostart_foreign_command(task_output, run_output, exe) {
        Some(command) => format!("检测到其它副本的开机自动启动项（{command}），已保留未改动。"),
        None => "检测到其它副本的开机自动启动项，已保留未改动。".to_string(),
    }
}

fn set_bool(value: &Value, slot: &mut bool) -> bool {
    match value_bool(value) {
        Some(flag) => {
            *slot = flag;
            true
        }
        None => false,
    }
}

fn set_notify_kind(s: &mut Settings, kind: &str, flag: bool) {
    match kind {
        "stream" => s.notify_stream = flag,
        "manual" => s.notify_manual = flag,
        "fail" => s.notify_fail = flag,
        "driver" => s.notify_driver = flag,
        "update" => s.notify_update = flag,
        "apk" => s.notify_apk = flag,
        "misc" => s.notify_misc = flag,
        _ => {}
    }
}

fn refresh_driver_locked(g: &mut Inner, status: &VddStatus) {
    g.driver = json!({
        "state": status.state.as_str(),
        "instance": status.adapter.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
        "enabled": status.enabled.unwrap_or(false),
    });
}

fn probe_devices(ctx: &Ctx) -> (String, Vec<Value>) {
    let adb = match ctx.adb() {
        Ok(adb) => adb,
        Err(err) => return (format!("adb 不可用：{err}"), Vec::new()),
    };
    let cancel = CancelToken::new();
    match adb.devices(&cancel) {
        Ok(listing) => {
            let usb_devices: Vec<Value> = listing
                .ready()
                .map(|device| {
                    let model = device.fields.get("model").map(String::as_str).unwrap_or("");
                    usb_device_json(&device.serial, model)
                })
                .collect();
            let text = if let Some(device) = listing.ready().next() {
                let model = device
                    .fields
                    .get("model")
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim();
                if !model.is_empty() && model != device.serial {
                    format!("{model}  ·  {}", device.serial)
                } else {
                    device.serial.clone()
                }
            } else if !listing.devices.is_empty() {
                let parts: Vec<String> = listing
                    .devices
                    .iter()
                    .map(|d| format!("{}={}", d.serial, d.state))
                    .collect();
                format!("已连接但未授权: {}", parts.join(", "))
            } else {
                "没有检测到设备（用数据线连上，并打开 USB 调试）".to_string()
            };
            (text, usb_devices)
        }
        Err(err) => (format!("adb 不可用：{err}"), Vec::new()),
    }
}

fn timestamp_name(unix_ms: u64) -> String {
    let total_secs = unix_ms / 1000;
    let days = (total_secs / 86_400) as i64;
    let rem = total_secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mo <= 2 { y + 1 } else { y };
    format!("{year:04}{mo:02}{d:02}-{h:02}{m:02}{s:02}")
}

/// UI executable that hosts the tray icon (the `notify` subcommand lives in
/// `DroidExtend.exe`, not in the Engine). Set once at startup from `--ui-exe`
/// or resolved next to the Engine binary.
static UI_EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Registers the UI executable used for tray notifications.
pub fn set_ui_exe(path: PathBuf) {
    let _ = UI_EXE.set(path);
}

/// Resolves the UI executable that shows tray notifications.
///
/// Order: the registered `--ui-exe`, then `DroidExtend.exe` / `dx-app.exe`
/// next to the current executable, then the current executable itself.
#[must_use]
pub fn ui_exe() -> PathBuf {
    if let Some(path) = UI_EXE.get() {
        return path.clone();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["DroidExtend.exe", "dx-app.exe"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
        return exe;
    }
    PathBuf::from("DroidExtend.exe")
}

/// Shows a notification as a native tray balloon (no PowerShell, no window).
///
/// The Engine owns no tray icon: it always routes the balloon through the UI
/// executable's `notify` subcommand (see [`dx_core::win::spawn_notify_helper_for`]).
/// The helper launches the UI directly when the Engine is not elevated and
/// borrows Explorer's token when it is, because Windows suppresses balloons
/// raised by elevated processes.
fn toast(title: &str, body: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = ui_exe();
        dx_core::win::spawn_notify_helper_for(&exe, title, body)
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
        Err("通知需要 Windows".to_string())
    }
}

/// Delivers one category notification when it is enabled in the current
/// settings, with the legacy 30-second duplicate guard.
///
/// The master `notify` switch and the matching `notify_*` switch must both be
/// on (see [`Settings::notify_enabled`]). Headless backends never show toasts.
fn notify(ctx: &Ctx, kind: NotifyKind, title: &str, body: &str) -> bool {
    if ctx.headless {
        return false;
    }
    {
        let mut g = lock_inner(&ctx.shared);
        let Some(index) = NotifyKind::ALL.iter().position(|k| *k == kind) else {
            return false;
        };
        if !g.notify_ok[index] {
            return false;
        }
        let now = Instant::now();
        g.notify_recent
            .retain(|(at, _, _, _)| now.duration_since(*at) < Duration::from_secs(30));
        if g.notify_recent
            .iter()
            .any(|(_, k, t, b)| *k == kind && t == title && b == body)
        {
            return false;
        }
        g.notify_recent
            .push((now, kind, title.to_string(), body.to_string()));
    }
    match toast(title, body) {
        Ok(()) => true,
        Err(err) => {
            ctx.log("err", &format!("通知发送失败: {err}"));
            false
        }
    }
}

// ----------------------------------------------------------------------------
// session orchestration (worker side)
// ----------------------------------------------------------------------------

struct DisplayArea {
    rect: dx_media::CaptureRect,
    target: String,
}

fn apply_display(
    display: &DisplayBackend,
    settings: &Settings,
    ctx: &Ctx,
) -> Result<DisplayArea, String> {
    if settings.mode == "mirror" {
        let target = display.mirror_target(None);
        let Some(mon) = target.monitor else {
            return Err(
                pick(ctx.lang, "没有找到可以镜像的显示器", "no monitor to mirror").to_string(),
            );
        };
        ctx.log(
            "info",
            &format!(
                "镜像模式：采集 {} ({}) {}x{}",
                mon.name, mon.desc, mon.rect.width, mon.rect.height
            ),
        );
        let rect = dx_media::CaptureRect {
            left: mon.rect.left,
            top: mon.rect.top,
            width: mon.rect.width,
            height: mon.rect.height,
        };
        return Ok(DisplayArea {
            rect,
            target: mon.name,
        });
    }
    let position = if settings.position == "custom" {
        Position::parse(&format!("{},{}", settings.pos_x, settings.pos_y))
            .unwrap_or(Position::Right)
    } else {
        Position::parse(&settings.position).unwrap_or(Position::Right)
    };
    let req = ApplyRequest {
        width: settings.width,
        height: settings.height,
        hz: settings.hz,
        position,
        gap: 0,
    };
    let mut say = |line: &str| ctx.log("info", line);
    let ext = display.extend(&req, &mut say).map_err(|e| {
        format!(
            "{}: {e}",
            pick(ctx.lang, "准备拓展屏失败", "display setup failed")
        )
    })?;
    let Some(rect0) = ext.rect else {
        return Err(pick(
            ctx.lang,
            "拓展屏没有找到可用的显示位置",
            "no desktop rect for the extended display",
        )
        .to_string());
    };
    let rect = dx_media::CaptureRect {
        left: rect0.left,
        top: rect0.top,
        width: rect0.width,
        height: rect0.height,
    };
    Ok(DisplayArea {
        rect,
        target: ext.device,
    })
}

fn begin_start(
    shared: &Arc<Shared>,
    ctx: Ctx,
    settings: Settings,
    auto: bool,
    wifi: Option<WifiTarget>,
    lan: Option<Arc<LanService>>,
) -> bool {
    if let Some(target) = wifi {
        return begin_wireless_wait(shared, ctx, settings, auto, target, lan);
    }
    {
        let mut g = lock_inner(shared);
        if g.closing || g.busy || g.streaming || g.session.is_some() {
            return false;
        }
        g.busy = true;
        g.auto_cancel = true;
        g.gpu_logged = false;
        g.stat = "connecting";
        g.note.clear();
        g.fatal = None;
    }
    thread::spawn(move || start_worker(ctx, settings, auto));
    true
}

/// Starts a wireless session by first waiting for the phone to present the
/// pairing token on the video port. Only a successful handshake creates the
/// virtual display and the encoder, so a phone that merely reaches the port
/// (or a port scanner) never counts as connected and never lights up a display.
fn begin_wireless_wait(
    shared: &Arc<Shared>,
    ctx: Ctx,
    settings: Settings,
    auto: bool,
    target: WifiTarget,
    lan: Option<Arc<LanService>>,
) -> bool {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut g = lock_inner(shared);
        if g.closing || g.busy || g.streaming || g.session.is_some() || g.wireless_wait.is_some() {
            return false;
        }
        g.busy = true;
        g.auto_cancel = false;
        g.gpu_logged = false;
        g.stat = "waiting";
        g.note.clear();
        g.fatal = None;
        g.wireless_name = Some(target.name.clone());
        g.wireless_wait = Some(Arc::clone(&cancel));
    }
    thread::spawn(move || wireless_wait_worker(ctx, settings, auto, target, cancel, lan));
    true
}

/// Back to a clean "not streaming" state after a wireless wait was cancelled
/// (the user pressed Stop, or the window is closing).
fn finish_wireless_wait(ctx: &Ctx, stat: &'static str) {
    let mut g = lock_inner(&ctx.shared);
    g.wireless_wait = None;
    g.wireless_name = None;
    g.busy = false;
    g.streaming = false;
    g.stream_size = None;
    g.stat = stat;
}

/// Result of sniffing the phone's opening lines at the accept gate.
enum WirelessHello {
    /// A v2 encrypted handshake (`DXH2 <hz>` + `DXA2 <nonce>`): the real
    /// challenge/proof validation happens in the session's stream server.
    V2,
    /// A pre-3.6 phone that still sends `DXH1` + the token in clear text.
    Legacy,
    Invalid,
}

/// Checks the phone's opening lines (`DXH2 <hz>\n` + `DXA2 <nonce>\n`)
/// without consuming them: the bytes stay in the socket for the session's
/// stream server, which performs the complete v2 handshake on the same
/// connection it was handed over (see `ServerConfig::preaccepted`). Anything
/// malformed — and any legacy `DXH1` hello — is rejected here.
fn wireless_handshake_ok(sock: &std::net::TcpStream) -> WirelessHello {
    let mut buf = [0u8; 256];
    let deadline = Instant::now() + Duration::from_millis(1500);
    let total = loop {
        match sock.peek(&mut buf) {
            Ok(0) => return WirelessHello::Invalid,
            Ok(n) => {
                if buf[..n].iter().filter(|b| **b == b'\n').count() >= 2 {
                    break n;
                }
                if n == buf.len() {
                    return WirelessHello::Invalid;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return WirelessHello::Invalid,
        }
        if Instant::now() >= deadline {
            return WirelessHello::Invalid;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let text = String::from_utf8_lossy(&buf[..total]);
    let mut lines = text.lines();
    let Some(first) = lines.next() else {
        return WirelessHello::Invalid;
    };
    let Some(second) = lines.next() else {
        return WirelessHello::Invalid;
    };
    let second = second.trim_end_matches('\r');
    if first.starts_with("DXH1 ") && second.starts_with("DXA1 ") {
        return WirelessHello::Legacy;
    }
    if first.starts_with("DXH2 ") && second.starts_with("DXA2 ") {
        return WirelessHello::V2;
    }
    WirelessHello::Invalid
}

fn wireless_wait_worker(
    ctx: Ctx,
    settings: Settings,
    auto: bool,
    target: WifiTarget,
    cancel: Arc<AtomicBool>,
    lan: Option<Arc<LanService>>,
) {
    let name = if target.name.is_empty() {
        target.device_id.clone()
    } else {
        target.name.clone()
    };
    ctx.log(
        "info",
        &format!(
            "无线投屏：等待 {name} 连接（视频 TCP {} / 触控 TCP {}）…",
            settings.host_port, settings.touch_port
        ),
    );
    let listener = match std::net::TcpListener::bind(("0.0.0.0", settings.host_port)) {
        Ok(listener) => listener,
        Err(err) => {
            let msg = if ctx.lang == "en" {
                format!(
                    "could not listen on video port {}: {err}",
                    settings.host_port
                )
            } else {
                format!("视频端口 {} 监听失败：{err}", settings.host_port)
            };
            complete_start(ctx, settings, auto, Err(msg));
            return;
        }
    };
    let _ = listener.set_nonblocking(true);
    let mut accepted: Option<std::net::TcpStream> = None;
    // The phone no longer dials in on its own: ask it to connect through the
    // LAN service, and repeat the datagram every second while we wait, until
    // the phone connects or the wait is cancelled / times out. The first
    // request goes out only after the listener is bound, so the phone's dial
    // is accepted even if it answers immediately.
    let mut last_connect_req: Option<Instant> = None;
    let mut connect_req_logged = false;
    let mut connect_req_failed_logged = false;
    let wait_started = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        if lock_inner(&ctx.shared).closing {
            break;
        }
        if wait_started.elapsed() >= WIRELESS_WAIT_TIMEOUT {
            let msg = if ctx.lang == "en" {
                format!(
                    "timed out waiting for {name} to connect after {} seconds. Make sure the phone is on the same network with DroidExtend open, then try again.",
                    WIRELESS_WAIT_TIMEOUT.as_secs()
                )
            } else {
                format!(
                    "等待 {name} 连接超时（{} 秒内没有收到通过校验的连接）。请确认手机与电脑在同一网络并已打开 DroidExtend，然后再试。",
                    WIRELESS_WAIT_TIMEOUT.as_secs()
                )
            };
            ctx.log("err", &msg);
            complete_start(ctx, settings, auto, Err(msg));
            return;
        }
        if let Some(lan) = &lan {
            let due = last_connect_req
                .map_or(true, |at| at.elapsed() >= WIRELESS_CONNECT_RESEND_INTERVAL);
            if due {
                last_connect_req = Some(Instant::now());
                if lan.request_connect(&target.device_id) {
                    if !connect_req_logged {
                        connect_req_logged = true;
                        ctx.log(
                            "info",
                            &format!("无线投屏：已向 {name} 发送连接请求，等待手机连接…"),
                        );
                    }
                } else if !connect_req_failed_logged {
                    connect_req_failed_logged = true;
                    ctx.log(
                        "info",
                        &format!(
                            "无线投屏：暂时无法向 {name} 发送连接请求（手机不在线或地址未知），稍后重试…"
                        ),
                    );
                }
            }
        }
        match listener.accept() {
            Ok((sock, addr)) => {
                let _ = sock.set_nonblocking(false);
                let _ = sock.set_read_timeout(Some(Duration::from_millis(1500)));
                let _ = sock.set_write_timeout(Some(Duration::from_millis(500)));
                let hello = wireless_handshake_ok(&sock);
                if matches!(hello, WirelessHello::V2) {
                    // Keep this connection for the session: the hello lines
                    // were only peeked at, so the stream server can read them
                    // again and answer on the same socket. Previously this
                    // socket was closed and the phone had to dial again after
                    // the session listener was up — losing the phone's own
                    // connect/reconnect state for a moment (issue #9).
                    let _ = sock.set_read_timeout(None);
                    let _ = sock.set_write_timeout(None);
                    accepted = Some(sock);
                    break;
                }
                drop(sock);
                match hello {
                    WirelessHello::Legacy => ctx.log(
                        "info",
                        &format!(
                            "无线投屏：{} 的手机端仍是旧版无线协议，已拒绝；请把手机端 App 更新到最新版后重试。",
                            addr.ip()
                        ),
                    ),
                    _ => ctx.log(
                        "info",
                        &format!("无线投屏：拒绝了一个未通过配对的连接（{}）", addr.ip()),
                    ),
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(err) => {
                let msg = if ctx.lang == "en" {
                    format!("error while waiting for the phone: {err}")
                } else {
                    format!("等待手机连接时出错：{err}")
                };
                complete_start(ctx, settings, auto, Err(msg));
                return;
            }
        }
    }
    drop(listener);
    if cancel.load(Ordering::SeqCst) || lock_inner(&ctx.shared).closing {
        drop(accepted);
        finish_wireless_wait(&ctx, "stopped");
        return;
    }
    let Some(sock) = accepted else {
        finish_wireless_wait(&ctx, "stopped");
        return;
    };
    ctx.log(
        "info",
        pick(
            ctx.lang,
            "手机握手通过，正在准备无线投屏…",
            "Phone authenticated; preparing the wireless session...",
        ),
    );
    let built = build_wireless_session(&ctx, &settings, &target, sock);
    if cancel.load(Ordering::SeqCst) || lock_inner(&ctx.shared).closing {
        if let Ok((handle, _, _, _, _)) = built {
            let _ = handle.stop(STOP_TIMEOUT);
        }
        finish_wireless_wait(&ctx, "stopped");
        return;
    }
    complete_start(ctx, settings, auto, built);
}

fn start_worker(ctx: Ctx, settings: Settings, auto: bool) {
    let built = build_session(&ctx, &settings);
    complete_start(ctx, settings, auto, built);
}

fn complete_start(
    ctx: Ctx,
    settings: Settings,
    auto: bool,
    built: Result<(Arc<SessionHandle>, String, String, u32, u32), String>,
) {
    match built {
        Ok((handle, target, serial, stream_w, stream_h)) => {
            let capture_label = handle.snapshot().ok().and_then(|s| {
                capture_label_from_live(
                    ctx.lang,
                    s.capture.gpu.as_deref(),
                    s.capture.backend.as_deref(),
                )
            });
            let monitor = Arc::clone(&handle);
            let closing = {
                let mut g = lock_inner(&ctx.shared);
                if g.closing {
                    g.busy = false;
                    g.wireless_wait = None;
                    true
                } else {
                    g.session = Some(handle);
                    g.serial = Some(serial);
                    g.busy = false;
                    g.streaming = true;
                    g.did_stream = true;
                    g.stat = "streaming";
                    g.wireless_wait = None;
                    g.reconnect_deadline = None;
                    g.display = target.clone();
                    g.display_target = Some(target.clone());
                    g.stream_size = Some((stream_w, stream_h));
                    if let Some(label) = &capture_label {
                        g.gpu = label.clone();
                        g.gpu_logged = true;
                    }
                    false
                }
            };
            if closing {
                ctx.log("info", "窗口正在关闭，取消本次投屏。");
                return;
            }
            if let Some(label) = &capture_label {
                ctx.log("info", &format!("采集显卡: {label}"));
            }
            let _ = dx_display::selfheal::write_marker(&ctx.data_dir, &ctx.root);
            ctx.log(
                "ok",
                &format!(
                    "=== 投屏已开始：{} {}x{}@{} {} ===",
                    settings.mode, stream_w, stream_h, settings.fps, target
                ),
            );
            let kind = if auto {
                NotifyKind::Stream
            } else {
                NotifyKind::Manual
            };
            let mode_label = if settings.mode == "mirror" {
                pick(ctx.lang, "镜像", "Mirror")
            } else {
                pick(ctx.lang, "扩展桌面", "Extended desktop")
            };
            let body = format!(
                "{mode_label}  {stream_w}x{stream_h}@{}  {target}",
                settings.fps
            );
            let _ = notify(
                &ctx,
                kind,
                pick(ctx.lang, "投屏已开始", "Streaming started"),
                &body,
            );
            spawn_session_monitor(ctx.clone(), monitor);
            // 每次连接建立（有线或无线）都核对一次版本：开启自动检查更新时
            // 静默查询，有新版本由 pump_auto_update 弹给用户决定是否更新。
            check_update_on_connect(&ctx, &settings);
        }
        Err(msg) => {
            {
                let mut g = lock_inner(&ctx.shared);
                g.busy = false;
                g.streaming = false;
                g.stream_size = None;
                g.stat = "ready";
                g.wireless_wait = None;
                g.wireless_name = None;
            }
            ctx.log("err", &format!("开始失败: {msg}"));
            let _ = notify(
                &ctx,
                NotifyKind::Fail,
                pick(ctx.lang, "投屏没有开始", "Streaming did not start"),
                &msg,
            );
        }
    }
}

/// Display name of the paired phone for log lines and notifications.
fn phone_display_name(ctx: &Ctx, name: Option<&str>) -> String {
    name.filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| pick(ctx.lang, "手机", "Phone"))
        .to_string()
}

/// Stops the session from the monitor thread after the reconnect grace
/// expired (or the phone app said goodbye). Returns `false` without doing
/// anything when the user, a shutdown or another operation already owns the
/// stop, so the monitor never races the user's 「停止」 or doubles the stop.
fn monitor_stop_session(ctx: &Ctx, handle: &Arc<SessionHandle>, stat: &'static str) -> bool {
    {
        let mut g = lock_inner(&ctx.shared);
        let current = g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, handle));
        if g.closing || !current || g.busy {
            return false;
        }
        g.busy = true;
        g.stat = "stopping";
        g.reconnect_deadline = None;
    }
    stop_blocking(ctx);
    let mut g = lock_inner(&ctx.shared);
    g.streaming = false;
    g.busy = false;
    g.stat = stat;
    g.wireless_name = None;
    g.reconnect_deadline = None;
    true
}

/// Watches a running session and notifies about interruptions and recovery.
///
/// A wireless phone that drops its TCP connection without saying goodbye gets
/// a grace period ([`WIRELESS_RECONNECT_GRACE`]): the session thread, the
/// capture and the virtual display stay alive while the monitor keeps watching
/// for the phone to come back. The session is stopped only when the grace
/// expires, when the phone sends an `app_gone` notice, or when the user stops.
fn spawn_session_monitor(ctx: Ctx, handle: Arc<SessionHandle>) {
    thread::spawn(move || {
        let mut prev = match handle.snapshot() {
            Ok(snap) => snap.state,
            Err(_) => return,
        };
        // Highest session-event seq already inspected for phone notices.
        let mut last_event_seq = 0u64;
        loop {
            thread::sleep(SESSION_MONITOR_TICK);
            {
                let g = lock_inner(&ctx.shared);
                let current = g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &handle));
                if g.closing || !current {
                    // Stopped by the user / shutdown or replaced: the grace
                    // belongs to this session, so drop it with the session.
                    drop(g);
                    let mut g = lock_inner(&ctx.shared);
                    if g.session.is_none() {
                        g.reconnect_deadline = None;
                    }
                    return;
                }
            }
            let Ok(snap) = handle.snapshot() else {
                let mut g = lock_inner(&ctx.shared);
                if g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &handle)) {
                    g.reconnect_deadline = None;
                    if g.stat == "reconnecting" {
                        g.stat = "streaming";
                    }
                }
                return;
            };
            let state = snap.state;
            let wireless = {
                let g = lock_inner(&ctx.shared);
                g.serial.as_deref().is_some_and(|s| s.starts_with("wifi:"))
            };

            // An explicit `app_gone` notice from the phone app is a real
            // goodbye: stop at once, even if the socket drop was seen first
            // and the session already sits in its grace period.
            let mut app_gone = false;
            for event in &snap.events {
                if event.seq <= last_event_seq {
                    continue;
                }
                last_event_seq = event.seq;
                if let SessionEventKind::PhoneNotice { code, kind, .. } = &event.kind {
                    if kind == "app_gone" || *code == dx_protocol::touch::APP_GONE {
                        app_gone = true;
                    }
                }
            }
            if app_gone && wireless {
                ctx.log("err", dx_protocol::touch::NOTICE_TEXT_APP_GONE);
                let phone =
                    phone_display_name(&ctx, lock_inner(&ctx.shared).wireless_name.as_deref());
                let body = if ctx.lang == "en" {
                    format!("DroidExtend was closed on {phone}; casting stopped.")
                } else {
                    format!("「{phone}」上的 DroidExtend 已关闭，投屏已中断。")
                };
                let _ = notify(
                    &ctx,
                    NotifyKind::Fail,
                    pick(ctx.lang, "手机已断开连接", "Phone disconnected"),
                    &body,
                );
                let _ = monitor_stop_session(&ctx, &handle, "stopped");
                return;
            }

            // The phone came back within the grace period: cancel the grace
            // and return to the normal streaming state. The session, capture
            // and virtual display were never touched.
            let mut resumed = false;
            if state == SessionState::Streaming {
                let mut g = lock_inner(&ctx.shared);
                let current = g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &handle));
                if current && g.reconnect_deadline.take().is_some() {
                    g.stat = "streaming";
                    resumed = true;
                }
                drop(g);
                if resumed {
                    let phone =
                        phone_display_name(&ctx, lock_inner(&ctx.shared).wireless_name.as_deref());
                    ctx.log("info", &format!("无线投屏：{phone} 已重新连接。"));
                    let _ = notify(
                        &ctx,
                        NotifyKind::Misc,
                        pick(ctx.lang, "手机已重新连接", "Phone reconnected"),
                        pick(ctx.lang, "无线投屏已恢复。", "Wireless casting resumed."),
                    );
                }
            }

            // Terminal states end the monitor; drop any grace label first so
            // the UI does not keep showing "reconnecting".
            if state != prev
                && matches!(
                    state,
                    SessionState::Stopped | SessionState::Failed | SessionState::Idle
                )
            {
                let mut g = lock_inner(&ctx.shared);
                if g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &handle))
                    && g.reconnect_deadline.take().is_some()
                {
                    g.stat = "streaming";
                }
            }

            if state != prev {
                // Wireless drop without an `app_gone` notice: do NOT stop.
                // Keep the session thread, the capture and the virtual display,
                // and wait up to WIRELESS_RECONNECT_GRACE for the phone to come
                // back. Only the grace expiry (or APP_GONE above, or the user's
                // 「停止」) runs the stop path.
                if state == SessionState::Listening
                    && matches!(
                        prev,
                        SessionState::Streaming | SessionState::RecoveringCapture
                    )
                    && wireless
                {
                    let entered = {
                        let mut g = lock_inner(&ctx.shared);
                        let current = g.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &handle));
                        if g.closing || !current || g.busy || g.reconnect_deadline.is_some() {
                            false
                        } else {
                            g.reconnect_deadline = Some(Instant::now() + WIRELESS_RECONNECT_GRACE);
                            g.stat = "reconnecting";
                            true
                        }
                    };
                    if entered {
                        let phone = phone_display_name(
                            &ctx,
                            lock_inner(&ctx.shared).wireless_name.as_deref(),
                        );
                        ctx.log(
                            "info",
                            &format!(
                                "无线投屏：{phone} 已断开连接，等待重连（{} 秒）…",
                                WIRELESS_RECONNECT_GRACE.as_secs()
                            ),
                        );
                        let _ = notify(
                            &ctx,
                            NotifyKind::Fail,
                            pick(ctx.lang, "手机连接断开", "Phone disconnected"),
                            pick(
                                ctx.lang,
                                "正在等待重新连接（30 秒）…",
                                "Waiting to reconnect (30 s)...",
                            ),
                        );
                    }
                    // Either the grace just started or the session is already
                    // being stopped by the user: nothing else to announce.
                    prev = state;
                    continue;
                }
                let reason = snap
                    .events
                    .iter()
                    .rev()
                    .find_map(|event| match &event.kind {
                        SessionEventKind::CaptureLost { reason } => Some(reason.clone()),
                        SessionEventKind::CaptureRestartFailed { error } => Some(error.clone()),
                        _ => None,
                    });
                match (prev, state) {
                    (SessionState::Streaming, SessionState::Listening) => {
                        let _ = notify(
                            &ctx,
                            NotifyKind::Fail,
                            pick(ctx.lang, "投屏中断了", "Streaming interrupted"),
                            pick(
                                ctx.lang,
                                "手机连接断开了。确认手机端 App 还在前台，或重新插一下数据线。",
                                "The phone disconnected. Keep the phone app in the foreground or reconnect the cable.",
                            ),
                        );
                    }
                    (from, SessionState::RecoveringCapture)
                        if from != SessionState::RecoveringCapture =>
                    {
                        let body = match reason {
                            Some(reason) if !reason.trim().is_empty() => {
                                if ctx.lang == "en" {
                                    format!("Capture stopped: {reason}. Reconnecting...")
                                } else {
                                    format!("采集中断：{reason}。正在自动重连…")
                                }
                            }
                            _ => pick(
                                ctx.lang,
                                "采集中断，正在自动重连…",
                                "Capture stopped; reconnecting...",
                            )
                            .to_string(),
                        };
                        let _ = notify(
                            &ctx,
                            NotifyKind::Fail,
                            pick(ctx.lang, "投屏中断了", "Streaming interrupted"),
                            &body,
                        );
                    }
                    (SessionState::RecoveringCapture, SessionState::Streaming) if !resumed => {
                        let _ = notify(
                            &ctx,
                            NotifyKind::Misc,
                            pick(ctx.lang, "投屏已恢复", "Streaming resumed"),
                            pick(ctx.lang, "采集已经重新接上。", "Capture is running again."),
                        );
                    }
                    (from, SessionState::Failed) if from != SessionState::Failed => {
                        let body = reason.unwrap_or_else(|| {
                            pick(
                                ctx.lang,
                                "会话遇到无法恢复的错误，请点「停止」后重新开始。",
                                "The session hit an unrecoverable error. Stop and start again.",
                            )
                            .to_string()
                        });
                        let _ = notify(
                            &ctx,
                            NotifyKind::Fail,
                            pick(ctx.lang, "投屏失败", "Streaming failed"),
                            &body,
                        );
                    }
                    _ => {}
                }
                prev = state;
            }
            // Reconnect grace expiry: the phone did not come back in time, so
            // run the existing stop path (notify + stop_blocking removes the
            // virtual display). `monitor_stop_session` re-checks the session
            // under the lock, so a user 「停止」 that already took over wins.
            let deadline = lock_inner(&ctx.shared).reconnect_deadline;
            if let Some(deadline) = deadline {
                if Instant::now() >= deadline {
                    let phone =
                        phone_display_name(&ctx, lock_inner(&ctx.shared).wireless_name.as_deref());
                    ctx.log(
                        "info",
                        &format!(
                            "无线投屏：{phone} 等待重连超时（{} 秒），已停止投屏。",
                            WIRELESS_RECONNECT_GRACE.as_secs()
                        ),
                    );
                    let _ = notify(
                        &ctx,
                        NotifyKind::Fail,
                        pick(ctx.lang, "手机未重新连接", "Phone did not reconnect"),
                        pick(
                            ctx.lang,
                            "等待重新连接超时，已停止无线投屏。",
                            "Timed out waiting for the phone to reconnect; wireless casting stopped.",
                        ),
                    );
                    let _ = monitor_stop_session(&ctx, &handle, "stopped");
                    return;
                }
            }
            if matches!(
                state,
                SessionState::Stopped | SessionState::Failed | SessionState::Idle
            ) {
                return;
            }
        }
    });
}

fn build_session(
    ctx: &Ctx,
    settings: &Settings,
) -> Result<(Arc<SessionHandle>, String, String, u32, u32), String> {
    ctx.log(
        "info",
        pick(ctx.lang, "连接手机…", "Connecting to the phone..."),
    );
    let adb = ctx.adb()?;
    let cancel = CancelToken::new();
    let device = find_device(&adb, &cancel).map_err(|f| failure_text(&f, ctx.lang))?;
    let serial = device.serial.clone();
    ctx.log(
        "info",
        pick(ctx.lang, "准备拓展屏…", "Preparing the extended display..."),
    );
    let display = ctx.display();
    let area = apply_display(&display, settings, ctx)?;
    // The stream must match the rectangle that is actually captured. In
    // mirror mode that is the full physical monitor at its native resolution
    // (for example 2560x1600), not the extend-mode resolution from settings;
    // the phone scales the whole picture to fit its own screen. Extend mode
    // normally has rect == settings size, and using the rect keeps capture and
    // handshake consistent even if Windows placed the virtual screen
    // differently.
    let stream_w = area.rect.width;
    let stream_h = area.rect.height;
    if stream_w == 0 || stream_h == 0 {
        return Err(pick(
            ctx.lang,
            "采集区域尺寸无效（0x0）",
            "capture rectangle has an invalid size (0x0)",
        )
        .to_string());
    }
    if settings.mode == "mirror" {
        let message = if ctx.lang == "en" {
            format!(
                "Mirror mode: streaming the captured display at its native {}x{}; the tablet scales it to fit",
                stream_w, stream_h
            )
        } else {
            format!(
                "镜像模式：按被镜像显示器原始分辨率 {}x{} 输出，平板自适应显示",
                stream_w, stream_h
            )
        };
        ctx.log("info", &message);
    }
    ctx.log(
        "info",
        pick(ctx.lang, "准备手机端 App…", "Preparing the phone app..."),
    );
    ctx.shared
        .touch_flag
        .store(settings.touch, Ordering::Relaxed);
    let mut prompt = GuiPrompt { ctx: ctx.clone() };
    let sink = GuiSink { ctx: ctx.clone() };
    let options = PrepareOptions {
        host_port: HOST_PORT,
        touch_port: INPUT_PORT,
        touch_enabled: settings.touch,
        reinstall: settings.reinstall_apk,
        auto_launch: true,
        package: DEFAULT_PACKAGE.to_string(),
        component: DEFAULT_COMPONENT.to_string(),
        apk: None,
        approve_on_timeout: true,
    };
    prepare_device(&adb, &serial, &options, &mut prompt, &sink, &cancel)
        .map_err(|f| failure_text(&f, ctx.lang))?;
    ctx.log(
        "info",
        pick(ctx.lang, "启动编码…", "Starting the encoder..."),
    );
    let encoder = settings.encoder.clone();
    let is_hevc = encoder.contains("265") || encoder.contains("hevc");
    let codec = if is_hevc {
        Codec::parse("hevc")
    } else {
        Codec::parse("h264")
    }
    .ok_or_else(|| "invalid codec".to_string())?;
    let backend_pref = BackendPreference::parse(&settings.backend)
        .or_else(|| BackendPreference::parse("auto"))
        .ok_or_else(|| "invalid capture backend".to_string())?;
    let rc_str = settings.rate_control.clone();
    let rate_control = RateControl::parse(&rc_str)
        .or_else(|| RateControl::parse("vbr"))
        .ok_or_else(|| "invalid rate control".to_string())?;
    let bitrate = if settings.mode == "extend" {
        settings.bitrate_mbps.max(4)
    } else {
        settings.bitrate_mbps
    };
    let quality = settings.quality.min(51) as u8;
    let note = quality_note(&encoder, &rc_str, settings.quality, bitrate, None);
    let capture_adapter = parse_capture_gpu(&settings.capture_gpu).map(|(adapter, _)| adapter);
    let media_config = MediaConfig {
        root: ctx.root.clone(),
        backend: backend_pref,
        encoder: encoder.clone(),
        codec,
        fps: settings.fps,
        width: stream_w,
        height: stream_h,
        rect: area.rect,
        rect_desc: Some(area.target.clone()),
        quality,
        rate_control,
        bitrate_mbps: bitrate,
        preset: Some(settings.preset.clone()),
        draw_mouse: settings.draw_mouse,
        adapter: capture_adapter,
        dda_adapter: capture_adapter,
        ..MediaConfig::default()
    };
    let media_log: dx_media::MediaLog = {
        let ctx = ctx.clone();
        Arc::new(move |line: &str| ctx.log("info", line))
    };
    let media = Arc::new(MediaCapture::new(media_config, media_log, None));
    let capture: Arc<dyn CaptureSource> = Arc::new(MediaCaptureSource::new(media));
    let log_sink: LogSink = {
        let ctx = ctx.clone();
        Arc::new(move |line: &str| ctx.log("info", line))
    };
    let link_adb = ctx.adb()?;
    let link: Option<Arc<dyn LinkManager>> = Some(Arc::new(
        AdbLinkManager::new(link_adb, Some(serial.clone()), Arc::clone(&log_sink))
            .with_touch_flag(Arc::clone(&ctx.shared.touch_flag)),
    ));
    let deps = SessionDeps {
        capture,
        link,
        clock: Arc::new(SystemClock),
        log: Arc::clone(&log_sink),
    };
    let config = SessionConfig {
        server: ServerConfig {
            port: HOST_PORT,
            ..ServerConfig::default()
        },
        width: stream_w,
        height: stream_h,
        fps: settings.fps,
        encoder,
        note,
        match_phone: settings.match_phone,
        touch: settings.touch,
        touch_port: INPUT_PORT,
        touch_rect: Some(ScreenRect::new(
            area.rect.left,
            area.rect.top,
            area.rect.width as i32,
            area.rect.height as i32,
        )),
        touch_device: None,
        touch_auth: AuthMode::Compat,
        touch_secret: None,
        touch_inject: InjectMode::Win32,
        ..SessionConfig::default()
    };
    let handle = SessionHandle::spawn_with_trace(config, deps, None)
        .map_err(|e| format!("无法启动会话: {e}"))?;
    if let Err(err) = handle.start(START_TIMEOUT) {
        let _ = handle.stop(START_TIMEOUT);
        return Err(format!("会话启动失败: {err}"));
    }
    Ok((Arc::new(handle), area.target, serial, stream_w, stream_h))
}

/// Builds a wireless session: no adb, capture + encoder as in USB mode, the
/// video server listens on all interfaces and asks for the pairing token
/// (`DXA1`), and the touch server uses Strict HMAC with the same token.
fn build_wireless_session(
    ctx: &Ctx,
    settings: &Settings,
    target: &WifiTarget,
    preaccepted: std::net::TcpStream,
) -> Result<(Arc<SessionHandle>, String, String, u32, u32), String> {
    let name = if target.name.is_empty() {
        target.device_id.as_str()
    } else {
        target.name.as_str()
    };
    ctx.log(
        "info",
        &format!(
            "无线投屏：等待 {name} 连接（视频 TCP {} / 触控 TCP {}）…",
            settings.host_port, settings.touch_port
        ),
    );
    let display = ctx.display();
    let area = apply_display(&display, settings, ctx)?;
    let stream_w = area.rect.width;
    let stream_h = area.rect.height;
    if stream_w == 0 || stream_h == 0 {
        return Err(pick(
            ctx.lang,
            "采集区域尺寸无效（0x0）",
            "capture rectangle has an invalid size (0x0)",
        )
        .to_string());
    }
    ctx.shared
        .touch_flag
        .store(settings.touch, Ordering::Relaxed);
    ctx.log(
        "info",
        pick(ctx.lang, "启动编码…", "Starting the encoder..."),
    );
    let encoder = settings.encoder.clone();
    let is_hevc = encoder.contains("265") || encoder.contains("hevc");
    let codec = if is_hevc {
        Codec::parse("hevc")
    } else {
        Codec::parse("h264")
    }
    .ok_or_else(|| "invalid codec".to_string())?;
    let backend_pref = BackendPreference::parse(&settings.backend)
        .or_else(|| BackendPreference::parse("auto"))
        .ok_or_else(|| "invalid capture backend".to_string())?;
    let rc_str = settings.rate_control.clone();
    let rate_control = RateControl::parse(&rc_str)
        .or_else(|| RateControl::parse("vbr"))
        .ok_or_else(|| "invalid rate control".to_string())?;
    let bitrate = if settings.mode == "extend" {
        settings.bitrate_mbps.max(4)
    } else {
        settings.bitrate_mbps
    };
    let quality = settings.quality.min(51) as u8;
    let note = quality_note(&encoder, &rc_str, settings.quality, bitrate, None);
    let capture_adapter = parse_capture_gpu(&settings.capture_gpu).map(|(adapter, _)| adapter);
    let media_config = MediaConfig {
        root: ctx.root.clone(),
        backend: backend_pref,
        encoder: encoder.clone(),
        codec,
        fps: settings.fps,
        width: stream_w,
        height: stream_h,
        rect: area.rect,
        rect_desc: Some(area.target.clone()),
        quality,
        rate_control,
        bitrate_mbps: bitrate,
        preset: Some(settings.preset.clone()),
        draw_mouse: settings.draw_mouse,
        adapter: capture_adapter,
        dda_adapter: capture_adapter,
        ..MediaConfig::default()
    };
    let media_log: dx_media::MediaLog = {
        let ctx = ctx.clone();
        Arc::new(move |line: &str| ctx.log("info", line))
    };
    let media = Arc::new(MediaCapture::new(media_config, media_log, None));
    let capture: Arc<dyn CaptureSource> = Arc::new(MediaCaptureSource::new(media));
    let log_sink: LogSink = {
        let ctx = ctx.clone();
        Arc::new(move |line: &str| ctx.log("info", line))
    };
    let deps = SessionDeps {
        capture,
        link: None,
        clock: Arc::new(SystemClock),
        log: Arc::clone(&log_sink),
    };
    let config = SessionConfig {
        server: ServerConfig {
            port: settings.host_port,
            bind: std::net::Ipv4Addr::UNSPECIFIED.into(),
            auth_token: Some(target.token.clone()),
            preaccepted: Some(Arc::new(preaccepted)),
            ..ServerConfig::default()
        },
        width: stream_w,
        height: stream_h,
        fps: settings.fps,
        encoder,
        note,
        match_phone: settings.match_phone,
        touch: settings.touch,
        touch_port: settings.touch_port,
        touch_bind: Some("0.0.0.0".to_string()),
        touch_rect: Some(ScreenRect::new(
            area.rect.left,
            area.rect.top,
            area.rect.width as i32,
            area.rect.height as i32,
        )),
        touch_device: None,
        touch_auth: AuthMode::Strict,
        touch_secret: Some(target.token.clone()),
        touch_inject: InjectMode::Win32,
        ..SessionConfig::default()
    };
    let handle = SessionHandle::spawn_with_trace(config, deps, None)
        .map_err(|e| format!("无法启动无线会话: {e}"))?;
    if let Err(err) = handle.start(START_TIMEOUT) {
        let _ = handle.stop(STOP_TIMEOUT);
        return Err(format!("无线会话启动失败: {err}"));
    }
    Ok((
        Arc::new(handle),
        area.target,
        format!("wifi:{}", target.device_id),
        stream_w,
        stream_h,
    ))
}

fn stop_blocking(ctx: &Ctx) {
    let handle = { lock_inner(&ctx.shared).session.take() };
    if let Some(handle) = handle {
        match handle.stop(STOP_TIMEOUT) {
            Ok(_) => ctx.log(
                "ok",
                pick(
                    ctx.lang,
                    "已停止：虚拟屏从桌面摘下，驱动保持就绪",
                    "Stopped: display detached, driver kept ready",
                ),
            ),
            Err(err) => ctx.log("err", &format!("停止时出错: {err}")),
        }
        drop(handle);
    }
    // The touch server is down once the session stops; drop its reverse tunnel
    // too so no stray tunnel can stall the USB link while idle (stage 17).
    if !ctx.headless {
        let serial = { lock_inner(&ctx.shared).serial.clone() };
        if let Some(serial) = serial {
            if serial.starts_with("wifi:") {
                // No adb reverse tunnel exists for a wireless session.
            } else if let Ok(adb) = ctx.adb() {
                let cancel = CancelToken::new();
                let _ = adb.reverse_remove(&serial, INPUT_PORT, &cancel);
            }
        }
    }
    let display = ctx.display();
    let mut lines: Vec<String> = Vec::new();
    {
        let mut push = |line: &str| lines.push(line.to_string());
        let _ = dx_display::repair::release_display(display.vdd(), false, false, &mut push);
    }
    for line in lines {
        ctx.log("info", &line);
    }
    let _ = dx_display::selfheal::clear_marker(&ctx.data_dir);
    let status = display.status();
    let mut g = lock_inner(&ctx.shared);
    refresh_driver_locked(&mut g, &status);
    g.display_target = None;
    g.stream_size = None;
    g.reconnect_deadline = None;
}

fn auto_stream_worker(ctx: Ctx, shared: Arc<Shared>, settings: Settings, wait: u32) {
    let adb = match ctx.adb() {
        Ok(adb) => adb,
        Err(err) => {
            ctx.log("err", &format!("开机自动投屏没有开始：{err}"));
            let _ = notify(
                &ctx,
                NotifyKind::Fail,
                pick(
                    ctx.lang,
                    "自动投屏没有开始",
                    "The automatic start did not begin",
                ),
                &err,
            );
            return;
        }
    };
    let cancel = CancelToken::new();
    let wait_text = if wait == 0 {
        "会一直等到手机接上为止".to_string()
    } else {
        format!("最多等 {wait} 秒")
    };
    ctx.log(
        "info",
        &format!("开机自动投屏：开始等手机（{wait_text}）。"),
    );
    let started_at = Instant::now();
    let mut last_note = Instant::now() - Duration::from_secs(10);
    loop {
        {
            let g = lock_inner(&shared);
            if g.auto_cancel || g.streaming || g.busy || g.closing {
                return;
            }
        }
        if wait > 0 && started_at.elapsed() >= Duration::from_secs(u64::from(wait)) {
            ctx.log(
                "err",
                &format!("开机自动投屏：等了 {wait} 秒还没等到手机，这次算了。"),
            );
            let _ = notify(
                &ctx,
                NotifyKind::Fail,
                pick(
                    ctx.lang,
                    "自动投屏没有开始",
                    "The automatic start did not begin",
                ),
                &format!(
                    "{} {wait} {}",
                    pick(ctx.lang, "等手机等了", "Waited"),
                    pick(
                        ctx.lang,
                        "秒。连上数据线后点「开始投屏」。",
                        "seconds for the phone. Connect the cable, then press Start casting."
                    )
                ),
            );
            return;
        }
        let probe = probe_device(&adb, &cancel);
        if let Some(device) = probe.device() {
            ctx.log(
                "ok",
                &format!("开机自动投屏：手机到了（{}），开始投屏。", device.label()),
            );
            let _ = begin_start(&shared, ctx.clone(), settings.clone(), true, None, None);
            return;
        }
        if last_note.elapsed() >= Duration::from_secs(3) {
            last_note = Instant::now();
            let lang = lang_obj(ctx.lang);
            let hint = probe
                .user_message(lang)
                .map(|m| m.text(lang).to_string())
                .unwrap_or_else(|| probe_hint(&ctx));
            ctx.log("info", &format!("开机自动投屏：还在等 —— {hint}"));
        }
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(50));
            if lock_inner(&shared).auto_cancel {
                return;
            }
        }
    }
}

fn probe_hint(ctx: &Ctx) -> String {
    let adb = match ctx.adb() {
        Ok(adb) => adb,
        Err(err) => return err,
    };
    let cancel = CancelToken::new();
    match adb.devices(&cancel) {
        Ok(listing) if listing.devices.is_empty() => {
            "没有检测到设备（用数据线连上，并打开 USB 调试）".to_string()
        }
        Ok(listing) => listing
            .devices
            .iter()
            .map(|d| format!("{}={}", d.serial, d.state))
            .collect::<Vec<_>>()
            .join(", "),
        Err(err) => format!("adb 不可用：{err}"),
    }
}

// ----------------------------------------------------------------------------
// worker tasks for the remaining acts
// ----------------------------------------------------------------------------

/// 连接建立后核对一次版本（自动检查更新开启且非 headless 时）。
///
/// 与启动时的自动检查分开：每次投屏会话真正开始都会再查一次，结果走
/// `task_check_update(manual = false)` → `upd_auto_pending` → 前端询问。
fn check_update_on_connect(ctx: &Ctx, settings: &Settings) {
    if ctx.headless || !settings.check_updates {
        return;
    }
    {
        let mut g = lock_inner(&ctx.shared);
        if g.upd_check_busy {
            return;
        }
        g.upd_check_busy = true;
    }
    let worker = ctx.clone();
    let shared = Arc::clone(&ctx.shared);
    let prerelease = settings.check_prerelease;
    let lang = ctx.lang;
    let spawned = thread::Builder::new()
        .name("dx-upd-connect".into())
        .spawn(move || task_check_update(worker, shared, false, prerelease, lang));
    if spawned.is_err() {
        let mut g = lock_inner(&ctx.shared);
        g.upd_check_busy = false;
        ctx.log("err", "检查更新失败：无法启动检查线程");
    }
}

/// Background release check: logs the outcome and either stores the manual
/// result on the backend or queues the automatic offer for the next snapshot.
fn task_check_update(
    ctx: Ctx,
    shared: Arc<Shared>,
    manual: bool,
    prerelease: bool,
    lang: &'static str,
) {
    let cur = VERSION;
    if prerelease {
        ctx.log("info", "正在向 GitHub 查询最新版本（含测试版）…");
    } else {
        ctx.log("info", "正在向 GitHub 查询最新版本…");
    }
    let result = dx_update::check(cur, prerelease);
    {
        let mut g = lock_inner(&shared);
        g.upd_check_busy = false;
    }
    let update = match (result.ok, result.update) {
        (true, Some(update)) => update,
        (true, None) => {
            let msg = pick(
                lang,
                "GitHub 返回的内容无法识别",
                "unrecognised GitHub response",
            );
            report_check_failure(&ctx, &shared, manual, msg);
            return;
        }
        (false, _) => {
            let raw = result.error.trim();
            let msg = if raw.is_empty() {
                pick(lang, "未知错误", "unknown error")
            } else {
                raw
            };
            report_check_failure(&ctx, &shared, manual, msg);
            return;
        }
    };
    if !result.newer {
        ctx.log("ok", &format!("已是最新版本 v{cur}。"));
        if manual {
            let mut g = lock_inner(&shared);
            g.upd_msg = json!({
                "kind": "latest",
                "at": now_unix_ms() as f64 / 1000.0,
                "text": format!("已经是最新版本 v{cur}。"),
            });
        }
        return;
    }
    let tag = if update.pre {
        pick(lang, "（测试版）", " (beta)")
    } else {
        ""
    };
    let latest = update.latest.clone();
    ctx.log(
        "ok",
        &format!("发现新版本 v{latest}{tag}（当前 v{cur}）：{}", update.url),
    );
    let mut info = update.to_json();
    if manual {
        // A manual check always gets its own answer: the stamp tells the page
        // this is a fresh result and not the offer already shown this run.
        if let Some(obj) = info.as_object_mut() {
            obj.insert("at".to_string(), json!(now_unix_ms() as f64 / 1000.0));
        }
        let mut g = lock_inner(&shared);
        g.update = info;
        return;
    }
    let (title, body) = if lang == "en" {
        (
            format!("DroidExtend v{latest}{tag} is ready"),
            format!("You are on v{cur}. Check for updates installs it now."),
        )
    } else {
        (
            format!("DroidExtend v{latest}{tag} 可以用了"),
            format!("你现在是 v{cur}。「检查更新」可以现在就装。"),
        )
    };
    let _ = notify(&ctx, NotifyKind::Update, &title, &body);
    let key = format!("{latest}{tag}");
    let mut g = lock_inner(&shared);
    g.upd_auto_pending = Some(AutoUpdateOffer { key, info });
}

fn report_check_failure(ctx: &Ctx, shared: &Arc<Shared>, manual: bool, error: &str) {
    let one_line = error.replace('\n', " ");
    ctx.log("err", &format!("检查更新失败：{one_line}"));
    if manual {
        let mut g = lock_inner(shared);
        g.upd_msg = json!({
            "kind": "error",
            "at": now_unix_ms() as f64 / 1000.0,
            "text": format!(
                "查询 GitHub 失败：{one_line}\n\n（离线或被墙都不影响正常使用，可以手动打开：{}）",
                dx_update::RELEASES_URL
            ),
        });
    }
}

/// Background announcement check: fetches the repository announcement
/// document, updates the in-memory list and persists cache + state.
fn task_check_announcements(ctx: Ctx, shared: Arc<Shared>, manual: bool, lang: &'static str) {
    let outcome = dx_update::announce::fetch();
    let now = dx_update::announce::now_unix_secs();
    let today = dx_update::announce::today_utc();
    if outcome.ok {
        let payload = outcome.payload.clone().unwrap_or(Value::Null);
        let source = outcome.source.clone();
        let count = outcome.items.len();
        let state = {
            let mut g = lock_inner(&shared);
            g.ann_busy = false;
            g.ann_items = outcome.items;
            g.ann_fetched_at = now;
            g.ann_state.last_check = now;
            g.ann_state.last_error.clear();
            let ids: Vec<String> = g.ann_items.iter().map(|it| it.id.clone()).collect();
            dx_update::announce::prune_seen(&mut g.ann_state, &ids, &today);
            g.ann_state.clone()
        };
        dx_update::announce::save_cache(&ctx.data_dir, &source, &payload, now);
        dx_update::announce::save_state(&ctx.data_dir, &state);
        if manual {
            ctx.log(
                "ok",
                &format!(
                    "{}：{count}",
                    pick(lang, "公告已更新", "Announcements updated")
                ),
            );
        }
    } else {
        let one_line = outcome.error.replace('\n', " ");
        let state = {
            let mut g = lock_inner(&shared);
            g.ann_busy = false;
            g.ann_state.last_check = now;
            g.ann_state.last_error = one_line.clone();
            g.ann_state.clone()
        };
        dx_update::announce::save_state(&ctx.data_dir, &state);
        ctx.log("err", &format!("检查公告失败：{one_line}"));
    }
}

/// Downloads the verified installer and hands it off to the hidden apply
/// script; on success asks the shell to quit (skipping the VDD node disable).
#[allow(clippy::too_many_arguments)]
fn task_install_update(
    ctx: Ctx,
    shared: Arc<Shared>,
    name: String,
    url: String,
    size: u64,
    sha256: String,
    work_dir: PathBuf,
    install_dir: PathBuf,
    exe: PathBuf,
) {
    if let Err(err) = fs::create_dir_all(&work_dir) {
        report_update_failure(&ctx, &shared, &format!("无法创建更新目录：{err}"));
        return;
    }
    let dest = work_dir.join(&name);
    ctx.log(
        "info",
        &format!("开始下载 {name}（{size} 字节）到 {}…", work_dir.display()),
    );
    let shared_prog = Arc::clone(&shared);
    let mut on_progress = |done: u64, total: u64| {
        let total = if total > 0 { total } else { size };
        let mut g = lock_inner(&shared_prog);
        g.upd = json!({"state": "downloading", "done": done, "total": total, "error": ""});
    };
    let shared_cancel = Arc::clone(&shared);
    let cancel = move || {
        let g = lock_inner(&shared_cancel);
        g.closing
    };
    let res = dx_update::download(&url, &dest, &sha256, size, &mut on_progress, &cancel);
    if !res.ok {
        let msg = res.error.replace('\n', " ");
        report_update_failure(&ctx, &shared, &msg);
        return;
    }
    let path = res.path;
    ctx.log(
        "ok",
        &format!(
            "下载完成并通过校验：{}（sha256 {}）",
            path.display(),
            res.sha256
        ),
    );
    {
        let mut g = lock_inner(&shared);
        g.upd = json!({"state": "installing", "done": size, "total": size, "error": ""});
    }
    let pid = std::process::id();
    match dx_update::run_installer(&path, &exe, pid, &install_dir, &work_dir) {
        Ok(script) => {
            ctx.log(
                "ok",
                &format!("即将退出，由 {} 安装新版本并重新启动。", script.display()),
            );
            let mut g = lock_inner(&shared);
            g.upd_dl_busy = false;
            g.quit_for_update = true;
            g.upd = json!({"state": "quitting", "done": size, "total": size, "error": ""});
        }
        Err(err) => {
            let msg = err.replace('\n', " ");
            let msg = if msg.is_empty() {
                "安装程序没能启动".to_string()
            } else {
                msg
            };
            report_update_failure(&ctx, &shared, &msg);
        }
    }
}

fn report_update_failure(ctx: &Ctx, shared: &Arc<Shared>, msg: &str) {
    let msg = msg.replace('\n', " ");
    {
        let mut g = lock_inner(shared);
        g.upd_dl_busy = false;
        g.upd = json!({"state": "error", "done": 0, "total": 0, "error": msg});
    }
    ctx.log("err", &format!("更新没有继续下去：{msg}"));
}

fn task_install_driver(ctx: Ctx) {
    let display = ctx.display();
    let status = display.status();
    let state = status.state.as_str().to_string();
    let op = if state == "node" && status.enabled == Some(false) {
        ctx.log("info", "驱动已经装好，只是处于关闭状态，现在打开它…");
        display.set_enabled(true, &mut |line| ctx.log("info", line))
    } else {
        ctx.log("info", "正在安装 / 修复虚拟显示器驱动…");
        display.install(&mut |line| ctx.log("info", line))
    };
    if op.ok {
        ctx.log("ok", "虚拟显示器驱动已就绪。");
        let _ = notify(
            &ctx,
            NotifyKind::Driver,
            pick(
                ctx.lang,
                "虚拟显示器驱动已就绪",
                "Virtual display driver is ready",
            ),
            pick(
                ctx.lang,
                "虚拟显示器已装好并打开。",
                "The virtual display is installed and enabled.",
            ),
        );
    } else {
        let msg = if op.message.trim().is_empty() {
            op.log.clone()
        } else {
            op.message.clone()
        };
        ctx.log(
            "err",
            &format!("驱动操作没有成功：{}", message_summary(&msg)),
        );
        let _ = notify(
            &ctx,
            NotifyKind::Fail,
            pick(
                ctx.lang,
                "虚拟显示器驱动操作没有成功",
                "Virtual display driver operation failed",
            ),
            &message_summary(&msg),
        );
    }
    let latest = op.status.unwrap_or_else(|| display.status());
    let mut g = lock_inner(&ctx.shared);
    refresh_driver_locked(&mut g, &latest);
}

fn task_uninstall_driver(ctx: Ctx) {
    let display = ctx.display();
    ctx.log("info", "正在卸载虚拟显示器驱动…");
    let op = display.uninstall(&mut |line| ctx.log("info", line));
    if op.ok {
        ctx.log("ok", "虚拟显示器驱动已卸载。");
        let _ = notify(
            &ctx,
            NotifyKind::Driver,
            pick(
                ctx.lang,
                "虚拟显示器驱动已卸载",
                "Virtual display driver removed",
            ),
            pick(
                ctx.lang,
                "投屏用的虚拟显示器已从系统移除。",
                "The virtual display used for casting was removed.",
            ),
        );
    } else {
        let msg = if op.message.trim().is_empty() {
            op.log.clone()
        } else {
            op.message.clone()
        };
        ctx.log("err", &format!("卸载没有成功：{}", message_summary(&msg)));
        let _ = notify(
            &ctx,
            NotifyKind::Fail,
            pick(
                ctx.lang,
                "卸载虚拟显示器驱动没有成功",
                "Removing the virtual display driver failed",
            ),
            &message_summary(&msg),
        );
    }
    let latest = op.status.unwrap_or_else(|| display.status());
    let mut g = lock_inner(&ctx.shared);
    refresh_driver_locked(&mut g, &latest);
}

fn task_diagnose(ctx: Ctx) {
    ctx.log("info", "—— 连接诊断 ——");
    let config = AdbConfig::from_root(&ctx.root);
    let cancel = CancelToken::new();
    // Check the host/touch TCP ports and the LAN discovery UDP port the user
    // actually configured. The worker context carries only paths, so read the
    // persisted settings (the GUI saves them on every change); fall back to the
    // defaults if the file cannot be read.
    let settings = match load_settings(ctx.resolver.settings_path()) {
        Ok(outcome) => outcome.settings,
        Err(err) => {
            ctx.log("warn", &format!("读取设置失败，端口检查改用默认值：{err}"));
            Settings::defaults()
        }
    };
    let report = diagnose_ports_with(
        &config,
        &PowerShellRunner::from_env(),
        &[settings.host_port, settings.touch_port],
        &[settings.lan_port],
        &cancel,
    );
    let text = report.render();
    for line in text.lines() {
        ctx.log("info", line);
    }
    ctx.log("info", "—— 诊断结束 ——");
}

fn task_cleanup_orphans(ctx: Ctx) {
    let running = {
        let g = lock_inner(&ctx.shared);
        g.streaming || g.session.is_some()
    };
    if running {
        ctx.log("info", "正在投屏，先停止再清理");
        stop_blocking(&ctx);
        let mut g = lock_inner(&ctx.shared);
        g.streaming = false;
        g.stat = "stopped";
    }
    cleanup_orphans_inner(&ctx);
    let status = ctx.display().status();
    let mut g = lock_inner(&ctx.shared);
    refresh_driver_locked(&mut g, &status);
}

fn cleanup_orphans_inner(ctx: &Ctx) {
    let display = ctx.display();
    let adapters: Vec<_> = display.scan().into_iter().map(|row| row.adapter).collect();
    let monitors = display.monitors();
    let targets = orphan_detach_targets(&adapters, &monitors);
    if targets.is_empty() {
        ctx.log("info", "没有需要清理的虚拟屏");
        return;
    }
    let mut gone: Vec<String> = Vec::new();
    for monitor in &targets {
        match display.detach(&monitor.name) {
            Ok(_) => gone.push(monitor.name.clone()),
            Err(err) => ctx.log(
                "err",
                &format!("关闭残留虚拟屏 {} 失败: {err}", monitor.name),
            ),
        }
    }
    if gone.is_empty() {
        ctx.log("info", "没有需要清理的虚拟屏");
    } else {
        ctx.log(
            "ok",
            &format!("已关闭 {} 块残留的虚拟屏：{}", gone.len(), gone.join(", ")),
        );
    }
}

fn task_vdd_off(ctx: Ctx) {
    let running = {
        let g = lock_inner(&ctx.shared);
        g.streaming || g.session.is_some()
    };
    if running {
        ctx.log("info", "正在投屏，先停止再关闭");
        stop_blocking(&ctx);
        let mut g = lock_inner(&ctx.shared);
        g.streaming = false;
        g.stat = "stopped";
    }
    let display = ctx.display();
    let status = display.status();
    let state = status.state.as_str().to_string();
    if state != "ready" && state != "node" {
        ctx.log("info", "虚拟屏还没装好，没有可关闭的东西");
    } else {
        let op = display.set_enabled(false, &mut |line| ctx.log("info", line));
        if op.ok {
            ctx.log(
                "ok",
                "虚拟屏已彻底关闭：开机不会有这块屏，远程软件也看不到它",
            );
            let _ = notify(
                &ctx,
                NotifyKind::Driver,
                pick(ctx.lang, "虚拟显示器已关闭", "Virtual display turned off"),
                pick(
                    ctx.lang,
                    "开机不会再有这块虚拟屏。",
                    "The virtual display will not come back at boot.",
                ),
            );
        } else {
            let msg = if op.message.trim().is_empty() {
                op.log.clone()
            } else {
                op.message.clone()
            };
            ctx.log(
                "err",
                &format!(
                    "彻底关闭没成功（{}），至少先把它移出桌面",
                    message_summary(&msg)
                ),
            );
            let _ = notify(
                &ctx,
                NotifyKind::Fail,
                pick(
                    ctx.lang,
                    "彻底关闭虚拟显示器没有成功",
                    "Turning the virtual display off failed",
                ),
                &message_summary(&msg),
            );
            cleanup_orphans_inner(&ctx);
        }
    }
    let latest = display.status();
    let mut g = lock_inner(&ctx.shared);
    refresh_driver_locked(&mut g, &latest);
}

fn task_install_apk(ctx: Ctx) {
    ctx.log("info", "正在把手机端 App 装到手机上（会先卸载旧版本）…");
    let result = (|| -> Result<(), String> {
        let adb = ctx.adb()?;
        let cancel = CancelToken::new();
        let device = find_device(&adb, &cancel).map_err(|f| failure_text(&f, ctx.lang))?;
        let mut prompt = GuiPrompt { ctx: ctx.clone() };
        let sink = GuiSink { ctx: ctx.clone() };
        let options = PrepareOptions {
            reinstall: true,
            auto_launch: true,
            approve_on_timeout: true,
            touch_enabled: ctx.shared.touch_flag.load(Ordering::Relaxed),
            ..PrepareOptions::default()
        };
        prepare_device(&adb, &device.serial, &options, &mut prompt, &sink, &cancel)
            .map_err(|f| failure_text(&f, ctx.lang))?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            ctx.log("ok", "手机端 App 已就绪");
            let _ = notify(
                &ctx,
                NotifyKind::Misc,
                pick(ctx.lang, "手机端 App 已就绪", "Phone app is ready"),
                pick(
                    ctx.lang,
                    "已把配套 App 装到手机上。",
                    "The companion app is installed on the phone.",
                ),
            );
        }
        Err(msg) => {
            ctx.log("err", &format!("安装手机端 App 失败: {msg}"));
            let _ = notify(
                &ctx,
                NotifyKind::Fail,
                pick(
                    ctx.lang,
                    "安装手机端 App 失败",
                    "Installing the phone app failed",
                ),
                &msg,
            );
        }
    }
}

// ----------------------------------------------------------------------------
// documentation assets
// ----------------------------------------------------------------------------

const MANUAL_ZH: &str = include_str!("../assets/manual_zh.txt");
const MANUAL_EN: &str = include_str!("../assets/manual_en.txt");
const CHANGELOG_ZH: &str = include_str!("../assets/changelog_zh.txt");
const CHANGELOG_EN: &str = include_str!("../assets/changelog_en.txt");
const PRIVACY_ZH: &str = include_str!("../assets/privacy_zh.txt");
const PRIVACY_EN: &str = include_str!("../assets/privacy_en.txt");
const ABOUT_ZH: &str = include_str!("../assets/about_zh.txt");
const ABOUT_EN: &str = include_str!("../assets/about_en.txt");
const LICENSE_TEXT: &str = include_str!("../../../第三方组件许可.txt");

/// Replaces the first line matching matcher while keeping its line ending.
///
/// If no line matches (unexpected asset shape), the replacement is prepended
/// so the dialog still shows the current version and date.
fn replace_first_line(raw: &str, matcher: impl Fn(&str) -> bool, replacement: &str) -> String {
    let mut out = String::with_capacity(raw.len() + replacement.len() + 8);
    let mut done = false;
    for line in raw.split_inclusive('\n') {
        let (content, ending) = if let Some(content) = line.strip_suffix("\r\n") {
            (content, "\r\n")
        } else if let Some(content) = line.strip_suffix('\n') {
            (content, "\n")
        } else {
            (line, "")
        };
        if !done && matcher(content) {
            out.push_str(replacement);
            out.push_str(ending);
            done = true;
        } else {
            out.push_str(line);
        }
    }
    if !done {
        return format!("{replacement}\r\n{raw}");
    }
    out
}

/// Manual body with the first title line patched to the current version.
fn manual_body(en: bool) -> String {
    if en {
        replace_first_line(
            MANUAL_EN,
            |line| line.starts_with("DroidExtend manual"),
            &format!("DroidExtend manual   v{VERSION}"),
        )
    } else {
        replace_first_line(
            MANUAL_ZH,
            |line| line.starts_with("DroidExtend 使用说明"),
            &format!("DroidExtend 使用说明   v{VERSION}"),
        )
    }
}

/// About body with the version/date line patched to the running version.
fn about_body(en: bool) -> String {
    if en {
        replace_first_line(
            ABOUT_EN,
            |line| line.starts_with("Version v"),
            &format!("Version v{VERSION}  ({APP_DATE})"),
        )
    } else {
        replace_first_line(
            ABOUT_ZH,
            |line| line.starts_with("版本 v"),
            &format!("版本 v{VERSION}  ({APP_DATE})"),
        )
    }
}

fn doc_links() -> Value {
    json!([["项目主页", REPO_URL], ["反馈问题", ISSUES_URL]])
}

fn doc_value(lang: &str, which: &str) -> Value {
    let en = lang == "en";
    match which {
        "manual" => json!({
            "title": pick(lang, "使用说明", "Manual"),
            "body": manual_body(en),
            "links": doc_links(),
        }),
        "changelog" => json!({
            "title": pick(lang, "更新日志", "Changelog"),
            "body": if en { CHANGELOG_EN } else { CHANGELOG_ZH },
            "links": [],
        }),
        "about" => json!({
            "title": pick(lang, "关于 DroidExtend", "About DroidExtend"),
            "body": about_body(en),
            "links": [],
        }),
        "license" => json!({
            "title": pick(lang, "第三方组件许可", "Third-party licenses"),
            "body": LICENSE_TEXT,
            "links": [],
        }),
        _ => json!({"title": "", "body": "", "links": []}),
    }
}

fn privacy_value(lang: &str) -> Value {
    let en = lang == "en";
    json!({
        "title": pick(lang, "隐私政策与使用条款", "Privacy Policy and Terms of Use"),
        "body": if en { PRIVACY_EN } else { PRIVACY_ZH },
        "links": doc_links(),
    })
}

// ----------------------------------------------------------------------------
// geometry helpers
// ----------------------------------------------------------------------------

/// Parses the persisted window spec, accepting an optional max: prefix.
pub fn parse_geometry(spec: &str) -> Option<WindowGeometry> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (maximized, rest) = match trimmed.strip_prefix("max:") {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    let (size, pos) = rest.split_once('+')?;
    let (w, h) = size.split_once('x')?;
    let (x, y) = pos.split_once('+')?;
    let width: u32 = w.trim().parse().ok()?;
    let height: u32 = h.trim().parse().ok()?;
    let x: i32 = x.trim().parse().ok()?;
    let y: i32 = y.trim().parse().ok()?;
    if !(400..=8000).contains(&width) || !(300..=6000).contains(&height) {
        return None;
    }
    Some(WindowGeometry {
        x,
        y,
        width,
        height,
        maximized,
    })
}

/// Formats a geometry in the legacy WxH+X+Y form.
pub fn format_geometry(geometry: WindowGeometry) -> String {
    let base = format!(
        "{}x{}+{}+{}",
        geometry.width, geometry.height, geometry.x, geometry.y
    );
    if geometry.maximized {
        format!("max:{base}")
    } else {
        base
    }
}

// ----------------------------------------------------------------------------
// HostBackend implementation
// ----------------------------------------------------------------------------

impl GuiBackend {
    /// Resolved language code (`zh` / `en`) used by the page.
    #[must_use]
    pub fn lang_code(&self) -> &'static str {
        self.lang
    }

    /// True while a projection session, stream or other backend work is active.
    #[must_use]
    pub fn has_active_session(&self) -> bool {
        let inner = lock_inner(&self.shared);
        inner.streaming || inner.busy || inner.session.is_some()
    }
}

impl GuiBackend {
    fn wifi_fail(&self, zh: &'static str, en: &'static str, detail: Option<&str>) -> ActReply {
        let base = pick(self.lang, zh, en);
        let message = match detail {
            Some(detail) if !detail.is_empty() => format!("{base}（{detail}）"),
            _ => base.to_string(),
        };
        ActReply::Value(json!({ "ok": false, "message": message }))
    }

    /// Bare phone id from a wireless act payload (`device_id` or `id`; a
    /// leading `wifi:` is accepted and stripped).
    fn wifi_payload_id(payload: &Value) -> Option<&str> {
        payload
            .get("device_id")
            .or_else(|| payload.get("id"))
            .and_then(Value::as_str)
            .map(|id| id.strip_prefix("wifi:").unwrap_or(id))
    }

    fn act_select_link(&mut self, payload: &Value) -> bool {
        let link = payload
            .get("value")
            .or_else(|| payload.get("link"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if link != "usb" && link != "wifi" {
            return false;
        }
        if self.settings.link == link {
            return true;
        }
        let busy = {
            let g = lock_inner(&self.shared);
            g.streaming || g.busy
        };
        if busy {
            self.log(
                "info",
                pick(
                    self.lang,
                    "正在投屏或连接中，请先停止后再切换有线 / 无线。",
                    "Stop the current session before switching between USB and Wi-Fi.",
                ),
            );
            return false;
        }
        self.settings.link = link.to_string();
        self.save_now()
    }

    fn act_select_device(&mut self, payload: &Value) -> bool {
        let Some(id) = payload.get("id").and_then(Value::as_str) else {
            return false;
        };
        if let Some(wifi_id) = id.strip_prefix("wifi:") {
            let Ok(Some(service)) =
                self.wireless
                    .ensure(&self.settings, &self.data_dir, self.headless)
            else {
                return false;
            };
            if !service.devices().iter().any(|d| d.id == wifi_id) {
                return false;
            }
            self.wireless.selected_wifi = Some(wifi_id.to_string());
            return true;
        }
        if id.starts_with("usb:") {
            self.wireless.selected_usb = Some(id.to_string());
            return true;
        }
        false
    }

    fn act_wireless_pair(&mut self, payload: &Value) -> ActReply {
        let Some(device_id) = payload
            .get("device_id")
            .or_else(|| payload.get("id"))
            .and_then(Value::as_str)
        else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        let device_id = device_id.strip_prefix("wifi:").unwrap_or(device_id);
        let code = payload
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return self.wifi_fail(
                "配对码应为 6 位数字。",
                "The pairing code must be 6 digits.",
                None,
            );
        }
        let service = match self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
        {
            Ok(Some(service)) => service,
            Ok(None) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    None,
                )
            }
            Err(err) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    Some(&err),
                )
            }
        };
        match service.pair(device_id, code) {
            Ok(()) => {
                self.wireless.selected_wifi = Some(device_id.to_string());
                self.log(
                    "info",
                    pick(
                        self.lang,
                        "无线配对成功，已保存这台手机的访问令牌。",
                        "Wireless pairing succeeded; the phone's access token was saved.",
                    ),
                );
                ActReply::Value(json!({ "ok": true }))
            }
            Err(err) => {
                let (code, message) = pair_error_text(&err, self.lang);
                ActReply::Value(json!({ "ok": false, "error": code, "message": message }))
            }
        }
    }

    /// Starts a computer-initiated pairing: asks the phone to show a fresh
    /// six-digit code in a popup and remembers the pairing session.
    fn act_wireless_pair_begin(&mut self, payload: &Value) -> ActReply {
        let Some(device_id) = Self::wifi_payload_id(payload) else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        let service = match self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
        {
            Ok(Some(service)) => service,
            Ok(None) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    None,
                )
            }
            Err(err) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    Some(&err),
                )
            }
        };
        match service.begin_pairing(device_id) {
            Ok(()) => ActReply::Value(json!({ "ok": true })),
            Err(err) => {
                let (code, message) = pair_error_text(&err, self.lang);
                ActReply::Value(json!({ "ok": false, "error": code, "message": message }))
            }
        }
    }

    /// Cancels a pending computer-initiated pairing (best effort: succeeds
    /// even when the service is not running or nothing is pending).
    fn act_wireless_pair_cancel(&mut self, payload: &Value) -> ActReply {
        let Some(device_id) = Self::wifi_payload_id(payload) else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        if let Ok(Some(service)) =
            self.wireless
                .ensure(&self.settings, &self.data_dir, self.headless)
        {
            service.cancel_pairing(device_id);
        }
        ActReply::Value(json!({ "ok": true }))
    }

    /// Marks a paired phone as trusted (`trusted` defaults to `true`) or
    /// removes that trust again.
    fn act_wireless_trust(&mut self, payload: &Value) -> ActReply {
        let Some(device_id) = Self::wifi_payload_id(payload) else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        let trusted = payload
            .get("trusted")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let service = match self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
        {
            Ok(Some(service)) => service,
            Ok(None) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    None,
                )
            }
            Err(err) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    Some(&err),
                )
            }
        };
        if !service.set_trusted(device_id, trusted) {
            return self.wifi_fail(
                "无法更新这台手机的信任状态，请刷新列表后重试。",
                "The trust setting could not be updated. Refresh the list and try again.",
                None,
            );
        }
        self.log(
            "info",
            pick(
                self.lang,
                if trusted {
                    "已信任这台无线设备，以后可以直接连接。"
                } else {
                    "已取消对这台无线设备的信任。"
                },
                if trusted {
                    "Trusted this wireless device; it can be connected directly from now on."
                } else {
                    "Removed trust from this wireless device."
                },
            ),
        );
        ActReply::Value(json!({ "ok": true }))
    }

    fn act_wireless_connect(&mut self, payload: &Value) -> ActReply {
        let Some(id) = payload
            .get("device_id")
            .or_else(|| payload.get("id"))
            .and_then(Value::as_str)
        else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        let id = id.strip_prefix("wifi:").unwrap_or(id).to_string();
        let serial = format!("wifi:{id}");
        let (busy, streaming, active_serial) = {
            let g = lock_inner(&self.shared);
            (g.busy, g.streaming, g.serial.clone())
        };
        if busy || streaming {
            if streaming && active_serial.as_deref() == Some(serial.as_str()) {
                return ActReply::Value(json!({ "ok": true }));
            }
            return self.wifi_fail(
                "正在投屏或连接中，请先断开当前会话。",
                "A session is already running. Disconnect it first.",
                None,
            );
        }
        let service = match self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
        {
            Ok(Some(service)) => service,
            Ok(None) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    None,
                )
            }
            Err(err) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    Some(&err),
                )
            }
        };
        if service.token_for(&id).is_none() {
            return self.wifi_fail(
                "这台手机还没有配对，请先点「配对」向手机发送请求。",
                "This phone is not paired yet. Click \"Pair\" to send a pairing request to the phone first.",
                None,
            );
        }
        if !is_device_trusted(&service.devices(), &id) {
            return self.wifi_fail(
                "这台手机还没有被信任。请先在设备列表里选择「信任并记住」，再连接。",
                "This phone is not trusted yet. Choose \"Trust and remember\" in the device list first.",
                None,
            );
        }
        let previous_link = self.settings.link.clone();
        self.settings.link = "wifi".to_string();
        self.wireless.selected_wifi = Some(id.clone());
        if !self.save_now() {
            self.settings.link = previous_link;
            return self.wifi_fail("保存设置失败。", "Saving the settings failed.", None);
        }
        let target = match self
            .wireless
            .target(&self.settings, &self.data_dir, self.headless)
        {
            Ok(target) => target,
            Err(err) => {
                return self.wifi_fail(
                    "无法准备无线投屏。",
                    "The wireless session could not be prepared.",
                    Some(&err),
                )
            }
        };
        let started = begin_start(
            &self.shared,
            self.ctx(),
            self.settings.clone(),
            false,
            Some(target),
            Some(service),
        );
        if started {
            ActReply::Value(json!({ "ok": true }))
        } else {
            self.wifi_fail(
                "已经在投屏或正在连接中。",
                "Already streaming or connecting.",
                None,
            )
        }
    }

    fn act_wireless_disconnect(&mut self, payload: &Value) -> ActReply {
        let target = payload
            .get("device_id")
            .or_else(|| payload.get("id"))
            .and_then(Value::as_str)
            .map(|id| format!("wifi:{}", id.strip_prefix("wifi:").unwrap_or(id)));
        let (streaming, serial) = {
            let g = lock_inner(&self.shared);
            (g.streaming || g.busy, g.serial.clone())
        };
        if !streaming {
            return ActReply::Value(json!({ "ok": true }));
        }
        if let (Some(target), Some(serial)) = (target, serial) {
            if serial != target {
                return self.wifi_fail(
                    "当前正在投屏的不是这台设备。",
                    "A different device is currently streaming.",
                    None,
                );
            }
        }
        match self.act_stop() {
            ActReply::Bool(true) => ActReply::Value(json!({ "ok": true })),
            _ => self.wifi_fail(
                "无法断开当前投屏。",
                "The session could not be stopped.",
                None,
            ),
        }
    }

    fn act_wireless_forget(&mut self, payload: &Value) -> ActReply {
        let Some(id) = payload
            .get("device_id")
            .or_else(|| payload.get("id"))
            .and_then(Value::as_str)
        else {
            return self.wifi_fail("缺少设备信息。", "The device id is missing.", None);
        };
        let id = id.strip_prefix("wifi:").unwrap_or(id).to_string();
        let serial = format!("wifi:{id}");
        let (streaming, active_serial) = {
            let g = lock_inner(&self.shared);
            (g.streaming || g.busy, g.serial.clone())
        };
        if streaming && active_serial.as_deref() == Some(serial.as_str()) {
            let _ = self.act_stop();
        }
        let service = match self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
        {
            Ok(Some(service)) => service,
            Ok(None) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    None,
                )
            }
            Err(err) => {
                return self.wifi_fail(
                    "无线服务未运行。",
                    "The wireless service is not running.",
                    Some(&err),
                )
            }
        };
        service.forget(&id);
        if self.wireless.selected_wifi.as_deref() == Some(id.as_str()) {
            self.wireless.selected_wifi = None;
        }
        self.log(
            "info",
            pick(
                self.lang,
                "已忘记这台无线设备，并删除了本机保存的访问令牌。",
                "Forgot the wireless device and removed its saved access token.",
            ),
        );
        ActReply::Value(json!({ "ok": true }))
    }
}

impl HostBackend for GuiBackend {
    fn snapshot(&mut self) -> Value {
        self.maybe_auto_check_update();
        self.maybe_auto_check_announcements();
        self.maybe_periodic_check_announcements();
        self.pump_auto_announce();
        self.pump_auto_update();
        {
            let mut g = lock_inner(&self.shared);
            g.bitrate_mbps = self.settings.bitrate_mbps;
        }
        self.pump_bitrate_cap();
        // Live session metrics for the main-page cards (2.x wording: capture
        // fps, send Mbps, phone shown fps and on-screen latency; "-" when no
        // session is running or the phone stats are stale).
        let lang = self.lang;
        let live_session = { lock_inner(&self.shared).session.clone() };
        let (live_metrics, live_label) = match live_session {
            Some(handle) => match handle.snapshot() {
                Ok(snap) => {
                    let fresh_stats = snap
                        .client
                        .stats
                        .as_ref()
                        .filter(|_| snap.client.stats_age_ms.is_some_and(|age| age < 6000));
                    (
                        Metrics {
                            cap: format!("{:.0}", snap.capture_fps),
                            send: format!("{:.1}", snap.capture_mbps),
                            phone: fresh_stats
                                .map_or_else(|| "-".to_string(), |s| format!("{:.0}", s.shown_fps)),
                            lat: fresh_stats.map_or_else(
                                || "-".to_string(),
                                |s| format!("{:.0}", s.latency_ms),
                            ),
                        },
                        capture_label_from_live(
                            lang,
                            snap.capture.gpu.as_deref(),
                            snap.capture.backend.as_deref(),
                        ),
                    )
                }
                Err(_) => (Metrics::default(), None),
            },
            None => (Metrics::default(), None),
        };
        let log_gpu = live_label
            .as_deref()
            .filter(|_| !lock_inner(&self.shared).gpu_logged)
            .map(str::to_string);
        let (stat, reconnect_remaining) = {
            let g = lock_inner(&self.shared);
            // Whole seconds left in the reconnect grace, rounded up so the
            // first tick reads 30 and the last second reads 1. `None` outside
            // the grace period.
            let remaining = g.reconnect_deadline.map(|deadline| {
                let left = deadline.saturating_duration_since(Instant::now());
                let secs = u64::try_from(left.as_millis().div_ceil(1000)).unwrap_or(u64::MAX);
                let secs = secs.clamp(1, WIRELESS_RECONNECT_GRACE.as_secs());
                u32::try_from(secs).unwrap_or(u32::MAX)
            });
            (g.stat, remaining)
        };
        let reconnecting = reconnect_remaining.is_some();
        let stat_text: String = match stat {
            "ready" => pick(lang, "就绪", "Ready").to_string(),
            "connecting" => pick(lang, "连接手机…", "Connecting...").to_string(),
            "waiting" => pick(lang, "等待手机连接…", "Waiting for the phone...").to_string(),
            "streaming" => pick(lang, "投屏中", "Streaming").to_string(),
            "reconnecting" => match (reconnect_remaining, lang == "en") {
                (Some(secs), true) => {
                    format!("Phone disconnected, waiting to reconnect... ({secs} s left)")
                }
                (Some(secs), false) => format!("手机连接断开，等待重新连接…（剩余 {secs} 秒）"),
                (None, true) => "Phone disconnected, waiting to reconnect...".to_string(),
                (None, false) => "手机连接断开，等待重新连接…".to_string(),
            },
            "stopping" => pick(lang, "正在停止…", "Stopping...").to_string(),
            "stopped" => pick(lang, "已停止", "Stopped").to_string(),
            _ => String::new(),
        };
        let summary = self.summary();
        let form = self.form_value();
        let terms = self.terms_pending();
        // Wireless LAN state (stage 2): service, nearby/paired phones, ports.
        let wifi_service = self
            .wireless
            .ensure(&self.settings, &self.data_dir, self.headless)
            .ok()
            .flatten();
        let wireless_info = info_json(
            wifi_service.as_deref(),
            &self.settings,
            self.wireless.last_error(),
        );
        let link = self.settings.link.clone();
        let selected_wifi = self.wireless.selected_wifi.clone();
        let selected_usb = self.wireless.selected_usb.clone();
        let mut g = lock_inner(&self.shared);
        let announcements = self.announcements_value(&g);
        let mut devices: Vec<Value> = g.usb_devices.clone();
        if let Some(service) = &wifi_service {
            let active_serial = g.serial.clone();
            let streaming_now = g.streaming;
            for device in service.devices() {
                let id = format!("wifi:{}", device.id);
                let connected = streaming_now && active_serial.as_deref() == Some(id.as_str());
                devices.push(wifi_device_json(&device, connected));
            }
        }
        let selected = if link == "wifi" {
            selected_wifi
                .as_ref()
                .map(|id| format!("wifi:{id}"))
                .unwrap_or_default()
        } else {
            selected_usb.clone().unwrap_or_default()
        };
        g.metrics = live_metrics;
        if let Some(label) = live_label {
            g.gpu = label;
        } else {
            // Idle: mirror the saved capture GPU / software fallback so the
            // main page follows a settings change right away (empty while an
            // Auto hardware choice has no probed GPU name yet).
            g.gpu = capture_label_from_settings(lang, &self.settings, &g.gpu_choices);
        }
        if log_gpu.is_some() {
            g.gpu_logged = true;
        }
        let snap_json = json!({
            "stat": stat,
            "statText": stat_text,
            "dot": g.dot,
            "note": g.note,
            "device": g.device,
            "metrics": {
                "cap": g.metrics.cap,
                "send": g.metrics.send,
                "phone": g.metrics.phone,
                "lat": g.metrics.lat,
            },
            "gpu": g.gpu,
            "display": g.display,
            "driver": g.driver,
            "streaming": g.streaming,
            "busy": g.busy,
            "reconnecting": reconnecting,
            "reconnectRemaining": reconnect_remaining.unwrap_or(0),
            "summary": summary,
            "form": form,
            "lang": lang,
            "version": VERSION,
            "date": APP_DATE,
            "seq": g.seq,
            "update": g.update,
            "upd": g.upd,
            "updMsg": g.upd_msg,
            "announcements": announcements,
            "terms": terms,
            "link": link,
            "selected": selected,
            "devices": devices,
            "wireless": wireless_info,
            "error": Value::Null,
            "ask": g.ask.as_ref().map(|a| json!({
                "id": a.id,
                "kind": a.kind,
                "payload": a.payload,
                "answer": a.answer,
            })),
        });
        drop(g);
        if let Some(gpu) = log_gpu {
            self.log("info", &format!("采集显卡: {gpu}"));
        }
        snap_json
    }

    fn logs(&mut self, since: u64) -> Value {
        let g = lock_inner(&self.shared);
        let mut lines: Vec<&LogLine> = g.logs.iter().filter(|l| l.n > since).collect();
        if lines.len() > LOG_PAGE_MAX {
            let skip = lines.len() - LOG_PAGE_MAX;
            lines.drain(..skip);
        }
        Value::Array(
            lines
                .iter()
                .map(|l| json!({"n": l.n, "t": l.t, "m": l.m, "tag": l.tag}))
                .collect(),
        )
    }

    fn act(&mut self, name: ActName, payload: &Value) -> ActReply {
        match name {
            ActName::Set => ActReply::Bool(self.apply_set(payload)),
            ActName::Start => self.act_start(),
            ActName::Stop => self.act_stop(),
            ActName::SaveSettings => ActReply::Bool(self.save_now()),
            ActName::Log => self.act_log(payload),
            ActName::TestNotify => self.test_notify(),
            ActName::SaveLog => self.save_log(),
            ActName::Doc => {
                let which = payload
                    .as_object()
                    .and_then(|o| o.get("which"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                ActReply::Value(doc_value(self.lang, which))
            }
            ActName::Privacy => ActReply::Value(privacy_value(self.lang)),
            ActName::AcceptTerms => ActReply::Bool(self.accept_terms()),
            ActName::Answer => {
                let Some(obj) = payload.as_object() else {
                    return ActReply::Bool(false);
                };
                let Some(id) = obj.get("id").and_then(Value::as_u64) else {
                    return ActReply::Bool(false);
                };
                let Some(ok) = obj.get("ok").and_then(Value::as_bool) else {
                    return ActReply::Bool(false);
                };
                ActReply::Bool(self.shared.answer_ask(id, ok))
            }
            ActName::AutoStream => self.auto_stream(),
            ActName::ResetSettings => ActReply::Bool(self.reset_settings()),
            ActName::CheckAnnouncements => ActReply::Bool(self.start_check_announcements(true)),
            ActName::ReadAnnouncement => ActReply::Bool(self.mark_announcement_read(payload)),
            ActName::InstallDriver => ActReply::Bool(self.spawn_worker(task_install_driver)),
            ActName::UninstallDriver => ActReply::Bool(self.spawn_worker(task_uninstall_driver)),
            ActName::Diagnose => ActReply::Bool(self.spawn_worker(task_diagnose)),
            ActName::CleanupOrphans => ActReply::Bool(self.spawn_worker(task_cleanup_orphans)),
            ActName::VddOff => ActReply::Bool(self.spawn_worker(task_vdd_off)),
            ActName::InstallApk => ActReply::Bool(self.spawn_worker(task_install_apk)),
            ActName::Linkspeed => ActReply::Bool(self.spawn_worker(tools::task_linkspeed)),
            ActName::CursorCheck => ActReply::Bool(self.spawn_worker(tools::task_cursor_check)),
            ActName::InstallUsbDriver => {
                ActReply::Bool(self.spawn_worker(tools::task_install_usb_driver))
            }
            ActName::CheckUpdate => ActReply::Bool(self.start_check_update(true)),
            ActName::InstallUpdate => ActReply::Bool(self.start_install_update()),
            ActName::OpenUrl => {
                let url = payload
                    .as_object()
                    .and_then(|o| o.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                ActReply::Bool(self.open_url(url))
            }
            ActName::OpenDir => {
                let path = payload
                    .as_object()
                    .and_then(|o| o.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                ActReply::Bool(self.open_dir_path(Path::new(path.trim())))
            }
            ActName::OpenDirWhich => {
                let which = payload
                    .as_object()
                    .and_then(|o| o.get("which"))
                    .and_then(Value::as_str)
                    .unwrap_or("config");
                let kind = OpenDirKind::parse(which).unwrap_or(OpenDirKind::Config);
                ActReply::Bool(self.open_dir_kind(kind))
            }
            ActName::SelectLink => ActReply::Bool(self.act_select_link(payload)),
            ActName::SelectDevice => ActReply::Bool(self.act_select_device(payload)),
            ActName::WirelessScan => {
                match self
                    .wireless
                    .ensure(&self.settings, &self.data_dir, self.headless)
                {
                    Ok(_) => ActReply::Bool(true),
                    Err(err) => self.wifi_fail(
                        "无线服务未运行。",
                        "The wireless service is not running.",
                        Some(&err),
                    ),
                }
            }
            ActName::WirelessPair => self.act_wireless_pair(payload),
            ActName::WirelessConnect => self.act_wireless_connect(payload),
            ActName::WirelessDisconnect => self.act_wireless_disconnect(payload),
            ActName::WirelessForget => self.act_wireless_forget(payload),
            ActName::WirelessPairBegin => self.act_wireless_pair_begin(payload),
            ActName::WirelessPairCancel => self.act_wireless_pair_cancel(payload),
            ActName::WirelessTrust => self.act_wireless_trust(payload),
            ActName::Quit => ActReply::Bool(true),
        }
    }

    fn shutdown(&mut self, reason: ShutdownReason) {
        self.stop_probe.store(true, Ordering::Relaxed);
        self.wireless.stop();
        self.auto_started = true;
        let (handle, serial, did_stream, live, quit_for_update, wait) = {
            let mut g = lock_inner(&self.shared);
            if g.shutdown_done {
                return;
            }
            g.shutdown_done = true;
            g.closing = true;
            g.auto_cancel = true;
            let wait = g.wireless_wait.take();
            let handle = g.session.take();
            let live = g.streaming || g.busy || handle.is_some();
            let serial = g.serial.clone();
            let did_stream = g.did_stream;
            let quit_for_update = g.quit_for_update;
            g.streaming = false;
            g.busy = false;
            g.stat = "stopped";
            g.reconnect_deadline = None;
            (handle, serial, did_stream, live, quit_for_update, wait)
        };
        if let Some(cancel) = wait {
            cancel.store(true, Ordering::SeqCst);
        }
        match reason {
            ShutdownReason::PowerOff => {
                self.log("info", "收到系统关机，正在快速收尾…");
                if let Some(handle) = handle {
                    let _ = handle.stop(Duration::from_secs(2));
                    drop(handle);
                }
                if !self.headless {
                    let display = DisplayBackend::from_resolver(&self.resolver);
                    let mut lines: Vec<String> = Vec::new();
                    {
                        let mut push = |line: &str| lines.push(line.to_string());
                        let _ = dx_display::repair::release_display(
                            display.vdd(),
                            false,
                            true,
                            &mut push,
                        );
                        let _ = dx_display::selfheal::prepare_power_off(
                            display.vdd(),
                            &self.data_dir,
                            &mut push,
                        );
                    }
                    for line in lines {
                        self.log("info", &line);
                    }
                }
                let _ = dx_display::selfheal::clear_marker(&self.data_dir);
                self.log("ok", "关机收尾完成。");
                if let Some(logger) = &self.shared.logger {
                    logger.flush();
                }
                return;
            }
            ShutdownReason::Quit => {}
        }
        if let Some(handle) = handle {
            let _ = handle.stop(STOP_TIMEOUT);
            drop(handle);
            if live {
                self.log("info", "已停流，把虚拟屏从桌面摘下来了");
            }
        }
        if !self.headless {
            let display = DisplayBackend::from_resolver(&self.resolver);
            let deep = self.settings.vdd_off_mode != "desk";
            let mut lines: Vec<String> = Vec::new();
            {
                let mut push = |line: &str| lines.push(line.to_string());
                let _ = dx_display::repair::release_display(display.vdd(), false, false, &mut push);
            }
            for line in lines {
                self.log("info", &line);
            }
            if deep && (live || did_stream) && !quit_for_update {
                let status = display.status();
                if status.enabled == Some(true) {
                    self.log("info", "退出前把虚拟显示器设备节点禁用了。");
                    let op = display.set_enabled(false, &mut |line| self.log("info", line));
                    if !op.ok {
                        let msg = if op.message.trim().is_empty() {
                            op.log.clone()
                        } else {
                            op.message.clone()
                        };
                        self.log(
                            "err",
                            &format!("禁用虚拟显示器设备节点失败: {}", message_summary(&msg)),
                        );
                    }
                }
            }
            if let Ok(adb) = Adb::new(AdbConfig::from_root(&self.root)) {
                let cancel = CancelToken::new();
                let mut removed = false;
                if let Some(serial) = serial.as_deref() {
                    for mapping in dx_device::reverse::DEFAULT_REVERSE_MAPPINGS {
                        if adb.reverse_remove(serial, mapping.remote, &cancel).is_ok() {
                            removed = true;
                        }
                    }
                }
                // 没有 USB 会话时也要关掉 adb 服务器：它会在后台存活一小时，占着
                // tools\platform-tools\adb.exe，安装更新时安装器的重启管理器要等
                // 它退出，直到超时（“正在关闭应用程序”卡约 30 秒）。
                let killed = adb.kill_server(&cancel).is_ok();
                if removed || killed {
                    self.log("info", "已撤掉 adb 端口转发并关掉 adb 服务。");
                }
            }
        }
        let _ = dx_display::selfheal::clear_marker(&self.data_dir);
        let _ = self.save_now();
        self.log("ok", "收尾完成，退出。");
        if let Some(logger) = &self.shared.logger {
            logger.flush();
            logger.close();
        }
    }

    fn open_url(&mut self, url: &str) -> bool {
        if self.headless {
            return true;
        }
        let ok = shell_open_external(url);
        if !ok {
            self.log("err", &format!("打不开链接：{url}"));
        }
        ok
    }

    fn wants_quit(&mut self) -> bool {
        if self.test_quit_at.is_some_and(|at| Instant::now() >= at) {
            return true;
        }
        let g = lock_inner(&self.shared);
        g.quit_for_update
    }

    fn open_dir_path(&mut self, path: &Path) -> bool {
        if self.headless {
            return path.is_dir();
        }
        let ok = shell_open_external(&path.to_string_lossy());
        if !ok {
            self.log("err", &format!("打不开目录：{}", path.display()));
        }
        ok
    }

    fn open_dir_kind(&mut self, which: OpenDirKind) -> bool {
        let dir = match which {
            OpenDirKind::Root => self.root.clone(),
            OpenDirKind::Config => self.data_dir.clone(),
        };
        if !self.headless {
            if let Err(err) = fs::create_dir_all(&dir) {
                self.log("err", &format!("打不开 {}：{err}", dir.display()));
                return false;
            }
        }
        self.open_dir_path(&dir)
    }

    fn allowed_dir_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for dir in [&self.root, &self.data_dir] {
            let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
            if !roots.contains(&canonical) {
                roots.push(canonical);
            }
        }
        roots
    }

    fn appearance(&self) -> Appearance {
        let pref = ThemePreference::parse(&self.settings.theme);
        Appearance {
            dark: pref.is_dark(self.system_dark),
        }
    }

    fn close_action(&self) -> CloseAction {
        CloseAction::parse(&self.settings.close_action)
    }

    fn saved_geometry(&self) -> Option<WindowGeometry> {
        parse_geometry(&self.settings.window)
    }

    fn save_geometry(&mut self, geometry: WindowGeometry) {
        if !(400..=8000).contains(&geometry.width) || !(300..=6000).contains(&geometry.height) {
            return;
        }
        let spec = format_geometry(geometry);
        if self.settings.window == spec {
            return;
        }
        self.settings.window = spec;
        let _ = self.save_now();
    }

    fn ui_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::HiddenToTray => {
                let handle = { lock_inner(&self.shared).session.clone() };
                if let Some(handle) = handle {
                    match handle.release_input() {
                        Ok(true) => self.log("info", "窗口已隐藏到托盘，触控输入已释放。"),
                        Ok(false) => {}
                        Err(err) => self.log("err", &format!("释放触控输入失败: {err}")),
                    }
                }
            }
            UiEvent::Shown | UiEvent::ThemeChanged(_) | UiEvent::MaxChanged(_) => {}
        }
    }

    fn shell_log(&mut self, level: &str, message: &str) {
        let mapped = match level {
            "err" | "error" => "err",
            "warn" | "warning" => "warn",
            "debug" => "debug",
            _ => "info",
        };
        self.shared.log(mapped, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_roundtrip_and_maximized_prefix() {
        let geometry = WindowGeometry {
            x: 100,
            y: 50,
            width: 1200,
            height: 800,
            maximized: false,
        };
        let spec = format_geometry(geometry);
        assert_eq!(spec, "1200x800+100+50");
        assert_eq!(parse_geometry(&spec), Some(geometry));
        let maximized = WindowGeometry {
            maximized: true,
            ..geometry
        };
        let spec = format_geometry(maximized);
        assert!(spec.starts_with("max:"));
        assert_eq!(parse_geometry(&spec), Some(maximized));
        assert_eq!(parse_geometry(&spec["max:".len()..]), Some(geometry));
    }

    #[test]
    fn geometry_rejects_tiny_or_malformed() {
        assert!(parse_geometry("").is_none());
        assert!(parse_geometry("390x250+0+0").is_none());
        assert!(parse_geometry("1200x800").is_none());
        assert!(parse_geometry("axb+c+d").is_none());
    }

    #[test]
    fn timestamp_name_has_expected_shape() {
        assert_eq!(timestamp_name(0), "19700101-000000");
        let name = timestamp_name(1_700_000_000_000);
        assert_eq!(name.len(), 15);
        assert_eq!(&name[8..9], "-");
    }

    #[test]
    fn parse_res_accepts_x_separator() {
        assert_eq!(parse_res("1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_res("1600X900"), Some((1600, 900)));
        assert_eq!(parse_res("bogus"), None);
    }

    #[test]
    fn autostart_command_carries_gui_subcommand() {
        assert_eq!(
            autostart_command("C:\\Program Files\\DroidExtend\\DroidExtend.exe", ""),
            "\"C:\\Program Files\\DroidExtend\\DroidExtend.exe\" gui"
        );
        assert_eq!(
            autostart_command("C:\\x\\DroidExtend.exe", "--minimized --stream"),
            "\"C:\\x\\DroidExtend.exe\" gui --minimized --stream"
        );
    }

    #[test]
    fn autostart_output_detects_missing_gui() {
        assert!(!autostart_output_has_gui(
            "Task To Run: \"C:\\x\\DroidExtend.exe\" --minimized --stream"
        ));
        assert!(autostart_output_has_gui(
            "Task To Run: \"C:\\x\\DroidExtend.exe\" gui --minimized --stream"
        ));
        assert!(autostart_output_has_gui(
            "    DroidExtend    REG_SZ    \"C:\\x\\DroidExtend.exe\" GUI"
        ));
    }

    #[test]
    fn autostart_command_ownership_normalizes_paths_and_args() {
        let exe = "C:\\Program Files\\DroidExtend\\DroidExtend.exe";
        assert!(autostart_command_owned(
            "\"C:\\Program Files\\DroidExtend\\DroidExtend.exe\" gui",
            exe
        ));
        assert!(autostart_command_owned(
            "\"c:/program files/droidextend/DROIDEXTEND.EXE\" GUI --minimized --stream",
            exe
        ));
        assert!(autostart_command_owned(
            "\"\\\\?\\C:\\Program Files\\DroidExtend\\DroidExtend.exe\" gui",
            exe
        ));
        assert!(autostart_command_owned(
            "C:\\x\\DroidExtend.exe gui --minimized --stream",
            "C:\\x\\DroidExtend.exe"
        ));
        assert!(!autostart_command_owned(
            "\"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Other\\DroidExtend.exe\" gui",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Program Files\\DroidExtend\\Sub\\DroidExtend.exe\" gui",
            exe
        ));
        assert!(!autostart_command_owned("", exe));
        assert!(!autostart_command_owned("DroidExtend.exe gui", exe));
    }

    #[test]
    fn autostart_legacy_python_command_requires_install_dir() {
        let exe = "D:\\DroidExtend\\DroidExtend.exe";
        assert!(autostart_command_owned(
            "\"C:\\Python314\\pythonw.exe\" \"D:\\DroidExtend\\host\\app.py\" --minimized --stream",
            exe
        ));
        assert!(autostart_command_owned(
            "\"C:/Python314/PYTHONW.EXE\" \"d:/droidextend/Host/app.py\" --minimized",
            exe
        ));
        assert!(autostart_command_owned(
            "C:\\Windows\\System32\\cmd.exe /c \"D:\\DroidExtend\\host\\app.py\" --minimized",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Python314\\pythonw.exe\" \"C:\\Program Files\\DroidExtend\\host\\app.py\" --minimized",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Python314\\pythonw.exe\" \"D:\\DroidExtend-portable\\host\\app.py\" --minimized",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Other\\launcher.exe\" \"D:\\DroidExtend\\host\\app.py\" --minimized",
            exe
        ));
        assert!(!autostart_command_owned(
            "\"C:\\Python314\\pythonw.exe\" \"host\\app.py\" --minimized",
            exe
        ));
    }

    #[test]
    fn autostart_output_state_classifies_task_and_registry_entries() {
        let exe = "C:\\Program Files\\DroidExtend\\DroidExtend.exe";
        assert_eq!(autostart_output_state("", exe), AutostartEntryState::Absent);
        assert_eq!(
            autostart_output_state("   \r\n", exe),
            AutostartEntryState::Absent
        );
        let task_legacy = "HostName: DESKTOP-ABC\nAuthor: DESKTOP\\user\nTask To Run: \"C:\\Program Files\\DroidExtend\\DroidExtend.exe\" --minimized --stream\nStart In: N/A\n";
        assert_eq!(
            autostart_output_state(task_legacy, exe),
            AutostartEntryState::Owned
        );
        assert!(autostart_entry_needs_rewrite(
            Some(task_legacy),
            &autostart_command(exe, "--minimized --stream")
        ));
        let task_current =
            "要运行的任务: \"c:/program files/droidextend/droidextend.exe\" gui --minimized\n";
        assert_eq!(
            autostart_output_state(task_current, exe),
            AutostartEntryState::Owned
        );
        assert!(!autostart_entry_needs_rewrite(
            Some(task_current),
            &autostart_command(exe, "--minimized")
        ));
        let task_foreign = "Task To Run: \"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized\n";
        assert_eq!(
            autostart_output_state(task_foreign, exe),
            AutostartEntryState::Foreign
        );
        let reg_owned = "\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\n    DroidExtend    REG_SZ    \"C:\\Program Files\\DroidExtend\\DroidExtend.exe\" GUI --minimized\n\n";
        assert_eq!(
            autostart_output_state(reg_owned, exe),
            AutostartEntryState::Owned
        );
        assert!(autostart_output_has_gui(reg_owned));
        let reg_foreign = "    DroidExtend    REG_SZ    \"D:\\DroidExtend\\DroidExtend.exe\" gui\n";
        assert_eq!(
            autostart_output_state(reg_foreign, exe),
            AutostartEntryState::Foreign
        );
        assert_eq!(
            autostart_output_state("ERROR: Access is denied.\r\n", exe),
            AutostartEntryState::Foreign
        );
        assert!(autostart_output_owned_by(task_current, exe));
        assert!(!autostart_output_owned_by(task_foreign, exe));
        assert_eq!(
            autostart_foreign_message(Some(task_foreign), Some(reg_owned), exe),
            "检测到其它副本的开机自动启动项（\"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized），已保留未改动。"
        );
    }

    #[test]
    fn autostart_action_protects_foreign_entries_and_honours_explicit_enable() {
        use AutostartAction::{Delete, KeepForeign, Noop, Write};
        use AutostartEntryState::{Absent, Foreign, Owned};
        assert_eq!(
            autostart_action(false, false, false, Foreign, true, Absent, true),
            KeepForeign
        );
        assert_eq!(
            autostart_action(false, false, false, Owned, true, Absent, true),
            Delete {
                task: true,
                run: false,
                foreign_kept: false
            }
        );
        assert_eq!(
            autostart_action(false, false, false, Owned, true, Foreign, true),
            Delete {
                task: true,
                run: false,
                foreign_kept: true
            }
        );
        assert_eq!(
            autostart_action(false, false, false, Owned, true, Owned, true),
            Delete {
                task: true,
                run: true,
                foreign_kept: false
            }
        );
        assert_eq!(
            autostart_action(false, false, false, Absent, false, Absent, false),
            Noop
        );
        assert_eq!(
            autostart_action(true, false, false, Foreign, true, Absent, true),
            KeepForeign
        );
        assert_eq!(
            autostart_action(true, false, false, Absent, true, Foreign, true),
            KeepForeign
        );
        assert_eq!(
            autostart_action(true, true, false, Foreign, true, Absent, true),
            Write { clear_run: false }
        );
        assert_eq!(
            autostart_action(true, true, false, Foreign, true, Foreign, true),
            Write { clear_run: false }
        );
        assert_eq!(
            autostart_action(true, false, true, Absent, true, Owned, false),
            Noop
        );
        assert_eq!(
            autostart_action(true, true, true, Absent, true, Owned, true),
            Write { clear_run: true }
        );
        assert_eq!(
            autostart_action(true, true, true, Owned, false, Absent, true),
            Write { clear_run: false }
        );
        assert_eq!(
            autostart_action(true, false, true, Owned, false, Absent, true),
            Noop
        );
        assert_eq!(
            autostart_action(true, false, false, Owned, false, Absent, true),
            Write { clear_run: false }
        );
        assert_eq!(
            autostart_action(true, false, true, Owned, true, Absent, true),
            Write { clear_run: false }
        );
        assert_eq!(
            autostart_action(true, false, true, Absent, true, Owned, false),
            Noop
        );
        assert_eq!(
            autostart_action(true, false, true, Absent, true, Owned, true),
            Write { clear_run: true }
        );
        assert_eq!(
            autostart_action(true, false, true, Absent, true, Absent, true),
            Write { clear_run: false }
        );
    }

    #[test]
    fn autostart_isolated_copy_keeps_installed_entry_on_startup() {
        let isolated_exe = "D:\\Portable\\DroidExtend.exe";
        let installed_output =
            "Task To Run: \"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized\n";
        let state = autostart_output_state(installed_output, isolated_exe);
        assert_eq!(state, AutostartEntryState::Foreign);
        let needs_rewrite = autostart_entry_needs_rewrite(
            Some(installed_output),
            &autostart_command(isolated_exe, "--minimized"),
        );
        let action = autostart_action(
            false,
            false,
            false,
            state,
            needs_rewrite,
            AutostartEntryState::Absent,
            true,
        );
        assert_eq!(action, AutostartAction::KeepForeign);
    }

    #[test]
    fn autostart_installed_copy_removes_own_entry() {
        let installed_exe = "D:\\DroidExtend\\DroidExtend.exe";
        let task_output = "Task To Run: \"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized\n";
        let run_output = "    DroidExtend    REG_SZ    \"d:/droidextend/DROIDEXTEND.EXE\" GUI\n";
        let task_state = autostart_output_state(task_output, installed_exe);
        let run_state = autostart_output_state(run_output, installed_exe);
        assert_eq!(task_state, AutostartEntryState::Owned);
        assert_eq!(run_state, AutostartEntryState::Owned);
        let action = autostart_action(false, false, false, task_state, false, run_state, false);
        assert_eq!(
            action,
            AutostartAction::Delete {
                task: true,
                run: true,
                foreign_kept: false
            }
        );
    }

    #[test]
    fn autostart_enable_writes_current_exe_command() {
        let exe = "D:\\DroidExtend\\DroidExtend.exe";
        let action = autostart_action(
            true,
            true,
            false,
            AutostartEntryState::Absent,
            true,
            AutostartEntryState::Absent,
            true,
        );
        assert_eq!(action, AutostartAction::Write { clear_run: false });
        let cmd = autostart_command(exe, "--minimized --stream");
        assert_eq!(
            cmd,
            "\"D:\\DroidExtend\\DroidExtend.exe\" gui --minimized --stream"
        );
        assert!(autostart_output_owned_by(
            &format!("Task To Run: {cmd}\n"),
            exe
        ));
    }

    #[test]
    fn capture_gpu_setting_roundtrips_adapter_and_name() {
        assert_eq!(parse_capture_gpu(""), None);
        assert_eq!(parse_capture_gpu("   "), None);
        assert_eq!(parse_capture_gpu("auto"), None);
        assert_eq!(parse_capture_gpu("0"), None);
        assert_eq!(parse_capture_gpu("|NVIDIA"), None);
        assert_eq!(parse_capture_gpu("x|NVIDIA"), None);
        assert_eq!(
            parse_capture_gpu(" 1 | AMD Radeon(TM) 610M "),
            Some((1, "AMD Radeon(TM) 610M".to_string()))
        );
        let value = capture_gpu_value(0, " NVIDIA GeForce RTX 5070 Laptop GPU ");
        assert_eq!(value, "0|NVIDIA GeForce RTX 5070 Laptop GPU");
        assert_eq!(
            parse_capture_gpu(&value),
            Some((0, "NVIDIA GeForce RTX 5070 Laptop GPU".to_string()))
        );
    }

    #[test]
    fn gpu_choice_list_offsets_auto_and_keeps_a_saved_choice_visible() {
        let choices = vec![
            (0, "NVIDIA GeForce RTX 5070 Laptop GPU".to_string()),
            (1, "AMD Radeon(TM) 610M".to_string()),
        ];
        let zh = gpu_choice_list("zh", &choices, "");
        assert_eq!(zh.len(), 3);
        assert_eq!(zh[0]["v"], json!(""));
        assert_eq!(zh[0]["label"], json!("自动（推荐）"));
        assert_eq!(zh[1]["v"], json!("0|NVIDIA GeForce RTX 5070 Laptop GPU"));
        assert_eq!(
            zh[1]["label"],
            json!("显卡 0 · NVIDIA GeForce RTX 5070 Laptop GPU")
        );
        assert_eq!(zh[2]["v"], json!("1|AMD Radeon(TM) 610M"));
        assert_eq!(zh[2]["label"], json!("显卡 1 · AMD Radeon(TM) 610M"));
        let en = gpu_choice_list("en", &choices, "1|AMD Radeon(TM) 610M");
        assert_eq!(en.len(), 3);
        assert_eq!(en[0]["label"], json!("Auto (recommended)"));
        assert_eq!(en[2]["label"], json!("GPU 1 · AMD Radeon(TM) 610M"));
        // A saved GPU that is not in the probed list (unplugged, or the
        // probe has not finished yet) stays selectable instead of silently
        // falling back to Auto.
        let saved = gpu_choice_list("zh", &choices[..1], "1|AMD Radeon(TM) 610M");
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[2]["v"], json!("1|AMD Radeon(TM) 610M"));
        assert_eq!(saved[2]["label"], json!("显卡 1 · AMD Radeon(TM) 610M"));
        // An empty probe list still yields just the Auto entry.
        let empty = gpu_choice_list("zh", &[], "");
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0]["v"], json!(""));
    }
}
