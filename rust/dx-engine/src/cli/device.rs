//! Device-management subcommands exposed under `dx-app device`.
//!
//! [`run_device_cli`] is the testable entry point: it receives the tokens after
//! `device` and a [`DeviceCliDeps`] bundle carrying the adb transport, the
//! PowerShell script runner and the program root. [`run_device_cli_real`]
//! builds those dependencies from the process environment for the real binary.
//!
//! Every subcommand is read-only unless it is one of the explicit action
//! commands (`reverse` without `--list`, `apk-install`, `prepare`): the device
//! CLI never creates settings, log or data files. Human output is Chinese by
//! default (`--lang en` selects the frozen English messages); `--json` writes a
//! single JSON document to stdout and nothing else.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dx_core::i18n::Language;
use dx_core::paths::PathResolver;
use dx_core::serde_json::{json, Map, Value};
use dx_core::settings::{load_settings, Settings};

use dx_device::adb::{Adb, AdbConfig};
use dx_device::apk::{
    decide_apk_action, install_apk, install_hint, read_apk_version, ApkDecision, ApkOutcome,
    ApkPrepReport, ApkVersion, PromptOutcome, UpdateOffer, UpdatePrompt,
};
use dx_device::devices::{
    describe_phone, find_device, find_device_pinned, is_huawei, probe_device, Device, ProbeOutcome,
};
use dx_device::diagnose::{diagnose_ports_with, DiagnosticLevel};
use dx_device::locator::locate_apk;
use dx_device::messages::{
    adb_no_answer, cancelled, huawei_hints, no_device_on_cable, phone_not_authorized,
    reverse_transport_failed, wrong_device_state, CollectingSink, DeviceEvent, DeviceFailure,
};
use dx_device::powershell::{PowerShellRunner, ScriptRunner};
use dx_device::prepare::{prepare_device, LaunchReport, PrepareOptions};
use dx_device::process::ProcessTransport;
use dx_device::reverse::{
    ensure_reverse, remove_own_reverse, ReverseReport, DEFAULT_REVERSE_MAPPINGS,
};
use dx_device::transport::{AdbTransport, CancelToken};
use dx_device::{DEFAULT_COMPONENT, DEFAULT_PACKAGE, HOST_PORT, INPUT_PORT};

use super::CliRun;

/// Stage-1 options that consume the following token as their value.
const STAGE1_VALUE_OPTIONS: [&str; 4] = ["--data-dir", "--config", "--legacy-settings", "--log"];

/// Dependencies injected into the device CLI.
///
/// Unit tests pass a [`dx_device::transport::FakeTransport`] and a
/// [`dx_device::powershell::FakeScriptRunner`]; the real binary passes
/// [`ProcessTransport`] and [`PowerShellRunner::from_env`].
pub struct DeviceCliDeps {
    /// adb subprocess transport used by every adb command.
    pub transport: Arc<dyn AdbTransport>,
    /// PowerShell script runner used by `diagnose`.
    pub runner: Arc<dyn ScriptRunner>,
    /// Program root used to locate adb and the bundled APK.
    pub root: PathBuf,
}

/// Immediate update prompt used by `prepare --answer-update`.
///
/// The answer is fixed at construction time and returned without waiting, so
/// `--answer-update timeout` resolves instantly instead of sleeping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliPrompt {
    outcome: PromptOutcome,
}

impl CliPrompt {
    /// Creates a prompt that always answers with `outcome`.
    #[must_use]
    pub fn new(outcome: PromptOutcome) -> Self {
        Self { outcome }
    }

    /// The answer this prompt returns.
    #[must_use]
    pub fn outcome(&self) -> PromptOutcome {
        self.outcome
    }
}

impl Default for CliPrompt {
    fn default() -> Self {
        Self {
            outcome: PromptOutcome::No,
        }
    }
}

impl UpdatePrompt for CliPrompt {
    fn confirm(&mut self, _offer: &UpdateOffer) -> PromptOutcome {
        self.outcome
    }
}

/// Finds the device subcommand in full program arguments and returns the tokens
/// after `device` (or after `help device`).
///
/// Returns `None` when the arguments belong to the stage-1 CLI. Stage-1
/// options that take a separate value are skipped so a path named `device`
/// is not mistaken for the subcommand.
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
        if token.starts_with('-') && token.len() > 1 {
            let name = token.split('=').next().unwrap_or(token);
            if STAGE1_VALUE_OPTIONS.contains(&name) && !token.contains('=') {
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
    if first_text == "device" {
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
            .map(|arg| arg.to_string_lossy() == "device")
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

/// Finds the device subcommand in full program arguments and returns the tokens
/// after `device` (or after `help device`).
///
/// Returns `None` when the arguments belong to the stage-1 CLI. Stage-1
/// options that take a separate value are skipped so a path named `device`
/// is not mistaken for the subcommand.
pub(crate) fn dispatch_tokens(args: &[String]) -> Option<Vec<OsString>> {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    dispatch_tokens_os(&os)
}

/// Runs the `device` CLI with injected dependencies.
///
/// `tokens` are the arguments after `device` (for example
/// `["probe", "--json"]`). The returned [`CliRun`] carries the exit code,
/// stdout and stderr; in `--json` mode stdout holds exactly one JSON document.
pub fn run_device_cli(tokens: &[OsString], deps: &DeviceCliDeps) -> CliRun {
    let strings: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let json_requested = strings.iter().any(|token| token == "--json");
    let options = match parse_device_args(&strings) {
        Ok(options) => options,
        Err(message) => return usage_error(&message, json_requested),
    };
    if options.help || options.command.as_deref() == Some("help") {
        return emit(options.json, help_output(options.lang));
    }
    let command = match options.command.clone() {
        Some(command) => command,
        None => return usage_error("missing subcommand", options.json),
    };
    if !is_known_command(&command) {
        return usage_error(&format!("unknown subcommand '{command}'"), options.json);
    }
    if let Err(message) = validate_options(&options) {
        return usage_error(&message, options.json);
    }
    let root = options.root.clone().unwrap_or_else(|| deps.root.clone());
    let ctx = Ctx {
        deps,
        options: &options,
        root,
        lang: options.lang,
    };
    let cancel = CancelToken::new();
    let output = match command.as_str() {
        "adb-version" => cmd_adb_version(&ctx, &cancel),
        "devices" => cmd_devices(&ctx, &cancel),
        "probe" => cmd_probe(&ctx, &cancel),
        "info" => cmd_info(&ctx, &cancel),
        "screen" => cmd_screen(&ctx, &cancel),
        "reverse" => cmd_reverse(&ctx, &cancel),
        "apk-version" => cmd_apk_version(&ctx),
        "apk-plan" => cmd_apk_plan(&ctx, &cancel),
        "apk-install" => cmd_apk_install(&ctx, &cancel),
        "prepare" => cmd_prepare(&ctx, &cancel),
        "diagnose" => cmd_diagnose(&ctx, &cancel),
        other => return usage_error(&format!("unknown subcommand '{other}'"), options.json),
    };
    emit(options.json, output)
}

/// Runs the `device` CLI with the real process transport and PowerShell runner.
///
/// The root comes from `--root` when present, otherwise from
/// [`PathResolver::from_process`].
pub fn run_device_cli_real(tokens: &[OsString]) -> CliRun {
    let root =
        scan_root(tokens).unwrap_or_else(|| PathResolver::from_process().root().to_path_buf());
    let deps = DeviceCliDeps {
        transport: Arc::new(ProcessTransport::new()),
        runner: Arc::new(PowerShellRunner::from_env()),
        root,
    };
    run_device_cli(tokens, &deps)
}

fn scan_root(tokens: &[OsString]) -> Option<PathBuf> {
    let mut index = 0usize;
    while index < tokens.len() {
        let token = tokens[index].to_string_lossy();
        if token == "--root" {
            return tokens
                .get(index + 1)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from);
        }
        if let Some(value) = token.strip_prefix("--root=") {
            if value.is_empty() {
                return None;
            }
            return Some(PathBuf::from(value));
        }
        index += 1;
    }
    None
}

fn is_known_command(name: &str) -> bool {
    matches!(
        name,
        "adb-version"
            | "devices"
            | "probe"
            | "info"
            | "screen"
            | "reverse"
            | "apk-version"
            | "apk-plan"
            | "apk-install"
            | "prepare"
            | "diagnose"
            | "help"
    )
}

fn validate_options(options: &Options) -> Result<(), String> {
    if options.command.as_deref() == Some("reverse") && options.remove_own && options.list {
        return Err("--remove-own and --list cannot be combined".to_string());
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct Options {
    command: Option<String>,
    adb: Option<PathBuf>,
    root: Option<PathBuf>,
    serial: Option<String>,
    package: String,
    json: bool,
    lang: Language,
    help: bool,
    answer_update: PromptOutcome,
    approve_on_timeout: bool,
    no_launch: bool,
    no_reinstall: bool,
    apk: Option<PathBuf>,
    remove_own: bool,
    list: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            command: None,
            adb: None,
            root: None,
            serial: None,
            package: DEFAULT_PACKAGE.to_string(),
            json: false,
            lang: Language::Zh,
            help: false,
            answer_update: PromptOutcome::No,
            approve_on_timeout: false,
            no_launch: false,
            no_reinstall: false,
            apk: None,
            remove_own: false,
            list: false,
        }
    }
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

fn parse_device_args(tokens: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0usize;
    let mut end_of_options = false;
    while index < tokens.len() {
        let raw = tokens[index].as_str();
        if end_of_options {
            if options.command.is_some() {
                return Err(format!("unexpected argument '{raw}'"));
            }
            options.command = Some(raw.to_string());
            index += 1;
            continue;
        }
        if raw == "--" {
            end_of_options = true;
            index += 1;
            continue;
        }
        if raw == "-h" {
            options.help = true;
            index += 1;
            continue;
        }
        if !raw.starts_with("--") {
            if raw.starts_with('-') && raw.len() > 1 {
                return Err(format!("unknown option '{raw}'"));
            }
            if options.command.is_some() {
                return Err(format!("unexpected argument '{raw}'"));
            }
            options.command = Some(raw.to_string());
            index += 1;
            continue;
        }
        let (name, inline) = match raw.split_once('=') {
            Some((head, value)) => (head, Some(value)),
            None => (raw, None),
        };
        match name {
            "--adb" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.adb = Some(PathBuf::from(value));
            }
            "--root" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.root = Some(PathBuf::from(value));
            }
            "--serial" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.serial = Some(value);
            }
            "--package" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                if value.trim().is_empty() {
                    return Err("option --package requires a value".to_string());
                }
                options.package = value;
            }
            "--json" => {
                reject_inline(name, inline)?;
                options.json = true;
            }
            "--lang" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.lang = match value.as_str() {
                    "zh" => Language::Zh,
                    "en" => Language::En,
                    other => {
                        return Err(format!(
                            "invalid --lang value '{other}' (expected zh or en)"
                        ));
                    }
                };
            }
            "--help" => {
                reject_inline(name, inline)?;
                options.help = true;
            }
            "--answer-update" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.answer_update = match value.as_str() {
                    "yes" => PromptOutcome::Yes,
                    "no" => PromptOutcome::No,
                    "timeout" => PromptOutcome::TimedOut,
                    "unavailable" => PromptOutcome::Unavailable,
                    other => {
                        return Err(format!(
                            "invalid --answer-update value '{other}' (expected yes, no, timeout or unavailable)"
                        ));
                    }
                };
            }
            "--approve-on-timeout" => {
                reject_inline(name, inline)?;
                options.approve_on_timeout = true;
            }
            "--no-launch" => {
                reject_inline(name, inline)?;
                options.no_launch = true;
            }
            "--no-reinstall" => {
                reject_inline(name, inline)?;
                options.no_reinstall = true;
            }
            "--apk" => {
                let value = take_value(name, inline, tokens, &mut index)?;
                options.apk = Some(PathBuf::from(value));
            }
            "--remove-own" => {
                reject_inline(name, inline)?;
                options.remove_own = true;
            }
            "--list" => {
                reject_inline(name, inline)?;
                options.list = true;
            }
            other => return Err(format!("unknown option '{other}'")),
        }
        index += 1;
    }
    Ok(options)
}

