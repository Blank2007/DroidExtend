//! `dx-update` -- GitHub Releases queries, asset selection and verification, download
//! handling and the hidden installer handoff.
//!
//! This crate is the Rust replacement for the legacy Python updater (`host/update.py`,
//! `host/version.py`, `host/ps.py` and the update part of `host/webui_core.py`).
//! Everything here is stateless: every call opens what it needs (a fresh WinHTTP
//! session, a fresh SHA-256 hasher) and returns plain data, so the GUI may drive it
//! from its update worker thread without any locking.
//!
//! Public surface:
//!
//! * constants [`RELEASES_URL`], [`API_BASE`], [`LATEST_RELEASE_API`], [`LIST_API`],
//!   [`SETUP_PREFIX`], [`SETUP_SUFFIX`], [`MAX_BYTES`], [`CHUNK`], [`ASSET_HOSTS`]
//! * version ordering: [`is_pre`], [`ver_key`], [`newer`]
//! * release check: [`check`] (GUI shape) / [`check_release`] (legacy shape)
//! * download and verification: [`download`], [`host_allowed`]
//! * folder policy: [`update_dir`]
//! * hidden installer handoff: [`run_installer`]
//!
//! Network access uses WinHTTP through a small FFI module (`http.rs`) because the
//! workspace has no HTTP client crate; the system proxy is honoured through
//! `WINHTTP_ACCESS_TYPE_DEFAULT_PROXY` and `HTTPS_PROXY` / `HTTP_PROXY` override it
//! when set.  Downloads never follow redirects inside WinHTTP: each `Location` header
//! is resolved and allowlist-checked in Rust before the next hop is requested.

pub mod announce;
mod http;
mod install;
#[cfg(test)]
mod tests;

pub use install::run_installer;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use dx_core::serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use url::Url;

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "GitHub Releases queries, prerelease ordering, asset selection, SHA-256/size/MZ/allowlist verification, download progress and cancellation, update handoff and update_dir policy.";

/// Workspace version, inherited from `[workspace.package]` through `dx-core`.
pub const VERSION: &str = dx_core::VERSION;

/// GitHub Releases page of the project (default value of the update dialog link).
pub const RELEASES_URL: &str = "https://github.com/Blank2007/DroidExtend/releases";

/// GitHub REST API base URL of the repository.
pub const API_BASE: &str = "https://api.github.com/repos/Blank2007/DroidExtend";

/// API endpoint of the latest stable (non-draft, non-prerelease) release.
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest";

/// API endpoint listing the 20 most recent releases (used when prereleases are enabled).
pub const LIST_API: &str =
    "https://api.github.com/repos/Blank2007/DroidExtend/releases?per_page=20";

/// Host of the GitHub REST API (allowed for API requests, never for asset downloads).
pub const API_HOST: &str = "api.github.com";

/// File-name prefix of the Windows installer asset.
pub const SETUP_PREFIX: &str = "DroidExtend-Setup-";

/// File-name suffix of the Windows installer asset (matched case-insensitively).
pub const SETUP_SUFFIX: &str = ".exe";

/// Hard upper bound for one download: 200 MiB.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// Streaming chunk size: 256 KiB.
pub const CHUNK: usize = 256 * 1024;

/// Hosts considered GitHub-official for assets and for every download hop.
pub const ASSET_HOSTS: [&str; 4] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

/// Timeout for GitHub API requests.
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
/// Timeout for each socket step of an asset download.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum number of redirects followed for one request.
const MAX_REDIRECTS: usize = 10;
/// Maximum accepted API response body (16 MiB).
const MAX_API_BYTES: usize = 16 * 1024 * 1024;
/// Header value of the `Accept` header for GitHub API requests.
const API_ACCEPT: &str = "application/vnd.github+json";

/// Returns the workspace version shared by every crate.
#[must_use]
pub fn version() -> &'static str {
    VERSION
}

/// `User-Agent` sent on every request: `DroidExtend/<VERSION>`.
#[must_use]
pub fn user_agent() -> String {
    format!("DroidExtend/{VERSION}")
}

// ---------------------------------------------------------------------------
// Version ordering
// ---------------------------------------------------------------------------

/// Returns `true` when `v` carries a prerelease marker (`alpha`, `beta`, `rc`,
/// `pre`, `preview` or `dev`, case-insensitive), matching legacy `is_pre`.
#[must_use]
pub fn is_pre(v: &str) -> bool {
    const TAGS: [&str; 6] = ["alpha", "beta", "rc", "pre", "preview", "dev"];
    let lower = v.to_ascii_lowercase();
    TAGS.iter().any(|tag| lower.contains(tag))
}

