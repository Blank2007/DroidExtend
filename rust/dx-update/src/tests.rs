use super::*;

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

use dx_core::serde_json::json;

const SETUP_SHA: &str = "d06c33a0f4b0a5c1e2d3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5";

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("dx-update-{tag}-{}-{unique}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn fixture_release(tag: &str, body: &str, digest: Option<&str>) -> Value {
    let digest_value = match digest {
        Some(value) => Value::String(value.to_string()),
        None => Value::Null,
    };
    json!({
        "tag_name": tag,
        "name": format!("DroidExtend {tag}"),
        "html_url": format!("https://github.com/Blank2007/DroidExtend/releases/tag/{tag}"),
        "body": body,
        "published_at": "2026-11-02T12:34:56Z",
        "draft": false,
        "prerelease": is_pre(tag),
        "assets": [
            {
                "name": "DroidExtend.apk",
                "browser_download_url": "https://github.com/Blank2007/DroidExtend/releases/download/x/DroidExtend.apk",
                "size": 123,
                "digest": Value::Null
            },
            {
                "name": "DroidExtend-Setup-3.2.0.exe",
                "browser_download_url": "https://github.com/Blank2007/DroidExtend/releases/download/x/DroidExtend-Setup-3.2.0.exe",
                "size": 41477616,
                "digest": digest_value
            }
        ]
    })
}

// ---------------------------------------------------------------------------
// Version ordering
// ---------------------------------------------------------------------------

#[test]
fn is_pre_matches_legacy_markers() {
    for v in [
        "2.4.5-beta",
        "2.4.5-beta3",
        "2.4.5-rc1",
        "2.4.5-BETA",
        "2.4.5-alpha",
        "2.4.5-preview",
        "2.4.5-dev",
        "v3.2.0-Pre1",
        "3.2.0-RC2",
    ] {
        assert!(is_pre(v), "{v} should be a prerelease");
    }
    for v in ["2.4.5", "3.1.0", "", "v2.10.0", "2.4.5-3", " 3.2.0 "] {
        assert!(!is_pre(v), "{v} should be stable");
    }
}

#[test]
fn ver_key_matches_legacy_cases() {
    assert_eq!(ver_key("2.4.5"), ((2, 4, 5), 1));
    assert_eq!(ver_key("v2.4.5"), ((2, 4, 5), 1));
    assert_eq!(ver_key("V2.4.5"), ((2, 4, 5), 1));
    assert_eq!(ver_key("vv3.0.0"), ((3, 0, 0), 1));
    assert_eq!(ver_key(" 3.1.0 "), ((3, 1, 0), 1));
    assert_eq!(ver_key("2.4"), ((2, 4, 0), 1));
    assert_eq!(ver_key("2"), ((2, 0, 0), 1));
    assert_eq!(ver_key(""), ((0, 0, 0), 1));
    assert_eq!(ver_key("2.4.5-beta"), ((2, 4, 5), 0));
    assert_eq!(ver_key("2.4.5-beta2"), ((2, 4, 5), 0));
    assert_eq!(ver_key("2.4.5-beta2"), ver_key("2.4.5-beta"));
    assert_eq!(ver_key("2.4.5-rc1"), ((2, 4, 5), 0));
    assert_eq!(ver_key("2.4.5.6"), ((2, 4, 5), 1));
    assert_eq!(ver_key("2.4.5.6-beta"), ((2, 4, 5), 0));
    assert!(ver_key("2.4.5") > ver_key("2.4.5-beta"));
    assert!(ver_key("2.10.0") > ver_key("2.9.9"));
    assert!(ver_key("2.4.10") > ver_key("2.4.9"));
    assert!(ver_key("3.2.0-beta1") > ver_key("3.1.0"));
    assert!(ver_key("3.1.0") > ver_key("3.1.0-rc1"));
}

#[test]
fn newer_matches_legacy_cases() {
    assert!(newer("2.4.5", "2.4.4"));
    assert!(!newer("2.4.4", "2.4.4"));
    assert!(!newer("2.4.3", "2.4.4"));
    assert!(newer("2.4.5", "2.4.5-beta"));
    assert!(!newer("2.4.5-beta", "2.4.5"));
    assert!(!newer("", "2.4.4"));
    assert!(!newer("", ""));
    assert!(newer("2.4.5-beta2", "2.4.5-beta"));
    assert!(!newer("2.4.5-beta", "2.4.5-beta"));
    assert!(!newer("2.4.9", "2.4.10"));
    assert!(newer("2.4.10", "2.4.9"));
    assert!(newer("2.10.0", "2.9.9"));
    assert!(!newer("3.1.0", "3.1.0"));
    assert!(!newer("v3.1.0", "3.1.0"));
    assert!(!newer("3.1.0", "v3.1.0"));
    assert!(newer("3.2.0", "3.1.0"));
    assert!(newer("v3.2.0", "3.1.0"));
    // prerelease tails are ordered identifier by identifier (semver style)
    assert!(!newer("2.4.5-beta", "2.4.5-rc1"));
    assert!(newer("2.4.5-rc1", "2.4.5-beta"));
    assert!(newer("3.2.0-beta2", "3.2.0-beta1"));
    assert!(!newer("3.2.0-beta1", "3.2.0-beta2"));
    assert!(newer("3.5.0-beta.1", "3.5.0-beta"));
    assert!(!newer("3.5.0-beta", "3.5.0-beta.1"));
    assert!(newer("3.5.0-beta.2", "3.5.0-beta.1"));
    assert!(newer("3.5.0-beta.10", "3.5.0-beta.2"));
    assert!(!newer("3.5.0-beta.2", "3.5.0-beta.10"));
    assert!(newer("3.5.0-beta.0", "3.5.0-beta"));
    assert!(!newer("3.5.0-beta", "3.5.0-beta.0"));
    assert!(newer("3.5.0-rc.1", "3.5.0-beta.9"));
    assert!(!newer("3.5.0-beta.1", "3.5.0-beta.1"));
    assert!(newer("3.2.0-rc1", "3.1.0"));
    assert!(!newer("3.1.0-beta1", "3.1.0"));
    // A stable release sorts above a prerelease with the same numeric tuple.
    assert!(newer("3.1.0", "3.1.0-beta1"));
    assert!(newer("v3.1.0", "v3.1.0-rc1"));
    // A prerelease with higher numbers still beats an older stable release.
    assert!(newer("3.2.0-beta1", "3.1.0"));
    assert!(!newer("3.1.0-beta1", "3.2.0"));
}

// ---------------------------------------------------------------------------
// Constants and JSON shapes
// ---------------------------------------------------------------------------

