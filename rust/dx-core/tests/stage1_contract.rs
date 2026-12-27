//! Stage-1 contract tests for `dx-core` public API.
//!
//! These integration tests exercise only the public surface of the crate:
//! settings schema v1, legacy migration, persistence/backup/corruption rules,
//! the path resolver and legacy migration helpers, log rotation, clock
//! formatting, version ordering, i18n and notification categories.

#![recursion_limit = "512"]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use dx_core::clock::{
    format_log_time, format_log_timestamp, format_utc, Clock, FixedClock, SystemClock, UtcDateTime,
};
use dx_core::error::DxError;
use dx_core::i18n::{normalize_setting, resolve_code, resolve_language, Language, SystemLanguage};
use dx_core::log::{Level, LogOptions, Logger, DEFAULT_MAX_BYTES};
use dx_core::notify::NotifyKind;
use dx_core::paths::{
    is_usable_data_dir, program_dir, PathEnvironment, PathResolver, BOOT_LOG_DIR, BOOT_LOG_FILE,
    FALLBACK_BOOT_LOG_FILE, LEGACY_SETTINGS_DIR, LOG_FILE, OLD_DATA_FILES, OLD_TEMP_ITEMS,
    POINTER_DIR, POINTER_FILE, SETTINGS_FILE, WRITE_PROBE_FILE,
};
use dx_core::serde_json::{self, json, Value};
use dx_core::settings::{
    load_settings, migrate_legacy_settings, parse_settings_value, save_settings, IssueCode,
    Settings, SettingsIssue, SettingsParse, SettingsSource, FROZEN_KEYS, KNOWN_KEYS,
    SCHEMA_VERSION, SESSION_ONLY_KEYS,
};
use dx_core::version::Version;

static NEXT_TEMP: AtomicU32 = AtomicU32::new(0);

/// Unique scratch directory under the process temp directory (removed on drop).
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("dx-stage1-{tag}-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, rel: &str) -> PathBuf {
        let mut path = self.path.clone();
        for part in rel.split('/') {
            path.push(part);
        }
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn fixture_path() -> PathBuf {
    repo_root()
        .join("tests")
        .join("fixtures")
        .join("settings-2.4.9.json")
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, bytes).expect("write file");
}

fn write_json(path: &Path, value: &Value) {
    let text = serde_json::to_string_pretty(value).expect("serialize json");
    write_bytes(path, text.as_bytes());
}

fn parse_ok(value: &Value) -> SettingsParse {
    parse_settings_value(value).expect("settings value should parse")
}

fn parse_one(key: &str, value: Value) -> SettingsParse {
    let mut object = serde_json::Map::new();
    object.insert("schema_version".to_string(), json!(1));
    object.insert(key.to_string(), value);
    parse_ok(&Value::Object(object))
}

fn codes(issues: &[SettingsIssue]) -> Vec<IssueCode> {
    issues.iter().map(|issue| issue.code).collect()
}

fn keys_for(issues: &[SettingsIssue], code: IssueCode) -> Vec<String> {
    issues
        .iter()
        .filter(|issue| issue.code == code)
        .map(|issue| issue.key.clone().unwrap_or_default())
        .collect()
}

fn key_set(issues: &[SettingsIssue], code: IssueCode) -> BTreeSet<String> {
    keys_for(issues, code).into_iter().collect()
}

fn string_set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn has_issue(issues: &[SettingsIssue], code: IssueCode, key: Option<&str>) -> bool {
    issues
        .iter()
        .any(|issue| issue.code == code && issue.key.as_deref() == key)
}

/// The 44 frozen keys with the exact values stored in tests/fixtures/settings-2.4.9.json.
fn fixture_expected() -> Value {
    json!({
        "width": 1920,
        "height": 1200,
        "hz": 90,
        "fps": 30,
        "bitrate_mbps": 12,
        "rate_control": "cbr",
        "quality": 26,
        "encoder": "libx264",
        "preset": "veryfast",
        "backend": "ffmpeg",
        "position": "custom",
        "mode": "extend",
        "draw_mouse": false,
        "install_apk": true,
        "reinstall_apk": true,
        "match_phone": false,
        "pos_x": -120,
        "pos_y": 45,
        "touch": false,
        "window": "1000x700+80+60",
        "check_updates": false,
        "custom_res": "1",
        "check_prerelease": true,
        "language": "en",
        "privacy_accepted": "1",
        "tray_on_close": false,
        "autostart": true,
        "update_dir": "",
        "delete_installer": false,
        "animations": false,
        "vdd_off_mode": "desk",
        "close_action": "tray",
        "auto_stream": true,
        "auto_stream_wait": 90,
        "notify": false,
        "notify_stream": false,
        "notify_manual": true,
        "notify_fail": false,
        "notify_driver": false,
        "notify_update": false,
        "notify_apk": false,
        "notify_misc": false,
        "pointer_default": true,
        "update_offered": "2.4.8+2.4.8",
    })
}

fn corrupt_copies(dir: &Path) -> Vec<PathBuf> {
    let mut copies: Vec<PathBuf> = fs::read_dir(dir)
        .expect("read temp dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("settings.json.corrupt-"))
        })
        .collect();
    copies.sort();
    copies
}

// ---------------------------------------------------------------------------
// Crate metadata and frozen key tables
// ---------------------------------------------------------------------------

#[test]
fn crate_metadata_identifies_stage1_version() {
    assert_eq!(dx_core::VERSION, "3.5.0-beta.1");
    assert_eq!(dx_core::version(), dx_core::VERSION);
    assert_eq!(dx_core::STAGE, 7);
    assert_eq!(dx_core::STAGE_NAME, "gui-app-integration");
    assert!(!dx_core::CRATE_NAME.is_empty());
    assert!(!dx_core::RESPONSIBILITY.is_empty());
    assert!(!dx_core::STAGE_SUMMARY.is_empty());
    assert_eq!(SCHEMA_VERSION, 1);
    let current = Version::current();
    assert_eq!(current.to_string(), dx_core::VERSION);
    assert!(current.is_prerelease());
    assert_eq!(
        current,
        Version::parse("3.5.0-beta.1").expect("parse current")
    );
}

#[test]
fn frozen_key_tables_match_contract() {
    assert_eq!(FROZEN_KEYS.len(), 44);
    assert_eq!(KNOWN_KEYS.len(), 55);
    assert_eq!(SESSION_ONLY_KEYS.len(), 4);
    let frozen: BTreeSet<&str> = FROZEN_KEYS.iter().copied().collect();
    assert_eq!(frozen.len(), 44, "FROZEN_KEYS must not contain duplicates");
    let expected_frozen = string_set(&[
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
    ]);
    let frozen_strings: BTreeSet<String> = frozen.iter().map(|key| (*key).to_string()).collect();
    assert_eq!(frozen_strings, expected_frozen);
    let known: BTreeSet<&str> = KNOWN_KEYS.iter().copied().collect();
    assert_eq!(known.len(), 55, "KNOWN_KEYS must not contain duplicates");
    assert!(known.contains("schema_version"));
    assert!(known.contains("theme"));
    assert!(known.contains("auto_extra"));
    assert!(known.contains("log_verbose"));
    assert!(known.contains("capture_gpu"));
    for key in FROZEN_KEYS {
        assert!(
            known.contains(key),
            "frozen key {key} missing from KNOWN_KEYS"
        );
    }
    for key in SESSION_ONLY_KEYS {
        assert!(
            !known.contains(key),
            "session-only key {key} must not be known"
        );
        assert!(
            !frozen.contains(key),
            "session-only key {key} must not be frozen"
        );
    }
    assert_eq!(KNOWN_KEYS[0], "schema_version");
    assert_eq!(FROZEN_KEYS.len(), 44);
    assert_eq!(KNOWN_KEYS.len(), 55);
    assert_eq!(
        SESSION_ONLY_KEYS,
        ["spatial_aq", "gop", "monitor", "auto_launch"]
    );
}

// ---------------------------------------------------------------------------
// Settings defaults and canonical form
// ---------------------------------------------------------------------------

#[test]
fn defaults_cover_all_known_keys_and_frozen_values() {
    let defaults = Settings::defaults();
    assert_eq!(defaults, Settings::default());
    assert_eq!(defaults.schema_version, 1);
    assert!(defaults.extra.is_empty());
    let value = defaults.to_value();
    let map = value.as_object().expect("to_value returns an object");
    assert_eq!(map.len(), 55);
    for key in KNOWN_KEYS {
        assert!(map.contains_key(key), "missing known key {key}");
    }
    let expected = json!({
        "schema_version": 1,
        "width": 1920,
        "height": 1080,
        "hz": 60,
        "fps": 60,
        "bitrate_mbps": 40,
        "quality": 20,
        "auto_stream_wait": 60,
        "pos_x": 0,
        "pos_y": 0,
        "draw_mouse": true,
        "install_apk": true,
        "reinstall_apk": false,
        "match_phone": true,
        "touch": true,
        "check_updates": true,
        "check_prerelease": false,
        "check_announcements": true,
        "announce_notify": true,
        "tray_on_close": true,
        "autostart": false,
        "delete_installer": true,
        "animations": true,
        "auto_stream": false,
        "notify": true,
        "notify_stream": true,
        "notify_manual": false,
        "notify_fail": true,
        "notify_driver": true,
        "notify_update": true,
        "notify_apk": true,
        "notify_misc": true,
        "pointer_default": false,
        "rate_control": "vbr",
        "encoder": "h264_nvenc",
        "preset": "p4",
        "backend": "auto",
        "capture_gpu": "",
        "position": "right",
        "mode": "extend",
        "vdd_off_mode": "deep",
        "close_action": "ask",
        "language": "auto",
        "theme": "auto",
        "log_verbose": false,
        "window": "",
        "custom_res": "",
        "privacy_accepted": "",
        "update_dir": "",
        "update_offered": "",
        "auto_extra": "",
        "link": "usb",
        "host_port": 27183,
        "touch_port": 27184,
        "lan_port": 27185,
    });
    assert_eq!(value, expected);
    // Default notification matrix: notify=true, only notify_manual defaults to false.
    for kind in NotifyKind::ALL {
        assert_eq!(
            defaults.notify_enabled(kind),
            kind != NotifyKind::Manual,
            "default notify for {kind:?}"
        );
    }
    let mut quiet = Settings::defaults();
    quiet.notify = false;
    for kind in NotifyKind::ALL {
        assert!(!quiet.notify_enabled(kind));
    }
    let mut custom = Settings::defaults();
    custom.notify_manual = true;
    custom.notify_fail = false;
    assert!(custom.notify_enabled(NotifyKind::Manual));
    assert!(!custom.notify_enabled(NotifyKind::Fail));
}

#[test]
fn canonical_json_is_sorted_pretty_and_newline_free() {
    let settings = Settings::defaults();
    let value = settings.to_value();
    let canonical = settings.to_canonical_json();
    assert_eq!(
        canonical,
        serde_json::to_string_pretty(&value).expect("pretty json")
    );
    assert!(
        !canonical.ends_with('\n'),
        "canonical JSON has no trailing newline"
    );
    assert!(canonical.starts_with("{\n  \"animations\": true,"));
    let parsed: Value = serde_json::from_str(&canonical).expect("canonical JSON parses");
    assert_eq!(parsed, value);
    let map = parsed.as_object().expect("object");
    let keys: Vec<&String> = map.keys().collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "object keys must be sorted");
    assert_eq!(parsed["schema_version"], json!(1));
    assert_eq!(parsed["theme"], json!("auto"));
    assert_eq!(parsed["auto_extra"], json!(""));
}

// ---------------------------------------------------------------------------
// Fixture: legacy 2.4.9 settings file
// ---------------------------------------------------------------------------

