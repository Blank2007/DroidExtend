//! Stage 9 workspace automation for the DroidExtend Rust rewrite.
//!
//! Supported commands:
//!
//! - `version`: print the workspace version, current stage and member crates.
//! - `verify-version`: check every version literal in the repository against
//!   `host/version.py` and exit non-zero on any drift.
//! - `hash <path>... [--json]`: SHA-256 digests for files or directories.
//! - `build-info [--out FILE] <path>...`: write a JSON build manifest with the
//!   version, stage, git commit and file digests.
//! - `build <apk|exe|installer|all> [--dry-run] [--json]`: thin wrapper over
//!   the existing builders; `--dry-run` only prints the plan and checks inputs.
//! - `release --dry-run --notes FILE [--version X]`: print the release plan
//!   without touching git, GitHub or the filesystem.
//! - `check`: run `cargo test --workspace --offline --no-fail-fast`, echo the
//!   raw output, then print a per-suite summary with totals. Runs
//!   `verify-version` first and fails fast on drift.
//!
//! The Python release scripts (`tools/release.py`, `tools/auto_release.py`,
//! `android/build.py`) remain the implementation of the actual build in stage
//! 9; `xtask` wraps them, verifies version/hash consistency and provides the
//! zero-side-effect dry-run surface. See docs/adr/ADR-012 and the audit report
//! (docs/, section 9.1).

use std::env;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Workspace members in declaration order; must match `[workspace].members` in
/// the root `Cargo.toml` (checked by the `members_match_root_manifest` test).
const MEMBERS: [&str; 11] = [
    "dx-core",
    "dx-protocol",
    "dx-media",
    "dx-display",
    "dx-device",
    "dx-input",
    "dx-session",
    "dx-update",
    "dx-shell",
    "dx-app",
    "xtask",
];

const USAGE: &str = r#"DroidExtend xtask (stage 9)

USAGE:
    cargo xtask <COMMAND>        (run from the rust/ directory)

COMMANDS:
    version                       Print workspace version, stage and member crates
    verify-version                Verify every version literal matches host/version.py
    hash <path>... [--json]       Print SHA-256 digests for files or directories
    build-info [--out FILE] <path>...
                                  Write a JSON build manifest (version, stage, git commit, digests)
    build <apk|exe|installer|all> [--dry-run] [--json]
                                  Build through the existing scripts; --dry-run writes nothing
    release --dry-run --notes FILE [--version X] [--prerelease]
                                  Print the release plan; only --dry-run is supported
    check                         Verify versions, then run cargo test --workspace --offline
    help                          Show this help

Stage 9 wraps the existing Python build/release pipeline; tools/release.py stays
available unchanged for comparison and for the GitHub upload steps.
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
        Some("build") => ExitCode::from(cmd_build(&args[1..])),
        Some("release") => ExitCode::from(cmd_release(&args[1..])),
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

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir.parent().ok_or_else(|| {
        format!(
            "cannot locate the workspace root from {}",
            manifest_dir.display()
        )
    })?;
    Ok(root.to_path_buf())
}