#[test]
fn crate_identity_and_constants() {
    assert_eq!(CRATE_NAME, "dx-update");
    assert_eq!(version(), VERSION);
    assert_eq!(VERSION, dx_core::VERSION);
    assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    assert_eq!(user_agent(), format!("DroidExtend/{VERSION}"));
    assert!(user_agent().starts_with("DroidExtend/"));
    assert_eq!(
        RELEASES_URL,
        "https://github.com/Blank2007/DroidExtend/releases"
    );
    assert_eq!(
        API_BASE,
        "https://api.github.com/repos/Blank2007/DroidExtend"
    );
    assert_eq!(LATEST_RELEASE_API, format!("{API_BASE}/releases/latest"));
    assert_eq!(LIST_API, format!("{API_BASE}/releases?per_page=20"));
    assert_eq!(API_HOST, "api.github.com");
    assert_eq!(SETUP_PREFIX, "DroidExtend-Setup-");
    assert_eq!(SETUP_SUFFIX, ".exe");
    assert_eq!(MAX_BYTES, 200 * 1024 * 1024);
    assert_eq!(CHUNK, 256 * 1024);
    assert_eq!(
        ASSET_HOSTS,
        [
            "github.com",
            "objects.githubusercontent.com",
            "release-assets.githubusercontent.com",
            "github-releases.githubusercontent.com",
        ]
    );
    assert!(!RESPONSIBILITY.trim().is_empty());
}

#[test]
fn setup_asset_json_shape() {
    let asset = SetupAsset {
        name: "DroidExtend-Setup-3.2.0.exe".to_string(),
        url: "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe".to_string(),
        size: 41_477_616,
        sha256: SETUP_SHA.to_string(),
    };
    let value = asset.to_json();
    let map = value.as_object().expect("json object");
    assert_eq!(map.len(), 4);
    assert_eq!(value["name"], "DroidExtend-Setup-3.2.0.exe");
    assert_eq!(value["url"], asset.url);
    assert_eq!(value["size"], 41_477_616u64);
    assert_eq!(value["sha256"], SETUP_SHA);
    let round = dx_core::serde_json::from_str::<Value>(&value.to_string()).expect("round trip");
    assert_eq!(round, value);
}

#[test]
fn update_info_json_shape_and_alias() {
    let asset: UpdateAsset = SetupAsset {
        name: "DroidExtend-Setup-3.2.0.exe".to_string(),
        url: "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe".to_string(),
        size: 41_477_616,
        sha256: SETUP_SHA.to_string(),
    };
    let info = UpdateInfo {
        latest: "3.2.0".to_string(),
        url: RELEASES_URL.to_string(),
        pre: false,
        notes: "notes".to_string(),
        setup: Some(asset.clone()),
    };
    let value = info.to_json();
    let map = value.as_object().expect("json object");
    assert_eq!(map.len(), 5);
    assert_eq!(value["latest"], "3.2.0");
    assert_eq!(value["url"], RELEASES_URL);
    assert_eq!(value["pre"], false);
    assert_eq!(value["notes"], "notes");
    assert_eq!(value["setup"], asset.to_json());
    let none = UpdateInfo {
        setup: None,
        ..info.clone()
    }
    .to_json();
    assert!(none["setup"].is_null());
    let rc = ReleaseCheck {
        ok: true,
        latest: "3.2.0".to_string(),
        newer: true,
        url: RELEASES_URL.to_string(),
        pre: true,
        name: "DroidExtend 3.2.0".to_string(),
        notes: "notes".to_string(),
        published: "2026-11-02".to_string(),
        setup: Some(asset.clone()),
        error: String::new(),
    };
    assert_eq!(
        rc.to_update_info(),
        UpdateInfo {
            latest: rc.latest.clone(),
            url: rc.url.clone(),
            pre: rc.pre,
            notes: rc.notes.clone(),
            setup: rc.setup.clone(),
        }
        .to_json()
    );
    assert!(rc.to_update_info().get("newer").is_none());
    assert!(rc.to_update_info().get("published").is_none());
    let empty = ReleaseCheck::default();
    let empty_info = empty.to_update_info();
    assert_eq!(empty_info["latest"], "");
    assert_eq!(empty_info["url"], "");
    assert_eq!(empty_info["pre"], false);
    assert_eq!(empty_info["notes"], "");
    assert!(empty_info["setup"].is_null());
}

// ---------------------------------------------------------------------------
// Host allowlist and redirects
// ---------------------------------------------------------------------------

#[test]
fn host_allowlist_matches_legacy_cases() {
    assert!(host_allowed(
        "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe"
    ));
    assert!(host_allowed(
        "https://objects.githubusercontent.com/a/b?c=d"
    ));
    assert!(host_allowed(
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/2"
    ));
    assert!(host_allowed(
        "https://github-releases.githubusercontent.com/123/abc"
    ));
    assert!(host_allowed("HTTPS://GITHUB.COM/x"));
    assert!(host_allowed("https://github.com:443/x"));
    assert!(!host_allowed("http://github.com/x"));
    assert!(!host_allowed("http://objects.githubusercontent.com/a/b"));
    assert!(!host_allowed("https://evil.example.com/x"));
    assert!(!host_allowed("https://github.com.evil.example.com/x"));
    assert!(!host_allowed("https://evilgithub.com/x"));
    assert!(!host_allowed("https://evil.com/github.com/x"));
    assert!(!host_allowed(
        "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest"
    ));
    assert!(!host_allowed(""));
    assert!(!host_allowed("not a url"));
    assert!(!host_allowed("github.com/x"));
    assert!(!host_allowed("file:///C:/Windows/System32/cmd.exe"));
}

#[test]
fn api_allowlist_covers_api_host_and_asset_hosts() {
    assert!(api_host_allowed(
        "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest"
    ));
    assert!(api_host_allowed("https://github.com/x"));
    assert!(!api_host_allowed("http://api.github.com/repos/x"));
    assert!(!api_host_allowed(
        "https://api.github.com.evil.example.com/x"
    ));
    assert!(!api_host_allowed("https://evil.example.com/x"));
}

