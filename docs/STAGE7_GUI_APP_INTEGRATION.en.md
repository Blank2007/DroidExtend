# DroidExtend Stage 7 Acceptance Report: Rust Native GUI (dx-shell) and Application Integration

> **Branch**: `stage7-merge` (worktree `D:\probe_test\droid-extend-s7merge`, based on main tree `d6e7d25` plus the stage 7 changes from `stage7-rust` / `s7rs`)
> **Date**: 2026-12-19 (worktree merged 05:18 +08:00; frozen debug candidate verified 04:57–05:18)
> **Verdict**: **PASS within the Stage 7 frozen boundary** (debug build; real-window and real-device mirror regression passed; 1,243 Rust tests, 63 Python tests; no open BLOCKER/MAJOR)
> **Chinese companion**: the Chinese acceptance report is authored in parallel; this document mirrors its structure and facts.
> **Evidence**: [implementation record](evidence/stage7/implementation.md) (23,918 B); [GUI report](evidence/stage7/gui/report.json) (12,675 B, SHA-256 `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C`); [screenshots](evidence/stage7/gui/screenshots/) (53 files); related: [Stage 6 report](STAGE6_INPUT_AND_TOUCH.en.md), [ADR.en.md](ADR.en.md) (ADR-010, ADR-011, ADR-008).
> **Release status**: `v3.0.0-beta.8` has not been published yet. Release facts are unknown and left as explicit placeholders ("To be filled in after release" / `[[RELEASE_FACTS]]`); no commit, tag or asset hash is pre-filled.

## 1. Scope and DoD

### 1.1 Verdict summary

- **PASS (Stage 7 frozen boundary)**: the Rust native GUI (`rust/dx-shell`, tao 0.38 + wry 0.58 WebView2, custom protocol `dx://localhost`, native DWM title bar, hand-written `Shell_NotifyIconW` tray, single instance, session hook, close state machine) and its `dx-app gui` integration (`HostBackend` implementing 23 of 28 acts, 5 explicit `Unimplemented`) passed all gates and the real-window / real-device matrix.
- **Frozen object**: debug `dx-app.exe`, 8,319,488 B, mtime 2026-12-19 04:57:29, SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C` (built with `cargo build -p dx-app --offline` from `s7rs-target`, including the Stage 7 geometry fix and the `doc_value` version fix).
- **Scope boundary**: `dx-app gui` is **opt-in**. The beta.8 default host is still the old pywebview `DroidExtend.exe`; the default switch (and removal of Python) is Stage 10. No code, evidence or other file was modified by this report.

### 1.2 In scope and out of scope

| Area | In scope (Stage 7) | Out of scope (later stage) |
| --- | --- | --- |
| GUI shell | `dx-shell` crate: window, WebView2, bridge, close state machine, tray, single instance, session hook; `dx-app gui` subcommand + `HostBackend` (23 acts) | Switching the default host from pywebview to `dx-app gui` and removing the Python path (Stage 10) |
| Updates | `checkUpdate` / `installUpdate` explicitly return `E_UNIMPLEMENTED`; frontend shows retryable / manual-download hint | Online update (ADR-008, Stage 9) |
| Devices / display | Device, mirror streaming, touch integration, test notify, cleanup through existing dx-session / dx-adb / dx-media / dx-display modules | extend mode / VDD installation flow on real hardware (Stage 4 dx-display already verified; this host environment cannot elevate — see §8.1); USB driver install, link speed, cursor check (explicit `Unimplemented`) |
| Frontend | s7fe fixed web assets (`app.js` +454/−62 lines: close/ask/reset/update dead ends, terms fail-closed, log polling) embedded into the shell | New feature pages |
| Release | Debug build validation only | Release build, installer, auto_release / GitHub release (beta.8), code signing |

### 1.3 DoD comparison

| DoD / audit item | Delivery and status | Evidence |
| --- | --- | --- |
| Audit Stage 7: Rust native GUI host (tao + wry WebView2), ADR-010 fallback to native DWM title bar | Delivered: `dx-shell` 11 source files + `examples/shell_smoke.rs`; `dx-app/src/cli/gui.rs` (3,015 lines in the merge worktree) + `HostBackend` | [implementation.md](evidence/stage7/implementation.md) §1–§2; report.json `frozen_artifacts` |
| Bridge compatibility with the old web frontend (28 acts, 29 `set` fields, snapshot 29 fields, ICP envelope) | Delivered and frozen: `bridge.rs`, `shim.js` (`window.pywebview.api` shim + `pywebviewready` event); unknown act keeps old false semantics | §3; `tests/test_webui_stage7.py` 63 OK |
| Close state machine: askClose / cancel / tray / quit / 15 s timeout / remember choice | Delivered: `close.rs` (`DEFAULT_ASK_TIMEOUT_MS = 15000`, 8 unit tests) + frontend `askClose()`; verified in real window (W2, W6) | report.json W2/W6; screenshots `t6_*`, `t7z_askclose.png` |
| Tray, single instance, session hook (power) | Delivered: `tray.rs` (hand-written `Shell_NotifyIconW`), `single.rs` (mutex `Local\DroidExtend.SingleInstance`), `winhook.rs` (hidden window `DroidExtendSessionHookWindow`) | report.json W2; `smoke`/`session_hook.py` PASS |
| Real-window validation (all pages / themes / terms / docs / about / privacy / license) | PASS: W1–W6 and S1 all PASS, 53 screenshots archived | §5.2 table |
| Real-device regression (mirror streaming, touch channel, test notification, tray-continue, clean exit) | PASS with old 2.4.9 APK upgraded to 3.0.0-beta.7 (65→72) on the phone via adb; mirror mode (x264 + gdigrab) | §5.3; report.json W4 |
| Tests and gates | fmt / clippy / `cargo test --workspace --all-targets --offline` all green (29 test-result segments, **1,243 passed / 0 failed / 0 ignored**); `test_webui_stage7.py` **63 tests OK**; `dx-shell` **45 passed** | §6 |
| Stage 6 GAP-1 (tray release of held touch input) | **Closed**: `UiEvent::HiddenToTray` calls `handle.release_input()` → `Command::ReleaseInput` → `release_touch("控制窗口已关闭")` → `TouchServer::release`; the log appears only when a press is held (mirror run had none, returned `Ok(false)`) — recorded as OBS-1 (non-blocking) | §5.4 |
| Rollback | Delivered: new crate + opt-in subcommand; old pywebview host untouched; settings new fields backward compatible | §10.1 |
| Documentation / evidence | This report + Chinese companion; `implementation.md`; `gui/report.json`; 53 screenshots; release facts placeholder | §9 |

## 2. Architecture and deliverables

### 2.1 Design decisions

1. **GUI stack**: `tao 0.38` windowing + `wry 0.58` WebView2 (`[target.'cfg(windows)'.dependencies]`), chosen by lead decision 03:00/03:06; MSVC statically links `WebView2LoaderStatic` (no DLL needed). The local machine has WebView2 Runtime 159.0.4402.55.
2. **Content delivery**: custom protocol `dx://localhost/index.html` (only the five known assets are served, others 404 with `Cache-Control: no-store`); `file://` does not deliver IPC in wry (spike result). `with_devtools(false)`.
3. **Title bar**: native DWM title bar (`DwmSetWindowAttribute` attrs 20/19); the old self-drawn title bar drag path (`WM_NCLBUTTONDOWN`/`HTCAPTION` via `drag`) is kept for compatibility but the s7fe frontend, with `body.native-titlebar`, does not call it.
4. **Tray**: hand-written `Shell_NotifyIconW` (no external tray crate), hidden message window class `DroidExtendTrayWindow`, `WM_TRAY_CALLBACK = 0x8001`, `TrackPopupMenuEx` with Show / Exit; `NIM_ADD` returns `Ok` only after a synchronous handshake.
5. **Single instance**: named mutex `Local\DroidExtend.SingleInstance`; a second process calls `activate_existing_with_retry("DroidExtend", 10)` (SetForegroundWindow / ShowWindow), then exits with code 0.
6. **Session hook**: a separate thread owning a hidden top-level window `DroidExtendSessionHookWindow` (title `DroidExtendSessionHook`), translating `WM_QUERYENDSESSION` → `SessionEvent::QueryEndSession`, `WM_ENDSESSION` (wParam=1) → `EndSession`, `WM_POWERBROADCAST` → `PowerSuspend` / `PowerResume`; `WM_DESTROY` posts quit.
7. **Opt-in host**: `dx-app gui` runs `dx_shell::run_gui(options, Box::new(backend))`; the default `DroidExtend.exe` path (pywebview) is untouched in beta.8.

