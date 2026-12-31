/* The page half of the shell: draw what Python says, ask Python to act.
   No framework -- the whole UI is a handful of sections and one popup, and a
   local WebView2 answers in under a millisecond. */
const $ = (s) => document.querySelector(s);
const $$ = (s) => Array.from(document.querySelectorAll(s));
function pref(key, fallback) {
  try { const v = localStorage.getItem(key); return v == null ? fallback : v; } catch (e) { return fallback; }
}
function savePref(key, value) { try { localStorage.setItem(key, value); } catch (e) {} }
let S = {
  snap: null, seq: 0, page: "picture", view: "main", pop: null, maxed: false, logCache: [],
  link: pref("dx.link", "usb"), deviceId: pref("dx.device", ""),
  // Requests in flight and what the visitor is doing right now.  None of it is
  // device state: the snapshot decides what is connected, paired or listed.
  linkBusy: false, linkPending: null, devBusy: false, wifi: null, ports: null,
};
const RELEASES_URL = "https://github.com/Blank2007/DroidExtend/releases";

/* The Rust GUI host draws a real Windows title bar.  Three markers say so and
   any one is enough: __dxNativeHost set by the old init script, html.dx-native
   added by this file, and body.native-titlebar added by the dx-shell shim on
   DOMContentLoaded.  Mirror the marker onto <html> and <body> so the stylesheet
   can key on either, and use the same test in bindWindow() so the header does
   not also try to imitate the caption (that would drag / maximise / open the
   menu twice). */
function isNativeHost() {
  const b = document.body;
  return !!(window.__dxNativeHost
    || document.documentElement.classList.contains("dx-native")
    || (b && b.classList.contains("native-titlebar")));
}
function adaptNativeHost() {
  if (!isNativeHost()) return;
  document.documentElement.classList.add("dx-native");
  const b = document.body;
  if (b) b.classList.add("native-titlebar");
}
adaptNativeHost();

function api() { return (window.pywebview && window.pywebview.api) || null; }
async function call(name, ...args) {
  const a = api();
  if (!a) return null;
  try { return await a[name](...args); } catch (e) { console.error(name, e); return null; }
}

/* The dx-shell v1 host answers an act it does not implement with an error
   envelope instead of false: {ok:false, code:"E_UNIMPLEMENTED", unimplemented:true,
   message}.  Never read such an object as success; turn it into words a person
   can act on.  false/null keep the caller's own wording. */
function failReason(r, fallback) {
  if (r && typeof r === "object") {
    const msg = String(r.message || r.error || "");
    if (r.unimplemented || r.code === "E_UNIMPLEMENTED") {
      return "当前宿主不支持这项功能" + (msg ? "（" + msg + "）" : "");
    }
    if (msg) return msg;
    if (r.code) return "宿主返回错误 " + r.code;
  }
  return fallback || "宿主没有接受请求";
}

/* The window is a real window now: Python tells the page when the system
   maximized or restored it, so the button icon and the layout follow along. */
const ICO_MAX = '<svg class="ico" viewBox="0 0 10 10" aria-hidden="true">' +
  '<rect x="1.6" y="1.6" width="6.8" height="6.8" rx="1.2"/></svg>';
const ICO_RESTORE = '<svg class="ico" viewBox="0 0 10 10" aria-hidden="true">' +
  '<rect x="1.6" y="3.5" width="4.9" height="4.9" rx="1"/>' +
  '<path d="M3.5 3.5V1.6h4.9v4.9"/></svg>';
window.setMaxed = (on) => {
  S.maxed = !!on;
  document.body.classList.toggle("maxed", S.maxed);
  const b = $("#btnMax");
  if (b) {
    b.setAttribute("aria-label", S.maxed ? "还原" : "最大化");
    b.setAttribute("data-tip", S.maxed ? "还原" : "最大化");
    b.innerHTML = S.maxed ? ICO_RESTORE : ICO_MAX;
  }
};

/* One place that writes a setting. The page then redraws itself from the
   answer, so the control the visitor just touched shows the new value and the
   rows that depend on it -- custom size, custom position -- appear or go. */
async function applySet(field, value) {
  const r = await call("act", "set", { field, value });
  await pump();
  if (S.view === "settings") renderNav();
  if (r === false || (r && typeof r === "object" && r.ok === false)) {
    toast("没能保存设置：" + failReason(r, "宿主拒绝了修改") + "。");
  }
  return r;
}

/* ------------------------------------------------------------------ drawing */
function setText(id, v) { const e = document.getElementById(id); if (e) e.textContent = v; }
function setDot(s) {
  const d = $("#dot");
  // Two colours only: the Engine link is the truth -- connected is normal
  // (green), anything else (starting, reconnecting, disconnected, incompatible)
  // is abnormal (red).  The snapshot's own `dot` is a fallback.
  const st = s && s.engine && s.engine.state;
  const normal = st ? st === "connected" : (s && s.dot === "green");
  d.className = "dot" + (normal ? " green" : " red");
  d.title = (s && s.statText) || "";
}
function renderMain(s) {
  syncSnapState(s);
  setText("ver", "v" + (s.version || ""));
  setText("stat", s.statText || "");
  // Wireless reconnect grace: the phone's connection dropped and the engine
  // keeps the session (and the virtual display) alive for a short while,
  // waiting for the phone to come back. The banner is only shown then and
  // reads the engine's statText ("…（剩余 N 秒）"); 「停止」 stays enabled.
  const rb = $("#reconnectBanner");
  if (rb) rb.classList.toggle("hidden", !s.reconnecting);
  renderLinkMain();
  setText("dev", devText(s));
  const note = $("#note");
  note.textContent = s.note || "";
  note.style.display = s.note ? "" : "none";
  setDot(s);
  const m = s.metrics || {};
  setText("mCap", m.cap === "-" ? "—" : m.cap);
  setText("mSend", m.send === "-" ? "—" : m.send);
  setText("mPhone", m.phone === "-" ? "—" : m.phone);
  setText("mLat", m.lat === "-" ? "—" : m.lat);
  setText("dispPath", s.display || "虚拟显示器 —");
  setText("gpuName", s.gpu || "采集显卡 —");
  setText("summary", "当前配置：" + (s.summary || ""));
  const f = s.form || {};
  $("#selRes").querySelector("b").textContent = f.res || "—";
  $("#selHz").querySelector("b").textContent = (f.hz || "") + " Hz";
  $("#selFps").querySelector("b").textContent = (f.fps || "") + " fps";
  $("#selBr").querySelector("b").textContent = f.bitrate || "—";
  $("#customRow").classList.toggle("hidden", !f.custom);
  if (f.custom) {
    if (document.activeElement !== $("#inpW")) $("#inpW").value = f.w;
    if (document.activeElement !== $("#inpH")) $("#inpH").value = f.h;
  }
  const running = !!s.streaming;
  const busy = !!s.busy;
  $("#btnStart").disabled = running || busy;
  // "connecting" (USB) and "waiting" (wireless: listening until the phone
  // proves it has the pairing token) can both be cancelled with Stop.
  const working = s.stat === "connecting" || s.stat === "waiting";
  $("#btnStop").disabled = !running && !working;
  document.body.classList.toggle("light", (f.theme === "light") ||
    (f.theme === "auto" && window.matchMedia("(prefers-color-scheme: light)").matches));
  // An open wireless popup follows the snapshot (pairing finished, the phone
  // came online, the address changed) without being reopened.
  maybeRefreshWifiPop();
}

/* --------------------------------------------------------------------- log */
function addLogs(lines) {
  const body = $("#logBody");
  if (!body || !lines || !lines.length) return;
  const atBottom = body.scrollHeight - body.scrollTop - body.clientHeight < 30;
  const frag = document.createDocumentFragment();
  for (const l of lines) {
    const d = document.createElement("div");
    d.className = "ln";
    const t = document.createElement("span");
    t.className = "t";
    t.textContent = l.t;
    d.appendChild(t);
    const m = document.createElement("span");
    m.className = l.tag || "";
    m.textContent = l.m;
    d.appendChild(m);
    frag.appendChild(d);
  }
  body.appendChild(frag);
  while (body.childElementCount > 800) body.removeChild(body.firstChild);
  if (S.logCache) {
    S.logCache.push(...lines);
    if (S.logCache.length > 800) S.logCache.splice(0, S.logCache.length - 800);
  }
  if (atBottom) body.scrollTop = body.scrollHeight;
}

/* One poll at a time.  The 400 ms interval and the immediate pump() after a
   setting change used to overlap, and two logs(seq) answers arriving out of
   order skipped lines or replayed them.  The lock is released in finally so a
   failed round-trip can never wedge the loop.

   pump() is awaitable and coalesces a request made while a poll is running
   into one follow-up pass.  applySet() awaits it before redrawing the page
   from S.snap: returning immediately while the old poll was still in flight
   left S.snap at the pre-click state, so the page redrew the control with
   its old value while the host had already saved the new one. */
let pumpInFlight = null;
let pumpAgain = false;
async function pumpOnce() {
  const snap = await call("snapshot");
  if (snap && !snap.error) { S.snap = snap; renderMain(snap); offerUpdate(snap.update); offerAsk(snap.ask); pumpUpd(snap); pumpAnn(snap); }
  if (S.snap) {
    const lines = await call("logs", S.seq);
    if (lines && lines.length) {
      S.seq = lines[lines.length - 1].n;
      addLogs(lines);
    }
  }
}
async function pump() {
  if (pumpInFlight) { pumpAgain = true; return pumpInFlight; }
  pumpInFlight = (async () => {
    try {
      do {
        pumpAgain = false;
        try { await pumpOnce(); } catch (e) { console.error("pump", e); }
      } while (pumpAgain);
    } finally {
      pumpInFlight = null;
    }
  })();
  return pumpInFlight;
}

/* ------------------------------------------------------------------ popups */
/* The device-code chevron flips while its list is the one on screen. */
function syncDevChevron() {
  const c = $("#devChev");
  if (c) c.classList.toggle("open", !!S.pop && S.pop.id === "devPick");
}
function closePop() {
  $("#pop").classList.add("hidden");
  S.pop = null;
  syncDevChevron();
  // Dismissing the wireless popup while a pairing code is pending releases
  // the pairing session on the phone as well (best effort, fire and forget).
  const st = S.wifi;
  if (st && st.pairId && st.pairStage === "code" && !st.pairing) {
    const id = st.pairId;
    st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = "";
    actCall("wirelessPairCancel", { device_id: id.replace(/^wifi:/, "") });
  }
}
function openPop(anchor, items, onPick) {
  const pop = $("#pop");
  pop.className = "pop";
  pop.innerHTML = "";
  for (const it of items) {
    const d = document.createElement("div");
    d.className = "pi" + (it.on ? " on" : "");
    d.textContent = it.label;
    d.onclick = () => { closePop(); onPick(it.value); };
    pop.appendChild(d);
  }
  pop.classList.remove("hidden");
  const r = anchor.getBoundingClientRect();
  pop.style.left = Math.round(r.left) + "px";
  pop.style.top = Math.round(r.bottom + 4) + "px";
  pop.style.minWidth = Math.round(r.width) + "px";
  S.pop = anchor;
  syncDevChevron();
}
const LISTS = {
  res: (f) => f.resList, hz: (f) => f.hzList, fps: (f) => f.fpsList,
  bitrate: (f) => f.bitrateList, quality: (f) => f.qualityList,
  preset: (f) => f.presetList, encoder: (f) => f.encList,
  backend: (f) => f.backendList, captureGpu: (f) => f.gpuList,
  position: (f) => f.positionList,
  rc: (f) => f.rcList, vddOffMode: (f) => f.vddOffModeList,
  autoStreamWait: () => WAIT_CHOICES.map((v) => ({ v: v, zh: waitLabel(v) })),
};
const WAIT_CHOICES = [0, 30, 60, 120, 300];
function waitLabel(v) { return v === 0 ? "一直等" : ("等 " + v + " 秒"); }
function itemLabel(x) {
  if (x && typeof x === "object") return x.zh || x.label || x.v;
  return String(x);
}
function itemValue(x) { return (x && typeof x === "object") ? x.v : x; }

function bindSelects() {
  for (const el of $$(".sel[data-k]")) {
    // renderPage()/pywebviewready can run this again while the main view's
    // selects are the same DOM nodes -- bind each node once.
    if (el.dataset.bound === "1") continue;
    el.dataset.bound = "1";
    el.addEventListener("mousedown", (e) => {
      e.stopPropagation();
      const f = (S.snap && S.snap.form) || {};
      const get = LISTS[el.dataset.k];
      if (!get) return;
      const items = get(f) || [];
      const cur = el.dataset.k === "res"
        ? ((f.custom && f.resCustom) || f.res) : f[el.dataset.k];
      openPop(el, items.map((x) => ({
        label: itemLabel(x), value: itemValue(x), on: String(itemValue(x)) === String(cur),
      })), (v) => applySet(el.dataset.k, v));
    });
  }
}

