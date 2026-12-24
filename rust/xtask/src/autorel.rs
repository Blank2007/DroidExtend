//! Automated beta prerelease driver (stage 11).
//!
//! Port of `tools/auto_release.py`: bump to a beta version, run the static
//! gates and product builds, publish through `release::perform_release`, and
//! verify the published release through the GitHub API.

use std::env;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::release::{self, CliError, LocalAsset, ReleaseCtx};

const GATE_TIMEOUT: Duration = Duration::from_secs(2400);
const RUN_OUTPUT_TAIL: usize = 4000;

// ------------------------------------------------------------------- versions

/// Maps `X.Y.Z-beta.N` to `X.Y.Z-beta.(N+1)`.
pub(crate) fn next_beta_version(version: &str) -> Result<String, String> {
    let not_beta = || format!("not a beta version: '{version}'");
    let (core, rest) = version.split_once("-beta.").ok_or_else(not_beta)?;
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return Err(not_beta());
    }
    let mut parts = core.split('.');
    let major = parts.next().filter(|p| !p.is_empty());
    let minor = parts.next().filter(|p| !p.is_empty());
    let patch = parts.next().filter(|p| !p.is_empty());
    let (Some(major), Some(minor), Some(patch)) = (major, minor, patch) else {
        return Err(not_beta());
    };
    if parts.next().is_some()
        || !major.chars().all(|c| c.is_ascii_digit())
        || !minor.chars().all(|c| c.is_ascii_digit())
        || !patch.chars().all(|c| c.is_ascii_digit())
    {
        return Err(not_beta());
    }
    let number: u64 = rest.parse().map_err(|_| not_beta())?;
    let next = number
        .checked_add(1)
        .ok_or_else(|| format!("beta number overflow: '{version}'"))?;
    Ok(format!("{core}-beta.{next}"))
}

// ----------------------------------------------------------------------- CLI

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct AutoReleaseArgs {
    pub(crate) version: Option<String>,
    pub(crate) next: bool,
    pub(crate) notes: Option<String>,
    pub(crate) assets: Vec<String>,
    pub(crate) branch: String,
    pub(crate) no_bump: bool,
    pub(crate) no_build: bool,
    pub(crate) skip_gates: bool,
    pub(crate) summary: Option<String>,
    pub(crate) dry_run: bool,
    pub(crate) help: bool,
}

fn usage() -> &'static str {
    "USAGE: xtask auto-release [VERSION | --next] --notes FILE [--asset PATH ...]\n       [--branch BRANCH] [--no-bump] [--no-build] [--skip-gates]\n       [--summary PATH] [--dry-run]"
}

fn option_value(
    args: &[String],
    index: &mut usize,
    name: &str,
    inline: Option<&str>,
) -> Result<String, String> {
    if let Some(value) = inline {
        *index += 1;
        if value.is_empty() {
            return Err(format!("选项 {name} 缺少参数"));
        }
        return Ok(value.to_string());
    }
    match args.get(*index + 1) {
        Some(value) if !value.starts_with("--") => {
            *index += 2;
            Ok(value.clone())
        }
        _ => Err(format!("选项 {name} 缺少参数")),
    }
}

pub(crate) fn parse_auto_release_args(args: &[String]) -> Result<AutoReleaseArgs, String> {
    let mut parsed = AutoReleaseArgs {
        branch: "rust-rewrite".to_string(),
        ..AutoReleaseArgs::default()
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg, None),
        };
        match flag {
            "-h" | "--help" => {
                parsed.help = true;
                index += 1;
            }
            "--next" => {
                if inline.is_some() {
                    return Err("选项 --next 不接受参数".to_string());
                }
                parsed.next = true;
                index += 1;
            }
            "--no-bump" => {
                if inline.is_some() {
                    return Err("选项 --no-bump 不接受参数".to_string());
                }
                parsed.no_bump = true;
                index += 1;
            }
            "--no-build" => {
                if inline.is_some() {
                    return Err("选项 --no-build 不接受参数".to_string());
                }
                parsed.no_build = true;
                index += 1;
            }
            "--skip-gates" => {
                if inline.is_some() {
                    return Err("选项 --skip-gates 不接受参数".to_string());
                }
                parsed.skip_gates = true;
                index += 1;
            }
            "--dry-run" => {
                if inline.is_some() {
                    return Err("选项 --dry-run 不接受参数".to_string());
                }
                parsed.dry_run = true;
                index += 1;
            }
            "--notes" => {
                parsed.notes = Some(option_value(args, &mut index, flag, inline)?);
            }
            "--asset" => {
                parsed
                    .assets
                    .push(option_value(args, &mut index, flag, inline)?);
            }
            "--branch" => {
                parsed.branch = option_value(args, &mut index, flag, inline)?;
            }
            "--summary" => {
                parsed.summary = Some(option_value(args, &mut index, flag, inline)?);
            }
            other if other.starts_with('-') => {
                return Err(format!("未知选项 '{other}'"));
            }
            positional => {
                if parsed.version.is_some() {
                    return Err(format!("unexpected extra argument '{positional}'"));
                }
                parsed.version = Some(positional.to_string());
                index += 1;
            }
        }
    }
    if !parsed.help && parsed.notes.is_none() {
        return Err("缺少必填参数 --notes FILE".to_string());
    }
    Ok(parsed)
}

// --------------------------------------------------------------------- gates

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GateStep {
    Cargo {
        label: &'static str,
        args: &'static [&'static str],
    },
    BuildProducts,
    VerifyProducts,
}

impl GateStep {
    #[cfg(test)]
    fn label(&self) -> &'static str {
        match self {
            GateStep::Cargo { label, .. } => label,
            GateStep::BuildProducts => "build products",
            GateStep::VerifyProducts => "verify products",
        }
    }
}

const FMT_ARGS: &[&str] = &["fmt", "--all", "--", "--check"];
const CLIPPY_ARGS: &[&str] = &[
    "clippy",
    "--workspace",
    "--all-targets",
    "--offline",
    "--",
    "-D",
    "warnings",
];
const TEST_ARGS: &[&str] = &["test", "--workspace", "--all-targets", "--offline"];
const CHECK_ARGS: &[&str] = &["run", "-q", "-p", "xtask", "--offline", "--", "check"];

