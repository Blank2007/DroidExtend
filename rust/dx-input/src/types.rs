//! Configuration, statistics and notice models shared by `dx-input`.
//!
//! Every public type from the frozen stage 6 contract lives here so
//! `dx-session` and `dx-app` can construct [`TouchConfig`] values and read
//! [`TouchServerStats`] without depending on internal server details.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dx_core::serde_json::{json, Value};
use dx_protocol::touch::{ScreenRect, APP_GONE, INPUT_PORT, SCREEN_OFF, SCREEN_ON};

/// Log sink callback installed through [`TouchConfig::log`].
///
/// Every log line emitted by `dx-input` is passed here exactly once and
/// without a timestamp prefix; `dx-session`/the CLI adds timestamps.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Notice callback installed through [`TouchConfig::on_notice`].
pub type NoticeHook = Arc<dyn Fn(PhoneNotice) + Send + Sync>;

/// Authentication mode of the touch channel (ADR-011 compatible extension).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuthMode {
    /// No challenge is sent, AUTH records are ignored and every client is allowed.
    Off,
    /// Challenge is sent; authenticated clients pass, legacy clients are allowed
    /// with a one-time warning (old 2.4.9 APK keeps working).
    #[default]
    Compat,
    /// Challenge is sent; no normal record is accepted before authentication.
    Strict,
}

impl AuthMode {
    /// Parse `off`, `compat` or `strict` (case-sensitive).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "off" => Some(Self::Off),
            "compat" => Some(Self::Compat),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }

    /// Stable lowercase name of the mode (`off`, `compat`, `strict`).
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Compat => "compat",
            Self::Strict => "strict",
        }
    }
}

/// How `TouchServer` turns touches into desktop input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum InjectMode {
    /// Real `SendInput` mouse injection (production).
    #[default]
    Win32,
    /// Full mapping and gesture logic without any injection or recording.
    Null,
    /// Compute and append every `SendInput` record as JSONL to `path`
    /// (truncated when the injector is created, flushed after each line).
    Record {
        /// Destination JSONL file.
        path: PathBuf,
    },
}

/// Strongly typed classification of a phone notice code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeKind {
    /// The phone screen went off (code 1).
    ScreenOff,
    /// The phone screen came back on (code 2).
    ScreenOn,
    /// The DroidExtend app on the phone was closed by the system (code 3).
    AppGone,
    /// Any other notice code.
    Other(u16),
}

impl NoticeKind {
    /// Classify a raw notice code from a NOTICE record.
    #[must_use]
    pub fn from_code(code: u16) -> Self {
        match code {
            SCREEN_OFF => Self::ScreenOff,
            SCREEN_ON => Self::ScreenOn,
            APP_GONE => Self::AppGone,
            other => Self::Other(other),
        }
    }

    /// Stable machine-readable name (`screen_off`, `screen_on`, `app_gone`, `other`).
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ScreenOff => "screen_off",
            Self::ScreenOn => "screen_on",
            Self::AppGone => "app_gone",
            Self::Other(_) => "other",
        }
    }
}

/// A notice received from the phone, delivered through [`TouchConfig::on_notice`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneNotice {
    /// Raw notice code (from the NOTICE record's `x` field).
    pub code: u16,
    /// Strongly typed classification of `code`.
    pub kind: NoticeKind,
    /// Human-readable Chinese message (`dx_protocol::touch::notice_text`).
    pub message: String,
}

