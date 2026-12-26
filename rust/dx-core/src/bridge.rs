//! Transport-independent bridge: request envelope, 28-act registry, payload
//! validation and whitelist checks. Everything in this module is pure logic
//! (no window, no WebView2) so it runs in headless contract tests.

use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

pub use crate::close::CloseAction;
pub use crate::theme::{Appearance, ThemePreference};

/// Maximum accepted IPC request size in bytes.
pub const MAX_PAYLOAD_BYTES: usize = 65_536;

/// Error code: malformed JSON / envelope.
pub const E_BAD_JSON: &str = "E_BAD_JSON";
/// Error code: payload failed validation.
pub const E_BAD_ARGS: &str = "E_BAD_ARGS";
/// Error code: method is not part of the bridge surface.
pub const E_UNKNOWN_METHOD: &str = "E_UNKNOWN_METHOD";
/// Error code: act name is not one of the frozen 28.
pub const E_UNKNOWN_ACT: &str = "E_UNKNOWN_ACT";
/// Error code: URL or directory outside the allow-list.
pub const E_FORBIDDEN: &str = "E_FORBIDDEN";
/// Error code: known act not implemented by this host yet.
pub const E_UNIMPLEMENTED: &str = "E_UNIMPLEMENTED";
/// Error code: file system failure.
pub const E_IO: &str = "E_IO";
/// Error code: operation already running.
pub const E_BUSY: &str = "E_BUSY";
/// Error code: cancelled.
pub const E_CANCELLED: &str = "E_CANCELLED";
/// Error code: unexpected internal failure.
pub const E_INTERNAL: &str = "E_INTERNAL";
/// Error code: the Engine process is unavailable, busy or rejected the call
/// (used by Engine-backed hosts when the IPC link is down or out of sync).
pub const E_ENGINE: &str = "E_ENGINE";

/// Options for launching the native window shell.
///
/// Shared by the UI launcher and the Engine-side host backend so the window
/// geometry and start mode come from one type.
#[derive(Debug, Clone, Default)]
pub struct GuiOptions {
    /// Start hidden in the tray (autostart with stream).
    pub minimized: bool,
    /// Start streaming immediately once the session is ready.
    pub stream: bool,
    /// WebView2 user-data directory. `None` uses the wry default.
    pub data_dir: Option<PathBuf>,
    /// Configuration file path, stored for diagnostics only.
    pub config_path: Option<PathBuf>,
}

/// The 40 act names: the 30 frozen act names (order follows
/// `host/webui/bridge.py`, plus the two repository-announcement acts appended
/// afterwards), followed by the ten wireless-link actions.
pub const ACT_NAMES: [&str; 40] = [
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
    "selectLink",
    "selectDevice",
    "wirelessScan",
    "wirelessPair",
    "wirelessConnect",
    "wirelessDisconnect",
    "wirelessForget",
    "wirelessPairBegin",
    "wirelessPairCancel",
    "wirelessTrust",
];

/// Fields accepted by `act("set")`: exactly the keys `core.py:335-395 _set_field`
/// accepts (the form fields the page can write). Unknown keys are rejected
/// with `E_BAD_ARGS` before reaching the backend.
pub const SET_FIELD_NAMES: [&str; 36] = [
    "res",
    "w",
    "h",
    "hz",
    "fps",
    "bitrate",
    "quality",
    "posX",
    "posY",
    "autoStreamWait",
    "encoder",
    "rc",
    "preset",
    "backend",
    "captureGpu",
    "position",
    "mode",
    "theme",
    "language",
    "closeAction",
    "vddOffMode",
    "notify",
    "drawMouse",
    "touch",
    "matchPhone",
    "reinstallApk",
    "autoStream",
    "autostart",
    "checkUpdates",
    "checkPrerelease",
    "logVerbose",
    "checkAnnouncements",
    "announceNotify",
    "host_port",
    "touch_port",
    "lan_port",
];

/// Allow-listed URL prefixes for `open_url`.
pub const URL_ALLOW_PREFIXES: [&str; 3] = [
    "https://github.com/Blank2007/DroidExtend",
    "https://learn.microsoft.com/microsoft-edge/webview2/",
    // The Windows "Notifications" settings page, opened by the About view's
    // shortcut button so the user can check system-side notification state.
    "ms-settings:notifications",
];

/// Doc names accepted by `act("doc")`.
pub const DOC_NAMES: [&str; 4] = ["manual", "changelog", "about", "license"];

