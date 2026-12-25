//! Stage 11 workspace automation for the DroidExtend Rust rewrite.
//!
//! `xtask` is the single build and release entry point: the Python builders
//! (`android/build.py`, `tools/release.py`, `tools/auto_release.py`,
//! `host/version.py`) were removed in stage 11, so the build, version bump,
//! release, auto-release and verification logic all live here.
//!
//! Supported commands:
//!
//! - `version`: print the workspace version, current stage and member crates.
//! - `verify-version`: check every version literal in the repository against
//!   the master version in `rust/Cargo.toml` and exit non-zero on any drift.
//! - `hash <path>... [--json]`: SHA-256 digests for files or directories.
//! - `build-info [--out FILE] <path>...`: write a JSON build manifest with the
//!   version, stage, git commit and file digests.
//! - `build <apk|exe|installer|all> [--dry-run] [--json]`: build the Android
//!   APK, the Windows executable or the Inno Setup installer natively (no
//!   Python); `--dry-run` only prints the plan and checks inputs.
//! - `set-version <VERSION>`: rewrite every version literal to a new version
//!   (versionCode increments only when the version string changes).
//! - `bump <major|minor|patch>`: bump the version and rewrite all literals.
//! - `release [VERSION] [--bump major|minor|patch] --notes FILE [--message SUBJECT]
//!   [--build] [--prerelease] [--dry-run] [--branch BRANCH] [--asset PATH]...`:
//!   real release (commit, annotated tag, push, GitHub release, asset upload,
//!   verification table); `--dry-run` prints the plan only.
//! - `auto-release [VERSION | --next] --notes FILE [--asset PATH]... [--branch BRANCH]
//!   [--no-bump] [--no-build] [--skip-gates] [--summary PATH] [--dry-run]`: beta
//!   auto-release (bump beta.N, run gates, build products, publish prerelease,
//!   verify assets).
//! - `check`: run `cargo test --workspace --offline --no-fail-fast`, echo the
//!   raw output, then print a per-suite summary with totals. Runs
//!   `verify-version` first and fails fast on drift.
//!
//! See docs/ADR.md (ADR-009 and the stage 11 record) for the migration.

use std::env;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

mod autorel;
mod build;
mod release;

/// Workspace members in declaration order; must match `[workspace].members` in
/// the root `Cargo.toml` (checked by the `members_match_root_manifest` test).
pub(crate) const MEMBERS: [&str; 15] = [
    "dx-core",
    "dx-engine",
    "dx-engine-protocol",
    "dx-ipc",
    "dx-protocol",
    "dx-media",
    "dx-display",
    "dx-device",
    "dx-input",
    "dx-lan",
    "dx-session",
    "dx-update",
    "dx-shell",
    "dx-app",
    "xtask",
];

const USAGE: &str = r#"DroidExtend xtask (stage 11)

USAGE:
    cargo xtask <COMMAND>        (run from the rust/ directory)

COMMANDS:
    version                       Print workspace version, stage and member crates
    verify-version                Verify every version literal matches rust/Cargo.toml
    hash <path>... [--json]       Print SHA-256 digests for files or directories
    build-info [--out FILE] <path>...
                                  Write a JSON build manifest (version, stage, git commit, digests)
    build <apk|ui|engine|installer|all> [--dry-run] [--json]
                                  Build the APK, UI exe, Engine exe or installer natively
                                  (`exe` is accepted as an alias for `ui`); --dry-run writes nothing
    set-version <VERSION>         Rewrite every version literal (versionCode bumps on change)
    bump <major|minor|patch>      Bump the version and rewrite every version literal
    release [VERSION] [--bump major|minor|patch] --notes FILE [--message SUBJECT]
            [--build] [--prerelease] [--dry-run] [--branch BRANCH] [--asset PATH]...
                                  Commit, tag, push and publish a GitHub release (or print the plan)
    auto-release [VERSION | --next] --notes FILE [--asset PATH]... [--branch BRANCH]
            [--no-bump] [--no-build] [--skip-gates] [--summary PATH] [--dry-run]
                                  Bump beta.N, run gates, build, publish a prerelease and verify
    check                         Verify versions, then run cargo test --workspace --offline
    help                          Show this help

The build, bump, release and verification pipeline is implemented in Rust here;
no Python runtime or Python scripts are required. See AGENTS.md for the release
checklist (notes file, beta warning lines, token and proxy handling).
"#;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") => {
            if args.len() > 1 {
                eprintln!("xtask: version takes no arguments");
                return ExitCode::from(2);
            }
            match cmd_version() {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("xtask: {err}");
                    ExitCode::from(2)
                }
            }
        }
        Some("check") => {
            if args.len() > 1 {
                eprintln!("xtask: check takes no arguments");
                return ExitCode::from(2);
            }
            ExitCode::from(cmd_check())
        }
        Some("verify-version") => {
            if args.len() > 1 {
                eprintln!("xtask: verify-version takes no arguments");
                return ExitCode::from(2);
            }
            match cmd_verify_version() {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(1),
                Err(err) => {
                    eprintln!("xtask: {err}");
                    ExitCode::from(2)
                }
            }
        }
        Some("hash") => ExitCode::from(cmd_hash(&args[1..])),
        Some("build-info") => ExitCode::from(cmd_build_info(&args[1..])),
        Some("build") => ExitCode::from(build::cmd_build(&args[1..])),
        Some("set-version") => ExitCode::from(release::cmd_set_version(&args[1..])),
        Some("bump") => ExitCode::from(release::cmd_bump(&args[1..])),
        Some("release") => ExitCode::from(release::cmd_release(&args[1..])),
        Some("auto-release") => ExitCode::from(autorel::cmd_auto_release(&args[1..])),
        Some("help") | Some("-h") | Some("--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("xtask: unknown command '{other}'");
            eprintln!();
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
        None => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

pub(crate) fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir.parent().ok_or_else(|| {
        format!(
            "cannot locate the workspace root from {}",
            manifest_dir.display()
        )
    })?;
    Ok(root.to_path_buf())
}

