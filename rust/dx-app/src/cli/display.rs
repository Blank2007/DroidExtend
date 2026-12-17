//! `dx-app display` - virtual display control CLI for stage 4.
//!
//! Every subcommand is a thin wrapper around `dx-display`: argument parsing,
//! validation, exit codes and human/JSON rendering live here, while all Win32
//! and VDD work happens in the library. The display CLI never reads or writes
//! settings files or logs; only explicitly mutating subcommands touch the
//! desktop or the driver.
//!
//! The lightweight `dx-app --fix-display` shortcut is scanned before any other
//! argument parsing ([`scan_fix_display_os`]) so it never depends on settings,
//! logs, migrations or the GUI.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use dx_core::i18n::Language;
use dx_core::paths::{PathEnvironment, PathResolver};
use dx_core::serde_json::{self, json, Map, Value};
use dx_core::DxError;
use dx_display::display::{default_settings_dir, DisplayBackend};
use dx_display::repair;
use dx_display::selfheal;
use dx_display::types::{
    ApplyRequest, AttachRequest, DesktopRect, DisplayMode, FixDisplayResult, ForeignAdapter,
    PathRow, Position, ReleaseResult, ScanRow, SelfHealReport, VddStatus,
};
use dx_display::xml;

/// Stage-1 options that consume the following token as their value.
const VALUE_OPTIONS: [&str; 6] = [
    "--data-dir",
    "--config",
    "--legacy-settings",
    "--log",
    "--root",
    "--settings-dir",
];

/// Default wait for the fast enable/disable paths.
const DEFAULT_FAST_WAIT_SECS: f64 = 5.0;
/// Default timeout for `vdd reload-modes`.
const DEFAULT_RELOAD_TIMEOUT_SECS: f64 = 30.0;
/// Upper bound accepted for `--wait`.
const MAX_WAIT_SECS: f64 = 3600.0;

/// Injected dependencies for the display CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayCliDeps {
    /// Program root directory.
    pub root: PathBuf,
    /// Data directory used by the self-heal commands.
    pub data_dir: PathBuf,
    /// VDD settings directory containing `vdd_settings.xml`.
    pub settings_dir: PathBuf,
}

/// Options for the early top-level `--fix-display` entry point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FixDisplayOptions {
    /// Suppress the message box (`--no-box`).
    pub no_box: bool,
    /// Print the `FixDisplayResult` document as JSON (`--json`).
    pub json: bool,
    /// Explicit program root (`--root`).
    pub root: Option<PathBuf>,
    /// Explicit data directory (`--data-dir`).
    pub data_dir: Option<PathBuf>,
    /// Explicit VDD settings directory (`--settings-dir`).
    pub settings_dir: Option<PathBuf>,
}

/// Invalid `--fix-display` command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixDisplayError {
    /// Error message shown to the user.
    pub message: String,
    /// True when a JSON error document was requested.
    pub json: bool,
}

/// Detection result of the early `--fix-display` scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixDisplayScan {
    /// `--fix-display` is absent; run the normal CLI.
    NotPresent,
    /// `--fix-display` is present and its options were parsed.
    Present(FixDisplayOptions),
    /// `--fix-display` is present but the command line is invalid (exit 2).
    Invalid(FixDisplayError),
}

struct SubcommandSpec {
    name: &'static str,
    usage: &'static str,
    zh: &'static str,
    en: &'static str,
}

const SUBCOMMANDS: &[SubcommandSpec] = &[
    SubcommandSpec {
        name: "status",
        usage: "dx-app display status [OPTIONS]",
        zh: "显示虚拟屏状态、扫描结果、显示器与桌面路径（只读）。",
        en: "Show virtual display state, scan rows, monitors and desktop paths (read-only).",
    },
    SubcommandSpec {
        name: "scan",
        usage: "dx-app display scan [OPTIONS]",
        zh: "列出显示适配器并标记归属（只读，不做任何修改）。",
        en: "List display adapters with ownership flags (read-only).",
    },
    SubcommandSpec {
        name: "extend",
        usage: "dx-app display extend --width W --height H [--hz N] [--position right|left|above|below|X,Y] [--gap N]",
        zh: "把扩展虚拟屏附到桌面并设置模式和位置（--hz 为正整数，省略默认 60）。",
        en: "Attach the extension display at a mode and position (--hz is a positive integer, default 60 when omitted).",
    },
    SubcommandSpec {
        name: "mirror",
        usage: "dx-app display mirror [--monitor NAME] [OPTIONS]",
        zh: "选择镜像模式要采集的物理显示器（只读）。",
        en: "Select the physical monitor to capture in mirror mode (read-only).",
    },
    SubcommandSpec {
        name: "retarget",
        usage: "dx-app display retarget --device NAME --width W --height H [--hz N] [--position ...] [--gap N]",
        zh: "把正在运行的虚拟屏调整到新的模式和位置（只接受本程序 MttVDD 的虚拟屏；--hz 为正整数，省略默认 60）。",
        en: "Move a running virtual display to a new mode and position (only our own MttVDD virtual display is accepted; --hz is a positive integer, default 60 when omitted).",
    },
    SubcommandSpec {
        name: "attach",
        usage: "dx-app display attach --device NAME [--width W --height H] [--hz N]",
        zh: "把指定的虚拟显示设备附加到桌面，给了 --width/--height 时会切到该模式（只接受本程序 MttVDD 的虚拟屏；--width 与 --height 必须成对给出，--hz 为正整数，省略默认 60；模式表里没有的尺寸会改用最接近的现有模式，新增尺寸请用 extend/retarget）。",
        en: "Attach the named virtual display device to the desktop and switch it to the requested mode when --width/--height are given (only our own MttVDD virtual display is accepted; --width and --height go together; --hz is a positive integer, default 60 when omitted; a size missing from the driver mode table falls back to the nearest advertised mode -- use extend/retarget to add a new size).",
    },
    SubcommandSpec {
        name: "detach",
        usage: "dx-app display detach --device NAME",
        zh: "把指定的虚拟显示设备从桌面上分离（只接受本程序 MttVDD 的虚拟屏）。",
        en: "Detach the named virtual display device from the desktop (only our own MttVDD virtual display is accepted).",
    },
    SubcommandSpec {
        name: "stop",
        usage: "dx-app display stop [OPTIONS]",
        zh: "把虚拟屏从桌面摘下来，但保持驱动运行。",
        en: "Take our virtual screen off the desktop while keeping the driver running.",
    },
    SubcommandSpec {
        name: "topology",
        usage: "dx-app display topology [extend|validate]",
        zh: "应用扩展拓扑，或只校验当前拓扑（默认 validate，只读）。",
        en: "Apply the extend topology, or validate it (default validate, read-only).",
    },
    SubcommandSpec {
        name: "release",
        usage: "dx-app display release [--disable-node] [--fast]",
        zh: "摘掉残留的虚拟屏，可选同时禁用设备节点。",
        en: "Release leftover virtual screens, optionally disabling the device node.",
    },
    SubcommandSpec {
        name: "vdd",
        usage: "dx-app display vdd <status|enable|disable|enable-fast|disable-fast|restart|reload-modes|install|uninstall> [--wait SECS] [--width W --height H]",
        zh: "查询或控制虚拟显示器驱动、设备节点与模式表。",
        en: "Inspect or control the VDD driver, device node and mode table.",
    },
    SubcommandSpec {
        name: "xml",
        usage: "dx-app display xml <show|room|add-resolution|set-count> [--width W --height H --hz N] [--count N]",
        zh: "查看或修改 vdd_settings.xml 里的分辨率与显示器数量。",
        en: "Inspect or edit resolutions and monitor count in vdd_settings.xml.",
    },
    SubcommandSpec {
        name: "self-heal",
        usage: "dx-app display self-heal [OPTIONS]",
        zh: "执行启动自愈：写运行标记，若上次未正常退出则清理残留。",
        en: "Run start-up self-heal: write the run marker; clean leftovers if the last exit was unclean.",
    },
    SubcommandSpec {
        name: "power-off",
        usage: "dx-app display power-off [OPTIONS]",
        zh: "执行关机前自愈：快速释放虚拟屏并禁用设备节点。",
        en: "Run shutdown self-heal: quickly release the display and disable the node.",
    },
    SubcommandSpec {
        name: "fix-display",
        usage: "dx-app display fix-display [--no-box]",
        zh: "执行屏幕修复（等同于 dx-app --fix-display）。",
        en: "Run the screen repair (equivalent to dx-app --fix-display).",
    },
    SubcommandSpec {
        name: "help",
        usage: "dx-app display help [SUBCOMMAND]",
        zh: "显示总帮助或某个子命令的帮助。",
        en: "Show the general help or one subcommand help.",
    },
];

fn is_en(lang: Language) -> bool {
    matches!(lang, Language::En)
}

fn t(lang: Language, zh: &str, en: &str) -> String {
    if is_en(lang) {
        en.to_string()
    } else {
        zh.to_string()
    }
}

