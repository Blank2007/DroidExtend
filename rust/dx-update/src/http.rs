//! Minimal HTTPS GET client backed by WinHTTP (`winhttp.dll`).
//!
//! The updater needs exactly one HTTP verb against GitHub: `GET`.  Each request
//! opens its own WinHTTP session, so the client keeps no process-wide state and
//! is safe to call from any thread.  Proxy configuration is chosen in this
//! order: `HTTPS_PROXY` / `HTTP_PROXY` from the environment, then the
//! per-user Internet Options (WinINet) proxy (`ProxyEnable` / `ProxyServer`
//! via `WinHttpGetIEProxyConfigForCurrentUser`; PAC / auto-config URLs are
//! ignored), and otherwise no explicit proxy.  Redirects are never followed by
//! WinHTTP itself: the caller sees the 3xx status and `Location` header so it can
//! validate every hop against the GitHub host allowlist before connecting.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;
use std::time::Duration;

use url::Url;

type Handle = *mut c_void;
type Bool = i32;

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_ACCESS_TYPE_NAMED_PROXY: u32 = 3;
const WINHTTP_OPTION_PROXY: u32 = 38;
const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;

const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 2;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_LOCATION: u32 = 33;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
const WINHTTP_ADDREQ_FLAG_REPLACE: u32 = 0x8000_0000;

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

/// `WINHTTP_PROXY_INFO` from `winhttp.h`.
#[repr(C)]
struct WinHttpProxyInfo {
    access_type: u32,
    proxy: *const u16,
    proxy_bypass: *const u16,
}

/// `WINHTTP_CURRENT_USER_IE_PROXY_CONFIG` from `winhttp.h`.
///
/// The first field is `fAutoDetect` (auto-detect / WPAD), not the Internet
/// Options `ProxyEnable` switch: WinHTTP reports the static proxy only when it
/// is enabled, so `lpsz_proxy` being non-empty is the authoritative signal.
#[repr(C)]
struct WinHttpCurrentUserIeProxyConfig {
    f_auto_detect: i32,
    lpsz_auto_config_url: *mut u16,
    lpsz_proxy: *mut u16,
    lpsz_proxy_bypass: *mut u16,
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetTimeouts(
        session: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> Bool;
    fn WinHttpSetOption(handle: Handle, option: u32, buffer: *mut c_void, length: u32) -> Bool;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connect: Handle,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpAddRequestHeaders(
        request: Handle,
        headers: *const u16,
        length: u32,
        modifiers: u32,
    ) -> Bool;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_length: u32,
        optional: *mut c_void,
        optional_length: u32,
        total_length: u32,
        context: usize,
    ) -> Bool;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> Bool;
    fn WinHttpQueryHeaders(
        request: Handle,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_length: *mut u32,
        index: *mut u32,
    ) -> Bool;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, to_read: u32, read: *mut u32) -> Bool;
    fn WinHttpCloseHandle(handle: Handle) -> Bool;
    fn WinHttpGetIEProxyConfigForCurrentUser(config: *mut WinHttpCurrentUserIeProxyConfig) -> Bool;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
}

/// Owns one WinHTTP handle and closes it on drop.
struct OwnedHandle(Handle);

impl OwnedHandle {
    fn new(raw: Handle) -> Option<Self> {
        if raw.is_null() {
            None
        } else {
            Some(Self(raw))
        }
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Last Win32 error code left behind by a failed WinHTTP call.
fn last_error_code() -> u32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
}

/// Short human hint for the WinHTTP error codes users actually run into.
fn describe_error(code: u32) -> &'static str {
    match code {
        12002 => "连接超时",
        12005 => "无效的地址",
        12006 => "不支持的协议",
        12007 => "无法解析主机名",
        12029 => "无法连接到服务器",
        12030 => "连接意外中断",
        12037 => "服务器证书已过期",
        12045 => "服务器证书无效",
        12057 => "无法检查服务器证书吊销状态",
        12152 => "服务器响应无效",
        12156 => "重定向失败",
        12175 => "TLS 安全连接失败",
        _ => "网络错误",
    }
}

