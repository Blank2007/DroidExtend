<p align="center">
  <a href="Rust迁移深度审计报告.md">简体中文</a> · <b>English</b>
</p>

> **Archive status**: English translation of the read-only deep audit report dated 2026-12-14, covering `D:\dsh projects\droid-extend` at version **2.4.9** (`HEAD 5bcd20d`, `main`). The original Chinese text is archived at [Rust迁移深度审计报告.md](Rust迁移深度审计报告.md) (Chinese) with content unchanged; only line endings (LF) and trailing whitespace were normalized per the docs gate. All facts, numbers, line references, paths and identifiers are preserved; the Chinese evidence markers are translated as `[source-confirmed]`, `[source-inferred]` and `[needs device verification]`.

---

# DroidExtend Rust rewrite: deep audit of the existing code and benefit assessment

**Audited target**: `D:\dsh projects\droid-extend`, version **2.4.9**, `HEAD 5bcd20d` (`2.4.9 —— 拔掉线，别再退出` (Unplug the cable, stop exiting)), branch `main`, clean working tree.
**Audit date**: 2026-12-14.
**Task basis**: the two documents you provided, 《DroidExtend_Rust重写_AI编程方案与提示词》 (DroidExtend Rust Rewrite: AI Programming Plan and Prompts) and 《DroidExtend_Rust重写_深度审计补充提示词》 (DroidExtend Rust Rewrite: Deep Audit Supplementary Prompts) (audit and recommendations only).
**Audit method**: read-only static audit plus read-only verification commands; **no files were modified, no exe/APK/installer was built, and the app, installer, driver scripts or on-device end-to-end tests were not run**.
**Evidence markers**: `[source-confirmed]` = directly provable from the source; `[source-inferred]` = inferred from call paths/control flow; `[needs device verification]` = cannot be confirmed statically and requires a real device or runtime capture. Unless otherwise stated, every performance figure in this document is a **historical repository record**, not a measurement taken for this audit.

---

## 1. Executive summary and conclusions

### 1.1 Whether to rewrite, and the exact scope

**Recommendation: yes — but with a bounded scope and a gradual route, not "translate the entire repository into Rust in one go".**

| Item | Conclusion |
|---|---|
| **Rewrite scope** | **Windows host-side business core**: entry point/lifecycle, configuration and paths, ADB/device management, communication protocol and sessions, virtual-display orchestration, capture/encode process orchestration, touch reverse control and injection, GUI host and bridge, update/install/uninstall, build and release tooling |
| **End goal** | Following the direction you already confirmed, **no Python runtime and no Python developer tooling scripts will remain in the end**; `release.py`, `android/build.py` and `provision2.py` are replaced by Rust `xtask` (PS/bat driver scripts stay) |
| **Kept (not rewritten)** | Android Java client, Windows virtual display driver `MttVDD`, FFmpeg/NVENC and other codec components, the HTML/CSS/JS frontend, the Inno Setup installer, the bundled ADB executable |
| **Conditionally kept** | The native capture binary `DroidCapture.exe` (C++ + NVENC) **stays first as a stable sidecar**; whether to redo DDA/NVENC capture in Rust is decided in Stage 5 after benchmark data — no benefit may be promised in advance |
| **Recommended route** | **Route B: incremental module-by-module migration, with the old Python host kept as the comparison oracle and rollback path, replacing modules stage by stage, and removing Python in Stage 10** (see §8) |
| **Prerequisite** | Complete **Stage 0 baseline and freeze** first: a reproducible performance baseline, protocol/configuration/feature compatibility lists, and decisions on open questions; until then, do not write replacement code or delete any existing implementation |

**Components out of scope for this rewrite:**

- **Windows virtual display driver**: keep using the `MttVDD` driver and the existing `tools/vdd` assets; Rust only calls PnP/install/uninstall logic through explicit boundaries. Rewriting the driver itself is very high risk and low benefit.
- **Video codecs**: NVENC, FFmpeg and Android MediaCodec are mature native components; rewriting them is neither realistic nor would it automatically deliver lower latency.
- **Android system APIs/UI**: MediaCodec, Surface, Activity lifecycle and input dispatch are all Android platform constraints; keep the Java client and only make small protocol-compatibility or background keep-alive changes where necessary.
- **Frontend assets**: `host/webui/web/` HTML/CSS/JS can be reused basically as-is; only the host and transport layer are replaced. Do not rewrite the UI and the host at the same time.

### 1.2 Why a rewrite is recommended, but not "fast and complete"

**The most serious current problems are not "Python is slow" but lifecycle, the concurrency state machine, configuration compatibility, update/uninstall, observability and reproducibility.** These are exactly what Rust's type system, ownership, `Result`, RAII and strong module boundaries can improve systematically:

1. **The start/stop/exit/recovery state machine has several races and fallback gaps**: `Core.start/stop` has no guard, `Session.start_stream` does not reclaim the old server/pump, `_lastrun_done` is already set initially which defeats the 20-second wait, the 30-second exit wait can truncate cleanup, and the closing error path never actually exits (evidence in §6 H2).
2. **The virtual-display fast path hard-codes `ROOT\DISPLAY\0001`**, so when a third-party virtual adapter exists it may disable the wrong device and leave ours enabled (§6 H1). This is a stability issue on real machines and language-independent, but the Rust rewrite must treat "identify ownership by HardwareIds" as a non-negotiable contract.
3. **Self-update does not verify a signature, the install result cannot be observed, and failure still restarts the old version without a prompt**; updates run through an administrator chain, so integrity and observability are insufficient (§6 H3).
4. **Touch reverse control has a runtime toggle that does not work, state not released on disconnect/tray hide, an unauthenticated local port, and multi-connection races** (§6 H5/H6). The current process runs as administrator, and port 27184 lets any local process inject mouse events; this is a local attack surface and cannot be dismissed as "localhost is safe".
5. **The legacy data migration chain is broken at the abandoned Tk entry point**, the new WebUI never runs migration, and uninstall deletes the application data directory (including the release token) without cleaning autostart entries (§6 H7).
6. **The video send path concurrently changes timeouts on a shared socket and blocks in `send`**, so large keyframes or slow links can block or falsely disconnect (§6 H4); the latency definition itself is also incomplete (§4, §10).
7. **Configuration, theme, autostart, pre-release ordering and documentation gates** can be reduced at the root by Rust schemas/types/single source of truth, instead of piling on more patches.

**But it must be clear: Rust does not equal low latency.** In the current video end-to-end path, most of the time is spent in D3D capture/NVENC encode, USB/adb reverse transport, Android MediaCodec decode and composition, and vsync. The Python orchestration layer does have optimisation opportunities in send queues, read/timestamping and thread scheduling, but **no isolated measurement has yet proven it is the main bottleneck**. `DroidCapture` is C++ and decoding is Java/MediaCodec; keeping them as-is means a Rust rewrite of the host layer will not change the physical floor of those stages. Therefore: **performance benefits must be verified by the benchmarks in §10 and cannot be promised up front as part of the rewrite.**

### 1.3 Most important findings of this audit (by severity)

| Severity | Finding | Evidence |
|---|---|---|
| **H1** | `--fix-display`, shutdown fast cleanup and startup self-healing may hard-code the disabling of `ROOT\DISPLAY\0001`; MttVDD instance numbers are not fixed and third-party virtual displays (MuMu/Parsec/GameViewer etc.) may occupy 0001 | `host/webui/repair.py:26-31,86-93`, `host/vdd.py:1267-1318`, driver INF has no fixed instance number |
| **H2** | Start/stop/exit concurrency and cleanup gaps: no start/stop guard, old pump/server may survive, `_lastrun_done` is already set, self-healing races with start, update `skip_vdd_off` is bypassed by `shutdown` | `host/webui/core.py:115-116,835,1178-1229,1276-1284,1316-1363`, `host/session.py:934-962`, `host/server.py:147-155` |
| **H3** | Self-update relies only on a SHA-256 from the same GitHub channel, with no signature; the installer JS only writes logs, failure still restarts, and the 180-second timeout continues anyway; the README's "both checks must match" does not match the implementation | `host/update.py:213,299-400,403-500`, `host/webui/core.py:804-851` |
| **H4** | The video send thread calls blocking `conn.send`, while the uplink thread modifies the timeout of the same socket; large frames or slow links can block or falsely disconnect | `host/server.py:250-274,371-400` |
| **H5** | Touch: unchecking at runtime has no effect; `TouchServer.stop` does not close connected clients; multiple connections share an unlocked `Injector`; tray hide does not release keys; NOTICE type mismatch means it never displays | `host/webui/core.py:151-155,378-394`, `host/webui/bridge.py:83-87,319-335`, `host/touch.py:401-464,603-612` |
| **H6** | Administrator process + unauthenticated localhost:27184 lets local processes inject mouse events; bridge `open_url/open_dir` have no allowlist and the page has no CSP | `host/touch.py:431-444`, `host/webui/bridge.py:101-109`, `tools/release.py:304-309` |
| **H7** | The legacy data migration chain is only called from the abandoned Tk entry point; uninstall deletes all application data including `github.token` but does not remove the boot task/Run entry | `host/settings.py:31-43`, `host/paths.py:104-169`, `host/app.py:4810-4814`, `tools/installer/DroidExtend.iss:214-257` |
| **H8** | Link-loss recovery depends on a `put()` write failure or a new accept, and `_tick` does not run when `capture=None`; the APK update prompt timeout semantics are the opposite of the comment, and unattended startup can block for up to 300 seconds | `host/server.py:237-276,402-435`, `host/session.py:1211-1246,1386`, `host/webui/core.py:160-185` |

**Conclusion: do not skip the audit and start writing Rust; nor is "fix only the critical issues" a valid end state.** Recommended route B: first keep the old version as a runnable baseline and freeze the contracts, then migrate module by module so that every stage is rollback-capable, comparable and acceptance-testable; the end result is a Rust Windows host core with Python removed.

---

## 2. Actual repository structure and technology stack

### 2.1 Directories and code size (measured)

Repository root: `D:\dsh projects\droid-extend` (remote `Blank2007/DroidExtend`, `main` branch, latest tag `v2.4.9`, no `rust-rewrite` branch, no `rust/` directory, clean working tree).