fn yes_no(lang: Language, flag: bool) -> &'static str {
    match (is_en(lang), flag) {
        (false, true) => "是",
        (false, false) => "否",
        (true, true) => "yes",
        (true, false) => "no",
    }
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn ensure_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with("\n") {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

fn join_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn full_help(lang: Language) -> String {
    let mut text = String::new();
    if is_en(lang) {
        text.push_str(
            "DroidExtend display CLI -- stage 4 virtual display control (dx-app display)\n\n",
        );
        text.push_str("USAGE:\n  dx-app display <SUBCOMMAND> [OPTIONS]\n  dx-app display <SUBCOMMAND> --help\n  dx-app help display\n  dx-app --fix-display [--no-box] [--json] [--root DIR] [--data-dir DIR] [--settings-dir DIR]\n\n");
        text.push_str("SUBCOMMANDS:\n");
    } else {
        text.push_str("DroidExtend display CLI -- 阶段 4 虚拟显示器控制 (dx-app display)\n\n");
        text.push_str("用法:\n  dx-app display <子命令> [选项]\n  dx-app display <子命令> --help\n  dx-app help display\n  dx-app --fix-display [--no-box] [--json] [--root DIR] [--data-dir DIR] [--settings-dir DIR]\n\n");
        text.push_str("子命令:\n");
    }
    for spec in SUBCOMMANDS {
        let desc = if is_en(lang) { spec.en } else { spec.zh };
        text.push_str(&format!("  {}\n      {desc}\n", spec.usage));
    }
    if is_en(lang) {
        text.push_str("\nCOMMON OPTIONS:\n  --json              Print one JSON document on stdout\n  --lang zh|en        Language of human-readable output (default zh)\n  --root DIR          Program root directory\n  --data-dir DIR      Data directory (self-heal commands)\n  --settings-dir DIR  VDD settings directory (default C:\\VirtualDisplayDriver)\n  --help, -h          Show help\n");
        text.push_str("\nRead-only subcommands: status, scan, mirror, topology validate, xml show, xml room, vdd status.\nMutating subcommands operate on the real desktop, driver or settings file; do not run them in automated tests.\n");
        text.push_str("\n--hz N is a positive integer; when omitted it defaults to 60 (--hz 0 is a usage error, exit 2).\n");
        text.push_str("Ownership and safety: retarget, attach and detach only accept this program's own MttVDD virtual display; physical monitors and third-party virtual displays are rejected (exit 1).\n");
        text.push_str("Option scope: stage 4 display subcommands only use --json/--lang/--root/--data-dir/--settings-dir; they do not read config, legacy settings or log files (--config/--legacy-settings/--log are not part of this stage).\n");
        text.push_str("\nExit codes: 0 success, 1 runtime error, 2 usage error.\n");
    } else {
        text.push_str("\n通用选项:\n  --json              只向 stdout 输出一个 JSON 文档\n  --lang zh|en        人类可读输出的语言（默认 zh）\n  --root DIR          程序根目录\n  --data-dir DIR      数据目录（自愈相关命令使用）\n  --settings-dir DIR  VDD 设置目录（默认 C:\\VirtualDisplayDriver）\n  --help, -h          显示帮助\n");
        text.push_str("\n只读子命令: status, scan, mirror, topology validate, xml show, xml room, vdd status。\n修改类子命令会操作真实的桌面、驱动或设置文件，不要在自动化测试中运行。\n");
        text.push_str("\n--hz N 为正整数，省略时默认 60（--hz 0 视为用法错误，退出码 2）。\n");
        text.push_str("归属与安全: retarget、attach、detach 只接受本程序自己的 MttVDD 虚拟屏；物理显示器和其他软件的虚拟屏会被拒绝（退出码 1）。\n");
        text.push_str("选项范围: 阶段 4 的 display 子命令只使用 --json/--lang/--root/--data-dir/--settings-dir，不读取配置、旧设置或日志文件（--config/--legacy-settings/--log 不属于本阶段）。\n");
        text.push_str("\n退出码: 0 成功，1 运行错误，2 用法错误。\n");
    }
    text
}

fn subcommand_help(lang: Language, name: &str) -> Option<String> {
    let spec = SUBCOMMANDS.iter().find(|spec| spec.name == name)?;
    let desc = if is_en(lang) { spec.en } else { spec.zh };
    if is_en(lang) {
        Some(format!(
            "USAGE:\n  {}\n\n{desc}\n\nRun dx-app display --help for the full command list.\n",
            spec.usage
        ))
    } else {
        Some(format!(
            "用法:\n  {}\n\n{desc}\n\n运行 dx-app display --help 查看完整子命令列表。\n",
            spec.usage
        ))
    }
}

fn help_run(topic: Option<&str>, lang: Language, json_mode: bool) -> crate::cli::CliRun {
    let text = match topic {
        Some(name) => subcommand_help(lang, name).unwrap_or_else(|| full_help(lang)),
        None => full_help(lang),
    };
    if json_mode {
        let value = json!({ "ok": true, "command": "help", "help": text });
        crate::cli::CliRun {
            code: 0,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        crate::cli::CliRun {
            code: 0,
            stdout: ensure_newline(&text),
            stderr: String::new(),
        }
    }
}

fn usage_error(message: &str, json_mode: bool) -> crate::cli::CliRun {
    if json_mode {
        let value = json!({ "ok": false, "error": message, "user_message": message });
        crate::cli::CliRun {
            code: 2,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        crate::cli::CliRun {
            code: 2,
            stdout: String::new(),
            stderr: format!("dx-app display: {message}\n\nRun dx-app display --help for usage.\n"),
        }
    }
}

/// Runs the `display` CLI for `tokens` (the arguments after `display`).
pub fn run_display_cli(tokens: &[OsString], deps: &DisplayCliDeps) -> crate::cli::CliRun {
    let strings: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let json_requested = strings.iter().any(|token| token == "--json");
    let parsed = match parse_display(&strings) {
        Ok(options) => options,
        Err(message) => return usage_error(&message, json_requested),
    };
    if parsed.command == "help" {
        return help_run(parsed.action.as_deref(), parsed.lang, parsed.json);
    }
    if parsed.help {
        let topic = if parsed.command.is_empty() {
            None
        } else {
            Some(parsed.command.as_str())
        };
        return help_run(topic, parsed.lang, parsed.json);
    }
    if let Err(message) = validate_options(&parsed) {
        return usage_error(&message, parsed.json);
    }
    let effective = DisplayCliDeps {
        root: parsed.root.clone().unwrap_or_else(|| deps.root.clone()),
        data_dir: parsed
            .data_dir
            .clone()
            .unwrap_or_else(|| deps.data_dir.clone()),
        settings_dir: parsed
            .settings_dir
            .clone()
            .unwrap_or_else(|| deps.settings_dir.clone()),
    };
    let ctx = Ctx {
        deps: &effective,
        options: &parsed,
        lang: parsed.lang,
        json_mode: parsed.json,
    };
    let output = match parsed.command.as_str() {
        "status" => cmd_status(&ctx),
        "scan" => cmd_scan(&ctx),
        "extend" => cmd_extend(&ctx),
        "mirror" => cmd_mirror(&ctx),
        "retarget" => cmd_retarget(&ctx),
        "attach" => cmd_attach(&ctx),
        "detach" => cmd_detach(&ctx),
        "stop" => release_command(&ctx, "stop", false, false),
        "topology" => cmd_topology(&ctx),
        "release" => release_command(&ctx, "release", ctx.options.disable_node, ctx.options.fast),
        "vdd" => cmd_vdd(&ctx),
        "xml" => cmd_xml(&ctx),
        "self-heal" => cmd_self_heal(&ctx),
        "power-off" => cmd_power_off(&ctx),
        "fix-display" => cmd_fix_display(&ctx),
        other => return usage_error(&format!("unknown subcommand {other}"), ctx.json_mode),
    };
    emit(output)
}

/// Real entry point: resolves `--root` / `--data-dir` / `--settings-dir` from the
/// process environment and the raw tokens, then runs the display CLI.
pub fn run_display_cli_real(tokens: &[OsString]) -> crate::cli::CliRun {
    let resolver = PathResolver::from_process();
    let root_override = option_path_os(tokens, "--root");
    let root = root_override
        .clone()
        .unwrap_or_else(|| resolver.root().to_path_buf());
    let data_dir = option_path_os(tokens, "--data-dir").unwrap_or_else(|| {
        if root_override.is_some() {
            root.clone()
        } else {
            resolver.data_dir()
        }
    });
    let settings_dir = option_path_os(tokens, "--settings-dir")
        .unwrap_or_else(|| PathBuf::from(default_settings_dir()));
    let deps = DisplayCliDeps {
        root,
        data_dir,
        settings_dir,
    };
    run_display_cli(tokens, &deps)
}

/// Finds the `display` subcommand in full program arguments and returns the
/// tokens after `display` (or after `help display`).
pub(crate) fn dispatch_tokens_os(args: &[OsString]) -> Option<Vec<OsString>> {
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
        if token.starts_with("-") && token.len() > 1 {
            let name = token.split("=").next().unwrap_or(token);
            if VALUE_OPTIONS.contains(&name) && !token.contains("=") {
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
    if first_text == "display" {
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
            .map(|arg| arg.to_string_lossy() == "display")
            .unwrap_or(false)
    {
        let mut tokens: Vec<OsString> = Vec::with_capacity(args.len().saturating_sub(first));
        tokens.push(OsString::from("help"));
        for arg in args.iter().skip(first + 2) {
            tokens.push(arg.clone());
        }
        return Some(tokens);
    }
    None
}

/// String flavour of [`dispatch_tokens_os`].
pub(crate) fn dispatch_tokens(args: &[String]) -> Option<Vec<OsString>> {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    dispatch_tokens_os(&os)
}

fn option_path_os(tokens: &[OsString], name: &str) -> Option<PathBuf> {
    let mut index = 0usize;
    while index < tokens.len() {
        let raw = tokens[index].to_string_lossy();
        if raw == name {
            let value = tokens.get(index + 1)?;
            if value.is_empty() {
                return None;
            }
            return Some(PathBuf::from(value));
        }
        if let Some(rest) = raw
            .strip_prefix(name)
            .and_then(|tail| tail.strip_prefix("="))
        {
            if rest.is_empty() {
                return None;
            }
            return Some(PathBuf::from(rest));
        }
        index += 1;
    }
    None
}

/// Scans OS arguments for the early top-level `--fix-display` shortcut.
pub fn scan_fix_display_os(args: &[OsString]) -> FixDisplayScan {
    let json_requested = args.iter().any(|arg| arg.to_string_lossy() == "--json");
    let present = args
        .iter()
        .any(|arg| arg.to_string_lossy() == "--fix-display");
    if !present {
        return FixDisplayScan::NotPresent;
    }
    let invalid = |message: String| {
        FixDisplayScan::Invalid(FixDisplayError {
            message,
            json: json_requested,
        })
    };
    let mut options = FixDisplayOptions {
        json: json_requested,
        ..FixDisplayOptions::default()
    };
    let mut index = 0usize;
    while index < args.len() {
        let raw = args[index].to_string_lossy().into_owned();
        if raw == "--fix-display" {
            index += 1;
            continue;
        }
        let (name, inline) = match raw.split_once("=") {
            Some((head, value)) => (head, Some(value)),
            None => (raw.as_str(), None),
        };
        match name {
            "--no-box" => {
                if inline.is_some() {
                    return invalid("option --no-box does not take a value".to_string());
                }
                options.no_box = true;
                index += 1;
            }
            "--json" => {
                if inline.is_some() {
                    return invalid("option --json does not take a value".to_string());
                }
                options.json = true;
                index += 1;
            }
            "--root" | "--data-dir" | "--settings-dir" => {
                let value = match inline {
                    Some(text) => {
                        if text.is_empty() {
                            return invalid(format!("option {name} requires a value"));
                        }
                        PathBuf::from(text)
                    }
                    None => {
                        let next = index + 1;
                        match args.get(next) {
                            Some(os) if !os.is_empty() => {
                                index = next;
                                PathBuf::from(os)
                            }
                            _ => return invalid(format!("option {name} requires a value")),
                        }
                    }
                };
                match name {
                    "--root" => options.root = Some(value),
                    "--data-dir" => options.data_dir = Some(value),
                    _ => options.settings_dir = Some(value),
                }
                index += 1;
            }
            other => {
                if other.starts_with("-") && other.len() > 1 {
                    return invalid(format!("unknown option {other}"));
                }
                return invalid(format!("unexpected argument {other}"));
            }
        }
    }
    FixDisplayScan::Present(options)
}

/// String flavour of [`scan_fix_display_os`].
pub fn scan_fix_display(args: &[String]) -> FixDisplayScan {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    scan_fix_display_os(&os)
}

/// Builds the exit-2 result for an invalid `--fix-display` command line.
pub fn fix_display_usage_error(error: &FixDisplayError) -> crate::cli::CliRun {
    if error.json {
        let value = json!({ "ok": false, "error": error.message, "user_message": error.message });
        crate::cli::CliRun {
            code: 2,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: String::new(),
        }
    } else {
        crate::cli::CliRun {
            code: 2,
            stdout: String::new(),
            stderr: format!(
                "dx-app --fix-display: {}\n\nRun dx-app --help for usage.\n",
                error.message
            ),
        }
    }
}

/// Runs the early `--fix-display` repair shortcut and returns its output.
pub fn run_fix_display(
    options: &FixDisplayOptions,
    env: Option<&PathEnvironment>,
) -> crate::cli::CliRun {
    let resolver = match env {
        Some(environment) => PathResolver::new(environment.clone()),
        None => PathResolver::from_process(),
    };
    let root = options
        .root
        .clone()
        .unwrap_or_else(|| resolver.root().to_path_buf());
    let data_dir = match &options.data_dir {
        Some(path) => path.clone(),
        None => {
            if options.root.is_some() {
                root.clone()
            } else {
                resolver.data_dir()
            }
        }
    };
    let settings_dir = options
        .settings_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from(default_settings_dir()));
    let backend = DisplayBackend::with_settings(&root, &data_dir, &settings_dir);
    let vdd = backend.vdd();
    let mut logs = Vec::new();
    let result = {
        let mut log = |line: &str| logs.push(line.to_string());
        repair::fix_display(vdd, options.no_box, &mut log)
    };
    let ok = result.code == 0;
    let value = with_fields(
        fix_display_json(&result),
        &[
            ("ok", Value::Bool(ok)),
            ("command", Value::String("fix-display".to_string())),
            ("logs", json!(logs)),
        ],
    );
    if options.json {
        crate::cli::CliRun {
            code: result.code,
            stdout: format!("{}\n", pretty_json(&value)),
            stderr: join_lines(&logs),
        }
    } else {
        crate::cli::CliRun {
            code: result.code,
            stdout: ensure_newline(&result.message),
            stderr: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct Options {
    command: String,
    action: Option<String>,
    help: bool,
    json: bool,
    lang: Language,
    root: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    settings_dir: Option<PathBuf>,
    width: Option<u32>,
    height: Option<u32>,
    hz: Option<u32>,
    position: Option<Position>,
    gap: i32,
    monitor: Option<String>,
    device: Option<String>,
    wait: Option<f64>,
    disable_node: bool,
    fast: bool,
    no_box: bool,
    count: Option<u32>,
}

fn take_value(
    name: &str,
    inline: Option<&str>,
    tokens: &[String],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(value) = inline {
        if value.is_empty() {
            return Err(format!("option {name} requires a value"));
        }
        return Ok(value.to_string());
    }
    *index += 1;
    match tokens.get(*index) {
        Some(value) if !value.is_empty() => Ok(value.clone()),
        _ => Err(format!("option {name} requires a value")),
    }
}

fn reject_inline(name: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        Err(format!("option {name} does not take a value"))
    } else {
        Ok(())
    }
}

fn parse_positive_u32(name: &str, value: &str) -> Result<u32, String> {
    match value.trim().parse::<u32>() {
        Ok(number) if number > 0 => Ok(number),
        _ => Err(format!(
            "invalid {name} value {value} (expected a positive integer)"
        )),
    }
}

fn parse_display(tokens: &[String]) -> Result<Options, String> {
    let mut options = Options {
        command: String::new(),
        action: None,
        help: false,
        json: false,
        lang: Language::Zh,
        root: None,
        data_dir: None,
        settings_dir: None,
        width: None,
        height: None,
        hz: None,
        position: None,
        gap: 0,
        monitor: None,
        device: None,
        wait: None,
        disable_node: false,
        fast: false,
        no_box: false,
        count: None,
    };
    let mut positionals: Vec<String> = Vec::new();
    let mut after_double_dash = false;
    let mut index = 0usize;
    while index < tokens.len() {
        let raw = &tokens[index];
        if after_double_dash {
            positionals.push(raw.clone());
            index += 1;
            continue;
        }
        if raw == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if !(raw.starts_with("-") && raw.len() > 1) {
            positionals.push(raw.clone());
            index += 1;
            continue;
        }
        let (name, inline) = match raw.split_once("=") {
            Some((head, value)) => (head, Some(value)),
            None => (raw.as_str(), None),
        };
        match name {
            "--json" => {
                reject_inline(name, inline)?;
                options.json = true;
            }
            "--help" | "-h" => {
                reject_inline(name, inline)?;
                options.help = true;
            }
            "--root" => {
                options.root = Some(PathBuf::from(take_value(name, inline, tokens, &mut index)?));
            }
            "--data-dir" => {
                options.data_dir =
                    Some(PathBuf::from(take_value(name, inline, tokens, &mut index)?));
            }
            "--settings-dir" => {
                options.settings_dir =
                    Some(PathBuf::from(take_value(name, inline, tokens, &mut index)?));
            }
            "--lang" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.lang = match value.as_str() {
                    "zh" => Language::Zh,
                    "en" => Language::En,
                    other => {
                        return Err(format!("invalid --lang value {other} (expected zh or en)"));
                    }
                };
            }
            "--width" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.width = Some(parse_positive_u32("--width", &value)?);
            }
            "--height" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.height = Some(parse_positive_u32("--height", &value)?);
            }
            "--hz" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.hz = Some(parse_positive_u32("--hz", &value)?);
            }
            "--position" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.position = Some(Position::parse(&value).ok_or_else(|| {
                    format!("invalid --position value {value} (expected right, left, above, below or X,Y)")
                })?);
            }
            "--gap" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.gap = value
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("invalid --gap value {value} (expected an integer)"))?;
            }
            "--monitor" => {
                options.monitor = Some(take_value(name, inline, tokens, &mut index)?);
            }
            "--device" => {
                options.device = Some(take_value(name, inline, tokens, &mut index)?);
            }
            "--wait" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                let seconds = value.trim().parse::<f64>().ok().filter(|seconds| {
                    seconds.is_finite() && *seconds >= 0.0 && *seconds <= MAX_WAIT_SECS
                });
                options.wait = Some(seconds.ok_or_else(|| {
                    format!("invalid --wait value {value} (expected seconds between 0 and {MAX_WAIT_SECS})")
                })?);
            }
            "--disable-node" => {
                reject_inline(name, inline)?;
                options.disable_node = true;
            }
            "--fast" => {
                reject_inline(name, inline)?;
                options.fast = true;
            }
            "--no-box" => {
                reject_inline(name, inline)?;
                options.no_box = true;
            }
            "--count" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.count = Some(value.trim().parse::<u32>().map_err(|_| {
                    format!("invalid --count value {value} (expected a non-negative integer)")
                })?);
            }
            other => return Err(format!("unknown option {other}")),
        }
        index += 1;
    }
    let mut positionals = positionals.into_iter();
    let command = positionals.next().unwrap_or_default();
    let action = positionals.next();
    if let Some(third) = positionals.next() {
        return Err(format!("unexpected argument {third}"));
    }
    if command.is_empty() {
        if options.help {
            options.command = String::new();
            return Ok(options);
        }
        return Err("missing subcommand".to_string());
    }
    if !SUBCOMMANDS.iter().any(|spec| spec.name == command) {
        return Err(format!("unknown subcommand {command}"));
    }
    if command == "help" {
        if let Some(topic) = &action {
            if !SUBCOMMANDS.iter().any(|spec| spec.name == topic) {
                return Err(format!("unknown subcommand {topic}"));
            }
        }
    }
    if let Some(extra) = &action {
        if !matches!(command.as_str(), "help" | "topology" | "vdd" | "xml") {
            return Err(format!("unexpected argument {extra}"));
        }
    }
    options.command = command;
    options.action = action;
    Ok(options)
}

