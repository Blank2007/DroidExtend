//! Build script of `dx-core`: injects the git commit of the built tree.
//!
//! The commit is exposed as [`dx_core::BUILD_COMMIT`](crate) and printed by
//! both executables' `--version` output. Resolution order:
//!
//! 1. the `DX_BUILD_COMMIT` environment variable (set by `cargo xtask build`);
//! 2. `git rev-parse --short=12 HEAD` run in the crate directory;
//! 3. `unknown` when neither is available (for example a source archive).
//!
//! The script is silent on failure: a build without git information must
//! still succeed.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Length of the abbreviated commit hash (`git rev-parse --short=12`).
const SHORT_COMMIT_LEN: usize = 12;

fn main() {
    println!("cargo:rerun-if-env-changed=DX_BUILD_COMMIT");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    watch_git_head(&manifest_dir);
    let commit = std::env::var("DX_BUILD_COMMIT")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| git_commit(&manifest_dir));
    println!("cargo:rustc-env=DX_BUILD_COMMIT={commit}");
}

/// Re-runs the script when HEAD or the branch it points at changes, so a new
/// commit is picked up without `cargo clean`.
fn watch_git_head(manifest_dir: &Path) {
    let Some(git_dir) = git_output(manifest_dir, &["rev-parse", "--git-dir"]) else {
        return;
    };
    let git_dir = resolve_git_dir(manifest_dir, &git_dir);
    println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
    if let Ok(head) = std::fs::read_to_string(git_dir.join("HEAD")) {
        if let Some(ref_name) = head.trim().strip_prefix("ref: ") {
            println!(
                "cargo:rerun-if-changed={}",
                git_dir.join(ref_name).display()
            );
        }
    }
}

/// Resolves `git rev-parse --git-dir` relative to the crate directory.
fn resolve_git_dir(manifest_dir: &Path, raw: &str) -> PathBuf {
    let path = PathBuf::from(raw.trim());
    if path.is_absolute() {
        path
    } else {
        manifest_dir.join(path)
    }
}

/// Returns `git rev-parse --short=12 HEAD`, or `unknown` without git.
fn git_commit(manifest_dir: &Path) -> String {
    let raw = git_output(manifest_dir, &["rev-parse", "--short=12", "HEAD"]).unwrap_or_default();
    let short: String = raw
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_hexdigit())
        .take(SHORT_COMMIT_LEN)
        .collect();
    if short.is_empty() {
        "unknown".to_string()
    } else {
        short
    }
}

/// Runs `git` in `manifest_dir` and returns its stdout on success.
fn git_output(manifest_dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(manifest_dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}