/// Complete configuration of a [`crate::TouchServer`].
///
/// Construct with `..TouchConfig::default()` and override only what is needed.
pub struct TouchConfig {
    /// TCP port on [`TouchConfig::bind`]; `0` asks the OS for an ephemeral port. Default 27184.
    pub port: u16,
    /// Local listen address. Default `127.0.0.1`; wireless sessions use `0.0.0.0`
    /// so paired phones on the LAN can reach the touch channel.
    pub bind: String,
    /// Target rectangle the phone picture is mapped onto; `None` means the
    /// virtual desktop.
    pub rect: Option<ScreenRect>,
    /// Display device whose live rectangle is followed (for example `\\.\DISPLAY31`).
    pub device: Option<String>,
    /// Authentication mode. Default [`AuthMode::Compat`].
    pub auth: AuthMode,
    /// Fixed 32-byte auth secret override (tests); `None` generates 32 random bytes per server.
    pub auth_secret: Option<Vec<u8>>,
    /// Injection backend. Default [`InjectMode::Win32`].
    pub inject: InjectMode,
    /// Log sink; default is a no-op.
    pub log: LogSink,
    /// Notice callback; default is a no-op.
    pub on_notice: NoticeHook,
    /// Double-click window override in milliseconds; `None` asks Windows
    /// (`GetDoubleClickTime`, clamped to 100..=1000 ms, default 500).
    pub double_click_ms: Option<u32>,
    /// Watchdog check period. Default 2 s.
    pub watchdog_interval: Duration,
    /// Seconds a held left button may stay motionless before the watchdog releases it.
    /// Default 30.0 s.
    pub stuck_after: f64,
    /// Display mapping refresh interval (`Injector._sync`). Default 1 s.
    pub sync_ttl: Duration,
    /// Test/diagnostic override for the physical desktop rectangle.
    pub desktop_override: Option<ScreenRect>,
    /// Sliding window for counting authentication failures. Default 10 s.
    pub auth_window: Duration,
    /// Cooldown after too many authentication failures. Default 10 s.
    pub auth_cooldown: Duration,
    /// Authentication failures within `auth_window` that trigger the cooldown. Default 5.
    pub auth_fail_threshold: u32,
}

impl Default for TouchConfig {
    fn default() -> Self {
        Self {
            port: INPUT_PORT,
            bind: "127.0.0.1".to_string(),
            rect: None,
            device: None,
            auth: AuthMode::Compat,
            auth_secret: None,
            inject: InjectMode::Win32,
            log: Arc::new(|_line: &str| {}),
            on_notice: Arc::new(|_notice: PhoneNotice| {}),
            double_click_ms: None,
            watchdog_interval: Duration::from_secs(2),
            stuck_after: 30.0,
            sync_ttl: Duration::from_secs(1),
            desktop_override: None,
            auth_window: Duration::from_secs(10),
            auth_cooldown: Duration::from_secs(10),
            auth_fail_threshold: 5,
        }
    }
}

/// Snapshot of a [`crate::TouchServer`]'s counters and active connection.
#[derive(Debug, Clone, Default)]
pub struct TouchServerStats {
    /// Records processed by the touch state machine (including unknown actions).
    pub events: u64,
    /// Touch connections accepted (counts every TCP accept).
    pub clients: u64,
    /// NOTICE records processed.
    pub notices: u64,
    /// Records unpacked from the stream.
    pub received: u64,
    /// Consecutive MOVE records collapsed into a newer one.
    pub merged: u64,
    /// Double clicks snapped to the previous click position.
    pub double_clicks: u64,
    /// Connections rejected because of an authentication failure (or cooldown).
    pub rejected_auth: u64,
    /// Legacy (unauthenticated) clients allowed in Compat mode; counted once per server.
    pub legacy_clients: u64,
    /// Connections that completed the auth challenge/response handshake.
    pub authenticated_clients: u64,
    /// `addr` of the currently active connection, if any.
    pub active_client: Option<String>,
    /// Authentication mode in effect (`off`, `compat`, `strict`).
    pub auth_mode: &'static str,
}

impl TouchServerStats {
    /// Serialize the snapshot with exactly the frozen JSON keys.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "events": self.events,
            "clients": self.clients,
            "notices": self.notices,
            "received": self.received,
            "merged": self.merged,
            "double_clicks": self.double_clicks,
            "rejected_auth": self.rejected_auth,
            "legacy_clients": self.legacy_clients,
            "authenticated_clients": self.authenticated_clients,
            "active_client": self.active_client,
            "auth_mode": self.auth_mode,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_mode_parse_and_names() {
        assert_eq!(AuthMode::parse("off"), Some(AuthMode::Off));
        assert_eq!(AuthMode::parse("compat"), Some(AuthMode::Compat));
        assert_eq!(AuthMode::parse("strict"), Some(AuthMode::Strict));
        assert_eq!(AuthMode::parse("Strict"), None);
        assert_eq!(AuthMode::parse("nope"), None);
        assert_eq!(AuthMode::Off.as_str(), "off");
        assert_eq!(AuthMode::Compat.as_str(), "compat");
        assert_eq!(AuthMode::Strict.as_str(), "strict");
        assert_eq!(AuthMode::default(), AuthMode::Compat);
    }