### 2.2 dx-shell modules

| File | Role | Frozen s7rs lines | Merge worktree lines |
| --- | --- | ---: | ---: |
| `Cargo.toml` | deps `dx-session`, `dx-update`, `dx-core`, `serde_json`; Windows `tao = "0.38"`, `wry = "0.58"` | 18 | — |
| `src/lib.rs` | `STAGE = 7`, `STAGE_NAME = "gui-app-integration"`, `STAGE_SUMMARY`, `WINDOW_TITLE = "DroidExtend"`, `DEFAULT_WINDOW_SIZE = (1000.0, 640.0)`, `MIN_WINDOW_SIZE = (880.0, 600.0)`, `GuiOptions`, `ShellError`, `run_gui(...)` (non-Windows → `Err(Unsupported)`), re-exports | 124 | 139 |
| `src/bridge.rs` | 28 acts, 29 `set` fields, ICP envelope, `HostBackend` trait, `dispatch_act` / `dispatch_logs`, error codes, URL/dir/field whitelists, 13+ unit tests | 761 | 964 |
| `src/close.rs` | `CloseAction`, `CloseState`, `CloseMachine` (`DEFAULT_ASK_TIMEOUT_MS = 15000`), `CloseDecision`; 8 unit tests | 229 | 318 |
| `src/theme.rs` | `ThemePreference{Auto,Light,Dark}`, `Appearance{dark:bool}`, `preference_from_value` | 81 | 92 |
| `src/assets.rs` | `include_str!` / `include_bytes!` of five frontend assets + `SHIM_JS`; `Asset{content_type, body}`, `lookup(path)`, `INDEX_URL = "dx://localhost/index.html"` | 64 | 109 |
| `src/shim.js` | `window.__dxNativeHost = true`; `window.pywebview.api = {snapshot, logs, act, drag, win, theme_frame}` returning Promises; `window.__dxResolve(id, resp)`; JS error → `__jserror`; on load adds `body.native-titlebar` and fires `pywebviewready` after 60 ms | 50 | 75 |
| `src/gui.rs` | tao window + wry WebView2 + event loop + IPC + `win` actions + close state machine + theme + tray/session polling | 694 | 839 |
| `src/single.rs` | single-instance mutex and activation | 123 | 145 |
| `src/tray.rs` | hand-written tray icon, hidden window, menu | 362 | 457 |
| `src/winhook.rs` | session/power hidden window and message translation | 280 | 350 |
| `examples/shell_smoke.rs` | `StubBackend` real-window smoke (env `DX_SMOKE_LOG/DATA/CLOSE/THEME/STREAM`, 150 s watchdog) | 197 | 230 |

Note: line counts differ between the frozen `s7rs` record and the merged `stage7-merge` worktree because integration added tests and glue; the frozen artifact SHA-256 values in [report.json](evidence/stage7/gui/report.json) are the `s7rs` freeze record (§9.2).

### 2.3 dx-app integration (`dx-app gui`, `HostBackend`)

- `rust/dx-app/src/cli/gui.rs` (2,883 lines per stage7-recon report; 3,015 lines in the merged worktree) implements `dx_shell::bridge::HostBackend`: `snapshot`, `logs`, the 23 implemented acts, session start/stop, device management, display settings, terms, reset, exit cleanup, log polling; optional hooks `allowed_dir_roots`, `appearance`, `close_action`, `saved_geometry` / `save_geometry`, `ui_event`, `shell_log`.
- Startup passes `GuiOptions { minimized, stream, data_dir: Some(<data dir>\webview2), config_path }`; `stream` dispatches **`act("autoStream", {})`** (not `start`), so the old `--stream` semantics live in `dx-app` (checks autoStream switch, terms, autoStreamWait, phone connection, cancellability).
- `snapshot` fields (frozen with old `core.py`): `version, statText, device, note, dot, metrics{cap,send,phone,lat}, display, gpu, summary, streaming, busy, form{...}, driver, terms, ask, update, upd{state}, updMsg, error, lang`.
- `doc` content is generated by `doc_value` from embedded docs with the version line replaced by `dx_core::VERSION` at runtime and `snapshot.date = 2026-12-19` (B7); the about/help modals now show `v3.0.0-beta.6` (the constant is bumped only by the release step).
- `shutdown(reason)`: stops the session, releases VDD / display per settings, saves state; `PowerOff` takes the 2 s fast path. Logs from `shell_log(level, message)` are appended to the dx-app log buffer served by `logs(since)`.