#[test]
fn parse_fixture_legacy_file() {
    let raw = fs::read(fixture_path()).expect("read fixture");
    let value: Value = serde_json::from_slice(&raw).expect("fixture json");
    let map = value.as_object().expect("fixture is an object");
    assert_eq!(map.len(), 44);
    assert!(
        !map.contains_key("schema_version"),
        "fixture must be a legacy file"
    );
    let expected = fixture_expected();
    assert_eq!(value, expected);
    let parsed = parse_ok(&value);
    assert!(!parsed.read_only);
    assert_eq!(parsed.settings.schema_version, 1);
    assert!(parsed.settings.extra.is_empty());
    assert_eq!(codes(&parsed.issues), vec![IssueCode::LegacyMigrated]);
    assert_eq!(parsed.issues[0].key, None);
    assert!(!parsed.issues[0].message.is_empty());
    let value = parsed.settings.to_value();
    let actual = value.as_object().expect("object");
    let expected_map = expected.as_object().expect("object");
    assert_eq!(actual.len(), 55);
    for key in FROZEN_KEYS {
        assert_eq!(actual.get(key), expected_map.get(key), "mismatch for {key}");
    }
    assert_eq!(actual.get("schema_version"), Some(&json!(1)));
    assert_eq!(actual.get("theme"), Some(&json!("auto")));
    assert_eq!(actual.get("auto_extra"), Some(&json!("")));
    assert_eq!(actual.get("log_verbose"), Some(&json!(false)));
    assert_eq!(actual.get("capture_gpu"), Some(&json!("")));
}

#[test]
fn load_settings_reads_fixture_without_rewriting_it() {
    let temp = TempDir::new("fixture-load");
    let path = temp.join("settings.json");
    let raw = fs::read(fixture_path()).expect("read fixture");
    write_bytes(&path, &raw);
    let outcome = load_settings(path.as_path()).expect("load fixture");
    assert_eq!(outcome.source, SettingsSource::File);
    assert!(!outcome.read_only);
    assert_eq!(outcome.active_path, path);
    assert!(outcome.corrupt_copy.is_none());
    assert_eq!(codes(&outcome.issues), vec![IssueCode::LegacyMigrated]);
    assert_eq!(
        fs::read(&path).unwrap(),
        raw,
        "load_settings never rewrites the file"
    );
    let parsed = parse_ok(&fixture_expected());
    assert_eq!(outcome.settings, parsed.settings);
    let s = &outcome.settings;
    assert_eq!(s.width, 1920);
    assert_eq!(s.height, 1200);
    assert_eq!(s.hz, 90);
    assert_eq!(s.fps, 30);
    assert_eq!(s.bitrate_mbps, 12);
    assert_eq!(s.quality, 26);
    assert_eq!(s.auto_stream_wait, 90);
    assert_eq!(s.pos_x, -120);
    assert_eq!(s.pos_y, 45);
    assert!(!s.draw_mouse);
    assert!(s.install_apk);
    assert!(s.reinstall_apk);
    assert!(!s.match_phone);
    assert!(!s.touch);
    assert!(!s.check_updates);
    assert!(s.check_prerelease);
    assert!(!s.tray_on_close);
    assert!(s.autostart);
    assert!(!s.delete_installer);
    assert!(!s.animations);
    assert!(s.auto_stream);
    assert!(!s.notify);
    assert!(!s.notify_stream);
    assert!(s.notify_manual);
    assert!(!s.notify_fail);
    assert!(!s.notify_driver);
    assert!(!s.notify_update);
    assert!(!s.notify_apk);
    assert!(!s.notify_misc);
    assert!(s.pointer_default);
    assert_eq!(s.rate_control, "cbr");
    assert_eq!(s.encoder, "libx264");
    assert_eq!(s.preset, "veryfast");
    assert_eq!(s.backend, "ffmpeg");
    assert_eq!(s.position, "custom");
    assert_eq!(s.mode, "extend");
    assert_eq!(s.vdd_off_mode, "desk");
    assert_eq!(s.close_action, "tray");
    assert_eq!(s.language, "en");
    assert_eq!(s.window, "1000x700+80+60");
    assert_eq!(s.custom_res, "1");
    assert_eq!(s.privacy_accepted, "1");
    assert_eq!(s.update_dir, "");
    assert_eq!(s.update_offered, "2.4.8+2.4.8");
    assert_eq!(s.theme, "auto");
    assert_eq!(s.auto_extra, "");
    assert!(s.extra.is_empty());
    for kind in NotifyKind::ALL {
        assert!(
            !s.notify_enabled(kind),
            "fixture notify=false disables {kind:?}"
        );
    }
}

#[test]
fn migrate_legacy_settings_rules() {
    let temp = TempDir::new("migrate");
    let raw = fs::read(fixture_path()).expect("read fixture");
    let legacy_path = temp.join("home/.droidextend/settings.json");
    let target_path = temp.join("data/settings.json");
    write_bytes(&legacy_path, &raw);
    let expected_settings = parse_ok(&fixture_expected()).settings;
    let outcome = migrate_legacy_settings(legacy_path.as_path(), target_path.as_path())
        .expect("migrate fixture");
    assert!(outcome.migrated);
    assert_eq!(outcome.skipped_reason, None);
    assert_eq!(outcome.legacy_path, legacy_path);
    assert_eq!(outcome.target_path, target_path);
    assert_eq!(codes(&outcome.issues), vec![IssueCode::LegacyMigrated]);
    assert!(has_issue(&outcome.issues, IssueCode::LegacyMigrated, None));
    let target_text = fs::read_to_string(&target_path).expect("target written");
    assert_eq!(target_text, expected_settings.to_canonical_json());
    assert_eq!(
        fs::read(&legacy_path).unwrap(),
        raw,
        "legacy file is never modified"
    );
    let loaded = load_settings(target_path.as_path()).expect("load migrated target");
    assert_eq!(loaded.source, SettingsSource::File);
    assert_eq!(loaded.settings, expected_settings);
    assert!(
        loaded.issues.is_empty(),
        "canonical target must load cleanly: {:?}",
        loaded.issues
    );
    assert!(!loaded.read_only);
    // A second run refuses to overwrite the target.
    let target_before = fs::read(&target_path).unwrap();
    let again =
        migrate_legacy_settings(legacy_path.as_path(), target_path.as_path()).expect("re-migrate");
    assert!(!again.migrated);
    assert_eq!(
        again.skipped_reason.as_deref(),
        Some("target settings file already exists")
    );
    assert!(again.issues.is_empty());
    assert_eq!(fs::read(&target_path).unwrap(), target_before);
    // Missing legacy file.
    let missing_target = temp.join("missing-target/settings.json");
    let missing_legacy = temp.join("nope/settings.json");
    let missing = migrate_legacy_settings(missing_legacy.as_path(), missing_target.as_path())
        .expect("missing legacy");
    assert!(!missing.migrated);
    assert_eq!(
        missing.skipped_reason.as_deref(),
        Some("legacy settings file not found")
    );
    assert!(!missing_target.exists());
    // Corrupt legacy file: error and target untouched.
    let corrupt_legacy = temp.join("corrupt-legacy.json");
    write_bytes(&corrupt_legacy, b"{broken");
    let err = migrate_legacy_settings(corrupt_legacy.as_path(), missing_target.as_path())
        .expect_err("corrupt legacy must fail");
    assert!(matches!(err, DxError::InvalidInput(_)), "{err:?}");
    assert!(!missing_target.exists());
    // Higher-schema legacy file: error and target untouched.
    let higher_legacy = temp.join("higher-legacy.json");
    write_json(&higher_legacy, &json!({"schema_version": 2, "width": 800}));
    let err = migrate_legacy_settings(higher_legacy.as_path(), missing_target.as_path())
        .expect_err("higher legacy must fail");
    assert!(matches!(err, DxError::InvalidInput(_)), "{err:?}");
    assert!(err.to_string().contains("newer"), "{err}");
    assert!(!missing_target.exists());
    // Legacy file without pointer_default gets the pointer migration.
    let old_legacy = temp.join("old-legacy.json");
    write_json(&old_legacy, &json!({"width": 800, "draw_mouse": false}));
    let old_target = temp.join("old-target/settings.json");
    let outcome =
        migrate_legacy_settings(old_legacy.as_path(), old_target.as_path()).expect("old migrate");
    assert!(outcome.migrated);
    assert_eq!(
        codes(&outcome.issues),
        vec![IssueCode::LegacyMigrated, IssueCode::PointerDefaultMigrated]
    );
    let loaded = load_settings(old_target.as_path()).expect("load old target");
    assert_eq!(loaded.settings.width, 800);
    assert!(loaded.settings.draw_mouse);
    assert!(loaded.settings.pointer_default);
    assert!(loaded.issues.is_empty());
    // An explicit v1 legacy file still gets a LegacyMigrated record.
    let v1_legacy = temp.join("v1-legacy.json");
    write_json(&v1_legacy, &json!({"schema_version": 1, "width": 800}));
    let v1_target = temp.join("v1-target/settings.json");
    let outcome =
        migrate_legacy_settings(v1_legacy.as_path(), v1_target.as_path()).expect("v1 migrate");
    assert!(outcome.migrated);
    assert!(has_issue(&outcome.issues, IssueCode::LegacyMigrated, None));
    let loaded = load_settings(v1_target.as_path()).expect("load v1 target");
    assert_eq!(loaded.settings.width, 800);
    assert!(loaded.issues.is_empty());
    // Existing target is never overwritten, even when it is corrupt.
    let keep_target = temp.join("keep-target/settings.json");
    write_bytes(&keep_target, b"keep me");
    let keep_legacy = temp.join("keep-legacy.json");
    write_bytes(&keep_legacy, &raw);
    let skipped = migrate_legacy_settings(keep_legacy.as_path(), keep_target.as_path())
        .expect("skip existing");
    assert!(!skipped.migrated);
    assert_eq!(fs::read(&keep_target).unwrap(), b"keep me");
}

// ---------------------------------------------------------------------------
// Schema v1 strict parsing
// ---------------------------------------------------------------------------

