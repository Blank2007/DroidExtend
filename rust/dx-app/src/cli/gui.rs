//! GUI launcher of the UI entry (`DroidExtend.exe`).
//!
//! Stage 5 of the dual-process split: the UI process only parses the GUI
//! options, owns the single-instance gate and the one-time elevation request,
//! starts the Engine process and hands the window host to `dx-shell`. All
//! application state (settings, devices, sessions, updates, announcements)
//! lives in the Engine process and is reached over `dx-ipc`.

use std::ffi::OsString;
use std::path::PathBuf;

use super::CliRun;

const GUI_VALUE_OPTIONS: [&str; 4] = ["--data-dir", "--config", "--legacy-settings", "--log"];

/// Parsed options of the gui subcommand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiCliOptions {
    /// Start hidden in the tray.
    pub minimized: bool,
    /// Start streaming automatically once ready.
    pub stream: bool,
    /// Show the subcommand help.
    pub help: bool,
    /// Optional data-directory override.
    pub data_dir: Option<PathBuf>,
    /// Optional settings path override.
    pub config: Option<PathBuf>,
    /// Skip the startup elevation request (tests, automation, mirror-only runs).
    pub no_elevate: bool,
}

/// Parses the tokens that follow the gui subcommand.
pub fn parse_gui_args(tokens: &[OsString]) -> Result<GuiCliOptions, String> {
    let mut options = GuiCliOptions::default();
    let mut index = 0usize;
    while index < tokens.len() {
        let raw = tokens[index].to_string_lossy().into_owned();
        let token = raw.as_str();
        match token {
            "--minimized" => options.minimized = true,
            "--stream" => options.stream = true,
            "--no-elevate" => options.no_elevate = true,
            "-h" | "--help" => options.help = true,
            "--data-dir" | "--config" => {
                let Some(value) = tokens.get(index + 1) else {
                    return Err(format!("option {token} requires a value"));
                };
                if value.is_empty() {
                    return Err(format!("option {token} requires a non-empty value"));
                }
                if token == "--data-dir" {
                    options.data_dir = Some(PathBuf::from(value));
                } else {
                    options.config = Some(PathBuf::from(value));
                }
                index += 1;
            }
            other => {
                if let Some(rest) = other.strip_prefix("--data-dir=") {
                    options.data_dir = Some(PathBuf::from(rest));
                } else if let Some(rest) = other.strip_prefix("--config=") {
                    options.config = Some(PathBuf::from(rest));
                } else if other.starts_with('-') {
                    return Err(format!("unknown option '{other}'"));
                } else {
                    return Err(format!("unexpected argument '{other}'"));
                }
            }
        }
        index += 1;
    }
    Ok(options)
}

/// Help text of dx-app gui.
pub fn gui_usage_text() -> String {
    format!(
        "DroidExtend dx-app gui -- native window host (stage {}: {})\n\nUsage:\n  dx-app gui [--minimized] [--stream] [--no-elevate] [--data-dir <DIR>] [--config <FILE>] [--help]\n\nOptions:\n  --minimized        Start hidden in the tray (autostart mode)\n  --stream           Start streaming automatically once a phone is ready\n  --no-elevate       Do not request administrator rights at startup\n  --data-dir <DIR>   Override the data directory (settings and logs)\n  --config <FILE>    Settings file path (defaults to <data-dir>/settings.json)\n  -h, --help         Show this help\n",
        dx_core::STAGE,
        dx_core::STAGE_NAME
    )
}

/// Finds the gui subcommand in full program arguments and returns its tokens.
pub(crate) fn find_gui_tokens(args: &[OsString]) -> Option<Vec<OsString>> {
    let mut index = 0usize;
    let mut after_double_dash = false;
    let mut positional: Option<usize> = None;
    while index < args.len() {
        let raw = args[index].to_string_lossy();
        let token = raw.as_ref();
        if after_double_dash {
            positional = Some(index);
            break;
        }
        if token == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            let name = token.split('=').next().unwrap_or(token);
            if GUI_VALUE_OPTIONS.contains(&name) && !token.contains('=') {
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        positional = Some(index);
        break;
    }
    let first = positional?;
    let first_text = args[first].to_string_lossy();
    if first_text == "gui" {
        let mut tokens: Vec<OsString> = Vec::with_capacity(args.len().saturating_sub(1));
        for (offset, arg) in args.iter().enumerate() {
            if offset != first {
                tokens.push(arg.clone());
            }
        }
        return Some(tokens);
    }
    if first_text == "help"
        && args
            .get(first + 1)
            .map(|arg| arg.to_string_lossy() == "gui")
            .unwrap_or(false)
    {
        let mut tokens: Vec<OsString> = Vec::with_capacity(args.len().saturating_sub(first));
        tokens.push(OsString::from("--help"));
        for arg in args.iter().skip(first + 2) {
            tokens.push(arg.clone());
        }
        return Some(tokens);
    }
    None
}

/// Stage 10: installed default entry. When the executable is named
/// `DroidExtend.exe` (case-insensitive) and the command line holds nothing but
/// top-level GUI options (`--minimized`, `--stream`, `--no-elevate`,
/// `--data-dir`, `--config`) or is empty, it behaves as `DroidExtend.exe gui
/// ...`. This covers double-clicking the installed exe and auto-start entries
/// written by 2.4.9/beta builds (which omitted the `gui` subcommand). Any
/// other exe name (dx-app.exe, test binaries) or any other token keeps the
/// explicit dispatch behaviour.
pub(crate) fn implicit_gui_tokens_for_exe(
    exe_name: &str,
    args: &[OsString],
) -> Option<Vec<OsString>> {
    if !exe_name.eq_ignore_ascii_case("DroidExtend.exe") {
        return None;
    }
    let mut tokens: Vec<OsString> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let raw = args[index].to_string_lossy();
        let token: &str = raw.as_ref();
        match token {
            "--minimized" | "--stream" | "--no-elevate" => tokens.push(args[index].clone()),
            "--data-dir" | "--config" => {
                let value = args.get(index + 1)?;
                if value.is_empty() {
                    return None;
                }
                tokens.push(args[index].clone());
                tokens.push(value.clone());
                index += 1;
            }
            other if other.starts_with("--data-dir=") || other.starts_with("--config=") => {
                tokens.push(args[index].clone());
            }
            _ => return None,
        }
        index += 1;
    }
    Some(tokens)
}

