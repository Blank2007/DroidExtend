//! Stage 11 packaging, installer and repository-state static checks.
//!
//! Ported from the stage 9 Python suite `tests/test_stage9_packaging.py` and
//! adapted to the stage 11 architecture: the Python build/release tools are
//! gone and `rust/xtask` builds, versions and publishes everything natively.
//! These checks do not need admin rights and do not build anything.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives under rust/")
        .parent()
        .expect("rust/ lives under the repository root")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()))
}

/// Text of one `[Section]` of an Inno Setup script, up to the next section
/// header (`[Code]`, `[UninstallRun]`, ...).
fn section(text: &str, name: &str) -> String {
    let header = format!("[{name}]");
    let mut lines: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let is_header = trimmed.starts_with('[') && trimmed.ends_with(']');
        if is_header {
            if inside {
                break;
            }
            if trimmed == header {
                inside = true;
            }
            continue;
        }
        if inside {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// Dependency entries of a Cargo manifest, from every dependency table.
fn dependency_names(manifest: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut in_deps = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let header = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
            in_deps = matches!(
                header,
                "dependencies" | "dev-dependencies" | "build-dependencies"
            );
            continue;
        }
        if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once('=') {
            let name = key.trim().trim_matches('"').to_string();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

/// Lines of a Rust source file that are not line/doc comments.
fn code_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n")
}

/// Rust source without comments and without the file's `#[cfg(test)]` test
/// module. `pub(crate)` builder logic is what the keytool guard is about; a
/// unit test may still mention keytool when checking a missing-tool error.
fn production_code(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let cut = lines.windows(2).position(|pair| {
        pair[0].trim() == "#[cfg(test)]" && pair[1].trim_start().starts_with("mod ")
    });
    let production = match cut {
        Some(index) => lines[..index].join("\n"),
        None => lines.join("\n"),
    };
    code_lines(&production)
}

/// One step of a GitHub Actions workflow, from its `- name:` line through the
/// following lines indented deeper than the `- name:` line.
fn step_block(yml: &str, name_fragment: &str) -> String {
    let lines: Vec<&str> = yml.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with("- name:") && line.contains(name_fragment))
        .unwrap_or_else(|| panic!("step `{name_fragment}` not found in workflow"));
    let indent = lines[start].len() - lines[start].trim_start().len();
    let mut end = start + 1;
    while end < lines.len() {
        let line = lines[end];
        if !line.trim().is_empty() {
            let next_indent = line.len() - line.trim_start().len();
            if next_indent <= indent {
                break;
            }
        }
        end += 1;
    }
    lines[start..end].join("\n")
}

/// A YAML line without its trailing `#` comment.
fn yaml_code(line: &str) -> &str {
    match line.find(" #") {
        Some(position) => &line[..position],
        None => line,
    }
}

// ---------------------------------------------------------------------------
// Installer uninstall policy (stage 9).
// ---------------------------------------------------------------------------

mod iss_uninstall_policy {
    use super::*;

    const ISS: &str = "tools/installer/DroidExtend.iss";

    #[test]
    fn test_uninstall_delete_has_no_user_data_or_catch_all() {
        let iss = read(ISS);
        let deleted = section(&iss, "UninstallDelete");
        let active: Vec<&str> = deleted
            .lines()
            .filter(|line| !line.trim_start().starts_with(';'))
            .collect();
        let active = active.join("\n");
        assert!(
            active.contains("_runtime"),
            "[UninstallDelete] should clean the bundled runtime"
        );
        assert!(active.contains("tmp"), "[UninstallDelete] should clean tmp");
        for forbidden in [
            "settings.json",
            "DroidExtend.log",
            "data_dir.txt",
            "updates",
            "logs",
            "diagnostics",
            "cursor-profile.json",
            "LocalAppData",
            r"{app}\*",
        ] {
            assert!(
                !active.contains(forbidden),
                "UninstallDelete must keep {forbidden}"
            );
        }
    }

    #[test]
    fn test_confirm_uninstall_mentions_retention_and_flag() {
        let iss = read(ISS);
        for line in iss.lines() {
            if line.contains("ConfirmUninstall=") {
                assert!(
                    line.contains("DELETEUSERDATA"),
                    "ConfirmUninstall should mention DELETEUSERDATA: {line}"
                );
                assert!(
                    line.contains("%1"),
                    "ConfirmUninstall should say how much data is removed: {line}"
                );
            }
        }
    }

    #[test]
    fn test_code_section_clears_autostart() {
        let code = section(&read(ISS), "Code");
        assert!(!code.trim().is_empty(), "[Code] section missing");
        assert!(
            code.contains(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            "[Code] should remove the HKCU Run value"
        );
        assert!(
            code.contains("RegDeleteValue"),
            "[Code] should call RegDeleteValue"
        );
        assert!(
            code.contains("schtasks.exe"),
            "[Code] should remove scheduled tasks"
        );
        assert!(
            code.contains("DroidExtend"),
            "[Code] should reference DroidExtend"
        );
    }

    #[test]
    fn test_code_handles_deleteuserdata_and_never_deletes_token() {
        let code = section(&read(ISS), "Code");
        assert!(
            code.contains("/DELETEUSERDATA"),
            "[Code] should handle the opt-in /DELETEUSERDATA flag"
        );
        // A bare DeleteFile(...github.token) would violate ADR-013.
        for line in code.lines() {
            if let Some(position) = line.find("DeleteFile(") {
                assert!(
                    !line[position..].contains("github.token"),
                    "DeleteFile must never target the GitHub token (ADR-013): {line}"
                );
            }
        }
        assert!(
            code.contains("github.token"),
            "[Code] should still mention github.token (checked, never deleted)"
        );
    }

    #[test]
    fn test_uninstallrun_keeps_taskkill_and_cleanup_list() {
        let run = section(&read(ISS), "UninstallRun");
        assert!(
            run.contains("taskkill.exe"),
            "[UninstallRun] should stop DroidExtend.exe"
        );
        assert!(
            run.contains("DroidExtend.exe"),
            "[UninstallRun] should name DroidExtend.exe"
        );
        assert!(
            run.contains("uninstall-cleanup.txt"),
            "[UninstallRun] should keep the deferred cleanup script"
        );
    }

    #[test]
    fn test_code_has_no_semicolon_comments_or_const_section() {
        let code = section(&read(ISS), "Code");
        for line in code.lines() {
            assert!(
                !line.trim_start().starts_with(';'),
                "Pascal comments must use //: {line}"
            );
        }
        assert!(
            !code.lines().any(|line| line.trim() == "const"),
            "[Code] must not contain a bare `const` line"
        );
    }
}

// ---------------------------------------------------------------------------
// Installer upgrade path: tolerate the legacy 2.4.x updater's `/DIR=D:\`.
// ---------------------------------------------------------------------------

mod iss_legacy_upgrade_dir {
    use super::*;

    const ISS: &str = "tools/installer/DroidExtend.iss";

    #[test]
    fn test_initialize_wizard_recovers_unusable_legacy_dir() {
        let code = section(&read(ISS), "Code");
        assert!(
            code.contains("procedure InitializeWizard();"),
            "[Code] must define InitializeWizard to repair a malformed /DIR= value"
        );
        assert!(
            code.contains("RequestedDir := WizardForm.DirEdit.Text;"),
            "InitializeWizard must read the directory parsed from /DIR="
        );
        assert!(
            code.contains("if IsUsableInstallDir(RequestedDir) then"),
            "a usable /DIR= value must be kept untouched"
        );
        assert!(
            code.contains("FixedDir := PreviousInstallDir();"),
            "an unusable /DIR= value must fall back to the previous install directory"
        );
        assert!(
            code.contains("ExpandConstant('{localappdata}\\Programs\\{#AppName}')"),
            "without a previous install the fallback must be the default directory"
        );
        assert!(
            code.contains("WizardForm.DirEdit.Text := FixedDir;"),
            "InitializeWizard must write the repaired directory back into DirEdit"
        );
        assert!(
            code.contains("Ignoring unusable /DIR value"),
            "the fallback must be logged for upgrade diagnostics"
        );
    }

    #[test]
    fn test_dir_validation_matches_inno_install_rules() {
        let code = section(&read(ISS), "Code");
        for needle in [
            "Length(P) > 240",
            "Length(P) < 4",
            "P[2] <> ':'",
            "P[3] <> '\\'",
            "'ABCDEFGHIJKLMNOPQRSTUVWXYZ'",
            "(P[1] = '\\') and (P[2] = '\\')",
            "Pos('\\', Copy(P, 3, Length(P) - 2)) > 0",
            "StringChangeEx(P, '/', '\\', True)",
        ] {
            assert!(
                code.contains(needle),
                "[Code] directory validation should contain `{needle}`"
            );
        }
    }

    #[test]
    fn test_previous_install_dir_reads_uninstall_registry_key() {
        let code = section(&read(ISS), "Code");
        assert!(
            code.contains(r"Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1"),
            "PreviousInstallDir must read the real Inno uninstall key"
        );
        assert!(
            code.contains("'Inno Setup: App Path'"),
            "PreviousInstallDir must read the Inno Setup: App Path value"
        );
        for hive in ["HKLM64", "HKLM32", "HKCU64", "HKCU32"] {
            assert!(
                code.contains(&format!(
                    "RegQueryStringValue({hive}, Key, 'Inno Setup: App Path', Value)"
                )),
                "PreviousInstallDir must check {hive}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// APK signing key guard: the Rust builder never generates a key.
// ---------------------------------------------------------------------------

mod apk_keystore_guard {
    use super::*;

    const BUILD_RS: &str = "rust/xtask/src/build.rs";

    #[test]
    fn test_no_auto_generated_signing_key() {
        let src = read(BUILD_RS);
        assert!(
            !src.contains("-genkeypair"),
            "build.rs must not generate a signing key"
        );
        assert!(
            !src.contains("generating keystore"),
            "build.rs must not generate a keystore automatically"
        );
        assert!(
            !production_code(&src).contains("keytool"),
            "build.rs must not invoke keytool in its builder logic"
        );
    }

    #[test]
    fn test_missing_keystore_fails_with_guidance() {
        let src = read(BUILD_RS);
        for needle in [
            "signing keystore not found",
            "INSTALL_FAILED_UPDATE_INCOMPATIBLE",
            "DX_KEYSTORE",
            "--debug",
        ] {
            assert!(
                src.contains(needle),
                "build.rs should contain the missing-keystore guidance `{needle}`"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// xtask native commands and dependencies (stage 11).
// ---------------------------------------------------------------------------

mod xtask_stage11_commands {
    use super::*;

    const MAIN_RS: &str = "rust/xtask/src/main.rs";
    const CARGO_TOML: &str = "rust/xtask/Cargo.toml";
    const BUILD_RS: &str = "rust/xtask/src/build.rs";

    #[test]
    fn test_usage_documents_stage11_commands() {
        let src = read(MAIN_RS);
        assert!(
            src.to_lowercase().contains("stage 11"),
            "main.rs usage should document stage 11"
        );
        for command in [
            "verify-version",
            "hash",
            "build-info",
            "build",
            "set-version",
            "bump",
            "release",
            "auto-release",
        ] {
            assert!(
                src.contains(command),
                "main.rs should document the `{command}` command"
            );
        }
    }

    #[test]
    fn test_check_runs_version_consistency() {
        let src = read(MAIN_RS);
        let start = src
            .find("fn cmd_check")
            .expect("main.rs should define cmd_check");
        let rest = &src[start..];
        let end = rest.find("\nfn ").unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(
            body.contains("check_versions"),
            "cmd_check should call check_versions"
        );
        assert!(
            body.contains("render_version_report"),
            "cmd_check should call render_version_report"
        );
    }

    #[test]
    fn test_sha256_is_self_contained() {
        let src = read(MAIN_RS);
        assert!(
            src.to_lowercase().contains("sha256"),
            "main.rs should implement sha256 itself"
        );
        let cargo = read(CARGO_TOML);
        assert!(
            !cargo.contains("sha2"),
            "xtask must not depend on the sha2 crate"
        );
        assert!(
            !cargo.contains("ring"),
            "xtask must not depend on the ring crate"
        );
        assert_eq!(
            dependency_names(&cargo),
            vec!["dx-core", "miniz_oxide", "serde_json"],
            "xtask should depend only on dx-core, miniz_oxide and serde_json"
        );
    }

    #[test]
    fn test_build_rs_calls_native_tools() {
        let src = read(BUILD_RS);
        let lower = src.to_lowercase();
        for tool in [
            "aapt2",
            "javac",
            "r8",
            "d8",
            "zipalign",
            "apksigner",
            "iscc",
        ] {
            assert!(
                lower.contains(tool),
                "build.rs should invoke `{tool}` natively"
            );
        }
        assert!(
            lower.contains("cargo build")
                || (lower.contains("cargo") && lower.contains("\"build\"")),
            "build.rs should build the executable with `cargo build`"
        );
    }

    #[test]
    fn test_build_and_release_do_not_delegate_to_python() {
        for relative in [
            "rust/xtask/src/build.rs",
            "rust/xtask/src/release.rs",
            "rust/xtask/src/autorel.rs",
        ] {
            let code = code_lines(&read(relative)).replace('\\', "/");
            for removed in ["tools/release.py", "android/build.py", "host/version.py"] {
                assert!(
                    !code.contains(removed),
                    "{relative} must not delegate to the removed `{removed}`"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Rust CI workflow (`.github/workflows/rust.yml`).
// ---------------------------------------------------------------------------

mod rust_workflow_stage11 {
    use super::*;

    const RUST_YML: &str = ".github/workflows/rust.yml";

    #[test]
    fn test_verify_version_is_a_required_step() {
        let yml = read(RUST_YML);
        let step_name = "xtask version, consistency check and hash (stage 11)";
        assert!(
            yml.lines()
                .any(|line| line.trim() == format!("- name: {step_name}")),
            "rust.yml should have the `{step_name}` step"
        );
        let block = step_block(&yml, step_name);
        for command in [
            "cargo run -p xtask -- verify-version",
            "cargo run -p xtask -- hash",
            "cargo run -p xtask -- build-info",
        ] {
            assert!(
                block.contains(command),
                "the version step should run `{command}`:\n{block}"
            );
        }
    }

    #[test]
    fn test_no_python_commands() {
        let yml = read(RUST_YML);
        for (index, line) in yml.lines().enumerate() {
            let code = yaml_code(line).trim();
            if code.is_empty() || code.starts_with('#') {
                continue;
            }
            assert!(
                !code.to_lowercase().contains("python"),
                "rust.yml:{} must not run Python: {line}",
                index + 1
            );
        }
    }

    #[test]
    fn test_dry_run_step_is_informational() {
        let yml = read(RUST_YML);
        let block = step_block(&yml, "build/release dry-run plans");
        assert!(
            block.contains("continue-on-error: true"),
            "the dry-run step must be informational:\n{block}"
        );
        assert!(
            block.contains("--dry-run"),
            "the dry-run step should run --dry-run plans:\n{block}"
        );
        assert!(
            block.contains("release") && block.contains("build"),
            "the dry-run step should plan both builds and the release:\n{block}"
        );
        // The release plan must consume a notes file: either generated by an
        // earlier line of the same step (e.g. Out-File into $env:RUNNER_TEMP) or
        // already present in the checkout.
        let lines: Vec<&str> = block.lines().collect();
        let notes_idx = lines
            .iter()
            .position(|line| {
                line.contains("release") && line.contains("--dry-run") && line.contains("--notes")
            })
            .unwrap_or_else(|| panic!("the release dry-run should pass --notes:\n{block}"));
        let notes_arg = lines[notes_idx]
            .split("--notes")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .map(|value| value.trim_matches(|c| c == '"' || c == '\''))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| panic!("--notes should name a notes file:\n{block}"));
        let prepared_by_step = lines[..notes_idx]
            .iter()
            .any(|line| line.contains(notes_arg));
        let exists_in_checkout = root().join(notes_arg.trim_start_matches("../")).is_file();
        assert!(
            notes_idx > 0 && (prepared_by_step || exists_in_checkout),
            "--notes should point to a file created earlier in the step or present in the checkout (got `{notes_arg}`):\n{block}"
        );
    }

    #[test]
    fn test_baseline_steps_still_present() {
        let yml = read(RUST_YML);
        for needle in [
            "cargo fmt --all -- --check",
            "cargo clippy --workspace --all-targets -- -D warnings",
            "cargo test --workspace --all-targets",
            "cargo run -p xtask -- check",
        ] {
            assert!(yml.contains(needle), "rust.yml should keep `{needle}`");
        }
        let dry_run = yml
            .find("build/release dry-run plans")
            .expect("dry-run step missing");
        let check = yml
            .rfind("cargo run -p xtask -- check")
            .expect("xtask check step missing");
        assert!(
            check > dry_run,
            "`cargo run -p xtask -- check` should be the final gate after the dry-run step"
        );
    }

    #[test]
    fn test_paths_trigger_on_version_sources() {
        let yml = read(RUST_YML);
        for path in [
            "rust/**",
            "android/AndroidManifest.xml",
            "tools/installer/DroidExtend.iss",
            ".github/workflows/rust.yml",
            "tools/toolchain.lock.json",
        ] {
            assert!(
                yml.matches(path).count() >= 2,
                "rust.yml should trigger on `{path}` in both push and pull_request"
            );
        }
        for stale in [
            "host/version.py",
            "tests/__init__.py",
            "tests/test_release_notes.py",
            "tests/test_stage9_packaging.py",
            "tests/test_vdd_install_cmd.py",
        ] {
            for line in yml.lines() {
                let trimmed = line.trim_start();
                assert!(
                    !(trimmed.starts_with('-') && trimmed.contains(stale)),
                    "rust.yml paths must not trigger on the removed `{stale}`: {line}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Cross-platform CI workflow (`.github/workflows/ci.yml`).
// ---------------------------------------------------------------------------

mod ci_workflow_stage11 {
    use super::*;

    const CI_YML: &str = ".github/workflows/ci.yml";

    #[test]
    fn test_version_consistency_reads_rust_cargo_toml() {
        let yml = read(CI_YML);
        assert!(
            yml.contains("rust/Cargo.toml"),
            "ci.yml should read the master version from rust/Cargo.toml"
        );
        assert!(
            !yml.contains("host/version.py"),
            "ci.yml must not read the removed host/version.py"
        );
        assert!(
            !yml.contains("APP_VERSION"),
            "ci.yml must not look for host/version.py APP_VERSION"
        );
    }

    #[test]
    fn test_hardcoded_path_scan_skips_python_sources() {
        let yml = read(CI_YML);
        assert!(
            !yml.contains("*.py"),
            "ci.yml must not scan Python sources for hard-coded paths any more"
        );
        assert!(
            !yml.contains("host/*.py"),
            "ci.yml must not scan host Python files any more"
        );
    }

    #[test]
    fn test_android_job_keeps_compile_and_jvm_tests() {
        let yml = read(CI_YML);
        for needle in [
            "aapt2",
            "javac",
            "InputQueueTest",
            "TouchAuthTest",
            "TouchMathTest",
            "LanProtocolTest",
        ] {
            assert!(
                yml.contains(needle),
                "ci.yml android job should keep `{needle}`"
            );
        }
        assert!(
            !yml.contains("android/build.py"),
            "ci.yml comments must not reference the removed android/build.py"
        );
        assert!(
            !yml.contains("provision2.py"),
            "ci.yml comments must not reference the removed tools/provision2.py"
        );
    }
}

// ---------------------------------------------------------------------------
// Removed Python tooling and documentation (stage 11).
// ---------------------------------------------------------------------------

mod removed_python_tooling {
    use super::*;

    const REMOVED_FILES: [&str; 9] = [
        "host/version.py",
        "tools/release.py",
        "tools/auto_release.py",
        "android/build.py",
        "android/make_icon.py",
        "tests/__init__.py",
        "tests/test_release_notes.py",
        "tests/test_stage9_packaging.py",
        "tests/test_vdd_install_cmd.py",
    ];

    const DOCS: [&str; 4] = [
        "AGENTS.md",
        ".github/CONTRIBUTING.md",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/SECURITY.md",
    ];

    const FORBIDDEN_INSTRUCTIONS: [&str; 7] = [
        "python tools/release.py",
        "python tools\\release.py",
        "python tools/auto_release.py",
        "python tools\\auto_release.py",
        "python android/build.py",
        "python android\\build.py",
        "python -m unittest",
    ];

    #[test]
    fn test_python_tooling_files_are_removed() {
        for relative in REMOVED_FILES {
            let path = root().join(relative);
            assert!(
                !path.exists(),
                "{relative} should have been removed in stage 11"
            );
        }
    }

    #[test]
    fn test_agents_md_uses_cargo_xtask() {
        let agents = read("AGENTS.md");
        assert!(
            agents.contains("cargo xtask"),
            "AGENTS.md should document the cargo xtask workflow"
        );
        assert!(
            agents.contains("cargo xtask build"),
            "AGENTS.md should document building via `cargo xtask build`"
        );
        assert!(
            agents.contains("cargo xtask release") || agents.contains("cargo xtask auto-release"),
            "AGENTS.md should document releasing via `cargo xtask release` / `auto-release`"
        );
    }

    #[test]
    fn test_docs_do_not_instruct_removed_python_tools() {
        for doc in DOCS {
            let text = read(doc);
            for (index, line) in text.lines().enumerate() {
                let lowered = line.to_lowercase();
                if is_historical_note(&lowered) {
                    continue;
                }
                for needle in FORBIDDEN_INSTRUCTIONS {
                    assert!(
                        !lowered.contains(needle),
                        "{}:{} still instructs `{needle}`: {line}",
                        doc,
                        index + 1
                    );
                }
            }
        }
    }

    /// Historical notes and migration logs may name the removed Python tools;
    /// only active instructions are forbidden.
    fn is_historical_note(lowered_line: &str) -> bool {
        const MARKERS: [&str; 8] = [
            "removed",
            "no longer",
            "previously",
            "formerly",
            "used to",
            "replaced",
            "retired",
            "historical",
        ];
        MARKERS.iter().any(|marker| lowered_line.contains(marker))
    }
}