#[test]
fn v1_strict_booleans_and_integers() {
    for bad in [
        json!("false"),
        json!("true"),
        json!("0"),
        json!(0),
        json!(1),
        json!(null),
    ] {
        let p = parse_one("draw_mouse", bad.clone());
        assert!(p.settings.draw_mouse, "draw_mouse stays default for {bad}");
        assert!(
            !p.settings.pointer_default,
            "v1 must not migrate pointer_default"
        );
        assert_eq!(codes(&p.issues), vec![IssueCode::TypeFallback], "for {bad}");
        assert_eq!(
            keys_for(&p.issues, IssueCode::TypeFallback),
            vec!["draw_mouse"]
        );
        assert_eq!(p.issues[0].key.as_deref(), Some("draw_mouse"));
        assert!(!p.issues[0].message.is_empty());
        assert_eq!(p.settings.schema_version, 1);
        assert!(!p.read_only);
    }
    let p = parse_one("check_prerelease", json!("true"));
    assert!(!p.settings.check_prerelease);
    assert_eq!(codes(&p.issues), vec![IssueCode::TypeFallback]);
    let p = parse_one("draw_mouse", json!(false));
    assert!(!p.settings.draw_mouse);
    assert!(p.issues.is_empty());
    for bad in [
        json!("30"),
        json!(30.5),
        json!(30.0),
        json!(true),
        json!(null),
    ] {
        let p = parse_one("fps", bad.clone());
        assert_eq!(p.settings.fps, 60, "fps stays default for {bad}");
        assert_eq!(codes(&p.issues), vec![IssueCode::TypeFallback], "for {bad}");
        assert_eq!(p.issues[0].key.as_deref(), Some("fps"));
    }
    let p = parse_one("fps", json!(30));
    assert_eq!(p.settings.fps, 30);
    assert!(p.issues.is_empty());
    let p = parse_one("width", json!(-1));
    assert_eq!(p.settings.width, 1920);
    assert_eq!(codes(&p.issues), vec![IssueCode::RangeFallback]);
    let p = parse_one("height", json!(18_446_744_073_709_551_615_u64));
    assert_eq!(p.settings.height, 1080);
    assert_eq!(codes(&p.issues), vec![IssueCode::RangeFallback]);
    let ranges: &[(&str, i64, i64, i64)] = &[
        ("width", 160, 16384, 1920),
        ("height", 160, 16384, 1080),
        ("hz", 1, 1000, 60),
        ("fps", 1, 1000, 60),
        ("bitrate_mbps", 1, 1000, 40),
        ("quality", 0, 51, 20),
        ("auto_stream_wait", 0, 86400, 60),
        ("pos_x", -32768, 32767, 0),
        ("pos_y", -32768, 32767, 0),
    ];
    for &(key, min, max, default) in ranges {
        let low = parse_one(key, json!(min));
        assert!(low.issues.is_empty(), "{key} min {min} must be accepted");
        assert_eq!(low.settings.to_value()[key], json!(min));
        let high = parse_one(key, json!(max));
        assert!(high.issues.is_empty(), "{key} max {max} must be accepted");
        assert_eq!(high.settings.to_value()[key], json!(max));
        let below = parse_one(key, json!(min - 1));
        assert_eq!(
            codes(&below.issues),
            vec![IssueCode::RangeFallback],
            "{key} min-1"
        );
        assert_eq!(below.settings.to_value()[key], json!(default));
        let above = parse_one(key, json!(max + 1));
        assert_eq!(
            codes(&above.issues),
            vec![IssueCode::RangeFallback],
            "{key} max+1"
        );
        assert_eq!(above.settings.to_value()[key], json!(default));
        assert_eq!(keys_for(&below.issues, IssueCode::RangeFallback), vec![key]);
    }
}

#[test]
fn v1_enums_and_string_fields() {
    let enum_cases: &[(&str, &str, &[&str])] = &[
        ("rate_control", "vbr", &["vbr", "cbr"]),
        (
            "backend",
            "auto",
            &["auto", "native", "ffmpeg", "ddagrab", "gdigrab"],
        ),
        (
            "position",
            "right",
            &["right", "left", "above", "below", "custom"],
        ),
        ("mode", "extend", &["extend", "mirror"]),
        ("vdd_off_mode", "deep", &["deep", "desk"]),
        ("close_action", "ask", &["ask", "tray", "quit"]),
        ("language", "auto", &["auto", "zh", "en"]),
        ("theme", "auto", &["auto", "light", "dark"]),
    ];
    for &(key, default, accepted) in enum_cases {
        for value in accepted {
            let p = parse_one(key, json!(value));
            assert!(p.issues.is_empty(), "{key}={value}");
            assert_eq!(p.settings.to_value()[key], json!(value));
            let padded = parse_one(key, json!(format!("  {}  ", value.to_uppercase())));
            assert!(padded.issues.is_empty(), "{key} uppercase {value}");
            assert_eq!(padded.settings.to_value()[key], json!(value));
        }
        let bad = parse_one(key, json!("invalid-value"));
        assert_eq!(
            codes(&bad.issues),
            vec![IssueCode::RangeFallback],
            "{key} invalid enum"
        );
        assert_eq!(bad.settings.to_value()[key], json!(default));
        let non_string = parse_one(key, json!(5));
        assert_eq!(
            codes(&non_string.issues),
            vec![IssueCode::TypeFallback],
            "{key} non-string"
        );
        assert_eq!(non_string.settings.to_value()[key], json!(default));
    }
    let p = parse_one("vdd_off_mode", json!("desktop"));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.vdd_off_mode, "desk");
    let p = parse_one("vdd_off_mode", json!(" DESKTOP "));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.vdd_off_mode, "desk");
    let p = parse_one("encoder", json!("  libx264  "));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.encoder, "libx264");
    let p = parse_one("encoder", json!("   "));
    assert_eq!(codes(&p.issues), vec![IssueCode::RangeFallback]);
    assert_eq!(p.settings.encoder, "h264_nvenc");
    let p = parse_one("preset", json!(""));
    assert_eq!(codes(&p.issues), vec![IssueCode::RangeFallback]);
    assert_eq!(p.settings.preset, "p4");
    let p = parse_one("preset", json!(7));
    assert_eq!(codes(&p.issues), vec![IssueCode::TypeFallback]);
    assert_eq!(p.settings.preset, "p4");
    let p = parse_one("window", json!("  1000x700+80+60  "));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.window, "  1000x700+80+60  ");
    let p = parse_one("custom_res", json!(12));
    assert_eq!(codes(&p.issues), vec![IssueCode::TypeFallback]);
    assert_eq!(p.settings.custom_res, "");
    let p = parse_one("auto_extra", json!("anything goes"));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.auto_extra, "anything goes");
    let p = parse_one("theme", json!("light"));
    assert!(p.issues.is_empty());
    assert_eq!(p.settings.theme, "light");
}

// ---------------------------------------------------------------------------
// Legacy tolerance and pointer_default migration
// ---------------------------------------------------------------------------

#[test]
fn legacy_mode_accepts_python_style_scalars() {
    let legacy = json!({
        "width": "800",
        "height": 720.0,
        "hz": " 90 ",
        "fps": 30.0,
        "pos_x": "-120",
        "pos_y": " 45 ",
        "draw_mouse": 0,
        "touch": "0",
        "match_phone": "false",
        "install_apk": 1,
        "reinstall_apk": "TRUE",
        "check_prerelease": "1",
        "animations": " 1 ",
        "autostart": 0,
        "tray_on_close": "False",
        "delete_installer": 1,
        "pointer_default": true,
        "rate_control": " CBR ",
        "vdd_off_mode": "desktop",
        "encoder": " libx264 ",
        "window": "  spaced window  ",
    });
    let p = parse_ok(&legacy);
    assert_eq!(codes(&p.issues), vec![IssueCode::LegacyMigrated]);
    let s = &p.settings;
    assert_eq!(s.schema_version, 1);
    assert_eq!(s.width, 800);
    assert_eq!(s.height, 720);
    assert_eq!(s.hz, 90);
    assert_eq!(s.fps, 30);
    assert_eq!(s.pos_x, -120);
    assert_eq!(s.pos_y, 45);
    assert!(
        !s.draw_mouse,
        "pointer_default=true preserves draw_mouse=false"
    );
    assert!(!s.touch);
    assert!(!s.match_phone);
    assert!(s.install_apk);
    assert!(s.reinstall_apk);
    assert!(s.check_prerelease);
    assert!(s.animations);
    assert!(!s.autostart);
    assert!(!s.tray_on_close);
    assert!(s.delete_installer);
    assert_eq!(s.rate_control, "cbr");
    assert_eq!(s.vdd_off_mode, "desk");
    assert_eq!(s.encoder, "libx264");
    assert_eq!(s.window, "  spaced window  ");
}

#[test]
fn legacy_mode_falls_back_on_invalid_scalars() {
    let bad = json!({
        "pointer_default": true,
        "reinstall_apk": "no",
        "check_prerelease": "",
        "animations": " ",
        "autostart": 2,
        "draw_mouse": " ",
    });
    let p = parse_ok(&bad);
    let s = &p.settings;
    assert!(!s.reinstall_apk);
    assert!(!s.check_prerelease);
    assert!(s.animations, "invalid legacy bool keeps default true");
    assert!(!s.autostart);
    assert!(s.draw_mouse, "invalid legacy bool keeps default true");
    assert_eq!(p.issues[0].code, IssueCode::LegacyMigrated);
    assert_eq!(
        key_set(&p.issues, IssueCode::TypeFallback),
        string_set(&[
            "reinstall_apk",
            "check_prerelease",
            "animations",
            "autostart",
            "draw_mouse",
        ])
    );
    assert_eq!(p.issues.len(), 6);
    let bad_ints = json!({
        "pointer_default": true,
        "width": "abc",
        "height": "99999",
        "hz": true,
        "pos_x": 1.5,
        "pos_y": null,
    });
    let p = parse_ok(&bad_ints);
    assert_eq!(p.settings.width, 1920);
    assert_eq!(p.settings.height, 1080);
    assert_eq!(p.settings.fps, 60);
    assert_eq!(p.settings.pos_x, 0);
    assert_eq!(p.settings.pos_y, 0);
    assert_eq!(
        key_set(&p.issues, IssueCode::TypeFallback),
        string_set(&["width", "hz", "pos_x", "pos_y"])
    );
    assert_eq!(
        key_set(&p.issues, IssueCode::RangeFallback),
        string_set(&["height"])
    );
    let p = parse_ok(&json!({"pointer_default": true, "pos_x": -32769, "auto_stream_wait": -1}));
    assert_eq!(p.settings.pos_x, 0);
    assert_eq!(p.settings.auto_stream_wait, 60);
    assert_eq!(
        key_set(&p.issues, IssueCode::RangeFallback),
        string_set(&["pos_x", "auto_stream_wait"])
    );
}

#[test]
fn legacy_pointer_default_migration_rules() {
    // Missing schema_version (legacy) and pointer_default unset/false: draw_mouse is reset to true.
    let p = parse_ok(&json!({"draw_mouse": false}));
    assert!(p.settings.draw_mouse);
    assert!(p.settings.pointer_default);
    assert_eq!(
        codes(&p.issues),
        vec![IssueCode::LegacyMigrated, IssueCode::PointerDefaultMigrated]
    );
    assert_eq!(p.issues[1].key.as_deref(), Some("pointer_default"));
    let p = parse_ok(&json!({"schema_version": 0, "draw_mouse": false, "pointer_default": false}));
    assert!(p.settings.draw_mouse);
    assert!(p.settings.pointer_default);
    assert_eq!(
        codes(&p.issues),
        vec![IssueCode::LegacyMigrated, IssueCode::PointerDefaultMigrated]
    );
    // pointer_default=true keeps an explicit draw_mouse=false.
    let p = parse_ok(&json!({"draw_mouse": false, "pointer_default": true}));
    assert!(!p.settings.draw_mouse);
    assert!(p.settings.pointer_default);
    assert_eq!(codes(&p.issues), vec![IssueCode::LegacyMigrated]);
    // pointer_default=true with draw_mouse absent keeps the default true and records nothing extra.
    let p = parse_ok(&json!({"pointer_default": true}));
    assert!(p.settings.draw_mouse);
    assert_eq!(codes(&p.issues), vec![IssueCode::LegacyMigrated]);
    // An invalid pointer_default falls back to false, then the migration applies.
    let p = parse_ok(&json!({"pointer_default": "maybe", "draw_mouse": false}));
    assert!(p.settings.pointer_default);
    assert!(p.settings.draw_mouse);
    assert_eq!(
        codes(&p.issues),
        vec![
            IssueCode::LegacyMigrated,
            IssueCode::TypeFallback,
            IssueCode::PointerDefaultMigrated,
        ]
    );
    assert_eq!(p.issues[1].key.as_deref(), Some("pointer_default"));
    // Schema v1 never applies the legacy migration.
    let p = parse_ok(&json!({"schema_version": 1, "draw_mouse": false, "pointer_default": false}));
    assert!(!p.settings.draw_mouse);
    assert!(!p.settings.pointer_default);
    assert!(p.issues.is_empty());
    assert!(!p.read_only);
    // Higher schema versions also keep explicit values.
    let p = parse_ok(&json!({"schema_version": 2, "draw_mouse": false, "pointer_default": false}));
    assert!(!p.settings.draw_mouse);
    assert!(!p.settings.pointer_default);
    assert_eq!(codes(&p.issues), vec![IssueCode::HigherSchemaReadOnly]);
}