/// Which directory `act("openDir")` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDirKind {
    /// The program (install) directory.
    Root,
    /// The user data / configuration directory.
    Config,
}

impl OpenDirKind {
    /// Parses the `which` argument; only `root` and `config` are accepted.
    #[must_use]
    pub fn parse(which: &str) -> Option<Self> {
        match which.trim() {
            "root" => Some(Self::Root),
            "config" => Some(Self::Config),
            _ => None,
        }
    }
}

/// The 31 acts as a typed enum (frozen contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActName {
    /// `set`
    Set,
    /// `start`
    Start,
    /// `stop`
    Stop,
    /// `save_settings`
    SaveSettings,
    /// `log`
    Log,
    /// `open_url`
    OpenUrl,
    /// `open_dir`
    OpenDir,
    /// `quit`
    Quit,
    /// `installDriver`
    InstallDriver,
    /// `uninstallDriver`
    UninstallDriver,
    /// `diagnose`
    Diagnose,
    /// `linkspeed`
    Linkspeed,
    /// `cursorCheck`
    CursorCheck,
    /// `testNotify`
    TestNotify,
    /// `checkUpdate`
    CheckUpdate,
    /// `installUpdate`
    InstallUpdate,
    /// `saveLog`
    SaveLog,
    /// `doc`
    Doc,
    /// `cleanupOrphans`
    CleanupOrphans,
    /// `vddOff`
    VddOff,
    /// `installUsbDriver`
    InstallUsbDriver,
    /// `installApk`
    InstallApk,
    /// `openDir`
    OpenDirWhich,
    /// `answer`
    Answer,
    /// `privacy`
    Privacy,
    /// `acceptTerms`
    AcceptTerms,
    /// `autoStream`
    AutoStream,
    /// `resetSettings`
    ResetSettings,
    /// `checkAnnouncements`
    CheckAnnouncements,
    /// `readAnnouncement`
    ReadAnnouncement,
    /// `selectLink`
    SelectLink,
    /// `selectDevice`
    SelectDevice,
    /// `wirelessScan`
    WirelessScan,
    /// `wirelessPair`
    WirelessPair,
    /// `wirelessConnect`
    WirelessConnect,
    /// `wirelessDisconnect`
    WirelessDisconnect,
    /// `wirelessForget`
    WirelessForget,
    /// `wirelessPairBegin`
    WirelessPairBegin,
    /// `wirelessPairCancel`
    WirelessPairCancel,
    /// `wirelessTrust`
    WirelessTrust,
}