fn require_device(options: &Options) -> Result<(), String> {
    match options.device.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => Ok(()),
        _ => Err(format!(
            "option --device is required for display {}",
            options.command
        )),
    }
}

fn require_width_height(options: &Options) -> Result<(), String> {
    if options.width.is_some() && options.height.is_some() {
        Ok(())
    } else {
        Err(format!(
            "options --width and --height are required for display {}",
            options.command
        ))
    }
}

fn validate_options(options: &Options) -> Result<(), String> {
    let action = options.action.as_deref();
    match options.command.as_str() {
        "status" | "scan" | "mirror" | "stop" | "release" | "self-heal" | "power-off"
        | "fix-display" => {
            if let Some(extra) = action {
                return Err(format!("unexpected argument {extra}"));
            }
        }
        "extend" => {
            if let Some(extra) = action {
                return Err(format!("unexpected argument {extra}"));
            }
            require_width_height(options)?;
        }
        "retarget" => {
            if let Some(extra) = action {
                return Err(format!("unexpected argument {extra}"));
            }
            require_device(options)?;
            require_width_height(options)?;
        }
        "attach" => {
            if let Some(extra) = action {
                return Err(format!("unexpected argument {extra}"));
            }
            require_device(options)?;
            if options.width.is_some() != options.height.is_some() {
                return Err("--width and --height must be provided together".to_string());
            }
        }
        "detach" => {
            if let Some(extra) = action {
                return Err(format!("unexpected argument {extra}"));
            }
            require_device(options)?;
        }
        "topology" => {
            if let Some(value) = action {
                if value != "extend" && value != "validate" {
                    return Err(format!(
                        "unknown topology action {value} (expected extend or validate)"
                    ));
                }
            }
        }
        "vdd" => {
            let value = action.ok_or_else(|| {
                "missing vdd action (expected status, enable, disable, enable-fast, disable-fast, restart, reload-modes, install or uninstall)".to_string()
            })?;
            match value {
                "status" | "enable" | "disable" | "enable-fast" | "disable-fast" | "restart"
                | "install" | "uninstall" => {}
                "reload-modes" => {
                    if options.width.is_some() != options.height.is_some() {
                        return Err("--width and --height must be provided together".to_string());
                    }
                }
                other => {
                    return Err(format!(
                        "unknown vdd action {other} (expected status, enable, disable, enable-fast, disable-fast, restart, reload-modes, install or uninstall)"
                    ));
                }
            }
        }
        "xml" => {
            let value = action.ok_or_else(|| {
                "missing xml action (expected show, room, add-resolution or set-count)".to_string()
            })?;
            match value {
                "show" | "room" => {}
                "add-resolution" => require_width_height(options)?,
                "set-count" => {
                    if options.count.is_none() {
                        return Err(
                            "option --count is required for display xml set-count".to_string()
                        );
                    }
                }
                other => {
                    return Err(format!(
                        "unknown xml action {other} (expected show, room, add-resolution or set-count)"
                    ));
                }
            }
        }
        other => return Err(format!("unknown subcommand {other}")),
    }
    Ok(())
}