#[test]
fn schema_version_shape_errors() {
    for bad in [
        json!({"schema_version": "1"}),
        json!({"schema_version": 1.5}),
        json!({"schema_version": -1}),
        json!({"schema_version": true}),
        json!({"schema_version": null}),
        json!({"schema_version": []}),
    ] {
        let err = parse_settings_value(&bad).expect_err("schema_version shape must be rejected");
        assert!(
            matches!(err, DxError::InvalidInput(_)),
            "unexpected error for {bad}: {err:?}"
        );
    }
    for bad in [json!([]), json!("text"), json!(5), json!(null), json!(true)] {
        let err = parse_settings_value(&bad).expect_err("non-object root must be rejected");
        match err {
            DxError::InvalidInput(message) => {
                assert!(message.contains("must be an object"), "{message}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}

#[test]
fn higher_schema_versions_load_read_only() {
    let p = parse_ok(&json!({
        "schema_version": 7,
        "width": 800,
        "draw_mouse": false,
        "future_key": {"nested": [1, 2]},
        "spatial_aq": true,
    }));
    assert!(p.read_only);
    assert_eq!(p.settings.schema_version, 7);
    assert_eq!(p.settings.width, 800);
    assert!(!p.settings.draw_mouse);
    assert_eq!(
        codes(&p.issues),
        vec![
            IssueCode::HigherSchemaReadOnly,
            IssueCode::UnknownKeyPreserved,
            IssueCode::UnknownKeyPreserved,
        ]
    );
    assert_eq!(p.issues[0].key.as_deref(), Some("schema_version"));
    assert_eq!(
        key_set(&p.issues, IssueCode::UnknownKeyPreserved),
        string_set(&["future_key", "spatial_aq"])
    );
    assert_eq!(p.settings.extra["spatial_aq"], json!(true));
    let p = parse_ok(&json!({"schema_version": 3, "fps": "30", "draw_mouse": "false"}));
    assert!(p.read_only);
    assert_eq!(p.settings.schema_version, 3);
    assert_eq!(
        p.settings.fps, 60,
        "higher schema still uses v1 strict types"
    );
    assert!(p.settings.draw_mouse);
    assert_eq!(
        key_set(&p.issues, IssueCode::TypeFallback),
        string_set(&["fps", "draw_mouse"])
    );
    let p = parse_ok(&json!({"schema_version": 18_446_744_073_709_551_615_u64}));
    assert!(p.read_only);
    assert_eq!(p.settings.schema_version, u32::MAX);
}

// ---------------------------------------------------------------------------
// Unknown key preservation
// ---------------------------------------------------------------------------

#[test]
fn unknown_keys_are_preserved_verbatim() {
    let source = json!({
        "schema_version": 1,
        "width": 1280,
        "future_key": "hello",
        "spatial_aq": false,
        "gop": 120,
        "monitor": "DISPLAY1",
        "auto_launch": true,
        "nested": {"z": [1, {"deep": null}], "a": {"b": "c"}},
        "future_null": null,
        "future_list": [1, 2.5, "x"],
    });
    let p = parse_ok(&source);
    assert!(!p.read_only);
    let expected_keys = string_set(&[
        "future_key",
        "spatial_aq",
        "gop",
        "monitor",
        "auto_launch",
        "nested",
        "future_null",
        "future_list",
    ]);
    assert_eq!(
        p.settings
            .extra
            .keys()
            .cloned()
            .collect::<BTreeSet<String>>(),
        expected_keys
    );
    for key in KNOWN_KEYS {
        assert!(
            !p.settings.extra.contains_key(key),
            "known key {key} must not leak into Settings::extra"
        );
    }
    for key in &expected_keys {
        assert_eq!(
            p.settings.extra.get(key),
            source.get(key),
            "extra value for {key}"
        );
    }
    assert_eq!(p.settings.extra["spatial_aq"], json!(false));
    assert_eq!(p.settings.extra["gop"], json!(120));
    assert_eq!(p.settings.extra["nested"], source["nested"]);
    assert_eq!(p.settings.extra["future_null"], json!(null));
    assert_eq!(
        key_set(&p.issues, IssueCode::UnknownKeyPreserved),
        expected_keys
    );
    assert_eq!(
        p.issues.len(),
        expected_keys.len(),
        "only unknown-key issues expected"
    );
    for issue in &p.issues {
        assert_eq!(issue.code, IssueCode::UnknownKeyPreserved);
        assert!(issue.key.is_some());
        assert!(issue.message.contains("preserved"));
    }
    let value = p.settings.to_value();
    let map = value.as_object().expect("object");
    assert_eq!(map.len(), 55 + expected_keys.len());
    for key in &expected_keys {
        assert_eq!(map.get(key), source.get(key), "serialized value for {key}");
    }
    assert_eq!(map.get("width"), Some(&json!(1280)));
    assert_eq!(map.get("schema_version"), Some(&json!(1)));
    // Canonical output round-trips through serde_json and re-parses with only unknown-key issues.
    let canonical = p.settings.to_canonical_json();
    let reparsed: Value = serde_json::from_str(&canonical).expect("canonical JSON parses");
    assert_eq!(reparsed, value);
    let p2 = parse_ok(&reparsed);
    assert_eq!(p2.settings, p.settings);
    assert_eq!(
        key_set(&p2.issues, IssueCode::UnknownKeyPreserved),
        expected_keys
    );
    assert_eq!(p2.issues.len(), expected_keys.len());
    assert!(!p2.read_only);
    // Known fields win over colliding entries in Settings::extra.
    let mut settings = Settings::defaults();
    settings.width = 1024;
    settings.extra.insert("width".to_string(), json!(999));
    settings.extra.insert("theme".to_string(), json!("dark"));
    settings.extra.insert("custom".to_string(), json!(5));
    let value = settings.to_value();
    let map = value.as_object().expect("object");
    assert_eq!(map.get("width"), Some(&json!(1024)));
    assert_eq!(map.get("theme"), Some(&json!("auto")));
    assert_eq!(map.get("custom"), Some(&json!(5)));
    assert_eq!(map.len(), 56);
    // Unknown keys survive a save/load round trip on disk.
    let temp = TempDir::new("unknown-roundtrip");
    let path = temp.join("settings.json");
    save_settings(path.as_path(), &settings).expect("save with extras");
    let loaded = load_settings(path.as_path()).expect("reload with extras");
    assert_eq!(loaded.source, SettingsSource::File);
    assert_eq!(loaded.settings.extra.len(), 1);
    assert_eq!(loaded.settings.extra.get("custom"), Some(&json!(5)));
    assert_eq!(loaded.settings.width, 1024);
    assert_eq!(loaded.settings.theme, "auto");
    assert_eq!(
        key_set(&loaded.issues, IssueCode::UnknownKeyPreserved),
        string_set(&["custom"])
    );
}

// ---------------------------------------------------------------------------
// Corruption quarantine, backup restore and atomic save
// ---------------------------------------------------------------------------

#[test]
fn missing_settings_file_returns_defaults_without_creating_it() {
    let temp = TempDir::new("missing");
    let path = temp.join("data/settings.json");
    let outcome = load_settings(path.as_path()).expect("load missing");
    assert_eq!(outcome.source, SettingsSource::Missing);
    assert_eq!(outcome.settings, Settings::defaults());
    assert!(outcome.issues.is_empty());
    assert!(!outcome.read_only);
    assert_eq!(outcome.active_path, path);
    assert!(outcome.corrupt_copy.is_none());
    assert!(
        !path.exists(),
        "load_settings must not create a missing settings file"
    );
    assert!(!temp.join("data").exists());
}

#[test]
fn corrupt_settings_without_backup_falls_back_to_defaults() {
    let temp = TempDir::new("corrupt-none");
    let path = temp.join("data/settings.json");
    let raw = b"{ this is not valid json";
    write_bytes(&path, raw);
    let outcome = load_settings(path.as_path()).expect("load corrupt");
    assert_eq!(outcome.source, SettingsSource::CorruptFallback);
    assert_eq!(outcome.settings, Settings::defaults());
    assert_eq!(codes(&outcome.issues), vec![IssueCode::CorruptQuarantined]);
    assert_eq!(outcome.issues[0].key, None);
    assert!(outcome.issues[0].message.contains("corrupt settings file"));
    assert!(!outcome.read_only);
    assert_eq!(outcome.active_path, path);
    assert_eq!(
        fs::read(&path).unwrap(),
        raw,
        "original corrupt bytes untouched"
    );
    let copies = corrupt_copies(path.parent().expect("parent"));
    assert_eq!(copies.len(), 1, "expected one quarantine copy: {copies:?}");
    let copy = outcome.corrupt_copy.expect("corrupt_copy recorded");
    assert_eq!(copy, copies[0]);
    assert_eq!(
        fs::read(&copy).unwrap(),
        raw,
        "quarantine copy is byte-identical"
    );
    assert!(copy
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("settings.json.corrupt-"));
    assert_eq!(copy.parent(), path.parent());
    // A second corrupt load makes an additional unique copy and still leaves the original alone.
    let second = load_settings(path.as_path()).expect("load corrupt again");
    assert_eq!(second.source, SettingsSource::CorruptFallback);
    let copies_after = corrupt_copies(path.parent().expect("parent"));
    assert!(
        copies_after.len() >= 2,
        "expected a fresh quarantine copy: {copies_after:?}"
    );
    let second_copy = second.corrupt_copy.expect("second copy recorded");
    assert!(copies_after.contains(&second_copy));
    assert_ne!(second_copy, copy);
    assert_eq!(fs::read(&second_copy).unwrap(), raw);
    assert_eq!(fs::read(&path).unwrap(), raw);
    assert!(
        !backup_path(&path).exists(),
        "missing backup must not be created"
    );
}

#[test]
fn corrupt_settings_restore_valid_backup_with_issues() {
    let temp = TempDir::new("corrupt-bak");
    let path = temp.join("settings.json");
    let raw = b"[1, 2, 3]";
    write_bytes(&path, raw);
    let bak = backup_path(&path);
    let mut backup_settings = Settings::defaults();
    backup_settings.width = 1024;
    backup_settings.encoder = "libx264".to_string();
    backup_settings
        .extra
        .insert("future_key".to_string(), json!({"b": 2, "a": [1, 2]}));
    let bak_bytes = backup_settings.to_canonical_json().into_bytes();
    write_bytes(&bak, &bak_bytes);
    let outcome = load_settings(path.as_path()).expect("load backup");
    assert_eq!(outcome.source, SettingsSource::Backup);
    assert_eq!(outcome.settings, backup_settings);
    assert!(!outcome.read_only);
    assert_eq!(outcome.active_path, path);
    assert_eq!(
        codes(&outcome.issues),
        vec![
            IssueCode::CorruptQuarantined,
            IssueCode::BackupRestored,
            IssueCode::UnknownKeyPreserved,
        ]
    );
    assert_eq!(outcome.issues[1].key, None);
    assert!(outcome.issues[1].message.contains("restored from backup"));
    assert_eq!(outcome.issues[2].key.as_deref(), Some("future_key"));
    assert_eq!(fs::read(&path).unwrap(), raw, "corrupt main file untouched");
    assert_eq!(fs::read(&bak).unwrap(), bak_bytes, "backup file untouched");
    let copy = outcome.corrupt_copy.expect("quarantine copy");
    assert_eq!(fs::read(&copy).unwrap(), raw);
}

#[test]
fn corrupt_settings_reject_invalid_backup() {
    let temp = TempDir::new("corrupt-bad-bak");
    let path = temp.join("settings.json");
    write_bytes(&path, b"{broken");
    let bak = backup_path(&path);
    write_bytes(&bak, b"not json in backup");
    let outcome = load_settings(path.as_path()).expect("load");
    assert_eq!(outcome.source, SettingsSource::CorruptFallback);
    assert_eq!(outcome.settings, Settings::defaults());
    assert_eq!(
        codes(&outcome.issues),
        vec![IssueCode::CorruptQuarantined, IssueCode::BackupRejected]
    );
    assert_eq!(outcome.issues[1].key, None);
    assert!(outcome.issues[1].message.contains("backup"));
    assert!(!outcome.read_only);
    assert_eq!(fs::read(&path).unwrap(), b"{broken");
    assert_eq!(
        fs::read(&bak).unwrap(),
        b"not json in backup",
        "invalid backup left untouched"
    );
    let copies = corrupt_copies(temp.path());
    assert_eq!(
        copies.len(),
        1,
        "only the main file is quarantined: {copies:?}"
    );
    let copy = outcome.corrupt_copy.expect("quarantine copy");
    assert_eq!(fs::read(&copy).unwrap(), b"{broken");
}

#[test]
fn backup_read_only_and_malformed_schema_become_corrupt() {
    let temp = TempDir::new("corrupt-bak-ro");
    let path = temp.join("settings.json");
    write_bytes(&path, b"oops");
    let bak = backup_path(&path);
    write_bytes(&bak, br#"{"schema_version": 4, "width": 800}"#);
    let outcome = load_settings(path.as_path()).expect("load higher backup");
    assert_eq!(outcome.source, SettingsSource::Backup);
    assert!(outcome.read_only);
    assert_eq!(outcome.settings.schema_version, 4);
    assert_eq!(outcome.settings.width, 800);
    assert_eq!(
        codes(&outcome.issues),
        vec![
            IssueCode::CorruptQuarantined,
            IssueCode::BackupRestored,
            IssueCode::HigherSchemaReadOnly,
        ]
    );
    // Higher-schema main file is returned read-only with its version intact.
    let ro_path = temp.join("ro/settings.json");
    write_json(&ro_path, &json!({"schema_version": 2, "width": 800}));
    let before = fs::read(&ro_path).unwrap();
    let outcome = load_settings(ro_path.as_path()).expect("load higher");
    assert_eq!(outcome.source, SettingsSource::File);
    assert!(outcome.read_only);
    assert_eq!(outcome.settings.schema_version, 2);
    assert_eq!(outcome.settings.width, 800);
    assert_eq!(
        codes(&outcome.issues),
        vec![IssueCode::HigherSchemaReadOnly]
    );
    assert_eq!(outcome.issues[0].key.as_deref(), Some("schema_version"));
    assert_eq!(fs::read(&ro_path).unwrap(), before);
    // Malformed schema_version shapes and non-object roots are corrupt files for load_settings.
    let bad_files: &[(&str, &[u8])] = &[
        ("schema-string", br#"{"schema_version": "2"}"#),
        ("schema-float", br#"{"schema_version": 1.5}"#),
        ("schema-negative", br#"{"schema_version": -1}"#),
        ("array-root", b"[1, 2]"),
        ("bad-utf8", &[0xFF, 0xFE, 0x00, 0x01]),
        ("empty", b""),
    ];
    for (name, bytes) in bad_files {
        let bad_path = temp.join(&format!("bad-{name}/settings.json"));
        write_bytes(&bad_path, bytes);
        let outcome = load_settings(bad_path.as_path()).expect("corrupt load should not fail");
        assert_eq!(outcome.source, SettingsSource::CorruptFallback, "{name}");
        assert_eq!(outcome.settings, Settings::defaults(), "{name}");
        assert_eq!(
            codes(&outcome.issues),
            vec![IssueCode::CorruptQuarantined],
            "{name}"
        );
        assert_eq!(
            fs::read(&bad_path).unwrap(),
            *bytes,
            "{name}: original bytes untouched"
        );
        let copy = outcome.corrupt_copy.expect("quarantine copy recorded");
        assert_eq!(fs::read(&copy).unwrap(), *bytes, "{name}: copy is exact");
    }
    // A UTF-8 BOM before valid JSON is accepted.
    let bom_path = temp.join("bom/settings.json");
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(br#"{"schema_version": 1, "width": 800}"#);
    write_bytes(&bom_path, &with_bom);
    let outcome = load_settings(bom_path.as_path()).expect("bom load");
    assert_eq!(outcome.source, SettingsSource::File);
    assert_eq!(outcome.settings.width, 800);
    assert!(outcome.issues.is_empty());
}

#[test]
fn save_creates_backup_and_atomic_file() {
    let temp = TempDir::new("save");
    let path = temp.join("nested/data/settings.json");
    let mut first = Settings::defaults();
    first.width = 1600;
    let outcome = save_settings(path.as_path(), &first).expect("save first");
    assert_eq!(outcome.path, path);
    assert!(
        outcome.backup_path.is_none(),
        "first save has no previous file to back up"
    );
    let first_bytes = fs::read(&path).expect("read saved");
    assert_eq!(first_bytes, first.to_canonical_json().as_bytes());
    assert_eq!(outcome.bytes_written, first_bytes.len());
    assert!(!backup_path(&path).exists());
    let mut second = first.clone();
    second.width = 1280;
    second.theme = "dark".to_string();
    let outcome = save_settings(path.as_path(), &second).expect("save second");
    assert_eq!(
        outcome.backup_path.as_deref(),
        Some(backup_path(&path).as_path())
    );
    assert_eq!(
        fs::read(backup_path(&path)).expect("read backup"),
        first_bytes,
        "backup holds the exact previous main file bytes"
    );
    let second_bytes = second.to_canonical_json().into_bytes();
    assert_eq!(fs::read(&path).expect("read main"), second_bytes);
    assert_eq!(outcome.bytes_written, second_bytes.len());
    let loaded = load_settings(path.as_path()).expect("load");
    assert_eq!(loaded.source, SettingsSource::File);
    assert_eq!(loaded.settings, second);
    assert!(loaded.issues.is_empty());
    // No stray temporary files remain next to the settings file.
    let leftovers: Vec<PathBuf> = fs::read_dir(path.parent().expect("parent"))
        .expect("read dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|candidate| {
            candidate
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".settings-") && name.ends_with(".tmp"))
        })
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary files left behind: {leftovers:?}"
    );
}

#[test]
fn save_never_backs_up_a_corrupt_main_file() {
    let temp = TempDir::new("save-corrupt");
    let path = temp.join("settings.json");
    write_bytes(&path, b"{broken");
    let settings = Settings::defaults();
    let outcome = save_settings(path.as_path(), &settings).expect("save over corrupt");
    assert!(outcome.backup_path.is_none());
    assert!(
        !backup_path(&path).exists(),
        "corrupt main must not become a backup"
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        settings.to_canonical_json().as_bytes()
    );
    // An existing backup is left untouched when the main file is corrupt.
    write_bytes(&path, b"not json either");
    write_bytes(&backup_path(&path), b"previous backup");
    let outcome = save_settings(path.as_path(), &settings).expect("save over corrupt again");
    assert!(outcome.backup_path.is_none());
    assert_eq!(fs::read(backup_path(&path)).unwrap(), b"previous backup");
    assert_eq!(
        fs::read(&path).unwrap(),
        settings.to_canonical_json().as_bytes()
    );
    // A JSON non-object main file is not backed up either.
    write_bytes(&path, b"[1, 2, 3]");
    let outcome = save_settings(path.as_path(), &settings).expect("save over array");
    assert!(outcome.backup_path.is_none());
    assert_eq!(fs::read(backup_path(&path)).unwrap(), b"previous backup");
}

#[test]
fn save_refuses_read_only_and_malformed_schema_versions() {
    let temp = TempDir::new("save-readonly");
    let path = temp.join("settings.json");
    let original = Settings::defaults();
    save_settings(path.as_path(), &original).expect("initial save");
    let before = fs::read(&path).unwrap();
    let mut newer = original.clone();
    newer.schema_version = 2;
    let err = save_settings(path.as_path(), &newer).expect_err("schema 2 must be read-only");
    match &err {
        DxError::ReadOnly {
            path: err_path,
            found,
            supported,
        } => {
            assert_eq!(err_path, &path);
            assert_eq!(*found, 2);
            assert_eq!(*supported, 1);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let text = err.to_string();
    assert!(text.contains("read-only"), "{text}");
    assert!(text.contains("schema version 2"), "{text}");
    assert_eq!(
        fs::read(&path).unwrap(),
        before,
        "main file must stay unchanged"
    );
    assert!(!backup_path(&path).exists(), "no backup on rejected save");
    for bad in [0u32, 3, u32::MAX] {
        let mut settings = original.clone();
        settings.schema_version = bad;
        let err = save_settings(path.as_path(), &settings).expect_err("schema mismatch must fail");
        if bad == 0 {
            assert!(matches!(err, DxError::InvalidInput(_)), "{err:?}");
        } else {
            assert!(matches!(err, DxError::ReadOnly { .. }), "{err:?}");
        }
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!backup_path(&path).exists());
}

#[test]
fn concurrent_saves_serialize_and_leave_valid_files() {
    let temp = TempDir::new("concurrent");
    let path = temp.join("settings.json");
    let initial = Settings::defaults();
    save_settings(path.as_path(), &initial).expect("initial save");
    let writers = 4usize;
    let per_writer = 8usize;
    let readers = 2usize;
    let barrier = Arc::new(Barrier::new(writers + readers));
    let mut valid: BTreeSet<u32> = BTreeSet::new();
    valid.insert(initial.width);
    let mut handles = Vec::new();
    for writer in 0..writers {
        let widths: Vec<u32> = (0..per_writer)
            .map(|i| 2000 + writer as u32 * 100 + i as u32)
            .collect();
        valid.extend(widths.iter().copied());
        let path = path.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            for width in widths {
                let mut settings = Settings::defaults();
                settings.width = width;
                let outcome = save_settings(path.as_path(), &settings).expect("concurrent save");
                assert_eq!(outcome.path, path);
                assert_eq!(outcome.bytes_written, settings.to_canonical_json().len());
                if outcome.backup_path.is_some() {
                    assert_eq!(outcome.backup_path, Some(backup_path(&path)));
                }
            }
        }));
    }
    let valid = Arc::new(valid);
    for _ in 0..readers {
        let path = path.clone();
        let barrier = Arc::clone(&barrier);
        let valid = Arc::clone(&valid);
        handles.push(thread::spawn(move || {
            barrier.wait();
            for _ in 0..40 {
                let outcome = load_settings(path.as_path()).expect("concurrent load");
                assert_eq!(outcome.source, SettingsSource::File);
                assert!(
                    outcome.issues.is_empty(),
                    "unexpected issues: {:?}",
                    outcome.issues
                );
                assert!(
                    valid.contains(&outcome.settings.width),
                    "width {} not in expected set",
                    outcome.settings.width
                );
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker thread should not panic");
    }
    let outcome = load_settings(path.as_path()).expect("final load");
    assert!(valid.contains(&outcome.settings.width));
    assert_eq!(
        fs::read(&path).unwrap(),
        outcome.settings.to_canonical_json().as_bytes(),
        "main file must equal canonical JSON of the loaded settings"
    );
    let backup_bytes = fs::read(backup_path(&path)).expect("backup exists after concurrent saves");
    let backup_value: Value = serde_json::from_slice(&backup_bytes).expect("backup is valid JSON");
    assert_eq!(backup_value["schema_version"], json!(1));
    assert!(backup_value.as_object().unwrap().contains_key("width"));
    let leftovers: Vec<PathBuf> = fs::read_dir(temp.path())
        .expect("read dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|candidate| {
            candidate
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".settings-") && name.ends_with(".tmp"))
        })
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary files left behind: {leftovers:?}"
    );
}

// ---------------------------------------------------------------------------
// Path resolver, old data directory migration and TEMP cleanup
// ---------------------------------------------------------------------------

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map_or_else(
        || std::ffi::OsString::from("settings.json"),
        |n| n.to_os_string(),
    );
    name.push(".bak");
    path.with_file_name(name)
}

fn make_env(
    root: &Path,
    home: Option<&Path>,
    local: Option<&Path>,
    temp: Option<&Path>,
    env_data: Option<&Path>,
) -> PathEnvironment {
    PathEnvironment {
        root: root.to_path_buf(),
        home_dir: home.map(Path::to_path_buf),
        local_app_data: local.map(Path::to_path_buf),
        temp_dir: temp.map(Path::to_path_buf),
        env_data_dir: env_data.map(Path::to_path_buf),
    }
}

#[test]
fn path_constants_match_contract() {
    assert_eq!(SETTINGS_FILE, "settings.json");
    assert_eq!(LOG_FILE, "DroidExtend.log");
    assert_eq!(WRITE_PROBE_FILE, ".de-write-test");
    assert_eq!(LEGACY_SETTINGS_DIR, ".droidextend");
    assert_eq!(POINTER_DIR, "DroidExtend");
    assert_eq!(POINTER_FILE, "data_dir.txt");
    assert_eq!(BOOT_LOG_DIR, "logs");
    assert_eq!(BOOT_LOG_FILE, "boot.log");
    assert_eq!(FALLBACK_BOOT_LOG_FILE, "DroidExtend-boot.log");
    assert_eq!(
        OLD_DATA_FILES,
        [
            "settings.json",
            "DroidExtend.log",
            "vdd_off.log",
            "vdd_install.log"
        ]
    );
    assert_eq!(
        OLD_TEMP_ITEMS,
        [
            "droidextend_update",
            "droidextend_vdd_elevate.ps1",
            "droidextend_vdd_restart.ps1",
            "droidextend_vdd_toggle.ps1"
        ]
    );
    let program = program_dir();
    assert!(
        program.is_absolute(),
        "program_dir must be absolute: {program:?}"
    );
}

#[test]
fn is_usable_data_dir_requires_a_writable_directory() {
    let temp = TempDir::new("usable");
    let dir = temp.join("data");
    fs::create_dir_all(&dir).expect("create dir");
    assert!(is_usable_data_dir(&dir));
    assert!(
        !dir.join(WRITE_PROBE_FILE).exists(),
        "probe file must be removed"
    );
    assert!(!is_usable_data_dir(&temp.join("missing")));
    assert!(
        !temp.join("missing").exists(),
        "probe must not create missing dirs"
    );
    let file = temp.join("file.txt");
    write_bytes(&file, b"x");
    assert!(!is_usable_data_dir(&file), "a plain file is not a data dir");
}

#[test]
fn path_resolver_prefers_usable_env_data_dir() {
    let temp = TempDir::new("resolver");
    let root = temp.join("root");
    let home = temp.join("home");
    let env_dir = temp.join("env-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&env_dir).unwrap();
    // Without DROIDEXTEND_HOME the repo/root directory is used.
    let resolver = PathResolver::new(make_env(&root, Some(&home), None, None, None));
    assert_eq!(resolver.root(), root.as_path());
    assert_eq!(resolver.data_dir(), root.as_path());
    assert_eq!(resolver.settings_path(), root.join("settings.json"));
    assert_eq!(resolver.log_path(), root.join("DroidExtend.log"));
    // Usable override wins.
    let resolver = PathResolver::new(make_env(&root, Some(&home), None, None, Some(&env_dir)));
    assert_eq!(resolver.data_dir(), env_dir.as_path());
    assert_eq!(resolver.settings_path(), env_dir.join("settings.json"));
    assert_eq!(resolver.log_path(), env_dir.join("DroidExtend.log"));
    // Unusable override falls back to root and is never created.
    let missing_override = temp.join("no-such-override");
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        None,
        None,
        Some(&missing_override),
    ));
    assert_eq!(resolver.data_dir(), root.as_path());
    assert!(!missing_override.exists());
    // Legacy settings path comes from home.
    assert_eq!(
        resolver.legacy_settings_path(),
        Some(home.join(".droidextend/settings.json"))
    );
    let no_home = PathResolver::new(make_env(&root, None, None, None, None));
    assert_eq!(no_home.legacy_settings_path(), None);
}

#[test]
fn path_resolver_pointer_and_boot_log_candidates() {
    let temp = TempDir::new("candidates");
    let root = temp.join("root");
    let home = temp.join("home");
    let local = temp.join("local");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&local).unwrap();
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        Some(&local),
        Some(&temp.join("tmp")),
        None,
    ));
    assert_eq!(
        resolver.pointer_candidates(),
        vec![
            local.join("DroidExtend/data_dir.txt"),
            home.join("DroidExtend/data_dir.txt")
        ]
    );
    assert_eq!(resolver.old_data_pointer(), None);
    fs::create_dir_all(local.join("DroidExtend")).unwrap();
    write_bytes(&local.join("DroidExtend/data_dir.txt"), b"C:/whatever\n");
    assert_eq!(
        resolver.old_data_pointer(),
        Some(local.join("DroidExtend/data_dir.txt"))
    );
    let boot = resolver.boot_log_candidates();
    assert_eq!(boot[0], root.join("logs/boot.log"));
    assert_eq!(boot[1], temp.join("tmp/DroidExtend-boot.log"));
    // Without temp_dir the fallback boot log goes to home, then root.
    let resolver = PathResolver::new(make_env(&root, Some(&home), None, None, None));
    let boot = resolver.boot_log_candidates();
    assert_eq!(boot[1], home.join("DroidExtend-boot.log"));
    let resolver = PathResolver::new(make_env(&root, None, None, None, None));
    let boot = resolver.boot_log_candidates();
    assert_eq!(boot[1], root.join("DroidExtend-boot.log"));
    // Identical LOCALAPPDATA and home dedupe pointer candidates.
    let resolver = PathResolver::new(make_env(&root, Some(&home), Some(&home), None, None));
    assert_eq!(resolver.pointer_candidates().len(), 1);
}