impl ActName {
    /// Parses an act name; unknown names return `None`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let v = match name {
            "set" => Self::Set,
            "start" => Self::Start,
            "stop" => Self::Stop,
            "save_settings" => Self::SaveSettings,
            "log" => Self::Log,
            "open_url" => Self::OpenUrl,
            "open_dir" => Self::OpenDir,
            "quit" => Self::Quit,
            "installDriver" => Self::InstallDriver,
            "uninstallDriver" => Self::UninstallDriver,
            "diagnose" => Self::Diagnose,
            "linkspeed" => Self::Linkspeed,
            "cursorCheck" => Self::CursorCheck,
            "testNotify" => Self::TestNotify,
            "checkUpdate" => Self::CheckUpdate,
            "installUpdate" => Self::InstallUpdate,
            "saveLog" => Self::SaveLog,
            "doc" => Self::Doc,
            "cleanupOrphans" => Self::CleanupOrphans,
            "vddOff" => Self::VddOff,
            "installUsbDriver" => Self::InstallUsbDriver,
            "installApk" => Self::InstallApk,
            "openDir" => Self::OpenDirWhich,
            "answer" => Self::Answer,
            "privacy" => Self::Privacy,
            "acceptTerms" => Self::AcceptTerms,
            "autoStream" => Self::AutoStream,
            "resetSettings" => Self::ResetSettings,
            "checkAnnouncements" => Self::CheckAnnouncements,
            "readAnnouncement" => Self::ReadAnnouncement,
            "selectLink" => Self::SelectLink,
            "selectDevice" => Self::SelectDevice,
            "wirelessScan" => Self::WirelessScan,
            "wirelessPair" => Self::WirelessPair,
            "wirelessConnect" => Self::WirelessConnect,
            "wirelessDisconnect" => Self::WirelessDisconnect,
            "wirelessForget" => Self::WirelessForget,
            "wirelessPairBegin" => Self::WirelessPairBegin,
            "wirelessPairCancel" => Self::WirelessPairCancel,
            "wirelessTrust" => Self::WirelessTrust,
            _ => return None,
        };
        Some(v)
    }

    /// Canonical act name as used on the wire.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Set => "set",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::SaveSettings => "save_settings",
            Self::Log => "log",
            Self::OpenUrl => "open_url",
            Self::OpenDir => "open_dir",
            Self::Quit => "quit",
            Self::InstallDriver => "installDriver",
            Self::UninstallDriver => "uninstallDriver",
            Self::Diagnose => "diagnose",
            Self::Linkspeed => "linkspeed",
            Self::CursorCheck => "cursorCheck",
            Self::TestNotify => "testNotify",
            Self::CheckUpdate => "checkUpdate",
            Self::InstallUpdate => "installUpdate",
            Self::SaveLog => "saveLog",
            Self::Doc => "doc",
            Self::CleanupOrphans => "cleanupOrphans",
            Self::VddOff => "vddOff",
            Self::InstallUsbDriver => "installUsbDriver",
            Self::InstallApk => "installApk",
            Self::OpenDirWhich => "openDir",
            Self::Answer => "answer",
            Self::Privacy => "privacy",
            Self::AcceptTerms => "acceptTerms",
            Self::AutoStream => "autoStream",
            Self::ResetSettings => "resetSettings",
            Self::CheckAnnouncements => "checkAnnouncements",
            Self::ReadAnnouncement => "readAnnouncement",
            Self::SelectLink => "selectLink",
            Self::SelectDevice => "selectDevice",
            Self::WirelessScan => "wirelessScan",
            Self::WirelessPair => "wirelessPair",
            Self::WirelessConnect => "wirelessConnect",
            Self::WirelessDisconnect => "wirelessDisconnect",
            Self::WirelessForget => "wirelessForget",
            Self::WirelessPairBegin => "wirelessPairBegin",
            Self::WirelessPairCancel => "wirelessPairCancel",
            Self::WirelessTrust => "wirelessTrust",
        }
    }
}

/// Result of one act handed back by `HostBackend::act`.
#[derive(Debug, Clone, PartialEq)]
pub enum ActReply {
    /// True/false result (the legacy boolean contract).
    Bool(bool),
    /// Structured result (`doc`, `privacy`, `saveLog`, update checks).
    Value(Value),
    /// Known act that this host does not implement: reported explicitly.
    Unimplemented(&'static str),
}

impl ActReply {
    /// Converts the reply into the JSON value returned to the page.
    #[must_use]
    pub fn into_value(self) -> Value {
        match self {
            Self::Bool(b) => Value::Bool(b),
            Self::Value(v) => v,
            Self::Unimplemented(name) => unimplemented_value(name),
        }
    }
}

/// Structured reply for an unimplemented act.
#[must_use]
pub fn unimplemented_value(name: &str) -> Value {
    json!({
        "ok": false,
        "code": E_UNIMPLEMENTED,
        "unimplemented": true,
        "message": format!("操作 {name} 在当前 Rust 宿主中尚未实现。"),
    })
}

/// Structured reply for invalid arguments.
#[must_use]
pub fn bad_args_value(message: &str) -> Value {
    json!({ "ok": false, "code": E_BAD_ARGS, "message": message })
}

/// Structured reply for a forbidden URL or path.
#[must_use]
pub fn forbidden_value(message: &str) -> Value {
    json!({ "ok": false, "code": E_FORBIDDEN, "message": message })
}

/// Why the shell is shutting down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    /// Normal user exit (close button, tray exit, `quit` act).
    Quit,
    /// The OS is ending the session (`WM_QUERYENDSESSION`); fast path only.
    PowerOff,
}

/// Notifications from the shell to the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEvent {
    /// The window was hidden to the tray; the backend should release input.
    HiddenToTray,
    /// The window became visible again.
    Shown,
    /// The effective dark/light appearance changed.
    ThemeChanged(bool),
    /// The maximized state changed.
    MaxChanged(bool),
}

/// Window rectangle in physical pixels, persisted in `settings.window`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Whether the window was maximized.
    pub maximized: bool,
}