#[test]
fn redirect_targets_resolve_and_are_allowlisted_per_hop() {
    let download_error = |next: &str| format!("下载被重定向到非 GitHub 域名，已拒绝：{next}");
    let current = "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe";
    let resolved = |result: Result<String, FetchFailure>| match result {
        Ok(url) => url,
        Err(failure) => panic!("unexpected failure: {}", failure.message()),
    };
    // Direct hop to an allowlisted asset host is fine.
    let hop = resolved(follow_redirect(
        current,
        "https://objects.githubusercontent.com/github-production-release-asset/abc?sig=1",
        &host_allowed,
        &download_error,
    ));
    assert_eq!(
        hop,
        "https://objects.githubusercontent.com/github-production-release-asset/abc?sig=1"
    );
    assert!(host_allowed(&hop));
    // Relative Location resolves against the current URL.
    let relative = resolved(follow_redirect(
        current,
        "/Blank2007/DroidExtend/releases/download/v3.2.0/renamed.exe",
        &host_allowed,
        &download_error,
    ));
    assert_eq!(
        relative,
        "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/renamed.exe"
    );
    assert!(host_allowed(&relative));
    // Whitespace around Location is ignored.
    let padded = resolved(follow_redirect(
        current,
        "  https://github-releases.githubusercontent.com/abc  ",
        &host_allowed,
        &download_error,
    ));
    assert_eq!(padded, "https://github-releases.githubusercontent.com/abc");
    // Each hop is checked: hop 1 allowed, hop 2 to a foreign host is rejected.
    let hop2 = follow_redirect(
        &hop,
        "https://evil.example.com/setup.exe",
        &host_allowed,
        &download_error,
    );
    match hop2 {
        Err(FetchFailure::Redirect(message)) => {
            assert_eq!(
                message,
                "下载被重定向到非 GitHub 域名，已拒绝：https://evil.example.com/setup.exe"
            );
        }
        Err(other) => panic!("unexpected failure: {}", other.message()),
        Ok(url) => panic!("expected rejection, got {url}"),
    }
    // Protocol-relative, cross-host and plain-http jumps are resolved and then rejected.
    for (location, resolved) in [
        ("//evil.example.com/x.exe", "https://evil.example.com/x.exe"),
        (
            "https://github.com.evil.example.com/x.exe",
            "https://github.com.evil.example.com/x.exe",
        ),
        (
            "http://objects.githubusercontent.com/x.exe",
            "http://objects.githubusercontent.com/x.exe",
        ),
        ("http://github.com/x.exe", "http://github.com/x.exe"),
    ] {
        match follow_redirect(current, location, &host_allowed, &download_error) {
            Err(FetchFailure::Redirect(message)) => {
                assert_eq!(
                    message,
                    format!("下载被重定向到非 GitHub 域名，已拒绝：{resolved}"),
                    "location {location}"
                );
                assert!(
                    !host_allowed(resolved),
                    "resolved {resolved} must not be allowlisted"
                );
            }
            Err(other) => panic!(
                "location {location}: unexpected failure: {}",
                other.message()
            ),
            Ok(url) => panic!("location {location}: expected rejection, got {url}"),
        }
    }
    // An unparsable URL never panics: it is either a transport error or a rejection.
    match follow_redirect(current, "http://[::1", &host_allowed, &download_error) {
        Ok(url) => panic!("expected failure, got {url}"),
        Err(FetchFailure::Transport(message)) => assert!(!message.is_empty()),
        Err(FetchFailure::Redirect(message)) => assert!(!message.is_empty()),
        Err(FetchFailure::Http(status)) => panic!("unexpected status {status}"),
    }
    // API requests use a separate allowlist and wording.
    let api_error = |next: &str| format!("接口被重定向到非 GitHub 域名，已拒绝：{next}");
    let api_next = resolved(follow_redirect(
        "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest",
        "https://github.com/Blank2007/DroidExtend/releases",
        &api_host_allowed,
        &api_error,
    ));
    assert_eq!(
        api_next,
        "https://github.com/Blank2007/DroidExtend/releases"
    );
    match follow_redirect(
        "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest",
        "https://evil.example.com/x",
        &api_host_allowed,
        &api_error,
    ) {
        Err(FetchFailure::Redirect(message)) => {
            assert_eq!(
                message,
                "接口被重定向到非 GitHub 域名，已拒绝：https://evil.example.com/x"
            );
        }
        Err(other) => panic!("unexpected failure: {}", other.message()),
        Ok(url) => panic!("expected rejection, got {url}"),
    }
}

// ---------------------------------------------------------------------------
// Release parsing
// ---------------------------------------------------------------------------

#[test]
fn parse_latest_release_with_digest() {
    let digest = format!("sha256:{SETUP_SHA}");
    let body = fixture_release("v3.2.0", "notes line\r\nsecond", Some(&digest)).to_string();
    let rc = parse_release_body(&body, false, "3.1.0");
    assert!(rc.ok, "unexpected error: {}", rc.error);
    assert_eq!(rc.error, "");
    assert_eq!(rc.latest, "3.2.0");
    assert!(rc.newer);
    assert_eq!(
        rc.url,
        "https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0"
    );
    assert!(!rc.pre);
    assert_eq!(rc.name, "DroidExtend v3.2.0");
    assert_eq!(rc.notes, "notes line\r\nsecond");
    assert_eq!(rc.published, "2026-11-02");
    let setup = rc.setup.expect("setup asset");
    assert_eq!(setup.name, "DroidExtend-Setup-3.2.0.exe");
    assert_eq!(
        setup.url,
        "https://github.com/Blank2007/DroidExtend/releases/download/x/DroidExtend-Setup-3.2.0.exe"
    );
    assert_eq!(setup.size, 41_477_616);
    assert_eq!(setup.sha256, SETUP_SHA);
    // Same version is not newer; a higher current version is not newer either.
    let same = parse_release_body(&body, false, "3.2.0");
    assert!(same.ok && !same.newer);
    let ahead = parse_release_body(&body, false, "3.10.0");
    assert!(ahead.ok && !ahead.newer);
}

#[test]
fn parse_latest_release_falls_back_to_body_checksum_table() {
    let upper = SETUP_SHA.to_ascii_uppercase();
    let notes = format!(
        "Release notes\r\n\r\n### 校验\n| File | Size | SHA-256 |\n| --- | --- | --- |\n| DroidExtend.apk | 12 | {} |\n| DroidExtend-Setup-3.2.0.exe | 41 477 616 | {upper} |\r\n",
        "f".repeat(64)
    );
    let body = fixture_release("v3.2.0", &notes, None).to_string();
    let rc = parse_release_body(&body, false, "3.1.0");
    assert!(rc.ok, "unexpected error: {}", rc.error);
    assert_eq!(rc.setup.expect("setup").sha256, SETUP_SHA);
    // An invalid digest also falls back to the body table.
    let body = fixture_release("v3.2.0", &notes, Some("sha256:nothex")).to_string();
    assert_eq!(
        parse_release_body(&body, false, "3.1.0")
            .setup
            .expect("setup")
            .sha256,
        SETUP_SHA
    );
    // No checksum anywhere: setup is still reported, sha256 is empty.
    let body = fixture_release("v3.2.0", "no checksum here", None).to_string();
    let rc = parse_release_body(&body, false, "3.1.0");
    assert!(rc.ok);
    assert_eq!(rc.setup.expect("setup").sha256, "");
    // No setup asset: setup is absent and serialises to null.
    let mut value = fixture_release("v3.2.0", "x", None);
    value["assets"] = json!([{"name": "DroidExtend.apk", "size": 1}]);
    let rc = parse_release_body(&value.to_string(), false, "3.1.0");
    assert!(rc.ok);
    assert!(rc.setup.is_none());
    assert!(rc.to_update_info()["setup"].is_null());
}

