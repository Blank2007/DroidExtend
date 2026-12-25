//! Command-line entry point for dx-app (stage 6: touch-input).
//!
//! Plain invocations run the stage 1 dx-core startup path: resolve paths, run
//! old data-directory and legacy settings migrations, load schema v1 settings
//! (quarantining corrupt files), optionally save, and write a startup log.
//! The `device` (stage 2), `proto` and `session` (stage 3), `display`
//! (stage 4), `media` (stage 5) and `input` (stage 6) subcommands (and `help device` / `help proto`
//! / `help session` / `help display` / `help media` / `help input`) are dispatched before
//! stage 1 parsing to their own CLIs in [`device`], [`proto`], [`session`],
//! [`display`], [`media`] and [`input`]. Those subcommands never read or write settings,
//! logs or data files. The top-level `--fix-display`
//! shortcut is scanned before everything else and runs the screen repair
//! without touching settings, logs or migrations either. The full GUI and
//! single-instance guard arrive in later stages.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use dx_core::log::{Level, LogOptions, Logger};
use dx_core::paths::{DataDirMigration, PathEnvironment, PathResolver, TempCleanReport};
use dx_core::serde_json::{self, json, Value};
use dx_core::settings::{
    load_settings, migrate_legacy_settings, save_settings, IssueCode, LegacyMigrationOutcome,
    LoadOutcome, SaveOutcome, SettingsIssue, SettingsSource, KNOWN_KEYS,
};
use dx_core::{STAGE, STAGE_NAME, STAGE_SUMMARY, VERSION};

pub mod device;
pub mod display;
pub mod input;
pub mod media;
pub mod proto;
pub mod session;
pub mod tools;

/// Usage text printed by --help and on usage errors. The header follows the
/// current stage constants so it never goes stale.
pub fn usage_text() -> String {
    format!("DroidExtend dx-app -- host entry point (stage {STAGE}: {STAGE_NAME}){USAGE_BODY}")
}

const USAGE_BODY: &str = r#"

USAGE:
    dx-app [OPTIONS]
    dx-app device <SUBCOMMAND> [OPTIONS]
    dx-app proto <SUBCOMMAND> [OPTIONS]
    dx-app session run --replay FILE [OPTIONS]
    dx-app session run --capture MODE [OPTIONS]
    dx-app display <SUBCOMMAND> [OPTIONS]
    dx-app media <SUBCOMMAND> [OPTIONS]
    dx-app input <SUBCOMMAND> [OPTIONS]
    dx-app gui [--minimized] [--stream] [--data-dir DIR] [--config FILE] [--help]
    dx-app --fix-display [--no-box] [--json] [--root DIR] [--data-dir DIR] [--settings-dir DIR]
    dx-app help device | proto | session | display | media | input | gui

OPTIONS:
    --version, -V              Print the version and stage, then exit
    --help, -h                 Show this help, then exit
    device <SUBCOMMAND>        Manage devices (stage 2; see 'dx-app device --help')
    proto <SUBCOMMAND>         Inspect the wire protocol (stage 3; see 'dx-app proto --help')
    session <SUBCOMMAND>       Run a streaming session from a replay or live capture (stage 3/5; see 'dx-app session --help')
    display <SUBCOMMAND>       Control the virtual display and VDD driver (stage 4; see 'dx-app display --help')
    media <SUBCOMMAND>         List capture outputs or run a media capture (stage 5; see 'dx-app media --help')
    input <SUBCOMMAND>         Touch reverse control: serve, map, desktop, auth-vector (stage 6; see 'dx-app input --help')
    gui [OPTIONS]              Launch the native DroidExtend window (stage 7; see 'dx-app gui --help')
    --fix-display              Run the screen repair shortcut before any settings/log/migration work
                               (accepts --no-box, --json, --root, --data-dir, --settings-dir)
    --json                     Print a machine-readable JSON report
    --data-dir <DIR>           Use DIR as the data directory (created if missing)
    --config <PATH>            Settings file to load/save (default: <data-dir>/settings.json)
    --legacy-settings <PATH>   Legacy settings file to migrate into the config path
    --migrate-legacy           Migrate the default legacy file (~/.droidextend/settings.json)
    --migrate-old-data         Run the old data-directory pointer migration
    --no-migrate               Disable all migrations and temporary-file cleanup
    --save                     Save the loaded settings (canonical schema v1)
    --log <PATH>               Write the startup log to PATH
    --no-log                   Do not write a log file

Default startup (no path options) runs old data-directory migration, legacy
settings migration and old TEMP cleanup, loads settings, writes a log, and
creates schema v1 defaults when no settings file exists. Passing --data-dir,
--config or --legacy-settings skips implicit migrations unless requested.

Device management (stage 2) lives under `dx-app device`: probe, info, screen,
reverse, apk-version, apk-plan, apk-install and prepare, plus the read-only
`diagnose`. The device CLI never reads or writes settings, logs or data files.

Protocol and session (stage 3): `dx-app proto` exposes the DXS3 header, frame,
uplink, touch and clock helpers as JSON commands; `dx-app session run` streams
a replay capture through the real loopback session server and prints a summary
(JSON with --json). Neither reads or writes settings files.

Virtual display control (stage 4) lives under `dx-app display`: status, scan,
extend, mirror, retarget, attach, detach, stop, topology, release, vdd, xml,
self-heal, power-off and fix-display. `dx-app --fix-display` is an early
shortcut that runs the same screen repair before the stage 1 startup path and
never reads or writes settings or logs.

Media capture (stage 5) lives under `dx-app media`: `list` enumerates the
outputs reported by DroidCapture.exe and `capture` runs a real capture backend
(native / ddagrab / gdigrab) for a fixed duration, optionally writing the JSONL
trace consumed by the stage 5 bench runner. `dx-app session run --capture MODE`
streams a live capture through the same loopback session server.

Touch reverse control (stage 6) lives under `dx-app input`: `serve` runs the
loopback touch listener (27184 by default, single active connection, 9-byte
records, compatible auth extension), `map` prints coordinate mapping without
injecting, `desktop` reports the physical/virtual desktop rectangles and
`auth-vector` prints the deterministic auth test vector. `dx-app session run`
gains `--touch on|off` and related options for live touch control.

