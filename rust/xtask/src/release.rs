//! Version management and release pipeline (stage 11).
//!
//! `set-version`/`bump` rewrite every version literal from `rust/Cargo.toml`,
//! and `release` performs the full publication flow (commit, annotated tag,
//! push, GitHub release, asset upload, checksum table) natively in Rust.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const REPO: &str = "Blank2007/DroidExtend";
pub(crate) const API: &str = "https://api.github.com/repos/Blank2007/DroidExtend";
pub(crate) const UPLOADS: &str = "https://uploads.github.com/repos/Blank2007/DroidExtend";
pub(crate) const UA: &str = "DroidExtend-release/1.0";
/// Owner-mandated first line of every beta release body (includes U+FE0F).
pub(crate) const BETA_WARNING: &str = "⚠️极度不建议更新该beta版";
pub(crate) const BETA_WARNING_LINES: usize = 3;

/// Command-line failure with the exit code the original tools used: argument
/// errors are 2 (argparse), everything else is 1 (die).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CliError {
    Usage(String),
    Runtime(String),
}

impl CliError {
    pub(crate) fn code(&self) -> u8 {
        match self {
            CliError::Usage(_) => 2,
            CliError::Runtime(_) => 1,
        }
    }

    pub(crate) fn message(&self) -> &str {
        match self {
            CliError::Usage(msg) | CliError::Runtime(msg) => msg,
        }
    }
}

// --------------------------------------------------------------------- notes

/// True when the release page must carry the beta warning prefix.
pub(crate) fn is_beta_release(version: &str, prerelease: bool) -> bool {
    prerelease || version.to_lowercase().contains("beta")
}

/// Returns *notes* with exactly three warning lines at the very top.
pub(crate) fn ensure_beta_warning(notes: &str) -> String {
    let text = notes.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = text.split('\n').collect();
    let mut first = 0usize;
    while first < lines.len()
        && (lines[first].trim().is_empty() || lines[first].trim() == BETA_WARNING)
    {
        first += 1;
    }
    let rest = &lines[first..];
    let mut out: Vec<&str> = vec![BETA_WARNING; BETA_WARNING_LINES];
    out.extend_from_slice(rest);
    lines.clear();
    out.join("\n")
}

/// Applies the beta warning prefix when needed; returns (notes, prefixed).
pub(crate) fn normalize_release_notes(
    notes: &str,
    version: &str,
    prerelease: bool,
) -> (String, bool) {
    if !is_beta_release(version, prerelease) {
        return (notes.to_string(), false);
    }
    (ensure_beta_warning(notes), true)
}

/// First non-warning, non-empty line of the notes, without leading marks.
pub(crate) fn commit_subject_from_notes(notes: &str, fallback: &str) -> String {
    for line in notes.lines() {
        let s = line.trim();
        if s.is_empty() || s == BETA_WARNING {
            continue;
        }
        return s.trim_start_matches(['#', ' ']).trim().to_string();
    }
    fallback.to_string()
}

/// True when the notes already carry their own checksum section; the release
/// command then leaves the body untouched instead of appending a second table.
fn has_checksum_section(notes: &str) -> bool {
    notes.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("## 校验") || trimmed.starts_with("### 校验")
    })
}

// -------------------------------------------------------------------- semver

fn core_components(version: &str) -> Option<(u64, u64, u64, String)> {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, pre.to_string()),
        None => (version, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

/// Accepts `X.Y.Z` and `X.Y.Z-<prerelease>` (identifiers of ASCII letters,
/// digits and hyphens). Build metadata is intentionally rejected.
pub(crate) fn is_valid_version(version: &str) -> bool {
    if version.is_empty() || version.chars().any(char::is_whitespace) {
        return false;
    }
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    for part in parts {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        if part.len() > 1 && part.starts_with('0') {
            return false;
        }
        if part.parse::<u64>().is_err() {
            return false;
        }
    }
    if let Some(pre) = pre {
        if pre.is_empty() {
            return false;
        }
        for ident in pre.split('.') {
            if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return false;
            }
        }
    }
    true
}

/// Normalises a user-supplied version (trims, strips a leading `v`).
pub(crate) fn normalize_version_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if is_valid_version(stripped) {
        Ok(stripped.to_string())
    } else {
        Err(format!(
            "invalid version '{raw}' (expected X.Y.Z or X.Y.Z-<prerelease>)"
        ))
    }
}

/// Computes the next release version, dropping any prerelease suffix.
pub(crate) fn bump_version(version: &str, part: &str) -> Result<String, String> {
    let (major, minor, patch, _) =
        core_components(version).ok_or_else(|| format!("invalid current version '{version}'"))?;
    let (next_major, next_minor, next_patch) = match part {
        "major" => (
            major
                .checked_add(1)
                .ok_or_else(|| "version overflow".to_string())?,
            0,
            0,
        ),
        "minor" => (
            major,
            minor
                .checked_add(1)
                .ok_or_else(|| "version overflow".to_string())?,
            0,
        ),
        "patch" => (
            major,
            minor,
            patch
                .checked_add(1)
                .ok_or_else(|| "version overflow".to_string())?,
        ),
        other => {
            return Err(format!(
                "unknown bump part '{other}' (expected major, minor or patch)"
            ))
        }
    };
    Ok(format!("{next_major}.{next_minor}.{next_patch}"))
}

// ---------------------------------------------------------------- repository

fn is_repo_root(dir: &Path) -> bool {
    dir.join("rust/Cargo.toml").is_file()
        && dir.join("rust/xtask/Cargo.toml").is_file()
        && dir.join("tools/installer/DroidExtend.iss").is_file()
        && dir.join("android/AndroidManifest.xml").is_file()
}

/// Locates the repository root from the current directory (walking up), then
/// falls back to the compile-time workspace location.
pub(crate) fn detect_repo_root() -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|err| format!("cannot read current directory: {err}"))?;
    for ancestor in cwd.ancestors() {
        if is_repo_root(ancestor) {
            return Ok(ancestor.to_path_buf());
        }
    }
    let fallback = crate::repo_root()?;
    if is_repo_root(&fallback) {
        return Ok(fallback);
    }
    Err("cannot locate the repository root (expected rust/Cargo.toml, tools/installer/DroidExtend.iss and android/AndroidManifest.xml)".to_string())
}

pub(crate) fn read_workspace_version(root: &Path) -> Result<String, String> {
    let path = root.join("rust/Cargo.toml");
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    crate::parse_workspace_version(&text)
        .ok_or_else(|| format!("{}: [workspace.package] version not found", path.display()))
}

/// Resolves a user-supplied input path: absolute paths are used as-is,
/// relative paths prefer the repository root, then the current directory.
pub(crate) fn resolve_input_path(root: &Path, raw: &str) -> PathBuf {
    let raw_path = Path::new(raw);
    if raw_path.is_absolute() {
        return raw_path.to_path_buf();
    }
    let from_root = root.join(raw_path);
    if from_root.is_file() {
        return from_root;
    }
    if let Ok(cwd) = env::current_dir() {
        let from_cwd = cwd.join(raw_path);
        if from_cwd.is_file() {
            return from_cwd;
        }
    }
    from_root
}

fn display_rel(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.display().to_string(),
    }
}

// ------------------------------------------------------- version literal edits

/// Result of rewriting every version literal.
pub(crate) struct SetVersionOutcome {
    pub(crate) version: String,
    pub(crate) previous_version: String,
    pub(crate) previous_version_code: Option<u32>,
    pub(crate) version_code: Option<u32>,
    pub(crate) changed: Vec<String>,
    pub(crate) messages: Vec<String>,
    pub(crate) check: crate::VersionReport,
}

fn replace_exact(
    text: &mut String,
    old: &str,
    new: &str,
    expected: Option<usize>,
    rel: &str,
) -> Result<usize, String> {
    let count = text.matches(old).count();
    match expected {
        Some(expected) if count != expected => {
            return Err(format!(
                "expected {expected} occurrence(s) of '{old}' in {rel}, got {count}"
            ))
        }
        None if count == 0 => {
            return Err(format!(
                "expected at least 1 occurrence(s) of '{old}' in {rel}, got 0"
            ))
        }
        _ => {}
    }
    if old != new && count > 0 {
        *text = text.replace(old, new);
    }
    Ok(count)
}

/// Replaces the first double-quoted value on a line.
fn replace_first_quoted(line: &str, new_value: &str) -> Option<String> {
    let start = line.find('"')?;
    let rest = &line[start + 1..];
    let end = rest.find('"')?;
    let mut out = String::with_capacity(line.len() + new_value.len());
    out.push_str(&line[..start + 1]);
    out.push_str(new_value);
    out.push_str(&rest[end..]);
    Some(out)
}

fn unquote_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn rewrite_manifest_section_version(
    text: &str,
    section: &str,
    new_value: &str,
) -> Result<(String, bool), String> {
    let mut out = String::with_capacity(text.len());
    let mut in_section = false;
    let mut found = 0usize;
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = trimmed == section;
            out.push_str(line);
            continue;
        }
        if in_section {
            if let Some((key, _)) = trimmed.split_once('=') {
                if key.trim() == "version" {
                    found += 1;
                    let new_line = replace_first_quoted(line, new_value)
                        .ok_or_else(|| format!("Cargo.toml: malformed version line: {line}"))?;
                    if new_line != line {
                        changed = true;
                        out.push_str(&new_line);
                    } else {
                        out.push_str(line);
                    }
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    if found != 1 {
        return Err(format!(
            "rust/Cargo.toml: [{section}] version expected 1 occurrence, found {found}"
        ));
    }
    Ok((out, changed))
}

fn rewrite_lock_versions(
    text: &str,
    members: &[&str],
    new_value: &str,
) -> Result<(String, bool, usize), String> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let mut index = 0usize;
    let mut seen: HashSet<String> = HashSet::new();
    let mut changed_lines = 0usize;
    while index < lines.len() {
        if lines[index].trim() != "[[package]]" {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < lines.len() {
            let trimmed = lines[index].trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                break;
            }
            index += 1;
        }
        let end = index;
        let mut name: Option<String> = None;
        for line in &lines[start..end] {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "name" {
                    name = unquote_value(value);
                    break;
                }
            }
        }
        let Some(name) = name else { continue };
        if !members.contains(&name.as_str()) {
            continue;
        }
        seen.insert(name.clone());
        let mut found_version = false;
        for line in &mut lines[start..end] {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim() != "version" {
                continue;
            }
            found_version = true;
            if unquote_value(value).as_deref() != Some(new_value) {
                let new_line = replace_first_quoted(line, new_value).ok_or_else(|| {
                    format!("rust/Cargo.lock: malformed version line for {name}: {line}")
                })?;
                *line = new_line;
                changed_lines += 1;
            }
        }
        if !found_version {
            return Err(format!(
                "rust/Cargo.lock: package {name} has no version line"
            ));
        }
    }
    let missing: Vec<String> = members
        .iter()
        .filter(|member| !seen.contains(**member))
        .map(|member| (*member).to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "rust/Cargo.lock: missing workspace package(s): {}",
            missing.join(", ")
        ));
    }
    Ok((lines.concat(), changed_lines > 0, changed_lines))
}

fn replace_optional_assert_number(
    text: &str,
    prefix: &str,
    value: u64,
    rel: &str,
) -> Result<String, String> {
    let mut count = 0usize;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some(pos) = line.find(prefix) {
            count += 1;
            let value_start = pos + prefix.len();
            let Some(rel_end) = line[value_start..].find(')') else {
                return Err(format!("{rel}: malformed assertion: {line}"));
            };
            let number = line[value_start..value_start + rel_end].trim();
            if number.parse::<u64>().is_err() {
                return Err(format!("{rel}: unexpected assertion value in: {line}"));
            }
            out.push_str(&line[..value_start]);
            out.push_str(&value.to_string());
            out.push_str(&line[value_start + rel_end..]);
        } else {
            out.push_str(line);
        }
    }
    if count > 1 {
        return Err(format!(
            "{rel}: expected at most 1 occurrence of '{prefix}', got {count}"
        ));
    }
    Ok(out)
}