/// Real process entry for the GUI: parses arguments and shows help/usage errors
/// before taking the single-instance gate, the one-time UAC gate and the
/// Engine launch.
pub(crate) fn run_gui_entry(tokens: &[OsString], raw_args: &[OsString]) -> CliRun {
    let options = match parse_gui_args(tokens) {
        Ok(options) => options,
        Err(message) => {
            return CliRun {
                code: 2,
                stdout: String::new(),
                stderr: format!("dx-app gui: {message}\n\n{}", gui_usage_text()),
            };
        }
    };
    if options.help {
        return CliRun {
            code: 0,
            stdout: gui_usage_text(),
            stderr: String::new(),
        };
    }
    launch_gui(&options, tokens, raw_args)
}

#[cfg(windows)]
fn launch_gui(options: &GuiCliOptions, tokens: &[OsString], raw_args: &[OsString]) -> CliRun {
    use dx_shell::single::{self, SingleInstance};

    // 1. Single instance stays in the UI process: the second launch brings the
    //    existing window forward and exits without starting another Engine.
    let _single = match SingleInstance::acquire(&single::instance_name()) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            let _ = single::activate_existing(dx_shell::WINDOW_TITLE);
            return CliRun {
                code: 0,
                stdout: String::new(),
                stderr: String::new(),
            };
        }
        Err(err) => {
            return CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("dx-app gui: 单实例检查失败: {err}\n"),
            };
        }
    };

    // 2. One-time elevation request (release builds; `--no-elevate` and
    //    `DX_NO_ELEVATE=1` skip it).
    if !options.no_elevate {
        if let Some(run) = elevation_gate(raw_args) {
            return run;
        }
    }

    // 3. Start the Engine (same-directory executable) and wait for Ready/hello.
    let link = match dx_shell::EngineLink::start(tokens) {
        Ok(link) => link,
        Err(err) => {
            return CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("dx-app gui: 无法启动引擎：{err}\n"),
            };
        }
    };

    // 4. Window host (WebView2 data directory lives next to settings/logs).
    let resolver = resolver_for(options);
    let webview_dir = resolver.data_dir().join("webview2");
    let gui_options = dx_shell::GuiOptions {
        minimized: options.minimized,
        stream: options.stream,
        data_dir: Some(webview_dir),
        config_path: options.config.clone(),
    };
    match dx_shell::run_gui_remote(gui_options, link) {
        Ok(code) => CliRun {
            code: u8::try_from(code).unwrap_or(1),
            stdout: String::new(),
            stderr: String::new(),
        },
        Err(err) => CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("dx-app gui: {err}\n"),
        },
    }
}

#[cfg(not(windows))]
fn launch_gui(_options: &GuiCliOptions, _tokens: &[OsString], _raw_args: &[OsString]) -> CliRun {
    CliRun {
        code: 1,
        stdout: String::new(),
        stderr: "dx-app gui: the native window host requires Windows\n".to_string(),
    }
}

/// Builds the path resolver for the UI process (settings/log locations and the
/// WebView2 data directory).
#[cfg(windows)]
fn resolver_for(options: &GuiCliOptions) -> dx_core::paths::PathResolver {
    use dx_core::paths::{program_dir, PathEnvironment, PathResolver};

    let mut env = PathEnvironment::from_process(program_dir());
    if let Some(dir) = &options.data_dir {
        env.env_data_dir = Some(dir.clone());
    }
    PathResolver::new(env)
}

/// `--no-elevate` or `DX_NO_ELEVATE=1` skips the startup elevation request.
#[cfg(all(windows, not(debug_assertions)))]
fn elevation_skipped_by_env() -> bool {
    std::env::var("DX_NO_ELEVATE")
        .map(|value| {
            let value = value.trim().to_ascii_lowercase();
            value == "1" || value == "true" || value == "yes"
        })
        .unwrap_or(false)
}