#[test]
fn path_resolver_data_dir_is_cached_across_clones() {
    let temp = TempDir::new("cache");
    let root = temp.join("root");
    let env_dir = temp.join("env");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&env_dir).unwrap();
    let resolver = PathResolver::new(make_env(&root, None, None, None, None));
    assert_eq!(resolver.data_dir(), root.as_path());
    let clone = resolver.clone();
    assert_eq!(clone.data_dir(), root.as_path());
    // Usable override resolves, an unusable one is ignored.
    let other = PathResolver::new(make_env(&root, None, None, None, Some(&env_dir)));
    assert_eq!(other.data_dir(), env_dir.as_path());
    assert_eq!(resolver.data_dir(), root.as_path());
}

#[test]
fn clean_old_temp_removes_only_known_items() {
    let temp = TempDir::new("clean-temp");
    let tmp = temp.join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    write_bytes(&tmp.join("droidextend_update"), b"file");
    fs::create_dir_all(tmp.join("droidextend_vdd_elevate.ps1")).unwrap();
    write_bytes(
        &tmp.join("droidextend_vdd_elevate.ps1/nested.txt"),
        b"nested",
    );
    write_bytes(&tmp.join("keep.txt"), b"keep");
    fs::create_dir_all(tmp.join("droidextend_update_dir")).unwrap();
    let resolver = PathResolver::new(make_env(&temp.join("root"), None, None, Some(&tmp), None));
    let report = resolver.clean_old_temp();
    assert_eq!(report.temp_dir.as_deref(), Some(tmp.as_path()));
    assert_eq!(
        report.removed,
        vec!["droidextend_update", "droidextend_vdd_elevate.ps1"]
    );
    assert!(
        report.failed.is_empty(),
        "unexpected failures: {:?}",
        report.failed
    );
    assert!(!tmp.join("droidextend_update").exists());
    assert!(!tmp.join("droidextend_vdd_elevate.ps1").exists());
    assert!(tmp.join("keep.txt").exists());
    assert!(tmp.join("droidextend_update_dir").exists());
    // Second run finds nothing and reports an empty cleanup.
    let report = resolver.clean_old_temp();
    assert!(report.removed.is_empty());
    assert!(report.failed.is_empty());
    // Without a temp dir the report is empty and does nothing.
    let resolver = PathResolver::new(make_env(&temp.join("root"), None, None, None, None));
    let report = resolver.clean_old_temp();
    assert_eq!(report.temp_dir, None);
    assert!(report.removed.is_empty());
    assert!(report.failed.is_empty());
}