/// Build the error message for a failed WinHTTP step.
fn fail(action: &str) -> String {
    let code = last_error_code();
    if code == 0 {
        return format!("{action}失败");
    }
    format!(
        "{action}失败：{}（WinHTTP 错误 {code}）",
        describe_error(code)
    )
}

/// Encode a string as a NUL-terminated UTF-16 buffer.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Proxy override from `HTTPS_PROXY` / `HTTP_PROXY`, if one is set.
fn proxy_from_env() -> Option<String> {
    for key in ["HTTPS_PROXY", "HTTP_PROXY"] {
        if let Ok(value) = std::env::var(key) {
            if let Some(proxy) = normalize_proxy(&value) {
                return Some(proxy);
            }
        }
    }
    None
}

/// Turn an environment proxy value such as `http://127.0.0.1:7897/` into the
/// `host:port` form `WINHTTP_OPTION_PROXY` expects.
fn normalize_proxy(raw: &str) -> Option<String> {
    let mut value = raw.trim();
    if value.is_empty() {
        return None;
    }
    for scheme in ["http://", "https://"] {
        if value
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
        {
            value = &value[scheme.len()..];
            break;
        }
    }
    let value = value.trim_end_matches('/');
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Pick the proxy to use from the Internet Options settings.
///
/// `WinHttpGetIEProxyConfigForCurrentUser` returns `lpszProxy` only when the
/// static proxy is enabled (when `ProxyEnable` is off the string is empty), so
/// a non-empty value is all that is needed.  The `fAutoDetect` flag and PAC
/// URLs are deliberately ignored.
fn pick_ie_proxy(server: &str) -> Option<String> {
    parse_ie_proxy(server)
}

/// Parse the Internet Options `ProxyServer` value into a WinHTTP `host:port`
/// proxy string.
///
/// Accepts either a plain `host:port` (used for every protocol) or a
/// per-protocol list such as `http=host:port;https=host:port;socks=host:port`.
/// For a list, `https=` wins (the updater only talks HTTPS), then `http=`; a
/// list with only `socks=` entries yields `None` (fall back to a direct
/// connection).
fn parse_ie_proxy(server: &str) -> Option<String> {
    let raw = server.trim();
    if raw.is_empty() {
        return None;
    }
    if !raw.contains('=') {
        // A plain value must be a single `host:port`; anything with a list
        // separator is malformed rather than a hostname.
        if raw.contains(';') {
            return None;
        }
        return normalize_proxy(raw);
    }
    let mut https: Option<&str> = None;
    let mut http: Option<&str> = None;
    for entry in raw.split(';') {
        let Some((scheme, value)) = entry.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if scheme.trim().eq_ignore_ascii_case("https") {
            if https.is_none() {
                https = Some(value);
            }
        } else if scheme.trim().eq_ignore_ascii_case("http") && http.is_none() {
            http = Some(value);
        }
    }
    normalize_proxy(https.or(http)?)
}

/// Decode a NUL-terminated UTF-16 string owned by a Win32 API.
fn from_wide_ptr(pointer: *const u16) -> String {
    let mut length = 0usize;
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    String::from_utf16_lossy(units)
}

/// Frees the three strings returned by `WinHttpGetIEProxyConfigForCurrentUser`.
struct IeProxyStrings<'a>(&'a WinHttpCurrentUserIeProxyConfig);

impl Drop for IeProxyStrings<'_> {
    fn drop(&mut self) {
        for pointer in [
            self.0.lpsz_auto_config_url.cast::<c_void>(),
            self.0.lpsz_proxy.cast::<c_void>(),
            self.0.lpsz_proxy_bypass.cast::<c_void>(),
        ] {
            if !pointer.is_null() {
                unsafe {
                    let _ = GlobalFree(pointer);
                }
            }
        }
    }
}