/// Everything the shell needs from the application layer (implemented by `dx-app`).
pub trait HostBackend {
    /// Full snapshot object for the main page (keys aligned with `core.py`).
    fn snapshot(&mut self) -> Value;
    /// Log lines newer than `since`, as an array of `{n,t,m,tag}`.
    fn logs(&mut self, since: u64) -> Value;
    /// Executes one of the 31 acts after shell-side validation.
    fn act(&mut self, name: ActName, payload: &Value) -> ActReply;
    /// Stops the session, releases the display per settings and saves state.
    ///
    /// Called once on the UI thread after the window has been hidden. For
    /// `PowerOff` the implementation must take the fast path (2 s budget).
    fn shutdown(&mut self, reason: ShutdownReason);
    /// Opens an allow-listed URL.
    fn open_url(&mut self, _url: &str) -> bool {
        false
    }
    /// Opens an allow-listed directory path.
    fn open_dir_path(&mut self, _path: &Path) -> bool {
        false
    }
    /// Opens the program/data directory by kind.
    fn open_dir_kind(&mut self, _which: OpenDirKind) -> bool {
        false
    }
    /// Canonical roots that `open_dir` may open. Empty denies everything.
    fn allowed_dir_roots(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Effective appearance (theme preference resolved against the OS).
    fn appearance(&self) -> Appearance {
        Appearance::default()
    }
    /// Current `settings.close_action`.
    fn close_action(&self) -> CloseAction {
        CloseAction::Ask
    }
    /// Geometry saved from the previous run, if any.
    fn saved_geometry(&self) -> Option<WindowGeometry> {
        None
    }
    /// Persists the current window geometry.
    fn save_geometry(&mut self, _geometry: WindowGeometry) {}
    /// True when the backend wants the shell to exit on its own (the in-app
    /// updater sets this once the installer hand-off has been started).
    /// Polled by the shell on every wake tick.
    fn wants_quit(&mut self) -> bool {
        false
    }
    /// Shell lifecycle notifications.
    fn ui_event(&mut self, _event: UiEvent) {}
    /// Writes a shell-level log line (`err` for denied/unimplemented acts).
    fn shell_log(&mut self, _level: &str, _message: &str) {}
}

/// Parsed request envelope.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Correlation id echoed back in the response.
    pub id: u64,
    /// Bridge method name.
    pub method: String,
    /// Positional arguments.
    pub args: Vec<Value>,
}

/// Envelope-level error (transport failure, not an act result).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeError {
    /// One of the `E_*` codes.
    pub code: &'static str,
    /// Human-readable message (Chinese, shown in the UI / log).
    pub message: String,
}