#[test]
fn migrate_old_data_dir_copies_files_and_removes_pointer() {
    let temp = TempDir::new("old-migrate");
    let root = temp.join("root");
    let local = temp.join("local");
    let old_dir = temp.join("old-data");
    let target = temp.join("new-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&old_dir).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::create_dir_all(local.join("DroidExtend")).unwrap();
    write_bytes(&old_dir.join("settings.json"), b"{\"width\": 1280}");
    write_bytes(&old_dir.join("DroidExtend.log"), b"log");
    write_bytes(&old_dir.join("vdd_off.log"), b"off");
    // vdd_install.log intentionally missing.
    let pointer = local.join("DroidExtend/data_dir.txt");
    let mut pointer_bytes = vec![0xEF, 0xBB, 0xBF];
    pointer_bytes.extend_from_slice(old_dir.to_string_lossy().as_bytes());
    pointer_bytes.extend_from_slice(b"  \r\n");
    write_bytes(&pointer, &pointer_bytes);
    let resolver = PathResolver::new(make_env(
        &root,
        None,
        Some(&local),
        Some(&temp.join("tmp")),
        Some(&target),
    ));
    let report = resolver.migrate_old_data_dir().expect("migrate old data");
    assert_eq!(report.pointer_path.as_deref(), Some(pointer.as_path()));
    assert_eq!(report.source_dir.as_deref(), Some(old_dir.as_path()));
    assert_eq!(report.target_dir.as_deref(), Some(target.as_path()));
    assert_eq!(
        report.moved,
        vec!["settings.json", "DroidExtend.log", "vdd_off.log"]
    );
    assert_eq!(report.skipped_existing, Vec::<String>::new());
    assert_eq!(report.skipped_missing, vec!["vdd_install.log"]);
    assert!(
        report.failed.is_empty(),
        "unexpected failures: {:?}",
        report.failed
    );
    assert!(report.pointer_removed);
    assert_eq!(report.pointer_error, None);
    assert!(!report.pointer_kept());
    assert!(!report.has_failures());
    assert!(!pointer.exists(), "pointer removed after a clean migration");
    assert_eq!(
        fs::read(target.join("settings.json")).unwrap(),
        b"{\"width\": 1280}"
    );
    assert_eq!(fs::read(target.join("DroidExtend.log")).unwrap(), b"log");
    assert_eq!(fs::read(target.join("vdd_off.log")).unwrap(), b"off");
    // Source files are copied, never moved.
    assert!(old_dir.join("settings.json").exists());
    assert!(!target.join("vdd_install.log").exists());
    // A second run has no pointer and is a no-op.
    let again = resolver.migrate_old_data_dir().expect("second migrate");
    assert_eq!(again.pointer_path, None);
    assert!(again.moved.is_empty());
    assert!(!again.has_failures());
}

#[test]
fn migrate_old_data_dir_never_overwrites_existing_target_files() {
    let temp = TempDir::new("old-existing");
    let root = temp.join("root");
    let home = temp.join("home");
    let old_dir = temp.join("old-data");
    let target = temp.join("new-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join("DroidExtend")).unwrap();
    fs::create_dir_all(&old_dir).unwrap();
    fs::create_dir_all(&target).unwrap();
    write_bytes(&old_dir.join("settings.json"), b"old");
    write_bytes(&old_dir.join("DroidExtend.log"), b"old-log");
    write_bytes(&target.join("settings.json"), b"new");
    let pointer = home.join("DroidExtend/data_dir.txt");
    write_bytes(&pointer, old_dir.to_string_lossy().as_bytes());
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        None,
        Some(&temp.join("tmp")),
        Some(&target),
    ));
    let report = resolver.migrate_old_data_dir().expect("migrate");
    assert_eq!(report.moved, vec!["DroidExtend.log"]);
    assert_eq!(report.skipped_existing, vec!["settings.json"]);
    assert_eq!(
        report.skipped_missing,
        vec!["vdd_off.log", "vdd_install.log"]
    );
    assert!(report.failed.is_empty());
    assert!(report.pointer_removed);
    assert_eq!(fs::read(target.join("settings.json")).unwrap(), b"new");
    assert_eq!(
        fs::read(target.join("DroidExtend.log")).unwrap(),
        b"old-log"
    );
    assert!(!pointer.exists());
}