/// Locates the value written with `prefix` ... `term` immediately before
/// *marker* (whitespace, commas, closing parens/quotes allowed in between).
/// Returns (value_start, value_end, value, value_line_number).
fn marker_scoped_value(
    text: &str,
    marker: &str,
    prefix: &str,
    term: &str,
) -> Option<(usize, usize, String, usize)> {
    let marker_pos = text.find(marker)?;
    let before = &text[..marker_pos];
    let prefix_pos = before.rfind(prefix)?;
    let value_start = prefix_pos + prefix.len();
    let end_rel = text[value_start..].find(term)?;
    let value_end = value_start + end_rel;
    if value_end > marker_pos {
        return None;
    }
    let gap = &text[value_end..marker_pos];
    if !gap
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '"' | ')' | ','))
    {
        return None;
    }
    let value = text[value_start..value_end].to_string();
    let line = text[..value_start].matches('\n').count() + 1;
    Some((value_start, value_end, value, line))
}

fn replace_marker_scoped(
    text: &mut String,
    marker: &str,
    prefix: &str,
    term: &str,
    new_value: &str,
    rel: &str,
) -> Result<bool, String> {
    let Some((value_start, value_end, value, _)) = marker_scoped_value(text, marker, prefix, term)
    else {
        return Err(format!(
            "{rel}: value before marker {marker} not found or malformed"
        ));
    };
    if value == new_value {
        return Ok(false);
    }
    text.replace_range(value_start..value_end, new_value);
    Ok(true)
}

fn marker_stale_hits(
    root: &Path,
    rel: &str,
    marker: &str,
    prefix: &str,
    term: &str,
    old_value: &str,
) -> Vec<String> {
    let Ok(text) = fs::read_to_string(root.join(rel)) else {
        return Vec::new();
    };
    match marker_scoped_value(&text, marker, prefix, term) {
        Some((_, _, value, line)) if value == old_value => vec![format!("{rel}:{line}")],
        _ => Vec::new(),
    }
}

fn rewrite_version_rs(
    text: &str,
    old: &str,
    target: &str,
    rel: &str,
) -> Result<(String, bool), String> {
    let mut out = text.to_string();
    let old_pre = old.split_once('-').map_or("", |(_, pre)| pre);
    let new_pre = target.split_once('-').map_or("", |(_, pre)| pre);
    replace_exact(
        &mut out,
        &format!("assert_eq!(current, parse(\"{old}\"))"),
        &format!("assert_eq!(current, parse(\"{target}\"))"),
        Some(1),
        rel,
    )?;
    replace_exact(
        &mut out,
        &format!("assert_eq!(current.pre, \"{old_pre}\")"),
        &format!("assert_eq!(current.pre, \"{new_pre}\")"),
        Some(1),
        rel,
    )?;
    let (major, minor, patch, _) =
        core_components(target).ok_or_else(|| format!("invalid target version '{target}'"))?;
    out = replace_optional_assert_number(&out, "assert_eq!(current.major, ", major, rel)?;
    out = replace_optional_assert_number(&out, "assert_eq!(current.minor, ", minor, rel)?;
    out = replace_optional_assert_number(&out, "assert_eq!(current.patch, ", patch, rel)?;
    let new_assert = if new_pre.is_empty() {
        "assert!(!current.is_prerelease());"
    } else {
        "assert!(current.is_prerelease());"
    };
    let mut count = 0usize;
    let mut prerelease_out = String::with_capacity(out.len());
    for line in out.split_inclusive('\n') {
        if line.contains("current.is_prerelease()") {
            count += 1;
            let indent: String = line
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            // Preserve the exact line ending (LF or CRLF) so a no-op rewrite on a
            // CRLF checkout (GitHub Actions windows-latest) does not report a change.
            let ending = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            prerelease_out.push_str(&indent);
            prerelease_out.push_str(new_assert);
            prerelease_out.push_str(ending);
        } else {
            prerelease_out.push_str(line);
        }
    }
    if count > 1 {
        return Err(format!(
            "{rel}: expected at most 1 occurrence of 'current.is_prerelease()', got {count}"
        ));
    }
    out = prerelease_out;
    let changed = out != text;
    Ok((out, changed))
}

/// Rewrites every version literal in the repository to *target*.
///
/// Returns the list of modified files and messages. `android:versionCode` is
/// incremented only when the version string actually changes.
pub(crate) fn set_version(root: &Path, raw_target: &str) -> Result<SetVersionOutcome, String> {
    let target = normalize_version_input(raw_target)?;
    let old = read_workspace_version(root)?;
    let manifest_path = root.join("android/AndroidManifest.xml");
    let manifest_text = fs::read_to_string(&manifest_path)
        .map_err(|err| format!("cannot read {}: {err}", manifest_path.display()))?;
    let old_name = crate::extract_after(&manifest_text, "android:versionName=\"", "\"")
        .ok_or_else(|| "android/AndroidManifest.xml: versionName literal not found".to_string())?
        .to_string();
    let old_code: u32 = crate::extract_after(&manifest_text, "android:versionCode=\"", "\"")
        .ok_or_else(|| "android/AndroidManifest.xml: versionCode literal not found".to_string())?
        .parse()
        .map_err(|_| {
            "android/AndroidManifest.xml: versionCode literal is not a number".to_string()
        })?;
    let new_code = if old_name == target {
        old_code
    } else {
        old_code
            .checked_add(1)
            .ok_or_else(|| "android:versionCode overflow".to_string())?
    };
    let mut changed: Vec<String> = Vec::new();
    let mut messages: Vec<String> = Vec::new();

    // 1. rust/Cargo.toml [workspace.package] version
    {
        let rel = "rust/Cargo.toml";
        let path = root.join(rel);
        let text = fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let (new_text, did_change) =
            rewrite_manifest_section_version(&text, "[workspace.package]", &target)?;
        if did_change {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 2. rust/Cargo.lock: the workspace members
    {
        let rel = "rust/Cargo.lock";
        let path = root.join(rel);
        let text = fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let (new_text, did_change, count) = rewrite_lock_versions(&text, &crate::MEMBERS, &target)?;
        if did_change {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target} ({count} workspace packages)"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 3. tools/installer/DroidExtend.iss
    {
        let rel = "tools/installer/DroidExtend.iss";
        let path = root.join(rel);
        let text = fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let old_iss = crate::extract_after(&text, "#define AppVer \"", "\"")
            .ok_or_else(|| format!("{rel}: #define AppVer literal not found"))?
            .to_string();
        let original = text;
        let mut new_text = original.clone();
        replace_exact(
            &mut new_text,
            &format!("#define AppVer \"{old_iss}\""),
            &format!("#define AppVer \"{target}\""),
            Some(1),
            rel,
        )?;
        if new_text != original {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 4. android/AndroidManifest.xml
    {
        let rel = "android/AndroidManifest.xml";
        let mut new_text = manifest_text.clone();
        replace_exact(
            &mut new_text,
            &format!("android:versionName=\"{old_name}\""),
            &format!("android:versionName=\"{target}\""),
            Some(1),
            rel,
        )?;
        replace_exact(
            &mut new_text,
            &format!("android:versionCode=\"{old_code}\""),
            &format!("android:versionCode=\"{new_code}\""),
            Some(1),
            rel,
        )?;
        if new_text != manifest_text {
            fs::write(&manifest_path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!(
                "{rel} -> versionCode {new_code} / versionName {target}"
            ));
        } else {
            messages.push(format!("{rel} 已是 {target}，versionCode 不动"));
        }
    }

    // 5. rust/dx-core/src/version.rs
    {
        let rel = "rust/dx-core/src/version.rs";
        let path = root.join(rel);
        let text = fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let (new_text, did_change) = rewrite_version_rs(&text, &old, &target, rel)?;
        if did_change {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 6. rust/dx-core/tests/stage1_contract.rs
    {
        let rel = "rust/dx-core/tests/stage1_contract.rs";
        let path = root.join(rel);
        let original =
            fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let mut new_text = original.clone();
        replace_exact(
            &mut new_text,
            &format!("assert_eq!(dx_core::VERSION, \"{old}\")"),
            &format!("assert_eq!(dx_core::VERSION, \"{target}\")"),
            Some(1),
            rel,
        )?;
        replace_exact(
            &mut new_text,
            &format!("Version::parse(\"{old}\").expect(\"parse current\")"),
            &format!("Version::parse(\"{target}\").expect(\"parse current\")"),
            Some(1),
            rel,
        )?;
        // Keep the prerelease assertion in sync when moving between a beta and
        // a stable version (3.5.0-beta.4 -> 3.5.0 used to leave this stale).
        let new_pre = target.split_once('-').map_or("", |(_, pre)| pre);
        let (stale, fresh) = if new_pre.is_empty() {
            (
                "assert!(current.is_prerelease());",
                "assert!(!current.is_prerelease());",
            )
        } else {
            (
                "assert!(!current.is_prerelease());",
                "assert!(current.is_prerelease());",
            )
        };
        new_text = new_text.replace(stale, fresh);
        if new_text != original {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 7. rust/dx-device/tests/stage2_contract.rs (dist/DroidExtend.apk oracle only)
    {
        let rel = "rust/dx-device/tests/stage2_contract.rs";
        let path = root.join(rel);
        let original =
            fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let mut new_text = original.clone();
        let code_changed = replace_marker_scoped(
            &mut new_text,
            "\"dist/DroidExtend.apk versionCode\"",
            "Some(",
            ")",
            &new_code.to_string(),
            rel,
        )?;
        let name_changed = replace_marker_scoped(
            &mut new_text,
            "\"dist/DroidExtend.apk versionName\"",
            "Some(\"",
            "\"",
            &target,
            rel,
        )?;
        if code_changed || name_changed {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    // 8. rust/dx-device/src/apk/tests.rs (both read_apk_version oracles)
    {
        let rel = "rust/dx-device/src/apk/tests.rs";
        let path = root.join(rel);
        let original =
            fs::read_to_string(&path).map_err(|err| format!("cannot read {rel}: {err}"))?;
        let mut new_text = original.clone();
        replace_exact(
            &mut new_text,
            &format!("ver(Some({old_code}), Some(\"{old}\"))"),
            &format!("ver(Some({new_code}), Some(\"{target}\"))"),
            None,
            rel,
        )?;
        if new_text != original {
            fs::write(&path, new_text.as_bytes())
                .map_err(|err| format!("cannot write {rel}: {err}"))?;
            changed.push(rel.to_string());
            messages.push(format!("{rel} -> {target}"));
        } else {
            messages.push(format!("{rel} 已是 {target}"));
        }
    }

    let mut report = crate::check_versions(root);
    let compiled_prefix = "rust/dx-core/src/lib.rs: dx-core compiled VERSION: expected ";
    let compiled_suffix = format!("found '{}'", dx_core::VERSION);
    report
        .issues
        .retain(|issue| !(issue.starts_with(compiled_prefix) && issue.ends_with(&compiled_suffix)));

    Ok(SetVersionOutcome {
        version: target,
        previous_version: old,
        previous_version_code: Some(old_code),
        version_code: Some(new_code),
        changed,
        messages,
        check: report,
    })
}

fn read_text_lossy(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

// ------------------------------------------------------ stale version scanner

const SCAN_SKIP_DIRS: [&str; 3] = ["target", "dist", "__pycache__"];

fn walk_scan_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if SCAN_SKIP_DIRS.contains(&name) {
                continue;
            }
            walk_scan_dirs(&path, out);
        } else if path.is_file() {
            match path.extension().and_then(|e| e.to_str()) {
                Some("rs") | Some("py") => out.push(path),
                _ => {}
            }
        }
    }
}

/// Port of `auto_release.py`'s `stale_version_refs`: every line in `rust/**`
/// and (when present) `tests/**` mentioning *version*, reported as `path:line`.
pub(crate) fn stale_version_refs(version: &str, root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for top in ["rust", "tests"] {
        let dir = root.join(top);
        if dir.is_dir() {
            walk_scan_dirs(&dir, &mut files);
        }
    }
    files.sort();
    let mut hits = Vec::new();
    for path in files {
        let rel = display_rel(root, &path);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            if line.contains(version) {
                hits.push(format!("{rel}:{}", index + 1));
            }
        }
    }
    hits
}

fn line_hits(root: &Path, rel: &str, needles: &[String]) -> Vec<String> {
    let path = root.join(rel);
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if needles.iter().any(|needle| line.contains(needle)) {
            hits.push(format!("{rel}:{}", index + 1));
        }
    }
    hits
}

/// Checks that the pinned version literals of *old_version* are gone after a
/// bump, ignoring historical test fixtures that legitimately mention it.
pub(crate) fn stale_pin_refs(
    root: &Path,
    old_version: &str,
    old_code: Option<u32>,
    new_version: &str,
) -> Vec<String> {
    let old_pre = old_version.split_once('-').map_or("", |(_, p)| p);
    let new_pre = new_version.split_once('-').map_or("", |(_, p)| p);
    let mut hits = Vec::new();

    if let Ok(text) = fs::read_to_string(root.join("rust/Cargo.toml")) {
        let needle = format!("version = \"{old_version}\"");
        let mut in_section = false;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_section = trimmed == "[workspace.package]";
                continue;
            }
            if in_section && line.contains(&needle) {
                hits.push(format!("rust/Cargo.toml:{}", index + 1));
            }
        }
    }
    if old_code.is_some() {
        if let Ok(text) = fs::read_to_string(root.join("rust/Cargo.lock")) {
            let needle = format!("version = \"{old_version}\"");
            let mut in_package = false;
            let mut is_member = false;
            for (index, line) in text.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    in_package = trimmed == "[[package]]";
                    is_member = false;
                    continue;
                }
                if !in_package {
                    continue;
                }
                if let Some((key, value)) = line.split_once('=') {
                    if key.trim() == "name" {
                        let name = unquote_value(value).unwrap_or_default();
                        is_member = crate::MEMBERS.contains(&name.as_str());
                    } else if key.trim() == "version" && is_member && line.contains(&needle) {
                        hits.push(format!("rust/Cargo.lock:{}", index + 1));
                    }
                }
            }
        }
    }
    hits.extend(line_hits(
        root,
        "tools/installer/DroidExtend.iss",
        &[format!("#define AppVer \"{old_version}\"")],
    ));
    {
        let mut needles = vec![format!("android:versionName=\"{old_version}\"")];
        if let Some(code) = old_code {
            needles.push(format!("android:versionCode=\"{code}\""));
        }
        hits.extend(line_hits(root, "android/AndroidManifest.xml", &needles));
    }
    {
        let mut needles = vec![
            format!("assert_eq!(current, parse(\"{old_version}\"))"),
            "assert_eq!(current.major, ".to_string(),
        ];
        // major/minor/patch pins only become stale when that component changes.
        if let (
            Some((old_major, old_minor, old_patch, _)),
            Some((new_major, new_minor, new_patch, _)),
        ) = (core_components(old_version), core_components(new_version))
        {
            needles = vec![format!("assert_eq!(current, parse(\"{old_version}\"))")];
            if old_major != new_major {
                needles.push(format!("assert_eq!(current.major, {old_major})"));
            }
            if old_minor != new_minor {
                needles.push(format!("assert_eq!(current.minor, {old_minor})"));
            }
            if old_patch != new_patch {
                needles.push(format!("assert_eq!(current.patch, {old_patch})"));
            }
        }
        if old_pre != new_pre {
            needles.push(format!("assert_eq!(current.pre, \"{old_pre}\")"));
            if old_pre.is_empty() && !new_pre.is_empty() {
                needles.push("assert!(!current.is_prerelease());".to_string());
            } else if !old_pre.is_empty() && new_pre.is_empty() {
                needles.push("assert!(current.is_prerelease());".to_string());
            }
        }
        hits.extend(line_hits(root, "rust/dx-core/src/version.rs", &needles));
    }
    hits.extend(line_hits(
        root,
        "rust/dx-core/tests/stage1_contract.rs",
        &[
            format!("assert_eq!(dx_core::VERSION, \"{old_version}\")"),
            format!("Version::parse(\"{old_version}\").expect(\"parse current\")"),
        ],
    ));
    if let Some(code) = old_code {
        hits.extend(marker_stale_hits(
            root,
            "rust/dx-device/tests/stage2_contract.rs",
            "\"dist/DroidExtend.apk versionCode\"",
            "Some(",
            ")",
            &code.to_string(),
        ));
        hits.extend(marker_stale_hits(
            root,
            "rust/dx-device/tests/stage2_contract.rs",
            "\"dist/DroidExtend.apk versionName\"",
            "Some(\"",
            "\"",
            old_version,
        ));
        hits.extend(line_hits(
            root,
            "rust/dx-device/src/apk/tests.rs",
            &[format!("ver(Some({code}), Some(\"{old_version}\"))")],
        ));
    }
    hits
}

// ------------------------------------------------------------------- commands

fn print_set_version_usage() {
    println!("USAGE: xtask set-version <VERSION>");
}

fn print_bump_usage() {
    println!("USAGE: xtask bump <major|minor|patch>");
}

/// Runs `xtask set-version <VERSION>`.
pub(crate) fn cmd_set_version(args: &[String]) -> u8 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        print_set_version_usage();
        return 0;
    }
    if args.len() != 1 {
        eprintln!("ERROR: set-version takes exactly one version argument");
        print_set_version_usage();
        return 2;
    }
    let target = match normalize_version_input(&args[0]) {
        Ok(target) => target,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return 2;
        }
    };
    let root = match detect_repo_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return 1;
        }
    };
    match set_version(&root, &target) {
        Ok(outcome) => {
            let code_note = outcome
                .version_code
                .map_or_else(String::new, |code| format!(", versionCode {code}"));
            println!(
                "set-version {} (from {}{})",
                outcome.version, outcome.previous_version, code_note
            );
            for message in &outcome.messages {
                println!("  {message}");
            }
            print_changed_files(&outcome.changed);
            let impl_display = crate::render_version_report(&outcome.check);
            print!("{impl_display}");
            let old = outcome.previous_version.clone();
            let old_code = outcome.previous_version_code;
            let pins = if target == old {
                Vec::new()
            } else {
                stale_pin_refs(&root, &old, old_code, &target)
            };
            if !pins.is_empty() {
                eprintln!("ERROR: stale version literals for {old} remain:");
                for hit in &pins {
                    eprintln!("  {hit}");
                }
                return 1;
            }
            if outcome.check.is_ok() {
                0
            } else {
                1
            }
        }
        Err(err) => {
            eprintln!("ERROR: {err}");
            1
        }
    }
}

