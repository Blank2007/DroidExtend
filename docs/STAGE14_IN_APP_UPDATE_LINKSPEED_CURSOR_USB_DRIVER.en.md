> - Report date: 2026-12-20
> - Baseline: 3.1.0 (versionCode 79) → target version: 3.2.0 (versionCode 80; APP_DATE=2026-12-20)
> - Verdict: **conditional PASS** — the five missing UI features behind the user's 3.0.2 “检查更新” error and the requirement that “all historic features work like 2.x” (`checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`) are all implemented with behaviour and logs aligned to the old 2.4.9 Python build; on the final exe the GUI automation probe passed 19/19, the link-speed probe 8/8, the full mirror e2e 163/163, the real update chain 3.0.9→3.1.0 measured 27/28 (the only failure being an expected lack of auto-check logging in the old target build), and the final gates 39 suites / 1458 passed / 0 failed / 4 ignored; the independent verifier verdict is “conditional PASS” (BLOCKER 0; non-blocking items in §4.6); 3.2.0 was released on 2026-12-20 16:57:16 +08 (release id `489853263`).
> - Chinese version: [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)
> - Verification report: [docs/evidence/stage14/verifier-report.md](evidence/stage14/verifier-report.md)
> - Evidence index: [docs/evidence/stage14/EVIDENCE-INDEX.md](evidence/stage14/EVIDENCE-INDEX.md); archive `dist/Stage14-Evidence-and-Release.zip` (17,518,041 B, SHA-256 `f20a2397…76a4d`; release facts in §5.2)
> - Note: release facts are in §5.2 (backfilled after publication); `dist/Stage14-AcceptanceReport-{zh,en}.md` and the ZIP are release-time snapshots and are not rewritten after publication (this docs copy backfills §5.2 and post-release facts).

## 1 Verdict and Scope

### 1.1 Overall verdict

3.2.0 fills in the five UI entry points that still returned `E_UNIMPLEMENTED` in the Rust host during 3.0–3.1, so the `act checkUpdate 未实现: 操作 checkUpdate 在当前 Rust 宿主中尚未实现` (act checkUpdate not implemented: operation checkUpdate is not yet implemented in the current Rust host) error seen in 3.0.2 is gone, and link speed, cursor check and USB driver installation work as in 2.4.9:

| # | User requirement | Implementation | Real-device/probe evidence | Verdict |
|---|---|---|---|---|
| 1 | “检查更新” (Check for updates) no longer reports “not implemented”; it queries GitHub and installs the new version | Complete `rust/dx-update` + GUI wiring: manual/automatic checks, version comparison, Setup download and verification, hidden install-script hand-off, quit and relaunch | `probe_ui_actions_final.py` 19/19: automatic query about 3 s after start-up (`正在向 GitHub 查询最新版本…` → `已是最新版本 v3.2.0。`) and manual-check logs; stage7 tests `check_update_starts_and_reports_a_result`, `install_update_refuses_without_a_checked_update`, etc.; real update chain 3.0.9 test build → 3.1.0 measured 27/28 (the only failure being the expected lack of auto-check logging in the old 3.1.0 build, see §4.4) | **PASS** (chain details in §4.4) |
| 2 | “测一下数据线速度” (Test the USB cable speed) works like 2.x | `linkspeed`: adb reverse + phone `toybox nc` reporting received bytes, about 6 s, prints MB/s, Mbps and the suggested bitrate cap, downgrades automatically | `probe_linkspeed_final.py` 8/8 (`链路实测: 63.18 MB/s = 505.4 Mbps（手机收到 256.0 MB / 4.1s）`, `链路 505.4 Mbps（USB 3.x 级别）→ 建议码率上限不超过 379 Mbps`, automatic downgrade saved as 379, reverse cleaned); `probe_ui_actions_final.py` measured 93.24 MB/s = 745.9 Mbps → 559 Mbps | **PASS** |
| 3 | “光标绘制检测” (Cursor rendering test) works like 2.x | `cursorCheck`: reads the 15 system cursors, decides KEEP/FIXED/DROP with the legacy algorithm, writes a zip report and opens the folder | `probe_ui_actions_final.py`: `cursor_zip_valid=true`, 15 cursors / 47 entries / 45 shapes / `report.txt` 1530 B / includes `log.txt`; `cursor_check_writes_a_report_zip` | **PASS** |
| 4 | “安装 USB 驱动” (Install USB driver) works like 2.x | `installUsbDriver`: runs hidden `pnputil /add-driver <inf> /install` when the bundled driver exists; the repo ships none (licensing), so it logs the official download URL and MTP advice and opens the link | `probe_ui_actions_final.py`: `usb_driver_missing_log`, `usb_driver_advice`, `usb_driver_url_in_log`, `usb_driver_window_opened`, `usb_driver_window_closed` all pass; `install_usb_driver_explains_missing_bundled_driver`; the pnputil branch is covered by unit tests | **PASS** (not bundled; download-advice path) |
| 5 | All historic features work like 2.x | The five acts are real implementations instead of `E_UNIMPLEMENTED`; `dx-shell` gains `wants_quit` so the update quit follows the normal shutdown path | stage7_cli 27 tests; GUI probe 19/19 (including `graceful_quit` and `clean_shutdown_log`) | **PASS** |

### 1.2 DoD mapping