pub(crate) fn cargo_binary() -> String {
    env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// Workspace-local scratch directory handed to the child `cargo test` via
/// `TMP`/`TEMP` so doctests do not depend on the user's shared temp directory
/// (for example when this binary inherits a Low integrity label from a
/// sandboxed build tree on Windows). Lives under the ignored `target/` dir.
pub(crate) fn check_tmp_dir(root: &Path) -> PathBuf {
    root.join("target").join("xtask-tmp")
}

fn cmd_version() -> Result<(), String> {
    let root = workspace_root()?;
    let manifest_path = root.join("Cargo.toml");
    let manifest = std::fs::read_to_string(&manifest_path)
        .map_err(|err| format!("cannot read {}: {err}", manifest_path.display()))?;
    let manifest_version = parse_workspace_version(&manifest).ok_or_else(|| {
        format!(
            "no [workspace.package] version found in {}",
            manifest_path.display()
        )
    })?;
    if manifest_version != dx_core::VERSION {
        return Err(format!(
            "workspace version mismatch: Cargo.toml declares {manifest_version} but dx-core was compiled with {}; rerun cargo xtask version to rebuild",
            dx_core::VERSION
        ));
    }
    print!(
        "{}",
        render_version(
            dx_core::VERSION,
            dx_core::STAGE,
            dx_core::STAGE_NAME,
            dx_core::STAGE_SUMMARY,
            &MEMBERS,
        )
    );
    Ok(())
}

fn cmd_check() -> u8 {
    let root = match workspace_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("xtask: {err}");
            return 2;
        }
    };
    let manifest_path = root.join("Cargo.toml");
    if !manifest_path.is_file() {
        eprintln!(
            "xtask: {} not found; run this command from a checkout of the repository",
            manifest_path.display()
        );
        return 2;
    }
    let repo = match repo_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("xtask: {err}");
            return 2;
        }
    };
    let version_report = check_versions(&repo);
    print!("{}", render_version_report(&version_report));
    if !version_report.is_ok() {
        eprintln!("xtask: version consistency check failed; not running cargo test");
        return 1;
    }

    let cargo = cargo_binary();
    let tmp_dir = check_tmp_dir(&root);
    if let Err(err) = std::fs::create_dir_all(&tmp_dir) {
        eprintln!(
            "xtask: cannot create temporary directory {}: {err}",
            tmp_dir.display()
        );
        return 2;
    }
    let output = Command::new(&cargo)
        .args(["test", "--workspace", "--offline", "--no-fail-fast"])
        .current_dir(&root)
        .env("CARGO_TERM_COLOR", "never")
        .env("TMP", &tmp_dir)
        .env("TEMP", &tmp_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    let output = match output {
        Ok(output) => output,
        Err(err) => {
            eprintln!(
                "xtask: failed to run {cargo} test --workspace --offline --no-fail-fast: {err}"
            );
            return 2;
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // Echo raw cargo output first so the summary never hides the details.
    print!("{stdout}");
    eprint!("{stderr}");

    let cargo_code = output.status.code();
    let report = summarize(&stderr, &stdout);
    print!("{}", render_summary(&report, cargo_code));
    if let Err(err) = std::io::stdout().flush() {
        eprintln!("xtask: failed to flush stdout: {err}");
    }
    exit_code_for(&report, cargo_code)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowOutcome {
    Ok,
    Failed,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SuiteResult {
    outcome: RowOutcome,
    passed: u32,
    failed: u32,
    ignored: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SuiteRow {
    name: String,
    outcome: RowOutcome,
    passed: u32,
    failed: u32,
    ignored: u32,
}

#[derive(Debug, Default)]
struct CheckReport {
    rows: Vec<SuiteRow>,
}

impl CheckReport {
    fn passed(&self) -> u32 {
        self.rows.iter().map(|row| row.passed).sum()
    }

    fn failed(&self) -> u32 {
        self.rows.iter().map(|row| row.failed).sum()
    }

    fn ignored(&self) -> u32 {
        self.rows.iter().map(|row| row.ignored).sum()
    }

    fn failed_suites(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.outcome == RowOutcome::Failed)
            .count()
    }

    fn missing_suites(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.outcome == RowOutcome::Missing)
            .count()
    }

    fn is_ok(&self, cargo_code: Option<i32>) -> bool {
        matches!(cargo_code, Some(0))
            && self.failed_suites() == 0
            && self.missing_suites() == 0
            && self.failed() == 0
    }
}

fn exit_code_for(report: &CheckReport, cargo_code: Option<i32>) -> u8 {
    if report.is_ok(cargo_code) {
        0
    } else {
        match cargo_code {
            Some(code) if code != 0 => u8::try_from(code).unwrap_or(1),
            _ => 1,
        }
    }
}

fn render_version(
    version: &str,
    stage: u32,
    stage_name: &str,
    stage_summary: &str,
    members: &[&str],
) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("DroidExtend workspace".to_string());
    lines.push(format!("  version : {version}"));
    lines.push(format!("  stage   : {stage} ({stage_name})"));
    lines.push(format!("  summary : {stage_summary}"));
    lines.push(format!(
        "  members : {} ({})",
        members.len(),
        members.join(", ")
    ));
    lines.join("\n") + "\n"
}

fn plural_suites(count: usize) -> String {
    if count == 1 {
        "1 suite".to_string()
    } else {
        format!("{count} suites")
    }
}

fn outcome_label(outcome: RowOutcome) -> &'static str {
    match outcome {
        RowOutcome::Ok => "ok",
        RowOutcome::Failed => "FAILED",
        RowOutcome::Missing => "NO RESULT",
    }
}

fn render_summary(report: &CheckReport, cargo_code: Option<i32>) -> String {
    let total_label = format!("TOTAL ({})", plural_suites(report.rows.len()));
    let name_w = report
        .rows
        .iter()
        .map(|row| row.name.chars().count())
        .chain(["suite".chars().count(), total_label.chars().count()])
        .max()
        .unwrap_or(0);

    let mut lines: Vec<String> = Vec::new();
    lines.push(String::new());
    lines.push("=== xtask check summary ===".to_string());
    lines.push(format!(
        "{:<name_w$}  {:<9}  {:>6}  {:>6}  {:>6}",
        "suite", "result", "passed", "failed", "ignored"
    ));
    for row in &report.rows {
        lines.push(format!(
            "{:<name_w$}  {:<9}  {:>6}  {:>6}  {:>6}",
            row.name,
            outcome_label(row.outcome),
            row.passed,
            row.failed,
            row.ignored
        ));
    }
    lines.push("-".repeat(name_w + 35));
    lines.push(format!(
        "{:<name_w$}  {:<9}  {:>6}  {:>6}  {:>6}",
        total_label,
        "",
        report.passed(),
        report.failed(),
        report.ignored()
    ));
    lines.push(String::new());

    let ok = report.is_ok(cargo_code);
    let mut details: Vec<String> = Vec::new();
    if let Some(code) = cargo_code {
        if code != 0 {
            details.push(format!("cargo exit code {code}"));
        }
    }
    details.push(plural_suites(report.rows.len()));
    details.push(format!("{} passed", report.passed()));
    details.push(format!("{} failed", report.failed()));
    details.push(format!("{} ignored", report.ignored()));
    if report.failed_suites() > 0 {
        details.push(format!("failed suites: {}", report.failed_suites()));
    }
    if report.missing_suites() > 0 {
        details.push(format!(
            "suites without a result: {}",
            report.missing_suites()
        ));
    }
    lines.push(format!(
        "Result: {} - {}",
        if ok { "PASS" } else { "FAILED" },
        details.join("; ")
    ));
    lines.join("\n") + "\n"
}

/// Removes ANSI CSI escape sequences such as color codes from cargo output.
fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if matches!(chars.peek(), Some(&'[')) {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn section_lines<'a>(manifest: &'a str, section: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut collecting = false;
    for raw in manifest.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim();
            collecting = name == section;
            continue;
        }
        if collecting {
            out.push(line);
        }
    }
    out
}

fn unquote(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        Some(value[1..value.len() - 1].to_string())
    } else {
        None
    }
}

#[cfg(test)]
fn quoted_strings(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    for ch in input.chars() {
        if ch == '"' {
            if in_string {
                out.push(std::mem::take(&mut current));
            }
            in_string = !in_string;
        } else if in_string {
            current.push(ch);
        }
    }
    out
}

pub(crate) fn parse_workspace_version(manifest: &str) -> Option<String> {
    for line in section_lines(manifest, "workspace.package") {
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "version" {
                return unquote(value);
            }
        }
    }
    None
}

#[cfg(test)]
fn parse_workspace_members(manifest: &str) -> Option<Vec<String>> {
    let lines = section_lines(manifest, "workspace");
    let mut collecting = false;
    let mut buffer = String::new();
    for line in lines {
        if !collecting {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "members" {
                    buffer.push_str(value.trim());
                    collecting = true;
                    if buffer.contains(']') {
                        break;
                    }
                }
            }
        } else {
            buffer.push_str(line);
            if line.contains(']') {
                break;
            }
        }
    }
    if !collecting {
        return None;
    }
    Some(quoted_strings(&buffer))
}