/* ------------------------------------------------------------------ window */
function bindWindow() {
  if (!isNativeHost()) {
    const tb = $("#tb");
    // The page owns the title bar band: window.py deliberately reports it as client
    // area, because the shell's move loop cannot be started from inside WebView and
    // drops out at once. So the press is forwarded, and the window follows the
    // pointer from there -- including snapping when it is dropped against an edge.
    tb.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || e.target.closest(".wbtn")) return;
      e.preventDefault();
      call("drag", 2);
    });
    // A double click asks Windows for its own zoom, so the animation is the shell's.
    tb.addEventListener("dblclick", (e) => {
      if (e.target.closest(".wbtn")) return;
      call("win", "dbl");
    });
    // A right click asks for the window menu, again the shell's own.
    tb.addEventListener("contextmenu", (e) => {
      if (e.target.closest(".wbtn")) return;
      e.preventDefault();
      call("win", "menu");
    });
    $("#btnMin").onclick = () => call("win", "min");
    $("#btnMax").onclick = () => call("win", "max");
    $("#btnClose").onclick = async () => {
      const r = await call("win", "close");
      if (r === "ask") askClose();
    };
  }
  // The menu button stays in both modes: the native caption has no settings entry.
  $("#btnMenu").onclick = () => showView(S.view === "settings" ? "main" : "settings");
}

/* ---------------------------------------------------------------- settings */
const NAV = [
  ["picture", "画面"], ["codec", "编码与画质"], ["device", "设备"],
  ["boot", "启动与退出"], ["notify", "通知"], ["look", "外观"],
  ["manual", "使用说明"], ["about", "关于"],
];
function showView(v) {
  S.view = v;
  $("#main").classList.toggle("hidden", v !== "main");
  $("#settings").classList.toggle("hidden", v !== "settings");
  if (v === "settings") renderNav();
}
function renderNav() {
  const nav = $("#nav");
  nav.innerHTML = "";
  for (const [k, label] of NAV) {
    const b = document.createElement("button");
    b.className = "navitem" + (k === S.page ? " on" : "");
    b.textContent = label;
    // renderNav() redraws the page too -- calling renderPage() here drew it twice.
    b.onclick = () => { S.page = k; renderNav(); };
    nav.appendChild(b);
  }
  renderPage();
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}
function line(k, v) {
  const d = el("div", "line");
  d.appendChild(el("div", "k", k));
  const vv = el("div", "v");
  if (typeof v === "string") vv.appendChild(el("div", "note", v));
  else vv.appendChild(v);
  d.appendChild(vv);
  return d;
}
function section(title) {
  const s = el("div", "sec");
  s.appendChild(el("div", "st", title));
  return s;
}
function selectBox(key, text) {
  const d = el("div", "sel");
  d.dataset.k = key;
  d.appendChild(el("b", null, text));
  d.appendChild(el("i", "caret"));
  return d;
}
function renderPage() {
  const box = $("#pages");
  box.innerHTML = "";
  const f = (S.snap && S.snap.form) || {};
  if (S.page === "picture") renderPicture(box, f);
  else if (S.page === "codec") renderCodec(box, f);
  else if (S.page === "device") renderDevice(box, f);
  else if (S.page === "boot") renderBoot(box, f);
  else if (S.page === "notify") renderNotify(box, f);
  else if (S.page === "look") renderLook(box, f);
  else if (S.page === "manual") renderManual(box, f);
  else if (S.page === "about") renderAbout(box, f);
  bindSelects();
  bindInputs();
}
function radio(name, value, cur, label, onPick) {
  const d = el("label", "rad");
  const i = document.createElement("input");
  i.type = "radio"; i.name = name; i.value = value; i.checked = value === cur;
  i.onchange = () => onPick(value);
  d.appendChild(i);
  d.appendChild(el("span", null, label));
  return d;
}
function check(key, on, label, wrap) {
  const d = el("label", "chk");
  const i = document.createElement("input");
  i.type = "checkbox"; i.checked = !!on;
  i.onchange = () => applySet(key, wrap ? wrap(i.checked) : i.checked);
  d.appendChild(i);
  d.appendChild(el("span", null, label));
  return d;
}
function renderPicture(box, f) {
  const s1 = section("显示模式");
  const r = el("div", "rads");
  r.appendChild(radio("mode", "extend", f.mode, "扩展显示器（多一块屏）",
    (v) => applySet("mode", v)));
  r.appendChild(radio("mode", "mirror", f.mode, "镜像（手机显示电脑桌面）",
    (v) => applySet("mode", v)));
  s1.appendChild(line("模式", r));
  s1.appendChild(line("", check("matchPhone", f.matchPhone, "跟着手机面板走（推荐）")));
  box.appendChild(s1);

  const s2 = section("屏幕尺寸");
  const res = el("div", "fields");
  res.appendChild(selectBox("res", f.custom ? (f.resCustom || "自定义") : f.res));
  s2.appendChild(line("分辨率", res));
  if (f.custom) {
    const w = el("div", "dual");
    const iw = el("input", "inp"); iw.value = f.w; iw.dataset.k = "w";
    const x = el("span", "x", "x");
    const ih = el("input", "inp"); ih.value = f.h; ih.dataset.k = "h";
    w.appendChild(iw); w.appendChild(x); w.appendChild(ih);
    s2.appendChild(line("自定义尺寸", w));
  }
  const hz = el("div", "fields");
  hz.appendChild(selectBox("hz", f.hz + " Hz"));
  hz.appendChild(selectBox("fps", f.fps + " fps"));
  s2.appendChild(line("刷新率 / 帧率", hz));
  box.appendChild(s2);

  const s3 = section("屏幕位置");
  const pos = el("div", "fields");
  pos.appendChild(selectBox("position", labelOf(f.positionList, f.position)));
  s3.appendChild(line("放在哪边", pos));
  if (f.position === "custom") {
    const w = el("div", "dual");
    const ix = el("input", "inp"); ix.value = f.posX; ix.dataset.k = "posX";
    const iy = el("input", "inp"); iy.value = f.posY; iy.dataset.k = "posY";
    w.appendChild(el("span", "x", "X")); w.appendChild(ix);
    w.appendChild(el("span", "x", "Y")); w.appendChild(iy);
    s3.appendChild(line("自定义坐标", w));
  }
  box.appendChild(s3);
}
function labelOf(list, v) {
  for (const it of (list || [])) if (String(itemValue(it)) === String(v)) return itemLabel(it);
  return String(v);
}
function renderCodec(box, f) {
  const s1 = section("编码器");
  const e = el("div", "fields");
  e.appendChild(selectBox("encoder", labelOf(f.encList, f.encoder)));
  s1.appendChild(line("编码器", e));
  const p = el("div", "fields");
  p.appendChild(selectBox("preset", f.preset));
  s1.appendChild(line("预设", p));
  box.appendChild(s1);

  const s2 = section("码率");
  const rc = el("div", "fields");
  rc.appendChild(selectBox("rc", labelOf(f.rcList, f.rc)));
  s2.appendChild(line("码率控制", rc));
  const br = el("div", "fields");
  br.appendChild(selectBox("bitrate", f.bitrate + " Mbps"));
  s2.appendChild(line("码率上限", br));
  const q = el("div", "fields");
  q.appendChild(selectBox("quality", "Q " + f.quality));
  s2.appendChild(line("画质", q));
  box.appendChild(s2);
}
/* ------------------------------------------------- link mode + device picker */
/* Everything here draws from the Engine snapshot: snap.link, snap.selected,
   snap.devices and snap.wireless.  No device, connection or pairing state is
   invented on this side any more; localStorage only caches the last pick so
   the first paint (before the first snapshot lands) shows the usual choice. */
function normLink(v) { return v === "wifi" || v === "usb" ? v : ""; }
function devLink(d) {
  if (!d || typeof d !== "object") return "";
  const l = normLink(d.link);
  if (l) return l;
  const id = String(d.id || "");
  return id.startsWith("wifi:") ? "wifi" : (id.startsWith("usb:") ? "usb" : "");
}
function snapDevices() {
  const raw = S.snap && Array.isArray(S.snap.devices) ? S.snap.devices : [];
  return raw.filter((d) => d && typeof d === "object" && d.id != null && d.id !== "");
}
function deviceList(link) { return snapDevices().filter((d) => devLink(d) === link); }
function devName(d) { return String((d && (d.name || d.id)) || "设备"); }
/* Devices are named "wifi:<device_id>" in the snapshot; the wireless acts
   take the phone's own device_id without that prefix (the host accepts both,
   and strips or re-adds it as needed). */
function wifiDeviceId(d) { return String((d && d.id) || "").replace(/^wifi:/, ""); }

/* Ask the host for something and say plainly whether it worked.  The bridge
   resolves with the Engine's own answer: true / false, {ok:true}, or
   {ok:false, error:"<machine code>", message:"<what to tell the person>"}.
   A rejected promise means the host or Engine did not answer at all; call()
   folds that into null and loses the sentence, so the link, wireless and port
   actions go through here instead. */
async function actCall(name, payload) {
  const a = api();
  if (!a) return { ok: false, error: "宿主没有回应，请稍后重试。" };
  let r;
  try { r = payload === undefined ? await a.act(name) : await a.act(name, payload); }
  catch (e) {
    console.error("act " + name, e);
    const m = String((e && e.message) || e || "").trim();
    return { ok: false, error: m || "宿主没有接受请求" };
  }
  if (r === true) return { ok: true, value: r };
  if (r === false || r === null || r === undefined) return { ok: false, error: "" };
  if (typeof r === "string") {
    const t = r.trim();
    if (!t || /^(ok|true|success|done)$/i.test(t)) return { ok: true, value: r };
    return { ok: false, error: t };
  }
  if (typeof r === "object") {
    if (r.ok === false || r.unimplemented || r.code === "E_UNIMPLEMENTED") {
      return { ok: false, error: failReason(r, "") };
    }
    return { ok: true, value: r };
  }
  return { ok: !!r, value: r };
}
/* One sentence for a toast or a red line: a full stop only when missing. */
function sentence(t) {
  const v = String(t == null ? "" : t).trim();
  if (!v) return "";
  return /[。！？.!?…）)]$/.test(v) ? v : v + "。";
}

/* Keep S.link / S.deviceId in step with the snapshot.  The Engine is the
   truth; a link the visitor just switched to is held for a short moment
   while the snapshot that confirms it is on its way (the bridge refreshes
   the snapshot before it answers the act, so this is normally immediate). */
function syncSnapState(s) {
  if (!s || typeof s !== "object") return;
  const link = normLink(s.link);
  if (link) {
    if (S.linkPending) {
      if (link === S.linkPending.value || Date.now() > S.linkPending.until) S.linkPending = null;
    }
    if (!S.linkPending && S.link !== link) {
      S.link = link;
      savePref("dx.link", link);
    }
  }
  // Older hosts do not report "selected" at all; then the local cache stays.
  if (Object.prototype.hasOwnProperty.call(s, "selected")) {
    const sel = s.selected == null ? "" : String(s.selected);
    if (sel !== S.deviceId) {
      S.deviceId = sel;
      savePref("dx.device", sel);
    }
  }
}
/* Status-bar device code: the picked device of the current link when the
   snapshot list knows it, otherwise whatever the Engine reported (s.device). */
function devText(s) {
  const items = deviceList(S.link);
  const pick = items.find((d) => d.id === S.deviceId);
  if (pick) return devName(pick) + (pick.meta ? " · " + pick.meta : "");
  if (S.link === "wifi" && s && Array.isArray(s.devices)) {
    return items.length ? "选择无线设备" : "未发现无线设备";
  }
  return (s && s.device) || "";
}
function renderLinkMain() {
  const seg = $("#segLink");
  if (!seg) return;
  seg.dataset.link = S.link;
  for (const b of seg.querySelectorAll("button[data-link]")) {
    b.classList.toggle("on", b.dataset.link === S.link);
  }
  // With a real snapshot the Engine owns the selection.  Only a host that
  // predates snap.selected keeps the prototype's fallback: pick the first
  // device of the current list so the status bar never names nothing.
  const hasSelected = !!(S.snap && Object.prototype.hasOwnProperty.call(S.snap, "selected"));
  if (!hasSelected) {
    const items = deviceList(S.link);
    if (items.length && !items.some((d) => d.id === S.deviceId)) {
      S.deviceId = items[0].id;
      savePref("dx.device", S.deviceId);
    }
  }
}

/* Tell the Engine which device the visitor picked.  The snapshot that
   follows carries snap.selected, and the page redraws from it. */
async function selectDevice(id) {
  if (!id || S.devBusy) return false;
  S.devBusy = true;
  const r = await actCall("selectDevice", { id });
  S.devBusy = false;
  if (!r.ok) {
    toast("没能选择设备：" + sentence(r.error || "宿主没有接受请求"));
    return false;
  }
  await pump();
  return true;
}