### 2.4 Frontend assets (s7fe fixed version)

| Asset | Bytes | SHA-256 | Notes |
| --- | ---: | --- | --- |
| `host/webui/web/index.html` | 5,364 | `F157C69C0003D2B9001F0FD3D7ACC276EB9D4EACAE9F5B602D0588EDA311ECBB` | CSP meta works under `dx://localhost`, no CSP console error |
| `host/webui/web/app.js` | 52,607 | `AC58E7DCFBDCD8ED2F8AAF22E17464311B88826118A9ACED1EFC15B32092242F` | s7fe: +454 / −62 lines; close/ask/reset/update dead ends, terms fail-closed, log polling |
| `host/webui/web/style.css` | 18,684 | `2AFF52440A5CC480DB4986A3CE399639CF1852EF214D891C3BA3EFB366345601` | native-titlebar support |
| `assets/donate-wechat.png` | — | `8C152070D46A2EA1DE385D28F1F0893FAF8E99110010C1E559834509A0049DD7` | served by `dx://localhost` |
| `assets/donate-alipay.png` | — | `A33D8250095A16AC52E8566199547FB33C88AFFFD53F4F4A24F190206B48A2ED` | served by `dx://localhost` |

### 2.5 Startup and runtime sequence

1. Single-instance mutex; if an instance exists, activate its `DroidExtend` window and exit 0.
2. Start `SessionHook` thread; log `dx-shell stage 7 starting`.
3. `EventLoopBuilder::<ShellUserEvent>::with_user_event().build()` plus background thread `dx-shell-wake` sending `ShellUserEvent::Wake` every 50 ms; `ControlFlow::Wait` (see B3). Event closure uses `try_borrow_mut`; `CloseRequested` is stored as `pending_close` (B4).
4. tao `WindowBuilder`: title `DroidExtend`, logical 1000x640, min 880x600, `with_visible(!minimized)`; saved geometry → `PhysicalSize` + `PhysicalPosition`.
5. DWM attrs 20/19 set; log `window created hwnd=0x... dark=... dwm20=... dwm19=...` (visual result UNVERIFIED, §8.1).
6. `WebContext::new(options.data_dir)`, `WebViewBuilder` with `SHIM_JS`, custom protocol `dx`, URL `dx://localhost/index.html`, ipc handler.
7. Log `webview built`, then `apply_theme` (DWM + `body.classList.toggle('light', !dark)`).
8. Tray spawn: success logs `tray icon ready`; failure logs warn `tray unavailable: ...`.
9. `plan_startup(minimized, tray_ok, stream)`: minimized + tray → `HiddenToTray` event + `started minimized to tray` (window started hidden); minimized without tray → `ShowWindow(SW_SHOW)` + warn `no tray icon; showing the window instead of minimizing`; `stream` → `dispatch_act(backend, "autoStream", {})` + log `autoStream result: ...`.
10. Closing and tray behavior follow the state machine in §4.

## 3. Public API and bridge contract (frozen)

### 3.1 Envelope and error codes

- JS → Rust: `window.ipc.postMessage(JSON.stringify({id: u64, method: "snapshot"|"logs"|"act"|"drag"|"win"|"theme_frame", args: [...]}))`; payload limit `MAX_PAYLOAD_BYTES = 65536`.
- Rust → JS: `window.__dxResolve(id, {"id": id, "ok": true, "result": ...})` or `{"id": id, "ok": false, "code": "E_*", "message": ...}`. The shim resolves `result` when ok and rejects `Error(message)` when not ok. **Business failures of `act` resolve a structured object** `{ok:false, code, message}` instead of rejecting.
- Error codes: `E_BAD_JSON`, `E_BAD_ARGS`, `E_UNKNOWN_METHOD`, `E_UNKNOWN_ACT`, `E_FORBIDDEN`, `E_UNIMPLEMENTED`, `E_IO`, `E_BUSY`, `E_CANCELLED`, `E_INTERNAL`. IPC parse failures reply with id=0; invalid act requests call `backend.shell_log("err", msg)` and return the structured error.

### 3.2 Bridge methods

| Method | Contract |
| --- | --- |
| `snapshot` | returns `backend.snapshot()` unchanged |
| `logs(since: u64 = 0)` | returns array `[{n, t, m, tag}]`; non-array → `E_INTERNAL` |
| `act(name, payload = {})` | dx-shell pre-validates and handles: `set`, `quit`, `open_url`, `open_dir`, `openDir`, `doc`, `answer`, `log`; the remaining 19 go to `backend.act`. Unknown act → `false` (old semantics, no error). `ActReply::Unimplemented(name)` → `{ok:false, code:"E_UNIMPLEMENTED", unimplemented:true, message:"操作 <name> 在当前 Rust 宿主中尚未实现。"}` (operation not yet implemented in the Rust host) |
| `drag` | returns true, then `PostMessageW(hwnd, WM_NCLBUTTONDOWN(0x00A1), HTCAPTION(2), 0)`; legacy self-drawn title-bar path, not used by the new frontend |
| `win(action)` | `min` → `ShowWindow(SW_MINIMIZE)`; `max`/`dbl` → zoom toggle + `ui_event(MaxChanged)`; `menu` → eval click `#btnMenu`; `close` → close state machine returns `"quit"|"tray"|"ask"`; `tray` → `on_tray_chosen()` then `hide_to_tray` returns `"tray"`; unknown → true |
| `theme_frame` | `apply_theme` (DWM + `body.light`) returns true |
| `__jserror` | logs JS errors, no reply |

### 3.3 `act` handling details

- **`set(field, value)`**: field must be in `SET_FIELD_NAMES` (29 fields, from `core.py:335-395`): `res, w, h, hz, fps, bitrate, quality, posX, posY, autoStreamWait, encoder, rc, preset, backend, position, mode, theme, language, closeAction, vddOffMode, notify, drawMouse, touch, matchPhone, reinstallApk, autoStream, autostart, checkUpdates, checkPrerelease`; missing field/value → `E_BAD_ARGS`. When `field == "theme"` and backend returns `Bool(true)`, dx-shell applies the theme immediately and evaluates `body.light`.
- **`quit`**: handled by dx-shell itself (returns true and triggers shutdown), **does not call `backend.act`**.
- **`open_url`**: allowed prefixes only `https://github.com/Blank2007/DroidExtend` and `https://learn.microsoft.com/microsoft-edge/webview2/`; otherwise `E_FORBIDDEN` structured value.
- **`open_dir`**: canonical path must lie under `backend.allowed_dir_roots()`; otherwise `E_FORBIDDEN`.
- **`openDir`**: `which ∈ {root, config}`. **`doc`**: `which ∈ {manual, changelog, about, license}` (lower-cased). **`answer`**: `{id: number, ok: bool}`. **`log`**: `text` must be a string or null.