/// Parse one decimal run, saturating instead of rejecting absurdly large numbers.
fn parse_number(digits: &str) -> u64 {
    digits.parse::<u64>().unwrap_or(u64::MAX)
}

/// Sort key of a version string, matching legacy `ver_key` exactly.
///
/// The string is trimmed and stripped of leading `v`/`V` characters.  Every run of
/// ASCII digits is collected.  For prerelease strings a fourth (prerelease tail)
/// number is dropped; the list is padded with zeros to three entries.  The second
/// tuple element is `1` for stable versions and `0` for prereleases, so a stable
/// version sorts above a prerelease with the same numbers.
#[must_use]
pub fn ver_key(v: &str) -> ((u64, u64, u64), u8) {
    let s = v.trim().trim_start_matches(['v', 'V']);
    let pre = is_pre(s);
    let mut nums: Vec<u64> = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in s.char_indices() {
        if ch.is_ascii_digit() {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(from) = start.take() {
            nums.push(parse_number(&s[from..idx]));
        }
    }
    if let Some(from) = start {
        nums.push(parse_number(&s[from..]));
    }
    if pre && nums.len() > 3 {
        nums.truncate(3);
    }
    while nums.len() < 3 {
        nums.push(0);
    }
    ((nums[0], nums[1], nums[2]), if pre { 0 } else { 1 })
}

/// Compare two prerelease tails (the text after the first `-`) identifier by
/// identifier, the way semver orders them: numeric identifiers compare as
/// numbers, numeric identifiers sort below alphanumeric ones, and a shorter
/// list sorts below a longer one that starts with the same identifiers.
fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let xn = !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
                let yn = !y.is_empty() && y.bytes().all(|c| c.is_ascii_digit());
                let ord = match (xn, yn) {
                    (true, true) => {
                        let xs = x.trim_start_matches('0');
                        let ys = y.trim_start_matches('0');
                        xs.len().cmp(&ys.len()).then_with(|| xs.cmp(ys))
                    }
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Total ordering of two version strings: [`ver_key`] first, then the
/// prerelease tail (`-beta` < `-beta.1` < `-beta.2` < `-beta.10` < `-rc.1`).
#[must_use]
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let ka = ver_key(a);
    let kb = ver_key(b);
    if ka != kb {
        return ka.cmp(&kb);
    }
    let sa = a.trim().trim_start_matches(['v', 'V']);
    let sb = b.trim().trim_start_matches(['v', 'V']);
    if sa == sb {
        return std::cmp::Ordering::Equal;
    }
    let ta = sa.split_once('-').map_or("", |(_, tail)| tail);
    let tb = sb.split_once('-').map_or("", |(_, tail)| tail);
    cmp_prerelease(ta, tb)
}

/// Returns `true` when `latest` should be offered as an update over `current`.
///
/// Compares [`compare_versions`]: a newer numeric tuple wins, a stable release
/// beats a prerelease with the same numbers, and prerelease tails are ordered
/// identifier by identifier (`-beta` < `-beta.1` < `-beta.2` < `-beta.10`).
/// Empty `latest` never counts as newer.
#[must_use]
pub fn newer(latest: &str, current: &str) -> bool {
    let la = latest.trim().trim_start_matches(['v', 'V']);
    if la.is_empty() {
        return false;
    }
    compare_versions(latest, current) == std::cmp::Ordering::Greater
}

// ---------------------------------------------------------------------------
// Public data shapes
// ---------------------------------------------------------------------------

/// Installer asset (`DroidExtend-Setup-*.exe`) attached to a release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupAsset {
    /// File name of the asset, e.g. `DroidExtend-Setup-3.2.0.exe`.
    pub name: String,
    /// Download URL (`browser_download_url`).
    pub url: String,
    /// Size in bytes reported by GitHub (`0` when unknown).
    pub size: u64,
    /// Lower-case hex SHA-256, empty when neither `digest` nor the release body provides one.
    pub sha256: String,
}

impl SetupAsset {
    /// JSON object `{name,url,size,sha256}` used by the GUI snapshot.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("name".to_string(), Value::String(self.name.clone()));
        map.insert("url".to_string(), Value::String(self.url.clone()));
        map.insert("size".to_string(), Value::from(self.size));
        map.insert("sha256".to_string(), Value::String(self.sha256.clone()));
        Value::Object(map)
    }
}

/// Name used by the GUI wiring for [`SetupAsset`] (same struct).
pub type UpdateAsset = SetupAsset;

/// Update information rendered by the update dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Latest version without a leading `v`.
    pub latest: String,
    /// Release page (`html_url`, falling back to [`RELEASES_URL`]).
    pub url: String,
    /// Whether the latest version is a prerelease.
    pub pre: bool,
    /// Release body / notes.
    pub notes: String,
    /// Installer asset when the release carries one.
    pub setup: Option<UpdateAsset>,
}