fn print_changed_files(changed: &[String]) {
    if changed.is_empty() {
        println!("modified files: (none)");
    } else {
        println!("modified files:");
        for file in changed {
            println!("  {file}");
        }
    }
}

fn print_bump_old_refs(root: &Path, old: &str, pins: &[String]) -> bool {
    let stale = stale_version_refs(old, root);
    if !pins.is_empty() {
        eprintln!("ERROR: stale version literals for {old} remain:");
        for hit in pins {
            eprintln!("  {hit}");
        }
        false
    } else {
        println!(
            "stale version refs for {old}: 0 pinned literals, {} historical reference(s) kept",
            stale.len()
        );
        true
    }
}

/// Runs `xtask bump <major|minor|patch>`.
pub(crate) fn cmd_bump(args: &[String]) -> u8 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        print_bump_usage();
        return 0;
    }
    if args.len() != 1 {
        eprintln!("ERROR: bump takes exactly one argument: major, minor or patch");
        print_bump_usage();
        return 2;
    }
    let part = &args[0];
    if !matches!(part.as_str(), "major" | "minor" | "patch") {
        eprintln!("ERROR: unknown bump part '{part}' (expected major, minor or patch)");
        return 2;
    }
    let root = match detect_repo_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return 1;
        }
    };
    let current = match read_workspace_version(&root) {
        Ok(version) => version,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return 1;
        }
    };
    let next = match bump_version(&current, part) {
        Ok(next) => next,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return 1;
        }
    };
    println!("bump {part}: {current} -> {next}");
    match set_version(&root, &next) {
        Ok(outcome) => {
            for message in &outcome.messages {
                println!("  {message}");
            }
            print_changed_files(&outcome.changed);
            let report = crate::render_version_report(&outcome.check);
            print!("{report}");
            let pins = stale_pin_refs(&root, &current, outcome.previous_version_code, &next);
            let pins_ok = print_bump_old_refs(&root, &current, &pins);
            if pins_ok && outcome.check.is_ok() {
                0
            } else {
                1
            }
        }
        Err(err) => {
            eprintln!("ERROR: {err}");
            1
        }
    }
}

// ------------------------------------------------------------------- HTTP curl

const CURL_FALLBACK: &str = "C:\\Windows\\System32\\curl.exe";

fn which_in(program: &str, path_var: &str) -> Option<PathBuf> {
    for dir in path_var.split(';') {
        let dir = dir.trim().trim_matches('"');
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_curl() -> Result<String, String> {
    let fallback = Path::new(CURL_FALLBACK);
    if fallback.is_file() {
        return Ok(CURL_FALLBACK.to_string());
    }
    if let Ok(path_var) = env::var("PATH") {
        if let Some(path) = which_in("curl.exe", &path_var).or_else(|| which_in("curl", &path_var))
        {
            return Ok(path.display().to_string());
        }
    }
    Err("找不到 curl.exe —— 需要系统自带的 curl.exe 或把它放进 PATH".to_string())
}

/// Removes every known secret from *text*.
pub(crate) fn redact_secrets(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            out = out.replace(secret, "***");
        }
    }
    out
}