struct Ctx<'a> {
    deps: &'a DisplayCliDeps,
    options: &'a Options,
    lang: Language,
    json_mode: bool,
}

impl Ctx<'_> {
    fn backend(&self) -> DisplayBackend {
        DisplayBackend::with_settings(
            &self.deps.root,
            &self.deps.data_dir,
            &self.deps.settings_dir,
        )
    }
}

struct CommandOutput {
    code: u8,
    value: Value,
    human: String,
    stderr: String,
    logs: Vec<String>,
    json_mode: bool,
}

fn with_fields(base: Value, fields: &[(&str, Value)]) -> Value {
    match base {
        Value::Object(mut map) => {
            for (key, value) in fields {
                map.insert((*key).to_string(), value.clone());
            }
            Value::Object(map)
        }
        other => other,
    }
}

fn command_value(
    json_mode: bool,
    code: u8,
    command: &str,
    ok: bool,
    fields: Value,
    human: String,
    logs: Vec<String>,
) -> CommandOutput {
    let value = with_fields(
        fields,
        &[
            ("ok", Value::Bool(ok)),
            ("command", Value::String(command.to_string())),
            ("logs", json!(logs)),
        ],
    );
    CommandOutput {
        code,
        value,
        human,
        stderr: String::new(),
        logs,
        json_mode,
    }
}

#[allow(clippy::too_many_arguments)]
fn command_failure(
    json_mode: bool,
    code: u8,
    command: &str,
    error: String,
    user_message: String,
    extra: &[(&str, Value)],
    logs: Vec<String>,
) -> CommandOutput {
    let mut map = Map::new();
    map.insert("ok".to_string(), Value::Bool(false));
    map.insert("command".to_string(), Value::String(command.to_string()));
    map.insert("error".to_string(), Value::String(error.clone()));
    map.insert(
        "user_message".to_string(),
        Value::String(user_message.clone()),
    );
    for (key, value) in extra {
        map.insert((*key).to_string(), value.clone());
    }
    map.insert("logs".to_string(), json!(logs));
    let stderr = if error.is_empty() || error == user_message {
        String::new()
    } else {
        error
    };
    CommandOutput {
        code,
        value: Value::Object(map),
        human: user_message,
        stderr,
        logs,
        json_mode,
    }
}

fn failure_from_dx(
    json_mode: bool,
    lang: Language,
    command: &str,
    error: &DxError,
    extra: &[(&str, Value)],
    logs: Vec<String>,
) -> CommandOutput {
    let detail = error.to_string();
    let user = t(
        lang,
        &format!("显示操作失败：{detail}"),
        &format!("display operation failed: {detail}"),
    );
    command_failure(json_mode, 1, command, detail, user, extra, logs)
}

fn emit(output: CommandOutput) -> crate::cli::CliRun {
    let log_text = join_lines(&output.logs);
    if output.json_mode {
        let mut stderr = log_text;
        stderr.push_str(&output.stderr);
        crate::cli::CliRun {
            code: output.code,
            stdout: format!("{}\n", pretty_json(&output.value)),
            stderr: ensure_newline(&stderr),
        }
    } else {
        let mut stdout = log_text;
        if !output.human.is_empty() {
            stdout.push_str(&ensure_newline(&output.human));
        }
        crate::cli::CliRun {
            code: output.code,
            stdout: ensure_newline(&stdout),
            stderr: ensure_newline(&output.stderr),
        }
    }
}

fn rect_text(rect: &DesktopRect) -> String {
    format!("{},{} {}x{}", rect.left, rect.top, rect.width, rect.height)
}

fn status_human(lang: Language, status: &VddStatus) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "{}: {}",
        t(lang, "虚拟屏状态", "Virtual display state"),
        status.state.as_str()
    ));
    lines.push(format!(
        "{}: {}",
        t(lang, "管理员权限", "Administrator"),
        yes_no(lang, status.admin)
    ));
    let node_state = match status.enabled {
        Some(true) => t(lang, "已启动", "started"),
        Some(false) => t(lang, "已禁用", "disabled"),
        None => t(lang, "未知", "unknown"),
    };
    lines.push(format!(
        "{}: {} ({})",
        t(lang, "虚拟屏设备节点", "VDD device nodes"),
        status.node.len(),
        node_state
    ));
    let adapter = match &status.adapter {
        Some(adapter) => format!("{} ({})", adapter.name, adapter.desc),
        None => t(lang, "无", "none"),
    };
    lines.push(format!(
        "{}: {}",
        t(lang, "归属适配器", "Owned adapter"),
        adapter
    ));
    let foreign = if status.foreign.is_empty() {
        t(lang, "无", "none")
    } else {
        status
            .foreign
            .iter()
            .map(|item| format!("{} ({})", item.name, item.desc))
            .collect::<Vec<_>>()
            .join("; ")
    };
    lines.push(format!(
        "{}: {}",
        t(lang, "第三方虚拟屏", "Foreign virtual displays"),
        foreign
    ));
    lines.join("\n")
}

fn cmd_status(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let status = backend.status();
    let scan = backend.scan();
    let monitors = backend.monitors();
    let bounds = backend.bounds();
    let paths = backend.paths();
    let ours = scan.iter().filter(|row| row.ours).count();
    let foreign_rows = scan.iter().filter(|row| row.foreign).count();
    let paths_json = match &paths {
        Ok(rows) => Value::Array(rows.iter().map(PathRow::to_json).collect()),
        Err(_) => Value::Null,
    };
    let paths_error = match &paths {
        Ok(_) => Value::Null,
        Err(error) => Value::String(error.to_string()),
    };
    let value = json!({
        "admin": status.admin,
        "vdd": status.to_json(),
        "scan": scan.iter().map(ScanRow::to_json).collect::<Vec<_>>(),
        "monitors": monitors.iter().map(|monitor| monitor.to_json()).collect::<Vec<_>>(),
        "bounds": bounds.map(|rect| rect.to_json()),
        "paths": paths_json,
        "paths_error": paths_error,
        "foreign": status.foreign.iter().map(ForeignAdapter::to_json).collect::<Vec<_>>(),
        "summary": {
            "state": status.state.as_str(),
            "admin": status.admin,
            "monitors": monitors.len(),
            "scan_count": scan.len(),
            "ours": ours,
            "foreign": foreign_rows,
        },
    });
    let mut lines = vec![status_human(ctx.lang, &status)];
    lines.push(format!(
        "{}: {}",
        t(ctx.lang, "显示器数量", "Monitors"),
        monitors.len()
    ));
    let bounds_text = match bounds {
        Some(rect) => format!(
            "{},{} - {},{}",
            rect.left, rect.top, rect.right, rect.bottom
        ),
        None => t(ctx.lang, "无", "none"),
    };
    lines.push(format!(
        "{}: {}",
        t(ctx.lang, "桌面边界", "Desktop bounds"),
        bounds_text
    ));
    let paths_text = match &paths {
        Ok(rows) => rows.len().to_string(),
        Err(error) => t(
            ctx.lang,
            &format!("读取失败：{error}"),
            &format!("read failed: {error}"),
        ),
    };
    lines.push(format!(
        "{}: {}",
        t(ctx.lang, "显示路径", "Display paths"),
        paths_text
    ));
    lines.push(format!(
        "{}: {} ({} {}, {} {})",
        t(ctx.lang, "扫描适配器", "Scanned adapters"),
        scan.len(),
        t(ctx.lang, "我们的", "ours"),
        ours,
        t(ctx.lang, "第三方", "foreign"),
        foreign_rows
    ));
    command_value(
        ctx.json_mode,
        0,
        "status",
        true,
        value,
        lines.join("\n"),
        Vec::new(),
    )
}