impl BridgeError {
    /// Builds a bridge error.
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Parses and validates the raw IPC body.
pub fn parse_request(raw: &str) -> Result<Request, BridgeError> {
    if raw.len() > MAX_PAYLOAD_BYTES {
        return Err(BridgeError::new(E_BAD_JSON, "请求过大，已拒绝。"));
    }
    let value: Value = serde_json::from_str(raw)
        .map_err(|e| BridgeError::new(E_BAD_JSON, format!("请求不是合法 JSON：{e}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| BridgeError::new(E_BAD_JSON, "请求必须是对象。"))?;
    let id = obj
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| BridgeError::new(E_BAD_JSON, "缺少数字 id。"))?;
    let method = obj
        .get("method")
        .and_then(Value::as_str)
        .ok_or_else(|| BridgeError::new(E_BAD_JSON, "缺少字符串 method。"))?
        .to_string();
    let args = match obj.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return Err(BridgeError::new(E_BAD_ARGS, "args 必须是数组。")),
    };
    Ok(Request { id, method, args })
}

/// Builds an ok envelope.
#[must_use]
pub fn envelope_ok(id: u64, result: Value) -> Value {
    json!({ "id": id, "ok": true, "result": result })
}

/// Builds an error envelope.
#[must_use]
pub fn envelope_err(id: u64, code: &str, message: &str) -> Value {
    json!({ "id": id, "ok": false, "code": code, "message": message })
}

/// Builds the fixed `evaluate_script` template that resolves a pending shim promise.
#[must_use]
pub fn response_script(id: u64, envelope: &Value) -> String {
    format!("window.__dxResolve({id}, {envelope});")
}

/// Checks a URL against the `open_url` allow-list.
#[must_use]
pub fn url_allowed(url: &str) -> bool {
    let u = url.trim();
    if u.is_empty() || u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    for prefix in URL_ALLOW_PREFIXES {
        if let Some(rest) = u.strip_prefix(prefix) {
            if prefix.ends_with('/') {
                return !rest.is_empty();
            }
            if rest.is_empty() {
                return true;
            }
            let first = rest.chars().next().unwrap_or(' ');
            if matches!(first, '/' | '#' | '?') {
                return true;
            }
        }
    }
    false
}

/// Checks a requested directory against the backend's allowed roots.
///
/// Rejects empty paths, UNC paths, any `..` component, and paths whose
/// canonical form is not below one of the canonical roots.
#[must_use]
pub fn dir_path_allowed(path: &str, roots: &[PathBuf]) -> bool {
    let p = path.trim();
    if p.is_empty() || p.contains('\0') || p.starts_with("\\\\") {
        return false;
    }
    let candidate = Path::new(p);
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }
    let Ok(canonical) = std::fs::canonicalize(candidate) else {
        return false;
    };
    for root in roots {
        if let Ok(root_canonical) = std::fs::canonicalize(root) {
            if canonical.starts_with(&root_canonical) {
                return true;
            }
        }
    }
    false
}

/// Checks a field name against the `act("set")` allow-list.
#[must_use]
pub fn set_field_allowed(field: &str) -> bool {
    SET_FIELD_NAMES.contains(&field)
}

/// Outcome of one act: the value returned to the page plus shell-side effects.
#[derive(Debug, Clone, PartialEq)]
pub struct ActOutcome {
    /// Value placed into the response envelope's `result`.
    pub result: Value,
    /// The theme preference was changed successfully; the shell must re-apply it.
    pub theme_changed: bool,
    /// The `quit` act was invoked; the shell must run the close state machine.
    pub quit: bool,
}

impl ActOutcome {
    fn value(result: Value) -> Self {
        Self {
            result,
            theme_changed: false,
            quit: false,
        }
    }
}

fn payload_object(payload: &Value) -> &serde_json::Map<String, Value> {
    static EMPTY: std::sync::OnceLock<serde_json::Map<String, Value>> = std::sync::OnceLock::new();
    payload
        .as_object()
        .unwrap_or_else(|| EMPTY.get_or_init(serde_json::Map::new))
}

fn apply_reply(backend: &mut dyn HostBackend, name: ActName, payload: &Value) -> Value {
    let reply = backend.act(name, payload);
    let value = reply.into_value();
    if let Some(code) = value.get("code").and_then(Value::as_str) {
        if code == E_UNIMPLEMENTED {
            let msg = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unimplemented");
            backend.shell_log("err", &format!("act {} 未实现: {}", name.as_str(), msg));
        }
    }
    value
}

fn log_error(backend: &mut dyn HostBackend, msg: &str) {
    backend.shell_log("err", msg);
}

/// Dispatches one of the 40 acts after shell-side validation.
///
/// Unknown act names return `false` (legacy contract) and are logged. Known
/// acts rejected by validation or the allow-list return a structured
/// `{ok:false, code, message}` object; the backend decides between `Bool` and
/// `Value` / `Unimplemented` for everything else.
pub fn dispatch_act(backend: &mut dyn HostBackend, name: &str, payload: &Value) -> ActOutcome {
    let Some(act) = ActName::parse(name) else {
        log_error(backend, &format!("未知 act: {name}"));
        return ActOutcome::value(Value::Bool(false));
    };
    match act {
        ActName::Set => {
            let obj = payload_object(payload);
            let Some(field) = obj.get("field").and_then(Value::as_str) else {
                log_error(backend, "act set 缺少 field");
                return ActOutcome::value(bad_args_value("set 需要 {field, value}。"));
            };
            if !set_field_allowed(field) {
                let msg = format!("不允许修改的字段：{field}");
                log_error(backend, &msg);
                return ActOutcome::value(bad_args_value(&msg));
            }
            if !obj.contains_key("value") {
                log_error(backend, "act set 缺少 value");
                return ActOutcome::value(bad_args_value("set 需要 value。"));
            }
            let value = apply_reply(backend, ActName::Set, payload);
            let changed = field == "theme" && value == Value::Bool(true);
            ActOutcome {
                result: value,
                theme_changed: changed,
                quit: false,
            }
        }
        ActName::Quit => ActOutcome {
            result: Value::Bool(true),
            theme_changed: false,
            quit: true,
        },
        ActName::OpenUrl => {
            let Some(url) = payload_object(payload).get("url").and_then(Value::as_str) else {
                log_error(backend, "act open_url 缺少 url");
                return ActOutcome::value(bad_args_value("open_url 需要 {url}。"));
            };
            if !url_allowed(url) {
                let msg = format!("拒绝打开未在允许列表中的链接：{url}");
                log_error(backend, &msg);
                return ActOutcome::value(forbidden_value(&msg));
            }
            let ok = backend.open_url(url);
            ActOutcome::value(Value::Bool(ok))
        }
        ActName::OpenDir => {
            let Some(path) = payload_object(payload).get("path").and_then(Value::as_str) else {
                log_error(backend, "act open_dir 缺少 path");
                return ActOutcome::value(bad_args_value("open_dir 需要 {path}。"));
            };
            let roots = backend.allowed_dir_roots();
            if !dir_path_allowed(path, &roots) {
                let msg = format!("拒绝打开不在允许目录内的路径：{path}");
                log_error(backend, &msg);
                return ActOutcome::value(forbidden_value(&msg));
            }
            let ok = backend.open_dir_path(Path::new(path.trim()));
            ActOutcome::value(Value::Bool(ok))
        }
        ActName::OpenDirWhich => {
            let which = payload_object(payload)
                .get("which")
                .and_then(Value::as_str)
                .unwrap_or("config");
            let Some(kind) = OpenDirKind::parse(which) else {
                let msg = format!("openDir 只接受 root 或 config，收到：{which}");
                log_error(backend, &msg);
                return ActOutcome::value(bad_args_value(&msg));
            };
            let ok = backend.open_dir_kind(kind);
            ActOutcome::value(Value::Bool(ok))
        }
        ActName::Doc => {
            let which = payload_object(payload)
                .get("which")
                .and_then(Value::as_str)
                .unwrap_or("");
            let normalized = which.trim().to_ascii_lowercase();
            if !DOC_NAMES.contains(&normalized.as_str()) {
                let msg = format!("doc 只接受 manual/changelog/about/license，收到：{which}");
                log_error(backend, &msg);
                return ActOutcome::value(bad_args_value(&msg));
            }
            let normalized_payload = json!({ "which": normalized });
            ActOutcome::value(apply_reply(backend, ActName::Doc, &normalized_payload))
        }
        ActName::Answer => {
            let obj = payload_object(payload);
            let id_ok = obj
                .get("id")
                .map(|v| v.as_u64().is_some() || v.as_i64().is_some())
                .unwrap_or(false);
            let ok_bool = obj.get("ok").and_then(Value::as_bool);
            let (true, Some(ok)) = (id_ok, ok_bool) else {
                log_error(backend, "act answer 需要 {id:number, ok:bool}");
                return ActOutcome::value(bad_args_value("answer 需要 {id, ok}。"));
            };
            let normalized_payload =
                json!({ "id": obj.get("id").and_then(Value::as_u64).unwrap_or(0), "ok": ok });
            ActOutcome::value(apply_reply(backend, ActName::Answer, &normalized_payload))
        }
        ActName::Log => {
            let obj = payload_object(payload);
            if let Some(text) = obj.get("text") {
                if !text.is_string() && !text.is_null() {
                    log_error(backend, "act log 的 text 必须是字符串");
                    return ActOutcome::value(bad_args_value("log 的 text 必须是字符串。"));
                }
            }
            ActOutcome::value(apply_reply(backend, ActName::Log, payload))
        }
        ActName::ReadAnnouncement => {
            let obj = payload_object(payload);
            let Some(id) = obj
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                let msg = format!("{} 需要 {{id}}。", act.as_str());
                log_error(backend, &msg);
                return ActOutcome::value(bad_args_value(&msg));
            };
            let normalized_payload = json!({ "id": id });
            ActOutcome::value(apply_reply(backend, act, &normalized_payload))
        }
        _ => ActOutcome::value(apply_reply(backend, act, payload)),
    }
}

