"""Stage 7 front-end checks for the shared WebUI (old pywebview host + Rust GUI).

The page under host/webui/web/ is loaded by two hosts: the old Python
pywebview bridge (beta.8 default) and the new Rust GUI host (opt-in), which
injects a Promise-based window.pywebview.api shim and sets window.__dxNativeHost
in its init script.  These tests are static text/regex assertions over
index.html, app.js and style.css: no browser, no display, no pywebview.

Two checks go further when Node.js is available (on PATH or at the default
Windows install path): "node --check" parses app.js, and the pure helpers
saveLogReport / termsState / updProgress / isNativeHost / adaptNativeHost are
extracted from app.js and evaluated with sample inputs.  Without Node.js those
two tests skip with an explicit message; the bracket-balance fallback still
parses app.js.  A read-only contract check on host/webui/bridge.py keeps the
page and the old host in sync.
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WEB_DIR = os.path.join(ROOT, "host", "webui", "web")
JS_PATH = os.path.join(WEB_DIR, "app.js")
BRIDGE_PATH = os.path.join(ROOT, "host", "webui", "bridge.py")


def _read(path):
    with open(path, "r", encoding="utf-8") as f:
        return f.read()


HTML = _read(os.path.join(WEB_DIR, "index.html"))
JS = _read(JS_PATH)
CSS = _read(os.path.join(WEB_DIR, "style.css"))

# ---------------------------------------------------------------- JS scanners
def _js_scan(src, start=0):
    """Yield (index, char) for code characters outside strings and comments."""
    i = start
    n = len(src)
    while i < n:
        c = src[i]
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            j = src.find("\n", i)
            i = n if j < 0 else j + 1
            continue
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            j = src.find("*/", i + 2)
            if j < 0:
                raise AssertionError("unterminated block comment in app.js")
            i = j + 2
            continue
        if c in "\"'":
            q = c
            i += 1
            closed = False
            while i < n:
                if src[i] == "\\":
                    i += 2
                    continue
                if src[i] == q:
                    i += 1
                    closed = True
                    break
                i += 1
            if not closed:
                raise AssertionError("unterminated string literal in app.js")
            continue
        yield i, c
        i += 1


def _strip_js_comments(src):
    """Return src with comments removed (string literals kept intact)."""
    out = []
    i = 0
    n = len(src)
    while i < n:
        c = src[i]
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            j = src.find("*/", i + 2)
            if j < 0:
                raise AssertionError("unterminated block comment in app.js")
            i = j + 2
            continue
        if c in "\"'":
            q = c
            out.append(c)
            i += 1
            while i < n:
                if src[i] == "\\":
                    out.append(src[i:i + 2])
                    i += 2
                    continue
                out.append(src[i])
                if src[i] == q:
                    i += 1
                    break
                i += 1
            continue
        out.append(c)
        i += 1
    return "".join(out)


def _block(src, pos):
    """Source of the first balanced {...} block at/after pos."""
    i = src.find("{", pos)
    if i < 0:
        raise AssertionError("no opening brace after offset %d" % pos)
    depth = 0
    for k, c in _js_scan(src, i):
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return src[i:k + 1]
    raise AssertionError("unbalanced block starting at %d" % i)


def _fn_body(src, name):
    m = re.search(r"(?:async\s+)?function\s+" + re.escape(name) + r"\s*\(", src)
    if not m:
        raise AssertionError("function %s(...) not found in app.js" % name)
    return _block(src, m.end())


def _arrow_body(src, pattern):
    m = re.search(pattern, src)
    if not m:
        raise AssertionError("pattern not found in app.js: %s" % pattern)
    start = m.end() - 1 if src[m.end() - 1] == "{" else m.end()
    return _block(src, start)


def _find_node():
    cands = [
        shutil.which("node"),
        shutil.which("node.exe"),
        r"C:\Program Files\nodejs\node.exe",
        r"C:\Program Files (x86)\nodejs\node.exe",
        os.path.expandvars(r"%LOCALAPPDATA%\Programs\nodejs\node.exe"),
    ]
    for c in cands:
        if c and os.path.isfile(c):
            return c
    return None


NODE = _find_node()
NODE_SKIP = ("Node.js not found (PATH and default Windows install path); "
             "static checks still run")


class CspTests(unittest.TestCase):
    def _csp(self):
        m = re.search(
            r'<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]+)"',
            HTML, re.I)
        self.assertIsNotNone(m, "index.html needs a CSP meta tag")
        return m.group(1)

    def test_csp_meta_before_resources(self):
        content = self._csp()
        meta_at = HTML.index(content)
        self.assertLess(meta_at, HTML.index("<link"))
        self.assertLess(meta_at, HTML.index("<script"))
        self.assertLess(HTML.index("<head>"), meta_at)
        self.assertLess(meta_at, HTML.index("</head>"))

    def test_csp_directives(self):
        directives = {}
        for part in self._csp().split(";"):
            part = part.strip()
            if not part:
                continue
            name, _, rest = part.partition(" ")
            directives[name.lower()] = rest.split()
        self.assertEqual(["'self'"], directives.get("default-src"))
        script = directives.get("script-src", [])
        style = directives.get("style-src", [])
        img = directives.get("img-src", [])
        # 'self' covers http://dx.localhost; file: covers the old host's file:// page.
        self.assertIn("'self'", script)
        self.assertIn("file:", script)
        self.assertNotIn("'unsafe-inline'", script)
        self.assertNotIn("'unsafe-eval'", script)
        self.assertIn("'self'", style)
        self.assertIn("file:", style)
        # style-src keeps 'unsafe-inline' because the page writes element styles
        # from app.js (node.style.display = ...) and some WebView2 builds are strict.
        self.assertIn("'unsafe-inline'", style)
        self.assertIn("'self'", img)
        self.assertIn("file:", img)
        self.assertIn("data:", img)
        self.assertEqual(["'none'"], directives.get("connect-src"))
        self.assertEqual(["'none'"], directives.get("object-src"))
        self.assertEqual(["'none'"], directives.get("base-uri"))
        for name, values in directives.items():
            for v in values:
                self.assertNotIn(v, ("*", "http:", "https:", "data:".replace("data:", "http://*")),
                                 "%s -> %r" % (name, v))
                self.assertFalse(v.startswith("http"), "%s -> %r" % (name, v))

    def test_no_inline_scripts_or_handlers(self):
        tags = re.findall(r"<script\b([^>]*)>", HTML, re.I)
        self.assertEqual(1, len(tags), "exactly one external script tag expected")
        self.assertIn('src="app.js"', tags[0])
        self.assertNotRegex(tags[0], r"\b(?!src=)[a-z-]+\s*=",
                            "script tag must only carry src")
        self.assertIsNone(re.search(r"\son[a-z]+\s*=\s*[\"']", HTML, re.I),
                          "no inline on* handlers allowed under CSP")
        self.assertNotIn("javascript:", HTML.lower())
        self.assertIsNone(re.search(r"(?<![-\w])style\s*=\s*[\"']", HTML, re.I),
                          "index.html has no inline style attribute")

    def test_dynamic_dom_style_and_onclick_still_work(self):
        # CSP must not break the page's dynamic nodes: el() uses createElement,
        # handlers are assigned as properties, never as inline attributes.
        self.assertIn("function el(tag, cls, text)", JS)
        self.assertIn("document.createElement(tag)", JS)
        self.assertNotIn("setAttribute(\"on", JS)
        self.assertNotIn("eval(", JS)
        self.assertNotIn("new Function(", JS)
        self.assertNotIn("document.write", JS)
        self.assertIn(".style.", JS, "app.js still writes element styles (style-src)")


class NativeTitleBarTests(unittest.TestCase):
    def test_native_flag_becomes_html_class(self):
        body = _fn_body(JS, "adaptNativeHost")
        self.assertIn("if (!isNativeHost()) return;", body)
        self.assertIn('document.documentElement.classList.add("dx-native")', body)
        self.assertIn('b.classList.add("native-titlebar")', body)
        self.assertRegex(JS, r'(?m)^adaptNativeHost\(\);')
        ready = self._ready()
        self.assertIn("adaptNativeHost();", ready)

    def test_is_native_host_checks_flag_and_class(self):
        body = _fn_body(JS, "isNativeHost")
        self.assertIn("window.__dxNativeHost", body)
        self.assertIn('document.documentElement.classList.contains("dx-native")', body)
        self.assertIn('b.classList.contains("native-titlebar")', body)

    def test_detects_shim_body_class_and_dom_boot(self):
        # dx-shell v1 shim puts class "native-titlebar" on <body> at
        # DOMContentLoaded and may never fire pywebviewready; the page must boot
        # itself when it sees any of the three markers, and stay idempotent.
        self.assertIn('window.addEventListener("pywebviewready", initApp);', JS)
        self.assertIn('document.addEventListener("DOMContentLoaded", bootNativeHost)', JS)
        self.assertIn('if (document.readyState === "loading")', JS)
        self.assertIn('window.addEventListener("load", bootNativeHost);', JS)
        boot = _fn_body(JS, "bootNativeHost")
        self.assertIn("adaptNativeHost();", boot)
        self.assertIn("if (!appInited && isNativeHost()) initApp();", boot)
        init = _fn_body(JS, "initApp")
        self.assertIn("if (appInited) return;", init)
        self.assertIn("appInited = true;", init)
        self.assertIn("adaptNativeHost();", init)
        self.assertRegex(JS, r'(?m)^let appInited = false;$')
        self.assertNotIn("window.__dxResolve", JS,
                         "__dxResolve is the shim's internal resolver, not a page API")

    def _ready(self):
        return _fn_body(JS, "initApp")

    def test_css_hides_caption_buttons_keeps_menu(self):
        css = re.sub(r"/\*.*?\*/", "", CSS, flags=re.S)
        rules = re.findall(r"([^{}]+)\{([^{}]*)\}", css)
        native_rules = []
        for sel, body in rules:
            sel_n = re.sub(r"\s+", " ", sel).strip()
            if "html.dx-native" in sel_n or "native-titlebar" in sel_n:
                native_rules.append((sel_n, body))
        self.assertTrue(native_rules, "no native-titlebar rules in style.css")
        # Both markers must work: html.dx-native (old init script / page mirror)
        # and body.native-titlebar (dx-shell v1 shim).
        for prefix in ("html.dx-native ", "body.native-titlebar "):
            hide = [(s, b) for s, b in native_rules if prefix + "#btnMin" in s]
            self.assertEqual(1, len(hide), prefix)
            sel, body = hide[0]
            for btn in ("#btnMin", "#btnMax", "#btnClose"):
                self.assertIn(prefix + btn, sel)
            self.assertRegex(body, r"display\s*:\s*none")
            self.assertNotIn("#btnMenu", sel)
            tb = [(s, b) for s, b in native_rules if prefix + "#tb" in s]
            self.assertTrue(tb, prefix + "#tb rule expected")
            self.assertRegex(tb[0][1], r"cursor\s*:\s*default")
            self.assertNotRegex(tb[0][1], r"display\s*:\s*none")

    def test_css_keeps_old_host_styles(self):
        self.assertRegex(CSS, r"\.hidden\s*\{\s*display\s*:\s*none\s*!important;?\s*\}")
        self.assertIn(".wbtn", CSS)
        self.assertRegex(CSS, r"#tb\b")
        # The native block must not hide the header or the whole window chrome.
        self.assertNotRegex(CSS, r"html\.dx-native\s+#tb[^{]*\{[^}]*display\s*:\s*none")

    def test_bindwindow_skips_forwarding_in_native_mode(self):
        bw = _fn_body(JS, "bindWindow")
        guard = _arrow_body(bw, r"if\s*\(!isNativeHost\(\)\)\s*\{")
        for needle in ('tb.addEventListener("mousedown"', 'call("drag", 2)',
                       'tb.addEventListener("dblclick"', 'call("win", "dbl")',
                       'tb.addEventListener("contextmenu"', 'call("win", "menu")',
                       '$("#btnMin").onclick', 'call("win", "min")',
                       '$("#btnMax").onclick', 'call("win", "max")',
                       '$("#btnClose").onclick', 'call("win", "close")'):
            self.assertIn(needle, guard)
        # Menu button binding lives outside the guard: still works in native mode.
        self.assertIn('$("#btnMenu").onclick', bw)
        self.assertNotIn('$("#btnMenu")', guard)
        self.assertLess(bw.index(guard) + len(guard), bw.index('$("#btnMenu")'))

    def test_setmaxed_safe_when_caption_hidden(self):
        self.assertIn("window.setMaxed = (on) => {", JS)
        body = _arrow_body(JS, r"window\.setMaxed\s*=\s*\(on\)\s*=>\s*\{")
        self.assertIn('const b = $("#btnMax");', body)
        self.assertIn("if (b) {", body)


class BindingTests(unittest.TestCase):
    def _ready(self):
        return _fn_body(JS, "initApp")

    def test_ready_binds_inputs_and_selects(self):
        ready = self._ready()
        for needle in ("bindWindow();", "bindSelects();", "bindInputs();"):
            self.assertIn(needle, ready)

    def test_bindinputs_marks_each_node_once(self):
        body = _fn_body(JS, "bindInputs")
        self.assertIn('$$("input[data-k]")', body)
        self.assertIn("if (e.dataset.bound) continue;", body)
        self.assertIn('e.dataset.bound = "1";', body)
        self.assertLess(body.index('e.dataset.bound = "1";'),
                        body.index('e.addEventListener("change"'))

    def test_bindselects_dedupes(self):
        body = _fn_body(JS, "bindSelects")
        self.assertIn('$$(".sel[data-k]")', body)
        self.assertIn('if (el.dataset.bound === "1") continue;', body)
        self.assertIn('el.dataset.bound = "1";', body)
        self.assertLess(body.index('el.dataset.bound = "1";'),
                        body.index('el.addEventListener("mousedown"'))

    def test_renderpage_binds_every_page(self):
        box = _fn_body(JS, "renderPage")
        self.assertRegex(box, r"bindSelects\(\);\s*bindInputs\(\);\s*\}")
        for page in ("renderPicture", "renderCodec", "renderDevice", "renderBoot",
                     "renderNotify", "renderLook", "renderManual", "renderAbout"):
            self.assertIn(page + "(box, f);", box)
        self.assertLess(box.index('S.page === "about"'), box.index("bindSelects();"))

    def test_showview_does_not_redraw_page(self):
        body = _fn_body(JS, "showView")
        code = _strip_js_comments(body)
        self.assertNotIn("renderPage", code)
        self.assertIn("renderNav();", code)

    def test_render_nav_redraws_once(self):
        body = _fn_body(JS, "renderNav")
        code = _strip_js_comments(body)
        self.assertEqual(1, len(re.findall(r"renderPage\s*\(", code)))
        onclick = _arrow_body(code, r"b\.onclick\s*=\s*\(\)\s*=>\s*\{")
        self.assertNotIn("renderPage", onclick)
        self.assertIn("S.page = k;", onclick)
        self.assertIn("renderNav();", onclick)

    def test_eight_settings_pages(self):
        m = re.search(r"const NAV = \[(.*?)\n\];", JS, re.S)
        self.assertIsNotNone(m, "NAV table not found")
        keys = re.findall(r'\["([a-z]+)",', m.group(1))
        self.assertEqual(["picture", "codec", "device", "boot", "notify",
                          "look", "manual", "about"], keys)


class LogPollingTests(unittest.TestCase):
    def _ready(self):
        return _fn_body(JS, "initApp")

    def test_pump_has_serial_inflight_lock(self):
        self.assertIn("let pumpInFlight = false;", JS)
        body = _fn_body(JS, "pump")
        self.assertLess(body.index("if (pumpInFlight) return;"),
                        body.index("pumpInFlight = true;"))
        self.assertIn("pumpInFlight = true;", body)
        self.assertIn("finally {", body)
        self.assertIn("pumpInFlight = false;", body)
        self.assertLess(body.index("pumpInFlight = true;"),
                        body.index('await call("snapshot")'))
        self.assertLess(body.index("finally {"),
                        body.index("pumpInFlight = false;"))
        self.assertIn('await call("logs", S.seq)', body)
        ready = self._ready()
        self.assertIn("pump();", ready)
        self.assertIn("setInterval(pump, 400);", ready)

    def test_clear_log_keeps_seq_and_clears_cache(self):
        ready = self._ready()
        block = _arrow_body(ready, r'if\s*\(a === "clearLog"\)\s*\{')
        self.assertIn('body.innerHTML = "";', block)
        self.assertIn("S.logCache = [];", block)
        self.assertNotIn("S.seq", _strip_js_comments(block))
        code = _strip_js_comments(JS)
        self.assertNotIn("S.seq = 0", code)
        self.assertNotIn("S.seq=0", code)
        self.assertIn("seq: 0", code)

    def test_save_log_awaits_result_and_toasts(self):
        ready = self._ready()
        block = _arrow_body(ready, r'if\s*\(a === "saveLog"\)\s*\{')
        self.assertIn('await call("act", "saveLog")', block)
        self.assertIn("b.disabled = true;", block)
        self.assertIn("b.disabled = false;", block)
        self.assertIn("saveLogReport(r)", block)
        self.assertIn('if (saved.ok) toast(', block)
        self.assertIn('"日志已保存：" + saved.path', block)
        self.assertIn('else toast("保存日志失败"', block)

    def test_save_log_report_helper_text(self):
        body = _fn_body(JS, "saveLogReport")
        self.assertIn('typeof r === "string"', body)
        self.assertIn('r && typeof r === "object"', body)
        self.assertIn('r.path || r.file || ""', body)
        self.assertIn('r.error || r.message || r.code || ""', body)
        self.assertIn("r.ok === true", body)
        self.assertIn("r.ok === undefined && !!path", body)

    @unittest.skipUnless(NODE, NODE_SKIP)
    def test_save_log_report_semantics_node(self):
        out = _run_node_harness()
        self.assertIn("NODE_SEMANTICS_OK", out)


class TermsTests(unittest.TestCase):
    def test_terms_state_fails_closed(self):
        body = _fn_body(JS, "termsState")
        self.assertIn('if (!snap || snap.error) return "unavailable";', body)
        self.assertIn('if (typeof snap.terms !== "boolean") return "unavailable";', body)
        self.assertIn('return snap.terms ? "pending" : "accepted";', body)

    def test_ask_terms_retries_then_blocks(self):
        body = _fn_body(JS, "askTermsIfNeeded")
        self.assertEqual(2, len(re.findall(r'await call\("snapshot"\)', body)))
        self.assertIn("if (st === \"unavailable\") {", body)
        self.assertIn("showTermsBlocked(", body)
        self.assertIn('if (st === "accepted") return;', body)
        self.assertIn('await call("act", "privacy")', body)
        ready = _fn_body(JS, "initApp")
        self.assertIn("askTermsIfNeeded().catch(() => { showTermsBlocked(", ready)
        blocked = _fn_body(JS, "showTermsBlocked")
        self.assertIn("askTermsIfNeeded()", blocked)
        self.assertIn('"重试"', blocked)

    def test_accept_terms_requires_true(self):
        body = _fn_body(JS, "showTermsModal")
        yes = _arrow_body(body, r"yes\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{")
        code = _strip_js_comments(yes)
        self.assertEqual(1, code.count("wrap.remove()"),
                         "only the success branch may dismiss the terms")
        ok_block = _arrow_body(code, r"if\s*\(r === true\)\s*\{")
        self.assertIn("wrap.remove();", ok_block)
        self.assertIn("termsWrap = null;", ok_block)
        ok_start = code.index("{", code.index("if (r === true)"))
        fail_part = code[ok_start + len(ok_block):]
        self.assertIn("yes.disabled = false;", fail_part)
        self.assertIn("no.disabled = false;", fail_part)
        self.assertIn("err.textContent = r === false", fail_part)
        self.assertIn('err.classList.remove("hidden");', fail_part)
        self.assertNotIn("wrap.remove()", fail_part)
        self.assertIn('await call("act", "acceptTerms")', code)

    def test_terms_modal_cannot_be_dismissed_by_backdrop(self):
        for fn in ("showTermsModal", "showTermsBlocked"):
            body = _fn_body(JS, fn)
            m = re.search(r"wrap\.onmousedown\s*=\s*\(e\)\s*=>\s*\{", body)
            self.assertIsNotNone(m, fn + " backdrop handler missing")
            block = _block(body, m.end() - 1)
            self.assertIn("e.preventDefault()", block)
            self.assertNotIn("remove", block)
            self.assertNotIn("call(", block)

    @unittest.skipUnless(NODE, NODE_SKIP)
    def test_terms_state_semantics_node(self):
        out = _run_node_harness()
        self.assertIn("NODE_SEMANTICS_OK", out)


class AskCloseTests(unittest.TestCase):
    def test_timeout_constant_and_default_tray(self):
        self.assertRegex(JS, r"const ASK_CLOSE_TIMEOUT_MS = 15000;")
        body = _fn_body(JS, "askClose")
        self.assertIn('setTimeout(() => finish("tray", false), ASK_CLOSE_TIMEOUT_MS);', body)

    def test_singleton_focuses_existing_card(self):
        self.assertIn("let askCloseState = null;", JS)
        body = _fn_body(JS, "askClose")
        guard = _arrow_body(body, r"if\s*\(askCloseState && askCloseState\.wrap && askCloseState\.wrap\.isConnected\)\s*\{")
        self.assertIn(".focus()", guard)
        self.assertIn("return;", guard)
        self.assertIn('document.body.appendChild(wrap);', body)
        self.assertLess(body.index(guard) + len(guard), body.index('document.body.appendChild(wrap);'))
        self.assertIn("if (askCloseState && askCloseState.wrap === wrap) askCloseState = null;", body)

    def test_cancel_and_backdrop_only_close_card(self):
        body = _fn_body(JS, "askClose")
        self.assertIn('cancel.onclick = () => finish("cancel", false);', body)
        self.assertIn("wrap.onmousedown = (e) => { if (e.target === wrap) finish(\"cancel\", false); };", body)
        self.assertIn('if (how === "cancel") return;', body)
        self.assertLess(body.index('if (how === "cancel") return;'),
                        body.index('call("act", "set"'))
        cancel_idx = body.index("const finish =")
        finish_block = _arrow_body(body[cancel_idx:], r"const finish = \(how, fromUser\) => \{")
        cancel_at = finish_block.index('if (how === "cancel") return;')
        self.assertNotIn("call(", finish_block[:cancel_at])

    def test_old_protocol_calls_preserved(self):
        body = _fn_body(JS, "askClose")
        self.assertIn('call("act", "set", { field: "closeAction", value: how === "quit" ? "quit" : "tray" })', body)
        self.assertIn('if (how === "quit") call("act", "quit");', body)
        self.assertIn('else call("win", "tray");', body)
        self.assertIn("if (fromUser && cb.checked)", body)
        self.assertIn("window.__dxAskClose = window.askClose;", JS)
        bw = _fn_body(JS, "bindWindow")
        self.assertRegex(bw, r'const r = await call\("win", "close"\);\s*if \(r === "ask"\) askClose\(\);')

    def test_no_unbounded_focus_on_creation(self):
        body = _fn_body(JS, "askClose")
        self.assertRegex(body, r"quit\.onclick = \(\) => finish\(\"quit\", true\);")
        self.assertIn("if (quit.focus) quit.focus();", body)


class UpdateTests(unittest.TestCase):
    def test_manual_check_reports_false_and_null(self):
        about = _fn_body(JS, "renderAbout")
        m = re.search(r"chkOne\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{", about)
        self.assertIsNotNone(m)
        block = _block(about, m.end() - 1)
        self.assertIn('await call("act", "checkUpdate")', block)
        self.assertIn("chkOne.disabled = true;", block)
        self.assertIn("chkOne.disabled = false;", block)
        self.assertIn("if (r === true)", block)
        self.assertIn("r === false", block)
        self.assertIn("toast(", block)
        self.assertIn("RELEASES_URL", block)
        self.assertIn("正在检查更新", block)

    def test_pump_upd_error_reenables_and_shows_retry(self):
        body = _fn_body(JS, "pumpUpd")
        self.assertIn('const state = (u && u.state) || "";', body)
        self.assertIn('const err = state === "error";', body)
        self.assertIn('n.classList.toggle("err", err)', body)
        self.assertIn('const retry = updModal.querySelector(\'[data-role="retry"]\');', body)
        self.assertIn('const busy = state === "downloading" || state === "installing" || state === "quitting";', body)
        self.assertIn('const pending = updModal.dataset.installPending === "1";', body)
        err_block = _arrow_body(body, r"if\s*\(err\)\s*\{")
        self.assertIn("if (pending) {", err_block)
        self.assertIn("acts.forEach((b) => { b.disabled = false; b.classList.remove(\"hidden\"); });", err_block)
        self.assertIn("if (retry) retry.classList.remove(\"hidden\");", err_block)
        self.assertNotIn('state !== "downloading"', body)
        self.assertIn("if (n) n.classList.toggle(\"err\", err);", body)

    def test_offer_update_has_retry_and_download_page(self):
        body = _fn_body(JS, "offerUpdate")
        self.assertIn("const dlUrl = (u.setup || {}).url || \"\";", body)
        self.assertIn("const pageUrl = u.url || dlUrl || RELEASES_URL;", body)
        self.assertIn('const retry = el("button", "btn ghost hidden", "重试");', body)
        self.assertIn('retry.dataset.role = "retry";', body)
        self.assertIn('"打开下载页"', body)
        self.assertIn('go.dataset.role = "site";', body)
        self.assertIn('dl.dataset.role = "install";', body)
        self.assertIn("retry.onclick = () => start(retry);", body)
        self.assertIn("if (dl) dl.onclick = () => start(dl);", body)

    def test_install_refusal_restores_buttons_and_explains(self):
        body = _fn_body(JS, "offerUpdate")
        start = _arrow_body(body, r"const start = async \(btn\) => \{")
        self.assertIn("wrap.dataset.installPending = \"1\";", start)
        self.assertIn("retry.classList.add(\"hidden\");", start)
        self.assertIn('try { r = await call("act", "installUpdate"); } catch (e) { r = false; }', start)
        ok_at = start.index("if (r === true) return;")
        self.assertLess(start.index("await call(\"act\", \"installUpdate\")"), ok_at)
        fail = start[ok_at:]
        self.assertIn('wrap.dataset.installPending = "";', fail)
        self.assertIn("btn.disabled = false;", fail)
        self.assertIn("later.disabled = false;", fail)
        self.assertIn('retry.classList.remove("hidden");', fail)
        self.assertIn("retry.disabled = false;", fail)
        self.assertIn('note.classList.add("err");', fail)
        self.assertIn("pageUrl", fail)
        self.assertIn("toast(", fail)

    def test_upd_progress_error_text(self):
        body = _fn_body(JS, "updProgress")
        self.assertIn("没有装成：", body)
        self.assertIn('u.state === "error"', body)

    @unittest.skipUnless(NODE, NODE_SKIP)
    def test_upd_progress_semantics_node(self):
        out = _run_node_harness()
        self.assertIn("NODE_SEMANTICS_OK", out)


class ResetSettingsTests(unittest.TestCase):
    def test_reset_button_uses_in_page_modal(self):
        about = _fn_body(JS, "renderAbout")
        self.assertIn("reset.onclick = () => confirmResetSettings();", about)
        self.assertNotIn("resetSettings", _strip_js_comments(about))
        body = _fn_body(JS, "confirmResetSettings")
        self.assertIn('const wrap = el("div", "modal");', body)
        self.assertIn('el("div", "ttl", "重置设置")', body)

    def test_cancel_sends_no_act(self):
        body = _fn_body(JS, "confirmResetSettings")
        code = _strip_js_comments(body)
        self.assertEqual(1, len(re.findall(r"\bcall\(", code)),
                         "confirmResetSettings may only call act once")
        self.assertIn('cancel.onclick = () => wrap.remove();', code)
        cancel_line = [l for l in code.splitlines() if "cancel.onclick" in l][0]
        self.assertNotIn("call(", cancel_line)
        self.assertIn("wrap.onmousedown = (e) => { if (e.target === wrap) wrap.remove(); };", code)
        m = re.search(r"wrap\.onmousedown\s*=\s*\(e\)\s*=>\s*\{", code)
        self.assertIsNotNone(m)
        self.assertNotIn("call(", _block(code, m.end() - 1))

    def test_confirm_checks_bool_and_handles_failure(self):
        body = _fn_body(JS, "confirmResetSettings")
        code = _strip_js_comments(body)
        self.assertIn('await call("act", "resetSettings")', code)
        ok = _arrow_body(code, r"ok\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{")
        ok_block = _arrow_body(ok, r"if\s*\(r === true\)\s*\{")
        self.assertIn("wrap.remove();", ok_block)
        self.assertIn('toast("设置已重置。");', ok_block)
        self.assertIn("await refreshAfterReset();", ok_block)
        block_start = ok.index("{", ok.index("if (r === true)"))
        fail = ok[block_start + len(ok_block):]
        self.assertIn("ok.disabled = false;", fail)
        self.assertIn("cancel.disabled = false;", fail)
        self.assertIn("err.textContent = r === false", fail)
        self.assertIn('err.classList.remove("hidden");', fail)
        self.assertIn("重置失败：", fail)

    def test_reset_success_refreshes_from_snapshot(self):
        body = _fn_body(JS, "refreshAfterReset")
        self.assertIn('await call("snapshot")', body)
        self.assertIn("S.snap = snap;", body)
        self.assertIn("renderMain(snap);", body)
        self.assertIn('if (S.view === "settings") renderNav();', body)
        self.assertNotIn("resetSettings", _strip_js_comments(body))
        self.assertNotIn('call("act", "set"', body)
        self.assertIn("offerUpdate(snap.update);", body)
        self.assertIn("offerAsk(snap.ask);", body)
        self.assertIn("pumpUpd(snap);", body)

    def test_theme_sync_still_uses_act_set(self):
        look = _fn_body(JS, "renderLook")
        self.assertIn('applySet("theme", x)', look)
        apply = _fn_body(JS, "applySet")
        self.assertIn('const r = await call("act", "set", { field, value });', apply)
        self.assertIn("await pump();", apply)
        self.assertIn('if (S.view === "settings") renderNav();', apply)
        self.assertIn("return r;", apply)


class ErrorEnvelopeTests(unittest.TestCase):
    """dx-shell v1 answers an unimplemented act with an envelope object
    {ok:false, code:"E_UNIMPLEMENTED", unimplemented:true, message} instead of
    false.  Nothing may read such an object as success."""

    def test_fail_reason_helper(self):
        body = _fn_body(JS, "failReason")
        self.assertIn('r.unimplemented || r.code === "E_UNIMPLEMENTED"', body)
        self.assertIn('String(r.message || r.error || "")', body)
        self.assertIn("当前宿主不支持这项功能", body)
        self.assertIn('"宿主返回错误 " + r.code', body)
        self.assertIn('return fallback || "宿主没有接受请求";', body)

    def test_apply_set_reports_rejected_write(self):
        body = _fn_body(JS, "applySet")
        self.assertIn('r && typeof r === "object" && r.ok === false', body)
        self.assertIn('toast("没能保存设置：" + failReason(r, "宿主拒绝了修改") + "。");', body)

    def test_check_update_handles_error_envelope(self):
        about = _fn_body(JS, "renderAbout")
        m = re.search(r"chkOne\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{", about)
        self.assertIsNotNone(m)
        block = _block(about, m.end() - 1)
        self.assertIn('if (r === true) {', block)
        self.assertIn('if (r && typeof r === "object") {', block)
        self.assertIn("failReason(r)", block)
        self.assertIn("RELEASES_URL", block)

    def test_terms_failure_uses_host_reason(self):
        body = _fn_body(JS, "showTermsModal")
        yes = _arrow_body(body, r"yes\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{")
        code = _strip_js_comments(yes)
        self.assertIn("if (r === true)", code)
        self.assertNotRegex(code, r"if\s*\(\s*r\s*\)")
        fail_start = code.index("err.textContent = r === false")
        fail = code[fail_start:]
        self.assertIn("failReason(r)", fail)
        self.assertNotIn("wrap.remove()", fail)

    def test_install_failure_uses_host_reason(self):
        body = _fn_body(JS, "offerUpdate")
        start = _arrow_body(body, r"const start = async \(btn\) => \{")
        ok_at = start.index("if (r === true) return;")
        fail = start[ok_at:]
        self.assertIn("failReason(r,", fail)
        self.assertIn("retry", fail)
        self.assertIn("pageUrl", fail)

    def test_reset_failure_uses_host_reason(self):
        body = _fn_body(JS, "confirmResetSettings")
        code = _strip_js_comments(body)
        ok = _arrow_body(code, r"ok\.onclick\s*=\s*async\s*\(\)\s*=>\s*\{")
        self.assertIn("if (r === true)", ok)
        fail_start = ok.index("err.textContent = r === false")
        self.assertIn("failReason(r)", ok[fail_start:])

    def test_save_log_report_surfaces_code(self):
        body = _fn_body(JS, "saveLogReport")
        self.assertIn("r.error || r.message || r.code ||", body)

    @unittest.skipUnless(NODE, NODE_SKIP)
    def test_error_envelope_semantics_node(self):
        out = _run_node_harness()
        self.assertIn("NODE_SEMANTICS_OK", out)


class LegacyProtocolTests(unittest.TestCase):
    def setUp(self):
        self.code = _strip_js_comments(JS)

    def test_call_wrapper_contract(self):
        body = _fn_body(JS, "call")
        self.assertIn("const a = api();", body)
        self.assertIn("if (!a) return null;", body)
        self.assertIn("return await a[name](...args);", body)
        self.assertIn("catch (e)", body)
        self.assertIn("return null;", body)
        api_body = _fn_body(JS, "api")
        self.assertIn("window.pywebview && window.pywebview.api", api_body)

    def test_bridge_methods_still_used(self):
        methods = set(re.findall(r'call\(\s*"([A-Za-z_]+)"', self.code))
        for name in ("snapshot", "logs", "act", "win", "drag"):
            self.assertIn(name, methods)
        self.assertIn('call("logs", S.seq)', self.code)
        self.assertIn('call("drag", 2)', self.code)

    def test_act_names_still_used(self):
        acts = set(re.findall(r'call\(\s*"act"\s*,\s*"([A-Za-z_]+)"', self.code))
        for name in ("set", "start", "stop", "quit", "privacy", "acceptTerms",
                     "checkUpdate", "installUpdate", "saveLog", "resetSettings",
                     "answer", "open_url", "openDir", "doc"):
            self.assertIn(name, acts)

    def test_win_actions_still_used(self):
        wins = set(re.findall(r'call\(\s*"win"\s*,\s*"([a-z]+)"', self.code))
        for name in ("min", "max", "close", "dbl", "menu", "tray"):
            self.assertIn(name, wins)

    def test_host_entry_points_exist(self):
        self.assertIn("function askClose()", JS)
        self.assertIn("window.__dxAskClose = window.askClose;", JS)
        self.assertIn('window.addEventListener("pywebviewready"', JS)
        self.assertIn("window.setMaxed = (on) => {", JS)
        self.assertIn('const r = await call("win", "close");', JS)


class BridgeContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not os.path.isfile(BRIDGE_PATH):
            raise unittest.SkipTest("host/webui/bridge.py not present in this checkout")
        cls.bridge = _read(BRIDGE_PATH)

    def test_act_dispatch_kept(self):
        patterns = {
            "resetSettings": r'if name == "resetSettings":\s*\n\s*self\._reset_settings\(\)\s*\n\s*return True',
            "saveLog": r'if name == "saveLog":\s*\n\s*return c\.save_log\(\)',
            "checkUpdate": r'if name == "checkUpdate":\s*\n\s*return c\.check_update\(\)',
            "installUpdate": r'if name == "installUpdate":\s*\n\s*return c\.install_update\(\)',
            "acceptTerms": r'if name == "acceptTerms":\s*\n\s*return c\.accept_terms\(\)',
            "theme_sync": r'if payload\.get\("field"\) == "theme":\s*\n\s*self\.theme_frame\(\)',
        }
        for name, pat in patterns.items():
            self.assertRegex(self.bridge, pat, "bridge act() contract changed: " + name)

    def test_top_level_methods_kept(self):
        for needle in ("def snapshot(self):", "def logs(self, seq=0):",
                       "def drag(self, hit):", "def win(self, action):"):
            self.assertIn(needle, self.bridge)

    def test_old_host_close_uses_ask_close(self):
        self.assertIn('evaluate_js("window.askClose && window.askClose()")', self.bridge)

    def test_old_host_reset_keeps_native_confirmation(self):
        # The page now confirms in its own modal and then calls act("resetSettings").
        # The old bridge cannot be changed from the page, so its _reset_settings()
        # still shows pywebview's native confirmation dialog before deleting the
        # settings file: on beta.8 a reset is confirmed twice (in-page, then native).
        # This test documents and pins that compatibility behaviour.
        m = re.search(r"def _reset_settings\(self\):(.*?)(?=\n    def )", self.bridge, re.S)
        self.assertIsNotNone(m)
        body = m.group(1)
        self.assertIn("create_confirmation_dialog(", body)
        self.assertIn("self._core.reset_settings()", body)


class SyntaxTests(unittest.TestCase):
    def test_js_brackets_balanced(self):
        pairs = {")": "(", "]": "[", "}": "{"}
        stack = []
        for idx, c in _js_scan(JS):
            if c in "([{":
                stack.append((c, idx))
            elif c in ")]}":
                self.assertTrue(stack, "stray %r at offset %d" % (c, idx))
                top, _ = stack.pop()
                self.assertEqual(pairs[c], top, "mismatched %r at offset %d" % (c, idx))
        self.assertEqual([], stack, "unclosed brackets: %r" % (stack[:5],))

    @unittest.skipUnless(NODE, NODE_SKIP)
    def test_node_syntax_check(self):
        proc = subprocess.run([NODE, "--check", JS_PATH],
                              capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=60)
        self.assertEqual(0, proc.returncode, proc.stderr or proc.stdout)
        if proc.returncode == 0 and os.environ.get("STAGE7_VERBOSE"):
            print("node --check OK:", proc.stdout.strip())


NODE_HARNESS = r'''
'use strict';
const fs = require('fs');
const assert = require('assert');
const src = fs.readFileSync(process.argv[2], 'utf8');

function blockAt(str, open) {
  let depth = 0;
  let i = open;
  while (i < str.length) {
    const c = str[i];
    if (c === '/' && str[i + 1] === '/') {
      const nl = str.indexOf('\n', i);
      if (nl < 0) break;
      i = nl + 1;
      continue;
    }
    if (c === '/' && str[i + 1] === '*') {
      const end = str.indexOf('*/', i + 2);
      if (end < 0) throw new Error('unterminated comment');
      i = end + 2;
      continue;
    }
    if (c === '"' || c === "'" || c === '`') {
      const q = c;
      i += 1;
      while (i < str.length) {
        if (str[i] === '\\') { i += 2; continue; }
        if (str[i] === q) { i += 1; break; }
        i += 1;
      }
      continue;
    }
    if (c === '{') depth += 1;
    else if (c === '}') {
      depth -= 1;
      if (depth === 0) return str.slice(open, i + 1);
    }
    i += 1;
  }
  throw new Error('unbalanced block at ' + open);
}

function fnSource(name) {
  const re = new RegExp('(?:async\\s+)?function\\s+' + name + '\\s*\\(');
  const m = re.exec(src);
  if (!m) throw new Error('missing function ' + name);
  const open = src.indexOf('{', m.index + m[0].length);
  if (open < 0) throw new Error('missing body for ' + name);
  return src.slice(m.index, open) + blockAt(src, open);
}

function pure(name) {
  return new Function(fnSource(name) + '\nreturn ' + name + ';')();
}

const saveLogReport = pure('saveLogReport');
assert.deepStrictEqual(saveLogReport('C:/logs/a.txt'), { ok: true, path: 'C:/logs/a.txt', error: '' });
assert.deepStrictEqual(saveLogReport(''), { ok: false, path: '', error: '' });
assert.deepStrictEqual(saveLogReport(true), { ok: true, path: '', error: '' });
assert.deepStrictEqual(saveLogReport({ ok: true, path: 'C:/b.txt' }), { ok: true, path: 'C:/b.txt', error: '' });
assert.deepStrictEqual(saveLogReport({ ok: false, error: 'disk full' }), { ok: false, path: '', error: 'disk full' });
assert.deepStrictEqual(saveLogReport({ ok: false, path: 'C:/c.txt', error: 'nope' }), { ok: false, path: 'C:/c.txt', error: 'nope' });
assert.deepStrictEqual(saveLogReport({ path: 'C:/d.txt' }), { ok: true, path: 'C:/d.txt', error: '' });
assert.deepStrictEqual(saveLogReport({ ok: true }), { ok: true, path: '', error: '' });
assert.deepStrictEqual(saveLogReport({ message: 'boom' }), { ok: false, path: '', error: 'boom' });
assert.deepStrictEqual(saveLogReport({ ok: false, code: 'E_X' }), { ok: false, path: '', error: 'E_X' });
assert.deepStrictEqual(saveLogReport({ ok: false, code: 'E_UNIMPLEMENTED' }), { ok: false, path: '', error: 'E_UNIMPLEMENTED' });
assert.strictEqual(saveLogReport(null).ok, false);
assert.strictEqual(saveLogReport(undefined).ok, false);
assert.strictEqual(saveLogReport(false).ok, false);

const termsState = pure('termsState');
assert.strictEqual(termsState({ terms: true }), 'pending');
assert.strictEqual(termsState({ terms: false }), 'accepted');
assert.strictEqual(termsState({}), 'unavailable');
assert.strictEqual(termsState(null), 'unavailable');
assert.strictEqual(termsState(undefined), 'unavailable');
assert.strictEqual(termsState({ terms: 'yes' }), 'unavailable');
assert.strictEqual(termsState({ terms: 0 }), 'unavailable');
assert.strictEqual(termsState({ error: 'x', terms: false }), 'unavailable');

const failReason = pure('failReason');
assert.ok(failReason({ ok: false, code: 'E_UNIMPLEMENTED', unimplemented: true, message: 'not here' }).indexOf('不支持') >= 0);
assert.ok(failReason({ ok: false, code: 'E_UNIMPLEMENTED' }).indexOf('不支持') >= 0);
assert.ok(failReason({ ok: false, code: 'E_BUSY', message: 'busy now' }).indexOf('busy now') >= 0);
assert.ok(failReason({ ok: false, code: 'E_WEIRD' }).indexOf('E_WEIRD') >= 0);
assert.strictEqual(failReason(false, 'fallback text'), 'fallback text');
assert.strictEqual(failReason(null), '宿主没有接受请求');
assert.strictEqual(failReason({ ok: false }), '宿主没有接受请求');

const updProgress = pure('updProgress');
assert.strictEqual(updProgress(null), '');
assert.strictEqual(updProgress({ state: 'idle' }), '');
const dl = updProgress({ state: 'downloading', done: 1048576, total: 2097152 });
assert.ok(dl.indexOf('1.0') >= 0, dl);
assert.ok(dl.indexOf('2.0') >= 0, dl);
assert.ok(dl.indexOf('50%') >= 0, dl);
assert.ok(updProgress({ state: 'installing' }).length > 0);
assert.ok(updProgress({ state: 'error', error: 'boom' }).indexOf('boom') >= 0);
assert.ok(updProgress({ state: 'error' }).indexOf('未知原因') >= 0);

function host(flag, hasClass, hasBodyClass) {
  const classes = new Set(hasClass ? ['dx-native'] : []);
  const bodyClasses = new Set(hasBodyClass ? ['native-titlebar'] : []);
  globalThis.window = flag === undefined ? {} : { __dxNativeHost: flag };
  globalThis.document = {
    documentElement: { classList: { add: (c) => classes.add(c), contains: (c) => classes.has(c) } },
    body: { classList: { add: (c) => bodyClasses.add(c), contains: (c) => bodyClasses.has(c) } },
  };
  const factory = new Function(fnSource('isNativeHost') + '\n' + fnSource('adaptNativeHost')
    + '\nreturn { isNativeHost: isNativeHost, adaptNativeHost: adaptNativeHost };');
  return { f: factory(), classes, bodyClasses };
}

const h1 = host(true, false);
h1.f.adaptNativeHost();
assert.ok(h1.classes.has('dx-native'), 'adaptNativeHost must add dx-native when __dxNativeHost is set');
assert.ok(h1.bodyClasses.has('native-titlebar'), 'adaptNativeHost must mirror native-titlebar to body');
assert.strictEqual(h1.f.isNativeHost(), true);

const h2 = host(undefined, false);
h2.f.adaptNativeHost();
assert.strictEqual(h2.classes.has('dx-native'), false);
assert.strictEqual(h2.bodyClasses.has('native-titlebar'), false);
assert.strictEqual(h2.f.isNativeHost(), false);

const h3 = host(undefined, true);
assert.strictEqual(h3.f.isNativeHost(), true);

const h4 = host(undefined, false, true);
assert.strictEqual(h4.f.isNativeHost(), true, 'body.native-titlebar alone marks a native host');
h4.f.adaptNativeHost();
assert.ok(h4.classes.has('dx-native'), 'shim body class is mirrored to html');
assert.ok(h4.bodyClasses.has('native-titlebar'));

process.stdout.write('NODE_SEMANTICS_OK');
'''


def _run_node_harness():
    if not NODE:
        raise unittest.SkipTest(NODE_SKIP)
    with tempfile.TemporaryDirectory() as td:
        harness = os.path.join(td, "stage7_harness.js")
        with open(harness, "w", encoding="utf-8") as f:
            f.write(NODE_HARNESS)
        proc = subprocess.run([NODE, harness, JS_PATH],
                              capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=60, cwd=ROOT)
    if proc.returncode != 0:
        raise AssertionError("node helper harness failed:\n" + (proc.stderr or proc.stdout))
    return proc.stdout


if __name__ == "__main__":
    unittest.main(verbosity=2)