struct Ctx<'a> {
    deps: &'a DeviceCliDeps,
    options: &'a Options,
    root: PathBuf,
    lang: Language,
}

impl Ctx<'_> {
    fn adb_config(&self) -> AdbConfig {
        let mut config = AdbConfig::from_root(self.root.clone());
        if let Some(adb) = &self.options.adb {
            config = config.with_adb_path(adb.clone());
        }
        config
    }

    fn adb(&self, config: &AdbConfig) -> Adb {
        let exe = config
            .resolved_adb_path()
            .unwrap_or_else(|| PathBuf::from("adb"));
        Adb::with_transport(self.deps.transport.clone(), exe, config.clone())
    }

    fn select(&self, adb: &Adb, cancel: &CancelToken) -> Result<Device, CommandOutput> {
        let result = match &self.options.serial {
            Some(serial) => find_device_pinned(adb, serial, cancel),
            None => find_device(adb, cancel),
        };
        result.map_err(|failure| {
            let mut extra = Map::new();
            if let Some(serial) = &self.options.serial {
                extra.insert("serial".to_string(), Value::String(serial.clone()));
            }
            failure_from_device(self.lang, &failure, Value::Object(extra))
        })
    }
}

struct CommandOutput {
    code: u8,
    json: Value,
    human: String,
    stderr: String,
}

fn ensure_newline(mut text: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn pretty(value: &Value) -> String {
    match dx_core::serde_json::to_string_pretty(value) {
        Ok(text) => text,
        Err(_) => value.to_string(),
    }
}

fn emit(json_mode: bool, output: CommandOutput) -> CliRun {
    let stdout = if json_mode {
        format!("{}\n", pretty(&output.json))
    } else {
        ensure_newline(output.human)
    };
    CliRun {
        code: output.code,
        stdout,
        stderr: ensure_newline(output.stderr),
    }
}

fn usage_error(message: &str, json_mode: bool) -> CliRun {
    if json_mode {
        let value = json!({
            "ok": false,
            "error": message,
            "user_message": message,
        });
        CliRun {
            code: 2,
            stdout: format!("{}\n", pretty(&value)),
            stderr: String::new(),
        }
    } else {
        CliRun {
            code: 2,
            stdout: String::new(),
            stderr: format!("dx-app device: {message}\n\nRun 'dx-app device --help' for usage.\n"),
        }
    }
}

fn failure_with_user(code: u8, error: String, user_message: String, extra: Value) -> CommandOutput {
    let mut object = Map::new();
    object.insert("ok".to_string(), Value::Bool(false));
    object.insert("error".to_string(), Value::String(error.clone()));
    object.insert(
        "user_message".to_string(),
        Value::String(user_message.clone()),
    );
    if let Value::Object(extra_fields) = extra {
        for (key, value) in extra_fields {
            object.insert(key, value);
        }
    }
    let stderr = if error.is_empty() || error == user_message {
        String::new()
    } else {
        error
    };
    CommandOutput {
        code,
        json: Value::Object(object),
        human: user_message,
        stderr,
    }
}

fn failure_from_dx(lang: Language, error: &dx_core::DxError, extra: Value) -> CommandOutput {
    let detail = error.to_string();
    let user = adb_no_answer(&detail).text(lang).to_string();
    failure_with_user(1, detail, user, extra)
}

fn failure_from_device(lang: Language, failure: &DeviceFailure, extra: Value) -> CommandOutput {
    failure_with_user(
        1,
        failure.diagnostic(),
        failure.text(lang).to_string(),
        extra,
    )
}

fn success_output(json: Value, human: String) -> CommandOutput {
    CommandOutput {
        code: 0,
        json,
        human,
        stderr: String::new(),
    }
}

fn event_kind(event: &DeviceEvent) -> &'static str {
    match event {
        DeviceEvent::ReverseAttempt { .. } => "reverse_attempt",
        DeviceEvent::ReverseFailed { .. } => "reverse_failed",
        DeviceEvent::ReverseTransportError { .. } => "reverse_transport_error",
        DeviceEvent::ApkFileMissing => "apk_file_missing",
        DeviceEvent::ApkInstallingMissing { .. } => "apk_installing_missing",
        DeviceEvent::ApkReinstalling { .. } => "apk_reinstalling",
        DeviceEvent::ApkSkipUnknownVersion => "apk_skip_unknown_version",
        DeviceEvent::ApkUpToDate { .. } => "apk_up_to_date",
        DeviceEvent::ApkOlder { .. } => "apk_older",
        DeviceEvent::ApkPromptFailed { .. } => "apk_prompt_failed",
        DeviceEvent::ApkUpdateDeclined => "apk_update_declined",
        DeviceEvent::ApkInstalling { .. } => "apk_installing",
        DeviceEvent::InstallResult { .. } => "install_result",
        DeviceEvent::InstallHint { .. } => "install_hint",
        DeviceEvent::AppForceStop { .. } => "app_force_stop",
        DeviceEvent::AppLaunched { .. } => "app_launched",
        DeviceEvent::Info(_) => "info",
    }
}

fn event_level(event: &DeviceEvent) -> &'static str {
    match event {
        DeviceEvent::ReverseFailed { .. }
        | DeviceEvent::ReverseTransportError { .. }
        | DeviceEvent::ApkPromptFailed { .. }
        | DeviceEvent::InstallHint { .. }
        | DeviceEvent::InstallResult { ok: false, .. } => "error",
        _ => "info",
    }
}

fn events_json(events: &[DeviceEvent], lang: Language) -> Value {
    let items: Vec<Value> = events
        .iter()
        .map(|event| {
            let message = event.render(lang);
            let text = message.text(lang).to_string();
            json!({
                "kind": event_kind(event),
                "level": event_level(event),
                "text": text,
                "zh": message.zh,
                "en": message.en,
            })
        })
        .collect();
    Value::Array(items)
}

fn render_events(events: &[DeviceEvent], lang: Language) -> String {
    let lines: Vec<String> = events
        .iter()
        .map(|event| event.render(lang).text(lang).to_string())
        .collect();
    lines.join("\n")
}

fn device_json(device: &Device) -> Value {
    let mut fields = Map::new();
    for (key, value) in &device.fields {
        fields.insert(key.clone(), Value::String(value.clone()));
    }
    json!({
        "serial": device.serial,
        "state": device.state,
        "raw": device.raw,
        "fields": Value::Object(fields),
        "label": device.label(),
    })
}

fn phone_info_json(info: &dx_device::devices::PhoneInfo) -> Value {
    json!({
        "manufacturer": info.manufacturer,
        "model": info.model,
        "brand": info.brand,
        "android_release": info.android_release,
        "sdk": info.sdk,
        "harmonyos": info.harmonyos,
        "emui": info.emui,
        "hw_sc": info.hw_sc,
    })
}

fn reverse_report_json(report: &ReverseReport) -> Value {
    let attempts: Vec<Value> = report
        .attempts
        .iter()
        .map(|attempt| {
            json!({
                "remote": attempt.mapping.remote,
                "local": attempt.mapping.local,
                "remove_code": attempt.remove_code,
                "add_code": attempt.add_code,
                "output": attempt.output,
            })
        })
        .collect();
    json!({
        "attempts": attempts,
        "all_ok": report.all_ok(),
    })
}

fn apk_version_json(version: &ApkVersion) -> Value {
    json!({
        "code": version.code,
        "name": version.name,
    })
}

