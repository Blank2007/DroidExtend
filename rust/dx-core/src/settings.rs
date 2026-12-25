//! Settings schema v1, legacy migration, backups and corruption recovery.
//!
//! The module replaces the 2.4.9 Python settings handling with an explicit
//! schema (ADR-005):
//!
//! - The 44 frozen keys keep their names, types, defaults and semantics; theme,
//!   auto_extra, log_verbose, capture_gpu, check_announcements, announce_notify
//!   and schema_version are added, giving 51 known keys. The wireless link
//!   preference and the three listen ports add four more, giving 55.
//! - Schema v1 parsing is strict: booleans accept only JSON true/false,
//!   integers only JSON integers (no floats, strings or booleans) and strings only
//!   JSON strings. Wrong types and out-of-range or invalid enum values fall back
//!   to the field default and produce a SettingsIssue (TypeFallback or
//!   RangeFallback).
//! - Legacy documents (no schema_version, or schema_version == 0) go through
//!   a tolerant one-time migration: booleans accept 0/1 and
//!   "true"/"false"/"1"/"0" (trimmed, case-insensitive), integers accept
//!   integral floats and numeric strings, and the 2.0.0 pointer_default
//!   migration is applied (it forces draw_mouse = true for legacy documents
//!   without the marker; schema v1 never does, so an explicit
//!   draw_mouse = false is preserved).
//! - Enum strings are normalized by trimming and lowercasing before matching;
//!   vdd_off_mode accepts "desktop" as an alias for "desk". encoder and preset
//!   must be non-empty after trimming and are stored trimmed; all other plain
//!   strings are preserved verbatim.
//! - Unknown keys (including the four session-only keys spatial_aq, gop,
//!   monitor and auto_launch) are preserved verbatim in Settings::extra and
//!   written back, with an UnknownKeyPreserved issue per key.
//! - Documents declaring a schema version newer than SCHEMA_VERSION are parsed
//!   with the v1 rules, marked read-only and can never be saved over.
//! - Saving writes canonical JSON (UTF-8 without BOM, LF, two-space indent,
//!   lexicographically sorted keys, non-ASCII verbatim, no trailing newline)
//!   through a unique temporary file in the same directory followed by an atomic
//!   rename, after copying the previous valid main file to settings.json.bak.
//! - A corrupt main file is left untouched; its bytes are copied to a unique
//!   settings.json.corrupt-<unix_ms> file, then a usable .bak is restored or
//!   the loader falls back to defaults with explicit issues.
//! - All load/save/migration operations on the same normalized path are
//!   serialized by an in-process mutex so concurrent saves never interleave and
//!   concurrent loads never observe a half-written document.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Map, Value};

use crate::clock;
use crate::error::{DxError, Result};
use crate::notify::NotifyKind;

/// Schema version written and understood by this build.
pub const SCHEMA_VERSION: u32 = 1;

/// The 44 frozen settings keys from the 2.4.9 host: the 19 KEYS followed by
/// the 25 EXTRA keys, in their original declaration order.
pub const FROZEN_KEYS: [&str; 44] = [
    // KEYS (19)
    "width",
    "height",
    "hz",
    "fps",
    "bitrate_mbps",
    "rate_control",
    "quality",
    "encoder",
    "preset",
    "backend",
    "position",
    "mode",
    "draw_mouse",
    "install_apk",
    "reinstall_apk",
    "match_phone",
    "pos_x",
    "pos_y",
    "touch",
    // EXTRA (25)
    "window",
    "check_updates",
    "custom_res",
    "check_prerelease",
    "language",
    "privacy_accepted",
    "tray_on_close",
    "autostart",
    "update_dir",
    "delete_installer",
    "animations",
    "vdd_off_mode",
    "close_action",
    "auto_stream",
    "auto_stream_wait",
    "notify",
    "notify_stream",
    "notify_manual",
    "notify_fail",
    "notify_driver",
    "notify_update",
    "notify_apk",
    "notify_misc",
    "pointer_default",
    "update_offered",
];

/// All 55 keys known to schema v1: schema_version, the 44 frozen keys, and
/// the restored theme, auto_extra, log_verbose, capture_gpu, check_announcements
/// and announce_notify keys, plus the link preference and the three wireless
/// listen ports (host_port, touch_port, lan_port).
pub const KNOWN_KEYS: [&str; 55] = [
    "schema_version",
    "width",
    "height",
    "hz",
    "fps",
    "bitrate_mbps",
    "rate_control",
    "quality",
    "encoder",
    "preset",
    "backend",
    "capture_gpu",
    "position",
    "mode",
    "draw_mouse",
    "install_apk",
    "reinstall_apk",
    "match_phone",
    "pos_x",
    "pos_y",
    "touch",
    "window",
    "check_updates",
    "custom_res",
    "check_prerelease",
    "language",
    "privacy_accepted",
    "tray_on_close",
    "autostart",
    "update_dir",
    "delete_installer",
    "animations",
    "vdd_off_mode",
    "close_action",
    "auto_stream",
    "auto_stream_wait",
    "notify",
    "notify_stream",
    "notify_manual",
    "notify_fail",
    "notify_driver",
    "notify_update",
    "notify_apk",
    "notify_misc",
    "pointer_default",
    "update_offered",
    "check_announcements",
    "announce_notify",
    "theme",
    "auto_extra",
    "log_verbose",
    "link",
    "host_port",
    "touch_port",
    "lan_port",
];

/// Session-only keys that are never persisted. If a file happens to contain one,
/// it is preserved as an unknown key in Settings::extra.
pub const SESSION_ONLY_KEYS: [&str; 4] = ["spatial_aq", "gop", "monitor", "auto_launch"];

/// Complete settings model for schema v1.
///
/// Every known key is a typed field; any unknown (or forward-compatible) key
/// read from disk is preserved verbatim in Settings::extra. Known fields always
/// win over same-named entries in extra when serializing.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Schema version stored in the document (1 for this build).
    pub schema_version: u32,
    /// Capture width in pixels (160..=16384, default 1920).
    pub width: u32,
    /// Capture height in pixels (160..=16384, default 1080).
    pub height: u32,
    /// Display refresh rate in hertz (1..=1000, default 60).
    pub hz: u32,
    /// Capture frame rate (1..=1000, default 60).
    pub fps: u32,
    /// Video bitrate in megabits per second (1..=1000, default 40).
    pub bitrate_mbps: u32,
    /// Encoder quality (0..=51, default 20).
    pub quality: u32,
    /// Automatic stream wait time in seconds (0..=86400, default 60).
    pub auto_stream_wait: u32,
    /// Virtual display X position (-32768..=32767, default 0).
    pub pos_x: i32,
    /// Virtual display Y position (-32768..=32767, default 0).
    pub pos_y: i32,
    /// Whether the capture draws the mouse pointer (default true).
    pub draw_mouse: bool,
    /// Whether to install the APK on connect (default true).
    pub install_apk: bool,
    /// Whether to always reinstall the APK (default false).
    pub reinstall_apk: bool,
    /// Whether to match the phone resolution (default true).
    pub match_phone: bool,
    /// Whether the touch channel is enabled (default true).
    pub touch: bool,
    /// Whether to check for updates (default true).
    pub check_updates: bool,
    /// Whether to check for pre-release updates (default false).
    pub check_prerelease: bool,
    /// Whether to check the repository announcements file (default true).
    pub check_announcements: bool,
    /// Whether a newly found announcement also raises a Windows notification
    /// (default true).
    pub announce_notify: bool,
    /// Legacy close-to-tray flag (default true).
    pub tray_on_close: bool,
    /// Whether DroidExtend starts with Windows (default false).
    pub autostart: bool,
    /// Whether to delete the installer after applying an update (default true).
    pub delete_installer: bool,
    /// Whether UI animations are enabled (default true).
    pub animations: bool,
    /// Whether the stream starts automatically at boot (default false).
    pub auto_stream: bool,
    /// Master notification switch (default true).
    pub notify: bool,
    /// Notify when the stream started automatically (default true).
    pub notify_stream: bool,
    /// Notify when the user started the stream manually (default false).
    pub notify_manual: bool,
    /// Notify when streaming fails or breaks off (default true).
    pub notify_fail: bool,
    /// Notify about driver events (default true).
    pub notify_driver: bool,
    /// Notify about program updates (default true).
    pub notify_update: bool,
    /// Notify about phone APK updates (default true).
    pub notify_apk: bool,
    /// Notify about miscellaneous news (default true).
    pub notify_misc: bool,
    /// One-time 2.0.0 migration marker (default false).
    pub pointer_default: bool,
    /// Rate control mode: vbr or cbr (default vbr).
    pub rate_control: String,
    /// Encoder name, non-empty (default h264_nvenc).
    pub encoder: String,
    /// Encoder preset, non-empty (default p4).
    pub preset: String,
    /// Capture backend: auto, native, ffmpeg, ddagrab or gdigrab (default auto).
    pub backend: String,
    /// Selected capture GPU as `<adapter>|<gpu name>`; empty means automatic.
    pub capture_gpu: String,
    /// Virtual display position: right, left, above, below or custom (default right).
    pub position: String,
    /// Display mode: extend or mirror (default extend).
    pub mode: String,
    /// Virtual display off mode: deep or desk (default deep).
    pub vdd_off_mode: String,
    /// Close button action: ask, tray or quit (default ask).
    pub close_action: String,
    /// UI language: auto, zh or en (default auto).
    pub language: String,
    /// UI theme: auto, light or dark (default auto).
    pub theme: String,
    /// Whether the log keeps diagnostic detail (pointer shapes, internal
    /// trace lines) in addition to the concise 2.x-style output (default
    /// false: concise log).
    pub log_verbose: bool,
    /// Preferred link: usb or wifi (default usb).
    pub link: String,
    /// Wireless video TCP port (1024..=65535, default 27183).
    pub host_port: u16,
    /// Wireless touch TCP port (1024..=65535, default 27184).
    pub touch_port: u16,
    /// LAN discovery UDP port (1024..=65535, default 27185).
    pub lan_port: u16,
    /// Saved window geometry string (default empty).
    pub window: String,
    /// Custom resolution marker (default empty).
    pub custom_res: String,
    /// Version of the privacy notice the user accepted (default empty).
    pub privacy_accepted: String,
    /// Custom update download directory (default empty).
    pub update_dir: String,
    /// Version tag already offered by the update check (default empty).
    pub update_offered: String,
    /// Auto-start sync marker (default empty).
    pub auto_extra: String,
    /// Unknown or forward-compatible keys preserved from disk, verbatim.
    pub extra: BTreeMap<String, Value>,
}