fn artifact_target_name(artifact: &str) -> String {
    let path = artifact.trim();
    let path = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = path.strip_suffix(".exe").unwrap_or(path);
    if let Some((name, hash)) = stem.rsplit_once('-') {
        if !name.is_empty() && hash.len() == 16 && hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return name.to_string();
        }
    }
    stem.to_string()
}

fn parse_running_line(line: &str) -> Option<String> {
    let clean = strip_ansi(line);
    let rest = clean.trim().strip_prefix("Running ")?;
    let (descriptor, artifact) = rest.rsplit_once(" (")?;
    let artifact = artifact.strip_suffix(')')?;
    let target = artifact_target_name(artifact);
    let source = descriptor.strip_prefix("unittests ").unwrap_or(descriptor);
    let source = source.replace('\\', "/");
    Some(format!("{target} ({source})"))
}

fn parse_doctest_line(line: &str) -> Option<String> {
    let clean = strip_ansi(line);
    let clean = clean.trim();
    let rest = clean.strip_prefix("Doc-tests ")?;
    let name = rest.trim().trim_end_matches(" (doc-tests)");
    if name.is_empty() {
        None
    } else {
        Some(format!("{name} (doc-tests)"))
    }
}

fn parse_suite_names(stderr: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in stderr.lines() {
        if let Some(name) = parse_running_line(line) {
            names.push(name);
        } else if let Some(name) = parse_doctest_line(line) {
            names.push(name);
        }
    }
    names
}

fn parse_result_line(line: &str) -> Option<SuiteResult> {
    let clean = strip_ansi(line);
    let line = clean.trim();
    let rest = line.strip_prefix("test result:")?.trim();
    let (status, counts) = rest.split_once('.')?;
    let outcome = match status.trim() {
        "ok" => RowOutcome::Ok,
        "FAILED" => RowOutcome::Failed,
        _ => return None,
    };
    let mut passed = 0u32;
    let mut failed = 0u32;
    let mut ignored = 0u32;
    for part in counts.split(';') {
        let mut words = part.split_whitespace();
        let Some(count) = words.next() else { continue };
        let Some(kind) = words.next() else { continue };
        let Ok(value) = count.parse::<u32>() else {
            continue;
        };
        match kind {
            "passed" => passed = value,
            "failed" => failed = value,
            "ignored" => ignored = value,
            _ => {}
        }
    }
    Some(SuiteResult {
        outcome,
        passed,
        failed,
        ignored,
    })
}

fn parse_results(stdout: &str) -> Vec<SuiteResult> {
    stdout.lines().filter_map(parse_result_line).collect()
}

fn summarize_pairs(names: &[String], results: &[SuiteResult]) -> CheckReport {
    let mut rows = Vec::new();
    let total = names.len().max(results.len());
    for index in 0..total {
        match (names.get(index), results.get(index)) {
            (Some(name), Some(result)) => rows.push(SuiteRow {
                name: name.clone(),
                outcome: result.outcome,
                passed: result.passed,
                failed: result.failed,
                ignored: result.ignored,
            }),
            (Some(name), None) => rows.push(SuiteRow {
                name: name.clone(),
                outcome: RowOutcome::Missing,
                passed: 0,
                failed: 0,
                ignored: 0,
            }),
            (None, Some(result)) => rows.push(SuiteRow {
                name: format!("suite #{}", index + 1),
                outcome: result.outcome,
                passed: result.passed,
                failed: result.failed,
                ignored: result.ignored,
            }),
            (None, None) => {}
        }
    }
    CheckReport { rows }
}

fn summarize(stderr: &str, stdout: &str) -> CheckReport {
    let names = parse_suite_names(stderr);
    let results = parse_results(stdout);
    summarize_pairs(&names, &results)
}

pub(crate) fn repo_root() -> Result<PathBuf, String> {
    let rust_root = workspace_root()?;
    let root = rust_root.parent().ok_or_else(|| {
        format!(
            "cannot locate the repository root from {}",
            rust_root.display()
        )
    })?;
    Ok(root.to_path_buf())
}

/// Extracts the text between the first prefix and the next terminator.
pub(crate) fn extract_after<'a>(text: &'a str, prefix: &str, terminator: &str) -> Option<&'a str> {
    let start = text.find(prefix)? + prefix.len();
    let rest = &text[start..];
    let end = rest.find(terminator)?;
    Some(&rest[..end])
}

/// Extracts the text between the last prefix before marker and the next
/// terminator (used for multi-line assertions where the expected value comes
/// just before the labelled message).
pub(crate) fn extract_near_before<'a>(
    text: &'a str,
    marker: &str,
    prefix: &str,
    terminator: &str,
) -> Option<&'a str> {
    let marker_start = text.find(marker)?;
    let before = &text[..marker_start];
    let prefix_start = before.rfind(prefix)?;
    let rest = &before[prefix_start + prefix.len()..];
    let end = rest.find(terminator)?;
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

pub(crate) fn extract_apk_tests(text: &str) -> Option<(u32, &str)> {
    let prefix = "read_apk_version(&apk), ver(Some(";
    let start = text.find(prefix)? + prefix.len();
    let rest = &text[start..];
    let comma = rest.find(',')?;
    let code: u32 = rest[..comma]
        .trim()
        .trim_end_matches(')')
        .trim()
        .parse()
        .ok()?;
    let rest = rest[comma + 1..].trim_start();
    let rest = rest.strip_prefix("Some(\"")?;
    let end = rest.find('"')?;
    Some((code, &rest[..end]))
}

#[allow(dead_code)]
fn extract_device_interop(text: &str) -> Option<(u32, &str)> {
    let prefix = "host_apkver.read_apk_version(DIST_APKS[0]), (";
    let start = text.find(prefix)? + prefix.len();
    let rest = &text[start..];
    let comma = rest.find(',')?;
    let code: u32 = rest[..comma].trim().parse().ok()?;
    let rest = rest[comma + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some((code, &rest[..end]))
}

pub(crate) fn parse_lock_versions(lock: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    for raw in lock.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            if let Some((n, v)) = name.take().zip(version.take()) {
                out.push((n, v));
            }
            in_package = line == "[[package]]";
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let value = unquote(value).unwrap_or_else(|| value.trim().to_string());
            match key.trim() {
                "name" => name = Some(value),
                "version" => version = Some(value),
                _ => {}
            }
        }
    }
    if let Some((n, v)) = name.take().zip(version.take()) {
        out.push((n, v));
    }
    out
}

/// Result of verifying every version literal against `rust/Cargo.toml`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct VersionReport {
    pub(crate) master: Option<String>,
    pub(crate) version_code: Option<u32>,
    pub(crate) checked: usize,
    pub(crate) issues: Vec<String>,
}

impl VersionReport {
    pub(crate) fn is_ok(&self) -> bool {
        self.master.is_some() && self.issues.is_empty()
    }
}

pub(crate) fn read_repo_file(root: &Path, rel: &str, report: &mut VersionReport) -> Option<String> {
    match std::fs::read_to_string(root.join(rel)) {
        Ok(text) => Some(text),
        Err(err) => {
            report
                .issues
                .push(format!("{rel}: cannot read file: {err}"));
            None
        }
    }
}

pub(crate) fn expect_str(
    report: &mut VersionReport,
    file: &str,
    label: &str,
    expected: &str,
    actual: Option<&str>,
) {
    report.checked += 1;
    match actual {
        Some(actual) if actual == expected => {}
        Some(actual) => report.issues.push(format!(
            "{file}: {label}: expected '{expected}', found '{actual}'"
        )),
        None => report.issues.push(format!(
            "{file}: {label}: literal not found (expected '{expected}')"
        )),
    }
}

