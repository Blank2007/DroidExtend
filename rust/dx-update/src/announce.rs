//! Repository announcements: fetch, validate, filter and cache the
//! `announcements.json` file hosted in the project's GitHub repository.
//!
//! The maintainer edits one JSON file on `main` and pushes; every client polls
//! it read-only over HTTPS (primary `raw.githubusercontent.com`, fallback
//! `cdn.jsdelivr.net`).  There is no server, no API token and no user data in
//! the request — only `User-Agent: DroidExtend/<version>`.
//!
//! Everything here is pure data handling (plus one blocking fetch) so it can
//! be unit-tested without a window or the network.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dx_core::serde_json::{self, Value};
use url::Url;

use crate::http;

/// Announcement document schema accepted by this client.
pub const SCHEMA: u64 = 1;
/// Maximum number of entries kept from one document.
pub const MAX_ITEMS: usize = 20;
/// Maximum response body size in bytes.
pub const MAX_BYTES: usize = 64 * 1024;
/// Maximum title length in characters.
pub const MAX_TITLE_CHARS: usize = 80;
/// Maximum body length in characters.
pub const MAX_BODY_CHARS: usize = 500;
/// Maximum link caption length in characters.
pub const MAX_LINK_TEXT_CHARS: usize = 40;
/// Per-source request timeout.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(6);
/// Total budget across all sources of one check.
pub const TOTAL_BUDGET: Duration = Duration::from_secs(15);
/// Automatic re-check interval (seconds).
pub const CHECK_INTERVAL_SECS: u64 = 6 * 3600;
/// How long a `seen` entry survives after it disappears from the document.
pub const SEEN_KEEP_DAYS: i64 = 90;

/// Announcement sources in try order: `(source id, url)`.
pub const ANNOUNCE_URLS: [(&str, &str); 2] = [
    (
        "raw",
        "https://raw.githubusercontent.com/Blank2007/DroidExtend/main/announcements.json",
    ),
    (
        "jsdelivr",
        "https://cdn.jsdelivr.net/gh/Blank2007/DroidExtend@main/announcements.json",
    ),
];

/// Hosts the announcement fetch is allowed to talk to (HTTPS only).
pub const ANNOUNCE_HOSTS: [&str; 2] = ["raw.githubusercontent.com", "cdn.jsdelivr.net"];

/// Prefixes accepted for an announcement link.  Mirrors the `open_url`
/// allow-list in `dx-shell/src/bridge.rs` (that crate cannot be a dependency
/// of this one), and `bridge::url_allowed` checks it again on click.
pub const LINK_ALLOW_PREFIXES: [&str; 1] = ["https://github.com/Blank2007/DroidExtend"];

/// Cache file inside the data directory.
pub const CACHE_FILE: &str = "announcements_cache.json";
/// Read/dismissed state file inside the data directory.
pub const STATE_FILE: &str = "announcements_state.json";

/// Severity of one announcement; decides banner accent and sort weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Ordinary information.
    Info,
    /// Important news (release, fix).
    Important,
    /// Warning (outage, broken feature).
    Warning,
}

impl Level {
    /// Canonical wire name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Important => "important",
            Self::Warning => "warning",
        }
    }

    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "important" => Self::Important,
            "warning" => Self::Warning,
            _ => Self::Info,
        }
    }

    /// Higher value sorts first.
    #[must_use]
    pub fn rank(self) -> u8 {
        match self {
            Self::Warning => 2,
            Self::Important => 1,
            Self::Info => 0,
        }
    }
}

/// One validated announcement entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Stable unique id (`[a-z0-9][a-z0-9._-]{0,63}`).
    pub id: String,
    /// Severity.
    pub level: Level,
    /// Chinese / default title.
    pub title: String,
    /// English title, empty when absent.
    pub title_en: String,
    /// Chinese / default body.
    pub body: String,
    /// English body, empty when absent.
    pub body_en: String,
    /// `YYYY-MM-DD`, empty when absent.
    pub published_at: String,
    /// `YYYY-MM-DD`, empty when absent.
    pub expires_at: String,
    /// `MAJOR.MINOR.PATCH` inclusive lower bound.
    pub min_version: Option<String>,
    /// `MAJOR.MINOR.PATCH` exclusive upper bound.
    pub max_version: Option<String>,
    /// Allow-listed URL, `None` when absent or rejected.
    pub link: Option<String>,
    /// Link caption (default language).
    pub link_text: String,
    /// Link caption (English), empty when absent.
    pub link_text_en: String,
    /// Keep in the About list after reading.
    pub pinned: bool,
    /// Whether the client may dismiss the entry.
    pub dismissible: bool,
}