Exit codes: 0 success, 1 runtime error, 2 usage error.
"#;

/// Parsed command-line options.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CliOptions {
    /// Print version information and exit.
    pub version: bool,
    /// Print help and exit.
    pub help: bool,
    /// Emit a machine-readable JSON report instead of human text.
    pub json: bool,
    /// Save the loaded settings back to the config path.
    pub save: bool,
    /// Do not write a log file.
    pub no_log: bool,
    /// Disable migrations and temporary-file cleanup.
    pub no_migrate: bool,
    /// Explicitly run the old data-directory migration.
    pub migrate_old_data: bool,
    /// Explicitly migrate the default legacy settings file.
    pub migrate_legacy: bool,
    /// Explicit data directory override (created when missing).
    pub data_dir: Option<PathBuf>,
    /// Explicit settings file path.
    pub config: Option<PathBuf>,
    /// Explicit legacy settings file path to migrate.
    pub legacy_settings: Option<PathBuf>,
    /// Explicit log file path.
    pub log: Option<PathBuf>,
}

/// Result of one CLI invocation: output streams and process exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliRun {
    /// Process exit code (0 success, 1 runtime error, 2 usage error).
    pub code: u8,
    /// Text written to standard output (already newline-terminated when non-empty).
    pub stdout: String,
    /// Text written to standard error (already newline-terminated when non-empty).
    pub stderr: String,
}

enum LegacyResult {
    Ok(LegacyMigrationOutcome),
    Err(String),
}

enum OldDataResult {
    Ok(DataDirMigration),
    Err(String),
}

fn option_value(
    flag: &str,
    inline: Option<String>,
    args: &[String],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(value) = inline {
        if value.is_empty() {
            return Err(format!("option {flag} requires a value"));
        }
        return Ok(value);
    }
    *index += 1;
    match args.get(*index) {
        Some(value) if !value.is_empty() => Ok(value.clone()),
        _ => Err(format!("option {flag} requires a value")),
    }
}

fn reject_inline(flag: &str, inline: &Option<String>) -> Result<(), String> {
    if inline.is_some() {
        Err(format!("option {flag} does not take a value"))
    } else {
        Ok(())
    }
}