#[test]
fn parse_latest_release_defaults_and_fallbacks() {
    // tag_name missing: falls back to name; leading v/V stripped.
    let body = r#"{"name":"vV3.4.0-rc1","assets":[]}"#;
    let rc = parse_release_body(body, false, "3.1.0");
    assert!(rc.ok);
    assert_eq!(rc.latest, "3.4.0-rc1");
    assert!(rc.pre);
    assert!(rc.newer);
    assert_eq!(rc.url, RELEASES_URL);
    // The name field is reported as-is even when it also served as the tag fallback.
    assert_eq!(rc.name, "vV3.4.0-rc1");
    assert_eq!(rc.notes, "");
    assert_eq!(rc.published, "");
    assert!(rc.setup.is_none());
    // Empty html_url falls back to RELEASES_URL; short published_at is kept whole.
    let body = r#"{"tag_name":"3.1.0","html_url":"","published_at":"2026-11","assets":[]}"#;
    let rc = parse_release_body(body, false, "3.1.0");
    assert!(rc.ok);
    assert_eq!(rc.url, RELEASES_URL);
    assert_eq!(rc.published, "2026-11");
    assert!(!rc.newer);
    assert!(!rc.pre);
    // Null body and junk asset entries never panic.
    let body = r#"{"tag_name":"3.2.0","body":null,"html_url":null,"assets":[null,3,"x",{"name":"DroidExtend-Setup-3.2.0.exe","size":0,"browser_download_url":null}]}"#;
    let rc = parse_release_body(body, false, "3.1.0");
    assert!(rc.ok, "{}", rc.error);
    assert_eq!(rc.notes, "");
    assert_eq!(rc.url, RELEASES_URL);
    let setup = rc.setup.expect("setup");
    assert_eq!(setup.size, 0);
    assert_eq!(setup.url, "");
    assert_eq!(setup.sha256, "");
    // size is coerced like Python int(size or 0).
    let body =
        r#"{"tag_name":"3.2.0","assets":[{"name":"DroidExtend-Setup-3.2.0.exe","size":41.9}]}"#;
    assert_eq!(
        parse_release_body(body, false, "3.1.0")
            .setup
            .expect("setup")
            .size,
        41
    );
    let body = r#"{"tag_name":"3.2.0","assets":[{"name":"DroidExtend-Setup-3.2.0.exe","size":"41477616"}]}"#;
    assert_eq!(
        parse_release_body(body, false, "3.1.0")
            .setup
            .expect("setup")
            .size,
        41_477_616
    );
    // Malformed size and digest never panic.
    let body = r#"{"tag_name":"3.2.0","assets":[{"name":"DroidExtend-Setup-3.2.0.exe","size":"big","digest":42}]}"#;
    let rc = parse_release_body(body, false, "3.1.0");
    assert!(rc.ok);
    let setup = rc.setup.expect("setup");
    assert_eq!(setup.size, 0);
    assert_eq!(setup.sha256, "");
}