| Area | Size/content | Key facts |
|---|---|---|
| **host/** (including `webui`) | 38 `.py` files, about **22,612 lines / 990 KB** | The largest is the old `host/app.py` at 4,874 lines / 234 KB, **imported nowhere in the repo, a legacy Tk implementation**; the current entry `host/webui/main.py` is 697 lines; `host/session.py` 1,654 lines, `host/webui/core.py` 1,397 lines, `host/capture.py` 1,385 lines, `host/vdd.py` 1,330 lines, `host/webui/window.py` 1,041 lines, `host/win_display.py` 764 lines, `host/touch.py` 612 lines, `host/adb.py` 561 lines, `host/update.py` 538 lines |
| **host/webui/web/** | 3 files, 1,344 lines / 59 KB | `index.html` 117 lines, `app.js` 896 lines, `style.css` 331 lines; purely static, no build toolchain, no remote resources, no CSP |
| **android/** | 15 `.java` files, about **5,253 lines / 213 KB** | `MainActivity` 1,510 lines, `VideoDecoder` 1,043 lines, `StreamClient` 624 lines, `HudView` 502 lines; also `InputQueueTest.java` 197 lines; `AndroidManifest.xml` has `versionCode=65`, `versionName=2.4.9`, minSdk 21, targetSdk 34; **no Gradle**, `android/build.py` manually drives aapt2/javac/d8/zipalign/apksigner |
| **tools/** | release/tooling/native/driver/installer/offline SDK etc. | `tools/release.py` 502 lines; `tools/provision2.py`; `tools/native/DroidCapture.cpp` 1,624 lines + prebuilt `DroidCapture.exe` 221,696 B; `tools/vdd/vdd25/VirtualDisplayDriver` (MttVDD driver, inf, xml, cat); `tools/installer/DroidExtend.iss` 257 lines; `tools/sdk/` ignored by `.gitignore`; `tools/tmp/` ignored |
| **tests/** | 4 files, 483 lines | `test_touch.py`, `test_cursor.py`, `test_update.py`; measured `python -B -m unittest discover -s tests -t . -v`: **Ran 28 tests in 0.574s, OK** |
| **docs/** | `HUAWEI.md` / `HUAWEI.en.md` | Only these two documents (at audit time); the main README, `开发日志.md` (Chinese) and CHANGELOG are at the repository root |
| **CI** | `.github/workflows/ci.yml` (185 lines) | Windows runner, Python 3.12: compileall, unittest, three-way version consistency, hard-coded path scan, PS syntax; the Android job only runs aapt2/javac + InputQueueTest and **does not run `android/build.py`, nor build exe/installer/driver/native** |

### 2.2 Actual runtime technology stack

| Layer | Technology | Evidence/status |
|---|---|---|
| Host language | Python 3 (local machine 3.14.7; CI pinned to 3.12; no requirements/pyproject lock) | `host/webui/main.py` is the only entry point |
| GUI host | pywebview 6.2.1 + WebView2 (local WebView2 Runtime 158.0.4370.61) + pythonnet 3.2.1/CLR | Extensive DLL/CLR adaptation for spaces in the install path; `Bridge.__dir__` is a patch to stop pywebview recursively walking .NET objects ([bridge.py:31-49](</D:/dsh projects/droid-extend/host/webui/bridge.py#L31-L49>)) |
| Window shell | Hand-written Win32 borderless window + GDI title bar + region hole punching + DWM | `window.py`, `caption.py`; not the "fully native title bar" the README claims |
| Packaging | PyInstaller 6.22.3 (onedir + `--uac-admin`, embedding `web/` and CLR dependencies) | Build parameters in `release.py:302-321`; no exe version resource |
| Installer | Inno Setup 6 (ISCC fixed path `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`) | The `.iss` is the source of truth for the Windows installer |
| Video capture/encode | Default native: `DroidCapture.exe` (C++17 + DXGI Desktop Duplication + D3D11 VideoProcessor + NVENC); fallback ffmpeg `ddagrab`/`gdigrab` + NVENC/AMF/QSV/x264/x265/SVT-AV1 | See §4; `DroidCapture.cpp` depends on `nvEncodeAPI.h`, which **does not exist** in the repository; no build script; native cannot be built reproducibly |
| Phone side | Java (Android API 21–34), MediaCodec hardware decode + SurfaceView + self-drawn HUD, no Service/foreground service/boot receiver | `AndroidManifest.xml` |
| Virtual display driver | Third-party/self-maintained `MttVDD` (`Root\MttVDD`, mode table `C:\VirtualDisplayDriver\vdd_settings.xml`, ceiling 90 modes) | `vdd.py`, `win_display.py`, `tools/vdd`, `tools/vdd_install.ps1` etc. |
| Device channel | Bundled `adb.exe`; `adb reverse tcp:27183` (video) / `tcp:27184` (touch) | Host listens on 127.0.0.1; the phone connects out |
| Update | GitHub Releases API + asset `DroidExtend-Setup-<ver>.exe` + `apply_update.ps1` + silent Inno install | Unsigned; see §6 H3 |
| Environment status | **No Rust toolchain installed on this machine** (`rustc`/`cargo`/`rustup` all absent, `~/.cargo` absent); MSVC 2022 exists (`D:\msvc2022`); PATH has no `g++/gcc/cl`; WebView2 and Inno Setup 6 installed | Measured; the toolchain must be prepared before Stage 1 |

### 2.3 Boundaries, coupling and circular dependencies

- **Boundaries**: `host/` and `android/` interact over two TCP protocols (video 27183, touch 27184), exposed through `adb reverse`; there is **no** shared library or local process call between Android and the host.
- **Internal host dependency direction** (no Python import cycles): `main` → `window`/`repair`/`core`/`bridge`; `bridge` → `core`/`window` (lazy `notify`/`tray`/`autostart`/`update`); `core` → `session`/`settings`/`paths`/doc and UI helpers (lazy `adb`/`vdd`/`repair`/`privacy` etc.); `session` → `server`/`capture`/`touch`/`apkver`/`cursor_learn`/`win_display` (lazy `adb`/`vdd`).
- **Real coupling points**: `session.py` orchestrates ADB, display, capture, server, touch, APK and recovery at once; `capture.py` doubles as backend selection/argument assembly/process management/Annex-B splitting/queues/timestamping; `DroidCapture.cpp` doubles as DDA, colour conversion, cursor composition, NVENC, stdout output, stdin keyframes and stats; `StreamClient.java` doubles as socket/handshake/clock/stats; `VideoDecoder.java` doubles as CSD, keyframes, queues, PTS, rendering and latency. These are the main "seams" for a Rust split, and also show that the rewrite should follow module boundaries rather than translate file by file.
- **Cross-process/cross-thread**: the UI thread (Win32/WebView2) exposes RPC through `Bridge`; `Bridge` hands heavy work to daemon threads; `Session`'s pump, capture-boot, `_keep_link`, `_tick`, `dx-lastrun`, `dx-probe` etc. all run in threads; `server` has accept/uplink/send threads (sending actually happens on the pump thread); `touch` has accept/per-connection read/watchdog threads. Shared state is mostly lock-free or single-locked; see §6.
- **Legacy/dead code**: `host/app.py` (old Tk UI, 4,874 lines) is imported nowhere; `host/privacy.py` still has `import tkinter/theme/ui_kit` at top level and is loaded indirectly by the WebUI through `terms_pending`; parts of `host/theme.py`, `host/ui_kit.py`, `host/frameless.py`, `host/anim.py`, `host/tray.py`, `host/applog.py`, `host/notify.py` are still used by new paths and cannot be deleted wholesale; `vdd.set_count`, `install_cmd`, `uninstall_cmd`, `autostart.task_command`, the old `window.py` drag loop, `_native_band` etc. are dead or half-wired.

### 2.4 Engineering and documentation status (affects rewrite acceptance)

- **The version source of truth is spread across three places** (`host/version.py`, `tools/installer/DroidExtend.iss`, `AndroidManifest.xml`); CI only checks that the `versionName` in all three matches; `versionCode` increments, `APP_DATE`, changelog, release notes and artifact-vs-HEAD consistency are not checked.
- **Release script `release.py`**: `--dry-run` is evaluated only after reading the token/git ([release.py:384-392](</D:/dsh projects/droid-extend/tools/release.py#L384-L392>)), so dry-run is impossible without a token; `set_version` rewrites files before the build; `git add -A`; assets with the same name are silently skipped; appending the `### 校验` (Verification) section to the notes body may duplicate an existing section; no artifact/signature verification (§6 M11).
- **Android build**: `android/build.py` depends on `tools/sdk` outside the repository and a fixed R8 jar; when the keystore is missing it auto-generates a random RSA key with a hard-coded password; CI does not build a signed APK.
- **Native build is not reproducible**: `DroidCapture.cpp` line 41 has `#include "nvEncodeAPI.h"`; the repo has neither that header nor a build script/command (`tools/native/build.log` is 0 bytes), only a 221,696 B prebuilt exe; the README says "single-file C++17" but gives no MinGW build instructions.
- **Documentation drift (measured)**:
  - The README still says `DroidExtend-Setup-2.4.6.exe` and "41 MB" ([README.md:53](</D:/dsh projects/droid-extend/README.md#L53>), [README.en.md:58](</D:/dsh projects/droid-extend/README.en.md#L58>)).
  - The last version section in `开发日志.md` (Chinese) is **2.4.2** ([开发日志.md:5290](</D:/dsh projects/droid-extend/开发日志.md#L5290>)) (Chinese), and `CHANGELOG.en.md` is also **2.4.2** ([CHANGELOG.en.md:5649](</D:/dsh projects/droid-extend/CHANGELOG.en.md#L5649>)); **2.4.3–2.4.9 have no standalone sections**, and 2.4.9 is only mentioned in the body ([开发日志.md:5714](</D:/dsh projects/droid-extend/开发日志.md#L5714>)) (Chinese).
  - The README says "since 1.9.3 it no longer skips to the next keyframe under backlog" ([README.md:533-538](</D:/dsh projects/droid-extend/README.md#L533-L538>)), but 2.4.9 still has `STALE_SKIP_US=120000` and `skipToNextKey` triggered on 3 consecutive input-full events ([StreamClient.java:407-409](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L407-L409>), [VideoDecoder.java:626-637](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L626-L637>)).
  - The README says timestamps are taken "at frame capture" and latency is "host send → actually on screen" ([README.md:336-340](</D:/dsh projects/droid-extend/README.md#L336-L340>)); the source actually **stamps when the reader reads the encoded bytes**, and the endpoint is **before** `releaseOutputBuffer` is called (see §4).
  - `tools/latency.py` still filters on the old field `latency_avg_ms` ([latency.py:97-103](</D:/dsh projects/droid-extend/tools/latency.py#L97-L103>)), while the phone currently emits `latency_p50_ms`/`latency_p90_ms` etc. ([StreamClient.java:574-588](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L574-L588>)), so a normal run usually captures no `perf` lines.
  - The README still claims `server.py` has a "frame queue + frame-drop policy", but `put()` actually writes synchronously ([server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)).
  - These show that: **before rewriting, the "fact list" and documentation source of truth must be frozen first**; otherwise new/old comparisons will misjudge "doc right, code wrong" or vice versa.

---

## 3. Core modules and end-to-end data flow

### 3.1 Startup, running, shutdown

**Entry point**: [host/webui/main.py](</D:/dsh projects/droid-extend/host/webui/main.py>) (no argparse).

1. `--fix-display` is handled before loading CLR/WebView2; it calls `webui.repair.fix_display()` and then exits ([main.py:110-123](</D:/dsh projects/droid-extend/host/webui/main.py#L110-L123>)).
2. Redirects stdout/stderr to `logs/boot.log` in the program directory (falls back to `%TEMP%` if unwritable) and installs `sys.excepthook` ([main.py:33-88](</D:/dsh projects/droid-extend/host/webui/main.py#L33-L88>)).
3. CLR/pythonnet and WebView2 DLL adaptation, WebView2 registry probing ([main.py:126-389](</D:/dsh projects/droid-extend/host/webui/main.py#L126-L389>)).
4. Single-instance mutex `Local\DroidExtend.SingleInstance`; if an instance already exists, find the window by title + size and activate it ([window.py:287-340](</D:/dsh projects/droid-extend/host/webui/window.py#L287-L340>)).
5. Construct `Core` (starts the three threads `dx-lastrun`, `dx-probe`, `dx-tick`; [core.py:108-121](</D:/dsh projects/droid-extend/host/webui/core.py#L108-L121>)) → `Bridge` → create the pywebview window hidden → `webview.start(...)`.
6. `after_start`: wait for HWND (`sleep(1.2)` + up to 50×0.2s search), wrap `Win`, register the `WM_QUERYENDSESSION` hook, DWM dark mode, GDI title bar and region hole punching, restore geometry, show; then register `window.events.closing`, `core.on_quit`, `start_tray`; handle `--minimized`, `--stream` ([main.py:587-666](</D:/dsh projects/droid-extend/host/webui/main.py#L587-L666>)).
7. The UI polls `snapshot()` and incremental `logs()` every 400ms; there is no server-side push ([app.js:107-117,639-640](</D:/dsh projects/droid-extend/host/webui/web/app.js#L107-L117>)).

**Shutdown**:

- X/Alt+F4/taskbar close enters `Bridge.on_closing` through the pywebview `closing` event; if not already exiting it always starts a `dx-close` thread and returns `False`; `close_asked()` then decides `ask`/`tray`/`quit` from `close_action` ([bridge.py:337-376](</D:/dsh projects/droid-extend/host/webui/bridge.py#L337-L376>)).
- `quit_app()` → `dx-quit` thread: `stop_tray` → `Core.shutdown()` → `view.destroy()` ([bridge.py:190-226](</D:/dsh projects/droid-extend/host/webui/bridge.py#L190-L226>)).
- `Core.shutdown()`: `session.shutdown()`; if `vdd_off_mode=="deep"` and we had connected/cast before, forcibly disable the device node; clear adb reverse and call `kill_server()`; delete `.dx-running` ([core.py:1257-1300](</D:/dsh projects/droid-extend/host/webui/core.py#L1257-L1300>)).
- Shutdown/logoff: `WM_QUERYENDSESSION` → `_shutdown_hook` waits at most 2 seconds for `core.prepare_power_off()` → `repair.release_display(disable_node=True, fast=True)` ([window.py:532-561](</D:/dsh projects/droid-extend/host/webui/window.py#L532-L561>), [core.py:1231-1255](</D:/dsh projects/droid-extend/host/webui/core.py#L1231-L1255>)).
- After a crash/abnormal exit, the next startup's `_check_last_run()` sees `.dx-running` and redoes VDD/release display ([core.py:1178-1229](</D:/dsh projects/droid-extend/host/webui/core.py#L1178-L1229>)).
- Races and gaps in the shutdown flow are covered in §6 H2/H5/M9.

### 3.2 Device discovery, connection, disconnection, reconnection

1. `probe_device()` only runs `adb devices` and picks the first `state=="device"`; `find_device()` gives a plain-language reason on failure ([session.py:789-829](</D:/dsh projects/droid-extend/host/session.py#L789-L829>)).
2. `Core._start_work`: `find_device` → `apply_display` → `prepare_device` → `start_stream`, then `streaming=True` on success; on exception it only returns to `ready` and does not roll back the attached virtual display ([core.py:1324-1346](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1346>)).
3. `prepare_device()`: `adb reverse --remove-all` (this clears other tools' reverse mappings on that device) → recreate the two reverse mappings 27183 and 27184 → check/install APK (old-version popup confirmation; `_ask_install` timeout semantics in §6) → on `auto_launch`, force-stop and `am start` ([session.py:831-931](</D:/dsh projects/droid-extend/host/session.py#L831-L931>)).
4. `start_stream()`: learn cursor profile → create `StreamServer` (binds `127.0.0.1:27183`, `SO_REUSEADDR`) → set `capture=None` → start `TouchServer` (27184) according to `cfg.touch` → start the daemon pump thread ([session.py:934-962](</D:/dsh projects/droid-extend/host/session.py#L934-L962>), [session.py:1211-1246](</D:/dsh projects/droid-extend/host/session.py#L1211-L1246>)).
5. On the phone, `StreamClient` connects to 27183, sends `DXH1 <panel hz>` and `DXP1 <portrait>`, receives the `DXS3` header (width/height/fps/hostNowUs/note), and establishes the clock skew; sends hello once more; then reads `len + stamp + payload` and feeds the decoder; every 2 seconds it sends `DXU1` stats, and screen/exit events go uplink via `DXL1` ([StreamClient.java:263-347,384-604](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L263-L347>)).
6. On the host, `_on_client` sends the header after receiving a connection and triggers capture-boot; `_pump_loop` waits for capture to be ready, and each round does `get_units(0.4)` → `server.put(units)` → `_tick()` → `_watch_capture()`. If capture stalls for 3 seconds or the process dies, `_recover_capture` runs; if the size changes, the client is dropped so the phone re-handshakes ([session.py:1211-1338](</D:/dsh projects/droid-extend/host/session.py#L1211-L1338>)).
7. Reconnection: `_tick` calls `_keep_link` every ≥0.75s; but `_keep_link` only runs when `server.conn is None`; it redoes `adb devices` and both reverse mappings, normally every 2s with 6s backoff ([session.py:1365-1438](</D:/dsh projects/droid-extend/host/session.py#L1365-L1438>)). `conn` is mainly cleared by a `put()` write failure or overwritten by a new accept; an uplink EOF does not clear it ([server.py:237-276](</D:/dsh projects/droid-extend/host/server.py#L237-L276>)).
8. On the phone, disconnection does not exit: `onDisconnected` only releases the WakeLock; `InputClient` reconnects every 700ms; video reconnection is retried after the `startClientOnce` read loop fails; going to the background does not stop it (only `isFinishing` stops it).

### 3.3 Virtual display creation, configuration, destruction

1. **State detection**: `vdd.status()` returns `ready` (adapter exists) / `node` (device node exists; `enabled` reflects the state) / `staged` / `download` / `missing`; `find_vdd_adapter` matches three passes over `id` / monitor `id` / `desc` and excludes external virtual displays such as MuMu, Parsec and GameViewer ([vdd.py:83-216](</D:/dsh projects/droid-extend/host/vdd.py#L83-L216>)).
2. **Install/uninstall/enable-disable**: the WebUI only goes through `vdd_install.ps1` / `vdd_uninstall.ps1` (`.bat`/`install_cmd`/`uninstall_cmd` are only called from the old Tk entry point and are unwired); elevation uses `Start-Process -Verb RunAs` or `ShellExecuteExW`; UAC cancellation is detected via 1223/text matching ([vdd.py:272-393,572-684](</D:/dsh projects/droid-extend/host/vdd.py#L272-L393>)). `set_enabled` uses PowerShell PnP to enable/disable the node; `set_enabled_fast` directly uses `pnputil /disable-device` to skip enumeration and does not verify the result by default ([vdd.py:1151-1318](</D:/dsh projects/droid-extend/host/vdd.py#L1151-L1318>)).
3. **extend display creation**: `apply_display` finds the adapter → `_ensure_vdd_on` if needed → `_match_phone` (matches resolution by phone physical size and orientation) → `_fit_size` (if the mode table lacks the target size, `vd.add_resolution` writes XML and calls `reload_modes`) → `_put_on_desktop` (multiple rounds of `attach(name, prefer=...)`, `extend_topology()` if needed, and finally `restart_device`) → `_position_for` computes coordinates → `_set_mode_retry` → verify `desktop_rect` ([session.py:325-430,451-530,613-719](</D:/dsh projects/droid-extend/host/session.py#L325-L430>)).
4. **mirror mode**: does not attach a virtual display; directly picks the physical screen as `target`/`rect` ([session.py:329-343](</D:/dsh projects/droid-extend/host/session.py#L329-L343>)).
5. **Destruction**: `Session.stop` first stops touch/capture/server, then `adb.force_stop`; if `restore_display` and `_display_applied`, it calls `wd.detach(name)`; if `vdd_off`, it disables the node according to the mode ([session.py:1582-1647](</D:/dsh projects/droid-extend/host/session.py#L1582-L1647>)). `detach` clears `_display_applied` before calling; on failure it only logs and does not retry ([session.py:1629-1638](</D:/dsh projects/droid-extend/host/session.py#L1629-L1638>)).
6. **Cleanup and self-healing**: `cleanup_orphans` only detaches non-primary entries in `is_our_display ∩ live_monitors` and refuses to detach the last remaining screen ([win_display.py:605-668](</D:/dsh projects/droid-extend/host/win_display.py#L605-L668>)); `--fix-display` prompts the user to exit first if an instance is running, otherwise releases the display and disables the node; startup `.dx-running` self-healing works the same way. **The fast-path hard-coding of `ROOT\DISPLAY\0001` is described in §6 H1.**

### 3.4 Video and touch pipelines

See §4 (video) and §6 H4/H5/M4 (touch) for details. One-sentence data flows:

- **Video**: virtual display/desktop → `DroidCapture` (DDA→GPU conversion→NVENC) or ffmpeg (ddagrab/gdigrab) → stdout Annex-B AU → `capture` reader `os.read` stamps → `StreamServer.put()` synchronously writes the socket → adb reverse → phone `StreamClient` receives → `VideoDecoder` MediaCodec → Surface.
- **Touch**: Activity `handleTouch` recognises single-finger/two-finger/long-press/drag/two-finger tap → `InputClient` enqueues into `InputQueue` (MOVE coalescing, 16ms throttling) → 9-byte `<BHHI>` over TCP 27184 → host `TouchServer` reads, coalesces consecutive MOVEs, runs the double-click state machine → `Injector` `SendInput` injects into the Windows desktop.

### 3.5 Configuration, update, install and uninstall

- **Configuration**: `paths.data_dir()` defaults to the program root (the repository root when running from source) and can be overridden by `%DROIDEXTEND_HOME%`; `settings.json` has 44 allowlisted keys (19 primary + 25 extension keys); `load` only performs allowlist/narrow type conversion, and a corrupt file silently falls back to defaults; `save` is atomic (mkstemp + fsync + `os.replace`), but keys outside the allowlist are dropped; no schema version or backup ([settings.py:48-217](</D:/dsh projects/droid-extend/host/settings.py#L48-L217>)).
- **Legacy data migration**: `settings.migrate_legacy` (`~/.droidextend`), `paths.migrate_old_data_dir`, `paths.clean_old_temp` are only called from the old `host/app.py` (§6 H7).
- **Update**: auto-checks once about 3 seconds after startup (requires the privacy terms to be accepted, [core.py:434-446,701-719](</D:/dsh projects/droid-extend/host/webui/core.py#L434-L446>)); the stable channel uses `/releases/latest`, and ticking "测试版也算上" (include pre-releases) uses `/releases?per_page=20`; the asset name must be `DroidExtend-Setup-*.exe`; verifies SHA-256, HTTPS/GitHub domain allowlist, 200MB limit, MZ header, and `.part` atomic replacement; no code signing; `signature_status` is only called by the old app ([update.py:161-324,338-355](</D:/dsh projects/droid-extend/host/update.py#L161-L324>)).
- **Install/restart**: writes `apply_update.ps1` into `update_dir`; a background PowerShell waits for the original PID to disappear (up to 180 seconds; continues after timeout) → Inno `/SILENT /NORESTART /DIR=...` → restarts the exe → deletes the installer/script; returning success only means the script has started; failure is not reported back to the UI; `core._install_update_work` does not pass `cancel`, and there is no cancel button ([update.py:377-500](</D:/dsh projects/droid-extend/host/update.py#L377-L500>), [core.py:804-851](</D:/dsh projects/droid-extend/host/webui/core.py#L804-L851>)).
- **Installer**: `DefaultDirName={localappdata}\Programs\DroidExtend`, `PrivilegesRequired=admin`, in-place upgrade, `CloseApplications=force`, cn/en bilingual; `[UninstallDelete]` deletes data under `{app}`, `updates`, `tools`, `logs`, `_runtime`, `diagnostics`, and `%LOCALAPPDATA%\DroidExtend` (including the release token); `[UninstallRun]` only does taskkill + the unwired `uninstall-cleanup.txt`; **it does not clear the boot task/Run entry and does not uninstall the driver** ([DroidExtend.iss:35-257](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L35-L257>)).
- **CI**: only compile/unit tests/version consistency/path scan/PS syntax + Android aapt2/javac/InputQueueTest; does not verify F5 install/upgrade, exe/APK builds, signing, uninstall, migration or updates.

---

## 4. Dedicated audit of the video pipeline

### 4.1 Actual capture, frame format, encoders and fallback paths

| Backend | Capture API / frame format | Conversion/cursor | Encoding | Applicability/fallback |
|---|---|---|---|---|
| **native `DroidCapture.exe`** (C++17, default preferred) | DXGI Desktop Duplication `AcquireNextFrame` → D3D11 BGRA texture; each frame is `CopyResource`d into its own back-buffer texture; encoding only happens when desktop content is fresh, and repeated frames re-encode the previous NV12 frame | D3D11 `VideoProcessorBlt` single GPU pass: BGRA→NV12 (BT.709 full→16-235), scaling, cursor substream overlay (alpha blend, `UpdateSubresource` only when the shape changes); **no full-frame GPU→CPU readback**; 3 rotating NV12 slots | NVENC (`nvEncodeAPI`): H.264 High / HEVC Main; ULTRA_LOW_LATENCY, `frameIntervalP=1` (no B-frames), `zeroReorderDelay=1`, `enableLookahead=0`, `repeatSPSPPS=1`; CBR or VBR+CQ; VBV defaults to 4 frames (`DX_VBV_FRAMES` overridable); default infinite GOP (`a.gop==0`), on-demand IDR; `t_acq` only goes into the NVENC input timestamp | h264/hevc + NVENC only; requires `DroidCapture.exe` and NVENC; on failure/timeout `capture.start` falls back to ffmpeg. Source/header are not in the repository; the build is not reproducible |
| **ffmpeg `ddagrab`** | `d3d11va=gpu:N` + `ddagrab=output_idx=N:framerate=F:draw_mouse=...`; `select=gt(n,0)` drops the first frame; when the size matches, hardware frames go directly to NVENC (whether FFmpeg makes an extra copy internally cannot be proven from the repository); **when the size differs from the target** `hwdownload,format=bgra,scale=W:H,format=nv12` causes a GPU→CPU round trip | CPU scale + NV12 conversion (size-mismatch path only) | nvenc (`-tune ll -bf 0 -zerolatency 1 -delay 0`, CBR or VBR `-cq`, `-b:v/-maxrate/-bufsize`, `-g`); also supports AMF/QSV/x264/x265/SVT-AV1 | When native is unavailable or the encoder is not h264/hevc: `gdigrab` → `ddagrab`; each backend gets a 1.2-second probe; default GOP 1 second |
| **ffmpeg `gdigrab`** | GDI screen capture (CPU) → `-vf fps=F` → `yuv420p` → encoder (implicit upload) | CPU end-to-end | Same as above | Last-resort fallback; high CPU usage |

**Key parameters and evidence** ([DroidCapture.cpp:940-1053,1071-1109,1340-1595](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L940-L1053>)；[capture.py:957-1196](</D:/dsh projects/droid-extend/host/capture.py#L957-L1196>)):

- **Encoder fallback/selection**: `Capture.start` order: when `cfg.encoder == auto`, first native (if h264/hevc and native is available) → ddagrab → gdigrab; otherwise gdigrab → ddagrab. `best_encoder` is defined but **never called**; `apply_to_cfg` also does not normalise the encoder; after a capture process crash, `_recover_capture` creates a new `Capture` each time, with no "degrade to the next backend after repeated failures" strategy (`[capture.py:188,1005,1171-1196](</D:/dsh projects/droid-extend/host/capture.py#L1171-L1196>)`, `[session.py:1281-1338](</D:/dsh projects/droid-extend/host/session.py#L1281-L1338>)`).
- **Capture clock and frame dropping**: native takes `t_acq` after `AcquireNextFrame`; if `t_acq < next_tick` (this tick has already been missed), it immediately calls `ReleaseFrame` and drops that unencoded frame; when there is no new frame it re-encodes the previous NV12 frame (`repeat`); `next_tick` advances on an absolute time grid and skips ticks when late (`DroidCapture.cpp:1398-1405,1472-1485,1561-1566`). FFmpeg's `-vf fps=F` also drops frames upstream.
- **Colour and cursor**: full-range BT.709 RGB input, nominal 16-235 output ([DroidCapture.cpp:1071-1089](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1071-L1089>)); whether the cursor is inside the output rect is determined by Win32 `GetCursorInfo` + `PtInRect`, with hotspot alignment and edge clipping, blended as a second VideoProcessor input stream in the same Blt.

**Latency definition (very important; see §10 for details)**: the current "end-to-end latency" = **the time from when the host reader's `os.read` gets the encoded output bytes to the `nowUs` taken just before the phone calls `releaseOutputBuffer`** ([capture.py:1303-1345](</D:/dsh projects/droid-extend/host/capture.py#L1303-L1345>), [VideoDecoder.java:813-838](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L813-L838>)). It **does not include** DDA capture, GPU conversion, NVENC encoding or the wait before the stdout pipe, nor does it **include** SurfaceFlinger composition/vsync/actual present after `releaseOutputBuffer`. Describing numbers under this definition as "capture→on-screen" or "host send→actually on screen" is inaccurate (the README currently puts it that way; §2.4). Multiple AUs split from the same `os.read` chunk share one `stamp` ([capture.py:1343](</D:/dsh projects/droid-extend/host/capture.py#L1343>)), so different frame rates/bitrates/backends produce different errors.

### 4.2 CPU/GPU copies and data-flow analysis

| Path | GPU/CPU copies | Evidence level |
|---|---|---|
| native | DDA BGRA texture → `CopyResource` (GPU) → VideoProcessor Blt (GPU, BGRA→NV12 + scale + cursor) → NVENC input (mapped GPU resource) → **only the compressed bitstream is read back to the CPU via `LockBitstream`** → stdout | Source-confirmed ([DroidCapture.cpp:1429-1452,1489-1538](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1429-L1452>)) |
| ddagrab same size | Handled inside FFmpeg; the repo has no explicit `hwdownload`, but the README/code cannot prove there is no intermediate conversion | Source-inferred + needs measurement ([capture.py:1028-1069](</D:/dsh projects/droid-extend/host/capture.py#L1028-L1069>)) |
| ddagrab size mismatch | Explicit `hwdownload,format=bgra` (GPU→CPU) → CPU scale+NV12 → implicit encoder upload (CPU→GPU) | Source-confirmed ([capture.py:1063-1069](</D:/dsh projects/droid-extend/host/capture.py#L1063-L1069>)) |
| gdigrab | CPU GDI capture → CPU fps/yuv420p → encoder upload | Source-confirmed |
| Receive/decode side | Phone MediaCodec hardware decode outputs to Surface; no audio, no encoder-side "readback" | Source-confirmed |

**Conclusion**: native's GPU path structurally avoids full-frame readback, which explains the direction of the historical log claims that "native starts about 2.3 seconds faster than ddagrab, uses lower memory bandwidth and has steadier tail latency"; but that is a **C++ native vs ffmpeg** historical comparison, not a Rust benefit. It also illustrates that **a Rust rewrite of the host orchestration layer will not automatically improve the capture/conversion/encode stage** unless the capture binary itself is rewritten and measured.

### 4.3 Frame queues, backpressure, frame dropping, timestamps and synchronisation

- **Host side**: `capture.py`'s `MAX_QUEUE=6` is the only queue; the reader is backpressured on `_cv.wait` and does not read the pipe when the queue is full ([capture.py:873,1338-1359](</D:/dsh projects/droid-extend/host/capture.py#L873,1338-L1359>)). `StreamServer.put()` synchronously writes the socket per AU on the pump thread, with **no send queue and no frame-drop policy** ([server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)); a slow phone backpressures the capture pipe via `send_wait=0.25s`/`send_stall=2.0s`, eventually possibly dropping pre-encode frames or triggering recovery.
- **Android side**: `VideoDecoder.QUEUE_WAIT_MS=2` (the source comment explicitly says 40ms once caused latency to go 15→43ms), `DEQ_TIMEOUT_US=1000`, `DEQ_OUTPUT_US=5000`, `MAX_IN_FLIGHT=0` (dead branch), `STALE_SKIP_US=120000` (120ms); `feed` waits 2ms when the input queue is full without dropping frames; on 3 consecutive `queueFullRun` or audio/latency lagging by 120ms, `skipToNextKey("...")` runs `flush` on the decoder and sends `DXK1` uplink to request a keyframe ([VideoDecoder.java:33-66,211-237,626-719](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L33-L66>), [StreamClient.java:407-427](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L407-L427>)).
- **Two contradictory output policies**:
  - `drainLoop` (the thread currently started by `configure→startDrain`) drains the whole output queue in one go, **does not render old frames, and only displays the newest frame** ([VideoDecoder.java:756-838](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L756-L838>)).
  - `drain()` (only a fallback inside `queue()` when `drainThread==null`) calls `releaseOutputBuffer(last, true)` on every ready frame, and its comment explicitly says "dropping old frames halves the number of frames the panel receives" ([VideoDecoder.java:871-916](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L871-L916>)).
  - Historically 1.9.3 was reverted because "only show the last frame" made the displayed frame rate drop from 120 to 80; 2.x reintroduced not rendering old frames in `drainLoop`. **Both policies coexist and the comments contradict each other; which one actually takes effect and whether displayed frames are dropped needs real-device verification** (`[needs device verification]`).
- **Timestamps/synchronisation**:
  - Host `clock.now_us()` uses `time.monotonic()*1e6` to avoid wall-clock jumps; but **the stamp is taken after the reader reads the encoded bytes**, not at capture time; AUs in the same chunk share it.
  - The phone obtains `clockSkewUs` during the handshake; early on it is corrected with negative samples/minimum latency, then resynchronised by window drift; `latUs > 120ms` skips to the next keyframe (`[StreamClient.java:300-347,449-541](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L300-L347>)`).
  - **PTS is synthetic**: `frameIndex * 1e6 / max(fps,1)`, not the host stamp ([VideoDecoder.java:697-703](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L697-L703>)); no audio, no A/V sync; overall it is a latest-wins screen-mirroring semantic.
  - Latency statistics: `noteShown` uses `nowUs - hostStampUs`, clamps negative values to 0, ignores values over 10s or earlier than -2ms; `latency_p50/p90` use a 256-frame ring window; `max` resets when read; `net_ms = max(recvUs - hostStamp,0)`, `dec_ms = nowUs - recvUs`; `iq_ms = handUs - recvUs`, `codec_ms = nowUs - handUs` (`[VideoDecoder.java:291-338,814-870,934-964](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L291-L338>)`).
  - The host log line `发送 X Mbps` (sending X Mbps) uses the difference of `capture.stats["bytes"]` (bytes read by the reader), not bytes actually sent on the socket; `send_ms`/`server.stats.bytes` do not feed that line ([session.py:1444-1455,1519-1530](</D:/dsh projects/droid-extend/host/session.py#L1444-L1455>), [server.py:134-135](</D:/dsh projects/droid-extend/host/server.py#L134-L135>)).

### 4.4 Release and responsibility mixing

- `Capture.stop()` kills the child process and closes the pipes, but **does not join the reader/stderr threads** ([capture.py:1368-1381](</D:/dsh projects/droid-extend/host/capture.py#L1368-L1381>)); the native teardown order is reverse-order release ([DroidCapture.cpp:1598-1623](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1598-L1623>)), and the control thread `std::thread(control_thread).detach()` reads stdin ([DroidCapture.cpp:1049](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1049>)).
- `VideoDecoder.reset()` does `stop/release` without joining, which races with `drainLoop`/`showOne`; when `configure` retries it does not release the codec opened the first time; `reset` does not clear `latWinN`/`handed`/`droppedOutput` ([VideoDecoder.java:400-475](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L400-L475>)).
- Responsibility mixing was described in §2.3: the capture binary simultaneously does DDA, colour, cursor, encoding, protocol output and stats; `capture.py` simultaneously does backend, args, process, Annex-B splitting, queues and stamping; `session.py` handles lifecycle, recovery and IDR as well; `server.py` is relatively clean; Android's `StreamClient`/`VideoDecoder` handle transport/clock/stats/decoding/rendering.
- **Explicit defect in video sending**: after `select` reports writable, `StreamServer._write()` calls blocking `conn.send(view)`; the timeout of the same `conn` is set to `HELLO_LATE=3s` or `UPLINK_POLL=0.5s` by the uplink thread, and the uplink thread may call `settimeout` concurrently; with large keyframes or slow USB, `send` can block until timeout and raise `OSError` which is treated as a disconnect, or it can block the pump thread for a while ([server.py:250-274,371-400](</D:/dsh projects/droid-extend/host/server.py#L250-L274>)). **Source-confirmed; trigger probability and real impact need slow-link/large-IDR measurement**.

### 4.5 What architecture can improve vs what must be measured

| Category | Improvable by architecture/code | Must be measured / cannot be assumed from a rewrite |
|---|---|---|
| Capture/encode | Split responsibilities, per-AU timestamps (`t_acq/t_enc` travelling with the packet), explicit backpressure policy, encoder-failure degradation, cancellation/timeouts; put GPU resource ownership inside an RAII boundary | Actual DDA/NVENC throughput, encode-time p50/p90, GPU usage, capture-interval jitter, repeated/dropped frames; native's internal `perf` is currently discarded by the host (only the last 4000 characters of stderr are kept, [capture.py:923-941](</D:/dsh projects/droid-extend/host/capture.py#L923-L941>), [DroidCapture.cpp:1568-1595](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1568-L1595>)) |
| Transport/send | Remove the shared socket timeout; switch to a single writer + non-blocking/chunked send + independent timeout; define clear drop/disconnect boundaries; observable send queue and byte counts | Current USB/adb reverse actual throughput (13.7–597 Mbps depending on cable/port), large-keyframe bursts, impact of send blocking on p99 |
| Decode/display | Unify the `drainLoop` and `drain` strategies; safe join/ownership transfer for `reset`; cleanup on configure failure; fixed PTS/display semantics | Real present time of SurfaceFlinger/vsync, fixed MediaCodec pipeline depth, frame drops/displayed frame rate at 120fps; whether `drainLoop` actually drops displayed frames |
| Timestamps/measurement | Per-frame timestamp chain (capture→encode→send→receive→enqueue→output→release→present); host log reports real socket bytes; correct the documentation wording | True end-to-end latency (requires FrameTimeline/SurfaceFlinger or external high-speed camera calibration); whether the Rust-vs-Python difference exceeds noise |
| Performance | Remove Python orchestration overhead (how much is unmeasured), reduce copies/threads/locks, lower memory/startup time (benefit yet to be measured) | **Rust will not change the MediaCodec pipeline, USB physical bandwidth, NVENC encode time or DWM/VDD composition**; "low latency or high FPS" cannot be promised |

**Rust ≠ low latency**: according to the existing code, end-to-end latency is mainly composed of DDA→NVENC latency, USB/adb reverse, the phone MediaCodec pipeline (historical `codec_ms` is roughly one frame interval: 120fps 10–12ms, 90fps 17–18ms) and composition/vsync; host Python orchestration, pump and send may contribute a few milliseconds and can cause tail latency, but **no isolated measurement exists yet**. In addition, `DroidCapture` itself is already C++, so rewriting the host layer will not change it.

---

## 5. Module assessment matrix

> Ratings are qualitative judgments; evidence line numbers are in the respective sections. `Benefit` indicates the type of benefit; `Risk` covers compatibility/delivery/testing difficulty.

| Module | Current implementation (evidence) | Rust adaptation difficulty | Rewrite benefit | Rewrite risk | Recommended approach | Acceptance method |
|---|---|---|---|---|---|---|
| **App entry/lifecycle** | Single entry point `host/webui/main.py`; startup does CLR/WebView2/space-path adaptation, `after_start` polls HWND; `.dx-running` self-healing; exit joins for 30s; `Core.start/stop` have no guards; an exception in `on_closing` does not exit (§3.1, §6 H2) | High | Medium-high: memory safety, explicit state machine, removal of pythonnet/CLR/startup hacks, lower abnormal-exit risk | High: WebView2 initialisation/exit, single instance/tray/shutdown budget, compatibility with old behaviour | **Conditional rewrite**; stage 7; keep `--fix-display` as an independent lightweight bin; freeze close/self-healing semantics first | Startup/shutdown/power-off/crash-recovery E2E; no leftover processes/ports/virtual screens; cold start n≥10 |
| **Configuration system** | `settings.py` 44-key allowlist, no schema version, corrupt file silently falls back to defaults, `bool("false")` is True, `theme`/`auto_extra` not persisted, legacy migration broken (§2.4, §6 H7/M1/M6) | Low | Medium: fixes persistence/migration/type safety/diagnosability; benefit is in maintainability and compatibility, not performance | Medium: upgrade/downgrade compatibility, old directory migration, user settings must not be lost | **Rewrite recommended (priority)**; stage 1; serde + explicit schema version + backup + migration + unknown-key policy | 44+ key round-trip/corruption/migration/concurrent-save tests; old 2.4.9 settings readable; theme/autostart parameters preserved after restart |
| **ADB/device management** | `adb.py` is 561 lines, wrapping the adb subprocess; `run` kills on timeout, then a second `communicate()` has no timeout; `_powershell` is not killed on timeout; `prepare_device` clears all reverse mappings; APK version/install/update confirmation (§3.2, §6 H7/H8/M3) | Medium | Medium-high: cancellation/timeouts/clear structure, error classification, testable device/tunnel; does not change adb itself | Medium: USB/driver/Huawei/HDC compatibility, multi-device selection, APK signing | **Rewrite recommended**; stage 2; pure Rust wrapper around adb.exe + injectable Transport for unit tests | On-device connect/disconnect/reconnect; multi-device/unauthorized/offline; old/new APK versions/incompatible reinstall; reverse does not delete other tools' mappings |
| **Communication protocol** | Video DXS3 + DXH1/DXP1/DXU1/DXL1/DXK1; touch 9-byte `<BHHI>`; no version/capability negotiation; comments in `server.py`/`touch.py` still describe the old protocol; fixed ports 27183/27184 ([server.py:1-14,85-97](</D:/dsh projects/droid-extend/host/server.py#L1-L14>), [touch.py:7-12,37](</D:/dsh projects/droid-extend/host/touch.py#L7-L12>)) | Medium | High: protocol logic fully unit-testable, clear errors/ownership, centralised clock and backpressure; fixes the shared-socket problem | Medium: Android-side compatibility, handshake/clock/late hello, old APK | **Rewrite recommended (freeze first)**; stage 3; write test vectors and compatibility matrix before implementing; keep touch protocol 9-byte compatible | Old APK interoperates with new host; new protocol/old host tested both ways; handshake/late hello/uplink/disconnect/clock drift; large-frame send |
| **Virtual display control** | `win_display.py` 764 lines (CCD/DEVMODE/topology); `vdd.py` 1,330 lines (PS/nefcon/PnP/mode XML); `repair.py` hard-codes `ROOT\DISPLAY\0001`; self-healing/shutdown fast path; inconsistent third-party virtual display filtering (§3.3, §6 H1/M7) | Very high | Medium: main benefit is correct ownership, diagnosable errors, testable state; **limited performance/feature benefit**, because Windows display API complexity is unchanged | Very high: CCD flags, ABI structs, UAC, PnP instance numbers, driver mode-table ceiling, Windows topology memory, coexistence with third-party virtual displays | **Conditional rewrite; fix ownership/self-healing first, do not push beyond stages 1-4**; stage 4; direct Win32/CCD wrapper + keep scripts/nefcon as replaceable backend; no fixed instance ids | Multi-virtual-adapter real device (≥2 third-party virtual screens + MttVDD at different indices); UAC cancel/deny/no admin; extend/mirror/retarget; 2-second shutdown cleanup; `--fix-display`; mode table ≤90 |
| **Desktop capture** | `capture.py` (DroidCapture/ffmpeg process management, Annex-B splitting, queues, stamping) + `DroidCapture.cpp` (DDA/D3D11 conversion/cursor/NVENC, 1,624 lines, no headers/build script) | High | Medium-high: orchestration layer can drop Python/copies, unify timestamps and backpressure; **if the capture binary itself is rewritten, both benefit and risk need measurement** | High: DDA multi-GPU, cursor, colour, NVENC, GPU resource lifetime, non-reproducible native build | **Keep the native sidecar first, rewrite only the orchestration layer (starting at stage 5); Rust DDA/NVENC as a later independent experiment, not committed in the first release** | Capture FPS/fresh-content ratio/encode time/GPU; multi-GPU/multi-output/no VDD; cursor/colour regression; process crash recovery |
| **Video encoding** | Mainly NVENC (native and ffmpeg nvenc); supports HEVC/H.264, CBR/VBR/CQ, P1–P7, GOP/VBV; encoder fallback is not automatic (`best_encoder` dead code) | High (if rewriting the encoder) / Low (if keeping it) | **Low**: rewriting the encoder is pointless; the Rust wrapper's benefit is mainly errors/parameters/lifetime | High: picture quality/latency/driver compatibility | **Keep existing**: FFmpeg/NVENC + `DroidCapture` encoding paths; Rust only handles parameters, process orchestration and observable metrics | Encoder throughput/quality/latency comparison under the same configuration; encoder-failure degradation; archive of effective parameter values |
| **Touch input** | Android `InputQueue` 9B protocol, 16ms throttling, MOVE coalescing; host `TouchServer`/`Injector`; complete gesture state machine; `core.py` runtime switch has no effect, NOTICE type mismatch, multi-connection lockless, tray does not release (§3.4, §6 H5/M4) | Medium | Medium-high: testable state machine, explicit connection ownership, fixes for runtime switch/notification/multi-connection; directly improves reliability and testability | Medium: coordinates/DPI/multi-monitor/scaling, Win32 `SendInput` permissions, Android gesture compatibility | **Rewrite recommended**; stage 6; keep the 9-byte protocol unchanged first, single active connection; fix `set_touch`/NOTICE/tray release; unifying coordinate/scroll units requires a two-sided protocol decision | Loopback socket unit tests + on-device tap/drag/double-click/right-click/wheel/multi-finger; DPI/multi-screen/crop/cover; disconnect/reconnect/old connection; runtime switch; tray |
| **GUI/bridge** | pywebview + `Bridge` 13 public methods/28 acts; Win32 borderless window + GDI title bar + region hole punching; 896 lines of frontend JS; multiple boundary issues in close/DPI/update install/terms (§2.1, §6 M9) | High | Medium-high: remove CLR/pythonnet/Tk/title-bar hacks, unify errors and events, shrink the bridge surface; **frontend assets can be reused directly** | High: this is not a "drop-in replacement"; title-bar hit testing/DPI/theme/close/tray/WebView2 lifecycle risks are high | **Migrate last**; confirm runtime behaviour and decide the title-bar approach first (keep hybrid vs full HTML/native); prefer `webview2-com` (keep our own HWND); keep HTML/CSS/JS unchanged | 8 settings pages, modals, logs, update, terms, tray, single instance, close/shutdown, DPI across screens, title-bar drag/double-click/right-click/edge snap |
| **Android client** | Java 5,253 lines; single Activity, no Service/foreground service/boot receiver; HUD is a View inside the Activity; background relies on Activity + WakeLock; target 34; `AppLog` not thread-safe; InputQueue overflow boundary issues (§3, §6 M4/M8) | Medium (if rewritten) | **Low-medium**: keep it; the benefit is mainly background keep-alive/protocol evolution/input boundaries, not a language replacement | Medium: device compatibility, power-saving policies, MediaCodec/vendor differences | **Keep existing Java, do not rewrite**; stage 8 only makes migration-critical changes (protocol compatibility/necessary foreground service or scroll normalisation, each requiring its own project) | Old/new APK interoperates with the host; background/lock screen/switch to foreground; manual testing on multiple models |
| **Install/update/uninstall** | Inno Setup; GitHub Releases; SHA-256/allowlist/size/MZ; no signing; script is fire-and-forget; uninstall deletes data including token, leaves autostart, migration broken; `uninstall-cleanup.txt` dead mechanism (§3.5, §6 H3/H7/M11) | Medium | High: single version source of truth, signing/receipt/cancellable/rollback, cleanup and migration fixes, reproducible releases; clear security benefit | Medium-high: real-machine testing of UAC/closing apps/upgrade/uninstall, upgrade compatibility from old versions, GitHub release asset-name compatibility | **Rewrite recommended**; stage 9; `xtask` replaces Python release/build tools; keep Inno Setup and installer AppId/asset naming; embed signature verification and install-result receipt | Clean-VM install/upgrade/uninstall; old 2.4.9 → new version; UAC cancel/deny; offline/tampered installer; boot task/data/token/driver preserved; no leftovers after uninstall |
| **Packaging/build/release** | `release.py`, `android/build.py`, `provision2.py`; toolchain/keystore/version hand-written in multiple places; CI does not build exe/installer; native has no build script (§2.4) | Medium | High: reproducible, auditable, fewer release incidents; Rust `xtask` is the natural home | Medium: pinning and verifying Inno/Android/PyInstaller toolchains; old-entry compatibility during migration | **Rewrite recommended (xtask)**; stage 9; pinned tool versions+SHA, locked dependencies, CI builds; keep PS/bat driver scripts and Inno | Clean runner produces APK/exe/installer in one command; artifact version/HEAD/hash consistent; `release --dry-run` has no side effects; repeated releases are idempotent |

---

## 6. Findings (only well-evidenced items listed)

> Note: `H` is high, `M` is medium, `L` is low. No remote, unauthenticated RCE has been confirmed by source, so Critical is 0; H6 is a local privilege-boundary issue and is described separately. Every item states its evidence level.

### Critical

No Critical item meeting the bar of "confirmable, remotely exploitable, or necessarily causing data corruption/irrecoverability" was found.
However, **H6 (unauthenticated local input port in an administrator process)** combined with **H3 (unsigned updates)** is of higher security significance; see the High items.

### High

**H1. Virtual-display fast cleanup hard-codes `ROOT\DISPLAY\0001`, possibly disabling the wrong third-party virtual device and missing MttVDD** `[source-confirmed]`
- Evidence: [repair.py:26-31](</D:/dsh projects/droid-extend/host/webui/repair.py#L26-L31>) defines `NODE_ID="ROOT\\DISPLAY\\0001"`, with a comment mistakenly assuming the instance id is fixed by the INF; [repair.py:86-93](</D:/dsh projects/droid-extend/host/webui/repair.py#L86-L93>) directly calls `set_enabled_fast(False, ids=(NODE_ID,))` on the `fast` path or when its own adapter is found; [vdd.py:1267-1318](</D:/dsh projects/droid-extend/host/vdd.py#L1267-L1318>) skips `device_node_exists` when `ids` is passed and directly runs `pnputil /disable-device` without verifying ownership; whereas [MttVDD.inf:19-20](</D:/dsh projects/droid-extend/tools/vdd/vdd25/VirtualDisplayDriver/MttVDD.inf#L19-L20>) only declares `Root\MttVDD`, with no fixed sequence number; [vdd_uninstall.ps1:41-50](</D:/dsh projects/droid-extend/tools/vdd_uninstall.ps1#L41-L50>) makes clear the instance id is `ROOT\DISPLAY\` + a sequence number. Repository historical logs also record a machine with MuMu=0000, Parsec=0001, ours=0002 (see the CHANGELOG and `vdd_install.log` cited by the audit-display report; `[needs on-device reproduction]`).
- Impact: shutdown fast cleanup, `--fix-display` and startup self-healing may disable third-party nodes such as Parsec/MuMu while leaving MttVDD enabled; if 0001 does not exist, pnputil fails and only then does the slow-path fallback happen to be correct.
- Related but unconfirmed: `win_display.is_our_display` matches only the adapter `id+desc` and does not check monitor id, inconsistent with the three-stage criteria of `vdd.find_vdd_adapter` ([win_display.py:589-597](</D:/dsh projects/droid-extend/host/win_display.py#L589-L597>)); whether it actually misjudges depends on the `DeviceID` returned by `EnumDisplayDevicesW`, `[needs device verification]`.

**H2. Concurrency and cleanup gaps in start/stop, exit and self-healing** `[source-confirmed/inferred]`
- `Core.start`/`stop` have no busy/state guard and can be called concurrently directly ([core.py:1316-1363](</D:/dsh projects/droid-extend/host/webui/core.py#L1316-L1363>)); `Session.start_stream` does not join the old server/pump but calls `_stop.clear()`, so the old pump may be "revived" ([session.py:934-962](</D:/dsh projects/droid-extend/host/session.py#L934-L962>)); `StreamServer.start` uses `SO_REUSEADDR`, so repeated starts can bind 27183 again ([server.py:147-155](</D:/dsh projects/droid-extend/host/server.py#L147-L155>)).
- `Core.__init__` already calls `_lastrun_done.set()` ([core.py:115-116](</D:/dsh projects/droid-extend/host/webui/core.py#L115-L116>)), so `wait(20)` in `_start_work` never actually waits for self-healing; `_check_last_run` can concurrently clean up/attach the display with it ([core.py:1178-1229](</D:/dsh projects/droid-extend/host/webui/core.py#L1178-L1229>), [core.py:1324-1344](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1344>)).
- If `prepare_device`/`start_stream` fails after `apply_display` succeeds, `_start_work` only returns to `ready`, without detaching or clearing `_display_applied` ([core.py:1324-1344](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1344>)).
- `_recover_capture` does not hold `_capture_lock` ([session.py:1281-1338](</D:/dsh projects/droid-extend/host/session.py#L1281-L1338>) vs [session.py:1110-1158](</D:/dsh projects/droid-extend/host/session.py#L1110-L1158>)); after fatal, `_pump_loop`/`_ensure_capture` do not check fatal, so capture may still be restarted after 6 seconds ([session.py:1211-1246](</D:/dsh projects/droid-extend/host/session.py#L1211-L1246>)).
- On exit, `view.destroy` only `join(30)`, so cleanup beyond the timeout is cut off ([main.py:679-684](</D:/dsh projects/droid-extend/host/webui/main.py#L679-L684>)); `on_closing` has no deduplication, and the exception branch of `_closing_work` only sets `r="quit"` without calling `quit_app()` ([bridge.py:337-365](</D:/dsh projects/droid-extend/host/webui/bridge.py#L337-L365>)).
- Before an update, `skip_vdd_off=True` ([core.py:835](</D:/dsh projects/droid-extend/host/webui/core.py#L835>)) is intended to skip VDD disabling, but `Core.shutdown`'s belt still force-calls `vd.set_enabled(False)` when in `deep` mode and we have cast or are still live ([core.py:1276-1284](</D:/dsh projects/droid-extend/host/webui/core.py#L1276-L1284>)).

**H3. Insufficient self-update integrity/observability: no signing, results cannot be reported back, silent restart on failure** `[source-confirmed]`
- Downloads only verify SHA-256 (sourced from the same GitHub API's `asset.digest` or the first line of the release body; the two are an `or` fallback, not a "both must agree" check ([update.py:110-125,213,299-305](</D:/dsh projects/droid-extend/host/update.py#L110-L125>)); `signature_status` is informational only and does not enter the install path ([update.py:338-355](</D:/dsh projects/droid-extend/host/update.py#L338-L355>)); `DroidExtend.exe` and `Setup-2.4.9.exe` both measured as `NotSigned`.
- `run_installer` only guarantees the background PowerShell has started ([update.py:464-498](</D:/dsh projects/droid-extend/host/update.py#L464-L498>)); the script waits up to 180 seconds for the original PID and continues installing after timeout ([update.py:377-400](</D:/dsh projects/droid-extend/host/update.py#L377-L400>)); the Inno exit code is only written to the log; on failure it still restarts/deletes the installer as usual; `core` has no cancellation (`cancel` not passed, [core.py:817](</D:/dsh projects/droid-extend/host/webui/core.py#L817>)), no failure message and no rollback.
- The update script is written to the user-configurable `update_dir` and started with `-ExecutionPolicy Bypass` ([update.py:444-497](</D:/dsh projects/droid-extend/host/update.py#L444-L497>)), further amplifying the unsigned-update risk.
- README however claims the digest and the body checksum table "must agree in both places" ([README.md:603-604](</D:/dsh projects/droid-extend/README.md#L603-L604>)), which does not match the implementation.

**H4. Video send concurrently modifies timeout on a shared blocking socket; slow links/large frames can block or falsely disconnect** `[source-confirmed; triggering needs measurement]`
- `_write` calls `conn.send(view)` after `select`; `_read_uplink` sets the same `conn`'s timeout to `HELLO_LATE(3s)` or `UPLINK_POLL(0.5s)` and only restores `None` on exit ([server.py:237-276,371-400](</D:/dsh projects/droid-extend/host/server.py#L237-L276>)). Python socket timeout is a shared attribute, so `send` may raise `OSError` on the 0.5/3s timeout and be treated as a disconnect; it may also block the pump thread in `send` until timeout, during which `send_stall=2.0s` cannot take effect.
- `put()` has no send queue and drops no frames, so a slow phone backpressures into the capture pipe ([server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)). This directly relates to "low latency/stability" and should be a key acceptance item for the Rust session server rewrite.

**H5. Touch input: runtime switch ineffective, stop incomplete, multi-connection races, tray does not release, NOTICE not shown** `[source-confirmed]`
- Changing "手机触摸控制电脑鼠标" (phone touch controls the computer mouse) while the WebUI is running: `_set_field` only saves the setting ([core.py:378-394](</D:/dsh projects/droid-extend/host/webui/core.py#L378-L394>)), and `bridge.act("set")` does not call `session.set_touch` ([bridge.py:83-87](</D:/dsh projects/droid-extend/host/webui/bridge.py#L83-L87>)); only start/`apply_to_cfg` or the unused `save_settings` passes `cfg.touch` through. After unticking, `TouchServer` is still receiving and injecting while the UI shows the opposite state.
- `TouchServer.stop()` only sets the stop event; it does not close accepted connections or join threads ([touch.py:603-612](</D:/dsh projects/droid-extend/host/touch.py#L603-L612>)); `listen(2)` + one reader thread per connection share an unlocked `Injector`/`_last_click/_press/_snap` ([touch.py:401-409,431-464](</D:/dsh projects/droid-extend/host/touch.py#L401-L409>)); the old connection's EOF `finally: release("手机断开")` may lift keys currently held by the new connection ([touch.py:486-495](</D:/dsh projects/droid-extend/host/touch.py#L486-L495>)).
- Hiding to the tray uses `win.hide()` and does not call `session.release_input` ([bridge.py:319-335](</D:/dsh projects/droid-extend/host/webui/bridge.py#L319-L335>)); the WebUI path has no `release_input` call at all and can only wait for the 30-second watchdog or a disconnect ([touch.py:446-450](</D:/dsh projects/droid-extend/host/touch.py#L446-L450>)).
- Phone NOTICE is forwarded unchanged as int `1/2/3` through `_phone_notice(code,msg)` ([session.py:1000-1012](</D:/dsh projects/droid-extend/host/session.py#L1000-L1012>)), but the WebUI compares strings `"off"/"gone"/"error"` ([core.py:151-155](</D:/dsh projects/droid-extend/host/webui/core.py#L151-L155>)), so they never match; furthermore `_refresh_status` clears `note` every 0.5 seconds while connected ([core.py:448-465](</D:/dsh projects/droid-extend/host/webui/core.py#L448-L465>)), so even a match would survive at most half a second.

**H6. Local attack surface of the administrator process: unauthenticated 27184 + over-broad bridge/page permissions** `[source-confirmed; exploitation requires local conditions]`
- `TouchServer` binds `127.0.0.1:27184` with no handshake/authentication/origin check ([touch.py:431-444](</D:/dsh projects/droid-extend/host/touch.py#L431-L444>)); the host process runs with administrator privileges (`--uac-admin` in `release.py:304-309`, installer `PrivilegesRequired=admin`). A non-elevated local process can connect to 27184, making the elevated DroidExtend call `SendInput` to inject mouse events; under Windows UIPI this may cross integrity boundaries (clicking elevated windows/dialogs), and although the UAC secure desktop is protected, it still merits H-level treatment. `[source-confirmed; actual UIPI effect and exploitability need security review/measurement]`
- `Bridge.act("open_url")` calls `webbrowser.open` directly on any URL, and `open_dir` calls `os.startfile` on any path; although `evaluate_js` only uses static strings, the page is local `file://`, has no CSP, and runs in the administrator process ([bridge.py:101-109](</D:/dsh projects/droid-extend/host/webui/bridge.py#L101-L109>), [index.html:3-8](</D:/dsh projects/droid-extend/host/webui/web/index.html#L3-L8>)). The current page has no remote scripts and no DOM injection points, so the risk is limited, but it should be a hardening item for the Rust bridge (URL allowlist, CSP, minimal exposure, separate elevated helper).

**H7. Broken upgrade migration, uninstall data/autostart cleanup issues** `[source-confirmed; real uninstall not executed]`
- `settings.migrate_legacy`, `paths.migrate_old_data_dir` and `paths.clean_old_temp` are only called from the abandoned `host/app.py:4810-4814` (confirmed by repo-wide grep); the new entry point `host/webui/main.py` never calls them. Users upgrading from the old layout (≤1.6.5's `~/.droidextend` / `%LOCALAPPDATA%\DroidExtend\data_dir.txt`) lose settings/logs, and old TEMP scripts are not cleaned up.
- The installer's `[UninstallDelete]` deletes `{app}\*`, `updates`, `tools`, `logs`, `_runtime`, `diagnostics`, `cursor-profile.json` and `%LOCALAPPDATA%\DroidExtend` ([DroidExtend.iss:214-246](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L214-L246>)); the last contains `github.token`, the third token path in `release.py:70-73`; the confirmation dialog only promises to keep the driver and does not warn that settings/logs/update cache/token will be cleared. A custom `update_dir` is not cleaned either.
- Autostart uses the scheduled task `DroidExtend` (falling back to HKCU Run on failure) ([autostart.py:80-113,134-151](</D:/dsh projects/droid-extend/host/autostart.py#L80-L113>)); the installer has no corresponding removal command, so uninstalling leaves a task/registry entry pointing to the deleted exe; `uninstall-cleanup.txt` is read in `.iss` but nothing in the repo writes it, so it is dead code ([DroidExtend.iss:250-257](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L250-L257>)).

**H8. Gaps in reconnection recovery and the unattended startup chain** `[source-confirmed/inferred]`
- `_keep_link` only runs when `server.conn is None` ([session.py:1386](</D:/dsh projects/droid-extend/host/session.py#L1386>)); `_read_uplink` only returns on EOF and does not clear `conn` ([server.py:262-265,237-276](</D:/dsh projects/droid-extend/host/server.py#L262-L265>)); only a `put()` write failure clears it. If `capture is None` at that point, `_pump_loop` takes `continue` without calling `_tick`, so `_keep_link` does not run ([session.py:1218-1228](</D:/dsh projects/droid-extend/host/session.py#L1218-L1228>)), and reconnection must wait for capture to start or the phone to reconnect.
- The docstring of `_ask_install` and the page comment both say "timeout with no answer counts as yes", but `_ask()` starts with `answer=None` and returns None on timeout, which `bool()` turns into **False (do not update)** ([core.py:160-185](</D:/dsh projects/droid-extend/host/webui/core.py#L160-L185>)); on automatic/unattended startup an old APK is not updated and startup blocks for up to 300 seconds; the modal also lingers after timeout ([app.js:776-806](</D:/dsh projects/droid-extend/host/webui/web/app.js#L776-L806>)).

### Medium

- **M1 Theme/autostart parameters not persisted and default conflicts** `[source-confirmed]`: the settings allowlist lacks `theme` and `auto_extra` ([settings.py:48-115](</D:/dsh projects/droid-extend/host/settings.py#L48-L115>)); `core.form` reads theme (default auto), and `bridge.theme_frame` treats `theme!="light"` as dark ([bridge.py:64-76](</D:/dsh projects/droid-extend/host/webui/bridge.py#L64-L76>)), so after restart the theme returns to auto/first frame dark; `auto_extra`, read and written by `_sync_autostart`, does not exist on every startup, so the autostart entry is rewritten repeatedly ([core.py:1068-1093](</D:/dsh projects/droid-extend/host/webui/core.py#L1068-L1093>)).
- **M2 Main-window custom width/height not effective on first launch + duplicate event binding/double rendering** `[source-confirmed]`: `#inpW/#inpH` depend on `bindInputs()`, but only `renderPage()` calls it and `pywebviewready` does not ([app.js:592-641](</D:/dsh projects/droid-extend/host/webui/web/app.js#L592-L641>), [index.html:61-63](</D:/dsh projects/droid-extend/host/webui/web/index.html#L61-L63>)); `bindSelects` has no deduplication; navigation clicks call `renderNav()` and then `renderPage()` directly ([app.js:213-225,266-267](</D:/dsh projects/droid-extend/host/webui/web/app.js#L213-L225>)).
- **M3 Touch semantics/queue boundaries** `[source-confirmed; gesture experience needs real-device testing]`: scrolling multiplies `twoX` by aspect but not `twoY`, and the host maps 40 units to 1 notch (inconsistent with the `WHEEL_DELTA=120` comment, [MainActivity.java:976-989,1052-1071](</D:/dsh projects/droid-extend/android/src/com/droidextend/MainActivity.java#L976-L989>), [touch.py:259-278,355-381](</D:/dsh projects/droid-extend/host/touch.py#L259-L278>)); the two-finger tap threshold mixes units and RCLICK uses pointer 0; `InputQueue.add` unconditionally updates `lastX/lastY`, so x/y=0 from SCROLL/NOTICE pollutes the last touch point; when overflow clears events it does not clear the pending MOVE, so `drain` may append the old MOVE after a new UP/DOWN ([InputQueue.java:77-99,150-180](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputQueue.java#L77-L99>)); `InputQueueTest` does not cover these boundaries ([InputQueueTest.java:51-76](</D:/dsh projects/droid-extend/android/test/InputQueueTest.java#L51-L76>)); old input queued during disconnection/touch-off has no TTL and is injected as usual after recovery; `flush` only waits for the queue to be empty and is not a send barrier, so `APP_GONE` may be lost ([InputClient.java:123-173,234-245](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputClient.java#L123-L173>)).
- **M4 Pre-release ordering and test-channel semantics** `[source-confirmed]`: `ver_key` ignores the beta count, and `newer` returns True in both directions for any different pre-release suffixes with the same numbers; `check_prerelease`'s list includes stable releases, takes only 20 entries and depends on GitHub ordering ([update.py:83-107,146-158](</D:/dsh projects/droid-extend/host/update.py#L83-L107>)); `test_update.py` only asserts one direction ([test_update.py:56-59](</D:/dsh projects/droid-extend/tests/test_update.py#L56-L59>)); `release.py --prerelease` only sets the GitHub flag and does not change the version number/file name.
- **M5 Configuration robustness and validation** `[source-confirmed]`: `bool("false")` becomes True, corrupt files silently fall back to defaults and are overwritten by the next save, unknown keys are dropped by the allowlist, and there is no schema/backup ([settings.py:151-217](</D:/dsh projects/droid-extend/host/settings.py#L151-L217>)); `spatial_aq/gop/monitor/auto_launch` in `session.DEFAULTS` are never persisted ([session.py:28-57](</D:/dsh projects/droid-extend/host/session.py#L28-L57>)); `_set_field` applies `int()` directly to hz/fps/bitrate/quality/coordinates without range checks, and returns True even when saving fails ([core.py:335-401](</D:/dsh projects/droid-extend/host/webui/core.py#L335-L401>)); `reset_settings` does not re-sync autostart/language/theme/cfg ([core.py:1302-1314](</D:/dsh projects/droid-extend/host/webui/core.py#L1302-L1314>)).
- **M6 Display/driver recovery and validation** `[source-confirmed; some need real-device testing]`: after `detach` fails, `_display_applied` is already cleared and there is no retry ([session.py:1629-1645](</D:/dsh projects/droid-extend/host/session.py#L1629-L1645>)); `_set_mode_retry`/`retarget` only validate width/height, not refresh rate/coordinates ([session.py:607-609,779](</D:/dsh projects/droid-extend/host/session.py#L607-L609>)); when `_fit_size` reload fails it still falls back to the old name; `cleanup_orphans` has limited coverage and the criteria of `is_our_display` and `find_vdd_adapter` differ; `vdd_install.ps1` uses `*Virtual Display*` to judge success, which may be a false positive when external virtual displays exist; `vdd.py` also treats `node` (an already-disabled node) as success when `done` and `code in _NO_SCRIPT` ([vdd.py:374-380,561,675](</D:/dsh projects/droid-extend/host/vdd.py#L374-L380>)).
- **M7 GUI/bridge boundary issues** `[source-confirmed; title-bar hit testing needs runtime verification]`:
  - The close exception branch does not exit ([bridge.py:353-365](</D:/dsh projects/droid-extend/host/webui/bridge.py#L353-L365>)); `askClose` has no singleton, so calls can stack; exceptions from `_closing_work`'s `evaluate_js` are swallowed.
  - The reset-settings confirmation dialog is treated as consent when `_view` is empty or errors, and cancelling still returns True ([bridge.py:151-171](</D:/dsh projects/droid-extend/host/webui/bridge.py#L151-L171>)).
  - Under `theme:"auto"` the page follows the system light theme, but the GDI title bar/DWM stay dark ([bridge.py:64-76](</D:/dsh projects/droid-extend/host/webui/bridge.py#L64-L76>), [main.py:607](</D:/dsh projects/droid-extend/host/webui/main.py#L607>)); `WM_DPICHANGED` is not handled, so moving across DPI screens may misplace the window.
  - Title-bar hit-testing code drift: `_native_band` is initialised to False and never set to True, and `_cap_wndproc` may fail to install on the browser process's child window ([window.py:366,505-507,673-748](</D:/dsh projects/droid-extend/host/webui/window.py#L366>)); `[needs device verification]` which path dragging actually relies on today.
  - Update installation failure leads to a dead end: the button is disabled with no retry/error message ([app.js:811-896](</D:/dsh projects/droid-extend/host/webui/web/app.js#L811-L896>)); when there is no `setup.url`, `core.install_update` opens a browser yet returns False.
  - Terms fail-open: `terms_pending` returns False on exception and the `acceptTerms` result is ignored; `privacy.py` imports Tk at top level ([privacy.py:12-18](</D:/dsh projects/droid-extend/host/privacy.py#L12-L18>), [core.py:986-1005](</D:/dsh projects/droid-extend/host/webui/core.py#L986-L1005>), [app.js:658-663](</D:/dsh projects/droid-extend/host/webui/web/app.js#L658-L663>)).
  - Overlapping log polling/`log_since` 800-line cap silently drops lines, `clearLog` only clears the DOM, and `saveLog` gives no feedback ([app.js:107-117,623-632](</D:/dsh projects/droid-extend/host/webui/web/app.js#L107-L117>), [core.py:124-138,853-866](</D:/dsh projects/droid-extend/host/webui/core.py#L124-L138>)).
  - Geometry validates only width/height, not on-screen visibility, and geometry is not saved on shutdown; single-instance activation matches only title/size without verifying PID; `activate_existing` may activate a same-named window by mistake ([main.py:485-503](</D:/dsh projects/droid-extend/host/webui/main.py#L485-L503>), [window.py:310-340](</D:/dsh projects/droid-extend/host/webui/window.py#L310-L340>)).
- **M8 Android background keep-alive and input-side stability** `[source-confirmed; vendor behaviour needs real-device testing]`: no Service/foreground service/notification/boot receiver; `onPause` only stops when finishing; background operation relies on the Activity process + `SCREEN_DIM_WAKE_LOCK` (deprecated), and under targetSdk 34 it may be reclaimed by the system/vendor; `KeepAlive` only jumps to the system page, and the copy "后台不会被系统杀掉" (won't be killed by the system in the background) is too strong; `AppLog` uses a static, non-thread-safe `SimpleDateFormat` ([AndroidManifest.xml:9-13,39-50](</D:/dsh projects/droid-extend/android/AndroidManifest.xml#L9-L13>), [MainActivity.java:253-257,1452-1458](</D:/dsh projects/droid-extend/android/src/com/droidextend/MainActivity.java#L253-L257>), [KeepAlive.java:28-92,114-121](</D:/dsh projects/droid-extend/android/src/com/droidextend/KeepAlive.java#L28-L92>), [AppLog.java:32-33,104-112](</D:/dsh projects/droid-extend/android/src/com/droidextend/AppLog.java#L32-L33>)).
- **M9 Android build/release reproducibility** `[source-confirmed]`: `tools/sdk` is ignored and has no checksum; `sdk_manifest.json` records ext12, while the `provision2.py` fallback and CI use ext7 — a three-way drift; a missing keystore is auto-generated randomly with a hard-coded password ([build.py:49-51,237-243](</D:/dsh projects/droid-extend/android/build.py#L49-L51>)); CI does not build a signed APK; `release.py`'s Inno path is hard-coded, there is no dependency lock, `--dry-run` needs a token, it uses `git add -A`, skips same-named assets, and lacks notes validation ([release.py:252-353,358-498](</D:/dsh projects/droid-extend/tools/release.py#L252-L353>)); `.spec` is a stale generated artifact with hard-coded developer-machine paths ([DroidExtend.spec:4,12,13,43](</D:/dsh projects/droid-extend/tools/pybuild/DroidExtend.spec#L4-L43>)); the CI path scan misses `.iss/.spec/.bat/.md/tools/tmp` ([ci.yml:43-67](</D:/dsh projects/droid-extend/.github/workflows/ci.yml#L43-L67>)); `git add -A` may bring in root `updates/` or unignored artifacts (currently `updates/` is empty and `DroidExtend-光标诊断.zip` is tracked).
- **M10 Documentation/version gates** `[source-confirmed]`: the 2.4.3–2.4.9 changelog is missing sections; README has 2.4.6/41MB, old latency fields and an incorrect definition; `APP_DATE` is set to today on every release; `versionCode` increments, bilingual notes and CHANGELOG completeness are not validated; `doc_tidy_test.py` is not in CI, and its line-based heading matching is disturbed by `#` inside code blocks.
- **M11 Protocol/comment drift** `[source-confirmed]`: `server.py:1-14` still describes DXS1 / no ts+note; `session.py:1230` and `StreamClient.java:325` refer to the non-existent `_hello_watch`; `touch.py:7-12` describes the old 7-byte format; the `MainActivity` comment still says `sensorLandscape`; `StreamClient` says "Nothing is skipped here any more" yet immediately skips to a keyframe at 120ms. Such drift will mislead the migration implementation and should be cleaned up uniformly in stage 0.
- **M12 Incomplete background handle/process cleanup** `[source-confirmed]`: `vdd` does not kill the child process after a timeout, reuses a fixed filename for the elevation script (`droidextend_vdd_elevate.ps1`) and leaves temporary `tmp/droidextend_vdd_<tag>.ps1` files behind ([vdd.py:233-269,321-326,485-487,1015,1043-1048](</D:/dsh projects/droid-extend/host/vdd.py#L233-L269>)); `adb.run` kills on timeout, then a second `communicate()` has no timeout; `_powershell` is not killed on timeout ([adb.py:52-64,266-276](</D:/dsh projects/droid-extend/host/adb.py#L52-L64>)); `adb reverse_remove_all` clears other tools' tunnels; `vdd` does not check the non-0/4 exit code of `reload_modes`.
- **M13 Dead operations and state inconsistency in update installation** `[source-confirmed]`: `core._install_update_work` hard-codes `delete_installer=True`, ignoring `settings.delete_installer` ([core.py:829](</D:/dsh projects/droid-extend/host/webui/core.py#L829>)); `app.js` immediately disables the button after clicking "下载并安装" (Download and install), and when `core.install_update` returns False synchronously (e.g. busy / no setup.url) the page shows no message; `_install_update_work` has no cancellation; the timeout semantics of `run_installer`'s `APPLY_PS1` are "continue", with no failure rollback at all.
- **M14 First launch/install environment** `[source-confirmed]`: WebView2 detection treats "no registry keys at all" as installed, so it may let startup proceed and then pywebview fails and exits; `activate_existing` does not verify the PID; if `sleep(1.2)` + HWND polling fails, `_win=None`, the bridge's `win/drag` fails and the close hook is registered late ([main.py:342-389,587-660](</D:/dsh projects/droid-extend/host/webui/main.py#L342-L389>)).
- **M15 Touch port and protocol evolution** `[source-confirmed]`: 27184 has no authentication and no inter-thread isolation (H6); the 9-byte touch format has been hard-cut since 1.6.0 with no version negotiation; unifying scroll units/normalisation requires a matching Android update, so a compatibility period/dual stack must be designed and it cannot be changed unilaterally ([touch.py:37](</D:/dsh projects/droid-extend/host/touch.py#L37>), [InputClient.java:211-226](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputClient.java#L211-L226>)).

### Low

- `--fix-display` searches by window title and does not verify the PID, so a tray-hidden instance is still judged "running" ([repair.py:132-140](</D:/dsh projects/droid-extend/host/webui/repair.py#L132-L140>)); `_fix-display` may misjudge other windows with the same title.
- `vd.live_name()` called at `core.py:223` does not exist in `vdd.py` (dead condition); in mirror mode `session.py:1340-1359` reports "虚拟显示器已从桌面消失" (the virtual display has disappeared from the desktop) when no physical screen is found, which is misleading; when `_set_mode_retry` hits `-2` it returns immediately, after which `apply_display` only logs and continues.
- Dead code/unwired: the whole Tk app in `host/app.py`; `vdd.set_count`/`set_count_and_restart`/`declared_count`/`install_cmd`/`uninstall_cmd`; `autostart.task_command`; `window.py`'s hand-written drag loop; `MainActivity.toVideo`; `InputQueue.clear`; `_abs`; `best_encoder`; the `#edges` style; `_codeempty.iss`/`_nocode.iss`; `uninstall-cleanup.txt`.
- In `settings.py`, the comment for `vdd_off_mode` says `"desktop"` while the code actually uses `"desk"`; the `update_dir` comment says `""=%TEMP%` while it is actually `data_dir()/updates`; the `server.StreamServer._hello_watch` referenced by `touch.py` does not exist; `#ver` in `app.js` has the static placeholder `v2.4.2`; `win()` returns True for unknown actions while `act()` returns False.
- Dead branches in `window.py` such as the old drag loop and `_native_band` increase the risk of misreading during migration; where necessary, "verify at runtime before deleting".
- `README.en.md` and `README.md` are not updated in sync (for example, 2.4.6/41MB appear in both); `AGENTS.md` requires new docs to be bilingual, but the real 2.4.3+ changes lack a changelog and release notes exist only in the ignored `dist/`.

---

## 7. Target architecture diagram and crate plan (audit revision based on the §2 design)

> Following the direction you have already confirmed: **do not keep Python (eventually)**, Windows host first, keep HTML/CSS/JS, keep C++ `DroidCapture` as a sidecar for now, stage 9 replaces `release.py`/`android/build.py`/`provision2.py` with Rust `xtask`, keep the PS/bat driver scripts. Consistent with the delivered §2 design: **no Tokio, OS threads + crossbeam/parking_lot; 10 crates + xtask; own Win32 window + WebView2; WinHTTP; stages 0–10; version starting at 3.0.0-beta.1**.
> **Audit revision**: §2 originally recommended the GNU toolchain; on this machine there is no rustc/cargo/rustup and no g++/gcc, but MSVC 2022 (`D:\msvc2022`) is already present. Before stage 1, decide between **MSVC (already available locally, recommended default)** and installing the GNU toolchain; WebView2 158 and Inno Setup 6 are also installed here. The toolchain choice must be confirmed by the user and recorded in an ADR.

### 7.1 Architecture diagram (Mermaid)

```mermaid
flowchart LR
  subgraph UI["Frontend (HTML/CSS/JS kept as-is)"]
    WEB["web/index.html + app.js + style.css"]
  end
  subgraph HOST["Rust host (DroidExtend.exe, administrator)"]
    SHELL["dx-shell<br/>Win32 window / WebView2 / GDI or native title bar<br/>bridge shim / tray / single instance / close and shutdown"]
    APP["dx-app<br/>entry and arguments: --fix-display / --minimized / --stream"]
    SESSION["dx-session<br/>session state machine / watchdog / recovery / stream service"]
    MEDIA["dx-media<br/>capture process orchestration / DroidCapture sidecar / ffmpeg<br/>backpressure / per-AU timestamps / IDR"]
    DEVICE["dx-device<br/>adb / device / reverse / APK"]
    DISPLAY["dx-display<br/>CCD / modes / topology / VDD / repair<br/>--fix-display lightweight entry"]
    INPUT["dx-input<br/>TouchServer / gestures / SendInput injection"]
    UPDATE["dx-update<br/>check / download / verify / installer handshake"]
    PROTO["dx-protocol<br/>DXS3 / uplink / touch 9B / clock / test vectors"]
    CORE["dx-core<br/>config / paths / logging / clock / errors / version"]
  end
  ANDROID["Android client (Java kept)<br/>MainActivity / StreamClient / VideoDecoder / InputClient"]
  SIDE["DroidCapture.exe (C++17 + NVENC)<br/>ffmpeg fallback"]
  VDD["Windows VDD driver MttVDD<br/>C:\\VirtualDisplayDriver"]
  WIN["Windows / PnP / CCD / UIPI / WebView2 Runtime"]
  GH["GitHub Releases"]
  WEB <-->|"snapshot/logs/act/win/drag<br/>(pywebview-compatible shim or Rust IPC)"| SHELL
  APP --> SHELL
  APP --> SESSION
  APP --> UPDATE
  APP --> DISPLAY
  SHELL --> SESSION
  SHELL --> UPDATE
  SHELL --> CORE
  SESSION --> MEDIA
  SESSION --> DEVICE
  SESSION --> DISPLAY
  SESSION --> INPUT
  SESSION --> PROTO
  SESSION --> CORE
  MEDIA --> SIDE
  MEDIA --> CORE
  DEVICE --> CORE
  DISPLAY --> VDD
  DISPLAY --> WIN
  DISPLAY --> CORE
  INPUT --> PROTO
  INPUT --> WIN
  INPUT --> CORE
  UPDATE --> GH
  UPDATE --> CORE
  PROTO --> CORE
  ANDROID <-->|"27183 video / 27184 touch<br/>adb reverse"| SESSION
  SESSION --> ANDROID
  SHELL --> WIN
```

### 7.2 Crate split and responsibilities (10 + xtask)

| crate | Responsibilities | Main dependencies/boundaries | Main retention strategy |
|---|---|---|---|
| **dx-core** | Config schema/version/migration, paths and data directory, logging (including rotation and boot/apply logs), clock (monotonic/us), error types, version/i18n basics, notification type definitions | std only + a few Windows APIs; depends on no other dx crate | Keep compatibility with the existing 44 keys; add `theme`/`auto_extra` etc.; migrate legacy `~/.droidextend`/`data_dir.txt` |
| **dx-protocol** | DXS3 video header, `DXH1/DXP1/DXU1/DXL1/DXK1` encoding/decoding, touch 9-byte `<BHHI>`, clock offset/drift helpers, protocol test vectors and compatibility tests | Depends on dx-core (Clock/Error); pure logic preferred for easy unit testing | Freeze the protocol as test vectors first; new capability negotiation must not break old APKs; touch 9B compatibility |
| **dx-device** | adb subprocess wrapper (timeout/cancellation/kill/reap), device discovery, `screen_portrait`/`physical_size`, reverse management, APK version read/install/update confirmation, USB/HDC diagnostics | Depends on dx-core; injectable `AdbTransport` for unit tests | Keep `adb.exe`; reverse only manages its own ports (avoid `remove_all` clearing others by mistake) |
| **dx-display** | `win_display` (CCD/DEVMODE/modes/topology/DPI), `vdd` status/install/uninstall/enable/disable/mode XML/reload/restart, `repair`, self-healing and `--fix-display`; PnP device ownership uniformly identified by HardwareIds/monitor id | Depends on dx-core; Win32/SetupAPI; scripts/nefcon as a replaceable backend | Keep the VDD driver; `MttVDD` identified without fixed instance numbers; mode-table ceiling 90; `.dx-running` cleanup; 2-second shutdown budget |
| **dx-media** | Manage `DroidCapture.exe`/ffmpeg subprocesses; argument assembly; Annex-B/length-prefixed reading; bounded queue (≤6) and backpressure; per-AU timestamps; IDR requests; crash restart/degradation; encoder probe/select; in future a Rust DDA/NVENC experiment can plug in under the `CaptureBackend` trait | Depends on dx-core; no UI/session dependency | **Keep the C++ sidecar and ffmpeg for now**; do not rewrite NVENC/FFmpeg; structured native `perf` output |
| **dx-input** | 27184 listener, single active connection, 9B record splitting/continuous MOVE coalescing, gesture/double-click state machine, `MouseInjector` trait and Win32 `SendInput` implementation, DPI/physical desktop mapping, watchdog/stuck-key release, strongly typed NOTICE | Depends on dx-protocol, dx-core; Win32 | 9B protocol compatibility; release old state before a single connection takes over; fix runtime switch/tray release; consider an authentication handshake later |
| **dx-session** | Session state machine (Idle/Starting/Streaming/Stopping/…), `StreamServer` (accept/handshake/single writer/uplink/timeout/backpressure), pump, `_keep_link`, capture watchdog, display/device orchestration, clock and recovery; all async operations cancelable | Depends on dx-protocol/dx-device/dx-display/dx-media/dx-input/dx-core | Keep legacy `DXS3` and late-hello compatibility; send path with a single writer + independent timeout, avoiding a shared socket timeout; explicit state transitions instead of implicit Event races |
| **dx-update** | GitHub Releases query, pre-release ordering, asset selection, SHA-256/size/MZ/allowlist verification, download cancellation/progress, signature verification (scheme TBD), `apply_update` launch/result receipt, `update_dir` policy, legacy compatibility | Depends on dx-core; HTTP via WinHTTP/no Tokio | Keep asset name `DroidExtend-Setup-*.exe` and `/releases/latest` response compatibility; keep the Inno installer; add signature and receipt; `--dry-run` has no side effects |
| **dx-shell** | Win32 window/message loop, WebView2 environment and controller, embedding and loading of the HTML frontend, pywebview-compatible shim (or Rust IPC), title bar/DPI/theme, tray, single instance, close/exit/shutdown hooks, typed `Bridge` commands, boot log, WebView2 detection, `--minimized`/`--stream` assembled by app | Depends on dx-core/dx-session/dx-update; WebView2 COM | Keep HTML/CSS/JS as-is; title-bar approach decided after runtime confirmation (hybrid vs full HTML/native); bridge allowlist/minimal exposure; add `WM_DPICHANGED` and idempotent close |
| **dx-app** | Entry and argument parsing, startup order, composition root, lightweight `--fix-display` bin (does not link WebView2/CLR, keeping shutdown and repair paths lightweight), logging/exception fallback | Depends on dx-shell/dx-session/dx-update/dx-display/dx-device/dx-core | Keep `--fix-display`, `--minimized`, `--stream`; single instance before heavyweight initialisation |
| **xtask** | `cargo xtask version/build/release/provision/check`: single version source, three-way sync, Android build, PyInstaller/Inno invocation, verification, notes/CHANGELOG gates, release API, toolchain pinning and verification | Depends on build tools/external commands; not shipped in the runtime | Replaces `release.py`/`android/build.py`/`provision2.py`; keep the PS/bat driver scripts, Inno, Android toolchain; fix `git add -A`, stale artifacts, same-named assets, notes validation, etc. |

### 7.3 Dependency graph (cycles forbidden)

```mermaid
flowchart TD
  APP[dx-app] --> SHELL[dx-shell]
  APP --> SESSION[dx-session]
  APP --> UPDATE[dx-update]
  APP --> DISPLAY[dx-display]
  APP --> DEVICE[dx-device]
  APP --> CORE[dx-core]
  SHELL --> SESSION
  SHELL --> UPDATE
  SHELL --> CORE
  SESSION --> PROTO[dx-protocol]
  SESSION --> MEDIA[dx-media]
  SESSION --> DEVICE
  SESSION --> DISPLAY
  SESSION --> INPUT[dx-input]
  SESSION --> CORE
  UPDATE --> CORE
  MEDIA --> CORE
  DEVICE --> CORE
  DISPLAY --> CORE
  INPUT --> PROTO
  INPUT --> CORE
  PROTO --> CORE
```

Cycle-free: `dx-core` is a leaf; `protocol` depends only on core; `session` is the only orchestration layer depending on media/device/display/input; `shell` depends only on session/update/core; `app` composes everything. `dx-display` does not depend on `dx-session`; `dx-media` does not depend on `dx-display`; `dx-input` does not depend on `dx-media`.

### 7.4 Interfaces, errors, ownership and thread model

**Key trait/API draft** (interface names may be adjusted during implementation, but the semantics must not be ambiguous):

```rust
// dx-core
pub trait Clock: Send + Sync {
    fn now_us(&self) -> u64;          // monotonic microseconds
}
pub enum DxError {
    Config(String), Path(String), Io(std::io::Error),
    Adb { code: Option<i32>, msg: String },
    Display(String), Vdd(String), Capture(String),
    Protocol(String), Input(String), Update(String),
    Shell(String), Timeout { what: &'static str, ms: u64 },
    Cancelled, Unsupported(String),
}
pub type Result<T> = std::result::Result<T, DxError>;

// dx-media
pub trait CaptureBackend: Send {
    fn start(&mut self, cfg: &CaptureConfig, sink: FrameSink) -> Result<()>;
    fn request_idr(&self) -> Result<()>;
    fn stop(&mut self, timeout: Duration) -> Result<()>;
    fn stats(&self) -> CaptureStats;
}

// dx-display
pub trait DisplayBackend: Send + Sync {
    fn status(&self) -> VddStatus;
    fn ensure_on(&self) -> Result<()>;
    fn attach(&self, req: &AttachRequest) -> Result<AttachedDisplay>;
    fn detach(&self, name: &str) -> Result<()>;
    fn cleanup_orphans(&self, budget: Duration) -> Vec<String>;
    fn set_enabled(&self, on: bool) -> Result<()>;
}
pub trait VddProvisioner: Send + Sync { /* install/uninstall/modes/reload; scripts or native Win32 */ }