### 3.4 The 28 acts and the 5 explicit Unimplemented

Frozen act order (matching `host/webui/bridge.py`): `set, start, stop, save_settings, log, open_url, open_dir, quit, installDriver, uninstallDriver, diagnose, linkspeed, cursorCheck, testNotify, checkUpdate, installUpdate, saveLog, doc, cleanupOrphans, vddOff, installUsbDriver, installApk, openDir, answer, privacy, acceptTerms, autoStream, resetSettings`.

| Act | Disposition in `dx-app gui` |
| --- | --- |
| 23 acts (including `start`, `stop`, `save_settings`, `testNotify`, `acceptTerms`, `resetSettings`, `autoStream`, `cleanupOrphans`, `installApk`, `diagnose`, `installDriver`/`uninstallDriver`, `saveLog`, `vddOff`) | Implemented by `HostBackend` (wrapping dx-session / dx-adb / dx-media / dx-display / dx-update) |
| `checkUpdate`, `installUpdate` | **Explicit `ActReply::Unimplemented`** — ADR-008 reserves online update for Stage 9; frontend shows retryable / manual-download hint (screenshot `t4_check_update.png`) |
| `linkspeed`, `cursorCheck`, `installUsbDriver` | **Explicit `ActReply::Unimplemented`** — hardware/driver diagnostics outside the beta.8 scope |

Backend rule: unimplemented acts must return `ActReply::Unimplemented("actName")`, never `Bool(false)` (no silent failure).

### 3.5 `HostBackend` trait (dx-shell::bridge; implemented by dx-app)

- **Required**: `snapshot(&mut self) -> Value`, `logs(&mut self, since: u64) -> Value`, `act(&mut self, name: ActName, payload: &Value) -> ActReply`, `shutdown(&mut self, reason: ShutdownReason)`.
- **Optional (defaulted)**: `open_url(&mut self, &str) -> bool` (false), `open_dir_path(&mut self, &Path) -> bool` (false), `open_dir_kind(&mut self, OpenDirKind) -> bool` (false), `allowed_dir_roots(&self) -> Vec<PathBuf>` (empty = deny all), `appearance(&self) -> Appearance`, `close_action(&self) -> CloseAction` (Ask), `saved_geometry(&self) -> Option<WindowGeometry>`, `save_geometry(&mut self, WindowGeometry)`, `ui_event(&mut self, UiEvent)`, `shell_log(&mut self, level: &str, message: &str)`.
- **Types**: `ActReply{Bool(bool), Value(Value), Unimplemented(&'static str)}`; `ShutdownReason{Quit, PowerOff}`; `UiEvent{HiddenToTray, Shown, ThemeChanged(bool), MaxChanged(bool)}`; `WindowGeometry{x: i32, y: i32, width: u32, height: u32, maximized: bool}`; `OpenDirKind{Root, Config}`; `Appearance{dark: bool}`; `CloseAction{Quit, Tray, Ask}`; `ThemePreference{Auto, Light, Dark}`.
- **Public entry**: `dx_shell::run_gui(options: GuiOptions, backend: Box<dyn HostBackend>) -> Result<i32, ShellError>`; must run on the main thread. Non-Windows returns `Err(ShellError::Unsupported)`.

### 3.6 Opt-in boundary (beta.8)

- `dx-app gui` is an additional subcommand; the beta.8 default host remains the old pywebview `DroidExtend.exe`. The default switch and removal of Python are Stage 10.
- The old Python implementation (`host/webui/*`) is not modified destructively; the web assets in `host/webui/web` were fixed by s7fe and are shared, with the shell embedding them via `include_str!` / `include_bytes!`.
- The stage 6 session API (`set_touch` / `release_input` / `touch_snapshot` / `PhoneNotice`) is consumed by `HostBackend`; no protocol or 9-byte touch wire change.

## 4. Close / tray / single-instance / power state machine

### 4.1 Close state machine (`close.rs`)

| State / transition | Behavior |
| --- | --- |
| `Idle` + close (action Ask) | → `Asking{since_ms}`, eval `window.askClose()` |
| `Asking` + timeout 15,000 ms | → tray: `on_tray_chosen`, `hide_to_tray` (single `HiddenToTray` event — B5) |
| `Asking` + repeated close request | `Ignore`, no stacking |
| `Asking` + frontend "退出" (`act("quit")`) | `begin_shutdown(Quit)` (handled in dx-shell, not backend.act) |
| `Asking` + frontend "收进托盘" (`win("tray")`) | `on_tray_chosen()` → `Idle`, then `hide_to_tray`, no exit |
| `Asking` + frontend Cancel (`win("cancel")` / answer) | reset to `Idle` (B1; frontend `__dxAskHost` MutationObserver) |
| close with `close_action == Quit` | `begin_shutdown(Quit)` |
| close with `close_action == Tray` | `hide_to_tray` |
| `begin_shutdown(reason)` | log `shutdown requested: {reason:?}` → `save_geometry` (`GetWindowRect` / `IsZoomed`; width < 400 or height < 300 ignored) → `ShowWindow(SW_HIDE)` → `tray = None` → `backend.shutdown(reason)` → `exit_requested` → `close.finish`; `ControlFlow::Exit`; `LoopDestroyed` logs `message loop destroyed` and `process::exit(0)` |
| `hide_to_tray` | no tray → `begin_shutdown(Quit)`; else `save_geometry` → `SW_HIDE` → `visible = false` → `ui_event(HiddenToTray)` → log `window hidden to tray` (hidden to tray) |
| Tray Show / double click / menu Show | `show_window`: `SW_SHOW` + `SetForegroundWindow`, `ui_event(Shown)`, log `window shown from tray` |
| Tray menu Exit | `on_quit_chosen()` + `begin_shutdown(Quit)` |
| Session hook events | `QueryEndSession` / `EndSession` → `begin_shutdown(PowerOff)`; `PowerSuspend` / `PowerResume` ignored |
| Frontend `askClose` 15 s timer | may call `win("tray")`; `WinAction::Tray` sets `Idle` first so double-hide cannot happen (B5) |

### 4.2 Single instance, tray and session hook