fn curl_quote(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(crate) fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let c = *byte as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// One HTTP response from the GitHub API.
#[derive(Debug, Clone)]
pub(crate) struct HttpResult {
    pub(crate) status: u16,
    pub(crate) body: serde_json::Value,
}

pub(crate) struct ReleaseCtx {
    token: String,
    secrets: Vec<String>,
    scratch: PathBuf,
    proxy: Option<String>,
    curl: String,
}

static HTTP_SEQ: AtomicU64 = AtomicU64::new(0);

impl ReleaseCtx {
    pub(crate) fn new(root: &Path, token: String) -> Result<Self, String> {
        let curl = find_curl()?;
        let proxy = env::var("DX_UPLOAD_PROXY")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let scratch = root.join("rust/target/xtask-http");
        fs::create_dir_all(&scratch)
            .map_err(|err| format!("cannot create {}: {err}", scratch.display()))?;
        Ok(Self {
            token: token.clone(),
            secrets: vec![token],
            scratch,
            proxy,
            curl,
        })
    }

    pub(crate) fn redact(&self, text: &str) -> String {
        redact_secrets(text, &self.secrets)
    }

    pub(crate) fn api_message(&self, body: &serde_json::Value) -> String {
        let raw = match body.get("message") {
            Some(serde_json::Value::String(message)) => message.clone(),
            Some(other) => other.to_string(),
            None => body.to_string(),
        };
        self.redact(&raw)
    }

    fn unique_path(&self, kind: &str) -> PathBuf {
        let seq = HTTP_SEQ.fetch_add(1, Ordering::Relaxed);
        self.scratch
            .join(format!("{kind}-{}-{seq}.tmp", std::process::id()))
    }

    fn run_curl(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        payload: Option<&[u8]>,
        timeout_secs: u64,
    ) -> Result<(u16, String), String> {
        let seq = HTTP_SEQ.fetch_add(1, Ordering::Relaxed);
        let body_path = self.unique_path("body");
        let payload_path = if payload.is_some() {
            Some(
                self.scratch
                    .join(format!("payload-{}-{seq}.json", std::process::id())),
            )
        } else {
            None
        };
        if let (Some(path), Some(bytes)) = (&payload_path, payload) {
            fs::write(path, bytes)
                .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
        }
        let mut config = String::new();
        config.push_str(&format!(
            "header = \"Authorization: token {}\"\n",
            curl_quote(&self.token)
        ));
        config.push_str(&format!("header = \"User-Agent: {UA}\"\n"));
        config.push_str("header = \"Accept: application/vnd.github+json\"\n");
        for (name, value) in headers {
            config.push_str(&format!(
                "header = \"{}: {}\"\n",
                curl_quote(name),
                curl_quote(value)
            ));
        }
        let mut command = Command::new(&self.curl);
        command
            .arg("--silent")
            .arg("--show-error")
            .arg("--globoff")
            .arg("--request")
            .arg(method)
            .arg("--output")
            .arg(&body_path)
            .arg("--write-out")
            .arg("%{http_code}")
            .arg("--max-time")
            .arg(timeout_secs.to_string())
            .arg("--config")
            .arg("-");
        match &self.proxy {
            Some(proxy) => {
                command.arg("--proxy").arg(proxy);
            }
            None => {
                command.arg("--noproxy").arg("*");
            }
        }
        if let Some(path) = &payload_path {
            command
                .arg("--data-binary")
                .arg(format!("@{}", path.display()));
        }
        command.arg(url);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = fs::remove_file(&body_path);
                if let Some(path) = &payload_path {
                    let _ = fs::remove_file(path);
                }
                return Err(format!("无法运行 {}: {err}", self.curl));
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(config.as_bytes());
        }
        let output = match child.wait_with_output() {
            Ok(output) => output,
            Err(err) => {
                let _ = fs::remove_file(&body_path);
                if let Some(path) = &payload_path {
                    let _ = fs::remove_file(path);
                }
                return Err(format!("curl 执行失败: {err}"));
            }
        };
        let status_text = String::from_utf8_lossy(&output.stdout);
        let status = status_text.trim().parse::<u16>().unwrap_or(0);
        let body_text = read_text_lossy(&body_path);
        let stderr_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let _ = fs::remove_file(&body_path);
        if let Some(path) = &payload_path {
            let _ = fs::remove_file(path);
        }
        if !output.status.success() {
            let code = output
                .status
                .code()
                .map_or_else(|| "terminated".to_string(), |code| code.to_string());
            let detail = if stderr_text.is_empty() {
                format!("curl exit {code}")
            } else {
                format!("curl exit {code}: {stderr_text}")
            };
            return Ok((0, self.redact(&detail)));
        }
        Ok((status, body_text))
    }

    pub(crate) fn api(
        &self,
        method: &str,
        url: &str,
        payload: Option<&serde_json::Value>,
    ) -> HttpResult {
        let payload_bytes = payload.map(|value| value.to_string().into_bytes());
        let headers = if payload.is_some() {
            vec![("Content-Type", "application/json")]
        } else {
            Vec::new()
        };
        let (status, body_text) =
            match self.run_curl(method, url, &headers, payload_bytes.as_deref(), 120) {
                Ok(pair) => pair,
                Err(err) => {
                    return HttpResult {
                        status: 0,
                        body: serde_json::json!({"message": self.redact(&err)}),
                    }
                }
            };
        if status == 0 {
            return HttpResult {
                status: 0,
                body: serde_json::json!({"message": body_text}),
            };
        }
        if (200..300).contains(&status) {
            if body_text.trim().is_empty() {
                return HttpResult {
                    status,
                    body: serde_json::json!({}),
                };
            }
            match serde_json::from_str::<serde_json::Value>(&body_text) {
                Ok(body) => HttpResult { status, body },
                Err(err) => HttpResult {
                    status: 0,
                    body: serde_json::json!({"message": format!("JSONDecodeError: {err}")}),
                },
            }
        } else {
            let body = serde_json::from_str::<serde_json::Value>(&body_text).unwrap_or_else(|_| {
                let truncated: String = self.redact(&body_text).chars().take(400).collect();
                serde_json::json!({"message": truncated})
            });
            HttpResult { status, body }
        }
    }

    fn upload(&self, release_id: u64, path: &Path, name: &str) -> HttpResult {
        let url = format!(
            "{UPLOADS}/releases/{release_id}/assets?name={}",
            percent_encode(name)
        );
        let body_path = self.unique_path("upload-body");
        let config = format!(
            "header = \"Authorization: token {}\"\nheader = \"User-Agent: {UA}\"\nheader = \"Accept: application/vnd.github+json\"\nheader = \"Content-Type: application/octet-stream\"\n",
            curl_quote(&self.token)
        );
        let mut command = Command::new(&self.curl);
        command
            .arg("--silent")
            .arg("--show-error")
            .arg("--globoff")
            .arg("--request")
            .arg("POST")
            .arg("--output")
            .arg(&body_path)
            .arg("--write-out")
            .arg("%{http_code}")
            .arg("--max-time")
            .arg("1800")
            .arg("--config")
            .arg("-")
            .arg("--data-binary")
            .arg(format!("@{}", path.display()));
        match &self.proxy {
            Some(proxy) => {
                command.arg("--proxy").arg(proxy);
            }
            None => {
                command.arg("--noproxy").arg("*");
            }
        }
        command.arg(&url);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = fs::remove_file(&body_path);
                return HttpResult {
                    status: 0,
                    body: serde_json::json!({"message": self.redact(&format!("无法运行 {}: {err}", self.curl))}),
                };
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(config.as_bytes());
        }
        let output = match child.wait_with_output() {
            Ok(output) => output,
            Err(err) => {
                let _ = fs::remove_file(&body_path);
                return HttpResult {
                    status: 0,
                    body: serde_json::json!({"message": format!("curl 执行失败: {err}")}),
                };
            }
        };
        let status = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<u16>()
            .unwrap_or(0);
        let body_text = read_text_lossy(&body_path);
        let stderr_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let _ = fs::remove_file(&body_path);
        if !output.status.success() {
            let detail = if stderr_text.is_empty() {
                format!("curl exit {:?}", output.status.code())
            } else {
                format!("curl exit {:?}: {stderr_text}", output.status.code())
            };
            return HttpResult {
                status: 0,
                body: serde_json::json!({"message": self.redact(&detail)}),
            };
        }
        if (200..300).contains(&status) {
            match serde_json::from_str::<serde_json::Value>(&body_text) {
                Ok(body) => HttpResult { status, body },
                Err(err) => HttpResult {
                    status: 0,
                    body: serde_json::json!({"message": format!("JSONDecodeError: {err}")}),
                },
            }
        } else {
            let body = serde_json::from_str::<serde_json::Value>(&body_text).unwrap_or_else(|_| {
                let truncated: String = self.redact(&body_text).chars().take(400).collect();
                serde_json::json!({"message": truncated})
            });
            HttpResult { status, body }
        }
    }
}

impl Drop for ReleaseCtx {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.scratch);
    }
}

// -------------------------------------------------------------------- tokens

fn pick_token(
    env_token: Option<&str>,
    candidates: &[(String, String)],
) -> Option<(String, String)> {
    if let Some(token) = env_token {
        let token = token.trim();
        if !token.is_empty() {
            return Some((token.to_string(), "$GITHUB_TOKEN".to_string()));
        }
    }
    for (label, content) in candidates {
        let token = content.trim();
        if !token.is_empty() {
            return Some((token.to_string(), label.clone()));
        }
    }
    None
}

fn token_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(profile) = env::var("USERPROFILE") {
        paths.push(
            Path::new(&profile)
                .join(".config")
                .join("droidextend")
                .join("github.token"),
        );
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        paths.push(Path::new(&local).join("DroidExtend").join("github.token"));
    }
    paths
}

/// Reads the token from `$GITHUB_TOKEN` or the two token files; returns the
/// token and a human-readable source label.
pub(crate) fn read_token() -> Result<(String, String), String> {
    let env_token = env::var("GITHUB_TOKEN").ok();
    let paths = token_paths();
    let candidates: Vec<(String, String)> = paths
        .iter()
        .map(|path| {
            let content = fs::read_to_string(path).unwrap_or_default();
            (path.display().to_string(), content)
        })
        .collect();
    pick_token(env_token.as_deref(), &candidates).ok_or_else(|| {
        let first = paths.first().map_or_else(
            || "%USERPROFILE%\\.config\\droidextend\\github.token".to_string(),
            |p| p.display().to_string(),
        );
        format!("找不到 GitHub token。放到 {first}，或设 GITHUB_TOKEN")
    })
}

// ----------------------------------------------------------------------- git

fn find_git() -> Result<String, String> {
    if let Ok(exe) = env::var("GIT_EXE") {
        let exe = exe.trim().trim_matches('"');
        if !exe.is_empty() && Path::new(exe).is_file() {
            return Ok(exe.to_string());
        }
    }
    if let Ok(path_var) = env::var("PATH") {
        if let Some(path) = which_in("git.exe", &path_var).or_else(|| which_in("git", &path_var)) {
            return Ok(path.display().to_string());
        }
    }
    for candidate in [
        "C:\\Program Files\\Git\\cmd\\git.exe",
        "C:\\Program Files (x86)\\Git\\cmd\\git.exe",
    ] {
        if Path::new(candidate).is_file() {
            return Ok(candidate.to_string());
        }
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let candidate = Path::new(&local)
            .join("Programs")
            .join("Git")
            .join("cmd")
            .join("git.exe");
        if candidate.is_file() {
            return Ok(candidate.display().to_string());
        }
    }
    Err("找不到 git.exe —— 设一个 GIT_EXE 环境变量，或把 git 放进 PATH".to_string())
}

struct Git {
    exe: String,
    root: PathBuf,
}

impl Git {
    fn record_secrets(args: &[String], secrets: &mut Vec<String>) {
        for arg in args {
            if arg.contains("://") && arg.contains("@github.com") {
                if let Some((_, after_scheme)) = arg.split_once("://") {
                    if let Some((authority, _)) = after_scheme.split_once('@') {
                        let secret = authority
                            .split_once(':')
                            .map_or(authority, |(_, password)| password);
                        if !secret.is_empty() && !secrets.iter().any(|s| s == secret) {
                            secrets.push(secret.to_string());
                        }
                    }
                }
            }
        }
    }

    fn run(
        &self,
        args: &[String],
        check: bool,
        secrets: &mut Vec<String>,
    ) -> Result<(i32, String), String> {
        Self::record_secrets(args, secrets);
        let output = Command::new(&self.exe)
            .args(args)
            .current_dir(&self.root)
            .output()
            .map_err(|err| format!("无法运行 {}: {err}", self.exe))?;
        let code = output.status.code().unwrap_or(-1);
        let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
        combined.push_str(&String::from_utf8_lossy(&output.stderr));
        let out = redact_secrets(combined.trim(), secrets);
        if check && code != 0 {
            let redacted_args = redact_secrets(&args.join(" "), secrets);
            return Err(format!("git {redacted_args} 失败:\n{out}"));
        }
        Ok((code, out))
    }
}

// ------------------------------------------------------------------- release

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ReleaseArgs {
    pub(crate) version: Option<String>,
    pub(crate) bump: Option<String>,
    pub(crate) notes: Option<String>,
    pub(crate) message: Option<String>,
    pub(crate) build: bool,
    pub(crate) prerelease: bool,
    pub(crate) dry_run: bool,
    pub(crate) branch: Option<String>,
    pub(crate) assets: Vec<String>,
    pub(crate) help: bool,
}

fn release_usage() -> &'static str {
    "USAGE: xtask release [VERSION] [--bump major|minor|patch] [--notes FILE] [--message SUBJECT]\n       [--build] [--prerelease] [--dry-run] [--branch BRANCH] [--asset PATH ...]"
}

fn take_option_value(args: &[String], index: &mut usize, name: &str) -> Result<String, String> {
    let next = args.get(*index + 1);
    match next {
        Some(value) if !value.starts_with("--") => {
            *index += 2;
            Ok(value.clone())
        }
        _ => Err(format!("选项 {name} 缺少参数")),
    }
}