// dx-input
pub trait MouseInjector: Send {
    fn down(&mut self, nx: u16, ny: u16);
    fn move_to(&mut self, nx: u16, ny: u16);
    fn up(&mut self, nx: u16, ny: u16);
    fn right_click(&mut self, nx: u16, ny: u16);
    fn scroll(&mut self, dx: i16, dy: i16);
    fn release(&mut self, why: &str);
    fn set_rect(&mut self, rect: Rect);
    fn set_device(&mut self, device: Option<String>);
}

// dx-session
pub enum SessionCommand { Start(StartRequest), Stop { restore_display: bool, vdd_off: bool }, Retarget(RetargetRequest), Shutdown }
pub enum SessionEvent { State(State), Stats(StatsSnapshot), Notice(PhoneNotice), Fatal(String), DisplayChanged(Rect), ClientChanged(ClientInfo) }
```

- **Error model**: each crate defines its own `DxError` variants, unified to `DxError` across boundaries; user-facing messages are separated from diagnostic detail (the UI only shows user messages, logs keep the full error chain); `unwrap/expect` is forbidden for handling external input/OS calls; all blocking operations have timeout/cancellation; resource-release errors are logged but do not mask the primary error.
- **Ownership**: Win32 handles use `OwnedHandle`/RAII; WebView2 COM objects are owned exclusively by `dx-shell`'s UI thread, with `CoInitializeEx`/`CoUninitialize` paired; subprocess `Child` is owned by `dx-media`/`dx-device`, and stopping must be kill + wait + timeout fallback; all GPU/NVENC resources stay inside `DroidCapture.exe`, Rust does not directly hold D3D resources; `Session` owns `StreamServer`/`TouchServer`/capture handles, holding exclusive write access during state transitions.
- **Thread model (no Tokio)**:

| Thread | Responsibilities | Notes |
|---|---|---|
| UI main thread | Win32 message loop + WebView2 STA + title bar/DWM/tray callbacks | No blocking I/O; bridge requests are posted to the session thread or worker threads |
| Session supervisor thread | State machine, start/stop, watchdog, `keep_link`, event dispatch | Core serialisation point; bounded channels for commands; stop/exit have timeouts |
| Stream service | accept + single active client + uplink read + single writer (send) | **Only one writer per socket**; sending uses non-blocking/chunked writes + independent timeout; the uplink thread no longer changes the socket timeout |
| Capture | Child process stdout reader + bounded queue + timestamps; capture process crash monitoring | Fixed queue capacity (default 6); explicit backpressure; structured parsing of native stderr `perf` |
| Touch | Single active connection reader thread + watchdog + injection (can be serialised through the state machine) | A new connection taking over releases the old state first; EOF only releases state owned by this connection |
| Update/build | Download, verification, installer launch/receipt | Cancellable; progress reported to the UI via events |
| Tray | Message window/menu thread | Equivalent to the existing ctypes tray |

- **Channels and synchronisation**: `crossbeam_channel` passes events/commands/bounded frames between threads; small shared state uses `parking_lot::Mutex`, and **Win32/subprocess/network calls are never made while holding a lock**; frame data is moved by ownership where possible (`Arc<[u8]>` or `Bytes`) to avoid copies; UI snapshots are immutable snapshots produced by the session thread.
- **Resource lifecycle and shutdown order**:
  1. Startup: single instance first → read config/migration/logging → if `--fix-display`, take the lightweight path → UI → tray → `--minimized/--stream`.
  2. Start stream: mark `.dx-running` → display/VDD → device/APK/reverse → capture start → service listen → client handshake.
  3. Stop stream: stop accepting new connections → stop capture and reap subprocess → close phone connection → release touch keys → stop touch service → detach display per policy → turn VDD off per profile → clean up reverse/adb → remove `.dx-running`.
  4. Exit: after the UI is hidden, run the cleanup above (with an overall budget and logging), finally `view.destroy()`, and wait for critical threads (recommend a per-stage upper bound rather than a blanket 30 seconds); the shutdown hook uses the fast path, releasing the display/node within 2 seconds, and it is acceptable not to clean adb.
  5. Exception recovery: the `.dx-running` marker is written before display changes and removed after normal cleanup; startup self-healing cleans up by **HardwareIds**, and fixed instance ids are forbidden; before self-healing completes, the user's "开始" (Start) must not race implicitly (use an explicit Future/Event and state machine, not an Event that is already set).

### 7.5 Compatibility strategy, retention and encapsulation

- **Protocol**: video `DXS3`, handshake `DXH1/DXP1`, uplink `DXU1/DXL1/DXK1`, touch 9-byte kept compatible as-is first; all protocol parsing and generation is pinned by test vectors; new capabilities (authentication, capability negotiation) must allow old APKs to keep working; do not unilaterally change the 9B touch format or scroll units without syncing Android.
- **Configuration**: keep the existing 44-key JSON; add `schema_version`, backup (`.bak`) and migration; add/restore `theme`, `auto_extra`; strict bool/int parsing; keep unknown keys (or explicit migration) to avoid losing keys on upgrade/downgrade; migrate legacy `~/.droidextend` and `data_dir.txt`.
- **Update/install**: keep asset name `DroidExtend-Setup-<ver>.exe`, the release-body verification table format, and Inno's AppId/install directory/`--fix-display` shortcut/driver retention semantics; add signing/receipt/cancellation; must not break old clients' `check()`/`pick_asset()`.
- **Retention list**: Android Java/Kotlin; `DroidCapture.exe` (**frozen binary**, provided the source/headers still cannot reproduce the build; see §11 Q2); FFmpeg/NVENC (not rewritten); `MttVDD` driver, nefcon, PS/bat driver scripts; Inno Setup; frontend HTML/CSS/JS; `adb.exe`.

### 7.6 ADR list (to be recorded item by item)

| ADR | Decision | Needs confirmation/evidence |
|---|---|---|
| ADR-001 | No async runtime (no Tokio), OS threads + crossbeam/parking_lot | §2 design exists; review in stage 1 |
| ADR-002 | Keep HTML/CSS/JS; the Rust host injects a pywebview-compatible shim or switches to Rust IPC | Confirm the migration approach before stage 7; pass contract tests first |
| ADR-003 | Keep `DroidCapture.exe` as a sidecar first; Rust capture as an independent experiment | Needs user confirmation (§11 Q2); stage 5 decision gate |
| ADR-004 | Video/touch protocol freeze and versioning strategy | Write test vectors first; authentication/scroll unification requires an Android counterpart |
| ADR-005 | Config schema v1, migration, unknown keys, backup strategy | Confirm legacy migration and upgrade/downgrade compatibility |
| ADR-006 | VDD via existing scripts/nefcon or direct Win32/SetupAPI; ownership identified only by HardwareIds/monitor id | Real-device verification in stage 4; `ROOT\DISPLAY\0001` forbidden |
| ADR-007 | Close/exit/recovery state machine and `.dx-running` semantics | Stage 7 acceptance; abnormal close must still allow exit |
| ADR-008 | Update signing scheme and install receipt | User must choose Authenticode vs embedded signature; stage 9 |
| ADR-009 | Eventually remove the Python runtime/dev tools; old Python only as an oracle during migration | Direction confirmed; executed in stage 10 |
| ADR-010 | Title-bar approach: keep hybrid GDI + hole punching vs full HTML/native title bar | Runtime verification first; product confirmation of UI look needed |
| ADR-011 | Local 27184 authentication/permission model; whether to split out an elevated helper | Needs a decision; stages 0/6/8 |
| ADR-012 | Rust toolchain: MSVC (already local) vs GNU; CI build matrix | Confirm before stage 1 and install rustup |
| ADR-013 | Release toolchain pinning and verification (Android SDK/R8/Inno/PyInstaller/dependency hashes) | Stage 9; affects `xtask provision` |

---

## 8. Comparison of the three migration routes

> Scores are qualitative comparisons, not precise data; they contain no fabricated schedules or percentage gains.

| Dimension | **Route A: rewrite the Windows host core in one go** | **Route B: incremental module-by-module migration (recommended)** | **Route C: keep the status quo, fix only critical issues** |
|---|---|---|---|
| Scope | Keep Android/drivers/native dependencies, but rewrite the host core in a separate branch and replace it in one go | Old Python stays runnable as an oracle; replace crate/module one by one, eventually removing Python | Keep the Python host, fix only H/M issues (VDD ownership, concurrency, update, touch, security, etc.) |
| Delivery risk | **High**: capture orchestration, session, display, GUI and update all change at once, making fault localisation difficult; one final acceptance at the end | **Medium**: small replacements per stage, comparable and rollback-able; inter-stage dependency order is planned | **Low**: small changes, verifiable item by item |
| Effort | **Large**: implement + integrate + regress all modules simultaneously | **Medium-large**: total effort close to A, but spread out and pausable; old implementation maintenance cost rises short-term | **Small-medium**: fixes only; cannot achieve the "no Python / Rust core" goal |
| Rollback | **Poor**: one big replacement; rollback means abandoning the whole release | **Strong**: each stage has its own tag/feature flag; before stage 10 the Python version can be reverted to at any time | **Strong**: small changes are easy to roll back |
| Feature compatibility | **Medium-low**: hard to compare against old behaviour item by item during the big bang | **High**: the old version is the oracle, accepted module by module; protocol/config/update compatibility is testable | **Highest**: no architecture change, only defect fixes |
| Maintenance benefit | High (eventually) | High (realised incrementally; maintainability improves each stage) | Low (architecture and Python problems remain; patches keep accumulating) |
| Memory-safety benefit | High (eventually) | High (realised module by module) | None/low (still Python + C++) |
| Verifiability of performance benefit | **Low-medium**: too many simultaneous changes in a big release, hard to attribute; easy to mistake environment/noise for gains | **High**: A/B and A/A noise floor can be run per module; host layer and capture layer verified separately | **Medium**: individual fixes can be measured, but there is no Rust migration benefit |
| Suitability for a solo developer | **Low**: a long-lived unreleasable branch; high progress/risk pressure | **High**: report/acceptance each stage, can stop at any time; matches your "report every stage" habit | **High**: but the goal is inconsistent (you have made clear Python is not kept in the end) |
| Conclusion | Not recommended | **Recommended** | Transition/fallback only; cannot be the endpoint |

### 8.1 Recommended route and rationale

**Recommended route: B.** It is not "compromise by doing less"; it splits route A's goal (Rust Windows host core, eventually no Python) into stages that are **comparable, rollback-able and measurable**:

1. **Have a baseline and an oracle first**: the old Python version stays runnable; stage 0 establishes performance/function baselines; every Rust module can be compared against the old version in the same scenario.
2. **Do low-coupling, high-benefit modules first**: config/protocol/ADB/update (part of stages 1–3, 9) have clear types, are easy to unit-test and have clear security benefits; then tackle the high-risk display and GUI parts.
3. **Verify each stage with beta releases**: matches your earlier constraint of "only beta during migration, report each stage and wait for acceptance"; the old version remains available as a fallback.
4. **The riskiest GUI/driver work does not block early benefits**: VDD/display and the WebView2 window shell come later, but stages 0/4 require real-device verification; avoid big changes before the title bar and device ownership are verified.
5. **Remove Python only in the final stage**: ensure the old implementation is not deleted/broken during the whole migration, consistent with the main plan's general rules; delete the old host and Python tools in stage 10 only after final acceptance passes.

**Main costs of the other routes**:

- Route A's cost: a long-lived big branch, inability to localise regressions item by item, performance gains that cannot be attributed, and too high a risk for one person to get multithreading/Win32/WebView2/update chain all wrong at once; if final acceptance fails, rollback is most expensive.
- Route C's cost: it does not satisfy the "eventually Rust core, no Python" goal; architecture/lifecycle issues such as H1/H3/H5/H6/H7 can only be patched, and long-term maintenance cost keeps rising; however, many of those fixes should be absorbed into B as the first acceptance items of stage 0/each stage rather than left until after the rewrite.

### 8.2 Concrete scope of the first stage (before implementation starts)

**Stage 0 (baseline and admission freeze, no replacement code written)**:

1. Build performance baseline tooling and the first round of data (see §10 P0): automatic environment/hash/link recording, per-frame raw samples (old basis first, adding capture/encode timestamp fields), A/A noise floor, 20s × 5 rounds, static/dynamic/1080p60/2560×1600@120; save raw logs.
2. Freeze protocol test vectors: video `DXS3`, `DXH1/DXP1/DXU1/DXL1/DXK1`, all touch 9B actions, clock offset/drift, exception/truncation/late hello scenarios.
3. Freeze the config compatibility list: current defaults/types/ranges/persistence behaviour of the 44 keys, settings migration chain, current defects of `theme`/`auto_extra`, legacy data-directory scenarios.
4. Freeze the feature list/acceptance matrix: startup, shutdown, tray, single instance, `--fix-display`, `--minimized`, `--stream`, extend/mirror, retarget, APK update, update check/download/install, uninstall/autostart, touch gestures/coordinates, diagnostics/logs/export, cursor detection, speed test/notifications, etc.
5. Resolve the open questions (§11) and record ADRs; confirm the Rust toolchain, CI plan, title-bar/signing/permission strategy.
6. List the "must fix immediately" items from §6 as either old-version maintenance items or Rust-stage acceptance items (suggest during migration old Python fixes only blocking defects and adds no features; the user confirms which to fix now).
7. Create the `xtask`/workspace skeleton and CI baseline (without replacing the release process); verify the Rust toolchain can compile a minimal program and run unit tests.

**Stage 0 exit conditions**: baseline data is reproducible and passes the A/A noise check; protocol/config/feature matrices are confirmed by the user; blocking questions in §11 are answered; the old 2.4.9 baseline can run at any time; production code is unmodified (except for approved necessary fixes).

### 8.3 Baselines to establish (corresponding to §10)

- Old-basis latency (reader→before release) and split metrics (net/iq/codec/dec); **add** per-AU capture/encode timestamps and true present time (calibrated, reported alongside as the new basis).
- Capture/encode microbenchmarks: native vs ddagrab vs gdigrab, NVENC/HEVC/H.264, preset/bitrate, encode time/capture interval/repeated frames.
- Resources: host process-tree CPU, RSS, GPU/NVENC utilisation, VRAM, temperature; phone temperature/battery (optional).
- Startup/stop/connection establishment, disconnect recovery, 40-minute stability, dropped/skipped/clock-fix event counts.
- Touch: tunnel arrival latency (batched 5400B vs one-by-one 9B), injection time, optional touch→display camera calibration.
- Every baseline records environment/hash/cable/config/APK; thresholds are frozen after S1 (§10).

### 8.4 Exit/rollback conditions

- **Stage-level exit**: each stage satisfies the main plan §17 acceptance (plan confirmed, compiles, tests actually run and are reported, legacy compatibility impact, resource/error review, documentation updated, no out-of-scope changes, manual acceptance); performance/feature metrics are not below the stage-frozen thresholds; no new unexplained Critical/High issues.
- **Rollback triggers**: stage acceptance fails, unexplained latency/frame-rate regression appears, old protocol/config/update compatibility fails, real-device stability issues, incomplete cleanup; roll back to the previous stage tag and keep the issue report; the old Python host can be re-enabled at any stage.
- **Final switch rollback**: keep `main` on the releasable old version until stage 10; after the official 3.0.0 switch, keep the 2.4.9 installer and the old branch tag so a rollback is possible if needed.
- **Irreversible point**: only after stage 10 acceptance passes are the Python host/tools and old code deleted; the VDD driver is not uninstalled; user data migration is backed up (`.bak`) and recoverable.

### 8.5 What new evidence would change the recommendation

- If stage 0 re-measurement shows old latency/frame rate is already very close to physical limits, the Rust host layer cannot bring measurable gains, and maintenance cost comes mainly from display/GUI rather than Python → route B can be narrowed to "rewrite only config/protocol/update/toolchain + fix critical defects", deferring Rust migration of capture/display/GUI; "eventually no Python" can still remain a later goal.
- If VDD/Win32 display cannot be reproduced stably in Rust (multi-GPU/multi-virtual-screen/UAC/2s shutdown budget) and risk exceeds benefit → keep the existing Python/PS/nefcon display layer as a controlled sidecar and rewrite only the other core modules (does not violate "eventually no Python runtime" — can be evaluated conditionally; needs user confirmation).
- If migrating the WebView2 host/title bar causes significant UX/stability regression → keep pywebview/old GUI longer, or change the title-bar approach first and then continue; do not push hard before the title bar is verified.
- If testable devices are lacking / drivers cannot be installed / a baseline cannot be established → pause stages 4–8; fix the test environment first.
- If the user does not need "eventually remove Python", route C's cost-effectiveness rises; but the user has currently made clear Python is not kept, so B is still recommended.
- If the Rust toolchain/CI/dependencies (webview2-com, windows crate, COM bindings) bring unacceptable complexity/size/compile time on Windows builds → re-evaluate the GUI migration timing (keep pywebview as a longer transition), while core protocol/config/update/ADB etc. can still be Rust.

---

## 9. Recommended stage order, acceptance conditions and rollback strategy

### 9.1 Refinement and audit revision of main-plan stages 0–10

| Stage | Scope (key changes) | Main risks/notes | Acceptance (DoD, in addition to §17 general items) | Rollback |
|---|---|---|---|---|
| **0 Baseline and feature list** | Build baselines per §10 P0; environment/hash/link records; protocol/config/feature/compatibility matrices; ADRs; confirm §11; Rust toolchain/CI preparation; old version fixes only blocking defects | Without a reliable baseline, Rust gains cannot be measured; device/driver state must be recorded first | Baseline report (raw data, A/A noise floor, effective config values); protocol vectors/config keys/feature list frozen; ADRs signed off; user acceptance | No product code changes |
| **1 Rust workspace and application skeleton** | 10 crate skeletons + xtask skeleton; `dx-core` (config/paths/logging/clock/errors/version) unit tests; minimal executable; CI `cargo fmt --check` / `clippy -D warnings` / `test`; release not replaced | `dx-core` must be compatible with 44 keys and legacy migration; no heavy dependencies introduced early; MSVC/GNU decision | Existing config fixtures round-trip identically; corruption/migration/concurrent-save tests; minimal program compiles/unit tests produce real output; old version unaffected | Delete branch/revert commit; old version continues |
| **2 ADB and Android device management** | `dx-device`: adb subprocess (timeout/cancellation/kill/reap), device discovery, orientation/size, reverse management, APK version/install/update confirmation, HDC/USB diagnostics; fake-adb unit tests + real-device tests | Multiple devices, USB modes, Huawei/HDC, APK signing incompatibility; do not mistakenly clear other tools' reverse mappings | Unit tests + real-device connect/disconnect/reconnect/APK old→new/incompatible reinstall; same-scenario comparison with the old version; human-readable error messages; no leftover processes | Keep old `host/adb.py`; stage tag |
| **3 Communication protocol and session management** | `dx-protocol` test vectors; `StreamServer` refactor (single writer, independent timeout, no shared socket timeout, late hello/old APK compatibility, complete statistics); `dx-session` state machine, `keep_link`, capture watchdog; dual-implementation comparison | The phone side must not be broken; handshake/clock/drift; large frames/slow links; old APK `DXS3` compatibility; `--minimized/--stream` lifecycle | All vector tests pass; old APK interoperates with the new service; disconnect/reconnect/late hello/no-capture link-loss scenarios; 20s stream stability; send timeout/large IDR does not cause a wrong disconnect; old-version parallel comparison | Old server/session still present; beta can roll back |
| **4 Virtual display control** | `dx-display`: CCD/DEVMODE/modes/topology/DPI; VDD status/install/uninstall/enable/disable/mode XML/reload; `repair`; lightweight `--fix-display` bin; ownership uniformly by HardwareIds/monitor id, removing `ROOT\DISPLAY\0001`; recovery rollback/retry | Multi-GPU/multi-virtual-screen/third-party virtual screens; UAC cancellation; mode table ≤90; 2-second shutdown; topology memory; do not break the existing `C:\VirtualDisplayDriver` | Real device (including ≥2 third-party virtual screens) proves only MttVDD is operated; UAC cancel/no admin/missing files/node residue; extend/mirror/retarget/stop/detach/self-healing/`--fix-display` all pass; mode/refresh-rate/position verification; `vdd_install.ps1` false-positive fix | Old `vdd.py`/`win_display.py`/scripts retained; can switch back to the old version |
| **5 Desktop capture and video encoding** | First do `dx-media` orchestration: process/arguments/backpressure/per-AU timestamps/structured native perf/IDR/degradation; keep `DroidCapture.exe` and ffmpeg as backends; **decision gate**: whether to invest in Rust DDA/NVENC (decide after a separate ADR/benchmark); fix the send/latency measurement chain | High risk: GPU lifecycle, DDA loss/device changes, NVENC parameters/drivers, colour/cursor, native non-reproducible build; do not touch the encoder in passing | Capture FPS/fresh-content frame ratio/encode time/GPU usage/latency split compared with the old version; native/ffmpeg fallback; crash/device-loss recovery; per-frame timestamps sum correctly; within A/A noise | `dx-media` can fall back to old capture; C++ sidecar untouched |
| **6 Touch input and coordinate mapping** | `dx-input`: TouchServer/injection/gestures/double-click/watchdog; single active connection; fix runtime switch, strong-typed NOTICE, tray release; DPI/physical desktop/multi-screen/cropping; keep the 9B protocol; security hardening (authentication/origin) in a separate ADR | Coordinates/scaling/portrait-landscape/cover/DPI; SendInput/UIPI; old APK compatibility; authentication changes require an Android counterpart | loopback unit tests (overflow/old connection/reconnect/multi-finger) + manual real-device tests (tap/drag/double-click/right-click/wheel/long-press/two-finger); runtime switch/tray/disconnect release; coordinate consistency with the old version; security review | Can switch back to old `touch.py`; APK stays compatible |
| **7 GUI and application integration** | `dx-shell`: WebView2 host/bridge shim, 26/28 act contracts; window/title bar/DPI/theme/tray/single instance/close/exit/shutdown hooks; frontend reused as-is; fix close/ask/reset/update dead ends/terms fail-open/log polling; decide the title bar per ADR-010 | **Highest-risk UI stage**: title-bar hit testing, DWM/DPI, WebView2 lifecycle, differences from pywebview behaviour, administrator privileges; verify at runtime first; do not rewrite frontend and host at the same time | Contract tests + UI screenshots/interaction regression (8 pages/modals/logs/update/terms/tray/single instance/close/shutdown/DPI across screens); startup/shutdown time, stability; intuitive comparison with the old UI; no CSS/JS regression | Old pywebview path retained (can fall back via feature/old exe) |
| **8 Android client adaptation** | Do not change Java by default; only make minimal changes when stages 4–7 find mandatory compatibility items (protocol v2/authentication handshake/scroll normalisation/necessary foreground service/keep-alive); old APK compatibility window | Android real devices/vendor power-saving/background policies; MediaCodec differences; APK version compatibility | Matrix for old APK + new host, new APK + old host (if needed); background/foreground switch/lock screen; real-device gesture/coordinate regression; APK signing/upgrade compatibility | Keep the old APK; dual protocol stack; failure falls back to the old APK |
| **9 Packaging/installation/upgrade/uninstallation** | Rust `xtask` replaces `release.py`/`android/build.py`/`provision2.py`; keep Inno/PS/bat/driver scripts; single version source; pinned toolchain/hashes; CI builds APK/exe/installer; signing/update receipt/cancel/rollback; migration/uninstall/autostart fixes; documentation cleanup | Real UAC/upgrade/uninstall; old 2.4.9 users upgrading; asset name/update protocol compatibility; token deletion risk; Android keystore management; time/cost | Clean VM full install/upgrade/uninstall/reinstall; old 2.4.9 → new version; silent update/failure/cancel/tamper/offline; autostart task and token cleanup; `requirements` toolchain pinning; full CI chain; `release --dry-run` zero side effects; documentation gate | Old `release.py` retained for comparison/rollback; old installers can be reinstalled |
| **10 Full regression and switch** | Feature–test–result–evidence matrix; final old/new A/B performance and resource comparison; delete Python runtime/old host/dev tools; archive old implementation; 3.0.0 release; verify migration of old data on uninstall | The bar for finally deleting Python must be high; do not miss edge paths such as `--fix-display`/update/drivers; ensure old users can upgrade | All feature matrix items pass; performance/resources not worse (per frozen thresholds); 40min stability; old-version upgrade/rollback rehearsal; no Python dependency; user acceptance | Before stage 10 the old version is always rollback-able; after 3.0.0 keep the tag/installers |

**Order note**: The order of stages 2/3/4 can be fine-tuned (protocol test vectors and ADB can proceed in parallel, but `dx-session` must wait until both interfaces are stable); the stage 5 "orchestration layer" can do partial experiments before the full display migration, but formal integration comes after stage 4; stage 8 must not turn into an Android rewrite prematurely; the `xtask` skeleton can be created in stage 1, but formally replacing the release process happens in stage 9. Every stage must be independently demoable/acceptable while the old version remains releasable.

### 9.2 Admission criteria checklist (supplementary prompt §6)

| Criterion | Status | Notes |
|---|---|---|
| Entry point and startup flow confirmed | ✅ Confirmed | `host/webui/main.py`; old `host/app.py` is legacy |
| Host–Android boundary confirmed | ✅ Confirmed | 27183/27184 + adb reverse; 9B/video protocol |
| Real capture/encode/transport/decode chain confirmed | ✅ Confirmed (partially needs measurement) | §4; drain policy/send blocking/real present need a real device |
| VDD and system API responsibilities confirmed | ✅ Confirmed (partially needs measurement) | §3.3; multi-adapter/UAC/topology need a real machine |
| Feature/config/protocol compatibility list prepared | ◐ Partial | Key points listed in this document; freeze as machine-readable/test vectors in stage 0 |
| At least one reproducible baseline established | ❌ Not established | Currently only historical manual data; §10 P0 must come first |
| Rust migration scope defined | ◐ Proposal made | §1/§8; awaiting user confirmation |
| Target architecture/crate boundaries/dependency direction defined | ✅ Defined (§2 + revisions in this document) | Awaiting user confirmation; toolchain/title-bar ADRs |
| Phased test/rollback/acceptance mechanism defined | ✅ Defined (§9) | Manual acceptance required at each stage |
| Audit report does not pass inference off as fact | ✅ Evidence levels marked in this document | Unrun items are all marked |

### 9.3 General rollback rules

1. **Branches/tags**: `rust-rewrite` independent branch; tag every stage 0–10; can return to the previous stage or old `main` (2.4.9) at any time.
2. **Old implementation not deleted**: before stage 10 keep `host/` Python and the old entry runnable; fall back via build switches/old installers when needed; Rust modules are integrated incrementally behind features.
3. **Config/data reversible**: the new config schema carries a version and is backed up before saving; migration failure keeps the old files; uninstall/update does not delete user data unless explicitly confirmed; the VDD driver is not uninstalled.
4. **Protocol not broken**: Android APK and host remain backward compatible; new authentication/capability negotiation uses a compatible handshake so old APKs can still connect (or a minimum version is stated and the user is asked to update, but never silently disconnected).
5. **Update/install rollback-able**: old installers and old exe are kept; a failed new update can reinstall the old version; `.dx-running` cleanup works in both old and new versions.
6. **Acceptance gate**: every stage report must include tests/benchmarks/real-device results that actually ran; unmeasured items are marked "not verified", not merely "compiled". No stage advances without meeting the bar.

---

## 10. Performance baseline and comparison test plan (design draft, not yet executed, no fabricated data)

### 10.1 Key conclusion: existing data cannot serve directly as a Rust acceptance baseline

1. **What is currently measured is not "capture→on-screen"**: current latency = host reader reads encoded bytes → before phone `releaseOutputBuffer` (§4.1); capture, GPU conversion, NVENC encoding, pre-pipeline waiting, Surface composition/vsync and true present are all outside the definition; multiple AUs in the same chunk share one timestamp.
2. **No repeatable automated benchmark**: `tools/latency.py` runs 22 seconds once, prints raw logcat, its filters are outdated, and it has no parsing/summary/rounds/warm-up/raw data; `e2e.py`/`exe_e2e.py` are functional/visual checks; tests have no performance tests.
3. **No resource data**: no CPU/GPU/RSS/memory/temperature/power capture; README only has the qualitative "GPU a few percent to teens" wording.
4. **No noise floor/percentiles/sample management**: historical numbers are mostly manual single-machine, single-run or few-round; 2.0.0 comparison samples are only 9–26; 2.1.1's 40min long-run is manual; there are no raw samples to recompute.
5. **Historical data is directional reference only** (all below are repository historical records, **not measured in this audit**):

| Historical data (repository record) | Conditions/source | Meaning/limits for Rust evaluation |
|---|---|---|
| 2.4.0 static 2560×1600@120: p50 15ms / p90 21ms; high motion: p50 20–22 / p90 25–27; `codec_ms` about one frame interval (120fps 10–12ms, 1080p 7–9ms, 90fps 17–18ms) | `开发日志.md:5087-5185` (Chinese); single machine 20s, old basis | Historical anchor closest to the modern basis; must be re-measured in the same environment; cannot serve directly as an acceptance line |
| 2.1.1 40min extended screen 2560×1700: p50 about 15.6→15.0→15.6, p90 20–21, events 0; 20min mirror 15.2→14.6→14.0 | `开发日志.md:4699-4800` (Chinese); manual long run | Long-run design template; needs automated re-run |
| Native vs ddagrab (2.0.0): startup 1.37s vs 3.65s; p99 18.9 vs 31.3ms; end-to-end p50 both about 13ms, p90 native 19–37 vs ddagrab 19–47, max 43–56 vs 47–156 | `开发日志.md:4398-4427` (Chinese); C++ vs ffmpeg | Shows capturer differences; **not a Rust result** |
| Link measurements: charging cable 13.7 Mbps; normal cable 154.2/147.3 Mbps; fast port 597 Mbps; 1080p60 full-screen motion Q=20 about 2.3–2.7 Mbps | `README.md:309-324` | Must re-measure the link every round; cable/port are strong variables |
| Encoding preset/quality: H.264 P1/P4/P5 encode 2.23/3.88/6.54ms p50; HEVC P1/P4/P5 2.10/4.42/4.41ms p50; CQ17/20/26 bitrates, etc. | `开发日志.md:4608-4623,4648-4676` (Chinese) | Sanity check only; strongly correlated with GPU/driver |
| Touch tunnel/Injector: one-by-one write arrival 22/600 (31.4ms interval), 600 in one write arrival 600/600; Injector.move 2000 times p50 0.457ms, p99 1.069ms | `开发日志.md:1339-1370` (Chinese); old version/single run | Only explains tunnel and injection microbenchmarks; not touch→display end-to-end |

### 10.2 Test environment record (must be saved to `env.json`/CSV every round)

- **Host**: model, CPU, memory, OS build, power plan, game mode, main background processes, primary screen resolution/refresh rate/scaling/HDR, system time/timezone.
- **GPU**: dGPU/iGPU model, driver version, NVENC support, VRAM, temperature, power, driver power management.
- **VDD/display**: driver version, `vdd_settings.xml` hash/mode table, virtual screen resolution/refresh rate/position/primary-secondary/extended mode/DPI; list of third-party virtual adapters.
- **Phone**: model, serial number, Android build/fingerprint, panel resolution/refresh rate, power saving/thermal control/battery temperature, charging or not, background, refresh-rate settings.
- **Link**: USB port type (USB2/3/direct/Hub/extension cable), cable, adb version, measured `linkspeed` Mbps before/after casting.
- **Software/binaries**: DroidExtend version/exe sha256, APK versionCode+sha256, ffmpeg version/build, DroidCapture.exe sha256, NVENC driver/header version, git commit, Rust toolchain/compile profile (release/LTO/panic).
- **Scenario**: test pattern/program parameters, static/dynamic, cursor/touch switch, screen content, effective fresh-content frame rate.
- **Run**: date/order, start/end per round, warm-up interval, abnormal events (clock fix/behind/resync/skip/dropped), temperature/background, reason for invalid rounds.

### 10.3 Timing chain and measurement points

```
[capture t_acq] → [convert/encode t_enc_done] → [host reader t_stamp] → [socket write complete t_send]
    → [adb/USB → phone recv t_recv] → [decode queue t_hand] → [output/hand to Surface t_release]
    → [SurfaceFlinger/composition/vsync → true present t_present] → [user sees it]