/// Outcome of one fetch attempt across all sources.
#[derive(Debug, Clone)]
pub struct FetchOutcome {
    /// Whether any source produced a valid document.
    pub ok: bool,
    /// Last error (empty on success).
    pub error: String,
    /// Source id that succeeded (`raw` / `jsdelivr`), empty on failure.
    pub source: String,
    /// Raw payload as stored in the cache.
    pub payload: Option<Value>,
    /// Parsed items of the payload.
    pub items: Vec<Item>,
}

/// Cached document on disk.
#[derive(Debug, Clone)]
pub struct Cache {
    /// Unix seconds when the payload was fetched.
    pub fetched_at: u64,
    /// Source id that produced the payload.
    pub source: String,
    /// Raw document.
    pub payload: Value,
}

/// Read / dismissed state on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// `id -> "read" | "dismissed"`.
    pub seen: BTreeMap<String, String>,
    /// Unix seconds of the last check attempt (success or failure).
    pub last_check: u64,
    /// Last fetch error (empty on success).
    pub last_error: String,
}

// ---------------------------------------------------------------------------
// Dates and versions
// ---------------------------------------------------------------------------

/// True when `s` is a valid `YYYY-MM-DD` calendar date.
#[must_use]
pub fn valid_date(s: &str) -> bool {
    days_from_civil(s).is_some()
}