/// Validates and executes `logs(seq)`.
pub fn dispatch_logs(backend: &mut dyn HostBackend, args: &[Value]) -> Result<Value, BridgeError> {
    let since = match args.first() {
        None | Some(Value::Null) => 0u64,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| BridgeError::new(E_BAD_ARGS, "logs 的 seq 必须是非负整数。"))?,
    };
    let logs = backend.logs(since);
    if logs.is_array() {
        Ok(logs)
    } else {
        Err(BridgeError::new(E_INTERNAL, "logs 返回值不是数组。"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Stub {
        calls: RefCell<Vec<String>>,
        reply: ActReply,
        roots: Vec<PathBuf>,
    }

    impl Stub {
        fn new() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                reply: ActReply::Bool(true),
                roots: Vec::new(),
            }
        }
    }

    impl HostBackend for Stub {
        fn snapshot(&mut self) -> Value {
            json!({"version": "test"})
        }
        fn logs(&mut self, since: u64) -> Value {
            json!([{"n": since + 1, "t": "00:00:00", "m": "hello", "tag": ""}])
        }
        fn act(&mut self, name: ActName, _payload: &Value) -> ActReply {
            self.calls.borrow_mut().push(name.as_str().to_string());
            self.reply.clone()
        }
        fn shutdown(&mut self, _reason: ShutdownReason) {}
        fn allowed_dir_roots(&self) -> Vec<PathBuf> {
            self.roots.clone()
        }
    }

    #[test]
    fn act_table_has_30_unique_names() {
        assert_eq!(ACT_NAMES.len(), 40);
        let mut set: Vec<&str> = ACT_NAMES.to_vec();
        set.sort_unstable();
        set.dedup();
        assert_eq!(set.len(), 40);
        for name in ACT_NAMES {
            let parsed = ActName::parse(name).unwrap_or_else(|| panic!("missing {name}"));
            assert_eq!(parsed.as_str(), name);
        }
    }

    #[test]
    fn unknown_act_returns_false_without_calling_backend() {
        let mut stub = Stub::new();
        let out = dispatch_act(&mut stub, "nope", &json!({}));
        assert_eq!(out.result, Value::Bool(false));
        assert!(stub.calls.borrow().is_empty());
    }

    #[test]
    fn every_known_act_dispatches_without_panic() {
        for name in ACT_NAMES {
            let mut stub = Stub::new();
            let payload = match name {
                "set" => json!({"field": "theme", "value": "dark"}),
                "open_url" => json!({"url": "https://github.com/Blank2007/DroidExtend"}),
                "open_dir" => json!({"path": "C:/nonexistent-dir"}),
                "openDir" => json!({"which": "config"}),
                "doc" => json!({"which": "manual"}),
                "answer" => json!({"id": 1, "ok": true}),
                "log" => json!({"text": "hi"}),
                _ => json!({}),
            };
            let out = dispatch_act(&mut stub, name, &payload);
            assert!(
                out.result.is_boolean() || out.result.is_object(),
                "{name} -> {:?}",
                out.result
            );
        }
    }

    #[test]
    fn set_rejects_unknown_field_and_missing_value() {
        let mut stub = Stub::new();
        let out = dispatch_act(&mut stub, "set", &json!({"field": "nope", "value": 1}));
        assert_eq!(out.result["code"], E_BAD_ARGS);
        let out = dispatch_act(&mut stub, "set", &json!({"field": "theme"}));
        assert_eq!(out.result["code"], E_BAD_ARGS);
        assert!(stub.calls.borrow().is_empty());
    }

    #[test]
    fn set_theme_marks_theme_changed_when_backend_agrees() {
        let mut stub = Stub::new();
        stub.reply = ActReply::Bool(true);
        let out = dispatch_act(
            &mut stub,
            "set",
            &json!({"field": "theme", "value": "light"}),
        );
        assert_eq!(out.result, Value::Bool(true));
        assert!(out.theme_changed);
        stub.reply = ActReply::Bool(false);
        let out = dispatch_act(
            &mut stub,
            "set",
            &json!({"field": "theme", "value": "bogus"}),
        );
        assert!(!out.theme_changed);
    }

    #[test]
    fn quit_marks_quit_without_calling_backend() {
        let mut stub = Stub::new();
        let out = dispatch_act(&mut stub, "quit", &json!({}));
        assert!(out.quit);
        assert_eq!(out.result, Value::Bool(true));
        assert!(stub.calls.borrow().is_empty());
    }

    #[test]
    fn url_allow_list() {
        assert!(url_allowed("https://github.com/Blank2007/DroidExtend"));
        assert!(url_allowed(
            "https://github.com/Blank2007/DroidExtend/issues"
        ));
        assert!(url_allowed(
            "https://github.com/Blank2007/DroidExtend/releases"
        ));
        assert!(url_allowed(
            "https://github.com/Blank2007/DroidExtend#readme"
        ));
        assert!(!url_allowed(
            "https://github.com/Blank2007/DroidExtend-evil"
        ));
        assert!(!url_allowed("https://github.com/other/repo"));
        assert!(!url_allowed("http://github.com/Blank2007/DroidExtend"));
        assert!(!url_allowed("javascript:alert(1)"));
        assert!(!url_allowed("file:///C:/Windows/System32/cmd.exe"));
        assert!(!url_allowed(
            "https://github.com/Blank2007/DroidExtend /evil"
        ));
        assert!(url_allowed("ms-settings:notifications"));
        assert!(!url_allowed("ms-settings:notifications-evil"));
        assert!(!url_allowed("ms-settings:privacy"));
        assert!(!url_allowed("ms-settings:"));
        assert!(!url_allowed(""));
    }

    #[test]
    fn open_url_forbidden_does_not_call_backend() {
        let mut stub = Stub::new();
        let out = dispatch_act(
            &mut stub,
            "open_url",
            &json!({"url": "https://evil.example/x"}),
        );
        assert_eq!(out.result["code"], E_FORBIDDEN);
        assert!(stub.calls.borrow().is_empty());
    }

    #[test]
    fn dir_allow_list_uses_canonical_roots() {
        let base = std::env::temp_dir().join(format!("dx-shell-test-{}", std::process::id()));
        let inside = base.join("logs");
        let _ = std::fs::create_dir_all(&inside);
        let roots = vec![base.clone()];
        let inside_str = inside.to_string_lossy().to_string();
        assert!(dir_path_allowed(&inside_str, &roots));
        assert!(!dir_path_allowed(&inside_str, &[]));
        let escape = format!("{inside_str}\\..\\..");
        assert!(!dir_path_allowed(&escape, &roots));
        assert!(!dir_path_allowed("", &roots));
        assert!(!dir_path_allowed("\\\\server\\share", &roots));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn unimplemented_reply_is_explicit_object() {
        let mut stub = Stub::new();
        stub.reply = ActReply::Unimplemented("checkUpdate");
        let out = dispatch_act(&mut stub, "checkUpdate", &json!({}));
        assert_eq!(out.result["ok"], false);
        assert_eq!(out.result["code"], E_UNIMPLEMENTED);
        assert_eq!(out.result["unimplemented"], true);
    }

    #[test]
    fn doc_and_answer_validate_arguments() {
        let mut stub = Stub::new();
        let out = dispatch_act(&mut stub, "doc", &json!({"which": "secret"}));
        assert_eq!(out.result["code"], E_BAD_ARGS);
        let out = dispatch_act(&mut stub, "answer", &json!({"id": "x", "ok": true}));
        assert_eq!(out.result["code"], E_BAD_ARGS);
        let out = dispatch_act(&mut stub, "answer", &json!({"id": 7, "ok": true}));
        assert_eq!(out.result, Value::Bool(true));
        assert_eq!(
            stub.calls.borrow().last().map(String::as_str),
            Some("answer")
        );
    }

    #[test]
    fn request_parsing_rejects_bad_envelopes() {
        assert_eq!(parse_request("not json").unwrap_err().code, E_BAD_JSON);
        assert_eq!(parse_request("[]").unwrap_err().code, E_BAD_JSON);
        assert_eq!(
            parse_request("{\"method\":\"snapshot\"}").unwrap_err().code,
            E_BAD_JSON
        );
        let req = parse_request("{\"id\":5,\"method\":\"logs\",\"args\":[2]}").unwrap();
        assert_eq!(req.id, 5);
        assert_eq!(req.method, "logs");
        assert_eq!(req.args, vec![json!(2)]);
        let huge = format!(
            "{{\"id\":1,\"method\":\"snapshot\",\"pad\":\"{}\"}}",
            "x".repeat(MAX_PAYLOAD_BYTES)
        );
        assert_eq!(parse_request(&huge).unwrap_err().code, E_BAD_JSON);
    }

    #[test]
    fn envelopes_and_script_template() {
        let env = envelope_ok(3, json!({"a": 1}));
        assert_eq!(env, json!({"id": 3, "ok": true, "result": {"a": 1}}));
        let js = response_script(3, &env);
        assert!(js.starts_with("window.__dxResolve(3, "));
        assert!(js.ends_with(");"));
        let err = envelope_err(4, E_BAD_ARGS, "bad");
        assert_eq!(err["ok"], false);
        assert_eq!(err["code"], E_BAD_ARGS);
    }

    #[test]
    fn logs_dispatch_validates_seq() {
        let mut stub = Stub::new();
        let out = dispatch_logs(&mut stub, &[]).unwrap();
        assert_eq!(out[0]["n"], 1);
        let out = dispatch_logs(&mut stub, &[json!(4)]).unwrap();
        assert_eq!(out[0]["n"], 5);
        assert_eq!(
            dispatch_logs(&mut stub, &[json!("x")]).unwrap_err().code,
            E_BAD_ARGS
        );
    }
}