pub(crate) fn parse_release_args(args: &[String]) -> Result<ReleaseArgs, String> {
    let mut parsed = ReleaseArgs::default();
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                parsed.help = true;
                index += 1;
            }
            "--bump" => {
                let value = take_option_value(args, &mut index, arg)?;
                if !matches!(value.as_str(), "major" | "minor" | "patch") {
                    return Err(format!(
                        "invalid --bump value '{value}' (choose from major, minor, patch)"
                    ));
                }
                parsed.bump = Some(value);
            }
            "--notes" => {
                parsed.notes = Some(take_option_value(args, &mut index, arg)?);
            }
            "--message" => {
                parsed.message = Some(take_option_value(args, &mut index, arg)?);
            }
            "--branch" => {
                parsed.branch = Some(take_option_value(args, &mut index, arg)?);
            }
            "--version" => {
                if parsed.version.is_some() {
                    return Err("version specified more than once".to_string());
                }
                parsed.version = Some(take_option_value(args, &mut index, arg)?);
            }
            "--asset" => {
                parsed
                    .assets
                    .push(take_option_value(args, &mut index, arg)?);
            }
            "--build" => {
                parsed.build = true;
                index += 1;
            }
            "--prerelease" => {
                parsed.prerelease = true;
                index += 1;
            }
            "--dry-run" => {
                parsed.dry_run = true;
                index += 1;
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
    if parsed.bump.is_some() && parsed.version.is_some() {
        return Err("pass either a version or --bump, not both".to_string());
    }
    Ok(parsed)
}

#[derive(Debug, Clone)]
pub(crate) struct LocalAsset {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

impl LocalAsset {
    pub(crate) fn from_path(path: PathBuf) -> Result<Self, String> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("invalid asset path: {}", path.display()))?
            .to_string();
        let size = fs::metadata(&path)
            .map_err(|err| format!("无法读取产物 {}: {err}", path.display()))?
            .len();
        let bytes =
            fs::read(&path).map_err(|err| format!("无法读取产物 {}: {err}", path.display()))?;
        let sha256 = crate::sha256_hex(&bytes);
        Ok(Self {
            path,
            name,
            size,
            sha256,
        })
    }
}

/// Everything needed to run the real publication pipeline. Reused by
/// `auto-release` so it never spawns a nested xtask process.
pub(crate) struct ReleaseRequest {
    pub(crate) version: String,
    pub(crate) notes_path: Option<PathBuf>,
    pub(crate) message: Option<String>,
    pub(crate) build: bool,
    pub(crate) prerelease: bool,
    pub(crate) branch: Option<String>,
    pub(crate) extra_assets: Vec<PathBuf>,
}

#[allow(dead_code)]
pub(crate) struct ReleaseOutcome {
    pub(crate) version: String,
    pub(crate) tag: String,
    pub(crate) head: String,
    pub(crate) release_id: u64,
    pub(crate) html_url: Option<String>,
    pub(crate) body: String,
    pub(crate) assets: Vec<LocalAsset>,
}

pub(crate) fn checksum_body(notes: &str, assets: &[LocalAsset]) -> String {
    let base = notes.trim_end().to_string();
    if has_checksum_section(notes) {
        return base;
    }
    let rows: Vec<String> = assets
        .iter()
        .map(|asset| {
            format!(
                "| `{}` | {} bytes | `{}` |",
                asset.name, asset.size, asset.sha256
            )
        })
        .collect();
    format!(
        "{base}\n\n### 校验\n\n| 文件 | 大小 | SHA256 |\n|---|---|---|\n{}\n",
        rows.join("\n")
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dry_run_plan(
    root: &Path,
    current: &str,
    target: &str,
    opts: &ReleaseArgs,
    notes_display: &str,
    notes_text: &str,
    notes_missing: bool,
    beta_prefixed: bool,
    extra_assets: &[PathBuf],
) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("DroidExtend {current} -> {target}"));
    lines.push(format!("  tag: v{target}"));
    lines.push(format!(
        "  prerelease: {}",
        is_beta_release(target, opts.prerelease)
    ));
    if notes_missing {
        lines.push(format!("  notes: {notes_display} [MISSING]"));
    } else {
        let line_count = if notes_text.is_empty() {
            0
        } else {
            notes_text.lines().count()
        };
        lines.push(format!(
            "  notes: {notes_display} ({line_count} lines, {} bytes)",
            notes_text.len()
        ));
    }
    if beta_prefixed {
        lines.push(format!(
            "  beta warning: release body starts with {BETA_WARNING_LINES} x {BETA_WARNING}"
        ));
    }
    let report = crate::check_versions(root);
    let rendered = crate::render_version_report(&report);
    let mut report_lines = rendered.lines();
    if let Some(first) = report_lines.next() {
        lines.push(format!("  version literals: {first}"));
        for line in report_lines {
            lines.push(format!("  {line}"));
        }
    }
    let mut all_assets: Vec<PathBuf> = vec![
        root.join(format!("dist/DroidExtend-Setup-{target}.exe")),
        root.join("dist/DroidExtend.apk"),
    ];
    all_assets.extend(extra_assets.iter().cloned());
    for asset in &all_assets {
        let status = if asset.is_file() { "exists" } else { "MISSING" };
        lines.push(format!("  asset: {} [{status}]", display_rel(root, asset)));
    }
    if opts.build {
        lines.push("  build: would run `xtask build all`".to_string());
    }
    let branch = opts.branch.as_deref().unwrap_or("<current>");
    lines.push(format!("  branch: {branch}"));
    if beta_prefixed {
        let (normalized, _) = normalize_release_notes(notes_text, target, opts.prerelease);
        let preview: Vec<&str> = normalized.split('\n').take(4).collect();
        lines.push("  beta warning preview:".to_string());
        for line in preview {
            lines.push(format!("    {}", line.trim_end()));
        }
    } else {
        lines.push("  beta warning preview: (not a beta release)".to_string());
    }
    lines.push(format!(
        "\n[dry-run] 会写入版本号、提交、打 v{target}、推送分支 {branch}、建 release 并上传 {} 个产物",
        2 + extra_assets.len()
    ));
    lines
}

fn execute_release(root: &Path, opts: &ReleaseArgs) -> Result<u8, CliError> {
    let current = read_workspace_version(root).map_err(CliError::Runtime)?;
    let target = if let Some(part) = &opts.bump {
        bump_version(&current, part).map_err(CliError::Runtime)?
    } else if let Some(raw) = &opts.version {
        normalize_version_input(raw).map_err(CliError::Usage)?
    } else {
        current.clone()
    };
    if !is_valid_version(&target) {
        return Err(CliError::Usage(format!(
            "invalid version '{target}' (expected X.Y.Z or X.Y.Z-<prerelease>)"
        )));
    }
    let notes_display;
    let notes_text: String;
    let mut notes_missing = false;
    if let Some(raw) = &opts.notes {
        let path = resolve_input_path(root, raw);
        notes_display = display_rel(root, &path);
        if path.is_file() {
            notes_text = fs::read_to_string(&path).map_err(|err| {
                CliError::Runtime(format!("cannot read {}: {err}", path.display()))
            })?;
        } else {
            notes_missing = true;
            notes_text = String::new();
        }
    } else {
        notes_display = "(none)".to_string();
        notes_text = String::new();
    }
    if notes_missing && !opts.dry_run {
        return Err(CliError::Runtime(format!(
            "notes file not found: {notes_display}"
        )));
    }
    let beta_prefixed = is_beta_release(&target, opts.prerelease);
    let mut extra_assets = Vec::new();
    for raw in &opts.assets {
        extra_assets.push(resolve_input_path(root, raw));
    }
    if opts.dry_run {
        let lines = dry_run_plan(
            root,
            &current,
            &target,
            opts,
            &notes_display,
            &notes_text,
            notes_missing,
            beta_prefixed,
            &extra_assets,
        );
        for line in lines {
            println!("{line}");
        }
        return Ok(0);
    }
    for asset in &extra_assets {
        if !asset.is_file() {
            return Err(CliError::Runtime(format!(
                "缺少额外资产 {}",
                asset.display()
            )));
        }
    }
    let request = ReleaseRequest {
        version: target,
        notes_path: if notes_missing {
            None
        } else {
            Some(resolve_input_path(
                root,
                opts.notes.as_deref().unwrap_or_default(),
            ))
        },
        message: opts.message.clone(),
        build: opts.build,
        prerelease: opts.prerelease,
        branch: opts.branch.clone(),
        extra_assets,
    };
    perform_release(root, &request).map_err(CliError::Runtime)?;
    Ok(0)
}