/// Gate order. In build mode the three products are built *before* `cargo
/// test`, because the APK contract tests read `dist/DroidExtend.apk` and fail
/// against a stale APK after a version bump. In `--no-build` mode the products
/// are verified first, then the static gates run.
pub(crate) fn gate_plan(no_build: bool) -> Vec<GateStep> {
    let static_gates = || {
        vec![
            GateStep::Cargo {
                label: "cargo fmt --check",
                args: FMT_ARGS,
            },
            GateStep::Cargo {
                label: "cargo clippy -D warnings",
                args: CLIPPY_ARGS,
            },
        ]
    };
    let after_build = || {
        vec![
            GateStep::Cargo {
                label: "cargo test --workspace --all-targets",
                args: TEST_ARGS,
            },
            GateStep::Cargo {
                label: "cargo xtask check",
                args: CHECK_ARGS,
            },
        ]
    };
    if no_build {
        let mut steps = vec![GateStep::VerifyProducts];
        steps.extend(static_gates());
        steps.extend(after_build());
        steps
    } else {
        let mut steps = static_gates();
        steps.push(GateStep::BuildProducts);
        steps.extend(after_build());
        steps.push(GateStep::VerifyProducts);
        steps
    }
}

/// Step used when `--skip-gates` is passed: only build or only verify.
pub(crate) fn skip_gates_step(no_build: bool) -> GateStep {
    if no_build {
        GateStep::VerifyProducts
    } else {
        GateStep::BuildProducts
    }
}

fn cargo_command(root: &Path, cargo: &str, args: &[&str]) -> Result<Command, String> {
    let tmp = crate::check_tmp_dir(root);
    fs::create_dir_all(&tmp).map_err(|err| format!("cannot create {}: {err}", tmp.display()))?;
    let mut command = Command::new(cargo);
    command.args(args).current_dir(root.join("rust"));
    let path_var = env::var("PATH").unwrap_or_default();
    let new_path = match Path::new(cargo).parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            format!("{};{}", dir.display(), path_var)
        }
        _ => path_var,
    };
    command
        .env("PATH", new_path)
        .env("TEMP", &tmp)
        .env("TMP", &tmp);
    Ok(command)
}

struct Captured {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run_captured(command: &mut Command, timeout: Duration) -> Result<Captured, String> {
    let mut child = command
        .spawn()
        .map_err(|err| format!("cannot spawn command: {err}"))?;
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "child stdout pipe unavailable".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "child stderr pipe unavailable".to_string())?;
    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(format!("cannot wait for command: {err}")),
        }
    };
    let stdout = stdout_thread
        .join()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let stderr = stderr_thread
        .join()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let Some(status) = status else {
        return Err(format!("timed out after {}s", timeout.as_secs()));
    };
    Ok(Captured {
        code: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}

fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    text.chars().skip(count - max).collect()
}

fn print_success_tail(stdout: &str, stderr: &str) {
    let combined = format!("{stdout}{stderr}");
    let lines: Vec<&str> = combined
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(3);
    for line in &lines[start..] {
        println!("    {line}");
    }
}

fn run_cargo_step(root: &Path, label: &str, args: &[&str]) -> Result<(), String> {
    println!("==> {label}");
    let cargo = crate::cargo_binary();
    let mut command = cargo_command(root, &cargo, args)?;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let captured =
        run_captured(&mut command, GATE_TIMEOUT).map_err(|err| format!("{label} failed: {err}"))?;
    if captured.code != 0 {
        eprint!("{}", tail_chars(&captured.stdout, RUN_OUTPUT_TAIL));
        eprint!("{}", tail_chars(&captured.stderr, RUN_OUTPUT_TAIL));
        return Err(format!("{label} failed (exit {})", captured.code));
    }
    print_success_tail(&captured.stdout, &captured.stderr);
    Ok(())
}

fn build_products(root: &Path) -> Result<(), String> {
    println!("==> building APK, UI exe, Engine exe and installer");
    crate::build::build_targets(root, &["all"])
}

/// Checks that the installer, APK and both Rust binaries for *version* exist.
fn verify_products(root: &Path, version: &str) -> Result<(), String> {
    let setup = root.join(format!("dist/DroidExtend-Setup-{version}.exe"));
    if !setup.is_file() {
        return Err(format!(
            "missing installer: {} (run without --no-build)",
            setup.display()
        ));
    }
    let apk = root.join("dist/DroidExtend.apk");
    if !apk.is_file() {
        return Err(format!(
            "missing APK: {} (run without --no-build)",
            apk.display()
        ));
    }
    let dxapp = root.join(format!("dist/dx-app-{version}.exe"));
    if !dxapp.is_file() {
        return Err(format!(
            "missing {} (run without --no-build)",
            dxapp.display()
        ));
    }
    let engine = root.join(format!("dist/dx-engine-{version}.exe"));
    if !engine.is_file() {
        return Err(format!(
            "missing {} (run without --no-build)",
            engine.display()
        ));
    }
    Ok(())
}

fn run_gate_step(root: &Path, step: &GateStep, version: &str) -> Result<(), String> {
    match step {
        GateStep::Cargo { label, args } => run_cargo_step(root, label, args),
        GateStep::BuildProducts => build_products(root),
        GateStep::VerifyProducts => verify_products(root, version),
    }
}

fn run_gates(root: &Path, no_build: bool, version: &str) -> Result<(), String> {
    for step in gate_plan(no_build) {
        run_gate_step(root, &step, version)?;
    }
    Ok(())
}

// ------------------------------------------------------------ asset planning

pub(crate) struct AssetPlan {
    pub(crate) assets: Vec<PathBuf>,
    pub(crate) extra_assets: Vec<PathBuf>,
    pub(crate) included_dxapp: Option<String>,
    pub(crate) included_engine: Option<String>,
}

/// Setup exe + APK + extra `--asset` paths + `dist/dx-app-<version>.exe` and
/// `dist/dx-engine-<version>.exe` when present. The generated Rust binaries
/// are appended to `extra_assets` so the release pipeline uploads them too.
pub(crate) fn plan_assets(root: &Path, target: &str, raw_assets: &[String]) -> AssetPlan {
    let mut extra_assets: Vec<PathBuf> = raw_assets
        .iter()
        .map(|raw| release::resolve_input_path(root, raw))
        .collect();
    let setup = root.join(format!("dist/DroidExtend-Setup-{target}.exe"));
    let apk = root.join("dist/DroidExtend.apk");
    let mut included_dxapp = None;
    let mut included_engine = None;
    for (file_name, slot) in [
        (format!("dx-app-{target}.exe"), &mut included_dxapp),
        (format!("dx-engine-{target}.exe"), &mut included_engine),
    ] {
        let path = root.join("dist").join(&file_name);
        let same_name = extra_assets.iter().any(|existing| {
            existing.file_name().and_then(|name| name.to_str()) == Some(file_name.as_str())
        });
        if path.is_file() && !same_name {
            extra_assets.push(path);
            *slot = Some(file_name);
        }
    }
    let mut assets = vec![setup, apk];
    assets.extend(extra_assets.iter().cloned());
    AssetPlan {
        assets,
        extra_assets,
        included_dxapp,
        included_engine,
    }
}

