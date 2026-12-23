//! DroidExtend Engine executable.
//!
//! Startup order (stage 4):
//!
//! 1. load paths, configuration and the log (prefix carries the process name
//!    and PID);
//! 2. take the per-session singleton mutex;
//! 3. initialise the service layer (`Engine::new`, which loads settings);
//! 4. bind the IPC server;
//! 5. mark the Engine Ready and serve connections until shutdown.
//!
//! Release builds use the Windows GUI subsystem so a background Engine
//! launched by the UI never flashes a console window; debug builds keep the
//! console for diagnostics.
//!
//! CLI:
//!
//! - `--pipe <name>`: explicit pipe name (defaults to the per-user pipe);
//! - `--data-dir <path>`: data directory holding settings, logs and caches;
//! - `--version` / `-V`;
//! - `--help` / `-h`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(unsafe_code)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use dx_core::log::{Level, LogOptions, Logger};
use dx_core::paths::{program_dir, PathEnvironment, PathResolver};
use dx_engine::engine::Engine;
use dx_engine::instance::InstanceGuard;
use dx_engine::server::{EngineServer, EngineServerConfig};

const EXIT_OK: u8 = 0;
const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

const HELP: &str = "\
DroidExtend Engine

USAGE:
    dx-engine [OPTIONS]

OPTIONS:
    --pipe <name>        Explicit IPC pipe name (default: per-user default pipe)
    --data-dir <path>    Data directory (settings.json, logs); created if missing
    -V, --version        Print the Engine version and exit
    -h, --help           Print this help and exit
";

/// Parsed command line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Arguments {
    pipe: Option<String>,
    data_dir: Option<PathBuf>,
    help: bool,
    version: bool,
}

fn main() -> ExitCode {
    ExitCode::from(run(std::env::args_os().skip(1)))
}

fn run<I>(args: I) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}\n\n{HELP}");
            return EXIT_USAGE;
        }
    };
    if args.help {
        println!("{HELP}");
        return EXIT_OK;
    }
    if args.version {
        println!("DroidExtend Engine {}", dx_engine::VERSION);
        return EXIT_OK;
    }
    if let Some(dir) = &args.data_dir {
        if let Err(err) = std::fs::create_dir_all(dir) {
            eprintln!("cannot create data directory {}: {err}", dir.display());
            return EXIT_FAILURE;
        }
    }
    let resolver = build_resolver(args.data_dir.as_deref());

    // 1. Logging first so every later step leaves a trace (name + PID).
    let boot = Logger::open(resolver.log_path(), &log_prefix(), log_options());
    boot.info(&format!(
        "engine bootstrap (version {}, pid {})",
        dx_engine::VERSION,
        std::process::id()
    ));

    // 2. Per-session singleton mutex.
    let guard = match InstanceGuard::acquire() {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            boot.info("another Engine instance already owns this session; exiting");
            return EXIT_OK;
        }
        Err(err) => {
            let message = format!("single-instance mutex failed: {err}");
            boot.error(&message);
            write_startup_error(&resolver, &message);
            return EXIT_FAILURE;
        }
    };
    boot.info(&format!("singleton mutex acquired: {}", guard.name()));

    // 3. Initialise the service layer (also loads settings.json).
    let engine = Engine::new(resolver.clone());
    install_panic_hook(&engine);
    let logs = Arc::clone(engine.core().logs());
    logs.info(&format!(
        "engine services ready; data dir {}",
        resolver.data_dir().display()
    ));

    // 4. IPC server.
    let config = match args.pipe.clone() {
        Some(pipe) => EngineServerConfig::at(pipe),
        None => EngineServerConfig::new(),
    };
    let server = match EngineServer::bind_with(Arc::clone(&engine), config) {
        Ok(server) => server,
        Err(err) => {
            let message = format!("ipc server bind failed: {err}");
            logs.error(&message);
            write_startup_error(&resolver, &message);
            return EXIT_FAILURE;
        }
    };
    logs.info(&format!(
        "engine ipc server listening on {}",
        server.pipe_name()
    ));

    // 5. Ready, then serve until shutdown is requested.
    engine.mark_ready();
    let result = server.run();
    if let Err(err) = &result {
        logs.error(&format!("ipc server stopped with an error: {err}"));
    }
    // Give the drain thread a bounded chance to finish the Stopped transition.
    let _ = engine.core().wait_shutdown(Duration::from_secs(5));
    logs.info("engine process exiting");
    drop(guard);
    match result {
        Ok(()) => EXIT_OK,
        Err(_) => EXIT_FAILURE,
    }
}

/// Log prefix carrying the process name and PID on every line and header.
fn log_prefix() -> String {
    format!("engine pid={}", std::process::id())
}

fn log_options() -> LogOptions {
    LogOptions {
        min_level: Level::Info,
        console: false,
        local_time: true,
        show_level: true,
        ..LogOptions::default()
    }
}