fn cmd_scan(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let rows = backend.scan();
    let ours = rows.iter().filter(|row| row.ours).count();
    let foreign = rows.iter().filter(|row| row.foreign).count();
    let value = json!({
        "rows": rows.iter().map(ScanRow::to_json).collect::<Vec<_>>(),
        "count": rows.len(),
        "ours": ours,
        "foreign": foreign,
    });
    let count = rows.len();
    let mut lines = Vec::new();
    if is_en(ctx.lang) {
        lines.push(format!(
            "Scanned {count} display adapters (ours {ours}, foreign {foreign})"
        ));
    } else {
        lines.push(format!(
            "扫描到 {count} 个显示适配器（我们的 {ours}，第三方 {foreign}）"
        ));
    }
    for row in &rows {
        let tag = if row.ours {
            t(ctx.lang, "我们的", "ours")
        } else if row.foreign {
            t(ctx.lang, "第三方", "foreign")
        } else {
            t(ctx.lang, "其他", "other")
        };
        let mut line = format!("[{tag}] {}  {}", row.adapter.name, row.adapter.desc);
        if let Some(current) = row.current {
            line.push_str(&format!(
                "  {} {}x{}@{} @{},{}",
                t(ctx.lang, "当前", "current"),
                current.width,
                current.height,
                current.hz,
                current.x,
                current.y
            ));
        } else if !row.adapter.attached {
            line.push_str(&format!("  ({})", t(ctx.lang, "未连接", "not attached")));
        }
        lines.push(line);
    }
    if rows.is_empty() {
        lines.push(t(
            ctx.lang,
            "没有检测到显示适配器",
            "no display adapters found",
        ));
    }
    command_value(
        ctx.json_mode,
        0,
        "scan",
        true,
        value,
        lines.join("\n"),
        Vec::new(),
    )
}

fn build_apply_request(options: &Options) -> ApplyRequest {
    ApplyRequest {
        width: options.width.unwrap_or(0),
        height: options.height.unwrap_or(0),
        hz: options.hz.unwrap_or(60),
        position: options.position.clone().unwrap_or(Position::Right),
        gap: options.gap,
    }
}

fn cmd_extend(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let request = build_apply_request(ctx.options);
    let mut logs = Vec::new();
    let result = {
        let mut log = |line: &str| logs.push(line.to_string());
        backend.extend(&request, &mut log)
    };
    match result {
        Ok(extend) => {
            let mut lines = vec![t(
                ctx.lang,
                "扩展虚拟屏成功",
                "Extended the virtual display",
            )];
            if !extend.device.is_empty() {
                lines.push(format!(
                    "{}: {}",
                    t(ctx.lang, "设备", "Device"),
                    extend.device
                ));
            }
            if let Some(mode) = extend.mode {
                lines.push(format!(
                    "{}: {}x{}@{}",
                    t(ctx.lang, "模式", "Mode"),
                    mode.width,
                    mode.height,
                    mode.hz
                ));
            }
            if let Some(rect) = extend.rect {
                lines.push(format!(
                    "{}: {}",
                    t(ctx.lang, "位置", "Rect"),
                    rect_text(&rect)
                ));
            }
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "节点重启", "Node restarted"),
                yes_no(ctx.lang, extend.node_restarted)
            ));
            command_value(
                ctx.json_mode,
                0,
                "extend",
                true,
                extend.to_json(),
                lines.join("\n"),
                logs,
            )
        }
        Err(error) => failure_from_dx(ctx.json_mode, ctx.lang, "extend", &error, &[], logs),
    }
}

fn cmd_mirror(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let target = backend.mirror_target(ctx.options.monitor.as_deref());
    let found = target.monitor.is_some();
    let value = json!({
        "monitor": target.monitor.as_ref().map(|monitor| monitor.to_json()),
        "note": target.note,
    });
    let mut lines = Vec::new();
    if let Some(monitor) = &target.monitor {
        lines.push(format!(
            "{}: {} ({})",
            t(ctx.lang, "镜像目标", "Mirror target"),
            monitor.name,
            monitor.desc
        ));
        lines.push(format!(
            "{}: {}",
            t(ctx.lang, "位置", "Rect"),
            rect_text(&monitor.rect)
        ));
    } else {
        lines.push(t(
            ctx.lang,
            "没有找到可镜像的显示器",
            "No monitor available to mirror",
        ));
    }
    if let Some(note) = &target.note {
        lines.push(format!("{}: {}", t(ctx.lang, "说明", "Note"), note));
    }
    let value = with_fields(
        value,
        &[
            ("ok", Value::Bool(found)),
            ("command", Value::String("mirror".to_string())),
            ("logs", json!([])),
        ],
    );
    CommandOutput {
        code: 0,
        value,
        human: lines.join("\n"),
        stderr: String::new(),
        logs: Vec::new(),
        json_mode: ctx.json_mode,
    }
}

fn cmd_retarget(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let device = ctx.options.device.as_deref().unwrap_or("");
    let request = build_apply_request(ctx.options);
    let mut logs = Vec::new();
    let result = {
        let mut log = |line: &str| logs.push(line.to_string());
        backend.retarget(device, &request, &mut log)
    };
    match result {
        Ok(outcome) => {
            let mut lines = Vec::new();
            if outcome.changed {
                lines.push(t(
                    ctx.lang,
                    "已重新定位虚拟屏",
                    "Retargeted the virtual display",
                ));
            } else if outcome.unchanged {
                lines.push(t(
                    ctx.lang,
                    "虚拟屏位置没有变化",
                    "The virtual display position is unchanged",
                ));
            } else {
                lines.push(t(
                    ctx.lang,
                    "重定位未改变显示模式（见日志）",
                    "Retarget did not change the display mode (see log)",
                ));
            }
            if let Some(rect) = outcome.rect {
                lines.push(format!(
                    "{}: {}",
                    t(ctx.lang, "位置", "Rect"),
                    rect_text(&rect)
                ));
            }
            if outcome.position_adjusted {
                if let (Some(requested), Some(rect)) = (outcome.requested, outcome.rect) {
                    lines.push(t(
                        ctx.lang,
                        &format!(
                            "注意：Windows 把虚拟屏位置调整为 ({},{})（请求的是 ({},{})）；位置与请求不同，已沿用 Windows 的实际位置。",
                            rect.left, rect.top, requested.left, requested.top
                        ),
                        &format!(
                            "Note: Windows moved the virtual display to ({},{}), not the requested ({},{}); the actual position differs from the request.",
                            rect.left, rect.top, requested.left, requested.top
                        ),
                    ));
                }
            }
            let mut value = outcome.to_json();
            if let Some(map) = value.as_object_mut() {
                map.insert("device".to_string(), json!(device));
            }
            command_value(
                ctx.json_mode,
                0,
                "retarget",
                true,
                value,
                lines.join("\n"),
                logs,
            )
        }
        Err(error) => failure_from_dx(
            ctx.json_mode,
            ctx.lang,
            "retarget",
            &error,
            &[("device", json!(device))],
            logs,
        ),
    }
}

fn cmd_attach(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let device = ctx.options.device.as_deref().unwrap_or("");
    let prefer = match (ctx.options.width, ctx.options.height) {
        (Some(width), Some(height)) => Some(DisplayMode::new(
            width,
            height,
            ctx.options.hz.unwrap_or(60),
        )),
        _ => None,
    };
    let request = AttachRequest {
        device: device.to_string(),
        enable: true,
        prefer,
    };
    match backend.attach(&request) {
        Ok(attached) => {
            let mut lines = vec![format!(
                "{}: {}",
                t(ctx.lang, "已附加虚拟屏", "Attached display"),
                attached.device
            )];
            if let Some(rect) = attached.rect {
                lines.push(format!(
                    "{}: {}",
                    t(ctx.lang, "位置", "Rect"),
                    rect_text(&rect)
                ));
            }
            let value = json!({
                "device": attached.device,
                "enable": true,
                "prefer": prefer.map(|mode| mode.to_json()),
                "rect": attached.rect.map(|rect| rect.to_json()),
            });
            command_value(
                ctx.json_mode,
                0,
                "attach",
                true,
                value,
                lines.join("\n"),
                Vec::new(),
            )
        }
        Err(error) => failure_from_dx(
            ctx.json_mode,
            ctx.lang,
            "attach",
            &error,
            &[("device", json!(device))],
            Vec::new(),
        ),
    }
}

