//! Embedded frontend resources served through the `dx://localhost` scheme.
//!
//! The files are compiled from `rust/dx-shell/web` (stage 10 moved them out of
//! `host/webui/web` when the Python runtime was removed; the bytes are the same
//! frozen frontend SHA set recorded in ADR-010).

/// Embedded `index.html`.
pub const INDEX_HTML: &str = include_str!("../web/index.html");
/// Embedded `app.js`.
pub const APP_JS: &str = include_str!("../web/app.js");
/// Embedded `style.css`.
pub const STYLE_CSS: &str = include_str!("../web/style.css");
/// Embedded donation QR code (WeChat Pay).
pub const DONATE_WECHAT_PNG: &[u8] = include_bytes!("../web/assets/donate-wechat.png");
/// Embedded donation QR code (Alipay).
pub const DONATE_ALIPAY_PNG: &[u8] = include_bytes!("../web/assets/donate-alipay.png");
/// Compatibility shim injected before page scripts run.
pub const SHIM_JS: &str = include_str!("shim.js");

/// A static resource served by the custom protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    /// MIME type sent with the response.
    pub content_type: &'static str,
    /// Response body.
    pub body: &'static [u8],
}

/// Resolves a request path (``/index.html``, ``/app.js`` ...) to an embedded asset.
///
/// Leading slashes and a trailing query/fragment are ignored; anything other
/// than the known files returns `None` (the caller answers 404).
#[must_use]
pub fn lookup(path: &str) -> Option<Asset> {
    let trimmed = path.split(['?', '#']).next().unwrap_or("");
    let rel = trimmed.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    match rel {
        "index.html" => Some(Asset {
            content_type: "text/html; charset=utf-8",
            body: INDEX_HTML.as_bytes(),
        }),
        "app.js" => Some(Asset {
            content_type: "application/javascript; charset=utf-8",
            body: APP_JS.as_bytes(),
        }),
        "style.css" => Some(Asset {
            content_type: "text/css; charset=utf-8",
            body: STYLE_CSS.as_bytes(),
        }),
        "assets/donate-wechat.png" => Some(Asset {
            content_type: "image/png",
            body: DONATE_WECHAT_PNG,
        }),
        "assets/donate-alipay.png" => Some(Asset {
            content_type: "image/png",
            body: DONATE_ALIPAY_PNG,
        }),
        _ => None,
    }
}

/// URL the main window loads (custom scheme required for IPC on WebView2).
pub const INDEX_URL: &str = "dx://localhost/index.html";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_paths_resolve_with_mime() {
        assert_eq!(
            lookup("/index.html").map(|a| a.content_type),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(
            lookup("app.js").map(|a| a.content_type),
            Some("application/javascript; charset=utf-8")
        );
        assert_eq!(
            lookup("/style.css").map(|a| a.content_type),
            Some("text/css; charset=utf-8")
        );
        assert_eq!(
            lookup("/assets/donate-wechat.png").map(|a| a.content_type),
            Some("image/png")
        );
        assert_eq!(
            lookup("/assets/donate-alipay.png").map(|a| a.content_type),
            Some("image/png")
        );
        assert_eq!(
            lookup("/").map(|a| a.content_type),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(
            lookup("/index.html?v=1").map(|a| a.content_type),
            Some("text/html; charset=utf-8")
        );
    }

    #[test]
    fn unknown_paths_are_not_served() {
        assert!(lookup("/secret.txt").is_none());
        assert!(lookup("/../secret").is_none());
        assert!(lookup("index.html/..").is_none());
    }
}