#[test]
fn migrate_old_data_dir_handles_missing_empty_same_and_missing_source() {
    let temp = TempDir::new("old-edge");
    let root = temp.join("root");
    let home = temp.join("home");
    let target = temp.join("new-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join("DroidExtend")).unwrap();
    fs::create_dir_all(&target).unwrap();
    let pointer = home.join("DroidExtend/data_dir.txt");
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        None,
        Some(&temp.join("tmp")),
        Some(&target),
    ));
    // Empty pointer content: all data files skipped, pointer removed.
    write_bytes(&pointer, b"   \n");
    let report = resolver.migrate_old_data_dir().expect("empty pointer");
    assert_eq!(report.pointer_path.as_deref(), Some(pointer.as_path()));
    assert_eq!(report.skipped_missing, OLD_DATA_FILES.to_vec());
    assert!(report.moved.is_empty());
    assert!(report.pointer_removed);
    assert!(!pointer.exists());
    // Pointer to a directory that does not exist: all files skipped, pointer removed.
    write_bytes(&pointer, temp.join("gone").to_string_lossy().as_bytes());
    let report = resolver.migrate_old_data_dir().expect("missing source");
    assert_eq!(report.skipped_missing, OLD_DATA_FILES.to_vec());
    assert!(report.pointer_removed);
    assert!(!pointer.exists());
    // Pointer to the same directory as target: pointer removed without copying.
    write_bytes(&pointer, target.to_string_lossy().as_bytes());
    write_bytes(&target.join("settings.json"), b"keep");
    let report = resolver.migrate_old_data_dir().expect("same dir");
    assert_eq!(report.source_dir.as_deref(), Some(target.as_path()));
    assert!(report.moved.is_empty());
    assert!(report.skipped_existing.is_empty());
    assert!(report.skipped_missing.is_empty());
    assert!(report.pointer_removed);
    assert!(!pointer.exists());
    assert_eq!(fs::read(target.join("settings.json")).unwrap(), b"keep");
}

#[test]
fn migrate_old_data_dir_failure_keeps_pointer() {
    let temp = TempDir::new("old-fail");
    let root = temp.join("root");
    let home = temp.join("home");
    let old_dir = temp.join("old-data");
    let target = temp.join("new-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join("DroidExtend")).unwrap();
    fs::create_dir_all(&old_dir).unwrap();
    fs::create_dir_all(&target).unwrap();
    // Non-regular source file makes the item fail; the pointer must stay.
    fs::create_dir_all(old_dir.join("settings.json")).unwrap();
    write_bytes(&old_dir.join("DroidExtend.log"), b"log");
    let pointer = home.join("DroidExtend/data_dir.txt");
    write_bytes(&pointer, old_dir.to_string_lossy().as_bytes());
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        None,
        Some(&temp.join("tmp")),
        Some(&target),
    ));
    let report = resolver
        .migrate_old_data_dir()
        .expect("migrate with failure");
    assert_eq!(report.moved, vec!["DroidExtend.log"]);
    assert_eq!(
        report.skipped_missing,
        vec!["vdd_off.log", "vdd_install.log"]
    );
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].name, "settings.json");
    assert!(report.failed[0].message.contains("not a regular file"));
    assert!(report.has_failures());
    assert!(!report.pointer_removed);
    assert!(report.pointer_kept());
    assert!(pointer.exists(), "pointer is kept when an item fails");
}

#[test]
fn migrate_old_data_dir_unreadable_pointer_is_reported() {
    let temp = TempDir::new("old-bad-ptr");
    let root = temp.join("root");
    let home = temp.join("home");
    let target = temp.join("new-data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join("DroidExtend")).unwrap();
    fs::create_dir_all(&target).unwrap();
    let pointer = home.join("DroidExtend/data_dir.txt");
    // A directory at the pointer path cannot be read as a file.
    fs::create_dir_all(&pointer).unwrap();
    let resolver = PathResolver::new(make_env(
        &root,
        Some(&home),
        None,
        Some(&temp.join("tmp")),
        Some(&target),
    ));
    let report = resolver.migrate_old_data_dir().expect("bad pointer");
    assert_eq!(report.pointer_path.as_deref(), Some(pointer.as_path()));
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].name, "data_dir.txt");
    assert!(report.pointer_error.is_some());
    assert!(!report.pointer_removed);
    assert!(pointer.exists());
}

// ---------------------------------------------------------------------------
// Logger rotation and levels
// ---------------------------------------------------------------------------

fn test_log_options(min_level: Level, max_bytes: u64, unix_ms: u64) -> LogOptions {
    LogOptions {
        min_level,
        console: false,
        max_bytes,
        clock: Some(Arc::new(FixedClock::with_monotonic(unix_ms, 0))),
        ..LogOptions::default()
    }
}

#[test]
fn log_options_default_and_level_parsing() {
    let options = LogOptions::default();
    assert_eq!(options.min_level, Level::Info);
    assert!(!options.console);
    assert_eq!(options.max_bytes, DEFAULT_MAX_BYTES);
    assert_eq!(DEFAULT_MAX_BYTES, 2 * 1024 * 1024);
    assert!(options.clock.is_none());
    assert_eq!(Level::Debug.as_str(), "DEBUG");
    assert_eq!(Level::Info.as_str(), "INFO");
    assert_eq!(Level::Warn.as_str(), "WARN");
    assert_eq!(Level::Error.as_str(), "ERROR");
    assert_eq!(Level::parse("debug"), Some(Level::Debug));
    assert_eq!(Level::parse("INFO"), Some(Level::Info));
    assert_eq!(Level::parse("warn"), Some(Level::Warn));
    assert_eq!(Level::parse(" Warn "), None);
    assert_eq!(Level::parse("warn "), None);
    assert_eq!(Level::parse("error"), Some(Level::Error));
    assert_eq!(Level::parse("trace"), None);
    assert!(Level::Debug < Level::Info);
    assert!(Level::Info < Level::Warn);
    assert!(Level::Warn < Level::Error);
}

#[test]
fn logger_writes_header_filtered_entries_and_blocks() {
    let temp = TempDir::new("log");
    let path = temp.join("logs/DroidExtend.log");
    let logger = Logger::open(
        path.as_path(),
        "dx-test",
        test_log_options(Level::Info, DEFAULT_MAX_BYTES, 1_700_000_000_123),
    );
    assert_eq!(logger.path(), path.as_path());
    assert!(logger.is_file_open());
    assert_eq!(logger.last_error(), None);
    logger.info("hello");
    logger.debug("hidden");
    logger.warn("careful");
    logger.error("boom");
    logger.line("raw line");
    logger.write_block("block one\nblock two");
    logger.write_block("already newline\n");
    logger.flush();
    let text = fs::read_to_string(&path).expect("read log");
    let expected = concat!(
        "\n=== 2023-11-14 22:13:20 dx-test ===\n",
        "22:13:20 [INFO] hello\n",
        "22:13:20 [WARN] careful\n",
        "22:13:20 [ERROR] boom\n",
        "22:13:20 raw line\n",
        "block one\nblock two\n",
        "already newline\n",
    );
    assert_eq!(text, expected);
    logger.close();
    assert!(!logger.is_file_open());
    logger.error("after close");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        expected,
        "closed logger writes nothing"
    );
    // Reopening appends another session header.
    let logger = Logger::open(
        path.as_path(),
        "",
        test_log_options(Level::Info, DEFAULT_MAX_BYTES, 1_700_000_000_123),
    );
    logger.info("second");
    logger.close();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with(expected),
        "previous contents preserved: {text:?}"
    );
    assert!(text.contains("=== 2023-11-14 22:13:20 DroidExtend ==="));
    assert!(text.ends_with("22:13:20 [INFO] second\n"));
}

#[test]
fn logger_rotates_when_existing_file_exceeds_max_bytes() {
    let temp = TempDir::new("log-rotate");
    let path = temp.join("DroidExtend.log");
    let oversized = vec![b'x'; 100];
    write_bytes(&path, &oversized);
    write_bytes(&temp.join("DroidExtend.log.1"), b"stale rotation");
    let logger = Logger::open(
        path.as_path(),
        "rotate",
        test_log_options(Level::Debug, 80, 1_700_000_000_123),
    );
    logger.debug("first");
    logger.close();
    let rotated = temp.join("DroidExtend.log.1");
    assert_eq!(
        fs::read(&rotated).unwrap(),
        oversized,
        "existing oversized log rotates to .1 replacing a stale .1"
    );
    let text = fs::read_to_string(&path).expect("new log");
    let expected = "\n=== 2023-11-14 22:13:20 rotate ===\n22:13:20 [DEBUG] first\n";
    assert_eq!(text, expected);
    // A file below the threshold is appended to, not rotated away.
    write_bytes(&path, b"abc");
    let logger = Logger::open(
        path.as_path(),
        "rotate",
        test_log_options(Level::Debug, 100, 1_700_000_000_123),
    );
    logger.info("appended");
    logger.close();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("abc\n=== 2023-11-14 22:13:20 rotate ===\n"),
        "{text:?}"
    );
    assert!(text.contains("[INFO] appended"));
    assert_eq!(
        fs::read(&rotated).unwrap(),
        oversized,
        "old .1 kept unless rotated"
    );
}

#[test]
fn logger_rotates_while_writing_past_the_cap() {
    let temp = TempDir::new("log-cap");
    let path = temp.join("DroidExtend.log");
    let logger = Logger::open(
        path.as_path(),
        "cap",
        test_log_options(Level::Info, 40, 1_700_000_000_123),
    );
    for index in 0..4 {
        logger.info(&format!("entry-{index}"));
    }
    logger.close();
    let rotated = temp.join("DroidExtend.log.1");
    assert!(
        rotated.exists(),
        "a rotation must occur for oversized writes"
    );
    let current = fs::read_to_string(&path).unwrap();
    assert!(
        current.contains("entry-3"),
        "latest entry in current file: {current:?}"
    );
    assert!(!current.contains("entry-2"));
    let previous = fs::read_to_string(&rotated).unwrap();
    assert!(
        previous.contains("entry-2"),
        "previous generation rotated to .1: {previous:?}"
    );
    assert!(!previous.contains("entry-3"));
}