function openDevicePop(anchor) {
  const pop = $("#pop");
  pop.className = "pop";
  delete pop.dataset.sig;
  pop.innerHTML = "";
  if (S.link === "wifi") {
    renderWifiPop(pop, anchor);
    return;
  }
  const items = deviceList(S.link);
  if (!items.length) {
    pop.appendChild(el("div", "pi empty", "没有发现 USB 设备"));
  }
  for (const d of items) {
    const row = el("div", "pi devpi" + (S.deviceId === d.id ? " on" : ""));
    row.appendChild(el("span", "devico", "U"));
    const txt = el("div", "devtxt");
    txt.appendChild(el("div", "devname", devName(d)));
    txt.appendChild(el("div", "devmeta", d.meta || d.id));
    row.appendChild(txt);
    row.appendChild(el("span", "devtag" + (d.state === "offline" ? " off" : ""),
      d.state === "offline" ? "离线" : "可用"));
    row.onclick = async () => {
      if (row.dataset.busy === "1") return;
      row.dataset.busy = "1";
      const was = S.deviceId === d.id;
      const ok = await selectDevice(d.id);
      row.dataset.busy = "";
      if (!ok) return;
      closePop();
      renderMain(S.snap);
      if (!was) toast("已选择设备：" + devName(d));
    };
    pop.appendChild(row);
  }
  pop.classList.remove("hidden");
  const r = anchor.getBoundingClientRect();
  pop.style.left = Math.round(r.left) + "px";
  pop.style.top = Math.round(r.bottom + 4) + "px";
  pop.style.minWidth = Math.max(Math.round(r.width), 320) + "px";
  S.pop = anchor;
  syncDevChevron();
}

/* ------------------------------------------------- wireless device popup */
/* S.wifi only holds what the visitor is doing in the popup right now (which
   row is pairing, the half-typed code, which buttons wait for the host).
   The devices themselves are always snap.devices filtered to link "wifi". */
function wifiUi() {
  if (!S.wifi) {
  S.wifi = { pairId: null, pairStage: "", pairCode: "", pairErr: "", pairing: false, busy: {}, scanning: false, forgetId: null, trustConnect: null };
  }
  return S.wifi;
}
const WIFI_BUSY_TEXT = { connect: "连接中…", disconnect: "断开中…", forget: "忘记中…", pairing: "配对中…" };
function wifiOnline(d) {
  if (typeof d.online === "boolean") return d.online;
  return d.state !== "offline";
}
/* States from the snapshot's own words: a live session counts as 在线, a
   paired phone is 已信任 (connects straight away) or 已配对 (paired, not
   trusted yet), an unpaired phone in range is 未配对, everything else 离线. */
function wifiTag(d) {
  const online = wifiOnline(d);
  if (d.connected) return ["在线", "on"];
  if (d.paired && d.trusted) return ["已信任", "paired"];
  if (d.paired) return ["已配对", "unpaired"];
  if (!d.paired && online) return ["未配对", "unpaired"];
  return ["离线", "off"];
}
/* A cheap fingerprint of everything the popup draws from the snapshot.  The
   400 ms poll redraws the popup only when this changes, so a snapshot that
   arrives while the visitor types a pairing code does not steal the caret. */
function wifiSig() {
  const st = wifiUi();
  const devs = deviceList("wifi").map((d) => [d.id, d.name || "", d.ip || "", d.meta || "", d.state || "",
    !!d.paired, !!d.trusted, wifiOnline(d), !!d.connected]);
  const w = (S.snap && S.snap.wireless) || {};
  const ips = Array.isArray(w.ips) ? w.ips.map(String) : [];
  return JSON.stringify([S.deviceId, st.pairId || "", st.pairStage || "", st.trustConnect || "", devs, ips, w.port == null ? "" : String(w.port)]);
}
function redrawWifiPop(pop, anchor) {
  if (S.pop === anchor && pop && !pop.classList.contains("hidden") && S.link === "wifi") renderWifiPop(pop, anchor);
}
function maybeRefreshWifiPop() {
  const anchor = $("#devPick"), pop = $("#pop");
  if (!anchor || !pop) return;
  if (S.pop !== anchor || pop.classList.contains("hidden")) return;
  if (S.link !== "wifi") {
    // The link mode changed elsewhere (another window / the phone / the
    // engine): a Wi-Fi picker no longer matches the active link, dismiss it.
    if (pop.classList.contains("wpop")) closePop();
    return;
  }
  if (pop.dataset.sig === wifiSig()) return;
  renderWifiPop(pop, anchor);
}
function wirelessAddrs() {
  const w = (S.snap && S.snap.wireless) || {};
  const port = w.port == null || w.port === "" ? "" : String(w.port);
  const ips = Array.isArray(w.ips) ? w.ips.map((x) => String(x == null ? "" : x).trim()).filter(Boolean) : [];
  return ips.map((ip) => (port ? ip + ":" + port : ip));
}
async function wifiScan(st, pop, anchor) {
  if (st.scanning) return;
  st.scanning = true;
  redrawWifiPop(pop, anchor);
  const r = await actCall("wirelessScan");
  st.scanning = false;
  await pump();
  redrawWifiPop(pop, anchor);
  if (!r.ok) toast("刷新无线设备失败：" + sentence(r.error || "宿主没有接受请求"));
}
/* 配对第一步：请手机弹出配对码窗口。成功后才展开输入框；失败时在设备
   行下方留下引擎给的原话（pairStage "begin"），再点「配对」即可重试。 */
async function wifiPairBegin(d, st, pop, anchor) {
  if (st.busy[d.id]) return;
  st.busy[d.id] = "pairing";
  st.pairId = d.id; st.pairStage = "begin"; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
  st.forgetId = null;
  redrawWifiPop(pop, anchor);
  const r = await actCall("wirelessPairBegin", { device_id: wifiDeviceId(d) });
  delete st.busy[d.id];
  if (!r.ok) {
    if (st.pairId === d.id) {
      st.pairStage = "begin";
      st.pairErr = sentence(r.error || "没能向手机发送配对请求，请稍后重试");
    }
    redrawWifiPop(pop, anchor);
    return;
  }
  if (st.pairId !== d.id) {
    // 请求还在路上时换了另一台设备：把这台手机的配对会话收回来。
    actCall("wirelessPairCancel", { device_id: wifiDeviceId(d) });
    return;
  }
  if (S.pop !== anchor || pop.classList.contains("hidden") || S.link !== "wifi") {
    // 请求还在路上时弹层被关掉：手机已经弹出配对码窗口，同样收回会话。
    st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
    actCall("wirelessPairCancel", { device_id: wifiDeviceId(d) });
    return;
  }
  st.pairStage = "code"; st.pairCode = ""; st.pairErr = "";
  redrawWifiPop(pop, anchor);
}
/* 取消输入配对码：先收起卡片，再尽力通知后端结束会话（不阻塞界面）。 */
async function wifiPairCancel(d, st, pop, anchor) {
  if (st.pairing) return;
  const wasCode = st.pairId === d.id && st.pairStage === "code";
  st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
  redrawWifiPop(pop, anchor);
  if (wasCode) await actCall("wirelessPairCancel", { device_id: wifiDeviceId(d) });
}
async function wifiPairSubmit(d, st, pop, anchor) {
  if (st.pairing) return;
  const code = String(st.pairCode || "").trim();
  if (!/^\d{6}$/.test(code)) {
    st.pairErr = "请输入 6 位数字配对码。";
    redrawWifiPop(pop, anchor);
    return;
  }
  st.pairing = true; st.pairErr = "";
  redrawWifiPop(pop, anchor);
  const r = await actCall("wirelessPair", { device_id: wifiDeviceId(d), code: code });
  st.pairing = false;
  if (!r.ok) {
    // The Engine's message is the one to show; the fallback only speaks
    // when the host gave no words at all.
    st.pairErr = sentence(r.error || "配对失败，请确认手机上的配对码后重试");
    redrawWifiPop(pop, anchor);
    return;
  }
  // 配对成功：快照稍后会把手机变成「已配对（未信任）」，先就地询问是否信任。
  st.pairStage = "trust"; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
  redrawWifiPop(pop, anchor);
  await pump();
  redrawWifiPop(pop, anchor);
}
/* 连接 / 断开 / 忘记: same request shape, same redraw, the snapshot decides
   what the row looks like afterwards. */
async function wifiDeviceAct(act, key, d, st, pop, anchor) {
  if (st.busy[d.id]) return;
  st.busy[d.id] = key;
  if (key === "forget") st.forgetId = null;
  redrawWifiPop(pop, anchor);
  const r = await actCall(act, { device_id: wifiDeviceId(d) });
  delete st.busy[d.id];
  if (r.ok && key === "forget" && st.pairId === d.id) { st.pairId = null; st.pairCode = ""; st.pairErr = ""; }
  await pump();
  redrawWifiPop(pop, anchor);
  if (!r.ok) {
    toast((key === "connect" ? "连接失败：" : key === "disconnect" ? "断开失败：" : "忘记失败：") +
      sentence(r.error || "宿主没有接受请求"));
    return;
  }
  if (key === "connect") toast("已开始无线会话，等待手机连接：" + devName(d));
  else if (key === "disconnect") toast("已断开：" + devName(d));
  else toast("已忘记：" + devName(d));
}
/* 配对后的信任询问：信任 → wirelessTrust；不信任 → wirelessForget（忘记这台
   手机，下次连接需要重新配对）。两种结果都以随后的快照为准。 */