/// Builds the path resolver, applying an explicit `--data-dir` override.
fn build_resolver(data_dir: Option<&Path>) -> PathResolver {
    let mut env = PathEnvironment::from_process(program_dir());
    if let Some(dir) = data_dir {
        // create_dir_all ran before this call, so the override is usable.
        env.env_data_dir = Some(dir.to_path_buf());
    }
    PathResolver::new(env)
}

/// Best-effort side file for failures that happen before the log is reliable.
fn write_startup_error(resolver: &PathResolver, message: &str) {
    let side = resolver.data_dir().join("engine-startup-error.txt");
    let _ = std::fs::write(
        side,
        format!(
            "{} engine pid={} startup failure: {message}\n",
            dx_core::clock::now_unix_ms(),
            std::process::id()
        ),
    );
}

/// Routes panics to the engine log file so a background crash is diagnosable.
fn install_panic_hook(engine: &Arc<Engine>) {
    let logs = Arc::clone(engine.core().logs());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown location".to_string());
        logs.error(&format!(
            "engine panic at {location}: {info} (pid {})",
            std::process::id()
        ));
        previous(info);
    }));
}

/// Parses `dx-engine` arguments; `Err` carries a human-readable reason.
fn parse_args<I>(args: I) -> Result<Arguments, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut parsed = Arguments::default();
    let mut iter = args.into_iter();
    while let Some(raw) = iter.next() {
        let text = raw
            .to_str()
            .ok_or_else(|| "arguments must be valid UTF-8".to_string())?;
        if text == "-h" || text == "--help" {
            parsed.help = true;
        } else if text == "-V" || text == "--version" {
            parsed.version = true;
        } else if text == "--pipe" {
            let value = iter
                .next()
                .ok_or_else(|| "--pipe requires a value".to_string())?;
            parsed.pipe = Some(
                value
                    .into_string()
                    .map_err(|_| "--pipe value must be valid UTF-8".to_string())?,
            );
        } else if let Some(value) = text.strip_prefix("--pipe=") {
            if value.is_empty() {
                return Err("--pipe requires a value".to_string());
            }
            parsed.pipe = Some(value.to_string());
        } else if text == "--data-dir" {
            let value = iter
                .next()
                .ok_or_else(|| "--data-dir requires a value".to_string())?;
            if value.is_empty() {
                return Err("--data-dir requires a value".to_string());
            }
            parsed.data_dir = Some(PathBuf::from(value));
        } else if let Some(value) = text.strip_prefix("--data-dir=") {
            if value.is_empty() {
                return Err("--data-dir requires a value".to_string());
            }
            parsed.data_dir = Some(PathBuf::from(value));
        } else {
            return Err(format!("unknown argument: {text}"));
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn defaults_have_no_overrides() {
        let parsed = parse_args(args(&[])).expect("parse");
        assert_eq!(parsed, Arguments::default());
    }

    #[test]
    fn parses_pipe_and_data_dir_in_both_forms() {
        let parsed =
            parse_args(args(&["--pipe", "\\\\.\\pipe\\x", "--data-dir", "C:\\d"])).expect("parse");
        assert_eq!(parsed.pipe.as_deref(), Some("\\\\.\\pipe\\x"));
        assert_eq!(parsed.data_dir, Some(PathBuf::from("C:\\d")));

        let parsed =
            parse_args(args(&["--pipe=\\\\.\\pipe\\y", "--data-dir=C:\\e"])).expect("parse");
        assert_eq!(parsed.pipe.as_deref(), Some("\\\\.\\pipe\\y"));
        assert_eq!(parsed.data_dir, Some(PathBuf::from("C:\\e")));
    }

    #[test]
    fn parses_help_and_version() {
        assert!(parse_args(args(&["--help"])).expect("parse").help);
        assert!(parse_args(args(&["-h"])).expect("parse").help);
        assert!(parse_args(args(&["--version"])).expect("parse").version);
        assert!(parse_args(args(&["-V"])).expect("parse").version);
    }

    #[test]
    fn rejects_unknown_arguments_and_missing_values() {
        assert!(parse_args(args(&["--nope"])).is_err());
        assert!(parse_args(args(&["--pipe"])).is_err());
        assert!(parse_args(args(&["--pipe="])).is_err());
        assert!(parse_args(args(&["--data-dir"])).is_err());
        assert!(parse_args(args(&["--data-dir="])).is_err());
    }

    #[test]
    fn log_prefix_names_process_and_pid() {
        let prefix = log_prefix();
        assert!(
            prefix.starts_with("engine pid="),
            "unexpected prefix: {prefix}"
        );
        assert!(prefix.ends_with(&std::process::id().to_string()));
    }

    #[test]
    fn data_dir_override_is_applied() {
        let dir = std::env::temp_dir().join(format!(
            "dx-engine-main-test-{}-{}",
            std::process::id(),
            dx_core::clock::now_unix_ms()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let resolver = build_resolver(Some(&dir));
        assert_eq!(resolver.data_dir(), dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