- **Single instance**: named mutex `Local\DroidExtend.SingleInstance`; a second process calls `activate_existing_with_retry("DroidExtend", 10)` and exits 0 (real-window test: exit in 0.05 s, existing window restored to foreground).
- **Tray**: hidden window class `DroidExtendTrayWindow`, `WM_TRAY_CALLBACK = 0x8001`; left click / double click → Show; right click → `TrackPopupMenuEx` (Show / Exit); icon `IDI_APPLICATION`; `NIM_ADD` is synchronized before returning `Ok`.
- **Session hook**: hidden window class `DroidExtendSessionHookWindow`; `WM_QUERYENDSESSION` returns 1 and posts `QueryEndSession`; `WM_ENDSESSION` with wParam=1 posts `EndSession`; `WM_POWERBROADCAST` maps to suspend/resume; `WM_DESTROY` posts quit (B6).
- **Geometry persistence**: `save_geometry` stores the **inner** size and normal position (non-maximized: `GetWindowRect − GetClientRect` frame delta; maximized: `GetWindowPlacement().rc_normal` + `AdjustWindowRectEx(style, 0, ex_style)`), fixing B2; unit test `geometry_stores_inner_size_and_normal_position`.

## 5. Real-window and real-device validation

### 5.1 Frozen candidate

| Item | Value |
| --- | --- |
| Executable | `D:\probe_test\stage7\dx-app-gui\dx-app.exe` (debug) |
| Size | 8,319,488 B |
| mtime | 2026-12-19 04:57:29 (+08:00) |
| SHA-256 | `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C` |
| Build | `cargo build -p dx-app --offline` (`CARGO_TARGET_DIR = D:\probe_test\stage7\s7rs-target`); includes dx-shell geometry fix and app-dev `doc_value` fix |
| Verification window | 2026-12-19 03:06–05:07 +08:00 (stage7-recon report `generated_at` 05:07:00; merge verified 05:18) |
| Reports | [docs/evidence/stage7/gui/report.json](evidence/stage7/gui/report.json) (12,675 B, SHA-256 `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C`), [implementation.md](evidence/stage7/implementation.md) (23,918 B), 53 screenshots (3.9 MB; 77 originals in the probe dir) |

### 5.2 Real-window matrix

| ID | Scenario | Result | Key evidence |
| --- | --- | --- | --- |
| W1 | First start, terms, main UI, pages, about/manual/privacy/license, exit (`dx-app gui`) | PASS | fresh data dir: terms modal (privacy policy and terms of use) → accept button hit at new layout coordinate (969,676) → log `已接受使用条款与隐私说明（第 1 版）` (terms v1 accepted); main UI shows streaming/idle state; 8 settings pages (`t3_page0_0..t3_page7_7`); about/manual/privacy/license (`t5_*`); native title bar present, `#btnMin/#btnMax/#btnClose` hidden, `body.native-titlebar` active |
| W2 | Close / askClose flows (cancel, tray, quit, remember choice, 15 s timeout), single instance restore | PASS | WM_CLOSE → modal "关闭 DroidExtend" (close DroidExtend); tray → `window hidden to tray` + `IsWindowVisible=0` + process alive; quit → `shutdown requested: Quit` + cleanup + exit 0; second instance → exit 0 in 0.05 s, instance 1 window restored `foreground=true`; timeout 15 s → auto tray; cancel button bug B1 fixed and re-verified |
| W3 | Settings persistence (`reset` / `update` / `theme` / `closeAction` / `autoStream` etc.) | PASS | controls write `settings.json`; `resetSettings` restores defaults after confirmation; `checkUpdate`/`installUpdate` return `E_UNIMPLEMENTED` and the frontend shows retry/manual hint (`t4_check_update.png`); theme Light/Dark/Auto toggles `body.light` (`t4_light`, `t4_dark`, `t3_look`; pixel (800,650)=`#F5F7FA`) |
| W4 | Real-device streaming end-to-end (mirror mode, adb + phone app 3.0.0-beta.7, x264 + gdigrab) | PASS | Start streaming → connect phone / update phone app 65→72 / start encoder / `gdigrab 采集已开始 1920x1080@60` / encoder `libx264` / phone `first frame rendered to the surface`; runtime `set(touch)` → `触摸通道监听 127.0.0.1:27184` / touch control enabled; test notification sent → logged; close → askClose → tray → capture and logs continue; second instance restores window; stop → `触摸通道已停止` / session stopped; exit → adb port forward removed, adb server stopped, cleanup complete, exit 0 |
| W5 | Bug regressions: window geometry drift, about/manual version line | PASS | geometry: data4 `window=1304x941+320+320`; two restarts give rect `(320,320)-(1642,1308)=1322x988`, no drift (`t7k_A_main`, `t7k_B_main`); About modal line 2 shows `版本 v3.0.0-beta.6  (2026-12-19)` (`t7m_changelog.png`); manual reader first line `DroidExtend 使用说明   v3.0.0-beta.6` (`t7n_manual_modal.png`) |
| W6 | Clean exit and logs | PASS | `t7z_quit.py`: close modal → WM_CLOSE → askClose → quit → process ended (`alive=False`); logs `shutdown requested: Quit` / `收尾完成，退出` (cleanup complete, exiting) |
| S1 | `dx-shell` standalone `shell_smoke` (StubBackend) real window | PASS | `examples/shell_smoke.rs` + `smoke.py`: window, real frontend, CSP, terms click `acceptTerms`, light theme, single instance, session hook (`WM_QUERYENDSESSION`→1, `WM_ENDSESSION`→shutdown `PowerOff`), askClose timeout hidden to tray, `tray icon ready`, `autoStream` act |

Additional smoke runs (from [implementation.md](evidence/stage7/implementation.md) §3): `shell_smoke` render and click PASS; `session_hook.py` PASS (PowerOff path); `dbg_ask_timeout.py` PASS (single hide); `single_instance.py` PASS; `ask_flow.py` / `ask_flow2.py` quit PASS; `ask_tray_dbg.py` PASS (`IsWindowVisible=0`, process alive); `theme_probe*.py` / `theme_test.py` PASS (light, settings page navigation). Test scripts set `HWND_TOPMOST`, `BringWindowToTop` and `SetForegroundWindow` before clicking so DSH windows never cover the target; coordinates are window-relative (including title bar, DPI-aware).

### 5.3 Real-device streaming chain (mirror)