/// Runs the real publication flow: set-version, optional build, commit, tag,
/// push, GitHub API tag/release, asset upload and checksum table.
pub(crate) fn perform_release(
    root: &Path,
    request: &ReleaseRequest,
) -> Result<ReleaseOutcome, String> {
    let version = normalize_version_input(&request.version)?;
    let current = read_workspace_version(root)?;
    println!("DroidExtend {current} -> {version}");
    let tag = format!("v{version}");
    let notes = match &request.notes_path {
        Some(path) => fs::read_to_string(path)
            .map_err(|_| format!("notes file not found: {}", path.display()))?,
        None => String::new(),
    };
    let (notes, beta_prefixed) = normalize_release_notes(&notes, &version, request.prerelease);
    if beta_prefixed {
        println!("  beta warning: release body starts with {BETA_WARNING_LINES} x {BETA_WARNING}");
    }
    let (token, source) = read_token()?;
    println!("token: {source} ({} chars)", token.chars().count());
    let git_exe = find_git()?;
    let git = Git {
        exe: git_exe,
        root: root.to_path_buf(),
    };
    let mut secrets = vec![token.clone()];

    let outcome = set_version(root, &version)?;
    for message in &outcome.messages {
        println!("  {message}");
    }
    if !outcome.changed.is_empty() {
        println!("modified files:");
        for file in &outcome.changed {
            println!("  {file}");
        }
    }
    if !outcome.check.is_ok() {
        return Err(format!(
            "version check failed after set-version:\n{}",
            crate::render_version_report(&outcome.check)
        ));
    }

    if request.build {
        println!("==> building APK, exe and installer");
        crate::build::build_targets(root, &["all"])?;
    }

    let exe = root.join(format!("dist/DroidExtend-Setup-{version}.exe"));
    let apk = root.join("dist/DroidExtend.apk");
    if !exe.is_file() {
        return Err(format!(
            "缺少产物 {} —— 加 --build 让它现场构建",
            display_rel(root, &exe)
        ));
    }
    if !apk.is_file() {
        return Err(format!(
            "缺少产物 {} —— 加 --build 让它现场构建",
            display_rel(root, &apk)
        ));
    }
    let mut asset_paths: Vec<PathBuf> = vec![exe, apk];
    for extra in &request.extra_assets {
        if !extra.is_file() {
            return Err(format!("缺少额外资产 {}", extra.display()));
        }
        asset_paths.push(extra.clone());
    }
    let mut seen_names: HashSet<String> = HashSet::new();
    for path in &asset_paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("无效的资产路径: {}", path.display()))?
            .to_string();
        if !seen_names.insert(name.clone()) {
            return Err(format!("资产文件名重复: {name}"));
        }
    }

    let add_args = vec!["add".to_string(), "-A".to_string()];
    git.run(&add_args, true, &mut secrets)?;
    let status_args = vec!["status".to_string(), "--porcelain".to_string()];
    let (_, status) = git.run(&status_args, true, &mut secrets)?;
    if !status.trim().is_empty() {
        let subject = match &request.message {
            Some(message) if !message.trim().is_empty() => message.clone(),
            _ => commit_subject_from_notes(&notes, &format!("Release {version}")),
        };
        let message_body = if notes.is_empty() {
            subject.clone()
        } else {
            format!("{subject}\n\n{notes}")
        };
        let scratch = root.join("rust/target/xtask-http");
        fs::create_dir_all(&scratch)
            .map_err(|err| format!("cannot create {}: {err}", scratch.display()))?;
        let msg_path = scratch.join(format!("commit-msg-{}.txt", std::process::id()));
        fs::write(&msg_path, message_body.as_bytes())
            .map_err(|err| format!("cannot write {}: {err}", msg_path.display()))?;
        let commit_args = vec![
            "commit".to_string(),
            "-F".to_string(),
            msg_path.display().to_string(),
        ];
        let commit_result = git.run(&commit_args, true, &mut secrets);
        let _ = fs::remove_file(&msg_path);
        commit_result?;
        println!("committed: {subject}");
    } else {
        println!("nothing to commit");
    }

    let verify_args = vec![
        "rev-parse".to_string(),
        "-q".to_string(),
        "--verify".to_string(),
        format!("refs/tags/{tag}"),
    ];
    let (tag_code, _) = git.run(&verify_args, false, &mut secrets)?;
    if tag_code == 0 {
        println!("tag {tag} already exists - reusing it");
    } else {
        let tag_args = vec![
            "tag".to_string(),
            "-a".to_string(),
            tag.clone(),
            "-m".to_string(),
            format!("DroidExtend {version}"),
        ];
        git.run(&tag_args, true, &mut secrets)?;
    }

    let auth_url = format!("https://Blank2007:{token}@github.com/{REPO}.git");
    let branch_args = vec![
        "rev-parse".to_string(),
        "--abbrev-ref".to_string(),
        "HEAD".to_string(),
    ];
    let (_, current_branch) = git.run(&branch_args, true, &mut secrets)?;
    let branch = match &request.branch {
        Some(branch) => branch.trim().to_string(),
        None => current_branch.trim().to_string(),
    };
    if branch.is_empty() || branch == "HEAD" {
        return Err("当前是 detached HEAD，请用 --branch 指定要推送的分支".to_string());
    }
    println!("pushing {branch} ...");
    let push_args = vec!["push".to_string(), auth_url, branch];
    let (_, push_out) = git.run(&push_args, true, &mut secrets)?;
    if let Some(last) = push_out.lines().rev().find(|line| !line.trim().is_empty()) {
        println!("  {}", last.trim());
    }
    let head_args = vec!["rev-parse".to_string(), "HEAD".to_string()];
    let (_, head) = git.run(&head_args, true, &mut secrets)?;
    let head = head.trim().to_string();
    if head.is_empty() {
        return Err("无法取得当前 HEAD 提交".to_string());
    }

    let ctx = ReleaseCtx::new(root, token)?;

    // Remote tag: reuse an existing ref, otherwise create the tag object + ref.
    let tag_ref_url = format!("{API}/git/ref/tags/{}", percent_encode(&tag));
    let tag_check = ctx.api("GET", &tag_ref_url, None);
    if tag_check.status == 200 {
        println!("remote tag {tag} already exists - leaving it alone");
    } else {
        let tag_payload = serde_json::json!({
            "tag": tag,
            "message": format!("DroidExtend {version}"),
            "object": head,
            "type": "commit",
        });
        let created = ctx.api("POST", &format!("{API}/git/tags"), Some(&tag_payload));
        if created.status != 200 && created.status != 201 {
            return Err(format!(
                "创建 tag 对象失败 ({}): {}",
                created.status,
                ctx.api_message(&created.body)
            ));
        }
        let sha = created
            .body
            .get("sha")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "创建 tag 对象失败: 响应缺少 sha".to_string())?;
        let ref_payload = serde_json::json!({
            "ref": format!("refs/tags/{tag}"),
            "sha": sha,
        });
        let ref_created = ctx.api("POST", &format!("{API}/git/refs"), Some(&ref_payload));
        if ref_created.status != 200 && ref_created.status != 201 {
            return Err(format!(
                "创建 tag ref 失败 ({}): {}",
                ref_created.status,
                ctx.api_message(&ref_created.body)
            ));
        }
        println!("tag {tag} -> {} (api)", &head[..head.len().min(7)]);
    }

    let mut assets: Vec<LocalAsset> = Vec::new();
    for path in &asset_paths {
        assets.push(LocalAsset::from_path(path.clone())?);
    }
    let body = checksum_body(&notes, &assets);
    let name = format!("DroidExtend {version}");

    let release_url = format!("{API}/releases/tags/{}", percent_encode(&tag));
    let existing = ctx.api("GET", &release_url, None);
    let release_json = if existing.status == 200 {
        println!("release {tag} already exists - updating its notes");
        let id = existing
            .body
            .get("id")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "release 响应缺少 id".to_string())?;
        let patch_payload = serde_json::json!({
            "body": body,
            "name": name,
            "prerelease": request.prerelease,
        });
        let patched = ctx.api(
            "PATCH",
            &format!("{API}/releases/{id}"),
            Some(&patch_payload),
        );
        if patched.status != 200 {
            return Err(format!(
                "更新 release 失败 ({}): {}",
                patched.status,
                ctx.api_message(&patched.body)
            ));
        }
        if patched.body.get("id").is_some() {
            patched.body
        } else {
            existing.body
        }
    } else {
        let create_payload = serde_json::json!({
            "tag_name": tag,
            "target_commitish": head,
            "name": name,
            "body": body,
            "draft": false,
            "prerelease": request.prerelease,
        });
        let created = ctx.api("POST", &format!("{API}/releases"), Some(&create_payload));
        if created.status != 200 && created.status != 201 {
            return Err(format!(
                "创建 release 失败 ({}): {}",
                created.status,
                ctx.api_message(&created.body)
            ));
        }
        let html = created
            .body
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or(&tag);
        println!("release created: {html}");
        created.body
    };
    let release_id = release_json
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "release 响应缺少 id".to_string())?;
    let html_url = release_json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let mut already: HashSet<String> = HashSet::new();
    if let Some(list) = release_json.get("assets").and_then(|v| v.as_array()) {
        for item in list {
            if let Some(asset_name) = item.get("name").and_then(|v| v.as_str()) {
                already.insert(asset_name.to_string());
            }
        }
    }
    for asset in &assets {
        if already.contains(&asset.name) {
            println!("  {} already uploaded - skipping", asset.name);
            continue;
        }
        println!("  uploading {} ({} bytes) ...", asset.name, asset.size);
        let uploaded = ctx.upload(release_id, &asset.path, &asset.name);
        if uploaded.status != 200 && uploaded.status != 201 {
            return Err(format!(
                "上传 {} 失败 ({}): {}",
                asset.name,
                uploaded.status,
                ctx.api_message(&uploaded.body)
            ));
        }
        let download = uploaded
            .body
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        println!("    -> {download}");
    }
    println!("\ndone: {}", html_url.as_deref().unwrap_or(tag.as_str()));
    Ok(ReleaseOutcome {
        version,
        tag,
        head,
        release_id,
        html_url,
        body,
        assets,
    })
}