#[test]
fn parse_errors_never_panic_and_are_human_readable() {
    let cases: [(&str, bool, &str); 13] = [
        ("{not json", false, "返回内容解析失败："),
        ("{not json", true, "返回内容解析失败："),
        ("", false, "返回内容解析失败："),
        ("[]", false, "返回内容不是 JSON 对象"),
        ("\"text\"", false, "返回内容不是 JSON 对象"),
        ("null", false, "返回内容不是 JSON 对象"),
        ("42", false, "返回内容不是 JSON 对象"),
        (r#"{"message":"Not Found"}"#, false, ""),
        ("{}", true, "返回内容不是版本列表"),
        (r#"{"message":"rate limit"}"#, true, "返回内容不是版本列表"),
        ("[]", true, "没有找到任何已发布的版本"),
        (
            r#"[{"tag_name":"v3.2.0","draft":true}]"#,
            true,
            "没有找到任何已发布的版本",
        ),
        (r#"[null, 1, "x"]"#, true, "没有找到任何已发布的版本"),
    ];
    for (body, prerelease, expected) in cases {
        let rc = parse_release_body(body, prerelease, "3.1.0");
        if expected.is_empty() {
            assert!(rc.ok, "{body} should parse as ok");
            assert_eq!(rc.latest, "");
            assert_eq!(rc.url, RELEASES_URL);
        } else {
            assert!(!rc.ok, "{body} should fail");
            assert!(
                rc.error.contains(expected),
                "body {body}: error was {}",
                rc.error
            );
            assert_eq!(rc.url, RELEASES_URL);
            assert!(rc.latest.is_empty());
            assert!(!rc.newer);
            assert!(rc.setup.is_none());
        }
    }
}

#[test]
fn parse_prerelease_list_ignores_drafts_and_picks_highest_ver_key() {
    let list = json!([
        fixture_release("v3.2.0-beta1", "b1", None),
        {"tag_name": "v9.9.9", "draft": true, "assets": []},
        fixture_release("v3.1.0", "stable", None),
        fixture_release("v3.2.0-beta2", "b2", None),
        {"tag_name": "v3.2.0-rc9", "draft": 1, "body": "draft rc"},
        fixture_release("v2.9.0", "old", None),
        {"draft": false, "name": "v3.0.5", "assets": []}
    ]);
    let rc = parse_release_body(&list.to_string(), true, "3.1.0");
    assert!(rc.ok, "{}", rc.error);
    // beta1 and beta2 share a ver_key tuple; the prerelease tail breaks the tie.
    assert_eq!(rc.latest, "3.2.0-beta2");
    assert!(rc.pre);
    assert!(rc.newer);
    assert_eq!(rc.notes, "b2");
    assert_eq!(rc.published, "2026-11-02");
    assert_eq!(rc.setup.expect("setup").name, "DroidExtend-Setup-3.2.0.exe");
    // Numeric ordering: 2.4.10 beats 2.4.9 even when listed first.
    let list = json!([
        {"tag_name": "v2.4.9", "draft": false},
        {"tag_name": "v2.4.10", "draft": false}
    ]);
    let rc = parse_release_body(&list.to_string(), true, "2.4.9");
    assert!(rc.ok);
    assert_eq!(rc.latest, "2.4.10");
    assert!(rc.newer);
    // A stable release sorts above prereleases with the same numbers.
    let list = json!([
        fixture_release("v3.2.0-beta2", "b2", None),
        fixture_release("v3.2.0", "stable", None),
        fixture_release("v3.2.0-rc1", "rc1", None)
    ]);
    let rc = parse_release_body(&list.to_string(), true, "3.1.0");
    assert!(rc.ok);
    assert_eq!(rc.latest, "3.2.0");
    assert!(!rc.pre);
    // draft: 0 is falsy and therefore kept, matching Python truthiness.
    let list = json!([
        {"tag_name": "v2.0.0", "draft": 0},
        {"tag_name": "v3.0.0", "draft": 1}
    ]);
    let rc = parse_release_body(&list.to_string(), true, "1.0.0");
    assert!(rc.ok);
    assert_eq!(rc.latest, "2.0.0");
}

#[test]
fn check_result_maps_success_and_failure() {
    let ok = into_check_result(parse_release_body(
        r#"{"tag_name":"v3.2.0","name":"DroidExtend 3.2.0","html_url":"https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0","body":"n","assets":[]}"#,
        false,
        "3.1.0",
    ));
    assert!(ok.ok);
    assert_eq!(ok.error, "");
    assert!(ok.newer);
    let update = ok.update.expect("update info on success");
    assert_eq!(update.latest, "3.2.0");
    assert!(!update.pre);
    assert_eq!(update.notes, "n");
    assert!(update.setup.is_none());
    let same = into_check_result(parse_release_body(
        r#"{"tag_name":"v3.1.0"}"#,
        false,
        "3.1.0",
    ));
    assert!(same.ok);
    assert!(!same.newer);
    assert!(same.update.is_some());
    let bad = into_check_result(parse_release_body("[]", false, "3.1.0"));
    assert!(!bad.ok);
    assert_eq!(bad.error, "返回内容不是 JSON 对象");
    assert!(!bad.newer);
    assert!(bad.update.is_none());
    let failed = into_check_result(check_error("HTTP 错误：状态码 404".to_string()));
    assert!(!failed.ok);
    assert_eq!(failed.error, "HTTP 错误：状态码 404");
    assert!(failed.update.is_none());
    assert_eq!(
        check_error("x".to_string()).url,
        RELEASES_URL,
        "error results keep the releases page as their url"
    );
}

#[test]
fn digest_sha_accepts_only_sha256_prefixed_or_bare_hex64() {
    let upper = SETUP_SHA.to_ascii_uppercase();
    assert_eq!(
        digest_sha(Some(&Value::String(format!("sha256:{upper}")))),
        SETUP_SHA
    );
    assert_eq!(
        digest_sha(Some(&Value::String(format!("SHA256:{upper}")))),
        SETUP_SHA
    );
    assert_eq!(digest_sha(Some(&Value::String(upper.clone()))), SETUP_SHA);
    assert_eq!(
        digest_sha(Some(&Value::String(format!("  sha256:{upper}  ")))),
        SETUP_SHA
    );
    for bad in [
        "sha256:abc".to_string(),
        String::new(),
        "a".repeat(63),
        "a".repeat(65),
        format!("sha512:{SETUP_SHA}"),
        format!("md5:{SETUP_SHA}"),
    ] {
        assert_eq!(
            digest_sha(Some(&Value::String(bad.clone()))),
            "",
            "digest {bad:?} should be rejected"
        );
    }
    assert_eq!(digest_sha(Some(&Value::Null)), "");
    assert_eq!(digest_sha(None), "");
    assert_eq!(digest_sha(Some(&json!(42))), "");
}

#[test]
fn sha_from_notes_parses_checksum_table_lines() {
    let upper = SETUP_SHA.to_ascii_uppercase();
    let notes = format!(
        "Release notes\n\n| File | Size | SHA-256 |\n| --- | --- | --- |\n| DroidExtend.apk | 12 | {} |\n| DroidExtend-Setup-2.4.5.exe | 41 477 616 | {upper} |\n",
        "a".repeat(64)
    );
    assert_eq!(
        sha_from_notes(&notes, "DroidExtend-Setup-2.4.5.exe"),
        SETUP_SHA
    );
    assert_eq!(sha_from_notes(&notes, "DroidExtend-Setup-9.9.9.exe"), "");
    assert_eq!(sha_from_notes(&notes, ""), "");
    // Name present on a line without a SHA-256 token.
    assert_eq!(
        sha_from_notes(
            "DroidExtend-Setup-2.4.5.exe | missing",
            "DroidExtend-Setup-2.4.5.exe"
        ),
        ""
    );
    // The hex run must be a whole word token, not part of a longer run.
    let long_run = format!("DroidExtend-Setup-2.4.5.exe {SETUP_SHA}ff");
    assert_eq!(sha_from_notes(&long_run, "DroidExtend-Setup-2.4.5.exe"), "");
    let prefixed = format!("DroidExtend-Setup-2.4.5.exe ff{SETUP_SHA}");
    assert_eq!(sha_from_notes(&prefixed, "DroidExtend-Setup-2.4.5.exe"), "");
    // Punctuation around the token is fine; result is lower-cased.
    let wrapped = format!("`{upper}` DroidExtend-Setup-2.4.5.exe");
    assert_eq!(
        sha_from_notes(&wrapped, "DroidExtend-Setup-2.4.5.exe"),
        SETUP_SHA
    );
    // The first matching line wins.
    let first = "b".repeat(64);
    let two =
        format!("DroidExtend-Setup-2.4.5.exe {first}\nDroidExtend-Setup-2.4.5.exe {SETUP_SHA}");
    assert_eq!(sha_from_notes(&two, "DroidExtend-Setup-2.4.5.exe"), first);
    // CRLF notes work too.
    let crlf = format!("DroidExtend-Setup-2.4.5.exe\r\n{SETUP_SHA}");
    assert_eq!(sha_from_notes(&crlf, "DroidExtend-Setup-2.4.5.exe"), "");
}

#[test]
fn pick_asset_selects_first_setup_exe() {
    let data: Value = dx_core::serde_json::from_str(
        r#"{"assets":[{"name":"DroidExtend.apk"},{"name":"DroidExtend-Setup-3.2.0.exe","size":10},{"name":"DroidExtend-Setup-3.2.0-extra.exe"}]}"#,
    )
    .expect("fixture json");
    assert_eq!(
        pick_asset(&data).expect("setup").get("name"),
        Some(&Value::String("DroidExtend-Setup-3.2.0.exe".to_string()))
    );
    let upper: Value =
        dx_core::serde_json::from_str(r#"{"assets":[{"name":"DroidExtend-Setup-3.2.0.EXE"}]}"#)
            .expect("fixture json");
    assert!(pick_asset(&upper).is_some());
    for body in [
        r#"{"assets":[]}"#,
        r#"{}"#,
        r#"{"assets":null}"#,
        r#"{"assets":"nope"}"#,
        r#"{"assets":[{"name":"droidExtend-setup-3.2.0.exe"}]}"#,
        r#"{"assets":[{"name":"DroidExtend-Setup-3.2.0.exe.sig"}]}"#,
        r#"{"assets":[{"name":"DroidExtend-Setup-3.2.0.msi"}]}"#,
        r#"{"assets":[{"name":null}]}"#,
    ] {
        let value: Value = dx_core::serde_json::from_str(body).expect("fixture json");
        assert!(
            pick_asset(&value).is_none(),
            "body {body} should have no setup asset"
        );
    }
    let junk: Value = dx_core::serde_json::from_str(
        r#"{"assets":[null, 5, "x", {"name":"DroidExtend-Setup-3.2.0.exe"}]}"#,
    )
    .expect("fixture json");
    assert!(pick_asset(&junk).is_some());
}
// ---------------------------------------------------------------------------
// Download helpers and rejection paths (no network)
// ---------------------------------------------------------------------------

#[test]
fn normalize_want_requires_64_hex_digits() {
    let upper = SETUP_SHA.to_ascii_uppercase();
    assert_eq!(
        normalize_want(&format!("  {upper}  ")),
        Some(SETUP_SHA.to_string())
    );
    assert_eq!(normalize_want(SETUP_SHA), Some(SETUP_SHA.to_string()));
    assert_eq!(
        normalize_want(&format!("{SETUP_SHA}\t\n")),
        Some(SETUP_SHA.to_string())
    );
    for bad in [
        String::new(),
        "   ".to_string(),
        "abc".to_string(),
        "a".repeat(63),
        "a".repeat(65),
        "z".repeat(64),
        format!("sha256:{SETUP_SHA}"),
        format!("0x{SETUP_SHA}"),
        format!("{SETUP_SHA}0"),
    ] {
        assert_eq!(normalize_want(&bad), None, "should reject {bad:?}");
    }
}

#[test]
fn hex_encode_matches_sha256_lowercase_hex() {
    assert_eq!(hex_encode(b""), "");
    assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    let digest = Sha256::digest(b"abc");
    assert_eq!(
        hex_encode(digest.as_slice()),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn parse_content_length_handles_present_and_garbage_values() {
    assert_eq!(parse_content_length(Some("0")), Some(0));
    assert_eq!(parse_content_length(Some("41477616")), Some(41_477_616));
    assert_eq!(parse_content_length(Some(" 42 ")), Some(42));
    assert_eq!(parse_content_length(Some("")), None);
    assert_eq!(parse_content_length(Some("abc")), None);
    assert_eq!(parse_content_length(Some("-1")), None);
    assert_eq!(parse_content_length(None), None);
}

#[test]
fn part_path_appends_part_to_destination() {
    let dest =
        Path::new(r"C:\Users\me\AppData\Local\DroidExtend\updates\DroidExtend-Setup-3.2.0.exe");
    assert_eq!(
        part_path(dest),
        PathBuf::from(
            r"C:\Users\me\AppData\Local\DroidExtend\updates\DroidExtend-Setup-3.2.0.exe.part"
        )
    );
    assert_eq!(
        part_path(Path::new("setup.exe")),
        PathBuf::from("setup.exe.part")
    );
    let dir = temp_dir("partpath");
    let local = dir.join("DroidExtend-Setup-3.2.0.exe");
    assert_eq!(
        part_path(&local).file_name().expect("file name"),
        "DroidExtend-Setup-3.2.0.exe.part"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn check_mz_requires_exe_magic_bytes() {
    let dir = temp_dir("mz");
    let good = dir.join("good.exe");
    fs::write(&good, b"MZrest").expect("write");
    assert!(check_mz(&good).is_ok());
    let just_magic = dir.join("just-mz.bin");
    fs::write(&just_magic, b"MZ").expect("write");
    assert!(check_mz(&just_magic).is_ok());
    let zip = dir.join("zip.exe");
    fs::write(&zip, b"PK..").expect("write");
    assert_eq!(check_mz(&zip), Err("不是 Windows 可执行文件".to_string()));
    let lower = dir.join("lower.exe");
    fs::write(&lower, b"mz..").expect("write");
    assert_eq!(check_mz(&lower), Err("不是 Windows 可执行文件".to_string()));
    let one = dir.join("one.bin");
    fs::write(&one, b"M").expect("write");
    assert_eq!(check_mz(&one), Err("不是 Windows 可执行文件".to_string()));
    let empty = dir.join("empty.bin");
    fs::write(&empty, b"").expect("write");
    assert_eq!(check_mz(&empty), Err("不是 Windows 可执行文件".to_string()));
    let missing = dir.join("missing.exe");
    let err = check_mz(&missing).expect_err("missing file must fail");
    assert_ne!(err, "不是 Windows 可执行文件");
    assert!(!err.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn download_result_defaults() {
    let result = DownloadResult::default();
    assert!(!result.ok);
    assert_eq!(result.path, PathBuf::new());
    assert_eq!(result.path_string(), "");
    assert_eq!(result.sha256, "");
    assert_eq!(result.error, "");
    let ok = DownloadResult {
        ok: true,
        path: PathBuf::from(r"C:\updates\setup.exe"),
        sha256: SETUP_SHA.to_string(),
        error: String::new(),
    };
    assert_eq!(ok.path_string(), r"C:\updates\setup.exe");
}

#[test]
fn download_rejects_missing_or_malformed_sha_without_network() {
    let dir = temp_dir("badsha");
    let dest = dir.join("DroidExtend-Setup-3.2.0.exe");
    let url = "https://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe";
    let cases: Vec<String> = vec![
        String::new(),
        "   ".to_string(),
        "abc".to_string(),
        "a".repeat(63),
        "a".repeat(65),
        "z".repeat(64),
        format!("sha256:{SETUP_SHA}"),
        format!("0x{SETUP_SHA}"),
    ];
    let mut progress_calls = 0u32;
    let cancel_calls = Cell::new(0u32);
    let cancel = || {
        cancel_calls.set(cancel_calls.get() + 1);
        false
    };
    for bad in &cases {
        let mut progress = |_done: u64, _total: u64| progress_calls += 1;
        let result = download(url, &dest, bad, 100, &mut progress, &cancel);
        assert!(!result.ok, "{bad:?} should be rejected");
        assert_eq!(result.error, "官方没有给出校验和，为安全起见拒绝下载。");
        assert_eq!(result.path, PathBuf::new());
        assert_eq!(result.path_string(), "");
        assert_eq!(result.sha256, "");
        assert!(!dest.exists());
        assert!(!part_path(&dest).exists());
    }
    assert_eq!(progress_calls, 0);
    assert_eq!(cancel_calls.get(), 0);
    // An existing destination is left untouched by a rejected download.
    fs::write(&dest, b"old build").expect("write sentinel");
    let mut progress = |_done: u64, _total: u64| progress_calls += 1;
    let result = download(url, &dest, "", 100, &mut progress, &cancel);
    assert!(!result.ok);
    assert_eq!(result.error, "官方没有给出校验和，为安全起见拒绝下载。");
    assert_eq!(fs::read(&dest).expect("read sentinel"), b"old build");
    assert_eq!(progress_calls, 0);
    assert_eq!(cancel_calls.get(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn download_rejects_non_allowlisted_urls_without_network() {
    let dir = temp_dir("badurl");
    let dest = dir.join("setup.exe");
    let sha = "a".repeat(64);
    let urls = [
        "http://github.com/Blank2007/DroidExtend/releases/download/v3.2.0/DroidExtend-Setup-3.2.0.exe",
        "https://evil.example.com/DroidExtend-Setup-3.2.0.exe",
        "https://github.com.evil.example.com/DroidExtend-Setup-3.2.0.exe",
        "https://raw.githubusercontent.com/Blank2007/DroidExtend/main/setup.exe",
        "https://api.github.com/repos/Blank2007/DroidExtend/releases/latest",
        "",
        "not a url",
        "file:///C:/Windows/System32/cmd.exe",
    ];
    let mut progress_calls = 0u32;
    let cancel_calls = Cell::new(0u32);
    let cancel = || {
        cancel_calls.set(cancel_calls.get() + 1);
        false
    };
    for url in urls {
        let mut progress = |_done: u64, _total: u64| progress_calls += 1;
        let result = download(url, &dest, &sha, 0, &mut progress, &cancel);
        assert!(!result.ok, "{url} should be rejected");
        assert_eq!(
            result.error,
            format!("下载地址不是 GitHub 官方域名，已拒绝：{url}")
        );
        assert!(result.path.as_os_str().is_empty());
        assert_eq!(result.path_string(), "");
        assert_eq!(result.sha256, "");
        assert!(!dest.exists());
        assert!(!part_path(&dest).exists());
    }
    assert_eq!(progress_calls, 0);
    assert_eq!(cancel_calls.get(), 0);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// update_dir, environment expansion
// ---------------------------------------------------------------------------

#[test]
fn expand_vars_matches_legacy_ntpath_behavior() {
    std::env::set_var("DX_UPDATE_EXPAND_A", r"C:\temp\x");
    assert_eq!(expand_vars(r"%DX_UPDATE_EXPAND_A%\a"), r"C:\temp\x\a");
    assert_eq!(expand_vars("%%"), "%");
    assert_eq!(
        expand_vars(r"%DX_UPDATE_EXPAND_MISSING%\a"),
        r"%DX_UPDATE_EXPAND_MISSING%\a"
    );
    assert_eq!(expand_vars("a%DX_UPDATE_EXPAND_A%b"), r"aC:\temp\xb");
    assert_eq!(expand_vars("50%"), "50%");
    assert_eq!(expand_vars("x%"), "x%");
    assert_eq!(
        expand_vars("%%DX_UPDATE_EXPAND_A%%"),
        "%DX_UPDATE_EXPAND_A%"
    );
    assert_eq!(expand_vars("$$"), "$");
    assert_eq!(expand_vars(r"$DX_UPDATE_EXPAND_A\b"), r"C:\temp\x\b");
    assert_eq!(expand_vars(r"${DX_UPDATE_EXPAND_A}\b"), r"C:\temp\x\b");
    assert_eq!(
        expand_vars(r"$DX_UPDATE_EXPAND_MISSING\b"),
        r"$DX_UPDATE_EXPAND_MISSING\b"
    );
    assert_eq!(
        expand_vars("${DX_UPDATE_EXPAND_MISSING}"),
        "${DX_UPDATE_EXPAND_MISSING}"
    );
    assert_eq!(expand_vars("${DX_UPDATE_EXPAND_A"), "${DX_UPDATE_EXPAND_A");
    assert_eq!(expand_vars("cost $5"), "cost $5");
    assert_eq!(expand_vars("100$"), "100$");
    assert_eq!(
        expand_vars("'%DX_UPDATE_EXPAND_A%'"),
        "'%DX_UPDATE_EXPAND_A%'"
    );
    assert_eq!(expand_vars("plain"), "plain");
    assert_eq!(
        expand_vars("更新 %DX_UPDATE_EXPAND_A% 目录"),
        r"更新 C:\temp\x 目录"
    );
    assert_eq!(expand_vars(""), "");
    std::env::remove_var("DX_UPDATE_EXPAND_A");
}

#[test]
fn expand_tilde_matches_legacy_windows_rules() {
    let Some(home) = home_dir() else {
        panic!("Windows always provides USERPROFILE or HOMEDRIVE+HOMEPATH");
    };
    assert_eq!(expand_tilde("~"), home);
    assert_eq!(expand_tilde("~/x"), format!("{home}/x"));
    assert_eq!(expand_tilde(r"~\x"), format!(r"{home}\x"));
    assert_eq!(expand_tilde(r"plain\path"), r"plain\path");
    if let Some(user) = env_string("USERNAME") {
        if !user.is_empty() {
            assert_eq!(expand_tilde(&format!(r"~{user}\x")), format!(r"{home}\x"));
            assert_eq!(expand_tilde(&format!("~{user}")), home);
        }
    }
    let unknown = expand_tilde(r"~definitely-not-a-real-user\x");
    assert!(
        unknown == r"~definitely-not-a-real-user\x"
            || unknown.ends_with(r"\definitely-not-a-real-user\x"),
        "unexpected expansion: {unknown}"
    );
}

#[test]
fn update_dir_uses_writable_custom_folder_and_falls_back() {
    let root = temp_dir("updirdir");
    let data = root.join("data");
    let fallback = update_dir("", &data);
    assert_eq!(fallback, data.join("updates"));
    assert!(fallback.is_dir());
    assert_eq!(update_dir("   ", &data), data.join("updates"));
    let custom = root.join("my updates").join("下载");
    let chosen = update_dir(&custom.to_string_lossy(), &data);
    assert_eq!(chosen, custom);
    assert!(chosen.is_dir());
    assert!(!chosen.join(".de-write-test").exists());
    // A custom path below an existing regular file cannot be created -> fallback.
    let blocker = root.join("blocker.txt");
    fs::write(&blocker, b"x").expect("write blocker");
    let blocked_custom = blocker.join("sub");
    assert_eq!(
        update_dir(&blocked_custom.to_string_lossy(), &data),
        data.join("updates")
    );
    // The fallback directory is created even when data_dir does not exist yet.
    let fresh = root.join("fresh").join("data");
    let created = update_dir("", &fresh);
    assert_eq!(created, fresh.join("updates"));
    assert!(created.is_dir());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn update_dir_expands_environment_variables() {
    let root = temp_dir("updirenv");
    let data = root.join("data");
    let target = root.join("env dir");
    std::env::set_var("DX_UPDATE_TEST_DIR", &target);
    let by_percent = update_dir("%DX_UPDATE_TEST_DIR%\\sub", &data);
    assert_eq!(by_percent, target.join("sub"));
    assert!(by_percent.is_dir());
    let by_dollar = update_dir("$DX_UPDATE_TEST_DIR/nested", &data);
    assert_eq!(by_dollar, target.join("nested"));
    assert!(by_dollar.is_dir());
    let by_braces = update_dir("${DX_UPDATE_TEST_DIR}/braced", &data);
    assert_eq!(by_braces, target.join("braced"));
    assert!(by_braces.is_dir());
    // Unknown variables stay literal (the folder name keeps its percent signs).
    let literal = root.join("%DX_UPDATE_TEST_MISSING%");
    let literal_chosen = update_dir(&literal.to_string_lossy(), &data);
    assert_eq!(literal_chosen, literal);
    assert!(literal_chosen.is_dir());
    std::env::remove_var("DX_UPDATE_TEST_DIR");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn update_dir_accepts_tilde_custom_folder() {
    let Some(home) = home_dir() else {
        return;
    };
    let name = format!(".dx-update-tilde-test-{}", std::process::id());
    let data = temp_dir("tildedata");
    let chosen = update_dir(&format!(r"~\{name}"), &data);
    let expected = PathBuf::from(format!(r"{home}\{name}"));
    assert_eq!(chosen, expected);
    assert!(chosen.is_dir());
    let _ = fs::remove_dir_all(&chosen);
    let _ = fs::remove_dir_all(&data);
}

// ---------------------------------------------------------------------------
// Live network tests (ignored by default; run with --ignored)
// ---------------------------------------------------------------------------

#[test]
#[ignore = "hits the network: requires access to api.github.com"]
fn live_check_reaches_github() {
    let result = check("3.1.0", false);
    assert!(result.ok, "check failed: {}", result.error);
    assert_eq!(result.error, "");
    let update = result.update.expect("update info present on success");
    assert!(!update.latest.is_empty(), "latest must not be empty");
    assert!(
        !update.latest.starts_with('v') && !update.latest.starts_with('V'),
        "latest must not keep a leading v: {}",
        update.latest
    );
    assert!(
        !update.pre,
        "the latest stable release must not be a prerelease"
    );
    assert!(
        update
            .url
            .starts_with("https://github.com/Blank2007/DroidExtend/releases/"),
        "unexpected url: {}",
        update.url
    );
    let json = update.to_json();
    for key in ["latest", "url", "pre", "notes", "setup"] {
        assert!(json.get(key).is_some(), "missing key {key}");
    }
    if let Some(setup) = &update.setup {
        assert!(
            setup.name.starts_with(SETUP_PREFIX),
            "unexpected asset name: {}",
            setup.name
        );
        assert!(setup.name.to_ascii_lowercase().ends_with(SETUP_SUFFIX));
        assert!(
            setup.url.starts_with("https://"),
            "asset url: {}",
            setup.url
        );
        assert!(
            host_allowed(&setup.url),
            "asset url not allowlisted: {}",
            setup.url
        );
        assert!(
            setup.size > 0 && setup.size <= MAX_BYTES,
            "asset size {}",
            setup.size
        );
        assert!(
            setup.sha256.is_empty() || is_hex64(&setup.sha256),
            "asset sha256 {}",
            setup.sha256
        );
    }
    assert_eq!(result.newer, newer(&update.latest, "3.1.0"));
    if update.latest == "3.1.0" {
        assert!(!result.newer);
    }
    // The legacy-shaped entry point agrees with check().
    let legacy = check_release(false, "3.1.0");
    assert!(legacy.ok, "{}", legacy.error);
    assert_eq!(legacy.error, "");
    assert_eq!(legacy.latest, update.latest);
    assert_eq!(legacy.newer, result.newer);
    assert_eq!(legacy.pre, update.pre);
    assert_eq!(legacy.url, update.url);
    assert_eq!(legacy.notes, update.notes);
    assert!(legacy
        .url
        .starts_with("https://github.com/Blank2007/DroidExtend"));
    if !legacy.published.is_empty() {
        assert_eq!(
            legacy.published.len(),
            10,
            "published: {}",
            legacy.published
        );
        assert_eq!(&legacy.published[4..5], "-");
        assert_eq!(&legacy.published[7..8], "-");
    }
}

#[test]
#[ignore = "hits the network: requires access to api.github.com"]
fn live_check_prerelease_lists_releases() {
    let result = check("3.1.0", true);
    assert!(result.ok, "prerelease check failed: {}", result.error);
    assert_eq!(result.error, "");
    let update = result.update.expect("update info present on success");
    assert!(!update.latest.is_empty());
    assert!(!update.latest.starts_with('v') && !update.latest.starts_with('V'));
    assert!(
        update
            .url
            .starts_with("https://github.com/Blank2007/DroidExtend/releases/"),
        "unexpected url: {}",
        update.url
    );
    assert_eq!(update.pre, is_pre(&update.latest));
    assert_eq!(result.newer, newer(&update.latest, "3.1.0"));
}

#[test]
#[ignore = "hits the network: downloads the latest Setup asset (~28 MB)"]
fn live_download_verifies_latest_setup() {
    let result = check("0.0.1", false);
    assert!(result.ok, "check failed: {}", result.error);
    let update = result.update.expect("update info present on success");
    assert!(
        result.newer,
        "a 0.0.1 build must see {} as newer",
        update.latest
    );
    let setup = update
        .setup
        .expect("latest release must carry a Setup asset");
    assert!(
        !setup.sha256.is_empty(),
        "release asset must carry a digest"
    );
    let dir = temp_dir("live-download");
    let dest = dir.join(&setup.name);
    let mut calls = 0u32;
    let started = std::time::Instant::now();
    let res = download(
        &setup.url,
        &dest,
        &setup.sha256,
        setup.size,
        &mut |done, total| {
            calls += 1;
            assert!(total == 0 || done <= total, "progress {done}/{total}");
        },
        &|| false,
    );
    let elapsed = started.elapsed();
    assert!(res.ok, "download failed: {}", res.error);
    assert!(calls >= 1, "progress callback never fired");
    assert_eq!(res.sha256, setup.sha256);
    let bytes = fs::read(&dest).expect("downloaded setup");
    assert_eq!(bytes.len() as u64, setup.size);
    assert!(bytes.starts_with(b"MZ"), "setup must start with MZ");
    println!(
        "downloaded {} bytes in {:.2}s ({:.0} KB/s)",
        bytes.len(),
        elapsed.as_secs_f64(),
        bytes.len() as f64 / 1024.0 / elapsed.as_secs_f64().max(0.001)
    );
    let _ = fs::remove_dir_all(&dir);
}