impl Settings {
    /// Build the default settings for schema v1.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            width: 1920,
            height: 1080,
            hz: 60,
            fps: 60,
            bitrate_mbps: 40,
            quality: 20,
            auto_stream_wait: 60,
            pos_x: 0,
            pos_y: 0,
            draw_mouse: true,
            install_apk: true,
            reinstall_apk: false,
            match_phone: true,
            touch: true,
            check_updates: true,
            check_prerelease: false,
            check_announcements: true,
            announce_notify: true,
            tray_on_close: true,
            autostart: false,
            delete_installer: true,
            animations: true,
            auto_stream: false,
            notify: true,
            notify_stream: true,
            notify_manual: false,
            notify_fail: true,
            notify_driver: true,
            notify_update: true,
            notify_apk: true,
            notify_misc: true,
            pointer_default: false,
            rate_control: "vbr".to_string(),
            encoder: "h264_nvenc".to_string(),
            preset: "p4".to_string(),
            backend: "auto".to_string(),
            capture_gpu: String::new(),
            position: "right".to_string(),
            mode: "extend".to_string(),
            vdd_off_mode: "deep".to_string(),
            close_action: "ask".to_string(),
            language: "auto".to_string(),
            theme: "auto".to_string(),
            log_verbose: false,
            link: "usb".to_string(),
            host_port: 27183,
            touch_port: 27184,
            lan_port: 27185,
            window: String::new(),
            custom_res: String::new(),
            privacy_accepted: String::new(),
            update_dir: String::new(),
            update_offered: String::new(),
            auto_extra: String::new(),
            extra: BTreeMap::new(),
        }
    }

    /// Serialize the settings into a JSON object containing all 55 known keys
    /// plus every unknown key from Settings::extra. Known fields override
    /// same-named entries in extra; object keys are sorted lexicographically.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        for (key, value) in &self.extra {
            map.insert(key.clone(), value.clone());
        }
        map.insert(
            "schema_version".to_string(),
            Value::from(self.schema_version),
        );
        map.insert("width".to_string(), Value::from(self.width));
        map.insert("height".to_string(), Value::from(self.height));
        map.insert("hz".to_string(), Value::from(self.hz));
        map.insert("fps".to_string(), Value::from(self.fps));
        map.insert("bitrate_mbps".to_string(), Value::from(self.bitrate_mbps));
        map.insert("quality".to_string(), Value::from(self.quality));
        map.insert(
            "auto_stream_wait".to_string(),
            Value::from(self.auto_stream_wait),
        );
        map.insert("pos_x".to_string(), Value::from(self.pos_x));
        map.insert("pos_y".to_string(), Value::from(self.pos_y));
        map.insert("draw_mouse".to_string(), Value::Bool(self.draw_mouse));
        map.insert("install_apk".to_string(), Value::Bool(self.install_apk));
        map.insert("reinstall_apk".to_string(), Value::Bool(self.reinstall_apk));
        map.insert("match_phone".to_string(), Value::Bool(self.match_phone));
        map.insert("touch".to_string(), Value::Bool(self.touch));
        map.insert("check_updates".to_string(), Value::Bool(self.check_updates));
        map.insert(
            "check_prerelease".to_string(),
            Value::Bool(self.check_prerelease),
        );
        map.insert(
            "check_announcements".to_string(),
            Value::Bool(self.check_announcements),
        );
        map.insert(
            "announce_notify".to_string(),
            Value::Bool(self.announce_notify),
        );
        map.insert("tray_on_close".to_string(), Value::Bool(self.tray_on_close));
        map.insert("autostart".to_string(), Value::Bool(self.autostart));
        map.insert(
            "delete_installer".to_string(),
            Value::Bool(self.delete_installer),
        );
        map.insert("animations".to_string(), Value::Bool(self.animations));
        map.insert("auto_stream".to_string(), Value::Bool(self.auto_stream));
        map.insert("notify".to_string(), Value::Bool(self.notify));
        map.insert("notify_stream".to_string(), Value::Bool(self.notify_stream));
        map.insert("notify_manual".to_string(), Value::Bool(self.notify_manual));
        map.insert("notify_fail".to_string(), Value::Bool(self.notify_fail));
        map.insert("notify_driver".to_string(), Value::Bool(self.notify_driver));
        map.insert("notify_update".to_string(), Value::Bool(self.notify_update));
        map.insert("notify_apk".to_string(), Value::Bool(self.notify_apk));
        map.insert("notify_misc".to_string(), Value::Bool(self.notify_misc));
        map.insert(
            "pointer_default".to_string(),
            Value::Bool(self.pointer_default),
        );
        map.insert(
            "rate_control".to_string(),
            Value::String(self.rate_control.clone()),
        );
        map.insert("encoder".to_string(), Value::String(self.encoder.clone()));
        map.insert("preset".to_string(), Value::String(self.preset.clone()));
        map.insert("backend".to_string(), Value::String(self.backend.clone()));
        map.insert(
            "capture_gpu".to_string(),
            Value::String(self.capture_gpu.clone()),
        );
        map.insert("position".to_string(), Value::String(self.position.clone()));
        map.insert("mode".to_string(), Value::String(self.mode.clone()));
        map.insert(
            "vdd_off_mode".to_string(),
            Value::String(self.vdd_off_mode.clone()),
        );
        map.insert(
            "close_action".to_string(),
            Value::String(self.close_action.clone()),
        );
        map.insert("language".to_string(), Value::String(self.language.clone()));
        map.insert("theme".to_string(), Value::String(self.theme.clone()));
        map.insert("log_verbose".to_string(), Value::Bool(self.log_verbose));
        map.insert("link".to_string(), Value::String(self.link.clone()));
        map.insert("host_port".to_string(), Value::from(self.host_port));
        map.insert("touch_port".to_string(), Value::from(self.touch_port));
        map.insert("lan_port".to_string(), Value::from(self.lan_port));
        map.insert("window".to_string(), Value::String(self.window.clone()));
        map.insert(
            "custom_res".to_string(),
            Value::String(self.custom_res.clone()),
        );
        map.insert(
            "privacy_accepted".to_string(),
            Value::String(self.privacy_accepted.clone()),
        );
        map.insert(
            "update_dir".to_string(),
            Value::String(self.update_dir.clone()),
        );
        map.insert(
            "update_offered".to_string(),
            Value::String(self.update_offered.clone()),
        );
        map.insert(
            "auto_extra".to_string(),
            Value::String(self.auto_extra.clone()),
        );
        Value::Object(map)
    }

    /// Render the canonical settings JSON: UTF-8 without BOM, LF line endings,
    /// two-space indentation, keys in lexicographical order, non-ASCII
    /// characters and forward slashes verbatim, and no trailing newline. This is
    /// byte-compatible with the old Python
    /// json.dump(ensure_ascii=False, indent=2, sort_keys=True).
    #[must_use]
    pub fn to_canonical_json(&self) -> String {
        serde_json::to_string_pretty(&self.to_value()).unwrap_or_else(|_| "{}".to_string())
    }

    /// Whether notifications are enabled for kind: the master notify switch
    /// must be on and the matching notify_* switch must be on as well.
    #[must_use]
    pub fn notify_enabled(&self, kind: NotifyKind) -> bool {
        if !self.notify {
            return false;
        }
        match kind {
            NotifyKind::Stream => self.notify_stream,
            NotifyKind::Manual => self.notify_manual,
            NotifyKind::Fail => self.notify_fail,
            NotifyKind::Driver => self.notify_driver,
            NotifyKind::Update => self.notify_update,
            NotifyKind::Apk => self.notify_apk,
            NotifyKind::Misc => self.notify_misc,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::defaults()
    }
}

/// Where the settings returned by load_settings came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSource {
    /// No settings file exists; defaults were returned without creating a file.
    Missing,
    /// Settings were read from the main settings file.
    File,
    /// The main file was unusable and settings were restored from the .bak backup.
    Backup,
    /// The main file (and any backup) was unusable; defaults were returned.
    CorruptFallback,
}

/// Machine-readable category of a SettingsIssue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueCode {
    /// A legacy document (no schema_version or version 0) was migrated to schema v1 in memory.
    LegacyMigrated,
    /// A value had the wrong JSON type and fell back to the field default.
    TypeFallback,
    /// A value was out of range or not an allowed enum member and fell back to the field default.
    RangeFallback,
    /// An unknown or session-only key was preserved in Settings::extra.
    UnknownKeyPreserved,
    /// A corrupt settings file was copied to a settings.json.corrupt-<unix_ms> quarantine file.
    CorruptQuarantined,
    /// A usable .bak backup was restored after the main file was found corrupt.
    BackupRestored,
    /// A .bak backup existed but could not be used; it was left untouched.
    BackupRejected,
    /// The one-time legacy pointer_default migration forced draw_mouse = true.
    PointerDefaultMigrated,
    /// The document uses a newer schema version than this build and is read-only.
    HigherSchemaReadOnly,
}

/// A non-fatal problem found while loading, parsing or migrating settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsIssue {
    /// Machine-readable category of the issue.
    pub code: IssueCode,
    /// Settings key the issue relates to, if any.
    pub key: Option<String>,
    /// Human-readable explanation including the fallback that was applied.
    pub message: String,
}

impl SettingsIssue {
    /// Create an issue with the given code, optional key and message.
    pub fn new(
        code: IssueCode,
        key: impl Into<Option<String>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            key: key.into(),
            message: message.into(),
        }
    }
}

/// Result of load_settings.
#[derive(Debug, Clone)]
pub struct LoadOutcome {
    /// Parsed settings (defaults when the file was missing or unusable).
    pub settings: Settings,
    /// Where the settings came from.
    pub source: SettingsSource,
    /// Non-fatal issues encountered while loading or parsing.
    pub issues: Vec<SettingsIssue>,
    /// True when the document declares a schema version newer than supported.
    pub read_only: bool,
    /// Path of the settings file that was loaded (or attempted).
    pub active_path: PathBuf,
    /// Path of the quarantine copy created for a corrupt file, if any.
    pub corrupt_copy: Option<PathBuf>,
}

/// Result of a successful save_settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// Path of the settings file that was written.
    pub path: PathBuf,
    /// Path of the .bak backup written from the previous valid main file.
    pub backup_path: Option<PathBuf>,
    /// Number of canonical JSON bytes written to the main file.
    pub bytes_written: usize,
}

/// Result of migrate_legacy_settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyMigrationOutcome {
    /// Path of the legacy settings file that was read.
    pub legacy_path: PathBuf,
    /// Path of the schema v1 settings file that was created.
    pub target_path: PathBuf,
    /// True when the legacy file was migrated and written to the target path.
    pub migrated: bool,
    /// Human-readable reason when migration was skipped.
    pub skipped_reason: Option<String>,
    /// Issues produced while parsing and migrating the legacy document.
    pub issues: Vec<SettingsIssue>,
}

/// Result of parse_settings_value.
#[derive(Debug, Clone)]
pub struct SettingsParse {
    /// Parsed settings.
    pub settings: Settings,
    /// Non-fatal issues produced while parsing and normalizing values.
    pub issues: Vec<SettingsIssue>,
    /// True when the document declares a schema version newer than supported.
    pub read_only: bool,
}

/// Per-path lock registry serializing load/save/migration on the same file.
type PathLockMap = HashMap<PathBuf, Arc<Mutex<()>>>;

static PATH_LOCKS: OnceLock<Mutex<PathLockMap>> = OnceLock::new();

/// Counter used to make temporary file names unique within this process.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParseMode {
    Legacy,
    V1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SchemaDisposition {
    Legacy,
    V1,
    Higher(u32),
}

/// Normalize a path lexically (absolute, no `.` or `..`, lowercase on Windows)
/// so the per-path lock is stable before and after the file exists.
fn path_lock_key(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::Normal(part) => normalized.push(part),
        }
    }
    if cfg!(windows) {
        PathBuf::from(normalized.to_string_lossy().to_lowercase())
    } else {
        normalized
    }
}

fn path_lock(path: &Path) -> Arc<Mutex<()>> {
    let key = path_lock_key(path);
    let registry = PATH_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn push_type_fallback(
    issues: &mut Vec<SettingsIssue>,
    key: &str,
    expected: &str,
    found: &Value,
    default: &str,
) {
    issues.push(SettingsIssue::new(
        IssueCode::TypeFallback,
        Some(key.to_string()),
        format!("{key}: expected {expected}, found {found}; using default {default}"),
    ));
}

fn push_range_fallback(
    issues: &mut Vec<SettingsIssue>,
    key: &str,
    found: &str,
    expected: &str,
    default: &str,
) {
    issues.push(SettingsIssue::new(
        IssueCode::RangeFallback,
        Some(key.to_string()),
        format!("{key}: value {found} is not {expected}; using default {default}"),
    ));
}

fn parse_bool_field(
    key: &str,
    value: Option<&Value>,
    mode: ParseMode,
    default: bool,
    issues: &mut Vec<SettingsIssue>,
) -> bool {
    let Some(value) = value else {
        return default;
    };
    let fallback = default.to_string();
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) if mode == ParseMode::Legacy => {
            if let Some(int) = number.as_i64() {
                if int == 0 {
                    return false;
                }
                if int == 1 {
                    return true;
                }
            }
            push_type_fallback(issues, key, "a boolean or 0/1", value, &fallback);
            default
        }
        Value::String(text) if mode == ParseMode::Legacy => {
            match text.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => {
                    push_type_fallback(
                        issues,
                        key,
                        "a boolean or true/false/1/0",
                        value,
                        &fallback,
                    );
                    default
                }
            }
        }
        _ => {
            push_type_fallback(issues, key, "a boolean", value, &fallback);
            default
        }
    }
}

fn parse_int_field(
    key: &str,
    value: Option<&Value>,
    mode: ParseMode,
    default: i64,
    min: i64,
    max: i64,
    issues: &mut Vec<SettingsIssue>,
) -> i64 {
    let Some(value) = value else {
        return default;
    };
    let fallback = default.to_string();
    let expected_range = format!("in range {min}..={max}");
    let parsed = match value {
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                int
            } else if number.is_u64() {
                let found = number.to_string();
                push_range_fallback(issues, key, &found, &expected_range, &fallback);
                return default;
            } else if mode == ParseMode::Legacy {
                match number.as_f64() {
                    Some(float)
                        if float.is_finite()
                            && float.fract() == 0.0
                            && float.abs() <= 9_007_199_254_740_992.0 =>
                    {
                        float as i64
                    }
                    _ => {
                        push_type_fallback(issues, key, "an integer", value, &fallback);
                        return default;
                    }
                }
            } else {
                push_type_fallback(issues, key, "an integer", value, &fallback);
                return default;
            }
        }
        Value::String(text) if mode == ParseMode::Legacy => match text.trim().parse::<i64>() {
            Ok(int) => int,
            Err(_) => {
                push_type_fallback(issues, key, "an integer", value, &fallback);
                return default;
            }
        },
        _ => {
            push_type_fallback(issues, key, "an integer", value, &fallback);
            return default;
        }
    };
    if parsed < min || parsed > max {
        push_range_fallback(issues, key, &parsed.to_string(), &expected_range, &fallback);
        return default;
    }
    parsed
}

fn parse_enum_field(
    key: &str,
    value: Option<&Value>,
    default: &str,
    allowed: &[&str],
    aliases: &[(&str, &str)],
    issues: &mut Vec<SettingsIssue>,
) -> String {
    let Some(value) = value else {
        return default.to_string();
    };
    let Value::String(text) = value else {
        push_type_fallback(issues, key, "a string", value, default);
        return default.to_string();
    };
    let lowered = text.trim().to_ascii_lowercase();
    let normalized = aliases
        .iter()
        .find(|(alias, _)| *alias == lowered)
        .map_or(lowered.as_str(), |(_, target)| *target);
    if allowed.contains(&normalized) {
        normalized.to_string()
    } else {
        let expected = format!("one of {}", allowed.join(", "));
        push_range_fallback(issues, key, text, &expected, default);
        default.to_string()
    }
}