/// Read the current user's Internet Options proxy from the registry.
///
/// Only the static proxy (`ProxyEnable` + `ProxyServer`) is used; auto-config
/// / PAC settings are ignored.  Returns `None` when the call fails, the proxy
/// is disabled, or the value yields no usable `host:port`.
fn ie_proxy_from_system() -> Option<String> {
    let (_auto_detect, server) = read_ie_proxy_config()?;
    pick_ie_proxy(&server)
}

/// Raw `(fAutoDetect, ProxyServer)` pair from the current user's Internet Options.
fn read_ie_proxy_config() -> Option<(bool, String)> {
    let mut config = std::mem::MaybeUninit::<WinHttpCurrentUserIeProxyConfig>::zeroed();
    let ok = unsafe { WinHttpGetIEProxyConfigForCurrentUser(config.as_mut_ptr()) };
    if ok == 0 {
        return None;
    }
    let config = unsafe { config.assume_init() };
    let _strings = IeProxyStrings(&config);
    let auto_detect = config.f_auto_detect != 0;
    let server = if config.lpsz_proxy.is_null() {
        String::new()
    } else {
        from_wide_ptr(config.lpsz_proxy)
    };
    Some((auto_detect, server))
}

/// Read a DWORD-valued response header (status code, numeric content length).
fn query_number(request: Handle, info_level: u32) -> Option<u32> {
    let mut value: u32 = 0;
    let mut length = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            info_level,
            ptr::null(),
            (&mut value as *mut u32).cast::<c_void>(),
            &mut length,
            ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(value)
    } else {
        None
    }
}

/// Read a string-valued response header; `None` when the header is absent.
fn query_string(request: Handle, info_level: u32) -> Option<String> {
    let mut buffer: Vec<u16> = vec![0; 128];
    loop {
        let mut length = (buffer.len() * 2) as u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                request,
                info_level,
                ptr::null(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &mut length,
                ptr::null_mut(),
            )
        };
        if ok != 0 {
            let units = (length as usize / 2).min(buffer.len());
            let text = String::from_utf16_lossy(&buffer[..units]);
            let end = text.find('\0').unwrap_or(text.len());
            return Some(text[..end].trim().to_string());
        }
        let code = last_error_code();
        if code == ERROR_INSUFFICIENT_BUFFER && buffer.len() < 16 * 1024 {
            let needed = (length as usize / 2) + 1;
            buffer = vec![0; needed.max(buffer.len() * 2)];
            continue;
        }
        return None;
    }
}

/// HTTP client with a fixed socket timeout.
pub(crate) struct Client {
    timeout: Duration,
}

impl Client {
    /// Create a client whose connect/send/receive steps time out after `timeout`.
    pub(crate) fn new(timeout: Duration) -> Self {
        Self { timeout }
    }

    /// Send one `GET` request and return the response once headers arrived.
    ///
    /// Redirects are not followed (`WINHTTP_OPTION_REDIRECT_POLICY_NEVER`), so a
    /// 3xx response comes back with its `Location` header intact.
    pub(crate) fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Connection, String> {
        let parsed = Url::parse(url).map_err(|e| format!("无效的地址 {url}：{e}"))?;
        if parsed.scheme() != "https" {
            return Err(format!("只支持 https 地址：{url}"));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| format!("地址缺少主机名：{url}"))?;
        let port = parsed.port_or_known_default().unwrap_or(443);
        let mut target = parsed.path().to_string();
        if target.is_empty() {
            target.push('/');
        }
        if let Some(query) = parsed.query() {
            target.push('?');
            target.push_str(query);
        }

        let agent = wide(&crate::user_agent());
        let session = OwnedHandle::new(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        })
        .ok_or_else(|| fail("初始化网络会话"))?;