/// Parse arguments (without the program name) into options.
pub fn parse_args(args: &[String]) -> Result<CliOptions, String> {
    let mut options = CliOptions::default();
    let mut index = 0;
    while index < args.len() {
        let raw = &args[index];
        let (name, inline): (&str, Option<String>) = match raw.split_once('=') {
            Some((head, value)) if head.starts_with("--") => (head, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        match name {
            "--version" | "-V" => {
                reject_inline(name, &inline)?;
                options.version = true;
            }
            "--help" | "-h" => {
                reject_inline(name, &inline)?;
                options.help = true;
            }
            "--json" => {
                reject_inline(name, &inline)?;
                options.json = true;
            }
            "--save" => {
                reject_inline(name, &inline)?;
                options.save = true;
            }
            "--no-log" => {
                reject_inline(name, &inline)?;
                options.no_log = true;
            }
            "--no-migrate" => {
                reject_inline(name, &inline)?;
                options.no_migrate = true;
            }
            "--migrate-old-data" => {
                reject_inline(name, &inline)?;
                options.migrate_old_data = true;
            }
            "--migrate-legacy" => {
                reject_inline(name, &inline)?;
                options.migrate_legacy = true;
            }
            "--data-dir" => {
                let value = option_value(name, inline, args, &mut index)?;
                options.data_dir = Some(PathBuf::from(value));
            }
            "--config" => {
                let value = option_value(name, inline, args, &mut index)?;
                options.config = Some(PathBuf::from(value));
            }
            "--legacy-settings" => {
                let value = option_value(name, inline, args, &mut index)?;
                options.legacy_settings = Some(PathBuf::from(value));
            }
            "--log" => {
                let value = option_value(name, inline, args, &mut index)?;
                options.log = Some(PathBuf::from(value));
            }
            other => return Err(format!("unknown option '{other}'")),
        }
        index += 1;
    }
    if options.no_migrate && (options.migrate_old_data || options.migrate_legacy) {
        return Err(
            "--no-migrate cannot be combined with --migrate-old-data or --migrate-legacy"
                .to_string(),
        );
    }
    Ok(options)
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn pretty_json(value: &Value) -> String {
    match serde_json::to_string_pretty(value) {
        Ok(text) => text,
        Err(_) => value.to_string(),
    }
}

fn version_line() -> String {
    crate::cli_version_line()
}

fn version_run(options: &CliOptions) -> CliRun {
    if options.json {
        let value = json!({
            "ok": true,
            "version": VERSION,
            "protocol": crate::protocol_version_string(),
            "commit": dx_core::BUILD_COMMIT,
            "stage": STAGE,
            "stage_name": STAGE_NAME,
            "stage_summary": STAGE_SUMMARY,
        });
        CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        CliRun {
            code: 0,
            stdout: format!("{}\n", version_line()),
            stderr: String::new(),
        }
    }
}

fn source_str(source: SettingsSource) -> &'static str {
    match source {
        SettingsSource::Missing => "missing",
        SettingsSource::File => "file",
        SettingsSource::Backup => "backup",
        SettingsSource::CorruptFallback => "corrupt_fallback",
    }
}

fn issue_code_str(code: IssueCode) -> &'static str {
    match code {
        IssueCode::LegacyMigrated => "legacy_migrated",
        IssueCode::TypeFallback => "type_fallback",
        IssueCode::RangeFallback => "range_fallback",
        IssueCode::UnknownKeyPreserved => "unknown_key_preserved",
        IssueCode::CorruptQuarantined => "corrupt_quarantined",
        IssueCode::BackupRestored => "backup_restored",
        IssueCode::BackupRejected => "backup_rejected",
        IssueCode::PointerDefaultMigrated => "pointer_default_migrated",
        IssueCode::HigherSchemaReadOnly => "higher_schema_read_only",
    }
}

fn issues_json(issues: &[SettingsIssue]) -> Value {
    Value::Array(
        issues
            .iter()
            .map(|issue| {
                json!({
                    "code": issue_code_str(issue.code),
                    "key": issue.key,
                    "message": issue.message,
                })
            })
            .collect(),
    )
}

fn legacy_json(result: Option<&LegacyResult>) -> Value {
    match result {
        None => Value::Null,
        Some(LegacyResult::Err(message)) => json!({ "error": message }),
        Some(LegacyResult::Ok(outcome)) => json!({
            "legacy_path": outcome.legacy_path.to_string_lossy(),
            "target_path": outcome.target_path.to_string_lossy(),
            "migrated": outcome.migrated,
            "skipped_reason": outcome.skipped_reason,
            "issues": issues_json(&outcome.issues),
        }),
    }
}

fn old_data_json(result: Option<&OldDataResult>) -> Value {
    match result {
        None => Value::Null,
        Some(OldDataResult::Err(message)) => json!({ "error": message }),
        Some(OldDataResult::Ok(report)) => json!({
            "pointer_path": report.pointer_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "source_dir": report.source_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
            "target_dir": report.target_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
            "moved": report.moved,
            "skipped_existing": report.skipped_existing,
            "skipped_missing": report.skipped_missing,
            "failed": report.failed.iter().map(|f| json!({"name": f.name, "message": f.message})).collect::<Vec<_>>(),
            "pointer_removed": report.pointer_removed,
            "pointer_error": report.pointer_error,
        }),
    }
}

fn temp_json(report: Option<&TempCleanReport>) -> Value {
    match report {
        None => Value::Null,
        Some(report) => json!({
            "temp_dir": report.temp_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
            "removed": report.removed,
            "failed": report.failed.iter().map(|f| json!({"name": f.name, "message": f.message})).collect::<Vec<_>>(),
        }),
    }
}

fn saved_json(saved: Option<&SaveOutcome>) -> Value {
    match saved {
        None => Value::Null,
        Some(outcome) => json!({
            "path": outcome.path.to_string_lossy(),
            "backup_path": outcome.backup_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "bytes_written": outcome.bytes_written,
        }),
    }
}

fn log_line(logger: &Option<Logger>, message: &str) {
    if let Some(logger) = logger {
        logger.info(message);
    }
}

fn run_startup(options: &CliOptions, env: Option<PathEnvironment>) -> Result<CliRun, String> {
    let mut env =
        env.unwrap_or_else(|| PathEnvironment::from_process(dx_core::paths::program_dir()));
    let explicit_data_dir = options.data_dir.is_some();
    if let Some(dir) = &options.data_dir {
        fs::create_dir_all(dir)
            .map_err(|err| format!("cannot create data directory {}: {err}", dir.display()))?;
        env.env_data_dir = Some(absolutize(dir));
    }
    let resolver = PathResolver::new(env);
    let data_dir = resolver.data_dir();
    let config_path = options
        .config
        .clone()
        .unwrap_or_else(|| resolver.settings_path());
    let default_mode =
        options.data_dir.is_none() && options.config.is_none() && options.legacy_settings.is_none();

    let log_path = if options.no_log {
        None
    } else if let Some(path) = &options.log {
        Some(absolutize(path))
    } else if explicit_data_dir {
        Some(resolver.log_path())
    } else if options.config.is_some() {
        let parent = config_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Some(parent.join(dx_core::paths::LOG_FILE))
    } else {
        Some(resolver.log_path())
    };

    // Old-layout migrations must run before the logger opens: the logger creates
    // DroidExtend.log in the data directory, which would otherwise cause the
    // old log file to be skipped as an existing target.
    let run_old = !options.no_migrate && (options.migrate_old_data || default_mode);
    let old_result = if run_old {
        match resolver.migrate_old_data_dir() {
            Ok(report) => Some(OldDataResult::Ok(report)),
            Err(err) => Some(OldDataResult::Err(err.to_string())),
        }
    } else {
        None
    };

    let temp_report = if run_old {
        Some(resolver.clean_old_temp())
    } else {
        None
    };

    let mut logger: Option<Logger> = None;
    let mut log_error: Option<String> = None;
    if let Some(path) = &log_path {
        let instance = Logger::open(
            path.clone(),
            "dx-app",
            LogOptions {
                min_level: Level::Info,
                console: false,
                ..LogOptions::default()
            },
        );
        if !instance.is_file_open() {
            log_error = instance.last_error();
        }
        instance.info(&format!(
            "DroidExtend {VERSION} (stage {STAGE}: {STAGE_NAME})"
        ));
        instance.info(&format!("data dir: {}", data_dir.display()));
        logger = Some(instance);
    }

    match &old_result {
        Some(OldDataResult::Ok(report)) => log_line(
            &logger,
            &format!(
                "old data migration: moved={:?} skipped_existing={:?} skipped_missing={:?} failed={} pointer_removed={}",
                report.moved,
                report.skipped_existing,
                report.skipped_missing,
                report.failed.len(),
                report.pointer_removed
            ),
        ),
        Some(OldDataResult::Err(message)) => {
            log_line(&logger, &format!("old data migration failed: {message}"))
        }
        None => {}
    }
    if let Some(report) = &temp_report {
        log_line(
            &logger,
            &format!(
                "temp cleanup: removed={:?} failed={}",
                report.removed,
                report.failed.len()
            ),
        );
    }

    let run_legacy = !options.no_migrate
        && (options.legacy_settings.is_some() || options.migrate_legacy || default_mode);
    let legacy_path = if options.legacy_settings.is_some() {
        options.legacy_settings.clone()
    } else if run_legacy {
        resolver.legacy_settings_path()
    } else {
        None
    };
    let legacy_result = match legacy_path {
        Some(legacy) if run_legacy => match migrate_legacy_settings(&legacy, &config_path) {
            Ok(outcome) => {
                log_line(
                    &logger,
                    &format!(
                        "legacy migration: legacy={} target={} migrated={} skipped={:?} issues={}",
                        outcome.legacy_path.display(),
                        outcome.target_path.display(),
                        outcome.migrated,
                        outcome.skipped_reason,
                        outcome.issues.len()
                    ),
                );
                Some(LegacyResult::Ok(outcome))
            }
            Err(err) => {
                let message = err.to_string();
                log_line(&logger, &format!("legacy migration failed: {message}"));
                Some(LegacyResult::Err(message))
            }
        },
        _ => None,
    };

    let loaded: LoadOutcome = load_settings(&config_path)
        .map_err(|err| format!("cannot load settings {}: {err}", config_path.display()))?;
    let source = source_str(loaded.source);
    log_line(
        &logger,
        &format!(
            "settings loaded: path={} source={} schema={} read_only={} issues={}",
            loaded.active_path.display(),
            source,
            loaded.settings.schema_version,
            loaded.read_only,
            loaded.issues.len()
        ),
    );
    for issue in &loaded.issues {
        log_line(
            &logger,
            &format!(
                "settings issue: {} key={:?} {}",
                issue_code_str(issue.code),
                issue.key,
                issue.message
            ),
        );
    }

    let auto_save = default_mode
        && !options.no_migrate
        && loaded.source == SettingsSource::Missing
        && !loaded.read_only;
    let saved = if options.save || auto_save {
        let outcome = save_settings(&config_path, &loaded.settings)
            .map_err(|err| format!("cannot save settings {}: {err}", config_path.display()))?;
        log_line(
            &logger,
            &format!(
                "settings saved: path={} backup={:?} bytes={}",
                outcome.path.display(),
                outcome.backup_path,
                outcome.bytes_written
            ),
        );
        Some(outcome)
    } else {
        None
    };
    if let Some(message) = &log_error {
        log_line(&logger, &format!("log error: {message}"));
    }

    let log_written = logger.as_ref().is_some_and(Logger::is_file_open);
    let report_value = json!({
        "ok": true,
        "version": VERSION,
        "stage": STAGE,
        "stage_name": STAGE_NAME,
        "data_dir": data_dir.to_string_lossy(),
        "settings_path": config_path.to_string_lossy(),
        "log_path": log_path.as_ref().map(|p| p.to_string_lossy().to_string()),
        "log_written": log_written,
        "log_error": log_error,
        "source": source,
        "read_only": loaded.read_only,
        "schema_version": loaded.settings.schema_version,
        "known_keys": KNOWN_KEYS.len(),
        "settings": loaded.settings.to_value(),
        "issues": issues_json(&loaded.issues),
        "legacy_migration": legacy_json(legacy_result.as_ref()),
        "old_data_migration": old_data_json(old_result.as_ref()),
        "temp_cleanup": temp_json(temp_report.as_ref()),
        "saved": saved_json(saved.as_ref()),
    });

    let mut stderr = String::new();
    if let Some(message) = &log_error {
        stderr.push_str(&format!("dx-app: warning: {message}\n"));
    }
    if let Some(LegacyResult::Err(message)) = &legacy_result {
        stderr.push_str(&format!(
            "dx-app: warning: legacy migration failed: {message}\n"
        ));
    }
    if let Some(OldDataResult::Err(message)) = &old_result {
        stderr.push_str(&format!(
            "dx-app: warning: old data migration failed: {message}\n"
        ));
    }

    let stdout = if options.json {
        format!("{}\n", pretty_json(&report_value))
    } else {
        let mut lines = vec![
            version_line(),
            format!("data dir      : {}", data_dir.display()),
            format!("settings file : {}", config_path.display()),
            format!(
                "settings      : source={source}, schema={}, read_only={}, issues={}",
                loaded.settings.schema_version,
                loaded.read_only,
                loaded.issues.len()
            ),
        ];
        for issue in &loaded.issues {
            lines.push(format!(
                "  issue       : {} key={:?} {}",
                issue_code_str(issue.code),
                issue.key,
                issue.message
            ));
        }
        if let Some(LegacyResult::Ok(outcome)) = &legacy_result {
            lines.push(format!(
                "legacy        : migrated={} skipped={:?} {}",
                outcome.migrated,
                outcome.skipped_reason,
                outcome.target_path.display()
            ));
        }
        if let Some(OldDataResult::Ok(outcome)) = &old_result {
            lines.push(format!(
                "old data dir  : moved={:?} pointer_removed={}",
                outcome.moved, outcome.pointer_removed
            ));
        }
        if let Some(outcome) = &saved {
            lines.push(format!("saved         : {}", outcome.path.display()));
        }
        lines.push(format!(
            "log           : {}",
            log_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(disabled)".to_string())
        ));
        lines.join("\n") + "\n"
    };

    Ok(CliRun {
        code: 0,
        stdout,
        stderr,
    })
}

/// Run the CLI with an explicit environment (used by tests and embedders).
pub fn run_with(args: &[String], env: Option<PathEnvironment>) -> CliRun {
    match display::scan_fix_display(args) {
        display::FixDisplayScan::NotPresent => {}
        display::FixDisplayScan::Present(options) => {
            return display::run_fix_display(&options, env.as_ref());
        }
        display::FixDisplayScan::Invalid(error) => {
            return display::fix_display_usage_error(&error);
        }
    }
    if let Some(tokens) = device::dispatch_tokens(args) {
        return device::run_device_cli_real(&tokens);
    }
    if let Some(tokens) = proto::dispatch_tokens(args) {
        return proto::run_proto_cli_real(&tokens);
    }
    if let Some(tokens) = session::dispatch_tokens(args) {
        return session::run_session_cli_real(&tokens);
    }
    if let Some(tokens) = input::dispatch_tokens(args) {
        return input::run_input_cli(&tokens);
    }
    if let Some(tokens) = media::dispatch_tokens(args) {
        return media::run_media_cli_real(&tokens);
    }
    if let Some(tokens) = display::dispatch_tokens(args) {
        return display::run_display_cli_real(&tokens);
    }
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            return CliRun {
                code: 2,
                stdout: String::new(),
                stderr: format!("dx-app: {message}\n\n{}", usage_text()),
            };
        }
    };
    if options.help {
        return CliRun {
            code: 0,
            stdout: usage_text(),
            stderr: String::new(),
        };
    }
    if options.version {
        return version_run(&options);
    }
    match run_startup(&options, env) {
        Ok(run) => run,
        Err(message) => {
            if options.json {
                let value = json!({
                    "ok": false,
                    "error": message,
                    "version": VERSION,
                    "stage": STAGE,
                    "stage_name": STAGE_NAME,
                });
                CliRun {
                    code: 1,
                    stdout: format!("{}\n", pretty_json(&value)),
                    stderr: format!("dx-app: {message}\n"),
                }
            } else {
                CliRun {
                    code: 1,
                    stdout: String::new(),
                    stderr: format!("dx-app: {message}\n"),
                }
            }
        }
    }
}