// ------------------------------------------------------------------- release

fn api_detail(ctx: &ReleaseCtx, body: &serde_json::Value) -> String {
    let text = body.to_string();
    ctx.redact(&text)
}

/// Validates the JSON returned by `GET /releases/tags/<tag>` and
/// `GET /releases/latest` (status 200 body, or `None` when absent) against the
/// local assets; returns the summary payload without `version`/`checked_at`.
pub(crate) fn validate_release_json(
    version: &str,
    assets: &[LocalAsset],
    release_body: &serde_json::Value,
    latest_body: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let tag = format!("v{version}");
    let prerelease = release_body
        .get("prerelease")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if !prerelease {
        return Err(format!("release {tag} is not a prerelease"));
    }
    let body = release_body
        .get("body")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let lines: Vec<&str> = body.lines().take(release::BETA_WARNING_LINES).collect();
    let expected = vec![release::BETA_WARNING; release::BETA_WARNING_LINES];
    if lines != expected {
        return Err(format!(
            "release body does not start with {} beta warning lines",
            release::BETA_WARNING_LINES
        ));
    }
    let mut remote: Vec<(String, Option<u64>)> = Vec::new();
    if let Some(items) = release_body
        .get("assets")
        .and_then(serde_json::Value::as_array)
    {
        for item in items {
            if let Some(name) = item.get("name").and_then(serde_json::Value::as_str) {
                remote.push((
                    name.to_string(),
                    item.get("size").and_then(serde_json::Value::as_u64),
                ));
            }
        }
    }
    let mut checked: Vec<serde_json::Value> = Vec::new();
    for asset in assets {
        let Some((_, remote_size)) = remote.iter().find(|(name, _)| *name == asset.name) else {
            return Err(format!("asset missing on release: {}", asset.name));
        };
        if *remote_size != Some(asset.size) {
            let size_text = remote_size.map_or_else(|| "None".to_string(), |size| size.to_string());
            return Err(format!(
                "asset size mismatch for {}: {} != {}",
                asset.name, size_text, asset.size
            ));
        }
        if !body.contains(&asset.sha256) {
            return Err(format!(
                "checksum for {} missing from release body",
                asset.name
            ));
        }
        checked.push(serde_json::json!({
            "name": asset.name,
            "size": asset.size,
            "sha256": asset.sha256,
        }));
    }
    let latest = latest_body
        .and_then(|body| body.get("tag_name"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    if latest.as_deref() == Some(tag.as_str()) {
        return Err(format!(
            "releases/latest must not point at prerelease {tag}"
        ));
    }
    let url = release_body
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let target_commitish = release_body
        .get("target_commitish")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    Ok(serde_json::json!({
        "url": url,
        "tag": tag,
        "prerelease": true,
        "warning_lines": release::BETA_WARNING_LINES,
        "assets": checked,
        "latest": latest,
        "target_commitish": target_commitish,
    }))
}

fn verify_release_api(
    ctx: &ReleaseCtx,
    version: &str,
    assets: &[LocalAsset],
) -> Result<serde_json::Value, String> {
    let tag = format!("v{version}");
    let url = format!(
        "{}/releases/tags/{}",
        release::API,
        release::percent_encode(&tag)
    );
    let response = ctx.api("GET", &url, None);
    if response.status != 200 {
        return Err(format!(
            "release {tag} not found (HTTP {}): {}",
            response.status,
            api_detail(ctx, &response.body)
        ));
    }
    let latest = ctx.api("GET", &format!("{}/releases/latest", release::API), None);
    let latest_body = if latest.status == 200 {
        Some(&latest.body)
    } else {
        None
    };
    validate_release_json(version, assets, &response.body, latest_body)
}

// ------------------------------------------------------------------- summary

/// Recursively rebuilds JSON objects with sorted keys so the summary stays
/// `sort_keys=True` even if `serde_json`'s `preserve_order` feature is on.
fn sort_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = serde_json::Map::new();
            for key in keys {
                out.insert(key.clone(), sort_json(&map[key]));
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sort_json).collect())
        }
        other => other.clone(),
    }
}

/// Produces the final summary object (`version` and `checked_at` added).
pub(crate) fn summary_value(
    base: &serde_json::Value,
    version: &str,
    checked_at: &str,
) -> serde_json::Value {
    let mut out = match sort_json(base) {
        serde_json::Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    out.insert(
        "version".to_string(),
        serde_json::Value::String(version.to_string()),
    );
    out.insert(
        "checked_at".to_string(),
        serde_json::Value::String(checked_at.to_string()),
    );
    serde_json::Value::Object(out)
}

/// Serialises the summary with 2-space indentation, sorted keys, raw UTF-8
/// (no \uXXXX escaping) and a trailing newline, matching Python's
/// `json.dump(..., indent=2, ensure_ascii=False, sort_keys=True) + "\\n"`.
pub(crate) fn render_summary(
    base: &serde_json::Value,
    version: &str,
    checked_at: &str,
) -> Result<String, String> {
    let value = summary_value(base, version, checked_at);
    let sorted = sort_json(&value);
    let pretty = serde_json::to_string_pretty(&sorted)
        .map_err(|err| format!("cannot serialize auto-release summary: {err}"))?;
    Ok(format!("{pretty}\n"))
}

// ------------------------------------------------------------------ UTC time

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// Formats Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (UTC).
///
/// Note: Python's `auto_release.py` wrote
/// `datetime.now().astimezone().isoformat(timespec="seconds")` (local time with
/// an offset, e.g. `+08:00`). The Rust port is dependency-free and always
/// emits UTC with the `Z` suffix.
pub(crate) fn format_utc_timestamp(epoch_seconds: u64) -> String {
    let days = (epoch_seconds / 86_400) as i64;
    let rem = epoch_seconds % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn now_utc_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    format_utc_timestamp(seconds)
}

// --------------------------------------------------------------- orchestration

fn resolve_summary_path(root: &Path, raw: Option<&str>, target: &str) -> PathBuf {
    match raw {
        Some(raw) => {
            let path = Path::new(raw);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                root.join(path)
            }
        }
        None => root.join(format!("dist/auto-release-{target}.json")),
    }
}