async function wifiTrustAct(trusted, d, st, pop, anchor) {
  if (st.busy[d.id]) return;
  const forConnect = st.trustConnect === d.id;
  st.busy[d.id] = trusted ? "trust" : "untrust";
  redrawWifiPop(pop, anchor);
  const payload = { device_id: wifiDeviceId(d) };
  if (trusted) payload.trusted = true;
  const r = await actCall(trusted ? "wirelessTrust" : "wirelessForget", payload);
  delete st.busy[d.id];
  if (r.ok) { st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null; }
  await pump();
  redrawWifiPop(pop, anchor);
  if (!r.ok) {
    toast((trusted ? "信任失败：" : "忘记失败：") + sentence(r.error || "宿主没有接受请求"));
    return;
  }
  toast((trusted ? "已信任：" : "已忘记：") + devName(d));
  // 「连接」时被要求先信任：信任成功后直接接着连接这台手机。
  if (trusted && forConnect) await wifiDeviceAct("wirelessConnect", "connect", d, st, pop, anchor);
}
async function wifiCopy(text) {
  if (!text) return;
  let ok = false;
  try {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      ok = true;
    }
  } catch (e) { ok = false; }
  if (!ok) {
    // WebView2 may refuse the async clipboard on a file: page; the old
    // textarea + execCommand path still copies.
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.position = "fixed"; ta.style.left = "-9999px"; ta.style.top = "0";
      document.body.appendChild(ta);
      ta.select();
      ok = document.execCommand("copy");
      ta.remove();
    } catch (e) { ok = false; }
  }
  toast(ok ? ("已复制本机地址：" + text) : ("没能复制，请手工选中地址复制：" + text));
}
function renderWifiPop(pop, anchor) {
  const st = wifiUi();
  const devices = deviceList("wifi");
  // 弹层里的配对进度必须和快照对得上：手机从列表里消失，或在别处已经
  // 配对成功，就把本地的输入/询问收起（trust 阶段允许快照晚一拍）。
  if (st.pairId) {
    const cur = devices.find((d) => d.id === st.pairId);
    if (!cur || (cur.paired && st.pairStage !== "trust")) {
      st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
    }
  }
  pop.classList.add("wpop");
  pop.innerHTML = "";
  pop.dataset.sig = wifiSig();

  const head = el("div", "whead");
  head.appendChild(el("span", "wtit", "附近的无线设备"));
  head.appendChild(el("span", "wstat",
    st.scanning ? "扫描中…" : (devices.length ? "找到 " + devices.length + " 台设备" : "未发现设备")));
  const ref = el("button", "lact wref", st.scanning ? "扫描中…" : "刷新");
  ref.disabled = st.scanning;
  ref.onclick = (e) => { e.stopPropagation(); wifiScan(st, pop, anchor); };
  head.appendChild(ref);
  pop.appendChild(head);

  const list = el("div", "wlist");
  if (!devices.length) {
    const empty = el("div", "pi wempty");
    empty.appendChild(el("div", "wempty-t", st.scanning ? "正在搜索附近的无线设备…" : "未发现无线设备"));
    empty.appendChild(el("div", "wempty-d",
      "暂时没有发现设备。请确认手机和电脑在同一网络，并在手机上打开 DroidExtend（投屏中或打开了「投屏设置」浮窗）。"));
    list.appendChild(empty);
  }
  for (const d of devices) {
    const online = wifiOnline(d);
    const busy = st.busy[d.id] || ((st.pairing && st.pairId === d.id) ? "pairing" : "");
    const row = el("div", "pi devpi wrow" + (S.deviceId === d.id ? " on" : ""));
    row.appendChild(el("span", "devico", "W"));
    const txt = el("div", "devtxt");
    const nm = el("div", "devname");
    nm.appendChild(el("span", "dn", devName(d)));
    const tag = wifiTag(d);
    nm.appendChild(el("span", "devtag " + tag[1], tag[0]));
    txt.appendChild(nm);
    txt.appendChild(el("div", "devmeta", d.meta || d.ip || d.id));
    row.appendChild(txt);

    const acts = el("div", "wacts");
    const addBtn = (label, key, on, disabled) => {
      const b = el("button", "btn ghost sm", busy === key ? (WIFI_BUSY_TEXT[key] || label + "…") : label);
      b.disabled = !!busy || !!disabled;
      b.onclick = (e) => { e.stopPropagation(); if (busy || disabled) return; on(); };
      acts.appendChild(b);
      return b;
    };
    if (!d.paired) {
      const pairOpen = st.pairId === d.id && (st.pairStage === "code" || st.pairStage === "trust");
      addBtn("配对", "pairing", () => {
        wifiPairBegin(d, st, pop, anchor);
      }, !online || pairOpen);
    } else {
      if (d.connected) addBtn("断开", "disconnect", () => wifiDeviceAct("wirelessDisconnect", "disconnect", d, st, pop, anchor));
      else if (online) addBtn("连接", "connect", () => {
        if (!d.trusted) {
          // 已配对但未信任：不做无线连接，先就地询问是否信任（#9）。
          st.pairId = d.id; st.pairStage = "trust"; st.pairCode = ""; st.pairErr = "";
          st.trustConnect = d.id; st.forgetId = null;
          renderWifiPop(pop, anchor);
          return;
        }
        wifiDeviceAct("wirelessConnect", "connect", d, st, pop, anchor);
      });
      addBtn("忘记", "forget", () => {
        if (st.pairId === d.id) { st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; }
        st.forgetId = st.forgetId === d.id ? null : d.id;
        renderWifiPop(pop, anchor);
      });
    }
    if (acts.childElementCount) row.appendChild(acts);
    row.onclick = async () => {
      if (S.devBusy) return;
      const was = S.deviceId === d.id;
      const ok = await selectDevice(d.id);
      redrawWifiPop(pop, anchor);
      if (ok && !was) toast("已选择设备：" + devName(d));
    };
    list.appendChild(row);

    if (st.pairId === d.id && st.pairStage === "code") list.appendChild(wifiPairBox(d, st, pop, anchor));
    else if (st.pairId === d.id && st.pairStage === "trust") list.appendChild(wifiTrustBox(d, st, pop, anchor));
    else if (st.pairId === d.id && st.pairStage === "begin" && st.pairErr) list.appendChild(wifiPairError(st.pairErr));
    else if (st.forgetId === d.id && d.paired) list.appendChild(wifiForgetBox(d, st, pop, anchor));
  }
  pop.appendChild(list);

  // The computer already knows its own address: show it for the phone's manual
  // fallback (Tailscale or a network that blocks broadcast) instead of asking
  // the user to type it here.  snap.wireless.ips + ":" + snap.wireless.port.
  const foot = el("div", "wfoot");
  foot.appendChild(el("span", "wlocal", "本机地址"));
  const addrs = wirelessAddrs();
  foot.appendChild(el("span", "waddr" + (addrs.length > 1 ? " multi" : ""),
    addrs.length ? addrs.join("\n") : "未获取到本机地址"));
  const cp = el("button", "lact", "复制");
  cp.disabled = !addrs.length;
  cp.onclick = (e) => { e.stopPropagation(); wifiCopy(addrs.join(", ")); };
  foot.appendChild(cp);
  pop.appendChild(foot);
  pop.appendChild(el("div", "wproto",
    "手机跨网（如 Tailscale）时，在手机 DroidExtend 的「投屏设置」→「手动添加电脑地址」里输入此地址即可连接这台电脑。"));

  pop.classList.remove("hidden");
  const r = anchor.getBoundingClientRect();
  pop.style.left = Math.round(r.left) + "px";
  pop.style.top = Math.round(r.bottom + 4) + "px";
  pop.style.minWidth = "440px";
  S.pop = anchor;
  syncDevChevron();
}
function wifiPairBox(d, st, pop, anchor) {
  const pairing = !!st.pairing;
  const box = el("div", "wpair");
  const row = el("div", "wpair-row");
  const inp = el("input", "inp wcode");
  inp.maxLength = 6; inp.placeholder = "6 位配对码"; inp.value = st.pairCode || "";
  inp.spellcheck = false; inp.inputMode = "numeric"; inp.autocomplete = "off";
  inp.setAttribute("aria-label", "6 位配对码");
  inp.disabled = pairing;
  inp.oninput = () => { st.pairCode = inp.value; };
  inp.onkeydown = (e) => {
    if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); wifiPairSubmit(d, st, pop, anchor); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); wifiPairCancel(d, st, pop, anchor); }
  };
  row.appendChild(inp);
  const go = el("button", "btn primary sm", pairing ? "配对中…" : "配对");
  go.disabled = pairing;
  go.onclick = (e) => { e.stopPropagation(); wifiPairSubmit(d, st, pop, anchor); };
  row.appendChild(go);
  const cancel = el("button", "btn ghost sm", "取消");
  cancel.disabled = pairing;
  cancel.onclick = (e) => { e.stopPropagation(); wifiPairCancel(d, st, pop, anchor); };
  row.appendChild(cancel);
  box.appendChild(row);
  if (st.pairErr) box.appendChild(el("div", "wmsg err", st.pairErr));
  box.appendChild(el("div", "wmsg hint", "已向这台手机发送配对请求。请在手机弹窗里查看 6 位配对码，输入到这里，120 秒内有效。"));
  box.appendChild(el("div", "wmsg hint", "没看到弹窗？请确认手机已解锁，并打开了 DroidExtend（投屏中或打开了「投屏设置」浮窗）。"));
  setTimeout(() => {
    if (!inp.isConnected || inp.disabled) return;
    inp.focus();
    try { inp.setSelectionRange(inp.value.length, inp.value.length); } catch (e) {}
  }, 0);
  return box;
}
/* 配对成功后就在这一行下面询问要不要信任这台手机：信任 → 以后直接连接；
   不信任 → 忘记这台手机；「稍后再说」只是收起卡片（记录保留为已配对）。 */
function wifiTrustBox(d, st, pop, anchor) {
  const busy = !!st.busy[d.id];
  const forConnect = st.trustConnect === d.id;
  const box = el("div", "wpair wtrust");
  box.appendChild(el("div", "wmsg ok", forConnect
    ? "“" + devName(d) + "”已配对，但还没有被信任。要信任这台设备吗？"
    : "已与“" + devName(d) + "”配对成功。要信任这台设备吗？"));
  box.appendChild(el("div", "wmsg hint", forConnect
    ? "信任并记住之后会直接开始连接这台手机；不信任则会忘记这台设备，下次连接需要重新配对。"
    : "信任后，以后直接点「连接」就能连上，不用再输入配对码；不信任则会忘记这台设备，下次连接需要重新配对。"));
  const row = el("div", "wpair-row");
  const yes = el("button", "btn primary sm", st.busy[d.id] === "trust" ? "处理中…" : "信任并记住");
  yes.disabled = busy;
  yes.onclick = (e) => { e.stopPropagation(); if (busy) return; wifiTrustAct(true, d, st, pop, anchor); };
  row.appendChild(yes);
  const no = el("button", "btn ghost sm", st.busy[d.id] === "untrust" ? "忘记中…" : "不信任并忘记");
  no.disabled = busy;
  no.onclick = (e) => { e.stopPropagation(); if (busy) return; wifiTrustAct(false, d, st, pop, anchor); };
  row.appendChild(no);
  const later = el("button", "lact wlater", "稍后再说");
  later.disabled = busy;
  later.onclick = (e) => {
    e.stopPropagation();
    if (busy) return;
    st.pairId = null; st.pairStage = ""; st.pairCode = ""; st.pairErr = ""; st.trustConnect = null;
    renderWifiPop(pop, anchor);
  };
  row.appendChild(later);
  box.appendChild(row);
  return box;
}
/* 发起配对失败时留在设备行下方的一行红字（引擎给的原话）。 */
function wifiPairError(text) {
  const box = el("div", "wpair werr");
  box.appendChild(el("div", "wmsg err", text));
  return box;
}
/* 忘记 cannot be undone without the phone in hand, so the row asks first --
   inline, in the same card style as the pairing box (no native dialog that
   a WebView could refuse to show). */
function wifiForgetBox(d, st, pop, anchor) {
  const busy = !!st.busy[d.id];
  const box = el("div", "wpair wforget");
  box.appendChild(el("div", "wmsg", "确定要忘记“" + devName(d) + "”吗？忘记后需要重新配对才能连接。"));
  const row = el("div", "wpair-row");
  const yes = el("button", "btn sm danger", busy ? "忘记中…" : "忘记");
  yes.disabled = busy;
  yes.onclick = (e) => { e.stopPropagation(); if (busy) return; wifiDeviceAct("wirelessForget", "forget", d, st, pop, anchor); };
  row.appendChild(yes);
  const cancel = el("button", "btn ghost sm", "取消");
  cancel.disabled = busy;
  cancel.onclick = (e) => { e.stopPropagation(); if (busy) return; st.forgetId = null; renderWifiPop(pop, anchor); };
  row.appendChild(cancel);
  box.appendChild(row);
  return box;
}
function bindLinkSwitch() {
  const seg = $("#segLink");
  if (!seg || seg.dataset.bound === "1") return;
  seg.dataset.bound = "1";
  seg.addEventListener("click", async (e) => {
    const b = e.target.closest("button[data-link]");
    if (!b) return;
    const k = b.dataset.link;
    if ((k !== "usb" && k !== "wifi") || S.linkBusy || S.link === k || !S.snap) return;
    S.linkBusy = true;
    seg.classList.add("busy");
    const r = await actCall("selectLink", { value: k });
    S.linkBusy = false;
    seg.classList.remove("busy");
    if (!r.ok) {
      // Nothing moved locally, so the rollback is simply the snapshot again.
      toast("没能切换连接方式：" + sentence(r.error || "宿主没有接受请求"));
      renderMain(S.snap);
      return;
    }
    S.linkPending = { value: k, until: Date.now() + 3000 };
    S.link = k;
    savePref("dx.link", k);
    closePop();
    renderMain(S.snap);
    await pump();
  });
  const pick = $("#devPick");
  pick.addEventListener("mousedown", (e) => {
    e.stopPropagation();
    if (S.pop === pick) { closePop(); return; }
    openDevicePop(pick);
  });
}

/* ------------------------------------------------- listening ports (advanced) */
/* Saved as the settings host_port / touch_port / lan_port.  The snapshot
   carries the saved numbers twice (snap.form.hostPort… and snap.wireless.*);
   the form keys are the settings themselves and come first.  A draft holds
   what the visitor is typing so the 400 ms redraws of other settings never
   eat it, and a reset / saved snapshot takes over again. */
const PORT_FIELDS = [
  { k: "host", field: "host_port", label: "视频端口", def: 27183, tip: "手机到电脑的视频流（TCP）" },
  { k: "touch", field: "touch_port", label: "触控端口", def: 27184, tip: "手机到电脑的触控（TCP）" },
  { k: "lan", field: "lan_port", label: "发现端口", def: 27185, tip: "局域网发现与配对（UDP）" },
];
function portsUi() {
  if (!S.ports) S.ports = { draft: null, msg: "", err: false, busy: false };
  return S.ports;
}
function portNum(v) {
  if (v === null || v === undefined || v === "" || typeof v === "boolean") return null;
  const n = Number(v);
  return (Number.isInteger(n) && n > 0 && n <= 65535) ? n : null;
}
function portsSnapValues() {
  const s = S.snap || {};
  const f = s.form || {}, w = s.wireless || {}, st = s.settings || {};
  const pick = (...vs) => { for (const v of vs) { const n = portNum(v); if (n != null) return String(n); } return ""; };
  return {
    host: pick(f.hostPort, f.host_port, w.hostPort, st.host_port),
    touch: pick(f.touchPort, f.touch_port, w.touchPort, st.touch_port),
    lan: pick(f.lanPort, f.lan_port, w.port, st.lan_port),
  };
}
function portsValues() {
  const ui = portsUi();
  const snap = portsSnapValues();
  const out = {};
  for (const p of PORT_FIELDS) {
    out[p.k] = (ui.draft && ui.draft[p.k] != null) ? ui.draft[p.k] : (snap[p.k] || String(p.def));
  }
  return out;
}
function portsDraft() {
  const ui = portsUi();
  if (!ui.draft) ui.draft = portsValues();
  return ui.draft;
}
function portsValidate(draft) {
  const values = {};
  for (const p of PORT_FIELDS) {
    const t = String(draft[p.k] == null ? "" : draft[p.k]).trim();
    if (!/^\d+$/.test(t)) return { error: p.label + "要填整数（1024–65535）。" };
    const n = Number(t);
    if (n < 1024 || n > 65535) return { error: p.label + "超出范围：要在 1024–65535 之间。" };
    values[p.field] = n;
  }
  const seen = {};
  for (const p of PORT_FIELDS) {
    const n = values[p.field];
    if (seen[n]) return { error: seen[n] + "和" + p.label + "不能相同（都是 " + n + "），请改一个。" };
    seen[n] = p.label;
  }
  return { values: values };
}
function fillPortsDefaults() {
  const ui = portsUi();
  if (ui.busy) return;
  const draft = {};
  for (const p of PORT_FIELDS) draft[p.k] = String(p.def);
  ui.draft = draft;
  ui.err = false;
  ui.msg = "已填入默认端口（27183 / 27184 / 27185），点「保存端口」后生效。";
  if (S.view === "settings") renderPage();
}
async function savePorts() {
  const ui = portsUi();
  if (ui.busy) return;
  const v = portsValidate(portsDraft());
  if (v.error) { ui.msg = v.error; ui.err = true; if (S.view === "settings") renderPage(); return; }
  ui.busy = true; ui.msg = ""; ui.err = false;
  if (S.view === "settings") renderPage();
  let failed = null;
  for (const p of PORT_FIELDS) {
    const r = await actCall("set", { field: p.field, value: v.values[p.field] });
    if (!r.ok) { failed = { p: p, r: r }; break; }
  }
  ui.busy = false;
  if (failed) {
    ui.msg = "没能保存" + failed.p.label + "：" + sentence(failed.r.error || "宿主拒绝了修改");
    ui.err = true;
    await pump();
    if (S.view === "settings") renderPage();
    return;
  }
  ui.draft = null;
  ui.msg = "监听端口已保存。修改后在下一次开始投屏或重启后生效。";
  ui.err = false;
  await pump();
  // If the snapshot does not echo the saved numbers yet, keep showing them.
  const after = portsSnapValues();
  if (after.host !== String(v.values.host_port) || after.touch !== String(v.values.touch_port) || after.lan !== String(v.values.lan_port)) {
    ui.draft = { host: String(v.values.host_port), touch: String(v.values.touch_port), lan: String(v.values.lan_port) };
  }
  if (S.view === "settings") renderNav();
}

