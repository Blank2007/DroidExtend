//! Stage 3 workspace automation for the DroidExtend Rust rewrite.
//!
//! Supported commands:
//!
//! - `version`: print the workspace version, current stage and member crates.
//! - `check`: run `cargo test --workspace --offline --no-fail-fast`, echo the
//!   raw output, then print a per-suite summary with totals.
//!
//! `build`, `release` and `provision` arrive in later stages (stage 9
//! replaces the Python release scripts); stage 3 still leaves `tools/release.py`
//! and the existing release pipeline untouched. See the audit report (docs/, section
//! 9.1).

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

const USAGE: &str = r#"DroidExtend xtask (stage 3)

USAGE:
    cargo xtask <COMMAND>        (run from the rust/ directory)

COMMANDS:
    version    Print workspace version, stage and member crates
    check      Run cargo test --workspace --offline and summarize the results
    help       Show this help

Stage 3 still only provides version and check; build/release commands arrive in later
stages. The existing Python release pipeline is not affected.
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
            3,
            "protocol-and-session",
            "summary text",
            &["dx-core", "xtask"],
        );
        assert!(text.contains("version : 3.0.0-beta.1"));
        assert!(text.contains("stage   : 3 (protocol-and-session)"));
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
}