pub(crate) fn expect_code(
    report: &mut VersionReport,
    file: &str,
    label: &str,
    expected: u32,
    actual: Option<u32>,
) {
    report.checked += 1;
    match actual {
        Some(actual) if actual == expected => {}
        Some(actual) => report.issues.push(format!(
            "{file}: {label}: expected {expected}, found {actual}"
        )),
        None => report.issues.push(format!(
            "{file}: {label}: literal not found (expected {expected})"
        )),
    }
}

pub(crate) fn expect_code_against(
    report: &mut VersionReport,
    manifest_code: Option<u32>,
    file: &str,
    label: &str,
    actual: Option<u32>,
) {
    match manifest_code {
        Some(expected) => expect_code(report, file, label, expected, actual),
        None => {
            report.checked += 1;
            if actual.is_none() {
                report
                    .issues
                    .push(format!("{file}: {label}: literal not found"));
            }
        }
    }
}

/// Verifies every version literal in the repository against the master value
/// in `rust/Cargo.toml` (`[workspace.package] version`).
pub(crate) fn check_versions(root: &Path) -> VersionReport {
    let mut report = VersionReport::default();
    let Some(manifest_text) = read_repo_file(root, "rust/Cargo.toml", &mut report) else {
        return report;
    };
    let Some(master) = parse_workspace_version(&manifest_text) else {
        report
            .issues
            .push("rust/Cargo.toml: [workspace.package] version literal not found".to_string());
        return report;
    };
    let expected_pre = master
        .split_once('-')
        .map_or("", |(_, pre)| pre)
        .to_string();
    report.master = Some(master.clone());
    report.checked += 1;

    expect_str(
        &mut report,
        "rust/dx-core/src/lib.rs",
        "dx-core compiled VERSION",
        &master,
        Some(dx_core::VERSION),
    );

    if let Some(text) = read_repo_file(root, "tools/installer/DroidExtend.iss", &mut report) {
        let actual = extract_after(&text, "#define AppVer \"", "\"");
        expect_str(
            &mut report,
            "tools/installer/DroidExtend.iss",
            "AppVer",
            &master,
            actual,
        );
    }

    let mut version_code: Option<u32> = None;
    if let Some(text) = read_repo_file(root, "android/AndroidManifest.xml", &mut report) {
        let name = extract_after(&text, "android:versionName=\"", "\"");
        expect_str(
            &mut report,
            "android/AndroidManifest.xml",
            "versionName",
            &master,
            name,
        );
        let code = extract_after(&text, "android:versionCode=\"", "\"")
            .and_then(|raw| raw.parse::<u32>().ok());
        report.checked += 1;
        match code {
            Some(code) => version_code = Some(code),
            None => report.issues.push(
                "android/AndroidManifest.xml: versionCode literal not found or not a number"
                    .to_string(),
            ),
        }
    }
    report.version_code = version_code;

    if let Some(text) = read_repo_file(root, "rust/Cargo.lock", &mut report) {
        let versions: std::collections::BTreeMap<String, String> =
            parse_lock_versions(&text).into_iter().collect();
        for member in MEMBERS {
            let actual = versions.get(member).map(String::as_str);
            expect_str(&mut report, "rust/Cargo.lock", member, &master, actual);
        }
    }

    if let Some(text) = read_repo_file(root, "rust/dx-core/src/version.rs", &mut report) {
        let parsed = extract_after(&text, "assert_eq!(current, parse(\"", "\"");
        expect_str(
            &mut report,
            "rust/dx-core/src/version.rs",
            "current parse assertion",
            &master,
            parsed,
        );
        let pre = extract_after(&text, "assert_eq!(current.pre, \"", "\"");
        expect_str(
            &mut report,
            "rust/dx-core/src/version.rs",
            "current.pre assertion",
            &expected_pre,
            pre,
        );
    }

    if let Some(text) = read_repo_file(root, "rust/dx-core/tests/stage1_contract.rs", &mut report) {
        let ver = extract_after(&text, "assert_eq!(dx_core::VERSION, \"", "\"");
        expect_str(
            &mut report,
            "rust/dx-core/tests/stage1_contract.rs",
            "dx_core::VERSION assertion",
            &master,
            ver,
        );
        let parsed = extract_after(&text, "Version::parse(\"", "\").expect(\"parse current\")");
        expect_str(
            &mut report,
            "rust/dx-core/tests/stage1_contract.rs",
            "Version::parse current assertion",
            &master,
            parsed,
        );
    }

    if let Some(text) = read_repo_file(root, "rust/dx-device/tests/stage2_contract.rs", &mut report)
    {
        let code_actual =
            extract_near_before(&text, "\"dist/DroidExtend.apk versionCode\"", "Some(", ")")
                .and_then(|raw| raw.parse::<u32>().ok());
        expect_code_against(
            &mut report,
            version_code,
            "rust/dx-device/tests/stage2_contract.rs",
            "dist/DroidExtend.apk versionCode",
            code_actual,
        );
        let name_actual = extract_near_before(
            &text,
            "\"dist/DroidExtend.apk versionName\"",
            "Some(\"",
            "\"",
        );
        expect_str(
            &mut report,
            "rust/dx-device/tests/stage2_contract.rs",
            "dist/DroidExtend.apk versionName",
            &master,
            name_actual,
        );
    }

    if let Some(text) = read_repo_file(root, "rust/dx-device/src/apk/tests.rs", &mut report) {
        match extract_apk_tests(&text) {
            Some((code, name)) => {
                expect_code_against(
                    &mut report,
                    version_code,
                    "rust/dx-device/src/apk/tests.rs",
                    "read_apk_version(&apk) versionCode",
                    Some(code),
                );
                expect_str(
                    &mut report,
                    "rust/dx-device/src/apk/tests.rs",
                    "read_apk_version(&apk) versionName",
                    &master,
                    Some(name),
                );
            }
            None => {
                report.checked += 1;
                report.issues.push(
                    "rust/dx-device/src/apk/tests.rs: read_apk_version(&apk) oracle not found"
                        .to_string(),
                );
            }
        }
    }

    check_protocol_versions(root, &mut report);

    report
}