/// Runs `xtask release [VERSION] [--bump ...] [--notes FILE] ...`.
pub(crate) fn cmd_release(args: &[String]) -> u8 {
    let result = (|| -> Result<u8, CliError> {
        let opts = parse_release_args(args).map_err(CliError::Usage)?;
        if opts.help {
            println!("{}", release_usage());
            return Ok(0);
        }
        let root = detect_repo_root().map_err(CliError::Runtime)?;
        execute_release(&root, &opts)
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

    const PINNED_FILES: [&str; 8] = [
        "rust/Cargo.toml",
        "rust/Cargo.lock",
        "android/AndroidManifest.xml",
        "tools/installer/DroidExtend.iss",
        "rust/dx-core/src/version.rs",
        "rust/dx-core/tests/stage1_contract.rs",
        "rust/dx-device/tests/stage2_contract.rs",
        "rust/dx-device/src/apk/tests.rs",
    ];
    /// Files `verify-version` reads to cross-check the protocol version
    /// literals; copied verbatim so the fixture stays self-consistent.
    const CHECK_SUPPORT_FILES: [&str; 5] = [
        "rust/dx-engine-protocol/src/version.rs",
        "rust/dx-engine-protocol/src/lib.rs",
        "rust/dx-engine-protocol/src/envelope.rs",
        "docs/ENGINE_PROTOCOL.md",
        "docs/ENGINE_PROTOCOL.en.md",
    ];

    fn make_fixture(name: &str) -> Fixture {
        let source = repo_root();
        let root = source
            .join("rust/target/xtask-fixtures")
            .join(format!("release-{name}"));
        let _ = fs::remove_dir_all(&root);
        for rel in PINNED_FILES.into_iter().chain(CHECK_SUPPORT_FILES) {
            let destination = root.join(rel);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::copy(source.join(rel), destination).unwrap();
        }
        Fixture { root }
    }

    fn read(root: &Path, rel: &str) -> String {
        fs::read_to_string(root.join(rel)).unwrap()
    }

    fn semver_parts(version: &str) -> (u64, u64, u64) {
        let mut parts = version
            .split('-')
            .next()
            .unwrap()
            .split('.')
            .map(|part| part.parse::<u64>().unwrap());
        (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap(),
        )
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

    // ------------------------------------------------------------ notes (9)

    #[test]
    fn warning_constant_is_exact() {
        assert_eq!(BETA_WARNING, "\u{26a0}\u{fe0f}极度不建议更新该beta版");
        assert_eq!(BETA_WARNING, "⚠️极度不建议更新该beta版");
        assert_eq!(BETA_WARNING_LINES, 3);
    }

    #[test]
    fn is_beta_release_matrix() {
        assert!(!is_beta_release("3.0.0", false));
        assert!(is_beta_release("3.0.0-beta.1", false));
        assert!(is_beta_release("3.0.0-BETA.1", false));
        assert!(is_beta_release("3.0.0", true));
        assert!(is_beta_release("3.0.0-beta.1", true));
    }

    #[test]
    fn ensure_beta_warning_prepends_three_lines() {
        let notes = "# 3.0.0-beta.3 —— 阶段 2 预发布\n\nbody\n";
        let out = ensure_beta_warning(notes);
        let expected = format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n{notes}");
        assert_eq!(out, expected);
    }

    #[test]
    fn ensure_beta_warning_does_not_duplicate_existing_three() {
        let notes = format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# Title\n\nbody");
        assert_eq!(ensure_beta_warning(&notes), notes);
    }

    #[test]
    fn ensure_beta_warning_collapses_extra_warnings_and_blanks() {
        let prefix = format!(
            "\n\n{BETA_WARNING}\n\n{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n\n"
        );
        let notes = format!("{prefix}# Title\n\nbody\n");
        let out = ensure_beta_warning(&notes);
        assert_eq!(
            out,
            format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# Title\n\nbody\n")
        );
    }

    #[test]
    fn ensure_beta_warning_normalizes_crlf() {
        let notes = "\r\n# Title\r\n\r\nbody\r\n";
        let out = ensure_beta_warning(notes);
        assert_eq!(
            out,
            format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# Title\n\nbody\n")
        );
        assert!(!out.contains('\r'));
    }

    #[test]
    fn normalize_release_notes_only_prefixes_beta_or_prerelease() {
        assert_eq!(
            normalize_release_notes("# Title", "3.0.0", false),
            ("# Title".to_string(), false)
        );
        assert_eq!(
            normalize_release_notes("# Title", "3.0.0-beta.1", false),
            (
                format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# Title"),
                true
            )
        );
        assert_eq!(
            normalize_release_notes("# Title", "3.0.0", true),
            (
                format!("{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# Title"),
                true
            )
        );
    }

    #[test]
    fn commit_subject_skips_warnings_and_hash_marks() {
        let notes = format!(
            "{BETA_WARNING}\n{BETA_WARNING}\n{BETA_WARNING}\n# 3.0.0-beta.3 —— 阶段 2 预发布备份\n\nbody\n"
        );
        assert_eq!(
            commit_subject_from_notes(&notes, "Release 3.0.0-beta.3"),
            "3.0.0-beta.3 —— 阶段 2 预发布备份"
        );
    }

    #[test]
    fn commit_subject_falls_back_when_no_content() {
        let notes = format!("{BETA_WARNING}\n\n{BETA_WARNING}\n   \n");
        assert_eq!(
            commit_subject_from_notes(&notes, "Release 3.0.0-beta.3"),
            "Release 3.0.0-beta.3"
        );
        assert_eq!(commit_subject_from_notes("", "Release X"), "Release X");
    }

    // --------------------------------------------------------------- semver

    #[test]
    fn version_validation_accepts_semver_style() {
        for good in [
            "3.0.0",
            "3.0.1-beta.1",
            "3.0.0-beta.10",
            "0.0.1",
            "10.20.30-rc.1",
            "3.0.0-alpha",
            "3.0.0-beta.1-rc",
        ] {
            assert!(is_valid_version(good), "{good} should be valid");
        }
        for bad in [
            "",
            "3.0",
            "3.0.0.1",
            "3.0.0-",
            "3.0.0+meta",
            "03.0.0",
            "3.0.x",
            "3.0.0 beta",
            "-1.0.0",
            "3.0.0-β",
        ] {
            assert!(!is_valid_version(bad), "{bad} should be invalid");
        }
        assert_eq!(normalize_version_input(" v3.0.1 ").unwrap(), "3.0.1");
        assert_eq!(
            normalize_version_input("V3.0.1-beta.2").unwrap(),
            "3.0.1-beta.2"
        );
        assert!(normalize_version_input("v").is_err());
        assert!(normalize_version_input("nope").is_err());
    }

    #[test]
    fn bump_version_ignores_prerelease_suffix() {
        assert_eq!(bump_version("3.0.0", "patch").unwrap(), "3.0.1");
        assert_eq!(bump_version("3.0.0", "minor").unwrap(), "3.1.0");
        assert_eq!(bump_version("3.0.0", "major").unwrap(), "4.0.0");
        assert_eq!(bump_version("3.0.0-beta.10", "patch").unwrap(), "3.0.1");
        assert_eq!(bump_version("3.0.0-beta.10", "minor").unwrap(), "3.1.0");
        assert_eq!(bump_version("2.9.9-beta.1", "major").unwrap(), "3.0.0");
        assert_eq!(bump_version("1.2.3", "minor").unwrap(), "1.3.0");
        assert!(bump_version("3.0.0", "huge").is_err());
        assert!(bump_version("bad", "patch").is_err());
    }

    // ----------------------------------------------------------- set_version

    #[test]
    fn set_version_updates_every_literal_and_passes_check() {
        let fixture = make_fixture("set-version");
        let root = &fixture.root;
        let base = read_workspace_version(root).unwrap();
        let base_code = crate::manifest_version_code(root).expect("fixture versionCode");
        let target = bump_version(&base, "patch").unwrap();
        let target_code = base_code + 1;
        let (major, minor, patch) = semver_parts(&target);
        let outcome = set_version(root, &target).unwrap();
        assert_eq!(outcome.version, target);
        assert_eq!(outcome.previous_version, base);
        assert_eq!(outcome.previous_version_code, Some(base_code));
        assert_eq!(outcome.version_code, Some(target_code));
        assert!(outcome.check.is_ok(), "issues: {:?}", outcome.check.issues);
        for rel in PINNED_FILES {
            assert!(
                outcome.changed.iter().any(|item| item == rel),
                "expected {rel} in changed list {:?}",
                outcome.changed
            );
        }
        assert_eq!(outcome.changed.len(), PINNED_FILES.len());

        let cargo = read(root, "rust/Cargo.toml");
        assert!(cargo.contains(&format!("version = \"{target}\"")));
        assert!(cargo.contains("rust-version = \"1.74\""));

        let lock = read(root, "rust/Cargo.lock");
        // Only workspace packages (`dx-*` and `xtask`) are rewritten. Third-party
        // crates may legitimately share a version string (e.g. webkit2gtk 3.1.0),
        // so inspect package blocks instead of counting raw version lines.
        let mut lock_packages: Vec<(String, String)> = Vec::new();
        let mut pending_name: Option<String> = None;
        for line in lock.lines() {
            if let Some(name) = line.strip_prefix("name = \"") {
                pending_name = Some(name.trim_end_matches('"').to_string());
            } else if let Some(version) = line.strip_prefix("version = \"") {
                if let Some(name) = pending_name.take() {
                    lock_packages.push((name, version.trim_end_matches('"').to_string()));
                }
            }
        }
        let workspace: Vec<_> = lock_packages
            .iter()
            .filter(|(name, _)| name.starts_with("dx-") || name == "xtask")
            .collect();
        assert_eq!(workspace.len(), 15, "workspace packages in Cargo.lock");
        assert!(
            workspace.iter().all(|(_, version)| version == &target),
            "workspace lock versions: {workspace:?}"
        );
        assert!(
            !workspace.iter().any(|(_, version)| version == &base),
            "stale workspace version {base} left in Cargo.lock"
        );

        let manifest = read(root, "android/AndroidManifest.xml");
        assert!(manifest.contains(&format!("android:versionName=\"{target}\"")));
        assert!(manifest.contains(&format!("android:versionCode=\"{target_code}\"")));
        assert!(!manifest.contains(&format!("android:versionCode=\"{base_code}\"")));

        let iss = read(root, "tools/installer/DroidExtend.iss");
        assert!(iss.contains(&format!("#define AppVer \"{target}\"")));

        let version_rs = read(root, "rust/dx-core/src/version.rs");
        assert!(version_rs.contains(&format!("assert_eq!(current, parse(\"{target}\"));")));
        assert!(version_rs.contains(&format!("assert_eq!(current.major, {major});")));
        assert!(version_rs.contains(&format!("assert_eq!(current.minor, {minor});")));
        assert!(version_rs.contains(&format!("assert_eq!(current.patch, {patch});")));
        assert!(version_rs.contains("assert_eq!(current.pre, \"\");"));
        assert!(version_rs.contains("assert!(!current.is_prerelease());"));

        let stage1 = read(root, "rust/dx-core/tests/stage1_contract.rs");
        assert!(stage1.contains(&format!("assert_eq!(dx_core::VERSION, \"{target}\");")));
        assert!(stage1.contains(&format!(
            "Version::parse(\"{target}\").expect(\"parse current\")"
        )));

        let stage2 = read(root, "rust/dx-device/tests/stage2_contract.rs");
        assert!(stage2.contains(&format!(
            "Some({target_code}), \"dist/DroidExtend.apk versionCode\""
        )));
        let (_, _, name_value, _) = marker_scoped_value(
            &stage2,
            "\"dist/DroidExtend.apk versionName\"",
            "Some(\"",
            "\"",
        )
        .unwrap();
        assert_eq!(name_value, target);
        assert!(stage2.contains("Some(9)"));
        assert!(stage2.contains("Some(\"1.5.1\")"));

        let apk_tests = read(root, "rust/dx-device/src/apk/tests.rs");
        assert_eq!(
            apk_tests
                .matches(&format!("ver(Some({target_code}), Some(\"{target}\"))"))
                .count(),
            2
        );
        assert!(apk_tests.contains("ver(Some(9), Some(\"1.5.1\"))"));
        assert!(stale_pin_refs(root, &base, Some(base_code), &target).is_empty());
    }

    #[test]
    fn set_version_same_version_does_not_bump_code_or_rewrite() {
        let fixture = make_fixture("same-version");
        let root = &fixture.root;
        let base = read_workspace_version(root).unwrap();
        let base_code = crate::manifest_version_code(root).expect("fixture versionCode");
        let outcome = set_version(root, &base).unwrap();
        assert!(outcome.changed.is_empty(), "changed: {:?}", outcome.changed);
        assert_eq!(outcome.previous_version, base);
        assert_eq!(outcome.previous_version_code, Some(base_code));
        assert_eq!(outcome.version_code, Some(base_code));
        assert!(outcome.check.is_ok(), "issues: {:?}", outcome.check.issues);
        let manifest = read(root, "android/AndroidManifest.xml");
        assert!(manifest.contains(&format!("android:versionCode=\"{base_code}\"")));
        assert!(manifest.contains(&format!("android:versionName=\"{base}\"")));

        let target = bump_version(&base, "patch").unwrap();
        let target_code = base_code + 1;
        let bumped = set_version(root, &target).unwrap();
        assert_eq!(bumped.version_code, Some(target_code));
        let repeat = set_version(root, &target).unwrap();
        assert!(repeat.changed.is_empty(), "changed: {:?}", repeat.changed);
        assert_eq!(repeat.previous_version, target);
        assert_eq!(repeat.version_code, Some(target_code));
        assert_eq!(repeat.previous_version_code, Some(target_code));
        assert!(repeat.check.is_ok(), "issues: {:?}", repeat.check.issues);
        let manifest = read(root, "android/AndroidManifest.xml");
        assert!(manifest.contains(&format!("android:versionCode=\"{target_code}\"")));
    }

    #[test]
    fn set_version_same_version_is_a_noop_on_crlf_checkout() {
        let fixture = make_fixture("same-version-crlf");
        let root = &fixture.root;
        for rel in PINNED_FILES {
            let path = root.join(rel);
            let text = fs::read_to_string(&path).unwrap();
            let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
            fs::write(&path, crlf.as_bytes()).unwrap();
        }
        let before = snapshot(root);
        let base = read_workspace_version(root).unwrap();
        let outcome = set_version(root, &base).unwrap();
        assert!(outcome.changed.is_empty(), "changed: {:?}", outcome.changed);
        assert!(outcome.check.is_ok(), "issues: {:?}", outcome.check.issues);
        assert_eq!(snapshot(root), before);
    }

    #[test]
    fn set_version_beta_cycle_updates_prerelease_assertions() {
        let fixture = make_fixture("beta-cycle");
        let root = &fixture.root;
        // The checkout can itself be a prerelease (for example 3.5.0-beta);
        // the cycle below starts from a stable X.Y.Z, so normalise the fixture
        // first instead of assuming the checkout is stable.
        let checkout = read_workspace_version(root).unwrap();
        let base = checkout
            .split_once('-')
            .map_or(checkout.clone(), |(core, _)| core.to_string());
        if base != checkout {
            set_version(root, &base).unwrap();
        }
        let base_code = crate::manifest_version_code(root).expect("fixture versionCode");
        let (major, minor, patch) = semver_parts(&base);
        let beta = format!("{base}-beta.2");
        let beta_code = base_code + 1;
        let stable_code = base_code + 2;
        let outcome = set_version(root, &beta).unwrap();
        assert_eq!(outcome.version_code, Some(beta_code));
        assert!(outcome.check.is_ok(), "issues: {:?}", outcome.check.issues);
        let version_rs = read(root, "rust/dx-core/src/version.rs");
        assert!(version_rs.contains(&format!("assert_eq!(current, parse(\"{beta}\"));")));
        assert!(version_rs.contains("assert_eq!(current.pre, \"beta.2\");"));
        assert!(version_rs.contains("assert!(current.is_prerelease());"));
        assert!(version_rs.contains(&format!("assert_eq!(current.major, {major});")));
        assert!(version_rs.contains(&format!("assert_eq!(current.minor, {minor});")));
        assert!(version_rs.contains(&format!("assert_eq!(current.patch, {patch});")));
        let stage1 = read(root, "rust/dx-core/tests/stage1_contract.rs");
        assert!(stage1.contains(&format!("assert_eq!(dx_core::VERSION, \"{beta}\");")));
        assert!(stage1.contains(&format!(
            "Version::parse(\"{beta}\").expect(\"parse current\")"
        )));
        let apk_tests = read(root, "rust/dx-device/src/apk/tests.rs");
        assert_eq!(
            apk_tests
                .matches(&format!("ver(Some({beta_code}), Some(\"{beta}\"))"))
                .count(),
            2
        );
        assert!(stale_pin_refs(root, &base, Some(base_code), &beta).is_empty());

        let stable = set_version(root, &base).unwrap();
        assert_eq!(stable.previous_version, beta);
        assert_eq!(stable.version_code, Some(stable_code));
        assert!(stable.check.is_ok(), "issues: {:?}", stable.check.issues);
        let version_rs = read(root, "rust/dx-core/src/version.rs");
        assert!(version_rs.contains(&format!("assert_eq!(current, parse(\"{base}\"));")));
        assert!(version_rs.contains("assert_eq!(current.pre, \"\");"));
        assert!(version_rs.contains("assert!(!current.is_prerelease());"));
        assert!(stale_pin_refs(root, &beta, Some(beta_code), &base).is_empty());
    }

    #[test]
    fn set_version_rejects_invalid_version_without_side_effects() {
        let fixture = make_fixture("invalid-version");
        let root = &fixture.root;
        let before = snapshot(root);
        assert!(set_version(root, "not-a-version").is_err());
        assert!(set_version(root, "3.0").is_err());
        assert!(set_version(root, "3.0.0+build").is_err());
        assert_eq!(snapshot(root), before);
    }

    #[test]
    fn stale_pin_refs_detects_leftover_literals() {
        let fixture = make_fixture("stale-pins");
        let root = &fixture.root;
        let base = read_workspace_version(root).unwrap();
        let base_code = crate::manifest_version_code(root).unwrap();
        let (major, minor, patch) = semver_parts(&base);
        let target = format!("{major}.{minor}.{}", patch + 1);
        let target_code = base_code + 1;
        assert!(set_version(root, &target).unwrap().check.is_ok());
        assert!(stale_pin_refs(root, &base, Some(base_code), &target).is_empty());

        let manifest_path = root.join("android/AndroidManifest.xml");
        let manifest = fs::read_to_string(&manifest_path).unwrap();
        let stale = manifest
            .replace(
                &format!("android:versionName=\"{target}\""),
                &format!("android:versionName=\"{base}\""),
            )
            .replace(
                &format!("android:versionCode=\"{target_code}\""),
                &format!("android:versionCode=\"{base_code}\""),
            );
        assert_ne!(stale, manifest);
        fs::write(&manifest_path, stale).unwrap();

        let version_path = root.join("rust/dx-core/src/version.rs");
        let version_rs = fs::read_to_string(&version_path).unwrap();
        let stale_rs = version_rs.replace(
            &format!("assert_eq!(current, parse(\"{target}\"));"),
            &format!("assert_eq!(current, parse(\"{base}\"));"),
        );
        assert_ne!(stale_rs, version_rs);
        fs::write(&version_path, stale_rs).unwrap();

        let lock_path = root.join("rust/Cargo.lock");
        let lock = fs::read_to_string(&lock_path).unwrap();
        let stale_lock = lock.replacen(
            &format!("version = \"{target}\""),
            &format!("version = \"{base}\""),
            1,
        );
        assert_ne!(stale_lock, lock);
        fs::write(&lock_path, stale_lock).unwrap();

        let pins = stale_pin_refs(root, &base, Some(base_code), &target);
        assert!(
            pins.iter()
                .any(|hit| hit.starts_with("android/AndroidManifest.xml:")),
            "manifest hit missing: {pins:?}"
        );
        assert!(
            pins.iter()
                .filter(|hit| hit.starts_with("android/AndroidManifest.xml:"))
                .count()
                == 2,
            "expected 2 manifest hits: {pins:?}"
        );
        assert!(
            pins.iter()
                .any(|hit| hit.starts_with("rust/dx-core/src/version.rs:")),
            "version.rs hit missing: {pins:?}"
        );
        assert!(
            pins.iter().any(|hit| hit.starts_with("rust/Cargo.lock:")),
            "lock hit missing: {pins:?}"
        );
        assert!(
            pins.iter().all(|hit| !hit.contains("target/")),
            "unexpected target hit: {pins:?}"
        );
    }

    #[test]
    fn stale_version_refs_scans_rust_and_tests_only() {
        let fixture = make_fixture("stale-scan");
        let root = &fixture.root;
        fs::create_dir_all(root.join("rust/demo")).unwrap();
        fs::write(
            root.join("rust/demo/old.rs"),
            "let a = \"3.0.0\";\nlet b = \"3.0.0\";\n",
        )
        .unwrap();
        fs::write(root.join("rust/demo/notes.txt"), "3.0.0\n").unwrap();
        fs::create_dir_all(root.join("rust/demo/target")).unwrap();
        fs::write(root.join("rust/demo/target/skip.rs"), "3.0.0\n").unwrap();
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::write(root.join("tests/legacy.py"), "# 3.0.0\n").unwrap();
        fs::write(root.join("tests/readme.txt"), "3.0.0\n").unwrap();

        let hits = stale_version_refs("3.0.0", root);
        assert!(hits.contains(&"rust/demo/old.rs:1".to_string()), "{hits:?}");
        assert!(hits.contains(&"rust/demo/old.rs:2".to_string()), "{hits:?}");
        assert!(hits.contains(&"tests/legacy.py:1".to_string()), "{hits:?}");
        assert!(!hits.iter().any(|hit| hit.contains("skip.rs")), "{hits:?}");
        assert!(!hits.iter().any(|hit| hit.ends_with(".txt")), "{hits:?}");
        assert!(stale_version_refs("0.0.0-never", root).is_empty());
    }

    // --------------------------------------------------------------- release

    #[test]
    fn checksum_body_appends_or_skips_table() {
        let assets = vec![
            LocalAsset {
                path: PathBuf::from("dist/DroidExtend.apk"),
                name: "DroidExtend.apk".to_string(),
                size: 12,
                sha256: "abc123".to_string(),
            },
            LocalAsset {
                path: PathBuf::from("dist/DroidExtend-Setup-3.0.1.exe"),
                name: "DroidExtend-Setup-3.0.1.exe".to_string(),
                size: 345,
                sha256: "def456".to_string(),
            },
        ];
        let body = checksum_body("# Release 3.0.1\n\nbody\n\n", &assets);
        assert_eq!(
            body,
            "# Release 3.0.1\n\nbody\n\n### 校验\n\n| 文件 | 大小 | SHA256 |\n|---|---|---|\n| `DroidExtend.apk` | 12 bytes | `abc123` |\n| `DroidExtend-Setup-3.0.1.exe` | 345 bytes | `def456` |\n"
        );
        let with_h2 = "# Release\n\n## 校验\n\ncustom table\n";
        assert_eq!(
            checksum_body(with_h2, &assets),
            "# Release\n\n## 校验\n\ncustom table"
        );
        let with_h3 = "# Release\n\n### 校验\n\ntable\n\n";
        assert_eq!(
            checksum_body(with_h3, &assets),
            "# Release\n\n### 校验\n\ntable"
        );
    }

    #[test]
    fn local_asset_computes_size_and_sha256() {
        let fixture = make_fixture("local-asset");
        let path = fixture.root.join("asset.bin");
        fs::write(&path, b"hello").unwrap();
        let asset = LocalAsset::from_path(path).unwrap();
        assert_eq!(asset.name, "asset.bin");
        assert_eq!(asset.size, 5);
        assert_eq!(
            asset.sha256,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn parse_release_args_handles_all_options() {
        let args: Vec<String> = [
            "3.0.1",
            "--notes",
            "n.md",
            "--message",
            "subject",
            "--build",
            "--prerelease",
            "--dry-run",
            "--branch",
            "dev",
            "--asset",
            "a.bin",
            "--asset",
            "b.bin",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let parsed = parse_release_args(&args).unwrap();
        assert_eq!(parsed.version.as_deref(), Some("3.0.1"));
        assert_eq!(parsed.notes.as_deref(), Some("n.md"));
        assert_eq!(parsed.message.as_deref(), Some("subject"));
        assert!(parsed.build && parsed.prerelease && parsed.dry_run);
        assert_eq!(parsed.branch.as_deref(), Some("dev"));
        assert_eq!(
            parsed.assets,
            vec!["a.bin".to_string(), "b.bin".to_string()]
        );
        assert_eq!(parsed.bump, None);

        let bump = parse_release_args(&["--bump".to_string(), "minor".to_string()]).unwrap();
        assert_eq!(bump.bump.as_deref(), Some("minor"));
        assert_eq!(bump.version, None);

        let version_flag =
            parse_release_args(&["--version".to_string(), "v3.0.1".to_string()]).unwrap();
        assert_eq!(version_flag.version.as_deref(), Some("v3.0.1"));

        let help = parse_release_args(&["--help".to_string()]).unwrap();
        assert!(help.help);

        assert!(parse_release_args(&[
            "3.0.1".to_string(),
            "--bump".to_string(),
            "patch".to_string()
        ])
        .is_err());
        assert!(parse_release_args(&["--bump".to_string(), "huge".to_string()]).is_err());
        assert!(parse_release_args(&["--notes".to_string()]).is_err());
        assert!(parse_release_args(&["--unknown".to_string()]).is_err());
        assert!(parse_release_args(&["1".to_string(), "2".to_string()]).is_err());
    }

    fn write_notes(root: &Path) {
        fs::write(root.join("notes.md"), "## Notes\n\nRelease body line.\n").unwrap();
        fs::write(root.join("extra.bin"), b"extra-asset").unwrap();
    }

    #[test]
    fn release_dry_run_has_zero_side_effects() {
        let fixture = make_fixture("dry-run");
        let root = &fixture.root;
        write_notes(root);
        let before = snapshot(root);
        let args: Vec<String> = [
            "3.0.1",
            "--notes",
            "notes.md",
            "--asset",
            "extra.bin",
            "--branch",
            "rust-rewrite",
            "--dry-run",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let parsed = parse_release_args(&args).unwrap();
        let code = execute_release(root, &parsed).unwrap();
        assert_eq!(code, 0);
        assert_eq!(snapshot(root), before, "dry-run must not modify anything");
    }

    #[test]
    fn release_dry_run_beta_and_missing_notes_stay_side_effect_free() {
        let fixture = make_fixture("dry-run-beta");
        let root = &fixture.root;
        write_notes(root);
        let before = snapshot(root);

        let args: Vec<String> = ["3.0.1-beta.1", "--notes", "notes.md", "--dry-run"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = parse_release_args(&args).unwrap();
        assert_eq!(execute_release(root, &parsed).unwrap(), 0);

        let missing_args: Vec<String> = ["3.0.1", "--notes", "missing-notes-file.md", "--dry-run"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = parse_release_args(&missing_args).unwrap();
        assert_eq!(execute_release(root, &parsed).unwrap(), 0);
        assert_eq!(snapshot(root), before, "dry-run must not modify anything");
    }

    #[test]
    fn release_argument_and_missing_input_errors_are_side_effect_free() {
        let fixture = make_fixture("release-errors");
        let root = &fixture.root;
        write_notes(root);
        let before = snapshot(root);

        let invalid =
            parse_release_args(&["bad-version".to_string(), "--dry-run".to_string()]).unwrap();
        let err = execute_release(root, &invalid).unwrap_err();
        assert_eq!(err.code(), 2);

        let missing_notes: Vec<String> = ["3.0.1", "--notes", "nope.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = parse_release_args(&missing_notes).unwrap();
        let err = execute_release(root, &parsed).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(
            err.message().contains("notes file not found"),
            "{}",
            err.message()
        );

        let missing_asset: Vec<String> = ["3.0.0", "--notes", "notes.md", "--asset", "missing.bin"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = parse_release_args(&missing_asset).unwrap();
        let err = execute_release(root, &parsed).unwrap_err();
        assert_eq!(err.code(), 1);
        assert!(err.message().contains("缺少额外资产"), "{}", err.message());
        assert_eq!(snapshot(root), before);
    }

    #[test]
    fn git_secret_recording_and_redaction() {
        let mut secrets: Vec<String> = Vec::new();
        Git::record_secrets(
            &[
                "push".to_string(),
                "https://owner:supersecret@github.com/Blank2007/DroidExtend.git".to_string(),
                "rust-rewrite".to_string(),
            ],
            &mut secrets,
        );
        assert_eq!(secrets, vec!["supersecret".to_string()]);
        assert_eq!(
            redact_secrets(
                "fatal: unable to access https://owner:supersecret@github.com",
                &secrets
            ),
            "fatal: unable to access https://owner:***@github.com"
        );
        assert_eq!(redact_secrets("token=supersecret", &secrets), "token=***");
        let mut no_colon: Vec<String> = Vec::new();
        Git::record_secrets(
            &["https://bare-token@github.com/x/y.git".to_string()],
            &mut no_colon,
        );
        assert_eq!(no_colon, vec!["bare-token".to_string()]);
        let mut non_github: Vec<String> = Vec::new();
        Git::record_secrets(
            &["https://user:pass@example.com/x.git".to_string()],
            &mut non_github,
        );
        assert!(non_github.is_empty());
    }

    #[test]
    fn pick_token_prefers_env_then_files() {
        let candidates = vec![
            ("first".to_string(), "  \n".to_string()),
            ("second".to_string(), " file-token \n".to_string()),
        ];
        assert_eq!(
            pick_token(Some(" env-token "), &candidates),
            Some(("env-token".to_string(), "$GITHUB_TOKEN".to_string()))
        );
        assert_eq!(
            pick_token(Some("   "), &candidates),
            Some(("file-token".to_string(), "second".to_string()))
        );
        assert_eq!(
            pick_token(None, &candidates),
            Some(("file-token".to_string(), "second".to_string()))
        );
        assert_eq!(pick_token(None, &[]), None);
    }
}