function renderDevice(box, f) {
  const s1 = section("采集与触控");
  const be = el("div", "fields");
  be.appendChild(selectBox("backend", labelOf(f.backendList, f.backend)));
  s1.appendChild(line("采集方式", be));
  const gpu = el("div", "fields");
  gpu.appendChild(selectBox("captureGpu", labelOf(f.gpuList, f.captureGpu)));
  s1.appendChild(line("采集显卡", gpu));
  s1.appendChild(line("", check("drawMouse", f.drawMouse, "显示鼠标指针（光标周围的黑底会被自动去掉）")));
  s1.appendChild(line("", check("touch", f.touch, "手机触摸控制电脑鼠标")));
  s1.appendChild(line("", check("reinstallApk", f.reinstallApk, "每次重新安装手机端 APK")));
  box.appendChild(s1);

  const s2 = section("虚拟显示器");
  const info = el("div", "note");
  const drv = (S.snap && S.snap.driver) || {};
  info.textContent = S.snap ? (S.snap.display || "未检测到虚拟显示器") : "—";
  s2.appendChild(line("显示器", info));
  const btns = el("div", "btns");
  const b1 = el("button", "btn ghost", "安装 / 修复驱动");
  b1.onclick = () => call("act", "installDriver");
  const b2 = el("button", "btn ghost", "卸载驱动");
  b2.onclick = () => call("act", "uninstallDriver");
  btns.appendChild(b1); btns.appendChild(b2);
  s2.appendChild(line("", btns));
  box.appendChild(s2);

  const s3 = section("诊断与工具");
  // six buttons in one wrap row read as 5 + 1; two even columns instead.
  const b3 = el("div", "btns");
  b3.style.display = "grid";
  b3.style.gridTemplateColumns = "repeat(2, minmax(0, 1fr))";
  b3.style.gap = "8px";
  b3.style.maxWidth = "560px";
  // Every one of these runs on a worker thread and writes what it found to the
  // log on the main view.  A click that only added a line over there looked
  // exactly like a dead button, so each button now says it started, and the
  // small print underneath says where the answer turns up.
  const tip = el("div", "dnote", "诊断不弹窗：点下去就算开始，过程和结果都写在主界面的日志里。");
  const diag = (label, action, busy) => {
    const b = el("button", "btn ghost", label);
    b.onclick = async () => {
      if (b.dataset.on === "1") return;
      b.dataset.on = "1";
      b.classList.add("busy");
      b.textContent = busy;
      tip.textContent = "已开始：" + label + "。过程与结果请回主界面看日志。";
      try { await call("act", action); } catch (e) {}
      setTimeout(() => {
        b.dataset.on = "0";
        b.classList.remove("busy");
        b.textContent = label;
      }, 3500);
    };
    return b;
  };
  b3.append(diag("测一下数据线速度", "linkspeed", "正在测速…"),
            diag("诊断连接", "diagnose", "正在诊断…"),
            diag("光标绘制检测", "cursorCheck", "正在检测…"),
            diag("清理残留的虚拟屏", "cleanupOrphans", "正在清理…"),
            diag("彻底关闭虚拟屏", "vddOff", "正在关闭…"),
            diag("安装 USB 驱动", "installUsbDriver", "正在打开…"),
            diag("重装手机端 App", "installApk", "正在安装…"));
  // Seven of them: let the last one run the full width instead of leaving a
  // hole in the grid.
  b3.lastChild.style.gridColumn = "1 / -1";
  s3.appendChild(line("", b3));
  const tipRow = el("div", "");
  tipRow.style.paddingTop = "10px";
  tipRow.appendChild(tip);
  s3.appendChild(line("", tipRow));
  box.appendChild(s3);

  /* 高级：监听端口 —— host_port / touch_port / lan_port 三个设置。 */
  const s4 = section("高级：监听端口");
  const ui = portsUi();
  const vals = portsValues();
  const grid = el("div", "fields portgrid");
  for (const p of PORT_FIELDS) {
    const fld = el("label", "fld");
    fld.appendChild(el("span", null, p.label));
    const inp = el("input", "inp portin");
    inp.type = "number";
    inp.min = "1024"; inp.max = "65535"; inp.step = "1";
    inp.inputMode = "numeric";
    inp.autocomplete = "off"; inp.spellcheck = false;
    inp.placeholder = String(p.def);
    inp.value = vals[p.k];
    inp.title = p.tip;
    inp.setAttribute("aria-label", p.label + "（" + p.field + "）");
    inp.disabled = !!ui.busy;
    inp.addEventListener("input", () => { portsDraft()[p.k] = inp.value; });
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); savePorts(); }
    });
    fld.appendChild(inp);
    grid.appendChild(fld);
  }
  s4.appendChild(line("监听端口", grid));
  s4.appendChild(line("", el("div", "note",
    "默认：视频 27183、触控 27184、发现 27185。范围 1024–65535，三个端口不能相同；修改后在下一次开始投屏或重启后生效。")));
  const pacts = el("div", "btns");
  const psave = el("button", "btn primary", ui.busy ? "正在保存…" : "保存端口");
  psave.disabled = !!ui.busy;
  psave.onclick = () => savePorts();
  const pdef = el("button", "btn ghost", "恢复默认");
  pdef.disabled = !!ui.busy;
  pdef.onclick = () => fillPortsDefaults();
  pacts.appendChild(psave); pacts.appendChild(pdef);
  s4.appendChild(line("", pacts));
  if (ui.msg) s4.appendChild(line("", el("div", ui.err ? "wmsg err" : "note", ui.msg)));
  box.appendChild(s4);
}
function renderBoot(box, f) {
  const s1 = section("开机");
  s1.appendChild(line("", check("autostart", f.autostart, "开机自动启动 DroidExtend")));
  s1.appendChild(line("", check("autoStream", f.autoStream, "开机后自动开始投屏")));
  const w = el("div", "fields");
  w.appendChild(selectBoxWait(f.autoStreamWait));
  s1.appendChild(line("等手机多久", w));
  box.appendChild(s1);

  const s2 = section("关闭窗口");
  const ca = el("div", "rads");
  for (const [v, label] of [["ask", "每次问我"], ["tray", "收进托盘"], ["quit", "直接退出"]]) {
    ca.appendChild(radio("closeAction", v, f.closeAction, label,
      (x) => applySet("closeAction", x)));
  }
  s2.appendChild(line("关闭按钮", ca));
  box.appendChild(s2);

  const s3 = section("退出时对虚拟屏");
  const off = el("div", "rads");
  for (const it of (f.vddOffModeList || [])) {
    off.appendChild(radio("vddOffMode", it.v, f.vddOffMode, it.zh,
      (x) => applySet("vddOffMode", x)));
  }
  s3.appendChild(line("", off));
  box.appendChild(s3);

  const sLog = section("日志");
  sLog.appendChild(line("", check("logVerbose", f.logVerbose, "完整日志（包含诊断和鼠标绘制细节）")));
  sLog.appendChild(line("", el("div", "note",
    "关闭时只记录与 2.x 版一致的常规日志；排查问题时再打开，日志会详细记录采集、画面与鼠标绘制细节。")));
  box.appendChild(sLog);
}
function selectBoxWait(cur) {
  const d = el("div", "sel");
  d.dataset.k = "autoStreamWait";
  d.appendChild(el("b", null, waitLabel(cur)));
  d.appendChild(el("i", "caret"));
  return d;
}
function renderNotify(box, f) {
  const s1 = section("Windows 通知");
  s1.appendChild(line("", check("notify", (f.notify || {}).master,
    "用系统通知告诉我这些事",
    (on) => Object.assign({}, (f.notify || {}), { master: on }))));
  const kinds = [["stream", "开机自动投屏开始"], ["manual", "我按开始投屏"],
    ["fail", "投屏失败或中断"], ["driver", "虚拟显示器驱动事件"],
    ["update", "有新版本"], ["apk", "手机端 App 需要更新"], ["misc", "其它"]];
  for (const [k, label] of kinds) {
    const c = document.createElement("input");
    c.type = "checkbox";
    c.checked = !!(f.notify || {})[k];
    c.onchange = () => {
      const nv = Object.assign({}, f.notify || {});
      nv[k] = c.checked;
      applySet("notify", nv);
    };
    const d = el("label", "chk");
    d.appendChild(c);
    d.appendChild(el("span", null, label));
    s1.appendChild(line("", d));
  }
  s1.appendChild(line("", check("announceNotify", f.announceNotify, "新公告时发送 Windows 通知")));
  const btns = el("div", "btns");
  const t = el("button", "btn ghost", "发一条测试通知");
  t.onclick = () => call("act", "testNotify");
  btns.appendChild(t);
  const sys = el("button", "btn ghost", "Windows 通知设置");
  sys.onclick = () => call("act", "open_url", { url: "ms-settings:notifications" });
  btns.appendChild(sys);
  s1.appendChild(line("", btns));
  s1.appendChild(line("系统", el("div", "note",
    "新公告会在启动后自动弹出，并通过 Windows 通知再提醒一次。如果没看到系统通知，请到 Windows 通知设置里确认 DroidExtend 的通知已开启、勿扰模式已关闭。")));
  box.appendChild(s1);
}
function renderLook(box, f) {
  const s1 = section("颜色");
  const t = el("div", "rads");
  for (const [v, label] of [["auto", "跟随系统"], ["light", "浅色"], ["dark", "深色"]]) {
    t.appendChild(radio("theme", v, f.theme, label,
      (x) => applySet("theme", x)));
  }
  s1.appendChild(line("", t));
  box.appendChild(s1);
}
function renderManual(box, f) {
  const s1 = section("上手三步");
  const steps = el("div", "note");
  steps.innerHTML =
    "1. 手机或平板上装好 DroidExtend App —— 第一次连接时电脑会自动装。<br>" +
    "2. 用 USB 数据线连到电脑，手机上允许 USB 调试。<br>" +
    "3. 点「开始投屏」。虚拟显示器驱动没装过的话，先在「设备」页装一次。";
  s1.appendChild(line("", steps));
  box.appendChild(s1);
  const s2 = section("完整说明");
  const n = el("div", "note");
  n.textContent = "画质和延迟怎么取舍、连不上怎么查、触摸反控和托盘的行为，" +
    "都写在完整说明里。";
  s2.appendChild(line("", n));
  const b = el("div", "btns");
  const open = el("button", "btn primary", "打开使用说明");
  open.onclick = () => openDoc("manual");
  const home = el("button", "btn ghost", "项目主页");
  home.onclick = () => call("act", "open_url", { url: "https://github.com/Blank2007/DroidExtend" });
  const iss = el("button", "btn ghost", "反馈问题");
  iss.onclick = () => call("act", "open_url", { url: "https://github.com/Blank2007/DroidExtend/issues" });
  b.append(open, home, iss);
  s2.appendChild(line("", b));
  box.appendChild(s2);
}
function renderAbout(box, f) {
  const ann = (S.snap && S.snap.announcements) || null;
  const annItems = (ann && ann.active) || [];
  const s0 = section("公告");
  if (!ann || !ann.enabled) {
    s0.appendChild(line("", el("div", "note", "公告检查已关闭，可在下方勾选重新开启。")));
  } else if (!annItems.length) {
    s0.appendChild(line("", el("div", "note", annMeta(ann) + " · 暂无公告。")));
  } else {
    const list = el("div", "annabout");
    for (const it of annItems) {
      const row = el("div", "annrow" + (it.read ? "" : " unread"));
      row.appendChild(el("span", "annttl", (it.pinned ? "【置顶】" : "") + (it.title || "")));
      row.appendChild(el("span", "anndate", it.publishedAt || ""));
      list.appendChild(row);
    }
    s0.appendChild(line("", list));
  }
  const b0 = el("div", "btns");
  const openAnn = el("button", "btn ghost", "查看公告");
  openAnn.onclick = () => openAnnouncements(true);
  b0.appendChild(openAnn);
  s0.appendChild(line("", b0));
  s0.appendChild(line("", check("checkAnnouncements", f.checkAnnouncements, "启动时自动检查公告")));
  box.appendChild(s0);
  const s1 = section("版本");
  s1.appendChild(line("程序", "DroidExtend " + ((S.snap && S.snap.version) || "")));
  s1.appendChild(line("手机端", "随程序一起分发，连接时自动安装"));
  const b1 = el("div", "btns");
  const chkOne = el("button", "btn ghost", "检查更新");
  chkOne.onclick = async () => {
    if (chkOne.disabled) return;
    chkOne.disabled = true;
    let r = null;
    try { r = await call("act", "checkUpdate"); } catch (e) { r = null; }
    chkOne.disabled = false;
    if (r === true) { toast("正在检查更新…"); return; }
    // The old host answers false while a check is already running; the Rust
    // host may answer false or an error envelope for an act it does not
    // implement.  Neither is a silent no-op: say so and point at the releases.
    if (r === false) {
      toast("没能检查更新：可能正在检查，或当前宿主不支持在线检查更新。请到发布页手动查看：" + RELEASES_URL);
      return;
    }
    if (r && typeof r === "object") {
      toast("没能检查更新：" + failReason(r) + "。请稍后重试，或到发布页手动查看：" + RELEASES_URL);
      return;
    }
    toast("检查更新失败：宿主没有回应，请稍后重试，或到发布页手动查看：" + RELEASES_URL);
  };
  const log = el("button", "btn ghost", "更新日志");
  log.onclick = () => openDoc("changelog");
  const abt = el("button", "btn ghost", "关于本程序");
  abt.onclick = () => openDoc("about");
  b1.append(chkOne, log, abt);
  s1.appendChild(line("", b1));
  s1.appendChild(line("", check("checkUpdates", f.checkUpdates, "自动检查更新（启动时与连接时）")));
  s1.appendChild(line("", check("checkPrerelease", f.checkPrerelease, "测试版也算上")));
  box.appendChild(s1);
  // Engine process diagnostics (stage 7): state, pid/version/protocol, start
  // time, peak memory/CPU accounting and restart history.
  const eng = S.snap && S.snap.engine;
  const sEng = section("引擎进程");
  if (eng && eng.state) {
    const stateNames = {
      connected: "已连接", starting: "正在启动…", disconnected: "未运行",
      reconnecting: "正在重连…", incompatible: "版本不兼容",
    };
    sEng.appendChild(line("状态", (stateNames[eng.state] || eng.state) + (eng.detail ? "（" + eng.detail + "）" : "")));
    if (eng.pid) {
      sEng.appendChild(line("进程", "PID " + eng.pid + (eng.version ? "，v" + eng.version : "") + (eng.protocol ? "，协议 " + eng.protocol : "")));
    }
    if (eng.started_at_ms) {
      const started = new Date(eng.started_at_ms);
      if (!isNaN(started.getTime())) sEng.appendChild(line("启动时间", started.toLocaleString()));
    }
    if (eng.mem_bytes) sEng.appendChild(line("内存（峰值）", (eng.mem_bytes / 1048576).toFixed(1) + " MB"));
    if (eng.cpu_ms) sEng.appendChild(line("CPU 时间", (eng.cpu_ms / 1000).toFixed(1) + " 秒"));
    if (eng.crashes || eng.restarts) sEng.appendChild(line("重启", "异常退出 " + (eng.crashes || 0) + " 次，重启 " + (eng.restarts || 0) + " 次"));
    if (eng.last_exit) sEng.appendChild(line("上次退出", String(eng.last_exit)));
  } else {
    sEng.appendChild(line("状态", "未连接"));
  }
  box.appendChild(sEng);
  const s2 = section("第三方组件");
  s2.appendChild(line("许可", el("div", "note",
    "本项目代码以 MITNC-1.1（MIT + No Capture）发布；虚拟显示器驱动（MIT）、FFmpeg（GPL）、adb（Apache）等第三方组件保留各自许可，许可原文随程序一起分发。")));
  const b2 = el("div", "btns");
  const lic = el("button", "btn ghost", "第三方组件许可");
  lic.onclick = () => openDoc("license");
  b2.appendChild(lic);
  s2.appendChild(line("", b2));
  box.appendChild(s2);
  const s3 = section("链接");
  const wrap = el("div", "btns col2");
  const LINKS = [["GitHub 仓库", "https://github.com/Blank2007/DroidExtend"],
    ["问题反馈", "https://github.com/Blank2007/DroidExtend/issues"],
    ["最新版本", "https://github.com/Blank2007/DroidExtend/releases"],
    ["使用说明", "https://github.com/Blank2007/DroidExtend#readme"]];
  for (const [label, url] of LINKS) {
    const a = el("button", "btn ghost", label);
    a.onclick = () => call("act", "open_url", { url });
    wrap.appendChild(a);
  }
  s3.appendChild(line("", wrap));
  box.appendChild(s3);
  const s3b = section("目录");
  const dirs = el("div", "btns col2");
  for (const [label, which] of [["打开程序目录", "root"], ["打开配置目录", "config"]]) {
    const b = el("button", "btn ghost", label);
    b.onclick = () => call("act", "openDir", { which });
    dirs.appendChild(b);
  }
  s3b.appendChild(line("", dirs));
  box.appendChild(s3b);
  const s5 = section("隐私与捐赠");
  s5.appendChild(line("条款", el("div", "note",
    "所有数据只在自己的电脑与手机之间经 USB 传输，不收集、不上传任何东西。")));
  const b5 = el("div", "btns");
  const pv = el("button", "btn ghost", "隐私政策与使用条款");
  pv.onclick = () => openDoc("privacy");
  const dn = el("button", "btn ghost", "请作者喝杯奶茶");
  dn.onclick = () => openDonate();
  b5.append(pv, dn);
  s5.appendChild(line("", b5));
  box.appendChild(s5);
  const s4 = section("维护");
  s4.appendChild(line("", el("div", "note",
    "重置会把画面、编码、启动这些参数恢复成默认值，并删掉已保存的设置文件。")));
  const b4 = el("div", "btns");
  const reset = el("button", "btn ghost", "重置设置");
  reset.onclick = () => confirmResetSettings();
  b4.appendChild(reset);
  s4.appendChild(line("", b4));
  box.appendChild(s4);
}