/// Run the CLI with the process environment.
pub fn run(args: &[String]) -> CliRun {
    run_with(args, None)
}

/// Run the CLI with OS arguments (the real binary entry point).
///
/// `--fix-display` and the device, proto, session and display subcommands keep
/// their original OS strings (so `--root` paths and tokens are not lossily
/// converted before they are resolved); everything else goes through the stage
/// 1 parser.
pub fn run_os(args: &[std::ffi::OsString]) -> CliRun {
    match display::scan_fix_display_os(args) {
        display::FixDisplayScan::NotPresent => {}
        display::FixDisplayScan::Present(options) => {
            // `--json` / `--no-box` callers are automation; keep them in the
            // calling process so stdout and the exit code stay observable.
            let scripted = args
                .iter()
                .any(|a| matches!(a.to_string_lossy().as_ref(), "--json" | "--no-box"));
            if !scripted {
                if let Some(run) = elevate_early(args, "dx-app --fix-display") {
                    return run;
                }
            }
            return display::run_fix_display(&options, None);
        }
        display::FixDisplayScan::Invalid(error) => {
            return display::fix_display_usage_error(&error);
        }
    }
    if let Some(tokens) = device::dispatch_tokens_os(args) {
        return device::run_device_cli_real(&tokens);
    }
    if let Some(tokens) = proto::dispatch_tokens_os(args) {
        return proto::run_proto_cli_real(&tokens);
    }
    if let Some(tokens) = session::dispatch_tokens_os(args) {
        return session::run_session_cli_real(&tokens);
    }
    if let Some(tokens) = input::dispatch_tokens_os(args) {
        return input::run_input_cli(&tokens);
    }
    if let Some(tokens) = media::dispatch_tokens_os(args) {
        return media::run_media_cli_real(&tokens);
    }
    if let Some(tokens) = display::dispatch_tokens_os(args) {
        return display::run_display_cli_real(&tokens);
    }
    let lossy: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    run_with(&lossy, None)
}