fn apk_prep_json(report: &ApkPrepReport) -> Value {
    let local = report
        .local
        .as_ref()
        .map(apk_version_json)
        .unwrap_or(Value::Null);
    let installed = report
        .installed
        .as_ref()
        .map(apk_version_json)
        .unwrap_or(Value::Null);
    let apk_path = report
        .apk_path
        .as_ref()
        .map(|path| Value::String(path.to_string_lossy().into_owned()))
        .unwrap_or(Value::Null);
    match &report.outcome {
        ApkOutcome::NoApkFile => json!({
            "outcome": "no_apk_file",
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
        ApkOutcome::Installed { version, reinstall } => json!({
            "outcome": "installed",
            "version": apk_version_json(version),
            "reinstall": reinstall,
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
        ApkOutcome::SkippedUnknownVersion => json!({
            "outcome": "skipped_unknown_version",
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
        ApkOutcome::UpToDate { installed_code } => json!({
            "outcome": "up_to_date",
            "installed_code": installed_code,
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
        ApkOutcome::UpdateDeclined => json!({
            "outcome": "update_declined",
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
        ApkOutcome::PromptFailed => json!({
            "outcome": "prompt_failed",
            "local": local,
            "installed": installed,
            "apk_path": apk_path,
        }),
    }
}

fn launch_json(launch: &LaunchReport) -> Value {
    json!({
        "force_stop_code": launch.force_stop_code,
        "start_code": launch.start_code,
        "start_output": launch.start_output,
        "launched": launch.launched,
    })
}

fn resolve_apk(options: &Options, root: &Path) -> Option<PathBuf> {
    match &options.apk {
        Some(path) => Some(path.clone()),
        None => locate_apk(root),
    }
}

fn last_line(output: &str) -> String {
    output.trim().lines().last().unwrap_or("").to_string()
}

fn cmd_adb_version(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb_path = config.resolved_adb_path();
    let adb = ctx.adb(&config);
    let version = adb.version(cancel);
    let mut error: Option<String> = None;
    if version == "?" {
        error = Some(match &adb_path {
            None => "adb not found (searched root tools and PATH)".to_string(),
            Some(path) if !path.is_file() => format!("adb not found: {}", path.display()),
            Some(_) => "adb version failed".to_string(),
        });
    }
    let ok = version != "?";
    let json = json!({
        "ok": ok,
        "version": version,
        "adb_path": adb_path.as_ref().map(|path| path.to_string_lossy().to_string()),
        "error": error,
    });
    CommandOutput {
        code: 0,
        json,
        human: version,
        stderr: error.unwrap_or_default(),
    }
}

fn cmd_devices(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let listing = match adb.devices(cancel) {
        Ok(listing) => listing,
        Err(error) => return failure_from_dx(ctx.lang, &error, Value::Null),
    };
    let devices: Vec<Value> = listing.devices.iter().map(device_json).collect();
    let json = json!({
        "ok": true,
        "devices": devices,
        "raw": listing.raw,
    });
    let mut lines: Vec<String> = listing.devices.iter().map(Device::label).collect();
    let raw = listing.raw.trim_end_matches(['\r', '\n']);
    if !raw.is_empty() {
        lines.push(raw.to_string());
    }
    success_output(json, lines.join("\n"))
}

fn outcome_name(outcome: &ProbeOutcome) -> &'static str {
    match outcome {
        ProbeOutcome::Ready { .. } => "ready",
        ProbeOutcome::NoDevice { .. } => "no_device",
        ProbeOutcome::Unauthorized { .. } => "unauthorized",
        ProbeOutcome::WrongState { .. } => "wrong_state",
        ProbeOutcome::AdbFailed { .. } => "adb_failed",
        ProbeOutcome::Cancelled => "cancelled",
    }
}

fn fallback_probe_message(outcome: &ProbeOutcome, lang: Language) -> Option<String> {
    match outcome {
        ProbeOutcome::Ready { .. } => None,
        ProbeOutcome::NoDevice { .. } => Some(no_device_on_cable().text(lang).to_string()),
        ProbeOutcome::Unauthorized { .. } => Some(phone_not_authorized().text(lang).to_string()),
        ProbeOutcome::WrongState { devices } => {
            let states = devices
                .iter()
                .map(|device| format!("{}={}", device.serial, device.state))
                .collect::<Vec<_>>()
                .join(", ");
            Some(wrong_device_state(&states).text(lang).to_string())
        }
        ProbeOutcome::AdbFailed { detail } => Some(adb_no_answer(detail).text(lang).to_string()),
        ProbeOutcome::Cancelled => Some(cancelled().text(lang).to_string()),
    }
}

fn cmd_probe(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let pinned = match &ctx.options.serial {
        Some(serial) => match find_device_pinned(&adb, serial, cancel) {
            Ok(device) => Some(device),
            Err(failure) => {
                let mut extra = Map::new();
                extra.insert("serial".to_string(), Value::String(serial.clone()));
                return failure_from_device(ctx.lang, &failure, Value::Object(extra));
            }
        },
        None => None,
    };
    let mut result = probe_device(&adb, cancel);
    if let (Some(device), ProbeOutcome::Ready { device: first, .. }) =
        (&pinned, &mut result.outcome)
    {
        *first = device.clone();
    }
    let lang = ctx.lang;
    let outcome = outcome_name(&result.outcome);
    let ready = matches!(result.outcome, ProbeOutcome::Ready { .. });
    let message = result
        .user_message(lang)
        .map(|text| text.text(lang).to_string())
        .or_else(|| fallback_probe_message(&result.outcome, lang));
    let devices: Vec<Device> = match &result.outcome {
        ProbeOutcome::Ready { devices, .. } => devices.clone(),
        ProbeOutcome::Unauthorized { devices } | ProbeOutcome::WrongState { devices } => {
            devices.clone()
        }
        _ => Vec::new(),
    };
    let device_value = result.device().map(device_json).unwrap_or(Value::Null);
    let devices_value = Value::Array(devices.iter().map(device_json).collect());
    let error_value = if ready {
        Value::Null
    } else {
        match &result.outcome {
            ProbeOutcome::AdbFailed { detail } => Value::String(detail.clone()),
            _ => Value::String(message.clone().unwrap_or_else(|| outcome.to_string())),
        }
    };
    let json = json!({
        "ok": ready,
        "outcome": outcome,
        "device": device_value,
        "devices": devices_value,
        "user_message": message,
        "raw": result.raw_output,
        "error": error_value,
    });
    let human = if ready {
        result.device().map(Device::label).unwrap_or_default()
    } else {
        message.unwrap_or_default()
    };
    CommandOutput {
        code: if ready { 0 } else { 1 },
        json,
        human,
        stderr: String::new(),
    }
}

fn cmd_info(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    let info = adb.phone_info(&serial, cancel);
    let describe = describe_phone(&info, &serial);
    let huawei = is_huawei(&info);
    let hints: Vec<String> = if huawei {
        huawei_hints(ctx.lang).to_vec()
    } else {
        Vec::new()
    };
    let label = device.label();
    let json = json!({
        "ok": true,
        "serial": serial,
        "label": label,
        "phone_info": phone_info_json(&info),
        "describe": describe,
        "huawei": huawei,
        "hints": hints,
    });
    let mut lines = vec![
        format!("serial: {serial}"),
        format!("label: {label}"),
        describe,
        format!("huawei: {huawei}"),
    ];
    lines.extend(hints);
    success_output(json, lines.join("\n"))
}

fn cmd_screen(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    let display_info = match adb.display_info(&serial, cancel) {
        Ok(text) => text,
        Err(error) => return failure_from_dx(ctx.lang, &error, Value::Null),
    };
    let size = match adb.physical_size(&serial, cancel) {
        Ok(size) => size,
        Err(error) => return failure_from_dx(ctx.lang, &error, Value::Null),
    };
    let portrait = match adb.screen_portrait(&serial, cancel) {
        Ok(portrait) => portrait,
        Err(error) => return failure_from_dx(ctx.lang, &error, Value::Null),
    };
    let size_value = match size {
        Some((width, height)) => json!({ "width": width, "height": height }),
        None => Value::Null,
    };
    let json = json!({
        "ok": true,
        "serial": serial,
        "display_info": display_info,
        "physical_size": size_value,
        "screen_portrait": portrait,
    });
    let size_text = match size {
        Some((width, height)) => format!("{width}x{height}"),
        None => "unknown".to_string(),
    };
    let portrait_text = match portrait {
        Some(true) => "true",
        Some(false) => "false",
        None => "unknown",
    };
    let human = format!(
        "serial: {serial}\ndisplay_info: {display_info}\nphysical_size: {size_text}\nscreen_portrait: {portrait_text}"
    );
    success_output(json, human)
}

fn reverse_transport_user(lang: Language, error: &dx_core::DxError) -> String {
    match error {
        dx_core::DxError::Cancelled => cancelled().text(lang).to_string(),
        other => reverse_transport_failed(&other.to_string())
            .text(lang)
            .to_string(),
    }
}

fn cmd_reverse(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    if ctx.options.list {
        let output = match adb.reverse_list(&serial, cancel) {
            Ok(output) => output,
            Err(error) => return failure_from_dx(ctx.lang, &error, json!({ "serial": serial })),
        };
        let ok = output.code == Some(0);
        let error_text = if ok {
            Value::Null
        } else {
            Value::String(format!("adb reverse --list failed (rc={:?})", output.code))
        };
        let json = json!({
            "ok": ok,
            "mode": "list",
            "serial": serial,
            "code": output.code,
            "list": output.text,
            "error": error_text,
        });
        let list_text = output.text.trim_end_matches(['\r', '\n']);
        let (human, stderr) = if ok {
            (list_text.to_string(), String::new())
        } else {
            let diagnostic = format!("adb reverse --list failed (rc={:?})", output.code);
            let human = if list_text.is_empty() {
                adb_no_answer(&diagnostic).text(ctx.lang).to_string()
            } else {
                list_text.to_string()
            };
            (human, diagnostic)
        };
        return CommandOutput {
            code: if ok { 0 } else { 1 },
            json,
            human,
            stderr,
        };
    }

    let sink = CollectingSink::new();
    if ctx.options.remove_own {
        return match remove_own_reverse(&adb, &serial, &sink, cancel) {
            Ok(()) => {
                let events = sink.events();
                let json = json!({
                    "ok": true,
                    "mode": "remove_own",
                    "serial": serial,
                    "ports": [HOST_PORT, INPUT_PORT],
                    "events": events_json(&events, ctx.lang),
                });
                success_output(json, render_events(&events, ctx.lang))
            }
            Err(error) => {
                let events = sink.events();
                let extra = json!({
                    "mode": "remove_own",
                    "serial": serial,
                    "events": events_json(&events, ctx.lang),
                });
                let user = reverse_transport_user(ctx.lang, &error);
                let mut output = failure_with_user(1, error.to_string(), user, extra);
                let events_text = render_events(&events, ctx.lang);
                if !events_text.is_empty() {
                    output.human = format!("{events_text}\n{}", output.human);
                }
                output
            }
        };
    }

    match ensure_reverse(&adb, &serial, &DEFAULT_REVERSE_MAPPINGS, &sink, cancel) {
        Ok(report) => {
            let events = sink.events();
            let ok = report.all_ok();
            let json = json!({
                "ok": ok,
                "mode": "ensure",
                "serial": serial,
                "report": reverse_report_json(&report),
                "events": events_json(&events, ctx.lang),
            });
            CommandOutput {
                code: if ok { 0 } else { 1 },
                json,
                human: render_events(&events, ctx.lang),
                stderr: String::new(),
            }
        }
        Err(error) => {
            let events = sink.events();
            let extra = json!({
                "mode": "ensure",
                "serial": serial,
                "events": events_json(&events, ctx.lang),
            });
            let user = reverse_transport_user(ctx.lang, &error);
            let mut output = failure_with_user(1, error.to_string(), user, extra);
            let events_text = render_events(&events, ctx.lang);
            if !events_text.is_empty() {
                output.human = format!("{events_text}\n{}", output.human);
            }
            output
        }
    }
}

fn cmd_apk_version(ctx: &Ctx<'_>) -> CommandOutput {
    let candidate = resolve_apk(ctx.options, &ctx.root);
    let found = candidate.as_ref().filter(|path| path.is_file());
    let Some(path) = found else {
        let json = json!({
            "ok": false,
            "path": candidate.as_ref().map(|path| path.to_string_lossy().to_string()),
            "version_code": Value::Null,
            "version_name": Value::Null,
            "error": "APK file not found",
        });
        return CommandOutput {
            code: 1,
            json,
            human: "unknown".to_string(),
            stderr: "APK file not found".to_string(),
        };
    };
    let version = read_apk_version(path);
    let known = version.code.is_some() || version.name.is_some();
    let json = json!({
        "ok": known,
        "path": path.to_string_lossy(),
        "version_code": version.code,
        "version_name": version.name,
        "error": if known { Value::Null } else { Value::String("unknown APK version".to_string()) },
    });
    let code_text = version
        .code
        .map(|code| code.to_string())
        .unwrap_or_else(|| "?".to_string());
    let name_text = version.name.as_deref().unwrap_or("?");
    let human = if known {
        format!("{}: {name_text} (versionCode {code_text})", path.display())
    } else {
        format!("unknown: {}", path.display())
    };
    CommandOutput {
        code: if known { 0 } else { 1 },
        json,
        human,
        stderr: if known {
            String::new()
        } else {
            "unknown APK version".to_string()
        },
    }
}

fn apk_decision_json(decision: &ApkDecision) -> Value {
    match decision {
        ApkDecision::NoApkFile => json!({ "kind": "no_apk_file" }),
        ApkDecision::InstallMissing { version_label } => json!({
            "kind": "install_missing",
            "version_label": version_label,
        }),
        ApkDecision::Reinstall { version_label } => json!({
            "kind": "reinstall",
            "version_label": version_label,
        }),
        ApkDecision::UnknownVersion {
            installed,
            local_code,
            installed_code,
        } => json!({
            "kind": "unknown_version",
            "installed": apk_version_json(installed),
            "local_code": local_code,
            "installed_code": installed_code,
        }),
        ApkDecision::UpToDate {
            installed_code,
            installed_name,
            local_name,
        } => json!({
            "kind": "up_to_date",
            "installed_code": installed_code,
            "installed_name": installed_name,
            "local_name": local_name,
        }),
        ApkDecision::OlderOnPhone {
            installed_code,
            installed_name,
            local_code,
            local_name,
        } => json!({
            "kind": "older_on_phone",
            "installed_code": installed_code,
            "installed_name": installed_name,
            "local_code": local_code,
            "local_name": local_name,
        }),
    }
}

fn apk_decision_kind(decision: &ApkDecision) -> &'static str {
    match decision {
        ApkDecision::NoApkFile => "no_apk_file",
        ApkDecision::InstallMissing { .. } => "install_missing",
        ApkDecision::Reinstall { .. } => "reinstall",
        ApkDecision::UnknownVersion { .. } => "unknown_version",
        ApkDecision::UpToDate { .. } => "up_to_date",
        ApkDecision::OlderOnPhone { .. } => "older_on_phone",
    }
}

fn decision_suggestion(decision: &ApkDecision, lang: Language) -> String {
    let en = matches!(lang, Language::En);
    match decision {
        ApkDecision::NoApkFile => {
            if en {
                "No DroidExtend.apk next to the program; leaving the phone alone".to_string()
            } else {
                "找不到随程序附带的 APK（DroidExtend.apk），这次不改手机端".to_string()
            }
        }
        ApkDecision::InstallMissing { version_label } => {
            if en {
                format!("The app is not on the phone; install {version_label}")
            } else {
                format!("手机上没有 App，需要安装 {version_label}")
            }
        }
        ApkDecision::Reinstall { version_label } => {
            if en {
                format!("Reinstall the APK as configured ({version_label})...")
            } else {
                format!("按设置重新安装 APK（{version_label}）…")
            }
        }
        ApkDecision::UnknownVersion { .. } => {
            if en {
                "APK installed: skipping (could not read the phone's version; tick Reinstall to force it)"
                .to_string()
            } else {
                "APK 已安装：跳过安装（查不到手机上的版本号，勾“每次重新安装 APK”可强制重装）"
                    .to_string()
            }
        }
        ApkDecision::UpToDate {
            installed_code,
            installed_name,
            local_name,
        } => {
            let phone_name = installed_name.as_deref().unwrap_or("?");
            let local_name = local_name.as_deref().unwrap_or("?");
            if en {
                format!(
                    "APK up to date (phone {phone_name} / versionCode {installed_code}, here {local_name})"
                )
            } else {
                format!(
                    "APK 已是最新（手机 {phone_name} / versionCode {installed_code}，这里 {local_name}）"
                )
            }
        }
        ApkDecision::OlderOnPhone {
            installed_code,
            installed_name,
            local_code,
            local_name,
        } => {
            let phone_name = installed_name.as_deref().unwrap_or("?");
            let local_name = local_name.as_deref().unwrap_or("?");
            if en {
                format!(
                    "The phone's app is older: {phone_name} (versionCode {installed_code}) on the phone, {local_name} ({local_code}) here"
                )
            } else {
                format!(
                    "手机上的 App 是旧的：手机 {phone_name}（versionCode {installed_code}），这里是 {local_name}（{local_code}）"
                )
            }
        }
    }
}

fn cmd_apk_plan(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    let package = ctx.options.package.clone();
    let (apk_path, apk_present) = match resolve_apk(ctx.options, &ctx.root) {
        Some(path) if path.is_file() => (Some(path), true),
        Some(path) => (Some(path), false),
        None => (None, false),
    };
    let local = match (&apk_path, apk_present) {
        (Some(path), true) => read_apk_version(path),
        _ => ApkVersion::default(),
    };
    let installed_bool = match adb.is_installed(&serial, &package, cancel) {
        Ok(value) => value,
        Err(error) => return failure_from_dx(ctx.lang, &error, json!({ "serial": serial })),
    };
    let installed: Option<ApkVersion> = if installed_bool {
        match adb.installed_version(&serial, &package, cancel) {
            Ok(version) => Some(version),
            Err(error) => {
                return failure_from_dx(ctx.lang, &error, json!({ "serial": serial }));
            }
        }
    } else {
        None
    };
    let decision = decide_apk_action(apk_present, &local, installed.as_ref(), false);
    let suggestion = decision_suggestion(&decision, ctx.lang);
    let json = json!({
        "ok": true,
        "serial": serial,
        "package": package,
        "apk_path": apk_path.as_ref().map(|path| path.to_string_lossy().to_string()),
        "local": if apk_present { apk_version_json(&local) } else { Value::Null },
        "installed": installed.as_ref().map(apk_version_json),
        "decision": apk_decision_json(&decision),
        "suggestion": suggestion,
    });
    let human = format!(
        "serial: {serial}\ndecision: {}\n{suggestion}",
        apk_decision_kind(&decision)
    );
    success_output(json, human)
}

fn cmd_apk_install(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    let package = ctx.options.package.clone();
    let Some(apk_path) = resolve_apk(ctx.options, &ctx.root).filter(|path| path.is_file()) else {
        let message = DeviceEvent::ApkFileMissing.render(ctx.lang);
        let user = message.text(ctx.lang).to_string();
        let extra = json!({ "serial": serial, "package": package });
        return failure_with_user(1, "APK file not found".to_string(), user, extra);
    };
    let reinstall = !ctx.options.no_reinstall;
    let sink = CollectingSink::new();
    match install_apk(&adb, &serial, &apk_path, &package, reinstall, cancel, &sink) {
        Ok(result) => {
            let events = sink.events();
            let last = last_line(&result.output);
            let hint = install_hint(&result.output, ctx.lang)
                .map(|message| message.text(ctx.lang).to_string());
            let ok = result.ok;
            let json = json!({
                "ok": ok,
                "serial": serial,
                "package": package,
                "reinstall": reinstall,
                "output": result.output,
                "used_incompatible_fallback": result.used_incompatible_fallback,
                "hint": hint,
                "last_line": last,
                "events": events_json(&events, ctx.lang),
            });
            let human = if events.is_empty() {
                let line = if matches!(ctx.lang, Language::En) {
                    format!("Install ok: {last}")
                } else {
                    format!("安装成功: {last}")
                };
                line
            } else {
                render_events(&events, ctx.lang)
            };
            CommandOutput {
                code: if ok { 0 } else { 1 },
                json,
                human,
                stderr: String::new(),
            }
        }
        Err(failure) => {
            let events = sink.events();
            let hint = events.iter().rev().find_map(|event| match event {
                DeviceEvent::InstallHint { message } => Some(message.text(ctx.lang).to_string()),
                _ => None,
            });
            let last = events
                .iter()
                .rev()
                .find_map(|event| match event {
                    DeviceEvent::InstallResult { last_line, .. } => Some(last_line.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let extra = json!({
                "serial": serial,
                "package": package,
                "reinstall": reinstall,
                "output": "",
                "used_incompatible_fallback": false,
                "hint": hint,
                "last_line": last,
                "events": events_json(&events, ctx.lang),
            });
            let mut output = failure_from_device(ctx.lang, &failure, extra);
            let events_text = render_events(&events, ctx.lang);
            if !events_text.is_empty() {
                output.human = format!("{events_text}\n{}", output.human);
            }
            output
        }
    }
}

fn cmd_prepare(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    let adb = ctx.adb(&config);
    let device = match ctx.select(&adb, cancel) {
        Ok(device) => device,
        Err(output) => return output,
    };
    let serial = device.serial.clone();
    let package = ctx.options.package.clone();
    let component = if package == DEFAULT_PACKAGE {
        DEFAULT_COMPONENT.to_string()
    } else {
        format!("{package}/.MainActivity")
    };
    let prepare_options = PrepareOptions {
        host_port: HOST_PORT,
        touch_port: INPUT_PORT,
        touch_enabled: true,
        reinstall: !ctx.options.no_reinstall,
        auto_launch: !ctx.options.no_launch,
        package: package.clone(),
        component,
        apk: ctx.options.apk.clone(),
        approve_on_timeout: ctx.options.approve_on_timeout,
    };
    let mut prompt = CliPrompt::new(ctx.options.answer_update);
    let sink = CollectingSink::new();
    match prepare_device(&adb, &serial, &prepare_options, &mut prompt, &sink, cancel) {
        Ok(outcome) => {
            let events = sink.events();
            let json = json!({
                "ok": true,
                "serial": outcome.serial,
                "reverse": reverse_report_json(&outcome.reverse),
                "apk": apk_prep_json(&outcome.apk),
                "launch": outcome.launch.as_ref().map(launch_json),
                "events": events_json(&events, ctx.lang),
            });
            let human = render_events(&events, ctx.lang);
            success_output(json, human)
        }
        Err(failure) => {
            let events = sink.events();
            let extra = json!({
                "serial": serial,
                "events": events_json(&events, ctx.lang),
            });
            let mut output = failure_from_device(ctx.lang, &failure, extra);
            let events_text = render_events(&events, ctx.lang);
            if !events_text.is_empty() {
                output.human = format!("{events_text}\n{}", output.human);
            }
            output
        }
    }
}

fn cmd_diagnose(ctx: &Ctx<'_>, cancel: &CancelToken) -> CommandOutput {
    let config = ctx.adb_config();
    // Check the host/touch TCP ports and the LAN discovery UDP port the user
    // configured. `run_device_cli_real` resolves the settings path from the
    // process environment (per-user data dir or DROIDEXTEND_HOME); missing or
    // unreadable settings fall back to the defaults. The `device` sub-CLI is
    // dispatched before the stage-1 option parser, so `--config` overrides are
    // not visible here yet.
    // TODO(cli): honour `--config`/`--data-dir` for `device diagnose` once the
    // device CLI receives the resolved settings path through its dependencies.
    let settings = load_settings(PathResolver::from_process().settings_path())
        .map(|outcome| outcome.settings)
        .unwrap_or_else(|_| Settings::defaults());
    let report = diagnose_ports_with(
        &config,
        ctx.deps.runner.as_ref(),
        &[settings.host_port, settings.touch_port],
        &[settings.lan_port],
        cancel,
    );
    let lines: Vec<Value> = report
        .lines
        .iter()
        .map(|line| {
            let level = match line.level {
                DiagnosticLevel::Info => "info",
                DiagnosticLevel::Error => "error",
            };
            json!({
                "level": level,
                "text": line.text,
            })
        })
        .collect();
    let rendered = report.render();
    let json = json!({
        "ok": true,
        "lines": lines,
        "rendered": rendered,
    });
    success_output(json, rendered)
}

const HELP_ZH: &str = r#"DroidExtend device CLI -- 阶段 2 设备管理入口 (dx-app device)

用法:
    dx-app device <子命令> [选项]
    dx-app device --help
    dx-app help device

子命令:
    adb-version   显示 adb 版本（失败时为 ?）
    devices       列出设备（adb devices -l）
    probe         探测设备分类（不建 reverse、不装包、不启动）
    info          显示所选设备信息（getprop / 华为提示）
    screen        显示屏幕信息（wm size / 方向）
    reverse       建立自有端口 reverse（--remove-own 只删自有；--list 只读列表）
    apk-version   读取本地 APK 版本（--apk 或 root 下的 DroidExtend.apk）
    apk-plan      只读判断 APK 安装/更新计划（不安装、不询问）
    apk-install   安装本地 APK（默认重装；--no-reinstall 关闭重装）
    prepare       建立 reverse → 检查/安装 APK → 可选启动 App
    diagnose      只读连接诊断（不杀进程、不装驱动、不改配置）
    help          显示本帮助

共享选项:
    --adb <PATH>                 指定 adb.exe
    --root <DIR>                 程序根目录（定位 adb / APK）
    --serial <SN>                固定设备序列号（绝不回落到其它设备）
    --package <PKG>              包名（默认 com.droidextend）
    --json                       仅向 stdout 输出 JSON
    --lang zh|en                 消息语言（默认 zh）
    --help, -h                   显示本帮助

子命令选项:
    --apk <PATH>                 apk-version / apk-plan / apk-install / prepare 使用的 APK
    --no-reinstall               apk-install / prepare 不强制重装（默认重装）
    --no-launch                  prepare 不启动 App
    --answer-update yes|no|timeout|unavailable
                                 prepare 的更新询问回答（默认 no；timeout 立即返回）
    --approve-on-timeout         prepare 询问超时视为同意更新
    --remove-own                 reverse 只删除自有端口 27183 / 27184
    --list                       reverse 只列出当前映射

退出码: 0 成功；1 运行时/设备错误；2 用法错误。
--json 模式下 stdout 仅输出 JSON；普通模式下人话在 stdout，诊断信息在 stderr。
"#;

const HELP_EN: &str = r#"DroidExtend device CLI -- stage 2 device management entry point (dx-app device)

USAGE:
    dx-app device <subcommand> [OPTIONS]
    dx-app device --help
    dx-app help device

SUBCOMMANDS:
    adb-version   Print the adb version ("?" when unavailable)
    devices       List devices (adb devices -l)
    probe         Classify device state (no reverse, no install, no launch)
    info          Show information about the selected device (getprop / Huawei hints)
    screen        Show screen information (wm size / orientation)
    reverse       Set up owned reverse ports (--remove-own removes owned ports; --list reads)
    apk-version   Read the local APK version (--apk or DroidExtend.apk under root)
    apk-plan      Read-only APK install/update plan (no install, no prompt)
    apk-install   Install the local APK (reinstalls by default; --no-reinstall disables)
    prepare       Reverse ports -> APK check/install -> optional app launch
    diagnose      Read-only connection diagnosis (no kill, driver install or config change)
    help          Show this help

SHARED OPTIONS:
    --adb <PATH>                  adb executable to use
    --root <DIR>                  Program root (locates adb and the bundled APK)
    --serial <SN>                 Pin a device serial (never falls back to another device)
    --package <PKG>               Package name (default: com.droidextend)
    --json                        Print only a JSON document on stdout
    --lang zh|en                  Message language (default: zh)
    --help, -h                    Show this help

SUBCOMMAND OPTIONS:
    --apk <PATH>                 APK for apk-version / apk-plan / apk-install / prepare
    --no-reinstall               apk-install / prepare: do not force a reinstall
    --no-launch                  prepare: do not launch the app
    --answer-update yes|no|timeout|unavailable
                                 prepare: answer to the update prompt (default: no; timeout is instant)
    --approve-on-timeout         prepare: treat a timed-out prompt as approval
    --remove-own                 reverse: only remove the owned ports 27183 / 27184
    --list                       reverse: only list current mappings

Exit codes: 0 success; 1 runtime/device error; 2 usage error.
In --json mode stdout holds only JSON; in human mode user text goes to stdout and diagnostics to stderr.
"#;

fn help_text(lang: Language) -> &'static str {
    if matches!(lang, Language::En) {
        HELP_EN
    } else {
        HELP_ZH
    }
}

fn help_output(lang: Language) -> CommandOutput {
    let text = help_text(lang);
    let json = json!({
        "ok": true,
        "help": text,
    });
    success_output(json, text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use dx_device::powershell::FakeScriptRunner;
    use dx_device::transport::{FakeReply, FakeTransport};

    static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

    struct DummyRunner;

    impl ScriptRunner for DummyRunner {
        fn run_script(
            &self,
            _script: &str,
            _timeout: Duration,
            _cancel: &CancelToken,
        ) -> dx_core::Result<String> {
            Err(dx_core::DxError::unsupported(
                "script runner is not used by this test",
            ))
        }
    }

    struct TestRoot {
        path: PathBuf,
    }

    impl TestRoot {
        fn new(tag: &str) -> Self {
            let id = NEXT_ROOT.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "dx-app-device-test-{}-{}-{}",
                std::process::id(),
                tag,
                id
            ));
            std::fs::create_dir_all(&path).expect("create temp root");
            Self { path }
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    struct Fixture {
        root: TestRoot,
        transport: Arc<FakeTransport>,
    }

    impl Fixture {
        fn new(tag: &str, replies: Vec<FakeReply>) -> Self {
            Self {
                root: TestRoot::new(tag),
                transport: Arc::new(FakeTransport::new(replies)),
            }
        }

        fn run(&self, tokens: &[&str]) -> CliRun {
            self.run_with_runner(tokens, Arc::new(DummyRunner))
        }

        fn run_with_runner(&self, tokens: &[&str], runner: Arc<dyn ScriptRunner>) -> CliRun {
            let os: Vec<OsString> = tokens.iter().map(OsString::from).collect();
            let deps = DeviceCliDeps {
                transport: Arc::clone(&self.transport) as Arc<dyn AdbTransport>,
                runner,
                root: self.root.path.clone(),
            };
            run_device_cli(&os, &deps)
        }
    }

    fn output(code: i32, text: &str) -> FakeReply {
        FakeReply::Output {
            code: Some(code),
            text: text.to_string(),
        }
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn write_stub_apk(root: &TestRoot) -> PathBuf {
        let dist = root.path.join("dist");
        std::fs::create_dir_all(&dist).expect("create dist dir");
        let path = dist.join("DroidExtend.apk");
        std::fs::write(&path, b"not an apk").expect("write stub apk");
        path
    }

    fn event_kinds(value: &Value) -> Vec<String> {
        value["events"]
            .as_array()
            .map(|events| {
                events
                    .iter()
                    .filter_map(|event| event["kind"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn parse_json(run: &CliRun) -> Value {
        dx_core::serde_json::from_str(&run.stdout).expect("stdout must be JSON")
    }

    const LISTING_ONE: &str =
        "List of devices attached\nABC123 device product:test model:Pixel_7 transport_id:1\n";

    #[test]
    fn help_exits_zero_in_both_languages() {
        let fixture = Fixture::new("help", vec![]);
        let zh = fixture.run(&["help"]);
        assert_eq!(zh.code, 0);
        assert!(zh.stdout.contains("用法:"), "stdout: {}", zh.stdout);
        assert!(zh.stderr.is_empty());

        let en = fixture.run(&["--help", "--lang", "en"]);
        assert_eq!(en.code, 0);
        assert!(en.stdout.contains("USAGE:"), "stdout: {}", en.stdout);
        assert!(en.stderr.is_empty());

        let json_run = fixture.run(&["help", "--json"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert!(
            value["help"].as_str().unwrap_or("").contains("device"),
            "help JSON: {value}"
        );
        assert!(fixture.transport.calls().is_empty());
    }

    #[test]
    fn usage_errors_exit_two() {
        let fixture = Fixture::new("usage", vec![]);
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (vec![], "missing subcommand"),
            (vec!["bogus"], "unknown subcommand"),
            (vec!["probe", "--nope"], "unknown option"),
            (vec!["probe", "--serial"], "requires a value"),
            (vec!["probe", "--lang", "fr"], "invalid --lang"),
            (
                vec!["prepare", "--answer-update", "maybe"],
                "invalid --answer-update",
            ),
            (
                vec!["reverse", "--remove-own", "--list"],
                "cannot be combined",
            ),
            (vec!["probe", "extra"], "unexpected argument"),
        ];
        for (tokens, needle) in cases {
            let run = fixture.run(&tokens);
            assert_eq!(run.code, 2, "tokens {tokens:?}");
            assert!(run.stdout.is_empty(), "tokens {tokens:?}");
            assert!(
                run.stderr.contains(needle),
                "tokens {tokens:?}: {}",
                run.stderr
            );
        }

        let json_run = fixture.run(&["--json"]);
        assert_eq!(json_run.code, 2);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert!(value["error"]
            .as_str()
            .unwrap_or("")
            .contains("missing subcommand"));
    }

    #[test]
    fn cli_prompt_answers_immediately() {
        let offer = UpdateOffer {
            installed_code: 1,
            installed_name: None,
            local_code: 2,
            local_name: Some("2.0".to_string()),
        };
        assert_eq!(CliPrompt::default().outcome(), PromptOutcome::No);
        for outcome in [
            PromptOutcome::Yes,
            PromptOutcome::No,
            PromptOutcome::TimedOut,
            PromptOutcome::Unavailable,
        ] {
            let mut prompt = CliPrompt::new(outcome);
            assert_eq!(prompt.confirm(&offer), outcome);
            assert_eq!(prompt.outcome(), outcome);
        }
    }

    #[test]
    fn adb_version_uses_injected_transport() {
        let fixture = Fixture::new(
            "adb-version",
            vec![output(
                0,
                "Android Debug Bridge version 1.0.41\nVersion 35.0.2-12147458\n",
            )],
        );
        let run = fixture.run(&["adb-version"]);
        assert_eq!(run.code, 0);
        assert_eq!(run.stdout, "1.0.41\n");
        assert!(run.stderr.is_empty());
        assert_eq!(
            fixture.transport.call_args(),
            vec![vec!["version".to_string()]]
        );

        let json_fixture = Fixture::new(
            "adb-version-json",
            vec![output(0, "Android Debug Bridge version 1.0.41\n")],
        );
        let json_run = json_fixture.run(&["adb-version", "--json"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["version"].as_str(), Some("1.0.41"));
    }

    #[test]
    fn adb_version_failure_reports_question_mark() {
        let fixture = Fixture::new(
            "adb-version-fail",
            vec![FakeReply::Io("spawn failed".into())],
        );
        let run = fixture.run(&["adb-version", "--adb", "C:/no/such/adb.exe"]);
        assert_eq!(run.code, 0);
        assert_eq!(run.stdout, "?\n");
        assert!(
            run.stderr.contains("adb not found"),
            "stderr: {}",
            run.stderr
        );

        let json_fixture = Fixture::new(
            "adb-version-fail-json",
            vec![FakeReply::Io("spawn failed".into())],
        );
        let json_run = json_fixture.run(&["adb-version", "--json", "--adb", "C:/no/such/adb.exe"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(value["version"].as_str(), Some("?"));
        assert!(value["error"]
            .as_str()
            .unwrap_or("")
            .contains("adb not found"));
    }

    #[test]
    fn devices_lists_labels_and_raw() {
        let fixture = Fixture::new("devices", vec![output(0, LISTING_ONE)]);
        let run = fixture.run(&["devices"]);
        assert_eq!(run.code, 0);
        assert!(run.stdout.starts_with("Pixel_7  [device]  ABC123\n"));
        assert!(run.stdout.contains("List of devices attached"));
        assert_eq!(
            fixture.transport.call_args(),
            vec![vec!["devices".to_string(), "-l".to_string()]]
        );

        let json_fixture = Fixture::new("devices-json", vec![output(0, LISTING_ONE)]);
        let json_run = json_fixture.run(&["devices", "--json"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["devices"][0]["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["devices"][0]["state"].as_str(), Some("device"));
        assert_eq!(
            value["devices"][0]["label"].as_str(),
            Some("Pixel_7  [device]  ABC123")
        );
        assert_eq!(
            value["devices"][0]["fields"]["model"].as_str(),
            Some("Pixel_7")
        );
    }

    #[test]
    fn devices_transport_error_exits_one_in_json_mode() {
        let fixture = Fixture::new("devices-fail", vec![FakeReply::Io("spawn failed".into())]);
        let run = fixture.run(&["devices", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert!(!value["user_message"].as_str().unwrap_or("").is_empty());
        assert!(value["error"]
            .as_str()
            .unwrap_or("")
            .contains("spawn failed"));
    }

    #[test]
    fn probe_ready_prints_label_and_exits_zero() {
        let fixture = Fixture::new("probe-ready", vec![output(0, LISTING_ONE)]);
        let run = fixture.run(&["probe"]);
        assert_eq!(run.code, 0);
        assert_eq!(run.stdout, "Pixel_7  [device]  ABC123\n");

        let json_fixture = Fixture::new("probe-ready-json", vec![output(0, LISTING_ONE)]);
        let json_run = json_fixture.run(&["probe", "--json"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["outcome"].as_str(), Some("ready"));
        assert_eq!(value["device"]["serial"].as_str(), Some("ABC123"));
        assert_eq!(
            json_fixture.transport.call_args(),
            vec![vec!["devices".to_string(), "-l".to_string()]]
        );
    }

    #[test]
    fn probe_honors_pinned_serial_and_never_falls_back() {
        let missing = Fixture::new("probe-pinned-missing", vec![output(0, LISTING_ONE)]);
        let run = missing.run(&["probe", "--serial", "deadbeef", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(value["serial"].as_str(), Some("deadbeef"));
        assert!(value["device"].is_null());
        assert!(!value["user_message"].as_str().unwrap_or("").is_empty());
        assert_eq!(
            missing.transport.call_args(),
            vec![vec!["devices".to_string(), "-l".to_string()]]
        );

        let found = Fixture::new(
            "probe-pinned-found",
            vec![output(0, LISTING_ONE), output(0, LISTING_ONE)],
        );
        let ok_run = found.run(&["probe", "--serial", "ABC123", "--json"]);
        assert_eq!(ok_run.code, 0);
        let ok_value = parse_json(&ok_run);
        assert_eq!(ok_value["ok"].as_bool(), Some(true));
        assert_eq!(ok_value["device"]["serial"].as_str(), Some("ABC123"));
    }

    #[test]
    fn probe_reports_no_device_unauthorized_and_adb_failure() {
        let no_device = Fixture::new("probe-none", vec![output(0, "List of devices attached\n")]);
        let run = no_device.run(&["probe"]);
        assert_eq!(run.code, 1);
        assert_eq!(
            run.stdout,
            format!("{}\n", no_device_on_cable().text(Language::Zh))
        );
        let en_run = no_device.run(&["probe", "--lang", "en"]);
        assert_eq!(
            en_run.stdout,
            format!("{}\n", no_device_on_cable().text(Language::En))
        );

        let unauthorized = Fixture::new(
            "probe-unauth",
            vec![output(0, "List of devices attached\nXYZ unauthorized\n")],
        );
        let run = unauthorized.run(&["probe", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(value["outcome"].as_str(), Some("unauthorized"));
        assert_eq!(
            value["user_message"].as_str(),
            Some(phone_not_authorized().text(Language::Zh))
        );

        let failed = Fixture::new("probe-fail", vec![FakeReply::Io("spawn failed".into())]);
        let run = failed.run(&["probe", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["outcome"].as_str(), Some("adb_failed"));
        assert!(value["error"]
            .as_str()
            .unwrap_or("")
            .contains("spawn failed"));
    }

    #[test]
    fn info_prints_phone_fields_and_huawei_hints() {
        let getprop = "[ro.product.manufacturer]: [Google]\n\
[ro.product.model]: [Pixel 7]\n\
[ro.build.version.release]: [14]\n\
[ro.build.version.sdk]: [34]\n";
        let fixture = Fixture::new("info", vec![output(0, LISTING_ONE), output(0, getprop)]);
        let run = fixture.run(&["info", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["phone_info"]["manufacturer"].as_str(), Some("Google"));
        assert_eq!(value["phone_info"]["model"].as_str(), Some("Pixel 7"));
        assert_eq!(
            value["describe"].as_str(),
            Some("Google Pixel 7 · Android 14 (API 34)")
        );
        assert_eq!(value["huawei"].as_bool(), Some(false));
        assert_eq!(value["hints"].as_array().map(Vec::len), Some(0));
        assert_eq!(
            fixture.transport.call_args()[1],
            vec![
                "-s".to_string(),
                "ABC123".to_string(),
                "shell".to_string(),
                "getprop".to_string()
            ]
        );

        let huawei_props = "[ro.product.manufacturer]: [HUAWEI]\n\
[ro.product.model]: [Mate 60]\n\
[ro.build.version.sdk]: [12]\n\
[hw_sc.build.platform.version]: [4.0.0]\n";
        let huawei = Fixture::new(
            "info-huawei",
            vec![output(0, LISTING_ONE), output(0, huawei_props)],
        );
        let run = huawei.run(&["info"]);
        assert_eq!(run.code, 0);
        assert!(run.stdout.contains("huawei: true"));
        assert!(run.stdout.contains("HarmonyOS"));
        assert!(!huawei_hints(Language::Zh).is_empty());
        for hint in huawei_hints(Language::Zh) {
            assert!(run.stdout.contains(hint.as_str()), "hint missing: {hint}");
        }
    }

    #[test]
    fn screen_reports_size_and_portrait_orientation() {
        let fixture = Fixture::new(
            "screen",
            vec![
                output(0, LISTING_ONE),
                output(0, "Physical size: 1080x2400\n"),
                output(0, "Physical size: 1080x2400\n"),
                output(0, "cur=1080x2400"),
            ],
        );
        let run = fixture.run(&["screen"]);
        assert_eq!(run.code, 0);
        assert_eq!(
            run.stdout,
            "serial: ABC123\ndisplay_info: Physical size: 1080x2400\nphysical_size: 1080x2400\nscreen_portrait: true\n"
        );

        let json_fixture = Fixture::new(
            "screen-json",
            vec![
                output(0, LISTING_ONE),
                output(0, "Physical size: 1080x2400\n"),
                output(0, "Physical size: 1080x2400\n"),
                output(0, "cur=1080x2400"),
            ],
        );
        let json_run = json_fixture.run(&["screen", "--json"]);
        assert_eq!(json_run.code, 0);
        let value = parse_json(&json_run);
        assert_eq!(value["physical_size"]["width"].as_u64(), Some(1080));
        assert_eq!(value["physical_size"]["height"].as_u64(), Some(2400));
        assert_eq!(value["screen_portrait"].as_bool(), Some(true));
    }

    #[test]
    fn pinned_serial_is_selected_and_unknown_serial_fails() {
        let fixture = Fixture::new("pinned-missing", vec![output(0, LISTING_ONE)]);
        let run = fixture.run(&["info", "--serial", "ZZZ", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(
            value["user_message"].as_str(),
            Some(dx_device::messages::serial_not_found("ZZZ").text(Language::Zh))
        );

        let ready = Fixture::new(
            "pinned-ready",
            vec![
                output(0, LISTING_ONE),
                output(0, "[ro.product.model]: [Pixel 7]\n"),
            ],
        );
        let run = ready.run(&["info", "--serial", "ABC123"]);
        assert_eq!(run.code, 0);
        assert!(run.stdout.contains("serial: ABC123"));
    }

    #[test]
    fn reverse_list_shows_ports_and_failure() {
        let fixture = Fixture::new(
            "reverse-list",
            vec![
                output(0, LISTING_ONE),
                output(
                    0,
                    "UsbFfs tcp:27183 tcp:27183\nUsbFfs tcp:27184 tcp:27184\n",
                ),
            ],
        );
        let run = fixture.run(&["reverse", "--list"]);
        assert_eq!(run.code, 0);
        assert!(run.stdout.contains("tcp:27183"), "stdout: {}", run.stdout);
        assert!(run.stdout.contains("tcp:27184"), "stdout: {}", run.stdout);
        assert_eq!(
            fixture.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "reverse", "--list"]),
            ]
        );

        let json_fixture = Fixture::new(
            "reverse-list-json",
            vec![
                output(0, LISTING_ONE),
                output(0, "UsbFfs tcp:27183 tcp:27183\n"),
            ],
        );
        let run = json_fixture.run(&["reverse", "--list", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["mode"].as_str(), Some("list"));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["code"].as_i64(), Some(0));
        assert!(value["list"].as_str().unwrap_or("").contains("tcp:27183"));

        let failed = Fixture::new(
            "reverse-list-fail",
            vec![output(0, LISTING_ONE), output(1, "")],
        );
        let run = failed.run(&["reverse", "--list", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert!(value["error"].as_str().unwrap_or("").contains("rc=Some(1)"));
    }

    #[test]
    fn reverse_ensure_emits_attempts_for_both_channels() {
        let human = Fixture::new(
            "reverse-ensure-human",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, "tcp:27183 tcp:27183\n"),
                output(0, ""),
                output(0, "tcp:27184 tcp:27184\n"),
            ],
        );
        let run = human.run(&["reverse"]);
        assert_eq!(run.code, 0);
        assert!(
            run.stdout
                .contains("adb reverse tcp:27183 -> tcp:27183  (rc=0)"),
            "stdout: {}",
            run.stdout
        );
        assert!(
            run.stdout
                .contains("adb reverse tcp:27184 -> tcp:27184  (rc=0)"),
            "stdout: {}",
            run.stdout
        );

        let json_fixture = Fixture::new(
            "reverse-ensure-json",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, "tcp:27183 tcp:27183\n"),
                output(0, ""),
                output(0, "tcp:27184 tcp:27184\n"),
            ],
        );
        let run = json_fixture.run(&["reverse", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["mode"].as_str(), Some("ensure"));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["report"]["all_ok"].as_bool(), Some(true));
        let attempts = value["report"]["attempts"]
            .as_array()
            .expect("attempts array");
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0]["remote"].as_u64(), Some(27183));
        assert_eq!(attempts[0]["add_code"].as_i64(), Some(0));
        assert_eq!(attempts[1]["remote"].as_u64(), Some(27184));
        assert_eq!(
            event_kinds(&value),
            vec!["reverse_attempt".to_string(), "reverse_attempt".to_string()]
        );
        assert_eq!(
            json_fixture.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "tcp:27183", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27184"]),
                args(&["-s", "ABC123", "reverse", "tcp:27184", "tcp:27184"]),
            ]
        );
    }

    #[test]
    fn reverse_remove_own_removes_configured_ports() {
        let fixture = Fixture::new(
            "reverse-remove-own",
            vec![output(0, LISTING_ONE), output(0, ""), output(0, "")],
        );
        let run = fixture.run(&["reverse", "--remove-own", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["mode"].as_str(), Some("remove_own"));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["ports"], json!([27183, 27184]));
        assert_eq!(value["events"].as_array().map(Vec::len), Some(0));
        assert_eq!(
            fixture.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27184"]),
            ]
        );
    }

    #[test]
    fn apk_version_missing_and_invalid_apk() {
        let missing = Fixture::new("apk-version-missing", vec![]);
        let run = missing.run(&["apk-version"]);
        assert_eq!(run.code, 1);
        assert_eq!(run.stdout, "unknown\n");
        assert!(
            run.stderr.contains("APK file not found"),
            "stderr: {}",
            run.stderr
        );
        let json_run = missing.run(&["apk-version", "--json"]);
        assert_eq!(json_run.code, 1);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert!(value["version_code"].is_null());
        assert!(value["version_name"].is_null());
        assert_eq!(value["error"].as_str(), Some("APK file not found"));
        assert!(missing.transport.calls().is_empty());

        let invalid = Fixture::new("apk-version-invalid", vec![]);
        let apk = write_stub_apk(&invalid.root);
        let human = invalid.run(&["apk-version"]);
        assert_eq!(human.code, 1);
        assert!(
            human.stdout.contains("unknown: "),
            "stdout: {}",
            human.stdout
        );
        let json_run = invalid.run(&["apk-version", "--json"]);
        assert_eq!(json_run.code, 1);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(value["error"].as_str(), Some("unknown APK version"));
        assert_eq!(value["path"].as_str(), Some(apk.to_string_lossy().as_ref()));
        assert!(invalid.transport.calls().is_empty());
    }

    #[test]
    fn apk_plan_reports_no_apk_file_and_unknown_installed_version() {
        let no_apk = Fixture::new(
            "apk-plan-no-apk",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, LISTING_ONE),
                output(0, ""),
            ],
        );
        let run = no_apk.run(&["apk-plan", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["decision"]["kind"].as_str(), Some("no_apk_file"));
        assert!(value["local"].is_null());
        assert!(value["installed"].is_null());
        assert_eq!(
            no_apk.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "shell", "pm", "path", "com.droidextend"]),
            ]
        );
        let human = no_apk.run(&["apk-plan"]);
        assert_eq!(human.code, 0);
        assert!(
            human.stdout.contains("decision: no_apk_file"),
            "stdout: {}",
            human.stdout
        );

        let known = Fixture::new(
            "apk-plan-unknown",
            vec![
                output(0, LISTING_ONE),
                output(0, "package:/data/app/base.apk\n"),
                output(
                    0,
                    "    versionCode=5 minSdk=24 targetSdk=33\n    versionName=1.0\n",
                ),
            ],
        );
        write_stub_apk(&known.root);
        let run = known.run(&["apk-plan", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["decision"]["kind"].as_str(), Some("unknown_version"));
        assert_eq!(value["installed"]["code"].as_u64(), Some(5));
        assert_eq!(value["installed"]["name"].as_str(), Some("1.0"));
        assert!(value["local"]["code"].is_null());
        assert!(!value["suggestion"].as_str().unwrap_or("").is_empty());
        assert_eq!(
            known.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "shell", "pm", "path", "com.droidextend"]),
                args(&[
                    "-s",
                    "ABC123",
                    "shell",
                    "dumpsys",
                    "package",
                    "com.droidextend"
                ]),
            ]
        );
    }

    #[test]
    fn apk_install_missing_success_and_failure() {
        let missing = Fixture::new(
            "apk-install-missing",
            vec![
                output(0, LISTING_ONE),
                output(0, LISTING_ONE),
                output(0, LISTING_ONE),
            ],
        );
        let human = missing.run(&["apk-install"]);
        assert_eq!(human.code, 1);
        assert!(
            human.stdout.contains("DroidExtend.apk"),
            "stdout: {}",
            human.stdout
        );
        let json_run = missing.run(&["apk-install", "--json"]);
        assert_eq!(json_run.code, 1);
        let value = parse_json(&json_run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert_eq!(value["error"].as_str(), Some("APK file not found"));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(missing.transport.call_args().len(), 2);

        let ok = Fixture::new(
            "apk-install-ok",
            vec![
                output(0, LISTING_ONE),
                output(0, "Performing Streamed Install\nSuccess\n"),
            ],
        );
        let apk = write_stub_apk(&ok.root);
        let run = ok.run(&["apk-install", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["package"].as_str(), Some("com.droidextend"));
        assert_eq!(value["reinstall"].as_bool(), Some(true));
        assert_eq!(value["last_line"].as_str(), Some("Success"));
        assert_eq!(value["used_incompatible_fallback"].as_bool(), Some(false));
        assert!(value["hint"].is_null());
        assert_eq!(event_kinds(&value), vec!["install_result".to_string()]);
        assert_eq!(
            ok.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&[
                    "-s",
                    "ABC123",
                    "install",
                    "-r",
                    apk.to_string_lossy().as_ref()
                ]),
            ]
        );

        let failed = Fixture::new(
            "apk-install-fail",
            vec![
                output(0, LISTING_ONE),
                output(
                    1,
                    "Performing Streamed Install\nFailure [INSTALL_FAILED_USER_RESTRICTED]\n",
                ),
            ],
        );
        write_stub_apk(&failed.root);
        let run = failed.run(&["apk-install", "--json"]);
        assert_eq!(run.code, 1);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(false));
        assert!(!value["hint"].as_str().unwrap_or("").is_empty());
        assert!(value["user_message"]
            .as_str()
            .unwrap_or("")
            .contains("APK 安装失败"));
        assert_eq!(
            event_kinds(&value),
            vec!["install_result".to_string(), "install_hint".to_string()]
        );
        assert_eq!(
            value["last_line"].as_str(),
            Some("Failure [INSTALL_FAILED_USER_RESTRICTED]")
        );
    }

    #[test]
    fn prepare_without_apk_still_launches_app() {
        let fixture = Fixture::new(
            "prepare-launch",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, "tcp:27183 tcp:27183\n"),
                output(0, ""),
                output(0, "tcp:27184 tcp:27184\n"),
                output(0, ""),
                output(
                    0,
                    "Starting: Intent { cmp=com.droidextend/.MainActivity }\n",
                ),
            ],
        );
        let run = fixture.run(&["prepare", "--json"]);
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["serial"].as_str(), Some("ABC123"));
        assert_eq!(value["reverse"]["all_ok"].as_bool(), Some(true));
        assert_eq!(value["apk"]["outcome"].as_str(), Some("no_apk_file"));
        assert_eq!(value["launch"]["launched"].as_bool(), Some(true));
        assert_eq!(value["launch"]["start_code"].as_i64(), Some(0));
        assert_eq!(
            event_kinds(&value),
            vec![
                "reverse_attempt".to_string(),
                "reverse_attempt".to_string(),
                "apk_file_missing".to_string(),
                "app_force_stop".to_string(),
                "app_launched".to_string(),
            ]
        );
        assert_eq!(
            fixture.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "tcp:27183", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27184"]),
                args(&["-s", "ABC123", "reverse", "tcp:27184", "tcp:27184"]),
                args(&[
                    "-s",
                    "ABC123",
                    "shell",
                    "am",
                    "force-stop",
                    "com.droidextend"
                ]),
                args(&[
                    "-s",
                    "ABC123",
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.droidextend/.MainActivity",
                    "--es",
                    "dd_link",
                    "usb"
                ]),
            ]
        );
    }

    #[test]
    fn prepare_no_launch_skips_force_stop_and_start() {
        let fixture = Fixture::new(
            "prepare-no-launch",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, "tcp:27183 tcp:27183\n"),
                output(0, ""),
                output(0, "tcp:27184 tcp:27184\n"),
            ],
        );
        let run = fixture.run(&["prepare", "--no-launch", "--json"]);
        assert_eq!(run.code, 0);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert!(value["launch"].is_null());
        assert_eq!(value["apk"]["outcome"].as_str(), Some("no_apk_file"));
        assert_eq!(
            event_kinds(&value),
            vec![
                "reverse_attempt".to_string(),
                "reverse_attempt".to_string(),
                "apk_file_missing".to_string(),
            ]
        );
        assert_eq!(fixture.transport.call_args().len(), 5);
    }

    #[test]
    fn prepare_installs_missing_apk_then_launches() {
        let fixture = Fixture::new(
            "prepare-install",
            vec![
                output(0, LISTING_ONE),
                output(0, ""),
                output(0, "tcp:27183 tcp:27183\n"),
                output(0, ""),
                output(0, "tcp:27184 tcp:27184\n"),
                output(0, ""),
                output(0, "Performing Streamed Install\nSuccess\n"),
                output(0, ""),
                output(
                    0,
                    "Starting: Intent { cmp=com.example.app/.MainActivity }\n",
                ),
            ],
        );
        let apk = write_stub_apk(&fixture.root);
        let run = fixture.run(&["prepare", "--package", "com.example.app", "--json"]);
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        assert_eq!(value["apk"]["outcome"].as_str(), Some("installed"));
        assert_eq!(value["apk"]["reinstall"].as_bool(), Some(false));
        assert_eq!(
            value["apk"]["apk_path"].as_str(),
            Some(apk.to_string_lossy().as_ref())
        );
        assert_eq!(value["launch"]["launched"].as_bool(), Some(true));
        assert_eq!(
            event_kinds(&value),
            vec![
                "reverse_attempt".to_string(),
                "reverse_attempt".to_string(),
                "apk_installing_missing".to_string(),
                "install_result".to_string(),
                "app_force_stop".to_string(),
                "app_launched".to_string(),
            ]
        );
        assert_eq!(
            fixture.transport.call_args(),
            vec![
                args(&["devices", "-l"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "tcp:27183", "tcp:27183"]),
                args(&["-s", "ABC123", "reverse", "--remove", "tcp:27184"]),
                args(&["-s", "ABC123", "reverse", "tcp:27184", "tcp:27184"]),
                args(&["-s", "ABC123", "shell", "pm", "path", "com.example.app"]),
                args(&["-s", "ABC123", "install", apk.to_string_lossy().as_ref()]),
                args(&[
                    "-s",
                    "ABC123",
                    "shell",
                    "am",
                    "force-stop",
                    "com.example.app"
                ]),
                args(&[
                    "-s",
                    "ABC123",
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.example.app/.MainActivity",
                    "--es",
                    "dd_link",
                    "usb"
                ]),
            ]
        );
    }

    #[test]
    fn diagnose_uses_injected_runner_and_prints_all_lines() {
        let fixture = Fixture::new("diagnose", vec![]);
        let adb_path = fixture.root.path.join("no-such-adb.exe");
        let adb_arg = adb_path.to_string_lossy().into_owned();
        let tokens = ["diagnose", "--adb", adb_arg.as_str(), "--json"];

        let runner = Arc::new(FakeScriptRunner::new(vec![String::new(); 5]));
        let run = fixture.run_with_runner(&tokens, Arc::clone(&runner) as Arc<dyn ScriptRunner>);
        assert_eq!(run.code, 0, "stderr: {}", run.stderr);
        assert!(run.stderr.is_empty());
        let value = parse_json(&run);
        assert_eq!(value["ok"].as_bool(), Some(true));
        let lines = value["lines"].as_array().expect("lines array");
        assert!(!lines.is_empty());
        let texts: Vec<&str> = lines
            .iter()
            .filter_map(|line| line["text"].as_str())
            .collect();
        assert_eq!(texts.first().copied(), Some("—— 连接诊断 ——"));
        assert_eq!(texts.last().copied(), Some("—— 诊断结束 ——"));
        assert!(texts.iter().any(|text| text.contains("adb 不可用")));
        assert!(texts.iter().any(|text| text.contains("没有检测到手机")));
        assert!(texts.iter().any(|text| text.contains("端口 27183")));
        assert!(texts.iter().any(|text| text.contains("端口 27184")));
        assert!(texts
            .iter()
            .any(|text| text.contains("端口 27185（UDP 发现）")));
        assert_eq!(value["rendered"].as_str(), Some(texts.join("\n").as_str()));
        let levels: Vec<&str> = lines
            .iter()
            .filter_map(|line| line["level"].as_str())
            .collect();
        assert!(levels
            .iter()
            .all(|level| *level == "info" || *level == "error"));
        assert!(levels.contains(&"error"));
        assert_eq!(runner.calls().len(), 5);
        assert!(runner.calls()[4].contains("Get-NetUDPEndpoint"));
        assert!(fixture.transport.calls().is_empty());

        let human_runner = Arc::new(FakeScriptRunner::new(vec![String::new(); 5]));
        let human_tokens = ["diagnose", "--adb", adb_arg.as_str()];
        let human = fixture.run_with_runner(
            &human_tokens,
            Arc::clone(&human_runner) as Arc<dyn ScriptRunner>,
        );
        assert_eq!(human.code, 0);
        assert!(human.stdout.contains("—— 连接诊断 ——"));
        assert!(human.stdout.contains("—— 诊断结束 ——"));
        assert!(human.stdout.contains("端口 27183"));
        assert!(human.stdout.contains("端口 27185（UDP 发现）"));
        assert_eq!(human_runner.calls().len(), 5);
    }
}