fn parse_nonempty_string_field(
    key: &str,
    value: Option<&Value>,
    default: &str,
    issues: &mut Vec<SettingsIssue>,
) -> String {
    let Some(value) = value else {
        return default.to_string();
    };
    let Value::String(text) = value else {
        push_type_fallback(issues, key, "a string", value, default);
        return default.to_string();
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        push_range_fallback(issues, key, text, "a non-empty string", default);
        default.to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_plain_string_field(
    key: &str,
    value: Option<&Value>,
    default: &str,
    issues: &mut Vec<SettingsIssue>,
) -> String {
    let Some(value) = value else {
        return default.to_string();
    };
    let Value::String(text) = value else {
        push_type_fallback(issues, key, "a string", value, default);
        return default.to_string();
    };
    text.clone()
}

fn parse_schema_version(map: &Map<String, Value>) -> Result<SchemaDisposition> {
    let Some(raw) = map.get("schema_version") else {
        return Ok(SchemaDisposition::Legacy);
    };
    let Value::Number(number) = raw else {
        return Err(DxError::invalid(format!(
            "schema_version must be a non-negative integer, found {raw}"
        )));
    };
    if number.is_f64() {
        return Err(DxError::invalid(format!(
            "schema_version must be an integer, found {number}"
        )));
    }
    if let Some(found) = number.as_i64() {
        if found < 0 {
            return Err(DxError::invalid(format!(
                "schema_version must not be negative, found {found}"
            )));
        }
        return Ok(disposition_from_u64(found as u64));
    }
    if let Some(found) = number.as_u64() {
        return Ok(disposition_from_u64(found));
    }
    Err(DxError::invalid(format!(
        "schema_version is not a supported integer: {raw}"
    )))
}

fn disposition_from_u64(found: u64) -> SchemaDisposition {
    let saturated = u32::try_from(found).unwrap_or(u32::MAX);
    match saturated {
        0 => SchemaDisposition::Legacy,
        1 => SchemaDisposition::V1,
        other => SchemaDisposition::Higher(other),
    }
}

/// Parse a settings JSON value without touching the filesystem.
///
/// Returns Err when the root is not a JSON object or schema_version has an
/// invalid shape (negative, non-integer, string and so on). Type, range and
/// enum problems inside the document are non-fatal: the affected field falls
/// back to its default and a SettingsIssue is reported.
pub fn parse_settings_value(value: &Value) -> Result<SettingsParse> {
    let Value::Object(map) = value else {
        return Err(DxError::invalid(format!(
            "settings JSON root must be an object, found {}",
            json_kind(value)
        )));
    };
    let disposition = parse_schema_version(map)?;
    let (mode, read_only, schema_version) = match disposition {
        SchemaDisposition::Legacy => (ParseMode::Legacy, false, SCHEMA_VERSION),
        SchemaDisposition::V1 => (ParseMode::V1, false, SCHEMA_VERSION),
        SchemaDisposition::Higher(found) => (ParseMode::V1, true, found),
    };
    let mut issues = Vec::new();
    match disposition {
        SchemaDisposition::Legacy => {
            issues.push(SettingsIssue::new(
                IssueCode::LegacyMigrated,
                None,
                "settings document without schema_version (or with version 0) was migrated to schema v1 in memory",
            ));
        }
        SchemaDisposition::Higher(found) => {
            issues.push(SettingsIssue::new(
                IssueCode::HigherSchemaReadOnly,
                Some("schema_version".to_string()),
                format!("settings schema version {found} is newer than supported version {SCHEMA_VERSION}; the file is opened read-only"),
            ));
        }
        SchemaDisposition::V1 => {}
    }
    let mut settings = Settings::defaults();
    settings.schema_version = schema_version;
    let mut unknown_keys = Vec::new();
    for key in map.keys() {
        if !KNOWN_KEYS.contains(&key.as_str()) {
            unknown_keys.push(key.clone());
        }
    }
    let get = |key: &str| map.get(key);
    settings.width =
        parse_int_field("width", get("width"), mode, 1920, 160, 16_384, &mut issues) as u32;
    settings.height = parse_int_field(
        "height",
        get("height"),
        mode,
        1080,
        160,
        16_384,
        &mut issues,
    ) as u32;
    settings.hz = parse_int_field("hz", get("hz"), mode, 60, 1, 1_000, &mut issues) as u32;
    settings.fps = parse_int_field("fps", get("fps"), mode, 60, 1, 1_000, &mut issues) as u32;
    settings.bitrate_mbps = parse_int_field(
        "bitrate_mbps",
        get("bitrate_mbps"),
        mode,
        40,
        1,
        1_000,
        &mut issues,
    ) as u32;
    settings.quality =
        parse_int_field("quality", get("quality"), mode, 20, 0, 51, &mut issues) as u32;
    settings.auto_stream_wait = parse_int_field(
        "auto_stream_wait",
        get("auto_stream_wait"),
        mode,
        60,
        0,
        86_400,
        &mut issues,
    ) as u32;
    settings.pos_x =
        parse_int_field("pos_x", get("pos_x"), mode, 0, -32_768, 32_767, &mut issues) as i32;
    settings.pos_y =
        parse_int_field("pos_y", get("pos_y"), mode, 0, -32_768, 32_767, &mut issues) as i32;
    settings.draw_mouse =
        parse_bool_field("draw_mouse", get("draw_mouse"), mode, true, &mut issues);
    settings.install_apk =
        parse_bool_field("install_apk", get("install_apk"), mode, true, &mut issues);
    settings.reinstall_apk = parse_bool_field(
        "reinstall_apk",
        get("reinstall_apk"),
        mode,
        false,
        &mut issues,
    );
    settings.match_phone =
        parse_bool_field("match_phone", get("match_phone"), mode, true, &mut issues);
    settings.touch = parse_bool_field("touch", get("touch"), mode, true, &mut issues);
    settings.check_updates = parse_bool_field(
        "check_updates",
        get("check_updates"),
        mode,
        true,
        &mut issues,
    );
    settings.check_prerelease = parse_bool_field(
        "check_prerelease",
        get("check_prerelease"),
        mode,
        false,
        &mut issues,
    );
    settings.check_announcements = parse_bool_field(
        "check_announcements",
        get("check_announcements"),
        mode,
        true,
        &mut issues,
    );
    settings.announce_notify = parse_bool_field(
        "announce_notify",
        get("announce_notify"),
        mode,
        true,
        &mut issues,
    );
    settings.tray_on_close = parse_bool_field(
        "tray_on_close",
        get("tray_on_close"),
        mode,
        true,
        &mut issues,
    );
    settings.autostart = parse_bool_field("autostart", get("autostart"), mode, false, &mut issues);
    settings.delete_installer = parse_bool_field(
        "delete_installer",
        get("delete_installer"),
        mode,
        true,
        &mut issues,
    );
    settings.animations =
        parse_bool_field("animations", get("animations"), mode, true, &mut issues);
    settings.auto_stream =
        parse_bool_field("auto_stream", get("auto_stream"), mode, false, &mut issues);
    settings.notify = parse_bool_field("notify", get("notify"), mode, true, &mut issues);
    settings.notify_stream = parse_bool_field(
        "notify_stream",
        get("notify_stream"),
        mode,
        true,
        &mut issues,
    );
    settings.notify_manual = parse_bool_field(
        "notify_manual",
        get("notify_manual"),
        mode,
        false,
        &mut issues,
    );
    settings.notify_fail =
        parse_bool_field("notify_fail", get("notify_fail"), mode, true, &mut issues);
    settings.notify_driver = parse_bool_field(
        "notify_driver",
        get("notify_driver"),
        mode,
        true,
        &mut issues,
    );
    settings.notify_update = parse_bool_field(
        "notify_update",
        get("notify_update"),
        mode,
        true,
        &mut issues,
    );
    settings.notify_apk =
        parse_bool_field("notify_apk", get("notify_apk"), mode, true, &mut issues);
    settings.notify_misc =
        parse_bool_field("notify_misc", get("notify_misc"), mode, true, &mut issues);
    settings.pointer_default = parse_bool_field(
        "pointer_default",
        get("pointer_default"),
        mode,
        false,
        &mut issues,
    );
    settings.log_verbose =
        parse_bool_field("log_verbose", get("log_verbose"), mode, false, &mut issues);
    settings.link = parse_enum_field(
        "link",
        get("link"),
        "usb",
        &["usb", "wifi"],
        &[],
        &mut issues,
    );
    settings.host_port = parse_int_field(
        "host_port",
        get("host_port"),
        mode,
        27183,
        1024,
        65535,
        &mut issues,
    ) as u16;
    settings.touch_port = parse_int_field(
        "touch_port",
        get("touch_port"),
        mode,
        27184,
        1024,
        65535,
        &mut issues,
    ) as u16;
    settings.lan_port = parse_int_field(
        "lan_port",
        get("lan_port"),
        mode,
        27185,
        1024,
        65535,
        &mut issues,
    ) as u16;
    if settings.host_port == settings.touch_port
        || settings.host_port == settings.lan_port
        || settings.touch_port == settings.lan_port
    {
        settings.host_port = 27183;
        settings.touch_port = 27184;
        settings.lan_port = 27185;
        issues.push(SettingsIssue::new(
            IssueCode::RangeFallback,
            Some("host_port".to_string()),
            "the listen ports must be distinct; reset host_port, touch_port and lan_port to their defaults",
        ));
    }
    settings.rate_control = parse_enum_field(
        "rate_control",
        get("rate_control"),
        "vbr",
        &["vbr", "cbr"],
        &[],
        &mut issues,
    );
    settings.encoder =
        parse_nonempty_string_field("encoder", get("encoder"), "h264_nvenc", &mut issues);
    settings.preset = parse_nonempty_string_field("preset", get("preset"), "p4", &mut issues);
    settings.backend = parse_enum_field(
        "backend",
        get("backend"),
        "auto",
        &["auto", "native", "ffmpeg", "ddagrab", "gdigrab"],
        &[],
        &mut issues,
    );
    settings.capture_gpu =
        parse_plain_string_field("capture_gpu", get("capture_gpu"), "", &mut issues);
    settings.position = parse_enum_field(
        "position",
        get("position"),
        "right",
        &["right", "left", "above", "below", "custom"],
        &[],
        &mut issues,
    );
    settings.mode = parse_enum_field(
        "mode",
        get("mode"),
        "extend",
        &["extend", "mirror"],
        &[],
        &mut issues,
    );
    settings.vdd_off_mode = parse_enum_field(
        "vdd_off_mode",
        get("vdd_off_mode"),
        "deep",
        &["deep", "desk"],
        &[("desktop", "desk")],
        &mut issues,
    );
    settings.close_action = parse_enum_field(
        "close_action",
        get("close_action"),
        "ask",
        &["ask", "tray", "quit"],
        &[],
        &mut issues,
    );
    settings.language = parse_enum_field(
        "language",
        get("language"),
        "auto",
        &["auto", "zh", "en"],
        &[],
        &mut issues,
    );
    settings.theme = parse_enum_field(
        "theme",
        get("theme"),
        "auto",
        &["auto", "light", "dark"],
        &[],
        &mut issues,
    );
    settings.window = parse_plain_string_field("window", get("window"), "", &mut issues);
    settings.custom_res =
        parse_plain_string_field("custom_res", get("custom_res"), "", &mut issues);
    settings.privacy_accepted =
        parse_plain_string_field("privacy_accepted", get("privacy_accepted"), "", &mut issues);
    settings.update_dir =
        parse_plain_string_field("update_dir", get("update_dir"), "", &mut issues);
    settings.update_offered =
        parse_plain_string_field("update_offered", get("update_offered"), "", &mut issues);
    settings.auto_extra =
        parse_plain_string_field("auto_extra", get("auto_extra"), "", &mut issues);
    for key in unknown_keys {
        if let Some(unknown) = map.get(&key) {
            settings.extra.insert(key.clone(), unknown.clone());
            issues.push(SettingsIssue::new(
                IssueCode::UnknownKeyPreserved,
                Some(key.clone()),
                format!("unknown key {key} was preserved in Settings::extra"),
            ));
        }
    }
    if disposition == SchemaDisposition::Legacy && !settings.pointer_default {
        settings.draw_mouse = true;
        settings.pointer_default = true;
        issues.push(SettingsIssue::new(
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default".to_string()),
            "legacy pointer_default migration: draw_mouse was forced to true and pointer_default was set to true",
        ));
    }
    Ok(SettingsParse {
        settings,
        issues,
        read_only,
    })
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn sibling_backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map_or_else(
        || OsString::from("settings.json"),
        |name| name.to_os_string(),
    );
    name.push(".bak");
    path.with_file_name(name)
}

fn decode_json_bytes(bytes: &[u8]) -> std::result::Result<Value, String> {
    let bytes = bytes
        .strip_prefix(&[0xEFu8, 0xBB, 0xBF][..])
        .unwrap_or(bytes);
    let text = std::str::from_utf8(bytes)
        .map_err(|err| format!("settings file is not valid UTF-8: {err}"))?;
    serde_json::from_str::<Value>(text)
        .map_err(|err| format!("settings file is not valid JSON: {err}"))
}

fn parse_bytes(bytes: &[u8]) -> std::result::Result<SettingsParse, String> {
    let value = decode_json_bytes(bytes)?;
    parse_settings_value(&value).map_err(|err| err.to_string())
}

fn write_atomic(target: &Path, bytes: &[u8], context: &str) -> Result<()> {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| Path::new("."), |parent| parent);
    if let Err(err) = fs::create_dir_all(parent) {
        return Err(DxError::io(
            format!(
                "failed to create directory {} for {context} {}",
                parent.display(),
                target.display()
            ),
            err,
        ));
    }
    let mut temp_path = None;
    let mut last_error = None;
    for _ in 0..100 {
        let name = format!(
            ".settings-{}-{}-{}.tmp",
            std::process::id(),
            clock::now_unix_ms(),
            TEMP_COUNTER.fetch_add(1, Ordering::SeqCst)
        );
        let candidate = parent.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                let write_result = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file);
                if let Err(err) = write_result {
                    let _ = fs::remove_file(&candidate);
                    return Err(DxError::io(
                        format!("failed to write {context} {}", target.display()),
                        err,
                    ));
                }
                temp_path = Some(candidate);
                break;
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                last_error = Some(err);
            }
            Err(err) => {
                return Err(DxError::io(
                    format!(
                        "failed to create temporary file for {context} {}",
                        target.display()
                    ),
                    err,
                ));
            }
        }
    }
    let Some(temp) = temp_path else {
        return Err(DxError::io(
            format!(
                "failed to create a unique temporary file for {context} {}",
                target.display()
            ),
            last_error
                .unwrap_or_else(|| std::io::Error::other("too many temporary file collisions")),
        ));
    };
    if let Err(err) = fs::rename(&temp, target) {
        let _ = fs::remove_file(&temp);
        return Err(DxError::io(
            format!("failed to replace {context} {}", target.display()),
            err,
        ));
    }
    Ok(())
}