impl UpdateInfo {
    /// JSON object `{latest,url,pre,notes,setup}`; `setup` is `null` when absent.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("latest".to_string(), Value::String(self.latest.clone()));
        map.insert("url".to_string(), Value::String(self.url.clone()));
        map.insert("pre".to_string(), Value::Bool(self.pre));
        map.insert("notes".to_string(), Value::String(self.notes.clone()));
        map.insert(
            "setup".to_string(),
            match &self.setup {
                Some(asset) => asset.to_json(),
                None => Value::Null,
            },
        );
        Value::Object(map)
    }
}

/// Legacy-shaped result of one release query (see [`check_release`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseCheck {
    /// Whether a release was fetched and parsed.
    pub ok: bool,
    /// Latest version without a leading `v`.
    pub latest: String,
    /// Whether `latest` is newer than the version passed to the check.
    pub newer: bool,
    /// Release page URL.
    pub url: String,
    /// Whether `latest` is a prerelease.
    pub pre: bool,
    /// Release title.
    pub name: String,
    /// Release body.
    pub notes: String,
    /// `published_at` truncated to `YYYY-MM-DD`.
    pub published: String,
    /// Installer asset when present.
    pub setup: Option<SetupAsset>,
    /// Human-readable error when `ok` is `false`.
    pub error: String,
}

impl ReleaseCheck {
    /// JSON object `{latest,url,pre,notes,setup}` for the update dialog.
    #[must_use]
    pub fn to_update_info(&self) -> Value {
        self.info().to_json()
    }

    /// Typed form of [`Self::to_update_info`].
    #[must_use]
    pub fn info(&self) -> UpdateInfo {
        UpdateInfo {
            latest: self.latest.clone(),
            url: self.url.clone(),
            pre: self.pre,
            notes: self.notes.clone(),
            setup: self.setup.clone(),
        }
    }
}

/// Result of [`check`] in the shape the GUI wiring expects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckResult {
    /// Whether the query succeeded.
    pub ok: bool,
    /// Human-readable error text (no prefix); empty on success.
    pub error: String,
    /// Whether the found release is newer than the running version.
    pub newer: bool,
    /// Update information; `Some` whenever `ok` is `true`, even if not newer.
    pub update: Option<UpdateInfo>,
}

/// Result of [`download`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadResult {
    /// Whether the file was downloaded and verified.
    pub ok: bool,
    /// Final path (`dest`) on success; empty on failure.
    pub path: PathBuf,
    /// Lower-case hex SHA-256 of the streamed bytes when the hash was computed.
    pub sha256: String,
    /// Human-readable error text; empty on success.
    pub error: String,
}

impl DownloadResult {
    /// Lossy string form of [`Self::path`], handy for JSON snapshots.
    #[must_use]
    pub fn path_string(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

// ---------------------------------------------------------------------------
// HTTP plumbing shared by check and download
// ---------------------------------------------------------------------------

/// Why a request did not produce a successful 2xx response.
enum FetchFailure {
    /// Socket / WinHTTP level failure (message from `http.rs`).
    Transport(String),
    /// Non-2xx status that is not a redirect, or a redirect without `Location`.
    Http(u16),
    /// A hop was rejected by the allowlist; holds the final user-facing message.
    Redirect(String),
}

impl FetchFailure {
    /// User-facing error text.
    fn message(&self) -> String {
        match self {
            Self::Transport(err) => format!("网络错误：{err}"),
            Self::Http(status) => format!("HTTP 错误：状态码 {status}"),
            Self::Redirect(msg) => msg.clone(),
        }
    }
}

/// Resolve one `Location` header against the current URL and allowlist-check it.
fn follow_redirect<A, R>(
    current: &str,
    location: &str,
    allow: &A,
    redirect_error: &R,
) -> Result<String, FetchFailure>
where
    A: Fn(&str) -> bool + ?Sized,
    R: Fn(&str) -> String + ?Sized,
{
    let base = Url::parse(current)
        .map_err(|e| FetchFailure::Transport(format!("无效的地址 {current}：{e}")))?;
    let next = base
        .join(location.trim())
        .map_err(|e| FetchFailure::Transport(format!("无效的重定向地址 {location}：{e}")))?
        .to_string();
    if !allow(&next) {
        return Err(FetchFailure::Redirect(redirect_error(&next)));
    }
    Ok(next)
}

/// `GET` `start_url`, following redirects manually with allowlist checks on every hop.
fn fetch_connection<A, R>(
    client: &http::Client,
    start_url: &str,
    headers: &[(&str, &str)],
    allow: A,
    redirect_error: R,
) -> Result<http::Connection, FetchFailure>
where
    A: Fn(&str) -> bool,
    R: Fn(&str) -> String,
{
    let mut current = start_url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let conn = client
            .get(&current, headers)
            .map_err(FetchFailure::Transport)?;
        let status = conn.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = conn.location() else {
                return Err(FetchFailure::Http(status));
            };
            current = follow_redirect(&current, location, &allow, &redirect_error)?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(FetchFailure::Http(status));
        }
        return Ok(conn);
    }
    Err(FetchFailure::Transport("重定向次数过多".to_string()))
}