        if let Some(proxy) = proxy_from_env().or_else(ie_proxy_from_system) {
            let proxy_w = wide(&proxy);
            let mut info = WinHttpProxyInfo {
                access_type: WINHTTP_ACCESS_TYPE_NAMED_PROXY,
                proxy: proxy_w.as_ptr(),
                proxy_bypass: ptr::null(),
            };
            let ok = unsafe {
                WinHttpSetOption(
                    session.0,
                    WINHTTP_OPTION_PROXY,
                    (&mut info as *mut WinHttpProxyInfo).cast::<c_void>(),
                    std::mem::size_of::<WinHttpProxyInfo>() as u32,
                )
            };
            if ok == 0 {
                return Err(fail("设置代理"));
            }
        }

        let millis = self.timeout.as_millis().min(i32::MAX as u128) as i32;
        let ok = unsafe { WinHttpSetTimeouts(session.0, millis, millis, millis, millis) };
        if ok == 0 {
            return Err(fail("设置超时"));
        }

        let host_w = wide(host);
        let connect =
            OwnedHandle::new(unsafe { WinHttpConnect(session.0, host_w.as_ptr(), port, 0) })
                .ok_or_else(|| fail("连接服务器"))?;

        let verb = wide("GET");
        let target_w = wide(&target);
        let request = OwnedHandle::new(unsafe {
            WinHttpOpenRequest(
                connect.0,
                verb.as_ptr(),
                target_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        })
        .ok_or_else(|| fail("创建请求"))?;

        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let ok = unsafe {
            WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32 as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if ok == 0 {
            return Err(fail("设置重定向策略"));
        }

        if !headers.is_empty() {
            let mut raw = String::new();
            for (name, value) in headers {
                raw.push_str(name);
                raw.push_str(": ");
                raw.push_str(value);
                raw.push_str("\r\n");
            }
            let raw_w = wide(&raw);
            let length = (raw_w.len() - 1) as u32;
            let ok = unsafe {
                WinHttpAddRequestHeaders(
                    request.0,
                    raw_w.as_ptr(),
                    length,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                )
            };
            if ok == 0 {
                return Err(fail("设置请求头"));
            }
        }

        let ok = unsafe { WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null_mut(), 0, 0, 0) };
        if ok == 0 {
            return Err(fail("发送请求"));
        }
        let ok = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) };
        if ok == 0 {
            return Err(fail("读取响应"));
        }

        let status = query_number(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        )
        .unwrap_or(0) as u16;
        let content_length = query_string(request.0, WINHTTP_QUERY_CONTENT_LENGTH);
        let location = query_string(request.0, WINHTTP_QUERY_LOCATION);
        Ok(Connection {
            request,
            _connect: connect,
            _session: session,
            status,
            content_length,
            location,
        })
    }
}

/// An open response whose body can be streamed chunk by chunk.
pub(crate) struct Connection {
    // Fields drop in declaration order: the request must close before the
    // connection handle and the connection handle before the session.
    request: OwnedHandle,
    _connect: OwnedHandle,
    _session: OwnedHandle,
    status: u16,
    content_length: Option<String>,
    location: Option<String>,
}

impl Connection {
    /// HTTP status code of the response.
    pub(crate) fn status(&self) -> u16 {
        self.status
    }

    /// Raw `Content-Length` header value, when the server sent one.
    pub(crate) fn content_length_raw(&self) -> Option<&str> {
        self.content_length.as_deref()
    }

    /// `Location` header value, when the response carried one.
    pub(crate) fn location(&self) -> Option<&str> {
        self.location.as_deref()
    }