/* -------------------------------------------------------------------- boot */
function bindInputs() {
  // The main window's custom size and the settings page's one are the same two
  // fields, so both carry data-k and this binds whichever is on screen. The
  // main window's inputs survive a page redraw, hence the one-shot marker.
  for (const e of $$("input[data-k]")) {
    if (e.dataset.bound) continue;
    e.dataset.bound = "1";
    e.addEventListener("change", () => applySet(e.dataset.k, e.value));
  }
}
document.addEventListener("mousedown", (e) => {
  if (!e.target.closest("#pop") && !e.target.closest(".sel")) closePop();
});

let appInited = false;
function initApp() {
  if (appInited) return;
  appInited = true;
  adaptNativeHost();
  showView("main");
  // WebView2 hands the focus to the first tabbable element when the page
  // loads -- the settings button -- and Chromium counts focus it did not get
  // from a click as keyboard focus, so the button wore a ring nobody asked
  // for.  Start with nothing focused instead.
  setTimeout(() => {
    const a = document.activeElement;
    if (a && a.blur) a.blur();
  }, 0);
  askTermsIfNeeded().catch(() => { showTermsBlocked("条款检查出错：宿主没有回应。"); });
  bindWindow();
  bindSelects();
  bindInputs();
  bindLinkSwitch();
  $("#btnBack").onclick = () => showView("main");
  $("#btnDone").onclick = () => showView("main");
  $("#btnStart").onclick = () => call("act", "start");
  $("#btnStop").onclick = () => call("act", "stop");
  $("#btnAnn").onclick = () => openAnnouncements(true);
  for (const b of $$(".lact")) {
    b.onclick = async () => {
      const a = b.dataset.act;
      if (a === "clearLog") {
        // Keep S.seq where it is: logs(seq) only returns lines newer than it, so
        // the cleared ones stay gone.  Only the DOM and the local mirror go.
        const body = $("#logBody");
        if (body) body.innerHTML = "";
        S.logCache = [];
        return;
      }
      if (a === "copyLog") {
        const text = $("#logBody").innerText;
        try { await navigator.clipboard.writeText(text); } catch (e) {}
        return;
      }
      if (a === "saveLog") {
        if (b.disabled) return;
        b.disabled = true;
        let r = null;
        try { r = await call("act", "saveLog"); } catch (e) { r = null; }
        b.disabled = false;
        const saved = saveLogReport(r);
        if (saved.ok) toast(saved.path ? ("日志已保存：" + saved.path) : "日志已保存。");
        else toast("保存日志失败" + (saved.error ? "：" + saved.error : "") + "。");
        return;
      }
      const lg = $(".logwrap");
      const on = lg.classList.toggle("expanded");
      b.textContent = on ? "收起 ▴" : "展开 ▾";
      return;
    };
  }
  pump();
  setInterval(pump, 400);
}
window.addEventListener("pywebviewready", initApp);
/* The dx-shell shim marks document.body with class "native-titlebar" on
   DOMContentLoaded and may never fire pywebviewready.  Boot on DOM ready (or
   load) whenever a native-host marker is present; the old pywebview host has
   none of those markers, so it still waits for its own pywebviewready event.
   initApp() is idempotent, so whichever arrives first wins. */
function bootNativeHost() {
  setTimeout(() => {
    adaptNativeHost();
    if (!appInited && isNativeHost()) initApp();
  }, 0);
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bootNativeHost);
else bootNativeHost();
window.addEventListener("load", bootNativeHost);
/* saveLog's answer differs by host: the old Python bridge returns the saved
   path (or ""), the Rust host returns {ok, path}.  Accept both, and never
   report success for an empty answer. */
function saveLogReport(r) {
  if (r === true) return { ok: true, path: "", error: "" };
  if (typeof r === "string") return r ? { ok: true, path: r, error: "" }
                                      : { ok: false, path: "", error: "" };
  if (r && typeof r === "object") {
    const path = r.path || r.file || "";
    const ok = r.ok === true || (r.ok === undefined && !!path);
    return { ok: ok, path: path, error: String(r.error || r.message || r.code || "") };
  }
  return { ok: false, path: "", error: "" };
}

/* First run: the terms, drawn in the page instead of a Tk window.  This is the
   one dialog nobody can click past -- agreeing is what lets the program run.
   It fails closed: acceptTerms must answer true, and a snapshot that does not
   say whether the terms were accepted is never read as a yes. */
let termsWrap = null;

function termsState(snap) {
  if (!snap || snap.error) return "unavailable";
  if (typeof snap.terms !== "boolean") return "unavailable";
  return snap.terms ? "pending" : "accepted";
}

async function askTermsIfNeeded() {
  if (termsWrap && termsWrap.isConnected) return;
  let snap = await call("snapshot");
  let st = termsState(snap);
  if (st === "unavailable") {
    // One retry: the first snapshot can race the host's start-up.
    snap = await call("snapshot");
    st = termsState(snap);
  }
  if (st === "unavailable") {
    showTermsBlocked("宿主没有明确回答是否已经同意使用条款（snapshot 缺少 terms）。");
    return;
  }
  if (st === "accepted") return;
  const d = await call("act", "privacy");
  showTermsModal(d, "");
}