// ---------------------------------------------------------------------------
// Release check
// ---------------------------------------------------------------------------

/// Default error-shaped result; `url` stays [`RELEASES_URL`] like the legacy updater.
fn check_error(message: String) -> ReleaseCheck {
    ReleaseCheck {
        url: RELEASES_URL.to_string(),
        error: message,
        ..ReleaseCheck::default()
    }
}

/// Query GitHub Releases and report the outcome in the GUI-ready [`CheckResult`] shape.
///
/// `prerelease == false` queries `/releases/latest`; `prerelease == true` queries
/// `/releases?per_page=20`, ignores drafts and picks the highest [`ver_key`].
/// On success `update` is always `Some` (inspect `newer` to decide whether to show
/// the dialog); on failure `ok == false`, `update == None` and `error` carries the
/// bare error text (no prefix).
#[must_use]
pub fn check(current: &str, prerelease: bool) -> CheckResult {
    into_check_result(check_release(prerelease, current))
}

/// Map a legacy [`ReleaseCheck`] onto the GUI-ready [`CheckResult`] shape.
fn into_check_result(release: ReleaseCheck) -> CheckResult {
    if release.ok {
        CheckResult {
            ok: true,
            error: String::new(),
            newer: release.newer,
            update: Some(release.info()),
        }
    } else {
        CheckResult {
            ok: false,
            error: release.error,
            newer: false,
            update: None,
        }
    }
}

/// Query GitHub Releases (legacy argument order) and return the full [`ReleaseCheck`].
///
/// Synchronous; uses an 8 second timeout.  `prerelease == false` queries
/// [`LATEST_RELEASE_API`]; `prerelease == true` queries [`LIST_API`], ignores drafts
/// and picks the entry with the highest [`ver_key`] of `tag_name` (falling back to
/// `name`).  The installer asset is the first asset whose name starts with
/// [`SETUP_PREFIX`] and ends with [`SETUP_SUFFIX`] (case-insensitive); its SHA-256
/// comes from `digest` (`sha256:<hex>`) and otherwise from a 64-hex token on a line
/// of the release body that mentions the asset file name.  Malformed JSON never
/// panics: it yields `ok == false` with a Chinese error message.
#[must_use]
pub fn check_release(prerelease: bool, current: &str) -> ReleaseCheck {
    let endpoint = if prerelease {
        LIST_API
    } else {
        LATEST_RELEASE_API
    };
    let client = http::Client::new(CHECK_TIMEOUT);
    let agent = user_agent();
    let headers = [("User-Agent", agent.as_str()), ("Accept", API_ACCEPT)];
    let redirect_error = |next: &str| format!("接口被重定向到非 GitHub 域名，已拒绝：{next}");
    let mut conn = match fetch_connection(
        &client,
        endpoint,
        &headers,
        api_host_allowed,
        redirect_error,
    ) {
        Ok(conn) => conn,
        Err(failure) => return check_error(failure.message()),
    };
    let mut body = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match conn.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&buf[..n]);
                if body.len() > MAX_API_BYTES {
                    return check_error("返回内容过大".to_string());
                }
            }
            Err(err) => return check_error(format!("网络错误：{err}")),
        }
    }
    let text = String::from_utf8_lossy(&body);
    parse_release_body(&text, prerelease, current)
}

/// Parse a JSON response body of either endpoint (used directly by unit tests).
fn parse_release_body(body: &str, prerelease: bool, current: &str) -> ReleaseCheck {
    let value: Value = match dx_core::serde_json::from_str(body) {
        Ok(value) => value,
        Err(err) => return check_error(format!("返回内容解析失败：{err}")),
    };
    parse_release_value(&value, prerelease, current)
}

/// Turn a decoded API value into a [`ReleaseCheck`].
fn parse_release_value(value: &Value, prerelease: bool, current: &str) -> ReleaseCheck {
    if prerelease {
        let Some(items) = value.as_array() else {
            return check_error("返回内容不是版本列表".to_string());
        };
        let Some(selected) = latest_from_list(items) else {
            return check_error("没有找到任何已发布的版本".to_string());
        };
        release_from_object(selected, current)
    } else if value.is_object() {
        release_from_object(value, current)
    } else {
        check_error("返回内容不是 JSON 对象".to_string())
    }
}