- Probe directory `D:\probe_test\stage7\dx-app-gui` (data4 with adb, `dist/DroidExtend.apk`, `tools/ffmpeg`; settings `mode=mirror`, `encoder=libx264`).
- Chain verified: start streaming → connect phone → phone app updated 2.4.9 (65) → 3.0.0-beta.7 (72) → start encoding → `gdigrab 采集已开始 1920x1080@60` / encoder `libx264` → phone first frame rendered; runtime touch enabled → `触摸通道监听 127.0.0.1:27184` and touch control enabled; test notification delivered; WM_CLOSE → askClose → tray → window hidden while capture and logs continue; second instance exits in 0.05 s and restores the window; stop → `触摸通道已停止` (touch channel stopped) / session stopped; exit → `已撤掉 adb 端口转发并关掉 adb 服务` / `收尾完成，退出` (adb cleanup, cleanup complete, exit).
- **mode limitation**: extend / VDD flow is UNVERIFIED on this host: `MttVDD` device state `Error` and clicking start streaming triggers the dx-display elevation UAC on the `consent.exe` secure desktop, which a non-elevated session cannot click. The `ddagrab + NVIDIA nvenc` path failed on AMD iGPU capture (environment issue), so the verified mirror path uses `x264 + gdigrab`. mirror itself is verified end-to-end; extend was verified for dx-display in Stage 4.

### 5.4 Stage 6 GAP-1 closure

- **Finding**: GAP-1 from Stage 6 (tray/control-window release of held touch input had no GUI caller) is **closed** by source review: `UiEvent::HiddenToTray` → `handle.release_input()` → `Command::ReleaseInput` → `release_touch("控制窗口已关闭")` (control window closed) → `TouchServer::release(why)` (server.rs:988-999), which returns whether a press was actually held.
- **Observed behavior**: in the mirror regression the phone was not pressing, so `release()` returned `Ok(false)` and the dx-app log line `窗口已隐藏到托盘，触控输入已释放。` (`gui.rs:2712-2713`, only logged when `Ok(true)`) did not appear. This is correct behavior, not a missing call; recorded as **OBS-1** (non-blocking). Suggestion for a future change: log an unconditional status line on hide.

## 6. Tests and gates

### 6.1 Rust gates (offline)

| Gate | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all --check` | PASS |
| Lint | `cargo clippy --workspace --all-targets --offline -- -D warnings` | PASS (0 warnings) |
| Tests | `cargo test --workspace --all-targets --offline` | **29 `test result` segments, 1,243 passed / 0 failed / 0 ignored** |

Per-crate counts reported by the lead merge check: `dx-shell` **45**; `dx-app` **111**; `dx-session` 80 + 17 + 6 + 59; `dx-media` **115**; `dx-device` **252**; remaining crates (dx-core, dx-protocol, dx-input, dx-display, dx-update, xtask) complete the 1,243 total. `cargo test -p dx-shell --offline` alone: 45 passed, 0 failed, 0 ignored, 0 doc tests (0.07 s, re-run at 05:05).

### 6.2 Python frontend contract tests

- `tests/test_webui_stage7.py` (46,062 B): **63 tests OK** in 0.412 s; covers the frontend contract (bridge method names, act names, 29 set fields, close/ask/reset/update paths, terms fail-closed, log polling, shim expectations).
- Regression context: Stage 6 suites remain green (`tests/test_touch_stage6.py` 27 tests; `old_reference.py` 45/45; loopback 8/8) and the Rust workspace includes all earlier stage suites in the 1,243 total.

### 6.3 Unit-test coverage relevant to Stage 7

- `bridge.rs`: 13+ unit tests (envelope, whitelist, error codes, dispatch).
- `close.rs`: 8 unit tests (Ask/Cancel/Tray/Quit, timeout, repeated request).
- `gui.rs`: `geometry_stores_inner_size_and_normal_position`.
- `winhook.rs`: hook message mapping with a static test mutex (`HOOK_TEST_LOCK`) against same-class registration races.
- `tray.rs` / `single.rs` / `theme.rs` / `assets.rs` / `lib.rs`: skin/smoke tests included in the 45.

## 7. Fixed defects B1–B8

| ID | Where | Defect | Fix | Status |
| --- | --- | --- | --- | --- |
| B1 | `dx-shell/src/gui.rs` | After clicking Cancel in askClose the close state machine did not reset (dead end) | Cancel action resets to `Idle`; unit test + real-window regression; frontend `__dxAskHost` MutationObserver observes the modal host | fixed |
| B2 | `dx-shell/src/gui.rs` | Window geometry drift: `save_geometry` saved the outer rect while `WindowBuilder::with_inner_size` restored it as inner, growing +18x47 on every restart | Save the inner size (`GetClientRect` / frame delta; maximized: `GetWindowPlacement().rc_normal` + `AdjustWindowRectEx`); new unit test; two restarts identical (1322x988 outer / 1304x941+320+320 saved) | fixed & verified |
| B3 | `dx-shell/src/gui.rs` | tao 0.38 `ControlFlow::WaitUntil` does not wake an idle loop (timers only processed in tao `WM_PAINT` paths), so session hook events / tray / ask timeout stalled | `EventLoopBuilder::with_user_event` + 50 ms `dx-shell-wake` thread calling `EventLoopProxy::send_event(ShellUserEvent::Wake)`; `ControlFlow::Wait`; explicit polling | fixed |
| B4 | `dx-shell/src/gui.rs` | `RefCell` re-entrancy panic: WebView2 `EvaluateScript` / `ShowWindow` pump messages into the tao closure while `handle_ipc` holds `borrow_mut` | Event closure uses `try_borrow_mut` / `try_borrow`; `CloseRequested` recorded as `pending_close` and handled on the next Wake (≤50 ms) | fixed |
| B5 | `dx-shell/src/gui.rs` | ask timeout double hide: frontend 15 s timer `win("tray")` and shell watchdog both hid | `WinAction::Tray` calls `close.on_tray_chosen()` (→ `Idle`) before `hide_to_tray` | fixed |
| B6 | `dx-shell/src/winhook.rs` | `WM_DESTROY` did not `PostQuitMessage`, hanging `Drop` and tests; parallel tests raced on `RegisterClassW` | Post quit on destroy; static `HOOK_TEST_LOCK` serializes tests; production has one SessionHook | fixed |
| B7 | `dx-app/src/cli/gui.rs` | About / manual modal showed the old `v2.4.9` | `doc_value` replaces the version line with `dx_core::VERSION`; `snapshot.date = 2026-12-19`; verified in real window (`t7m_changelog.png`, `t7n_manual_modal.png`) | fixed & verified |
| B8 | `host/webui/web` (s7fe) | Frontend defects: close/ask/reset/update dead ends, terms fail-closed, log polling | Fixed by stage7-frontend-dev and synced into `s7rs`; assets embedded by the shell (SHA in §2.4) | integrated (external author) |

Earlier lessons carried into the implementation: `file://` breaks IPC in wry (custom protocol required); only ASCII selectors/identifiers in `eval` JS (Chinese text logged via eval garbled and broke text search); `wry` `WebView` is not `Clone` (`Rc<RefCell<Option<WebView>>>`); cargo progress on stderr under PowerShell can fake exit 1 (check `Finished`).