function showTermsModal(d, errText) {
  if (termsWrap && termsWrap.isConnected) termsWrap.remove();
  const wrap = el("div", "modal");
  termsWrap = wrap;
  const box = el("div", "box big");
  box.appendChild(el("div", "ttl", (d && d.title) || "使用条款与隐私说明"));
  box.appendChild(el("div", "msg", "第一次使用前请读一遍。同意后不会再问。"));
  const body = el("div", "docbody");
  body.textContent = (d && d.body) || "";
  box.appendChild(body);
  const err = el("div", "err hidden");
  box.appendChild(err);
  const acts = el("div", "acts");
  const no = el("button", "btn ghost", "不同意，退出");
  no.onclick = () => call("act", "quit");
  const yes = el("button", "btn primary", "同意并继续");
  yes.onclick = async () => {
    if (yes.disabled) return;
    yes.disabled = true;
    no.disabled = true;
    let r = null;
    try { r = await call("act", "acceptTerms"); } catch (e) { r = null; }
    if (r === true) {
      wrap.remove();
      if (termsWrap === wrap) termsWrap = null;
      return;
    }
    // Fail closed: a false / missing answer keeps the dialog up.  Nothing past
    // this box is reachable until the host confirms.
    yes.disabled = false;
    no.disabled = false;
    err.textContent = r === false
      ? "没有记下同意：宿主拒绝了 acceptTerms。请重试；一直失败的话请退出并重新启动程序。"
      : (r && typeof r === "object"
        ? "没有记下同意：" + failReason(r) + "。请重试；一直失败的话请退出并重新启动程序。"
        : "没有记下同意：宿主没有回应 acceptTerms。请重试；一直失败的话请退出并重新启动程序。");
    err.classList.remove("hidden");
  };
  acts.append(no, yes);
  box.appendChild(acts);
  wrap.appendChild(box);
  // Clicking the backdrop must not dismiss the terms.
  wrap.onmousedown = (e) => { if (e.target === wrap) e.preventDefault(); };
  document.body.appendChild(wrap);
  if (errText) {
    err.textContent = errText;
    err.classList.remove("hidden");
  }
}

function showTermsBlocked(reason) {
  if (termsWrap && termsWrap.isConnected) return;
  const wrap = el("div", "modal");
  termsWrap = wrap;
  const box = el("div", "box");
  box.appendChild(el("div", "ttl", "无法确认使用条款状态"));
  box.appendChild(el("div", "msg", "程序没有明确回答是否已经同意使用条款，因此先不继续。"));
  const err = el("div", "err");
  err.textContent = reason || "宿主没有回应。";
  box.appendChild(err);
  const acts = el("div", "acts");
  const no = el("button", "btn ghost", "退出");
  no.onclick = () => call("act", "quit");
  const retry = el("button", "btn primary", "重试");
  retry.onclick = async () => {
    if (retry.disabled) return;
    retry.disabled = true;
    err.textContent = "正在重新检查…";
    wrap.remove();
    if (termsWrap === wrap) termsWrap = null;
    try { await askTermsIfNeeded(); }
    catch (e) { showTermsBlocked("重新检查失败：" + ((e && e.message) || e)); }
  };
  acts.append(no, retry);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) e.preventDefault(); };
  document.body.appendChild(wrap);
}

/* The X.  "Ask" is the default, and the answer is remembered on request.
   The host can call this at any time (caption X, tray, keyboard), so the box
   is a singleton -- a second call only focuses the first copy -- and it has a
   safety timeout: an unanswered question falls back to "keep in tray" rather
   than blocking the window.  Backdrop / Cancel only close the card. */
const ASK_CLOSE_TIMEOUT_MS = 15000;
let askCloseState = null;   // { wrap, timer }

function askClose() {
  if (askCloseState && askCloseState.wrap && askCloseState.wrap.isConnected) {
    const b = askCloseState.wrap.querySelector(".acts .btn.primary");
    if (b && b.focus) b.focus();
    return;
  }
  const wrap = el("div", "modal");
  const box = el("div", "box");
  box.appendChild(el("div", "ttl", "关闭 DroidExtend"));
  box.appendChild(el("div", "msg", "要把窗口收进托盘（投屏继续），还是直接退出？"));
  const opt = el("label", "chk opt");
  const cb = document.createElement("input");
  cb.type = "checkbox";
  opt.appendChild(cb);
  opt.appendChild(el("span", null, "记住这个选择"));
  box.appendChild(opt);
  const acts = el("div", "acts");
  let timer = 0;
  const finish = (how, fromUser) => {
    if (!wrap.isConnected) return;
    clearTimeout(timer);
    wrap.remove();
    if (askCloseState && askCloseState.wrap === wrap) askCloseState = null;
    if (how === "cancel") return;   // only close the card: no win/act call
    if (fromUser && cb.checked) call("act", "set", { field: "closeAction", value: how === "quit" ? "quit" : "tray" });
    if (how === "quit") call("act", "quit");
    else call("win", "tray");
  };
  const cancel = el("button", "btn ghost", "取消");
  cancel.onclick = () => finish("cancel", false);
  const tray = el("button", "btn ghost", "收进托盘");
  tray.onclick = () => finish("tray", true);
  const quit = el("button", "btn primary", "退出");
  quit.onclick = () => finish("quit", true);
  acts.appendChild(cancel); acts.appendChild(tray); acts.appendChild(quit);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) finish("cancel", false); };
  document.body.appendChild(wrap);
  timer = setTimeout(() => finish("tray", false), ASK_CLOSE_TIMEOUT_MS);
  askCloseState = { wrap, timer };
  if (quit.focus) quit.focus();
}

// The Rust host looks for both names in its close callback.
window.__dxAskClose = window.askClose;

/* Long text -- manual, changelog, about, licences -- in a reader of its own.
   The Tk build opened a Toplevel with a Text widget for each; the page draws
   the same words here, in the same grey. */
async function openDoc(which) {
  const d = which === "privacy" ? await call("act", "privacy")
    : await call("act", "doc", { which });
  if (!d || !d.body) return;
  const wrap = el("div", "modal");
  const box = el("div", "box big");
  const head = el("div", "dh");
  head.appendChild(el("div", "ttl", d.title || ""));
  const x = el("button", "wbtn close", "✕");
  x.onclick = () => wrap.remove();
  head.appendChild(x);
  box.appendChild(head);
  const body = el("div", "docbody");
  body.textContent = d.body;
  box.appendChild(body);
  const acts = el("div", "acts");
  for (const [label, url] of (d.links || [])) {
    const b = el("button", "btn ghost", label);
    b.onclick = () => call("act", "open_url", { url });
    acts.appendChild(b);
  }
  const close = el("button", "btn primary", "关闭");
  close.onclick = () => wrap.remove();
  acts.appendChild(close);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) wrap.remove(); };
  document.body.appendChild(wrap);
}

/* The one place the program asks for money -- a tab of text and two QR codes,
   the same offer the Tk build put behind Help.  Nothing here is on the way of
   the stream. */
function openDonate() {
  const wrap = el("div", "modal");
  const box = el("div", "box big");
  const head = el("div", "dh");
  head.appendChild(el("div", "ttl", "请作者喝杯奶茶"));
  const x = el("button", "wbtn close", "✕");
  x.onclick = () => wrap.remove();
  head.appendChild(x);
  box.appendChild(head);
  const msg = el("div", "msg");
  msg.textContent = "DroidExtend 免费、没有广告、没有内购、没有功能锁，代码全在 GitHub 上。"
    + "如果它帮你省下了一块便携屏，或者只是觉得好用，可以请作者喝一杯奶茶，"
    + "或者资助一点 token —— 这个项目确实是 AI 写的，token 就是它的电费。"
    + "不捐也完全没问题，功能一个都不会少。";
  box.appendChild(msg);
  const row = el("div", "qr");
  for (const [file, label] of [["assets/donate-wechat.png", "微信支付"],
                               ["assets/donate-alipay.png", "支付宝"]]) {
    const cell = el("div", "qrc");
    const img = el("img");
    img.src = file;
    img.alt = label;
    cell.appendChild(img);
    cell.appendChild(el("div", "qrcap", label));
    row.appendChild(cell);
  }
  box.appendChild(row);
  const acts = el("div", "acts");
  const ok = el("button", "btn primary", "关闭");
  ok.onclick = () => wrap.remove();
  acts.appendChild(ok);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) wrap.remove(); };
  document.body.appendChild(wrap);
}

/* The program wants to replace the app on the phone and needs a yes.  The
   thread that asked is waiting on this answer, so the box has no close button:
   both buttons answer, and the timeout in Python eventually answers for us. */
let askSeen = 0;
function offerAsk(a) {
  if (!a || !a.id || a.id === askSeen) return;
  if (!document.getElementById("btnStart")) return;
  askSeen = a.id;
  const p = a.payload || {};
  const wrap = el("div", "modal");
  const box = el("div", "box big");
  box.appendChild(el("div", "ttl", "手机端 App 需要更新"));
  const msg = el("div", "msg");
  msg.textContent = "手机上是 " + (p.old || "旧版本") + "，程序里带的是 "
    + (p.name || p.new || "新版本") + "。更新会先卸载旧版本再装，手机上的偏好设置不会丢。";
  box.appendChild(msg);
  const acts = el("div", "acts");
  const dropFocus = () => {
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  };
  const no = el("button", "btn ghost", "这次不更新");
  no.onclick = () => {
    wrap.remove();
    dropFocus();
    call("act", "answer", { id: a.id, ok: false });
  };
  const yes = el("button", "btn primary", "更新");
  yes.onclick = () => {
    wrap.remove();
    dropFocus();
    call("act", "answer", { id: a.id, ok: true });
  };
  acts.append(no, yes);
  box.appendChild(acts);
  wrap.appendChild(box);
  document.body.appendChild(wrap);
  // Put focus inside the question and drop it on close, so the dialog is
  // keyboard-reachable without leaving a ring on the page behind it.
  if (yes.focus) yes.focus();
}

/* --------------------------------------------------------- announcements */
/* Repository announcements: the host fetches announcements.json from GitHub
   and hands the visible entries over in snap.announcements.  The title bar
   carries a button with a red dot while anything is unseen; opening the
   reader marks the visible entries read, and "刷新公告" asks the host to fetch
   again.  The About page shows the same list in its own section. */
let annModal = null;        // { wrap, meta, list, refresh } while the reader is open
let annReadSent = "";       // "id@fetchedAt" markers already asked to mark read
let annPending = false;     // a manual check was started and is being waited on
let annSig = "";            // last list/status signature for the About page
let annAutoSeen = "";       // unseen id set already auto-opened in this run

const ANN_LEVEL = { info: "", important: "重要", warning: "注意" };

function annDate(unix) {
  if (!unix) return "";
  try { return new Date(unix * 1000).toLocaleString(); } catch (e) { return ""; }
}

function annMeta(a) {
  if (!a) return "";
  if (a.busy) return "正在检查公告…";
  if (a.lastError) return "上次检查失败：" + a.lastError;
  if (!a.lastCheck) return "尚未检查";
  return "上次检查：" + annDate(a.lastCheck);
}

function renderAnnDot(a) {
  const dot = $("#annDot");
  if (dot) dot.classList.toggle("hidden", !(a && a.unseen > 0));
}

function annItemEl(it) {
  const d = el("div", "annitem" + (it.read ? "" : " unread"));
  const h = el("div", "annhead");
  if (it.pinned) h.appendChild(el("span", "anntag pin", "置顶"));
  if (it.level && it.level !== "info") h.appendChild(el("span", "anntag " + it.level, ANN_LEVEL[it.level] || it.level));
  if (!it.read) h.appendChild(el("span", "anntag new", "未读"));
  h.appendChild(el("span", "annttl", it.title || ""));
  d.appendChild(h);
  if (it.publishedAt) d.appendChild(el("div", "anndate", "发布于 " + it.publishedAt));
  const body = el("div", "annbody");
  body.textContent = it.body || "";
  d.appendChild(body);
  const acts = el("div", "annacts");
  if (it.link) {
    const go = el("button", "btn ghost", it.linkText || "查看详情");
    go.onclick = () => call("act", "open_url", { url: it.link });
    acts.appendChild(go);
  }
  if (acts.children.length) d.appendChild(acts);
  return d;
}

function closeAnnouncements() {
  if (annModal) { annModal.wrap.remove(); annModal = null; }
}

function renderAnnModal(a) {
  if (!annModal) return;
  const { meta, list, refresh } = annModal;
  meta.textContent = annMeta(a) + (a && !a.enabled ? "（公告检查已在设置中关闭）" : "");
  meta.classList.toggle("err", !!(a && a.lastError && !a.busy));
  const busy = !!(a && a.busy);
  refresh.disabled = busy;
  refresh.classList.toggle("busy", busy);
  list.innerHTML = "";
  const items = (a && a.active) || [];
  if (annModal.readAll) {
    annModal.readAll.disabled = !items.some((it) => !it.read);
  }
  if (!items.length) {
    list.appendChild(el("div", "annempty", "暂无公告。有新消息时会显示在这里。"));
    return;
  }
  for (const it of items) list.appendChild(annItemEl(it));
}

async function refreshAnnouncements(btn) {
  if (btn && btn.disabled) return;
  if (btn) { btn.disabled = true; btn.classList.add("busy"); }
  let r = null;
  try { r = await call("act", "checkAnnouncements"); } catch (e) { r = null; }
  if (r === true) { annPending = true; await pump(); return; }
  if (btn) { btn.disabled = false; btn.classList.remove("busy"); }
  toast("没能刷新公告：" + failReason(r, "可能正在检查，稍后再试") + "。");
}

