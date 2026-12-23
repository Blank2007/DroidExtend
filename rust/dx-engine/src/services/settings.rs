//! Settings service: the Engine's only reader and writer of `settings.json`.
//!
//! Updates are validated in three layers before anything touches disk:
//!
//! 1. every key must be a known schema key (and never `schema_version`);
//! 2. the merged document is parsed by `dx-core` so ranges and types are
//!    normalized exactly like the UI process does;
//! 3. any requested value that the parser would silently replace (out of range,
//!    wrong type) is rejected with `invalid_argument` instead of being written.
//!
//! A successful update or reset bumps the snapshot revision so a reconnecting
//! UI can tell that the settings document changed.

use dx_core::settings::{load_settings, parse_settings_value, save_settings, Settings, KNOWN_KEYS};
use dx_engine_protocol::{ErrorCode, ProtocolError, SettingsSnapshot, SettingsValues};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use super::Core;

/// Settings service.
pub struct SettingsService {
    core: Arc<Core>,
    state: RwLock<State>,
    settings_revision: AtomicU64,
}

struct State {
    settings: Settings,
    read_only: bool,
}

/// Turns a settings document into the protocol map (never fails: a non-object
/// `to_value` result would be a crate bug and yields an empty map).
fn values_of(settings: &Settings) -> SettingsValues {
    match settings.to_value() {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl SettingsService {
    /// Loads settings from the resolver's settings path. Load problems are
    /// logged, never fatal: the Engine always starts with a usable document.
    #[must_use]
    pub fn new(core: Arc<Core>) -> Self {
        let path = core.resolver().settings_path();
        let (settings, read_only) = match load_settings(&path) {
            Ok(outcome) => {
                for issue in &outcome.issues {
                    core.logs().warn(&format!(
                        "settings warning ({}): {}",
                        issue.key.as_deref().unwrap_or("document"),
                        issue.message
                    ));
                }
                (outcome.settings, outcome.read_only)
            }
            Err(err) => {
                core.logs()
                    .error(&format!("settings load failed; using defaults: {err}"));
                (Settings::defaults(), false)
            }
        };
        Self {
            core,
            state: RwLock::new(State {
                settings,
                read_only,
            }),
            settings_revision: AtomicU64::new(1),
        }
    }

    /// Whether the loaded document is read-only (newer schema version).
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .read_only
    }

    /// Current settings snapshot (`revision` + all values).
    #[must_use]
    pub fn snapshot(&self) -> SettingsSnapshot {
        let state = self.state.read().unwrap_or_else(|p| p.into_inner());
        SettingsSnapshot {
            revision: self.settings_revision.load(Ordering::SeqCst),
            values: values_of(&state.settings),
        }
    }

    /// Copy of the current settings document.
    #[must_use]
    pub fn current(&self) -> Settings {
        self.state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .settings
            .clone()
    }

    /// Resolved UI language code (`"zh"` or `"en"`) for announcement text.
    #[must_use]
    pub fn language(&self) -> &'static str {
        dx_core::i18n::resolve_code(&self.current().language, system_language())
    }

    /// Applies a set of setting changes atomically and returns the new snapshot.
    ///
    /// # Errors
    ///
    /// * `invalid_argument` for unknown keys, `schema_version`, or values that
    ///   the parser would replace.
    /// * `permission` when the document is read-only.
    /// * `internal` when the file could not be written.
    pub fn update(&self, changes: &SettingsValues) -> Result<SettingsSnapshot, ProtocolError> {
        for (key, value) in changes {
            if key == "schema_version" {
                return Err(ProtocolError::invalid_argument(
                    "schema_version is managed by the Engine",
                ));
            }
            if !KNOWN_KEYS.contains(&key.as_str()) {
                return Err(ProtocolError::invalid_argument(format!(
                    "unknown setting: {key}"
                )));
            }
            if value.is_null() || value.is_array() || value.is_object() {
                return Err(ProtocolError::invalid_argument(format!(
                    "setting {key} must be a scalar value"
                )));
            }
        }
        let mut state = self.state.write().unwrap_or_else(|p| p.into_inner());
        if state.read_only {
            return Err(ProtocolError::permission(
                "settings document declares a newer schema version; it is read-only",
            ));
        }
        let mut merged = values_of(&state.settings);
        for (key, value) in changes {
            merged.insert(key.clone(), value.clone());
        }
        let parsed = parse_settings_value(&Value::Object(merged))
            .map_err(|err| ProtocolError::invalid_argument(format!("settings update: {err}")))?;
        let normalized = values_of(&parsed.settings);
        for (key, value) in changes {
            if normalized.get(key) != Some(value) {
                return Err(ProtocolError::invalid_argument(format!(
                    "invalid value for setting: {key}"
                )));
            }
        }
        let path = self.core.resolver().settings_path();
        save_settings(&path, &parsed.settings).map_err(|err| {
            ProtocolError::new(ErrorCode::Internal, format!("save settings: {err}"))
        })?;
        state.settings = parsed.settings;
        state.read_only = parsed.read_only;
        self.settings_revision.fetch_add(1, Ordering::SeqCst);
        let rev = self.core.bump_rev();
        self.core.logs().info(&format!(
            "settings updated ({} key(s), snapshot rev {rev})",
            changes.len()
        ));
        Ok(SettingsSnapshot {
            revision: self.settings_revision.load(Ordering::SeqCst),
            values: values_of(&state.settings),
        })
    }

    /// Restores the default document and returns the new snapshot.
    ///
    /// # Errors
    ///
    /// `permission` when the document is read-only, `internal` when the file
    /// could not be written.
    pub fn reset(&self) -> Result<SettingsSnapshot, ProtocolError> {
        let mut state = self.state.write().unwrap_or_else(|p| p.into_inner());
        if state.read_only {
            return Err(ProtocolError::permission(
                "settings document declares a newer schema version; it is read-only",
            ));
        }
        let defaults = Settings::defaults();
        let path = self.core.resolver().settings_path();
        save_settings(&path, &defaults).map_err(|err| {
            ProtocolError::new(ErrorCode::Internal, format!("save settings: {err}"))
        })?;
        state.settings = defaults;
        self.settings_revision.fetch_add(1, Ordering::SeqCst);
        let rev = self.core.bump_rev();
        self.core
            .logs()
            .info(&format!("settings reset to defaults (snapshot rev {rev})"));
        Ok(SettingsSnapshot {
            revision: self.settings_revision.load(Ordering::SeqCst),
            values: values_of(&state.settings),
        })
    }
}

/// Detects the Windows display language for `language = "auto"`.
///
/// Mirrors the UI helper: `DX_SYSTEM_LANG=en|zh` is a deterministic override,
/// otherwise the registry `LocaleName` decides (English when it does not look
/// Chinese), defaulting to Chinese.
fn system_language() -> dx_core::i18n::SystemLanguage {
    use dx_core::i18n::SystemLanguage;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if let Ok(value) = std::env::var("DX_SYSTEM_LANG") {
        let value = value.trim().to_ascii_lowercase();
        if value.starts_with("en") {
            return SystemLanguage::English;
        }
        if value.starts_with("zh") {
            return SystemLanguage::Chinese;
        }
    }
    let output = Command::new("reg")
        .args([
            "query",
            r"HKCU\Control Panel\International",
            "/v",
            "LocaleName",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    if let Ok(output) = output {
        let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
        if text.contains("zh-") || text.contains("zh_") || text.contains(" zh") {
            return SystemLanguage::Chinese;
        }
        if text.contains("reg_sz") {
            return SystemLanguage::English;
        }
    }
    SystemLanguage::Chinese
}