## 8. Deviations, limitations, UNVERIFIED and OBS

### 8.1 UNVERIFIED items

| ID | Item | Detail / follow-up |
| --- | --- | --- |
| UNVERIFIED-1 | extend mode / VDD install-repair-uninstall on real hardware | Host `MttVDD` state `Error`, start triggers UAC secure desktop (`consent.exe`) unclickable from a non-elevated session; mirror verified; extend validated for dx-display in Stage 4 |
| UNVERIFIED-2 | Real Windows shutdown / restart broadcast | Verified only by injecting `WM_QUERYENDSESSION` / `WM_ENDSESSION` into the hook window (shutdown reason PowerOff + save geometry + exit); real OS shutdown untested; tao own handling (`event_loop.rs:2354` calls `exit(0)`) not verified |
| UNVERIFIED-3 | DWM dark title bar visuals | `DwmSetWindowAttribute(20/19)` returns `hr=0` (S_OK), but local `ColorPrevalence=1` overlays the accent color, pixels stay accent blue (10,81,131); re-check on a `ColorPrevalence=0` machine; ADR-010 fallback recorded |
| UNVERIFIED-4 | Tray icon interaction with a real mouse | `NIM_ADD` OK, icon + hidden window exist; right-click menu Show/Exit exercised through message mapping and code path only |
| UNVERIFIED-5 | Multi-monitor and mixed DPI | Single 2560x1600 screen at 125% (logical 1000x640 → physical 1268x847); cross-screen drag and DPI switches untested |
| UNVERIFIED-6 | Missing WebView2 Runtime | Runtime 159.0.4402.55 present; no-runtime error/install prompt untested; fixed-version runtime distribution out of scope |
| UNVERIFIED-7 | Release build, installer, deployment, autostart real click | Debug build only; release rebuilt by auto_release; autostart (registry write) covered by settings/contract tests only |
| UNVERIFIED-8 | Maximized-state restore | `save_geometry` records `maximized`; restore does not re-apply maximized (normal restore works) |
| UNVERIFIED-9 | Frontend CSP console | DevTools disabled; judged indirectly from working pages and no JS error reports |
| UNVERIFIED-10 | Online update (`checkUpdate` / `installUpdate`) | Explicit `E_UNIMPLEMENTED` by lead decision; ADR-008 Stage 9 |

### 8.2 OBS (non-blocking observations)

| ID | Observation | Disposition |
| --- | --- | --- |
| OBS-1 | Stage 6 GAP-1 closed; `UiEvent::HiddenToTray` calls `release_input()` → `Command::ReleaseInput` → `release_touch("控制窗口已关闭")` → `TouchServer::release`; the "touch input released" log appears only when a press was held (`Ok(true)`), mirror regression had none (`Ok(false)`) | Non-blocking; future: log an unconditional status line when hiding |
| OBS-2 | The "使用说明" button in the About page link area is an external link (`act open_url` → whitelist → dx-app `ShellExecute` GitHub README); the real manual reader is Settings → 使用说明 → 打开使用说明 | Expected; both paths verified |
| OBS-3 | Every adb server restart pops a Windows Firewall dialog (public/private) covering automated clicks | Environment behavior, not an app defect |
| OBS-4 | Startup log line still shows `DroidExtend v3.0.0-beta.6 启动` because `dx_core::VERSION` is bumped only in the release step (auto_release); doc modals already render the constant dynamically | Resolved by beta.8 version bump |

### 8.3 Verification boundary