/// Verifies the protocol version literals against the single source of truth
/// in `rust/dx-engine-protocol/src/version.rs`. The protocol version is
/// independent of the application version (D9), so `set-version` must not
/// rewrite it; instead every place that spells it out must agree with the
/// constants and with the support window.
fn check_protocol_versions(root: &Path, report: &mut VersionReport) {
    const SOURCE: &str = "rust/dx-engine-protocol/src/version.rs";
    let Some(text) = read_repo_file(root, SOURCE, report) else {
        return;
    };
    let parse_const = |report: &mut VersionReport, name: &str| -> Option<u16> {
        let prefix = format!("pub const {name}: u16 = ");
        let raw = extract_after(&text, &prefix, ";");
        let value = raw.and_then(|raw| raw.trim().parse::<u16>().ok());
        if value.is_none() {
            report.issues.push(format!(
                "{SOURCE}: constant {name} literal not found or not a number"
            ));
        }
        value
    };
    let major = parse_const(report, "PROTOCOL_MAJOR");
    let minor = parse_const(report, "PROTOCOL_MINOR");
    let min_minor = parse_const(report, "SUPPORTED_MIN_MINOR");
    let max_minor = parse_const(report, "SUPPORTED_MAX_MINOR");
    let (Some(major), Some(minor), Some(min_minor), Some(max_minor)) =
        (major, minor, min_minor, max_minor)
    else {
        return;
    };
    let version = format!("{major}.{minor}");
    let arguments = format!("{major}, {minor}");

    expect_str(
        report,
        SOURCE,
        "PROTOCOL_VERSION test assertion",
        &arguments,
        extract_after(
            &text,
            "assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(",
            "));",
        ),
    );

    if let Some(lib) = read_repo_file(root, "rust/dx-engine-protocol/src/lib.rs", report) {
        expect_str(
            report,
            "rust/dx-engine-protocol/src/lib.rs",
            "stability test protocol_version",
            &arguments,
            extract_after(
                &lib,
                "assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(",
                "));",
            ),
        );
    }

    if let Some(envelope) = read_repo_file(root, "rust/dx-engine-protocol/src/envelope.rs", report)
    {
        expect_str(
            report,
            "rust/dx-engine-protocol/src/envelope.rs",
            "wire protocol_version assertion",
            &version,
            extract_after(
                &envelope,
                "assert_eq!(raw[\"protocol_version\"], \"",
                "\");",
            ),
        );
    }

    let window =
        format!("SupportWindow{{major: {major}, min_minor: {min_minor}, max_minor: {max_minor}}}");
    for doc in ["docs/ENGINE_PROTOCOL.md", "docs/ENGINE_PROTOCOL.en.md"] {
        if let Some(text) = read_repo_file(root, doc, report) {
            expect_str(
                report,
                doc,
                "PROTOCOL_VERSION constant",
                &version,
                extract_after(&text, "`PROTOCOL_VERSION = ", "`"),
            );
            expect_str(
                report,
                doc,
                "PROTOCOL_MAJOR constant",
                &major.to_string(),
                extract_after(&text, "`PROTOCOL_MAJOR = ", "`"),
            );
            expect_str(
                report,
                doc,
                "PROTOCOL_MINOR constant",
                &minor.to_string(),
                extract_after(&text, "`PROTOCOL_MINOR = ", "`"),
            );
            expect_str(
                report,
                doc,
                "SUPPORT_WINDOW constant",
                &window,
                extract_after(&text, "`SUPPORT_WINDOW = ", "`"),
            );
        }
    }
}

pub(crate) fn render_version_report(report: &VersionReport) -> String {
    let version = report.master.as_deref().unwrap_or("<unknown>");
    let code = report
        .version_code
        .map_or_else(|| "<unknown>".to_string(), |code| code.to_string());
    let mut lines: Vec<String> = Vec::new();
    if report.is_ok() {
        lines.push(format!(
            "version check: PASS ({version}, versionCode {code}, {} literals checked)",
            report.checked
        ));
    } else {
        lines.push(format!(
            "version check: FAILED ({} literals checked, {} issue(s); master {version}, versionCode {code})",
            report.checked,
            report.issues.len()
        ));
        for issue in &report.issues {
            lines.push(format!("  - {issue}"));
        }
    }
    lines.join("\n") + "\n"
}

fn cmd_verify_version() -> Result<bool, String> {
    let root = repo_root()?;
    let report = check_versions(&root);
    print!("{}", render_version_report(&report));
    Ok(report.is_ok())
}

// ---- hashing ----

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Minimal FIPS 180-4 SHA-256 (no external crates are available offline).
#[allow(clippy::needless_range_loop)]
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = Vec::with_capacity(data.len() + 72);
    message.extend_from_slice(data);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileDigest {
    path: String,
    size: u64,
    sha256: String,
}

pub(crate) fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn display_rel_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = text.strip_prefix("./") {
        stripped.to_string()
    } else {
        text
    }
}

pub(crate) fn path_for_report(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => display_rel_path(rel),
        Err(_) => display_rel_path(path),
    }
}

pub(crate) fn resolve_target(root: &Path, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn collect_hash_files(target: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let meta = std::fs::metadata(target)
        .map_err(|err| format!("cannot stat {}: {err}", target.display()))?;
    if meta.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(target)
            .map_err(|err| format!("cannot read directory {}: {err}", target.display()))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        for entry in entries {
            collect_hash_files(&entry, out)?;
        }
    } else if meta.is_file() {
        out.push(target.to_path_buf());
    }
    Ok(())
}

fn digest_file(root: &Path, path: &Path) -> Result<FileDigest, String> {
    let display = path_for_report(root, path);
    let bytes = std::fs::read(path).map_err(|err| format!("cannot read {display}: {err}"))?;
    Ok(FileDigest {
        path: display,
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
    })
}

fn collect_files_for_args(root: &Path, raw_paths: &[String]) -> Result<Vec<FileDigest>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for raw in raw_paths {
        let target = resolve_target(root, raw);
        collect_hash_files(&target, &mut files)?;
    }
    let mut digests: Vec<FileDigest> = Vec::new();
    for path in &files {
        digests.push(digest_file(root, path)?);
    }
    digests.sort_by(|a, b| a.path.cmp(&b.path));
    digests.dedup_by(|a, b| a.path == b.path);
    Ok(digests)
}

fn render_digest_json(digest: &FileDigest) -> String {
    let name = digest
        .path
        .rsplit('/')
        .next()
        .unwrap_or(digest.path.as_str());
    format!(
        "{{\"path\":\"{}\",\"name\":\"{}\",\"size\":{},\"sha256\":\"{}\"}}",
        json_escape(&digest.path),
        json_escape(name),
        digest.size,
        digest.sha256
    )
}

fn render_digests_json(digests: &[FileDigest]) -> String {
    let items: Vec<String> = digests.iter().map(render_digest_json).collect();
    format!(
        "{{\"algorithm\":\"sha256\",\"files\":[{}]}}",
        items.join(",")
    )
}

fn run_hash_args(root: &Path, args: &[String]) -> u8 {
    let mut json = false;
    let mut raw_paths: Vec<String> = Vec::new();
    for arg in args {
        if arg == "--json" {
            json = true;
        } else if arg.starts_with("--") {
            eprintln!("xtask: unknown option '{arg}'");
            return 2;
        } else {
            raw_paths.push(arg.clone());
        }
    }
    if raw_paths.is_empty() {
        eprintln!("xtask: hash requires at least one file or directory");
        return 2;
    }
    let digests = match collect_files_for_args(root, &raw_paths) {
        Ok(digests) => digests,
        Err(err) => {
            eprintln!("xtask: {err}");
            return 2;
        }
    };
    if json {
        println!("{}", render_digests_json(&digests));
    } else {
        for digest in &digests {
            println!("{}  {:>10}  {}", digest.sha256, digest.size, digest.path);
        }
    }
    0
}

fn cmd_hash(args: &[String]) -> u8 {
    match env::current_dir() {
        Ok(cwd) => run_hash_args(&cwd, args),
        Err(err) => {
            eprintln!("xtask: cannot read current directory: {err}");
            2
        }
    }
}

// ---- build info ----