/// Build a successful [`ReleaseCheck`] from one release object.
fn release_from_object(data: &Value, current: &str) -> ReleaseCheck {
    let latest = or_string(data.get("tag_name"), data.get("name"))
        .trim_start_matches(['v', 'V'])
        .to_string();
    let url_raw = or_string(data.get("html_url"), None);
    let url = if url_raw.is_empty() {
        RELEASES_URL.to_string()
    } else {
        url_raw
    };
    let name = or_string(data.get("name"), None);
    let notes = or_string(data.get("body"), None);
    let published: String = or_string(data.get("published_at"), None)
        .chars()
        .take(10)
        .collect();
    let pre = is_pre(&latest);
    let newer_flag = newer(&latest, current);
    let setup = pick_asset(data).map(|asset| {
        let asset_name = or_string(asset.get("name"), None);
        let asset_url = or_string(asset.get("browser_download_url"), None);
        let asset_size = py_int(asset.get("size")).max(0) as u64;
        let mut sha256 = digest_sha(asset.get("digest"));
        if sha256.is_empty() {
            sha256 = sha_from_notes(&notes, &asset_name);
        }
        SetupAsset {
            name: asset_name,
            url: asset_url,
            size: asset_size,
            sha256,
        }
    });
    ReleaseCheck {
        ok: true,
        latest,
        newer: newer_flag,
        url,
        pre,
        name,
        notes,
        published,
        setup,
        error: String::new(),
    }
}

/// Pick the release with the highest [`ver_key`] among non-draft entries.
fn latest_from_list(items: &[Value]) -> Option<&Value> {
    let mut best: Option<&Value> = None;
    for item in items {
        if !item.is_object() || truthy(item.get("draft")) {
            continue;
        }
        match best {
            None => best = Some(item),
            Some(selected) => {
                if compare_versions(&release_version(item), &release_version(selected))
                    == std::cmp::Ordering::Greater
                {
                    best = Some(item);
                }
            }
        }
    }
    best
}

/// `tag_name` (or `name`) of a release object.
fn release_version(release: &Value) -> String {
    or_string(release.get("tag_name"), release.get("name"))
}

/// First installer asset (`DroidExtend-Setup-*.exe`) of a release object.
fn pick_asset(data: &Value) -> Option<&Value> {
    let assets = data.get("assets")?.as_array()?;
    assets.iter().find(|asset| {
        let name = or_string(asset.get("name"), None);
        name.starts_with(SETUP_PREFIX) && name.to_ascii_lowercase().ends_with(SETUP_SUFFIX)
    })
}

/// Python truthiness of an optional JSON value.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(num)) => num.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

/// Python `str(value)` of an optional JSON value.
fn py_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(Value::Number(num)) => num.to_string(),
        Some(other) => other.to_string(),
    }
}

/// Python `str(a or b or '')`.
fn or_string(a: Option<&Value>, b: Option<&Value>) -> String {
    if truthy(a) {
        py_str(a)
    } else if truthy(b) {
        py_str(b)
    } else {
        String::new()
    }
}

/// Python `int(value or 0)`; malformed values yield `0` instead of raising.
fn py_int(value: Option<&Value>) -> i64 {
    let Some(v) = value else {
        return 0;
    };
    if !truthy(Some(v)) {
        return 0;
    }
    match v {
        Value::Number(num) => num
            .as_i64()
            .or_else(|| num.as_u64().map(|u| i64::try_from(u).unwrap_or(i64::MAX)))
            .or_else(|| num.as_f64().map(|f| f.trunc() as i64))
            .unwrap_or(0),
        Value::String(text) => text.trim().parse::<i64>().unwrap_or(0),
        Value::Bool(flag) => i64::from(*flag),
        _ => 0,
    }
}

/// `sha256:<hex>` from an asset `digest` field, lower-cased; empty when invalid.
fn digest_sha(value: Option<&Value>) -> String {
    if !truthy(value) {
        return String::new();
    }
    let raw = py_str(value).trim().to_ascii_lowercase();
    let hex = raw.strip_prefix("sha256:").unwrap_or(&raw);
    if is_hex64(hex) {
        hex.to_string()
    } else {
        String::new()
    }
}