fn write_corrupt_copy(source: &Path, bytes: &[u8]) -> std::result::Result<PathBuf, String> {
    let parent = source
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| Path::new("."), |parent| parent);
    let base = source
        .file_name()
        .map_or_else(
            || OsString::from("settings.json"),
            |name| name.to_os_string(),
        )
        .to_string_lossy()
        .into_owned();
    let stamp = clock::now_unix_ms();
    for attempt in 0..1000u32 {
        let name = if attempt == 0 {
            format!("{base}.corrupt-{stamp}")
        } else {
            format!("{base}.corrupt-{stamp}-{attempt}")
        };
        let candidate = parent.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                let result = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file);
                if let Err(err) = result {
                    let _ = fs::remove_file(&candidate);
                    return Err(err.to_string());
                }
                return Ok(candidate);
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.to_string()),
        }
    }
    Err("too many existing corrupt quarantine files".to_string())
}

/// Load settings from path using the ADR-005 recovery rules.
///
/// A missing file returns defaults without creating anything. A corrupt file is
/// left untouched, its bytes are copied to a unique settings.json.corrupt-<ms>
/// file, and then a usable settings.json.bak is restored or defaults are
/// returned with explicit issues.
pub fn load_settings(path: impl AsRef<Path>) -> Result<LoadOutcome> {
    let path = path.as_ref();
    let lock = path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(LoadOutcome {
                settings: Settings::defaults(),
                source: SettingsSource::Missing,
                issues: Vec::new(),
                read_only: false,
                active_path: path.to_path_buf(),
                corrupt_copy: None,
            });
        }
        Err(err) => {
            return Err(DxError::io(
                format!("failed to read settings file {}", path.display()),
                err,
            ));
        }
    };
    match parse_bytes(&bytes) {
        Ok(parsed) => Ok(LoadOutcome {
            settings: parsed.settings,
            source: SettingsSource::File,
            issues: parsed.issues,
            read_only: parsed.read_only,
            active_path: path.to_path_buf(),
            corrupt_copy: None,
        }),
        Err(parse_error) => {
            let mut issues = Vec::new();
            let corrupt_copy = match write_corrupt_copy(path, &bytes) {
                Ok(copy) => {
                    issues.push(SettingsIssue::new(
                        IssueCode::CorruptQuarantined,
                        None,
                        format!(
                            "corrupt settings file {}: {parse_error}; original bytes copied to {}",
                            path.display(),
                            copy.display()
                        ),
                    ));
                    Some(copy)
                }
                Err(copy_error) => {
                    issues.push(SettingsIssue::new(
                        IssueCode::CorruptQuarantined,
                        None,
                        format!(
                            "corrupt settings file {}: {parse_error}; failed to create a quarantine copy: {copy_error}",
                            path.display()
                        ),
                    ));
                    None
                }
            };
            let backup = sibling_backup_path(path);
            match fs::read(&backup) {
                Ok(backup_bytes) => match parse_bytes(&backup_bytes) {
                    Ok(parsed) => {
                        issues.push(SettingsIssue::new(
                            IssueCode::BackupRestored,
                            None,
                            format!("settings restored from backup {}", backup.display()),
                        ));
                        issues.extend(parsed.issues);
                        Ok(LoadOutcome {
                            settings: parsed.settings,
                            source: SettingsSource::Backup,
                            issues,
                            read_only: parsed.read_only,
                            active_path: path.to_path_buf(),
                            corrupt_copy,
                        })
                    }
                    Err(backup_error) => {
                        issues.push(SettingsIssue::new(
                            IssueCode::BackupRejected,
                            None,
                            format!(
                                "backup {} could not be used: {backup_error}; the backup was left untouched; restore a valid settings.json from backup or repair the corrupt file",
                                backup.display()
                            ),
                        ));
                        Ok(LoadOutcome {
                            settings: Settings::defaults(),
                            source: SettingsSource::CorruptFallback,
                            issues,
                            read_only: false,
                            active_path: path.to_path_buf(),
                            corrupt_copy,
                        })
                    }
                },
                Err(err) if err.kind() == ErrorKind::NotFound => Ok(LoadOutcome {
                    settings: Settings::defaults(),
                    source: SettingsSource::CorruptFallback,
                    issues,
                    read_only: false,
                    active_path: path.to_path_buf(),
                    corrupt_copy,
                }),
                Err(err) => {
                    issues.push(SettingsIssue::new(
                        IssueCode::BackupRejected,
                        None,
                        format!(
                            "backup {} could not be read: {err}; the backup was left untouched; restore a valid settings.json from backup or repair the corrupt file",
                            backup.display()
                        ),
                    ));
                    Ok(LoadOutcome {
                        settings: Settings::defaults(),
                        source: SettingsSource::CorruptFallback,
                        issues,
                        read_only: false,
                        active_path: path.to_path_buf(),
                        corrupt_copy,
                    })
                }
            }
        }
    }
}

/// Save settings to path using an atomic replace.
///
/// Refuses to write documents whose schema_version is newer than supported
/// (DxError::ReadOnly) or not exactly SCHEMA_VERSION. Before replacing the main
/// file, a previous main file that parses as a JSON object is copied atomically
/// to settings.json.bak; a corrupt previous main file leaves any existing .bak
/// untouched. Concurrent saves and loads of the same normalized path are
/// serialized in-process.
pub fn save_settings(path: impl AsRef<Path>, settings: &Settings) -> Result<SaveOutcome> {
    let path = path.as_ref();
    if settings.schema_version > SCHEMA_VERSION {
        return Err(DxError::ReadOnly {
            path: path.to_path_buf(),
            found: u64::from(settings.schema_version),
            supported: SCHEMA_VERSION,
        });
    }
    if settings.schema_version != SCHEMA_VERSION {
        return Err(DxError::invalid(format!(
            "schema_version must be {SCHEMA_VERSION}, found {}",
            settings.schema_version
        )));
    }
    let lock = path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let canonical = settings.to_canonical_json();
    let bytes = canonical.as_bytes();
    let mut backup_path = None;
    if path.exists() {
        if let Ok(existing_bytes) = fs::read(path) {
            let is_object = decode_json_bytes(&existing_bytes)
                .map(|value| value.is_object())
                .unwrap_or(false);
            if is_object {
                let backup = sibling_backup_path(path);
                write_atomic(&backup, &existing_bytes, "settings backup")?;
                backup_path = Some(backup);
            }
        }
    }
    write_atomic(path, bytes, "settings file")?;
    Ok(SaveOutcome {
        path: path.to_path_buf(),
        backup_path,
        bytes_written: bytes.len(),
    })
}