    #[test]
    fn notice_kinds_classify_and_name() {
        assert_eq!(NoticeKind::from_code(1), NoticeKind::ScreenOff);
        assert_eq!(NoticeKind::from_code(2), NoticeKind::ScreenOn);
        assert_eq!(NoticeKind::from_code(3), NoticeKind::AppGone);
        assert_eq!(NoticeKind::from_code(99), NoticeKind::Other(99));
        assert_eq!(NoticeKind::ScreenOff.as_str(), "screen_off");
        assert_eq!(NoticeKind::ScreenOn.as_str(), "screen_on");
        assert_eq!(NoticeKind::AppGone.as_str(), "app_gone");
        assert_eq!(NoticeKind::Other(99).as_str(), "other");
    }

    #[test]
    fn config_defaults_match_contract() {
        let cfg = TouchConfig::default();
        assert_eq!(cfg.port, 27184);
        assert_eq!(cfg.port, INPUT_PORT);
        assert_eq!(cfg.bind, "127.0.0.1");
        assert!(cfg.rect.is_none());
        assert!(cfg.device.is_none());
        assert_eq!(cfg.auth, AuthMode::Compat);
        assert!(cfg.auth_secret.is_none());
        assert_eq!(cfg.inject, InjectMode::Win32);
        assert!(cfg.double_click_ms.is_none());
        assert_eq!(cfg.watchdog_interval, Duration::from_secs(2));
        assert!((cfg.stuck_after - 30.0).abs() < f64::EPSILON);
        assert_eq!(cfg.sync_ttl, Duration::from_secs(1));
        assert!(cfg.desktop_override.is_none());
        assert_eq!(cfg.auth_window, Duration::from_secs(10));
        assert_eq!(cfg.auth_cooldown, Duration::from_secs(10));
        assert_eq!(cfg.auth_fail_threshold, 5);
        // Default callbacks are callable no-ops.
        (cfg.log)("anything");
        (cfg.on_notice)(PhoneNotice {
            code: 1,
            kind: NoticeKind::ScreenOff,
            message: String::new(),
        });
    }

    #[test]
    fn stats_defaults_and_json_keys() {
        let stats = TouchServerStats::default();
        let value = stats.to_json();
        let object = value.as_object().expect("object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "active_client",
                "auth_mode",
                "authenticated_clients",
                "clients",
                "double_clicks",
                "events",
                "legacy_clients",
                "merged",
                "notices",
                "received",
                "rejected_auth",
            ]
        );
        assert!(value["active_client"].is_null());
        assert_eq!(value["auth_mode"], "");

        let stats = TouchServerStats {
            events: 1,
            clients: 2,
            notices: 3,
            received: 4,
            merged: 5,
            double_clicks: 6,
            rejected_auth: 7,
            legacy_clients: 8,
            authenticated_clients: 9,
            active_client: Some("127.0.0.1:5000".to_string()),
            auth_mode: "strict",
        };
        let value = stats.to_json();
        assert_eq!(value["events"], 1);
        assert_eq!(value["clients"], 2);
        assert_eq!(value["notices"], 3);
        assert_eq!(value["received"], 4);
        assert_eq!(value["merged"], 5);
        assert_eq!(value["double_clicks"], 6);
        assert_eq!(value["rejected_auth"], 7);
        assert_eq!(value["legacy_clients"], 8);
        assert_eq!(value["authenticated_clients"], 9);
        assert_eq!(value["active_client"], "127.0.0.1:5000");
        assert_eq!(value["auth_mode"], "strict");
    }
}