- The frozen debug candidate (SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`) and the source snapshot recorded in `report.json` are the verified objects; any code change after this freeze (including the beta.8 version bump) requires re-running the gates and at least the `dx-shell` smoke and `test_webui_stage7.py` suites.
- The beta.8 version bump (auto_release) changes only version constants/metadata and version-pinning tests; the GUI behavior is unchanged, and the release build is rebuilt by auto_release.
- The merge worktree `stage7-merge` contains the s7rs stage 7 changes plus the dx-app `gui` integration and the s7fe frontend; gate results in §6.1 (1,243 passed / 29 segments; 63 Python) were obtained on this merged tree.

## 9. Evidence, reproduction and integrity

### 9.1 Evidence index

| Path (under `docs/evidence/stage7/`) | Content | Size / status |
| --- | --- | --- |
| `implementation.md` | dx-shell implementation record: deliverables, frozen API, real-window smoke, bugs, UNVERIFIED, alignment list, rollback, 04:30–05:07 increment | 23,918 B |
| `gui/report.json` | stage7-recon structured report: frozen exe, source hashes, web assets, real-window verification W1–W6/S1, bugs B1–B8, limitations, observations, rollback | 12,675 B, SHA-256 `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C` |
| `gui/screenshots/` | 53 screenshots of the real window: terms, main, 8 settings pages, about/manual/privacy, themes, askClose flows, streaming states, notifications, geometry regression | 53 files, 3.9 MB (77 originals in `D:\probe_test\stage7\dx-app-gui\`); evidence tree total 55 files / 4,121,884 B |
| `release/` | auto-release artifacts for `v3.0.0-beta.8` (commit/tag/release metadata, asset hashes, CI) | **To be filled in after release** |
| `EVIDENCE-INDEX.md` | consolidated index | **To be filled in after release** (optional follow-up) |

### 9.2 Frozen hashes

**Candidate**: `dx-app.exe` 8,319,488 B, mtime 04:57:29, SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`.

**dx-shell sources (s7rs freeze, from report.json `frozen_artifacts.dx_shell_sources`)**:

| File | SHA-256 |
| --- | --- |
| `rust/dx-shell/Cargo.toml` | `016A8497D695DCD1FFD01B4B967C868140FE138920665B9CE0DCC3B5021127B9` |
| `rust/dx-shell/src/lib.rs` | `36951AEFA13F520E10399E88261CF90B000FEDE0F8E409A3091CAAFC39106A80` |
| `rust/dx-shell/src/bridge.rs` | `2B41BC637EB019D0265C33DE1834DF40C7589EB1EF703DF3AAF5AB3CEAE5B1F0` |
| `rust/dx-shell/src/close.rs` | `2B68DF63A7AA8032563C964573DE728C1CDAD54CC743E17A6C7D492596924891` |
| `rust/dx-shell/src/theme.rs` | `545AAA33AC9834ABA54607FB6000AB105E9D569B5246F6E2AFB4C9219C666C76` |
| `rust/dx-shell/src/assets.rs` | `944420454504A9D85E6DF44C3A1251E203E9CC31630053AB389DF4FE7AF02B88` |
| `rust/dx-shell/src/shim.js` | `BD1D156638BB0C2B13D0890AFD23493EF9F02DEF5C6301DF008B316215C77CC1` |
| `rust/dx-shell/src/gui.rs` | `DC125E8CFCB331F43DEAA2F6C185966A5743CAF7B3B45EC145CF31DD10FAA694` |
| `rust/dx-shell/src/single.rs` | `24531741C086A7A9808D8FBC0CA60FFC78182292AFE3AC7A3C85E9EF69F9D4D3` |
| `rust/dx-shell/src/tray.rs` | `C6C474F70652AA942E230AA6899018F155A9A9E1F9376BF9E235E21C91389A06` |
| `rust/dx-shell/src/winhook.rs` | `54A314F0602F43EC7155048C7C41B3F0108E546434387FB52BAC8CE0A1F98103` |
| `rust/dx-shell/examples/shell_smoke.rs` | `1CEC146FB04A56204EC6B6CC1351FB8AEFBB38F7747A1BFA0AC559E193234A14` |

**Web assets**: `index.html` `F157C69C0003D2B9001F0FD3D7ACC276EB9D4EACAE9F5B602D0588EDA311ECBB`, `app.js` `AC58E7DCFBDCD8ED2F8AAF22E17464311B88826118A9ACED1EFC15B32092242F`, `style.css` `2AFF52440A5CC480DB4986A3CE399639CF1852EF214D891C3BA3EFB366345601`, `assets/donate-wechat.png` `8C152070D46A2EA1DE385D28F1F0893FAF8E99110010C1E559834509A0049DD7`, `assets/donate-alipay.png` `A33D8250095A16AC52E8566199547FB33C88AFFFD53F4F4A24F190206B48A2ED`.

### 9.3 Reproduction commands (PowerShell, offline)

```powershell
$env:TEMP = $env:TMP = 'D:\probe_test\droid-extend-s7merge\rust\target\tmp'
cd D:\probe_test\droid-extend-s7merge\rust
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo test -p dx-shell --offline
cargo build -p dx-app --offline          # debug dx-app.exe (rebuild; new hash -> re-verify)
cd ..
python -B -m unittest tests.test_webui_stage7
# standalone shell smoke (StubBackend, real window): cargo run -p dx-shell --example shell_smoke --offline
# real dx-app gui (opt-in host): dx-app.exe gui   (see dx-app --help for its options)
```

Note: rebuilding produces a new binary; the frozen hash in §9.2 applies only to the verified artifact. Real-device runs require an authorized environment with adb, a phone, and ffmpeg; this report did not run any adb, injection or display changes.

## 10. Rollback and next stages

### 10.1 Rollback

- **Stage 7 is additive**: `dx-shell` is a new crate; `dx-app gui` is opt-in; the beta.8 default host (pywebview `DroidExtend.exe`) is unchanged. Disabling or removing `dx-shell` / the `gui` subcommand does not affect any other crate or the default path.
- **Frontend**: the s7fe fixes can be reverted by restoring the previous `host/webui/web` files; new settings fields (`theme`, `auto_extra`) are backward compatible.
- **Stage 6 touch path**: unchanged wire format (9-byte records, port 27184, `AUTH=7` compat). Stage 6 rollback options remain valid (disable auth, `--touch off`, old Python host untouched).
- **Release level**: `v3.0.0-beta.8` is a prerelease and does not replace `latest` (old 2.4.9 remains latest); users are not affected.

### 10.2 Next stages

| Stage | Content |
| --- | --- |
| Stage 8 | Android minimal auth handshake for touch: after connect read 9 bytes (~300 ms window); if `action == 7 && x == 0xA001`, send the 4 proof records before touch, otherwise proceed as the old host; new APK |
| Stage 9 | Online update (`checkUpdate` / `installUpdate`, ADR-008) and minimal elevated helper for VDD / driver operations (ADR-011 L333-334) |
| Stage 10 | Switch the default host to `dx-app gui` and remove the Python path; then the release notes must state the default-host change |
| Immediate follow-ups | Add the OBS-1 unconditional hide status log (non-blocking); optionally re-check DWM title bar on a `ColorPrevalence=0` host; tray menu real-mouse click test; multi-monitor/DPI matrix |

### 10.3 Release facts and version mechanism

Target version: **`v3.0.0-beta.8`** (prerelease), based on Stage 5/6 line `v3.0.0-beta.7`; `dx-core` carries `STAGE = 7`, `STAGE_NAME = "gui-app-integration"`; old `2.4.9` stays `latest`; beta.8 still ships the pywebview host as default, with `dx-app gui` opt-in.

`tools/auto_release.py` mechanism: `release.set_version` updates `host/version.py`, `tools/installer/DroidExtend.iss`, `android/AndroidManifest.xml` (versionCode + versionName), `rust/Cargo.toml` + `Cargo.lock`, `dx-core` version and `STAGE`, and syncs the version-pinning tests (`dx-core/tests/stage1_contract.rs`, `dx-device/tests/stage2_contract.rs`, `dx-device/src/apk/tests.rs`, `tests/test_rust_settings_interop.py`, `tests/test_rust_device_interop.py`); then runs the gates, builds the release `dx-app`, the three product builds and the Python suite; `tools/release.py --prerelease` is the only step that performs commit, push, tag, GitHub release and asset upload; a final API check verifies the prerelease flag, the three "strongly not recommended to update this beta" warning lines, asset sizes / SHA-256 and `latest != tag`. The exact version numbers (Android versionCode for beta.8, etc.) are produced by that step and are not pre-filled here.

**Release facts have not yet been produced; the placeholders below are to be filled in after publication (no commit or hash is pre-filled):**

| Release fact | Status |
| --- | --- |
| Release commit / tag `v3.0.0-beta.8` | To be filled in after release |
| GitHub release URL, prerelease flag, three warning lines | To be filled in after release |
| Asset (APK / exe / installer) sizes and SHA-256, CI / auto_release result | To be filled in after release |
| `docs/evidence/stage7/release/` archive and EVIDENCE-INDEX | To be filled in after release |

[[RELEASE_FACTS]]

— End of report —