/// Days since 1970-01-01 for a `YYYY-MM-DD` date (Howard Hinnant's algorithm).
fn days_from_civil(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: i64 = s[5..7].parse().ok()?;
    let day: i64 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let mdays = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day > mdays[(month - 1) as usize] {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Formats days since 1970-01-01 as `YYYY-MM-DD`.
fn civil_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Today's date in UTC as `YYYY-MM-DD`.
#[must_use]
pub fn today_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil_from_days((secs / 86_400) as i64)
}

/// `date` shifted by `delta` days, or `None` when `date` is invalid.
#[must_use]
pub fn shift_date(date: &str, delta: i64) -> Option<String> {
    days_from_civil(date).map(|d| civil_from_days(d + delta))
}

/// Parses a strict `MAJOR.MINOR.PATCH` triple.
fn parse_triplet(s: &str) -> Option<(u64, u64, u64)> {
    let mut parts = s.trim().split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() || s.trim() != s || s.is_empty() {
        return None;
    }
    Some((major, minor, patch))
}

/// True when `version` lies in `[min, max)`; absent bounds are open.
#[must_use]
pub fn version_in_range(version: &str, min: Option<&str>, max: Option<&str>) -> bool {
    let cur = crate::ver_key(version).0;
    if let Some(min) = min {
        let Some(low) = parse_triplet(min) else {
            return false;
        };
        if cur < low {
            return false;
        }
    }
    if let Some(max) = max {
        let Some(high) = parse_triplet(max) else {
            return false;
        };
        if cur >= high {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Hosts and links
// ---------------------------------------------------------------------------

fn host_in(url: &str, hosts: &[&str]) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    hosts.iter().any(|h| host.eq_ignore_ascii_case(h))
}

/// True when `url` is an HTTPS URL on one of [`ANNOUNCE_HOSTS`].
#[must_use]
pub fn announce_host_allowed(url: &str) -> bool {
    host_in(url, &ANNOUNCE_HOSTS)
}

/// True when `url` is under one of [`LINK_ALLOW_PREFIXES`] and has no
/// whitespace or control characters.  Same rules as `bridge::url_allowed`.
#[must_use]
pub fn link_allowed(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    LINK_ALLOW_PREFIXES.iter().any(|prefix| {
        trimmed.strip_prefix(prefix).is_some_and(|rest| {
            rest.is_empty()
                || rest.starts_with('/')
                || rest.starts_with('#')
                || rest.starts_with('?')
        })
    })
}

/// Resolves a redirect `location` against `current` and checks the target is
/// still on an allowed announcement host.
fn next_redirect(current: &str, location: &str) -> Result<String, String> {
    let base = Url::parse(current).map_err(|e| format!("无效的地址 {current}：{e}"))?;
    let next = base
        .join(location.trim())
        .map_err(|e| format!("无效的重定向地址 {location}：{e}"))?
        .to_string();
    if !announce_host_allowed(&next) {
        return Err(format!("公告地址被重定向到非白名单域名，已拒绝：{next}"));
    }
    Ok(next)
}

// ---------------------------------------------------------------------------
// Parsing and filtering
// ---------------------------------------------------------------------------

fn valid_id(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    s.len() <= 64
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

fn text_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_item(value: &Value) -> Option<Item> {
    if !value.is_object() {
        return None;
    }
    let id = text_field(value, "id");
    if !valid_id(&id) {
        return None;
    }
    let title = text_field(value, "title");
    let body = text_field(value, "body");
    if title.is_empty()
        || body.is_empty()
        || title.chars().count() > MAX_TITLE_CHARS
        || body.chars().count() > MAX_BODY_CHARS
    {
        return None;
    }
    let title_en = text_field(value, "title_en");
    let body_en = text_field(value, "body_en");
    if title_en.chars().count() > MAX_TITLE_CHARS || body_en.chars().count() > MAX_BODY_CHARS {
        return None;
    }
    let mut link_text = text_field(value, "link_text");
    let mut link_text_en = text_field(value, "link_text_en");
    if link_text.chars().count() > MAX_LINK_TEXT_CHARS {
        link_text.clear();
    }
    if link_text_en.chars().count() > MAX_LINK_TEXT_CHARS {
        link_text_en.clear();
    }
    let date_or_empty = |key: &str| -> Option<String> {
        let raw = text_field(value, key);
        if raw.is_empty() || valid_date(&raw) {
            Some(raw)
        } else {
            None
        }
    };
    let published_at = date_or_empty("published_at")?;
    let expires_at = date_or_empty("expires_at")?;
    let version_or_none = |key: &str| -> Option<Option<String>> {
        let raw = text_field(value, key);
        if raw.is_empty() {
            Some(None)
        } else if parse_triplet(&raw).is_some() {
            Some(Some(raw))
        } else {
            None
        }
    };
    let min_version = version_or_none("min_version")?;
    let max_version = version_or_none("max_version")?;
    let link_raw = text_field(value, "link");
    let link = if link_raw.is_empty() {
        None
    } else if link_allowed(&link_raw) {
        Some(link_raw)
    } else {
        None
    };
    let level = Level::parse(&text_field(value, "level"));
    let pinned = value
        .get("pinned")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let dismissible = value
        .get("dismissible")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Some(Item {
        id,
        level,
        title,
        title_en,
        body,
        body_en,
        published_at,
        expires_at,
        min_version,
        max_version,
        link,
        link_text,
        link_text_en,
        pinned,
        dismissible,
    })
}

/// Validates a decoded JSON document.  An unknown `schema`, a missing `items`
/// array or a non-object document rejects the whole document; a malformed
/// entry only skips that entry.  At most [`MAX_ITEMS`] entries are kept, and
/// duplicate ids after the first are dropped.
pub fn parse_payload(value: &Value) -> Result<Vec<Item>, String> {
    let Some(obj) = value.as_object() else {
        return Err("公告内容不是 JSON 对象".to_string());
    };
    match obj.get("schema").and_then(Value::as_u64) {
        Some(SCHEMA) => {}
        Some(other) => return Err(format!("不支持的公告格式版本：{other}")),
        None => return Err("公告缺少 schema".to_string()),
    }
    let Some(items) = obj.get("items").and_then(Value::as_array) else {
        return Err("公告缺少 items 数组".to_string());
    };
    let mut out: Vec<Item> = Vec::new();
    for value in items {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let Some(item) = parse_item(value) else {
            continue;
        };
        if out.iter().any(|kept| kept.id == item.id) {
            continue;
        }
        out.push(item);
    }
    Ok(out)
}

/// Parses a JSON body into validated items.
pub fn parse(body: &str) -> Result<Vec<Item>, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("公告内容解析失败：{e}"))?;
    parse_payload(&value)
}

/// True when the entry has an `expires_at` in the past (date strings compare
/// lexicographically).
#[must_use]
pub fn is_expired(item: &Item, today: &str) -> bool {
    !item.expires_at.is_empty() && item.expires_at.as_str() < today
}

/// Items visible to `version` on `today`: not expired and inside the version
/// range.  Sorted pinned first, then newest `published_at`, then id.
#[must_use]
pub fn visible<'a>(items: &'a [Item], version: &str, today: &str) -> Vec<&'a Item> {
    let mut out: Vec<&Item> = items
        .iter()
        .filter(|it| {
            !is_expired(it, today)
                && version_in_range(
                    version,
                    it.min_version.as_deref(),
                    it.max_version.as_deref(),
                )
        })
        .collect();
    out.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.published_at.cmp(&a.published_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Title, body and link caption in the requested language, falling back to
/// the Chinese fields (and the default caption) when a translation is absent.
#[must_use]
pub fn localized(item: &Item, lang: &str) -> (String, String, String) {
    let en = lang == "en";
    let title = if en && !item.title_en.is_empty() {
        item.title_en.clone()
    } else {
        item.title.clone()
    };
    let body = if en && !item.body_en.is_empty() {
        item.body_en.clone()
    } else {
        item.body.clone()
    };
    let link_text = if en && !item.link_text_en.is_empty() {
        item.link_text_en.clone()
    } else if !item.link_text.is_empty() {
        item.link_text.clone()
    } else if en {
        "View details".to_string()
    } else {
        "查看详情".to_string()
    };
    (title, body, link_text)
}

// ---------------------------------------------------------------------------
// Network fetch
// ---------------------------------------------------------------------------

fn fetch_bytes(client: &http::Client, url: &str) -> Result<Vec<u8>, String> {
    let agent = crate::user_agent();
    let headers = [
        ("User-Agent", agent.as_str()),
        ("Accept", "application/json"),
    ];
    let mut current = url.to_string();
    for _ in 0..=crate::MAX_REDIRECTS {
        let mut conn = client
            .get(&current, &headers)
            .map_err(|e| format!("网络错误：{e}"))?;
        let status = conn.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = conn.location() else {
                return Err(format!("HTTP {status}（缺少重定向地址）"));
            };
            current = next_redirect(&current, location)?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            match conn.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    body.extend_from_slice(&buf[..n]);
                    if body.len() > MAX_BYTES {
                        return Err("返回内容过大".to_string());
                    }
                }
                Err(err) => return Err(format!("网络错误：{err}")),
            }
        }
        return Ok(body);
    }
    Err("重定向次数过多".to_string())
}