| # | Acceptance item | Status | Evidence |
|---|---|---|---|
| 1 | Five GUI acts filled in (`checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`) | Done | §3.1–§3.5, `stage7_cli.rs`, `probe/ui-actions/` |
| 2 | Complete `dx-update`: WinHTTP, manual redirects + host allowlist, SHA-256/size/MZ verification, `.part` atomic write, 256 KiB progress, cancel, 200 MiB cap, `update_dir`, `run_installer` | Done | §3.1, 48 `dx-update` unit tests (4 `#[ignore]` live network/registry tests) |
| 3 | Proxy order: environment variables > IE system proxy > direct (no PAC) | Done | §3.1, `http.rs` unit tests, `gates/upd-ie-live.log` |
| 4 | Update quit skips disabling the VDD node while keeping `release_display` and adb cleanup | Done | §3.6, `gui.rs` shutdown branch, `wants_quit` |
| 5 | Automatic check (about 3 s after start-up, `check_updates`, terms accepted, `check_prerelease`, tray notification, dialog only when not streaming and not yet offered) | Done | §3.2, `probe/ui-actions/`, `gui.rs` unit tests |
| 6 | Install state machine `idle/downloading/installing/quitting/error` wired to the `app.js` UI; missing installer opens the download page | Done | §3.2, `stage7_cli.rs`, `rust/dx-shell/web/app.js` |
| 7 | `linkspeed`: about 6 s, `adb reverse tcp:27199`, `toybox nc … \| wc -c`, 64 KiB `0x5a` for 6 s or 256 MiB, two log lines, `cap=max(2,floor(mbps*0.75))` lowered and saved automatically, streaming warning | Done | §3.3, `probe/linkspeed/` 8/8, `probe/ui-actions/`, 24 `tools.rs` unit tests |
| 8 | `cursorCheck`: 15 system cursors, KEEP/FIXED/DROP, `<data_dir>/diagnostics/cursor-report-*.zip`, opens the folder | Done | §3.4, `probe/ui-actions/`, `tools.rs` unit tests |
| 9 | `installUsbDriver`: hidden pnputil when bundled; otherwise official URL + MTP tip and opens the link | Done (real device covers the not-bundled branch; pnputil branch covered by unit tests) | §3.5, `probe/ui-actions/`, `tools.rs` unit tests |
| 10 | `dx-shell` `HostBackend::wants_quit` + 50 ms wake-tick check → `begin_shutdown(Quit)` | Done | §3.6, `bridge.rs`, `rust/dx-shell/src/gui.rs` |
| 11 | Version and artifacts: 3.2.0 / versionCode 80 / `APP_DATE=2026-12-20`; exe, APK, Setup | Done (exe, APK and Setup all frozen; see §4.2, §7.3) | §3.7, §4.2, §7.3 |
| 12 | Documentation and assets synced: changelog/manual, notes, ADR-016, devlog/CHANGELOG §80, this report in Chinese and English | Done (in-app changelog/manual, this report, notes, ADR-016, devlog/CHANGELOG §80 all updated; release facts and backfill in §5.2) | §3.7, §5.1, §7.1 |
| 13 | Gates (fmt / clippy / full tests / xtask check / verify-version / English locale) | Done: fmt / clippy / tests (39 suites / 1458 passed / 0 failed / 4 ignored) / verify-version / English locale all green; `xtask check` not re-run in the final round (first-round failure was an xtask TMP-isolation environment limit, see §4.1) | §4.1 |
| 14 | Full real-device mirror e2e (163/163) | Done: 163/163 (final exe, 15:49–15:55) | §4.3 |
| 15 | Real update chain (download → verify → quit → silent install → relaunch) | Done (bounded): 3.0.9 test build → published 3.1.0 measured 27/28, the only FAIL being an expected N/A; two post-release 3.0.9→3.2.0 attempts verified discovery, download, verification, hand-off, Setup launch and the UAC prompt, but UAC was not confirmed in time, Setup exited with code 2 and the silent install did not complete (see §4.4, §5.2) | §4.4, §5.2 |
| 16 | GUI stability | 40-minute run not repeated (shorter testing at the user's request; the Stage 13 21-minute early-stop record stands, see §4.5) | §4.5 |
| 17 | Independent verifier review | Conditional PASS (BLOCKER 0; ENV-1, MINOR-1 and MINOR-2 non-blocking, see §4.6) | §4.6 |
| 18 | Publish 3.2.0 (6 assets, stable) and CI | Done: released 2026-12-20 16:57:16 +08 (release id `489853263`, 6 assets, `latest=v3.2.0`); CI run `50604604707` on the release commit failed on a system-cursor-bitmap assertion, test-only fix `4819fd4` turned run `50606353692` green (tag/assets unchanged, see §5.2) | §5.2 |

### 1.3 Deliverables

- **Product**: `dist/dx-app-3.2.0.exe` (5,450,240 B), `dist/DroidExtend.apk` (157,987 B, versionCode 80 / 3.2.0; Android side only the version number changed), `dist/DroidExtend-Setup-3.2.0.exe` (28,322,162 B, SHA256 `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4`).
- **Code**: 17 tracked files changed (`17 files changed, 1885 insertions(+), 74 deletions(-)`), new `rust/dx-app/src/cli/tools.rs` (2,410 lines), `rust/dx-update/src/http.rs` (695 lines), `rust/dx-update/src/install.rs` (441 lines), `rust/dx-update/src/tests.rs` (1,298 lines); `rust/dx-update/src/lib.rs` now 1,208 lines, `rust/dx-app/src/cli/gui.rs` +485 lines.
- **Tests**: `dx-update` 48 (`http.rs` 7, `install.rs` 7, `tests.rs` 34; 4 of them `#[ignore]` live network/registry tests), `dx-app` `cli/tools.rs` 24, `cli/gui.rs` 14, `tests/stage7_cli.rs` 27.
- **Documentation**: this report in Chinese and English, `dist/notes-3.2.0.release.md` (22,712 B, SHA256 `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d`), ADR-016, devlog and CHANGELOG §80, in-app changelog and manual (Chinese and English).
- **Evidence**: `docs/evidence/stage14/` (index in §7.1) and `dist/Stage14-Evidence-and-Release.zip` (17,518,041 B, SHA-256 `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d`).

### 1.4 Not included in this stage

- Code-signature verification and update receipts (ADR-008 remains follow-up work).
- PAC / auto-config script proxies (only the static IE proxy and proxy environment variables are supported).
- Bundling the USB driver (licensing).
- Historic 2.x feature gaps outside the five entry points (this stage only fills the five `E_UNIMPLEMENTED` acts).
- In-app updates inside 3.0.2 / 3.1.0 installations themselves (see §6.2).
- Unifying CLI subcommand logging left over from stage 13 (not touched here; still a 3.1.1 candidate, see §6.1).

## 2 Background and Requirements

### 2.1 The user's words and requirements

- User report: in 3.0.2, clicking “检查更新” (Check for updates) showed `act checkUpdate 未实现: 操作 checkUpdate 在当前 Rust 宿主中尚未实现` (act checkUpdate not implemented: operation checkUpdate is not yet implemented in the current Rust host).
- User requirement: all historic features must be available in full, just like 2.x.

### 2.2 Current problems in 3.1.0 and root cause

- The stage 7 Rust host `rust/dx-app/src/cli/gui.rs` only implemented some `ActName` variants; the rest fell through to `E_UNIMPLEMENTED`: 3.0 / 3.1 had five unimplemented GUI acts — `checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`.
- `rust/dx-update` was only a scaffold since the stage 1 workspace (constants and placeholder structs), with no network, download or installer hand-off code; the legacy Python update logic (`host/update.py`, 2.4.9 source under `D:\probe_test\stage14\oldhost\`) had not been ported.
- Link speed, cursor check and USB driver installation lived in `host_linkspeed.py`, `host_cursor_learn.py` and `host_adb.py::install_usb_driver`; stage 7 did not port them to Rust. The frontend `rust/dx-shell/web/app.js` already had the buttons, the `upd`/`updMsg` poll and the update dialog — only the host backend was missing.
- Stage 12 had already fixed the 2.4.9 in-app update failure (`/DIR=D:\` quoting, see the [stage 12 report (Chinese)](阶段12-修复2.4.9应用内更新失败与3.0.2.md)); 3.2.0 keeps the same silent-installer hand-off model and fills in the whole update chain in Rust.

### 2.3 Design principles

- Behaviour and wording match the 2.4.9 legacy Python version (log lines, error messages, thresholds, state machine, `apply_update.ps1` quoting and encoding rules).
- Security first: only GitHub-official hosts and the SHA-256 / size published on the release page are trusted; a missing checksum refuses the download; redirects are checked hop by hop; `.part` is written and renamed atomically only after every check passes; 200 MiB cap.
- Fully hidden, no windows: WinHTTP, `CREATE_NO_WINDOW`, hidden PowerShell script (the stage 13 window constraint does not regress).
- Existing quit semantics preserved: the update quit keeps `release_display` and adb cleanup, and only skips disabling the VDD node (so the driver is still available when the new version starts).

## 3 Implementation

### 3.1 `dx-update`: from scaffold to a complete update library

- `rust/dx-update/src/lib.rs` (1,208 lines): version comparison (`ver_key`/`newer`/`is_pre` match the legacy `ver_key`; a stable release sorts above the prerelease with the same numbers); `check`/`check_release` request `releases/latest` or `releases?per_page=20` (with pre-releases), pick `DroidExtend-Setup-*.exe` from `assets`, and take SHA-256 from the API `digest` or the release-body checksum table; `check` returns `CheckResult{ok, newer, update, error}` and `update.to_json()` feeds the front-end dialog (latest/pre/notes/url/setup).
- Download (`download`): requires a 64-hex checksum; the asset and every redirect hop are restricted to `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`, `github-releases.githubusercontent.com` (API only `api.github.com`); follows up to 10 redirects manually; streams 256 KiB chunks into `.part` while hashing SHA-256; progress callback; cancel callback (GUI passes `closing`); 200 MiB cap; verifies size, SHA-256 and the leading `MZ` bytes (PE magic), then `rename`s to the destination; any failure removes `.part`.
- HTTP (`rust/dx-update/src/http.rs`, 695 lines): WinHTTP FFI client (https only; 8 s check timeout, 30 s download step timeout); WinHTTP automatic redirects are disabled so every hop is checked; proxy order: `HTTPS_PROXY`/`HTTP_PROXY` environment variables > IE system proxy (static `ProxyServer` from `WinHttpGetIEProxyConfigForCurrentUser`, protocol lists prefer `https=` then `http=`, socks-only falls back to direct) > direct; PAC and auto-detect are deliberately ignored (§6.2).
- Update folder (`update_dir`): `settings.update_dir` is used when non-empty and creatable/writable (`.de-write-test` probe), expanding `~` and `%VAR%`/`$VAR`; otherwise it falls back to `<data_dir>/updates`.
- Installer hand-off (`rust/dx-update/src/install.rs`, 441 lines): `run_installer` writes `apply_update.ps1` (UTF-8 BOM + CRLF, which PowerShell 5.1 needs to read Chinese paths) and launches it hidden with `-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden`, `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP` (plus `CREATE_BREAKAWAY_FROM_JOB` when allowed, retried without it when a job rejects it); the script waits for the current PID to exit (every 250 ms, ≤180 s), runs `Start-Process -Wait` with `/SILENT /NORESTART /DIR=<install_dir>`, restarts the new exe, deletes the installer and itself, and logs everything to `apply_update.log`; when PowerShell is unavailable it returns the same Chinese hint as the legacy version.

### 3.2 GUI wiring (`rust/dx-app/src/cli/gui.rs`)

- Act dispatch: `CheckUpdate → start_check_update(true)`, `InstallUpdate → start_install_update()`, `Linkspeed/CursorCheck/InstallUsbDriver → spawn_worker(tools::task_*)`; the five acts no longer return `E_UNIMPLEMENTED`.
- Automatic check: `maybe_auto_check_update` runs once about 3 s after background start-up (never headless); skipped when `settings.check_updates` is off or the terms are not accepted; `check_prerelease` decides whether betas are included; a tray notification is sent when `notify && notify_update`; `pump_auto_update` shows the dialog only when not streaming and `settings.update_offered` has not recorded that version, and persists it. Manual checks report through `updMsg` (`latest`/`error`); `app.js` toasts when `updMsg.at` changes.
- Check thread: `task_check_update` calls `dx_update::check` and logs `正在向 GitHub 查询最新版本…` (querying GitHub for the latest version…), `已是最新版本 v3.2.0。` (already on the latest version v3.2.0), `发现新版本 v…` (found a new version) or `检查更新失败：…` (update check failed); a manual failure message includes the releases page link.
- Install state machine: `upd = {state: idle|downloading|installing|quitting|error, done, total, error}` maps onto `app.js` `updProgress`/`offerUpdate`; progress refreshes by byte count while downloading; on success it sets `quit_for_update = true` and `quitting` so the shell quits; failures set `error` and keep “重试” (Retry); refused `installUpdate` paths (nothing checked, busy, no installer) return `false` and log; a missing installer opens the release page.
- Bitrate cap: `task_linkspeed` only reports `suggested_cap`; the GUI thread `pump_bitrate_cap` lowers and saves `settings.bitrate_mbps` when it exceeds the cap and logs `当前码率上限高于链路可承载，已自动下调到 N Mbps` (current bitrate cap exceeds what the link carries; lowered automatically to N Mbps) — saving and logging happen once, on the GUI thread.
- The snapshot gains `upd` and `updMsg`; setting keys `checkUpdates`/`checkPrerelease`/`notify.update` stay compatible with old settings files; `rust/dx-shell/web/app.js` is unchanged (the old UI and state fields are reused).

### 3.3 `linkspeed` (`rust/dx-app/src/cli/tools.rs`)

- Flow: probe toybox nc on the phone with `toybox nc --help` → `adb reverse tcp:27199 tcp:27199` → the host listens on `127.0.0.1:27199` with a native Winsock socket (`WSAStartup` first, otherwise `socket()` fails with 10093) → starts the hidden `adb shell "toybox nc 127.0.0.1 27199 | wc -c"` → writes 64 KiB `0x5a` chunks for 6 s or 256 MiB (`TCP_NODELAY`, 4 MiB send buffer) → shuts down the write side → reads the phone's byte count from adb stdout (`DRAIN_LIMIT` 60 s) → removes the reverse mapping.
- Calculation and verdict: `mb_per_s = bytes / 1 MiB / elapsed`, `mbps = bytes * 8 / 1 MiB / elapsed`; thresholds: <15 Mbps “USB 1.1 full-speed cable”, <60 “USB 1.1/2.0 full speed (low…)”, <400 “USB 2.0 high speed”, ≥400 “USB 3.x class”; suggested cap `max(2, floor(mbps * 0.75))`.
- Logs: on success two lines `链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）` and `链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps`; on failure `链路测速失败: …` / `测速失败: 发出 … MB，手机未回报接收量`; while streaming it first warns `投屏正在进行，测速结果会偏低，建议先停止投屏再测。`; with no device `没有可用的安卓设备，先插好数据线`.
- Fix record: the native Winsock path must call `WSAStartup(0x0202)` first (`Once` initialisation), otherwise `socket()` fails (os error 10093); the `wc -c` output is read from adb stdout, not from the socket (the legacy Python used `proc.communicate()`; reading the socket always came up empty).

### 3.4 `cursorCheck` (`rust/dx-app/src/cli/tools.rs`)

- Reads 15 system cursors (`arrow`, `ibeam`, `hand`, `wait`, `appstarting`, `cross`, `move`, `size_ns`, `size_we`, `size_nwse`, `size_nesw`, `no`, `help`, `pen`, `location`) via `LoadCursorW`/`GetIconInfo`/`GetDIBits`/`GetBitmapBits`, obtaining 32-bit BGRA and the hotspot.
- Verdict: the 2.4.9 algorithm (`host_cursor_learn.py`) `cursor_analyse`: background tolerance 32, slab area ratio 0.45, fill ratio 0.85, opaque threshold 200, clear threshold 8, giving `KEEP` (ordinary cursor), `FIXED` (backdrop removed, glyph only) or `DROP` (nothing left after removal; not drawn).
- Report: `<data_dir>/diagnostics/cursor-report-YYYYMMDD-HHMMSS.zip`, built by an in-crate stored zip writer (CRC32 + DOS time): three files per cursor (`shapes/{kind}-{w}x{h}.bgra`, `-raw.bmp`, `-fixed.bmp`, 45 shape files in total), `report.txt` (CRLF; version, system info, `streaming`, per-cursor verdict and reading notes), `profile.json` when `cursor-profile.json` exists, and `log.txt` with the last 400 log lines; `task_cursor_check` emits the legacy log lines and opens the report folder (not headless).
- Measured: 15 cursors / 47 entries / 45 shapes / `report.txt` 1530 B / includes `log.txt`, zip validated.

### 3.5 `installUsbDriver` (`rust/dx-app/src/cli/tools.rs`)

- Bundled path `<root>/tools/usb_driver/android_winusb.inf`: when present, runs `%SystemRoot%\System32\pnputil.exe /add-driver <inf> /install` hidden (120 s timeout; exit code 0 or 3010 counts as success).
- This repository does not bundle the driver (licensing): it logs `本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：https://developer.android.com/studio/run/win-usb` (this build does not bundle the USB driver (licensing); download and install it from here) and then `  先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，Windows 多半会自己把驱动装上。` (try this first: pull down the phone's notification shade and change “USB 用途” (USB usage) to “传输文件 / MTP” (File transfer / MTP); Windows will usually install the driver itself), and opens the official page when not headless. The English UI gets the corresponding English wording.
- No UAC elevation attempt (since stage 13 the process already runs as administrator).

### 3.6 `dx-shell` quit and update hand-off

- `HostBackend` gains the default method `wants_quit(&mut self) -> bool` (`rust/dx-shell/src/bridge.rs`); the `dx-app` implementation returns `quit_for_update`.
- On its 50 ms wake tick (`WAKE_INTERVAL_MS = 50`), `dx-shell` checks `wants_quit()` in `poll_channels`; when true it calls `close.on_quit_chosen()` and `begin_shutdown(ShutdownReason::Quit)` without a close confirmation or tray prompt.
- `shutdown(Quit)`: stops the stream, `release_display` detaches the virtual display, clears adb reverse mappings and the adb server, clears the selfheal marker, saves settings and logs `收尾完成，退出。` (cleanup done, exiting); when `quit_for_update` is true it skips the “disable the VDD node before exit” branch so the driver is still available when the new version starts.

### 3.7 Version, assets and documentation

- Version: `rust/Cargo.toml` 3.2.0, `Cargo.lock`, `dx-core` contract tests, `AndroidManifest.xml` versionCode 80 / versionName 3.2.0, `DroidExtend.iss` AppVer 3.2.0 (`verify-version` 24 literals PASS); `APP_DATE=2026-12-20`.
- In-app changelog (`changelog_zh.txt` / `changelog_en.txt`) gains the v3.2.0 section; the manual (`manual_zh.txt` / `manual_en.txt`) adds the update dialog and “下载并安装” (Download and install) explanation.
- Stage documents: this report in Chinese and English, `dist/notes-3.2.0.release.md`, ADR-016, devlog and CHANGELOG §80.

## 4 Verification Results

### 4.1 Gates

| Check | First round (2026-12-20 14:50–14:51 +08) | Final round (2026-12-20 15:47–15:48 +08) | Log |
|---|---|---|---|
| `cargo fmt --all -- --check` | `exit=1` (4 formatting diffs in the `rust/dx-update/src/install.rs` test module; fixed with `cargo fmt --all`) | `exit=0` | `gates-final/fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | `exit=0`, no warnings | `exit=0`, no warnings | `gates-final/clippy.log` |
| `cargo test --offline --workspace` | `exit=0`; 39 suites / 1458 passed / 0 failed / 4 ignored | `exit=0`; 39 suites / 1458 passed / 0 failed / 4 ignored | `gates-final/tests.log` |
| `cargo run --offline -p xtask -- check` | `exit=101`; 39 suites / 1457 passed / 1 failed / 4 ignored (the `dx-update` test `run_installer_waits_for_pid…` hangs and times out inside the xtask TMP-isolation directory `rust\target\xtask-tmp`, which inherits the Low integrity level where PowerShell `Start-Process -Wait` misbehaves; it passes in 1.4 s under the normal `%TEMP%`, so this is an environment limit, not a product defect — verifier ENV-1) | Not re-run in the final round (same reason; the same test passes in normal environments and in `cargo test --workspace`) | `gates/xtask-check.log` |
| `cargo run --offline -p xtask -- verify-version` | `exit=0`: `version check: PASS (3.2.0, versionCode 80, 24 literals checked)` | `exit=0` (same) | `gates-final/verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | `exit=0`; 39 suites / 1458 passed / 0 failed / 4 ignored | `exit=0`; 39 suites / 1458 passed / 0 failed / 4 ignored (re-run at 16:32; separate `DX_SYSTEM_LANG=en` stage7_cli 27 passed) | `gates-final/tests-en.log` |

How they were run: first round `D:\probe_test\stage14\run_gates.py` (14:50–14:51, summary `gates/summary.txt`); final round `D:\probe_test\stage14\run_gates_final.py` (15:47–15:48, summary `gates-final/summary.txt`; the duplicate `xtask check` and full English run were dropped to shorten verification, and the full English run was added back at 16:32). Against 3.1.0's 1388 passed the net increase is 70 tests (dx-update 48 new, `cli/tools.rs` 24 new, minus the 2 removed stage7 `E_UNIMPLEMENTED` assertion tests: 1388 + 72 − 2 = 1458). The 4 ignored tests are live tests: `live_read_ie_proxy_config_probe` (reads the local registry proxy setting), `live_check_reaches_github`, `live_check_prerelease_lists_releases` and `live_download_verifies_latest_setup` (downloads the latest Setup over the network).

### 4.2 Artifacts (frozen hashes)

| Artifact | Size | SHA-256 | Note |
|---|---|---|---|
| `dist/dx-app-3.2.0.exe` | 5,450,240 B | `D8B829F3B6CC9D04B792749FE925CCCCB63D947ECA0037D23FCDAF0A13B002FB` | Rebuilt 2026-12-20 15:32:25 (after the fmt fix; two builds give the same hash); carries the 3.2.0 changelog and manual updates (+548,352 B over 3.1.0's 4,901,888 B) |
| `dist/DroidExtend.apk` | 157,987 B | `37064405F83AD24059123363F6B09F6969DE5FB9CD904CE514D164EC344FAB96` | 2026-12-20 14:33:20; versionCode 80 / versionName 3.2.0, only the version number changed on Android |
| `dist/DroidExtend-Setup-3.2.0.exe` | 28,322,162 B | `74F1C6D5AF2CA6CC2B61247BDE5E62C840C4CB9A768A5D74256225C643655FF4` | Built 2026-12-20 (Inno Setup 6, embeds the finalised README and assets), frozen before publication |
| `dist/notes-3.2.0.release.md` | 22,712 B | `2486B811E985566705424717CBF1839E7EC5CC852F07678881018AD255A60B6D` | Release body (Chinese and English merged; checksum table appended by `release`) |
| `dist/Stage14-AcceptanceReport-zh.md` / `-en.md` | — | see §5.2 backfill | Release snapshots of this report |
| `dist/Stage14-Evidence-and-Release.zip` | — | see §5.2 backfill | Evidence archive |

The hashes of the release-snapshot reports, the ZIP and `verifier-report.md` are backfilled into §5.2 after publication (to avoid self-reference) and are deliberately not listed in this table.

### 4.3 Real device / probes

**A. `probe_ui_actions_final.py` — 19/19 PASS** (15:59:21–15:59:57; `probe/ui-actions/`; run on the final exe `d8b829f3…`):

- All 19 checks pass: `adb_up`, `window_appeared`, `auto_check_logged`, `auto_check_queried_github`, `manual_check_logged`, `manual_check_query_line`, `cursor_log_start`, `cursor_log_done`, `cursor_zip_exists`, `cursor_zip_valid`, `usb_driver_missing_log`, `usb_driver_advice`, `usb_driver_url_in_log`, `usb_driver_window_opened`, `usb_driver_window_closed`, `linkspeed_started`, `linkspeed_finished`, `graceful_quit`, `clean_shutdown_log`.
- Log excerpt (`DroidExtend.log`): `15:59:21 正在向 GitHub 查询最新版本…` → `15:59:23 已是最新版本 v3.2.0。` (automatic check about 3 s after start-up) → the same pair for the manual check (15:59:31 / 15:59:34) → cursor-check log lines and `光标绘制报告已生成：…\diagnostics\cursor-report-20261220-155940.zip` → the two USB-driver log lines → `15:59:50 正在测量 d1de99c4 的 USB 链路（约 6 秒）…` → `15:59:53 链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）` → `15:59:53 链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps` → `收尾完成，退出。`
- Cursor zip: 15 cursors, 47 entries, 45 shapes, `bad=null`, includes `log.txt`, `report.txt` 1530 B.
- USB driver: missing-bundle log and MTP advice correct; an Edge window opened (hwnd 9046574, pid 34904) and was closed by the probe.
- Graceful quit: 0.4 s after `WM_CLOSE`, exit code 0; the probe's adb reverse 27199 was removed (`adb_reverse_left=""`).
- The first-round 17/19 had two failures because an Edge window already open on the test machine (started at 15:36 by an earlier probe) consumed the new URL; after closing it the rerun was 19/19, recorded as OBS-8, not a product defect.

**B. `probe_linkspeed_final.py` — 8/8 PASS** (15:57:06–15:57:24; `probe/linkspeed/`; run on the final exe `d8b829f3…`):

- 8 checks: `adb_up`, `window`, `verified_line`, `verdict_line`, `cap_downscale_logged`, `bitrate_cap_saved`, `reverse_removed`, `exit`.
- Log: `15:57:16 正在测量 d1de99c4 的 USB 链路（约 6 秒）…`; `15:57:20 链路实测: 63.18 MB/s = 505.4 Mbps（手机收到 256.0 MB / 4.1s）`; `链路 505.4 Mbps（USB 3.x 级别）→ 建议码率上限不超过 379 Mbps`; `当前码率上限高于链路可承载，已自动下调到 379 Mbps` (a single line); `settings.json` reads back `bitrate_mbps=379`; reverse cleaned; exit 0.4 s. Note: measured throughput varies with USB link load (505–746 Mbps in this stage, all judged USB 3.x class).

**C. Unit and contract tests**: `stage7_cli.rs` adds `check_update_starts_and_reports_a_result`, `install_update_refuses_without_a_checked_update`, `cursor_check_writes_a_report_zip`, `linkspeed_reports_missing_adb_as_a_failure`, `install_usb_driver_explains_missing_bundled_driver`, etc.; the 24 tests in `tools.rs` cover the cursor algorithm, zip and report, link verdict and cap, and USB driver branches; the 48 tests in `dx-update` cover version comparison, parsing, allowlist, redirects, download refusal, `update_dir`, `apply_update.ps1` rendering and encoding, and an actual install-script run (mock installer + path with spaces + restart marker + cleanup).

**D. Full mirror e2e**: `D:\probe_test\stage14\run_e2e_final.py` invokes `D:\probe_test\stage11-e2e\real11_full.py --phase all`; on the final exe `d8b829f3…` it passed **163/163** (15:49:12–15:55:35): mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; evidence in `e2e/`.

### 4.4 Real update chain

- **Result**: **27/28** (2026-12-20 16:19:44–16:21:40; `update-chain/run/result.json`). The only FAIL `new_app_auto_check_latest` is an expected N/A: the install target is the published 3.1.0 build downloaded from GitHub (`a3d1daaf…`, 4,901,888 B), which predates automatic checking and has no auto-check log.
- **Build and boundary**: the updating side is a test build made from the current 3.2.0 source with only the version number temporarily set to 3.0.9 (`dist/dx-app-3.0.9.exe`, 5,450,240 B, SHA256 `7f36b6db2fd780d82db71b23b30b075c8afd0328c52720490cb9433d2dd83c3c`; only the version differs from the final 3.2.0). The test used the isolated directory `D:\probe_test\stage14\update-chain\app` (default data dir = exe dir; the user's `D:\DroidExtend` untouched) with `--no-elevate` + `HTTPS_PROXY=http://127.0.0.1:7897` (inherited by the relaunched exe), so the only UAC prompt was the Setup install. 3.2.0 was not yet published, so installing the 3.2.0 Setup was impossible; the 3.0.9→3.2.0 real chain was run after publication (see below).
- **Measured timeline**: 16:19:44 start → 16:19:48 automatic query → 16:19:50 found v3.1.0 (current v3.0.9) and showed the dialog (`01-update-modal.png`) → 16:19:53 clicked “下载并安装” → 16:19:54 began downloading `DroidExtend-Setup-3.1.0.exe` (28,168,109 B) → 16:20:51 download finished and verified (`sha256 4657defd…`) → 16:20:52 wrote `apply_update.ps1` and quit (`02-downloading.png`, `03-installing.png`) → user clicked UAC once (16:20:53, `consent.exe` once in total) → silent install → 16:21:00 `installer exit code 0` and relaunched the new build (new pid 39068) → 16:21:00 `DroidExtend v3.1.0 启动` (`04-updated-window.png` still shows the 40 Mbps / 1920x1080 settings) → 16:21:40 `WM_CLOSE` quit cleanly in 0.6 s, `收尾完成，退出。`
- **apply_update.log**: `16:20:52 started; waiting for the running app to exit` → `app is gone; running the installer` → `16:21:00 installer exit code 0` → `starting the new build` → `installer removed` → `done`.
- **Checks**: after install `app\DroidExtend.exe` is 4,901,888 B, SHA256 `a3d1daaf…` (matches the GitHub API digest of v3.1.0's `dx-app-3.1.0.exe`), `--version` = `DroidExtend 3.1.0 (stage 7: gui-app-integration)`; `updates\` holds only `apply_update.log` (Setup and script self-deleted); `settings.json` preserved (mode=mirror, bitrate=40, check_updates=true, update_offered=3.1.0); no additional UAC after the update; no leftover installer/script/process.
- **Note**: installed 3.0.2 / 3.1.0 builds have no update implementation and must install 3.2.0 manually once (see §6.2); the “old version → 3.2.0” update chain can only be verified after 3.2.0 is published.
- **Post-release runs (3.0.9 → 3.2.0, two attempts)**: after publication the chain was run at 16:59 and 17:04 (`update-chain/3.2.0-attempts/`, script `update_chain_probe_320.py`; isolated data dir, `--no-elevate` + proxy, user's `D:\DroidExtend` untouched). Both runs observed: 3.0.9 automatically found v3.2.0 and showed the dialog (`01-update-modal.png`) → clicked “下载并安装” → downloaded `DroidExtend-Setup-3.2.0.exe` (28,322,162 B, `02-downloading.png`) → at 17:05:20 the download finished and verified (`sha256 74f1c6d5…`) → wrote `apply_update.ps1`, handed off and quit (launcher exit 0) → launched Setup and showed the UAC prompt (`consent.exe` once per attempt, 17:05:23). However UAC was not confirmed within the window in either attempt: attempt 1 at 17:01:46 and attempt 2 at 17:07:24 ended with `installer exit code 2`, the script relaunched the old 3.0.9 and nothing was installed. Attempt 2 scored 23/28 (`run/result.json`): failures were `apply_log_installer_exit_code_0`, `installed_exe_matches_320`, `installed_exe_version_320`, `new_app_log_320`, `new_app_auto_check_latest`; after the run `app\DroidExtend.exe` was still 5,450,240 B / `7f36b6db…`, `--version` still 3.0.9, `updates\` held only `apply_update.log`, `settings.json` was preserved, and the app quit gracefully in 0.6–1.4 s with exit 0. Conclusion: discovery, download, verification, hand-off, Setup launch and the UAC prompt all passed on the real device; **the silent install by the 3.2.0 installer itself was not completed on the real device** (boundary in §6.3); the complete silent install → relaunch → auto-check chain is covered by the 3.0.9→3.1.0 run (27/28), and the 3.2.0 Setup uses the same Inno script as 3.1.0 (only AppVer and the embedded README changed).

### 4.5 Stability

At the user's request (m73376 “缩短测试时间”), the 40-minute GUI stability run was not repeated in this stage, and no separate short run was done; 3.2.0 only adds five UI acts and the updater, with the capture/encode/touch/display paths unchanged. The Stage 13 record stands: on 3.1.0 the GUI stability run stopped early at 1260 s / 2400 s (21 minutes) with 43 samples alive, 4 interactions normal and RSS 27.15 MB (see the Stage 13 report); Stage 11 had passed a full 40-minute run on 3.0.1 (2403.8 s, 80 samples). This item is honestly recorded as “not re-run”, not as a PASS.

### 4.6 Review report

The independent verifier (read-only review + independent re-runs + evidence checks) verdict is **conditional PASS**. BLOCKER 0; the former MAJOR-1 (the `dx-update` install test hanging in the xtask TMP-isolation directory due to its Low integrity level) was reclassified as ENV-1 (environment limit / not a defect, non-blocking for release); MINOR-1: the two `linkspeed` lines are logged at info level instead of the legacy ok/err (text identical, colour-only difference, non-blocking); MINOR-2: evidence boundary (the 3.0.9→3.2.0 install chain and Setup archive could not be verified before 3.2.0 publication; completed/explained with the release, non-blocking); OBS-1..8 and NIT-1 are observations (including the first-round UI 17/19 caused by an existing Edge window, and the English UI keeping the Chinese legacy wording for the USB driver advice). The verifier independently checked the real update chain 27/28, e2e 163/163, UI 19/19, linkspeed 8/8 and gates-final, and independently re-ran `dx-update` + `dx-app` tests (256 passed / 0 failed / 4 ignored). Full report: `docs/evidence/stage14/verifier-report.md` (pre-release final snapshot, 46,556 B, SHA-256 `28decc6121f33ee0435a89a2cc82e734e356a883acbd6cdad131b54321ac13d7`; post-release facts and the 3.0.9→3.2.0 runs are recorded in `docs/evidence/stage14/release/release-record.md`; the verifier report was not rewritten).

## 5 Publishing

### 5.1 Release plan

- **Version**: `3.2.0` (stable, not a prerelease); versionCode 80; `APP_DATE=2026-12-20`; `STAGE` remains the historical 7 / `gui-app-integration`.
- **6 assets**: `DroidExtend-Setup-3.2.0.exe` (default), `DroidExtend.apk` (default), `dx-app-3.2.0.exe`, `Stage14-AcceptanceReport-zh.md`, `Stage14-AcceptanceReport-en.md`, `Stage14-Evidence-and-Release.zip`.
- **Release command**: `cargo run --offline -p xtask -- release 3.2.0 --notes dist/notes-3.2.0.release.md --asset dist/dx-app-3.2.0.exe --asset dist/Stage14-AcceptanceReport-zh.md --asset dist/Stage14-AcceptanceReport-en.md --asset dist/Stage14-Evidence-and-Release.zip --branch rust-rewrite` (environment: `GIT_EXE=D:\probe_test\git\cmd\git.exe`, `DX_UPLOAD_PROXY=http://127.0.0.1:7897`; Setup/APK are default assets and are not passed again with `--asset`).
- **Retained**: installers, branches and tags of 2.4.9, 3.0.0, 3.0.1, 3.0.2 and 3.1.0 stay available for rollback.
- **Release body**: `dist/notes-3.2.0.release.md` (Chinese and English merged, separated by `---`; the checksum table at the end is appended by `release`; 22,712 B / 2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d).

### 5.2 Release facts (backfilled after publication)

- **Release**: 3.2.0 stable was published on **2026-12-20 16:57:16 +08** as [v3.2.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0) (release id `489853263`, `draft=false`, `prerelease=false`, no three-line beta warning, `latest` points to `v3.2.0`; body 18,641 characters including the auto-appended 6-asset “### 校验” table, whose sizes/SHA-256 match the API digests and local files).
- **Tag and commit**: release commit `aad22673b65e4dd08a9b595ef412ebad3f10f2ac` (parent `397ba60`, 2026-12-20 16:56:55 +08); annotated tag `v3.2.0` (tag object `31f610ff445a11bb7d58530e86b05500f9d73bb3` → `aad2267`).
- **6 assets** (API size / sha256 match local files): `DroidExtend-Setup-3.2.0.exe` 28,322,162 B `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4`; `DroidExtend.apk` 157,987 B `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96`; `dx-app-3.2.0.exe` 5,450,240 B `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb`; `Stage14-AcceptanceReport-zh.md` 43,563 B `767b9cf5313b669a99964959ab6c45b6db4df8183d0a195d9a6f92a2d2f4a13f`; `Stage14-AcceptanceReport-en.md` 47,401 B `0003bd5bf07cd16d7902559d30b9714e06291b3bd1fb53f971b87dde98f0beb3`; `Stage14-Evidence-and-Release.zip` 17,518,041 B `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d`.
- **CI**: `Rust CI` run `50604604707` (16:57:07–16:59:17 +08) on release commit `aad2267` **failed**: formatting and clippy passed; `Build and run tests` failed only on `cli::tools::tests::cursor_report_smoke_writes_zip` (it asserted the developer machine's fixed system cursor bitmap, while GitHub runner cursors differ; not a product defect). After the test-only fix-forward commit `4819fd4` (parse dimensions from the report and check the layout contract), run `50606353692` (17:15:06–17:18:28 +08) **succeeded** (job `156152432165`, all 11 steps green including the full `xtask check` workspace tests); tag `v3.2.0` and the 6 assets are unchanged, and remote `rust-rewrite` is now `4819fd4`.
- **Post-release 3.0.9→3.2.0 runs**: both attempts (`update-chain/3.2.0-attempts/`) discovered v3.2.0, downloaded 28,322,162 B and verified `74f1c6d5…`, wrote `apply_update.ps1`, handed off, launched Setup and showed UAC (once each); however UAC was not confirmed within the 2-minute window in either attempt (17:01:46 / 17:07:24), Setup exited with code 2 and nothing was installed (attempt 2 scored 23/28; the install dir still held 3.0.9). **The silent install by the 3.2.0 installer itself was not completed on the real device**; the complete silent upgrade chain is covered by the 3.0.9→3.1.0 run (27/28), and the 3.2.0 Setup uses the same Inno script as 3.1.0 (only AppVer and the embedded README changed).
- **Backfill commit and doc links**: the docs-only backfill commit is recorded in `docs/evidence/stage14/release/release-record.md`; the release record, GitHub API snapshots (`github-*.json`), failed job log and `3.2.0-attempts/` are post-release additions and are not in the ZIP/MANIFEST.
- **Backfill scope**: this section, the report status line and §1.2/§4.4/§4.6/§6/§7/§8, `docs/evidence/stage14/release/` and `update-chain/3.2.0-attempts/`, README / README.en, ADR-016 (Chinese and English), devlog / CHANGELOG §80; the published `dist/Stage14-*` snapshots and the ZIP are not rewritten.

## 6 Remaining Items and Boundaries

### 6.1 Stage 13 carry-over mapping

| Item | Stage 14 status |
|---|---|
| Five UI entry points (updates, link speed, cursor check, USB driver, etc.) | **Done**: all five acts implemented, behaviour matches 2.4.9 (§3) |
| Rust GUI in-app update chain (`checkUpdate`/`installUpdate`) | **Done**: complete `dx-update` + GUI wiring + `apply_update.ps1` hand-off (§3.1–§3.2, §3.6); real update chain 3.0.9→3.1.0 measured 27/28 (only failure expected N/A); two post-release 3.0.9→3.2.0 attempts passed discovery/download/verification/hand-off/UAC prompt but the silent install did not complete because UAC was not confirmed in time (Setup exit code 2, see §4.4, §6.3) |
| 40-minute stability | Not re-run (shorter testing at the user's request; the Stage 13 21-minute early-stop record stands, see §4.5) |
| CLI subcommand logging (stage 13 MINOR-1) | Still open (not touched in this stage; 3.1.1 candidate) |
| Real UAC upgrade/uninstall, clean-machine install, full Rust crates licensing | Still open as before |
| Code signing / update receipts (ADR-008) | Follow-up work (§1.4, §6.2) |

### 6.2 Known limitations and observations

- **Old versions must install 3.2.0 manually once**: the user's current 3.0.2 installation (`D:\DroidExtend`) and 3.1.0 have no update implementation and cannot self-update to 3.2.0; run `DroidExtend-Setup-3.2.0.exe` manually once, after which in-app updates work.
- **Update verification depends on release metadata**: SHA-256 comes from the GitHub API asset `digest` or the release-body checksum table; code-signature verification and update receipts are not implemented (ADR-008 remains follow-up work).
- **IE proxy without PAC support**: only the static `ProxyServer` from `WinHttpGetIEProxyConfigForCurrentUser` is read (`https=` first, then `http=`; socks-only falls back to direct); PAC and auto-detect are ignored; `HTTPS_PROXY`/`HTTP_PROXY` environment variables take precedence over IE settings.
- **`linkspeed` needs toybox `nc` on the phone**: without it the log says `手机上没有 toybox nc，无法测速` (the phone has no toybox nc; cannot measure); measuring while casting gives a low result (warned first); the probe temporarily uses `adb reverse tcp:27199` and removes it afterwards; Windows only.
- **USB driver not bundled (licensing)**: when `tools/usb_driver/android_winusb.inf` is absent it only shows the official download URL and the MTP tip and opens the page; the bundled branch (hidden `pnputil /add-driver <inf> /install`) is covered by unit tests only and was not run on a real device.
- **Cursor check is read-only**: `cursorCheck` only reads system cursor bitmaps (`LoadCursorW`/`GetIconInfo`/`GetDIBits`/`GetBitmapBits`) and does not change system settings; the report zip is produced by the in-crate stored zip writer; `log.txt` holds only the last 400 log lines; it can run while casting.
- **Size growth**: the exe grows from 4,901,888 B (3.1.0) to 5,450,240 B (3.2.0, +548,352 B), from the complete `dx-update`, the `sha2`/`url` dependencies and the `tools` port.
- **Update quit semantics**: the update quit skips “disable the virtual display device node before exit” (`quit_for_update`) but still runs `release_display`, adb reverse cleanup and adb server shutdown; normal quit is unchanged.
- **Troubleshooting failed updates**: download failures are logged and stored in `upd.error` (size mismatch, checksum mismatch, non-GitHub host, missing checksum, cancelled, etc.); install-stage failures are in `apply_update.log` in the update folder.
- **No PowerShell**: when `run_installer` cannot find PowerShell it returns the legacy Chinese hint and shows no window.

### 6.3 Verification boundary

- The GUI probe (19/19) and link-speed probe (8/8) ran on the final exe `d8b829f3…` (rebuilt at 15:32 with the 3.2.0 changelog and manual updates); the full mirror e2e 163/163 and the real update chain (3.0.9 test build → 3.1.0) were also run on that final source build (3.0.9 differs only in the version number).
- At probe time the newest stable release on GitHub was still 3.1.0 (3.2.0 not yet published), so the probes covered “query → already latest v3.2.0”; the “new version found → tray notification / dialog / download and install” path is covered by unit tests and by the real update chain (3.0.9 test build → 3.1.0, 27/28); after 3.2.0 was published, two 3.0.9→3.2.0 attempts passed discovery, download and verification of the Setup (`74f1c6d5…`), hand-off and the UAC prompt; UAC was not confirmed in time in either attempt, Setup exited with code 2, and the silent install and new-build auto-check were not completed on the real device (see §4.4, §5.2).
- The bundled-driver pnputil branch of `installUsbDriver` is covered by unit tests only; the real machine verified the missing-bundle branch.
- The real-device cursor check used the current 15 default Windows cursors; non-default schemes or high-DPI custom cursors were not covered.
- Measured link speed varies with USB load (505.4 / 745.9 Mbps in this stage, both USB 3.x class); the thresholds and cap logic are covered by unit tests.
- The 40-minute stability run was not repeated (shorter testing at the user's request, see §4.5).
- The independent verifier report `docs/evidence/stage14/verifier-report.md` is authoritative (conditional PASS, pre-release snapshot); a silent install/upgrade by the 3.2.0 installer itself was not completed on the real device (two UAC prompts not confirmed in time, Setup exit code 2); the 3.2.0 Setup uses the same Inno script as 3.1.0 (only AppVer and embedded README changed), and the complete silent upgrade chain is covered by the 3.0.9→3.1.0 run (27/28); the user's manual 3.0.2→3.2.0 install will be the first real-device run of the 3.2.0 Setup.

## 7 Evidence and Reproduction

### 7.1 Directory

`docs/evidence/stage14/`:

| Directory / file | Content |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | Evidence index, file inventory, summary |
| `build/` | bump, exe/APK/Setup build logs, artifact hashes and `ARTIFACTS.txt` |
| `gates/` | Final gate logs (fmt / clippy / tests / verify-version / tests-en) and summary; first-round gates logs (including the xtask-check environment-limit evidence) |
| `probe/ui-actions/` | `probe_ui_actions_final.py`, result.json, DroidExtend.log, cursor-report.zip, screenshots, first-round 17/19 log |
| `probe/linkspeed/` | `probe_linkspeed_final.py`, result.json, DroidExtend.log, screenshots |
| `e2e/` | Full mirror e2e log, summary and the 6 phase directories |
| `update-chain/` | Real update chain log, result.json, apply_update.log, screenshots, before/after version evidence (3.0.9→3.1.0); `3.2.0-attempts/` holds the two post-release 3.0.9→3.2.0 attempts (`update_chain_probe_320.py`, probe.log, result.json, screenshots, apply_update.log; not in the ZIP) |
| `stability/` | `README.md` (noting the 40-minute stability run was not repeated at the user's request) |
| `scripts/` | Probe, gate, e2e, update-chain and archive scripts |
| `verifier-report.md` | Independent verifier report |
| `release/` | Release snapshots (README/notes), `release-record.md`, GitHub API snapshots and the failed CI job log (the latter three and `3.2.0-attempts/` are post-release additions, not in the ZIP/MANIFEST) |

### 7.2 Reproduction commands

- Gates (final round): `python D:\probe_test\stage14\run_gates_final.py` (runs fmt / clippy / tests / verify-version under `rust/`, then `DX_SYSTEM_LANG=en` stage7_cli; logs go to `D:\probe_test\stage14\gates-final\`); first-round full script `run_gates.py` (including `xtask check` and the full English run, logs in `gates/`).
- Probes: `python D:\probe_test\stage14\probe_ui_actions_final.py`, `python D:\probe_test\stage14\probe_linkspeed_final.py` (need the real device `adb` and `D:\probe_test\stage11-e2e\stage\DroidExtend.exe` = the final exe `d8b829f3…`).
- Full e2e: `python D:\probe_test\stage14\run_e2e_final.py` (invokes `D:\probe_test\stage11-e2e\real11_full.py --phase all`).
- Real update chain: `python D:\probe_test\stage14\update_chain_probe.py` (the 3.0.9 test build is rebuilt by `build_309.py` from the final source with a temporary version change; data dir `update-chain\app`, `--no-elevate` + local proxy 127.0.0.1:7897; one UAC “Yes” click is needed during install); post-release 3.0.9→3.2.0 runs: `python D:\probe_test\stage14\update_chain_probe_320.py` (data dir `update-chain-320\app`; the UAC “Yes” must be clicked within the 2-minute window).
- Build: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`; Setup, after the README is finalised: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer` (target name `installer`, not `setup`).
- Network tests (ignored by default): `cargo test --offline -p dx-update -- --ignored` (needs access to `api.github.com`; the download test transfers about 28 MB).
- Release: `cargo run --offline -p xtask -- release 3.2.0 --notes dist/notes-3.2.0.release.md --asset … --branch rust-rewrite`.

### 7.3 Frozen hashes

| File | Size | SHA-256 |
|---|---|---|
| `dist/dx-app-3.2.0.exe` | 5,450,240 B | `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb` |
| `dist/DroidExtend.apk` | 157,987 B | `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96` |
| `dist/DroidExtend-Setup-3.2.0.exe` | 28,322,162 B | `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4` |
| `dist/notes-3.2.0.release.md` | 22,712 B | `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d` |

The hashes of `dist/Stage14-AcceptanceReport-{zh,en}.md`, `dist/Stage14-Evidence-and-Release.zip` and `docs/evidence/stage14/verifier-report.md` are recorded in §5.2 (to avoid report/ZIP/verifier-report self-reference); per-file hashes of the evidence directory are in `EVIDENCE-INDEX.md`, `INVENTORY.txt` and `MANIFEST.sha256` (the post-release additions `release/release-record.md`, `release/github-*.json`, `release/ci-job-*.log` and `update-chain/3.2.0-attempts/` are not in the ZIP/MANIFEST).

## 8 Conclusion and Follow-up

1. 3.2.0 meets the user's requirement: the root cause of the 3.0.2 “检查更新” `E_UNIMPLEMENTED` error was five unported UI acts in the Rust host; all are filled in here (`checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck`, `installUsbDriver`), with behaviour and logs matching 2.4.9.
2. In-app updates are complete in Rust: `dx-update` (WinHTTP, allowlisted redirects, SHA-256/size/MZ verification, `.part` atomic write, progress/cancel/cap, `update_dir`, `apply_update.ps1` hidden hand-off) + GUI manual/automatic checks and state machine + `dx-shell` `wants_quit` quit.
3. Verification: on the final exe, gates 39 suites / 1458 passed / 0 failed / 4 ignored (fmt / clippy / verify-version / English locale all green; `xtask check` not re-run in the final round, first-round failure ENV-1 environment limit), GUI probe 19/19, link-speed probe 8/8, full mirror e2e 163/163, real update chain 3.0.9→3.1.0 measured 27/28 (only failure expected N/A), independent verifier conditional PASS (BLOCKER 0); the 40-minute stability run was not repeated at the user's request.
4. Note for users: 3.0.2 / 3.1.0 must install 3.2.0 manually once before in-app updates work (§6.2).
5. Publishing: 3.2.0 stable was published on 2026-12-20 16:57:16 +08 (release id `489853263`, 6 assets, `latest=v3.2.0`); after the release-commit CI failure, the test-only fix `4819fd4` turned run `50606353692` green (tag/assets unchanged); release facts and backfill scope are in §5.2.
6. Follow-up candidates: code signing and update receipts (ADR-008); PAC support for the IE proxy; bundled USB driver (if licensing allows); CLI subcommand logging unification (stage 13 MINOR-1, 3.1.1 candidate); real-device install/upgrade confirmation of the 3.2.0 Setup when the user first installs 3.2.0 manually (this round's two 3.0.9→3.2.0 attempts did not complete the silent install because UAC was not confirmed in time, see §4.4).