/// Whether `text` is exactly 64 ASCII hex digits.
fn is_hex64(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Find a 64-hex token on a line of the release body that mentions `name`.
fn sha_from_notes(notes: &str, name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    for line in notes.lines() {
        if !line.contains(name) {
            continue;
        }
        if let Some(found) = find_hex64(line) {
            return found;
        }
    }
    String::new()
}

/// First `\b[0-9a-fA-F]{64}\b` token of `line`, lower-cased.
fn find_hex64(line: &str) -> Option<String> {
    let mut start: Option<usize> = None;
    for (idx, ch) in line.char_indices() {
        if ch.is_alphanumeric() || ch == '_' {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(from) = start.take() {
            if let Some(found) = hex64_token(&line[from..idx]) {
                return Some(found);
            }
        }
    }
    if let Some(from) = start {
        if let Some(found) = hex64_token(&line[from..]) {
            return Some(found);
        }
    }
    None
}

/// Lower-case `token` when it is exactly 64 hex digits.
fn hex64_token(token: &str) -> Option<String> {
    if is_hex64(token) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Host allowlist
// ---------------------------------------------------------------------------

/// Whether `url` is `https` on one of [`ASSET_HOSTS`] (GitHub-official asset hosts).
#[must_use]
pub fn host_allowed(url: &str) -> bool {
    host_in(url, &ASSET_HOSTS)
}

/// Whether `url` is allowed for GitHub API requests (`api.github.com` or asset hosts).
fn api_host_allowed(url: &str) -> bool {
    host_in(url, &ASSET_HOSTS) || host_in(url, &[API_HOST])
}

/// `https` scheme and a host contained in `hosts` (case-insensitive).
fn host_in(url: &str, hosts: &[&str]) -> bool {
    match Url::parse(url) {
        Ok(parsed) => {
            parsed.scheme() == "https"
                && parsed
                    .host_str()
                    .map(|host| {
                        hosts
                            .iter()
                            .any(|allowed| host.eq_ignore_ascii_case(allowed))
                    })
                    .unwrap_or(false)
        }
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Download
// ---------------------------------------------------------------------------

/// Error-shaped download result.
fn download_error(sha256: String, message: String) -> DownloadResult {
    DownloadResult {
        ok: false,
        path: PathBuf::new(),
        sha256,
        error: message,
    }
}

/// `<dest>.part`, built the way legacy Python concatenated `str(dest) + '.part'`.
fn part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

/// Delete a partial file, ignoring errors.
fn remove_part(part: &Path) {
    let _ = fs::remove_file(part);
}

/// Lower-case hex encoding of a digest.
fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Parse a `Content-Length` header value; invalid or missing yields `None`.
fn parse_content_length(raw: Option<&str>) -> Option<u64> {
    raw.and_then(|text| text.trim().parse::<u64>().ok())
}

/// Normalise a caller-supplied expected SHA-256; `None` unless it is 64 hex digits.
fn normalize_want(sha256: &str) -> Option<String> {
    let want = sha256.trim().to_ascii_lowercase();
    if is_hex64(&want) {
        Some(want)
    } else {
        None
    }
}

/// Download `url` into `dest` with legacy verification and cleanup semantics.
///
/// Mirrors legacy `host/update.py::download`:
///
/// * `sha256` must be exactly 64 hex digits (case-insensitive), otherwise the
///   download is refused with `官方没有给出校验和，为安全起见拒绝下载。`.
/// * `url` must be `https` on one of [`ASSET_HOSTS`]; the same check runs on every
///   redirect hop (`下载被重定向到非 GitHub 域名，已拒绝：<url>`).
/// * Bytes stream into `<dest>.part` in [`CHUNK`] pieces.  `on_progress(0, total)`
///   is invoked once right before the first chunk (after headers were accepted),
///   then `on_progress(done, total)` after every piece; `total` is `size` when
///   non-zero and otherwise the response `Content-Length` (`0` when unknown).
/// * `cancel` is polled before each chunk; `true` deletes `.part` and returns
///   `已取消。`.
/// * The announced total and [`MAX_BYTES`] are enforced before streaming, and
///   [`MAX_BYTES`] is re-checked against the bytes actually received.
/// * After streaming: byte count must equal the announced total and `size` (when
///   non-zero) (`大小不符：官方 N 字节，实际 M 字节。`), the SHA-256 must match
///   (`校验和不符，文件可能被篡改。\n官方 ...\n实际 ...`), the first two bytes
///   must be `MZ` (`文件格式校验失败：...`), and only then is `.part` renamed over
///   `dest` (`写入失败：...` on error).
/// * `.part` is removed on every failure path, including validation failures that
///   happen before any byte is written (legacy left a pre-existing stale `.part`
///   untouched in that corner case).
///
/// On success `DownloadResult::path` is `dest`, `sha256` is the computed digest
/// and `error` is empty.  On failure `ok` is `false`, `path` is empty, `error`
/// is the Chinese message above and `sha256` holds the computed digest when the
/// stream completed (empty otherwise), exactly like the legacy result dict.
#[must_use]
pub fn download(
    url: &str,
    dest: &Path,
    sha256: &str,
    size: u64,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &dyn Fn() -> bool,
) -> DownloadResult {
    let Some(want) = normalize_want(sha256) else {
        return download_error(
            String::new(),
            "官方没有给出校验和，为安全起见拒绝下载。".to_string(),
        );
    };
    if !host_allowed(url) {
        return download_error(
            String::new(),
            format!("下载地址不是 GitHub 官方域名，已拒绝：{url}"),
        );
    }
    let part = part_path(dest);
    let client = http::Client::new(DOWNLOAD_TIMEOUT);
    let agent = user_agent();
    let headers = [("User-Agent", agent.as_str())];
    let redirect_error = |next: &str| format!("下载被重定向到非 GitHub 域名，已拒绝：{next}");
    let mut conn = match fetch_connection(&client, url, &headers, host_allowed, redirect_error) {
        Ok(conn) => conn,
        Err(failure) => {
            remove_part(&part);
            return download_error(String::new(), failure.message());
        }
    };
    let announced = if size != 0 {
        size
    } else {
        parse_content_length(conn.content_length_raw()).unwrap_or(0)
    };
    if announced > MAX_BYTES {
        remove_part(&part);
        return download_error(
            String::new(),
            format!("文件异常大（{announced} 字节），已拒绝。"),
        );
    }
    let mut file = match File::create(&part) {
        Ok(file) => file,
        Err(err) => {
            remove_part(&part);
            return download_error(String::new(), format!("写入失败：{err}"));
        }
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let mut got: u64 = 0;
    on_progress(0, announced);
    loop {
        if cancel() {
            drop(file);
            remove_part(&part);
            return download_error(String::new(), "已取消。".to_string());
        }
        let n = match conn.read(&mut buf) {
            Ok(n) => n,
            Err(err) => {
                drop(file);
                remove_part(&part);
                return download_error(String::new(), format!("网络错误：{err}"));
            }
        };
        if n == 0 {
            break;
        }
        if let Err(err) = file.write_all(&buf[..n]) {
            drop(file);
            remove_part(&part);
            return download_error(String::new(), format!("写入失败：{err}"));
        }
        hasher.update(&buf[..n]);
        got += n as u64;
        if got > MAX_BYTES {
            drop(file);
            remove_part(&part);
            return download_error(String::new(), "超过大小上限".to_string());
        }
        on_progress(got, announced);
    }
    drop(file);
    drop(conn);
    let actual = hex_encode(&hasher.finalize());
    if announced != 0 && got != announced {
        remove_part(&part);
        return download_error(
            actual,
            format!("大小不符：官方 {announced} 字节，实际 {got} 字节。"),
        );
    }
    if size != 0 && got != size {
        remove_part(&part);
        return download_error(
            actual,
            format!("大小不符：官方 {size} 字节，实际 {got} 字节。"),
        );
    }
    if actual != want {
        remove_part(&part);
        return download_error(
            actual.clone(),
            format!("校验和不符，文件可能被篡改。\n官方 {want}\n实际 {actual}"),
        );
    }
    match check_mz(&part) {
        Ok(()) => {}
        Err(message) => {
            remove_part(&part);
            return download_error(actual, format!("文件格式校验失败：{message}"));
        }
    }
    if let Err(err) = fs::rename(&part, dest) {
        remove_part(&part);
        return download_error(actual, format!("写入失败：{err}"));
    }
    DownloadResult {
        ok: true,
        path: dest.to_path_buf(),
        sha256: actual,
        error: String::new(),
    }
}

/// Check that the first two bytes of `part` are `MZ`.
fn check_mz(part: &Path) -> Result<(), String> {
    let mut file = File::open(part).map_err(|err| err.to_string())?;
    let mut magic = [0u8; 2];
    let mut filled = 0usize;
    while filled < magic.len() {
        match file.read(&mut magic[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) => return Err(err.to_string()),
        }
    }
    if filled == magic.len() && &magic == b"MZ" {
        Ok(())
    } else {
        Err("不是 Windows 可执行文件".to_string())
    }
}

// ---------------------------------------------------------------------------
// Update folder policy
// ---------------------------------------------------------------------------

/// Value of an environment variable, if present (empty values are kept, like Python).
fn env_string(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// Home directory the way legacy `expanduser` resolves it on Windows.
fn home_dir() -> Option<String> {
    if let Some(profile) = env_string("USERPROFILE") {
        return Some(profile);
    }
    let home_path = env_string("HOMEPATH")?;
    let drive = env_string("HOMEDRIVE").unwrap_or_default();
    Some(format!("{drive}{home_path}"))
}

/// Expand a leading `~` / `~user` like legacy `ntpath.expanduser` (Windows rules).
fn expand_tilde(raw: &str) -> String {
    if !raw.starts_with('~') {
        return raw.to_string();
    }
    let rest = &raw[1..];
    let (target_user, tail) = match rest.find(['\\', '/']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let Some(userhome) = home_dir() else {
        return raw.to_string();
    };
    if target_user.is_empty() {
        return format!("{userhome}{tail}");
    }
    let current_user = env_string("USERNAME");
    let home = if current_user.as_deref() == Some(target_user) {
        userhome
    } else {
        let base = Path::new(&userhome)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if base.as_deref() != current_user.as_deref() {
            return raw.to_string();
        }
        let Some(parent) = Path::new(&userhome).parent() else {
            return raw.to_string();
        };
        let parent = parent.to_string_lossy();
        if parent.is_empty() {
            target_user.to_string()
        } else {
            format!("{parent}\\{target_user}")
        }
    };
    format!("{home}{tail}")
}

/// Look up an environment variable for variable expansion.
fn lookup_var(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    env_string(name)
}

/// Length in bytes of the UTF-8 sequence starting with `first`.
fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

/// Expand `%VAR%`, `$VAR` and `${VAR}` like legacy `ntpath.expandvars` (Python 3.14).
///
/// Unknown variables are left unchanged, `%%` and `$$` collapse to one literal
/// character, and single-quoted spans are copied verbatim.
fn expand_vars(input: &str) -> String {
    if !input.contains('%') && !input.contains('$') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    while i < len {
        match bytes[i] {
            b'\'' => match input[i + 1..].find('\'') {
                Some(offset) => {
                    let end = i + 1 + offset + 1;
                    out.push_str(&input[i..end]);
                    i = end;
                }
                None => {
                    out.push_str(&input[i..]);
                    i = len;
                }
            },
            b'%' => {
                if i + 1 < len && bytes[i + 1] == b'%' {
                    out.push('%');
                    i += 2;
                    continue;
                }
                match input[i + 1..].find('%') {
                    Some(offset) => {
                        let close = i + 1 + offset;
                        let name = &input[i + 1..close];
                        match lookup_var(name) {
                            Some(value) => out.push_str(&value),
                            None => out.push_str(&input[i..=close]),
                        }
                        i = close + 1;
                    }
                    None => {
                        out.push_str(&input[i..]);
                        i = len;
                    }
                }
            }
            b'$' => {
                if i + 1 >= len {
                    out.push('$');
                    i += 1;
                    continue;
                }
                let next = bytes[i + 1];
                if next == b'$' {
                    out.push('$');
                    i += 2;
                    continue;
                }
                if next == b'{' {
                    match input[i + 2..].find('}') {
                        Some(offset) => {
                            let close = i + 2 + offset;
                            let name = &input[i + 2..close];
                            match lookup_var(name) {
                                Some(value) => out.push_str(&value),
                                None => out.push_str(&input[i..=close]),
                            }
                            i = close + 1;
                        }
                        None => {
                            out.push_str(&input[i..]);
                            i = len;
                        }
                    }
                    continue;
                }
                let mut j = i + 1;
                while j < len
                    && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'-')
                {
                    j += 1;
                }
                if j == i + 1 {
                    out.push('$');
                    i += 1;
                } else {
                    let name = &input[i + 1..j];
                    match lookup_var(name) {
                        Some(value) => out.push_str(&value),
                        None => out.push_str(&input[i..j]),
                    }
                    i = j;
                }
            }
            first => {
                let step = utf8_len(first);
                let end = (i + step).min(len);
                out.push_str(&input[i..end]);
                i = end;
            }
        }
    }
    out
}

/// Whether `dir` can be created and written to (legacy `_writable_dir`).
fn writable_dir(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".de-write-test");
    if File::create(&probe).is_err() {
        return false;
    }
    fs::remove_file(&probe).is_ok()
}

/// Resolve the folder that holds downloaded installers and the apply script.
///
/// `custom` is trimmed, `~` / `~user` and `%VAR%` / `$VAR` are expanded; it is
/// used only when the directory can be created and a write test (`.de-write-test`)
/// succeeds.  Otherwise `data_dir/updates` is created and returned.
#[must_use]
pub fn update_dir(custom: &str, data_dir: &Path) -> PathBuf {
    let raw = custom.trim();
    if !raw.is_empty() {
        let expanded = expand_vars(&expand_tilde(raw));
        if !expanded.is_empty() && writable_dir(Path::new(&expanded)) {
            return PathBuf::from(expanded);
        }
    }
    let fallback = data_dir.join("updates");
    let _ = fs::create_dir_all(&fallback);
    fallback
}