#[test]
fn logger_reports_unusable_path_without_panicking() {
    let temp = TempDir::new("log-broken");
    let dir_path = temp.join("logs/DroidExtend.log");
    fs::create_dir_all(&dir_path).unwrap();
    let logger = Logger::open(dir_path.as_path(), "broken", LogOptions::default());
    assert!(!logger.is_file_open());
    let error = logger.last_error().expect("last_error recorded");
    assert!(error.contains("open"), "error text: {error}");
    logger.info("ignored");
    logger.error("ignored too");
    logger.write_block("block");
    logger.flush();
    logger.close();
    assert!(logger.last_error().is_some());
    assert!(dir_path.is_dir(), "existing directory untouched");
}

// ---------------------------------------------------------------------------
// Clock and UTC formatting
// ---------------------------------------------------------------------------

#[test]
fn utc_datetime_formatting_matches_contract() {
    assert_eq!(format_utc(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(format_log_timestamp(0), "1970-01-01 00:00:00");
    assert_eq!(format_log_time(0), "00:00:00");
    assert_eq!(format_utc(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
    assert_eq!(
        format_log_timestamp(1_700_000_000_123),
        "2023-11-14 22:13:20"
    );
    assert_eq!(format_log_time(1_700_000_000_123), "22:13:20");
    assert_eq!(format_log_timestamp(951_827_696_000), "2000-02-29 12:34:56");
    let dt = UtcDateTime::from_unix_ms(1_700_000_000_123);
    assert_eq!(dt.year, 2023);
    assert_eq!(dt.month, 11);
    assert_eq!(dt.day, 14);
    assert_eq!(dt.hour, 22);
    assert_eq!(dt.minute, 13);
    assert_eq!(dt.second, 20);
    assert_eq!(dt.millisecond, 123);
    assert_eq!(dt.to_iso8601(), format_utc(1_700_000_000_123));
    assert_eq!(
        dt.to_log_timestamp(),
        format_log_timestamp(1_700_000_000_123)
    );
    assert_eq!(dt.to_log_time(), format_log_time(1_700_000_000_123));
}

#[test]
fn fixed_clock_controls_time() {
    let clock = FixedClock::new(1_000);
    assert_eq!(clock.now_unix_ms(), 1_000);
    assert_eq!(clock.now_monotonic_ms(), 0);
    clock.set_unix_ms(5_000);
    assert_eq!(clock.now_unix_ms(), 5_000);
    clock.advance_ms(250);
    assert_eq!(clock.now_unix_ms(), 5_250);
    assert_eq!(clock.now_monotonic_ms(), 250);
    assert_eq!(clock.unix_ms(), 5_250);
    assert_eq!(clock.monotonic_ms(), 250);
    let other = FixedClock::with_monotonic(10, 7);
    assert_eq!(other.now_unix_ms(), 10);
    assert_eq!(other.now_monotonic_ms(), 7);
    let system = SystemClock;
    assert!(system.now_unix_ms() > 1_600_000_000_000);
    assert!(dx_core::clock::now_unix_ms() > 1_600_000_000_000);
    let _ = dx_core::clock::monotonic_ms();
}

// ---------------------------------------------------------------------------
// Version parsing and ordering
// ---------------------------------------------------------------------------

#[test]
fn version_parse_accepts_release_and_prerelease_forms() {
    let release: Version = "3.0.0".parse().expect("release");
    assert_eq!((release.major, release.minor, release.patch), (3, 0, 0));
    assert_eq!(release.pre, "");
    assert!(!release.is_prerelease());
    assert_eq!(release.to_string(), "3.0.0");
    let pre = Version::parse("3.0.0-beta.1").expect("prerelease");
    assert!(pre.is_prerelease());
    assert_eq!(pre.pre, "beta.1");
    assert_eq!(pre.to_string(), "3.0.0-beta.1");
    assert_eq!(Version::parse("v3.0.0").unwrap(), release);
    assert_eq!(Version::parse(" V3.0.0 ").unwrap(), release);
    let current = Version::current();
    assert_eq!(current.to_string(), dx_core::VERSION);
    assert!(current.is_prerelease());
    assert_eq!(Version::parse("2.4.9").unwrap().to_string(), "2.4.9");
}

#[test]
fn version_parse_rejects_invalid_forms() {
    let invalid = [
        "",
        "3",
        "3.0",
        "3.0.0.1",
        "3.0.0+build",
        "abc",
        "3.0.0-",
        "3.0.0-beta..1",
        "3.0.0-beta.",
        "3.0.0 beta",
        "3.0.-1",
        "3.0.0-beta_1",
        "-3.0.0",
        "3.x.0",
    ];
    for raw in invalid {
        let result = Version::parse(raw);
        assert!(result.is_err(), "expected parse failure for {raw:?}");
        assert!(
            matches!(result, Err(DxError::InvalidInput(_))),
            "expected InvalidInput for {raw:?}"
        );
    }
}

#[test]
fn version_ordering_follows_semantic_rules() {
    let ordered = [
        "2.4.9",
        "3.0.0-alpha.1",
        "3.0.0-beta.1",
        "3.0.0-beta.1.1",
        "3.0.0-beta.2",
        "3.0.0-beta.10",
        "3.0.0-rc.1",
        "3.0.0",
        "3.0.1",
        "3.1.0",
        "10.0.0",
    ];
    for pair in ordered.windows(2) {
        let lower = Version::parse(pair[0]).unwrap();
        let upper = Version::parse(pair[1]).unwrap();
        assert!(lower < upper, "{} should sort before {}", pair[0], pair[1]);
        assert!(upper > lower);
    }
    assert_eq!(
        Version::parse("3.0.0").unwrap(),
        Version::parse("v3.0.0").unwrap()
    );
    assert!(Version::parse("3.0.0-beta.1").unwrap() < Version::parse("3.0.0").unwrap());
    assert!(Version::parse("3.0.0-beta.1").unwrap() < Version::parse("3.0.0-beta.1.1").unwrap());
    assert!(Version::parse("3.0.0-beta.1").unwrap() < Version::parse("3.0.0-beta.10").unwrap());
}

// ---------------------------------------------------------------------------
// i18n and notification categories
// ---------------------------------------------------------------------------

#[test]
fn language_parsing_and_resolution() {
    assert_eq!(Language::parse("zh"), Language::Zh);
    assert_eq!(Language::parse("ZH"), Language::Zh);
    assert_eq!(Language::parse(" zh-CN "), Language::Zh);
    assert_eq!(Language::parse("en"), Language::En);
    assert_eq!(Language::parse("en-US"), Language::En);
    assert_eq!(Language::parse("auto"), Language::Auto);
    assert_eq!(Language::parse("fr"), Language::Auto);
    assert_eq!(Language::parse(""), Language::Auto);
    assert_eq!(Language::Auto.as_str(), "auto");
    assert_eq!(Language::Zh.as_str(), "zh");
    assert_eq!(Language::En.as_str(), "en");
    assert_eq!(
        Language::Auto.resolve(SystemLanguage::Chinese),
        Language::Zh
    );
    assert_eq!(
        Language::Auto.resolve(SystemLanguage::English),
        Language::En
    );
    assert_eq!(Language::Zh.resolve(SystemLanguage::English), Language::Zh);
    assert_eq!(Language::En.resolve(SystemLanguage::Chinese), Language::En);
    assert_eq!(
        SystemLanguage::from_lang_id(0x0409),
        SystemLanguage::English
    );
    assert_eq!(
        SystemLanguage::from_lang_id(0x0809),
        SystemLanguage::English
    );
    assert_eq!(
        SystemLanguage::from_lang_id(0x0804),
        SystemLanguage::Chinese
    );
    assert_eq!(
        SystemLanguage::from_lang_id(0x0000),
        SystemLanguage::Chinese
    );
    assert_eq!(SystemLanguage::Chinese.label(), "中文");
    assert_eq!(SystemLanguage::English.label(), "English");
    assert_eq!(normalize_setting(" EN-us "), Language::En);
    assert_eq!(
        resolve_language("zh-TW", SystemLanguage::English),
        Language::Zh
    );
    assert_eq!(
        resolve_language("auto", SystemLanguage::English),
        Language::En
    );
    assert_eq!(resolve_code("auto", SystemLanguage::Chinese), "zh");
    assert_eq!(resolve_code("auto", SystemLanguage::English), "en");
    assert_eq!(resolve_code("fr", SystemLanguage::English), "en");
}

#[test]
fn notify_kinds_map_to_settings_keys() {
    assert_eq!(NotifyKind::ALL.len(), 7);
    assert_eq!(
        NotifyKind::ALL,
        [
            NotifyKind::Stream,
            NotifyKind::Manual,
            NotifyKind::Fail,
            NotifyKind::Driver,
            NotifyKind::Update,
            NotifyKind::Apk,
            NotifyKind::Misc
        ]
    );
    assert_eq!(NotifyKind::Stream.as_str(), "stream");
    assert_eq!(NotifyKind::Misc.as_str(), "misc");
    assert_eq!(NotifyKind::Stream.setting_key(), "notify_stream");
    assert_eq!(NotifyKind::Driver.setting_key(), "notify_driver");
    assert_eq!(NotifyKind::parse(" Manual "), Some(NotifyKind::Manual));
    assert_eq!(NotifyKind::parse("apk"), Some(NotifyKind::Apk));
    assert_eq!(NotifyKind::parse("other"), None);
    assert_eq!(
        NotifyKind::from_setting_key("notify_update"),
        Some(NotifyKind::Update)
    );
    assert_eq!(NotifyKind::from_setting_key("NOTIFY_UPDATE"), None);
    assert_eq!(NotifyKind::from_setting_key("notify_other"), None);
    let settings = Settings::defaults();
    assert!(settings.notify_enabled(NotifyKind::Stream));
    assert!(!settings.notify_enabled(NotifyKind::Manual));
    assert!(settings.notify_enabled(NotifyKind::Fail));
    assert!(settings.notify_enabled(NotifyKind::Driver));
    assert!(settings.notify_enabled(NotifyKind::Update));
    assert!(settings.notify_enabled(NotifyKind::Apk));
    assert!(settings.notify_enabled(NotifyKind::Misc));
    let mut muted = Settings::defaults();
    muted.notify = false;
    assert!(NotifyKind::ALL
        .iter()
        .all(|kind| !muted.notify_enabled(*kind)));
    let mut category = Settings::defaults();
    category.notify = true;
    category.notify_manual = true;
    category.notify_stream = false;
    assert!(category.notify_enabled(NotifyKind::Manual));
    assert!(!category.notify_enabled(NotifyKind::Stream));
}

// ---------------------------------------------------------------------------
// Error display text
// ---------------------------------------------------------------------------

#[test]
fn error_display_texts_match_contract() {
    let invalid = DxError::invalid("bad value");
    assert_eq!(invalid.to_string(), "invalid input: bad value");
    let other = DxError::other("something");
    assert_eq!(other.to_string(), "something");
    let io: DxError = std::io::Error::new(std::io::ErrorKind::NotFound, "missing").into();
    assert!(io.to_string().contains("missing"));
    let json_error = serde_json::from_str::<Value>("{").unwrap_err();
    let wrapped = DxError::Json {
        context: "parse thing".to_string(),
        source: json_error,
    };
    assert!(wrapped.to_string().starts_with("parse thing: "));
    assert!(std::error::Error::source(&wrapped).is_some());
    let read_only = DxError::ReadOnly {
        path: PathBuf::from("C:/data/settings.json"),
        found: 3,
        supported: 1,
    };
    let text = read_only.to_string();
    assert!(text.contains("schema version 3"), "{text}");
    assert!(text.contains("supported version 1"), "{text}");
    assert!(text.contains("read-only"), "{text}");
    let schema = DxError::UnsupportedSchema {
        found: 4,
        supported: 1,
    };
    assert!(schema.to_string().contains('4'));
    assert!(schema.to_string().contains('1'));
}