fn cmd_detach(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let device = ctx.options.device.as_deref().unwrap_or("");
    match backend.detach(device) {
        Ok(detached) => {
            let human = if detached {
                format!(
                    "{}: {}",
                    t(ctx.lang, "已分离虚拟屏", "Detached display"),
                    device
                )
            } else {
                format!(
                    "{}: {}",
                    t(
                        ctx.lang,
                        "没有找到要分离的虚拟屏",
                        "No matching display to detach"
                    ),
                    device
                )
            };
            let value = json!({ "device": device, "detached": detached });
            command_value(ctx.json_mode, 0, "detach", true, value, human, Vec::new())
        }
        Err(error) => failure_from_dx(
            ctx.json_mode,
            ctx.lang,
            "detach",
            &error,
            &[("device", json!(device))],
            Vec::new(),
        ),
    }
}

fn render_release(lang: Language, result: &ReleaseResult) -> String {
    let mut lines = Vec::new();
    lines.push(if result.ok {
        t(lang, "已释放虚拟屏", "Released the virtual display")
    } else {
        t(
            lang,
            "释放虚拟屏未完成",
            "Virtual display release incomplete",
        )
    });
    lines.push(format!(
        "{}: {}",
        t(lang, "摘除的显示器", "Detached displays"),
        if result.detached.is_empty() {
            t(lang, "无", "none")
        } else {
            result.detached.join(", ")
        }
    ));
    lines.push(format!(
        "{}: {}",
        t(lang, "禁用设备节点", "Device node disabled"),
        yes_no(lang, result.node_disabled)
    ));
    lines.join("\n")
}

fn release_command(ctx: &Ctx<'_>, command: &str, disable_node: bool, fast: bool) -> CommandOutput {
    let backend = ctx.backend();
    let vdd = backend.vdd();
    let mut logs = Vec::new();
    let result = {
        let mut log = |line: &str| logs.push(line.to_string());
        repair::release_display(vdd, disable_node, fast, &mut log)
    };
    let ok = result.ok;
    let human = render_release(ctx.lang, &result);
    command_value(
        ctx.json_mode,
        if ok { 0 } else { 1 },
        command,
        ok,
        result.to_json(),
        human,
        logs,
    )
}

fn cmd_topology(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let action = ctx.options.action.as_deref().unwrap_or("validate");
    let rc = if action == "extend" {
        backend.extend_topology()
    } else {
        backend.validate_extend_topology()
    };
    let ok = rc == 0;
    let status = if ok {
        t(ctx.lang, "成功", "ok")
    } else {
        t(ctx.lang, "失败", "failed")
    };
    let human = if action == "extend" {
        format!(
            "{}: {} ({status})",
            t(ctx.lang, "扩展拓扑返回码", "Extend topology return code"),
            rc
        )
    } else {
        format!(
            "{}: {} ({status})",
            t(
                ctx.lang,
                "校验扩展拓扑返回码",
                "Validate topology return code"
            ),
            rc
        )
    };
    let value = json!({ "action": action, "rc": rc });
    command_value(
        ctx.json_mode,
        if ok { 0 } else { 1 },
        "topology",
        ok,
        value,
        human,
        Vec::new(),
    )
}

fn cmd_vdd(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let action = ctx.options.action.as_deref().unwrap_or("");
    match action {
        "status" => {
            let status = backend.status();
            let human = status_human(ctx.lang, &status);
            let value = json!({ "action": "status", "status": status.to_json() });
            command_value(ctx.json_mode, 0, "vdd", true, value, human, Vec::new())
        }
        "reload-modes" => {
            let want = match (ctx.options.width, ctx.options.height) {
                (Some(width), Some(height)) => Some((width, height)),
                _ => None,
            };
            let timeout =
                Duration::from_secs_f64(ctx.options.wait.unwrap_or(DEFAULT_RELOAD_TIMEOUT_SECS));
            let mut logs = Vec::new();
            let (ok, display) = {
                let mut log = |line: &str| logs.push(line.to_string());
                backend.reload_modes(want, timeout, &mut log)
            };
            let status = backend.status();
            let mut lines = Vec::new();
            lines.push(if ok {
                t(ctx.lang, "模式表已重新加载", "Reloaded the mode table")
            } else {
                t(
                    ctx.lang,
                    "重新加载模式表失败",
                    "Failed to reload the mode table",
                )
            });
            if let Some(name) = &display {
                lines.push(format!("{}: {}", t(ctx.lang, "显示器", "Display"), name));
            }
            lines.push(status_human(ctx.lang, &status));
            let value = json!({
                "action": "reload-modes",
                "want": want.map(|(width, height)| json!([width, height])),
                "display": display,
                "status": status.to_json(),
            });
            command_value(
                ctx.json_mode,
                if ok { 0 } else { 1 },
                "vdd",
                ok,
                value,
                lines.join("\n"),
                logs,
            )
        }
        "enable" | "disable" | "enable-fast" | "disable-fast" | "restart" | "install"
        | "uninstall" => {
            let mut logs = Vec::new();
            let wait = Duration::from_secs_f64(ctx.options.wait.unwrap_or(DEFAULT_FAST_WAIT_SECS));
            let operation = {
                let mut log = |line: &str| logs.push(line.to_string());
                match action {
                    "enable" => backend.set_enabled(true, &mut log),
                    "disable" => backend.set_enabled(false, &mut log),
                    "enable-fast" => backend.set_enabled_fast(true, wait, &mut log),
                    "disable-fast" => backend.set_enabled_fast(false, wait, &mut log),
                    "restart" => backend.restart_device(&mut log),
                    "install" => backend.install(&mut log),
                    _ => backend.uninstall(&mut log),
                }
            };
            let ok = operation.ok;
            let mut lines = Vec::new();
            lines.push(if ok {
                format!(
                    "{}: vdd {action}",
                    t(ctx.lang, "操作成功", "Operation succeeded")
                )
            } else {
                format!(
                    "{}: vdd {action}",
                    t(ctx.lang, "操作失败", "Operation failed")
                )
            });
            if !operation.message.is_empty() {
                lines.push(format!(
                    "{}: {}",
                    t(ctx.lang, "消息", "Message"),
                    operation.message
                ));
            }
            if let Some(status) = &operation.status {
                lines.push(status_human(ctx.lang, status));
            }
            let value = with_fields(operation.to_json(), &[("action", json!(action))]);
            command_value(
                ctx.json_mode,
                if ok { 0 } else { 1 },
                "vdd",
                ok,
                value,
                lines.join("\n"),
                logs,
            )
        }
        other => command_failure(
            ctx.json_mode,
            1,
            "vdd",
            format!("unknown vdd action {other}"),
            format!("unknown vdd action {other}"),
            &[],
            Vec::new(),
        ),
    }
}

fn sizes_text(lang: Language, sizes: Option<&[(u32, u32)]>) -> String {
    match sizes {
        Some(list) if !list.is_empty() => list
            .iter()
            .map(|(width, height)| format!("{width}x{height}"))
            .collect::<Vec<_>>()
            .join(", "),
        _ => t(lang, "未知", "unknown"),
    }
}