pub(crate) fn git_commit(root: &Path) -> Option<String> {
    let git = env::var("GIT_EXE").unwrap_or_else(|_| "git".to_string());
    let output = Command::new(git)
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub(crate) fn manifest_version_code(root: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(root.join("android/AndroidManifest.xml")).ok()?;
    extract_after(&text, "android:versionCode=\"", "\"").and_then(|raw| raw.parse().ok())
}

fn run_build_info_args(root: &Path, args: &[String]) -> u8 {
    let mut out: Option<String> = None;
    let mut raw_paths: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--out" {
            index += 1;
            if index >= args.len() {
                eprintln!("xtask: --out requires a file path");
                return 2;
            }
            out = Some(args[index].clone());
        } else if arg == "--json" {
            // build-info always emits JSON; accepted for symmetry with hash.
        } else if arg.starts_with("--") {
            eprintln!("xtask: unknown option '{arg}'");
            return 2;
        } else {
            raw_paths.push(arg.to_string());
        }
        index += 1;
    }
    let digests = match collect_files_for_args(root, &raw_paths) {
        Ok(digests) => digests,
        Err(err) => {
            eprintln!("xtask: {err}");
            return 2;
        }
    };
    let code_json =
        manifest_version_code(root).map_or_else(|| "null".to_string(), |c| c.to_string());
    let commit_json = git_commit(root).map_or_else(
        || "null".to_string(),
        |c| format!("\"{}\"", json_escape(&c)),
    );
    let files_json: Vec<String> = digests.iter().map(render_digest_json).collect();
    let json = format!(
        "{{\"version\":\"{}\",\"stage\":{},\"stage_name\":\"{}\",\"version_code\":{},\"git_commit\":{},\"files\":[{}]}}",
        json_escape(dx_core::VERSION),
        dx_core::STAGE,
        json_escape(dx_core::STAGE_NAME),
        code_json,
        commit_json,
        files_json.join(",")
    );
    match out {
        Some(raw) => {
            let path = resolve_target(root, &raw);
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(err) = std::fs::create_dir_all(parent) {
                        eprintln!("xtask: cannot create {}: {err}", parent.display());
                        return 2;
                    }
                }
            }
            if let Err(err) = std::fs::write(&path, format!("{json}\n")) {
                eprintln!("xtask: cannot write {}: {err}", path.display());
                return 2;
            }
            println!("wrote build info to {}", path_for_report(root, &path));
        }
        None => println!("{json}"),
    }
    0
}