```

| Segment | Current state | Target improvement |
|---|---|---|
| Capture→encode | native has `t_acq`/`t_out`/`enc_ms`, but stderr `perf` is discarded by the host; ffmpeg has no per-frame capture timestamp | native outputs structured `perf` (JSONL); Rust passes `t_acq/t_enc_done` per AU; ffmpeg uses PTS/debug timestamps or a separate microbenchmark |
| Host timestamping | reader stamps uniformly after `os.read`, the same chunk shares one stamp | Record independent times per AU boundary; protocol and reporting can separate `t_enc_done→t_stamp→t_send` |
| Send | No send-completion time; `send_ms` is in server.stats but not reported/recorded | Record `t_send`/socket queue; host log computes Mbps from real socket bytes |
| Receive/decode | phone perf only has a 2s window + one line every 10s; `latency_p50/p90` is a 256-frame ring | Debug build per-frame JSONL: `t_recv/t_hand/t_deq/t_release`; keep the old summary format |
| True on-screen | None; now taken before `releaseOutputBuffer` | SurfaceFlinger `--latency`/`--timestats` or perfetto FrameTimeline; first confirm SurfaceView layer coverage; cross-calibrate with a 240/480fps camera |
| Resources | None | `nvidia-smi`/NVML at 1Hz; `Get-Counter`/`Get-Process` for process-tree CPU/RSS; `dumpsys` for phone (optional) |

**New basis definition** (suggest freezing as `host_to_present`): `t_present - t_acq` (or `t_present - t_stamp`, record both); keep the old basis for continuous comparison with history/old versions. **Do not pass off old-basis numbers as true on-screen latency.**

### 10.4 Comparison groups, configuration and fairness

**Comparison groups** (change one factor at a time):

| Group | Host layer | Capture/encode backend | APK | Purpose |
|---|---|---|---|---|
| `P-native` | Current Python 2.4.9 | C++ DroidCapture (auto default) | Same APK | **Main control for the Rust host-layer rewrite** |
| `R-host` | New Rust host | Same C++ DroidCapture | Same APK | Isolate host orchestration/protocol/send gains |
| `P-ffmpeg` | Current Python | ffmpeg ddagrab | Same APK | Old path/capture-encode comparison |
| `R-full` | Rust host | Rust capture/encode (if stage 5 decides to implement) | Same APK | Verify capturer gains separately; requires microbenchmarks, not mixed into R-host conclusions |
| `A/A` | Any fixed version repeated | Same as left | Same APK | Determine the noise floor |

**Fixed configuration/variable matrix** (main baseline recommendation, confirm before implementation):

- Main baseline: extended screen 2560×1600@120 to the right of the primary screen; target 120fps; `h264_nvenc`; VBR CQ20, cap 40Mbps; preset P1; infinite GOP + on-demand IDR (2.4.0 semantics); single-frame VBV=bitrate/fps×4; `zeroReorderDelay=1`, `enableLookahead=0`; `draw_mouse=False` (video baseline); touch off; same APK; same cable/port; wait 10s after cold start, discard 5s warm-up.
- Variables (one at a time): display topology (extend/mirror), resolution/refresh rate (1080p60, 2560×1600@120, 2560×1600@90, 3200×2136@120), scenario (static/full-screen animation/high motion/1080p60), encoder (H.264/HEVC), rate control/bitrate (VBR CQ20/cap 40, CBR20, CBR60, Q17/Q26), preset (P1/P4/P5/P7), GOP (infinite+IDR / 1s), backend (native/ddagrab/gdigrab/Rust), pointer/touch switch, APK version.
- **Must record actual effective values** (do not record only the UI form or `DEFAULTS`); the historical `latency.py` overrides resolution and parameters itself (`1920×1080@60`, 40Mbps, Q20, gop120, p4, draw_mouse=False, see `[latency.py:27-65](</D:/dsh projects/droid-extend/tools/latency.py#L27-L65>)`), different from `DEFAULTS`; the baseline runner must not pass off defaults as actual values.

**Hard fairness constraints**:

1. Same machine/GPU/driver/OS build/power plan/VDD version/mode table/display topology; record `backend_used` ([session.py:1157](</D:/dsh projects/droid-extend/host/session.py#L1157>) has a log).
2. Same cable/same USB port; `linkspeed` before and after each round; if it changes by >20% or is below 2× the bitrate cap (40Mbps → recommended ≥80Mbps), the round is invalid.
3. Same phone/APK (versionCode+sha256)/Android build/refresh rate/power saving/thermal control; clean background, uniform charging state and idle time between rounds.
4. Same actual effective encoding parameters/scenario/log level/build type (release, LTO, no debugger, fixed binary hash).
5. Same measurement points and aggregation script; both A/B collect per-frame raw data; do not compare old logcat basis with new present basis, and do not mix percentiles from different windows/versions.
6. Balanced round order (ABBA/randomised), completed on the same day; A/A determines the noise floor first; change one factor at a time.
7. Re-run invalid rounds rather than picking the best; retain all raw data (including invalid rounds and reasons).

### 10.5 Rounds, warm-up, percentiles and decision rules

- **A/A noise floor**: 5–10 rounds of the same version; compute run-to-run SD, CV and range of per-round p50/p90; `MDE ≈ max(2×SD, 1ms)` as the minimum detectable effect (history already has 1–2ms noise precedents, see `开发日志.md:4625-4647` (Chinese)).
- **Rounds**: each configuration ≥5 valid rounds × 20s (~2400 frames at 120fps); 40min long-run at least 1–2 times; startup/stop n≥10 cold starts; discard the first 5s warm-up per round, and exclude windows containing `clock fix/behind/skipping/resync`.
- **Percentiles**: per-round p50/p90/p99/max; report pooled-sample percentiles and round-level median [IQR]; note that the p50 ring window (256 frames) differs in meaning from whole-round percentiles; align the percentile algorithm with the app (`round((n-1)*p/100)`) and cross-check with nearest-rank.
- **Mean/median difference**: paired comparison (same round/day), bootstrap 95% CI (10k resamples) + Wilcoxon signed-rank/Mann-Whitney U; report Hodges-Lehmann median difference/effect size; only talk about regression when the CI excludes 0 and exceeds the MDE.
- **Invalid rules**: `clock fix/behind/skipping/resync` (after warm-up), phone `dropped_out`/`skipped` above baseline, link below target, GPU thermal throttling, heavy background load, insufficient samples, display mode/APK/exe hash mismatch, missing environment record → invalid and re-run.
- **Forbidden**: reporting only the best value; comparing 2.0.0 surviving samples with 2.1.0 full samples; mixing old-basis with new present-basis numbers; treating one line of the host throttling log as the whole-round result.

### 10.6 Metrics, tools and recommended pass criteria (frozen after S1)

| Metric | Current state/tool | Collection method | Recommended pass criteria (frozen after baseline re-measurement) |
|---|---|---|---|
| Capture FPS | capture stats / per AU | 20s window; `frames` diff + monotonic timestamps | 119–121 at the 120 target; Rust ≥ Python −0.5%; no consecutive 2s <115 |
| Receive/display FPS | phone `perf`/per frame | `DXU1` + new JSONL; `renderedFrames` diff | ≥ target −1fps; Rust not below Python −1fps; `shown≈recv` |
| Effective fresh-content frame ratio `fresh_ratio` | none today (native repeats are discarded) | pattern count/hash or native repeats; per-frame fresh flag | ≥ Python baseline −2pp; target ≥95% when 120 fresh content/s can be produced; forbid "FPS full but fresh collapses" |
| Old-basis latency p50/p90/p99/max | phone perf/per frame | 20s×≥5; warm-up removed; pooled samples | Rust non-inferior: p50 ≤ Python+1ms, p90 ≤+2ms, p99 ≤+3ms; absolute anchor to be re-measured at S1 (historical 2.4.0 static p50 15/p90 21, dynamic 20–22/25–27 for reference only) |
| Split `net/iq/codec/dec` | perf/per frame | p50/p90 per segment; note per-window medians do not add up strictly | per-segment p50 not worse than Python+1ms; `iq` does not rise; `codec` not above baseline+2ms; `net` should be ≈ the same on the same link |
| True on-screen latency | none today; needs SurfaceFlinger/FrameTimeline/camera | sampled after calibration; reported alongside the old basis | Under the same basis Rust ≤ Python+2ms p50/+3ms p90; if unobtainable mark "not verified" |
| Capture/encode microbenchmark | native `perf` discarded; bench_capture only measures throughput | run DroidCapture/ffmpeg separately; parse enc/acq_gap/repeats/dropped; `--verbose` | startup time, encode p50/p90, capture interval, GPU/CPU, repeats/dropped vs baseline; no regression |
| Host CPU | none today | `Get-Counter`/`Get-Process` 1Hz process tree + system | steady state ≤ Python baseline (target ≥20% reduction if orchestration is replaced); not worse than +5pp; same background |
| GPU/NVENC/VRAM/temperature | none | `nvidia-smi`/NVML + GPU Engine 1Hz; idle/casting separately | casting state not worse than Python +5pp; no throttling; record idle VDD composition baseline |
| Host memory/RSS | none | `Get-Process`/`Get-Counter` 1Hz; steady-state 10s mean + peak; 40min trend | steady state ≤ Python+10% (or +50MB, take the wider and freeze); 40min no monotonic leak (suggest ≤20MB) |
| Startup/stop | `exe_e2e.py` only prints `startup took` | cold start n≥10: process start→window interactive; start→first captured frame; start→first phone frame; stop→exit/focus restored | not worse than Python +0.2s (or frozen threshold); **Rust should eliminate `sleep(1.2)`+HWND polling**; no leftover processes/ports/virtual screens |
| Dropped frames/skips/events | phone perf + logs | count per round with an explicit denominator | 0 `behind/skipping/resync/clock fix` after warm-up; `dropped_out` ≤ Python and ≤0.5%; host dropped/repeats not worse |
| 40min stability | historical manual | 15-minute window stats for p50 drift/p90/fps/memory/events | p50 drift ≤2ms; p90 ≤ baseline+2ms; FPS maintained; no leak/thermal throttling; 0 abnormal events |
| Touch return | `tunnel_bench.py` + new instrumentation | batched 5400B and one-by-one 9B; real 120Hz pointer; optional camera | 600/600 with no loss; arrival/injection p50/p90 not worse than Python+1ms; touch→display not worse than +5ms (same path); no >50ms spikes |
| Link | `linkspeed.measure` | before/after each round (stream stopped) | before/after difference ≤10%; ≥2× bitrate cap; below 40Mbps the environment is invalid |
| Stability/compliance | runner | env/hash/sample count/event list/invalid rounds | complete environment, ≥5 valid rounds, raw data archived, A/A computed; otherwise mark "invalid/to be re-run" |

### 10.7 Tools and implementation steps

- **Currently available**: `linkspeed.py` (production link speed test), `capture.py` stats, phone `perf` logs, `tools/bench_capture.py`/`readlat.py`/`bench_shot.py` (capture/read microbenchmarks), `tools/tmp/latency_clock_test.py` (clock logic regression), `tools/tmp/encoder_matrix.py` (encoder availability), `tools/tmp/tunnel_bench.py` (touch tunnel), `tools/exe_e2e.py` (startup/feature smoke test, not performance).
- **To be added (plan first, not yet created)**:
  1. `bench runner`: fixed config → start stream → collect per-frame JSONL/host logs/logcat/GPU/CPU/link → multiple rounds → A/A/CI → report; first fix `latency.py`'s outdated filters/parsing (or replace it directly with the runner).
  2. Environment collection script: `env.json` + binary/APK hashes + VDD mode table + link.
  3. Android debug output (per-frame timestamps; no change to normal behaviour); native structured `perf` parsing/output (without changing it, or in a separate verbose mode).
  4. True present collection (verify SurfaceFlinger/FrameTimeline first; camera calibration optional).
- **Implementation order**:
  - **P0 (first)**: runner + environment/hash/link + old-basis per-frame/2s data + A/A noise floor + 20s×5 static/dynamic baselines; parse native `perf`; freeze the old-version baseline.
  - **P1**: CPU/GPU/RSS 1Hz; true present calibration; 40min long-run; cold start/stop; touch timestamps; fresh_ratio.
  - **P2 (optional)**: 240/480fps camera gold; PresentMon/ETW/GPUView; phone power/temperature.
  - **Acceptance freeze**: rewrite all absolute thresholds using the S1 re-measured Python baseline; only then start Rust A/B.
- **Report template** (per round/stage): conclusion (PASS/FAIL/INCONCLUSIVE + MDE/effect size/CI) → environment (env.json, hashes, link, invalid rounds) → test matrix and actual effective cfg → results table (P-native/R-host/P-ffmpeg/R-full, metric median [IQR], pooled percentiles, difference [CI]) → latency split and tails/abnormal events → raw data list/hashes → deviations/limits/unverified items. **Every number must be traceable to raw samples; nothing may be fabricated.**

---

## 11. Unconfirmed items and questions for you

> I give recommended defaults so you can confirm quickly; items marked **"before stage 0"** need to be decided before starting work; items marked for later stages can be decided later.

### A. Must be confirmed before stage 0/1

1. **Rust toolchain and CI**: this machine has no rustup/rustc/cargo; MSVC 2022 (`D:\msvc2022`) is present, no `g++/gcc`. Do you agree to install the Rust stable toolchain and adopt **MSVC (recommended, avoiding an extra MinGW install)**? Do you agree to add a Windows build/test job to GitHub Actions?
   *Recommended default: rustup + MSVC + windows-rs/webview2-com; CI adds fmt/clippy/test in stage 1 and the full build in stage 9.*
2. **How to handle `DroidCapture.exe`**: the source is missing `nvEncodeAPI.h` and the build script, so it cannot be reproducibly compiled. Do you agree to **keep the existing C++ `DroidCapture.exe` as a frozen sidecar until stage 10**, with Rust only doing process orchestration/timestamps/backpressure/degradation; and treat a Rust DDA/NVENC capturer only as an independent experiment after stage 5? If you want the capturer rewritten, you need to provide compilable headers/build instructions (or authorise me to set it up again in stage 5).
   *Recommended default: freeze the sidecar first; stage 5 uses baseline data to decide whether to rewrite the capturer.*
3. **Rust migration scope confirmation**: do you confirm the §1.1 scope — the Windows host core eventually entirely in Rust, with the Python runtime/dev tools eventually removed; keep Android Java, VDD driver, FFmpeg/NVENC, Inno Setup, HTML/CSS/JS; keep PS/bat driver scripts?
   *Recommended default: confirm as above; this is the direction you expressed earlier — please confirm once for the stage 0 baseline.*
4. **Title bar/GUI approach**: currently a hybrid of "GDI title bar + WebView2 region hole punching + HTML right-side buttons", the source hit-testing path has drifted, and `WM_DPICHANGED` is not handled. Which approach do you accept for stage 7? ① verify at runtime first; if hybrid is stable, keep it pixel-for-pixel with `webview2-com`; ② change to a **full HTML title bar + system dragging** (simpler/more stable DPI, but slightly different look); ③ native DWM title bar (most stable but bigger style change).
   *Recommended default: verify hybrid hit testing at runtime in stage 0; if it proves fragile, prefer ② full HTML title bar (requires your UI look confirmation); do not blindly replicate dead branches.*
5. **Update security scheme**: do you have/would you buy a Windows code-signing certificate (Authenticode)? If not, do you accept an **embedded public key + detached signature over the installer/release metadata (e.g. Ed25519/minisign)**, verified by the new client before execution; old 2.4.9 clients have no signature-verification capability and can only rely on SHA-256 + HTTPS for transition compatibility.
   *Recommended default: implement embedded signature verification in stage 9; add Authenticode if a certificate is available; without a certificate at least detached signature + install-result receipt/failure rollback, and update the README security statement.*
6. **Administrator privileges and local port security (H6)**: currently the entire program runs as administrator, and 27184 has no authentication. Do you agree to: ① short term, add a compatible handshake/per-session token to the touch protocol (Android needs a matching update; old APKs can still connect compatibly or be prompted to update); ② long term, evaluate splitting privileged operations such as VDD/update into a minimal helper, with the main program running with reduced privileges? Splitting affects the update/driver architecture and needs your decision.
   *Recommended default: record an ADR in stage 0; add compatible authentication first in stages 6/8; evaluate splitting the helper in stage 9 (not blocking the core migration).*
7. **Uninstall/migration data policy (H7)**: do you agree to: ① restore legacy layout migration in the new entry (`~/.droidextend`, `data_dir.txt`, old TEMP cleanup); ② by default keep/prompt to keep user settings and logs on uninstall (or at least require a second confirmation), **never delete `github.token`**; ③ clean up the boot task/HKCU Run on uninstall; ④ prompt/clean custom `update_dir`? Or keep the current "uninstall deletes all application data" behaviour?
   *Recommended default: restore migration; explicit options in the uninstall dialog (keep/delete settings, keep by default); never delete the token; clean up autostart; prompt for manual cleanup of custom update_dir.*
8. **Performance acceptance thresholds**: do you accept the §10.6 "**non-inferior + frozen thresholds**" principle: first re-measure the Python baseline in stage 0 and freeze absolute thresholds; Rust comparison requires p50 ≤ +1ms, p90 ≤ +2ms, FPS/dropped frames/CPU/RSS non-inferior (only beyond the A/A noise floor counts as regression); performance targets are reported measurements only, not pre-committed?
   *Recommended default: accept; after the stage 0 baseline, write concrete thresholds into the acceptance checklist.*
9. **Whether to add this audit report to the repository**: currently, following "do not modify files", it is delivered only in the conversation. In stage 0, should the Chinese report and English version (AGENTS requires new docs to be bilingual) be written to `docs/` or the repository root?
   *Recommended default: once stage 0 starts, write `docs/Rust迁移深度审计报告.md` + `docs/RUST_AUDIT.en.md` (or filenames you specify), and update the index/README per AGENTS rules.*

### B. To be confirmed before later stages

10. **Test devices and permissions**: stages 0/4/6 need real devices: is the current Xiaomi tablet `d1de99c4` and this machine (with 10 GameViewer virtual screens and VDD) available? Am I allowed, during dedicated test windows, to switch display modes, install/uninstall the VDD driver, run adb reverse, and restart the machine/app (executed by me or with you clicking UAC)? Is there a second machine with third-party virtual screens such as MuMu/Parsec for H1 regression?
    *Recommended default: use the existing Xiaomi tablet + this machine; back up settings and record VDD state before testing; report before executing operations that involve drivers/reboots.*
11. **Pre-release semantics**: after fixing `ver_key` ignoring the beta count and `newer` returning True both ways for same-number pre-releases, the expected behaviour of `check_prerelease` is: ① include stable releases, ordering pre-releases by number (recommended); or ② query only pre-releases, completely excluding stable releases? Are multiple betas under the same version number allowed (beta1/beta2)?
    *Recommended default: keep "include stable + correctly ordered pre-release counts", support multiple betas for the same number; the current 20-entry list limit can stay but needs verification.*
12. **Android change boundary**: for stage 8, do you agree to "do not change Java by default, only the minimum necessary changes"? If needed, which of the following are acceptable: ① touch authentication handshake/token; ② scroll unit normalisation; ③ foreground service/persistent notification to improve background keep-alive; ④ targetSdk upgrade.
    *Recommended default: no change by default; ①② only when security/protocol acceptance deems them necessary and while keeping old APK compatibility; ③④ as separate projects, not mixed into the Rust migration.*
13. **Windows/WebView2 support range**: is the target still Windows 10/11 x64 + system-provided WebView2? Is ARM64, Win7/8, or a no-WebView2 environment needed? This affects Win32 API choices, fixed WebView2 runtime and installer size.
    *Recommended default: Windows 10 2004+/11 x64, requiring WebView2 Runtime (prompt and guide installation if missing); no ARM64/Win7.*
14. **Old-version fix policy during migration**: among H1–H8 found by the audit, do you allow me to first fix, in stage 0/during migration, the small number of blocking items that "would make the baseline or old version unreliable" (e.g. `ROOT\DISPLAY\0001`, `_ask_install` timeout semantics, NOTICE types/runtime touch switch), or should old Python be completely frozen and fixed only in the corresponding Rust stage?
    *Recommended default: old version fixes only minimal changes that block the baseline and data safety (report each first); the rest are fixed in the corresponding Rust stage; keep the old version as a stable oracle.*

---

## 12. Whether files were modified this time, and read-only verification record

**This time no repository files were modified, deleted, renamed or generated, and no DSH configuration, driver or system settings were modified.**
Workspace final state: `git status --short` is empty; `HEAD = 5bcd20d`. The root `updates/` directory is currently empty; `DroidExtend-光标诊断.zip` is a tracked file.

**Read-only verification actually executed**:

| Operation | Result |
|---|---|
| Source/doc/config/script reads, grep, directory enumeration | Covered `host/`, `android/`, `tools/`, `tests/`, `.github/workflows/ci.yml`, README/CHANGELOG/AGENTS, the original plan and supplementary prompts; did not run scripts that would change display/device/system |
| `python -B -m unittest discover -s tests -t . -v` | **Ran 28 tests in 0.574s, OK**; `-B` prevents `.pyc` writes, no files modified |
| `Get-AuthenticodeSignature DroidExtend.exe / dist\DroidExtend-Setup-2.4.9.exe` | Both **NotSigned** |
| `git status --short` / `git log -1` / `git branch -a` / `git tag` / `git ls-files` | `main` branch, `HEAD 5bcd20d`, latest tag `v2.4.9`, clean working tree; only `main` and `origin/main` |
| Toolchain/environment check | `python 3.14.7`; `pyinstaller 6.22.3`, `pythonnet 3.2.1`, `pywebview 6.2.1`; WebView2 `158.0.4370.61`; Inno Setup 6 present; MSVC 2022 at `D:\msvc2022`; **no rustc/cargo/rustup, no g++/gcc** |
| Build/install/device E2E | **Not run**: no APK/exe/installer built; DroidExtend not started; no installer, driver script, update, adb reverse, casting or display mode change executed; no phone connected |

**Note**: the sub-agents' audits were also all read-only operations; this report does not treat inference/historical data as measured results, and all items requiring real-device confirmation are marked `[needs device verification]`. If you confirm this report and the §11 choices, I will then enter stage 0 (baseline and freeze) and continue with "report every stage, real-device measurement, wait for your acceptance".