/// Stage 13: request administrator rights exactly once at launch for release
/// builds. The elevated copy handles VDD toggling and driver scripts directly,
/// so no later action asks for UAC again. Debug/test builds never prompt (tests
/// and development runs stay unattended); `--no-elevate` or `DX_NO_ELEVATE=1`
/// skips elevation explicitly.
fn elevate_early(args: &[std::ffi::OsString], label: &str) -> Option<CliRun> {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        match dx_core::win::ensure_elevated(args) {
            dx_core::win::ElevateResult::AlreadyAdmin | dx_core::win::ElevateResult::Skipped => {
                None
            }
            dx_core::win::ElevateResult::Relaunched => Some(CliRun {
                code: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
            dx_core::win::ElevateResult::Cancelled => Some(CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("{label}: 未获得管理员授权，程序已退出。\n"),
            }),
            dx_core::win::ElevateResult::Failed(err) => Some(CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("{label}: 请求管理员权限失败: {err}\n"),
            }),
        }
    }
    #[cfg(not(all(windows, not(debug_assertions))))]
    {
        let _ = (args, label);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let name = format!("dx-app-test-{tag}-{}-{unique}-{stamp}", std::process::id());
            let system = std::env::temp_dir().join(&name);
            let path = match std::fs::create_dir_all(&system) {
                Ok(()) => system,
                Err(_) => {
                    // Sandboxed test binaries may be denied writes to the system
                    // temp directory; fall back to the ignored workspace target tree.
                    let fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("..")
                        .join("target")
                        .join("tmp")
                        .join(&name);
                    std::fs::create_dir_all(&fallback).expect("create fallback temp dir");
                    fallback
                }
            };
            Self { path }
        }

        fn join(&self, rel: &str) -> PathBuf {
            self.path.join(rel)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    fn read_fixture() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("settings-2.4.9.json");
        std::fs::read_to_string(&path).expect("read settings fixture")
    }

    fn env_for(temp: &TempDir) -> PathEnvironment {
        PathEnvironment {
            root: temp.join("root"),
            home_dir: Some(temp.join("home")),
            local_app_data: Some(temp.join("localappdata")),
            temp_dir: Some(temp.join("tmp")),
            env_data_dir: None,
        }
    }

    fn make_standard_dirs(temp: &TempDir) {
        for name in ["root", "home", "localappdata", "tmp"] {
            std::fs::create_dir_all(temp.join(name)).expect("create dir");
        }
    }

    fn run_json(args: &[String], env: PathEnvironment) -> (CliRun, Value) {
        let run = run_with(args, Some(env));
        let value: Value = serde_json::from_str(&run.stdout).unwrap_or(Value::Null);
        (run, value)
    }

    #[test]
    fn parse_flags_and_values() {
        let parsed = parse_args(&args(&[
            "--json",
            "--save",
            "--data-dir",
            "D:/tmp/data",
            "--config=D:/tmp/cfg.json",
            "--legacy-settings",
            "D:/tmp/old.json",
            "--migrate-legacy",
            "--no-log",
        ]))
        .expect("parse");
        assert!(parsed.json && parsed.save && parsed.migrate_legacy && parsed.no_log);
        assert_eq!(parsed.data_dir, Some(PathBuf::from("D:/tmp/data")));
        assert_eq!(parsed.config, Some(PathBuf::from("D:/tmp/cfg.json")));
        assert_eq!(
            parsed.legacy_settings,
            Some(PathBuf::from("D:/tmp/old.json"))
        );
        assert!(!parsed.no_migrate);
    }

    #[test]
    fn parse_rejects_unknown_and_missing_values() {
        assert!(parse_args(&args(&["--bogus"])).is_err());
        assert!(parse_args(&args(&["--data-dir"])).is_err());
        assert!(parse_args(&args(&["--config="])).is_err());
        assert!(parse_args(&args(&["--json=1"])).is_err());
        assert!(parse_args(&args(&["--no-migrate", "--migrate-legacy"])).is_err());
        assert!(parse_args(&args(&["extra"])).is_err());
    }

    #[test]
    fn version_text_and_json() {
        let text = run_with(&args(&["--version"]), None);
        assert_eq!(text.code, 0);
        assert!(text.stdout.starts_with("DroidExtend "));
        assert!(text.stdout.contains(VERSION));
        assert!(text.stdout.contains(&format!("stage {STAGE}")));
        assert!(text.stdout.contains(&format!(
            "protocol {}.{}",
            dx_engine_protocol::PROTOCOL_MAJOR,
            dx_engine_protocol::PROTOCOL_MINOR
        )));
        assert!(text
            .stdout
            .contains(&format!("commit {}", dx_core::BUILD_COMMIT)));
        let json_run = run_with(&args(&["--version", "--json"]), None);
        assert_eq!(json_run.code, 0);
        let value: Value = serde_json::from_str(&json_run.stdout).unwrap();
        assert_eq!(value["version"], VERSION);
        assert_eq!(value["stage"], STAGE);
        assert_eq!(value["stage_name"], STAGE_NAME);
        assert_eq!(
            value["protocol"],
            format!(
                "{}.{}",
                dx_engine_protocol::PROTOCOL_MAJOR,
                dx_engine_protocol::PROTOCOL_MINOR
            )
        );
        assert_eq!(value["commit"], dx_core::BUILD_COMMIT);
    }

    #[test]
    fn help_prints_usage() {
        let run = run_with(&args(&["--help"]), None);
        assert_eq!(run.code, 0);
        assert!(run.stdout.contains("USAGE:"));
        assert!(run.stdout.contains("--legacy-settings"));
        assert!(run.stdout.contains(&format!("stage {STAGE}: {STAGE_NAME}")));
        assert!(run.stdout.contains("dx-app proto <SUBCOMMAND>"));
        assert!(run.stdout.contains("dx-app session run --replay FILE"));
        assert!(run.stdout.contains("dx-app display <SUBCOMMAND>"));
        assert!(run.stdout.contains("--fix-display"));
        assert!(run
            .stdout
            .contains("dx-app help device | proto | session | display"));
    }

    #[test]
    fn display_subcommand_dispatches_before_stage1() {
        let help = run_with(&args(&["display", "--help"]), None);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app display status"));
        assert!(help.stderr.is_empty());
        let alias = run_with(&args(&["help", "display"]), None);
        assert_eq!(alias.code, 0);
        assert_eq!(alias.stdout, help.stdout);
        let topic = run_with(&args(&["display", "extend", "--help"]), None);
        assert_eq!(topic.code, 0);
        assert!(topic.stdout.contains("--width"));
        let unknown = run_with(&args(&["display", "bogus"]), None);
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        let json_usage = run_with(&args(&["display", "bogus", "--json"]), None);
        assert_eq!(json_usage.code, 2);
        assert!(json_usage.stderr.is_empty());
        let value: Value = serde_json::from_str(&json_usage.stdout).unwrap();
        assert_eq!(value["ok"], false);
        assert!(display::dispatch_tokens(&args(&["--data-dir", "display"])).is_none());
        assert!(display::dispatch_tokens(&args(&["--settings-dir", "display"])).is_none());
        let tokens = display::dispatch_tokens(&args(&[
            "--data-dir",
            "display",
            "display",
            "status",
            "--json",
        ]))
        .unwrap();
        let texts: Vec<String> = tokens
            .iter()
            .map(|token| token.to_string_lossy().into_owned())
            .collect();
        assert_eq!(texts, args(&["--data-dir", "display", "status", "--json"]));
    }

    #[test]
    fn fix_display_shortcut_is_scanned_before_stage1() {
        assert_eq!(
            display::scan_fix_display(&args(&["display", "status"])),
            display::FixDisplayScan::NotPresent
        );
        assert_eq!(
            display::scan_fix_display(&args(&["--help"])),
            display::FixDisplayScan::NotPresent
        );
        let human = run_with(&args(&["--fix-display", "--root"]), None);
        assert_eq!(human.code, 2);
        assert!(human.stdout.is_empty());
        assert!(human
            .stderr
            .contains("dx-app --fix-display: option --root requires a value"));
        assert!(human.stderr.contains("Run dx-app --help for usage."));
        let machine = run_with(
            &args(&["--no-migrate", "--fix-display", "--bogus", "--json"]),
            None,
        );
        assert_eq!(machine.code, 2);
        assert!(machine.stderr.is_empty());
        let value: Value = serde_json::from_str(&machine.stdout).unwrap();
        assert_eq!(value["ok"], false);
        assert!(value["error"]
            .as_str()
            .unwrap()
            .contains("unknown option --no-migrate"));
        let parsed = display::scan_fix_display(&args(&["--fix-display", "--no-box"]));
        match parsed {
            display::FixDisplayScan::Present(options) => {
                assert!(options.no_box);
                assert!(!options.json);
            }
            other => panic!("expected present, got {other:?}"),
        }
    }

    #[test]
    fn proto_subcommand_dispatches_before_stage1() {
        let help = run_with(&args(&["proto", "--help"]), None);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app proto - protocol inspection"));
        assert!(help.stderr.is_empty());
        let alias = run_with(&args(&["help", "proto"]), None);
        assert_eq!(alias.code, 0);
        assert_eq!(alias.stdout, help.stdout);
        let header = run_with(
            &args(&[
                "proto", "header", "--width", "1920", "--height", "1080", "--fps", "60",
            ]),
            None,
        );
        assert_eq!(header.code, 0, "stderr: {}", header.stderr);
        let value: Value = serde_json::from_str(&header.stdout).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(value["magic"], "DXS3");
        let unknown = run_with(&args(&["proto", "bogus"]), None);
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        assert!(proto::dispatch_tokens(&args(&["--log", "proto"])).is_none());
    }

    #[test]
    fn session_subcommand_dispatches_before_stage1() {
        let help = run_with(&args(&["session", "--help"]), None);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app session run --replay FILE"));
        assert!(help.stderr.is_empty());
        let alias = run_with(&args(&["help", "session"]), None);
        assert_eq!(alias.code, 0);
        assert_eq!(alias.stdout, help.stdout);
        let missing = run_with(&args(&["session", "run", "--json"]), None);
        assert_eq!(missing.code, 2);
        let value: Value = serde_json::from_str(&missing.stdout).unwrap();
        assert_eq!(value["ok"], false);
        assert!(value["error"].as_str().unwrap().contains("--replay"));
        let unknown = run_with(&args(&["session", "bogus"]), None);
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        assert!(session::dispatch_tokens(&args(&["--data-dir", "session"])).is_none());
    }

    #[test]
    fn device_subcommand_dispatches_before_stage1() {
        let help = run_with(&args(&["device", "--help"]), None);
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("用法:"));
        assert!(help.stderr.is_empty());
        let help_en = run_with(&args(&["device", "--help", "--lang", "en"]), None);
        assert_eq!(help_en.code, 0);
        assert!(help_en.stdout.contains("USAGE:"));
        let alias = run_with(&args(&["help", "device"]), None);
        assert_eq!(alias.code, 0);
        assert_eq!(alias.stdout, help.stdout);
        let unknown = run_with(&args(&["device", "bogus"]), None);
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        let json_usage = run_with(&args(&["device", "bogus", "--json"]), None);
        assert_eq!(json_usage.code, 2);
        let value: Value = serde_json::from_str(&json_usage.stdout).unwrap();
        assert_eq!(value["ok"], false);
    }

    #[test]
    fn device_word_as_stage1_option_value_does_not_dispatch() {
        let parsed = parse_args(&args(&["--data-dir", "device"])).unwrap();
        assert_eq!(parsed.data_dir, Some(PathBuf::from("device")));
        assert!(device::dispatch_tokens(&args(&["--data-dir", "device"])).is_none());
        assert!(device::dispatch_tokens(&args(&["--log", "device"])).is_none());
    }

    #[test]
    fn usage_error_exits_two() {
        let run = run_with(&args(&["--nope"]), None);
        assert_eq!(run.code, 2);
        assert!(run.stderr.contains("unknown option"));
        assert!(run.stderr.contains("USAGE:"));
    }

    #[test]
    fn legacy_migration_then_load_and_save() {
        let temp = TempDir::new("legacy");
        make_standard_dirs(&temp);
        let legacy = temp.join("legacy-settings.json");
        std::fs::write(&legacy, read_fixture()).unwrap();
        let data_dir = temp.join("data");
        let config = data_dir.join("settings.json");
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--legacy-settings",
                legacy.to_str().unwrap(),
                "--save",
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["ok"], true);
        assert_eq!(value["legacy_migration"]["migrated"], true);
        assert_eq!(value["source"], "file");
        assert_eq!(value["read_only"], false);
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["success_field_placeholder"], Value::Null);
        let web = &value["settings"];
        assert_eq!(web["width"], 1920);
        assert_eq!(web["height"], 1200);
        assert_eq!(web["draw_mouse"], false);
        assert_eq!(web["pointer_default"], true);
        assert_eq!(web["close_action"], "tray");
        assert_eq!(web["theme"], "auto");
        let migration_issues = value["legacy_migration"]["issues"].as_array().unwrap();
        assert!(migration_issues
            .iter()
            .any(|issue| issue["code"] == "legacy_migrated"));
        assert!(legacy.is_file(), "legacy file must be kept");
        assert!(config.is_file(), "migrated config must exist");
        let backup = data_dir.join("settings.json.bak");
        assert!(backup.is_file(), "explicit --save must create .bak");
        assert!(run.stdout.contains("\"saved\""));
        let target_text = std::fs::read_to_string(&config).unwrap();
        assert!(!target_text.ends_with('\n'));
        assert!(target_text.contains("\"schema_version\": 1"));
        let log = data_dir.join("DroidExtend.log");
        assert!(log.is_file());
        let log_text = std::fs::read_to_string(&log).unwrap();
        assert!(log_text.contains(VERSION));
        assert!(log_text.contains("settings loaded"));
    }

    #[test]
    fn default_mode_migrates_legacy_and_cleans_temp() {
        let temp = TempDir::new("default-legacy");
        make_standard_dirs(&temp);
        let legacy_dir = temp.join("home/.droidextend");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::write(legacy_dir.join("settings.json"), read_fixture()).unwrap();
        std::fs::write(temp.join("tmp/droidextend_update"), "x").unwrap();
        std::fs::write(temp.join("tmp/keep.txt"), "keep").unwrap();
        let (run, value) = run_json(&args(&["--json"]), env_for(&temp));
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["legacy_migration"]["migrated"], true);
        assert_eq!(value["source"], "file");
        let root_settings = temp.join("root/settings.json");
        assert!(root_settings.is_file());
        let parsed: Value =
            serde_json::from_str(&std::fs::read_to_string(&root_settings).unwrap()).unwrap();
        assert_eq!(parsed["width"], 1920);
        assert_eq!(parsed["height"], 1200);
        assert_eq!(parsed["draw_mouse"], false);
        assert_eq!(
            value["temp_cleanup"]["removed"].as_array().unwrap().len(),
            1
        );
        assert!(temp.join("tmp/keep.txt").is_file());
        assert!(!temp.join("tmp/droidextend_update").exists());
        assert!(temp.join("root/DroidExtend.log").is_file());
        assert_eq!(value["old_data_migration"]["pointer_removed"], false);
    }

    #[test]
    fn default_mode_creates_defaults_when_missing() {
        let temp = TempDir::new("default-missing");
        make_standard_dirs(&temp);
        let (run, value) = run_json(&args(&["--json"]), env_for(&temp));
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["source"], "missing");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["known_keys"], 55);
        assert!(value["saved"]["path"]
            .as_str()
            .unwrap()
            .ends_with("settings.json"));
        let root_settings = temp.join("root/settings.json");
        assert!(root_settings.is_file());
        let parsed: Value =
            serde_json::from_str(&std::fs::read_to_string(&root_settings).unwrap()).unwrap();
        assert_eq!(parsed["schema_version"], 1);
        assert_eq!(parsed["pointer_default"], false);
        assert_eq!(parsed["theme"], "auto");
        assert_eq!(parsed["draw_mouse"], true);
        assert!(!temp.join("root/settings.json.bak").exists());
    }

    #[test]
    fn old_data_pointer_migration_via_cli() {
        let temp = TempDir::new("olddata");
        make_standard_dirs(&temp);
        let old = temp.join("old-data");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{\"width\":1280}").unwrap();
        std::fs::write(old.join("DroidExtend.log"), "old log").unwrap();
        std::fs::write(old.join("vdd_off.log"), "off").unwrap();
        let pointer_dir = temp.join("localappdata/DroidExtend");
        std::fs::create_dir_all(&pointer_dir).unwrap();
        let pointer = pointer_dir.join("data_dir.txt");
        std::fs::write(&pointer, old.to_str().unwrap()).unwrap();
        let data_dir = temp.join("data");
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--migrate-old-data",
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        let report = &value["old_data_migration"];
        assert_eq!(report["pointer_removed"], true);
        assert_eq!(report["moved"].as_array().unwrap().len(), 3);
        assert_eq!(report["skipped_missing"].as_array().unwrap().len(), 1);
        assert!(report["failed"].as_array().unwrap().is_empty());
        assert!(!pointer.exists());
        assert!(data_dir.join("settings.json").is_file());
        let migrated_log = std::fs::read_to_string(data_dir.join("DroidExtend.log")).unwrap();
        assert!(migrated_log.contains("old log"));
        assert!(migrated_log.contains("DroidExtend"));
        assert_eq!(value["source"], "file");
        assert_eq!(value["settings"]["width"], 1280);
    }

    #[test]
    fn corrupt_settings_falls_back_without_overwriting() {
        let temp = TempDir::new("corrupt");
        make_standard_dirs(&temp);
        let data_dir = temp.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let config = data_dir.join("settings.json");
        let broken = "{ this is not json";
        std::fs::write(&config, broken).unwrap();
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["source"], "corrupt_fallback");
        assert_eq!(value["read_only"], false);
        let codes: Vec<&str> = value["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"corrupt_quarantined"));
        // No backup exists in this scenario: nothing was rejected, and the source
        // is reported as corrupt_fallback with the original file untouched.
        assert_eq!(std::fs::read_to_string(&config).unwrap(), broken);
        let corrupt_files: Vec<_> = std::fs::read_dir(&data_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings.json.corrupt-")
            })
            .collect();
        assert_eq!(corrupt_files.len(), 1);
        let copy = std::fs::read_to_string(corrupt_files[0].path()).unwrap();
        assert_eq!(copy, broken);
    }

    #[test]
    fn backup_recovers_and_reports_issue() {
        let temp = TempDir::new("backup");
        make_standard_dirs(&temp);
        let data_dir = temp.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let config = data_dir.join("settings.json");
        std::fs::write(&config, "not json").unwrap();
        let valid = serde_json::json!({"schema_version": 1, "width": 1440, "height": 900});
        std::fs::write(
            data_dir.join("settings.json.bak"),
            serde_json::to_string_pretty(&valid).unwrap(),
        )
        .unwrap();
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["source"], "backup");
        assert_eq!(value["settings"]["width"], 1440);
        assert_eq!(value["settings"]["height"], 900);
        let codes: Vec<&str> = value["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"backup_restored"));
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "not json");
    }

    #[test]
    fn higher_schema_is_read_only_and_save_fails() {
        let temp = TempDir::new("readonly");
        make_standard_dirs(&temp);
        let data_dir = temp.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let config = data_dir.join("settings.json");
        let future = r#"{"schema_version": 2, "width": 1600, "future_key": {"a": 1}}"#;
        std::fs::write(&config, future).unwrap();
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["read_only"], true);
        assert_eq!(value["settings"]["width"], 1600);
        assert_eq!(value["settings"]["future_key"]["a"], 1);
        let codes: Vec<&str> = value["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"higher_schema_read_only"));
        assert_eq!(std::fs::read_to_string(&config).unwrap(), future);

        let failed = run_with(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--save",
                "--json",
            ]),
            Some(env_for(&temp)),
        );
        assert_eq!(failed.code, 1);
        let error_value: Value = serde_json::from_str(&failed.stdout).unwrap();
        assert_eq!(error_value["ok"], false);
        assert!(error_value["error"].as_str().unwrap().contains("read-only"));
        assert_eq!(std::fs::read_to_string(&config).unwrap(), future);
    }

    #[test]
    fn explicit_no_log_and_no_migrate_are_honored() {
        let temp = TempDir::new("nolog");
        make_standard_dirs(&temp);
        let legacy_dir = temp.join("home/.droidextend");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::write(legacy_dir.join("settings.json"), read_fixture()).unwrap();
        let data_dir = temp.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let config = data_dir.join("settings.json");
        let (run, value) = run_json(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--legacy-settings",
                legacy_dir.join("settings.json").to_str().unwrap(),
                "--no-migrate",
                "--no-log",
                "--json",
            ]),
            env_for(&temp),
        );
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert_eq!(value["source"], "missing");
        assert_eq!(value["log_path"], Value::Null);
        assert_eq!(value["legacy_migration"], Value::Null);
        assert!(!config.exists());
        assert!(!data_dir.join("DroidExtend.log").exists());
    }

    #[test]
    fn human_output_mentions_key_facts() {
        let temp = TempDir::new("human");
        make_standard_dirs(&temp);
        let run = run_with(&args(&["--version"]), Some(env_for(&temp)));
        assert!(run.stdout.contains(&format!("stage {STAGE}")));
        let data_dir = temp.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let config = data_dir.join("settings.json");
        let run = run_with(
            &args(&[
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--config",
                config.to_str().unwrap(),
                "--json",
            ]),
            Some(env_for(&temp)),
        );
        assert_eq!(run.code, 0);
        let value: Value = serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(value["ok"], true);
    }
}