pub(crate) fn execute_auto_release_at(root: &Path, args: &AutoReleaseArgs) -> Result<u8, CliError> {
    if args.help {
        println!("{}", usage());
        return Ok(0);
    }
    if args.version.is_some() && args.next {
        return Err(CliError::Usage(
            "pass either a version or --next, not both".to_string(),
        ));
    }
    let current = release::read_workspace_version(root).map_err(CliError::Runtime)?;
    let target = if args.next {
        next_beta_version(&current).map_err(CliError::Runtime)?
    } else if let Some(raw) = &args.version {
        release::normalize_version_input(raw).map_err(CliError::Usage)?
    } else {
        current.clone()
    };
    if !release::is_beta_release(&target, false) {
        return Err(CliError::Runtime(format!(
            "xtask auto-release only handles beta versions; use xtask release for stable releases: {target}"
        )));
    }
    let target_changed = target != current;
    if target_changed && args.no_bump {
        return Err(CliError::Runtime(format!(
            "current version is {current}, target is {target}, but --no-bump was given"
        )));
    }

    let notes_raw = args.notes.as_deref().unwrap_or_default();
    let notes_path = release::resolve_input_path(root, notes_raw);
    let notes_exists = notes_path.is_file();
    if !args.dry_run && !notes_exists {
        return Err(CliError::Runtime(format!(
            "notes file not found: {}",
            notes_path.display()
        )));
    }

    if target_changed {
        if args.dry_run {
            println!("would bump {current} -> {target}");
        } else {
            let outcome = release::set_version(root, &target).map_err(CliError::Runtime)?;
            let pins =
                release::stale_pin_refs(root, &current, outcome.previous_version_code, &target);
            if !pins.is_empty() {
                eprintln!("ERROR: stale version literals for {current} remain:");
                for hit in &pins {
                    eprintln!("  {hit}");
                }
                return Err(CliError::Runtime(
                    "stale version literals remain after bump".to_string(),
                ));
            }
            println!(
                "bumped {current} -> {target} ({} files)",
                outcome.changed.len()
            );
            for item in &outcome.changed {
                println!("  {item}");
            }
            if !outcome.check.is_ok() {
                print!("{}", crate::render_version_report(&outcome.check));
                return Err(CliError::Runtime(format!(
                    "version check failed after bump to {target}"
                )));
            }
        }
    }

    let mut plan = plan_assets(root, &target, &args.assets);
    if let Some(name) = &plan.included_dxapp {
        println!("including Rust binary asset: {name}");
    }
    if let Some(name) = &plan.included_engine {
        println!("including Engine binary asset: {name}");
    }

    if !args.dry_run {
        for asset in &plan.extra_assets {
            if !asset.is_file() {
                return Err(CliError::Runtime(format!(
                    "missing asset: {}",
                    asset.display()
                )));
            }
        }
    }

    if args.dry_run {
        println!("version: {target}");
        if notes_exists {
            println!("notes:   {}", notes_path.display());
        } else {
            println!("notes:   {} [MISSING]", notes_path.display());
        }
        for asset in &plan.assets {
            let suffix = if asset.is_file() { "" } else { " [MISSING]" };
            println!("asset:   {}{suffix}", asset.display());
        }
        println!("branch:  {}", args.branch);
        println!("dry-run: nothing was changed or published");
        return Ok(0);
    }

    if args.skip_gates {
        let step = skip_gates_step(args.no_build);
        run_gate_step(root, &step, &target).map_err(CliError::Runtime)?;
    } else {
        run_gates(root, args.no_build, &target).map_err(CliError::Runtime)?;
    }

    // A fresh build may have produced dist/dx-app-<target>.exe or
    // dist/dx-engine-<target>.exe after the plan was made; include them now
    // so they are uploaded and verified.
    for label in ["Rust binary", "Engine binary"] {
        let file_name = if label == "Rust binary" {
            format!("dx-app-{target}.exe")
        } else {
            format!("dx-engine-{target}.exe")
        };
        let binary = root.join("dist").join(&file_name);
        let already = plan.extra_assets.iter().any(|path| {
            path.file_name().and_then(|name| name.to_str()) == Some(file_name.as_str())
        });
        if binary.is_file() && !already {
            plan.extra_assets.push(binary.clone());
            plan.assets.push(binary);
            println!("including {label} asset: {file_name}");
        }
    }

    let request = release::ReleaseRequest {
        version: target.clone(),
        notes_path: Some(notes_path.clone()),
        message: None,
        build: false,
        prerelease: true,
        branch: Some(args.branch.clone()),
        extra_assets: plan.extra_assets.clone(),
    };
    println!("==> xtask release {target}");
    release::perform_release(root, &request).map_err(CliError::Runtime)?;

    let (token, _source) = release::read_token().map_err(CliError::Runtime)?;
    let ctx = ReleaseCtx::new(root, token).map_err(CliError::Runtime)?;
    let local_assets: Vec<LocalAsset> = plan
        .assets
        .iter()
        .map(|path| LocalAsset::from_path(path.clone()))
        .collect::<Result<_, _>>()
        .map_err(CliError::Runtime)?;
    let base = verify_release_api(&ctx, &target, &local_assets).map_err(CliError::Runtime)?;
    let checked_at = now_utc_timestamp();
    let summary = summary_value(&base, &target, &checked_at);
    let url = summary
        .get("url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("None");
    let count = summary
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    let warning_lines = summary
        .get("warning_lines")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let latest = summary
        .get("latest")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("None");
    println!("verified: {url} ({count} assets, warning lines={warning_lines}, latest={latest})");
    let summary_path = resolve_summary_path(root, args.summary.as_deref(), &target);
    if let Some(parent) = summary_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CliError::Runtime(format!("cannot create {}: {err}", parent.display()))
        })?;
    }
    let text = render_summary(&base, &target, &checked_at).map_err(CliError::Runtime)?;
    fs::write(&summary_path, text.as_bytes()).map_err(|err| {
        CliError::Runtime(format!("cannot write {}: {err}", summary_path.display()))
    })?;
    println!("summary: {}", summary_path.display());
    Ok(0)
}