fn rates_text(lang: Language, rates: Option<&[u32]>) -> String {
    match rates {
        Some(list) if !list.is_empty() => list
            .iter()
            .map(|rate| rate.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        _ => t(lang, "未知", "unknown"),
    }
}

fn cmd_xml(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let path = backend.vdd().settings_path().to_path_buf();
    let path_text = path.to_string_lossy().into_owned();
    let action = ctx.options.action.as_deref().unwrap_or("show");
    match action {
        "show" => {
            let (sizes, rates) = xml::declared_modes(&path);
            let count = xml::declared_count(&path);
            let target = xml::target_mode_count(&path);
            let (room, per_row) = xml::mode_room(&path);
            let value = json!({
                "action": "show",
                "path": path_text,
                "resolutions": sizes.as_ref().map(|list| list
                    .iter()
                    .map(|(width, height)| json!([width, height]))
                    .collect::<Vec<_>>()),
                "refresh_rates": rates,
                "declared_count": count,
                "target_mode_count": target,
                "room": room,
                "rates_per_row": per_row,
                "max_target_modes": xml::MAX_TARGET_MODES,
            });
            let mut lines = Vec::new();
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "设置文件", "Settings file"),
                path_text
            ));
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "分辨率", "Resolutions"),
                sizes_text(ctx.lang, sizes.as_deref())
            ));
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "刷新率", "Refresh rates"),
                rates_text(ctx.lang, rates.as_deref())
            ));
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "声明数量", "Declared count"),
                count.map_or_else(|| t(ctx.lang, "未知", "unknown"), |value| value.to_string())
            ));
            lines.push(format!(
                "{}: {}",
                t(ctx.lang, "目标模式数", "Target mode count"),
                target.map_or_else(|| t(ctx.lang, "未知", "unknown"), |value| value.to_string())
            ));
            lines.push(if is_en(ctx.lang) {
                format!(
                    "Room: {room} rows (rates per row: {per_row}, ceiling: {})",
                    xml::MAX_TARGET_MODES
                )
            } else {
                format!(
                    "剩余行数: {room}（每行刷新率数量 {per_row}，上限 {}）",
                    xml::MAX_TARGET_MODES
                )
            });
            command_value(
                ctx.json_mode,
                0,
                "xml",
                true,
                value,
                lines.join("\n"),
                Vec::new(),
            )
        }
        "room" => {
            let (room, per_row) = xml::mode_room(&path);
            let value = json!({
                "action": "room",
                "path": path_text,
                "room": room,
                "rates_per_row": per_row,
                "max_target_modes": xml::MAX_TARGET_MODES,
            });
            let human = if is_en(ctx.lang) {
                format!(
                    "Room: {room} rows (rates per row: {per_row}, ceiling: {}) at {path_text}",
                    xml::MAX_TARGET_MODES
                )
            } else {
                format!(
                    "剩余行数: {room}（每行刷新率数量 {per_row}，上限 {}）: {path_text}",
                    xml::MAX_TARGET_MODES
                )
            };
            command_value(ctx.json_mode, 0, "xml", true, value, human, Vec::new())
        }
        "add-resolution" => {
            let width = ctx.options.width.unwrap_or(0);
            let height = ctx.options.height.unwrap_or(0);
            let hz = ctx.options.hz.unwrap_or(xml::DEFAULT_HZ);
            let added = xml::add_resolution(&path, width, height, hz);
            let label = format!("{width}x{height}@{hz}");
            match added {
                Some(flag) => {
                    let human = if flag {
                        t(
                            ctx.lang,
                            &format!("已添加分辨率 {label}: {path_text}"),
                            &format!("Added resolution {label}: {path_text}"),
                        )
                    } else {
                        t(
                            ctx.lang,
                            &format!("分辨率 {label} 已存在: {path_text}"),
                            &format!("Resolution {label} is already present: {path_text}"),
                        )
                    };
                    let value = json!({
                        "action": "add-resolution",
                        "path": path_text,
                        "resolution": [width, height],
                        "hz": hz,
                        "added": flag,
                    });
                    command_value(ctx.json_mode, 0, "xml", true, value, human, Vec::new())
                }
                None => {
                    let error = format!(
                        "cannot add resolution {label} to {path_text} (file missing or not a usable settings file)"
                    );
                    let user = t(
                        ctx.lang,
                        &format!("无法把分辨率 {label} 写入设置文件（文件不存在或内容无法识别）: {path_text}"),
                        &format!("Could not write resolution {label} to the settings file (missing or unusable): {path_text}"),
                    );
                    command_failure(
                        ctx.json_mode,
                        1,
                        "xml",
                        error,
                        user,
                        &[
                            ("action", json!("add-resolution")),
                            ("path", json!(path_text)),
                            ("added", Value::Null),
                        ],
                        Vec::new(),
                    )
                }
            }
        }
        "set-count" => {
            let count = ctx.options.count.unwrap_or(0);
            let changed = xml::set_count(&path, count);
            match changed {
                Some(flag) => {
                    let human = if flag {
                        t(
                            ctx.lang,
                            &format!("已把显示器数量改为 {count}: {path_text}"),
                            &format!("Set monitor count to {count}: {path_text}"),
                        )
                    } else {
                        t(
                            ctx.lang,
                            &format!("显示器数量已经是 {count}: {path_text}"),
                            &format!("Monitor count is already {count}: {path_text}"),
                        )
                    };
                    let value = json!({
                        "action": "set-count",
                        "path": path_text,
                        "count": count,
                        "changed": flag,
                    });
                    command_value(ctx.json_mode, 0, "xml", true, value, human, Vec::new())
                }
                None => {
                    let error = format!(
                        "cannot set monitor count to {count} in {path_text} (file missing or not a usable settings file)"
                    );
                    let user = t(
                        ctx.lang,
                        &format!("无法把显示器数量改为 {count}（文件不存在或内容无法识别）: {path_text}"),
                        &format!("Could not set monitor count to {count} (missing or unusable settings file): {path_text}"),
                    );
                    command_failure(
                        ctx.json_mode,
                        1,
                        "xml",
                        error,
                        user,
                        &[
                            ("action", json!("set-count")),
                            ("path", json!(path_text)),
                            ("count", json!(count)),
                            ("changed", Value::Null),
                        ],
                        Vec::new(),
                    )
                }
            }
        }
        other => command_failure(
            ctx.json_mode,
            1,
            "xml",
            format!("unknown xml action {other}"),
            format!("unknown xml action {other}"),
            &[],
            Vec::new(),
        ),
    }
}

fn render_self_heal(lang: Language, report: &SelfHealReport) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "{}: {}",
        t(lang, "结果", "Result"),
        if report.ok {
            t(lang, "成功", "OK")
        } else {
            t(lang, "失败", "FAILED")
        }
    ));
    if let Some(written) = report.marker_written {
        lines.push(format!(
            "{}: {}",
            t(lang, "运行标记已写入", "Run marker written"),
            yes_no(lang, written)
        ));
    }
    if let Some(removed) = report.marker_removed {
        lines.push(format!(
            "{}: {}",
            t(lang, "运行标记已删除", "Run marker removed"),
            yes_no(lang, removed)
        ));
    }
    lines.push(format!(
        "{}: {}",
        t(lang, "是否遗留运行标记", "Stale run marker"),
        yes_no(lang, report.dirty)
    ));
    lines.push(format!(
        "{}: {}",
        t(lang, "节点已重启", "Node restarted"),
        yes_no(lang, report.node_restarted)
    ));
    if let Some(release) = &report.release {
        lines.push(render_release(lang, release));
    }
    lines.join("\n")
}

fn cmd_self_heal(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let vdd = backend.vdd();
    let mut logs = Vec::new();
    let report = {
        let mut log = |line: &str| logs.push(line.to_string());
        selfheal::check_last_run(vdd, &ctx.deps.data_dir, &mut log)
    };
    let ok = report.ok;
    let human = render_self_heal(ctx.lang, &report);
    command_value(
        ctx.json_mode,
        if ok { 0 } else { 1 },
        "self-heal",
        ok,
        report.to_json(),
        human,
        logs,
    )
}

fn cmd_power_off(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let vdd = backend.vdd();
    let mut logs = Vec::new();
    let report = {
        let mut log = |line: &str| logs.push(line.to_string());
        selfheal::prepare_power_off(vdd, &ctx.deps.data_dir, &mut log)
    };
    let ok = report.ok;
    let human = render_self_heal(ctx.lang, &report);
    command_value(
        ctx.json_mode,
        if ok { 0 } else { 1 },
        "power-off",
        ok,
        report.to_json(),
        human,
        logs,
    )
}

fn fix_display_json(result: &FixDisplayResult) -> Value {
    json!({
        "code": result.code,
        "running": result.running,
        "message": result.message,
        "release": result.release.to_json(),
    })
}