    /// Read up to `buffer.len()` body bytes; `Ok(0)` marks the end of the body.
    pub(crate) fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let to_read = buffer.len().min(u32::MAX as usize) as u32;
        let mut read: u32 = 0;
        let ok = unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast::<c_void>(),
                to_read,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(fail("读取数据"));
        }
        Ok(read as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_values_are_normalized_for_winhttp() {
        assert_eq!(
            normalize_proxy("http://127.0.0.1:7897"),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(
            normalize_proxy("  HTTPS://proxy.example.com:8443/ "),
            Some("proxy.example.com:8443".to_string())
        );
        assert_eq!(
            normalize_proxy("127.0.0.1:7897"),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(normalize_proxy("   "), None);
        assert_eq!(normalize_proxy("http://"), None);
    }

    #[test]
    fn ie_proxy_is_ignored_when_no_proxy_is_configured() {
        // WinHTTP reports an empty lpszProxy while the Internet Options proxy
        // switch is off, even if a ProxyServer string is still saved.
        assert_eq!(pick_ie_proxy(""), None);
        assert_eq!(pick_ie_proxy("   "), None);
    }

    #[test]
    fn ie_proxy_accepts_a_plain_host_port() {
        assert_eq!(
            pick_ie_proxy("127.0.0.1:7897"),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(
            pick_ie_proxy("  127.0.0.1:7897  "),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(
            pick_ie_proxy("http://127.0.0.1:7897/"),
            Some("127.0.0.1:7897".to_string())
        );
    }

    #[test]
    fn ie_proxy_scheme_list_prefers_https_then_http() {
        assert_eq!(
            pick_ie_proxy("http=127.0.0.1:8080;https=127.0.0.1:8443"),
            Some("127.0.0.1:8443".to_string())
        );
        assert_eq!(
            pick_ie_proxy("https=127.0.0.1:8443;http=127.0.0.1:8080"),
            Some("127.0.0.1:8443".to_string())
        );
        assert_eq!(
            pick_ie_proxy("HTTPS=127.0.0.1:8443"),
            Some("127.0.0.1:8443".to_string())
        );
        // Only an http= entry: the updater speaks HTTPS, so use it as the fallback.
        assert_eq!(
            pick_ie_proxy("http=127.0.0.1:7897"),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(
            pick_ie_proxy("socks=127.0.0.1:1080;http=127.0.0.1:7897"),
            Some("127.0.0.1:7897".to_string())
        );
        assert_eq!(
            pick_ie_proxy("http = 127.0.0.1:7897 ; https = 127.0.0.1:7898"),
            Some("127.0.0.1:7898".to_string())
        );
        assert_eq!(
            pick_ie_proxy("http=127.0.0.1:7897;http=127.0.0.1:9999"),
            Some("127.0.0.1:7897".to_string())
        );
    }

    #[test]
    fn ie_proxy_ignores_socks_only_lists() {
        assert_eq!(pick_ie_proxy("socks=127.0.0.1:1080"), None);
        assert_eq!(pick_ie_proxy("socks=127.0.0.1:1080;https=;http="), None);
        assert_eq!(pick_ie_proxy("=;socks=127.0.0.1:1080"), None);
    }

    #[test]
    #[ignore = "reads the live registry; run manually to verify the WinHTTP FFI"]
    fn live_read_ie_proxy_config_probe() {
        let raw = read_ie_proxy_config();
        println!("raw={raw:?} chosen={:?}", ie_proxy_from_system());
        assert!(
            raw.is_some(),
            "WinHttpGetIEProxyConfigForCurrentUser failed"
        );
        let (_auto_detect, server) = raw.unwrap();
        assert_eq!(ie_proxy_from_system(), pick_ie_proxy(&server));
    }

    #[test]
    fn ie_proxy_rejects_empty_and_incomplete_values() {
        assert_eq!(pick_ie_proxy(""), None);
        assert_eq!(pick_ie_proxy("   "), None);
        assert_eq!(pick_ie_proxy("http="), None);
        assert_eq!(pick_ie_proxy("https="), None);
        assert_eq!(pick_ie_proxy(";;"), None);
        assert_eq!(pick_ie_proxy("=127.0.0.1:7897"), None);
    }
}