/// Runs `xtask auto-release [VERSION | --next] --notes FILE ...`.
pub(crate) fn cmd_auto_release(args: &[String]) -> u8 {
    let result = (|| -> Result<u8, CliError> {
        let parsed = parse_auto_release_args(args).map_err(CliError::Usage)?;
        if parsed.help {
            println!("{}", usage());
            return Ok(0);
        }
        let root = release::detect_repo_root().map_err(CliError::Runtime)?;
        execute_auto_release_at(&root, &parsed)
    })();
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ERROR: {}", err.message());
            err.code()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    struct Fixture {
        root: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn scratch(name: &str) -> Fixture {
        let root = repo_root()
            .join("rust/target/xtask-fixtures")
            .join(format!("autorel-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("dist")).unwrap();
        Fixture { root }
    }

    fn auto_fixture(name: &str, version: &str) -> Fixture {
        let fixture = scratch(name);
        fs::create_dir_all(fixture.root.join("rust")).unwrap();
        fs::write(
            fixture.root.join("rust/Cargo.toml"),
            format!(
                "[workspace]\nmembers = [\"xtask\"]\n\n[workspace.package]\nversion = \"{version}\"\n"
            ),
        )
        .unwrap();
        fs::write(fixture.root.join("notes.md"), "# Notes\n\nbody\n").unwrap();
        fixture
    }

    fn snapshot(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
            let mut entries: Vec<PathBuf> = fs::read_dir(dir)
                .unwrap()
                .flatten()
                .map(|entry| entry.path())
                .collect();
            entries.sort();
            for path in entries {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if path.is_dir() {
                    out.push((format!("{rel}/"), None));
                    walk(root, &path, out);
                } else {
                    out.push((rel, Some(fs::read(&path).unwrap())));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn local_asset(name: &str, size: u64, sha: &str) -> LocalAsset {
        LocalAsset {
            path: PathBuf::from(name),
            name: name.to_string(),
            size,
            sha256: sha.to_string(),
        }
    }

    // ----------------------------------------------------------- next_beta

    #[test]
    fn next_beta_version_increments_decimal_number() {
        assert_eq!(next_beta_version("3.0.0-beta.9").unwrap(), "3.0.0-beta.10");
        assert_eq!(next_beta_version("3.0.0-beta.0").unwrap(), "3.0.0-beta.1");
        assert_eq!(
            next_beta_version("1.2.3-beta.99").unwrap(),
            "1.2.3-beta.100"
        );
        for bad in [
            "3.0.0",
            "3.0.0-beta",
            "3.0.0-beta.",
            "3.0.0-beta.x",
            "3.0.0-rc.1",
            "3.0.0-beta.1.2",
            "3.0.0-beta.-1",
            "v3.0.0-beta.1",
            "3.0-beta.1",
            "3.0.0.0-beta.1",
            "",
        ] {
            let err = next_beta_version(bad).unwrap_err();
            assert!(err.starts_with("not a beta version:"), "{bad}: {err}");
        }
    }

    // ----------------------------------------------------------------- CLI

    #[test]
    fn parse_auto_release_args_defaults_and_all_flags() {
        let parsed =
            parse_auto_release_args(&strings(&["3.0.1-beta.1", "--notes", "notes.md"])).unwrap();
        assert_eq!(parsed.version.as_deref(), Some("3.0.1-beta.1"));
        assert_eq!(parsed.notes.as_deref(), Some("notes.md"));
        assert_eq!(parsed.branch, "rust-rewrite");
        assert!(!parsed.next);
        assert!(!parsed.no_bump);
        assert!(!parsed.no_build);
        assert!(!parsed.skip_gates);
        assert!(!parsed.dry_run);
        assert!(!parsed.help);
        assert_eq!(parsed.summary, None);
        assert!(parsed.assets.is_empty());

        let parsed = parse_auto_release_args(&strings(&[
            "--next",
            "--notes=n.md",
            "--asset",
            "a.bin",
            "--asset",
            "b.bin",
            "--branch",
            "dev",
            "--no-bump",
            "--no-build",
            "--skip-gates",
            "--summary",
            "s.json",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(parsed.version, None);
        assert!(parsed.next);
        assert_eq!(parsed.notes.as_deref(), Some("n.md"));
        assert_eq!(parsed.assets, strings(&["a.bin", "b.bin"]));
        assert_eq!(parsed.branch, "dev");
        assert!(parsed.no_bump && parsed.no_build && parsed.skip_gates && parsed.dry_run);
        assert_eq!(parsed.summary.as_deref(), Some("s.json"));
    }

    #[test]
    fn parse_auto_release_args_rejects_bad_input() {
        assert!(parse_auto_release_args(&[]).is_err());
        assert!(parse_auto_release_args(&strings(&["3.0.1-beta.1"])).is_err());
        assert!(parse_auto_release_args(&strings(&["--unknown", "--notes", "n"])).is_err());
        assert!(parse_auto_release_args(&strings(&["--notes"])).is_err());
        assert!(parse_auto_release_args(&strings(&["--branch"])).is_err());
        assert!(parse_auto_release_args(&strings(&["1", "2", "--notes", "n"])).is_err());
        assert!(parse_auto_release_args(&strings(&["--notes", "n", "--next=1"])).is_err());
        assert!(parse_auto_release_args(&strings(&["--notes", "n", "--dry-run=1"])).is_err());
        let missing = parse_auto_release_args(&strings(&["--next"])).unwrap_err();
        assert!(missing.contains("--notes"), "{missing}");
        let help = parse_auto_release_args(&strings(&["--help"])).unwrap();
        assert!(help.help && help.notes.is_none());
    }

    // --------------------------------------------------------------- gates

    #[test]
    fn gate_plan_build_mode_builds_before_tests() {
        let steps = gate_plan(false);
        let labels: Vec<&str> = steps.iter().map(GateStep::label).collect();
        assert_eq!(
            labels,
            vec![
                "cargo fmt --check",
                "cargo clippy -D warnings",
                "build products",
                "cargo test --workspace --all-targets",
                "cargo xtask check",
                "verify products",
            ]
        );
        assert_eq!(
            steps[0],
            GateStep::Cargo {
                label: "cargo fmt --check",
                args: FMT_ARGS
            }
        );
        assert_eq!(
            steps[1],
            GateStep::Cargo {
                label: "cargo clippy -D warnings",
                args: CLIPPY_ARGS
            }
        );
        assert_eq!(steps[2], GateStep::BuildProducts);
        assert_eq!(
            steps[3],
            GateStep::Cargo {
                label: "cargo test --workspace --all-targets",
                args: TEST_ARGS
            }
        );
        assert_eq!(
            steps[4],
            GateStep::Cargo {
                label: "cargo xtask check",
                args: CHECK_ARGS
            }
        );
        assert_eq!(steps[5], GateStep::VerifyProducts);
        assert_eq!(FMT_ARGS, &["fmt", "--all", "--", "--check"]);
        assert!(CLIPPY_ARGS.contains(&"--workspace"));
        assert!(CLIPPY_ARGS.contains(&"--all-targets"));
        assert!(CLIPPY_ARGS.contains(&"--offline"));
        assert!(CLIPPY_ARGS.contains(&"-D"));
        assert!(CLIPPY_ARGS.contains(&"warnings"));
        assert!(TEST_ARGS.contains(&"--offline"));
        assert!(CHECK_ARGS.contains(&"--offline"));
    }

    #[test]
    fn gate_plan_no_build_verifies_products_first() {
        let steps = gate_plan(true);
        let labels: Vec<&str> = steps.iter().map(GateStep::label).collect();
        assert_eq!(
            labels,
            vec![
                "verify products",
                "cargo fmt --check",
                "cargo clippy -D warnings",
                "cargo test --workspace --all-targets",
                "cargo xtask check",
            ]
        );
        assert_eq!(skip_gates_step(false), GateStep::BuildProducts);
        assert_eq!(skip_gates_step(true), GateStep::VerifyProducts);
    }

    #[test]
    fn cargo_command_sets_cwd_and_environment() {
        let fixture = scratch("cargo-command");
        let root = &fixture.root;
        let cmd =
            cargo_command(root, "C:\\Tools\\cargo\\bin\\cargo.exe", &["fmt", "--all"]).unwrap();
        let expected_cwd = root.join("rust");
        assert_eq!(cmd.get_current_dir(), Some(expected_cwd.as_path()));
        assert_eq!(
            cmd.get_program().to_string_lossy(),
            "C:\\Tools\\cargo\\bin\\cargo.exe"
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, vec!["fmt", "--all"]);
        let envs: Vec<(String, String)> = cmd
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect();
        let tmp = crate::check_tmp_dir(root);
        assert!(tmp.is_dir(), "tmp dir must be created");
        let get = |key: &str| {
            envs.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(get("TEMP"), Some(tmp.display().to_string()));
        assert_eq!(get("TMP"), Some(tmp.display().to_string()));
        let path = get("PATH").unwrap();
        assert!(path.starts_with("C:\\Tools\\cargo\\bin;"), "{path}");
    }

    #[test]
    fn run_captured_collects_output_and_exit_code() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo out-line & echo err-line 1>&2 & exit 4"]);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let captured = run_captured(&mut cmd, Duration::from_secs(15)).unwrap();
        assert_eq!(captured.code, 4);
        assert!(captured.stdout.contains("out-line"), "{}", captured.stdout);
        assert!(captured.stderr.contains("err-line"), "{}", captured.stderr);
    }

    #[test]
    fn tail_chars_handles_unicode_boundaries() {
        assert_eq!(tail_chars("abc", 5), "abc");
        assert_eq!(tail_chars("abc", 2), "bc");
        assert_eq!(tail_chars("你好世界", 2), "世界");
        assert_eq!(tail_chars("", 3), "");
    }

    // --------------------------------------------------------------- assets

    #[test]
    fn plan_assets_includes_setup_apk_extra_and_dxapp() {
        let fixture = scratch("plan-assets");
        let root = &fixture.root;
        let version = "3.0.1-beta.2";
        let setup = root.join(format!("dist/DroidExtend-Setup-{version}.exe"));
        let apk = root.join("dist/DroidExtend.apk");

        let plan = plan_assets(root, version, &[]);
        assert_eq!(plan.assets, vec![setup.clone(), apk.clone()]);
        assert!(plan.extra_assets.is_empty());
        assert_eq!(plan.included_dxapp, None);
        assert_eq!(plan.included_engine, None);

        let extra = root.join("custom.bin");
        fs::write(&extra, b"x").unwrap();
        let plan = plan_assets(root, version, &strings(&["custom.bin"]));
        assert_eq!(plan.extra_assets, vec![extra.clone()]);
        assert_eq!(plan.assets, vec![setup.clone(), apk.clone(), extra.clone()]);
        assert_eq!(plan.included_dxapp, None);

        let dxapp = root.join(format!("dist/dx-app-{version}.exe"));
        fs::write(&dxapp, b"bin").unwrap();
        let plan = plan_assets(root, version, &strings(&["custom.bin"]));
        assert_eq!(plan.extra_assets, vec![extra.clone(), dxapp.clone()]);
        assert_eq!(
            plan.assets,
            vec![setup.clone(), apk.clone(), extra.clone(), dxapp.clone()]
        );
        assert_eq!(
            plan.included_dxapp.as_deref(),
            Some("dx-app-3.0.1-beta.2.exe")
        );
        assert_eq!(plan.included_engine, None);

        let engine = root.join(format!("dist/dx-engine-{version}.exe"));
        fs::write(&engine, b"bin").unwrap();
        let plan = plan_assets(root, version, &strings(&["custom.bin"]));
        assert_eq!(
            plan.extra_assets,
            vec![extra.clone(), dxapp.clone(), engine.clone()]
        );
        assert_eq!(
            plan.assets,
            vec![
                setup.clone(),
                apk.clone(),
                extra.clone(),
                dxapp.clone(),
                engine.clone()
            ]
        );
        assert_eq!(
            plan.included_dxapp.as_deref(),
            Some("dx-app-3.0.1-beta.2.exe")
        );
        assert_eq!(
            plan.included_engine.as_deref(),
            Some("dx-engine-3.0.1-beta.2.exe")
        );

        let other_dir = root.join("other");
        fs::create_dir_all(&other_dir).unwrap();
        let other_dx = other_dir.join(format!("dx-app-{version}.exe"));
        fs::write(&other_dx, b"other").unwrap();
        let plan = plan_assets(root, version, &[other_dx.display().to_string()]);
        assert_eq!(plan.extra_assets, vec![other_dx.clone(), engine.clone()]);
        assert_eq!(plan.assets, vec![setup, apk, other_dx, engine]);
        assert_eq!(plan.included_dxapp, None);
    }

    #[test]
    fn verify_products_checks_all_three_products() {
        let fixture = scratch("verify-products");
        let root = &fixture.root;
        let version = "3.0.1-beta.2";

        let err = verify_products(root, version).unwrap_err();
        assert!(err.starts_with("missing installer:"), "{err}");
        assert!(err.contains("(run without --no-build)"), "{err}");
        fs::write(
            root.join(format!("dist/DroidExtend-Setup-{version}.exe")),
            b"x",
        )
        .unwrap();

        let err = verify_products(root, version).unwrap_err();
        assert!(err.starts_with("missing APK:"), "{err}");
        fs::write(root.join("dist/DroidExtend.apk"), b"x").unwrap();

        let err = verify_products(root, version).unwrap_err();
        assert!(err.starts_with("missing "), "{err}");
        assert!(err.contains(&format!("dx-app-{version}.exe")), "{err}");
        assert!(err.contains("(run without --no-build)"), "{err}");
        fs::write(root.join(format!("dist/dx-app-{version}.exe")), b"x").unwrap();

        let err = verify_products(root, version).unwrap_err();
        assert!(err.starts_with("missing "), "{err}");
        assert!(err.contains(&format!("dx-engine-{version}.exe")), "{err}");
        assert!(err.contains("(run without --no-build)"), "{err}");
        fs::write(root.join(format!("dist/dx-engine-{version}.exe")), b"x").unwrap();

        assert!(verify_products(root, version).is_ok());
    }

    // ------------------------------------------------------------ validation

    fn warning_body(extra: &str) -> String {
        format!(
            "{}\n{}\n{}\n# Notes\n\nchecksum aaa111\nchecksum bbb222\n{}",
            release::BETA_WARNING,
            release::BETA_WARNING,
            release::BETA_WARNING,
            extra
        )
    }

    fn remote_assets() -> serde_json::Value {
        serde_json::json!([
            {"name": "DroidExtend.apk", "size": 10},
            {"name": "DroidExtend-Setup-3.0.1-beta.2.exe", "size": 20},
        ])
    }

    fn release_json(body: &str, prerelease: bool, assets: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "html_url": "https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1-beta.2",
            "target_commitish": "0123456789abcdef0123456789abcdef01234567",
            "prerelease": prerelease,
            "body": body,
            "assets": assets,
        })
    }

    fn two_assets() -> Vec<LocalAsset> {
        vec![
            local_asset("DroidExtend.apk", 10, "aaa111"),
            local_asset("DroidExtend-Setup-3.0.1-beta.2.exe", 20, "bbb222"),
        ]
    }

    #[test]
    fn validate_release_json_accepts_valid_release() {
        let release = release_json(&warning_body(""), true, remote_assets());
        let latest = serde_json::json!({"tag_name": "v2.4.9"});
        let result =
            validate_release_json("3.0.1-beta.2", &two_assets(), &release, Some(&latest)).unwrap();
        assert_eq!(result["tag"], "v3.0.1-beta.2");
        assert_eq!(result["prerelease"], true);
        assert_eq!(result["warning_lines"], 3);
        assert_eq!(result["latest"], "v2.4.9");
        assert_eq!(
            result["url"],
            "https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1-beta.2"
        );
        assert_eq!(
            result["target_commitish"],
            "0123456789abcdef0123456789abcdef01234567"
        );
        let assets = result["assets"].as_array().unwrap();
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0]["name"], "DroidExtend.apk");
        assert_eq!(assets[0]["size"], 10);
        assert_eq!(assets[0]["sha256"], "aaa111");
        assert_eq!(assets[1]["name"], "DroidExtend-Setup-3.0.1-beta.2.exe");

        let no_latest =
            validate_release_json("3.0.1-beta.2", &two_assets(), &release, None).unwrap();
        assert_eq!(no_latest["latest"], serde_json::Value::Null);
    }

    #[test]
    fn validate_release_json_reports_exact_failures() {
        let assets = two_assets();

        let release = release_json(&warning_body(""), false, remote_assets());
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(err, "release v3.0.1-beta.2 is not a prerelease");

        let bad_warning = format!(
            "{}\n{}\n# Notes\n",
            release::BETA_WARNING,
            release::BETA_WARNING
        );
        let release = release_json(&bad_warning, true, remote_assets());
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(err, "release body does not start with 3 beta warning lines");

        let wrong_warning = format!(
            "heading\n{}\n{}\n",
            release::BETA_WARNING,
            release::BETA_WARNING
        );
        let release = release_json(&wrong_warning, true, remote_assets());
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(err, "release body does not start with 3 beta warning lines");

        let only_one = serde_json::json!([{"name": "DroidExtend.apk", "size": 10}]);
        let release = release_json(&warning_body(""), true, only_one);
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(
            err,
            "asset missing on release: DroidExtend-Setup-3.0.1-beta.2.exe"
        );

        let wrong_size = serde_json::json!([
            {"name": "DroidExtend.apk", "size": 9},
            {"name": "DroidExtend-Setup-3.0.1-beta.2.exe", "size": 20},
        ]);
        let release = release_json(&warning_body(""), true, wrong_size);
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(err, "asset size mismatch for DroidExtend.apk: 9 != 10");

        let body_without_second = format!(
            "{}\n{}\n{}\n# Notes\n\nchecksum aaa111\n",
            release::BETA_WARNING,
            release::BETA_WARNING,
            release::BETA_WARNING
        );
        let release = release_json(&body_without_second, true, remote_assets());
        let err = validate_release_json("3.0.1-beta.2", &assets, &release, None).unwrap_err();
        assert_eq!(
            err,
            "checksum for DroidExtend-Setup-3.0.1-beta.2.exe missing from release body"
        );

        let release = release_json(&warning_body(""), true, remote_assets());
        let latest = serde_json::json!({"tag_name": "v3.0.1-beta.2"});
        let err =
            validate_release_json("3.0.1-beta.2", &assets, &release, Some(&latest)).unwrap_err();
        assert_eq!(
            err,
            "releases/latest must not point at prerelease v3.0.1-beta.2"
        );
    }

    // -------------------------------------------------------------- summary

    #[test]
    fn render_summary_matches_python_json_format() {
        let base = serde_json::json!({
            "warning_lines": 3,
            "tag": "v3.0.1-beta.2",
            "assets": [{"sha256": "aaa111", "size": 10, "name": "DroidExtend.apk"}],
            "latest": "v2.4.9",
            "url": "https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1-beta.2",
            "target_commitish": "0123456789abcdef0123456789abcdef01234567",
            "prerelease": true,
        });
        let expected = [
            "{",
            "  \"assets\": [",
            "    {",
            "      \"name\": \"DroidExtend.apk\",",
            "      \"sha256\": \"aaa111\",",
            "      \"size\": 10",
            "    }",
            "  ],",
            "  \"checked_at\": \"2026-12-19T06:28:51Z\",",
            "  \"latest\": \"v2.4.9\",",
            "  \"prerelease\": true,",
            "  \"tag\": \"v3.0.1-beta.2\",",
            "  \"target_commitish\": \"0123456789abcdef0123456789abcdef01234567\",",
            "  \"url\": \"https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1-beta.2\",",
            "  \"version\": \"3.0.1-beta.2\",",
            "  \"warning_lines\": 3",
            "}",
            "",
        ]
        .join("\n");
        let text = render_summary(&base, "3.0.1-beta.2", "2026-12-19T06:28:51Z").unwrap();
        assert_eq!(text, expected);
        assert!(text.ends_with('\n'));
        assert!(!text.ends_with("\n\n"));

        let unicode = render_summary(
            &serde_json::json!({"url": null, "note": "中文 ✓"}),
            "3.0.1-beta.2",
            "2026-12-19T06:28:51Z",
        )
        .unwrap();
        assert!(unicode.contains("中文 ✓"), "{unicode}");
        assert!(!unicode.contains("\\u4e2d"), "{unicode}");

        let value = summary_value(&base, "3.0.1-beta.2", "2026-12-19T06:28:51Z");
        assert_eq!(value["version"], "3.0.1-beta.2");
        assert_eq!(value["checked_at"], "2026-12-19T06:28:51Z");
        assert_eq!(value["warning_lines"], 3);
    }

    #[test]
    fn utc_timestamps_match_known_epochs() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_timestamp(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(format_utc_timestamp(86_400), "1970-01-02T00:00:00Z");
        assert_eq!(format_utc_timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(format_utc_timestamp(2_000_000_000), "2033-05-18T03:33:20Z");
        let now = now_utc_timestamp();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z'), "{now}");
        assert_eq!(&now[4..5], "-");
        assert_eq!(&now[10..11], "T");
    }

    // ---------------------------------------------------------- dry-run flow

    #[test]
    fn dry_run_next_has_zero_side_effects() {
        let fixture = auto_fixture("dry-run-next", "3.0.0-beta.9");
        let root = &fixture.root;
        fs::write(root.join("dist/dx-app-3.0.0-beta.10.exe"), b"bin").unwrap();
        let before = snapshot(root);
        let args =
            parse_auto_release_args(&strings(&["--next", "--notes", "notes.md", "--dry-run"]))
                .unwrap();
        assert_eq!(execute_auto_release_at(root, &args).unwrap(), 0);
        assert_eq!(snapshot(root), before, "dry-run must not modify anything");
        assert_eq!(
            release::read_workspace_version(root).unwrap(),
            "3.0.0-beta.9"
        );
    }

    #[test]
    fn dry_run_explicit_version_and_missing_notes_exit_zero() {
        let fixture = auto_fixture("dry-run-explicit", "3.0.0-beta.9");
        let root = &fixture.root;
        let before = snapshot(root);
        let args = parse_auto_release_args(&strings(&[
            "3.0.1-beta.1",
            "--notes",
            "missing-notes.md",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(execute_auto_release_at(root, &args).unwrap(), 0);
        assert_eq!(snapshot(root), before);

        let fixture = auto_fixture("dry-run-same", "3.0.0-beta.9");
        let root = &fixture.root;
        let before = snapshot(root);
        let args = parse_auto_release_args(&strings(&[
            "3.0.0-beta.9",
            "--notes",
            "notes.md",
            "--no-bump",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(execute_auto_release_at(root, &args).unwrap(), 0);
        assert_eq!(snapshot(root), before);
    }

    #[test]
    fn auto_release_help_does_not_touch_fixture() {
        let fixture = auto_fixture("help", "3.0.0-beta.9");
        let root = &fixture.root;
        let before = snapshot(root);
        let args = parse_auto_release_args(&strings(&["--help"])).unwrap();
        assert_eq!(execute_auto_release_at(root, &args).unwrap(), 0);
        assert_eq!(snapshot(root), before);
    }

    #[test]
    fn auto_release_errors_are_classified_and_side_effect_free() {
        let fixture = auto_fixture("errors", "3.0.0-beta.9");
        let root = &fixture.root;
        let before = snapshot(root);

        let args =
            parse_auto_release_args(&strings(&["3.0.1", "--notes", "notes.md", "--dry-run"]))
                .unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(
            err.message().contains("only handles beta versions"),
            "{}",
            err.message()
        );

        let args = parse_auto_release_args(&strings(&[
            "3.0.1-beta.1",
            "--next",
            "--notes",
            "notes.md",
            "--dry-run",
        ]))
        .unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 2);
        assert!(
            err.message().contains("pass either a version or --next"),
            "{}",
            err.message()
        );

        let args = parse_auto_release_args(&strings(&[
            "3.0.1-beta.1",
            "--notes",
            "notes.md",
            "--no-bump",
            "--dry-run",
        ]))
        .unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(
            err.message().contains("--no-bump was given"),
            "{}",
            err.message()
        );

        let args =
            parse_auto_release_args(&strings(&["3.0.1-beta.1", "--notes", "missing.md"])).unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(
            err.message().contains("notes file not found:"),
            "{}",
            err.message()
        );

        let args = parse_auto_release_args(&strings(&[
            "3.0.0-beta.9",
            "--notes",
            "notes.md",
            "--asset",
            "missing.bin",
        ]))
        .unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(
            err.message().contains("missing asset:"),
            "{}",
            err.message()
        );

        let args = parse_auto_release_args(&strings(&["vbad", "--notes", "notes.md", "--dry-run"]))
            .unwrap();
        let err = execute_auto_release_at(root, &args).unwrap_err();
        assert_eq!(err.code(), 2);

        assert_eq!(snapshot(root), before, "errors must not modify anything");
    }
}
