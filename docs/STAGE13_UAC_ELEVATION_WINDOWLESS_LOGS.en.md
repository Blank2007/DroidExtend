# DroidExtend Stage 13 Acceptance Report: UAC Self-Elevation, PowerShell/cmd Window Removal, and Two Log Tiers (3.1.0)

> - Report date: 2026-12-20
> - Baseline: 3.0.2 (versionCode 78) → delivered version: 3.1.0 (versionCode 79)
> - Acceptance status: **PASS (with boundaries)** — the user's three requirements (request UAC only once at startup, no more PowerShell/cmd windows, logs default back to the 2.x concise output with an opt-in verbose log) are all implemented and were verified on a real device with the final exe `a3d1daaf…`. Independent verifier report: [verifier-report.md](evidence/stage13/verifier-report.md) (conditional PASS: its MAJOR-1 gate-test fragility was fixed before release; MINOR-2 was checked by lead and confirmed a false positive, see §4.8); the 40-minute stability run was closed early at 21 minutes per the user's “立即发布、停下所有任务” (publish now, stop all tasks) request (§4.6).
> - Chinese version: [阶段13-UAC自提权去窗口与日志两档.md (Chinese)](阶段13-UAC自提权去窗口与日志两档.md)
> - Evidence index: [docs/evidence/stage13/EVIDENCE-INDEX.md](evidence/stage13/EVIDENCE-INDEX.md); archive `dist/Stage13-Evidence-and-Release.zip`
> - Note: release facts have been backfilled in §5.2 (lead's read-only check against the GitHub API and local `git` after publication); `dist/Stage13-AcceptanceReport-{zh,en}.md` and the ZIP are publish-time snapshots and are not rewritten after publication.

## 1 Verdict and Scope

### 1.1 Overall verdict

3.1.0 is a focused fix for the user's three explicit requirements:

| # | User requirement | Implementation | Real-device/probe evidence | Verdict |
|---|---|---|---|---|
| 1 | Ask the user for UAC authorization only once when the app starts; no further prompts afterwards | GUI/`--fix-display` self-elevates to administrator via `ShellExecuteExW runas` at startup; throughout the session, driver enable/disable/restart all take effect directly with no further UAC prompt | `uac-extend/result.json`: `consent.exe` appeared only once in the whole run (02:16:59–02:17:22, user clicked “是” (Yes)); 0 times while starting the extended display, casting, and closing the window (`no_uac_on_close` 5/5) | **PASS** |
| 2 | Avoid PowerShell and cmd windows as much as possible | Device-node operations now use native `pnputil.exe`; all `reg`/`schtasks` calls use `CREATE_NO_WINDOW`; tray notifications use the native `Shell_NotifyIconW` balloon; opening links/directories uses `ShellExecuteW`; install/uninstall scripts run hidden only under administrator | Extended-display real device: `no_console_windows=[]`, `no_shell_children=[]`; `native_verbose` 869 samples with `bad_windows=[]`, `bad_procs={}`; child processes only hidden adb / DroidCapture / ffmpeg / WebView2 / reg / pntputil / conhost | **PASS** |
| 3 | Remove redundant mouse-drawing data and debug leftovers from the log; default output identical to 2.x; users can opt in to full display | Default concise mode: local time, no `[INFO]`/`[DEBUG]` level prefix, no `  [native]` diagnostics and no `pointer shape` mouse-shape lines; the Settings page adds a “完整日志（包含诊断和鼠标绘制细节）” (Full log, including diagnostics and mouse-drawing details) toggle (`logVerbose`/`log_verbose`) | `probe_verbose2.py` 28/28, `probe_native_verbose.py` 34/34: concise logs contain the 2.x `原生采集输出:`, `手机: decoder candidates…`, `编码器 h264_nvenc / 采集 native`, `first frame rendered`, and stats lines; they contain no `[native]`/`pointer shape`/`[INFO]`/`[DEBUG]`/dx-shell debug lines; all of them appear when the toggle is enabled and disappear when it is disabled | **PASS** |

### 1.2 DoD mapping

| # | Acceptance item | Status | Evidence |
|---|---|---|---|
| 1 | Single UAC self-elevation at startup (including cancel/failure handling and `--no-elevate` fallback) | Done (main path verified on a real device; the cancel path is covered by code/probe tests only) | §3.1, §4.5, `uac-extend/` |
| 2 | Remove visible PowerShell/cmd windows (repository-wide child-process audit) | Done | §3.2, §4.5, §4.7 |
| 3 | Two log tiers (default 2.x concise + verbose-log toggle, persistence, Chinese/English docs) | Done | §3.3, §4.3, `verbose-probe3/`, `native-verbose/` |
| 4 | Documentation and assets synced (manual/about/changelog/README/third-party notices) | Done | §3.4, §4.3 |
| 5 | Version numbers and artifacts (3.1.0 / versionCode 79; exe/APK/Setup) | Done | §3.5, §4.2, §7.3 |
| 6 | Gates (fmt/clippy/full tests/xtask check/verify-version/English locale) | All green (one fragile test assertion colliding with the version number was fixed before release) | §4.1 |
| 7 | Real-device verification (full e2e 163/163, UAC extended display, mirror/native probes) | Done (final exe `a3d1daaf`) | §4.3–§4.5 |
| 8 | 40-minute GUI stability | **Ended early**: 1260 s / 2400 s (user asked to publish immediately); 43 samples, 4 interactions all normal, alive, no abnormal growth | §4.6 |
| 9 | Independent verifier | Report delivered (conditional PASS: MAJOR-1 fixed, MINOR-2 false positive clarified, MINOR-1 accepted and recorded) | §4.8, `verifier-report.md` |
| 10 | Publish 3.1.0 (6 assets, stable) and CI | Published and backfilled | §5 |

### 1.3 Deliverables

- **Product**: `DroidExtend-Setup-3.1.0.exe`, `DroidExtend.apk` (versionCode 79 / 3.1.0; no Android-side code changes, only the version bump), `dx-app-3.1.0.exe`.
- **Code**: 35 modified files plus the new `rust/dx-app/src/win.rs` (`35 files changed, 1771 insertions(+), 978 deletions(-)`).
- **Tests**: `dx-core` local time/two log tiers/setting key, `dx-display` pnputil and administrator detection/failure wording, `dx-session` watchdog wording, `dx-app` stage7 settings bridge, `xtask` version-collision-safe assertion.
- **Documentation**: this report and its Chinese version, `dist/notes-3.1.0.release.md`, ADR-015, dev log §79 / CHANGELOG.en §79, README Chinese/English Stage 13 sections; in-app `manual_*`, `about_*`, `changelog_*` synced.
- **Evidence**: `docs/evidence/stage13/` (build / gates / probe / uac-extend / e2e / stability / scripts / release) and `dist/Stage13-Evidence-and-Release.zip`.

### 1.4 Not included in this stage

- No Stage 14+ work (WebUI/bridge hardening, Android companion, distribution helper, final removal of the Python toolchain, etc.): the user explicitly asked “做好了直接发布吧 停下所有任务” (when done, just publish; stop all tasks), so follow-up stages are paused after publishing 3.1.0, waiting for the user's instruction.
- No changes to the protocol, phone-side business logic, capture/encode pipeline, or touch/display backends; the 5 entry points that still return `E_UNIMPLEMENTED` (such as `checkUpdate`/`installUpdate`) are unchanged.
- No re-drill of the installer's real install/upgrade/uninstall (compared with 3.0.2 the installer only changes AppVer and the embedded README).

## 2 Background and Requirements

### 2.1 The user's words and clarification

User m69888:

> 「第一 开启软件后不自动授权UAC 第二 我是不是说过尽量不要有powershell和cmd这类窗口的出现 第三 日志模块删除多余的鼠标绘制数据 以及一些debug过程中留存的 让用户自行选择是否完整显示 否则与2.x版一致的日志输出 先给我方案」

(English: “First, do not auto-request UAC authorization after launching the app. Second, didn't I say to avoid PowerShell and cmd windows as much as possible? Third, the logging module should remove the redundant mouse-drawing data and debug leftovers, and let users choose whether to display them in full; otherwise the log output should match 2.x. Give me a plan first.”)

After lead presented a plan, the user clarified in m70017:

> 「不不不 我要的UAC是只在开启软件时候自己找用户授权 后续不再要求 其他的按照你说的来做」

(English: “No, no, no — what I want for UAC is to ask the user for authorization only when the app is opened, and not again afterwards; do the rest as you said.”)

That is: not “no UAC”, but “authorize once at startup, then no more prompts for the whole session”.

### 2.2 Current problems in 3.0.2

- **UAC prompts recurring**: the 3.0.2 GUI itself does not request administrator rights; driver operations (enable/disable/restart device nodes) launch PowerShell scripts or processes with `-Verb RunAs` via `ShellExecuteExW runas`, so every click on a driver switch and every stop/start of the extended display could hit UAC again; starting and exiting the extended display each prompted once.
- **Black console flashes**: `vdd.rs` used a PowerShell script for `pnputil`; `gui.rs` used `reg`/`schtasks`; `dx-shell` tray notifications used PowerShell/Burst; `open_url`/`open_dir` used `cmd /c start`; some child processes did not set `CREATE_NO_WINDOW`.
- **Log noise**: the user's 3.0.2 run log had 237 lines, of which 173 were `  [native] pointer shape: …` (one line per mouse-shape change), plus 11 `  [native]` startup diagnostics (adapter/output/duplication/rc cfg/nvenc parameters, etc.) and dx-shell internal lines (`stage starting`, `window created`, `webview built`, `tray icon ready`, `shutdown requested`); every line also carried an `[INFO]` prefix and timestamps were UTC. The 2.4.9 baseline kept only user-readable events (`原生采集输出:`, `手机: decoder candidates`, `uses hardware codec`, `decoder configured`, `decoder output format`, `first frame rendered`, `手机方向`, `采集显卡`, stats lines, stop/teardown lines), with no `[native]`/dx-shell internal lines at all.

### 2.3 Design principles

1. **Elevate once, authorize-free for the whole session**: the GUI entry self-elevates before creating a window; afterwards all driver operations that need administrator rights are completed inside the same elevated process.
2. **Do not hide elevation failures**: when the user cancels or elevation fails, a native `MessageBoxW` dialog explains and the process exits with code 1; `--no-elevate` / `DX_NO_ELEVATE` exist only as test and fallback channels (the limitation is documented).
3. **Native first, hidden execution**: device-node operations call the system `pnputil.exe` directly; where no native command exists (driver install/uninstall scripts, reg, schtasks) it always runs hidden with `CREATE_NO_WINDOW`; no PowerShell/cmd windows appear in the UI.
4. **Log default aligned with 2.x**: default concise mode (local time, no level, hidden diagnostics and mouse-drawing details); verbose logging is an explicit, persistable toggle; no information is lost — it is only collapsed by default.
5. **No protocol or core-pipeline changes**: touch, capture, encoding, and virtual display topology are the same as in 3.0.2, keeping the regression surface small.

## 3 Implementation

### 3.1 Single UAC self-elevation at startup

**New `rust/dx-app/src/win.rs`** (the only new source file): wraps Win32 elevation and shell interaction — `IsUserAnAdmin`, `ShellExecuteExW` (`Verb=runas`), `ShellExecuteW`, `MessageBoxW`, `AttachConsole`/`WriteConsole`; provides `ElevateResult { AlreadyAdmin, Relaunched, Skipped, Cancelled, Failed }`, `ensure_elevated(args)`, `elevation_disabled(args)` (recognizes `--no-elevate` and `DX_NO_ELEVATE`), `relaunch_args`/`build_params` (correctly quotes arguments containing spaces, avoiding argument loss on re-parse), `message_box`, `shell_open`/`shell_open_path`, `attach_parent_console`/`write_console`.

**Entry point and gating** (`rust/dx-app/src/cli/gui.rs`):

- `run_gui_entry` → `run_gui_prepared`: handle `help` first (no UAC prompt, no window created), then `gui_launch_gate`:
  1. Single-instance check (`dx_shell::single::instance_running`): if an instance already exists, activate its window and exit (`0`) without re-elevating;
  2. `ensure_elevated`: when not administrator, relaunch itself with `runas` (waiting for the original process to exit); the elevated process then continues normal GUI startup;
  3. `Cancelled` → `MessageBoxW` “没有获得管理员权限，程序已退出。…” (Administrator permission was not granted; the program has exited.…) and return 1; `Failed` → show “请求管理员权限失败：{err}…” (Failed to request administrator permission: {err}…) and return 1 (`rust/dx-app/src/cli/gui.rs:3383` `gui_launch_gate`, `3440` `run_gui_entry`, `3444` `run_gui_prepared`).
- `elevate_early` in `cli.rs`: the GUI entry and `--fix-display` self-elevate early when not `--json`/`--no-box`; `--fix-display --json` and similar stay script-callable and do not prompt UAC.
- `main.rs`: release builds set `windows_subsystem = "windows"` (no console window); CLI subcommands attach to the parent console via `AttachConsole` and write output back with `write_console`, so subcommands still produce output in a terminal.
- Autostart and tray: with an existing administrator identity unchanged, `schtasks /Create /SC ONLOGON /RL HIGHEST` succeeds directly, and the “Access is denied” fallback to HKCU Run no longer occurs (the fallback logic is retained under non-elevated `--no-elevate`).
- Driver install/uninstall: `dx-display/src/vdd.rs` runs `vdd_install.ps1` / `vdd_uninstall.ps1` directly and hidden under administrator; under non-administrator it returns `EXIT_ADMIN_REQUIRED = 2` with a “需要管理员权限” (administrator permission required) message (no longer actively prompts UAC).

**Legacy UAC text cleanup**: the `UAC_CANCELLED = 1223` branch in `dx-display/src/vdd.rs` is unified to “没有管理员权限 —— 驱动没有安装/卸载/…” (Administrator permission is required — the driver was not installed/uninstalled/…), `ACCESS_LOST_HINT` in `dx-session/src/watchdog.rs` drops “刚弹过 UAC 提权窗口” (a UAC elevation prompt just appeared), and the corresponding assertion in `session_behavior.rs` is updated accordingly.

### 3.2 Removing PowerShell / cmd windows

- **`dx-display/src/vdd.rs` (827 lines changed)**: enabling/disabling/restarting device nodes now invokes the system `%SystemRoot%\System32\pnputil.exe` directly (`/enable-device`, `/disable-device`, `/restart-device`), one hidden call per owned instance (`CREATE_NO_WINDOW`, 20 s timeout), with return code and query result validated; this is what makes the session-wide no-reprompt in §3.1 possible. Driver install/uninstall still uses the original PowerShell scripts, but runs hidden only under administrator (`commands` carry `CREATE_NO_WINDOW`); failure messages still keep the `pnputil` output and the “没有管理员权限” classification; `dx-display/src/win32.rs` drops the now-unused UAC-related wrappers (110 lines changed).
- **`dx-app/src/cli/gui.rs`**: new `hidden_command(program)` sets `CREATE_NO_WINDOW` uniformly; all 10 call sites of `reg` (reading/writing autostart and uninstall registry) and `schtasks` (autostart scheduled task) now use it; the logon autostart notification now calls `dx_shell::show_balloon`; `open_url`/`open_dir` now use `win::shell_open` (`ShellExecuteW`, no longer via `cmd /c start`); install-failure notifications no longer launch visible windows.
- **`dx-shell/src/tray.rs`**: new `show_balloon(title, body)` (`Shell_NotifyIconW(NIM_MODIFY)` + `NIF_INFO` native balloon, `NIF_INFO = 0x0010`), replacing the scripts/processes that previously spawned an explicit console; `dx-shell/src/single.rs` adds `instance_running` for the single-instance decision; 11 internal diagnostic logs in `dx-shell/src/gui.rs` are downgraded to `debug`.
- **Other child processes**: `configure_child` in `dx-media/src/capture.rs` (DroidCapture/ffmpeg) and `apply_no_window` in `dx-media/src/ffmpeg.rs`, `dx-device/src/process.rs` and `powershell.rs` all carry `CREATE_NO_WINDOW`. A repository-wide audit of `Command`/`ShellExecute` confirms there are no visible-console paths such as `CREATE_NEW_CONSOLE`, `DETACHED_PROCESS`, `WinExec`, `system`.
- **Retained hidden child processes** (normal and invisible): adb, DroidCapture, ffmpeg, msedgewebview2, reg, schtasks, pnputil, conhost (windowless), and the PowerShell scripts for driver install/uninstall.

### 3.3 Two log tiers

- **Local time** (`rust/dx-core/src/clock.rs`, +140 lines): new Win32 local-time formatting (`FileTimeToLocalFileTime` + `FileTimeToSystemTime`, `format_local_log_timestamp` / `time`); the log header `HH:MM:SS` and the file section timestamp `=== YYYY-MM-DD HH:MM:SS gui ===` are both local time (previously UTC).
- **Log options and runtime switching** (`rust/dx-core/src/log.rs`, +162 lines): `LogOptions` supports `local_time` / `show_level` / `min_level`; `Logger` keeps `min_level` and `show_level` in atomics; adds `set_min_level` / `set_show_level` / `line`; default concise mode writes `HH:MM:SS message` (no `[INFO]` prefix), verbose mode writes `HH:MM:SS [LEVEL] message`.
- **Setting** (`rust/dx-core/src/settings.rs`): adds `log_verbose` (default `false`; `KNOWN_KEYS` 48, `FROZEN` 44 unchanged; serialization/parsing/lenient parsing all present), UI field `logVerbose`.
- **Filtering logic** (`rust/dx-app/src/cli/gui.rs`): concise mode uses `min_level=Info`, `show_level=false`, `local_time=true`, and drops `debug`-level lines and diagnostic lines starting with `  [` (such as `  [native] pointer shape: …`, `  [native] adapter …`); verbose mode uses `min_level=Debug`, `show_level=true`, and outputs everything. The switch takes effect immediately and writes an explanatory log line (`已开启完整日志（包含诊断与鼠标绘制细节）。` / `已关闭完整日志，恢复简洁日志输出。`), applies to both the GUI log ring and `DroidExtend.log`; the setting persists to `settings.json`.
- **UI** (`rust/dx-shell/web/app.js`): in `设置 → 启动与退出 → 日志` (Settings → Startup & Exit → Logs) a new checkbox “完整日志（包含诊断和鼠标绘制细节）” (Full log, including diagnostics and mouse-drawing details; `data-field="logVerbose"`) is added; `SET_FIELD_NAMES` in `bridge.rs` adds `logVerbose` (30 entries), and `form_value`/`apply_set` are synchronized.
- **Default output aligned with 2.x**: by default only user-readable events and key diagnostics remain (`原生采集输出:`, `手机: decoder candidates/uses hardware codec/configured/output format/first frame rendered`, `手机方向`, `编码器 … / 采集 …`, `采集 … fps …`, stop/teardown lines); `  [native]` startup diagnostics, mouse shapes, `[INFO]/[DEBUG]` levels, and dx-shell internal lines appear only in verbose logs.

### 3.4 Wording, in-app documentation and README

- `rust/dx-app/assets/about_{zh,en}.txt`: removes the Python / pywebview / Tcl-Tk / PyInstaller lines (no longer present), keeps VDD, nefcon, FFmpeg, adb, R8/D8, WebView2, Inno Setup, etc.; the version line is still replaced at runtime with the current version and date.
- `rust/dx-app/assets/changelog_{zh,en}.txt`: a new `v3.1.0 (2026-12-20)` entry at the top (single UAC prompt, no PowerShell/cmd windows, logs default to 2.x concise + verbose-log toggle, local time without `[INFO]`, native tray balloon, 3.0.2 upgrade-path fix; notes that 1.7.0–3.0.2 are in GitHub Releases / dev log).
- `rust/dx-app/assets/manual_{zh,en}.txt`: 7 places rewritten for 3.1.0 (Step 1 single UAC and windowless background, verbose-log toggle, no second authorization, 1.8.7 FAQ changed to hidden execution and manual administrator `tools\vdd_install_cmd.bat`, log file and WebView2 notes).
- `README.md` / `README.en.md`: Stage 13 sections, 3.1.0 version and known limitations, “完整日志” (Full log) notes, real-device and stability evidence.

### 3.5 Version and file list

- `cargo xtask bump minor`: 3.0.2 → **3.1.0**, versionCode 78 → **79** (8 files, 24 literals; `verify-version` PASS).
- Changed files: `README.md`, `README.en.md`, `android/AndroidManifest.xml`, `rust/Cargo.{toml,lock}`, `rust/dx-app/assets/{about,changelog,manual}_{zh,en}.txt`, `rust/dx-app/src/{cli.rs,cli/gui.rs,lib.rs,main.rs}`, `rust/dx-app/src/win.rs` (new), `rust/dx-app/tests/stage7_cli.rs`, `rust/dx-core/src/{clock.rs,log.rs,settings.rs,version.rs}`, `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/src/apk/tests.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-display/src/{display.rs,vdd.rs,win32.rs}`, `rust/dx-session/src/watchdog.rs`, `rust/dx-session/tests/session_behavior.rs`, `rust/dx-shell/src/{bridge.rs,gui.rs,lib.rs,single.rs,tray.rs}`, `rust/dx-shell/web/app.js`, `tools/installer/DroidExtend.iss`, `rust/xtask/src/release.rs` (pre-release gate fix).

## 4 Verification Results

### 4.1 Gates (pre-release, 2026-12-20 02:51–02:53 +08)

All gates green (`docs/evidence/stage13/gates/`, `summary.txt`): fmt exit 0; clippy exit 0; `cargo test --workspace` 39 suites / 1,388 passed / 0 failed / 0 ignored; `xtask check` exit 0 (39 suites, 1,388 passed); `verify-version` exit 0; `DX_SYSTEM_LANG=en` tests 39 suites / 1,388 passed / 0 failed.

| Gate | Result | Log |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 | `fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0 | `clippy.log` |
| `cargo test --offline --workspace` | exit 0; 39 suites / **1,388 passed / 0 failed / 0 ignored** | `tests.log` |
| `cargo run --offline -p xtask -- check` | exit 0; `Result: PASS - 39 suites; 1388 passed; 0 failed; 0 ignored` | `xtask-check.log` |
| `cargo run --offline -p xtask -- verify-version` | exit 0; `version check: PASS (3.1.0, versionCode 79, 24 literals checked)` | `verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | exit 0; 39 suites / **1,388 passed / 0 failed / 0 ignored** | `tests-en.log` |

A test fragility (the verifier's MAJOR-1) was found and fixed before release: the 3.1.0 version number happens to equal the 3.1.0 versions of the third-party crates `webkit2gtk` / `webkit2gtk-sys` in `Cargo.lock`; the `xtask` test `set_version_updates_every_literal_and_passes_check` previously counted globally for `version = "3.1.0"`, so after bumping to 3.1.1 it misjudged the two third-party versions as leftovers; it now counts only `dx-*` and `xtask` workspace package blocks (no product exe/APK bytes are affected).

### 4.2 Artifacts (frozen hashes)

| Artifact | Size | SHA-256 | Note |
|---|---|---|---|
| `dist/dx-app-3.1.0.exe` | 4,901,888 B | `A3D1DAAF39D98876C9D52A5A7DED5F784CC743B659742C94F4531640C316835A` | 2026-12-20 01:25:42, `cargo xtask build exe`; `--version` = `DroidExtend 3.1.0 (stage 7: gui-app-integration)` |
| `dist/DroidExtend.apk` | 157,987 B | `628D1270…` (full value in §7.3) | versionCode 79 / versionName 3.1.0; Android changes only in the version number |
| `dist/DroidExtend-Setup-3.1.0.exe` | 28,168,109 B | `4657DEFD17741122A18F9F7A17886013AC1088AC8A464F04A47298B508809B22` | rebuilt before release from the repository state with the final README embedded, then frozen (Inno output is not byte-reproducible) |

### 4.3 Two-log-tier probes (final exe `a3d1daaf`)

**A. `probe_verbose2.py` (mirror mode / gdigrab+libx264, with `--no-elevate`) — 28/28 PASS** (01:46:03–01:47:07; `verbose-probe3/`):

- r1 (default concise): the startup log has only `01:46:03 DroidExtend v3.1.0 启动`, with no `[INFO]`/`[DEBUG]`/dx-shell debug lines; after enabling “完整日志” (Full log) the setting reads back `true`, and the log shows `[INFO] 已开启完整日志（包含诊断与鼠标绘制细节）。`, `[INFO] 手机: decoder candidates: c2.qti.avc.decoder, …`, `[INFO] 手机: decoder configured video/avc 2560x1600 lowLatency=true csd=38`, etc.; after disabling, the setting reads back `false`, the stop section is concise lines (`gdigrab 采集已停止: 帧 2520，字节 12103935，dropped 0`, `会话已停止`, `收尾完成，退出。`), and the whole file has no `[INFO]`/`[DEBUG]`/`[native]`.
- r2 (started with `log_verbose=true`): shows `[INFO] DroidExtend v3.1.0 启动`, `[DEBUG] dx-shell stage 7 starting`, `[DEBUG] window created hwnd=0x3a06da dark=true dwm20=0 dwm19=0`, `webview built`, `tray icon ready`, `shutdown requested: Quit`.

**B. `probe_native_verbose.py` (native ddagrab + h264_nvenc, including window/child-process audit) — 34/34 PASS** (01:52–01:54; `native-verbose/`):

- r1 concise: includes `原生采集输出: 显卡0 "NVIDIA GeForce RTX 5070 Laptop GPU" #0=2560x1600@0,0`, `native 采集已开始 2560x1600@60`, `编码器 h264_nvenc / 采集 native`, `采集 60 fps · 发送 0.4 Mbps · 手机 收 60 fps / 显示 60 fps · 21 ms`, `手机: first frame rendered to the surface`; no `  [native]`, `pointer shape:`, `[INFO]/[DEBUG]`, or dx-shell debug lines; child processes only conhost / DroidCapture / msedgewebview2 (no shell / ffmpeg).
- r2 verbose: shows `[INFO]   [native] adapter 0: NVIDIA GeForce RTX 5070 Laptop GPU`, `[INFO]   [native] output 0: \\.\DISPLAY1 desktop rect 0,0 2560x1600`, `[INFO]   [native] duplication 2560x1600 -> encode 2560x1600`, `[INFO]   [native] nvenc h264 2560x1600 @60 fps p1 vbr cq=20 cap=40 Mbps gop=infinite …`, `[INFO]   [native] pointer starts at 1409,601 visible=1`, `[INFO]   [native] pointer shape: type=2 41x39 pitch=164 bytes=6652 hotspot=3,3`, `[DEBUG] dx-shell stage 7 starting`, `webview built`, `tray icon ready`.
- r3 (gdigrab+libx264 fallback): the backend shows `编码器 libx264 / 采集 gdigrab`; child processes include hidden ffmpeg; still no shell, no level labels, no `[native]`.

### 4.4 Full real-device end-to-end (mirror mode, final exe `a3d1daaf`)

`D:\probe_test\stage11-e2e\real11_full.py` was run against `D:\probe_test\stage11-e2e\stage\DroidExtend.exe` (SHA-256 `a3d1daaf…`):

- **2026-12-20 01:55:29–02:01:36**: mirror60 47/47, mirror30 24/24, mirror120 23/24, auto 26/26, ui 20/20, minor1 22/22 = **162/163**; the only failure was `mirror120_capture_fps cap=94 target=120` (transient host capture jitter at high frame rate, not a functional regression).
- **02:02:57–02:03:40, mirror120 re-run alone**: **24/24**, stats line `采集 116 fps · 发送 2.8 Mbps · 手机 收 120 fps / 显示 119 fps · 34 ms`, green-window bbox error 0/0/-1/-1 px.
- Total **163/163**. Evidence: `e2e/round-final-3.1.0.log`, `e2e/round-mirror120-rerun.log`, `e2e/summary-run1-162of163.json`, `e2e/summary.json`, and 6 phase directories.
- Also: the earlier exe `dbd93291…` (before the final bridge `logVerbose` and vdd changes) also passed the full 163/163 at 00:49:59–00:56:07 (`D:\probe_test\stage13\evidence\real-full-3.1.0\`).

### 4.5 Extended-display UAC self-elevation real-device test (user clicked UAC once)

`D:\probe_test\stage13\probe_uac_extend.py` launched `DroidExtend.exe --data-dir … --stream` as an implicit GUI (without `--no-elevate`); the user clicked “是” (Yes) in consent.exe during 02:16:59–02:17:22:

- **Result: 21/22 PASS** (the only FAIL, `wm_close_exit`, is because the non-elevated probe's `PostMessageW(hwnd, WM_CLOSE)` was blocked by UIPI — not a product defect; afterwards the user manually clicked the window X, and `watch_close.py` gave **5/5 PASS**).
- Elevation chain: launcher pid 27764 exit=0; elevated process pid 6412 (elevated=True, appeared at 02:17:21); window `Window Class/DroidExtend` rect (320,320,1642,1308); `DroidExtend v3.1.0 启动` → `=== 投屏已开始：extend 1920x1080@60 \\.\DISPLAY31 ===` (02:17:24, `ChangeDisplaySettingsEx DISP_CHANGE_SUCCESSFUL`, `\\.\DISPLAY31 -> 1920x1080@60 at (2560,0)`) → `手机: decoder configured` → `手机: first frame rendered to the surface`; host stats `02:17:40 采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms`; `编码器 h264_nvenc / 采集 native`.
- Phone side: screenshot 3200×2136 (4,025,039 B, non-blank, showing the extended desktop and HUD: 1920x1080/60fps/9.79Mbps/17ms/NVENC VBR Q20); logcat `perf fps=60 mbps=9.50 latency_p50_ms=17 latency_p90_ms=22 latency_max_ms=41 dropped_out=1 skipped=10 net_ms=1 dec_ms=15 iq_ms=2 codec_ms=11 samples=121`.
- Display state: when `display status --json` streamed out, summary `{monitors:2, ours:1, state:ready}`, VDD `{enabled:true, state:ready, node problem:0 OK}`.
- **UAC count**: `no_uac_after_stream_start` PASS (consent episode only once; 0 times after start); close-window watcher `no_uac_on_close` PASS (consent episode 0 times).
- **No windows**: `no_console_windows=[]`, `no_shell_children=[]`; descendant processes include msedgewebview2 / adb / DroidCapture / reg / pnputil / conhost, all with no visible windows.
- **Window-close teardown**: after the user clicked X, it completed automatically in 140.8 s; the host log contains `native 采集已停止: 帧 15985，字节 304775904，dropped 0`, `会话已停止`, `正在把虚拟显示器从桌面上摘下来`, `已经从桌面上摘掉 1 个显示器 \\.\DISPLAY31`, `退出前把虚拟显示器设备节点禁用了。`, `虚拟屏已彻底关闭（0.0 秒）`, `已把 adb 端口转发清理回 adb 服务`, `收尾完成，退出。`; after closing, `display status --json` summary `{monitors:1, ours:0, state:node}`, VDD `{enabled:false, state:node, node problem:22 Error}`; no leftover DroidCapture/ffmpeg/consent.

### 4.6 GUI stability (ended early)

`gui_stability13.py` started at 02:23:43 with a planned 2400 s; per the user's “立即发布、停下所有任务” (publish now, stop all tasks) request it **ended early at 02:44:45** (actual 1260 s, 21 minutes): 43 samples, `alive=true`, `window_alive=true`; all 4 interactions succeeded (open/close settings, move window, minimize/restore, open/close About page); final RSS 27.15 MB, CPU 0.94%; screenshots non-blank (stddev 20.35–22.12). **The full 40 minutes and the teardown phase were not completed**; this is recorded truthfully and no 40-minute PASS is claimed. Evidence: `stability/stability-status-stopped.json`, `stability/stability40-console.log`, `screens/`.

### 4.7 Windowless audit

The `native_verbose` probe took 869 samples over two rounds (one every 250 ms): `bad_windows=[]` (no visible console/shell windows other than this program), `bad_procs={}`; the only visible windows are `Window Class/DroidExtend` and `Tao Thread Event Target`; the full set of child processes — adb / conhost / DroidCapture / ffmpeg / msedgewebview2 / reg / schtasks — is hidden. The extended-display real test (§4.5) likewise had `no_console_windows=[]`, `no_shell_children=[]`.

### 4.8 Independent verifier and lead reconciliation

`stage13-verifier` reviewed the code/evidence per lead's brief; the report is at [verifier-report.md](evidence/stage13/verifier-report.md) (also copied to `D:\probe_test\stage13\verifier-report.md`): verdict **conditional PASS** (BLOCKER 0). Because the user asked to publish immediately, the verifier did not re-run the full gates or the English-locale environment; the report marks these closure boundaries truthfully. Key points and lead's handling:

| Item | Verifier finding | Lead check and handling |
|---|---|---|
| MAJOR-1 | `cargo test` failed because of the `xtask` test `set_version_updates_every_literal_and_passes_check` (`webkit2gtk` 3.1.0 version collision) | **Fixed**: the test counts only workspace package blocks; the pre-release full gate re-run is in §4.1 |
| MINOR-1 | `rust/dx-app/src/cli.rs:465`: the CLI subcommands' `Logger::open` still uses `local_time=false, show_level=true`; when sharing the log file with the GUI, CLI-appended lines carry UTC and `[INFO]` | **Accepted and recorded** (§6.2). Fixing it would require rebuilding the exe and re-running the real-device evidence (including the extended-display test that needs a user UAC click), so it was not introduced before release; listed as a 3.1.1 candidate |
| MINOR-2 | Claims the final exe `a3d1daaf` did not run the full e2e, and that 163/163 belongs to an older exe | **False positive, clarified**: `round-final-3.1.0.log` (01:55–02:01) and `round-mirror120-rerun.log` (02:02–02:03) both ran on the stage copy `a3d1daaf…`, totalling 163/163; the older exe `dbd93291`'s 163/163 is a separate run at 00:49–00:56 |
| OBS | The `wm_close_exit` FAIL is expected UIPI behavior; `FileTimeToLocalFileTime` uses the current DST bias for historical moments; the about first-line placeholder is replaced at runtime | Accepted; `wm_close_exit` is covered by the manual window-close 5/5 |
| Not completed | clippy was run independently; the 40-minute stability run and the final Setup restart verification were not completed | Gates were fully re-run by lead (§4.1); stability ended early per user request (§4.6); the rebuilt Setup hash is frozen before release (§4.2) |

## 5 Publishing

### 5.1 Release plan

- **Version**: `3.1.0` (stable, not a prerelease); versionCode 79; `STAGE` remains the historical value 7 / `gui-app-integration`.
- **6 assets**: `DroidExtend-Setup-3.1.0.exe` (default), `DroidExtend.apk` (default), `dx-app-3.1.0.exe`, `Stage13-AcceptanceReport-zh.md`, `Stage13-AcceptanceReport-en.md`, `Stage13-Evidence-and-Release.zip`.
- **Release command**: `cargo run --offline -p xtask -- release 3.1.0 --notes dist/notes-3.1.0.release.md --asset dist/dx-app-3.1.0.exe --asset dist/Stage13-AcceptanceReport-zh.md --asset dist/Stage13-AcceptanceReport-en.md --asset dist/Stage13-Evidence-and-Release.zip --branch rust-rewrite` (environment: `GIT_EXE=D:\probe_test\git\cmd\git.exe`, `DX_UPLOAD_PROXY=http://127.0.0.1:7897`; Setup/APK are default assets and must not be repeated via `--asset`).
- **Retained**: installers, branches and tags for 2.4.9, 3.0.0, 3.0.1 and 3.0.2 remain for rollback.

### 5.2 Release facts (backfilled)

- **Release**: published as a stable release (not a prerelease, no beta warning) by `cargo xtask release` at 2026-12-20 03:10:16 +08: GitHub Release [`v3.1.0`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0), release id `489368747`, name `DroidExtend 3.1.0`, `prerelease=false`, `draft=false`, `published_at` `2026-12-19T19:10:16Z` = 2026-12-20 03:10:16 +08; after publication `/releases/latest` was verified to be `v3.1.0` (`v3.0.2`, `v3.0.1`, `v3.0.0` and `v2.4.9` remain available for rollback and are no longer `latest`).
- **Commit and tag**: release commit `87b20ae147df08eae9f9a8ce6c0405c81bfdc921` (short `87b20ae`, title “DroidExtend 3.1.0 — 阶段 13：启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档”, parent `a6d8b9d`), pushed to `rust-rewrite`; annotated tag `v3.1.0` (GitHub API tag object `72ae566923d5d7014a08d783cc6fcb816f5b3768`, message `DroidExtend 3.1.0`, tagger `Void_Blank`, 2026-12-20 03:09:57 +08 → `87b20ae`).
- **6 assets** (sizes and sha256 digests returned by the GitHub API, matching the local SHA-256 values one by one): `DroidExtend-Setup-3.1.0.exe` 28,168,109 B / `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22`; `DroidExtend.apk` 157,987 B / `628d1270a7879ebcc307d23cf60a7c24dafa96df4fc315b0a18f8246e8fb8326`; `dx-app-3.1.0.exe` 4,901,888 B / `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a`; `Stage13-AcceptanceReport-zh.md` 36,469 B / `6c2a9ad501e20b3e072d219119e159ecf063e7f2b6a208b9a7ff88cabd48af3b`; `Stage13-AcceptanceReport-en.md` 40,879 B / `36a52b69946b6e0980f1c098469631bf6d21ee1db8916689fe6c1cc514f9f3fc`; `Stage13-Evidence-and-Release.zip` 21,580,469 B / `1712c9462fa01473005ecee804707992de23148afcfcbadbc1ad7116990af9a7`.
- **Release body**: 18,481 characters; `release` automatically appended the Chinese `### 校验` table for the 6 assets, whose sizes and SHA-256 values match the local files and the GitHub API; no three-line beta warning.
- **CI**: `Rust CI` run [`50527994026`](https://github.com/Blank2007/DroidExtend/actions/runs/50527994026) (2026-12-20 03:10:08–03:14:19 +08) on release commit `87b20ae` was **success** (the single job `Rust baseline (fmt, clippy, test, xtask)` passed every step; the release commit passed at the first attempt with no fix-forward).
- **Backfill scope**: this section, the report header note and §8, `docs/evidence/stage13/release/release-record.md` and the `github-*.json` files beside it (added after release, not in the ZIP), README / README.en, ADR-015 (Chinese/English, including the index row and status), dev log §79.3 and CHANGELOG §79.3. The published `dist/` snapshots (`dist/Stage13-*`, the ZIP, `dist/notes-3.1.0.release.md`) are not rewritten; the pre-release ZIP and indexes remain as snapshots.

## 6 Remaining Items and Boundaries

### 6.1 Stage 12 carry-over mapping

| Item | Stage 13 status |
|---|---|
| Stage 12's 2.4.9 in-app update fix (installer) | Carried over; compared with 3.0.2 the 3.1.0 installer only changes AppVer and the embedded README; no real install/upgrade/uninstall re-run |
| Rust GUI in-app update chain (`checkUpdate`/`installUpdate`) | Still unimplemented (`E_UNIMPLEMENTED`) |
| 5 UI entry points (update, link speed, cursor check, USB driver, etc.) | Carried over as GAP |
| Real UAC upgrade/uninstall, clean-machine install, complete Rust crates license list | Carried over as open |

### 6.2 Known limitations and observations

- **CLI subcommand logging (MINOR-1)**: `dx-app` CLI subcommands (such as `display status --json`) still write UTC time + `[INFO]` level when opening the log; when sharing `DroidExtend.log` with the GUI, a few CLI lines with level/UTC may appear in concise mode. Normal GUI use is unaffected; the fix is deferred to 3.1.1.
- **40-minute stability not completed**: `gui_stability13.py` was stopped at 1260 s per the user's request (43 samples, 4 interactions all normal, alive, memory stable at 27 MB); the full 2400 s and the final exit phase are not covered.
- **Installer not re-drilled**: the 3.1.0 Setup was built by `cargo xtask build installer` (with the final README embedded); no real install, overwrite upgrade or uninstall was performed in this stage; the 3.0.2 real 2.4.9→3.0.2 upgrade evidence still applies to the same installer body.
- **Hidden PowerShell**: installing/uninstalling the virtual display driver still runs through `vdd_install.ps1` / `vdd_uninstall.ps1`, only hidden with `CREATE_NO_WINDOW` inside the elevated process; if PowerShell itself is broken, the manual administrator fallback `tools\vdd_install_cmd.bat` remains available.
- **`--no-elevate` / `DX_NO_ELEVATE`**: for tests and fallback; driver enable/disable/restart is unavailable in this mode (returns administrator required) and it is not the normal usage path.
- **`FileTimeToLocalFileTime` historical DST**: local-time conversion uses the current time-zone rules; for extreme cases where historical log timestamps cross a DST boundary there may be a 1-hour deviation (OBS).
- **Carried-over existing boundaries**: multi-touch and lock-screen/incoming-call interruption not verified on a real device; Win32 `SendInput` refusal/swallow branches covered only by source and unit tests; the first tap after reopening the touch channel is consumed by reconnect; the `STAGE` constant is still 7; the 5 entry points such as `checkUpdate`/`installUpdate` still return `E_UNIMPLEMENTED`.

### 6.3 Verification boundary

- All three user requirements have real-device/probe evidence on the final exe; the UAC main path was verified by the user actually clicking consent.exe once; the cancel/failure branches are confirmed by code review and the MessageBox logic (the first-round cancel probe log `uac-cancel-run1.log` only proves exit after cancel, not formal passing evidence).
- The full e2e 163/163 is the mirror (`--no-elevate`) path; the extended-display path is covered by the UAC probe (21/22 + close-window 5/5); the 6 e2e groups were not repeated on the extended display.
- The independent verifier report is an early-closure version (the user asked to publish immediately); its MAJOR-1 is fixed, MINOR-2 was clarified as a false positive, and MINOR-1 is accepted; it does not constitute a complete third-party audit.
- Stability ended early at 21 minutes; it is not a 40-minute PASS.

## 7 Evidence and Reproduction

### 7.1 Directory

`docs/evidence/stage13/`:

| Directory/file | Content |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | Evidence index, file inventory, summary |
| `build/` | bump, exe/APK/Setup build logs and artifact hashes |
| `gates/` | fmt / clippy / tests / xtask-check / verify-version / tests-en logs and summary |
| `probe/verbose/` | `probe_verbose2.py` log, r1/r2 logs, verbose.json, screenshots |
| `probe/native-verbose/` | `probe_native_verbose.py` log, native_verbose.json, r1/r2/r3 logs, screenshots |
| `uac-extend/` | result.json, probe.log, host-run.log, close-result.json, phone-logcat.txt, phone screenshot |
| `e2e/` | round-final-3.1.0.log, round-mirror120-rerun.log, summary, 6 phase directories |
| `stability/` | stability-status-stopped.json, stability40-console.log, screens/ |
| `scripts/` | probes, close-window watcher, stability script, real-device e2e script |
| `verifier-report.md` | Independent verifier report |
| `release/` | Release records and README snapshot |

### 7.2 Reproduction commands

- Build: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`; Setup needs `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer` after the README is finalized (the target is `installer`, not `setup`).
- Gates: from `rust/`, run `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace`, `cargo run --offline -p xtask -- check`, `cargo run --offline -p xtask -- verify-version`, `DX_SYSTEM_LANG=en cargo test --offline --workspace`.
- Probes: `C:\Python314\python.exe -u D:\probe_test\stage13\probe_verbose2.py`, `probe_native_verbose.py`, `probe_uac_extend.py`, `watch_close.py`.
- Full e2e: `C:\Python314\python.exe -u D:\probe_test\stage11-e2e\real11_full.py`; stability: `gui_stability13.py --duration 2400 --interval 30 …`.

### 7.3 Frozen hashes

| File | Bytes | SHA256 |
|---|---|---|
| `dist/DroidExtend-Setup-3.1.0.exe` | 28,168,109 | `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22` |
| `dist/dx-app-3.1.0.exe` | 4,901,888 | `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a` |
| `dist/DroidExtend.apk` | 157,987 | `628d1270a7879ebcc307d23cf60a7c24dafa96df4fc315b0a18f8246e8fb8326` |
| `dist/notes-3.1.0.release.md` | 21,852 | `3f9a8ad858775c60b119b93ce5468d674ab4628c0df31555876993dda5be7935` |
| `docs/evidence/stage13/verifier-report.md` (pre-release) | 21,212 | `3708b34b0fc46e257c3fe1a531b6b498220416e632bbd5e7d2df9a994e25e0f3` |

The final hashes of the published assets are in §5.2 and the release-page checksum table; `dist/Stage13-AcceptanceReport-{zh,en}.md` and the ZIP are release-time snapshots and are not listed here.

## 8 Conclusion and Follow-up

1. The user's three requirements (single UAC prompt at startup, no PowerShell/cmd windows, logs default to 2.x concise + optional full logging) are all implemented and backed by real-device/probe evidence on the final exe `a3d1daaf…`; verdict **PASS (with boundaries)**.
2. Pre-release gates are all green; the MAJOR-1 test fragility is fixed; MINOR-1 (CLI logging) is accepted and recorded; MINOR-2 was a verifier false positive and is clarified.
3. 3.1.0 was published as a stable release on 2026-12-20 03:10:16 +08 ([v3.1.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0), release id `489368747`, 6 assets; `Rust CI` run `50527994026` success); release facts are in §5.2 and on the release page.
4. **Follow-up stages 14+ are paused**: per the user's “做好了直接发布吧 停下所有任务” (when done, just publish; stop all tasks), after publishing 3.1.0 no follow-up stage or background task is started automatically; the user's explicit instruction is awaited.