/// Migrate a 2.4.9 legacy settings file into a schema v1 target file.
///
/// The legacy file is only read and is always preserved. When the target file
/// already exists the migration is skipped; when the legacy file is missing the
/// migration is skipped as well. A corrupt, non-object or unreadable legacy
/// file returns Err and never creates the target.
pub fn migrate_legacy_settings(
    legacy_path: &Path,
    target_path: &Path,
) -> Result<LegacyMigrationOutcome> {
    let lock = path_lock(target_path);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if target_path.exists() {
        return Ok(LegacyMigrationOutcome {
            legacy_path: legacy_path.to_path_buf(),
            target_path: target_path.to_path_buf(),
            migrated: false,
            skipped_reason: Some("target settings file already exists".to_string()),
            issues: Vec::new(),
        });
    }
    let bytes = match fs::read(legacy_path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(LegacyMigrationOutcome {
                legacy_path: legacy_path.to_path_buf(),
                target_path: target_path.to_path_buf(),
                migrated: false,
                skipped_reason: Some("legacy settings file not found".to_string()),
                issues: Vec::new(),
            });
        }
        Err(err) => {
            return Err(DxError::io(
                format!(
                    "failed to read legacy settings file {}",
                    legacy_path.display()
                ),
                err,
            ));
        }
    };
    let parsed = parse_bytes(&bytes).map_err(|parse_error| {
        DxError::invalid(format!(
            "legacy settings file {} is corrupt: {parse_error}",
            legacy_path.display()
        ))
    })?;
    if parsed.read_only {
        return Err(DxError::invalid(format!(
            "legacy settings file {} uses a schema version newer than supported version {SCHEMA_VERSION}",
            legacy_path.display()
        )));
    }
    let mut settings = parsed.settings;
    settings.schema_version = SCHEMA_VERSION;
    let mut issues = parsed.issues;
    if !issues
        .iter()
        .any(|issue| issue.code == IssueCode::LegacyMigrated)
    {
        issues.insert(
            0,
            SettingsIssue::new(
                IssueCode::LegacyMigrated,
                None,
                format!(
                    "legacy settings file {} was migrated to schema v1 at {}",
                    legacy_path.display(),
                    target_path.display()
                ),
            ),
        );
    }
    let canonical = settings.to_canonical_json();
    write_atomic(target_path, canonical.as_bytes(), "migrated settings file")?;
    Ok(LegacyMigrationOutcome {
        legacy_path: legacy_path.to_path_buf(),
        target_path: target_path.to_path_buf(),
        migrated: true,
        skipped_reason: None,
        issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::thread;

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let counter = TEST_DIR_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "dx-core-settings-{label}-{}-{}-{counter}",
                std::process::id(),
                clock::now_unix_ms()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test temp dir");
            Self { path }
        }

        fn join(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn fixture_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/settings-2.4.9.json")
    }

    fn fixture_value() -> Value {
        let text = fs::read_to_string(fixture_path()).expect("read fixture");
        serde_json::from_str(&text).expect("parse fixture")
    }

    fn fixture_bytes() -> Vec<u8> {
        fs::read(fixture_path()).expect("read fixture bytes")
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).expect("valid test json")
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).expect("write test file");
    }

    fn parse_ok(value: &Value) -> SettingsParse {
        parse_settings_value(value).expect("parse settings")
    }

    fn parse_text(text: &str) -> SettingsParse {
        parse_ok(&json(text))
    }

    fn has_issue(issues: &[SettingsIssue], code: IssueCode, key: Option<&str>) -> bool {
        issues
            .iter()
            .any(|issue| issue.code == code && issue.key.as_deref() == key)
    }

    fn issue_count(issues: &[SettingsIssue], code: IssueCode) -> usize {
        issues.iter().filter(|issue| issue.code == code).count()
    }

    fn normal_issues(issues: &[SettingsIssue]) -> Vec<&SettingsIssue> {
        issues
            .iter()
            .filter(|issue| issue.code != IssueCode::LegacyMigrated)
            .collect()
    }

    fn dir_entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    fn tmp_files(dir: &Path) -> Vec<String> {
        dir_entries(dir)
            .into_iter()
            .filter(|name| name.starts_with(".settings-") && name.ends_with(".tmp"))
            .collect()
    }

    #[test]
    fn defaults_have_all_49_keys_and_expected_values() {
        let settings = Settings::defaults();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.schema_version, SCHEMA_VERSION);
        assert_eq!(settings.schema_version, 1);
        assert_eq!(settings.width, 1920);
        assert_eq!(settings.height, 1080);
        assert_eq!(settings.hz, 60);
        assert_eq!(settings.fps, 60);
        assert_eq!(settings.bitrate_mbps, 40);
        assert_eq!(settings.quality, 20);
        assert_eq!(settings.auto_stream_wait, 60);
        assert_eq!(settings.pos_x, 0);
        assert_eq!(settings.pos_y, 0);
        assert!(settings.draw_mouse);
        assert!(settings.install_apk);
        assert!(!settings.reinstall_apk);
        assert!(settings.match_phone);
        assert!(settings.touch);
        assert!(settings.check_updates);
        assert!(!settings.check_prerelease);
        assert!(settings.check_announcements);
        assert!(settings.tray_on_close);
        assert!(!settings.autostart);
        assert!(settings.delete_installer);
        assert!(settings.animations);
        assert!(!settings.auto_stream);
        assert!(settings.notify);
        assert!(settings.notify_stream);
        assert!(!settings.notify_manual);
        assert!(settings.notify_fail);
        assert!(settings.notify_driver);
        assert!(settings.notify_update);
        assert!(settings.notify_apk);
        assert!(settings.notify_misc);
        assert!(!settings.pointer_default);
        assert_eq!(settings.rate_control, "vbr");
        assert_eq!(settings.encoder, "h264_nvenc");
        assert_eq!(settings.preset, "p4");
        assert_eq!(settings.backend, "auto");
        assert_eq!(settings.capture_gpu, "");
        assert_eq!(settings.position, "right");
        assert_eq!(settings.mode, "extend");
        assert_eq!(settings.vdd_off_mode, "deep");
        assert_eq!(settings.close_action, "ask");
        assert_eq!(settings.language, "auto");
        assert_eq!(settings.theme, "auto");
        assert!(!settings.log_verbose);
        assert_eq!(settings.window, "");
        assert_eq!(settings.custom_res, "");
        assert_eq!(settings.privacy_accepted, "");
        assert_eq!(settings.update_dir, "");
        assert_eq!(settings.update_offered, "");
        assert_eq!(settings.auto_extra, "");
        assert!(settings.extra.is_empty());

        let value = settings.to_value();
        let object = value.as_object().expect("object");
        assert_eq!(object.len(), 55);
        let keys: Vec<&str> = object.keys().map(String::as_str).collect();
        let mut expected: Vec<&str> = KNOWN_KEYS.to_vec();
        expected.sort_unstable();
        assert_eq!(keys, expected);
    }

    #[test]
    fn constants_match_contract() {
        assert_eq!(SCHEMA_VERSION, 1);
        assert_eq!(FROZEN_KEYS.len(), 44);
        assert_eq!(KNOWN_KEYS.len(), 55);
        assert_eq!(
            SESSION_ONLY_KEYS,
            ["spatial_aq", "gop", "monitor", "auto_launch"]
        );
        let mut frozen_sorted = FROZEN_KEYS.to_vec();
        frozen_sorted.sort_unstable();
        frozen_sorted.dedup();
        assert_eq!(frozen_sorted.len(), 44);
        for key in FROZEN_KEYS {
            assert!(KNOWN_KEYS.contains(&key), "missing frozen key {key}");
            assert!(!SESSION_ONLY_KEYS.contains(&key));
        }
        let mut known_sorted = KNOWN_KEYS.to_vec();
        known_sorted.sort_unstable();
        known_sorted.dedup();
        assert_eq!(known_sorted.len(), 55);
        for extra in [
            "schema_version",
            "theme",
            "auto_extra",
            "log_verbose",
            "capture_gpu",
        ] {
            assert!(KNOWN_KEYS.contains(&extra));
            assert!(!FROZEN_KEYS.contains(&extra));
        }
        for key in SESSION_ONLY_KEYS {
            assert!(!KNOWN_KEYS.contains(&key));
            assert!(!FROZEN_KEYS.contains(&key));
        }
    }

    #[test]
    fn to_value_merges_extra_and_known_fields_win() {
        let mut settings = Settings::defaults();
        settings.width = 1280;
        settings
            .extra
            .insert("zzz_future".to_string(), json(r#"{"nested": [1, 2, 3]}"#));
        settings.extra.insert("width".to_string(), Value::from(1));
        settings
            .extra
            .insert("aaa_future".to_string(), Value::String("保留".to_string()));
        let value = settings.to_value();
        let object = value.as_object().expect("object");
        assert_eq!(object.len(), 57);
        assert_eq!(object.get("width"), Some(&Value::from(1280)));
        assert_eq!(
            object.get("aaa_future"),
            Some(&Value::String("保留".to_string()))
        );
        assert_eq!(
            object.get("zzz_future"),
            Some(&json(r#"{"nested": [1, 2, 3]}"#))
        );
        let keys: Vec<&str> = object.keys().map(String::as_str).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
        assert_eq!(keys.first().copied(), Some("aaa_future"));
        assert_eq!(keys.last().copied(), Some("zzz_future"));
    }

    #[test]
    fn canonical_json_is_sorted_bomless_and_has_no_trailing_newline() {
        let mut settings = Settings::defaults();
        settings.theme = "dark".to_string();
        settings.auto_extra = "自动同步".to_string();
        settings.window = "1000x700+80+60".to_string();
        settings.update_dir = "C:/更新/目录".to_string();
        let canonical = settings.to_canonical_json();
        assert!(!canonical.as_bytes().starts_with(&[0xEFu8, 0xBB, 0xBF]));
        assert!(!canonical.ends_with('\n'));
        assert!(!canonical.contains('\r'));
        assert!(canonical.contains("\"auto_extra\": \"自动同步\""));
        assert!(canonical.contains("\"update_dir\": \"C:/更新/目录\""));
        assert!(!canonical.contains("\\u"));
        assert!(canonical.starts_with("{\n  \"animations\": true,"));
        let reparsed: Value = serde_json::from_str(&canonical).expect("canonical json");
        assert_eq!(reparsed, settings.to_value());
        let parsed = parse_ok(&reparsed);
        assert_eq!(parsed.settings, settings);
        assert_eq!(parsed.settings.to_canonical_json(), canonical);
    }
    #[test]
    fn fixture_loads_as_legacy_and_keeps_all_44_values() {
        let fixture = fixture_value();
        let fixture_object = fixture.as_object().expect("fixture object");
        assert_eq!(fixture_object.len(), 44);
        let parsed = parse_ok(&fixture);
        assert!(!parsed.read_only);
        let settings = &parsed.settings;
        assert_eq!(settings.schema_version, 1);
        assert_eq!(settings.theme, "auto");
        assert_eq!(settings.auto_extra, "");
        assert!(settings.extra.is_empty());
        assert!(!settings.draw_mouse);
        assert!(settings.pointer_default);
        assert_eq!(settings.width, 1920);
        assert_eq!(settings.height, 1200);
        assert_eq!(settings.hz, 90);
        assert_eq!(settings.fps, 30);
        assert_eq!(settings.bitrate_mbps, 12);
        assert_eq!(settings.quality, 26);
        assert_eq!(settings.auto_stream_wait, 90);
        assert_eq!(settings.pos_x, -120);
        assert_eq!(settings.pos_y, 45);
        let value = settings.to_value();
        let object = value.as_object().expect("object");
        assert_eq!(object.len(), 55);
        for (key, expected) in fixture_object {
            assert_eq!(object.get(key), Some(expected), "fixture key {key}");
        }
        assert_eq!(object.get("schema_version"), Some(&Value::from(1)));
        assert_eq!(
            object.get("theme"),
            Some(&Value::String("auto".to_string()))
        );
        assert_eq!(
            object.get("auto_extra"),
            Some(&Value::String(String::new()))
        );
        assert!(has_issue(&parsed.issues, IssueCode::LegacyMigrated, None));
        assert!(!has_issue(
            &parsed.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));
        assert!(normal_issues(&parsed.issues).is_empty());
    }

    #[test]
    fn fixture_saves_to_canonical_and_reloads_byte_stable() {
        let dir = TempDir::new("fixture-roundtrip");
        let path = dir.join("settings.json");
        let parsed = parse_ok(&fixture_value());
        write_file(&path, &fixture_bytes());
        let first = save_settings(&path, &parsed.settings).expect("save");
        let canonical = parsed.settings.to_canonical_json();
        assert_eq!(first.bytes_written, canonical.len());
        assert_eq!(fs::read_to_string(&path).expect("read main"), canonical);
        assert_eq!(first.backup_path, Some(dir.join("settings.json.bak")));
        assert_eq!(
            fs::read(dir.join("settings.json.bak")).expect("read backup"),
            fixture_bytes()
        );
        let loaded = load_settings(&path).expect("load");
        assert_eq!(loaded.source, SettingsSource::File);
        assert_eq!(loaded.settings, parsed.settings);
        assert!(loaded.issues.is_empty());
        assert!(!loaded.read_only);
        let second = save_settings(&path, &loaded.settings).expect("second save");
        assert_eq!(second.bytes_written, canonical.len());
        assert_eq!(fs::read_to_string(&path).expect("read main"), canonical);
        let reloaded = load_settings(&path).expect("reload");
        assert_eq!(reloaded.settings, loaded.settings);
        assert_eq!(reloaded.settings.to_canonical_json(), canonical);
        assert!(tmp_files(&dir.path).is_empty());
    }

    #[test]
    fn v1_rejects_loose_types_and_falls_back() {
        let parsed = parse_text(
            r#"{"schema_version": 1, "width": "120", "height": 90.0, "fps": true, "hz": "90", "quality": null, "bitrate_mbps": [40], "pointer_default": 0, "draw_mouse": "false", "touch": 1, "theme": null, "window": 5}"#,
        );
        let s = &parsed.settings;
        assert_eq!(s.width, 1920);
        assert_eq!(s.height, 1080);
        assert_eq!(s.fps, 60);
        assert_eq!(s.hz, 60);
        assert_eq!(s.quality, 20);
        assert_eq!(s.bitrate_mbps, 40);
        assert!(!s.pointer_default);
        assert!(s.draw_mouse);
        assert!(s.touch);
        assert_eq!(s.theme, "auto");
        assert_eq!(s.window, "");
        for key in [
            "width",
            "height",
            "fps",
            "hz",
            "quality",
            "bitrate_mbps",
            "pointer_default",
            "draw_mouse",
            "touch",
            "theme",
            "window",
        ] {
            assert!(
                has_issue(&parsed.issues, IssueCode::TypeFallback, Some(key)),
                "missing type issue for {key}"
            );
        }
        assert_eq!(issue_count(&parsed.issues, IssueCode::TypeFallback), 11);
        assert_eq!(issue_count(&parsed.issues, IssueCode::RangeFallback), 0);
        assert!(!parsed.read_only);
    }

    #[test]
    fn v1_bool_accepts_only_json_booleans() {
        let parsed = parse_text(
            r#"{"schema_version": 1, "draw_mouse": false, "install_apk": false, "touch": false, "notify": false, "pointer_default": false, "autostart": true}"#,
        );
        let s = &parsed.settings;
        assert!(!s.draw_mouse);
        assert!(!s.install_apk);
        assert!(!s.touch);
        assert!(!s.notify);
        assert!(!s.pointer_default);
        assert!(s.autostart);
        assert!(parsed.issues.is_empty());
    }

    #[test]
    fn v1_range_checks_fall_back_to_defaults() {
        let parsed = parse_text(
            r#"{"schema_version": 1, "width": 159, "height": 16385, "hz": 0, "fps": 1001, "bitrate_mbps": 1001, "quality": 52, "auto_stream_wait": 86401, "pos_x": -32769, "pos_y": 32768}"#,
        );
        let s = &parsed.settings;
        assert_eq!(
            (
                s.width,
                s.height,
                s.hz,
                s.fps,
                s.bitrate_mbps,
                s.quality,
                s.auto_stream_wait,
                s.pos_x,
                s.pos_y
            ),
            (1920, 1080, 60, 60, 40, 20, 60, 0, 0)
        );
        for key in [
            "width",
            "height",
            "hz",
            "fps",
            "bitrate_mbps",
            "quality",
            "auto_stream_wait",
            "pos_x",
            "pos_y",
        ] {
            assert!(
                has_issue(&parsed.issues, IssueCode::RangeFallback, Some(key)),
                "missing range issue for {key}"
            );
        }
        assert_eq!(issue_count(&parsed.issues, IssueCode::RangeFallback), 9);
        assert_eq!(issue_count(&parsed.issues, IssueCode::TypeFallback), 0);

        let boundary = parse_text(
            r#"{"schema_version": 1, "width": 160, "height": 16384, "hz": 1000, "fps": 1, "bitrate_mbps": 1000, "quality": 51, "auto_stream_wait": 86400, "pos_x": -32768, "pos_y": 32767}"#,
        );
        let b = &boundary.settings;
        assert_eq!(
            (
                b.width,
                b.height,
                b.hz,
                b.fps,
                b.bitrate_mbps,
                b.quality,
                b.auto_stream_wait,
                b.pos_x,
                b.pos_y
            ),
            (160, 16384, 1000, 1, 1000, 51, 86400, -32768, 32767)
        );
        assert!(boundary.issues.is_empty());

        let zeroes = parse_text(r#"{"schema_version": 1, "quality": 0, "auto_stream_wait": 0}"#);
        assert_eq!(zeroes.settings.quality, 0);
        assert_eq!(zeroes.settings.auto_stream_wait, 0);
        assert!(zeroes.issues.is_empty());
    }
    #[test]
    fn v1_enums_are_normalized_and_invalid_values_fall_back() {
        let parsed = parse_text(
            r#"{"schema_version": 1, "rate_control": " CBR ", "backend": "FFMPEG", "position": " Custom ", "mode": "mirror", "vdd_off_mode": "Desktop", "close_action": "Quit", "language": "ZH", "theme": " Dark ", "encoder": "  libx264  ", "preset": " P4 ", "window": "  keep  "}"#,
        );
        let s = &parsed.settings;
        assert_eq!(s.rate_control, "cbr");
        assert_eq!(s.backend, "ffmpeg");
        assert_eq!(s.position, "custom");
        assert_eq!(s.mode, "mirror");
        assert_eq!(s.vdd_off_mode, "desk");
        assert_eq!(s.close_action, "quit");
        assert_eq!(s.language, "zh");
        assert_eq!(s.theme, "dark");
        assert_eq!(s.encoder, "libx264");
        assert_eq!(s.preset, "P4");
        assert_eq!(s.window, "  keep  ");
        assert!(parsed.issues.is_empty());

        let invalid = parse_text(
            r#"{"schema_version": 1, "rate_control": "crf", "backend": "vulkan", "position": "middle", "mode": "duplicate", "vdd_off_mode": "off", "close_action": "minimize", "language": "fr", "theme": "blue", "encoder": "   ", "preset": ""}"#,
        );
        let s = &invalid.settings;
        assert_eq!(s.rate_control, "vbr");
        assert_eq!(s.backend, "auto");
        assert_eq!(s.position, "right");
        assert_eq!(s.mode, "extend");
        assert_eq!(s.vdd_off_mode, "deep");
        assert_eq!(s.close_action, "ask");
        assert_eq!(s.language, "auto");
        assert_eq!(s.theme, "auto");
        assert_eq!(s.encoder, "h264_nvenc");
        assert_eq!(s.preset, "p4");
        for key in [
            "rate_control",
            "backend",
            "position",
            "mode",
            "vdd_off_mode",
            "close_action",
            "language",
            "theme",
            "encoder",
            "preset",
        ] {
            assert!(
                has_issue(&invalid.issues, IssueCode::RangeFallback, Some(key)),
                "missing range issue for {key}"
            );
        }
        assert_eq!(issue_count(&invalid.issues, IssueCode::RangeFallback), 10);
        assert_eq!(issue_count(&invalid.issues, IssueCode::TypeFallback), 0);

        let wrong_type = parse_text(
            r#"{"schema_version": 1, "language": 5, "encoder": null, "preset": true, "window": 5}"#,
        );
        assert_eq!(wrong_type.settings.language, "auto");
        assert_eq!(wrong_type.settings.encoder, "h264_nvenc");
        assert_eq!(wrong_type.settings.preset, "p4");
        assert_eq!(wrong_type.settings.window, "");
        for key in ["language", "encoder", "preset", "window"] {
            assert!(
                has_issue(&wrong_type.issues, IssueCode::TypeFallback, Some(key)),
                "missing type issue for {key}"
            );
        }
    }

    #[test]
    fn v1_missing_keys_use_defaults_without_issues() {
        let parsed = parse_text(r#"{"schema_version": 1}"#);
        assert_eq!(parsed.settings, Settings::defaults());
        assert!(parsed.issues.is_empty());
        assert!(!parsed.read_only);
    }

    #[test]
    fn v1_unknown_keys_are_preserved_in_extra() {
        let parsed = parse_text(
            r#"{"schema_version": 1, "width": 1280, "future_flag": true, "future_nested": {"list": [1, 2, {"deep": "值"}], "n": 3.5}, "中文键": "中文值", "spatial_aq": true, "gop": 60, "monitor": 1, "auto_launch": false}"#,
        );
        let s = &parsed.settings;
        assert_eq!(s.width, 1280);
        assert!(!s.extra.contains_key("width"));
        assert_eq!(s.extra.len(), 7);
        assert_eq!(s.extra.get("future_flag"), Some(&Value::Bool(true)));
        assert_eq!(
            s.extra.get("future_nested"),
            Some(&json(r#"{"list": [1, 2, {"deep": "值"}], "n": 3.5}"#))
        );
        assert_eq!(
            s.extra.get("中文键"),
            Some(&Value::String("中文值".to_string()))
        );
        assert_eq!(s.extra.get("spatial_aq"), Some(&Value::Bool(true)));
        assert_eq!(s.extra.get("gop"), Some(&Value::from(60)));
        assert_eq!(s.extra.get("monitor"), Some(&Value::from(1)));
        assert_eq!(s.extra.get("auto_launch"), Some(&Value::Bool(false)));
        for key in [
            "future_flag",
            "future_nested",
            "中文键",
            "spatial_aq",
            "gop",
            "monitor",
            "auto_launch",
        ] {
            assert!(
                has_issue(&parsed.issues, IssueCode::UnknownKeyPreserved, Some(key)),
                "missing unknown issue for {key}"
            );
        }
        assert_eq!(
            issue_count(&parsed.issues, IssueCode::UnknownKeyPreserved),
            7
        );
        let round = parse_ok(&s.to_value());
        assert_eq!(round.settings, *s);
        assert!(normal_issues(&round.issues)
            .iter()
            .all(|issue| issue.code == IssueCode::UnknownKeyPreserved));
    }

    #[test]
    fn legacy_bool_mappings_are_tolerant_but_strict_about_truthiness() {
        let parsed = parse_text(
            r#"{"pointer_default": true, "draw_mouse": "TRUE", "touch": " false ", "install_apk": 1, "reinstall_apk": 0, "match_phone": "1", "notify": "0", "check_updates": 2, "animations": "no", "check_prerelease": "", "autostart": " ", "tray_on_close": null, "delete_installer": 1.0}"#,
        );
        let s = &parsed.settings;
        assert!(s.draw_mouse);
        assert!(!s.touch);
        assert!(s.install_apk);
        assert!(!s.reinstall_apk);
        assert!(s.match_phone);
        assert!(!s.notify);
        assert!(s.check_updates);
        assert!(s.animations);
        assert!(!s.check_prerelease);
        assert!(!s.autostart);
        assert!(s.tray_on_close);
        assert!(s.delete_installer);
        for key in [
            "check_updates",
            "animations",
            "check_prerelease",
            "autostart",
            "tray_on_close",
            "delete_installer",
        ] {
            assert!(
                has_issue(&parsed.issues, IssueCode::TypeFallback, Some(key)),
                "missing type issue for {key}"
            );
        }
        assert_eq!(issue_count(&parsed.issues, IssueCode::TypeFallback), 6);
        assert!(has_issue(&parsed.issues, IssueCode::LegacyMigrated, None));
        assert!(!has_issue(
            &parsed.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));
    }

    #[test]
    fn legacy_int_mappings_accept_integral_floats_and_numeric_strings() {
        let parsed = parse_text(
            r#"{"pointer_default": true, "width": 1280.0, "height": 1200.5, "hz": "90", "fps": " 30 ", "bitrate_mbps": "fast", "quality": true, "auto_stream_wait": 1000.0, "pos_x": -120, "pos_y": 99999}"#,
        );
        let s = &parsed.settings;
        assert_eq!(s.width, 1280);
        assert_eq!(s.height, 1080);
        assert_eq!(s.hz, 90);
        assert_eq!(s.fps, 30);
        assert_eq!(s.bitrate_mbps, 40);
        assert_eq!(s.quality, 20);
        assert_eq!(s.auto_stream_wait, 1000);
        assert_eq!(s.pos_x, -120);
        assert_eq!(s.pos_y, 0);
        assert!(has_issue(
            &parsed.issues,
            IssueCode::TypeFallback,
            Some("height")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::TypeFallback,
            Some("bitrate_mbps")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::TypeFallback,
            Some("quality")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::RangeFallback,
            Some("pos_y")
        ));
        assert_eq!(issue_count(&parsed.issues, IssueCode::TypeFallback), 3);
        assert_eq!(issue_count(&parsed.issues, IssueCode::RangeFallback), 1);
        assert!(has_issue(&parsed.issues, IssueCode::LegacyMigrated, None));
    }

    #[test]
    fn legacy_pointer_default_matrix_matches_freeze_checklist() {
        let a = parse_text(r#"{"draw_mouse": false, "width": 1280}"#);
        assert!(a.settings.draw_mouse);
        assert!(a.settings.pointer_default);
        assert_eq!(a.settings.width, 1280);
        assert!(has_issue(
            &a.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let b = parse_text(r#"{"draw_mouse": false, "pointer_default": false}"#);
        assert!(b.settings.draw_mouse);
        assert!(b.settings.pointer_default);
        assert!(has_issue(
            &b.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let c = parse_text(r#"{"draw_mouse": false, "pointer_default": true}"#);
        assert!(!c.settings.draw_mouse);
        assert!(c.settings.pointer_default);
        assert!(!has_issue(
            &c.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let d = parse_text(r#"{}"#);
        assert!(d.settings.draw_mouse);
        assert!(d.settings.pointer_default);
        assert!(has_issue(
            &d.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));
        assert!(has_issue(&d.issues, IssueCode::LegacyMigrated, None));

        let e = parse_text(r#"{"draw_mouse": true, "pointer_default": false}"#);
        assert!(e.settings.draw_mouse);
        assert!(e.settings.pointer_default);
        assert!(has_issue(
            &e.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let v1 =
            parse_text(r#"{"schema_version": 1, "draw_mouse": false, "pointer_default": false}"#);
        assert!(!v1.settings.draw_mouse);
        assert!(!v1.settings.pointer_default);
        assert!(!has_issue(
            &v1.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));
        assert!(!has_issue(&v1.issues, IssueCode::LegacyMigrated, None));
        assert!(v1.issues.is_empty());

        let v1_missing = parse_text(r#"{"schema_version": 1, "draw_mouse": false}"#);
        assert!(!v1_missing.settings.draw_mouse);
        assert!(!v1_missing.settings.pointer_default);
        assert!(v1_missing.issues.is_empty());
    }

    #[test]
    fn legacy_enums_and_strings_normalize_like_v1() {
        let parsed = parse_text(
            r#"{"pointer_default": true, "vdd_off_mode": "desktop", "backend": " DDAGRAB ", "language": "EN", "theme": "Light", "rate_control": "CBR", "mode": "MIRROR", "position": "Left", "close_action": "TRAY", "encoder": "  ", "preset": "", "window": 5, "custom_res": null, "privacy_accepted": "1", "update_offered": "2.4.8+2.4.8"}"#,
        );
        let s = &parsed.settings;
        assert_eq!(s.vdd_off_mode, "desk");
        assert_eq!(s.backend, "ddagrab");
        assert_eq!(s.language, "en");
        assert_eq!(s.theme, "light");
        assert_eq!(s.rate_control, "cbr");
        assert_eq!(s.mode, "mirror");
        assert_eq!(s.position, "left");
        assert_eq!(s.close_action, "tray");
        assert_eq!(s.encoder, "h264_nvenc");
        assert_eq!(s.preset, "p4");
        assert_eq!(s.window, "");
        assert_eq!(s.custom_res, "");
        assert_eq!(s.privacy_accepted, "1");
        assert_eq!(s.update_offered, "2.4.8+2.4.8");
        assert!(has_issue(
            &parsed.issues,
            IssueCode::RangeFallback,
            Some("encoder")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::RangeFallback,
            Some("preset")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::TypeFallback,
            Some("window")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::TypeFallback,
            Some("custom_res")
        ));

        let invalid = parse_text(
            r#"{"pointer_default": true, "vdd_off_mode": "turbo", "language": "fr", "theme": "neon"}"#,
        );
        assert_eq!(invalid.settings.vdd_off_mode, "deep");
        assert_eq!(invalid.settings.language, "auto");
        assert_eq!(invalid.settings.theme, "auto");
        assert_eq!(issue_count(&invalid.issues, IssueCode::RangeFallback), 3);
    }

    #[test]
    fn schema_version_zero_is_legacy_and_bad_shapes_are_errors() {
        let zero = parse_text(r#"{"schema_version": 0, "draw_mouse": false, "width": 1280}"#);
        assert!(!zero.read_only);
        assert_eq!(zero.settings.schema_version, 1);
        assert_eq!(zero.settings.width, 1280);
        assert!(zero.settings.draw_mouse);
        assert!(zero.settings.pointer_default);
        assert!(has_issue(&zero.issues, IssueCode::LegacyMigrated, None));
        assert!(has_issue(
            &zero.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let zero_with_flag =
            parse_text(r#"{"schema_version": 0, "draw_mouse": false, "pointer_default": true}"#);
        assert!(!zero_with_flag.settings.draw_mouse);
        assert!(zero_with_flag.settings.pointer_default);

        for bad in [
            r#"{"schema_version": -1}"#,
            r#"{"schema_version": 1.5}"#,
            r#"{"schema_version": 1.0}"#,
            r#"{"schema_version": "1"}"#,
            r#"{"schema_version": true}"#,
            r#"{"schema_version": null}"#,
            r#"{"schema_version": []}"#,
            r#"{"schema_version": {}}"#,
        ] {
            let err = parse_settings_value(&json(bad)).expect_err("bad schema_version must error");
            assert!(
                matches!(err, DxError::InvalidInput(_) | DxError::Json { .. }),
                "unexpected error for {bad}: {err}"
            );
        }
        for bad in ["[]", "\"text\"", "null", "123", "true"] {
            let err = parse_settings_value(&json(bad)).expect_err("non-object root must error");
            assert!(
                matches!(err, DxError::InvalidInput(_) | DxError::Json { .. }),
                "unexpected error for {bad}: {err}"
            );
        }
    }
    #[test]
    fn higher_schema_is_read_only_and_keeps_known_and_unknown_keys() {
        let parsed = parse_text(
            r#"{"schema_version": 2, "width": 1280, "draw_mouse": false, "pointer_default": false, "theme": "dark", "future": {"k": "v"}}"#,
        );
        assert!(parsed.read_only);
        assert_eq!(parsed.settings.schema_version, 2);
        assert_eq!(parsed.settings.width, 1280);
        assert!(!parsed.settings.draw_mouse);
        assert!(!parsed.settings.pointer_default);
        assert_eq!(parsed.settings.theme, "dark");
        assert_eq!(
            parsed.settings.extra.get("future"),
            Some(&json(r#"{"k": "v"}"#))
        );
        assert!(has_issue(
            &parsed.issues,
            IssueCode::HigherSchemaReadOnly,
            Some("schema_version")
        ));
        assert!(has_issue(
            &parsed.issues,
            IssueCode::UnknownKeyPreserved,
            Some("future")
        ));
        assert!(!has_issue(&parsed.issues, IssueCode::LegacyMigrated, None));
        assert!(!has_issue(
            &parsed.issues,
            IssueCode::PointerDefaultMigrated,
            Some("pointer_default")
        ));

        let strict = parse_text(
            r#"{"schema_version": 2, "width": "1280", "quality": 99, "draw_mouse": "false"}"#,
        );
        assert!(strict.read_only);
        assert_eq!(strict.settings.width, 1920);
        assert_eq!(strict.settings.quality, 20);
        assert!(strict.settings.draw_mouse);
        assert!(has_issue(
            &strict.issues,
            IssueCode::TypeFallback,
            Some("width")
        ));
        assert!(has_issue(
            &strict.issues,
            IssueCode::RangeFallback,
            Some("quality")
        ));
        assert!(has_issue(
            &strict.issues,
            IssueCode::TypeFallback,
            Some("draw_mouse")
        ));
    }

    #[test]
    fn missing_file_returns_defaults_without_creating_files() {
        let dir = TempDir::new("missing");
        let path = dir.join("settings.json");
        let outcome = load_settings(&path).expect("load missing");
        assert_eq!(outcome.source, SettingsSource::Missing);
        assert_eq!(outcome.settings, Settings::defaults());
        assert!(outcome.issues.is_empty());
        assert!(!outcome.read_only);
        assert_eq!(outcome.active_path, path);
        assert!(outcome.corrupt_copy.is_none());
        assert!(
            dir_entries(&dir.path).is_empty(),
            "missing load must not create files"
        );
    }

    #[test]
    fn corrupt_files_are_quarantined_untouched_and_fall_back() {
        let corpus: [&[u8]; 11] = [
            b"",
            b"{bad",
            b"[]",
            b"\"just a string\"",
            b"null",
            b"123",
            b"{\"width\": 1280",
            b"{\"width\": 1280,}",
            b"{\"schema_version\": -1}",
            b"{\"schema_version\": \"1\"}",
            b"\xFF\xFE\x00",
        ];
        for (index, bytes) in corpus.iter().enumerate() {
            let dir = TempDir::new("corrupt");
            let path = dir.join("settings.json");
            write_file(&path, bytes);
            let outcome = load_settings(&path).expect("load corrupt");
            assert_eq!(
                outcome.source,
                SettingsSource::CorruptFallback,
                "case {index}"
            );
            assert_eq!(outcome.settings, Settings::defaults(), "case {index}");
            assert!(!outcome.read_only, "case {index}");
            assert_eq!(outcome.active_path, path, "case {index}");
            assert_eq!(
                fs::read(&path).expect("original must remain"),
                *bytes,
                "case {index}"
            );
            let copy = outcome.corrupt_copy.as_ref().expect("corrupt copy");
            assert!(copy.exists(), "case {index}");
            assert_eq!(
                fs::read(copy).expect("corrupt copy bytes"),
                *bytes,
                "case {index}"
            );
            let name = copy
                .file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            assert!(
                name.starts_with("settings.json.corrupt-"),
                "case {index}: {name}"
            );
            assert!(
                has_issue(&outcome.issues, IssueCode::CorruptQuarantined, None),
                "case {index}"
            );
            let message = outcome
                .issues
                .iter()
                .find(|issue| issue.code == IssueCode::CorruptQuarantined)
                .expect("issue")
                .message
                .clone();
            assert!(
                message.contains(&copy.display().to_string()),
                "case {index}: {message}"
            );
            assert!(
                !has_issue(&outcome.issues, IssueCode::BackupRejected, None),
                "case {index}"
            );
            assert!(
                !has_issue(&outcome.issues, IssueCode::BackupRestored, None),
                "case {index}"
            );
        }
    }

    #[test]
    fn corrupt_main_restores_valid_backup() {
        let dir = TempDir::new("backup-restore");
        let path = dir.join("settings.json");
        let backup = dir.join("settings.json.bak");
        let backup_bytes = br#"{"schema_version": 1, "width": 1280, "draw_mouse": false, "pointer_default": false, "theme": "dark"}"#;
        write_file(&path, b"{broken");
        write_file(&backup, backup_bytes);
        let outcome = load_settings(&path).expect("load");
        assert_eq!(outcome.source, SettingsSource::Backup);
        assert_eq!(outcome.settings.width, 1280);
        assert!(!outcome.settings.draw_mouse);
        assert_eq!(outcome.settings.theme, "dark");
        assert!(!outcome.read_only);
        assert_eq!(outcome.active_path, path);
        assert_eq!(fs::read(&path).expect("main untouched"), b"{broken");
        assert_eq!(fs::read(&backup).expect("bak untouched"), backup_bytes);
        let issue_codes: Vec<IssueCode> = outcome.issues.iter().map(|issue| issue.code).collect();
        assert!(issue_codes.contains(&IssueCode::CorruptQuarantined));
        assert!(issue_codes.contains(&IssueCode::BackupRestored));
        assert_eq!(issue_count(&outcome.issues, IssueCode::BackupRestored), 1);
        let copy = outcome.corrupt_copy.expect("copy");
        assert_eq!(fs::read(copy).expect("copy bytes"), b"{broken");
    }

    #[test]
    fn corrupt_main_with_bad_backup_reports_backup_rejected() {
        let dir = TempDir::new("backup-bad");
        let path = dir.join("settings.json");
        let backup = dir.join("settings.json.bak");
        write_file(&path, b"{broken");
        write_file(&backup, b"not json at all");
        let outcome = load_settings(&path).expect("load");
        assert_eq!(outcome.source, SettingsSource::CorruptFallback);
        assert_eq!(outcome.settings, Settings::defaults());
        assert!(has_issue(
            &outcome.issues,
            IssueCode::CorruptQuarantined,
            None
        ));
        assert!(has_issue(&outcome.issues, IssueCode::BackupRejected, None));
        assert!(!has_issue(&outcome.issues, IssueCode::BackupRestored, None));
        assert_eq!(
            fs::read(&backup).expect("bad bak untouched"),
            b"not json at all"
        );
        let rejected = outcome
            .issues
            .iter()
            .find(|issue| issue.code == IssueCode::BackupRejected)
            .expect("issue");
        assert!(
            rejected.message.contains("settings.json.bak"),
            "{}",
            rejected.message
        );
        let copy = outcome.corrupt_copy.expect("copy");
        assert_eq!(fs::read(copy).expect("copy bytes"), b"{broken");

        let dir2 = TempDir::new("backup-bad-object");
        let path2 = dir2.join("settings.json");
        let backup2 = dir2.join("settings.json.bak");
        write_file(&path2, b"{broken");
        write_file(&backup2, b"[]");
        let outcome2 = load_settings(&path2).expect("load");
        assert_eq!(outcome2.source, SettingsSource::CorruptFallback);
        assert!(has_issue(&outcome2.issues, IssueCode::BackupRejected, None));
        assert_eq!(fs::read(&backup2).expect("bad bak untouched"), b"[]");
    }

    #[test]
    fn corrupt_quarantine_names_are_unique() {
        let dir = TempDir::new("unique-corrupt");
        let path = dir.join("settings.json");
        write_file(&path, b"{bad-one");
        let first = load_settings(&path)
            .expect("first")
            .corrupt_copy
            .expect("first copy");
        let second = load_settings(&path)
            .expect("second")
            .corrupt_copy
            .expect("second copy");
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).expect("first bytes"), b"{bad-one");
        assert_eq!(fs::read(&second).expect("second bytes"), b"{bad-one");
        let names = dir_entries(&dir.path);
        let corrupt_count = names
            .iter()
            .filter(|name| name.starts_with("settings.json.corrupt-"))
            .count();
        assert_eq!(corrupt_count, 2);
        assert_eq!(fs::read(&path).expect("main untouched"), b"{bad-one");
    }

    #[test]
    fn save_creates_parent_writes_backup_and_cleans_temp_files() {
        let dir = TempDir::new("save-sequence");
        let path = dir.join("nested").join("settings.json");
        let mut first = Settings::defaults();
        first.width = 1280;
        let outcome1 = save_settings(&path, &first).expect("first save");
        assert_eq!(outcome1.path, path);
        assert_eq!(outcome1.backup_path, None);
        let canonical1 = first.to_canonical_json();
        assert_eq!(outcome1.bytes_written, canonical1.len());
        assert_eq!(fs::read(&path).expect("main"), canonical1.as_bytes());
        assert!(tmp_files(path.parent().expect("parent")).is_empty());
        let loaded1 = load_settings(&path).expect("load1");
        assert_eq!(loaded1.source, SettingsSource::File);
        assert_eq!(loaded1.settings, first);
        assert!(loaded1.issues.is_empty());

        let mut second = first.clone();
        second.width = 1600;
        second.theme = "light".to_string();
        let outcome2 = save_settings(&path, &second).expect("second save");
        let backup = dir.join("nested").join("settings.json.bak");
        assert_eq!(outcome2.backup_path, Some(backup.clone()));
        assert_eq!(fs::read(&backup).expect("bak"), canonical1.as_bytes());
        let canonical2 = second.to_canonical_json();
        assert_eq!(outcome2.bytes_written, canonical2.len());
        assert_eq!(fs::read(&path).expect("main2"), canonical2.as_bytes());
        assert!(tmp_files(path.parent().expect("parent")).is_empty());
        assert_eq!(load_settings(&path).expect("load2").settings, second);
        let entries = dir_entries(path.parent().expect("parent"));
        assert!(
            entries.iter().all(|name| !name.ends_with(".tmp")),
            "{entries:?}"
        );
    }

    #[test]
    fn save_does_not_touch_existing_backup_when_main_is_corrupt() {
        let dir = TempDir::new("save-corrupt-main");
        let path = dir.join("settings.json");
        let backup = dir.join("settings.json.bak");
        let old_backup = br#"{"width": 1280}"#;
        write_file(&path, b"{broken main");
        write_file(&backup, old_backup);
        let mut settings = Settings::defaults();
        settings.width = 1600;
        let outcome = save_settings(&path, &settings).expect("save over corrupt");
        assert_eq!(outcome.backup_path, None);
        assert_eq!(fs::read(&backup).expect("old bak kept"), old_backup);
        assert_eq!(
            fs::read(&path).expect("new main"),
            settings.to_canonical_json().as_bytes()
        );
        assert!(tmp_files(&dir.path).is_empty());
        assert_eq!(load_settings(&path).expect("load").settings, settings);

        write_file(&path, b"[1, 2, 3]");
        let outcome2 = save_settings(&path, &settings).expect("save over non-object");
        assert_eq!(outcome2.backup_path, None);
        assert_eq!(fs::read(&backup).expect("old bak kept"), old_backup);
        assert_eq!(
            fs::read(&path).expect("new main"),
            settings.to_canonical_json().as_bytes()
        );
    }

    #[test]
    fn save_rejects_unsupported_and_non_v1_schema_versions() {
        let dir = TempDir::new("save-schema");
        let path = dir.join("settings.json");
        write_file(&path, b"original-bytes");
        for version in [2u32, 3, 99] {
            let mut settings = Settings::defaults();
            settings.schema_version = version;
            let err = save_settings(&path, &settings).expect_err("newer schema must fail");
            assert!(
                matches!(err, DxError::ReadOnly { found, supported, .. } if found == u64::from(version) && supported == SCHEMA_VERSION),
                "unexpected error: {err}"
            );
            assert_eq!(
                fs::read(&path).expect("original untouched"),
                b"original-bytes"
            );
            assert!(tmp_files(&dir.path).is_empty());
        }
        let mut zero = Settings::defaults();
        zero.schema_version = 0;
        let err = save_settings(&path, &zero).expect_err("schema 0 must fail");
        assert!(matches!(err, DxError::InvalidInput(_)));
        assert_eq!(
            fs::read(&path).expect("original untouched"),
            b"original-bytes"
        );
        assert!(tmp_files(&dir.path).is_empty());
    }

    #[test]
    fn saved_bytes_match_canonical_json_encoding() {
        let dir = TempDir::new("save-encoding");
        let path = dir.join("settings.json");
        let mut settings = Settings::defaults();
        settings.auto_extra = "更新".to_string();
        settings.window = "1000x700+80+60".to_string();
        settings.extra.insert(
            "z_extra".to_string(),
            Value::String("斜杠/保留".to_string()),
        );
        save_settings(&path, &settings).expect("save");
        let bytes = fs::read(&path).expect("read");
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_ne!(bytes.last(), Some(&b'\n'));
        assert!(!bytes.contains(&b'\r'));
        let text = String::from_utf8(bytes.clone()).expect("utf8");
        assert_eq!(text, settings.to_canonical_json());
        assert_eq!(text.as_bytes(), bytes.as_slice());
        assert!(text.contains("\"auto_extra\": \"更新\""));
        assert!(text.contains("\"z_extra\": \"斜杠/保留\""));
        assert!(!text.contains("\\/"));
    }
    #[test]
    fn concurrent_saves_and_loads_never_observe_partial_files() {
        let dir = TempDir::new("concurrent");
        let path = dir.join("settings.json");
        let mut initial = Settings::defaults();
        initial.width = 800;
        save_settings(&path, &initial).expect("initial save");
        let path = Arc::new(path);
        let barrier = Arc::new(Barrier::new(12));
        let mut handles = Vec::new();
        for worker in 0..8u32 {
            let path = Arc::clone(&path);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let mut settings = Settings::defaults();
                settings.width = 1000 + worker;
                settings.theme = if worker % 2 == 0 { "dark" } else { "light" }.to_string();
                barrier.wait();
                save_settings(path.as_ref(), &settings).expect("concurrent save");
            }));
        }
        for _ in 0..4 {
            let path = Arc::clone(&path);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                barrier.wait();
                for _ in 0..25 {
                    let outcome = load_settings(path.as_ref()).expect("concurrent load");
                    assert_eq!(outcome.source, SettingsSource::File);
                    assert!(outcome.issues.is_empty(), "{:?}", outcome.issues);
                    assert!(!outcome.read_only);
                    let width = outcome.settings.width;
                    assert!(
                        width == 800 || (1000..1008).contains(&width),
                        "unexpected width {width}"
                    );
                }
            }));
        }
        for handle in handles {
            handle.join().expect("thread join");
        }
        let outcome = load_settings(path.as_ref()).expect("final load");
        assert_eq!(outcome.source, SettingsSource::File);
        assert!(outcome.issues.is_empty(), "{:?}", outcome.issues);
        assert!(
            (1000..1008).contains(&outcome.settings.width),
            "unexpected final width {}",
            outcome.settings.width
        );
        assert!(
            tmp_files(&dir.path).is_empty(),
            "{:?}",
            tmp_files(&dir.path)
        );
        let backup = dir.join("settings.json.bak");
        assert!(backup.exists(), "backup should exist after multiple saves");
        let backup_value: Value =
            serde_json::from_slice(&fs::read(&backup).expect("read backup")).expect("backup json");
        assert!(backup_value.is_object());
    }

    #[test]
    fn migrate_legacy_settings_writes_target_and_preserves_legacy() {
        let dir = TempDir::new("migrate-ok");
        let legacy = dir.join("legacy.json");
        let target = dir.join("data").join("settings.json");
        let legacy_bytes = fixture_bytes();
        write_file(&legacy, &legacy_bytes);
        let outcome = migrate_legacy_settings(&legacy, &target).expect("migrate");
        assert!(outcome.migrated);
        assert_eq!(outcome.skipped_reason, None);
        assert_eq!(outcome.legacy_path, legacy);
        assert_eq!(outcome.target_path, target);
        assert!(has_issue(&outcome.issues, IssueCode::LegacyMigrated, None));
        assert_eq!(fs::read(&legacy).expect("legacy kept"), legacy_bytes);
        let target_bytes = fs::read(&target).expect("target bytes");
        let expected = parse_ok(&fixture_value()).settings;
        assert_eq!(target_bytes, expected.to_canonical_json().as_bytes());
        let loaded = load_settings(&target).expect("load target");
        assert_eq!(loaded.source, SettingsSource::File);
        assert_eq!(loaded.settings, expected);
        assert_eq!(loaded.settings.schema_version, 1);
        assert!(loaded.issues.is_empty());
        assert!(!dir.join("data").join("settings.json.bak").exists());
        assert!(tmp_files(&dir.join("data")).is_empty());
    }

    #[test]
    fn migrate_legacy_skips_existing_target_and_missing_legacy() {
        let dir = TempDir::new("migrate-skip");
        let legacy = dir.join("legacy.json");
        let target = dir.join("settings.json");
        write_file(&legacy, &fixture_bytes());
        write_file(&target, b"existing target");
        let outcome = migrate_legacy_settings(&legacy, &target).expect("skip existing");
        assert!(!outcome.migrated);
        assert_eq!(
            outcome.skipped_reason.as_deref(),
            Some("target settings file already exists")
        );
        assert!(outcome.issues.is_empty());
        assert_eq!(
            fs::read(&target).expect("target unchanged"),
            b"existing target"
        );
        assert_eq!(
            fs::read(&legacy).expect("legacy unchanged"),
            fixture_bytes()
        );

        let missing_legacy = dir.join("missing.json");
        let new_target = dir.join("new-target.json");
        let outcome = migrate_legacy_settings(&missing_legacy, &new_target).expect("skip missing");
        assert!(!outcome.migrated);
        assert_eq!(
            outcome.skipped_reason.as_deref(),
            Some("legacy settings file not found")
        );
        assert!(outcome.issues.is_empty());
        assert!(!new_target.exists());
    }

    #[test]
    fn migrate_legacy_rejects_corrupt_or_non_object_legacy_without_creating_target() {
        let dir = TempDir::new("migrate-bad");
        let corpus: [&[u8]; 4] = [b"{broken", b"[]", b"\"text\"", b"null"];
        for bytes in corpus {
            let legacy = dir.join("legacy.json");
            let target = dir.join("target.json");
            write_file(&legacy, bytes);
            let err =
                migrate_legacy_settings(&legacy, &target).expect_err("corrupt legacy must fail");
            assert!(
                matches!(
                    err,
                    DxError::InvalidInput(_) | DxError::Json { .. } | DxError::Io { .. }
                ),
                "unexpected error: {err}"
            );
            assert!(!target.exists(), "target must not be created for {bytes:?}");
            assert_eq!(fs::read(&legacy).expect("legacy kept"), bytes);
        }
        let legacy = dir.join("legacy-high.json");
        let target = dir.join("target-high.json");
        write_file(&legacy, br#"{"schema_version": 5}"#);
        let err = migrate_legacy_settings(&legacy, &target).expect_err("newer schema must fail");
        assert!(matches!(err, DxError::InvalidInput(_)));
        assert!(!target.exists());
    }

    #[test]
    fn notify_enabled_maps_all_seven_kinds_and_master_switch() {
        let defaults = Settings::defaults();
        assert!(defaults.notify);
        assert!(defaults.notify_enabled(NotifyKind::Stream));
        assert!(!defaults.notify_enabled(NotifyKind::Manual));
        assert!(defaults.notify_enabled(NotifyKind::Fail));
        assert!(defaults.notify_enabled(NotifyKind::Driver));
        assert!(defaults.notify_enabled(NotifyKind::Update));
        assert!(defaults.notify_enabled(NotifyKind::Apk));
        assert!(defaults.notify_enabled(NotifyKind::Misc));

        for kind in NotifyKind::ALL {
            let mut settings = Settings::defaults();
            settings.notify_stream = true;
            settings.notify_manual = true;
            settings.notify_fail = true;
            settings.notify_driver = true;
            settings.notify_update = true;
            settings.notify_apk = true;
            settings.notify_misc = true;
            assert!(settings.notify_enabled(kind));
            match kind {
                NotifyKind::Stream => settings.notify_stream = false,
                NotifyKind::Manual => settings.notify_manual = false,
                NotifyKind::Fail => settings.notify_fail = false,
                NotifyKind::Driver => settings.notify_driver = false,
                NotifyKind::Update => settings.notify_update = false,
                NotifyKind::Apk => settings.notify_apk = false,
                NotifyKind::Misc => settings.notify_misc = false,
            }
            for other in NotifyKind::ALL {
                assert_eq!(
                    settings.notify_enabled(other),
                    other != kind,
                    "kind {kind:?} affects {other:?}"
                );
            }
        }

        let mut all_on = Settings::defaults();
        all_on.notify_stream = true;
        all_on.notify_manual = true;
        all_on.notify_fail = true;
        all_on.notify_driver = true;
        all_on.notify_update = true;
        all_on.notify_apk = true;
        all_on.notify_misc = true;
        all_on.notify = false;
        for kind in NotifyKind::ALL {
            assert!(
                !all_on.notify_enabled(kind),
                "master off must silence {kind:?}"
            );
        }
    }

    #[test]
    fn canonical_text_keys_are_sorted_lexicographically() {
        let mut settings = Settings::defaults();
        settings
            .extra
            .insert("abc_future".to_string(), Value::Bool(true));
        let canonical = settings.to_canonical_json();
        assert!(canonical.starts_with("{\n  \"abc_future\": true,\n  \"animations\":"));
        let mut keys = Vec::new();
        for line in canonical.lines() {
            if let Some(rest) = line.strip_prefix("  \"") {
                let end = rest.find('\"').expect("closing quote");
                keys.push(rest[..end].to_string());
            }
        }
        let mut expected: Vec<String> = KNOWN_KEYS.iter().map(|key| key.to_string()).collect();
        expected.push("abc_future".to_string());
        expected.sort();
        assert_eq!(keys, expected);
        assert_eq!(keys.first().map(String::as_str), Some("abc_future"));
        assert_eq!(keys.last().map(String::as_str), Some("window"));
    }

    #[test]
    fn saved_fixture_keeps_44_keys_readable_by_old_python_rules() {
        let parsed = parse_ok(&fixture_value());
        let value = parsed.settings.to_value();
        let object = value.as_object().expect("object");
        let fixture = fixture_value();
        for key in FROZEN_KEYS {
            assert_eq!(object.get(key), fixture.get(key), "key {key}");
        }
        assert!(object.contains_key("schema_version"));
        assert!(object.contains_key("theme"));
        assert!(object.contains_key("auto_extra"));
        assert_eq!(object.len(), 55);
    }

    #[test]
    fn issue_constructor_and_small_types_behave_as_documented() {
        let issue = SettingsIssue::new(
            IssueCode::TypeFallback,
            Some("width".to_string()),
            "bad width",
        );
        assert_eq!(issue.code, IssueCode::TypeFallback);
        assert_eq!(issue.key.as_deref(), Some("width"));
        assert_eq!(issue.message, "bad width");
        let no_key = SettingsIssue::new(IssueCode::LegacyMigrated, None, "migrated");
        assert_eq!(no_key.key, None);
        assert_eq!(SettingsSource::Missing, SettingsSource::Missing);
        assert_ne!(SettingsSource::File, SettingsSource::Backup);
        assert_ne!(IssueCode::RangeFallback, IssueCode::TypeFallback);
        let outcome = SaveOutcome {
            path: PathBuf::from("a"),
            backup_path: None,
            bytes_written: 3,
        };
        let outcome_copy = outcome.clone();
        assert_eq!(outcome_copy, outcome);
        let migration = LegacyMigrationOutcome {
            legacy_path: PathBuf::from("l"),
            target_path: PathBuf::from("t"),
            migrated: false,
            skipped_reason: Some("x".to_string()),
            issues: vec![issue.clone()],
        };
        let migration_copy = migration.clone();
        assert_eq!(migration_copy, migration);
    }

    #[test]
    fn save_into_directory_target_fails_and_cleans_up_temp_file() {
        let dir = TempDir::new("save-dir-target");
        let target = dir.join("settings.json");
        fs::create_dir_all(&target).expect("create dir target");
        let err = save_settings(&target, &Settings::defaults())
            .expect_err("saving over a directory must fail");
        assert!(matches!(err, DxError::Io { .. }), "unexpected error: {err}");
        assert!(
            tmp_files(&dir.path).is_empty(),
            "{:?}",
            tmp_files(&dir.path)
        );
    }
}