function openAnnouncements(byUser) {
  if (annModal) closeAnnouncements();
  const wrap = el("div", "modal");
  const box = el("div", "box big annbox");
  const head = el("div", "dh");
  head.appendChild(el("div", "ttl", "公告"));
  const x = el("button", "wbtn close", "✕");
  x.onclick = closeAnnouncements;
  head.appendChild(x);
  box.appendChild(head);
  const meta = el("div", "annmeta");
  box.appendChild(meta);
  const list = el("div", "annlist");
  box.appendChild(list);
  const acts = el("div", "acts");
  const readAll = el("button", "btn ghost", "一键已读");
  readAll.onclick = () => markAllAnnouncementsRead(readAll);
  acts.appendChild(readAll);
  const refresh = el("button", "btn ghost", "刷新公告");
  refresh.onclick = () => refreshAnnouncements(refresh);
  acts.appendChild(refresh);
  const close = el("button", "btn primary", "关闭");
  close.onclick = closeAnnouncements;
  acts.appendChild(close);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) closeAnnouncements(); };
  document.body.appendChild(wrap);
  annModal = { wrap, meta, list, refresh, readAll, byUser: !!byUser };
  const a = S.snap && S.snap.announcements;
  renderAnnModal(a);
  if (byUser) markAnnouncementsRead(a);
}

async function markAllAnnouncementsRead(btn) {
  if (btn && btn.disabled) return;
  const a = S.snap && S.snap.announcements;
  const unread = ((a && a.active) || []).filter((it) => !it.read);
  if (!unread.length) return;
  if (btn) { btn.disabled = true; btn.classList.add("busy"); }
  for (const it of unread) {
    try {
      const key = it.id + "@" + (a.fetchedAt || 0);
      annReadSent = (annReadSent + "|" + key + "|").slice(-4000);
      await call("act", "readAnnouncement", { id: it.id });
    } catch (e) { /* keep going: the next one may still work */ }
  }
  await pump();
  if (btn) btn.classList.remove("busy");
}

/* Only clicking the Announcements button (or "View announcements" on the
   About page) marks items read; the automatic popup does not, so the red dot
   stays until the user opens the reader themselves.  The id@fetchedAt marker
   keeps a poll from asking again while the host is still saving the first
   request. */
function markAnnouncementsRead(a) {
  if (!annModal || !a || !a.active) return;
  for (const it of a.active) {
    if (it.read) continue;
    const key = it.id + "@" + (a.fetchedAt || 0);
    if (annReadSent.indexOf("|" + key + "|") >= 0) continue;
    annReadSent = (annReadSent + "|" + key + "|").slice(-4000);
    call("act", "readAnnouncement", { id: it.id }).catch(() => {});
  }
}

function pumpAnn(s) {
  const a = s && s.announcements;
  if (!a) return;
  renderAnnDot(a);
  if (annModal) {
    renderAnnModal(a);
  }
  if (annPending && !a.busy) {
    annPending = false;
    toast(a.lastError ? ("刷新公告失败：" + a.lastError) : "公告已刷新。");
  }
  /* New announcements: the host sets a.auto once per unseen id set; open the
     reader as soon as no other dialog is in front of the user.  This automatic
     popup leaves items unread; the dot clears only after a user click on the
     Announcements button (see openAnnouncements). */
  if (a.enabled && a.auto && a.unseen > 0 && !annModal && !document.querySelector(".modal")
      && document.getElementById("btnStart")) {
    const key = (a.active || []).filter((it) => !it.read).map((it) => it.id).join(",");
    if (key && annAutoSeen !== key) {
      annAutoSeen = key;
      openAnnouncements(false);
    }
  }
  const sig = JSON.stringify([a.enabled, a.active, a.lastError, a.busy, a.lastCheck]);
  if (sig !== annSig) {
    annSig = sig;
    if (S.view === "settings" && S.page === "about") renderPage();
  }
}

/* ---------------------------------------------------------------- updates */
/* The start-up check lands here as snap.update; the download reports its own
   progress in snap.upd.  Both are plain data, so a poll is all the plumbing. */
let updModal = null;      // the box we opened, so progress can land inside it
let updMsgAt = 0;

function updProgress(u) {
  if (!u || !u.state) return "";
  const done = u.done || 0, total = u.total || 0;
  const mb = (done / 1048576).toFixed(1), tb = (total / 1048576).toFixed(1);
  const pct = total ? Math.min(100, done * 100 / total).toFixed(0) : "0";
  if (u.state === "downloading") return "正在下载 " + mb + " / " + tb + " MB（" + pct + "%）";
  if (u.state === "installing") return "下载完成，正在启动安装程序…";
  if (u.state === "quitting") return "安装程序已启动，程序即将退出…";
  if (u.state === "error") return "没有装成：" + (u.error || "未知原因");
  return "";
}

function pumpUpd(s) {
  const u = s.upd;
  if (updModal && updModal.isConnected) {
    const n = updModal.querySelector(".updnote");
    const bar = updModal.querySelector(".updbar");
    const fill = updModal.querySelector(".updbar > i");
    const txt = updProgress(u);
    if (bar && n && txt) { bar.classList.remove("hidden"); n.classList.remove("hidden"); }
    if (n && txt) n.textContent = txt;
    const state = (u && u.state) || "";
    const err = state === "error";
    if (n) n.classList.toggle("err", err);
    if (fill && u) fill.style.width = (u.total ? Math.min(100, u.done * 100 / u.total) : 0) + "%";
    const acts = updModal.querySelectorAll(".acts button");
    const retry = updModal.querySelector('[data-role="retry"]');
    const busy = state === "downloading" || state === "installing" || state === "quitting";
    const pending = updModal.dataset.installPending === "1";
    if (err) {
      // An error is not a dead end: if nothing is pending, every button is usable
      // again and "重试" is shown next to "打开下载页".
      if (pending) {
        acts.forEach((b) => { b.disabled = true; });
      } else {
        acts.forEach((b) => { b.disabled = false; b.classList.remove("hidden"); });
        if (retry) retry.classList.remove("hidden");
      }
    } else if (busy) {
      updModal.dataset.installPending = "";
      acts.forEach((b) => { b.disabled = true; });
      if (retry) retry.classList.add("hidden");
    } else if (pending) {
      acts.forEach((b) => { b.disabled = true; });
    } else {
      acts.forEach((b) => { b.disabled = false; });
    }
  }
  const m = s.updMsg;
  if (m && m.at && m.at !== updMsgAt) { updMsgAt = m.at; toast(m.text); }
}

function toast(text) {
  let t = document.getElementById("toast");
  if (!t) { t = el("div", "", ""); t.id = "toast"; t.className = "toast"; document.body.appendChild(t); }
  t.textContent = text;
  t.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => t.classList.add("hidden"), 4600);
}

/* A newer release exists: the Tk build popped a box, so does this one. The
   background check offers a version once per run; a manual check stamps its
   answer with `at`, so its result always pops -- even for a version that was
   already offered and dismissed. */
let updSeen = "";
let updSeenAt = 0;
function offerUpdate(u) {
  if (!u || !u.latest) return;
  const at = u.at || 0;
  if (u.latest === updSeen && at <= updSeenAt) return;
  if (!document.getElementById("btnStart")) return;
  updSeen = u.latest;
  updSeenAt = at;
  const wrap = el("div", "modal");
  const box = el("div", "box big");
  box.appendChild(el("div", "ttl", "有新版本 v" + u.latest + (u.pre ? "（测试版）" : "")));
  const msg = el("div", "msg");
  msg.textContent = "当前是 v" + ((S.snap && S.snap.version) || "") + "。";
  box.appendChild(msg);
  if (u.notes) {
    const body = el("div", "docbody");
    body.textContent = u.notes;
    box.appendChild(body);
  }
  const bar = el("div", "updbar hidden");
  bar.appendChild(document.createElement("i"));
  box.appendChild(bar);
  const note = el("div", "updnote hidden");
  box.appendChild(note);
  const acts = el("div", "acts");
  const dlUrl = (u.setup || {}).url || "";
  const pageUrl = u.url || dlUrl || RELEASES_URL;
  const later = el("button", "btn ghost", "以后再说");
  later.onclick = () => { wrap.remove(); updModal = null; };
  acts.appendChild(later);
  if (u.url) {
    const go = el("button", "btn ghost", "打开下载页");
    go.dataset.role = "site";
    go.onclick = () => { call("act", "open_url", { url: u.url }); wrap.remove(); updModal = null; };
    acts.appendChild(go);
  }
  const retry = el("button", "btn ghost hidden", "重试");
  retry.dataset.role = "retry";
  let dl = null;
  if (dlUrl) {
    dl = el("button", "btn primary", "下载并安装");
    dl.dataset.role = "install";
    acts.appendChild(dl);
  }
  acts.appendChild(retry);
  // installUpdate returns true when the download thread started and false when
  // it refused (busy, no update info, no setup URL, or the host does not
  // implement it).  A refusal used to leave the buttons disabled forever; now
  // every button comes back, the reason is shown, and "重试" + the download
  // page stay available.
  const start = async (btn) => {
    if (!btn || btn.disabled) return;
    btn.disabled = true;
    wrap.dataset.installPending = "1";
    retry.classList.add("hidden");
    note.classList.remove("hidden");
    note.classList.remove("err");
    note.textContent = "正在准备下载…";
    let r = false;
    try { r = await call("act", "installUpdate"); } catch (e) { r = false; }
    if (r === true) return;   // the poll takes it from here (upd.state)
    wrap.dataset.installPending = "";
    btn.disabled = false;
    later.disabled = false;
    retry.classList.remove("hidden");
    retry.disabled = false;
    note.classList.add("err");
    note.textContent = "没能开始安装：" + failReason(r, "宿主没有接受安装请求（可能正在下载、缺少安装包地址）")
      + "。可以点「重试」或「打开下载页」，或访问 " + pageUrl + " 手动下载。";
    toast("没能开始安装，请重试或手动下载：" + pageUrl);
  };
  retry.onclick = () => start(retry);
  if (dl) dl.onclick = () => start(dl);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) { wrap.remove(); updModal = null; } };
  document.body.appendChild(wrap);
  updModal = wrap;
}

/* Resetting drops the saved settings file and every page reloads its defaults.
   The page asks first in its own box, so "取消" never sends an act at all.  On
   the old pywebview host, bridge.act("resetSettings") runs _reset_settings(),
   which shows pywebview's own confirmation dialog before deleting the file and
   always answers True; that second prompt is harmless (asked twice) and the
   old bridge cannot be changed from the page. */
function confirmResetSettings() {
  const wrap = el("div", "modal");
  const box = el("div", "box");
  box.appendChild(el("div", "ttl", "重置设置"));
  box.appendChild(el("div", "msg pre", "把界面上的参数恢复成默认值，并删掉已保存的设置文件。\n\n继续吗？"));
  const err = el("div", "err hidden");
  box.appendChild(err);
  const acts = el("div", "acts");
  const cancel = el("button", "btn ghost", "取消");
  cancel.onclick = () => wrap.remove();
  const ok = el("button", "btn primary", "重置");
  ok.onclick = async () => {
    if (ok.disabled) return;
    ok.disabled = true;
    cancel.disabled = true;
    err.classList.add("hidden");
    let r = null;
    try { r = await call("act", "resetSettings"); } catch (e) { r = null; }
    if (r === true) {
      wrap.remove();
      toast("设置已重置。");
      await refreshAfterReset();
      return;
    }
    ok.disabled = false;
    cancel.disabled = false;
    err.textContent = r === false
      ? "重置失败：宿主没有执行重置（可能正在投屏或停止中）。请稍后重试。"
      : (r && typeof r === "object"
        ? "重置失败：" + failReason(r) + "。请稍后重试。"
        : "重置失败：宿主没有回应。请稍后重试。");
    err.classList.remove("hidden");
  };
  acts.append(cancel, ok);
  box.appendChild(acts);
  wrap.appendChild(box);
  wrap.onmousedown = (e) => { if (e.target === wrap) wrap.remove(); };
  document.body.appendChild(wrap);
  if (ok.focus) ok.focus();
}

/* After a successful reset, re-read the snapshot so the language/theme and
   every page are redrawn from the new defaults.  The old host's theme_frame
   sync is still driven by act("set", theme) in the bridge, so this only
   re-applies what the snapshot says; it never sends another set. */
async function refreshAfterReset() {
  // The unsaved port draft and any pending link switch belong to the old
  // settings; the snapshot that follows carries the defaults now.
  S.ports = null;
  S.linkPending = null;
  let snap = await call("snapshot");
  if (!snap || snap.error) snap = await call("snapshot");
  if (snap && !snap.error) {
    S.snap = snap;
    renderMain(snap);
    offerUpdate(snap.update);
    offerAsk(snap.ask);
    pumpUpd(snap);
    pumpAnn(snap);
  } else {
    toast("设置已重置，但暂时读不到新的状态，稍后会自动重试。");
  }
  if (S.view === "settings") renderNav();
}