/// Fetches `announcements.json`, trying each source in order until one yields
/// a valid document.  Synchronous (call it on a worker thread); never panics
/// on network or JSON errors — they come back as `ok == false` with `error`.
#[must_use]
pub fn fetch() -> FetchOutcome {
    let started = Instant::now();
    let mut last_error = String::new();
    for (source, url) in ANNOUNCE_URLS {
        let remaining = TOTAL_BUDGET.saturating_sub(started.elapsed());
        if remaining < Duration::from_secs(1) {
            last_error = "检查公告超时".to_string();
            break;
        }
        let client = http::Client::new(remaining.min(CHECK_TIMEOUT));
        let body = match fetch_bytes(&client, url) {
            Ok(body) => body,
            Err(err) => {
                last_error = format!("{source}：{err}");
                continue;
            }
        };
        let text = String::from_utf8_lossy(&body);
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(err) => {
                last_error = format!("{source}：公告内容解析失败：{err}");
                continue;
            }
        };
        match parse_payload(&value) {
            Ok(items) => {
                return FetchOutcome {
                    ok: true,
                    error: String::new(),
                    source: source.to_string(),
                    payload: Some(value),
                    items,
                };
            }
            Err(err) => {
                last_error = format!("{source}：{err}");
            }
        }
    }
    if last_error.is_empty() {
        last_error = "没有可用的公告源".to_string();
    }
    FetchOutcome {
        ok: false,
        error: last_error,
        source: String::new(),
        payload: None,
        items: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Cache and state files
// ---------------------------------------------------------------------------

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Reads `announcements_cache.json`; returns `None` when missing or malformed.
#[must_use]
pub fn read_cache(data_dir: &Path) -> Option<Cache> {
    let text = fs::read_to_string(data_dir.join(CACHE_FILE)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let obj = value.as_object()?;
    let payload = obj.get("payload")?.clone();
    let fetched_at = obj.get("fetched_at").and_then(Value::as_u64).unwrap_or(0);
    let source = obj
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(Cache {
        fetched_at,
        source,
        payload,
    })
}

/// Writes `announcements_cache.json` (best effort).
pub fn save_cache(data_dir: &Path, source: &str, payload: &Value, fetched_at: u64) -> bool {
    let _ = fs::create_dir_all(data_dir);
    let doc = serde_json::json!({
        "fetched_at": fetched_at,
        "source": source,
        "payload": payload,
    });
    fs::write(data_dir.join(CACHE_FILE), doc.to_string()).is_ok()
}

/// Loads the cached items (and fetch time) from the data directory.
#[must_use]
pub fn load_cached_items(data_dir: &Path) -> Option<(Vec<Item>, u64)> {
    let cache = read_cache(data_dir)?;
    let items = parse_payload(&cache.payload).ok()?;
    Some((items, cache.fetched_at))
}

/// Reads `announcements_state.json`; a missing or broken file yields the
/// default state (an empty `seen` map), never an error.
#[must_use]
pub fn read_state(data_dir: &Path) -> State {
    let Ok(text) = fs::read_to_string(data_dir.join(STATE_FILE)) else {
        return State::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return State::default();
    };
    let Some(obj) = value.as_object() else {
        return State::default();
    };
    let mut seen = BTreeMap::new();
    if let Some(map) = obj.get("seen").and_then(Value::as_object) {
        for (id, how) in map {
            if !valid_id(id) {
                continue;
            }
            match how.as_str() {
                Some("read") => {
                    seen.insert(id.clone(), "read".to_string());
                }
                Some("dismissed") => {
                    seen.insert(id.clone(), "dismissed".to_string());
                }
                _ => {}
            }
        }
    }
    State {
        seen,
        last_check: obj.get("last_check").and_then(Value::as_u64).unwrap_or(0),
        last_error: obj
            .get("last_error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// Writes `announcements_state.json` (best effort).
pub fn save_state(data_dir: &Path, state: &State) -> bool {
    let _ = fs::create_dir_all(data_dir);
    let doc = serde_json::json!({
        "seen": state.seen,
        "last_check": state.last_check,
        "last_error": state.last_error,
    });
    fs::write(data_dir.join(STATE_FILE), doc.to_string()).is_ok()
}

/// Marks `id` as `read` or `dismissed`.  A `dismissed` entry is never
/// downgraded back to `read`.  Returns whether the state changed.
pub fn mark_seen(state: &mut State, id: &str, how: &str) -> bool {
    if !valid_id(id) || !matches!(how, "read" | "dismissed") {
        return false;
    }
    let next = match (state.seen.get(id).map(String::as_str), how) {
        (Some("dismissed"), "read") => "dismissed",
        (_, other) => other,
    };
    if state.seen.get(id).map(String::as_str) == Some(next) {
        return false;
    }
    state.seen.insert(id.to_string(), next.to_string());
    true
}

/// Drops `seen` ids that are no longer in the document and are not date-stamped
/// within the last [`SEEN_KEEP_DAYS`] days, so the state file cannot grow
/// without bound.  Ids without a leading `YYYY-MM-DD` survive only while they
/// are still present in `current_ids`.
pub fn prune_seen(state: &mut State, current_ids: &[String], today: &str) {
    let Some(cutoff) = shift_date(today, -SEEN_KEEP_DAYS) else {
        return;
    };
    state.seen.retain(|id, _| {
        if current_ids.iter().any(|cur| cur == id) {
            return true;
        }
        let stamped = id.get(0..10).filter(|d| valid_date(d));
        stamped.is_some_and(|date| date >= cutoff.as_str())
    });
}

/// Unix seconds helper for callers that stamp `fetched_at` / `last_check`.
#[must_use]
pub fn now_unix_secs() -> u64 {
    unix_now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_core::serde_json::json;

    fn sample_item(id: &str) -> Value {
        json!({
            "id": id,
            "level": "important",
            "title": "3.3.1 已发布",
            "title_en": "3.3.1 released",
            "body": "修复通知。",
            "body_en": "Fixed notifications.",
            "published_at": "2026-12-23",
            "expires_at": "2027-01-15",
            "min_version": "3.0.0",
            "max_version": "3.4.0",
            "link": "https://github.com/Blank2007/DroidExtend/releases/tag/v3.3.1",
            "link_text": "查看",
            "link_text_en": "View",
            "pinned": false,
            "dismissible": true
        })
    }

    fn doc(items: Vec<Value>) -> Value {
        json!({"schema": 1, "updated_at": "2026-12-23", "items": items})
    }

    #[test]
    fn parses_a_valid_document() {
        let items = parse_payload(&doc(vec![sample_item("2026-12-23-notify-fix")])).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.id, "2026-12-23-notify-fix");
        assert_eq!(it.level, Level::Important);
        assert_eq!(it.min_version.as_deref(), Some("3.0.0"));
        assert_eq!(it.max_version.as_deref(), Some("3.4.0"));
        assert!(it.link.is_some());
        assert!(it.dismissible);
        assert!(!it.pinned);
    }

    #[test]
    fn rejects_wrong_schema_and_missing_items() {
        assert!(parse_payload(&json!({"schema": 2, "items": []})).is_err());
        assert!(parse_payload(&json!({"items": []})).is_err());
        assert!(parse_payload(&json!({"schema": 1})).is_err());
        assert!(parse_payload(&json!([])).is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn skips_invalid_entries_but_keeps_valid_ones() {
        let mut bad_id = sample_item("Bad ID");
        bad_id["id"] = json!("Bad ID");
        let mut long_title = sample_item("long-title");
        long_title["title"] = json!("x".repeat(MAX_TITLE_CHARS + 1));
        let mut bad_date = sample_item("bad-date");
        bad_date["expires_at"] = json!("2026-13-40");
        let mut bad_version = sample_item("bad-version");
        bad_version["min_version"] = json!("3.0");
        let good = sample_item("good");
        let items =
            parse_payload(&doc(vec![bad_id, long_title, bad_date, bad_version, good])).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "good");
        // A rejected link only drops the link, not the entry.
        let items = parse_payload(&doc(vec![{
            let mut v = sample_item("no-link");
            v["link"] = json!("https://evil.example/x");
            v
        }]))
        .unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].link.is_none());
    }

    #[test]
    fn caps_item_count_and_drops_duplicate_ids() {
        let mut list: Vec<Value> = (0..MAX_ITEMS + 5)
            .map(|i| sample_item(&format!("id-{i}")))
            .collect();
        list.push(sample_item("id-0"));
        let items = parse_payload(&doc(list)).unwrap();
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(
            items.iter().filter(|it| it.id == "id-0").count(),
            1,
            "duplicate ids are dropped"
        );
    }

    #[test]
    fn version_range_is_min_inclusive_max_exclusive() {
        assert!(!version_in_range("3.3.1", Some("3.0.0"), Some("3.3.1")));
        assert!(version_in_range("3.3.1", Some("3.0.0"), Some("3.3.2")));
        assert!(version_in_range("3.0.0", Some("3.0.0"), None));
        assert!(!version_in_range("2.9.9", Some("3.0.0"), None));
        assert!(version_in_range("3.3.1", None, None));
        assert!(!version_in_range("3.3.1", Some("bogus"), None));
        assert!(!version_in_range("3.3.1", None, Some("3.3")));
    }

    #[test]
    fn expiry_and_visibility() {
        let mut expired = sample_item("expired");
        expired["expires_at"] = json!("2026-12-22");
        let mut future = sample_item("future");
        future["min_version"] = json!("3.4.0");
        let items = parse_payload(&doc(vec![sample_item("live"), expired, future])).unwrap();
        let vis = visible(&items, "3.3.1", "2026-12-23");
        assert_eq!(vis.len(), 1);
        assert_eq!(vis[0].id, "live");
        assert!(is_expired(&items[1], "2026-12-23"));
        assert!(!is_expired(&items[0], "2026-12-23"));
    }

    #[test]
    fn pinned_and_published_order() {
        let mut pinned = sample_item("pinned");
        pinned["pinned"] = json!(true);
        pinned["published_at"] = json!("2026-01-01");
        let mut newer = sample_item("newer");
        newer["published_at"] = json!("2026-12-22");
        let mut older = sample_item("older");
        older["published_at"] = json!("2026-12-01");
        let items = parse_payload(&doc(vec![older, newer, pinned])).unwrap();
        let vis = visible(&items, "3.3.1", "2026-12-23");
        let ids: Vec<&str> = vis.iter().map(|it| it.id.as_str()).collect();
        assert_eq!(ids, vec!["pinned", "newer", "older"]);
    }

    #[test]
    fn localization_falls_back_to_chinese() {
        let items = parse_payload(&doc(vec![sample_item("loc")])).unwrap();
        let (t, b, l) = localized(&items[0], "en");
        assert_eq!(t, "3.3.1 released");
        assert_eq!(b, "Fixed notifications.");
        assert_eq!(l, "View");
        let (t, b, l) = localized(&items[0], "zh");
        assert_eq!(t, "3.3.1 已发布");
        assert_eq!(b, "修复通知。");
        assert_eq!(l, "查看");
        let mut only_zh = sample_item("zh-only");
        only_zh["title_en"] = json!("");
        only_zh["body_en"] = json!("");
        only_zh["link_text_en"] = json!("");
        let items = parse_payload(&doc(vec![only_zh])).unwrap();
        let (t, b, l) = localized(&items[0], "en");
        assert_eq!(t, "3.3.1 已发布");
        assert_eq!(b, "修复通知。");
        assert_eq!(l, "查看");
        let mut no_text = sample_item("no-text");
        no_text["link_text"] = json!("");
        no_text["link_text_en"] = json!("");
        let items = parse_payload(&doc(vec![no_text])).unwrap();
        assert_eq!(localized(&items[0], "en").2, "View details");
        assert_eq!(localized(&items[0], "zh").2, "查看详情");
    }

    #[test]
    fn host_allow_list_and_redirects() {
        assert!(announce_host_allowed(
            "https://raw.githubusercontent.com/Blank2007/DroidExtend/main/announcements.json"
        ));
        assert!(announce_host_allowed(
            "https://cdn.jsdelivr.net/gh/Blank2007/DroidExtend@main/announcements.json"
        ));
        assert!(!announce_host_allowed(
            "http://raw.githubusercontent.com/Blank2007/DroidExtend/main/announcements.json"
        ));
        assert!(!announce_host_allowed(
            "https://raw.githubusercontent.com.evil.example/x"
        ));
        assert!(!announce_host_allowed("https://api.github.com/repos/x/y"));
        assert!(!announce_host_allowed(""));
        assert!(next_redirect(
            "https://raw.githubusercontent.com/Blank2007/DroidExtend/main/announcements.json",
            "https://cdn.jsdelivr.net/gh/Blank2007/DroidExtend@main/announcements.json"
        )
        .is_ok());
        assert!(next_redirect(
            "https://raw.githubusercontent.com/Blank2007/DroidExtend/main/announcements.json",
            "https://evil.example/announcements.json"
        )
        .is_err());
    }

    #[test]
    fn link_allow_list_matches_bridge_rules() {
        assert!(link_allowed("https://github.com/Blank2007/DroidExtend"));
        assert!(link_allowed(
            "https://github.com/Blank2007/DroidExtend/releases/tag/v3.3.1"
        ));
        assert!(link_allowed(
            "https://github.com/Blank2007/DroidExtend#readme"
        ));
        assert!(!link_allowed(
            "https://github.com/Blank2007/DroidExtend-evil"
        ));
        assert!(!link_allowed("https://github.com/other/repo"));
        assert!(!link_allowed("http://github.com/Blank2007/DroidExtend"));
        assert!(!link_allowed("javascript:alert(1)"));
        assert!(!link_allowed(
            "https://github.com/Blank2007/DroidExtend /evil"
        ));
        assert!(!link_allowed(""));
    }

    #[test]
    fn dates_round_trip_and_shift() {
        assert!(valid_date("2026-12-23"));
        assert!(valid_date("2024-02-29"));
        assert!(!valid_date("2026-02-29"));
        assert!(!valid_date("2026-13-01"));
        assert!(!valid_date("2026-12-32"));
        assert!(!valid_date("2026-1-1"));
        assert!(!valid_date(""));
        assert_eq!(shift_date("2026-12-23", -90).as_deref(), Some("2026-09-24"));
        assert_eq!(shift_date("2026-03-01", -1).as_deref(), Some("2026-02-28"));
        assert_eq!(shift_date("bad", 1), None);
        assert!(valid_date(&today_utc()));
    }

    #[test]
    fn cache_and_state_round_trip() {
        let dir = std::env::temp_dir().join(format!("dx-announce-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let payload = doc(vec![sample_item("2026-12-23-a")]);
        assert!(save_cache(&dir, "raw", &payload, 1234));
        let cache = read_cache(&dir).unwrap();
        assert_eq!(cache.fetched_at, 1234);
        assert_eq!(cache.source, "raw");
        let (items, at) = load_cached_items(&dir).unwrap();
        assert_eq!(at, 1234);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "2026-12-23-a");

        let mut state = read_state(&dir);
        assert!(state.seen.is_empty());
        assert!(mark_seen(&mut state, "2026-12-23-a", "read"));
        assert!(!mark_seen(&mut state, "2026-12-23-a", "read"));
        assert!(mark_seen(&mut state, "2026-12-23-a", "dismissed"));
        assert!(!mark_seen(&mut state, "2026-12-23-a", "read"));
        assert!(!mark_seen(&mut state, "Bad ID", "read"));
        state.last_check = 99;
        state.last_error = "x".to_string();
        assert!(save_state(&dir, &state));
        let again = read_state(&dir);
        assert_eq!(
            again.seen.get("2026-12-23-a").map(String::as_str),
            Some("dismissed")
        );
        assert_eq!(again.last_check, 99);
        assert_eq!(again.last_error, "x");

        // A broken state file reads as the default state.
        fs::write(dir.join(STATE_FILE), "{not json").unwrap();
        assert_eq!(read_state(&dir), State::default());
        // A broken cache reads as missing.
        fs::write(dir.join(CACHE_FILE), "nope").unwrap();
        assert!(read_cache(&dir).is_none());
        assert!(load_cached_items(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_seen_keeps_current_and_recent_ids() {
        let mut state = State::default();
        state
            .seen
            .insert("old-removed".to_string(), "read".to_string());
        state
            .seen
            .insert("2026-12-23-kept".to_string(), "read".to_string());
        state
            .seen
            .insert("2026-12-01-recent".to_string(), "read".to_string());
        state
            .seen
            .insert("2026-01-01-stale".to_string(), "read".to_string());
        state
            .seen
            .insert("2026-09-24-boundary".to_string(), "read".to_string());
        prune_seen(&mut state, &["2026-12-23-kept".to_string()], "2026-12-23");
        assert!(state.seen.contains_key("2026-12-23-kept"));
        assert!(state.seen.contains_key("2026-12-01-recent"));
        assert!(state.seen.contains_key("2026-09-24-boundary"));
        assert!(!state.seen.contains_key("old-removed"));
        assert!(!state.seen.contains_key("2026-01-01-stale"));
    }
}