fn cmd_build_info(args: &[String]) -> u8 {
    // Resolve against the repository root, not the shell cwd: CI runs xtask from
    // rust/ (workspace working-directory) and build-info must still find
    // android/AndroidManifest.xml for version_code and treat file arguments as
    // repo-relative (same root as build and release).
    match repo_root() {
        Ok(root) => run_build_info_args(&root, args),
        Err(err) => {
            eprintln!("xtask: {err}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected_members() -> Vec<String> {
        MEMBERS.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn members_match_root_manifest() {
        let root = workspace_root().expect("workspace root");
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("root Cargo.toml");
        assert_eq!(parse_workspace_members(&manifest), Some(expected_members()));
    }

    #[test]
    fn manifest_version_matches_dx_core() {
        let root = workspace_root().expect("workspace root");
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("root Cargo.toml");
        assert_eq!(
            parse_workspace_version(&manifest),
            Some(dx_core::VERSION.to_string())
        );
        assert!(!dx_core::VERSION.is_empty());
    }

    #[test]
    fn parse_members_inline_array() {
        let manifest = r#"
[workspace]
resolver = "2"
members = ["dx-core", "xtask"]
"#;
        assert_eq!(
            parse_workspace_members(manifest),
            Some(vec!["dx-core".to_string(), "xtask".to_string()])
        );
    }

    #[test]
    fn parse_members_multi_line_with_comments() {
        let manifest = r#"
# comment
[workspace]
members = [
    # core first
    "dx-core",
    "dx-protocol",
]
resolver = "2"

[workspace.package]
version = "3.0.0-beta.1"
"#;
        assert_eq!(
            parse_workspace_members(manifest),
            Some(vec!["dx-core".to_string(), "dx-protocol".to_string()])
        );
        assert_eq!(
            parse_workspace_version(manifest),
            Some("3.0.0-beta.1".to_string())
        );
    }

    #[test]
    fn check_tmp_dir_is_under_target() {
        let root = Path::new("ws");
        assert_eq!(check_tmp_dir(root), root.join("target").join("xtask-tmp"));
    }

    #[test]
    fn render_version_lists_identity_and_members() {
        let text = render_version(
            "3.0.0-beta.1",
            5,
            "media-capture",
            "summary text",
            &["dx-core", "xtask"],
        );
        assert!(text.contains("version : 3.0.0-beta.1"));
        assert!(text.contains("stage   : 5 (media-capture)"));
        assert!(text.contains("summary : summary text"));
        assert!(text.contains("members : 2 (dx-core, xtask)"));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn strip_ansi_removes_color_codes() {
        assert_eq!(strip_ansi("\x1b[32mok\x1b[0m"), "ok");
        assert_eq!(strip_ansi("plain text"), "plain text");
    }

    #[test]
    fn artifact_target_name_strips_hash_and_exe() {
        assert_eq!(
            artifact_target_name(r"target\debug\deps\dx_core-0123456789abcdef.exe"),
            "dx_core"
        );
        assert_eq!(
            artifact_target_name("target/debug/deps/dx_app-0123456789abcdef"),
            "dx_app"
        );
        assert_eq!(
            artifact_target_name("target/debug/deps/dx_core-abc"),
            "dx_core-abc"
        );
    }

    #[test]
    fn parse_suite_names_handles_units_and_doctests() {
        let stderr = r#"     Running unittests src\lib.rs (target\debug\deps\dx_core-0123456789abcdef.exe)
     Running unittests src\main.rs (target\debug\deps\dx_app-0123456789abcdef.exe)
   Doc-tests dx_core"#;
        assert_eq!(
            parse_suite_names(stderr),
            vec![
                "dx_core (src/lib.rs)".to_string(),
                "dx_app (src/main.rs)".to_string(),
                "dx_core (doc-tests)".to_string(),
            ]
        );
    }

    #[test]
    fn parse_result_line_ok() {
        let line =
            "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
        assert_eq!(
            parse_result_line(line),
            Some(SuiteResult {
                outcome: RowOutcome::Ok,
                passed: 2,
                failed: 0,
                ignored: 0,
            })
        );
    }

    #[test]
    fn parse_result_line_failed() {
        let line = "test result: FAILED. 1 passed; 2 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.01s";
        assert_eq!(
            parse_result_line(line),
            Some(SuiteResult {
                outcome: RowOutcome::Failed,
                passed: 1,
                failed: 2,
                ignored: 3,
            })
        );
    }

    #[test]
    fn parse_result_line_rejects_other_output() {
        assert_eq!(parse_result_line("running 2 tests"), None);
        assert_eq!(parse_result_line("test result: something"), None);
        assert_eq!(parse_result_line(""), None);
    }

    #[test]
    fn summarize_pairs_suites_with_results() {
        let names = vec!["dx-core (src/lib.rs)".to_string()];
        let results = vec![SuiteResult {
            outcome: RowOutcome::Ok,
            passed: 2,
            failed: 0,
            ignored: 0,
        }];
        let report = summarize_pairs(&names, &results);
        assert_eq!(
            report.rows,
            vec![SuiteRow {
                name: "dx-core (src/lib.rs)".to_string(),
                outcome: RowOutcome::Ok,
                passed: 2,
                failed: 0,
                ignored: 0,
            }]
        );
        assert_eq!(report.passed(), 2);
        assert_eq!(report.failed(), 0);
        assert!(report.is_ok(Some(0)));
        let text = render_summary(&report, Some(0));
        assert!(text.contains("dx-core (src/lib.rs)"));
        assert!(text.contains("TOTAL (1 suite)"));
        assert!(text.contains("Result: PASS"));
    }

    #[test]
    fn summarize_flags_missing_result() {
        let names = vec![
            "dx-core (src/lib.rs)".to_string(),
            "dx-app (src/main.rs)".to_string(),
        ];
        let results = vec![SuiteResult {
            outcome: RowOutcome::Ok,
            passed: 2,
            failed: 0,
            ignored: 0,
        }];
        let report = summarize_pairs(&names, &results);
        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.rows[1].outcome, RowOutcome::Missing);
        assert_eq!(report.missing_suites(), 1);
        assert!(!report.is_ok(Some(0)));
        assert_eq!(exit_code_for(&report, Some(0)), 1);
        let text = render_summary(&report, Some(0));
        assert!(text.contains("NO RESULT"));
        assert!(text.contains("suites without a result: 1"));
        assert!(text.contains("Result: FAILED"));
    }

    #[test]
    fn render_summary_reports_cargo_failure_without_results() {
        let text = render_summary(&CheckReport::default(), Some(101));
        assert!(text.contains("TOTAL (0 suites)"));
        assert!(text.contains("cargo exit code 101"));
        assert!(text.contains("Result: FAILED"));
    }

    #[test]
    fn exit_code_mapping_follows_cargo() {
        let empty = CheckReport::default();
        assert_eq!(exit_code_for(&empty, Some(0)), 0);
        assert_eq!(exit_code_for(&empty, Some(101)), 101);
        assert_eq!(exit_code_for(&empty, Some(2)), 2);
        assert_eq!(exit_code_for(&empty, None), 1);
    }

    fn fixture_root(name: &str) -> PathBuf {
        let root = workspace_root().expect("workspace root");
        let dir = root.join("target").join("xtask-fixtures").join(name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("clean fixture dir");
        }
        std::fs::create_dir_all(&dir).expect("create fixture dir");
        dir
    }

    fn write_fixture_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create fixture parent");
        }
        std::fs::write(path, content).expect("write fixture file");
    }

    fn version_fixture(name: &str, code: u32) -> PathBuf {
        let root = fixture_root(name);
        let version = dx_core::VERSION;
        let pre = version.split_once('-').map_or("", |(_, p)| p);
        write_fixture_file(
            &root,
            "tools/installer/DroidExtend.iss",
            &format!("#define AppVer \"{version}\"\n"),
        );
        write_fixture_file(
            &root,
            "android/AndroidManifest.xml",
            &format!(
                "<manifest android:versionCode=\"{code}\" android:versionName=\"{version}\">\n"
            ),
        );
        write_fixture_file(
            &root,
            "rust/Cargo.toml",
            &format!("[workspace.package]\nversion = \"{version}\"\n"),
        );
        let mut lock = String::from("version = 4\n");
        for member in MEMBERS {
            lock.push_str(&format!(
                "\n[[package]]\nname = \"{member}\"\nversion = \"{version}\"\n"
            ));
        }
        lock.push_str("\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n");
        write_fixture_file(&root, "rust/Cargo.lock", &lock);
        write_fixture_file(
            &root,
            "rust/dx-core/src/version.rs",
            &format!(
                "assert_eq!(current, parse(\"{version}\"));\nassert_eq!(current.pre, \"{pre}\");\n"
            ),
        );
        write_fixture_file(
            &root,
            "rust/dx-core/tests/stage1_contract.rs",
            &format!("assert_eq!(dx_core::VERSION, \"{version}\");\nVersion::parse(\"{version}\").expect(\"parse current\");\n"),
        );
        write_fixture_file(
            &root,
            "rust/dx-device/tests/stage2_contract.rs",
            &format!("assert_eq!(got.code, Some({code}), \"dist/DroidExtend.apk versionCode\");\nassert_eq!(\n    got.name.as_deref(),\n    Some(\"{version}\"),\n    \"dist/DroidExtend.apk versionName\"\n);\n"),
        );
        write_fixture_file(
            &root,
            "rust/dx-device/src/apk/tests.rs",
            &format!(
                "assert_eq!(read_apk_version(&apk), ver(Some({code}), Some(\"{version}\")));\n"
            ),
        );
        write_fixture_file(
            &root,
            "rust/dx-engine-protocol/src/version.rs",
            "pub const PROTOCOL_MAJOR: u16 = 1;\npub const PROTOCOL_MINOR: u16 = 0;\npub const SUPPORTED_MIN_MINOR: u16 = 0;\npub const SUPPORTED_MAX_MINOR: u16 = 0;\nassert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(1, 0));\n",
        );
        write_fixture_file(
            &root,
            "rust/dx-engine-protocol/src/lib.rs",
            "assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(1, 0));\n",
        );
        write_fixture_file(
            &root,
            "rust/dx-engine-protocol/src/envelope.rs",
            "assert_eq!(raw[\"protocol_version\"], \"1.0\");\n",
        );
        let constants = "- Constants: `PROTOCOL_VERSION = 1.0`, `PROTOCOL_MAJOR = 1`, `PROTOCOL_MINOR = 0`, `SUPPORT_WINDOW = SupportWindow{major: 1, min_minor: 0, max_minor: 0}`.\n";
        write_fixture_file(&root, "docs/ENGINE_PROTOCOL.md", constants);
        write_fixture_file(&root, "docs/ENGINE_PROTOCOL.en.md", constants);
        root
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn version_fixture_passes_all_literals() {
        let root = version_fixture("version-pass", 999);
        let report = check_versions(&root);
        assert!(report.is_ok(), "issues: {:?}", report.issues);
        assert_eq!(report.checked, 39);
        assert_eq!(report.version_code, Some(999));
        let text = render_version_report(&report);
        assert!(text.starts_with("version check: PASS"));
        assert!(text.contains("39 literals checked"));
    }

    #[test]
    fn protocol_version_drift_is_reported() {
        let root = version_fixture("protocol-drift", 999);
        write_fixture_file(
            &root,
            "docs/ENGINE_PROTOCOL.md",
            "- Constants: `PROTOCOL_VERSION = 1.2`, `PROTOCOL_MAJOR = 1`, `PROTOCOL_MINOR = 0`, `SUPPORT_WINDOW = SupportWindow{major: 1, min_minor: 0, max_minor: 0}`.\n",
        );
        write_fixture_file(
            &root,
            "rust/dx-engine-protocol/src/envelope.rs",
            "assert_eq!(raw[\"protocol_version\"], \"2.0\");\n",
        );
        let report = check_versions(&root);
        assert!(!report.is_ok());
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("ENGINE_PROTOCOL.md") && i.contains("PROTOCOL_VERSION")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("envelope.rs") && i.contains("protocol_version")));
        // The application version is still consistent; only protocol literals drift.
        assert!(report.issues.iter().all(|i| !i.contains("Cargo.toml")));
    }

    #[test]
    fn missing_protocol_constants_are_reported() {
        let root = version_fixture("protocol-missing", 999);
        write_fixture_file(
            &root,
            "rust/dx-engine-protocol/src/version.rs",
            "pub const PROTOCOL_MAJOR: u16 = 1;\n",
        );
        let report = check_versions(&root);
        assert!(!report.is_ok());
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("PROTOCOL_MINOR") && i.contains("not found")));
    }

    #[test]
    fn version_drift_is_reported_per_file() {
        let root = version_fixture("version-drift", 999);
        write_fixture_file(
            &root,
            "tools/installer/DroidExtend.iss",
            "#define AppVer \"0.0.0\"\n",
        );
        write_fixture_file(
            &root,
            "android/AndroidManifest.xml",
            "<manifest android:versionCode=\"1\" android:versionName=\"0.0.0\">\n",
        );
        let report = check_versions(&root);
        assert!(!report.is_ok());
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("DroidExtend.iss") && i.contains("AppVer")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("stage2_contract.rs") && i.contains("versionCode")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("android/AndroidManifest.xml") && i.contains("versionName")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("android/AndroidManifest.xml") && i.contains("versionName")));
        let text = render_version_report(&report);
        assert!(text.starts_with("version check: FAILED"));
        assert!(text.contains("DroidExtend.iss"));
    }

    #[test]
    fn version_drift_in_lock_and_contract_tests_is_reported() {
        let root = version_fixture("version-drift-lock", 999);
        let version = dx_core::VERSION;
        let lock = std::fs::read_to_string(root.join("rust/Cargo.lock")).expect("lock");
        let stale = lock.replace(
            &format!("name = \"xtask\"\nversion = \"{version}\""),
            "name = \"xtask\"\nversion = \"0.0.1\"",
        );
        assert_ne!(stale, lock);
        write_fixture_file(&root, "rust/Cargo.lock", &stale);
        write_fixture_file(
            &root,
            "rust/dx-device/tests/stage2_contract.rs",
            &format!("assert_eq!(got.code, Some(1), \"dist/DroidExtend.apk versionCode\");\nassert_eq!(\n    got.name.as_deref(),\n    Some(\"{version}\"),\n    \"dist/DroidExtend.apk versionName\"\n);\n"),
        );
        let report = check_versions(&root);
        assert!(!report.is_ok());
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("rust/Cargo.lock") && i.contains("xtask")));
        assert!(report
            .issues
            .iter()
            .any(|i| i.contains("stage2_contract.rs") && i.contains("versionCode")));
    }

    #[test]
    fn real_repository_versions_are_consistent() {
        let root = repo_root().expect("repo root");
        let report = check_versions(&root);
        assert!(report.is_ok(), "issues: {:?}", report.issues);
        assert_eq!(report.master.as_deref(), Some(dx_core::VERSION));
    }

    #[test]
    fn parse_lock_versions_extracts_all_packages() {
        let lock = "version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\ndependencies = [\n \"x\",\n]\n\n[[package]]\nname = \"dx-core\"\nversion = \"9.9.9\"\n";
        assert_eq!(
            parse_lock_versions(lock),
            vec![
                ("serde".to_string(), "1.0.0".to_string()),
                ("dx-core".to_string(), "9.9.9".to_string())
            ]
        );
    }

    #[test]
    fn extract_near_before_handles_multiline_assertions() {
        let text = "assert_eq!(got.code, Some(72), \"dist/DroidExtend.apk versionCode\");";
        assert_eq!(
            extract_near_before(text, "\"dist/DroidExtend.apk versionCode\"", "Some(", ")"),
            Some("72")
        );
        let text = "assert_eq!(\n    got.name.as_deref(),\n    Some(\"3.0.0-beta.7\"),\n    \"dist/DroidExtend.apk versionName\"\n);";
        assert_eq!(
            extract_near_before(
                text,
                "\"dist/DroidExtend.apk versionName\"",
                "Some(\"",
                "\""
            ),
            Some("3.0.0-beta.7")
        );
        assert_eq!(extract_near_before("nothing", "marker", "Some(", ")"), None);
    }

    #[test]
    fn extract_apk_tests_and_device_interop() {
        let apk = "assert_eq!(read_apk_version(&apk), ver(Some(72), Some(\"3.0.0-beta.7\")));";
        assert_eq!(extract_apk_tests(apk), Some((72, "3.0.0-beta.7")));
        assert_eq!(extract_apk_tests("nothing"), None);
        let interop =
            "self.assertEqual(host_apkver.read_apk_version(DIST_APKS[0]), (72, \"3.0.0-beta.7\"))";
        assert_eq!(extract_device_interop(interop), Some((72, "3.0.0-beta.7")));
        assert_eq!(extract_device_interop("nothing"), None);
    }

    #[test]
    fn json_escape_handles_special_characters() {
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
        assert_eq!(json_escape("plain"), "plain");
    }

    #[test]
    fn hash_directory_digests_files_recursively() {
        let root = fixture_root("hash-dir");
        write_fixture_file(&root, "b.txt", "abc");
        write_fixture_file(&root, "sub/a.txt", "hello");
        let digests = collect_files_for_args(&root, &[".".to_string()]).expect("digest");
        assert_eq!(digests.len(), 2);
        assert_eq!(digests[0].path, "b.txt");
        assert_eq!(digests[0].size, 3);
        assert_eq!(digests[0].sha256, sha256_hex(b"abc"));
        assert_eq!(digests[1].path, "sub/a.txt");
        assert_eq!(digests[1].sha256, sha256_hex(b"hello"));
        let json = render_digests_json(&digests);
        assert!(json.contains("\"algorithm\":\"sha256\""));
        assert!(json.contains("\"name\":\"a.txt\""));
    }

    #[test]
    fn hash_command_exit_codes() {
        let root = fixture_root("hash-codes");
        write_fixture_file(&root, "a.bin", "abc");
        assert_eq!(
            run_hash_args(&root, &["a.bin".to_string(), "--json".to_string()]),
            0
        );
        assert_eq!(run_hash_args(&root, &["--nope".to_string()]), 2);
        assert_eq!(run_hash_args(&root, &[]), 2);
        assert_eq!(run_hash_args(&root, &["missing.bin".to_string()]), 2);
    }

    #[test]
    fn build_info_out_writes_json() {
        let root = version_fixture("build-info", 999);
        write_fixture_file(&root, "artifacts/a.txt", "abc");
        let code = run_build_info_args(
            &root,
            &[
                "--out".to_string(),
                "info/build.json".to_string(),
                "artifacts/a.txt".to_string(),
            ],
        );
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(root.join("info/build.json")).expect("build info");
        assert!(text.contains("\"version\":\""));
        assert!(text.contains("\"version_code\":999"));
        assert!(text.contains("\"files\":[{\"path\":\"artifacts/a.txt\""));
        assert!(text.contains(dx_core::STAGE_NAME));
        assert_eq!(run_build_info_args(&root, &["--out".to_string()]), 2);
    }

    #[test]
    fn build_info_from_rust_workspace_cwd_uses_repo_root() {
        let root = repo_root().expect("repo root");
        let expected_code = manifest_version_code(&root).expect("real manifest versionCode");
        let tmp = version_fixture("build-info-cwd", 0);
        let out = tmp.join("info/build.json");
        let previous = env::current_dir().expect("cwd");
        env::set_current_dir(workspace_root().expect("rust workspace"))
            .expect("chdir rust workspace");
        let code = cmd_build_info(&[
            "--out".to_string(),
            out.to_string_lossy().into_owned(),
            "rust/Cargo.toml".to_string(),
        ]);
        let restored = env::set_current_dir(&previous);
        assert!(restored.is_ok(), "restore cwd");
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&out).expect("build info output");
        assert!(
            text.contains(&format!("\"version_code\":{expected_code}")),
            "expected version_code {expected_code} in {text}"
        );
        assert!(text.contains("\"path\":\"rust/Cargo.toml\""), "{text}");
        assert!(text.contains(dx_core::STAGE_NAME));
    }

    #[test]
    fn usage_documents_stage11_commands() {
        assert!(USAGE.contains("stage 11"));
        for command in [
            "version",
            "verify-version",
            "hash",
            "build-info",
            "build",
            "set-version",
            "bump",
            "release",
            "auto-release",
            "check",
        ] {
            assert!(USAGE.contains(command), "missing {command}");
        }
        for flag in [
            "--bump",
            "--notes",
            "--message",
            "--prerelease",
            "--branch",
            "--asset",
            "--next",
            "--no-bump",
            "--no-build",
            "--skip-gates",
            "--summary",
        ] {
            assert!(USAGE.contains(flag), "missing {flag}");
        }
    }
}