fn cmd_fix_display(ctx: &Ctx<'_>) -> CommandOutput {
    let backend = ctx.backend();
    let vdd = backend.vdd();
    let mut logs = Vec::new();
    let result = {
        let mut log = |line: &str| logs.push(line.to_string());
        repair::fix_display(vdd, ctx.options.no_box, &mut log)
    };
    let ok = result.code == 0;
    let human = if result.message.is_empty() {
        render_release(ctx.lang, &result.release)
    } else {
        result.message.clone()
    };
    let value = with_fields(
        fix_display_json(&result),
        &[
            ("ok", Value::Bool(ok)),
            ("command", Value::String("fix-display".to_string())),
            ("logs", json!(logs)),
        ],
    );
    let output_logs = if ctx.json_mode { logs } else { Vec::new() };
    CommandOutput {
        code: result.code,
        value,
        human,
        stderr: String::new(),
        logs: output_logs,
        json_mode: ctx.json_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(tokens: &[&str]) -> Vec<String> {
        tokens.iter().map(|token| (*token).to_string()).collect()
    }

    fn deps() -> DisplayCliDeps {
        DisplayCliDeps {
            root: PathBuf::from("root"),
            data_dir: PathBuf::from("data"),
            settings_dir: PathBuf::from("settings"),
        }
    }

    #[test]
    fn parse_extend_with_all_options() {
        let options = parse_display(&args(&[
            "extend",
            "--width",
            "1920",
            "--height",
            "1080",
            "--hz",
            "120",
            "--position",
            "left",
            "--gap",
            "16",
            "--lang",
            "en",
            "--json",
        ]))
        .unwrap();
        assert_eq!(options.command, "extend");
        assert_eq!(options.width, Some(1920));
        assert_eq!(options.height, Some(1080));
        assert_eq!(options.hz, Some(120));
        assert_eq!(options.position, Some(Position::Left));
        assert_eq!(options.gap, 16);
        assert_eq!(options.lang, Language::En);
        assert!(options.json);
        assert!(validate_options(&options).is_ok());
    }

    #[test]
    fn parse_inline_values_and_custom_position() {
        let options = parse_display(&args(&[
            "retarget",
            "--device",
            "\\\\.\\DISPLAY9",
            "--width=1280",
            "--height=720",
            "--position=100,-200",
            "--gap=-4",
        ]))
        .unwrap();
        assert_eq!(options.device.as_deref(), Some("\\\\.\\DISPLAY9"));
        assert_eq!(options.width, Some(1280));
        assert_eq!(options.height, Some(720));
        assert_eq!(options.position, Some(Position::Custom(100, -200)));
        assert_eq!(options.gap, -4);
        assert!(validate_options(&options).is_ok());
    }

    #[test]
    fn parse_help_and_help_topic() {
        let option_help = parse_display(&args(&["--help"])).unwrap();
        assert!(option_help.help);
        assert!(option_help.command.is_empty());
        let command_help = parse_display(&args(&["status", "--help"])).unwrap();
        assert!(command_help.help);
        assert_eq!(command_help.command, "status");
        let topic = parse_display(&args(&["help", "xml"])).unwrap();
        assert_eq!(topic.command, "help");
        assert_eq!(topic.action.as_deref(), Some("xml"));
        assert!(parse_display(&args(&["help", "bogus"])).is_err());
        assert!(parse_display(&args(&["bogus"])).is_err());
        assert!(parse_display(&args(&[])).is_err());
    }

    #[test]
    fn parse_rejects_bad_values() {
        assert!(parse_display(&args(&["status", "--bogus"])).is_err());
        assert!(parse_display(&args(&["status", "--lang", "fr"])).is_err());
        assert!(parse_display(&args(&["status", "--width", "0"])).is_err());
        assert!(parse_display(&args(&["status", "--position", "middle"])).is_err());
        assert!(parse_display(&args(&["status", "--wait", "-1"])).is_err());
        assert!(parse_display(&args(&["status", "--wait", "nan"])).is_err());
        assert!(parse_display(&args(&["status", "--json=1"])).is_err());
        assert!(parse_display(&args(&["status", "--root"])).is_err());
        assert!(parse_display(&args(&["status", "extra"])).is_err());
    }

    #[test]
    fn validate_requires_command_specific_options() {
        let cases: &[(&[&str], &str)] = &[
            (&["extend", "--width", "1920"], "--height"),
            (
                &["retarget", "--width", "1920", "--height", "1080"],
                "--device",
            ),
            (&["attach"], "--device"),
            (&["attach", "--device", "X", "--width", "1920"], "together"),
            (&["detach"], "--device"),
            (&["topology", "bogus"], "topology action"),
            (&["vdd"], "vdd action"),
            (&["vdd", "bogus"], "vdd action"),
            (&["vdd", "reload-modes", "--width", "100"], "together"),
            (&["xml"], "xml action"),
            (&["xml", "bogus"], "xml action"),
            (&["xml", "add-resolution", "--width", "100"], "--height"),
            (&["xml", "set-count"], "--count"),
        ];
        for (tokens, expected) in cases {
            let options = parse_display(&args(tokens)).unwrap();
            let error = validate_options(&options).unwrap_err();
            assert!(
                error.contains(expected),
                "tokens {tokens:?}: error {error:?} should contain {expected:?}"
            );
        }
    }

    #[test]
    fn validate_accepts_minimal_valid_commands() {
        for tokens in [
            vec!["status"],
            vec!["scan"],
            vec!["mirror"],
            vec!["stop"],
            vec!["release"],
            vec!["self-heal"],
            vec!["power-off"],
            vec!["fix-display"],
            vec!["extend", "--width", "1920", "--height", "1080"],
            vec![
                "retarget", "--device", "X", "--width", "1920", "--height", "1080",
            ],
            vec!["attach", "--device", "X"],
            vec!["detach", "--device", "X"],
            vec!["topology"],
            vec!["topology", "validate"],
            vec!["vdd", "status"],
            vec!["vdd", "enable-fast", "--wait", "1.5"],
            vec!["xml", "show"],
            vec!["xml", "room"],
            vec![
                "xml",
                "add-resolution",
                "--width",
                "1280",
                "--height",
                "720",
            ],
            vec!["xml", "set-count", "--count", "1"],
        ] {
            let options = parse_display(&args(&tokens)).unwrap();
            assert!(validate_options(&options).is_ok(), "tokens {tokens:?}");
        }
    }

    #[test]
    fn parse_defaults_match_the_frozen_options() {
        let options =
            parse_display(&args(&["extend", "--width", "1920", "--height", "1080"])).unwrap();
        let request = build_apply_request(&options);
        assert_eq!(request.width, 1920);
        assert_eq!(request.height, 1080);
        assert_eq!(request.hz, 60);
        assert_eq!(request.position, Position::Right);
        assert_eq!(request.gap, 0);
    }

    #[test]
    fn dispatch_finds_display_and_skips_value_options() {
        assert_eq!(
            dispatch_tokens(&args(&["display", "status"])),
            Some(args(&["status"]).into_iter().map(OsString::from).collect())
        );
        assert_eq!(
            dispatch_tokens(&args(&["help", "display"])),
            Some(vec![OsString::from("help")])
        );
        assert_eq!(
            dispatch_tokens(&args(&["--data-dir", "display", "display", "status"])),
            Some(
                args(&["--data-dir", "display", "status"])
                    .into_iter()
                    .map(OsString::from)
                    .collect()
            )
        );
        assert_eq!(
            dispatch_tokens(&args(&["--root", "R", "display", "scan", "--json"])),
            Some(
                args(&["--root", "R", "scan", "--json"])
                    .into_iter()
                    .map(OsString::from)
                    .collect()
            )
        );
        assert!(dispatch_tokens(&args(&["--data-dir", "display"])).is_none());
        assert!(dispatch_tokens(&args(&["--settings-dir", "display"])).is_none());
        assert!(dispatch_tokens(&args(&["device", "display"])).is_none());
        assert!(dispatch_tokens(&args(&["--json"])).is_none());
    }

    #[test]
    fn scan_fix_display_parses_shortcut_options() {
        assert_eq!(
            scan_fix_display(&args(&["display", "status"])),
            FixDisplayScan::NotPresent
        );
        assert_eq!(
            scan_fix_display(&args(&["--help"])),
            FixDisplayScan::NotPresent
        );
        let parsed = scan_fix_display(&args(&[
            "--fix-display",
            "--no-box",
            "--json",
            "--root",
            "R",
            "--data-dir=D",
            "--settings-dir",
            "S",
        ]));
        assert_eq!(
            parsed,
            FixDisplayScan::Present(FixDisplayOptions {
                no_box: true,
                json: true,
                root: Some(PathBuf::from("R")),
                data_dir: Some(PathBuf::from("D")),
                settings_dir: Some(PathBuf::from("S")),
            })
        );
        let minimal = scan_fix_display(&args(&["--fix-display"]));
        assert_eq!(
            minimal,
            FixDisplayScan::Present(FixDisplayOptions::default())
        );
    }

    #[test]
    fn scan_fix_display_reports_invalid_lines() {
        match scan_fix_display(&args(&["--fix-display", "--bogus", "--json"])) {
            FixDisplayScan::Invalid(error) => {
                assert!(error.message.contains("unknown option"));
                assert!(error.json);
            }
            other => panic!("expected invalid, got {other:?}"),
        }
        match scan_fix_display(&args(&["--fix-display", "--root"])) {
            FixDisplayScan::Invalid(error) => {
                assert!(error.message.contains("requires a value"));
                assert!(!error.json);
            }
            other => panic!("expected invalid, got {other:?}"),
        }
        match scan_fix_display(&args(&["--fix-display", "extra"])) {
            FixDisplayScan::Invalid(error) => {
                assert!(error.message.contains("unexpected argument"))
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn fix_display_usage_error_shapes() {
        let human = fix_display_usage_error(&FixDisplayError {
            message: "unknown option --bogus".to_string(),
            json: false,
        });
        assert_eq!(human.code, 2);
        assert!(human.stdout.is_empty());
        assert!(human
            .stderr
            .contains("dx-app --fix-display: unknown option --bogus"));
        let machine = fix_display_usage_error(&FixDisplayError {
            message: "unknown option --bogus".to_string(),
            json: true,
        });
        assert_eq!(machine.code, 2);
        assert!(machine.stderr.is_empty());
        let value: Value = serde_json::from_str(&machine.stdout).unwrap();
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"], "unknown option --bogus");
    }

    #[test]
    fn help_texts_list_every_subcommand() {
        let zh = full_help(Language::Zh);
        assert!(zh.contains("用法:"));
        for name in [
            "status",
            "scan",
            "extend",
            "mirror",
            "retarget",
            "attach",
            "detach",
            "stop",
            "topology",
            "release",
            "vdd",
            "xml",
            "self-heal",
            "power-off",
            "fix-display",
            "help",
        ] {
            assert!(zh.contains(name), "zh help is missing {name}");
            assert!(
                subcommand_help(Language::Zh, name).is_some(),
                "missing help for {name}"
            );
        }
        let en = full_help(Language::En);
        assert!(en.contains("USAGE:"));
        assert!(en.contains("--fix-display"));
        assert!(subcommand_help(Language::En, "extend")
            .unwrap()
            .contains("--width"));
        assert!(subcommand_help(Language::En, "bogus").is_none());
    }

    #[test]
    fn option_path_scans_os_tokens() {
        let tokens: Vec<OsString> = args(&["status", "--root=R", "--data-dir", "D"])
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(option_path_os(&tokens, "--root"), Some(PathBuf::from("R")));
        assert_eq!(
            option_path_os(&tokens, "--data-dir"),
            Some(PathBuf::from("D"))
        );
        assert_eq!(option_path_os(&tokens, "--settings-dir"), None);
        let missing: Vec<OsString> = args(&["status", "--root"])
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(option_path_os(&missing, "--root"), None);
    }

    #[test]
    fn display_cli_reports_help_and_usage_before_touching_display() {
        let help = run_display_cli(
            &args(&["--help"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(help.code, 0);
        assert!(help.stdout.contains("dx-app display status"));
        assert!(help.stderr.is_empty());
        let topic = run_display_cli(
            &args(&["xml", "--help"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(topic.code, 0);
        assert!(topic.stdout.contains("add-resolution"));
        let json_help = run_display_cli(
            &args(&["--help", "--json"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(json_help.code, 0);
        let value: Value = serde_json::from_str(&json_help.stdout).unwrap();
        assert_eq!(value["ok"], true);
        assert!(value["help"].as_str().unwrap().contains("status"));
        let unknown = run_display_cli(
            &args(&["nope"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(unknown.code, 2);
        assert!(unknown.stderr.contains("unknown subcommand"));
        let json_usage = run_display_cli(
            &args(&["nope", "--json"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(json_usage.code, 2);
        assert!(json_usage.stderr.is_empty());
        let value: Value = serde_json::from_str(&json_usage.stdout).unwrap();
        assert_eq!(value["ok"], false);
        let missing = run_display_cli(
            &args(&["extend", "--width", "1920"])
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            &deps(),
        );
        assert_eq!(missing.code, 2);
        assert!(missing.stderr.contains("--height"));
    }

    #[test]
    fn fix_display_json_has_the_frozen_fields() {
        let result = FixDisplayResult {
            code: 1,
            running: true,
            release: ReleaseResult::default(),
            message: "busy".to_string(),
        };
        let value = fix_display_json(&result);
        assert_eq!(value["code"], 1);
        assert_eq!(value["running"], true);
        assert_eq!(value["message"], "busy");
        assert_eq!(value["release"]["ok"], false);
    }
}