#[cfg(all(windows, not(debug_assertions)))]
fn elevation_gate(raw_args: &[OsString]) -> Option<CliRun> {
    use dx_core::win::{ensure_elevated, message_box, ElevateResult};

    if elevation_skipped_by_env() {
        return None;
    }
    match ensure_elevated(raw_args) {
        ElevateResult::AlreadyAdmin | ElevateResult::Skipped => None,
        ElevateResult::Relaunched => Some(CliRun {
            code: 0,
            stdout: String::new(),
            stderr: String::new(),
        }),
        ElevateResult::Cancelled => {
            message_box(
                "DroidExtend",
                "没有获得管理员权限，程序已退出。\n\nDroidExtend 只在启动时请求一次管理员权限；同意后本次运行期间不再弹出权限窗口。",
            );
            Some(CliRun {
                code: 1,
                stdout: String::new(),
                stderr: "dx-app gui: 未获得管理员授权，程序已退出。\n".to_string(),
            })
        }
        ElevateResult::Failed(err) => {
            message_box(
                "DroidExtend",
                &format!(
                    "请求管理员权限失败：{err}\n\n请稍后重试，或用管理员身份运行 DroidExtend。"
                ),
            );
            Some(CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("dx-app gui: 请求管理员权限失败: {err}\n"),
            })
        }
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn elevation_gate(_raw_args: &[OsString]) -> Option<CliRun> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_all_gui_options() {
        let parsed = parse_gui_args(&os(&[
            "--minimized",
            "--stream",
            "--no-elevate",
            "--data-dir",
            "D:\\data",
            "--config=C:\\settings.json",
        ]))
        .expect("parse");
        assert!(parsed.minimized);
        assert!(parsed.stream);
        assert!(parsed.no_elevate);
        assert_eq!(parsed.data_dir, Some(PathBuf::from("D:\\data")));
        assert_eq!(parsed.config, Some(PathBuf::from("C:\\settings.json")));
        assert!(!parsed.help);
        assert!(parse_gui_args(&os(&["--help"])).expect("parse").help);
    }

    #[test]
    fn rejects_unknown_and_incomplete_options() {
        assert!(parse_gui_args(&os(&["--bogus"])).is_err());
        assert!(parse_gui_args(&os(&["positional"])).is_err());
        assert!(parse_gui_args(&os(&["--data-dir"])).is_err());
        assert!(parse_gui_args(&os(&["--config"])).is_err());
    }

    #[test]
    fn usage_text_mentions_stage_and_options() {
        let text = gui_usage_text();
        assert!(text.contains("dx-app gui"));
        assert!(text.contains("--minimized"));
        assert!(text.contains("--stream"));
        assert!(text.contains(&dx_core::STAGE.to_string()));
    }

    #[test]
    fn finds_explicit_gui_and_help_gui() {
        assert_eq!(
            find_gui_tokens(&os(&["gui", "--stream"])),
            Some(os(&["--stream"]))
        );
        assert_eq!(
            find_gui_tokens(&os(&["--data-dir", "D", "gui", "--minimized"])),
            Some(os(&["--data-dir", "D", "--minimized"]))
        );
        assert_eq!(
            find_gui_tokens(&os(&["help", "gui"])),
            Some(os(&["--help"]))
        );
        assert_eq!(find_gui_tokens(&os(&["device", "list"])), None);
        assert_eq!(find_gui_tokens(&os(&["--minimized"])), None);
    }

    #[test]
    fn implicit_gui_only_for_installed_exe_name() {
        assert_eq!(
            implicit_gui_tokens_for_exe("DroidExtend.exe", &[]),
            Some(Vec::new())
        );
        assert_eq!(
            implicit_gui_tokens_for_exe("DroidExtend.exe", &os(&["--minimized"])),
            Some(os(&["--minimized"]))
        );
        assert_eq!(
            implicit_gui_tokens_for_exe("DroidExtend.exe", &os(&["--data-dir", "D"])),
            Some(os(&["--data-dir", "D"]))
        );
        assert_eq!(
            implicit_gui_tokens_for_exe("DroidExtend.exe", &os(&["device", "list"])),
            None
        );
        assert_eq!(implicit_gui_tokens_for_exe("dx-app.exe", &[]), None);
    }

    #[test]
    fn help_entry_does_not_launch_anything() {
        let run = run_gui_entry(&os(&["--help"]), &os(&["gui", "--help"]));
        assert_eq!(run.code, 0);
        assert!(run.stdout.contains("dx-app gui"));
        assert!(run.stderr.is_empty());
    }

    #[test]
    fn parse_errors_are_reported_with_usage() {
        let run = run_gui_entry(&os(&["--bogus"]), &os(&["gui", "--bogus"]));
        assert_eq!(run.code, 2);
        assert!(run.stderr.contains("unknown option '--bogus'"));
        assert!(run.stderr.contains("Usage:"));
    }
}