fn cargo_binary() -> String {
    env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// Workspace-local scratch directory handed to the child `cargo test` via
/// `TMP`/`TEMP` so doctests do not depend on the user's shared temp directory
/// (for example when this binary inherits a Low integrity label from a
/// sandboxed build tree on Windows). Lives under the ignored `target/` dir.
fn check_tmp_dir(root: &Path) -> PathBuf {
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

fn parse_workspace_version(manifest: &str) -> Option<String> {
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

fn repo_root() -> Result<PathBuf, String> {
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
fn extract_after<'a>(text: &'a str, prefix: &str, terminator: &str) -> Option<&'a str> {
    let start = text.find(prefix)? + prefix.len();
    let rest = &text[start..];
    let end = rest.find(terminator)?;
    Some(&rest[..end])
}

/// Extracts the text between the last prefix before marker and the next
/// terminator (used for multi-line assertions where the expected value comes
/// just before the labelled message).
fn extract_near_before<'a>(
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

fn extract_apk_tests(text: &str) -> Option<(u32, &str)> {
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

fn parse_lock_versions(lock: &str) -> Vec<(String, String)> {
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

/// Result of verifying every version literal against host/version.py.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct VersionReport {
    master: Option<String>,
    version_code: Option<u32>,
    checked: usize,
    issues: Vec<String>,
}

impl VersionReport {
    fn is_ok(&self) -> bool {
        self.master.is_some() && self.issues.is_empty()
    }
}

fn read_repo_file(root: &Path, rel: &str, report: &mut VersionReport) -> Option<String> {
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

fn expect_str(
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

fn expect_code(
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

fn expect_code_against(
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
/// in host/version.py (mirrors the tools/auto_release.py bump rules).
fn check_versions(root: &Path) -> VersionReport {
    let mut report = VersionReport::default();
    let Some(host_text) = read_repo_file(root, "host/version.py", &mut report) else {
        return report;
    };
    let Some(master) = extract_after(&host_text, "APP_VERSION = \"", "\"") else {
        report
            .issues
            .push("host/version.py: APP_VERSION literal not found".to_string());
        return report;
    };
    let master = master.to_string();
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

    if let Some(text) = read_repo_file(root, "rust/Cargo.toml", &mut report) {
        let actual = parse_workspace_version(&text);
        expect_str(
            &mut report,
            "rust/Cargo.toml",
            "[workspace.package] version",
            &master,
            actual.as_deref(),
        );
    }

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

    if let Some(text) = read_repo_file(root, "tests/test_rust_settings_interop.py", &mut report) {
        let actual = extract_after(&text, "return \"", "\"");
        expect_str(
            &mut report,
            "tests/test_rust_settings_interop.py",
            "fallback version",
            &master,
            actual,
        );
    }

    if let Some(text) = read_repo_file(root, "tests/test_rust_device_interop.py", &mut report) {
        match extract_device_interop(&text) {
            Some((code, name)) => {
                expect_code_against(
                    &mut report,
                    version_code,
                    "tests/test_rust_device_interop.py",
                    "DIST_APKS[0] versionCode",
                    Some(code),
                );
                expect_str(
                    &mut report,
                    "tests/test_rust_device_interop.py",
                    "DIST_APKS[0] versionName",
                    &master,
                    Some(name),
                );
            }
            None => {
                report.checked += 1;
                report.issues.push(
                    "tests/test_rust_device_interop.py: DIST_APKS[0] version assertion not found"
                        .to_string(),
                );
            }
        }
    }

    report
}

fn render_version_report(report: &VersionReport) -> String {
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
fn sha256_hex(data: &[u8]) -> String {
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

fn json_escape(input: &str) -> String {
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

fn display_rel_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = text.strip_prefix("./") {
        stripped.to_string()
    } else {
        text
    }
}

fn path_for_report(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => display_rel_path(rel),
        Err(_) => display_rel_path(path),
    }
}

fn resolve_target(root: &Path, raw: &str) -> PathBuf {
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

fn git_commit(root: &Path) -> Option<String> {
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

fn manifest_version_code(root: &Path) -> Option<u32> {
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

// ---- build ----

const APK_INPUTS: [&str; 9] = [
    "android/build.py",
    "android/AndroidManifest.xml",
    "android/droidextend.keystore",
    "tools/sdk/build-tools/34.0.0/aapt2.exe",
    "tools/sdk/build-tools/34.0.0/zipalign.exe",
    "tools/sdk/build-tools/34.0.0/apksigner.bat",
    "tools/sdk/build-tools/34.0.0/d8.bat",
    "tools/sdk/build-tools/r8-9.5.23.jar",
    "tools/sdk/platforms/android-34/android.jar",
];

const EXE_INPUTS: [&str; 4] = [
    "tools/release.py",
    "host/webui/main.py",
    "host/webui/web",
    "DroidExtend.ico",
];

const INSTALLER_INPUTS: [&str; 23] = [
    "tools/installer/DroidExtend.iss",
    "tools/installer/ChineseSimplified.isl",
    "DroidExtend.exe",
    "DroidExtend.ico",
    "README.md",
    "第三方组件许可.txt",
    "LICENSE",
    "_internal",
    "tools/ffmpeg/bin/ffmpeg.exe",
    "tools/native/DroidCapture.exe",
    "tools/platform-tools/adb.exe",
    "tools/platform-tools/AdbWinApi.dll",
    "tools/platform-tools/AdbWinUsbApi.dll",
    "tools/vdd_install.ps1",
    "tools/vdd_install_cmd.bat",
    "tools/vdd_signer.cer",
    "tools/vdd_uninstall.ps1",
    "tools/vdd_uninstall_cmd.bat",
    "tools/vdd/nefcon/x64/nefconw.exe",
    "tools/vdd/vdd25/VirtualDisplayDriver",
    "dist/DroidExtend.apk",
    "assets/donate/wechat.png",
    "assets/donate/alipay.png",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct BuildStep {
    target: &'static str,
    program: String,
    program_available: bool,
    args: Vec<String>,
    inputs: Vec<&'static str>,
    note: &'static str,
}

fn find_program(name: &str) -> Option<PathBuf> {
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let direct = dir.join(name);
            if direct.is_file() {
                return Some(direct);
            }
            if !name.contains('.') {
                let with_exe = dir.join(format!("{name}.exe"));
                if with_exe.is_file() {
                    return Some(with_exe);
                }
            }
        }
    }
    None
}

fn resolve_program(env_var: &str, names: &[&str]) -> (String, bool) {
    if let Some(value) = env::var_os(env_var) {
        let text = value.to_string_lossy().into_owned();
        if !text.is_empty() {
            let available = Path::new(&text).is_file() || find_program(&text).is_some();
            return (text, available);
        }
    }
    for name in names {
        if let Some(path) = find_program(name) {
            return (path.to_string_lossy().into_owned(), true);
        }
    }
    (
        names.first().copied().unwrap_or("python").to_string(),
        false,
    )
}

fn resolve_iscc() -> (String, bool) {
    if let Some(value) = env::var_os("DX_ISCC") {
        let text = value.to_string_lossy().into_owned();
        if !text.is_empty() {
            let available = Path::new(&text).is_file() || find_program(&text).is_some();
            return (text, available);
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let candidate = PathBuf::from(local)
            .join("Programs")
            .join("Inno Setup 6")
            .join("ISCC.exe");
        if candidate.is_file() {
            return (candidate.to_string_lossy().into_owned(), true);
        }
    }
    for candidate in [
        "C:\\Program Files (x86)\\Inno Setup 6\\ISCC.exe",
        "C:\\Program Files\\Inno Setup 6\\ISCC.exe",
    ] {
        if Path::new(candidate).is_file() {
            return (candidate.to_string(), true);
        }
    }
    match find_program("ISCC") {
        Some(path) => (path.to_string_lossy().into_owned(), true),
        None => ("ISCC.exe".to_string(), false),
    }
}

fn build_steps(target: &str) -> Option<Vec<BuildStep>> {
    let python = resolve_program("DX_PYTHON", &["python", "python3"]);
    let iscc = resolve_iscc();
    let steps = vec![
        BuildStep {
            target: "apk",
            program: python.0.clone(),
            program_available: python.1,
            args: vec!["android/build.py".to_string()],
            inputs: APK_INPUTS.to_vec(),
            note: "existing Android builder: aapt2, javac, d8/r8, zipalign, apksigner -> dist/DroidExtend.apk",
        },
        BuildStep {
            target: "exe",
            program: python.0.clone(),
            program_available: python.1,
            args: vec![
                "-c".to_string(),
                "import sys; sys.path.insert(0, 'tools'); import release; release.build_exe()"
                    .to_string(),
            ],
            inputs: EXE_INPUTS.to_vec(),
            note: "PyInstaller onedir build via tools/release.py -> DroidExtend.exe and _internal/",
        },
        BuildStep {
            target: "installer",
            program: iscc.0.clone(),
            program_available: iscc.1,
            args: vec!["tools/installer/DroidExtend.iss".to_string()],
            inputs: INSTALLER_INPUTS.to_vec(),
            note: "Inno Setup compile -> dist/DroidExtend-Setup-<version>.exe",
        },
    ];
    match target {
        "apk" => Some(vec![steps[0].clone()]),
        "exe" => Some(vec![steps[1].clone()]),
        "installer" => Some(vec![steps[2].clone()]),
        "all" => Some(steps),
        _ => None,
    }
}

fn render_build_plan_json(root: &Path, steps: &[BuildStep], dry_run: bool) -> String {
    let step_items: Vec<String> = steps
        .iter()
        .map(|step| {
            let input_items: Vec<String> = step
                .inputs
                .iter()
                .map(|rel| {
                    format!(
                        "{{\"path\":\"{}\",\"exists\":{}}}",
                        json_escape(rel),
                        root.join(rel).exists()
                    )
                })
                .collect();
            let args_items: Vec<String> = step
                .args
                .iter()
                .map(|arg| format!("\"{}\"", json_escape(arg)))
                .collect();
            format!(
                "{{\"target\":\"{}\",\"program\":\"{}\",\"program_available\":{},\"args\":[{}],\"inputs\":[{}],\"note\":\"{}\"}}",
                json_escape(step.target),
                json_escape(&step.program),
                step.program_available,
                args_items.join(","),
                input_items.join(","),
                json_escape(step.note)
            )
        })
        .collect();
    format!(
        "{{\"command\":\"build\",\"dry_run\":{},\"root\":\"{}\",\"steps\":[{}]}}",
        dry_run,
        json_escape(&display_rel_path(root)),
        step_items.join(",")
    )
}

fn render_build_plan_text(root: &Path, steps: &[BuildStep], dry_run: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let prefix = if dry_run { "[dry-run] " } else { "" };
    for step in steps {
        lines.push(format!(
            "{prefix}step {}: {} {}",
            step.target,
            step.program,
            step.args.join(" ")
        ));
        if !step.program_available {
            lines.push(
                "  error: program not found (set DX_PYTHON / DX_ISCC or install the tool)"
                    .to_string(),
            );
        }
        let mut missing = 0usize;
        for rel in &step.inputs {
            if !root.join(rel).exists() {
                missing += 1;
                lines.push(format!("  [MISSING] {rel}"));
            }
        }
        lines.push(format!(
            "  inputs: {} checked, {missing} missing",
            step.inputs.len()
        ));
        lines.push(format!("  note: {}", step.note));
    }
    if dry_run {
        lines.push("[dry-run] no files were written and no build command was executed".to_string());
    }
    lines.join("\n") + "\n"
}

fn build_missing_inputs(root: &Path, steps: &[BuildStep]) -> Vec<String> {
    let mut out = Vec::new();
    for step in steps {
        for rel in &step.inputs {
            if !root.join(rel).exists() {
                out.push(format!("{}:{rel}", step.target));
            }
        }
    }
    out
}

fn run_build_args(root: &Path, args: &[String]) -> u8 {
    let mut target: Option<String> = None;
    let mut dry_run = false;
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--json" => json = true,
            other if other.starts_with("--") => {
                eprintln!("xtask: unknown build option '{other}'");
                return 2;
            }
            other => {
                if target.is_some() {
                    eprintln!("xtask: build takes exactly one target (apk, exe, installer, all)");
                    return 2;
                }
                target = Some(other.to_string());
            }
        }
    }
    let Some(target) = target else {
        eprintln!("xtask: build requires a target: apk, exe, installer or all");
        return 2;
    };
    let Some(steps) = build_steps(&target) else {
        eprintln!("xtask: unknown build target '{target}' (expected apk, exe, installer or all)");
        return 2;
    };
    if json {
        println!("{}", render_build_plan_json(root, &steps, dry_run));
    } else {
        print!("{}", render_build_plan_text(root, &steps, dry_run));
    }
    let missing_programs: Vec<String> = steps
        .iter()
        .filter(|step| !step.program_available)
        .map(|step| step.program.clone())
        .collect();
    let missing_inputs = build_missing_inputs(root, &steps);
    if dry_run {
        if !missing_programs.is_empty() || !missing_inputs.is_empty() {
            if !json {
                for program in &missing_programs {
                    eprintln!("xtask: required program not found: {program}");
                }
                if !missing_inputs.is_empty() {
                    eprintln!(
                        "xtask: {} required input(s) missing: {}",
                        missing_inputs.len(),
                        missing_inputs.join(", ")
                    );
                }
            }
            return 1;
        }
        return 0;
    }
    if !missing_programs.is_empty() {
        eprintln!(
            "xtask: required program not found: {}",
            missing_programs.join(", ")
        );
        return 2;
    }
    if !missing_inputs.is_empty() {
        eprintln!("xtask: missing build inputs: {}", missing_inputs.join(", "));
        return 2;
    }
    for step in &steps {
        let mut command = Command::new(&step.program);
        command.args(&step.args).current_dir(root);
        if let Ok(git) = env::var("GIT_EXE") {
            command.env("GIT_EXE", git);
        }
        if !json {
            eprintln!(
                "xtask: running {}: {} {}",
                step.target,
                step.program,
                step.args.join(" ")
            );
        }
        match command.status() {
            Ok(status) if status.success() => {}
            Ok(status) => {
                let code = status.code().unwrap_or(1);
                eprintln!(
                    "xtask: build step {} failed with exit code {code}",
                    step.target
                );
                return u8::try_from(code).unwrap_or(1);
            }
            Err(err) => {
                eprintln!("xtask: failed to run {}: {err}", step.program);
                return 2;
            }
        }
    }
    0
}

fn cmd_build(args: &[String]) -> u8 {
    match repo_root() {
        Ok(root) => run_build_args(&root, args),
        Err(err) => {
            eprintln!("xtask: {err}");
            2
        }
    }
}

// ---- release ----

fn run_release_args(root: &Path, base: &Path, args: &[String]) -> u8 {
    let mut dry_run = false;
    let mut notes: Option<String> = None;
    let mut version_arg: Option<String> = None;
    let mut prerelease = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dry-run" => dry_run = true,
            "--prerelease" => prerelease = true,
            "--notes" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("xtask: --notes requires a file path");
                    return 2;
                }
                notes = Some(args[index].clone());
            }
            "--version" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("xtask: --version requires a version string");
                    return 2;
                }
                version_arg = Some(args[index].clone());
            }
            other => {
                eprintln!("xtask: unknown release argument '{other}'");
                return 2;
            }
        }
        index += 1;
    }
    if !dry_run {
        eprintln!(
            "xtask: only 'release --dry-run' is implemented in stage 9; use tools/release.py or tools/auto_release.py for a real release"
        );
        return 2;
    }
    let report = check_versions(root);
    let master = report.master.clone();
    let version_mismatch =
        matches!((&version_arg, &master), (Some(requested), Some(current)) if requested != current);
    let version = match version_arg {
        Some(requested) => requested,
        None => master.clone().unwrap_or_else(|| "<unknown>".to_string()),
    };
    let notes_path = notes.map(|raw| resolve_target(base, &raw));
    let mut notes_ok = false;
    let mut notes_line = "not provided (--notes FILE is required)".to_string();
    let mut notes_missing = false;
    if let Some(path) = &notes_path {
        let display = path_for_report(base, path);
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let lines = text.lines().count();
                let bytes = text.len();
                notes_ok = lines > 0 && bytes > 0;
                notes_line = format!(
                    "{display} (exists, {lines} lines, {bytes} bytes){}",
                    if notes_ok { "" } else { " [EMPTY]" }
                );
                if !notes_ok {
                    notes_missing = true;
                }
            }
            Err(err) => {
                notes_line = format!("{display} [MISSING: {err}]");
                notes_missing = true;
            }
        }
    } else {
        notes_missing = true;
    }
    let artifacts = [
        ("dist/DroidExtend.apk", root.join("dist/DroidExtend.apk")),
        (
            "dist/DroidExtend-Setup-<version>.exe",
            root.join(format!("dist/DroidExtend-Setup-{version}.exe")),
        ),
    ];
    let is_prerelease_version = version.contains('-');
    let mut lines: Vec<String> = Vec::new();
    lines.push("[dry-run] xtask release plan".to_string());
    lines.push(format!("  version        : {version}"));
    if version_mismatch {
        lines.push(format!(
            "  note           : host/version.py currently says {} (a bump is required before the real release)",
            master.as_deref().unwrap_or("<unknown>")
        ));
    }
    lines.push(format!("  tag            : v{version}"));
    lines.push(format!(
        "  prerelease     : {}{}",
        prerelease || is_prerelease_version,
        if prerelease || is_prerelease_version {
            " (beta/prerelease body: exactly three warning lines, see AGENTS.md)"
        } else {
            ""
        }
    ));
    lines.push(format!("  notes file     : {notes_line}"));
    let report_text = render_version_report(&report);
    for (i, line) in report_text.trim_end().lines().enumerate() {
        if i == 0 {
            lines.push(format!("  version check  : {line}"));
        } else {
            lines.push(format!("                   {line}"));
        }
    }
    lines.push("  artifacts      :".to_string());
    for (label, path) in &artifacts {
        let display = label.replace("<version>", &version);
        lines.push(format!(
            "    {display} [{}]",
            if path.exists() { "present" } else { "MISSING" }
        ));
    }
    lines.push(
        "  delegate       : python tools/release.py --prerelease --dry-run --notes <file> (plan only; not executed)"
            .to_string(),
    );
    lines.push(
        "[dry-run] no files were written; no git, gh or network commands were run".to_string(),
    );
    print!("{}", lines.join("\n") + "\n");
    if notes_missing {
        eprintln!("xtask: warning: release notes file is missing or was not provided");
    } else if !notes_ok {
        eprintln!("xtask: warning: release notes are empty");
    }
    if !report.is_ok() {
        eprintln!("xtask: warning: version consistency check failed");
    }
    0
}

fn cmd_release(args: &[String]) -> u8 {
    let root = match repo_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("xtask: {err}");
            return 2;
        }
    };
    let base = env::current_dir().unwrap_or_else(|_| root.clone());
    run_release_args(&root, &base, args)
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
            "host/version.py",
            &format!("APP_VERSION = \"{version}\"\nAPP_DATE = \"2026-12-19\"\n"),
        );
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
            "tests/test_rust_settings_interop.py",
            &format!("def host_version():\n    if True:\n        return \"{version}\", 6, \"input-touch\"\n"),
        );
        write_fixture_file(
            &root,
            "tests/test_rust_device_interop.py",
            &format!("self.assertEqual(host_apkver.read_apk_version(DIST_APKS[0]), ({code}, \"{version}\"))\n"),
        );
        root
    }

    fn snapshot_walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .expect("read dir")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        for path in entries {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                out.push(format!("d {rel}"));
                snapshot_walk(base, &path, out);
            } else {
                let bytes = std::fs::read(&path).unwrap_or_default();
                out.push(format!("f {rel} {} {}", bytes.len(), sha256_hex(&bytes)));
            }
        }
    }

    fn snapshot_dir(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        snapshot_walk(root, root, &mut out);
        out.sort();
        out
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
        assert_eq!(report.checked, 28);
        assert_eq!(report.version_code, Some(999));
        let text = render_version_report(&report);
        assert!(text.starts_with("version check: PASS"));
        assert!(text.contains("28 literals checked"));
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
    fn build_unknown_target_and_bad_args_return_two() {
        let root = fixture_root("build-unknown");
        assert_eq!(
            run_build_args(&root, &["zip".to_string(), "--dry-run".to_string()]),
            2
        );
        assert_eq!(run_build_args(&root, &["--dry-run".to_string()]), 2);
        assert_eq!(
            run_build_args(&root, &["apk".to_string(), "exe".to_string()]),
            2
        );
        assert_eq!(
            run_build_args(&root, &["apk".to_string(), "--weird".to_string()]),
            2
        );
    }

    #[test]
    fn build_steps_cover_expected_commands() {
        let apk = build_steps("apk").expect("apk");
        assert_eq!(apk.len(), 1);
        assert_eq!(apk[0].target, "apk");
        assert!(apk[0].args.iter().any(|a| a == "android/build.py"));
        let exe = build_steps("exe").expect("exe");
        assert!(exe[0]
            .args
            .iter()
            .any(|a| a.contains("release.build_exe()")));
        let installer = build_steps("installer").expect("installer");
        assert!(installer[0]
            .args
            .iter()
            .any(|a| a == "tools/installer/DroidExtend.iss"));
        let all = build_steps("all").expect("all");
        assert_eq!(
            all.iter().map(|step| step.target).collect::<Vec<_>>(),
            vec!["apk", "exe", "installer"]
        );
        assert!(all.iter().all(|step| !step.inputs.is_empty()));
        assert!(build_steps("nope").is_none());
    }

    #[test]
    fn build_dry_run_has_zero_side_effects() {
        let root = fixture_root("build-dry-run");
        write_fixture_file(&root, "android/build.py", "");
        write_fixture_file(&root, "host/webui/main.py", "");
        let before = snapshot_dir(&root);
        let code = run_build_args(&root, &["all".to_string(), "--dry-run".to_string()]);
        assert_eq!(code, 1);
        assert_eq!(before, snapshot_dir(&root));
        assert!(!root.join("dist").exists());
        assert!(!root.join("tools/pybuild").exists());
    }

    #[test]
    fn release_dry_run_has_zero_side_effects() {
        let root = version_fixture("release-dry-run", 999);
        write_fixture_file(&root, "notes.md", "line one\nline two\n");
        let before = snapshot_dir(&root);
        let code = run_release_args(
            &root,
            &root,
            &[
                "--dry-run".to_string(),
                "--notes".to_string(),
                "notes.md".to_string(),
            ],
        );
        assert_eq!(code, 0);
        assert_eq!(before, snapshot_dir(&root));
        let code = run_release_args(
            &root,
            &root,
            &[
                "--dry-run".to_string(),
                "--notes".to_string(),
                "missing.md".to_string(),
                "--version".to_string(),
                "9.9.9".to_string(),
            ],
        );
        assert_eq!(code, 0);
        assert_eq!(before, snapshot_dir(&root));
    }

    #[test]
    fn release_requires_dry_run_flag() {
        let root = fixture_root("release-live");
        assert_eq!(
            run_release_args(
                &root,
                &root,
                &["--notes".to_string(), "notes.md".to_string()]
            ),
            2
        );
        assert_eq!(
            run_release_args(&root, &root, &["--dry-run".to_string()]),
            0
        );
        assert_eq!(
            run_release_args(
                &root,
                &root,
                &["--dry-run".to_string(), "--bad".to_string()]
            ),
            2
        );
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
    fn usage_documents_stage9_commands() {
        assert!(USAGE.contains("stage 9"));
        for command in [
            "version",
            "verify-version",
            "hash",
            "build-info",
            "build",
            "release",
            "check",
        ] {
            assert!(USAGE.contains(command), "missing {command}");
        }
    }
}
